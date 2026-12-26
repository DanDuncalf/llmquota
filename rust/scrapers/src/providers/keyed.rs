//! Key-based balance/plan providers: OpenRouter and Z.ai.
//! Port of src/scraper/providers/{openrouter,zai}.ts.

use crate::base::{account_model_suffix, js_round, key_account_name, keyed_accounts, locale_fixed, metered_bucket, parse_float, plan_window_bucket, round_money, round_pct, Bucket, KeyAccount, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::claude::{js_string, truthy};
use llmquota_core::json::number;
use llmquota_core::text::{parse_ms, to_fixed};
use serde_json::Value;

/// The shared multi-account loop every key provider runs.
pub async fn per_account<'a, F, Fut>(ctx: &'a Ctx, var: &str, spec: &Spec, tag: &str, f: F, reason: impl Fn(&Error) -> String) -> Vec<Bucket>
where
    F: Fn(&'a Ctx, KeyAccount, Option<String>, String) -> Fut,
    Fut: std::future::Future<Output = Result<Vec<Bucket>, Error>>,
{
    let accounts = keyed_accounts(ctx, var);
    if accounts.is_empty() {
        return vec![spec.unavailable(ctx, &format!("no {var} set"))];
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        match f(ctx, acct.clone(), account.clone(), suffix).await {
            Ok(b) => out.extend(b),
            Err(e) => {
                let r = reason(&e);
                eprintln!("[{tag}] {r}");
                out.push(spec.with_account(account.as_deref()).unavailable(ctx, &r));
            }
        }
    }
    out
}

fn named(account: &Option<String>) -> String {
    account.as_ref().map(|a| format!(" — {a}")).unwrap_or_default()
}

// ---------------------------------------------------------------- OpenRouter

pub async fn openrouter(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let spec = Spec::new("openrouter-balance", "openrouter", "OpenRouter", Some("credit balance"), "metered");
    Ok(per_account(ctx, "OPENROUTER_API_KEY", &spec, "openrouter", openrouter_account, |e| {
        if e.http && matches!(e.status, Some(401) | Some(403)) { "OpenRouter key rejected".into() } else { format!("OpenRouter credits fetch failed — {}", e.message) }
    })
    .await)
}

async fn openrouter_account(ctx: &Ctx, acct: KeyAccount, account: Option<String>, suffix: String) -> Result<Vec<Bucket>, Error> {
    let credits_url = ctx.var("OPENROUTER_CREDITS_URL").unwrap_or("https://openrouter.ai/api/v1/credits").to_string();
    let key_url = ctx.var("OPENROUTER_KEY_URL").unwrap_or("https://openrouter.ai/api/v1/auth/key").to_string();
    let auth = format!("Bearer {}", acct.key);
    let credits = ctx.http.json(Request::get(credits_url).header("Authorization", auth.clone())).await?;
    let d = &credits["data"];
    let (Some(total), Some(used)) = (d.get("total_credits").and_then(Value::as_f64), d.get("total_usage").and_then(Value::as_f64)) else {
        return Err(Error::msg("OpenRouter /credits returned no totals"));
    };
    let balance = round_money((total - used).max(0.0), 4);
    let mut key_note = String::new();
    let mut free = false;
    if let Ok(k) = ctx.http.json(Request::get(key_url).header("Authorization", auth)).await {
        if let Some(d) = k.get("data").filter(|d| truthy(d)) {
            free = d.get("is_free_tier") == Some(&Value::Bool(true));
            let mut bits: Vec<String> = Vec::new();
            if let Some(l) = d.get("label").filter(|l| truthy(l)) {
                bits.push(format!("key \"{}\"", js_string(l)));
            }
            if let Some(u) = d.get("usage").and_then(Value::as_f64) {
                bits.push(format!("key used ${}", number(round_money(u, 4))));
            }
            if let Some(l) = d.get("limit").and_then(Value::as_f64) {
                bits.push(format!("key cap ${}", number(round_money(l, 4))));
            }
            if let Some(r) = d.get("rate_limit").and_then(|r| r.get("requests")).filter(|r| truthy(r)) {
                let interval = d["rate_limit"].get("interval").filter(|v| !v.is_null()).map(js_string).unwrap_or_else(|| "s".into());
                bits.push(format!("≤{} req/{interval}", js_string(r)));
            }
            key_note = bits.join(" · ");
        }
    }
    let mut notes = format!("${} left of ${} purchased · lifetime used ${}", to_fixed(balance, 2), to_fixed(round_money(total, 4), 2), to_fixed(round_money(used, 4), 2));
    if free {
        notes.push_str(" · free tier: 200 req/day");
    }
    if !key_note.is_empty() {
        notes.push_str(&format!(" · {key_note}"));
    }
    Ok(vec![metered_bucket(
        ctx,
        &Row {
            model_id: format!("openrouter-balance{suffix}"),
            provider: "openrouter".into(),
            display_name: format!("OpenRouter · Credit balance{}", named(&account)),
            window_label: "credit balance".into(),
            account,
            balance_usd: Some(balance),
            backup_enabled: Some(balance > 0.0),
            limit_label: Some(if free { "free tier (no credits)" } else { "prepaid · all models" }.into()),
            notes: Some(notes),
            ..Default::default()
        },
    )])
}

// ---------------------------------------------------------------- Z.ai

struct ZaiWindow {
    name: String,
    limit: f64,
    used: f64,
    reset_iso: Option<String>,
    reset_in: Option<f64>,
}

fn pick<'a>(o: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| o.get(*k).filter(|v| !v.is_null()))
}

fn as_number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        Value::String(s) if !s.trim().is_empty() => parse_float(s).filter(|f| f.is_finite()),
        _ => None,
    }
}

fn window_objects(body: &Value) -> Vec<Value> {
    let Value::Object(bag) = body else { return vec![] };
    let mut cands: Vec<Value> = Vec::new();
    for k in ["data", "quota", "quotas", "usage", "limits", "result", "list"] {
        match bag.get(k) {
            Some(Value::Array(a)) => cands.extend(a.iter().cloned()),
            Some(v @ Value::Object(_)) => cands.push(v.clone()),
            _ => {}
        }
    }
    cands.push(body.clone());
    let mut out = Vec::new();
    for c in cands {
        match c {
            Value::Array(a) => out.extend(a.into_iter().filter(|x| x.is_object() || x.is_array())),
            v @ Value::Object(_) => out.push(v),
            _ => {}
        }
    }
    out
}

fn normalize(ctx: &Ctx, raw: &Value) -> Option<ZaiWindow> {
    let name = pick(raw, &["name", "type", "window", "quota_name", "label", "scene"]).map(js_string).unwrap_or_default();
    let limit = as_number(pick(raw, &["limit", "total", "quota", "total_quota", "max", "cap", "total_credits"]));
    let used_direct = as_number(pick(raw, &["used", "usage", "consumed", "used_credits", "current", "consumption"]));
    let remaining = as_number(pick(raw, &["remaining", "left", "available", "remain", "remaining_credits"]));
    let limit = limit.filter(|l| *l > 0.0)?;
    let used = used_direct.or(remaining.map(|r| (limit - r).max(0.0)))?;
    let reset_raw = pick(raw, &["reset_at", "reset_time", "resetAt", "end_time", "endTime", "expires_at", "expire_time"]);
    let reset_iso = reset_raw.and_then(Value::as_str).filter(|s| !s.is_empty() && parse_ms(s).is_some()).map(str::to_string);
    let reset_epoch = reset_raw.and_then(|v| if v.is_number() { v.as_f64() } else { None });
    let reset_in_raw = as_number(pick(raw, &["reset_in_seconds", "reset_in", "resetSeconds", "remaining_seconds"]));
    let reset_in = match reset_epoch {
        Some(e) => Some(js_round(e - ctx.now_ms() as f64 / 1000.0).max(0.0)),
        None => reset_in_raw,
    };
    Some(ZaiWindow { name: name.to_lowercase(), limit, used, reset_iso, reset_in })
}

fn kind(w: &ZaiWindow) -> Option<&'static str> {
    let n = &w.name;
    let five = n.contains("hour") || n.contains("session") || n.contains("rolling") || {
        // /5\s*h/
        let b = n.as_bytes();
        (0..b.len()).any(|i| b[i] == b'5' && b[i + 1..].iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'h'))
    };
    if five {
        return Some("five_hour");
    }
    if n.contains("week") {
        return Some("weekly");
    }
    match w.reset_in {
        Some(s) if s > 0.0 && s <= 6.0 * 3600.0 => Some("five_hour"),
        Some(s) if s > 24.0 * 3600.0 => Some("weekly"),
        _ => None,
    }
}

pub async fn zai(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let spec = Spec::new("zai-plan", "zai", "Z.ai", Some("plan quota"), "rolling_window");
    Ok(per_account(ctx, "ZAI_API_KEY", &spec, "zai", zai_account, |e| {
        if e.http && matches!(e.status, Some(401) | Some(403)) { "Z.ai key rejected".into() } else { format!("Z.ai quota fetch failed — {}", e.message) }
    })
    .await)
}

async fn zai_account(ctx: &Ctx, acct: KeyAccount, account: Option<String>, suffix: String) -> Result<Vec<Bucket>, Error> {
    let endpoint = ctx.var("ZAI_USAGE_ENDPOINT").unwrap_or("https://api.z.ai/api/monitor/usage/quota/limit").to_string();
    let body = ctx.http.json(Request::get(endpoint).header("Authorization", format!("Bearer {}", acct.key))).await?;
    let windows: Vec<ZaiWindow> = window_objects(&body).iter().filter_map(|w| normalize(ctx, w)).collect();
    if windows.is_empty() {
        return Err(Error::msg("Z.ai quota response did not match the expected shape (endpoint is community-observed — please report the payload)"));
    }
    let mut by_kind: Vec<(&'static str, &ZaiWindow)> = Vec::new();
    for w in &windows {
        let Some(k) = kind(w) else { continue };
        match by_kind.iter_mut().find(|(kk, _)| *kk == k) {
            None => by_kind.push((k, w)),
            Some(e) => {
                if e.1.reset_in.is_none() && w.reset_in.is_some() {
                    e.1 = w;
                }
            }
        }
    }
    let grouped = |n: f64| locale_fixed(js_round(n), 0);
    let mut out = Vec::new();
    for (k, w) in by_kind {
        let (id, label, hours) = if k == "five_hour" { ("zai-5h", "5h credits", 5.0) } else { ("zai-weekly", "weekly credits", 168.0) };
        out.push(plan_window_bucket(
            ctx,
            &Row {
                provider: "zai".into(),
                model_id: format!("{id}{suffix}"),
                display_name: format!("Z.ai · {label}{}", named(&account)),
                window_label: label.into(),
                tier_type: "rolling_window".into(),
                used_pct: round_pct((w.used / w.limit) * 100.0),
                limit_window_hours: Some(hours),
                reset_in_seconds: w.reset_in.unwrap_or(0.0),
                resets_at: w.reset_iso.clone(),
                account: account.clone(),
                limit_label: Some(format!("{} credits", grouped(w.limit))),
                notes: Some(format!("{} of {} credits used", grouped(w.used), grouped(w.limit))),
                ..Default::default()
            },
        ));
    }
    if out.is_empty() {
        return Err(Error::msg("Z.ai quota windows found but none classified as 5h/weekly (endpoint is community-observed — please report the payload)"));
    }
    Ok(out)
}
