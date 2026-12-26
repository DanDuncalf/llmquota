//! Gemini App consumer usage pools (web cookie). Port of src/scraper/providers/gemini-app.ts.

use crate::base::{js_round, plan_window_bucket, round_pct, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{parse_retry_after, Error, Request};
use crate::providers::claude::form;
use llmquota_core::text::{iso, parse_ms};
use serde_json::{json, Value};

const SHAPE: &str = "Gemini App response is not valid usage JSON or expected shape changed";
const TARGETS: &[(&str, &str, &str, &str, f64)] = &[
    ("gemini-app-5h", "GXU_FIVE_HOURLY", "5h session", "rolling_window", 5.0),
    ("gemini-app-weekly", "GXU_WEEKLY", "Weekly", "periodic_fixed", 168.0),
];

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

fn unavailable(ctx: &Ctx, reason: &str, id: &str, label: &str, tier: &str) -> Bucket {
    Spec::new(id, "gemini-app", "Gemini App", Some(label), tier).unavailable(ctx, reason)
}

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![unavailable(ctx, reason, "gemini-app-usage", "Usage", "periodic_fixed")]
}

/// `buildGeminiUsageUrl`.
pub fn usage_url(idx: u64) -> String {
    let base = if idx > 0 { format!("https://gemini.google.com/u/{idx}") } else { "https://gemini.google.com".into() };
    let vars = llmquota_core::json::stringify(&json!({
        "g1Request": { "entrypoints": ["GEMINI_USAGE_SETTINGS_UPGRADE_BANNER"] },
        "workspaceRequest": { "recommendationsForSurfaceRequests": [] },
        "includeUsageLimits": true,
    }));
    let qs = form(&[("query_signature", "2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg="), ("variables", &vars)]);
    format!("{base}/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery?{qs}")
}

/// `parseGeminiUsageGraphql`.
pub fn parse(ctx: &Ctx, text: &str) -> Vec<Bucket> {
    let trimmed = text.trim_start();
    let body = match trimmed.strip_prefix(")]}'") {
        Some(rest) => rest.trim(),
        None => trimmed,
    };
    let Ok(parsed) = llmquota_core::jsparse::parse(body) else { return placeholder(ctx, SHAPE) };
    let chunks: Vec<Value> = match &parsed {
        Value::Array(a) => a.clone(),
        Value::Object(_) => vec![parsed.clone()],
        _ => vec![],
    };
    if chunks.is_empty() {
        return placeholder(ctx, SHAPE);
    }
    let viewers: Vec<&Value> = chunks.iter().filter_map(|c| rec(rec(rec(Some(c)).and_then(|c| c.get("data"))).and_then(|d| d.get("viewer")))).collect();
    if viewers.is_empty() {
        return placeholder(ctx, SHAPE);
    }
    if viewers.iter().any(|v| rec(v.get("status")).and_then(|s| s.get("rejectionReason")).and_then(Value::as_str) == Some("UNAUTHENTICATED")) {
        return placeholder(ctx, "Gemini App session expired or unauthenticated — refresh GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools");
    }
    let info = viewers
        .iter()
        .find_map(|v| rec(rec(rec(v.get("if_can_see_usage_limits")).and_then(|c| c.get("rpcs"))).and_then(|r| r.get("getUsageInfo"))))
        .or_else(|| viewers.iter().find_map(|v| rec(rec(v.get("rpcs")).and_then(|r| r.get("getUsageInfo")))));
    let Some(info) = info else {
        let auth = chunks.iter().any(|c| {
            rec(Some(c)).and_then(|c| c.get("errors")).and_then(Value::as_array).into_iter().flatten().any(|e| {
                let code = rec(rec(rec(Some(e)).and_then(|e| e.get("extensions"))).and_then(|x| x.get("status"))).and_then(|s| strict_number(s.get("code").unwrap_or(&Value::Null)));
                code == Some(7.0) || code == Some(16.0)
            })
        });
        return placeholder(ctx, if auth { "Gemini App returned UNAUTHENTICATED/PERMISSION_DENIED — check GEMINI_WEB_COOKIE or GEMINI_WEB_ACCOUNT_INDEX slot" } else { SHAPE });
    };
    let pools = info.get("pools").and_then(Value::as_array).cloned().unwrap_or_default();
    let limit_label = (info.get("subscriptionTier").and_then(Value::as_str) == Some("TIER1")).then(|| "Pro".to_string());
    let now = ctx.now_ms() as f64;
    let mut rows = Vec::new();
    for (id, pool_type, label, tier, hours) in TARGETS {
        let Some(pool) = pools.iter().find(|p| p.is_object() && p.get("poolType").and_then(Value::as_str) == Some(pool_type)) else { continue };
        let Some(frac) = strict_number(pool.get("percentageUsed").unwrap_or(&Value::Null)).filter(|f| (0.0..=1.0).contains(f)) else {
            rows.push(unavailable(ctx, "Gemini App pool percentage missing or invalid in response", id, label, tier));
            continue;
        };
        let end = rec(pool.get("gxu")).and_then(|g| g.get("windowRefreshesAt")).and_then(Value::as_str).and_then(parse_ms).map(|m| m as f64);
        let Some(end) = end else {
            rows.push(unavailable(ctx, "Gemini App pool reset time missing or invalid in response", id, label, tier));
            continue;
        };
        rows.push(plan_window_bucket(
            ctx,
            &Row {
                provider: "gemini-app".into(),
                model_id: (*id).into(),
                display_name: "Gemini App".into(),
                window_label: (*label).into(),
                tier_type: (*tier).into(),
                used_pct: round_pct(frac * 100.0),
                reset_in_seconds: js_round((end - now) / 1000.0).max(0.0),
                resets_at: Some(iso(end as i64)),
                limit_window_hours: Some(*hours),
                limit_label: limit_label.clone(),
                last_updated: Some(iso(now as i64)),
                ..Default::default()
            },
        ));
    }
    if rows.is_empty() {
        return placeholder(ctx, "Gemini App response had no 5h or weekly usage pools (shape changed)");
    }
    rows
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let label = ctx.var("GEMINI_WEB_LABEL").map(str::trim).filter(|l| !l.is_empty()).map(str::to_string);
    let with_account = |rows: Vec<Bucket>| -> Vec<Bucket> {
        match &label {
            Some(l) => rows
                .into_iter()
                .map(|mut b| {
                    if let Value::Object(m) = &mut b {
                        m.insert("account".into(), json!(l));
                    }
                    b
                })
                .collect(),
            None => rows,
        }
    };
    let at = ctx.now_ms();
    let cookie = ctx.var("GEMINI_WEB_COOKIE").map(str::trim).unwrap_or("").to_string();
    if cookie.is_empty() {
        return Ok(with_account(placeholder(ctx, "set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools")));
    }
    let idx = ctx.var("GEMINI_WEB_ACCOUNT_INDEX").map(str::trim).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse::<u64>().ok()).filter(|n| *n <= 9_007_199_254_740_991).unwrap_or(0);
    let base = if idx > 0 { format!("https://gemini.google.com/u/{idx}") } else { "https://gemini.google.com".into() };
    let mut req = Request::get(usage_url(idx)).header("Cookie", cookie).header("Referer", format!("{base}/usage")).header("Accept", "*/*").manual();
    req.timeout_ms = ctx.http.timeout_ms();
    let res = match ctx.http.fetch(&req).await {
        Ok(r) => r,
        Err(_) => return Ok(with_account(placeholder(ctx, "Gemini App request failed or timed out"))),
    };
    if (300..400).contains(&res.status) {
        let loc = res.header("location").unwrap_or("");
        let (host, path) = reqwest::Url::parse("https://gemini.google.com").ok().and_then(|b| b.join(loc).ok()).map(|u| (u.host_str().unwrap_or("").to_lowercase(), u.path().to_lowercase())).unwrap_or_default();
        let reason = if host == "accounts.google.com" || path.contains("servicelogin") {
            "Gemini App session expired (redirect to Google login) — refresh GEMINI_WEB_COOKIE".to_string()
        } else if host.contains("google.") && path.starts_with("/sorry") {
            "Google verification challenge required — open gemini.google.com/usage in a browser".into()
        } else {
            format!("Gemini App redirect not followed (HTTP {})", res.status)
        };
        return Ok(with_account(placeholder(ctx, &reason)));
    }
    if res.status == 429 {
        let reason = match parse_retry_after(res.header("retry-after"), at).filter(|r| *r > 0) {
            Some(r) => format!("Gemini App rate limited (HTTP 429) — retry in {r}s"),
            None => "Gemini App rate limited (HTTP 429)".into(),
        };
        return Ok(with_account(placeholder(ctx, &reason)));
    }
    if res.status == 401 || res.status == 403 {
        return Ok(with_account(placeholder(ctx, &format!("Gemini App cookie rejected (HTTP {}) — refresh GEMINI_WEB_COOKIE", res.status))));
    }
    if !res.ok() {
        return Ok(with_account(placeholder(ctx, &format!("Gemini App request failed (HTTP {})", res.status))));
    }
    Ok(with_account(parse(ctx, &res.text)))
}
