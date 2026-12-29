//! Groq month-to-date spend via Stytch B2B console session.

use super::util::{failure_ttl_ms, hash_key, rec, sn, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS};
use crate::base::{decode_jwt, info_bucket, locale_num, round_money, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{parse_retry_after, Body, Error, Request};
use crate::providers::chatgpt::encode_uri_component;
use llmquota_core::text::fmt_tokens;
use reqwest::header::HeaderMap;
use serde_json::{json, Value};
use std::sync::OnceLock;

const DEFAULT_STYTCH_URL: &str = "https://api.stytchb2b.groq.com";
const DEFAULT_STYTCH_PUBLIC_TOKEN: &str = "public-token-live-58df57a9-a1f5-4066-bc0c-2ff942db684f";
const CONSOLE_ORIGIN: &str = "https://console.groq.com";
const SDK_CLIENT_JSON: &str = r#"{"app":{"identifier":"console.groq.com"},"sdk":{"identifier":"Stytch.js Javascript SDK","version":"5.43.0"}}"#;
const CF_MSG: &str = "Groq Cloudflare challenge — refresh GROQ_SESSION_TOKEN or GROQ_COOKIE and retry later";

static CACHE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn cache() -> &'static TtlCache<Vec<Bucket>> {
    CACHE.get_or_init(TtlCache::default)
}

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("groq-spend", "groq", "Groq", Some("Month-to-date spend"), "metered").unavailable(ctx, reason)]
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

/// Padded standard Base64 encoder (RFC 4648 §4).
fn std_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Extract a named value from a `Cookie` header string.
fn cookie_value(cookie: &str, name: &str) -> Option<String> {
    for part in cookie.split(';') {
        let Some((k, v)) = part.split_once('=') else { continue };
        if k.trim() == name {
            let val = v.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

/// Extract a named cookie value from potentially multiple `Set-Cookie` headers.
fn extract_set_cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for header in headers.get_all("set-cookie") {
        let Ok(raw) = header.to_str() else { continue };
        let first = raw.split(';').next().unwrap_or("");
        let Some((k, v)) = first.split_once('=') else { continue };
        if k.trim().eq_ignore_ascii_case(name) {
            let val = v.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn is_url_safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s != "."
        && s != ".."
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Extract organization ID (or Stytch organization slug fallback) from a Groq session JWT.
fn extract_org_id(jwt: &str) -> Option<String> {
    let payload = decode_jwt(jwt)?;
    let org_id = rec(payload.get("https://groq.com/organization"))
        .and_then(|o| o.get("id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| is_url_safe_id(s));
    if let Some(id) = org_id {
        return Some(id.to_string());
    }
    rec(payload.get("https://stytch.com/organization"))
        .and_then(|o| o.get("slug"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| is_url_safe_id(s))
        .map(str::to_string)
}

fn validate_stytch_base(raw: Option<&str>) -> Result<String, &'static str> {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        return Ok(DEFAULT_STYTCH_URL.to_string());
    }
    let u = reqwest::Url::parse(trimmed).map_err(|_| "GROQ_STYTCH_URL is not a valid HTTPS URL")?;
    if u.scheme() != "https" || u.host_str().is_none() || !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return Err("GROQ_STYTCH_URL must be an HTTPS origin/base URL without credentials or query");
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn is_challenge_response(headers: &HeaderMap, text: &str) -> bool {
    if headers.get("cf-mitigated").and_then(|v| v.to_str().ok()) == Some("challenge") {
        return true;
    }
    let lower = text.to_lowercase();
    lower.contains("<html") || lower.contains("just a moment")
}

fn is_login_redirect(location: Option<&str>, base: &str) -> bool {
    let Some(loc) = location else { return false };
    let path = reqwest::Url::parse(base)
        .ok()
        .and_then(|b| b.join(loc).ok())
        .map(|u| u.path().to_lowercase())
        .unwrap_or_else(|| loc.split('?').next().unwrap_or("").to_lowercase());
    path.contains("/login") || path.contains("/signin")
}

fn month_window_utc(now_ms: i64) -> (i64, i64, String) {
    let dt = jiff::Timestamp::from_millisecond(now_ms).unwrap_or_default().to_zoned(jiff::tz::TimeZone::UTC);
    let month_start = jiff::civil::date(dt.year(), dt.month(), 1)
        .to_zoned(jiff::tz::TimeZone::UTC)
        .map(|z| z.timestamp().as_second())
        .unwrap_or(0);
    let tomorrow = jiff::civil::date(dt.year(), dt.month(), dt.day())
        .checked_add(jiff::Span::new().days(1))
        .ok()
        .and_then(|d| d.to_zoned(jiff::tz::TimeZone::UTC).ok())
        .map(|z| z.timestamp().as_second())
        .unwrap_or(now_ms.div_euclid(1000) + 86_400);
    let month_label = format!("{:04}-{:02}", dt.year(), dt.month());
    (month_start, tomorrow, month_label)
}

/// Parse Groq organization activity JSON and sum finite non-negative cost, requests, and tokens.
fn parse_activity(ctx: &Ctx, payload: &Value, month_label: &str) -> Result<Bucket, &'static str> {
    let items = payload
        .get("data")
        .and_then(Value::as_array)
        .ok_or("Groq activity response had no data array (shape changed)")?;
    let mut cost = 0.0_f64;
    let mut requests = 0.0_f64;
    let mut tokens = 0.0_f64;
    for entry in items {
        if !entry.is_object() {
            continue;
        }
        if let Some(c) = sn(entry.get("cost")).filter(|v| *v >= 0.0) {
            cost += c;
        }
        if let Some(r) = sn(entry.get("num_requests")).filter(|v| *v >= 0.0) {
            requests += r;
        }
        if let Some(t) = sn(entry.get("n_context_tokens_total")).filter(|v| *v >= 0.0) {
            tokens += t;
        }
        if let Some(t) = sn(entry.get("n_generated_tokens_total")).filter(|v| *v >= 0.0) {
            tokens += t;
        }
    }
    let tok_label = if tokens > 0.0 { fmt_tokens(Some(tokens)) } else { "0".into() };
    let notes = format!("Month-to-date ({month_label}): {} requests, {tok_label} tokens", locale_num(requests));
    Ok(info_bucket(
        ctx,
        &Row {
            provider: "groq".into(),
            model_id: "groq-spend".into(),
            display_name: "Groq".into(),
            window_label: "Month-to-date spend".into(),
            balance_count: Some(round_money(cost.max(0.0), 2)),
            balance_unit_label: Some("USD spent this month".into()),
            notes: Some(notes),
            ..Default::default()
        },
    ))
}

async fn refresh_stytch_jwt(ctx: &Ctx, stytch_base: &str, public_token: &str, session_token: &str, now_ms: i64) -> Result<String, Error> {
    let url = format!("{stytch_base}/sdk/v1/b2b/sessions/authenticate");
    let auth = std_base64(format!("{public_token}:{session_token}").as_bytes());
    let sdk_client = std_base64(SDK_CLIENT_JSON.as_bytes());
    let body = json!({
        "session_token": session_token,
        "session_duration_minutes": 30,
    })
    .to_string();
    let mut req = Request::post(url.as_str(), Body::Text(body))
        .header("Authorization", format!("Basic {auth}"))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("Origin", CONSOLE_ORIGIN)
        .header("X-SDK-Parent-Host", CONSOLE_ORIGIN)
        .header("X-SDK-Client", sdk_client)
        .manual();
    req.timeout_ms = ctx.http.timeout_ms();
    let res = ctx.http.fetch(&req).await.map_err(|_| Error::msg("Groq session refresh request failed or timed out"))?;
    if (300..400).contains(&res.status) {
        let msg = if is_login_redirect(res.header("location"), stytch_base) {
            "Groq session expired — refresh GROQ_SESSION_TOKEN or GROQ_COOKIE".to_string()
        } else {
            format!("Groq session refresh redirect not followed (HTTP {})", res.status)
        };
        return Err(Error::msg(msg));
    }
    if res.status == 429 {
        let retry = parse_retry_after(res.header("retry-after"), now_ms);
        let msg = match retry.filter(|s| *s > 0) {
            Some(s) => format!("Groq rate limited (HTTP 429) — retry in {s}s"),
            None => "Groq rate limited (HTTP 429)".into(),
        };
        let mut e = Error::http(429, &url, "", retry);
        e.message = msg;
        return Err(e);
    }
    if is_challenge_response(&res.headers, &res.text) {
        return Err(Error::msg(CF_MSG));
    }
    if res.status == 401 || res.status == 403 {
        return Err(Error::msg(format!("Groq session rejected (HTTP {}) — refresh GROQ_SESSION_TOKEN or GROQ_COOKIE", res.status)));
    }
    if !res.ok() {
        return Err(Error::msg(format!("Groq session refresh failed (HTTP {})", res.status)));
    }
    if let Ok(parsed) = llmquota_core::jsparse::parse(&res.text) {
        if let Some(jwt) = rec(parsed.get("data"))
            .and_then(|d| d.get("session_jwt"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(jwt.to_string());
        }
    }
    if let Some(jwt) = extract_set_cookie_value(&res.headers, "stytch_session_jwt") {
        return Ok(jwt);
    }
    Err(Error::msg("Groq session refresh returned no session_jwt"))
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let label = ctx.var("GROQ_LABEL").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let session_env = ctx.var("GROQ_SESSION_TOKEN").map(str::trim).filter(|s| !s.is_empty());
    let cookie_env = ctx.var("GROQ_COOKIE").map(str::trim).unwrap_or("");
    let jwt_env = ctx.var("GROQ_SESSION_JWT").map(str::trim).filter(|s| !s.is_empty());

    let opaque_token = session_env.map(str::to_string).or_else(|| cookie_value(cookie_env, "stytch_session"));
    let fallback_jwt = jwt_env.map(str::to_string).or_else(|| cookie_value(cookie_env, "stytch_session_jwt"));
    if opaque_token.is_none() && fallback_jwt.is_none() {
        return Ok(with_account(
            placeholder(ctx, "set GROQ_SESSION_TOKEN, GROQ_COOKIE, or GROQ_SESSION_JWT from console.groq.com DevTools"),
            &label,
        ));
    }

    let stytch_base = match validate_stytch_base(ctx.var("GROQ_STYTCH_URL")) {
        Ok(b) => b,
        Err(reason) => return Ok(with_account(placeholder(ctx, reason), &label)),
    };
    let public_token = ctx
        .var("GROQ_STYTCH_PUBLIC_TOKEN")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_STYTCH_PUBLIC_TOKEN);

    let now = ctx.now_ms();
    let (start_sec, end_sec, month_label) = month_window_utc(now);
    let cache_key = format!(
        "{}:{month_label}",
        hash_key(&format!(
            "{stytch_base}|{public_token}|{}|{}",
            opaque_token.as_deref().unwrap_or(""),
            fallback_jwt.as_deref().unwrap_or("")
        ))
    );
    if let Some(hit) = cache().get(&cache_key, now) {
        return Ok(with_account(hit, &label));
    }

    let (rows, ttl) = async {
        let jwt = match (&opaque_token, &fallback_jwt) {
            (Some(opaque), fallback) => match refresh_stytch_jwt(ctx, &stytch_base, public_token, opaque, now).await {
                Ok(j) => j,
                Err(e) => match fallback {
                    Some(fb) => fb.clone(),
                    None => return (placeholder(ctx, &e.message), failure_ttl_ms(&e)),
                },
            },
            (None, Some(fb)) => fb.clone(),
            (None, None) => return (placeholder(ctx, "missing Groq session credentials"), FAILURE_CACHE_TTL_MS),
        };

        let Some(org_id) = extract_org_id(&jwt) else {
            return (
                placeholder(ctx, "Groq session JWT missing valid organization ID — refresh GROQ_SESSION_TOKEN or GROQ_COOKIE"),
                FAILURE_CACHE_TTL_MS,
            );
        };

        let url = format!(
            "https://api.groq.com/platform/v1/organizations/{}/activity?start_date={start_sec}&end_date={end_sec}",
            encode_uri_component(&org_id)
        );
        let mut req = Request::get(url.as_str())
            .header("Authorization", format!("Bearer {jwt}"))
            .header("Accept", "application/json")
            .manual();
        req.timeout_ms = ctx.http.timeout_ms();
        let res = match ctx.http.fetch(&req).await {
            Ok(r) => r,
            Err(_) => return (placeholder(ctx, "Groq activity request failed or timed out"), FAILURE_CACHE_TTL_MS),
        };
        if (300..400).contains(&res.status) {
            let msg = if is_login_redirect(res.header("location"), "https://api.groq.com") {
                "Groq session expired — refresh GROQ_SESSION_TOKEN or GROQ_COOKIE".to_string()
            } else {
                format!("Groq activity redirect not followed (HTTP {})", res.status)
            };
            return (placeholder(ctx, &msg), FAILURE_CACHE_TTL_MS);
        }
        if res.status == 429 {
            let retry = parse_retry_after(res.header("retry-after"), now);
            let msg = match retry.filter(|s| *s > 0) {
                Some(s) => format!("Groq rate limited (HTTP 429) — retry in {s}s"),
                None => "Groq rate limited (HTTP 429)".into(),
            };
            let err = Error::http(429, &url, "", retry);
            return (placeholder(ctx, &msg), failure_ttl_ms(&err));
        }
        if is_challenge_response(&res.headers, &res.text) {
            return (placeholder(ctx, CF_MSG), FAILURE_CACHE_TTL_MS);
        }
        if res.status == 401 || res.status == 403 {
            return (
                placeholder(ctx, &format!("Groq session rejected (HTTP {}) — refresh GROQ_SESSION_TOKEN or GROQ_COOKIE", res.status)),
                FAILURE_CACHE_TTL_MS,
            );
        }
        if !res.ok() {
            return (placeholder(ctx, &format!("Groq activity request failed (HTTP {})", res.status)), FAILURE_CACHE_TTL_MS);
        }
        let Ok(parsed) = llmquota_core::jsparse::parse(&res.text) else {
            return (placeholder(ctx, "Groq activity response was not valid JSON (shape changed)"), FAILURE_CACHE_TTL_MS);
        };
        match parse_activity(ctx, &parsed, &month_label) {
            Ok(bucket) => (vec![bucket], SPEND_CACHE_TTL_MS),
            Err(reason) => (placeholder(ctx, reason), FAILURE_CACHE_TTL_MS),
        }
    }
    .await;

    cache().set(&cache_key, rows.clone(), now + ttl);
    Ok(with_account(rows, &label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn test_ctx() -> Ctx {
        Ctx::new(HashMap::new(), PathBuf::from("."), PathBuf::from("."))
    }

    fn make_jwt(payload: &Value) -> String {
        let enc = |s: &[u8]| {
            std_base64(s)
                .trim_end_matches('=')
                .replace('+', "-")
                .replace('/', "_")
        };
        format!("{}.{}.sig", enc(br#"{"alg":"RS256"}"#), enc(payload.to_string().as_bytes()))
    }

    #[test]
    fn standard_base64_encodes_with_padding() {
        assert_eq!(std_base64(b""), "");
        assert_eq!(std_base64(b"f"), "Zg==");
        assert_eq!(std_base64(b"fo"), "Zm8=");
        assert_eq!(std_base64(b"foo"), "Zm9v");
        assert_eq!(std_base64(b"public:secret"), "cHVibGljOnNlY3JldA==");
    }

    #[test]
    fn cookie_parser_extracts_named_tokens() {
        let ck = "other=1; stytch_session=tok_abc=123; stytch_session_jwt=eyJ.a.b; empty=";
        assert_eq!(cookie_value(ck, "stytch_session").as_deref(), Some("tok_abc=123"));
        assert_eq!(cookie_value(ck, "stytch_session_jwt").as_deref(), Some("eyJ.a.b"));
        assert_eq!(cookie_value(ck, "empty"), None);
        assert_eq!(cookie_value(ck, "missing"), None);
    }

    #[test]
    fn multi_header_set_cookie_extracts_jwt() {
        let mut headers = HeaderMap::new();
        headers.append("set-cookie", HeaderValue::from_static("stytch_session=opaque; Path=/; HttpOnly"));
        headers.append("set-cookie", HeaderValue::from_static("stytch_session_jwt=hdr.jwt.val; Max-Age=300; Secure"));
        assert_eq!(extract_set_cookie_value(&headers, "stytch_session_jwt").as_deref(), Some("hdr.jwt.val"));
        assert_eq!(extract_set_cookie_value(&headers, "missing"), None);
    }

    #[test]
    fn jwt_org_id_and_slug_fallback() {
        let j1 = make_jwt(&json!({
            "https://groq.com/organization": { "id": "org_01abcXYZ" },
            "https://stytch.com/organization": { "slug": "fallback-slug" }
        }));
        assert_eq!(extract_org_id(&j1).as_deref(), Some("org_01abcXYZ"));

        let j2 = make_jwt(&json!({
            "https://stytch.com/organization": { "slug": "team-slug" }
        }));
        assert_eq!(extract_org_id(&j2).as_deref(), Some("team-slug"));

        let j3 = make_jwt(&json!({
            "https://groq.com/organization": { "id": "../bad" }
        }));
        assert_eq!(extract_org_id(&j3), None);
    }

    #[test]
    fn activity_sums_cost_requests_and_tokens() {
        let ctx = test_ctx();
        let data = json!({
            "data": [
                { "cost": 1.25, "num_requests": 10, "n_context_tokens_total": 1500, "n_generated_tokens_total": 500 },
                { "cost": "0.504", "num_requests": 5, "n_context_tokens_total": 200, "n_generated_tokens_total": 300 },
                { "cost": -1.0, "num_requests": -2, "n_context_tokens_total": "bad" }
            ]
        });
        let b = parse_activity(&ctx, &data, "2026-12").unwrap();
        assert_eq!(b["provider"], "groq");
        assert_eq!(b["model_id"], "groq-spend");
        assert_eq!(b["info_only"], true);
        assert_eq!(b["capacity"]["balance_count"], 1.75);
        assert_eq!(b["capacity"]["balance_unit_label"], "USD spent this month");
        let notes = b["notes"].as_str().unwrap();
        assert!(notes.contains("15 requests"), "notes={notes}");
        assert!(notes.contains("2.5k tokens"), "notes={notes}");
    }
}
