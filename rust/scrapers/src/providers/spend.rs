//! Spend-only info rows: Together, Fireworks and Hugging Face (TTL cached).
//! Port of src/scraper/providers/{together,fireworks,huggingface}.ts.

use crate::base::{account_model_suffix, info_bucket, key_account_name, keyed_accounts, round_money, strict_number, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::chatgpt::encode_uri_component;
use crate::providers::util::{describe_http_failure, failure_ttl_ms, hash_key, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS};
use llmquota_core::text::{iso, to_fixed};
use serde_json::Value;
use std::sync::OnceLock;

fn cache(c: &'static OnceLock<TtlCache<Vec<Bucket>>>) -> &'static TtlCache<Vec<Bucket>> {
    c.get_or_init(TtlCache::default)
}

fn fail(ctx: &Ctx, id: &str, provider: &str, display: &str, label: &str, reason: &str, account: Option<&str>) -> Bucket {
    Spec { account: account.map(str::to_string), ..Spec::new(id, provider, display, Some(label), "metered") }.unavailable(ctx, reason)
}

async fn get(ctx: &Ctx, url: &str, key: &str) -> Result<Value, Error> {
    let req = Request::get(url).header("Authorization", format!("Bearer {key}")).header("Accept", "application/json").manual();
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

fn info(ctx: &Ctx, provider: &str, id: String, display: &str, label: &str, account: Option<String>, count: f64, unit: &str, notes: String) -> Bucket {
    info_bucket(
        ctx,
        &Row {
            provider: provider.into(),
            model_id: id,
            display_name: display.into(),
            window_label: label.into(),
            account,
            balance_count: Some(count),
            balance_unit_label: Some(unit.into()),
            notes: Some(notes),
            ..Default::default()
        },
    )
}

// ---------------------------------------------------------------- Together

static TOGETHER: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn together_sum(data: &Value) -> Result<f64, &'static str> {
    let Some(windows) = data.get("data").and_then(Value::as_array) else { return Err("Together billing response had no data array (shape changed)") };
    if data.get("currency").and_then(Value::as_str) != Some("USD") {
        return Err("Together billing report was not in USD (shape changed)");
    }
    if data.get("next_cursor").is_some_and(|v| !v.is_null()) {
        return Err("Together billing usage was paginated unexpectedly (more than 1000 windows)");
    }
    let mut sum = 0.0;
    for w in windows {
        let Some(items) = w.get("line_items").and_then(Value::as_array) else { return Err("Together billing window had no line_items (shape changed)") };
        for it in items {
            match strict_number(it.get("cost").unwrap_or(&Value::Null)) {
                Some(c) if c >= 0.0 => sum += c,
                _ => return Err("Together billing line item had an invalid cost (shape changed)"),
            }
        }
    }
    Ok(sum)
}

pub async fn together(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |id: &str, r: &str, a: Option<&str>| fail(ctx, id, "together", "Together AI", "Month-to-date spend", r, a);
    let accounts = keyed_accounts(ctx, "TOGETHER_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![f("together-spend", "set TOGETHER_API_KEY (a project API key from api.together.ai → Settings → API Keys)", None)]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        let id = format!("together-spend{suffix}");
        let now = ctx.now_ms();
        let month: String = iso(now).chars().take(7).collect();
        let key = format!("{}:{suffix}:{month}", hash_key(&acct.key));
        if let Some(v) = cache(&TOGETHER).get(&key, now) {
            out.extend(v);
            continue;
        }
        let url = format!("https://api.together.ai/v1/billing/usage?month={month}&granularity=day&limit=1000");
        let (value, ttl) = match get(ctx, &url, &acct.key).await {
            Ok(data) => match together_sum(&data) {
                Err(r) => (vec![f(&id, r, account.as_deref())], FAILURE_CACHE_TTL_MS),
                Ok(sum) => (
                    vec![info(
                        ctx,
                        "together",
                        id.clone(),
                        "Together AI",
                        "Month-to-date spend",
                        account.clone(),
                        round_money(sum, 2),
                        "USD spent this month",
                        format!("Project billing through yesterday (UTC), credit-covered usage included; Together exposes no balance ({month})"),
                    )],
                    SPEND_CACHE_TTL_MS,
                ),
            },
            Err(e) => {
                let r = if e.http && e.status == Some(403) { "Together key rejected (HTTP 403) — billing usage needs a project API key".to_string() } else { describe_http_failure("Together", &e) };
                (vec![f(&id, &r, account.as_deref())], failure_ttl_ms(&e))
            }
        };
        cache(&TOGETHER).set(&key, value.clone(), now + ttl);
        out.extend(value);
    }
    Ok(out)
}

// ---------------------------------------------------------------- Fireworks

static FIREWORKS: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();
const FW_API: &str = "https://api.fireworks.ai/v1/accounts";

enum FwErr {
    Reason(&'static str),
    Http(Error),
}

fn slug_of(e: &Value) -> Option<String> {
    for k in ["accountId", "id", "name"] {
        if let Some(v) = e.get(k).and_then(Value::as_str).filter(|v| !v.trim().is_empty()) {
            return v.trim().split('/').filter(|s| !s.is_empty()).last().map(str::to_string);
        }
    }
    None
}

fn fw_sum(data: &Value) -> Result<f64, FwErr> {
    let items = match data.get("lineItems") {
        None | Some(Value::Null) => return Ok(0.0),
        Some(Value::Array(a)) => a,
        _ => return Err(FwErr::Reason("Fireworks billing summary had no lineItems array (shape changed)")),
    };
    let (mut sum, mut valid) = (0.0, 0);
    for it in items {
        let cost = it.get("totalCost").cloned().unwrap_or(Value::Null);
        let units = strict_number(cost.get("units").unwrap_or(&Value::Null));
        let nanos = strict_number(cost.get("nanos").unwrap_or(&Value::Null));
        if let (true, Some(u), Some(n)) = (cost.get("currencyCode").and_then(Value::as_str) == Some("USD"), units, nanos) {
            sum += u + n / 1e9;
            valid += 1;
        }
    }
    if !items.is_empty() && valid == 0 {
        return Err(FwErr::Reason("Fireworks billing summary had no rated USD line items (shape changed)"));
    }
    Ok(sum)
}

async fn fw_spend(ctx: &Ctx, key: &str, slug_env: Option<String>, now: i64) -> Result<f64, FwErr> {
    let slug = match slug_env {
        Some(s) => s,
        None => {
            let data = get(ctx, FW_API, key).await.map_err(FwErr::Http)?;
            let mut slugs: Vec<String> = Vec::new();
            for s in data.get("accounts").and_then(Value::as_array).into_iter().flatten().filter_map(slug_of) {
                if !slugs.contains(&s) {
                    slugs.push(s);
                }
            }
            match slugs.len() {
                0 => return Err(FwErr::Reason("Fireworks key sees no accounts — check the key or set FIREWORKS_ACCOUNT_SLUG")),
                1 => slugs.remove(0),
                _ => return Err(FwErr::Reason("Fireworks key sees several accounts — set FIREWORKS_ACCOUNT_SLUG to the one to meter")),
            }
        }
    };
    let range = format!("startTime={}&endTime={}", encode_uri_component(&iso(now - 30 * 86_400_000)), encode_uri_component(&iso(now)));
    let data = get(ctx, &format!("{FW_API}/{}/billing/summary?{range}", encode_uri_component(&slug)), key).await.map_err(FwErr::Http)?;
    fw_sum(&data)
}

pub async fn fireworks(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |id: &str, r: &str, a: Option<&str>| fail(ctx, id, "fireworks", "Fireworks AI", "30-day spend", r, a);
    let accounts = keyed_accounts(ctx, "FIREWORKS_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![f("fireworks-spend", "set FIREWORKS_API_KEY (app.fireworks.ai → API Keys)", None)]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        let id = format!("fireworks-spend{suffix}");
        let var = if acct.index == 1 { "FIREWORKS_ACCOUNT_SLUG".to_string() } else { format!("FIREWORKS_ACCOUNT_SLUG_{}", acct.index) };
        let slug_env = ctx.var(&var).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let now = ctx.now_ms();
        let key = format!("{}:{suffix}:{}", hash_key(&acct.key), slug_env.clone().unwrap_or_default());
        if let Some(v) = cache(&FIREWORKS).get(&key, now) {
            out.extend(v);
            continue;
        }
        let (value, ttl) = match fw_spend(ctx, &acct.key, slug_env, now).await {
            Ok(usd) => (
                vec![info(ctx, "fireworks", id.clone(), "Fireworks AI", "30-day spend", account.clone(), round_money(usd, 2), "USD spent, last 30 days", "Rated billing summary; Fireworks exposes no credit balance API".into())],
                SPEND_CACHE_TTL_MS,
            ),
            Err(FwErr::Reason(r)) => (vec![f(&id, r, account.as_deref())], FAILURE_CACHE_TTL_MS),
            Err(FwErr::Http(e)) => (vec![f(&id, &describe_http_failure("Fireworks", &e), account.as_deref())], failure_ttl_ms(&e)),
        };
        cache(&FIREWORKS).set(&key, value.clone(), now + ttl);
        out.extend(value);
    }
    Ok(out)
}

// ---------------------------------------------------------------- Hugging Face

static HF: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

pub async fn huggingface(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let f = |id: &str, r: &str, a: Option<&str>| fail(ctx, id, "huggingface", "Hugging Face", "Inference spend", r, a);
    let accounts = keyed_accounts(ctx, "HF_TOKEN");
    if accounts.is_empty() {
        return Ok(vec![f("huggingface-spend", "set HF_TOKEN (huggingface.co/settings/tokens; a fine-grained token needs Billing read)", None)]);
    }
    let nano = |v: Option<&Value>| strict_number(v.unwrap_or(&Value::Null)).filter(|n| *n >= 0.0).map(|n| n / 1e9);
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        let id = format!("huggingface-spend{suffix}");
        let now = ctx.now_ms();
        let d = jiff::Timestamp::from_millisecond(now).unwrap_or_default().to_zoned(jiff::tz::TimeZone::UTC);
        let start = jiff::civil::date(d.year(), d.month(), 1).to_zoned(jiff::tz::TimeZone::UTC).map(|z| z.timestamp().as_second()).unwrap_or(0);
        let key = format!("{}:{suffix}:{start}", hash_key(&acct.key));
        if let Some(v) = cache(&HF).get(&key, now) {
            out.extend(v);
            continue;
        }
        let url = format!("https://huggingface.co/api/settings/billing/usage-v2?startDate={start}&endDate={}", now.div_euclid(1000));
        let (value, ttl) = match get(ctx, &url, &acct.key).await {
            Ok(data) => {
                let inf = data.get("usage").and_then(|u| u.get("inferenceProviders")).filter(|v| !v.is_null()).cloned();
                match inf.as_ref().map(|i| (nano(i.get("usedNanoUsd")), nano(i.get("includedNanoUsd")))) {
                    Some((Some(gross), Some(included))) => {
                        let limit = nano(inf.as_ref().unwrap().get("limitNanoUsd")).unwrap_or(0.0);
                        let mut notes = format!("Inference Providers: ${} gross, ${} included", to_fixed(gross, 2), to_fixed(included, 2));
                        if limit > 0.0 {
                            notes.push_str(&format!(", spending limit ${}", to_fixed(limit, 2)));
                        }
                        notes.push_str("; prepaid wallet not readable with a token");
                        (
                            vec![info(ctx, "huggingface", id.clone(), "Hugging Face", "Inference spend", account.clone(), round_money((gross - included).max(0.0), 2), "USD billable this month", notes)],
                            SPEND_CACHE_TTL_MS,
                        )
                    }
                    _ => (vec![f(&id, "Hugging Face billing response missing inferenceProviders usage (shape changed)", account.as_deref())], FAILURE_CACHE_TTL_MS),
                }
            }
            Err(e) => {
                let r = if e.http && e.status == Some(403) {
                    "Hugging Face token lacks billing access (HTTP 403) — use a classic read token or enable Billing read".to_string()
                } else {
                    describe_http_failure("Hugging Face", &e)
                };
                (vec![f(&id, &r, account.as_deref())], failure_ttl_ms(&e))
            }
        };
        cache(&HF).set(&key, value.clone(), now + ttl);
        out.extend(value);
    }
    Ok(out)
}
