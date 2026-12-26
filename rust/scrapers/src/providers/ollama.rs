//! Ollama Cloud included credits and purchased balance.
//! Port of src/scraper/providers/ollama-cloud.ts.

use crate::base::{js_round, metered_bucket, plan_window_bucket, round_money, round_pct, strict_number, timestamp_ms_from, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{Error, Request};
use crate::providers::util::TtlCache;
use llmquota_core::text::{iso, to_fixed};
use serde_json::Value;
use std::sync::OnceLock;

static BALANCES: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn placeholder(ctx: &Ctx, reason: &str) -> Bucket {
    Spec::new("ollama-balance", "ollama-cloud", "Ollama Cloud", Some("Balance"), "periodic_fixed").unavailable(ctx, reason)
}

fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

fn num(v: Option<&Value>) -> Option<f64> {
    strict_number(v.unwrap_or(&Value::Null))
}

/// `normalizeOllamaHost`.
pub fn normalize_host(host: Option<&str>) -> Option<String> {
    let t = host.unwrap_or("").trim();
    if t.is_empty() {
        return Some("http://127.0.0.1:11434".into());
    }
    let u = reqwest::Url::parse(t).ok()?;
    if !matches!(u.scheme(), "http" | "https") || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    Some(t.trim_end_matches('/').to_string())
}

/// `parseOllamaBalance`.
pub fn parse(ctx: &Ctx, payload: &Value) -> Vec<Bucket> {
    let Some(root) = rec(Some(payload)) else { return vec![] };
    let now = ctx.now_ms() as f64;
    let last = iso(now as i64);
    let mut rows = Vec::new();
    if let Some(inc) = rec(root.get("included")) {
        if let Some(allow) = num(inc.get("allowance_usd")).filter(|a| *a > 0.0) {
            let bal = num(inc.get("balance_usd"));
            let end = rec(inc.get("period")).and_then(|p| p.get("until")).and_then(timestamp_ms_from);
            if let (Some(bal), Some(end)) = (bal.filter(|b| *b >= 0.0 && *b <= allow + 1e-6), end) {
                rows.push(plan_window_bucket(
                    ctx,
                    &Row {
                        provider: "ollama-cloud".into(),
                        model_id: "ollama-monthly".into(),
                        display_name: "Ollama Cloud".into(),
                        window_label: "Monthly credits".into(),
                        tier_type: "periodic_fixed".into(),
                        used_pct: round_pct((100.0 * (allow - bal)) / allow),
                        reset_in_seconds: js_round((end - now) / 1000.0).max(0.0),
                        resets_at: Some(iso(end as i64)),
                        limit_label: Some(format!("${} of ${} left", to_fixed(bal, 2), to_fixed(allow, 2))),
                        last_updated: Some(last.clone()),
                        ..Default::default()
                    },
                ));
            }
        }
        for (key, id, label, hours) in [("session", "ollama-session", "Session", 5.0), ("weekly", "ollama-weekly", "Weekly", 168.0)] {
            let raw = inc.get(key);
            if raw.is_none_or(Value::is_null) {
                continue;
            }
            let pool = rec(raw);
            let remaining = pool.and_then(|p| num(p.get("remaining_percent"))).filter(|r| (0.0..=100.0).contains(r));
            let reset = pool.and_then(|p| p.get("resets_at")).and_then(timestamp_ms_from);
            let (Some(remaining), Some(reset)) = (remaining, reset) else {
                rows.push(Spec::new(id, "ollama-cloud", "Ollama Cloud", Some(label), "periodic_fixed").unavailable(ctx, &format!("Ollama {} pool missing valid remaining_percent or resets_at", label.to_lowercase())));
                continue;
            };
            rows.push(plan_window_bucket(
                ctx,
                &Row {
                    provider: "ollama-cloud".into(),
                    model_id: id.into(),
                    display_name: "Ollama Cloud".into(),
                    window_label: label.into(),
                    tier_type: "periodic_fixed".into(),
                    used_pct: round_pct(100.0 - remaining),
                    reset_in_seconds: js_round((reset - now) / 1000.0).max(0.0),
                    resets_at: Some(iso(reset as i64)),
                    limit_window_hours: Some(hours),
                    last_updated: Some(last.clone()),
                    ..Default::default()
                },
            ));
        }
    }
    if let Some(p) = rec(root.get("purchased")).and_then(|p| num(p.get("balance_usd"))).filter(|p| *p > 0.0) {
        rows.push(metered_bucket(
            ctx,
            &Row {
                provider: "ollama-cloud".into(),
                model_id: "ollama-purchased".into(),
                display_name: "Ollama Cloud · Purchased".into(),
                window_label: "Purchased credits".into(),
                balance_usd: Some(round_money(p, 4)),
                backup_enabled: Some(true),
                last_updated: Some(last),
                notes: Some("Drawn after included credits; unexpired credits only".into()),
                ..Default::default()
            },
        ));
    }
    rows
}

fn failure(e: &Error, direct: bool) -> String {
    if !e.http {
        return if direct { "Ollama Cloud balance request failed or timed out".into() } else { "Local Ollama proxy balance request failed or timed out — check OLLAMA_HOST or set OLLAMA_API_KEY".into() };
    }
    let s = e.status.unwrap_or(0);
    match (s, direct) {
        (401, true) => "Ollama Cloud key rejected (HTTP 401)".into(),
        (401, false) => "Local Ollama proxy authentication failed (HTTP 401) — set OLLAMA_API_KEY".into(),
        (403, true) => "Ollama Cloud account forbidden or suspended (HTTP 403)".into(),
        (403, false) => "Local Ollama proxy access forbidden (HTTP 403) — set OLLAMA_API_KEY".into(),
        (404, false) => "Local Ollama proxy has no /api/balance route — set OLLAMA_API_KEY or upgrade/sign in to local Ollama".into(),
        (404, true) => "Ollama Cloud balance endpoint not found (HTTP 404)".into(),
        (429, _) => match e.retry_after.filter(|r| *r > 0) {
            Some(r) => format!("Ollama Cloud rate limit (HTTP 429) — retry in {r}s"),
            None => "Ollama Cloud rate limit (HTTP 429)".into(),
        },
        (s, true) => format!("Ollama Cloud balance request failed (HTTP {s})"),
        (s, false) => format!("Local Ollama proxy balance request failed (HTTP {s})"),
    }
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let cache = BALANCES.get_or_init(TtlCache::default);
    let key = ctx.var("OLLAMA_API_KEY").unwrap_or("").trim().to_string();
    let direct = !key.is_empty();
    let (mut req, cache_key) = if direct {
        use sha2::{Digest, Sha256};
        let h: String = Sha256::digest(key.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        (Request::get("https://ollama.com/api/balance").header("Authorization", format!("Bearer {key}")).header("Accept", "application/json"), format!("key:{h}"))
    } else {
        let Some(base) = normalize_host(ctx.var("OLLAMA_HOST")) else {
            return Ok(vec![placeholder(ctx, "OLLAMA_HOST must be a valid http(s) URL without embedded credentials")]);
        };
        (Request::get(format!("{base}/api/balance")).header("Accept", "application/json"), format!("local:{base}"))
    };
    let at = ctx.now_ms();
    if let Some(hit) = cache.get(&cache_key, at) {
        return Ok(hit);
    }
    req.timeout_ms = ctx.http.timeout_ms();
    match ctx.http.json_meta(req, at).await {
        Ok((data, _)) => {
            let rows = parse(ctx, &data);
            if rows.is_empty() {
                let allow = rec(rec(Some(&data)).and_then(|r| r.get("included"))).and_then(|i| num(i.get("allowance_usd")));
                let reason = if allow.is_some_and(|a| a > 0.0) { "Ollama balance reported an invalid included balance or reset period" } else { "Ollama balance reported no included allowance or funded credits" };
                return Ok(vec![placeholder(ctx, reason)]);
            }
            if rows.iter().any(|b| b.get("unavailable") != Some(&Value::Bool(true))) {
                cache.set(&cache_key, rows.clone(), at + 60_000);
            }
            Ok(rows)
        }
        Err(e) => {
            let row = placeholder(ctx, &failure(&e, direct));
            if e.http && e.status == Some(429) {
                let ms = e.retry_after.filter(|r| *r > 0).map(|r| r as i64 * 1000).unwrap_or(60_000);
                cache.set(&cache_key, vec![row.clone()], at + ms);
            }
            Ok(vec![row])
        }
    }
}
