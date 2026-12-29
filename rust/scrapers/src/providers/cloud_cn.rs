//! Chinese cloud LLM billing balance scrapers: Volcengine (Doubao/Ark),
//! Tencent Cloud (Hunyuan), and Baidu AI Cloud (ERNIE/Qianfan).
//! All balances are emitted as `info_bucket` (never `balance_usd` for CNY).

use crate::base::{info_bucket, round_money, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use crate::providers::sign::{baidu_bce_v1, sha256_hex, tencent_tc3, utc_parts, utc_rfc3339_sec, volcengine_v4};
use crate::providers::util::{describe_http_failure, failure_ttl_ms, hash_key, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS};
use llmquota_core::text::to_fixed;
use serde_json::Value;
use std::sync::OnceLock;

fn cache(c: &'static OnceLock<TtlCache<Vec<Bucket>>>) -> &'static TtlCache<Vec<Bucket>> {
    c.get_or_init(TtlCache::default)
}

fn fail(ctx: &Ctx, id: &str, provider: &str, display: &str, label: &str, reason: &str) -> Vec<Bucket> {
    vec![Spec::new(id, provider, display, Some(label), "metered").unavailable(ctx, reason)]
}

fn info(ctx: &Ctx, provider: &str, id: &str, display: &str, label: &str, count: f64, unit: &str, notes: String) -> Bucket {
    info_bucket(
        ctx,
        &Row {
            provider: provider.into(),
            model_id: id.into(),
            display_name: display.into(),
            window_label: label.into(),
            balance_count: Some(count.max(0.0)),
            balance_unit_label: Some(unit.into()),
            notes: Some(notes),
            ..Default::default()
        },
    )
}

fn env_any(ctx: &Ctx, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = ctx.var(k).map(str::trim).filter(|s| !s.is_empty()) {
            return Some(v.to_string());
        }
    }
    None
}

/// Accept hostname-only values (no scheme, path, query, fragment, port, whitespace, `@`).
fn valid_host(raw: &str) -> Option<String> {
    let h = raw.trim();
    if h.is_empty() || h.len() > 253 || h.starts_with('.') || h.ends_with('.') || h.contains("..") {
        return None;
    }
    if h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
        Some(h.to_ascii_lowercase())
    } else {
        None
    }
}

fn valid_region(raw: &str) -> Option<String> {
    let r = raw.trim();
    if !r.is_empty() && r.len() <= 64 && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        Some(r.to_string())
    } else {
        None
    }
}

fn sanitize_code(code: &str) -> String {
    let s: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':'))
        .take(64)
        .collect();
    if s.is_empty() { "unknown".into() } else { s }
}

// ---------------------------------------------------------------- Volcengine

static VOLCENGINE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

#[derive(Debug, PartialEq)]
struct CloudBalance {
    available: f64,
    currency: &'static str,
    notes: String,
}

fn parse_volcengine_balance(data: &Value, host: &str) -> Result<CloudBalance, String> {
    if let Some(err) = data
        .get("ResponseMetadata")
        .and_then(|m| m.get("Error"))
        .filter(|v| !v.is_null())
    {
        let code = err.get("Code").and_then(Value::as_str).unwrap_or("unknown");
        return Err(format!("Volcengine API error ({})", sanitize_code(code)));
    }
    let currency = if host.to_ascii_lowercase().contains("byteplusapi.com") {
        "USD"
    } else {
        "CNY"
    };
    let Some(result) = data.get("Result") else {
        return Err("Volcengine billing response missing Result (shape changed)".into());
    };
    let Some(avail) = result.get("AvailableBalance").and_then(strict_number) else {
        return Err("Volcengine billing response missing AvailableBalance (shape changed)".into());
    };
    if avail < 0.0 {
        return Err(format!("Volcengine account balance is {} {currency} (arrears)", to_fixed(avail, 2)));
    }
    let brand = if currency == "USD" { "BytePlus" } else { "Volcengine" };
    let mut extras = Vec::new();
    for (field, label) in [
        ("CashBalance", "cash"),
        ("CreditLimit", "credit"),
        ("FreezeAmount", "frozen"),
        ("ArrearsBalance", "arrears"),
    ] {
        if let Some(v) = result.get(field).and_then(strict_number).filter(|n| n.abs() > 0.0) {
            extras.push(format!("{label} {} {currency}", to_fixed(v, 2)));
        }
    }
    let mut notes = format!("Whole {brand} cloud account balance ({currency}); not Ark-only");
    if !extras.is_empty() {
        notes.push_str(" · ");
        notes.push_str(&extras.join(", "));
    }
    Ok(CloudBalance {
        available: round_money(avail, 2),
        currency,
        notes,
    })
}

pub async fn volcengine(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |r: &str| fail(ctx, "volcengine-balance", "volcengine", "Doubao", "Account balance", r);
    let Some(ak) = env_any(ctx, &["VOLCENGINE_ACCESS_KEY_ID", "VOLC_ACCESSKEY"]) else {
        return Ok(f("set VOLCENGINE_ACCESS_KEY_ID and VOLCENGINE_SECRET_ACCESS_KEY"));
    };
    let Some(sk) = env_any(ctx, &["VOLCENGINE_SECRET_ACCESS_KEY", "VOLC_SECRETKEY"]) else {
        return Ok(f("set VOLCENGINE_ACCESS_KEY_ID and VOLCENGINE_SECRET_ACCESS_KEY"));
    };
    let region_raw = env_any(ctx, &["VOLCENGINE_REGION"]).unwrap_or_else(|| "cn-north-1".into());
    let Some(region) = valid_region(&region_raw) else {
        return Ok(f("invalid VOLCENGINE_REGION"));
    };
    let host_raw = env_any(ctx, &["VOLCENGINE_BILLING_HOST"]).unwrap_or_else(|| "billing.volcengineapi.com".into());
    let Some(host) = valid_host(&host_raw) else {
        return Ok(f("invalid VOLCENGINE_BILLING_HOST (hostname only)"));
    };

    let now = ctx.now_ms();
    let ckey = format!("volc:{}:{region}:{host}", hash_key(&format!("{ak}:{sk}")));
    if let Some(v) = cache(&VOLCENGINE).get(&ckey, now) {
        return Ok(v);
    }

    let query = "Action=QueryBalanceAcct&Version=2022-01-01";
    let body = "{}";
    let content_type = "application/json";
    let (ymd, x_date, _, _) = utc_parts(now);
    let payload_hash = sha256_hex(body.as_bytes());
    let sign_headers = [
        ("content-type", content_type),
        ("host", host.as_str()),
        ("x-content-sha256", payload_hash.as_str()),
        ("x-date", x_date.as_str()),
    ];
    let auth = volcengine_v4(
        "POST",
        "/",
        query,
        &sign_headers,
        body.as_bytes(),
        &x_date,
        &ymd,
        &region,
        "billing",
        &ak,
        &sk,
    );
    let req = Request::post(format!("https://{host}/?{query}"), Body::Text(body.into()))
        .header("Host", host.as_str())
        .header("Content-Type", content_type)
        .header("X-Date", x_date.as_str())
        .header("X-Content-Sha256", payload_hash.as_str())
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .manual();

    let (value, ttl) = match ctx.http.json_meta_as_is(req, now).await {
        Ok((data, _)) => match parse_volcengine_balance(&data, &host) {
            Ok(b) => (
                vec![info(
                    ctx,
                    "volcengine",
                    "volcengine-balance",
                    "Doubao",
                    "Account balance",
                    b.available,
                    &format!("{} available", b.currency),
                    b.notes,
                )],
                SPEND_CACHE_TTL_MS,
            ),
            Err(r) => (f(&r), FAILURE_CACHE_TTL_MS),
        },
        Err(e) => (f(&describe_http_failure("Volcengine", &e)), failure_ttl_ms(&e)),
    };
    cache(&VOLCENGINE).set(&ckey, value.clone(), now + ttl);
    Ok(value)
}

// ---------------------------------------------------------------- Hunyuan (Tencent Cloud)

static HUNYUAN: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn parse_hunyuan_balance(data: &Value, host: &str) -> Result<CloudBalance, String> {
    let Some(resp) = data.get("Response") else {
        return Err("Tencent Cloud billing response missing Response (shape changed)".into());
    };
    // Tencent Cloud frequently returns API errors with HTTP 200.
    if let Some(err) = resp.get("Error").filter(|v| !v.is_null()) {
        let code = err.get("Code").and_then(Value::as_str).unwrap_or("unknown");
        return Err(format!("Tencent Cloud API error ({})", sanitize_code(code)));
    }
    let currency = if host.to_ascii_lowercase().contains(".intl.") {
        "USD"
    } else {
        "CNY"
    };
    let raw_cents = resp
        .get("RealBalance")
        .and_then(strict_number)
        .or_else(|| resp.get("Balance").and_then(strict_number));
    let Some(cents) = raw_cents else {
        return Err("Tencent Cloud billing response missing RealBalance/Balance (shape changed)".into());
    };
    let val = cents / 100.0;
    if val < 0.0 {
        return Err(format!("Tencent Cloud account balance is {} {currency} (arrears)", to_fixed(val, 2)));
    }
    let mut extras = Vec::new();
    for (field, label) in [
        ("FreezeAmount", "frozen"),
        ("OweAmount", "owe"),
        ("CreditAmount", "credit"),
    ] {
        if let Some(c) = resp.get(field).and_then(strict_number).filter(|n| n.abs() > 0.0) {
            extras.push(format!("{label} {} {currency}", to_fixed(c / 100.0, 2)));
        }
    }
    let mut notes = format!("Whole Tencent Cloud account balance ({currency}); not Hunyuan-only");
    if !extras.is_empty() {
        notes.push_str(" · ");
        notes.push_str(&extras.join(", "));
    }
    Ok(CloudBalance {
        available: round_money(val, 2),
        currency,
        notes,
    })
}

pub async fn hunyuan(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |r: &str| fail(ctx, "hunyuan-balance", "hunyuan", "Hunyuan", "Account balance", r);
    let Some(sid) = env_any(ctx, &["TENCENTCLOUD_SECRET_ID", "TENCENT_SECRET_ID"]) else {
        return Ok(f("set TENCENTCLOUD_SECRET_ID and TENCENTCLOUD_SECRET_KEY"));
    };
    let Some(skey) = env_any(ctx, &["TENCENTCLOUD_SECRET_KEY", "TENCENT_SECRET_KEY"]) else {
        return Ok(f("set TENCENTCLOUD_SECRET_ID and TENCENTCLOUD_SECRET_KEY"));
    };
    let token = env_any(ctx, &["TENCENTCLOUD_TOKEN"]);
    let host_raw = env_any(ctx, &["TENCENTCLOUD_BILLING_HOST"]).unwrap_or_else(|| "billing.tencentcloudapi.com".into());
    let Some(host) = valid_host(&host_raw) else {
        return Ok(f("invalid TENCENTCLOUD_BILLING_HOST (hostname only)"));
    };

    let now = ctx.now_ms();
    let ckey = format!(
        "hunyuan:{}:{host}",
        hash_key(&format!("{sid}:{skey}:{}", token.as_deref().unwrap_or("")))
    );
    if let Some(v) = cache(&HUNYUAN).get(&ckey, now) {
        return Ok(v);
    }

    let body = "{}";
    let content_type = "application/json; charset=utf-8";
    let action = "DescribeAccountBalance";
    let (_, _, date_hyphen, epoch_sec) = utc_parts(now);
    let auth = tencent_tc3(
        "POST",
        &host,
        content_type,
        action,
        body.as_bytes(),
        epoch_sec,
        &date_hyphen,
        "billing",
        &sid,
        &skey,
    );
    let mut req = Request::post(format!("https://{host}/"), Body::Text(body.into()))
        .header("Host", host.as_str())
        .header("Content-Type", content_type)
        .header("X-TC-Action", action)
        .header("X-TC-Version", "2018-07-09")
        .header("X-TC-Timestamp", epoch_sec.to_string())
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .manual();
    if let Some(tok) = token.as_deref() {
        req = req.header("X-TC-Token", tok);
    }

    let (value, ttl) = match ctx.http.json_meta_as_is(req, now).await {
        Ok((data, _)) => match parse_hunyuan_balance(&data, &host) {
            Ok(b) => (
                vec![info(
                    ctx,
                    "hunyuan",
                    "hunyuan-balance",
                    "Hunyuan",
                    "Account balance",
                    b.available,
                    &format!("{} available", b.currency),
                    b.notes,
                )],
                SPEND_CACHE_TTL_MS,
            ),
            Err(r) => (f(&r), FAILURE_CACHE_TTL_MS),
        },
        Err(e) => (f(&describe_http_failure("Tencent Cloud", &e)), failure_ttl_ms(&e)),
    };
    cache(&HUNYUAN).set(&ckey, value.clone(), now + ttl);
    Ok(value)
}

// ---------------------------------------------------------------- Baidu AI Cloud (ERNIE)

static BAIDU: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn parse_baidu_balance(data: &Value) -> Result<f64, String> {
    let Some(bal) = data.get("cashBalance").and_then(strict_number) else {
        return Err("Baidu billing response missing cashBalance (shape changed)".into());
    };
    if bal < 0.0 {
        return Err(format!("Baidu AI Cloud cash balance is {} CNY (arrears)", to_fixed(bal, 2)));
    }
    Ok(round_money(bal, 2))
}

pub async fn baidu(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |r: &str| fail(ctx, "baidu-balance", "baidu", "ERNIE", "Cash balance", r);
    let Some(ak) = env_any(ctx, &["BAIDU_ACCESS_KEY", "BCE_ACCESS_KEY", "QIANFAN_ACCESS_KEY"]) else {
        return Ok(f("set BAIDU_ACCESS_KEY and BAIDU_SECRET_KEY"));
    };
    let Some(sk) = env_any(ctx, &["BAIDU_SECRET_KEY", "BCE_SECRET_KEY", "QIANFAN_SECRET_KEY"]) else {
        return Ok(f("set BAIDU_ACCESS_KEY and BAIDU_SECRET_KEY"));
    };
    let host_raw = env_any(ctx, &["BAIDU_BILLING_HOST"]).unwrap_or_else(|| "billing.baidubce.com".into());
    let Some(host) = valid_host(&host_raw) else {
        return Ok(f("invalid BAIDU_BILLING_HOST (hostname only)"));
    };

    let now = ctx.now_ms();
    let ckey = format!("baidu:{}:{host}", hash_key(&format!("{ak}:{sk}")));
    if let Some(v) = cache(&BAIDU).get(&ckey, now) {
        return Ok(v);
    }

    let path = "/v1/finance/cash/balance";
    let bce_date = utc_rfc3339_sec(now);
    let auth = baidu_bce_v1("POST", path, "", &host, &bce_date, &ak, &sk);
    let req = Request::post(format!("https://{host}{path}"), Body::None)
        .header("Host", host.as_str())
        .header("Content-Type", "application/json; charset=utf-8")
        .header("x-bce-date", bce_date.as_str())
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .manual();

    let (value, ttl) = match ctx.http.json_meta_as_is(req, now).await {
        Ok((data, _)) => match parse_baidu_balance(&data) {
            Ok(bal) => (
                vec![info(
                    ctx,
                    "baidu",
                    "baidu-balance",
                    "ERNIE",
                    "Cash balance",
                    bal,
                    "CNY available",
                    "Baidu AI Cloud (BCE) account cash balance (CNY); vouchers/resource packs not included".into(),
                )],
                SPEND_CACHE_TTL_MS,
            ),
            Err(r) => (f(&r), FAILURE_CACHE_TTL_MS),
        },
        Err(e) => (f(&describe_http_failure("Baidu AI Cloud", &e)), failure_ttl_ms(&e)),
    };
    cache(&BAIDU).set(&ckey, value.clone(), now + ttl);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn valid_host_rejects_urls_and_paths() {
        assert_eq!(valid_host("Billing.VolcengineAPI.com"), Some("billing.volcengineapi.com".into()));
        assert!(valid_host("https://billing.volcengineapi.com").is_none());
        assert!(valid_host("billing.volcengineapi.com/path").is_none());
        assert!(valid_host("billing.volcengineapi.com?a=1").is_none());
        assert!(valid_host("billing.volcengineapi.com#frag").is_none());
        assert!(valid_host("user@billing.volcengineapi.com").is_none());
        assert!(valid_host("billing.volcengineapi.com:443").is_none());
        assert!(valid_host("bad host").is_none());
        assert!(valid_host("").is_none());
    }

    #[test]
    fn volcengine_parser_handles_strings_errors_and_byteplus_currency() {
        let ok = json!({
            "Result": {
                "AvailableBalance": "123.45",
                "CashBalance": "100.00",
                "CreditLimit": "50.00",
                "FreezeAmount": "0.00"
            }
        });
        let cn = parse_volcengine_balance(&ok, "billing.volcengineapi.com").unwrap();
        assert_eq!(cn.available, 123.45);
        assert_eq!(cn.currency, "CNY");
        assert!(cn.notes.contains("cash 100.00 CNY"));
        assert!(!cn.notes.contains("frozen"));

        let bp = parse_volcengine_balance(&ok, "billing.byteplusapi.com").unwrap();
        assert_eq!(bp.currency, "USD");
        assert!(bp.notes.contains("BytePlus"));

        let err = json!({
            "ResponseMetadata": {
                "Error": { "Code": "InvalidAccessKey", "Message": "secret-leak-never-echo" }
            }
        });
        let e = parse_volcengine_balance(&err, "billing.volcengineapi.com").unwrap_err();
        assert!(e.contains("InvalidAccessKey"));
        assert!(!e.contains("secret-leak-never-echo"));

        let neg = json!({ "Result": { "AvailableBalance": "-12.5" } });
        let ne = parse_volcengine_balance(&neg, "billing.volcengineapi.com").unwrap_err();
        assert!(ne.contains("-12.50 CNY (arrears)"));
    }

    #[test]
    fn hunyuan_parser_handles_http200_error_cents_and_intl_usd() {
        let err = json!({
            "Response": {
                "Error": { "Code": "AuthFailure.SignatureFailure", "Message": "never-echo-body" }
            }
        });
        let e = parse_hunyuan_balance(&err, "billing.tencentcloudapi.com").unwrap_err();
        assert!(e.contains("AuthFailure.SignatureFailure"));
        assert!(!e.contains("never-echo-body"));

        let ok = json!({
            "Response": {
                "RealBalance": 12345,
                "Balance": 99999,
                "FreezeAmount": 500,
                "OweAmount": 0
            }
        });
        let cn = parse_hunyuan_balance(&ok, "billing.tencentcloudapi.com").unwrap();
        assert_eq!(cn.available, 123.45);
        assert_eq!(cn.currency, "CNY");
        assert!(cn.notes.contains("frozen 5.00 CNY"));
        assert!(!cn.notes.contains("owe"));

        let intl = parse_hunyuan_balance(&ok, "billing.intl.tencentcloudapi.com").unwrap();
        assert_eq!(intl.currency, "USD");
        assert_eq!(intl.available, 123.45);

        let fallback = json!({ "Response": { "Balance": 250 } });
        assert_eq!(parse_hunyuan_balance(&fallback, "billing.tencentcloudapi.com").unwrap().available, 2.5);
    }

    #[test]
    fn baidu_parser_validates_cash_balance() {
        assert_eq!(parse_baidu_balance(&json!({ "cashBalance": 88.506 })).unwrap(), 88.51);
        assert_eq!(parse_baidu_balance(&json!({ "cashBalance": "42.1" })).unwrap(), 42.1);
        assert!(parse_baidu_balance(&json!({ "cashBalance": -0.01 })).unwrap_err().contains("arrears"));
        assert!(parse_baidu_balance(&json!({})).is_err());
    }
}
