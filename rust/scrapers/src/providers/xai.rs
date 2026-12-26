//! Grok (xAI consumer) billing pools and prepaid wallet.
//! Port of src/scraper/providers/xai.ts.

use crate::base::{js_round, metered_bucket, plan_window_bucket, round_money, round_pct, strict_number, timestamp_ms_from, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use llmquota_core::json::number;
use llmquota_core::text::{iso, parse_ms};
use serde_json::Value;

const MISSING: &str = "No Grok OAuth token found — run grok login or set GROK_OAUTH_TOKEN";
const FALLBACK_TTL_MS: f64 = 30.0 * 24.0 * 3600.0 * 1000.0;

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("xai-billing", "xai", "Grok", Some("Billing"), "periodic_fixed").unavailable(ctx, reason)]
}

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

/// `extractGrokOauthToken`.
pub fn extract_token(auth: &Value, now: f64) -> Option<String> {
    let m = auth.as_object()?;
    for (k, e) in m {
        if !k.starts_with("https://auth.x.ai::") || !e.is_object() || e.get("auth_mode").and_then(Value::as_str) != Some("oidc") {
            continue;
        }
        if e.get("principal_type").and_then(Value::as_str) == Some("Team") || rec(e.get("metadata")).and_then(|m| m.get("principal_type")).and_then(Value::as_str) == Some("Team") {
            continue;
        }
        let Some(token) = e.get("key").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()) else { continue };
        if let Some(exp) = e.get("expires_at") {
            if timestamp_ms_from(exp).is_none_or(|x| x <= now) {
                continue;
            }
        } else if timestamp_ms_from(e.get("create_time").unwrap_or(&Value::Null)).is_none_or(|c| c + FALLBACK_TTL_MS <= now) {
            continue;
        }
        return Some(token.to_string());
    }
    None
}

struct Period {
    end: f64,
    hours: f64,
}

fn period(s: Option<&Value>, e: Option<&Value>) -> Option<Period> {
    let (s, e) = (parse_ms(s?.as_str()?)? as f64, parse_ms(e?.as_str()?)? as f64);
    (e > s).then(|| Period { end: e, hours: (e - s) / 3_600_000.0 })
}

fn product_notes(usage: Option<&Value>, pct: Option<f64>) -> Option<String> {
    let pct = pct?;
    let list = usage?.as_array()?;
    let (mut parts, mut sum) = (Vec::new(), 0.0);
    for it in list {
        let Some(product) = it.get("product").and_then(Value::as_str).filter(|_| it.is_object()) else { continue };
        let Some(n) = strict_number(it.get("usagePercent").unwrap_or(&Value::Null)).filter(|n| *n >= 0.0) else { continue };
        let cleaned: String = product.trim().chars().filter(|c| c.is_ascii_alphanumeric() || " _.-".contains(*c)).collect();
        let label: String = cleaned.encode_utf16().take(40).collect::<Vec<_>>().iter().map(|u| char::from(*u as u8)).collect::<String>().trim().to_string();
        if label.is_empty() {
            continue;
        }
        parts.push(format!("{label} {}%", number(round_pct(n))));
        sum += n;
    }
    (!parts.is_empty() && (sum - pct).abs() <= 1.0).then(|| format!("{} of pool", parts.join(" · ")))
}

fn plan_row(ctx: &Ctx, weekly: bool, used: f64, p: &Period, plan: &str, notes: Option<String>) -> Bucket {
    let now = ctx.now_ms() as f64;
    plan_window_bucket(
        ctx,
        &Row {
            provider: "xai".into(),
            model_id: if weekly { "xai-weekly" } else { "xai-monthly" }.into(),
            display_name: "Grok".into(),
            window_label: if weekly { "Weekly" } else { "Monthly" }.into(),
            tier_type: "periodic_fixed".into(),
            used_pct: used,
            reset_in_seconds: js_round((p.end - now) / 1000.0).max(0.0),
            resets_at: Some(iso(p.end as i64)),
            limit_window_hours: Some(js_round(p.hours * 10.0) / 10.0),
            last_updated: Some(iso(now as i64)),
            limit_label: (!plan.is_empty()).then(|| plan.to_string()),
            notes,
            ..Default::default()
        },
    )
}

/// `parseGrokBilling`.
pub fn parse(ctx: &Ctx, payload: &Value, plan_label: Option<&str>) -> Vec<Bucket> {
    let Some(cfg) = rec(rec(Some(payload)).and_then(|p| p.get("config"))) else { return vec![] };
    let plan: String = plan_label.map(|p| p.trim().chars().take(40).collect::<String>().trim().to_string()).unwrap_or_default();
    let raw_pct = strict_number(cfg.get("creditUsagePercent").unwrap_or(&Value::Null));
    let valid = raw_pct.filter(|p| (0.0..=100.0).contains(p));
    let notes = product_notes(cfg.get("productUsage"), valid);
    let is_weekly = |h: f64| (160.0..=176.0).contains(&h);
    let mut plan_row_v = None;
    if cfg.get("isUnifiedBillingUser") == Some(&Value::Bool(false)) {
        let limit = rec(cfg.get("monthlyLimit")).and_then(|m| strict_number(m.get("val").unwrap_or(&Value::Null)));
        let used = rec(cfg.get("used")).and_then(|m| strict_number(m.get("val").unwrap_or(&Value::Null)));
        let p = period(cfg.get("billingPeriodStart"), cfg.get("billingPeriodEnd"));
        if let (Some(l), Some(u), Some(p)) = (limit.filter(|l| *l > 0.0), used.filter(|u| *u >= 0.0), p) {
            plan_row_v = Some(plan_row(ctx, is_weekly(p.hours), round_pct((u / l) * 100.0), &p, &plan, notes.clone()));
        }
    } else {
        let po = rec(cfg.get("currentPeriod"));
        let p = po.and_then(|o| period(o.get("start"), o.get("end")));
        let kind = match (&p, po) {
            (Some(p), Some(o)) => match o.get("type").and_then(Value::as_str) {
                Some("USAGE_PERIOD_TYPE_WEEKLY") => Some(true),
                Some("USAGE_PERIOD_TYPE_MONTHLY") => Some(false),
                _ if is_weekly(p.hours) => Some(true),
                _ if (28.0 * 24.0..=32.0 * 24.0).contains(&p.hours) => Some(false),
                _ => None,
            },
            _ => None,
        };
        let used = if cfg.get("creditUsagePercent").is_none() {
            (cfg.get("isUnifiedBillingUser") == Some(&Value::Bool(true))).then_some(0.0)
        } else {
            valid.map(round_pct)
        };
        if let (Some(p), Some(w), Some(u)) = (p, kind, used) {
            plan_row_v = Some(plan_row(ctx, w, u, &p, &plan, notes.clone()));
        }
    }
    let mut rows: Vec<Bucket> = plan_row_v.into_iter().collect();
    if let Some(pb) = rec(cfg.get("prepaidBalance")) {
        let cents = match pb.get("val") {
            None => Some(0.0),
            Some(v) => strict_number(v),
        };
        if let Some(usd) = cents.filter(|c| *c > 0.0).map(|c| round_money(c / 100.0, 4)).filter(|u| *u > 0.0) {
            rows.push(metered_bucket(
                ctx,
                &Row {
                    provider: "xai".into(),
                    model_id: "xai-prepaid".into(),
                    display_name: "Grok".into(),
                    window_label: "Prepaid wallet".into(),
                    balance_usd: Some(usd),
                    last_updated: Some(ctx.now_iso()),
                    notes: Some("Prepaid wallet balance; spendability as paid overflow unverified".into()),
                    ..Default::default()
                },
            ));
        }
    }
    rows
}

async fn get(ctx: &Ctx, url: &str, token: &str) -> Result<Value, Error> {
    let mut req = Request::get(url).header("Authorization", format!("Bearer {token}")).header("x-xai-token-auth", "xai-grok-cli").header("Accept", "application/json").manual();
    req.timeout_ms = ctx.http.timeout_ms();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let mut token = ctx.var("GROK_OAUTH_TOKEN").unwrap_or("").trim().to_string();
    if token.is_empty() {
        let explicit = ctx.var("GROK_AUTH_PATH").unwrap_or("").trim().to_string();
        let home = ctx.var("GROK_HOME").unwrap_or("").trim().to_string();
        let path = if !explicit.is_empty() {
            explicit.into()
        } else if !home.is_empty() {
            std::path::PathBuf::from(home).join("auth.json")
        } else {
            ctx.home.join(".grok").join("auth.json")
        };
        let Ok(text) = std::fs::read_to_string(&path) else { return Ok(placeholder(ctx, MISSING)) };
        let Ok(auth) = llmquota_core::jsparse::parse(&text) else { return Ok(placeholder(ctx, MISSING)) };
        let Some(t) = extract_token(&auth, ctx.now_ms() as f64) else { return Ok(placeholder(ctx, MISSING)) };
        token = t;
    }
    let billing = match get(ctx, "https://cli-chat-proxy.grok.com/v1/billing?format=credits", &token).await {
        Ok(b) => b,
        Err(e) => {
            let reason = if e.http {
                match e.status.unwrap_or(0) {
                    401 => "Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN".to_string(),
                    403 => "Grok OAuth token forbidden (HTTP 403) — check plan access or run grok login".into(),
                    429 => match e.retry_after.filter(|r| *r > 0) {
                        Some(r) => format!("Grok billing rate limit (HTTP 429) — retry in {r}s"),
                        None => "Grok billing rate limit (HTTP 429)".into(),
                    },
                    s => format!("Grok billing request failed (HTTP {s})"),
                }
            } else {
                "Grok billing request failed or timed out".into()
            };
            return Ok(placeholder(ctx, &reason));
        }
    };
    let plan = get(ctx, "https://cli-chat-proxy.grok.com/v1/settings", &token)
        .await
        .ok()
        .and_then(|s| s.get("subscription_tier_display").filter(|_| s.is_object()).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string));
    let rows = parse(ctx, &billing, plan.as_deref());
    Ok(if rows.is_empty() { placeholder(ctx, "Grok billing response had no usable pool or wallet data") } else { rows })
}
