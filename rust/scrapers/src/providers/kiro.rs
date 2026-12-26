//! Kiro monthly credits and overage. Port of src/scraper/providers/kiro.ts.

use crate::base::{js_round, metered_bucket, plan_window_bucket, round_money, round_pct, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use llmquota_core::json::number;
use llmquota_core::text::iso;
use serde_json::{json, Map, Value};

fn unavailable(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("kiro-usage", "kiro", "Kiro", Some("Usage"), "periodic_fixed").unavailable(ctx, reason)]
}

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

fn sn(v: Option<&Value>) -> Option<f64> {
    strict_number(v.unwrap_or(&Value::Null))
}

fn prec(b: &Value, p: &str, i: &str) -> Option<f64> {
    sn(b.get(p)).or_else(|| sn(b.get(i)))
}

fn nn<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    a.filter(|v| !v.is_null()).or(b)
}

fn bonus_summary(bonuses: Option<&Value>) -> Option<String> {
    let list = bonuses.and_then(Value::as_array).filter(|a| !a.is_empty())?;
    let parts: Vec<String> = list
        .iter()
        .map(|e| {
            let b = rec(Some(e));
            let name = b.and_then(|b| b.get("displayName")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Bonus pack");
            let used = b.and_then(|b| prec(b, "currentUsageWithPrecision", "currentUsage"));
            let limit = b.and_then(|b| prec(b, "usageLimitWithPrecision", "usageLimit"));
            let exp = b.and_then(|b| sn(b.get("expiresAt"))).filter(|s| (1e9..=4.1e9).contains(s)).map(|s| iso((s * 1000.0) as i64)).unwrap_or_else(|| "unknown".into());
            let f = |x: Option<f64>| x.map(number).unwrap_or_else(|| "unknown".into());
            format!("{name}: {} / {} credits, expires {exp}", f(used), f(limit))
        })
        .collect();
    Some(format!("Bonus packs (independent expiry, not monthly reset): {}", parts.join("; ")))
}

/// `parseKiroUsageLimits`.
pub fn parse(ctx: &Ctx, payload: &Value) -> Vec<Bucket> {
    let Some(root) = rec(Some(payload)) else { return unavailable(ctx, "Kiro usage response schema mismatch") };
    let Some(list) = root.get("usageBreakdownList").and_then(Value::as_array) else { return unavailable(ctx, "Kiro usage response schema mismatch") };
    let credits: Vec<&Value> = list.iter().filter(|e| e.is_object() && e.get("resourceType").and_then(Value::as_str) == Some("CREDIT")).collect();
    if credits.len() != 1 {
        return unavailable(ctx, "Kiro usage response schema mismatch");
    }
    let b = credits[0];
    let total = prec(b, "currentUsageWithPrecision", "currentUsage");
    let over = prec(b, "currentOveragesWithPrecision", "currentOverages").unwrap_or(0.0);
    let limit = prec(b, "usageLimitWithPrecision", "usageLimit");
    let (Some(total), Some(limit)) = (total, limit.filter(|l| *l > 0.0)) else { return unavailable(ctx, "Kiro monthly credit usage/limit invalid") };
    if over < 0.0 {
        return unavailable(ctx, "Kiro monthly credit usage/limit invalid");
    }
    let plan_used = total - over;
    if !plan_used.is_finite() || plan_used < 0.0 {
        return unavailable(ctx, "Kiro monthly credit usage/limit invalid");
    }
    let Some(end) = sn(nn(b.get("nextDateReset"), root.get("nextDateReset"))).filter(|s| (1e9..=4.1e9).contains(s)).map(|s| s * 1000.0) else {
        return unavailable(ctx, "Kiro monthly reset timestamp missing or invalid");
    };
    let bonus = bonus_summary(b.get("bonuses"));
    let over_bonus = plan_used > limit;
    if over_bonus && bonus.is_none() {
        return unavailable(ctx, "Kiro plan usage exceeds monthly limit without bonus credits");
    }
    let title_raw = nn(rec(root.get("subscriptionInfo")).and_then(|s| s.get("subscriptionTitle")), root.get("subscriptionTitle"));
    let title = title_raw.and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let plan_label = title.clone().unwrap_or_else(|| "Kiro".into());
    let resets_at = iso(end as i64);
    let base_label = format!("{} / {} credits · {plan_label}", number(plan_used), number(limit));
    let base_note = format!("{plan_label} monthly credits (plan-only excludes overage)");
    let now = ctx.now_ms() as f64;
    let mut monthly = plan_window_bucket(
        ctx,
        &Row {
            provider: "kiro".into(),
            model_id: "kiro-monthly".into(),
            display_name: "Kiro · Monthly credits".into(),
            window_label: "Monthly credits".into(),
            tier_type: "periodic_fixed".into(),
            used_pct: round_pct((plan_used / limit) * 100.0),
            reset_in_seconds: js_round((end - now) / 1000.0).max(0.0),
            resets_at: Some(resets_at.clone()),
            limit_label: Some(if over_bonus { format!("{base_label} (includes bonus credits)") } else { base_label }),
            last_updated: Some(iso(now as i64)),
            notes: Some(match &bonus {
                Some(bn) => format!("{base_note}; {bn}"),
                None => base_note,
            }),
            ..Default::default()
        },
    );
    let mut ren = Map::new();
    ren.insert("at".into(), json!(resets_at));
    ren.insert("cycle".into(), json!("monthly"));
    if let Some(t) = &title {
        ren.insert("plan".into(), json!(t));
    }
    ren.insert("source".into(), json!("provider_api"));
    monthly["renewal"] = Value::Object(ren);
    let mut rows = vec![monthly];
    if let Some(oc) = sn(b.get("overageCharges")).filter(|o| *o >= 0.0) {
        let cap = prec(b, "overageCapWithPrecision", "overageCap").filter(|c| *c >= 0.0);
        let rate = sn(b.get("overageRate")).filter(|r| *r >= 0.0);
        let mut parts = Vec::new();
        if let Some(c) = cap {
            parts.push(format!("Cap {} credits", number(c)));
        }
        if let Some(r) = rate {
            parts.push(format!("${}/credit", number(r)));
        }
        let status = rec(root.get("overageConfiguration")).and_then(|o| o.get("overageStatus")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("UNKNOWN");
        rows.push(metered_bucket(
            ctx,
            &Row {
                provider: "kiro".into(),
                model_id: "kiro-overage".into(),
                display_name: "Kiro · Overage".into(),
                window_label: "Overage".into(),
                spend_usd: Some(round_money(oc, 4)),
                limit_label: (!parts.is_empty()).then(|| parts.join(" · ")),
                last_updated: Some(iso(now as i64)),
                notes: Some(format!("Overage billing status: {status} (postpaid spend, not prepaid backup)")),
                ..Default::default()
            },
        ));
    }
    rows
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let key = ctx.var("KIRO_API_KEY").map(str::trim).unwrap_or("").to_string();
    if key.is_empty() {
        return Ok(unavailable(ctx, "set KIRO_API_KEY from app.kiro.dev API Keys"));
    }
    let mut req = Request::post("https://q.us-east-1.amazonaws.com/", Body::Text(r#"{"origin":"AI_EDITOR","resourceType":"AGENTIC_REQUEST"}"#.into()))
        .header("Content-Type", "application/x-amz-json-1.0")
        .header("X-Amz-Target", "AmazonCodeWhispererService.GetUsageLimits")
        .header("tokentype", "API_KEY")
        .header("Authorization", format!("Bearer {key}"))
        .manual();
    req.timeout_ms = ctx.http.timeout_ms();
    match ctx.http.json_meta_as_is(req, ctx.now_ms()).await {
        Ok((data, _)) => Ok(parse(ctx, &data)),
        Err(e) if e.http => {
            let st = e.status.unwrap_or(0);
            Ok(unavailable(
                ctx,
                &match st {
                    401 | 403 => "Kiro key rejected (HTTP 401/403)".to_string(),
                    429 => match e.retry_after {
                        Some(r) => format!("Kiro quota rate limited (HTTP 429) — retry after {r}s"),
                        None => "Kiro quota rate limited (HTTP 429)".into(),
                    },
                    300..=399 => format!("Kiro quota returned an unexpected redirect (HTTP {st}) — refused to follow"),
                    _ => format!("Kiro quota request failed (HTTP {st})"),
                },
            ))
        }
        Err(_) => Ok(unavailable(ctx, "Kiro quota request failed or timed out")),
    }
}
