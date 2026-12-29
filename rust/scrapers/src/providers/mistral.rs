//! Mistral prepaid credits, month-to-date spend, and API/Vibe budgets.

use super::util::{describe_http_failure, failure_ttl_ms, hash_key, rec, sn, ts, TtlCache, FAILURE_CACHE_TTL_MS, SPEND_CACHE_TTL_MS};
use crate::base::{js_round, info_bucket, metered_bucket, plan_window_bucket, round_money, round_pct, Bucket, Row, Spec};
use crate::ctx::Ctx;
use crate::http::{parse_retry_after, Error, Request};
use llmquota_core::text::{iso, to_fixed};
use reqwest::header::HeaderMap;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

const ADMIN_ORIGIN: &str = "https://admin.mistral.ai";
const CONSOLE_ORIGIN: &str = "https://console.mistral.ai";
const SESSION_EXPIRED: &str = "Mistral session expired — refresh MISTRAL_COOKIE from admin.mistral.ai";
const CF_MSG: &str = "Mistral Cloudflare challenge — refresh MISTRAL_COOKIE and retry later";

const USAGE_CATEGORIES: &[&[&str]] = &[
    &["completion", "models"],
    &["chat", "models"],
    &["vibe_code", "completion", "models"],
    &["ocr", "models"],
    &["connectors", "models"],
    &["audio", "models"],
    &["libraries_api", "pages", "models"],
    &["libraries_api", "tokens", "models"],
    &["fine_tuning", "training"],
    &["fine_tuning", "storage"],
];

static CACHE: OnceLock<TtlCache<Vec<Bucket>>> = OnceLock::new();

fn cache() -> &'static TtlCache<Vec<Bucket>> {
    CACHE.get_or_init(TtlCache::default)
}

fn placeholder(ctx: &Ctx, reason: &str) -> Vec<Bucket> {
    vec![Spec::new("mistral-credits", "mistral", "Mistral", Some("Prepaid credits"), "metered").unavailable(ctx, reason)]
}

fn with_account(rows: Vec<Bucket>, label: &Option<String>) -> Vec<Bucket> {
    match label {
        Some(l) => rows
            .into_iter()
            .map(|mut b| {
                if let Value::Object(m) = &mut b {
                    m.insert("account".into(), json!(l));
                }
                b
            })
            .collect(),
        None => rows,
    }
}

fn is_challenge_headers(headers: &HeaderMap) -> bool {
    headers.get("cf-mitigated").and_then(|v| v.to_str().ok()) == Some("challenge")
}

fn is_challenge_json(headers: &HeaderMap, text: &str) -> bool {
    if is_challenge_headers(headers) {
        return true;
    }
    let lower = text.to_lowercase();
    lower.contains("<html") || lower.contains("just a moment")
}

fn is_mistral_login_redirect(location: Option<&str>, base: &str) -> bool {
    let Some(loc) = location else { return false };
    let path = reqwest::Url::parse(base)
        .ok()
        .and_then(|b| b.join(loc).ok())
        .map(|u| u.path().to_lowercase())
        .unwrap_or_else(|| loc.split('?').next().unwrap_or("").to_lowercase());
    path.contains("/self-service/login")
}

fn parse_currency_opt(raw: Option<&str>) -> Option<String> {
    let c: String = raw
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .take(10)
        .collect::<String>()
        .to_ascii_uppercase();
    (!c.is_empty()).then_some(c)
}

fn clean_currency(raw: Option<&str>) -> String {
    parse_currency_opt(raw).unwrap_or_else(|| "USD".into())
}

/// Filter `Cookie` header to forward ONLY `csrftoken` and `ory_session_*` cookies to `console.mistral.ai`.
fn filter_console_cookies(cookie: &str) -> Option<String> {
    let mut kept = Vec::new();
    let mut has_session = false;
    for part in cookie.split(';') {
        let Some((k, v)) = part.split_once('=') else { continue };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        if key == "csrftoken" {
            kept.push(format!("{key}={val}"));
        } else if key.starts_with("ory_session_") {
            has_session = true;
            kept.push(format!("{key}={val}"));
        }
    }
    has_session.then(|| kept.join("; "))
}

enum FetchErr {
    Fatal { msg: String, retry_after: Option<i64>, is_429: bool },
    Soft(String),
}

impl FetchErr {
    fn fatal(msg: impl Into<String>) -> Self {
        Self::Fatal { msg: msg.into(), retry_after: None, is_429: false }
    }
    fn rate_limited(url: &str, headers: &HeaderMap, now_ms: i64) -> Self {
        let retry = parse_retry_after(headers.get("retry-after").and_then(|v| v.to_str().ok()), now_ms);
        let msg = match retry.filter(|s| *s > 0) {
            Some(s) => format!("Mistral rate limited (HTTP 429) — retry in {s}s"),
            None => "Mistral rate limited (HTTP 429)".into(),
        };
        let _ = url;
        Self::Fatal { msg, retry_after: retry, is_429: true }
    }
    fn ttl(&self) -> i64 {
        match self {
            Self::Fatal { is_429: true, retry_after, .. } => {
                let err = Error::http(429, "", "", *retry_after);
                failure_ttl_ms(&err)
            }
            _ => FAILURE_CACHE_TTL_MS,
        }
    }
    fn message(&self) -> &str {
        match self {
            Self::Fatal { msg, .. } | Self::Soft(msg) => msg,
        }
    }
}

async fn fetch_text(ctx: &Ctx, url: &str, origin: &str, cookie: &str, accept: &str, json_route: bool, now_ms: i64) -> Result<String, FetchErr> {
    let mut req = Request::get(url)
        .header("Cookie", cookie)
        .header("Accept", accept)
        .header("Origin", origin)
        .header("Referer", format!("{origin}/"))
        .manual();
    req.timeout_ms = ctx.http.timeout_ms();
    let res = ctx.http.fetch(&req).await.map_err(|_| FetchErr::Soft("Mistral request failed or timed out".into()))?;
    if (300..400).contains(&res.status) {
        if is_mistral_login_redirect(res.header("location"), origin) {
            return Err(FetchErr::fatal(SESSION_EXPIRED));
        }
        return Err(FetchErr::Soft(format!("Mistral redirect not followed (HTTP {})", res.status)));
    }
    if res.status == 429 {
        return Err(FetchErr::rate_limited(url, &res.headers, now_ms));
    }
    if res.status == 401 {
        return Err(FetchErr::fatal(SESSION_EXPIRED));
    }
    if json_route && is_challenge_json(&res.headers, &res.text) {
        return Err(FetchErr::fatal(CF_MSG));
    }
    if !json_route && (is_challenge_headers(&res.headers) || (res.status == 403 && res.text.to_lowercase().contains("just a moment"))) {
        return Err(FetchErr::fatal(CF_MSG));
    }
    if res.status == 403 {
        return Err(FetchErr::fatal("Mistral session rejected (HTTP 403) — refresh MISTRAL_COOKIE from admin.mistral.ai"));
    }
    if !res.ok() {
        return Err(FetchErr::Soft(format!("Mistral request failed (HTTP {})", res.status)));
    }
    Ok(res.text)
}

/// Parse `/api/billing/credits` into a USD `metered_bucket` (when USD & > 0) or an `info_bucket`.
fn parse_credits(ctx: &Ctx, payload: &Value) -> Result<Bucket, &'static str> {
    let root = rec(Some(payload)).ok_or("Mistral credits response was not a JSON object (shape changed)")?;
    let wallet = sn(root.get("wallet_amount")).ok_or("Mistral credits response missing wallet_amount (shape changed)")?;
    let notes_amt = sn(root.get("credit_notes_amount")).unwrap_or(0.0);
    let ongoing = sn(root.get("ongoing_usage_balance")).unwrap_or(0.0);
    let currency_opt = parse_currency_opt(root.get("currency").and_then(Value::as_str));
    let currency = currency_opt.as_deref().unwrap_or("");
    let available = (wallet + notes_amt - ongoing).max(0.0);
    let rounded_usd = round_money(available, 4);

    if currency == "USD" && rounded_usd > 0.0 {
        let mut notes = format!("${} available", to_fixed(available, 2));
        if notes_amt != 0.0 || ongoing != 0.0 {
            notes.push_str(&format!(
                " (wallet ${}, credit notes ${}, ongoing ${})",
                to_fixed(wallet, 2),
                to_fixed(notes_amt, 2),
                to_fixed(ongoing, 2)
            ));
        }
        Ok(metered_bucket(
            ctx,
            &Row {
                provider: "mistral".into(),
                model_id: "mistral-credits".into(),
                display_name: "Mistral".into(),
                window_label: "Prepaid credits".into(),
                balance_usd: Some(rounded_usd),
                backup_enabled: Some(true),
                limit_label: Some("Prepaid credits".into()),
                notes: Some(notes),
                ..Default::default()
            },
        ))
    } else {
        let unit = if currency.is_empty() { "credits".to_string() } else { format!("{currency} credits") };
        let notes = if currency == "USD" {
            format!("0.00 USD credits available (wallet ${}, ongoing ${})", to_fixed(wallet, 2), to_fixed(ongoing, 2))
        } else if currency.is_empty() {
            "Prepaid credits (currency unspecified, not converted to USD)".to_string()
        } else {
            format!("{currency} prepaid balance (not converted to USD)")
        };
        Ok(info_bucket(
            ctx,
            &Row {
                provider: "mistral".into(),
                model_id: "mistral-credits".into(),
                display_name: "Mistral".into(),
                window_label: "Prepaid credits".into(),
                balance_count: Some(round_money(available, 2)),
                balance_unit_label: Some(unit),
                notes: Some(notes),
                ..Default::default()
            },
        ))
    }
}

type PriceKey = (String, String, String, Option<String>, Option<String>);

fn norm_opt(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty())
}

fn build_price_table(root: &Value) -> HashMap<PriceKey, f64> {
    let mut table = HashMap::new();
    let entries = root
        .get("prices")
        .or_else(|| root.get("pricing"))
        .or_else(|| root.get("price_table"))
        .or_else(|| root.get("rates"))
        .and_then(Value::as_array);
    let Some(entries) = entries else { return table };
    for entry in entries {
        if !entry.is_object() {
            continue;
        }
        let Some(et) = norm_opt(entry.get("event_type")) else { continue };
        let Some(bm) = norm_opt(entry.get("billing_metric")) else { continue };
        let bg = norm_opt(entry.get("billing_group")).unwrap_or_default();
        let zone = norm_opt(entry.get("api_zone"));
        let tier = norm_opt(entry.get("service_tier"));
        let price = sn(entry.get("price"))
            .or_else(|| sn(entry.get("unit_price")))
            .or_else(|| sn(entry.get("rate")))
            .or_else(|| sn(entry.get("cost_per_unit")));
        let Some(price) = price.filter(|p| *p >= 0.0) else { continue };
        let unit_size = sn(entry.get("unit_size"))
            .or_else(|| sn(entry.get("per_units")))
            .filter(|u| *u > 0.0)
            .unwrap_or(1.0);
        table.insert((et, bm, bg, zone, tier), price / unit_size);
    }
    table
}

fn is_usage_item(obj: &serde_json::Map<String, Value>) -> bool {
    ["event_type", "billing_metric", "billing_group", "quantity", "total_cost", "cost", "amount"]
        .iter()
        .any(|k| obj.contains_key(*k))
}

fn collect_usage_items<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Array(arr) => {
            for item in arr {
                collect_usage_items(item, out);
            }
        }
        Value::Object(map) => {
            if is_usage_item(map) {
                out.push(v);
            } else {
                for val in map.values() {
                    collect_usage_items(val, out);
                }
            }
        }
        _ => {}
    }
}

fn lookup_price(table: &HashMap<PriceKey, f64>, item: &Value) -> Option<f64> {
    let et = norm_opt(item.get("event_type"))?;
    let bm = norm_opt(item.get("billing_metric"))?;
    let bg = norm_opt(item.get("billing_group")).unwrap_or_default();
    let zone = norm_opt(item.get("api_zone"));
    let tier = norm_opt(item.get("service_tier"));
    table
        .get(&(et.clone(), bm.clone(), bg.clone(), zone, tier))
        .or_else(|| table.get(&(et, bm, bg, None, None)))
        .copied()
}

/// Parse `/api/billing/v2/usage?month={m}&year={y}` into a `mistral-spend` `info_bucket`.
fn parse_v2_usage(ctx: &Ctx, payload: &Value, month: i8, year: i16, fallback_currency: Option<&str>) -> Result<Bucket, &'static str> {
    let root = rec(Some(payload)).ok_or("Mistral usage response was not a JSON object (shape changed)")?;
    let currency = clean_currency(root.get("currency").and_then(Value::as_str).or(fallback_currency));
    let table = build_price_table(root);
    let mut found_category = false;
    let mut total = 0.0_f64;

    for path in USAGE_CATEGORIES {
        let mut cur = Some(root);
        for seg in *path {
            cur = cur.and_then(|v| v.get(*seg));
        }
        let Some(node) = cur.filter(|v| !v.is_null()) else { continue };
        found_category = true;
        let mut items = Vec::new();
        collect_usage_items(node, &mut items);
        for item in items {
            if let Some(unit_price) = lookup_price(&table, item) {
                if let Some(qty) = sn(item.get("quantity"))
                    .or_else(|| sn(item.get("count")))
                    .or_else(|| sn(item.get("usage")))
                    .or_else(|| sn(item.get("value")))
                    .filter(|q| *q >= 0.0)
                {
                    total += qty * unit_price;
                }
            } else if let Some(direct) = sn(item.get("total_cost"))
                .or_else(|| sn(item.get("cost")))
                .or_else(|| sn(item.get("amount")))
                .filter(|c| *c >= 0.0)
            {
                total += direct;
            }
        }
    }

    if !found_category {
        return Err("Mistral usage response contained no recognized billing categories (shape changed)");
    }

    let unit = format!("{currency} spent this month");
    let notes = format!("Month-to-date usage ({year:04}-{month:02})");
    Ok(info_bucket(
        ctx,
        &Row {
            provider: "mistral".into(),
            model_id: "mistral-spend".into(),
            display_name: "Mistral".into(),
            window_label: "Month-to-date spend".into(),
            balance_count: Some(round_money(total.max(0.0), 2)),
            balance_unit_label: Some(unit),
            notes: Some(notes),
            ..Default::default()
        },
    ))
}

fn budget_bucket(ctx: &Ctx, id: &str, label: &str, obj: &Value, now_ms: i64) -> Option<Bucket> {
    let o = rec(Some(obj))?;
    let limit = sn(o.get("limit"))
        .or_else(|| sn(o.get("budget")))
        .or_else(|| sn(o.get("max")))
        .or_else(|| sn(o.get("total")))
        .filter(|v| *v > 0.0);
    let used = sn(o.get("used"))
        .or_else(|| sn(o.get("spent")))
        .or_else(|| sn(o.get("current")))
        .or_else(|| sn(o.get("usage")))
        .filter(|v| *v >= 0.0);
    let remaining = sn(o.get("remaining")).filter(|v| *v >= 0.0);
    let pct_field = sn(o.get("used_pct")).or_else(|| sn(o.get("percentage_used")));

    let used_pct = if let (Some(l), Some(u)) = (limit, used) {
        round_pct((u / l) * 100.0)
    } else if let (Some(l), Some(rem)) = (limit, remaining) {
        round_pct(((l - rem) / l) * 100.0)
    } else if let Some(p) = pct_field.filter(|v| (0.0..=100.0).contains(v)) {
        round_pct(p)
    } else {
        return None;
    };

    let end_ms = ts(o.get("reset_at"))
        .or_else(|| ts(o.get("resets_at")))
        .or_else(|| ts(o.get("period_end")))
        .or_else(|| ts(o.get("end_date")))
        .or_else(|| ts(o.get("reset_date")));

    let (reset_in_seconds, resets_at, reset_unknown) = match end_ms {
        Some(ms) => (js_round((ms - now_ms as f64) / 1000.0).max(0.0), Some(iso(ms as i64)), false),
        None => (0.0, None, true),
    };

    Some(plan_window_bucket(
        ctx,
        &Row {
            provider: "mistral".into(),
            model_id: id.into(),
            display_name: "Mistral".into(),
            window_label: label.into(),
            tier_type: "periodic_fixed".into(),
            used_pct,
            reset_in_seconds,
            resets_at,
            reset_unknown,
            ..Default::default()
        },
    ))
}

fn parse_budgets(ctx: &Ctx, payload: &Value, now_ms: i64) -> Vec<Bucket> {
    let mut rows = Vec::new();
    let Some(root) = rec(Some(payload)) else { return rows };
    if let Some(api) = root.get("api_budget") {
        if let Some(b) = budget_bucket(ctx, "mistral-api-allowance", "API allowance", api, now_ms) {
            rows.push(b);
        }
    }
    if let Some(vibe) = root.get("vibe_budget") {
        if let Some(b) = budget_bucket(ctx, "mistral-vibe", "Vibe", vibe, now_ms) {
            rows.push(b);
        }
    }
    rows
}

fn extract_json_object_after_key(text: &str, key: &str) -> Option<Value> {
    let needle = format!("\"{key}\"");
    let mut offset = 0;
    while let Some(pos) = text[offset..].find(&needle) {
        let after_key = offset + pos + needle.len();
        let rest = text[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let after_colon = after_colon.trim_start();
            if after_colon.starts_with('{') {
                let mut depth = 0usize;
                let mut in_str = false;
                let mut esc = false;
                for (i, ch) in after_colon.char_indices() {
                    if in_str {
                        if esc {
                            esc = false;
                        } else if ch == '\\' {
                            esc = true;
                        } else if ch == '"' {
                            in_str = false;
                        }
                        continue;
                    }
                    match ch {
                        '"' => in_str = true,
                        '{' => depth += 1,
                        '}' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                if let Ok(v) = llmquota_core::jsparse::parse(&after_colon[..=i]) {
                                    return Some(v);
                                }
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        offset = after_key;
    }
    None
}

fn extract_next_flight_text(html: &str) -> String {
    let mut combined = String::new();
    let marker = "self.__next_f.push([1,\"";
    let mut start = 0;
    while let Some(pos) = html[start..].find(marker) {
        let q_start = start + pos + marker.len() - 1;
        let bytes = html.as_bytes();
        let mut i = q_start + 1;
        let mut esc = false;
        while i < bytes.len() {
            if esc {
                esc = false;
                i += 1;
                continue;
            }
            if bytes[i] == b'\\' {
                esc = true;
                i += 1;
                continue;
            }
            if bytes[i] == b'"' {
                if let Ok(Value::String(s)) = llmquota_core::jsparse::parse(&html[q_start..=i]) {
                    combined.push_str(&s);
                    combined.push('\n');
                }
                start = i + 1;
                break;
            }
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
    }
    combined
}

fn parse_subscription_html(ctx: &Ctx, html: &str, now_ms: i64) -> Vec<Bucket> {
    let flight = extract_next_flight_text(html);
    let haystacks = [flight.as_str(), html];
    let mut rows = Vec::new();
    for (key, id, label) in [
        ("api_budget", "mistral-api-allowance", "API allowance"),
        ("vibe_budget", "mistral-vibe", "Vibe"),
    ] {
        for hay in haystacks {
            if let Some(obj) = extract_json_object_after_key(hay, key) {
                if let Some(b) = budget_bucket(ctx, id, label, &obj, now_ms) {
                    rows.push(b);
                    break;
                }
            }
        }
    }
    rows
}

fn parse_trpc_vibe(ctx: &Ctx, payload: &Value, now_ms: i64) -> Option<Bucket> {
    let data = rec(rec(payload.get("result")).and_then(|r| r.get("data")))
        .and_then(|d| rec(d.get("json")).or(Some(d)))
        .or_else(|| rec(Some(payload)))?;
    let target = rec(data.get("vibe_budget")).unwrap_or(data);
    budget_bucket(ctx, "mistral-vibe", "Vibe", target, now_ms)
}

async fn scrape_cookie(ctx: &Ctx, cookie: &str, now_ms: i64) -> (Vec<Bucket>, i64) {
    let mut rows = Vec::new();
    let mut first_soft_err: Option<String> = None;
    let mut credits_currency: Option<String> = None;

    // 1. Credits
    match fetch_text(ctx, &format!("{ADMIN_ORIGIN}/api/billing/credits"), ADMIN_ORIGIN, cookie, "application/json", true, now_ms).await {
        Ok(text) => match llmquota_core::jsparse::parse(&text) {
            Ok(parsed) => {
                credits_currency = parse_currency_opt(parsed.get("currency").and_then(Value::as_str));
                match parse_credits(ctx, &parsed) {
                    Ok(b) => rows.push(b),
                    Err(r) => {
                        first_soft_err.get_or_insert_with(|| r.to_string());
                    }
                }
            }
            Err(_) => {
                first_soft_err.get_or_insert_with(|| "Mistral credits response was not valid JSON (shape changed)".into());
            }
        },
        Err(e @ FetchErr::Fatal { .. }) => return (placeholder(ctx, e.message()), e.ttl()),
        Err(FetchErr::Soft(r)) => {
            first_soft_err.get_or_insert(r);
        }
    }

    // 2. Month-to-date v2 usage
    let dt = jiff::Timestamp::from_millisecond(now_ms).unwrap_or_default().to_zoned(jiff::tz::TimeZone::UTC);
    let usage_url = format!("{ADMIN_ORIGIN}/api/billing/v2/usage?month={}&year={}", dt.month(), dt.year());
    match fetch_text(ctx, &usage_url, ADMIN_ORIGIN, cookie, "application/json", true, now_ms).await {
        Ok(text) => match llmquota_core::jsparse::parse(&text) {
            Ok(parsed) => match parse_v2_usage(ctx, &parsed, dt.month(), dt.year(), credits_currency.as_deref()) {
                Ok(b) => rows.push(b),
                Err(r) => {
                    first_soft_err.get_or_insert_with(|| r.to_string());
                }
            },
            Err(_) => {
                first_soft_err.get_or_insert_with(|| "Mistral usage response was not valid JSON (shape changed)".into());
            }
        },
        Err(e @ FetchErr::Fatal { .. }) => return (placeholder(ctx, e.message()), e.ttl()),
        Err(FetchErr::Soft(r)) => {
            first_soft_err.get_or_insert(r);
        }
    }

    // 3. Best-effort subscription budgets (Next.js Flight chunks)
    let mut have_vibe = false;
    match fetch_text(ctx, &format!("{ADMIN_ORIGIN}/subscription"), ADMIN_ORIGIN, cookie, "text/html", false, now_ms).await {
        Ok(html) => {
            let sub_rows = parse_subscription_html(ctx, &html, now_ms);
            have_vibe = sub_rows.iter().any(|b| b.get("model_id").and_then(Value::as_str) == Some("mistral-vibe"));
            rows.extend(sub_rows);
        }
        Err(e @ FetchErr::Fatal { .. }) => return (placeholder(ctx, e.message()), e.ttl()),
        Err(FetchErr::Soft(_)) => {}
    }

    // 4. Optional console.mistral.ai tRPC billing.vibeUsage (only csrftoken + ory_session_*)
    if !have_vibe {
        if let Some(console_cookie) = filter_console_cookies(cookie) {
            let trpc_url = format!("{CONSOLE_ORIGIN}/api/trpc/billing.vibeUsage");
            match fetch_text(ctx, &trpc_url, CONSOLE_ORIGIN, &console_cookie, "application/json", true, now_ms).await {
                Ok(text) => {
                    if let Ok(parsed) = llmquota_core::jsparse::parse(&text) {
                        if let Some(b) = parse_trpc_vibe(ctx, &parsed, now_ms) {
                            rows.push(b);
                        }
                    }
                }
                Err(e @ FetchErr::Fatal { .. }) => return (placeholder(ctx, e.message()), e.ttl()),
                Err(FetchErr::Soft(_)) => {}
            }
        }
    }

    if rows.is_empty() {
        let reason = first_soft_err.unwrap_or_else(|| "Mistral returned no billing credits, usage, or budget data".into());
        (placeholder(ctx, &reason), FAILURE_CACHE_TTL_MS)
    } else {
        (rows, SPEND_CACHE_TTL_MS)
    }
}

async fn scrape_api_key(ctx: &Ctx, api_key: &str, now_ms: i64) -> (Vec<Bucket>, i64) {
    let url = "https://api.mistral.ai/v1/billing/budget";
    let mut req = Request::get(url)
        .header("x-api-key", api_key)
        .header("Accept", "application/json")
        .manual();
    req.timeout_ms = ctx.http.timeout_ms();
    let res = match ctx.http.fetch(&req).await {
        Ok(r) => r,
        Err(_) => return (placeholder(ctx, "Mistral budget request failed or timed out"), FAILURE_CACHE_TTL_MS),
    };
    if res.status == 429 {
        let retry = parse_retry_after(res.header("retry-after"), now_ms);
        let err = Error::http(429, url, "", retry);
        return (placeholder(ctx, &describe_http_failure("Mistral", &err)), failure_ttl_ms(&err));
    }
    if is_challenge_json(&res.headers, &res.text) {
        return (placeholder(ctx, CF_MSG), FAILURE_CACHE_TTL_MS);
    }
    if !res.ok() {
        let err = Error::http(res.status, url, "", None);
        return (placeholder(ctx, &describe_http_failure("Mistral", &err)), failure_ttl_ms(&err));
    }
    let Ok(parsed) = llmquota_core::jsparse::parse(&res.text) else {
        return (placeholder(ctx, "Mistral budget response was not valid JSON (shape changed)"), FAILURE_CACHE_TTL_MS);
    };
    let rows = parse_budgets(ctx, &parsed, now_ms);
    if rows.is_empty() {
        (placeholder(ctx, "Mistral budget response had no api_budget or vibe_budget entries"), FAILURE_CACHE_TTL_MS)
    } else {
        (rows, SPEND_CACHE_TTL_MS)
    }
}

pub async fn scrape(ctx: &Ctx) -> Result<Vec<Bucket>, Error> {
    let label = ctx.var("MISTRAL_LABEL").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let cookie = ctx.var("MISTRAL_COOKIE").map(str::trim).unwrap_or("");
    let api_key = ctx.var("MISTRAL_API_KEY").map(str::trim).unwrap_or("");

    if cookie.is_empty() && api_key.is_empty() {
        return Ok(with_account(
            placeholder(ctx, "set MISTRAL_COOKIE from admin.mistral.ai DevTools (or MISTRAL_API_KEY)"),
            &label,
        ));
    }

    let now = ctx.now_ms();
    let mode = if !cookie.is_empty() { "cookie" } else { "key" };
    let secret = if !cookie.is_empty() { cookie } else { api_key };
    let cache_key = format!("{mode}:{}", hash_key(secret));
    if let Some(hit) = cache().get(&cache_key, now) {
        return Ok(with_account(hit, &label));
    }

    let (rows, ttl) = if !cookie.is_empty() {
        scrape_cookie(ctx, cookie, now).await
    } else {
        scrape_api_key(ctx, api_key, now).await
    };

    cache().set(&cache_key, rows.clone(), now + ttl);
    Ok(with_account(rows, &label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_ctx() -> Ctx {
        Ctx::new(HashMap::new(), PathBuf::from("."), PathBuf::from("."))
    }

    #[test]
    fn credits_usd_vs_eur() {
        let ctx = test_ctx();
        let usd = json!({
            "wallet_amount": 25.0,
            "credit_notes_amount": 5.0,
            "ongoing_usage_balance": 2.5,
            "currency": "usd"
        });
        let b = parse_credits(&ctx, &usd).unwrap();
        assert_eq!(b["model_id"], "mistral-credits");
        assert!(b.get("info_only").is_none());
        assert_eq!(b["capacity"]["balance_usd"], 27.5);
        assert_eq!(b["capacity"]["backup_enabled"], true);

        let eur = json!({
            "wallet_amount": 20.0,
            "credit_notes_amount": 0.0,
            "ongoing_usage_balance": 5.0,
            "currency": "EUR"
        });
        let b_eur = parse_credits(&ctx, &eur).unwrap();
        assert_eq!(b_eur["info_only"], true);
        assert!(b_eur["capacity"].get("balance_usd").is_none());
        assert_eq!(b_eur["capacity"]["balance_count"], 15.0);
        assert_eq!(b_eur["capacity"]["balance_unit_label"], "EUR credits");

        let zero_usd = json!({ "wallet_amount": 1.0, "ongoing_usage_balance": 5.0, "currency": "USD" });
        let b_zero = parse_credits(&ctx, &zero_usd).unwrap();
        assert_eq!(b_zero["info_only"], true);
        assert_eq!(b_zero["capacity"]["balance_count"], 0.0);
        assert!(b_zero["capacity"].get("balance_usd").is_none());
    }

    #[test]
    fn v2_usage_price_matching_and_fallback() {
        let ctx = test_ctx();
        let payload = json!({
            "currency": "EUR",
            "prices": [
                { "event_type": "completion", "billing_metric": "tokens", "billing_group": "input", "api_zone": "eu", "service_tier": "priority", "price": 0.002 },
                { "event_type": "completion", "billing_metric": "tokens", "billing_group": "input", "price": 0.001 },
                { "event_type": "ocr", "billing_metric": "pages", "billing_group": "std", "price": 0.01 }
            ],
            "completion": {
                "models": {
                    "mistral-large": [
                        { "event_type": "completion", "billing_metric": "tokens", "billing_group": "input", "api_zone": "eu", "service_tier": "priority", "quantity": 1000 },
                        { "event_type": "completion", "billing_metric": "tokens", "billing_group": "input", "api_zone": "us", "service_tier": "standard", "quantity": 500 }
                    ]
                }
            },
            "ocr": {
                "models": {
                    "mistral-ocr": [
                        { "event_type": "ocr", "billing_metric": "pages", "billing_group": "std", "quantity": 120 }
                    ]
                }
            },
            "fine_tuning": {
                "training": [],
                "storage": []
            }
        });
        let b = parse_v2_usage(&ctx, &payload, 12, 2026, None).unwrap();
        assert_eq!(b["model_id"], "mistral-spend");
        assert_eq!(b["info_only"], true);
        // 1000*0.002 (2.0) + 500*0.001 (0.5) + 120*0.01 (1.2) = 3.7
        assert_eq!(b["capacity"]["balance_count"], 3.7);
        assert_eq!(b["capacity"]["balance_unit_label"], "EUR spent this month");
    }

    #[test]
    fn cookie_filtering_for_console() {
        let raw = "admin_pref=xyz; csrftoken=abc123; __cf_bm=secret; ory_session_mistral=sess999; other=1";
        assert_eq!(
            filter_console_cookies(raw).as_deref(),
            Some("csrftoken=abc123; ory_session_mistral=sess999")
        );
        assert_eq!(filter_console_cookies("csrftoken=abc123; other=1"), None);
    }

    #[test]
    fn budget_parsing_with_and_without_reset() {
        let ctx = test_ctx();
        let now = 1_767_225_600_000_i64; // 2026-01-01T00:00:00Z
        let payload = json!({
            "api_budget": { "used": 25.0, "limit": 100.0, "reset_at": "2026-02-01T00:00:00Z" },
            "vibe_budget": { "used": 10.0, "limit": 50.0 }
        });
        let rows = parse_budgets(&ctx, &payload, now);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["model_id"], "mistral-api-allowance");
        assert_eq!(rows[0]["capacity"]["used_pct"], 25.0);
        assert!(rows[0]["capacity"].get("reset_unknown").is_none());
        assert_eq!(rows[1]["model_id"], "mistral-vibe");
        assert_eq!(rows[1]["capacity"]["used_pct"], 20.0);
        assert_eq!(rows[1]["capacity"]["reset_unknown"], true);

        let html = r#"<script>self.__next_f.push([1,"{\"api_budget\":{\"used\":30,\"limit\":60}}"])</script>"#;
        let sub_rows = parse_subscription_html(&ctx, html, now);
        assert_eq!(sub_rows.len(), 1);
        assert_eq!(sub_rows[0]["capacity"]["used_pct"], 50.0);
        assert_eq!(sub_rows[0]["capacity"]["reset_unknown"], true);
    }
}
