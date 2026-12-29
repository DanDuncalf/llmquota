//! Replicate month-to-date spend and prepaid unused credit via web session cookie.

use super::util::{failure_ttl_ms, hash_key, rec, sn, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS};
use crate::base::{info_bucket, metered_bucket, round_money, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{parse_retry_after, Error, Request};
use crate::providers::chatgpt::encode_uri_component;
use llmquota_core::text::{parse_ms, to_fixed};
use reqwest::header::HeaderMap;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::OnceLock;

const ORIGIN: &str = "https://replicate.com";
const SESSION_EXPIRED: &str = "Replicate session expired — refresh REPLICATE_COOKIE from replicate.com";
const CF_MSG: &str = "Replicate Cloudflare challenge — refresh REPLICATE_COOKIE and retry later";
const MAX_BFS_NODES: usize = 4_000;

static CACHE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn cache() -> &'static TtlCache<Vec<Bucket>> {
    CACHE.get_or_init(TtlCache::default)
}

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("replicate-spend", "replicate", "Replicate", Some("Month-to-date spend"), "metered").unavailable(ctx, reason)]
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

fn has_session_id(cookie: &str) -> bool {
    cookie.split(';').any(|part| {
        part.split_once('=')
            .is_some_and(|(k, v)| k.trim() == "sessionid" && !v.trim().is_empty())
    })
}

fn is_url_safe_username(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s != "."
        && s != ".."
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn is_login_redirect(location: Option<&str>) -> bool {
    let Some(loc) = location else { return false };
    let path = reqwest::Url::parse(ORIGIN)
        .ok()
        .and_then(|b| b.join(loc).ok())
        .map(|u| u.path().to_lowercase())
        .unwrap_or_else(|| loc.split('?').next().unwrap_or("").to_lowercase());
    path.contains("/signin") || path.contains("/login")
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

#[derive(Debug, PartialEq, Eq)]
struct AccountInfo {
    kind: String,
    username: String,
}

fn extract_script_json_blocks(html: &str) -> Vec<&str> {
    let re = regex_lite::Regex::new(r#"(?is)<script\b([^>]*)>(.*?)</script>"#).unwrap();
    let id_re = regex_lite::Regex::new(r#"(?i)\bid\s*=\s*["']react-component-props[^"']*["']"#).unwrap();
    let type_re = regex_lite::Regex::new(r#"(?i)\btype\s*=\s*["']application/json["']"#).unwrap();
    re.captures_iter(html)
        .filter_map(|cap| {
            let attrs = cap.get(1)?.as_str();
            if id_re.is_match(attrs) && type_re.is_match(attrs) {
                Some(cap.get(2)?.as_str().trim())
            } else {
                None
            }
        })
        .collect()
}

fn bfs_find_account(root: &Value) -> Option<AccountInfo> {
    let mut queue = VecDeque::new();
    queue.push_back(root);
    let mut visited = 0usize;
    while let Some(node) = queue.pop_front() {
        visited += 1;
        if visited > MAX_BFS_NODES {
            break;
        }
        match node {
            Value::Object(map) => {
                if let Some(acct) = rec(map.get("account")) {
                    let kind = acct.get("kind").and_then(Value::as_str).map(str::trim);
                    let username = acct.get("username").and_then(Value::as_str).map(str::trim);
                    if let (Some(k @ ("user" | "organization")), Some(u)) = (kind, username) {
                        if is_url_safe_username(u) {
                            return Some(AccountInfo { kind: k.to_string(), username: u.to_string() });
                        }
                    }
                }
                for v in map.values() {
                    if v.is_object() || v.is_array() {
                        queue.push_back(v);
                    }
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    if v.is_object() || v.is_array() {
                        queue.push_back(v);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_account(html: &str) -> Result<AccountInfo, &'static str> {
    if html.contains("Sign in | Replicate") && html.contains("/login/github/") {
        return Err(SESSION_EXPIRED);
    }
    for block in extract_script_json_blocks(html) {
        if let Ok(parsed) = llmquota_core::jsparse::parse(block) {
            if let Some(acct) = bfs_find_account(&parsed) {
                return Ok(acct);
            }
        }
    }
    Err("Replicate billing page missing account metadata — refresh REPLICATE_COOKIE or shape changed")
}

fn parse_active_monthly_spend(ctx: &Ctx, payload: &Value, now_ms: i64) -> Result<Bucket, &'static str> {
    let invoices = payload
        .as_array()
        .or_else(|| payload.get("results").and_then(Value::as_array))
        .ok_or("Replicate invoices response was not an array (shape changed)")?;
    let active = invoices.iter().find(|inv| {
        if !inv.is_object() {
            return false;
        }
        if inv.get("type").and_then(Value::as_str) != Some("monthly-usage") {
            return false;
        }
        match inv.get("ended_before") {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => parse_ms(s).is_some_and(|ms| ms > now_ms),
            _ => false,
        }
    });
    let Some(inv) = active else {
        return Err("Replicate invoices response had no active monthly-usage invoice");
    };
    let used = sn(inv.get("total_cost_before_adjustments"))
        .filter(|n| *n >= 0.0)
        .ok_or("Replicate invoice missing valid total_cost_before_adjustments (shape changed)")?;
    Ok(info_bucket(
        ctx,
        &Row {
            provider: "replicate".into(),
            model_id: "replicate-spend".into(),
            display_name: "Replicate".into(),
            window_label: "Month-to-date spend".into(),
            balance_count: Some(round_money(used, 2)),
            balance_unit_label: Some("USD spent this month".into()),
            notes: Some("Active monthly-usage invoice (before adjustments)".into()),
            ..Default::default()
        },
    ))
}

fn parse_unused_credit_bucket(ctx: &Ctx, payload: &Value) -> Option<Bucket> {
    let bal = sn(payload.get("unused_credit")).filter(|v| v.is_finite() && *v > 0.0)?;
    let rounded = round_money(bal, 4);
    if rounded <= 0.0 {
        return None;
    }
    Some(metered_bucket(
        ctx,
        &Row {
            provider: "replicate".into(),
            model_id: "replicate-balance".into(),
            display_name: "Replicate".into(),
            window_label: "Prepaid credits".into(),
            balance_usd: Some(rounded),
            backup_enabled: Some(true),
            limit_label: Some("Prepaid credits".into()),
            notes: Some(format!("${} unused prepaid credit", to_fixed(bal, 2))),
            ..Default::default()
        },
    ))
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let label = ctx.var("REPLICATE_LABEL").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let cookie = ctx.var("REPLICATE_COOKIE").map(str::trim).unwrap_or("");
    if cookie.is_empty() || !has_session_id(cookie) {
        return Ok(with_account(
            placeholder(ctx, "set REPLICATE_COOKIE (must include sessionid) from replicate.com/account/billing DevTools"),
            &label,
        ));
    }

    let now = ctx.now_ms();
    let cache_key = hash_key(cookie);
    if let Some(hit) = cache().get(&cache_key, now) {
        return Ok(with_account(hit, &label));
    }

    let (rows, ttl) = async {
        // Step 1: Billing page HTML for account kind + username
        let mut req1 = Request::get(format!("{ORIGIN}/account/billing"))
            .header("Cookie", cookie)
            .header("Accept", "text/html")
            .manual();
        req1.timeout_ms = ctx.http.timeout_ms();
        let res1 = match ctx.http.fetch(&req1).await {
            Ok(r) => r,
            Err(_) => return (placeholder(ctx, "Replicate billing page request failed or timed out"), FAILURE_CACHE_TTL_MS),
        };
        if (300..400).contains(&res1.status) {
            let msg = if is_login_redirect(res1.header("location")) {
                SESSION_EXPIRED.to_string()
            } else {
                format!("Replicate redirect not followed (HTTP {})", res1.status)
            };
            return (placeholder(ctx, &msg), FAILURE_CACHE_TTL_MS);
        }
        if res1.status == 429 {
            let retry = parse_retry_after(res1.header("retry-after"), now);
            let msg = match retry.filter(|s| *s > 0) {
                Some(s) => format!("Replicate rate limited (HTTP 429) — retry in {s}s"),
                None => "Replicate rate limited (HTTP 429)".into(),
            };
            return (placeholder(ctx, &msg), failure_ttl_ms(&Error::http(429, "", "", retry)));
        }
        if is_cf_header(&res1.headers) || (res1.status == 403 && res1.text.to_lowercase().contains("just a moment")) {
            return (placeholder(ctx, CF_MSG), FAILURE_CACHE_TTL_MS);
        }
        if res1.status == 401 || res1.status == 403 {
            return (placeholder(ctx, &format!("Replicate cookie rejected (HTTP {}) — refresh REPLICATE_COOKIE", res1.status)), FAILURE_CACHE_TTL_MS);
        }
        if !res1.ok() {
            return (placeholder(ctx, &format!("Replicate billing page request failed (HTTP {})", res1.status)), FAILURE_CACHE_TTL_MS);
        }
        let acct = match extract_account(&res1.text) {
            Ok(a) => a,
            Err(r) => return (placeholder(ctx, r), FAILURE_CACHE_TTL_MS),
        };

        let kind_path = if acct.kind == "organization" { "organizations" } else { "users" };
        let user_enc = encode_uri_component(&acct.username);

        // Step 2 (required): Invoices
        let inv_url = format!("{ORIGIN}/api/{kind_path}/{user_enc}/invoices");
        let mut req2 = Request::get(inv_url.as_str())
            .header("Cookie", cookie)
            .header("Accept", "application/json")
            .manual();
        req2.timeout_ms = ctx.http.timeout_ms();
        let res2 = match ctx.http.fetch(&req2).await {
            Ok(r) => r,
            Err(_) => return (placeholder(ctx, "Replicate invoices request failed or timed out"), FAILURE_CACHE_TTL_MS),
        };
        if (300..400).contains(&res2.status) {
            let msg = if is_login_redirect(res2.header("location")) {
                SESSION_EXPIRED.to_string()
            } else {
                format!("Replicate invoices redirect not followed (HTTP {})", res2.status)
            };
            return (placeholder(ctx, &msg), FAILURE_CACHE_TTL_MS);
        }
        if res2.status == 429 {
            let retry = parse_retry_after(res2.header("retry-after"), now);
            let msg = match retry.filter(|s| *s > 0) {
                Some(s) => format!("Replicate rate limited (HTTP 429) — retry in {s}s"),
                None => "Replicate rate limited (HTTP 429)".into(),
            };
            return (placeholder(ctx, &msg), failure_ttl_ms(&Error::http(429, &inv_url, "", retry)));
        }
        if is_challenge_json(&res2.headers, &res2.text) {
            return (placeholder(ctx, CF_MSG), FAILURE_CACHE_TTL_MS);
        }
        if res2.status == 401 || res2.status == 403 {
            return (placeholder(ctx, &format!("Replicate cookie rejected (HTTP {}) — refresh REPLICATE_COOKIE", res2.status)), FAILURE_CACHE_TTL_MS);
        }
        if !res2.ok() {
            return (placeholder(ctx, &format!("Replicate invoices request failed (HTTP {})", res2.status)), FAILURE_CACHE_TTL_MS);
        }
        let Ok(inv_json) = llmquota_core::jsparse::parse(&res2.text) else {
            return (placeholder(ctx, "Replicate invoices response was not valid JSON (shape changed)"), FAILURE_CACHE_TTL_MS);
        };
        let spend_bucket = match parse_active_monthly_spend(ctx, &inv_json, now) {
            Ok(b) => b,
            Err(r) => return (placeholder(ctx, r), FAILURE_CACHE_TTL_MS),
        };

        // Step 3 (best-effort): Unused prepaid credit
        let mut out = Vec::new();
        let credit_url = format!("{ORIGIN}/api/{kind_path}/{user_enc}/unused-credit");
        let mut req3 = Request::get(credit_url)
            .header("Cookie", cookie)
            .header("Accept", "application/json")
            .manual();
        req3.timeout_ms = ctx.http.timeout_ms();
        if let Ok(res3) = ctx.http.fetch(&req3).await {
            if res3.ok() && !is_challenge_json(&res3.headers, &res3.text) {
                if let Ok(credit_json) = llmquota_core::jsparse::parse(&res3.text) {
                    if let Some(bal) = parse_unused_credit_bucket(ctx, &credit_json) {
                        out.push(bal);
                    }
                }
            }
        }
        out.push(spend_bucket);
        (out, SPEND_CACHE_TTL_MS)
    }
    .await;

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
    fn session_id_validation() {
        assert!(has_session_id("csrftoken=a; sessionid=xyz123"));
        assert!(!has_session_id("csrftoken=a; sessionid=   "));
        assert!(!has_session_id("csrftoken=a"));
    }

    #[test]
    fn html_props_extracts_user_org_and_detects_signed_out() {
        let user_html = r#"<html><body><script id="react-component-props-1" type="application/json">{"props":{"viewer":{"account":{"kind":"user","username":"alice-dev"}}}}</script></body></html>"#;
        assert_eq!(
            extract_account(user_html).unwrap(),
            AccountInfo { kind: "user".into(), username: "alice-dev".into() }
        );

        let org_html = r#"<html><body><script type='application/json' id='react-component-props-billing'>{"nested":[{"account":{"kind":"organization","username":"acme_ai"}}]}</script></body></html>"#;
        assert_eq!(
            extract_account(org_html).unwrap(),
            AccountInfo { kind: "organization".into(), username: "acme_ai".into() }
        );

        let signed_out = r#"<html><title>Sign in | Replicate</title><a href="/login/github/">GitHub</a></html>"#;
        assert_eq!(extract_account(signed_out), Err(SESSION_EXPIRED));
    }

    #[test]
    fn invoices_selects_active_month_and_parses_string_decimal() {
        let ctx = test_ctx();
        let now = 1_767_225_600_000_i64; // 2026-01-01T00:00:00Z
        let invoices = json!([
            { "type": "monthly-usage", "ended_before": "2025-12-01T00:00:00Z", "total_cost_before_adjustments": "99.99" },
            { "type": "one-time", "ended_before": null, "total_cost_before_adjustments": "10.00" },
            { "type": "monthly-usage", "ended_before": "2026-02-01T00:00:00Z", "total_cost_before_adjustments": "12.345" }
        ]);
        let b = parse_active_monthly_spend(&ctx, &invoices, now).unwrap();
        assert_eq!(b["model_id"], "replicate-spend");
        assert_eq!(b["info_only"], true);
        assert_eq!(b["capacity"]["balance_count"], 12.35);
        assert_eq!(b["capacity"]["balance_unit_label"], "USD spent this month");

        let open_ended = json!([
            { "type": "monthly-usage", "total_cost_before_adjustments": "0.00" }
        ]);
        let b2 = parse_active_monthly_spend(&ctx, &open_ended, now).unwrap();
        assert_eq!(b2["capacity"]["balance_count"], 0.0);
    }

    #[test]
    fn unused_credit_positive_only() {
        let ctx = test_ctx();
        let pos = parse_unused_credit_bucket(&ctx, &json!({ "unused_credit": "15.25" })).unwrap();
        assert_eq!(pos["model_id"], "replicate-balance");
        assert_eq!(pos["capacity"]["balance_usd"], 15.25);
        assert_eq!(pos["capacity"]["backup_enabled"], true);

        assert!(parse_unused_credit_bucket(&ctx, &json!({ "unused_credit": 0 })).is_none());
        assert!(parse_unused_credit_bucket(&ctx, &json!({ "unused_credit": -5 })).is_none());
        assert!(parse_unused_credit_bucket(&ctx, &json!({})).is_none());
    }
}
