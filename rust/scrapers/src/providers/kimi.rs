//! Kimi Code plan windows, booster wallet and monthly quota.
//! Port of src/scraper/providers/kimi.ts.

use crate::base::{decode_jwt, js_number, js_round, jwt_exp_seconds, locale_fixed, metered_bucket, num, parse_numeric, plan_window_bucket, reset_seconds_from, round_pct, Bucket, ResetInput, Row, Spec};
use crate::credentials::{read_json, refresh_oauth_token, with_file_lock, write_json_atomic, OauthRefresh};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use crate::providers::claude::{form, js_string, truthy};
use llmquota_core::json::number;
use llmquota_core::text::iso;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;

const OAUTH_CLIENT_ID: &str = "17e5f671-d194-4dfb-9706-5516cb48c098";
const REFRESH_SKEW_MS: f64 = 2.0 * 60_000.0;
const LOGIN_HINT: &str = "Kimi login expired — run `kimi` and /login once";
const WALLET_UNITS_PER_USD: f64 = 100_000_000.0;

static WEB_CRED_CACHE: Mutex<Option<Value>> = Mutex::new(None);

fn trim_slashes(s: &str) -> String {
    s.trim_end_matches('/').to_string()
}
fn oauth_token_url(ctx: &Ctx) -> String {
    let host = ctx.var("KIMI_CODE_OAUTH_HOST").or(ctx.var("KIMI_OAUTH_HOST")).unwrap_or("https://auth.kimi.com");
    format!("{}/api/oauth/token", trim_slashes(host))
}
fn web_stats_url(ctx: &Ctx) -> String {
    format!("{}/apiv2/kimi.gateway.membership.v2.MembershipService/GetSubscriptionStats", trim_slashes(ctx.var("KIMI_WEB_HOST").unwrap_or("https://www.kimi.ai")))
}
fn web_refresh_url(ctx: &Ctx) -> String {
    format!("{}/api/account.gateway.v1.AuthService/RefreshToken", trim_slashes(ctx.var("KIMI_WEB_AUTH_HOST").unwrap_or("https://auth.kimi.com")))
}

fn wallet_usd(v: Option<&Value>) -> Option<f64> {
    let n = js_num(v)?;
    Some(js_round((n / WALLET_UNITS_PER_USD) * 100.0) / 100.0)
}
fn cents_usd(v: Option<&Value>) -> Option<f64> {
    js_num(v).map(|n| js_round(n) / 100.0)
}
/// `Number(v)` with `Number.isFinite` (undefined → NaN → None).
fn js_num(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => js_number(s),
        Value::Null => Some(0.0),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
    .filter(|f| f.is_finite())
}

fn current_period(ctx: &Ctx) -> String {
    let d = jiff::Timestamp::from_millisecond(ctx.now_ms()).unwrap_or_default().to_zoned(jiff::tz::TimeZone::UTC);
    format!("{}-{:02}", d.year(), d.month())
}

fn raw_pct(w: &Value) -> f64 {
    let limit = parse_numeric(w.get("limit").unwrap_or(&Value::Null)).unwrap_or(0.0);
    let used = parse_numeric(w.get("used").unwrap_or(&Value::Null)).unwrap_or(0.0);
    if limit <= 0.0 { 0.0 } else { round_pct((used / limit) * 100.0) }
}
fn ratio_pct(r: f64) -> f64 {
    round_pct(r * 100.0)
}

#[allow(clippy::too_many_arguments)]
fn bucket(ctx: &Ctx, id: &str, label: &str, display: &str, tier: &str, hours: f64, used: f64, reset: Option<&str>, limit_label: &str) -> Bucket {
    let (secs, at) = reset_seconds_from(ctx.now_ms(), ResetInput { iso: reset, ..Default::default() });
    plan_window_bucket(
        ctx,
        &Row {
            provider: "moonshot".into(),
            model_id: id.into(),
            display_name: display.into(),
            window_label: label.into(),
            tier_type: tier.into(),
            used_pct: used,
            reset_in_seconds: secs,
            limit_window_hours: Some(hours),
            resets_at: at,
            limit_label: Some(limit_label.into()),
            notes: Some(limit_label.into()),
            ..Default::default()
        },
    )
}

// ---------------------------------------------------------------- web session

fn web_cred_paths(ctx: &Ctx) -> Vec<PathBuf> {
    if let Some(p) = ctx.var_set("KIMI_WEB_CREDENTIALS_PATH") {
        return vec![p.into()];
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(h) = ctx.var_set("KIMI_CODE_HOME") {
        dirs.push(h.into());
    }
    dirs.push(ctx.home.join(".kimi-code"));
    dirs.push(ctx.home.join(".kimi"));
    dirs.into_iter().map(|d| d.join("credentials").join("kimi-web.json")).collect()
}

fn has_token(d: &Value) -> bool {
    d.get("access_token").is_some_and(truthy) || d.get("refresh_token").is_some_and(truthy)
}

fn read_web_cred(ctx: &Ctx) -> Option<(Value, PathBuf)> {
    web_cred_paths(ctx).into_iter().find_map(|f| read_json(&f).filter(|d| truthy(d) && has_token(d)).map(|d| (d, f)))
}

fn web_access_fresh(ctx: &Ctx, c: &Value) -> bool {
    let Some(tok) = c.get("access_token").filter(|t| truthy(t)).map(js_string) else { return false };
    let exp = c.get("expires_at").filter(|v| !v.is_null()).and_then(Value::as_f64).or_else(|| jwt_exp_seconds(&tok));
    exp.is_some_and(|e| e * 1000.0 - 60_000.0 > ctx.now_ms() as f64)
}

fn looks_like_refresh(token: &str) -> bool {
    let Some(c) = decode_jwt(token) else { return false };
    match (c.get("iat").and_then(Value::as_f64), c.get("exp").and_then(Value::as_f64)) {
        (Some(i), Some(e)) => e - i > 86_400.0,
        _ => false,
    }
}

fn env_web_token(ctx: &Ctx) -> Option<String> {
    ctx.var("KIMI_WEB_TOKEN").or(ctx.var("KIMI_WEB_REFRESH_TOKEN")).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)
}

async fn post_web_refresh(ctx: &Ctx, refresh: &str) -> Result<Value, Error> {
    let url = web_refresh_url(ctx);
    let body = llmquota_core::json::stringify(&json!({ "refresh_token": refresh }));
    let req = Request::post(&url, Body::Text(body))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("x-msh-platform", "web");
    let res = ctx.http.fetch(&Request { timeout_ms: 15_000, ..req }).await?;
    if !res.ok() {
        return Err(Error::http(res.status, &url, &res.text, None));
    }
    let b = llmquota_core::jsparse::parse(&res.text).map_err(Error::msg)?;
    let nn = |k: &str| b.get(k).filter(|v| !v.is_null()).cloned();
    let access = nn("accessToken").or_else(|| nn("access_token")).filter(truthy).ok_or_else(|| Error::msg("Kimi web token refresh returned no access token"))?;
    let refresh_next = nn("refreshToken").or_else(|| nn("refresh_token")).unwrap_or_else(|| json!(refresh));
    let a = js_string(&access);
    let exp = jwt_exp_seconds(&a).map(num).unwrap_or_else(|| json!((ctx.now_ms() / 1000) + 900));
    Ok(json!({ "access_token": access, "refresh_token": refresh_next, "expires_at": exp }))
}

async fn refresh_web(ctx: &Ctx, refresh: &str, file: Option<&PathBuf>) -> Result<Value, Error> {
    let Some(file) = file else {
        let next = post_web_refresh(ctx, refresh).await?;
        *WEB_CRED_CACHE.lock().unwrap() = Some(next.clone());
        return Ok(next);
    };
    let lock = ctx.lock_path("kimi-web-refresh.lock");
    with_file_lock(&lock, "timed out waiting for Kimi web token refresh lock", || async {
        let current = read_web_cred(ctx);
        if let Some((c, _)) = &current {
            if web_access_fresh(ctx, c) {
                *WEB_CRED_CACHE.lock().unwrap() = Some(c.clone());
                return Ok(c.clone());
            }
        }
        let rt = current.as_ref().and_then(|(c, _)| c.get("refresh_token").filter(|v| !v.is_null()).map(js_string)).unwrap_or_else(|| refresh.to_string());
        let next = post_web_refresh(ctx, &rt).await?;
        write_json_atomic(file, &next, true, Some(0o600), None).map_err(|e| Error::msg(e.to_string()))?;
        *WEB_CRED_CACHE.lock().unwrap() = Some(next.clone());
        Ok(next)
    })
    .await
}

async fn web_access_token(ctx: &Ctx, force: bool) -> Result<String, Error> {
    if !force {
        let cached = WEB_CRED_CACHE.lock().unwrap().clone();
        if let Some(c) = cached.filter(|c| web_access_fresh(ctx, c)) {
            return Ok(js_string(&c["access_token"]));
        }
    }
    let env_token = env_web_token(ctx);
    let stored = read_web_cred(ctx);
    if !force {
        if let Some((c, _)) = stored.as_ref().filter(|(c, _)| web_access_fresh(ctx, c)) {
            *WEB_CRED_CACHE.lock().unwrap() = Some(c.clone());
            return Ok(js_string(&c["access_token"]));
        }
    }
    let stored_refresh = stored.as_ref().and_then(|(c, _)| c.get("refresh_token").filter(|v| !v.is_null()).map(js_string));
    let env_refresh = env_token.clone().filter(|t| looks_like_refresh(t));
    if let Some(rt) = stored_refresh.or(env_refresh) {
        let next = refresh_web(ctx, &rt, stored.as_ref().map(|(_, f)| f)).await?;
        return Ok(js_string(&next["access_token"]));
    }
    if let Some(t) = env_token {
        return Ok(t);
    }
    Err(Error::msg("no Kimi web session token — set KIMI_WEB_TOKEN (refresh_token from kimi.ai localStorage) or write ~/.kimi/credentials/kimi-web.json"))
}

async fn web_stats(ctx: &Ctx, token: &str) -> Result<Value, Error> {
    let req = Request::post(web_stats_url(ctx), Body::Text("{}".into()))
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("x-msh-platform", "web");
    ctx.http.json(req).await
}

async fn web_monthly(ctx: &Ctx) -> Result<(f64, Option<String>, Option<f64>), Error> {
    let token = web_access_token(ctx, false).await?;
    let stats = match web_stats(ctx, &token).await {
        Ok(s) => s,
        Err(e) if e.http && e.status == Some(401) => {
            let t = web_access_token(ctx, true).await?;
            web_stats(ctx, &t).await?
        }
        Err(e) => return Err(e),
    };
    let nn = |v: &Value, k: &str| v.get(k).filter(|x| !x.is_null()).cloned();
    let bal = nn(&stats, "subscriptionBalance").or_else(|| nn(&stats, "subscription_balance")).filter(truthy).ok_or_else(|| Error::msg("Kimi web stats returned no subscription balance"))?;
    let ratio = parse_numeric(&nn(&bal, "amountUsedRatio").or_else(|| nn(&bal, "amount_used_ratio")).unwrap_or(Value::Null)).unwrap_or(0.0);
    let code = parse_numeric(&nn(&bal, "kimiCodeUsedRatio").or_else(|| nn(&bal, "kimi_code_used_ratio")).unwrap_or(Value::Null));
    let notice = stats.get("notice").cloned().unwrap_or(Value::Null);
    let reset = nn(&bal, "expireTime")
        .or_else(|| nn(&bal, "expire_time"))
        .or_else(|| bal.get("upcomingExpiration").and_then(|u| nn(u, "timestamp")))
        .or_else(|| bal.get("upcoming_expiration").and_then(|u| nn(u, "timestamp")))
        .or_else(|| nn(&notice, "resetTime"))
        .or_else(|| nn(&notice, "reset_time"))
        .and_then(|v| v.as_str().map(str::to_string));
    Ok((ratio_pct(ratio), reset, code.map(ratio_pct)))
}

// ---------------------------------------------------------------- OAuth (Kimi Code)

fn cred_paths(ctx: &Ctx) -> Vec<PathBuf> {
    if let Some(p) = ctx.var_set("KIMI_CREDENTIALS_PATH") {
        return vec![p.into()];
    }
    let mut v = Vec::new();
    if let Some(h) = ctx.var_set("KIMI_CODE_HOME") {
        v.push(PathBuf::from(h).join("credentials").join("kimi-code.json"));
    }
    v.push(ctx.home.join(".kimi-code").join("credentials").join("kimi-code.json"));
    v.push(ctx.home.join(".kimi").join("credentials").join("kimi-code.json"));
    v
}

fn read_cred(ctx: &Ctx) -> Option<(PathBuf, Value)> {
    cred_paths(ctx).into_iter().find_map(|f| read_json(&f).filter(|d| truthy(d) && has_token(d)).map(|d| (f, d)))
}

struct Refresh<'a>(&'a Ctx);

impl OauthRefresh for Refresh<'_> {
    type Cred = (PathBuf, Value);
    fn read(&self) -> Option<Self::Cred> {
        read_cred(self.0)
    }
    fn write(&self, c: &Self::Cred) -> Result<(), Error> {
        write_json_atomic(&c.0, &c.1, true, Some(0o600), None).map_err(|e| Error::msg(e.to_string()))
    }
    fn build_form(&self, c: &Self::Cred) -> String {
        form(&[("client_id", OAUTH_CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", c.1["refresh_token"].as_str().unwrap_or(""))])
    }
    async fn post_form(&self, f: String) -> Result<(u16, String), Error> {
        let req = Request::post(oauth_token_url(self.0), Body::Text(f))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Accept", "application/json");
        let res = self.0.http.fetch(&Request { timeout_ms: 15_000, ..req }).await?;
        Ok((res.status, res.text))
    }
    fn is_fresh(&self, c: &Self::Cred) -> bool {
        c.1.get("access_token").is_some_and(truthy)
            && match c.1.get("expires_at") {
                None => true,
                Some(e) => e.as_f64().unwrap_or(f64::NAN) * 1000.0 - REFRESH_SKEW_MS > self.0.now_ms() as f64,
            }
    }
    fn access_token(&self, c: &Self::Cred) -> Option<String> {
        c.1.get("access_token").filter(|v| !v.is_null()).map(js_string)
    }
    fn refresh_token(&self, c: &Self::Cred) -> Option<String> {
        c.1.get("refresh_token").filter(|v| !v.is_null()).map(js_string)
    }
    fn lock_path(&self) -> PathBuf {
        self.0.lock_path("kimi-refresh.lock")
    }
    fn lock_timeout_message(&self) -> &'static str {
        "timed out waiting for Kimi token refresh lock"
    }
    fn no_refresh_token_error(&self) -> Error {
        Error::msg(format!("{LOGIN_HINT} (no refresh token stored)"))
    }
    fn rejected_error(&self, status: u16) -> Error {
        Error::msg(format!("{LOGIN_HINT} (refresh rejected, HTTP {status})"))
    }
    fn http_error(&self, status: u16) -> Error {
        Error::msg(format!("Kimi token refresh failed: HTTP {status}"))
    }
    fn apply_response(&self, c: &Self::Cred, body: &str) -> Result<Self::Cred, Error> {
        let tok = llmquota_core::jsparse::parse(body).map_err(Error::msg)?;
        let access = tok.get("access_token").filter(|v| truthy(v)).cloned().ok_or_else(|| Error::msg("Kimi token refresh returned no access_token"))?;
        let mut d = c.1.as_object().cloned().unwrap_or_default();
        d.insert("access_token".into(), access);
        match tok.get("refresh_token").filter(|v| !v.is_null()).cloned().or_else(|| c.1.get("refresh_token").cloned()) {
            Some(r) => d.insert("refresh_token".into(), r),
            None => d.remove("refresh_token"),
        };
        let nn = |v: &Value, k: &str| v.get(k).filter(|x| !x.is_null()).and_then(Value::as_f64);
        let expires_in = nn(&tok, "expires_in").or_else(|| nn(&c.1, "expires_in")).unwrap_or(900.0);
        d.insert("expires_at".into(), num(self.0.now_ms() as f64 / 1000.0 + expires_in));
        for k in ["scope", "token_type", "expires_in"] {
            if let Some(v) = tok.get(k) {
                d.insert(k.into(), v.clone());
            }
        }
        Ok((c.0.clone(), Value::Object(d)))
    }
    fn log_tag(&self) -> &'static str {
        "kimi"
    }
    fn expiry_log(&self, c: &Self::Cred) -> String {
        iso((c.1["expires_at"].as_f64().unwrap_or(0.0) * 1000.0) as i64)
    }
}

async fn access_token(ctx: &Ctx, force: bool) -> Result<String, Error> {
    match refresh_oauth_token(&Refresh(ctx), force).await? {
        Some(t) => Ok(t),
        None => Err(Error::msg("no Kimi Code credential file found (run `kimi` to log in)")),
    }
}

fn fail(ctx: &Ctx, reason: &str) -> Bucket {
    Spec::new("kimi-usage", "moonshot", "Kimi", Some("plan windows"), "rolling_window").unavailable(ctx, reason)
}

fn unavailable_for(ctx: &Ctx, e: &Error) -> Bucket {
    let no_keys = ctx.var_set("KIMI_API_KEY").is_none() && ctx.var_set("MOONSHOT_API_KEY").is_none();
    let reason = if e.http && e.status == Some(401) && no_keys {
        "Kimi OAuth token rejected — is the Kimi Code login still valid?".to_string()
    } else if e.http && e.status == Some(401) {
        "Kimi Code key rejected (need a Kimi Code key, sk-kimi-…)".to_string()
    } else {
        format!("Kimi usage fetch failed — {}", e.message)
    };
    eprintln!("[kimi] {reason}");
    fail(ctx, &reason)
}

async fn fetch_usage(ctx: &Ctx, key: &str) -> Result<Value, Error> {
    let endpoint = ctx.var("KIMI_USAGE_ENDPOINT").unwrap_or("https://api.kimi.com/coding/v1/usages").to_string();
    ctx.http.json(Request::get(endpoint).header("Authorization", format!("Bearer {key}"))).await
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let mut key = ctx.var("KIMI_API_KEY").or(ctx.var("MOONSHOT_API_KEY")).unwrap_or("").to_string();
    let mut oauth = false;
    if key.is_empty() {
        if read_cred(ctx).is_none() {
            return Ok(vec![fail(ctx, "no KIMI_API_KEY set and no Kimi Code credential file found (run `kimi` to log in)")]);
        }
        oauth = true;
        match access_token(ctx, false).await {
            Ok(t) => key = t,
            Err(e) => {
                eprintln!("[kimi] {}", e.message);
                return Ok(vec![fail(ctx, &e.message)]);
            }
        }
    }
    let data = match fetch_usage(ctx, &key).await {
        Ok(d) => d,
        Err(e) if oauth && e.http && e.status == Some(401) => {
            let retry = async {
                let k = access_token(ctx, true).await?;
                fetch_usage(ctx, &k).await
            }
            .await;
            match retry {
                Ok(d) => d,
                Err(e2) => return Ok(vec![unavailable_for(ctx, &e2)]),
            }
        }
        Err(e) => return Ok(vec![unavailable_for(ctx, &e)]),
    };

    let mut out = Vec::new();
    let u = data.get("usages").cloned().unwrap_or(Value::Null);
    let win = |k: &str| u.get(k).filter(|w| truthy(w)).cloned();
    let ratio = |w: &Value| w.get("used_ratio").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let reset = |w: &Value, k: &str| w.get(k).and_then(Value::as_str).map(str::to_string);
    if let Some(w) = win("limit_5h") {
        out.push(bucket(ctx, "kimi-5h", "5h session", "Moonshot · 5-hour session", "rolling_window", 5.0, ratio_pct(ratio(&w)), reset(&w, "reset_time").as_deref(), "Code Plan"));
    }
    if let Some(w) = win("limit_7d") {
        out.push(bucket(ctx, "kimi-weekly", "Weekly", "Moonshot · Weekly", "periodic_fixed", 168.0, ratio_pct(ratio(&w)), reset(&w, "reset_time").as_deref(), "Code Plan"));
    }
    let monthly = u.get("limit_month_total").filter(|v| !v.is_null()).or_else(|| u.get("limit_month_code").filter(|v| !v.is_null())).filter(|v| truthy(v)).cloned();
    let mut monthly_reported = false;
    if let Some(w) = monthly {
        out.push(bucket(ctx, "kimi-monthly", "Monthly", "Moonshot · Monthly", "periodic_fixed", 720.0, ratio_pct(ratio(&w)), reset(&w, "reset_time").as_deref(), "Code Plan"));
        monthly_reported = true;
    }

    let wallet = data.get("booster_wallet").cloned().unwrap_or(Value::Null);
    let wb = wallet.get("balance").cloned().unwrap_or(Value::Null);
    if wb.get("unit").and_then(Value::as_str) == Some("UNIT_CURRENCY") && (wb.get("amountLeft").is_some() || wb.get("amount").is_some()) {
        let left_units = wallet_usd(wb.get("amountLeft"));
        let reserved = wallet_usd(wb.get("amount"));
        let used = cents_usd(wallet.get("monthlyUsed").and_then(|m| m.get("priceInCents")));
        let bonus = cents_usd(wallet.get("grantMoneyLeft").and_then(|m| m.get("priceInCents")));
        let wallet_usd_v = if wb.get("amountLeft").is_none() { Some(0.0) } else { left_units };
        let left = match (wallet_usd_v, bonus) {
            (Some(w), Some(b)) => Some(js_round((w + b) * 100.0) / 100.0),
            (w, _) => w,
        };
        let mut details: Vec<String> = Vec::new();
        if let Some(r) = reserved {
            details.push(format!("${} reserved", locale_fixed(r, 2)));
        }
        if wb.get("amountLeft").is_none() {
            details.push("booster used up".into());
        }
        if let Some(b) = bonus.filter(|b| *b != 0.0) {
            details.push(format!("incl. ${} bonus", locale_fixed(b, 2)));
        }
        if let Some(m) = used {
            details.push(format!("${} used {}", locale_fixed(m, 2), current_period(ctx)));
        }
        if let Some(l) = left {
            out.push(metered_bucket(
                ctx,
                &Row {
                    model_id: "kimi-backup".into(),
                    provider: "moonshot".into(),
                    display_name: "Kimi · Booster wallet (backup)".into(),
                    window_label: "backup balance".into(),
                    balance_usd: Some(l),
                    backup_enabled: Some(true),
                    limit_label: Some(details.join(" · ")),
                    notes: Some("Kimi backup balance (used after the plan quota)".into()),
                    ..Default::default()
                },
            ));
        }
    }

    if out.is_empty() {
        let short = data.get("limits").and_then(Value::as_array).and_then(|l| l.first()).cloned().unwrap_or(Value::Null);
        if let Some(detail) = short.get("detail").filter(|d| truthy(d)) {
            let mins = short.get("window").and_then(|w| w.get("duration")).filter(|v| !v.is_null()).and_then(Value::as_f64).unwrap_or(300.0);
            out.push(bucket(ctx, "kimi-5h", "5h session", "Moonshot · 5-hour session", "rolling_window", js_round((mins / 60.0) * 10.0) / 10.0, raw_pct(detail), reset(detail, "resetTime").as_deref(), "Code Plan"));
        }
        if let Some(usage) = data.get("usage").filter(|d| truthy(d)) {
            out.push(bucket(ctx, "kimi-weekly", "Weekly", "Moonshot · Weekly", "periodic_fixed", 168.0, raw_pct(usage), reset(usage, "resetTime").as_deref(), "Code Plan"));
        }
    }

    if !monthly_reported {
        match web_monthly(ctx).await {
            Ok((pct, reset_iso, code)) => {
                let label = match code {
                    Some(c) => format!("Code Plan · Code {}%", number(c)),
                    None => "Code Plan".into(),
                };
                out.push(bucket(ctx, "kimi-monthly", "Monthly", "Moonshot · Monthly", "periodic_fixed", 720.0, pct, reset_iso.as_deref(), &label));
            }
            Err(e) => {
                let reason = format!("Kimi monthly quota unavailable — {}", e.message);
                eprintln!("[kimi] {reason}");
                if !out.is_empty() {
                    let spec = Spec { limit_label: Some("Code Plan".into()), ..Spec::new("kimi-monthly", "moonshot", "Moonshot · Monthly", Some("Monthly"), "periodic_fixed") };
                    out.push(spec.unavailable(ctx, &reason));
                }
            }
        }
    }
    if out.is_empty() {
        return Ok(vec![fail(ctx, "Kimi returned no usage windows for this account")]);
    }
    Ok(out)
}
