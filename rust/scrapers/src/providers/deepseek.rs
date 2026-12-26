//! DeepSeek balance. Port of src/scraper/providers/deepseek.ts.

use crate::base::{account_model_suffix, key_account_name, keyed_accounts, metered_bucket, parse_float, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use llmquota_core::text::to_fixed;
use serde_json::Value;

fn spec() -> Spec {
    Spec::new("deepseek-balance", "deepseek", "DeepSeek", Some("metered balance"), "metered")
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "DEEPSEEK_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![spec().unavailable(ctx, "no DEEPSEEK_API_KEY set")]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        match scrape_account(ctx, &acct.key, account.as_deref(), &suffix).await {
            Ok(b) => out.push(b),
            Err(e) => {
                let reason = if e.http && e.status == Some(401) { "DeepSeek key rejected".to_string() } else { format!("DeepSeek balance fetch failed — {}", e.message) };
                eprintln!("[deepseek] {reason}");
                out.push(spec().with_account(account.as_deref()).unavailable(ctx, &reason));
            }
        }
    }
    Ok(out)
}

/// `a ?? b ?? c` over JSON fields (null/missing skip), as a string for parseFloat.
fn first_str(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(x) = v.get(*k).filter(|x| !x.is_null()) {
            return crate::providers::claude::js_string(x);
        }
    }
    String::new()
}

async fn scrape_account(ctx: &Ctx, key: &str, account: Option<&str>, suffix: &str) -> Result<Bucket, Error> {
    let endpoint = ctx.var("DEEPSEEK_BALANCE_ENDPOINT").unwrap_or("https://api.deepseek.com/user/balance").to_string();
    let data = ctx.http.json(Request::get(&endpoint).header("Authorization", format!("Bearer {key}"))).await?;
    let infos = data.get("balance_infos").and_then(Value::as_array).cloned().unwrap_or_default();
    let usd = infos.iter().find(|b| b.get("currency").and_then(Value::as_str) == Some("USD")).or(infos.first()).cloned();
    let Some(usd) = usd else { return Err(Error::msg("DeepSeek returned no balance info")) };
    let balance = parse_float(&first_str(&usd, &["available_balance", "total_balance", "topped_up_balance"])).unwrap_or(f64::NAN);
    let safe = if balance.is_finite() { balance } else { 0.0 };
    let cny = infos.iter().find(|b| b.get("currency").and_then(Value::as_str) == Some("CNY"));
    let cny_val = cny.and_then(|c| parse_float(&first_str(c, &["available_balance", "total_balance"]))).filter(|f| f.is_finite());
    let currency = crate::providers::claude::js_string(usd.get("currency").unwrap_or(&Value::Null));
    let currency = if usd.get("currency").is_none() { "undefined".to_string() } else { currency };
    let mut notes = format!("${} {currency} available", to_fixed(safe, 2));
    if let Some(c) = cny_val {
        notes.push_str(&format!(" · ¥{}", to_fixed(c, 2)));
    }
    if data.get("is_available") == Some(&Value::Bool(false)) {
        notes.push_str(" (account flagged unavailable)");
    }
    Ok(metered_bucket(
        ctx,
        &Row {
            model_id: format!("deepseek-balance{suffix}"),
            provider: "deepseek".into(),
            display_name: format!("DeepSeek · Metered balance{}", account.map(|a| format!(" — {a}")).unwrap_or_default()),
            window_label: "metered balance".into(),
            account: account.map(str::to_string),
            balance_usd: Some(safe),
            limit_label: Some("Pay-as-you-go · prepaid".into()),
            notes: Some(notes),
            ..Default::default()
        },
    ))
}
