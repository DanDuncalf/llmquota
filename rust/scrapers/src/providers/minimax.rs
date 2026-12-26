//! MiniMax coding plan windows and Qwen placeholder.
//! Port of src/scraper/providers/{minimax,qwen}.ts.

use crate::base::{account_model_suffix, key_account_name, keyed_accounts, plan_window_bucket, reset_seconds_from, round_pct, Bucket, ResetInput, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::claude::js_string;
use serde_json::Value;

pub async fn scrape_qwen(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    Ok(vec![Spec::new("qwen-plan", "qwen", "Qwen · ModelStudio Token Plan", Some("token plan"), "rolling_window")
        .unavailable(ctx, "no public quota endpoint for the ModelStudio Token Plan — token usage shown below")])
}

fn spec() -> Spec {
    Spec::new("minimax-plan", "minimax", "MiniMax", Some("coding plan"), "rolling_window")
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "MINIMAX_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![spec().unavailable(ctx, "no MINIMAX_API_KEY set")]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        match scrape_account(ctx, &acct.key, account.as_deref(), &suffix).await {
            Ok(b) => out.extend(b),
            Err(e) => {
                let reason = if e.http && e.status == Some(401) { "MiniMax key rejected — needs a coding-plan key (sk-cp-…)".to_string() } else { format!("MiniMax usage fetch failed — {}", e.message) };
                eprintln!("[minimax] {reason}");
                out.push(spec().with_account(account.as_deref()).unavailable(ctx, &reason));
            }
        }
    }
    Ok(out)
}

fn f(o: &Value, k: &str) -> Option<f64> {
    o.get(k).and_then(Value::as_f64)
}

fn used_pct(o: &Value, interval: bool) -> Option<f64> {
    let remaining = f(o, if interval { "current_interval_remaining_percent" } else { "current_weekly_remaining_percent" });
    if let Some(r) = remaining.filter(|r| r.is_finite()) {
        return Some(round_pct(100.0 - r));
    }
    match (f(o, "current_interval_total_count"), f(o, "current_interval_usage_count")) {
        (Some(t), Some(u)) if t > 0.0 => Some(round_pct((u / t) * 100.0)),
        _ => None,
    }
}

fn reset_from(now: i64, ms: Option<f64>, secs: Option<f64>) -> (f64, Option<String>) {
    if let Some(m) = ms.filter(|m| *m > 0.0) {
        return reset_seconds_from(now, ResetInput { epoch_ms: Some(m), ..Default::default() });
    }
    if let Some(s) = secs.filter(|s| *s > 0.0) {
        return reset_seconds_from(now, ResetInput { relative_sec: Some(s), ..Default::default() });
    }
    (0.0, None)
}

async fn scrape_account(ctx: &Ctx, key: &str, account: Option<&str>, suffix: &str) -> Result<Vec<Bucket>, Error> {
    let endpoint = ctx.var("MINIMAX_USAGE_ENDPOINT").unwrap_or("https://api.minimax.io/v1/token_plan/remains").to_string();
    let data = ctx.http.json(Request::get(endpoint).header("Authorization", format!("Bearer {key}")).header("Content-Type", "application/json")).await?;
    let base = data.get("base_resp").cloned().unwrap_or(Value::Null);
    let status = base.get("status_code").filter(|v| !v.is_null()).and_then(Value::as_f64).unwrap_or(0.0);
    let remains = data.get("model_remains").filter(|v| !v.is_null()).or_else(|| data.get("data").and_then(|d| d.get("model_remains")).filter(|v| !v.is_null())).and_then(Value::as_array).cloned();
    let remains = match remains {
        Some(r) if status == 0.0 && !r.is_empty() => r,
        _ => return Err(Error::msg(base.get("status_msg").filter(|v| !v.is_null()).map(js_string).unwrap_or_else(|| "no active token plan subscription".into()))),
    };
    let entry = remains.iter().find(|r| f(r, "current_interval_total_count").unwrap_or(0.0) > 0.0).unwrap_or(&remains[0]).clone();
    let model = entry.get("model_name").filter(|v| !v.is_null()).map(js_string).unwrap_or_else(|| "MiniMax".into());
    let suffix_name = account.map(|a| format!(" — {a}")).unwrap_or_default();
    let now = ctx.now_ms();
    let mut out = Vec::new();
    let row = |id: String, display: String, label: &str, tier: &str, used: f64, hours: f64, r: (f64, Option<String>)| Row {
        provider: "minimax".into(),
        model_id: id,
        display_name: display,
        window_label: label.into(),
        tier_type: tier.into(),
        used_pct: used,
        reset_in_seconds: r.0,
        limit_window_hours: Some(hours),
        resets_at: r.1,
        account: account.map(str::to_string),
        limit_label: Some(format!("{model} coding plan")),
        notes: Some(model.clone()),
        ..Default::default()
    };
    if let Some(u) = used_pct(&entry, true) {
        let r = reset_from(now, f(&entry, "end_time"), f(&entry, "remains_time"));
        out.push(plan_window_bucket(ctx, &row(format!("minimax-5h{suffix}"), format!("MiniMax · 5-hour session{suffix_name}"), "5h session", "rolling_window", u, 5.0, r)));
    }
    if let Some(u) = used_pct(&entry, false) {
        let r = reset_from(now, f(&entry, "weekly_end_time"), f(&entry, "weekly_remains_time"));
        out.push(plan_window_bucket(ctx, &row(format!("minimax-weekly{suffix}"), format!("MiniMax · Weekly{suffix_name}"), "Weekly", "periodic_fixed", u, 168.0, r)));
    }
    if out.is_empty() {
        return Err(Error::msg("MiniMax returned no usable usage fields"));
    }
    Ok(out)
}
