//! Requesty prepaid balance (management key) and MTD spend fallback (inference key).

use crate::base::{
    account_model_suffix, info_bucket, key_account_name, keyed_accounts, metered_bucket, round_money,
    strict_number, Bucket, Row, Spec,
};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::util::{
    describe_http_failure, failure_ttl_ms, hash_key, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS,
};
use llmquota_core::text::to_fixed;
use serde_json::Value;
use std::sync::OnceLock;

const ORG_URL: &str = "https://api-v2.requesty.ai/v1/manage/org";
const SELF_URL: &str = "https://api-v2.requesty.ai/v1/manage/apikey/self";

static CACHE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn cache() -> &'static TtlCache<Vec<Bucket>> {
    CACHE.get_or_init(TtlCache::default)
}

fn fail(ctx: &Ctx, id: &str, label: &str, reason: &str, account: Option<&str>) -> Bucket {
    Spec { account: account.map(str::to_string), ..Spec::new(id, "requesty", "Requesty", Some(label), "metered") }
        .unavailable(ctx, reason)
}

async fn get_json(ctx: &Ctx, url: &str, key: &str) -> Result<Value, Error> {
    let req = Request::get(url)
        .header("Authorization", format!("Bearer {key}"))
        .header("Accept", "application/json")
        .manual();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

fn clean_label(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.chars().take(64).collect())
    }
}

/// Build the balance row (or unavailable when balance <= 0) from `/v1/manage/org` and optional `/v1/manage/apikey/self`.
pub fn build_org_bucket(
    ctx: &Ctx,
    org: &Value,
    self_key: Option<&Value>,
    id: &str,
    account: Option<String>,
) -> Result<Bucket, &'static str> {
    let Some(balance) = org.get("balance").and_then(|v| strict_number(v)) else {
        return Err("Requesty org response had no valid balance (shape changed)");
    };
    if balance <= 0.0 {
        return Ok(fail(
            ctx,
            id,
            "Balance",
            &format!("Requesty balance is ${} — top up to use it as backup", to_fixed(balance, 2)),
            account.as_deref(),
        ));
    }
    let monthly_spend = self_key
        .and_then(|k| k.get("monthly_spend"))
        .and_then(|v| strict_number(v))
        .filter(|s| *s >= 0.0);
    let monthly_limit = self_key
        .and_then(|k| k.get("monthly_limit"))
        .and_then(|v| strict_number(v))
        .filter(|l| *l > 0.0);
    let org_name = clean_label(org.get("name"));
    let key_name = self_key.and_then(|k| clean_label(k.get("name")));

    let mut notes: Vec<String> = Vec::new();
    if let Some(name) = org_name {
        notes.push(name);
    }
    if let Some(spend) = monthly_spend {
        let seg = match key_name {
            Some(kn) => format!("key {kn} MTD ${}", to_fixed(spend, 2)),
            None => format!("key MTD ${}", to_fixed(spend, 2)),
        };
        notes.push(seg);
    } else if let Some(kn) = key_name {
        notes.push(format!("key {kn}"));
    }
    if let Some(lim) = monthly_limit {
        notes.push(format!("cap ${}", to_fixed(lim, 2)));
    }
    let note_str = if notes.is_empty() {
        format!("${} available", to_fixed(balance, 2))
    } else {
        notes.join(" · ")
    };

    Ok(metered_bucket(
        ctx,
        &Row {
            provider: "requesty".into(),
            model_id: id.into(),
            display_name: "Requesty".into(),
            window_label: "Balance".into(),
            account,
            balance_usd: Some(round_money(balance, 4)),
            spend_usd: monthly_spend.map(|s| round_money(s, 4)),
            spend_period_label: monthly_spend.map(|_| "this month".into()),
            backup_enabled: Some(true),
            limit_label: Some("Prepaid credits".into()),
            notes: Some(note_str),
            ..Default::default()
        },
    ))
}

/// Build the spend-only `info_bucket` from `/v1/manage/apikey/self` (inference key fallback on HTTP 403).
pub fn build_spend_bucket(
    ctx: &Ctx,
    self_key: &Value,
    id: &str,
    account: Option<String>,
) -> Result<Bucket, &'static str> {
    let Some(spend) = self_key
        .get("monthly_spend")
        .and_then(|v| strict_number(v))
        .filter(|s| *s >= 0.0)
    else {
        return Err("Requesty key response had no valid monthly_spend (shape changed)");
    };
    let monthly_limit = self_key
        .get("monthly_limit")
        .and_then(|v| strict_number(v))
        .filter(|l| *l > 0.0);
    let mut notes: Vec<String> = Vec::new();
    if let Some(name) = clean_label(self_key.get("name")) {
        notes.push(format!("key {name}"));
    }
    if let Some(lim) = monthly_limit {
        notes.push(format!("cap ${}", to_fixed(lim, 2)));
    }
    notes.push("inference key — use a management key for org balance".to_string());
    Ok(info_bucket(
        ctx,
        &Row {
            provider: "requesty".into(),
            model_id: id.into(),
            display_name: "Requesty".into(),
            window_label: "Month-to-date spend".into(),
            account,
            balance_count: Some(round_money(spend, 2)),
            balance_unit_label: Some("USD spent this month".into()),
            notes: Some(notes.join(" · ")),
            ..Default::default()
        },
    ))
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "REQUESTY_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![fail(
            ctx,
            "requesty-balance",
            "Balance",
            "set REQUESTY_API_KEY (app.requesty.ai → API Keys)",
            None,
        )]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        let bal_id = format!("requesty-balance{suffix}");
        let spend_id = format!("requesty-spend{suffix}");
        let now = ctx.now_ms();
        let cache_key = format!("{}:{suffix}", hash_key(&acct.key));
        if let Some(cached) = cache().get(&cache_key, now) {
            out.extend(cached);
            continue;
        }
        let (value, ttl) = match get_json(ctx, ORG_URL, &acct.key).await {
            Ok(org) => {
                let self_key = get_json(ctx, SELF_URL, &acct.key).await.ok();
                match build_org_bucket(ctx, &org, self_key.as_ref(), &bal_id, account.clone()) {
                    Ok(b) => {
                        let ttl = if b.get("unavailable") == Some(&Value::Bool(true)) {
                            FAILURE_CACHE_TTL_MS
                        } else {
                            SPEND_CACHE_TTL_MS
                        };
                        (vec![b], ttl)
                    }
                    Err(r) => (vec![fail(ctx, &bal_id, "Balance", r, account.as_deref())], FAILURE_CACHE_TTL_MS),
                }
            }
            Err(e) if e.http && e.status == Some(403) => match get_json(ctx, SELF_URL, &acct.key).await {
                Ok(self_key) => match build_spend_bucket(ctx, &self_key, &spend_id, account.clone()) {
                    Ok(b) => (vec![b], SPEND_CACHE_TTL_MS),
                    Err(r) => (
                        vec![fail(ctx, &spend_id, "Month-to-date spend", r, account.as_deref())],
                        FAILURE_CACHE_TTL_MS,
                    ),
                },
                Err(e2) => (
                    vec![fail(ctx, &spend_id, "Month-to-date spend", &describe_http_failure("Requesty", &e2), account.as_deref())],
                    failure_ttl_ms(&e2),
                ),
            },
            Err(e) if e.http && e.status == Some(402) => (
                vec![fail(ctx, &bal_id, "Balance", "Requesty balance exhausted (HTTP 402)", account.as_deref())],
                failure_ttl_ms(&e),
            ),
            Err(e) => (
                vec![fail(ctx, &bal_id, "Balance", &describe_http_failure("Requesty", &e), account.as_deref())],
                failure_ttl_ms(&e),
            ),
        };
        cache().set(&cache_key, value.clone(), now + ttl);
        out.extend(value);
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
    fn org_balance_positive_and_zero() {
        let ctx = test_ctx();
        let b = build_org_bucket(
            &ctx,
            &json!({"name": "Acme", "balance": 12.3456}),
            Some(&json!({"name": "prod", "monthly_spend": 3.5, "monthly_limit": 50})),
            "requesty-balance",
            None,
        )
        .unwrap();
        assert!(b.get("unavailable").is_none());
        assert_eq!(b["capacity"]["balance_usd"], json!(12.3456));
        assert_eq!(b["capacity"]["spend_usd"], json!(3.5));
        assert_eq!(b["capacity"]["spend_period_label"], json!("this month"));
        assert_eq!(b["capacity"]["backup_enabled"], json!(true));
        assert_eq!(b["notes"], json!("Acme · key prod MTD $3.50 · cap $50.00"));

        let zero = build_org_bucket(&ctx, &json!({"balance": 0}), None, "requesty-balance", None).unwrap();
        assert_eq!(zero["unavailable"], json!(true));
        assert_eq!(zero["unavailable_reason"], json!("Requesty balance is $0.00 — top up to use it as backup"));
    }

    #[test]
    fn numeric_string_balance_and_self_spend() {
        let ctx = test_ctx();
        let b = build_org_bucket(&ctx, &json!({"balance": "25.50"}), None, "requesty-balance", None).unwrap();
        assert_eq!(b["capacity"]["balance_usd"], json!(25.5));
        assert_eq!(b["notes"], json!("$25.50 available"));

        let spend = build_spend_bucket(
            &ctx,
            &json!({"name": "dev-key", "monthly_spend": "4.256", "monthly_limit": 20}),
            "requesty-spend",
            None,
        )
        .unwrap();
        assert_eq!(spend["info_only"], json!(true));
        assert_eq!(spend["capacity"]["balance_count"], json!(4.26));
        assert_eq!(spend["capacity"]["balance_unit_label"], json!("USD spent this month"));
        assert_eq!(
            spend["notes"],
            json!("key dev-key · cap $20.00 · inference key — use a management key for org balance")
        );
    }
}
