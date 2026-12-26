//! ChatGPT / Codex rate limits. Port of src/scraper/providers/chatgpt.ts.

use crate::base::{jwt_exp_seconds, metered_bucket, num, parse_numeric, plan_window_bucket, reset_seconds_from, round_money, round_pct, js_round, Bucket, ResetInput, Row, Spec};
use crate::credentials::{read_json, write_json_atomic};
use crate::ctx::Ctx;
use crate::http::{Body, Error, Request};
use crate::providers::claude::{form, truthy};
use llmquota_core::json::number;
use llmquota_core::text::{parse_ms, APP_VERSION};
use serde_json::{json, Map, Value};

const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
const RESET_CREDITS_URL: &str = "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";
const SUBSCRIPTIONS_URL: &str = "https://chatgpt.com/backend-api/subscriptions";
const ACCOUNTS_BASE_URL: &str = "https://chatgpt.com/backend-api/accounts";
const TOKEN_URL: &str = "https://auth.openai.com/oauth/token";

fn auth_path(ctx: &Ctx) -> std::path::PathBuf {
    ctx.path_env("CODEX_AUTH_PATH", ctx.home.join(".codex").join("auth.json"))
}

fn fail(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("chatgpt-usage", "openai", "ChatGPT", Some("rate limits"), "rolling_window").unavailable(ctx, reason)]
}

/// `encodeURIComponent`.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn is_expired(ctx: &Ctx, token: &str) -> bool {
    match jwt_exp_seconds(token).filter(|e| *e != 0.0) {
        Some(e) => ctx.now_ms() as f64 > e * 1000.0,
        None => false,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

async fn refresh_tokens(ctx: &Ctx, auth: &Value) -> Result<Value, Error> {
    let refresh = s(&auth["tokens"], "refresh_token").filter(|r| !r.is_empty()).ok_or_else(|| Error::msg("no refresh_token in auth.json"))?;
    let client = ctx.var("CODEX_OAUTH_CLIENT_ID").unwrap_or("app_EMoamEEZ73f0CkXaXp7hrann");
    let body = form(&[("grant_type", "refresh_token"), ("client_id", client), ("refresh_token", refresh)]);
    let res = ctx.http.json(Request::post(TOKEN_URL, Body::Text(body)).header("Content-Type", "application/x-www-form-urlencoded")).await?;
    let mut next = auth.as_object().cloned().unwrap_or_default();
    let mut tokens = auth.get("tokens").and_then(Value::as_object).cloned().unwrap_or_default();
    let set = |m: &mut Map<String, Value>, k: &str, v: Option<Value>| match v.filter(|v| !v.is_null()) {
        Some(v) => {
            m.insert(k.into(), v);
        }
        None => {
            // `{ k: undefined }`: JSON drops the key.
            m.remove(k);
        }
    };
    set(&mut tokens, "access_token", res.get("access_token").cloned());
    set(&mut tokens, "refresh_token", Some(res.get("refresh_token").filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json!(refresh))));
    set(&mut tokens, "id_token", res.get("id_token").filter(|v| !v.is_null()).cloned().or_else(|| auth["tokens"].get("id_token").cloned()));
    next.insert("tokens".into(), Value::Object(tokens));
    next.insert("last_refresh".into(), json!(ctx.now_iso()));
    let next = Value::Object(next);
    if let Err(e) = write_json_atomic(&auth_path(ctx), &next, true, None, Some(".bak-quota-dashboard")) {
        eprintln!("[chatgpt] could not persist refreshed tokens: {e}");
    }
    Ok(next)
}

fn reset_info(ctx: &Ctx, w: &Value) -> (f64, Option<String>) {
    if let Some(at) = w.get("reset_at").and_then(Value::as_f64) {
        return reset_seconds_from(ctx.now_ms(), ResetInput { epoch_sec: Some(at), ..Default::default() });
    }
    if let Some(rel) = w.get("reset_after_seconds").and_then(Value::as_f64) {
        return reset_seconds_from(ctx.now_ms(), ResetInput { relative_sec: Some(rel), ..Default::default() });
    }
    (0.0, None)
}

fn window_secs(w: &Value) -> Option<f64> {
    w.get("limit_window_seconds").and_then(Value::as_f64).filter(|s| *s != 0.0)
}

fn window_bucket(ctx: &Ctx, meta: &Meta, w: &Value, note: &str) -> Bucket {
    let (secs, at) = reset_info(ctx, w);
    plan_window_bucket(
        ctx,
        &Row {
            provider: "openai".into(),
            model_id: meta.id.clone(),
            display_name: meta.display.clone(),
            window_label: meta.label.clone(),
            tier_type: meta.tier.into(),
            used_pct: round_pct(w.get("used_percent").and_then(Value::as_f64).unwrap_or(f64::NAN)),
            reset_in_seconds: secs,
            limit_window_hours: window_secs(w).map(|s| js_round((s / 3600.0) * 10.0) / 10.0),
            resets_at: at,
            limit_label: Some(note.into()),
            notes: Some(note.into()),
            ..Default::default()
        },
    )
}

async fn fetch_reset_credits(ctx: &Ctx, headers: &[(String, String)]) -> Result<Vec<Value>, Error> {
    let res = ctx.http.json(with(Request::get(RESET_CREDITS_URL), headers)).await?;
    let now = ctx.now_ms();
    let exp = |c: &Value| s(c, "expires_at").filter(|e| !e.is_empty()).map(|e| parse_ms(e).map(|t| t as f64).unwrap_or(f64::NAN)).unwrap_or(f64::INFINITY);
    let mut out: Vec<Value> = res
        .get("credits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| s(c, "status") == Some("available") && c.get("id").is_some_and(truthy))
        .filter(|c| match s(c, "expires_at").filter(|e| !e.is_empty()) {
            None => true,
            Some(e) => parse_ms(e).is_some_and(|t| t > now),
        })
        .cloned()
        .collect();
    out.sort_by(|a, b| (exp(a) - exp(b)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out)
}

fn with(mut r: Request, headers: &[(String, String)]) -> Request {
    for (k, v) in headers {
        r = r.header(k, v.clone());
    }
    r
}

async fn fetch_renewal(ctx: &Ctx, headers: &[(String, String)], account: Option<&str>) -> Result<Option<Value>, Error> {
    let Some(acct) = account.filter(|a| !a.is_empty()) else { return Ok(None) };
    let res = ctx.http.json(with(Request::get(format!("{SUBSCRIPTIONS_URL}?account_id={}", encode_uri_component(acct))), headers)).await?;
    let ent = res.get("entitlement").cloned().unwrap_or(Value::Null);
    let nn = |v: Option<&Value>| v.filter(|x| !x.is_null()).cloned();
    let at = nn(ent.get("renews_at")).or_else(|| nn(ent.get("expires_at"))).or_else(|| nn(res.get("active_until")));
    let Some(at) = at.filter(truthy) else { return Ok(None) };
    let at_s = crate::providers::claude::js_string(&at);
    if parse_ms(&at_s).is_none() {
        return Ok(None);
    }
    let cycle = nn(ent.get("billing_period")).or_else(|| nn(res.get("billing_period")));
    let plan = nn(ent.get("subscription_plan")).or_else(|| res.get("plan_type").cloned());
    let change = ent.get("scheduled_plan_change").cloned().unwrap_or(Value::Null);
    let note = change.get("plan_type").filter(|p| truthy(p)).map(|p| {
        let on = s(&change, "changes_at").filter(|c| !c.is_empty()).map(|c| format!(" on {}", c.chars().take(10).collect::<String>())).unwrap_or_default();
        format!("plan changes to {}{on}", crate::providers::claude::js_string(p))
    });
    let mut m = Map::new();
    m.insert("at".into(), at);
    if let Some(c) = cycle.filter(truthy) {
        m.insert("cycle".into(), c);
    }
    if let Some(Value::Bool(b)) = res.get("last_active_subscription").and_then(|l| l.get("will_renew")) {
        m.insert("auto_renew".into(), json!(b));
    }
    if let Some(p) = plan.filter(truthy) {
        m.insert("plan".into(), p);
    }
    if let Some(n) = note {
        m.insert("note".into(), json!(n));
    }
    m.insert("source".into(), json!("provider_api"));
    Ok(Some(Value::Object(m)))
}

struct Meta {
    id: String,
    label: String,
    display: String,
    tier: &'static str,
}

fn plan_name(raw: Option<&str>) -> String {
    let Some(r) = raw.filter(|r| !r.is_empty()) else { return "ChatGPT".into() };
    match r.to_lowercase().as_str() {
        "prolite" => "Pro Lite".into(),
        "plus" => "Plus".into(),
        "pro" => "Pro".into(),
        "free" => "Free".into(),
        "team" => "Team".into(),
        "enterprise" => "Enterprise".into(),
        "business" => "Business".into(),
        _ => {
            let mut c = r.chars();
            let first = c.next().map(|f| f.to_uppercase().collect::<String>()).unwrap_or_default();
            format!("{first}{}", c.as_str())
        }
    }
}

fn describe_window(w: &Value, plan: &str) -> Meta {
    let hours = window_secs(w).map(|s| s / 3600.0);
    match hours {
        Some(h) if h >= 24.0 * 6.0 => Meta { id: "chatgpt-weekly".into(), label: "Weekly".into(), display: format!("ChatGPT {plan} · Weekly"), tier: "periodic_fixed" },
        Some(h) if h <= 8.0 => Meta { id: "chatgpt-5h".into(), label: "5h session".into(), display: format!("ChatGPT {plan} · 5-hour session"), tier: "rolling_window" },
        Some(h) => {
            let r = number(js_round(h * 10.0) / 10.0);
            let label = format!("{r}h window");
            Meta { id: format!("chatgpt-{r}h"), display: format!("ChatGPT {plan} · {label}"), label, tier: "rolling_window" }
        }
        None => Meta { id: "chatgpt-window".into(), label: "rate-limit window".into(), display: format!("ChatGPT {plan} · rate-limit window"), tier: "rolling_window" },
    }
}

fn credit_number(raw: Option<&Value>) -> Option<f64> {
    parse_numeric(raw.unwrap_or(&Value::Null)).map(|n| round_money(n, 2))
}

async fn backup_bucket(ctx: &Ctx, usage: &Value, headers: &[(String, String)], account: Option<&str>) -> Bucket {
    let credits = usage.get("credits").cloned().unwrap_or(Value::Null);
    let now_iso = ctx.now_iso();
    let row = Row {
        model_id: "chatgpt-backup".into(),
        provider: "openai".into(),
        display_name: "ChatGPT · Credits (backup)".into(),
        window_label: "backup balance".into(),
        backup_enabled: Some(true),
        last_updated: Some(now_iso),
        ..Default::default()
    };
    if credits.get("unlimited").is_some_and(truthy) {
        return metered_bucket(ctx, &Row { limit_label: Some("Unlimited credits".into()), notes: Some("ChatGPT unlimited extra usage credits".into()), ..row });
    }
    let mut balance = credit_number(credits.get("balance"));
    let has_credits = credits.get("has_credits").is_some_and(truthy);
    if balance.is_none() && has_credits {
        if let Some(acct) = account.filter(|a| !a.is_empty()) {
            let url = format!("{ACCOUNTS_BASE_URL}/{}/remaining_balance", encode_uri_component(acct));
            match ctx.http.json(with(Request::get(url), headers)).await {
                Ok(r) => balance = credit_number(r.get("balance")),
                Err(e) => eprintln!("[chatgpt] workspace balance fetch failed: {}", e.message),
            }
        }
    }
    if let Some(bal) = balance {
        let ind = usage.get("spend_control").and_then(|s| s.get("individual_limit")).cloned().unwrap_or(Value::Null);
        let used = credit_number(ind.get("used"));
        let limit = credit_number(ind.get("limit"));
        let cap = limit.filter(|l| *l > 0.0).map(|l| format!("{}/{} monthly cap", number(used.unwrap_or(0.0)), number(l)));
        let status = if credits.get("overage_limit_reached").is_some_and(truthy) {
            Some("overage limit reached".to_string())
        } else if bal > 0.0 {
            Some("extra usage credits".to_string())
        } else {
            None
        };
        let parts: Vec<String> = [status, cap].into_iter().flatten().collect();
        return metered_bucket(
            ctx,
            &Row {
                balance_credits: Some(bal),
                limit_label: (!parts.is_empty()).then(|| parts.join(" · ")),
                notes: Some("ChatGPT backup credits (used after the plan quota)".into()),
                ..row
            },
        );
    }
    Spec::new("chatgpt-backup", "openai", "ChatGPT · Credits (backup)", Some("backup balance"), "metered")
        .unavailable(ctx, if has_credits { "workspace credit balance hidden" } else { "no credit balance reported" })
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let Some(mut auth) = read_json(&auth_path(ctx)).filter(truthy) else {
        return Ok(fail(ctx, "no Codex auth — run `codex login` (or set OPENAI_SESSION_TOKEN)"));
    };
    let initial = auth["tokens"].get("access_token").filter(|t| truthy(t)).cloned();
    let Some(initial) = initial else {
        return Ok(fail(ctx, "no Codex auth — run `codex login` (or set OPENAI_SESSION_TOKEN)"));
    };
    if let Some(t) = ctx.var_set("OPENAI_SESSION_TOKEN") {
        let mut tokens = auth.get("tokens").and_then(Value::as_object).cloned().unwrap_or_default();
        tokens.insert("access_token".into(), json!(t));
        auth["tokens"] = Value::Object(tokens);
    }
    let tok_str = |v: &Value| crate::providers::claude::js_string(v);
    let mut access = auth["tokens"].get("access_token").filter(|v| !v.is_null()).map(tok_str).unwrap_or_else(|| tok_str(&initial));
    if is_expired(ctx, &access) {
        if ctx.var("CODEX_ENABLE_REFRESH") == Some("1") {
            match refresh_tokens(ctx, &auth).await {
                Ok(next) => {
                    auth = next;
                    if let Some(a) = auth["tokens"].get("access_token").filter(|v| !v.is_null()) {
                        access = tok_str(a);
                    }
                }
                Err(e) => return Ok(fail(ctx, &format!("Codex token expired and refresh failed — run codex login: {}", e.message))),
            }
        } else {
            return Ok(fail(ctx, "Codex token expired — run `codex login` (or set CODEX_ENABLE_REFRESH=1)"));
        }
    }
    let account_id = auth["tokens"].get("account_id").filter(|v| !v.is_null()).map(tok_str);
    let mut headers = vec![("Authorization".to_string(), format!("Bearer {access}"))];
    if let Some(a) = account_id.as_ref().filter(|a| !a.is_empty()) {
        headers.push(("ChatGPT-Account-Id".into(), a.clone()));
    }
    headers.push(("User-Agent".into(), format!("llmquota/{APP_VERSION} (personal local usage tracker)")));

    let usage = match ctx.http.json(with(Request::get(USAGE_URL), &headers)).await {
        Ok(u) => u,
        Err(e) if e.http && matches!(e.status, Some(401) | Some(403)) => return Ok(fail(ctx, "Codex session rejected — run `codex login`")),
        Err(e) => return Ok(fail(ctx, &format!("ChatGPT usage fetch failed — {}", e.message))),
    };
    let rl = usage.get("rate_limit").cloned().unwrap_or(Value::Null);
    let pw = rl.get("primary_window").filter(|w| truthy(w)).cloned();
    let sw = rl.get("secondary_window").filter(|w| truthy(w)).cloned();
    if !truthy(&rl) || (pw.is_none() && sw.is_none()) {
        let plan = usage.get("plan_type").filter(|p| !p.is_null()).map(tok_str).unwrap_or_else(|| "unknown".into());
        return Ok(fail(ctx, &format!("ChatGPT returned no rate-limit windows (plan: {plan})")));
    }
    let plan = plan_name(usage.get("plan_type").and_then(Value::as_str));
    let mut windows: Vec<Value> = [pw, sw].into_iter().flatten().collect();
    windows.sort_by(|a, b| {
        let f = |w: &Value| w.get("limit_window_seconds").and_then(Value::as_f64).unwrap_or(0.0);
        f(a).partial_cmp(&f(b)).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut buckets = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for w in &windows {
        let meta = describe_window(w, &plan);
        if !seen.insert(meta.id.clone()) {
            continue;
        }
        buckets.push(window_bucket(ctx, &meta, w, &format!("{plan} plan")));
    }
    let credits = match fetch_reset_credits(ctx, &headers).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[chatgpt] reset-credits fetch failed: {}", e.message);
            vec![]
        }
    };
    let available = if !credits.is_empty() {
        Some(credits.len() as f64)
    } else {
        usage.get("rate_limit_reset_credits").and_then(|r| r.get("available_count")).and_then(Value::as_f64)
    };
    if let Some(n) = available {
        for b in &mut buckets {
            let prev = b.get("notes").and_then(Value::as_str).unwrap_or("").to_string();
            b["notes"] = json!(format!("{prev} · {} banked reset{}", number(n), if n == 1.0 { "" } else { "s" }).trim());
        }
    }
    if !credits.is_empty() {
        let rc: Vec<Value> = credits
            .iter()
            .map(|c| {
                let mut m = Map::new();
                for k in ["id", "title", "description", "status", "reset_type", "granted_at", "expires_at"] {
                    if let Some(v) = c.get(k) {
                        m.insert(k.into(), v.clone());
                    }
                }
                Value::Object(m)
            })
            .collect();
        buckets[0]["reset_credits"] = Value::Array(rc);
    }
    match fetch_renewal(ctx, &headers, account_id.as_deref()).await {
        Ok(Some(r)) => buckets[0]["renewal"] = r,
        Ok(None) => {}
        Err(e) => eprintln!("[chatgpt] subscription fetch failed: {}", e.message),
    }
    buckets.push(backup_bucket(ctx, &usage, &headers, account_id.as_deref()).await);
    let _ = num;
    Ok(buckets)
}

/// `decodeURIComponent`; None when it would throw (malformed escapes/UTF-8).
pub fn decode_uri_component(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
