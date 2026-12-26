//! Cursor plan usage and prepaid credits. Port of src/scraper/providers/cursor.ts.

use crate::base::{decode_jwt, js_round, jwt_exp_seconds, metered_bucket, plan_window_bucket, round_money, round_pct, strict_number, timestamp_ms_from, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use crate::providers::chatgpt::{decode_uri_component, encode_uri_component};
use llmquota_core::text::{iso, to_fixed};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

const QUOTA_TTL_MS: i64 = 120_000;
const JWT_MIN_REMAINING_MS: f64 = 300_000.0;
const EXCHANGE_URL: &str = "https://api2.cursor.sh/auth/exchange_user_api_key";
const RPC_BASE: &str = "https://api2.cursor.sh/aiserver.v1.DashboardService";
const SUMMARY_URL: &str = "https://cursor.com/api/usage-summary";

static TOKENS: Mutex<Option<HashMap<String, (String, f64)>>> = Mutex::new(None);
static QUOTA: Mutex<Option<HashMap<String, (i64, Vec<Bucket>)>>> = Mutex::new(None);

fn sha_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

fn ts(v: Option<&Value>) -> Option<f64> {
    timestamp_ms_from(v.unwrap_or(&Value::Null))
}

#[allow(clippy::too_many_arguments)]
fn plan_row(ctx: &Ctx, id: &str, label: &str, used: f64, end: Option<f64>, hours: Option<f64>, limit_label: Option<String>, notes: Option<String>) -> Bucket {
    let now = ctx.now_ms() as f64;
    plan_window_bucket(
        ctx,
        &Row {
            provider: "cursor".into(),
            model_id: id.into(),
            display_name: format!("Cursor · {label}"),
            window_label: label.into(),
            tier_type: "periodic_fixed".into(),
            used_pct: round_pct(used),
            reset_in_seconds: end.map(|e| js_round((e - now) / 1000.0).max(0.0)).unwrap_or(0.0),
            resets_at: end.map(|e| iso(e as i64)),
            reset_unknown: end.is_none(),
            limit_window_hours: hours,
            limit_label,
            last_updated: Some(iso(now as i64)),
            notes,
            ..Default::default()
        },
    )
}

fn cycle_hours(root: &Value) -> (Option<f64>, Option<f64>) {
    let (s, e) = (ts(root.get("billingCycleStart")), ts(root.get("billingCycleEnd")));
    let h = match (s, e) {
        (Some(s), Some(e)) if e > s => Some((e - s) / 3_600_000.0),
        _ => None,
    };
    (e, h)
}

/// `parseCursorPeriodUsage`.
pub fn parse_period(ctx: &Ctx, payload: &Value, unified: bool, weekly_reset: Option<f64>, plan: Option<&str>, renewal: Option<Value>) -> Vec<Bucket> {
    let Some(root) = rec(Some(payload)) else { return vec![] };
    let plan_usage = rec(root.get("planUsage"));
    let (end, hours) = cycle_hours(root);
    let notes = plan.map(|p| format!("Plan: {p}"));
    let n = |k: &str| plan_usage.and_then(|p| strict_number(p.get(k).unwrap_or(&Value::Null)));
    let mut rows = Vec::new();
    if unified {
        if let Some(pct) = n("totalPercentUsed").or_else(|| n("autoPercentUsed")) {
            let wend = weekly_reset.filter(|w| w.is_finite() && *w > 0.0);
            rows.push(plan_row(ctx, "cursor-unified-weekly", "Weekly", pct, wend, Some(168.0), None, notes.clone()));
        }
    } else if plan_usage.is_some() {
        if let Some(a) = n("autoPercentUsed") {
            rows.push(plan_row(ctx, "cursor-models-monthly", "Cursor Models", a, end, hours, None, notes.clone()));
        }
        if let Some(a) = n("apiPercentUsed") {
            rows.push(plan_row(ctx, "cursor-api-monthly", "Other Models", a, end, hours, None, notes.clone()));
        }
    }
    if let (Some(r), false) = (renewal, rows.is_empty()) {
        rows[0]["renewal"] = r;
    }
    rows
}

/// `parseCursorUsageSummary`.
pub fn parse_summary(ctx: &Ctx, summary: &Value) -> Vec<Bucket> {
    let Some(root) = rec(Some(summary)) else { return vec![] };
    let cands = [
        (rec(root.get("individualUsage")).and_then(|i| rec(i.get("overall"))), "overall"),
        (rec(root.get("teamUsage")).and_then(|t| rec(t.get("pooled"))), "pooled"),
    ];
    for (pool, label) in cands {
        let Some(pool) = pool else { continue };
        if pool.get("enabled") == Some(&Value::Bool(false)) {
            continue;
        }
        let (Some(used), Some(limit)) = (strict_number(pool.get("used").unwrap_or(&Value::Null)), strict_number(pool.get("limit").unwrap_or(&Value::Null))) else { continue };
        if limit <= 0.0 {
            continue;
        }
        let (end, hours) = cycle_hours(root);
        let mut row = plan_row(
            ctx,
            "cursor-models-monthly",
            "Cursor Models",
            (used / limit) * 100.0,
            end,
            hours,
            Some(format!("${} of ${}", to_fixed(used / 100.0, 2), to_fixed(limit / 100.0, 2))),
            Some(format!("Enterprise {label} allowance")),
        );
        if let Some(e) = end {
            row["renewal"] = json!({ "at": iso(e as i64), "cycle": "monthly", "source": "provider_api" });
        }
        return vec![row];
    }
    vec![]
}

fn session_cookie(raw: &str) -> Option<String> {
    let mut value = raw.trim().to_string();
    if value.is_empty() {
        return None;
    }
    if value.contains('=') {
        let pair = value.split(';').map(str::trim).find(|s| s.starts_with("WorkosCursorSessionToken="))?.to_string();
        value = pair["WorkosCursorSessionToken=".len()..].trim().to_string();
    } else if value.contains(';') {
        return None;
    }
    if value.is_empty() {
        return None;
    }
    let decoded = decode_uri_component(&value).unwrap_or(value);
    Some(format!("WorkosCursorSessionToken={}", encode_uri_component(&decoded)))
}

fn derived_cookie(token: &str) -> Option<String> {
    let sub = decode_jwt(token).and_then(|c| c.get("sub").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
    let user = sub.split('|').map(str::trim).filter(|s| !s.is_empty()).last()?.to_string();
    Some(format!("WorkosCursorSessionToken={}", encode_uri_component(&format!("{user}::{token}"))))
}

fn error_reason(e: &Error, secrets: &[String]) -> String {
    if e.http {
        let st = e.status.unwrap_or(0);
        return match st {
            429 => match e.retry_after {
                Some(r) => format!("Cursor rate limited the request (HTTP 429) — retry after {r}s"),
                None => "Cursor rate limited the request (HTTP 429)".into(),
            },
            401 | 403 => format!("Cursor authentication failed (HTTP {st}) — use a User API key (crsr_…, not an Admin key) in CURSOR_API_KEY or refresh CURSOR_COOKIE"),
            300..=399 => format!("Cursor returned an unexpected redirect (HTTP {st}) — refused to follow"),
            _ => format!("Cursor request failed (HTTP {st})"),
        };
    }
    let mut safe = e.message.clone();
    let mut sorted: Vec<&String> = secrets.iter().collect();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for s in sorted.into_iter().filter(|s| !s.is_empty()) {
        safe = safe.split(s.as_str()).collect::<Vec<_>>().join("<redacted>");
    }
    let re = |p: &str| regex_lite::Regex::new(p).unwrap();
    safe = re(r"(?i)Bearer\s+[A-Za-z0-9._~+/=-]+").replace_all(&safe, "Bearer <redacted>").into_owned();
    safe = re(r"(?i)sessionKey=[^\s;&]+").replace_all(&safe, "sessionKey=<redacted>").into_owned();
    safe = re(r"(?i)Cookie:[^\r\n]*").replace_all(&safe, "Cookie: <redacted>").into_owned();
    let head: String = safe.chars().take(180).collect();
    format!("Cursor scrape failed: {head}")
}

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("cursor-usage", "cursor", "Cursor", Some("Usage"), "periodic_fixed").unavailable(ctx, reason)]
}

async fn post_meta(ctx: &Ctx, url: &str, headers: &[(&str, String)]) -> Result<Value, Error> {
    let mut req = Request::post(url, Body::Text("{}".into())).manual();
    for (k, v) in headers {
        req = req.header(k, v.clone());
    }
    req.timeout_ms = ctx.http.timeout_ms();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

async fn summary(ctx: &Ctx, cookie: &str) -> Result<Value, Error> {
    let mut req = Request::get(SUMMARY_URL).header("Cookie", cookie).header("Accept", "application/json").manual();
    req.timeout_ms = ctx.http.timeout_ms();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let mut secrets: Vec<String> = Vec::new();
    match run(ctx, &mut secrets).await {
        Ok(b) => Ok(b),
        Err(e) => Ok(placeholder(ctx, &error_reason(&e, &secrets))),
    }
}

async fn run(ctx: &Ctx, secrets: &mut Vec<String>) -> Result<Vec<Bucket>, Error> {
    let opt = |k: &str| ctx.var(k).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let (api_key, cookie_raw, team) = (opt("CURSOR_API_KEY"), opt("CURSOR_COOKIE"), opt("CURSOR_TEAM_ID"));
    if api_key.is_none() && cookie_raw.is_none() {
        return Ok(placeholder(ctx, "Set CURSOR_API_KEY (User API key crsr_… from https://cursor.com/dashboard/api) or CURSOR_COOKIE in .env"));
    }
    let identity = sha_hex(api_key.as_deref().or(cookie_raw.as_deref()).unwrap_or(""));
    let cache_key = format!("{}:{identity}:{}", if api_key.is_some() { "key" } else { "cookie" }, team.clone().unwrap_or_default());
    let now = ctx.now_ms();
    if let Some((at, b)) = QUOTA.lock().unwrap().get_or_insert_with(HashMap::new).get(&cache_key).cloned() {
        if now - at >= 0 && now - at < QUOTA_TTL_MS {
            return Ok(b);
        }
    }
    if let Some(k) = &api_key {
        secrets.push(k.clone());
    }
    if let Some(c) = &cookie_raw {
        secrets.push(c.clone());
        if let Some(n) = session_cookie(c) {
            secrets.push(n);
        }
    }

    if let Some(key) = api_key {
        let key_hash = sha_hex(&key);
        let rpc_headers = |bearer: &str| {
            let mut h = vec![("Authorization", format!("Bearer {bearer}")), ("Content-Type", "application/json".to_string()), ("Connect-Protocol-Version", "1".to_string())];
            if let Some(t) = &team {
                h.push(("x-cursor-team-id", t.clone()));
            }
            h
        };
        let access = |force: bool| {
            let key = key.clone();
            let key_hash = key_hash.clone();
            async move {
                let hit = TOKENS.lock().unwrap().get_or_insert_with(HashMap::new).get(&key_hash).cloned();
                if let (false, Some((t, exp))) = (force, hit) {
                    if exp - ctx.now_ms() as f64 >= JWT_MIN_REMAINING_MS {
                        return Ok::<String, Error>(t);
                    }
                }
                let body = post_meta(ctx, EXCHANGE_URL, &[("Authorization", format!("Bearer {key}")), ("Content-Type", "application/json".into())]).await?;
                let token = rec(Some(&body)).and_then(|b| b.get("accessToken")).and_then(Value::as_str).unwrap_or("").to_string();
                if token.is_empty() {
                    return Err(Error::msg("Cursor token exchange returned no accessToken"));
                }
                let exp = jwt_exp_seconds(&token).map(|e| e * 1000.0).unwrap_or(ctx.now_ms() as f64 + 3_600_000.0);
                TOKENS.lock().unwrap().get_or_insert_with(HashMap::new).insert(key_hash, (token.clone(), exp));
                Ok(token)
            }
        };
        let rpc = |path: &'static str, bearer: String| {
            let h = rpc_headers(&bearer);
            async move { post_meta(ctx, &format!("{RPC_BASE}/{path}"), &h).await }
        };
        let first = access(false).await?;
        secrets.push(first.clone());
        let (period, bearer) = match rpc("GetCurrentPeriodUsage", first.clone()).await {
            Ok(d) => (d, first),
            Err(e) if e.http && e.status == Some(401) => {
                let b = access(true).await?;
                secrets.push(b.clone());
                (rpc("GetCurrentPeriodUsage", b.clone()).await?, b)
            }
            Err(e) => return Err(e),
        };
        let plan_data = rpc("GetPlanInfo", bearer.clone()).await.ok();
        let complat = rpc("GetComplatCreditBalance", bearer.clone()).await.ok();
        let plan_root = rec(plan_data.as_ref());
        let plan_info = plan_root.and_then(|p| rec(p.get("planInfo")));
        let plan_name = plan_info.and_then(|p| p.get("planName")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let membership = plan_info.and_then(|p| p.get("membershipType")).and_then(Value::as_str).or_else(|| plan_root.and_then(|p| p.get("membershipType")).and_then(Value::as_str));
        let period_field = plan_info.and_then(|p| p.get("includedUsagePeriod"));
        let unified = plan_info.and_then(|p| p.get("isMerged")) == Some(&Value::Bool(true))
            || period_field.and_then(Value::as_str) == Some("INCLUDED_USAGE_PERIOD_WEEKLY")
            || period_field.and_then(Value::as_f64) == Some(2.0)
            || membership.is_some_and(|m| ["plus", "premium", "super", "unified_ultra"].contains(&m) || m.starts_with("unified_"));
        let weekly = plan_info.and_then(|p| ts(p.get("includedUsageResetsAt")));
        let billing_end = rec(Some(&period)).and_then(|p| ts(p.get("billingCycleEnd")));
        let renewal = billing_end.map(|e| {
            let mut m = Map::new();
            m.insert("at".into(), json!(iso(e as i64)));
            m.insert("cycle".into(), json!("monthly"));
            if let Some(p) = &plan_name {
                m.insert("plan".into(), json!(p));
            }
            m.insert("source".into(), json!("provider_api"));
            Value::Object(m)
        });
        let mut rows = parse_period(ctx, &period, unified, weekly, plan_name.as_deref(), renewal);
        if rows.is_empty() {
            if let Some(dc) = derived_cookie(&bearer) {
                secrets.push(dc.clone());
                rows = summary(ctx, &dc).await.map(|s| parse_summary(ctx, &s)).unwrap_or_default();
            }
        }
        if rows.is_empty() {
            return Ok(placeholder(ctx, "Cursor reported no plan usage percent fields and no usage-summary allowance — check plan support or credentials"));
        }
        let credits = rec(complat.as_ref()).and_then(|c| strict_number(c.get("usdRemainingCents").unwrap_or(&Value::Null))).filter(|c| *c > 0.0).map(|c| round_money(c / 100.0, 4));
        if let Some(c) = credits {
            rows.push(metered_bucket(
                ctx,
                &Row {
                    provider: "cursor".into(),
                    model_id: "cursor-credits".into(),
                    display_name: "Cursor · Prepaid credits".into(),
                    window_label: "Prepaid credits".into(),
                    balance_usd: Some(c),
                    backup_enabled: Some(true),
                    limit_label: Some(format!("${} remaining", to_fixed(c, 2))),
                    last_updated: Some(ctx.now_iso()),
                    notes: Some("Cursor prepaid credit balance".into()),
                    ..Default::default()
                },
            ));
        }
        QUOTA.lock().unwrap().get_or_insert_with(HashMap::new).insert(cache_key, (ctx.now_ms(), rows.clone()));
        return Ok(rows);
    }

    let Some(cookie) = session_cookie(cookie_raw.as_deref().unwrap_or("")) else {
        return Ok(placeholder(ctx, "CURSOR_COOKIE is invalid — paste the WorkosCursorSessionToken cookie value or full Cookie header"));
    };
    let rows = parse_summary(ctx, &summary(ctx, &cookie).await?);
    if rows.is_empty() {
        return Ok(placeholder(ctx, "Cursor usage-summary returned no overall or pooled allowance for this cookie session"));
    }
    QUOTA.lock().unwrap().get_or_insert_with(HashMap::new).insert(cache_key, (ctx.now_ms(), rows.clone()));
    Ok(rows)
}
