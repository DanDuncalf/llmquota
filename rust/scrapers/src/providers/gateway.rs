//! OpenCode Go plan windows and Vercel AI Gateway credits / Token Pass.
//! Port of src/scraper/providers/{opencode-zen,vercel-ai}.ts.

use crate::base::{account_model_suffix, js_round, key_account_name, keyed_accounts, metered_bucket, plan_window_bucket, round_money, round_pct, strict_number, timestamp_ms_from, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::util::describe_http_failure;
use llmquota_core::text::{iso, to_fixed};
use serde_json::Value;

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

fn failing(ctx: &Ctx, id: String, provider: &str, display: &str, label: &str, tier: &str, reason: &str, account: Option<&str>) -> Bucket {
    Spec { account: account.map(str::to_string), ..Spec::new(&id, provider, display, Some(label), tier) }.unavailable(ctx, reason)
}

async fn get(ctx: &Ctx, url: &str, key: &str, ua: bool) -> Result<Value, Error> {
    let mut req = Request::get(url).header("Authorization", format!("Bearer {key}")).header("Accept", "application/json").manual();
    if ua {
        req = req.header("User-Agent", "llmquota");
    }
    Ok(ctx.http.json_meta_as_is(req, ctx.now_ms()).await?.0)
}

// ---------------------------------------------------------------- OpenCode Go

const OC_WINDOWS: &[(&str, &str, &str, &str, Option<f64>)] = &[
    ("rolling", "opencode-zen-5h", "5 hour", "rolling_window", Some(5.0)),
    ("weekly", "opencode-zen-weekly", "Weekly", "periodic_fixed", Some(168.0)),
    ("monthly", "opencode-zen-monthly", "Monthly", "periodic_fixed", None),
];

fn oc_placeholder(ctx: &Ctx, reason: &str, suffix: &str, account: Option<&str>) -> Bucket {
    failing(ctx, format!("opencode-go-usage{suffix}"), "opencode-zen", "OpenCode Go", "Go plan usage", "rolling_window", reason, account)
}

fn oc_windows(ctx: &Ctx, data: &Value, suffix: &str, account: Option<&str>) -> Vec<Bucket> {
    let Some(usage) = rec(rec(Some(data)).and_then(|d| d.get("usage"))) else {
        return vec![oc_placeholder(ctx, "OpenCode response had no usage object (shape changed)", suffix, account)];
    };
    let now = ctx.now_ms() as f64;
    OC_WINDOWS
        .iter()
        .map(|(key, id, label, tier, hours)| {
            let raw = rec(usage.get(*key));
            let g = |k: &str| raw.and_then(|r| r.get(k)).cloned().unwrap_or(Value::Null);
            let percent = strict_number(&g("percent"));
            let reset = timestamp_ms_from(&g("resetsAt"));
            let status = g("status");
            let status = status.as_str();
            let ok = matches!(status, Some("ok") | Some("rate-limited"));
            match (percent.filter(|p| (0.0..=100.0).contains(p)), reset, ok) {
                (Some(p), Some(r), true) => plan_window_bucket(
                    ctx,
                    &Row {
                        provider: "opencode-zen".into(),
                        model_id: format!("{id}{suffix}"),
                        display_name: "OpenCode Go".into(),
                        window_label: (*label).into(),
                        tier_type: (*tier).into(),
                        account: account.map(str::to_string),
                        used_pct: if status == Some("rate-limited") { 100.0 } else { p },
                        reset_in_seconds: js_round((r - now) / 1000.0).max(0.0),
                        resets_at: Some(iso(r as i64)),
                        limit_window_hours: *hours,
                        notes: (status == Some("rate-limited")).then(|| "OpenCode reports this window as rate-limited".into()),
                        ..Default::default()
                    },
                ),
                _ => failing(ctx, format!("{id}{suffix}"), "opencode-zen", "OpenCode Go", label, tier, &format!("OpenCode {label} window missing or malformed (shape changed)"), account),
            }
        })
        .collect()
}

pub async fn opencode(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "OPENCODE_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![oc_placeholder(ctx, "set OPENCODE_API_KEY (opencode.ai → Zen → API Keys; needs an OpenCode Go subscription)", "", None)]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        match get(ctx, "https://opencode.ai/zen/go/v1/usage", &acct.key, true).await {
            Ok(data) => out.extend(oc_windows(ctx, &data, &suffix, account.as_deref())),
            Err(e) => {
                let r = if e.http && e.status == Some(403) { "OpenCode key rejected (HTTP 403) — usage windows need an OpenCode Go subscription".to_string() } else { describe_http_failure("OpenCode", &e) };
                out.push(oc_placeholder(ctx, &r, &suffix, account.as_deref()));
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- Vercel AI Gateway

const NAME: &str = "Vercel AI Gateway";

fn vfail(ctx: &Ctx, pass: bool, label: &str, reason: &str, suffix: &str, account: Option<&str>) -> Bucket {
    let id = if pass { "vercel-ai-5h" } else { "vercel-ai-balance" };
    failing(ctx, format!("{id}{suffix}"), "vercel-ai", NAME, label, if pass { "periodic_fixed" } else { "metered" }, reason, account)
}

fn vercel_rows(ctx: &Ctx, root: Option<&Value>, suffix: &str, account: Option<&str>) -> Vec<Bucket> {
    let balance = root.and_then(|r| strict_number(r.get("balance").unwrap_or(&Value::Null)));
    let (Some(root), Some(balance)) = (root, balance) else {
        return vec![vfail(ctx, false, "AI Gateway credits", &format!("{NAME} response had no valid balance (shape changed)"), suffix, account)];
    };
    let mut rows = Vec::new();
    if balance <= 0.0 {
        rows.push(vfail(ctx, false, "AI Gateway credits", &format!("{NAME} credits balance is ${} — add credits to use it as backup", to_fixed(balance, 2)), suffix, account));
    } else {
        let used = strict_number(root.get("total_used").unwrap_or(&Value::Null));
        rows.push(metered_bucket(
            ctx,
            &Row {
                provider: "vercel-ai".into(),
                model_id: format!("vercel-ai-balance{suffix}"),
                display_name: NAME.into(),
                window_label: "AI Gateway credits".into(),
                account: account.map(str::to_string),
                balance_usd: Some(round_money(balance, 4)),
                backup_enabled: Some(true),
                limit_label: Some("Prepaid credits".into()),
                notes: Some(format!("${} credits left{}", to_fixed(balance, 2), used.map(|u| format!(" · ${} used to date", to_fixed(u, 2))).unwrap_or_default())),
                ..Default::default()
            },
        ));
    }
    let Some(pass) = rec(root.get("token_pass")) else { return rows };
    let Some(win) = rec(pass.get("window")) else { return rows };
    let n = |v: &Value, k: &str| strict_number(v.get(k).unwrap_or(&Value::Null));
    let (limit, used) = match (n(win, "limit"), n(win, "used")) {
        (Some(l), Some(u)) if l > 0.0 && u >= 0.0 => (l, u),
        _ => {
            rows.push(vfail(ctx, true, "Token Pass 5h", "Vercel Token Pass window had invalid limit/used (shape changed)", suffix, account));
            return rows;
        }
    };
    let remaining = n(pass, "remaining").filter(|r| *r >= 0.0);
    let window_free = (limit - used).max(0.0);
    let monthly_binds = remaining.is_some_and(|r| r < window_free);
    let free = remaining.map(|r| window_free.min(r)).unwrap_or(window_free);
    let reset = timestamp_ms_from(if monthly_binds { pass.get("resets_at").unwrap_or(&Value::Null) } else { win.get("resets_at").unwrap_or(&Value::Null) });
    let now = ctx.now_ms() as f64;
    rows.push(plan_window_bucket(
        ctx,
        &Row {
            provider: "vercel-ai".into(),
            model_id: format!("vercel-ai-5h{suffix}"),
            display_name: NAME.into(),
            window_label: "Token Pass 5h".into(),
            tier_type: "periodic_fixed".into(),
            account: account.map(str::to_string),
            used_pct: round_pct((1.0 - free / limit) * 100.0),
            limit_window_hours: Some(5.0),
            reset_in_seconds: reset.map(|r| js_round((r - now) / 1000.0).max(0.0)).unwrap_or(0.0),
            resets_at: reset.map(|r| iso(r as i64)),
            reset_unknown: reset.is_none(),
            limit_label: Some(format!("${} of ${} this window", to_fixed(used, 2), to_fixed(limit, 2))),
            notes: remaining.map(|r| format!("Token Pass ${} left this month", to_fixed(r, 2))),
            ..Default::default()
        },
    ));
    rows
}

pub async fn vercel(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let accounts = keyed_accounts(ctx, "AI_GATEWAY_API_KEY");
    if accounts.is_empty() {
        return Ok(vec![vfail(ctx, false, "AI Gateway credits", "set AI_GATEWAY_API_KEY (Vercel dashboard → AI Gateway → API Keys)", "", None)]);
    }
    let mut out = Vec::new();
    for acct in &accounts {
        let account = key_account_name(acct, accounts.len());
        let suffix = account_model_suffix(acct, accounts.len());
        match get(ctx, "https://ai-gateway.vercel.sh/v1/credits", &acct.key, false).await {
            Ok(data) => out.extend(vercel_rows(ctx, rec(Some(&data)), &suffix, account.as_deref())),
            Err(e) => out.push(vfail(ctx, false, "AI Gateway credits", &describe_http_failure(NAME, &e), &suffix, account.as_deref())),
        }
    }
    Ok(out)
}
