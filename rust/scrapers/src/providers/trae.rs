//! Trae plan allowance (intl JWT or CN cookie). Port of src/scraper/providers/trae.ts.

use crate::base::{base64url, info_bucket, js_round, plan_window_bucket, round_pct, strict_number, timestamp_ms_from, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use crate::providers::claude::truthy;
use llmquota_core::json::number;
use llmquota_core::text::{iso, to_fixed};
use serde_json::{json, Map, Value};

const APP_ID: &str = "6eefa01c-1036-4c7e-9ca5-d891f63bfcd8";
const IDE_VERSION: &str = "3.5.51";
const CN_ORIGIN: &str = "https://www.trae.cn";
const CN_API: &str = "https://api.trae.cn";
const ENTERPRISE: &str = "Trae enterprise seat quota is not exposed by consumer endpoints";
const CN_SESSION: &str = "Trae CN session expired — re-paste TRAE_COOKIE";
const INTL_SESSION: &str = "Trae intl token expired — re-paste TRAE_ACCESS_TOKEN";
const DEVICE: &str = "Trae entitlement request rejected (code 4014) — check token or TRAE_DEVICE_ID";

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}
fn sn(v: Option<&Value>) -> Option<f64> {
    strict_number(v.unwrap_or(&Value::Null))
}
fn ts(v: Option<&Value>) -> Option<f64> {
    timestamp_ms_from(v.unwrap_or(&Value::Null))
}
fn non_blank(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}
fn optional_amount(v: Option<&Value>) -> Option<f64> {
    match v {
        None | Some(Value::Null) => Some(0.0),
        Some(x) => strict_number(x).filter(|n| *n >= 0.0),
    }
}
fn pack_list(root: &Value) -> Vec<Value> {
    if let Some(a) = root.get("user_entitlement_pack_list").and_then(Value::as_array) {
        return a.clone();
    }
    rec(root.get("data")).and_then(|d| d.get("user_entitlement_pack_list")).and_then(Value::as_array).cloned().unwrap_or_default()
}
fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("trae-entitlements", "trae", "Trae", Some("Plan allowance"), "periodic_fixed").unavailable(ctx, reason)]
}

/// `isTraeEnterpriseJwt`.
pub fn is_enterprise_jwt(jwt: &str) -> bool {
    let parts: Vec<&str> = jwt.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty()) {
        return false;
    }
    if !parts[1].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        return false;
    }
    let Some(bytes) = base64url(parts[1]) else { return false };
    let Ok(parsed) = llmquota_core::jsparse::parse(&String::from_utf8_lossy(&bytes)) else { return false };
    let Some(data) = rec(rec(Some(&parsed)).and_then(|p| p.get("data"))) else { return false };
    if data.get("tob_tenant_id").is_some_and(truthy) {
        return true;
    }
    data.get("tenant_id").and_then(Value::as_str).is_some_and(|t| t.starts_with("tob"))
}

fn renewal(at: &str, plan: Option<String>) -> Value {
    let mut m = Map::new();
    m.insert("at".into(), json!(at));
    m.insert("cycle".into(), json!("monthly"));
    if let Some(p) = plan {
        m.insert("plan".into(), json!(p));
    }
    m.insert("source".into(), json!("provider_api"));
    Value::Object(m)
}

/// `parseTraeIntlEntitlements`.
pub fn parse_intl(ctx: &Ctx, payload: &Value) -> Vec<Bucket> {
    let Some(root) = rec(Some(payload)) else { return vec![] };
    let now = ctx.now_ms() as f64;
    for item in pack_list(root) {
        let Some(pack) = rec(Some(&item)) else { continue };
        let Some(base) = rec(pack.get("entitlement_base_info")) else { continue };
        let Some(quota) = rec(base.get("quota")) else { continue };
        let Some(basic_limit) = sn(quota.get("basic_usage_limit")).filter(|b| *b >= 0.0) else { continue };
        let bonus_limit = match quota.get("bonus_usage_limit") {
            None | Some(Value::Null) => Some(0.0),
            Some(x) => strict_number(x),
        };
        let Some(bonus_limit) = bonus_limit.filter(|b| *b >= 0.0) else { continue };
        let total = basic_limit + bonus_limit;
        if !total.is_finite() || total <= 0.0 {
            continue;
        }
        let Some(end) = ts(base.get("end_time")).filter(|e| *e > now) else { continue };
        if pack.get("usage").is_some_and(|u| !u.is_null() && !u.is_object()) {
            continue;
        }
        let usage = rec(pack.get("usage"));
        let (Some(bu), Some(bo)) = (optional_amount(usage.and_then(|u| u.get("basic_usage_amount"))), optional_amount(usage.and_then(|u| u.get("bonus_usage_amount")))) else { continue };
        let used = bu + bo;
        if !used.is_finite() {
            continue;
        }
        let hours = ts(base.get("start_time")).filter(|s| end > *s).map(|s| (end - s) / 3_600_000.0);
        let resets_at = iso(end as i64);
        let plan = non_blank(pack.get("display_desc")).or_else(|| non_blank(base.get("display_desc")));
        let label = format!(
            "${} of ${} used (basic ${}/${}, bonus ${}/${})",
            to_fixed(used, 2),
            to_fixed(total, 2),
            number(bu),
            number(basic_limit),
            number(bo),
            number(bonus_limit)
        );
        let mut row = plan_window_bucket(
            ctx,
            &Row {
                provider: "trae".into(),
                model_id: "trae-usage".into(),
                display_name: "Trae".into(),
                window_label: "Plan allowance".into(),
                tier_type: "periodic_fixed".into(),
                used_pct: round_pct((used / total) * 100.0),
                reset_in_seconds: js_round((end - now) / 1000.0).max(0.0),
                resets_at: Some(resets_at.clone()),
                limit_window_hours: hours,
                limit_label: Some(label.chars().take(120).collect()),
                last_updated: Some(iso(now as i64)),
                ..Default::default()
            },
        );
        row["renewal"] = renewal(&resets_at, plan);
        return vec![row];
    }
    vec![]
}

fn cn_row(ctx: &Ctx, used: f64, total: f64, dollar: bool, notes: Option<String>) -> Bucket {
    plan_window_bucket(
        ctx,
        &Row {
            provider: "trae".into(),
            model_id: "trae-usage".into(),
            display_name: "Trae".into(),
            window_label: "Plan allowance".into(),
            tier_type: "periodic_fixed".into(),
            used_pct: round_pct((used / total) * 100.0),
            reset_in_seconds: 0.0,
            reset_unknown: true,
            limit_label: Some(format!("{} / {} {}", number(used), number(total), if dollar { "USD" } else { "credits" })),
            last_updated: Some(ctx.now_iso()),
            notes,
            ..Default::default()
        },
    )
}

fn nn<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    a.filter(|v| !v.is_null()).or(b)
}

/// `parseTraeCnEntitlements`.
pub fn parse_cn(ctx: &Ctx, payload: &Value) -> Vec<Bucket> {
    let Some(root) = rec(Some(payload)) else { return vec![] };
    let now = ctx.now_ms() as f64;
    let packs = pack_list(root);
    let status_ok = |p: &Value| p.get("status").is_none() || p.get("status").and_then(Value::as_f64) == Some(1.0) && p["status"].is_number();
    if let (true, Some(summary)) = (root.get("is_credits_billing") == Some(&Value::Bool(true)), rec(root.get("usage_summary"))) {
        if let (Some(total), Some(used)) = (sn(summary.get("total_amount")).filter(|t| *t > 0.0), sn(summary.get("consumed_amount")).filter(|u| *u >= 0.0)) {
            let labels: Vec<String> = packs
                .iter()
                .filter(|p| p.is_object() && p.get("group_type").and_then(Value::as_f64) == Some(0.0) && p["group_type"].is_number() && status_ok(p))
                .filter_map(|p| non_blank(p.get("display_desc")))
                .collect();
            return vec![cn_row(ctx, used, total, false, (!labels.is_empty()).then(|| labels.join(" · ")))];
        }
    }
    let (mut total, mut used) = (0.0, 0.0);
    for item in &packs {
        let Some(pack) = rec(Some(item)) else { continue };
        if !status_ok(pack) {
            continue;
        }
        let base = rec(pack.get("entitlement_base_info"));
        let quota = rec(base.and_then(|b| b.get("quota")));
        let extra = rec(rec(rec(pack.get("product_extra")).and_then(|p| p.get("subscription_extra"))).and_then(|s| s.get("quota")));
        let Some(limit) = sn(nn(quota.and_then(|q| q.get("credits_limit")), extra.and_then(|e| e.get("credits_limit")))) else { continue };
        let end = ts(base.and_then(|b| b.get("end_time"))).or_else(|| ts(pack.get("expire_time"))).or_else(|| ts(base.and_then(|b| b.get("expire_time"))));
        if end.is_none_or(|e| e <= now) {
            continue;
        }
        if limit == -1.0 {
            return vec![info_bucket(
                ctx,
                &Row {
                    provider: "trae".into(),
                    model_id: "trae-usage".into(),
                    display_name: "Trae".into(),
                    window_label: "Plan allowance".into(),
                    limit_label: Some("Unlimited".into()),
                    notes: Some("Unlimited credits per active plan pack (no fixed quota denominator)".into()),
                    last_updated: Some(iso(now as i64)),
                    ..Default::default()
                },
            )];
        }
        if limit <= 0.0 {
            continue;
        }
        if pack.get("usage").is_some_and(|u| !u.is_null() && !u.is_object()) {
            continue;
        }
        let Some(pu) = optional_amount(rec(pack.get("usage")).and_then(|u| u.get("credits_amount"))) else { continue };
        total += limit;
        used += pu;
    }
    if !total.is_finite() || total <= 0.0 || !used.is_finite() {
        return vec![];
    }
    vec![cn_row(ctx, used, total, root.get("is_dollar_usage_billing") == Some(&Value::Bool(true)), None)]
}

fn business_code(data: &Value) -> Option<f64> {
    rec(Some(data)).and_then(|d| sn(d.get("code"))).filter(|c| *c != 0.0)
}

fn code_reason(code: f64, cn: bool) -> String {
    match code as i64 {
        4014 if code == 4014.0 => DEVICE.into(),
        4008 | 4011 if code.fract() == 0.0 => format!("Trae entitlement rate/quota limited (code {}) — back off and retry later", number(code)),
        1001 if code == 1001.0 => (if cn { CN_SESSION } else { INTL_SESSION }).into(),
        _ => format!("Trae entitlement request rejected (code {})", number(code)),
    }
}

async fn post(ctx: &Ctx, url: String, headers: Vec<(&str, String)>, body: &str) -> Result<Value, Error> {
    let mut req = Request::post(url, Body::Text(body.into())).manual();
    for (k, v) in headers {
        req = req.header(k, v);
    }
    req.timeout_ms = ctx.http.timeout_ms();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

async fn intl(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let token = ctx.var("TRAE_ACCESS_TOKEN").unwrap_or("").trim().to_string();
    if token.is_empty() {
        return Ok(placeholder(ctx, "set TRAE_ACCESS_TOKEN (IDE JWT from Trae intl) for TRAE_REGION=intl"));
    }
    if is_enterprise_jwt(&token) {
        return Ok(placeholder(ctx, ENTERPRISE));
    }
    let base = if ctx.var("TRAE_GLOBAL_CLUSTER").unwrap_or("").trim().to_lowercase() == "us" { "https://api-us-east.trae.ai" } else { "https://api-sg-central.trae.ai" };
    let device = ctx.var("TRAE_DEVICE_ID").unwrap_or("").trim().to_string();
    let mut h = vec![
        ("Content-Type", "application/json".to_string()),
        ("Accept", "application/json".into()),
        ("Authorization", format!("Cloud-IDE-JWT {token}")),
        ("X-Cloudide-Token", token.clone()),
        ("x-ide-token", token.clone()),
        ("x-app-id", APP_ID.into()),
        ("x-app-version", IDE_VERSION.into()),
        ("x-ide-version", IDE_VERSION.into()),
    ];
    if !device.is_empty() {
        h.push(("x-device-id", device));
    }
    let data = post(ctx, format!("{base}/trae/api/v1/pay/user_current_entitlement_list"), h, "{}").await?;
    if let Some(c) = business_code(&data) {
        return Ok(placeholder(ctx, &code_reason(c, false)));
    }
    let rows = parse_intl(ctx, &data);
    Ok(if rows.is_empty() { placeholder(ctx, "Trae intl entitlement response had no active quota pack (shape or limit changed)") } else { rows })
}

async fn cn(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let cookie = ctx.var("TRAE_COOKIE").unwrap_or("").trim().to_string();
    if cookie.is_empty() {
        return Ok(placeholder(ctx, "set TRAE_COOKIE from a signed-in api.trae.cn request for TRAE_REGION=cn"));
    }
    let common = |extra: Option<String>| {
        let mut h = Vec::new();
        if let Some(j) = extra {
            h.push(("Authorization", format!("Cloud-IDE-JWT {j}")));
        }
        h.push(("Cookie", cookie.clone()));
        h.push(("Content-Type", "application/json".to_string()));
        h.push(("Origin", CN_ORIGIN.to_string()));
        h.push(("Referer", format!("{CN_ORIGIN}/")));
        h
    };
    let exchange = post(ctx, format!("{CN_API}/cloudide/api/v3/common/GetUserToken"), common(None), "{}").await?;
    let code1 = business_code(&exchange);
    let jwt = rec(rec(Some(&exchange)).and_then(|e| e.get("Result"))).and_then(|r| r.get("Token")).and_then(Value::as_str).map(str::trim).unwrap_or("").to_string();
    if code1.is_some() || jwt.is_empty() {
        return Ok(placeholder(
            ctx,
            &match code1 {
                Some(c) if c == 4014.0 => DEVICE.to_string(),
                Some(c) if c == 4008.0 || c == 4011.0 => format!("Trae entitlement rate/quota limited (code {}) — back off and retry later", number(c)),
                _ => CN_SESSION.to_string(),
            },
        ));
    }
    if is_enterprise_jwt(&jwt) {
        return Ok(placeholder(ctx, ENTERPRISE));
    }
    let data = post(ctx, format!("{CN_API}/trae/api/v2/pay/user_current_entitlement_list"), common(Some(jwt)), r#"{"require_usage":true,"full_data":true}"#).await?;
    if let Some(c) = business_code(&data) {
        return Ok(placeholder(ctx, &code_reason(c, true)));
    }
    let rows = parse_cn(ctx, &data);
    Ok(if rows.is_empty() { placeholder(ctx, "Trae CN entitlement response had no usable credit quota or active pack data") } else { rows })
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let is_cn = ctx.var("TRAE_REGION").unwrap_or("").trim().to_lowercase() == "cn";
    let r = if is_cn { cn(ctx).await } else { intl(ctx).await };
    Ok(r.unwrap_or_else(|e| {
        let reason = if e.http {
            match e.status.unwrap_or(0) {
                s @ (401 | 403) => format!("Trae credential rejected or expired (HTTP {s}) — refresh {}", if is_cn { "TRAE_COOKIE" } else { "TRAE_ACCESS_TOKEN" }),
                429 => match e.retry_after.filter(|r| *r > 0) {
                    Some(r) => format!("Trae entitlement rate limited (HTTP 429) — retry after {r}s"),
                    None => "Trae entitlement rate limited (HTTP 429)".into(),
                },
                s => format!("Trae entitlement request failed (HTTP {s})"),
            }
        } else {
            "Trae entitlement request failed or timed out".into()
        };
        placeholder(ctx, &reason)
    }))
}
