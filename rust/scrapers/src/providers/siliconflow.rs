//! SiliconFlow CNY console wallet balance (primary cookie) with legacy API-key fallback.

use super::util::{describe_http_failure, failure_ttl_ms, hash_key, rec, sn, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS};
use crate::base::{info_bucket, metered_bucket, round_money, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{parse_retry_after, Error, Request};
use llmquota_core::text::to_fixed;
use reqwest::header::HeaderMap;
use serde_json::{json, Value};
use std::sync::OnceLock;

const CONSOLE_ORIGIN: &str = "https://cloud.siliconflow.cn";
const EXPENSE_URL: &str = "https://cloud.siliconflow.cn/me/expensebill";
const PEEK_URL: &str = "https://cloud.siliconflow.cn/walletd-server/api/v1/subject/profile/peek";
const DEFAULT_LEGACY_ORIGIN: &str = "https://api.siliconflow.com";
const SESSION_EXPIRED: &str = "SiliconFlow session expired — refresh SILICONFLOW_COOKIE from cloud.siliconflow.cn/me/expensebill";
const RETIRED_MSG: &str = "SiliconFlow /v1/user/info is retired (HTTP 410 / code 20092) — use SILICONFLOW_COOKIE from cloud.siliconflow.cn";
const CF_MSG: &str = "SiliconFlow Cloudflare challenge — refresh SILICONFLOW_COOKIE and retry later";

static CACHE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn cache() -> &'static TtlCache<Vec<Bucket>> {
    CACHE.get_or_init(TtlCache::default)
}

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("siliconflow-balance", "siliconflow", "SiliconFlow", Some("Balance"), "metered").unavailable(ctx, reason)]
}

fn with_account(rows: Vec<Bucket>, label: &Option<String>) -> Vec<Bucket> {
    match label {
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
}

fn validate_subject_id(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 128 {
        return None;
    }
    if s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        Some(s.to_string())
    } else {
        None
    }
}

fn validate_legacy_origin(raw: Option<&str>) -> Result<String, &'static str> {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        return Ok(DEFAULT_LEGACY_ORIGIN.to_string());
    }
    let u = reqwest::Url::parse(trimmed).map_err(|_| "SILICONFLOW_BASE_URL must be https://api.siliconflow.com or https://api.siliconflow.cn")?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() || u.query().is_some() || u.fragment().is_some() || (u.path() != "/" && !u.path().is_empty()) {
        return Err("SILICONFLOW_BASE_URL must be https://api.siliconflow.com or https://api.siliconflow.cn");
    }
    match u.host_str() {
        Some("api.siliconflow.com") => Ok("https://api.siliconflow.com".into()),
        Some("api.siliconflow.cn") => Ok("https://api.siliconflow.cn".into()),
        _ => Err("SILICONFLOW_BASE_URL must be https://api.siliconflow.com or https://api.siliconflow.cn"),
    }
}

fn is_login_redirect(location: Option<&str>) -> bool {
    let Some(loc) = location else { return false };
    let Ok(u) = reqwest::Url::parse(CONSOLE_ORIGIN).and_then(|b| b.join(loc)) else {
        return loc.to_lowercase().contains("/login");
    };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let path = u.path().to_ascii_lowercase();
    host == "account.siliconflow.cn" && path.contains("/login") || path.starts_with("/login")
}

fn is_cf_header(headers: &HeaderMap) -> bool {
    headers.get("cf-mitigated").and_then(|v| v.to_str().ok()) == Some("challenge")
}

fn is_challenge_json(headers: &HeaderMap, text: &str) -> bool {
    if is_cf_header(headers) {
        return true;
    }
    let lower = text.to_lowercase();
    lower.contains("<html") || lower.contains("just a moment")
}

/// Convert pico-CNY (`10^-12 CNY`) integer string matching `^(-?)(\d{1,30})$` via exact decimal-point insertion.
fn parse_pico_cny(raw: &str) -> Option<f64> {
    let s = raw.trim();
    let (neg, digits) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    if digits.is_empty() || digits.len() > 30 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let dec = if digits.len() <= 12 {
        format!("0.{}{digits}", "0".repeat(12 - digits.len()))
    } else {
        let split = digits.len() - 12;
        format!("{}.{}", &digits[..split], &digits[split..])
    };
    let val: f64 = dec.parse().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some(if neg && val != 0.0 { -val } else { val })
}

fn parse_wallet_peek(ctx: &Ctx, payload: &Value) -> Result<Vec<Bucket>, &'static str> {
    let root = rec(Some(payload)).ok_or("SiliconFlow wallet response was not a JSON object (shape changed)")?;
    let code = sn(root.get("code"));
    if code == Some(30014.0) {
        return Err(SESSION_EXPIRED);
    }
    if code != Some(20000.0) {
        return Err("SiliconFlow wallet response returned unexpected status code");
    }
    let bal_raw = rec(rec(root.get("data")).and_then(|d| d.get("financialInfo")))
        .and_then(|f| f.get("balance"))
        .and_then(Value::as_str)
        .ok_or("SiliconFlow wallet response missing data.financialInfo.balance string (shape changed)")?;
    let cny = parse_pico_cny(bal_raw)
        .ok_or("SiliconFlow wallet balance was not a valid pico-CNY integer string (shape changed)")?;
    if cny <= 0.0 {
        return Ok(placeholder(ctx, &format!("SiliconFlow balance is ¥{} CNY — top up at cloud.siliconflow.cn", to_fixed(cny, 2))));
    }
    Ok(vec![info_bucket(
        ctx,
        &Row {
            provider: "siliconflow".into(),
            model_id: "siliconflow-balance".into(),
            display_name: "SiliconFlow".into(),
            window_label: "Balance".into(),
            balance_count: Some(round_money(cny, 2)),
            balance_unit_label: Some("CNY".into()),
            notes: Some("CNY console wallet (cloud.siliconflow.cn), not converted to USD".into()),
            ..Default::default()
        },
    )])
}

fn parse_legacy_user_info(ctx: &Ctx, payload: &Value, is_com: bool) -> Vec<Bucket> {
    let Some(root) = rec(Some(payload)) else {
        return placeholder(ctx, "SiliconFlow response was not a JSON object (shape changed)");
    };
    let code = sn(root.get("code"));
    if code == Some(20092.0) {
        return placeholder(ctx, RETIRED_MSG);
    }
    if code == Some(30014.0) {
        return placeholder(ctx, "SiliconFlow API key rejected (code 30014) — check SILICONFLOW_API_KEY");
    }
    if code != Some(20000.0) || root.get("status") != Some(&Value::Bool(true)) {
        return placeholder(ctx, "SiliconFlow /v1/user/info returned unexpected status (shape changed)");
    }
    let bal = rec(root.get("data"))
        .and_then(|d| sn(d.get("totalBalance")).or_else(|| sn(d.get("balance"))));
    let Some(bal) = bal else {
        return placeholder(ctx, "SiliconFlow /v1/user/info missing valid balance field (shape changed)");
    };
    if bal <= 0.0 {
        let msg = if is_com {
            format!("SiliconFlow balance is ${} — top up at cloud.siliconflow.com", to_fixed(bal, 2))
        } else {
            format!("SiliconFlow balance is ¥{} CNY — top up at cloud.siliconflow.cn", to_fixed(bal, 2))
        };
        return placeholder(ctx, &msg);
    }
    if is_com {
        let rounded = round_money(bal, 4);
        if rounded <= 0.0 {
            return placeholder(ctx, &format!("SiliconFlow balance is ${} — top up at cloud.siliconflow.com", to_fixed(bal, 2)));
        }
        vec![metered_bucket(
            ctx,
            &Row {
                provider: "siliconflow".into(),
                model_id: "siliconflow-balance".into(),
                display_name: "SiliconFlow".into(),
                window_label: "Balance".into(),
                balance_usd: Some(rounded),
                backup_enabled: Some(true),
                limit_label: Some("Prepaid credits".into()),
                notes: Some(format!("${} USD balance (legacy /v1/user/info)", to_fixed(bal, 2))),
                ..Default::default()
            },
        )]
    } else {
        vec![info_bucket(
            ctx,
            &Row {
                provider: "siliconflow".into(),
                model_id: "siliconflow-balance".into(),
                display_name: "SiliconFlow".into(),
                window_label: "Balance".into(),
                balance_count: Some(round_money(bal, 2)),
                balance_unit_label: Some("CNY".into()),
                notes: Some("CNY balance (legacy /v1/user/info, not converted to USD)".into()),
                ..Default::default()
            },
        )]
    }
}

async fn scrape_cookie(ctx: &Ctx, cookie: &str, now: i64) -> (Vec<Bucket>, i64) {
    // Step 1: Fetch console page to capture x-subject-id
    let mut req1 = Request::get(EXPENSE_URL)
        .header("Cookie", cookie)
        .header("Accept", "text/html")
        .manual();
    req1.timeout_ms = ctx.http.timeout_ms();
    let res1 = match ctx.http.fetch(&req1).await {
        Ok(r) => r,
        Err(_) => return (placeholder(ctx, "SiliconFlow console request failed or timed out"), FAILURE_CACHE_TTL_MS),
    };
    if (300..400).contains(&res1.status) {
        let msg = if is_login_redirect(res1.header("location")) {
            SESSION_EXPIRED.to_string()
        } else {
            format!("SiliconFlow redirect not followed (HTTP {})", res1.status)
        };
        return (placeholder(ctx, &msg), FAILURE_CACHE_TTL_MS);
    }
    if res1.status == 429 {
        let retry = parse_retry_after(res1.header("retry-after"), now);
        let msg = match retry.filter(|s| *s > 0) {
            Some(s) => format!("SiliconFlow rate limited (HTTP 429) — retry in {s}s"),
            None => "SiliconFlow rate limited (HTTP 429)".into(),
        };
        return (placeholder(ctx, &msg), failure_ttl_ms(&Error::http(429, EXPENSE_URL, "", retry)));
    }
    if res1.status == 401 {
        return (placeholder(ctx, SESSION_EXPIRED), FAILURE_CACHE_TTL_MS);
    }
    if is_cf_header(&res1.headers) || (res1.status == 403 && res1.text.to_lowercase().contains("just a moment")) {
        return (placeholder(ctx, CF_MSG), FAILURE_CACHE_TTL_MS);
    }
    if res1.status == 403 {
        return (placeholder(ctx, "SiliconFlow cookie rejected (HTTP 403) — refresh SILICONFLOW_COOKIE"), FAILURE_CACHE_TTL_MS);
    }
    if !res1.ok() {
        return (placeholder(ctx, &format!("SiliconFlow console request failed (HTTP {})", res1.status)), FAILURE_CACHE_TTL_MS);
    }
    let Some(subject_id) = res1.header("x-subject-id").and_then(validate_subject_id) else {
        return (placeholder(ctx, "SiliconFlow response missing valid x-subject-id header — refresh SILICONFLOW_COOKIE"), FAILURE_CACHE_TTL_MS);
    };

    // Step 2: Fetch wallet balance
    let mut req2 = Request::get(PEEK_URL)
        .header("Cookie", cookie)
        .header("Accept", "application/json")
        .header("Referer", EXPENSE_URL)
        .header("x-subject-id", subject_id)
        .manual();
    req2.timeout_ms = ctx.http.timeout_ms();
    let res2 = match ctx.http.fetch(&req2).await {
        Ok(r) => r,
        Err(_) => return (placeholder(ctx, "SiliconFlow wallet request failed or timed out"), FAILURE_CACHE_TTL_MS),
    };
    if (300..400).contains(&res2.status) {
        let msg = if is_login_redirect(res2.header("location")) {
            SESSION_EXPIRED.to_string()
        } else {
            format!("SiliconFlow wallet redirect not followed (HTTP {})", res2.status)
        };
        return (placeholder(ctx, &msg), FAILURE_CACHE_TTL_MS);
    }
    if res2.status == 429 {
        let retry = parse_retry_after(res2.header("retry-after"), now);
        let msg = match retry.filter(|s| *s > 0) {
            Some(s) => format!("SiliconFlow rate limited (HTTP 429) — retry in {s}s"),
            None => "SiliconFlow rate limited (HTTP 429)".into(),
        };
        return (placeholder(ctx, &msg), failure_ttl_ms(&Error::http(429, PEEK_URL, "", retry)));
    }
    if is_challenge_json(&res2.headers, &res2.text) {
        return (placeholder(ctx, CF_MSG), FAILURE_CACHE_TTL_MS);
    }
    if res2.status == 401 || res2.status == 403 {
        return (placeholder(ctx, &format!("SiliconFlow session rejected (HTTP {}) — refresh SILICONFLOW_COOKIE", res2.status)), FAILURE_CACHE_TTL_MS);
    }
    if !res2.ok() {
        return (placeholder(ctx, &format!("SiliconFlow wallet request failed (HTTP {})", res2.status)), FAILURE_CACHE_TTL_MS);
    }
    let Ok(parsed) = llmquota_core::jsparse::parse(&res2.text) else {
        return (placeholder(ctx, "SiliconFlow wallet response was not valid JSON (shape changed)"), FAILURE_CACHE_TTL_MS);
    };
    match parse_wallet_peek(ctx, &parsed) {
        Ok(rows) => {
            let ttl = if rows.iter().any(|b| b.get("unavailable") == Some(&Value::Bool(true))) {
                FAILURE_CACHE_TTL_MS
            } else {
                SPEND_CACHE_TTL_MS
            };
            (rows, ttl)
        }
        Err(reason) => (placeholder(ctx, reason), FAILURE_CACHE_TTL_MS),
    }
}

async fn scrape_legacy_key(ctx: &Ctx, api_key: &str, origin: &str, now: i64) -> (Vec<Bucket>, i64) {
    let url = format!("{origin}/v1/user/info");
    let mut req = Request::get(url.as_str())
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .manual();
    req.timeout_ms = ctx.http.timeout_ms();
    let res = match ctx.http.fetch(&req).await {
        Ok(r) => r,
        Err(_) => return (placeholder(ctx, "SiliconFlow request failed or timed out"), FAILURE_CACHE_TTL_MS),
    };
    if res.status == 410 {
        return (placeholder(ctx, RETIRED_MSG), FAILURE_CACHE_TTL_MS);
    }
    if res.status == 429 {
        let retry = parse_retry_after(res.header("retry-after"), now);
        let err = Error::http(429, &url, "", retry);
        return (placeholder(ctx, &describe_http_failure("SiliconFlow", &err)), failure_ttl_ms(&err));
    }
    if is_challenge_json(&res.headers, &res.text) {
        return (placeholder(ctx, CF_MSG), FAILURE_CACHE_TTL_MS);
    }
    if !res.ok() {
        let err = Error::http(res.status, &url, "", None);
        return (placeholder(ctx, &describe_http_failure("SiliconFlow", &err)), failure_ttl_ms(&err));
    }
    let Ok(parsed) = llmquota_core::jsparse::parse(&res.text) else {
        return (placeholder(ctx, "SiliconFlow response was not valid JSON (shape changed)"), FAILURE_CACHE_TTL_MS);
    };
    let rows = parse_legacy_user_info(ctx, &parsed, origin.ends_with(".com"));
    let ttl = if rows.iter().any(|b| b.get("unavailable") == Some(&Value::Bool(true))) {
        FAILURE_CACHE_TTL_MS
    } else {
        SPEND_CACHE_TTL_MS
    };
    (rows, ttl)
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let label = ctx.var("SILICONFLOW_LABEL").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let cookie = ctx.var("SILICONFLOW_COOKIE").map(str::trim).unwrap_or("");
    let api_key = ctx.var("SILICONFLOW_API_KEY").map(str::trim).unwrap_or("");

    if cookie.is_empty() && api_key.is_empty() {
        return Ok(with_account(
            placeholder(ctx, "set SILICONFLOW_COOKIE from cloud.siliconflow.cn/me/expensebill DevTools (or legacy SILICONFLOW_API_KEY)"),
            &label,
        ));
    }

    let now = ctx.now_ms();
    if !cookie.is_empty() {
        let cache_key = format!("cookie:{}", hash_key(cookie));
        if let Some(hit) = cache().get(&cache_key, now) {
            return Ok(with_account(hit, &label));
        }
        let (rows, ttl) = scrape_cookie(ctx, cookie, now).await;
        cache().set(&cache_key, rows.clone(), now + ttl);
        return Ok(with_account(rows, &label));
    }

    let origin = match validate_legacy_origin(ctx.var("SILICONFLOW_BASE_URL")) {
        Ok(o) => o,
        Err(reason) => return Ok(with_account(placeholder(ctx, reason), &label)),
    };
    let cache_key = format!("key:{origin}:{}", hash_key(api_key));
    if let Some(hit) = cache().get(&cache_key, now) {
        return Ok(with_account(hit, &label));
    }
    let (rows, ttl) = scrape_legacy_key(ctx, api_key, &origin, now).await;
    cache().set(&cache_key, rows.clone(), now + ttl);
    Ok(with_account(rows, &label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn test_ctx() -> Ctx {
        Ctx::new(HashMap::new(), PathBuf::from("."), PathBuf::from("."))
    }

    #[test]
    fn pico_cny_parser_handles_edge_cases() {
        assert_eq!(parse_pico_cny("0"), Some(0.0));
        assert_eq!(parse_pico_cny("1"), Some(1e-12));
        assert_eq!(parse_pico_cny("500000000000"), Some(0.5));
        assert_eq!(parse_pico_cny("123456789012345"), Some(123.456789012345));
        assert_eq!(parse_pico_cny("-2500000000000"), Some(-2.5));
        assert_eq!(parse_pico_cny("-0"), Some(0.0));
        assert!(parse_pico_cny("123456789012345678901234567890").is_some());
        assert_eq!(parse_pico_cny("1234567890123456789012345678901"), None);
        assert_eq!(parse_pico_cny("12.34"), None);
        assert_eq!(parse_pico_cny("+100"), None);
        assert_eq!(parse_pico_cny(""), None);
        assert_eq!(parse_pico_cny("abc"), None);
    }

    #[test]
    fn subject_id_validation() {
        assert_eq!(validate_subject_id("sub_01-ABC"), Some("sub_01-ABC".into()));
        assert_eq!(validate_subject_id("bad/id"), None);
        assert_eq!(validate_subject_id("has space"), None);
        assert_eq!(validate_subject_id(""), None);
        let max_ok = "a".repeat(128);
        assert_eq!(validate_subject_id(&max_ok), Some(max_ok));
        assert_eq!(validate_subject_id(&"a".repeat(129)), None);
    }

    #[test]
    fn wallet_peek_and_legacy_retired_handling() {
        let ctx = test_ctx();
        let peek = json!({
            "code": 20000,
            "data": { "financialInfo": { "balance": "42500000000000" } }
        });
        let rows = parse_wallet_peek(&ctx, &peek).unwrap();
        assert_eq!(rows[0]["info_only"], true);
        assert_eq!(rows[0]["capacity"]["balance_count"], 42.5);
        assert_eq!(rows[0]["capacity"]["balance_unit_label"], "CNY");
        assert!(rows[0]["capacity"].get("balance_usd").is_none());

        let zero_peek = json!({
            "code": 20000,
            "data": { "financialInfo": { "balance": "0" } }
        });
        let zrows = parse_wallet_peek(&ctx, &zero_peek).unwrap();
        assert_eq!(zrows[0]["unavailable"], true);
        assert!(zrows[0]["unavailable_reason"].as_str().unwrap().contains("¥0.00 CNY"));

        let retired = parse_legacy_user_info(&ctx, &json!({ "code": 20092 }), true);
        assert_eq!(retired[0]["unavailable"], true);
        assert_eq!(retired[0]["unavailable_reason"], RETIRED_MSG);

        let rejected = parse_legacy_user_info(&ctx, &json!({ "code": 30014 }), true);
        assert_eq!(rejected[0]["unavailable"], true);
        assert!(rejected[0]["unavailable_reason"].as_str().unwrap().contains("30014"));

        let ok_com = parse_legacy_user_info(&ctx, &json!({ "code": 20000, "status": true, "data": { "totalBalance": "9.5" } }), true);
        assert_eq!(ok_com[0]["capacity"]["balance_usd"], 9.5);
        assert!(ok_com[0].get("info_only").is_none());

        let ok_cn = parse_legacy_user_info(&ctx, &json!({ "code": 20000, "status": true, "data": { "totalBalance": "9.5" } }), false);
        assert_eq!(ok_cn[0]["info_only"], true);
        assert_eq!(ok_cn[0]["capacity"]["balance_count"], 9.5);
        assert_eq!(ok_cn[0]["capacity"]["balance_unit_label"], "CNY");
    }

    #[test]
    fn legacy_base_url_allowlist() {
        assert_eq!(validate_legacy_origin(None).unwrap(), "https://api.siliconflow.com");
        assert_eq!(validate_legacy_origin(Some("https://api.siliconflow.cn/")).unwrap(), "https://api.siliconflow.cn");
        assert!(validate_legacy_origin(Some("http://api.siliconflow.com")).is_err());
        assert!(validate_legacy_origin(Some("https://evil.example.com")).is_err());
    }
}
