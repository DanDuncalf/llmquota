//! Windsurf / Devin quota windows and on-demand credits.
//! Port of src/scraper/providers/windsurf.ts.

use crate::base::{js_round, metered_bucket, plan_window_bucket, round_money, round_pct, strict_number, timestamp_ms_from, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use llmquota_core::text::{iso, parse_ms};
use serde_json::{json, Map, Value};

const ROUTE_A_HOST: &str = "https://app.devin.ai";
const ROUTE_B_URL: &str = "https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus";

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

/// `/([zZ]|[+-]\d{2}:?\d{2})$/`
fn has_tz(s: &str) -> bool {
    let b = s.as_bytes();
    if b.last().is_some_and(|c| *c == b'z' || *c == b'Z') {
        return true;
    }
    let d = |c: &u8| c.is_ascii_digit();
    let n = b.len();
    let tail = |k: usize| n >= k && matches!(b[n - k], b'+' | b'-');
    (tail(5) && b[n - 4..].iter().all(d)) || (tail(6) && d(&b[n - 5]) && d(&b[n - 4]) && b[n - 3] == b':' && d(&b[n - 2]) && d(&b[n - 1]))
}

fn reset_ms(raw: Option<&Value>, now: f64) -> Option<f64> {
    let raw = raw.unwrap_or(&Value::Null);
    if let Value::String(s) = raw {
        if strict_number(raw).is_none() && !has_tz(s.trim()) {
            return None;
        }
    }
    timestamp_ms_from(raw).filter(|m| *m > now)
}

fn used_pct(raw: Option<&Value>) -> Option<f64> {
    let n = strict_number(raw.unwrap_or(&Value::Null)).filter(|n| *n >= 0.0 && *n <= 100.0001)?;
    Some(round_pct(n.min(100.0)))
}

fn overage_row(ctx: &Ctx, usd: f64) -> Bucket {
    metered_bucket(
        ctx,
        &Row {
            provider: "windsurf".into(),
            model_id: "windsurf-overage".into(),
            display_name: "Windsurf · On-demand credits".into(),
            window_label: "On-demand credits".into(),
            balance_usd: Some(usd),
            backup_enabled: Some(usd > 0.0),
            last_updated: Some(ctx.now_iso()),
            notes: Some("Rolls over; spent after included quota".into()),
            ..Default::default()
        },
    )
}

fn window_unavailable(ctx: &Ctx, id: &str, label: &str, reason: &str) -> Bucket {
    Spec::new(id, "windsurf", &format!("Windsurf · {label}"), Some(label), "periodic_fixed").unavailable(ctx, reason)
}

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("windsurf-quota", "windsurf", "Windsurf", Some("Windsurf quota"), "periodic_fixed").unavailable(ctx, reason)]
}

/// `parseWindsurfQuotaUsage`.
pub fn parse_quota(ctx: &Ctx, payload: Option<&Value>, renewal: Option<Value>) -> Vec<Bucket> {
    let Some(root) = rec(payload) else { return vec![] };
    let now = ctx.now_ms() as f64;
    let t = |k: &str| root.get(k) == Some(&Value::Bool(true));
    let mut rows: Vec<Bucket> = Vec::new();
    if t("is_quota_plan") && root.get("has_quota_allocation") != Some(&Value::Bool(false)) {
        let windows = [
            ("windsurf-daily", "Daily", 24.0, t("hide_daily_quota"), used_pct(root.get("daily_percentage")), reset_ms(root.get("daily_reset_at"), now)),
            ("windsurf-weekly", "Weekly", 168.0, t("hide_weekly_quota"), used_pct(root.get("weekly_percentage")), reset_ms(root.get("weekly_reset_at"), now)),
        ];
        for (id, label, hours, hidden, pct, end) in windows {
            if hidden {
                continue;
            }
            let lower = label.to_lowercase();
            match (pct, end) {
                (None, _) => rows.push(window_unavailable(ctx, id, label, &format!("Windsurf {lower} percentage missing or invalid"))),
                (_, None) => rows.push(window_unavailable(ctx, id, label, &format!("Windsurf {lower} reset timestamp missing, invalid, or in the past"))),
                (Some(p), Some(e)) => rows.push(plan_window_bucket(
                    ctx,
                    &Row {
                        provider: "windsurf".into(),
                        model_id: id.into(),
                        display_name: format!("Windsurf · {label}"),
                        window_label: label.into(),
                        tier_type: "periodic_fixed".into(),
                        used_pct: p,
                        reset_in_seconds: js_round((e - now) / 1000.0).max(0.0),
                        resets_at: Some(iso(e as i64)),
                        limit_window_hours: Some(hours),
                        last_updated: Some(iso(now as i64)),
                        ..Default::default()
                    },
                )),
            }
        }
        if let Some(r) = renewal {
            if let Some(row) = rows.iter_mut().find(|r| r["tier_type"] != "metered" && r.get("unavailable") != Some(&Value::Bool(true))) {
                row["renewal"] = r;
            }
        }
    }
    let dollars = strict_number(root.get("overage_balance").unwrap_or(&Value::Null));
    let cents = if dollars.is_none() { strict_number(root.get("overage_balance_cents").unwrap_or(&Value::Null)) } else { None };
    if let Some(b) = dollars.or(cents.map(|c| c / 100.0)).filter(|b| *b > 0.0) {
        let r = round_money(b, 4);
        if r > 0.0 {
            rows.push(overage_row(ctx, r));
        }
    }
    rows
}

/// `windsurfOrgPath`: (path segment, x-cog-org-id, alternate path).
pub fn org_path(input: &str) -> (String, Option<String>, Option<String>) {
    let i = input.trim();
    if let Some(inner) = i.strip_prefix("organizations/") {
        return (i.into(), (!inner.is_empty()).then(|| inner.to_string()), None);
    }
    if i.starts_with("org/") {
        return (i.into(), None, None);
    }
    if i.starts_with("org_") || i.starts_with("org-") {
        return (format!("organizations/{i}"), Some(i.into()), Some(format!("org/{i}")));
    }
    (format!("org/{i}"), None, Some(format!("organizations/{i}")))
}

fn route_b_parts(payload: Option<&Value>) -> (Option<&Value>, Option<&Value>) {
    let root = rec(payload);
    let status = root.and_then(|r| rec(r.get("planStatus")));
    let info = root.and_then(|r| rec(r.get("planInfo")).or_else(|| status.and_then(|s| rec(s.get("planInfo")))));
    (status, info)
}

fn plan_end_renewal(ctx: &Ctx, payload: Option<&Value>, secret: Option<&str>) -> Option<Value> {
    let (status, info) = route_b_parts(payload);
    let end_raw = status.and_then(|s| s.get("planEnd")).filter(|v| !v.is_null()).or_else(|| info.and_then(|i| i.get("planEnd")));
    let end = timestamp_ms_from(end_raw.unwrap_or(&Value::Null)).filter(|e| *e > ctx.now_ms() as f64)?;
    let name = info.and_then(|i| i.get("planName")).and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).filter(|n| !secret.is_some_and(|s| !s.is_empty() && n.contains(s)));
    let mut m = Map::new();
    m.insert("at".into(), json!(iso(end as i64)));
    m.insert("cycle".into(), json!("monthly"));
    if let Some(n) = name {
        m.insert("plan".into(), json!(n));
    }
    m.insert("source".into(), json!("provider_api"));
    Some(Value::Object(m))
}

fn legacy_credits(ctx: &Ctx, payload: Option<&Value>) -> Vec<Bucket> {
    let (status, info) = route_b_parts(payload);
    let (Some(status), Some(info)) = (status, info) else { return vec![] };
    if info.get("billingStrategy").and_then(Value::as_str) != Some("BILLING_STRATEGY_CREDITS") {
        return vec![];
    }
    let monthly = strict_number(info.get("monthlyPromptCredits").unwrap_or(&Value::Null));
    let used = strict_number(status.get("usedPromptCredits").unwrap_or(&Value::Null));
    let (Some(monthly), Some(used)) = (monthly.filter(|m| *m > 0.0), used.filter(|u| *u >= 0.0)) else { return vec![] };
    let Some(renewal) = plan_end_renewal(ctx, payload, None) else { return vec![] };
    let end = parse_ms(renewal["at"].as_str().unwrap_or("")).unwrap_or(0) as f64;
    let now = ctx.now_ms() as f64;
    let mut row = plan_window_bucket(
        ctx,
        &Row {
            provider: "windsurf".into(),
            model_id: "windsurf-monthly-credits".into(),
            display_name: "Windsurf · Monthly credits".into(),
            window_label: "Monthly credits".into(),
            tier_type: "periodic_fixed".into(),
            used_pct: round_pct((used / monthly) * 100.0),
            reset_in_seconds: js_round((end - now) / 1000.0).max(0.0),
            resets_at: Some(iso(end as i64)),
            last_updated: Some(iso(now as i64)),
            ..Default::default()
        },
    );
    row["renewal"] = renewal;
    vec![row]
}

fn error_reason(e: &Error) -> String {
    if !e.http {
        return "Windsurf quota request failed or timed out".into();
    }
    match e.status.unwrap_or(0) {
        401 | 403 => "run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)".into(),
        429 => match e.retry_after {
            Some(r) => format!("Windsurf quota rate limited (HTTP 429) — retry after {r}s"),
            None => "Windsurf quota rate limited (HTTP 429)".into(),
        },
        s @ 300..=399 => format!("Windsurf quota returned an unexpected redirect (HTTP {s}) — refused to follow"),
        s => format!("Windsurf quota request failed (HTTP {s})"),
    }
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let api_key = ctx.var("WINDSURF_API_KEY").map(str::trim).unwrap_or("").to_string();
    let org_input = ctx.var("DEVIN_ORG_ID").map(str::trim).unwrap_or("").to_string();
    if api_key.is_empty() {
        return Ok(placeholder(ctx, "set WINDSURF_API_KEY from devin auth login CLI credentials"));
    }
    if org_input.is_empty() {
        return Ok(placeholder(ctx, "set DEVIN_ORG_ID for Windsurf quota"));
    }
    let (path, header_id, alt) = org_path(&org_input);
    let get_a = |seg: String| {
        let mut req = Request::get(format!("{ROUTE_A_HOST}/api/{seg}/billing/quota/usage")).header("Authorization", format!("Bearer {api_key}")).header("Accept", "application/json").manual();
        if let Some(h) = &header_id {
            req = req.header("x-cog-org-id", h.clone());
        }
        req.timeout_ms = ctx.http.timeout_ms();
        async move { ctx.http.json_meta_as_is(req, ctx.now_ms()).await.map(|r| r.0) }
    };
    let route_a = match get_a(path.clone()).await {
        Ok(v) => v,
        Err(e) if e.http && e.status == Some(404) && alt.as_ref().is_some_and(|a| *a != path) => match get_a(alt.clone().unwrap()).await {
            Ok(v) => v,
            Err(e2) => return Ok(placeholder(ctx, &error_reason(&e2))),
        },
        Err(e) => return Ok(placeholder(ctx, &error_reason(&e))),
    };
    let body = json!({ "metadata": { "apiKey": api_key, "ideName": "devin", "ideVersion": "1.108.2", "extensionName": "devin", "extensionVersion": "1.108.2", "locale": "en" } });
    let mut req = Request::post(ROUTE_B_URL, Body::Text(llmquota_core::json::stringify(&body)))
        .header("Content-Type", "application/json")
        .header("Connect-Protocol-Version", "1")
        .header("Accept", "application/json")
        .manual();
    req.timeout_ms = ctx.http.timeout_ms();
    let route_b = ctx.http.json_meta_as_is(req, ctx.now_ms()).await.ok().map(|r| r.0);

    let legacy: Vec<Bucket> = legacy_credits(ctx, route_b.as_ref())
        .into_iter()
        .map(|mut row| {
            if row["renewal"].get("plan").and_then(Value::as_str).is_some_and(|p| p.contains(&api_key)) {
                if let Some(m) = row["renewal"].as_object_mut() {
                    m.shift_remove("plan");
                }
            }
            row
        })
        .collect();
    let renewal = if legacy.is_empty() { plan_end_renewal(ctx, route_b.as_ref(), Some(&api_key)) } else { None };
    let mut combined = parse_quota(ctx, Some(&route_a), if legacy.is_empty() { renewal } else { None });
    combined.extend(legacy);
    let root_a = rec(Some(&route_a));
    if let Some(r) = root_a {
        if r.get("overage_balance").is_none() && r.get("overage_balance_cents").is_none() && !combined.iter().any(|b| b["model_id"] == "windsurf-overage") {
            let (status, _) = route_b_parts(route_b.as_ref());
            if let Some(m) = status.and_then(|s| strict_number(s.get("overageBalanceMicros").unwrap_or(&Value::Null))).filter(|m| *m > 0.0) {
                let usd = round_money(m / 1_000_000.0, 4);
                if usd > 0.0 {
                    combined.push(overage_row(ctx, usd));
                }
            }
        }
    }
    if combined.is_empty() {
        return Ok(placeholder(ctx, if root_a.is_none() { "invalid Windsurf quota response" } else { "Windsurf plan has no active quota allocation or positive overage balance" }));
    }
    Ok(combined)
}
