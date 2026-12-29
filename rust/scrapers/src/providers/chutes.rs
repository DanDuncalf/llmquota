//! Chutes subscription caps, daily invocation quota, and prepaid balance.

use crate::base::{
    account_model_suffix, info_bucket, key_account_name, keyed_accounts, metered_bucket,
    plan_window_bucket, reset_seconds_from, round_money, round_pct, Bucket, ResetInput, Row, Spec,
};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::chatgpt::encode_uri_component;
use crate::providers::util::{
    describe_http_failure, failure_ttl_ms, hash_key, nn, sn, ts, TtlCache, FAILURE_CACHE_TTL_MS,
};
use llmquota_core::json::number;
use llmquota_core::text::to_fixed;
use serde_json::Value;
use std::sync::OnceLock;

const DEFAULT_BASE: &str = "https://api.chutes.ai";
const BAD_BASE: &str = "CHUTES_API_URL must be a valid https:// URL without embedded credentials, query, or fragment";
const SUCCESS_CACHE_TTL_MS: i64 = 60_000;

static CACHE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn cache() -> &'static TtlCache<Vec<Bucket>> {
    CACHE.get_or_init(TtlCache::default)
}

fn fail_placeholder(ctx: &Ctx, id: &str, reason: &str, account: Option<&str>) -> Bucket {
    Spec {
        account: account.map(str::to_string),
        ..Spec::new(id, "chutes", "Chutes", Some("Quota"), "periodic_fixed")
    }
    .unavailable(ctx, reason)
}

/// Validate optional `CHUTES_API_URL` override (must be `https://`, no creds/query/fragment).
pub fn normalize_base(raw: Option<&str>) -> Option<String> {
    let trimmed = raw.unwrap_or("").trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Some(DEFAULT_BASE.to_string());
    }
    let u = reqwest::Url::parse(trimmed).ok()?;
    if u.scheme() != "https" {
        return None;
    }
    if !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return None;
    }
    Some(trimmed.to_string())
}

async fn get_json(ctx: &Ctx, url: &str, key: &str) -> Result<Value, Error> {
    let req = Request::get(url)
        .header("Authorization", format!("Bearer {key}"))
        .header("Accept", "application/json")
        .manual();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

fn next_utc_midnight_ms(now_ms: i64) -> i64 {
    let day = 86_400_000_i64;
    let rem = now_ms.rem_euclid(day);
    now_ms + (day - rem)
}

fn parse_cap_window(
    ctx: &Ctx,
    win: &Value,
    model_id: String,
    window_label: &str,
    account: Option<String>,
    limit_window_hours: Option<f64>,
    now: i64,
) -> Option<Bucket> {
    if !win.is_object() || win.get("uncapped") == Some(&Value::Bool(true)) {
        return None;
    }
    let used = sn(nn(win.get("usage"), win.get("used")))?;
    let cap = sn(nn(win.get("cap"), win.get("limit")))?;
    if cap <= 0.0 || used < 0.0 {
        return None;
    }
    let (reset_in_seconds, resets_at, reset_unknown) = match ts(nn(win.get("reset_at"), win.get("resets_at"))) {
        Some(ms) => {
            let (s, iso_opt) = reset_seconds_from(now, ResetInput { epoch_ms: Some(ms), ..Default::default() });
            (s, iso_opt, false)
        }
        None => (0.0, None, true),
    };
    Some(plan_window_bucket(
        ctx,
        &Row {
            provider: "chutes".into(),
            model_id,
            display_name: "Chutes".into(),
            window_label: window_label.into(),
            account,
            tier_type: "periodic_fixed".into(),
            used_pct: round_pct(100.0 * used / cap),
            reset_in_seconds,
            resets_at,
            reset_unknown,
            limit_window_hours,
            limit_label: Some(format!("${} of ${} used", to_fixed(used, 2), to_fixed(cap, 2))),
            ..Default::default()
        },
    ))
}

#[derive(Debug, Clone, PartialEq)]
pub enum QuotaLimit {
    Unlimited,
    Count(f64),
}

fn parse_quota_value(v: &Value) -> Option<QuotaLimit> {
    match v {
        Value::String(s) if s.trim().eq_ignore_ascii_case("unlimited") => Some(QuotaLimit::Unlimited),
        Value::Object(o) => o.get("quota").and_then(parse_quota_value),
        other => sn(Some(other)).filter(|q| *q > 0.0).map(QuotaLimit::Count),
    }
}

/// Extract `(chute_id, quota)` from `/users/me/quotas` across array, map, or empty shapes.
pub fn pick_quota(data: &Value) -> Option<(String, QuotaLimit)> {
    match data {
        Value::Array(items) => {
            let mut fallback: Option<(String, QuotaLimit)> = None;
            let mut wildcard: Option<(String, QuotaLimit)> = None;
            for item in items {
                let Some(chute_id) = item.get("chute_id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                let Some(limit) = item.get("quota").and_then(parse_quota_value) else {
                    continue;
                };
                if item.get("is_default") == Some(&Value::Bool(true)) {
                    return Some((chute_id.to_string(), limit));
                }
                if chute_id == "*" && wildcard.is_none() {
                    wildcard = Some((chute_id.to_string(), limit));
                } else if fallback.is_none() {
                    fallback = Some((chute_id.to_string(), limit));
                }
            }
            wildcard.or(fallback)
        }
        Value::Object(map) => {
            if let Some(q) = map.get("quota") {
                // Single object shape unlikely, handled via map fallback below if key is real chute_id.
                if map.len() == 1 {
                    return parse_quota_value(q).map(|l| ("*".to_string(), l));
                }
            }
            let mut fallback: Option<(String, QuotaLimit)> = None;
            let mut default_pick: Option<(String, QuotaLimit)> = None;
            for (k, v) in map {
                let chute_id = k.trim();
                if chute_id.is_empty() {
                    continue;
                }
                let Some(limit) = parse_quota_value(v) else {
                    continue;
                };
                if v.is_object() && v.get("is_default") == Some(&Value::Bool(true)) {
                    default_pick = Some((chute_id.to_string(), limit));
                    break;
                }
                if chute_id == "*" {
                    return Some(("*".to_string(), limit));
                }
                if fallback.is_none() {
                    fallback = Some((chute_id.to_string(), limit));
                }
            }
            default_pick.or(fallback)
        }
        _ => None,
    }
}

/// Returns `(rows, explicit_inactive)` from `/users/me/subscription_usage`.
pub fn parse_subscription_usage(
    ctx: &Ctx,
    data: &Value,
    suffix: &str,
    account: Option<String>,
    now: i64,
) -> (Vec<Bucket>, bool) {
    let sub = data.get("subscription");
    let active = sub == Some(&Value::Bool(true))
        || sub.and_then(|s| s.get("active")) == Some(&Value::Bool(true));
    let inactive = sub == Some(&Value::Bool(false))
        || sub.and_then(|s| s.get("active")) == Some(&Value::Bool(false));
    if !active {
        return (Vec::new(), inactive);
    }
    let mut rows = Vec::new();
    if let Some(win) = nn(data.get("four_hour"), nn(data.get("rolling_window"), data.get("rolling"))) {
        if let Some(b) = parse_cap_window(
            ctx,
            win,
            format!("chutes-4h{suffix}"),
            "4h cap",
            account.clone(),
            Some(4.0),
            now,
        ) {
            rows.push(b);
        }
    }
    if let Some(win) = data.get("monthly") {
        if let Some(b) = parse_cap_window(
            ctx,
            win,
            format!("chutes-monthly{suffix}"),
            "Monthly cap",
            account,
            None,
            now,
        ) {
            rows.push(b);
        }
    }
    (rows, false)
}

pub fn build_daily_bucket(
    ctx: &Ctx,
    limit: &QuotaLimit,
    usage_data: Option<&Value>,
    suffix: &str,
    account: Option<String>,
    now: i64,
) -> Option<Bucket> {
    let model_id = format!("chutes-daily{suffix}");
    match limit {
        QuotaLimit::Unlimited => Some(info_bucket(
            ctx,
            &Row {
                provider: "chutes".into(),
                model_id,
                display_name: "Chutes".into(),
                window_label: "Daily quota".into(),
                account,
                notes: Some("Unlimited invocation quota".into()),
                ..Default::default()
            },
        )),
        QuotaLimit::Count(quota) if *quota > 0.0 => {
            let ud = usage_data?;
            let used = sn(Some(ud))
                .or_else(|| sn(nn(ud.get("usage"), nn(ud.get("used"), ud.get("count")))))
                .filter(|u| *u >= 0.0)?;
            let next_ms = next_utc_midnight_ms(now) as f64;
            let (reset_in_seconds, resets_at) =
                reset_seconds_from(now, ResetInput { epoch_ms: Some(next_ms), ..Default::default() });
            Some(plan_window_bucket(
                ctx,
                &Row {
                    provider: "chutes".into(),
                    model_id,
                    display_name: "Chutes".into(),
                    window_label: "Daily quota".into(),
                    account,
                    tier_type: "periodic_fixed".into(),
                    used_pct: round_pct(100.0 * used / quota),
                    reset_in_seconds,
                    resets_at,
                    limit_window_hours: Some(24.0),
                    limit_label: Some(format!("{}/{} requests", number(used), number(*quota))),
                    ..Default::default()
                },
            ))
        }
        _ => None,
    }
}

pub fn build_balance_bucket(
    ctx: &Ctx,
    me: &Value,
    suffix: &str,
    account: Option<String>,
) -> Option<Bucket> {
    let balance = sn(me.get("balance")).filter(|b| *b > 0.0)?;
    Some(metered_bucket(
        ctx,
        &Row {
            provider: "chutes".into(),
            model_id: format!("chutes-balance{suffix}"),
            display_name: "Chutes".into(),
            window_label: "Balance".into(),
            account,
            balance_usd: Some(round_money(balance, 4)),
            backup_enabled: Some(true),
            limit_label: Some("Prepaid credits".into()),
            ..Default::default()
        },
    ))
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "CHUTES_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![fail_placeholder(
            ctx,
            "chutes-quota",
            "set CHUTES_API_KEY (chutes.ai/app → API Keys)",
            None,
        )]);
    }
    let Some(base) = normalize_base(ctx.var("CHUTES_API_URL")) else {
        return Ok(vec![fail_placeholder(ctx, "chutes-quota", BAD_BASE, None)]);
    };
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        let now = ctx.now_ms();
        let cache_key = format!("{}:{suffix}:{base}", hash_key(&acct.key));
        if let Some(cached) = cache().get(&cache_key, now) {
            out.extend(cached);
            continue;
        }
        let sub_url = format!("{base}/users/me/subscription_usage");
        let (rows, ttl) = match get_json(ctx, &sub_url, &acct.key).await {
            Err(e) => (
                vec![fail_placeholder(
                    ctx,
                    &format!("chutes-quota{suffix}"),
                    &describe_http_failure("Chutes", &e),
                    account.as_deref(),
                )],
                failure_ttl_ms(&e),
            ),
            Ok(sub_data) => {
                let (mut rows, inactive) = parse_subscription_usage(ctx, &sub_data, &suffix, account.clone(), now);
                if inactive {
                    if let Ok(quotas_data) = get_json(ctx, &format!("{base}/users/me/quotas"), &acct.key).await {
                        if let Some((chute_id, limit)) = pick_quota(&quotas_data) {
                            let usage_data = match limit {
                                QuotaLimit::Unlimited => None,
                                QuotaLimit::Count(_) => {
                                    let q_url = format!("{base}/users/me/quota_usage/{}", encode_uri_component(&chute_id));
                                    get_json(ctx, &q_url, &acct.key).await.ok()
                                }
                            };
                            if let Some(b) = build_daily_bucket(ctx, &limit, usage_data.as_ref(), &suffix, account.clone(), now) {
                                rows.push(b);
                            }
                        }
                    }
                }
                let mut zero_balance = false;
                if let Ok(me) = get_json(ctx, &format!("{base}/users/me"), &acct.key).await {
                    if sn(me.get("balance")) == Some(0.0) {
                        zero_balance = true;
                    }
                    if let Some(b) = build_balance_bucket(ctx, &me, &suffix, account.clone()) {
                        rows.push(b);
                    }
                }
                if rows.is_empty() {
                    let reason = if inactive || zero_balance {
                        "Chutes balance is $0.00 and no active subscription"
                    } else {
                        "Chutes subscription usage response had unexpected shape (shape changed)"
                    };
                    (
                        vec![fail_placeholder(ctx, &format!("chutes-quota{suffix}"), reason, account.as_deref())],
                        FAILURE_CACHE_TTL_MS,
                    )
                } else {
                    (rows, SUCCESS_CACHE_TTL_MS)
                }
            }
        };
        cache().set(&cache_key, rows.clone(), now + ttl);
        out.extend(rows);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn test_ctx() -> Ctx {
        Ctx::new(HashMap::new(), PathBuf::from("."), PathBuf::from("."))
    }

    #[test]
    fn base_url_requires_https_without_creds() {
        assert_eq!(normalize_base(None).as_deref(), Some("https://api.chutes.ai"));
        assert_eq!(normalize_base(Some("https://chutes.example.com/")).as_deref(), Some("https://chutes.example.com"));
        assert_eq!(normalize_base(Some("http://api.chutes.ai")), None);
        assert_eq!(normalize_base(Some("https://u:p@api.chutes.ai")), None);
        assert_eq!(normalize_base(Some("https://api.chutes.ai?a=1")), None);
        assert_eq!(normalize_base(Some("https://api.chutes.ai#x")), None);
    }

    #[test]
    fn standard_and_custom_subscription() {
        let ctx = test_ctx();
        let now = 1_700_000_000_000_i64;
        let std_sub = json!({
            "subscription": true,
            "four_hour": {"usage": 2.5, "cap": 10.0, "reset_at": "2023-11-15T00:00:00Z"},
            "monthly": {"usage": 25.0, "cap": 100.0}
        });
        let (rows, inactive) = parse_subscription_usage(&ctx, &std_sub, "", None, now);
        assert!(!inactive);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["model_id"], json!("chutes-4h"));
        assert_eq!(rows[0]["capacity"]["used_pct"], json!(25));
        assert_eq!(rows[0]["capacity"]["limit_window_hours"], json!(4));
        assert_eq!(rows[0]["capacity"]["limit_label"], json!("$2.50 of $10.00 used"));
        assert!(rows[0]["capacity"].get("reset_unknown").is_none());
        assert_eq!(rows[1]["model_id"], json!("chutes-monthly"));
        assert_eq!(rows[1]["capacity"]["used_pct"], json!(25));
        assert_eq!(rows[1]["capacity"]["reset_unknown"], json!(true));

        let custom = json!({
            "subscription": {"active": true},
            "rolling_window": {"used": 1.0, "limit": 5.0},
            "monthly": {"uncapped": true, "usage": 12.0, "cap": 50.0}
        });
        let (crows, _) = parse_subscription_usage(&ctx, &custom, "-2", Some("work".into()), now);
        assert_eq!(crows.len(), 1);
        assert_eq!(crows[0]["model_id"], json!("chutes-4h-2"));
        assert_eq!(crows[0]["account"], json!("work"));
        assert_eq!(crows[0]["capacity"]["used_pct"], json!(20));
        assert_eq!(crows[0]["capacity"]["reset_unknown"], json!(true));
    }

    #[test]
    fn inactive_quotas_shapes_and_balance() {
        let ctx = test_ctx();
        let now = 1_700_000_000_000_i64;
        assert_eq!(pick_quota(&json!({})), None);
        assert_eq!(
            pick_quota(&json!([
                {"chute_id": "abc", "is_default": false, "quota": 100},
                {"chute_id": "def", "is_default": true, "quota": 200}
            ])),
            Some(("def".to_string(), QuotaLimit::Count(200.0)))
        );
        assert_eq!(
            pick_quota(&json!({"foo": 50, "*": "unlimited"})),
            Some(("*".to_string(), QuotaLimit::Unlimited))
        );

        let unlim = build_daily_bucket(&ctx, &QuotaLimit::Unlimited, None, "", None, now).unwrap();
        assert_eq!(unlim["info_only"], json!(true));
        assert_eq!(unlim["notes"], json!("Unlimited invocation quota"));

        let daily = build_daily_bucket(&ctx, &QuotaLimit::Count(200.0), Some(&json!({"used": 50})), "", None, now).unwrap();
        assert_eq!(daily["model_id"], json!("chutes-daily"));
        assert_eq!(daily["capacity"]["used_pct"], json!(25));
        assert_eq!(daily["capacity"]["limit_window_hours"], json!(24));
        assert_eq!(daily["capacity"]["limit_label"], json!("50/200 requests"));
        assert_eq!(daily["capacity"]["resets_at"], json!("2023-11-15T00:00:00.000Z"));

        assert!(build_balance_bucket(&ctx, &json!({"balance": 0}), "", None).is_none());
        let bal = build_balance_bucket(&ctx, &json!({"balance": 7.5}), "", None).unwrap();
        assert_eq!(bal["model_id"], json!("chutes-balance"));
        assert_eq!(bal["capacity"]["balance_usd"], json!(7.5));
        assert_eq!(bal["capacity"]["backup_enabled"], json!(true));
    }
}
