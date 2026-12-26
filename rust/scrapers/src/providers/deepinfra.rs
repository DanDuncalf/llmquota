//! DeepInfra spend and prepaid balance. Port of src/scraper/providers/deepinfra.ts.

use crate::base::{account_model_suffix, js_round, key_account_name, keyed_accounts, metered_bucket, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::claude::{js_string, truthy};
use llmquota_core::json::number;
use llmquota_core::text::to_fixed;
use serde_json::Value;

const CHECKLIST_URL: &str = "https://api.deepinfra.com/payment/checklist?compute_owed=true";
const RATE_LIMIT_URL: &str = "https://api.deepinfra.com/v1/me/rate_limit";

fn spec() -> Spec {
    Spec::new("deepinfra-spend", "deepinfra", "DeepInfra", Some("metered spend"), "metered")
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "DEEPINFRA_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![spec().unavailable(ctx, "no DEEPINFRA_API_KEY set")]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        match scrape_account(ctx, &acct.key, account.as_deref(), &suffix).await {
            Ok(b) => out.push(b),
            Err(e) => {
                let reason = if e.http && matches!(e.status, Some(401) | Some(403)) { "DeepInfra key rejected".to_string() } else { format!("DeepInfra usage fetch failed — {}", e.message) };
                eprintln!("[deepinfra] {reason}");
                out.push(spec().with_account(account.as_deref()).unavailable(ctx, &reason));
            }
        }
    }
    Ok(out)
}

/// `period(d)` for now and the month before (UTC).
pub fn months(now_ms: i64) -> (String, String) {
    let now = jiff::Timestamp::from_millisecond(now_ms).unwrap_or_default().to_zoned(jiff::tz::TimeZone::UTC);
    let current = format!("{}.{:02}", now.year(), now.month());
    let (py, pm) = if now.month() == 1 { (now.year() - 1, 12) } else { (now.year(), now.month() - 1) };
    (current, format!("{py}.{pm:02}"))
}

async fn scrape_account(ctx: &Ctx, key: &str, account: Option<&str>, suffix: &str) -> Result<Bucket, Error> {
    let (current_month, prev_month) = months(ctx.now_ms());
    let usage_url = ctx.var("DEEPINFRA_USAGE_URL").unwrap_or("https://api.deepinfra.com/payment/usage");
    let url = format!("{usage_url}?from={prev_month}&to={current_month}");
    let auth = format!("Bearer {key}");
    let usage = ctx.http.json(Request::get(&url).header("Authorization", auth.clone())).await?;
    let cost = |it: &Value| it.get("cost").filter(|c| !c.is_null()).and_then(Value::as_f64).unwrap_or(0.0);
    let mut totals: Vec<(String, f64, Vec<Value>)> = usage
        .get("months")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|m| {
            let items = m.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
            let cents = items.iter().map(cost).sum();
            (js_string(m.get("period").unwrap_or(&Value::Null)), cents, items)
        })
        .collect();
    totals.sort_by(|a, b| llmquota_core::cards::locale_compare(&a.0, &b.0));
    let current = totals.iter().find(|m| m.0 == current_month);
    let fallback = (current_month.clone(), 0.0, vec![]);
    let chosen = match current {
        Some(c) if c.1 > 0.0 => c,
        _ => totals.iter().rev().find(|m| m.1 > 0.0).or(current).unwrap_or(&fallback),
    };
    let month = chosen.0.clone();
    let spend = js_round((chosen.1 / 100.0) * 100.0) / 100.0;
    let is_current = month == current_month;
    let mut by_model: Vec<(String, f64)> = Vec::new();
    for it in &chosen.2 {
        let name = it.get("model").and_then(|m| m.get("model_name")).and_then(Value::as_str).unwrap_or("unknown").to_string();
        match by_model.iter_mut().find(|e| e.0 == name) {
            Some(e) => e.1 += cost(it),
            None => by_model.push((name, cost(it))),
        }
    }
    let mut sorted = by_model.clone();
    sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let top = sorted.first();

    let mut balance: Option<f64> = None;
    if let Ok(cl) = ctx.http.json(Request::get(CHECKLIST_URL).header("Authorization", auth.clone())).await {
        if let Some(sb) = cl.get("stripe_balance").and_then(Value::as_f64) {
            let credit = if sb < 0.0 { -sb } else { 0.0 };
            let pending = cl.get("recent").and_then(Value::as_f64).filter(|r| *r > 0.0).unwrap_or(0.0);
            balance = Some(js_round((credit - pending).max(0.0) * 100.0) / 100.0);
        }
    }
    let mut rate_note = String::new();
    if let Ok(rl) = ctx.http.json(Request::get(RATE_LIMIT_URL).header("Authorization", auth)).await {
        let r = rl.get("rate_limit").cloned().unwrap_or(Value::Null);
        let t = rl.get("tpm_rate_limit").cloned().unwrap_or(Value::Null);
        if truthy(&r) || truthy(&t) {
            let rs = if r.is_null() { "?".to_string() } else { js_string(&r) };
            let tk = js_round(t.as_f64().unwrap_or(0.0) / 1000.0);
            rate_note = format!(" · {rs} rpm / {}k tpm", number(tk));
        }
    }
    let balance_note = balance.map(|b| format!(" · ${} prepaid credits", to_fixed(b, 2))).unwrap_or_default();
    let top_note = top
        .map(|(m, c)| format!(" · top: {} (${})", m.rsplit('/').next().unwrap_or(m), to_fixed(c / 100.0, 2)))
        .unwrap_or_default();
    Ok(metered_bucket(
        ctx,
        &Row {
            model_id: format!("deepinfra-spend{suffix}"),
            provider: "deepinfra".into(),
            display_name: format!("DeepInfra · Metered{}", account.map(|a| format!(" — {a}")).unwrap_or_default()),
            window_label: if balance.is_some() { "balance & spend" } else { "metered spend" }.into(),
            account: account.map(str::to_string),
            spend_usd: Some(spend),
            spend_period_label: Some(month.clone()),
            balance_usd: balance,
            limit_label: Some(if is_current { "month to date" } else { "last active month" }.into()),
            notes: Some(format!(
                "{month}: ${} spent{}{balance_note}{top_note}{rate_note}",
                to_fixed(spend, 2),
                if is_current { " (MTD)" } else { " (last active month)" }
            )),
            ..Default::default()
        },
    ))
}
