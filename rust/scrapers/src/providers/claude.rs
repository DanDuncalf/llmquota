//! Claude usage scraper. Port of src/scraper/providers/claude.ts.

use crate::base::{metered_bucket, parse_minor_money, plan_window_bucket, reset_seconds_from, round_money, round_pct, Bucket, ResetInput, Row, Spec};
use crate::credentials::{read_json, refresh_oauth_token, run, write_json_atomic, OauthRefresh};
use crate::ctx::{short_time, Ctx};
use crate::http::{Error, Request};
use llmquota_core::text::{iso, parse_ms, to_fixed, APP_VERSION};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

const OAUTH_TOKEN_URL: &str = "https://platform.claude.com/v1/oauth/token";
const OAUTH_CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
const REFRESH_SKEW_MS: f64 = 5.0 * 60_000.0;
const LOGIN_HINT: &str = "Claude login expired — run `claude`, then /login, once";

fn creds_path(ctx: &Ctx) -> PathBuf {
    ctx.path_env("CLAUDE_CREDENTIALS_PATH", ctx.home.join(".claude").join(".credentials.json"))
}
fn config_path(ctx: &Ctx) -> PathBuf {
    ctx.path_env("CLAUDE_CONFIG_PATH", ctx.home.join(".claude.json"))
}
fn cache_path(ctx: &Ctx) -> PathBuf {
    ctx.data.join("claude-usage-cache.json")
}

fn user_agent() -> String {
    format!("User-Agent: llmquota/{APP_VERSION} (personal local usage tracker)")
}

/// An auth error (`ClaudeAuthError`): message is shown as-is on the card.
fn auth_error(m: String) -> Error {
    Error { message: m, auth: true, ..Default::default() }
}
fn is_auth_error(e: &Error) -> bool {
    e.auth
}

struct Refresh<'a>(&'a Ctx);

#[derive(Clone)]
struct Cred {
    raw: Value,
    oauth: Value,
}

impl OauthRefresh for Refresh<'_> {
    type Cred = Cred;
    fn read(&self) -> Option<Cred> {
        let raw = read_json(&creds_path(self.0))?;
        let oauth = raw.get("claudeAiOauth").filter(|v| !v.is_null() && *v != &Value::Bool(false))?.clone();
        Some(Cred { raw, oauth })
    }
    fn write(&self, c: &Cred) -> Result<(), Error> {
        let mut raw = c.raw.clone();
        if let Value::Object(m) = &mut raw {
            m.insert("claudeAiOauth".into(), c.oauth.clone());
        }
        write_json_atomic(&creds_path(self.0), &raw, false, Some(0o600), None).map_err(|e| Error::msg(e.to_string()))
    }
    fn build_form(&self, c: &Cred) -> String {
        form(&[("grant_type", "refresh_token"), ("refresh_token", c.oauth["refreshToken"].as_str().unwrap_or("")), ("client_id", OAUTH_CLIENT_ID)])
    }
    async fn post_form(&self, f: String) -> Result<(u16, String), Error> {
        curl_post_form(OAUTH_TOKEN_URL, &f).await
    }
    fn is_fresh(&self, c: &Cred) -> bool {
        token_is_fresh(self.0, &c.oauth)
    }
    fn access_token(&self, c: &Cred) -> Option<String> {
        c.oauth.get("accessToken").and_then(Value::as_str).map(str::to_string)
    }
    fn refresh_token(&self, c: &Cred) -> Option<String> {
        c.oauth.get("refreshToken").and_then(Value::as_str).map(str::to_string)
    }
    fn lock_path(&self) -> PathBuf {
        self.0.data.join("claude-refresh.lock")
    }
    fn lock_timeout_message(&self) -> &'static str {
        "timed out waiting for Claude token refresh lock"
    }
    fn no_refresh_token_error(&self) -> Error {
        auth_error(format!("{LOGIN_HINT} (no refresh token stored)"))
    }
    fn rejected_error(&self, status: u16) -> Error {
        auth_error(format!("{LOGIN_HINT} (refresh rejected, HTTP {status})"))
    }
    fn http_error(&self, status: u16) -> Error {
        Error::msg(format!("Claude token refresh failed: HTTP {status}"))
    }
    fn apply_response(&self, c: &Cred, body: &str) -> Result<Cred, Error> {
        let tok = llmquota_core::jsparse::parse(body).map_err(Error::msg)?;
        let access = tok.get("access_token").and_then(Value::as_str).filter(|s| !s.is_empty());
        let Some(access) = access else { return Err(Error::msg("Claude token refresh returned no access_token")) };
        let mut next = c.oauth.as_object().cloned().unwrap_or_default();
        next.insert("accessToken".into(), json!(access));
        let rt = tok.get("refresh_token").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| c.oauth.get("refreshToken").cloned().unwrap_or(Value::Null));
        if rt.is_null() {
            next.remove("refreshToken");
        } else {
            next.insert("refreshToken".into(), rt);
        }
        let expires_in = tok.get("expires_in").and_then(Value::as_f64).unwrap_or(3600.0);
        next.insert("expiresAt".into(), crate::base::num(self.0.now_ms() as f64 + expires_in * 1000.0));
        if let Some(scope) = tok.get("scope").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            next.insert("scopes".into(), json!(scope.split(' ').filter(|s| !s.is_empty()).collect::<Vec<_>>()));
        }
        Ok(Cred { raw: c.raw.clone(), oauth: Value::Object(next) })
    }
    fn log_tag(&self) -> &'static str {
        "claude"
    }
    fn expiry_log(&self, c: &Cred) -> String {
        iso(c.oauth["expiresAt"].as_f64().unwrap_or(0.0) as i64)
    }
}

fn token_is_fresh(ctx: &Ctx, o: &Value) -> bool {
    let has = o.get("accessToken").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    let exp = o.get("expiresAt").and_then(Value::as_f64).filter(|e| *e != 0.0);
    has && exp.is_none_or(|e| e - REFRESH_SKEW_MS > ctx.now_ms() as f64)
}

/// `new URLSearchParams(pairs).toString()`.
pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v))).collect::<Vec<_>>().join("&")
}

/// application/x-www-form-urlencoded serializer (WHATWG).
pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

async fn curl_post_form(url: &str, f: &str) -> Result<(u16, String), Error> {
    let ua = user_agent();
    let args = ["-sS", "-m", "20", "-w", "\n%{http_code}", "-X", "POST", url, "-H", "Content-Type: application/x-www-form-urlencoded", "-H", &ua, "--data-binary", "@-"];
    let (code, out, err) = run("curl", &args, Some(f)).await.map_err(|e| Error::msg(e.message))?;
    if code != 0 {
        let e: String = err.trim().chars().take(200).collect();
        return Err(Error::msg(format!("curl exited {code}: {e}")));
    }
    let mut lines: Vec<&str> = out.split('\n').collect();
    let status = lines.pop().map(str::trim).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    Ok((status, lines.join("\n").trim().to_string()))
}

/// `getOauthToken`: env token, else the stored login (refreshed when stale).
pub async fn get_oauth_token(ctx: &Ctx, force: bool) -> Result<Option<String>, Error> {
    if let Some(t) = ctx.var_set("CLAUDE_CODE_OAUTH_TOKEN") {
        return Ok(Some(t.to_string()));
    }
    refresh_oauth_token(&Refresh(ctx), force).await
}

fn read_org_uuid(ctx: &Ctx) -> Option<String> {
    if let Some(u) = ctx.var_set("CLAUDE_ORG_UUID") {
        return Some(u.to_string());
    }
    read_json(&config_path(ctx))?.get("oauthAccount")?.get("organizationUuid")?.as_str().map(str::to_string)
}

fn oauth_get(url: &str, token: &str) -> Request {
    Request::get(url)
        .header("Authorization", format!("Bearer {token}"))
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("Content-Type", "application/json")
}

async fn fetch_oauth_usage(ctx: &Ctx, token: &str) -> Result<Value, Error> {
    ctx.http.json(oauth_get("https://api.anthropic.com/api/oauth/usage", token)).await
}

async fn fetch_oauth_prepaid(ctx: &Ctx, token: &str, org: &str) -> Result<Value, Error> {
    ctx.http.json(oauth_get(&format!("https://api.anthropic.com/api/oauth/organizations/{org}/prepaid/credits"), token)).await
}

/// `buildCurlCookieConfig`.
pub fn curl_cookie_config(session_key: &str) -> Result<String, Error> {
    if session_key.contains(['\r', '\n', '\0']) {
        return Err(Error::msg("CLAUDE_SESSION_KEY must not contain line breaks or NUL bytes"));
    }
    let esc = session_key.replace('\\', "\\\\").replace('"', "\\\"");
    Ok(format!("header = \"Cookie: sessionKey={esc}\"\n"))
}

pub fn redact(text: &str, secret: Option<&str>) -> String {
    match secret {
        Some(s) if !s.is_empty() => text.split(s).collect::<Vec<_>>().join("<redacted>"),
        _ => text.to_string(),
    }
}

/// `curlGetJson` (claude.ai sits behind Cloudflare; curl passes).
pub async fn curl_get_json(url: &str, session_key: &str) -> Result<Value, Error> {
    let cfg = curl_cookie_config(session_key)?;
    let ua = user_agent();
    let args = ["-sS", "-m", "15", "-w", "\n%{http_code}", url, "-H", "Content-Type: application/json", "-H", &ua, "-K", "-"];
    let (code, out, err) = match run("curl", &args, Some(&cfg)).await {
        Ok(r) => r,
        Err(e) => return Err(Error::msg(redact(&format!("curl failed to start: {}", e.message), Some(session_key)))),
    };
    if out.len() > 2 * 1024 * 1024 {
        return Err(Error::msg("curl output exceeded 2 MiB"));
    }
    if code != 0 {
        let tail: String = err.chars().rev().take(4096).collect::<Vec<_>>().into_iter().rev().collect();
        let detail = redact(&tail.trim().chars().take(200).collect::<String>(), Some(session_key));
        return Err(Error::msg(format!("curl exited {code}{}", if detail.is_empty() { String::new() } else { format!(": {detail}") })));
    }
    let mut lines: Vec<&str> = out.split('\n').collect();
    let status = lines.pop().map(str::trim).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    let body = lines.join("\n").trim().to_string();
    if !(200..300).contains(&status) {
        let head: String = body.chars().take(200).collect();
        return Err(Error { message: format!("HTTP {status} from {url}: {}", redact(&head, Some(session_key))), status: Some(status), ..Default::default() });
    }
    llmquota_core::jsparse::parse(&body).map_err(Error::msg)
}

async fn fetch_web_usage(session_key: &str, org: &str) -> Result<Value, Error> {
    let base = format!("https://claude.ai/api/organizations/{org}");
    let mut usage = curl_get_json(&format!("{base}/usage"), session_key).await?;
    let p_url = format!("{base}/prepaid/credits");
    let o_url = format!("{base}/overage_spend_limit");
    let (prepaid, overage) = tokio::join!(curl_get_json(&p_url, session_key), curl_get_json(&o_url, session_key));
    if let Value::Object(m) = &mut usage {
        if let Ok(p) = prepaid.filter(truthy) {
            m.insert("prepaid".into(), p);
        }
        if let Ok(o) = overage.filter(truthy) {
            m.insert("overage".into(), o);
        }
    }
    Ok(usage)
}

trait FilterOk {
    fn filter(self, f: fn(&Value) -> bool) -> Self;
}
impl FilterOk for Result<Value, Error> {
    fn filter(self, f: fn(&Value) -> bool) -> Self {
        match self {
            Ok(v) if f(&v) => Ok(v),
            Ok(_) => Err(Error::msg("falsy")),
            e => e,
        }
    }
}

/// JS truthiness for a JSON value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn present(v: &Value, k: &str) -> bool {
    v.get(k).is_some_and(|x| !x.is_null())
}

fn window_bucket(ctx: &Ctx, id: &str, label: &str, display: &str, tier: &str, hours: f64, w: &Value, note: &str, last: &str) -> Bucket {
    let resets_at = w.get("resets_at").and_then(Value::as_str);
    let (secs, _) = reset_seconds_from(ctx.now_ms(), ResetInput { iso: resets_at, ..Default::default() });
    plan_window_bucket(
        ctx,
        &Row {
            provider: "anthropic".into(),
            model_id: id.into(),
            display_name: display.into(),
            window_label: label.into(),
            tier_type: tier.into(),
            used_pct: round_pct(w.get("utilization").and_then(Value::as_f64).unwrap_or(f64::NAN)),
            reset_in_seconds: secs,
            limit_window_hours: Some(hours),
            resets_at: resets_at.map(str::to_string),
            limit_label: Some(note.into()),
            last_updated: Some(last.into()),
            notes: Some(note.into()),
            ..Default::default()
        },
    )
}

fn scaled(val: &Value, places: Option<&Value>) -> Option<f64> {
    if val.is_null() {
        return None;
    }
    let mut m = Map::new();
    m.insert("amount_minor".into(), val.clone());
    m.insert("exponent".into(), places.cloned().unwrap_or(Value::Null));
    parse_minor_money(&Value::Object(m))
}

fn prepaid_usd(p: &Value) -> Option<f64> {
    if !truthy(p) {
        return None;
    }
    if let Some(v) = parse_minor_money(&p["balance"]["credits"]) {
        return Some(v);
    }
    if let Some(a) = p.get("amount").and_then(Value::as_f64).filter(|f| f.is_finite()) {
        return Some(round_money(a / 100.0, 4));
    }
    p.get("balance_credits").and_then(Value::as_f64).filter(|f| f.is_finite()).map(|b| round_money(b, 2))
}

fn backup_bucket(ctx: &Ctx, usage: &Value, last: &str) -> Bucket {
    let null = Value::Null;
    let extra = usage.get("extra_usage").unwrap_or(&null);
    let spend = usage.get("spend").unwrap_or(&null);
    let overage = usage.get("overage").unwrap_or(&null);
    let g = |v: &Value, k: &str| v.get(k).cloned().unwrap_or(Value::Null);
    let balance = prepaid_usd(usage.get("prepaid").unwrap_or(&null)).or_else(|| parse_minor_money(&g(spend, "balance")));
    let spend_usd = parse_minor_money(&g(spend, "used"))
        .or_else(|| scaled(&g(extra, "used_credits"), extra.get("decimal_places")))
        .or_else(|| scaled(&g(overage, "used_credits"), Some(&json!(2))));
    let limit = parse_minor_money(&g(spend, "limit"))
        .or_else(|| parse_minor_money(&g(spend, "cap")))
        .or_else(|| scaled(&g(extra, "monthly_limit"), extra.get("decimal_places")))
        .or_else(|| scaled(&g(overage, "monthly_credit_limit"), Some(&json!(2))));
    let is_true = |v: &Value, k: &str| v.get(k) == Some(&Value::Bool(true));
    let enabled = is_true(spend, "enabled") || is_true(extra, "is_enabled") || is_true(overage, "is_enabled");
    let disabled = spend.get("disabled_reason").filter(|v| !v.is_null()).or_else(|| extra.get("disabled_reason").filter(|v| !v.is_null())).map(js_string);
    let row = |display: &str| Row {
        model_id: "claude-backup".into(),
        provider: "anthropic".into(),
        display_name: display.into(),
        window_label: "backup balance".into(),
        last_updated: Some(last.into()),
        ..Default::default()
    };

    if let Some(bal) = balance {
        let cap = limit.map(|l| format!("${} monthly cap", to_fixed(l, 2)));
        let off = if enabled {
            None
        } else {
            Some(match &disabled {
                Some(d) if !d.is_empty() => format!("extra usage disabled ({d})"),
                _ => "extra usage off".into(),
            })
        };
        let parts: Vec<String> = [cap, off].into_iter().flatten().filter(|s| !s.is_empty()).collect();
        let label = if parts.is_empty() { "Usage credits · prepaid".to_string() } else { parts.join(" · ") };
        return metered_bucket(
            ctx,
            &Row {
                balance_usd: Some(bal),
                backup_enabled: Some(enabled),
                spend_usd: if enabled { spend_usd } else { None },
                limit_label: Some(label),
                notes: Some(if enabled { "Claude usage credits (used after the plan quota)" } else { "Claude usage credits — extra usage is currently turned off" }.into()),
                ..row("Claude · Usage credits (backup)")
            },
        );
    }
    if enabled {
        let used = spend_usd.unwrap_or(0.0);
        let cap = limit.map(|l| format!("${} monthly cap", to_fixed(l, 2))).unwrap_or_else(|| "Extra usage enabled".into());
        let left = limit.map(|l| format!("${} cap left", to_fixed((l - used).max(0.0), 2)));
        let parts: Vec<String> = [Some(cap), left].into_iter().flatten().filter(|s| !s.is_empty()).collect();
        return metered_bucket(
            ctx,
            &Row {
                spend_usd: Some(used),
                backup_enabled: Some(true),
                limit_label: Some(parts.join(" · ")),
                notes: Some("Claude extra usage (pay-as-you-go after the plan quota)".into()),
                ..row("Claude · Extra usage (backup)")
            },
        );
    }
    let reason = if extra.get("user_disabled").is_some_and(truthy) {
        "extra usage disabled by user".to_string()
    } else if let Some(d) = disabled.filter(|d| !d.is_empty()) {
        format!("extra usage disabled ({d})")
    } else if !spend.is_null() || !extra.is_null() {
        "extra usage not enabled".into()
    } else {
        "not reported by provider".into()
    };
    Spec::new("claude-backup", "anthropic", "Claude · Backup balance", Some("backup balance"), "metered").unavailable(ctx, &reason)
}

/// `String(x)` for a JSON value.
pub fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => llmquota_core::json::number(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

fn build_buckets(ctx: &Ctx, usage: &Value, source: &str, last: &str, note: Option<&str>) -> Vec<Bucket> {
    let note = note.unwrap_or(source);
    let mut out = Vec::new();
    if let Some(fh) = usage.get("five_hour").filter(|v| truthy(v)) {
        let ra = fh.get("resets_at").and_then(Value::as_str).filter(|s| !s.is_empty());
        let reset_ts = ra.and_then(parse_ms);
        let expired = reset_ts.is_some_and(|t| t <= ctx.now_ms());
        if ra.is_some() && !expired {
            out.push(window_bucket(ctx, "claude-5h", "5h session", "Claude · 5-hour session", "rolling_window", 5.0, fh, note, last));
        } else {
            let idle_note = format!("no active session — 5h window starts on next message · {note}");
            let util = if expired { json!(0) } else { fh.get("utilization").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)) };
            let mut idle = window_bucket(ctx, "claude-5h", "5h session", "Claude · 5-hour session", "rolling_window", 5.0, &json!({ "utilization": util, "resets_at": null }), &idle_note, last);
            idle["capacity"]["reset_in_seconds"] = json!(5 * 3600);
            out.push(idle);
        }
    }
    if let Some(sd) = usage.get("seven_day").filter(|v| v.get("resets_at").is_some_and(truthy)) {
        out.push(window_bucket(ctx, "claude-weekly", "Weekly", "Claude · Weekly (all models)", "periodic_fixed", 168.0, sd, note, last));
    }
    if !out.is_empty() || present(usage, "spend") || present(usage, "extra_usage") || present(usage, "prepaid") {
        let b = backup_bucket(ctx, usage, last);
        if !out.is_empty() || b.get("unavailable") != Some(&Value::Bool(true)) {
            out.push(b);
        }
    }
    out
}

fn unavailable(ctx: &Ctx, reason: &str, window: Option<&str>) -> Bucket {
    Spec::new("claude-usage", "anthropic", "Claude", window, "rolling_window").unavailable(ctx, reason)
}

/// `ClaudeScrapeResult`.
#[derive(Default)]
pub struct ScrapeResult {
    pub buckets: Vec<Bucket>,
    pub cached: bool,
    pub cache_reason: Option<&'static str>,
    pub fetched_at: Option<String>,
    pub retry_at: Option<String>,
}

fn has_windows(usage: &Value) -> bool {
    usage["five_hour"].get("resets_at").is_some_and(truthy) || usage["seven_day"].get("resets_at").is_some_and(truthy)
}

fn write_cache(ctx: &Ctx, c: &Value) {
    if let Err(e) = write_json_atomic(&cache_path(ctx), c, true, None, None) {
        eprintln!("[claude] failed to write usage cache: {e}");
    }
}

/// `scrapeClaudeWithMeta`.
pub async fn scrape_with_meta(ctx: &Ctx, force: bool) -> ScrapeResult {
    let min_interval = ctx.num_env("CLAUDE_MIN_FETCH_INTERVAL_MS", 5.0 * 60_000.0).max(0.0);
    let backoff = ctx.num_env("CLAUDE_RATE_LIMIT_BACKOFF_MS", 10.0 * 60_000.0).max(0.0);
    let max_age = ctx.num_env("CLAUDE_CACHE_MAX_AGE_MS", 6.0 * 3_600_000.0).max(0.0);

    let cache = read_json(&cache_path(ctx)).filter(|c| c.get("fetched_at").is_some_and(truthy));
    let now = ctx.now_ms();
    let s = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).map(str::to_string);
    let cache_usage = cache.as_ref().and_then(|c| c.get("usage")).filter(|u| truthy(u)).cloned();
    let fetched = cache.as_ref().and_then(|c| s(c, "fetched_at")).unwrap_or_default();
    let age = parse_ms(&fetched).map(|t| (now - t) as f64).unwrap_or(f64::INFINITY);
    let fresh = cache_usage.as_ref().is_some_and(has_windows) && age <= max_age;
    let cache_source = cache.as_ref().and_then(|c| s(c, "source")).unwrap_or_default();
    let cache_retry = cache.as_ref().and_then(|c| s(c, "retry_at"));
    let retry_at = cache_retry.as_deref().and_then(parse_ms);

    if cache.is_some() && retry_at.is_some_and(|r| r > now) {
        if let (true, Some(u)) = (fresh, &cache_usage) {
            return ScrapeResult {
                buckets: build_buckets(ctx, u, &cache_source, &fetched, Some(&format!("cached {} · rate limited", short_time(&fetched)))),
                cached: true,
                cache_reason: Some("backoff"),
                fetched_at: Some(fetched),
                retry_at: cache_retry,
            };
        }
        let last = cache.as_ref().and_then(|c| s(c, "last_error")).unwrap_or_else(|| "Claude usage rate limited".into());
        return ScrapeResult {
            buckets: vec![unavailable(ctx, &format!("{last} — retrying after {}", short_time(cache_retry.as_deref().unwrap_or(""))), None)],
            ..Default::default()
        };
    }

    let mut auth_problem: Option<String> = None;
    let mut oauth = match get_oauth_token(ctx, false).await {
        Ok(t) => t.filter(|t| !t.is_empty()),
        Err(e) => {
            eprintln!("[claude] OAuth unavailable: {}", e.message);
            auth_problem = Some(e.message);
            None
        }
    };
    let session_key = ctx.var_set("CLAUDE_SESSION_KEY").map(str::to_string);
    let org = read_org_uuid(ctx).filter(|o| !o.is_empty());

    if oauth.is_none() && !(session_key.is_some() && org.is_some()) {
        let reason = match (&auth_problem, &org) {
            (Some(p), _) if !p.is_empty() => p.clone(),
            (_, None) => "no Claude org UUID — log into Claude Code once, or set CLAUDE_ORG_UUID".into(),
            _ => "no Claude credential — set CLAUDE_SESSION_KEY (claude.ai cookie) or CLAUDE_CODE_OAUTH_TOKEN".into(),
        };
        return ScrapeResult { buckets: vec![unavailable(ctx, &reason, Some("plan windows"))], ..Default::default() };
    }

    let last_good = parse_ms(&fetched);
    if !force && fresh && last_good.is_some_and(|t| ((now - t) as f64) < min_interval) {
        if let Some(u) = &cache_usage {
            return ScrapeResult {
                buckets: build_buckets(ctx, u, &cache_source, &fetched, Some(&format!("cached {}", short_time(&fetched)))),
                cached: true,
                cache_reason: Some("min_interval"),
                fetched_at: Some(fetched),
                retry_at: None,
            };
        }
    }

    let attempt: Result<Option<(Value, String)>, Error> = async {
        if let Some(tok) = oauth.clone() {
            let mut usage = match fetch_oauth_usage(ctx, &tok).await {
                Ok(u) => u,
                Err(e) if matches!(e.status, Some(401) | Some(403)) && ctx.var_set("CLAUDE_CODE_OAUTH_TOKEN").is_none() => {
                    oauth = get_oauth_token(ctx, true).await?;
                    fetch_oauth_usage(ctx, oauth.as_deref().unwrap_or("null")).await?
                }
                Err(e) => return Err(e),
            };
            if let (Some(t), Some(o)) = (&oauth, &org) {
                if truthy(&usage) {
                    match fetch_oauth_prepaid(ctx, t, o).await {
                        Ok(p) => {
                            if let Value::Object(m) = &mut usage {
                                m.insert("prepaid".into(), p);
                            }
                        }
                        Err(e) => eprintln!("[claude] prepaid credits fetch failed: {}", e.message),
                    }
                }
            }
            Ok(Some((usage, "OAuth (Claude Code token)".to_string())))
        } else if let (Some(k), Some(o)) = (&session_key, &org) {
            Ok(Some((fetch_web_usage(k, o).await?, "claude.ai web session".to_string())))
        } else {
            Ok(None)
        }
    }
    .await;

    let (usage, source) = match attempt {
        Ok(Some(x)) => x,
        Ok(None) => {
            return ScrapeResult {
                buckets: vec![unavailable(ctx, "no Claude credential — set CLAUDE_SESSION_KEY (claude.ai cookie) or CLAUDE_CODE_OAUTH_TOKEN", Some("plan windows"))],
                ..Default::default()
            }
        }
        Err(err) => {
            let safe = redact(&err.message, session_key.as_deref());
            eprintln!("[claude] usage fetch failed: {safe}");
            let auth = is_auth_error(&err) || matches!(err.status, Some(401) | Some(403));
            let st = err.status;
            // ClaudeAuthError has no status: JS treats `undefined` as transient too.
            let transient = st == Some(429) || st.is_none() || st.is_some_and(|s| s >= 500);
            let friendly = if auth { Some(if is_auth_error(&err) { err.message.clone() } else { auth_problem.clone().unwrap_or_else(|| LOGIN_HINT.into()) }) } else { None };
            let next_retry = if transient {
                Some(iso(now + backoff as i64))
            } else if auth {
                Some(iso(now + 2 * 60_000))
            } else {
                cache_retry.clone()
            };
            let mut c = Map::new();
            c.insert("fetched_at".into(), json!(if fetched.is_empty() { iso(now) } else { fetched.clone() }));
            c.insert("source".into(), json!(cache.as_ref().and_then(|c| s(c, "source")).unwrap_or_default()));
            c.insert("usage".into(), cache.as_ref().and_then(|c| c.get("usage")).filter(|u| !u.is_null()).cloned().unwrap_or(Value::Null));
            if let Some(r) = &next_retry {
                c.insert("retry_at".into(), json!(r));
            }
            if let Some(f) = &friendly {
                c.insert("last_error".into(), json!(f));
            }
            write_cache(ctx, &Value::Object(c));
            if transient && fresh {
                if let Some(u) = &cache_usage {
                    return ScrapeResult {
                        buckets: build_buckets(ctx, u, &cache_source, &fetched, Some(&format!("cached {} · fetch failed", short_time(&fetched)))),
                        cached: true,
                        cache_reason: Some("fetch_failed"),
                        fetched_at: Some(fetched),
                        retry_at: next_retry,
                    };
                }
            }
            let reason = friendly.unwrap_or_else(|| format!("Claude usage fetch failed — {safe}"));
            return ScrapeResult { buckets: vec![unavailable(ctx, &reason, None)], ..Default::default() };
        }
    };

    let fetched_at = iso(now);
    write_cache(ctx, &json!({ "fetched_at": fetched_at, "source": source, "usage": usage }));
    let buckets = build_buckets(ctx, &usage, &source, &fetched_at, None);
    if buckets.is_empty() {
        return ScrapeResult { buckets: vec![unavailable(ctx, "Claude reported no plan windows for this account", Some("plan windows"))], ..Default::default() };
    }
    ScrapeResult { buckets, cached: false, cache_reason: None, fetched_at: Some(fetched_at), retry_at: None }
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    Ok(scrape_with_meta(ctx, false).await.buckets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_config_escapes() {
        assert_eq!(curl_cookie_config("a\"b\\c").unwrap(), "header = \"Cookie: sessionKey=a\\\"b\\\\c\"\n");
        assert!(curl_cookie_config("a\nb").is_err());
        assert_eq!(form(&[("a b", "x/y&z")]), "a+b=x%2Fy%26z");
    }
}
