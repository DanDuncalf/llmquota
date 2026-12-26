//! The grouped plain-text report. Port of src/server/text-render.ts with the
//! helpers it uses from src/lib/{format,time,metered,credits}.ts and
//! src/cards/renewal.ts.

use crate::cards::Registry;
use crate::json::number;
use crate::rules::{self, provider, spec_for};
use jiff::{civil::Date, tz::TimeZone, Timestamp};
use serde_json::Value;

pub const APP_NAME: &str = "LLMQuota";
pub const APP_VERSION: &str = env!("LLMQUOTA_VERSION");
const WIDTH: usize = 94;
const ANSI_RESET: &str = "\x1b[0m";

/// JS `Number.prototype.toFixed` (round half up on the exact binary value).
pub fn to_fixed(n: f64, digits: usize) -> String {
    if !n.is_finite() {
        return number(n);
    }
    if n.abs() >= 1e21 {
        return number(n);
    }
    let exact = format!("{:.60}", n.abs());
    let (int_part, frac) = exact.split_once('.').unwrap();
    let mut digits_vec: Vec<u8> = int_part.bytes().chain(frac.bytes().take(digits)).map(|b| b - b'0').collect();
    let round_up = frac.as_bytes().get(digits).is_some_and(|d| *d >= b'5');
    if round_up {
        let mut i = digits_vec.len();
        loop {
            if i == 0 {
                digits_vec.insert(0, 1);
                break;
            }
            i -= 1;
            if digits_vec[i] == 9 {
                digits_vec[i] = 0;
            } else {
                digits_vec[i] += 1;
                break;
            }
        }
    }
    let s: String = digits_vec.iter().map(|d| (d + b'0') as char).collect();
    let split = s.len() - digits;
    let body = if digits == 0 { s.clone() } else { format!("{}.{}", &s[..split], &s[split..]) };
    if n < 0.0 { format!("-{body}") } else { body }
}

/// en-US `toLocaleString()` for an integer.
pub fn grouped(n: f64) -> String {
    let s = format!("{}", n.abs() as u64);
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0.0 { format!("-{out}") } else { out }
}

pub fn fmt_tokens(n: Option<f64>) -> String {
    match n {
        Some(n) if n.is_finite() && n > 0.0 => {
            if n < 1000.0 {
                number(n.round())
            } else if n < 1_000_000.0 {
                format!("{}k", to_fixed(n / 1000.0, if n < 10_000.0 { 1 } else { 0 }))
            } else if n < 1_000_000_000.0 {
                format!("{}M", to_fixed(n / 1_000_000.0, 2))
            } else {
                format!("{}B", to_fixed(n / 1_000_000_000.0, 2))
            }
        }
        _ => "—".into(),
    }
}

pub fn fmt_pct(n: Option<f64>) -> String {
    match n {
        Some(n) if n.is_finite() => format!("{}%", to_fixed(n, 1)),
        _ => "—".into(),
    }
}

pub fn format_usd(n: f64) -> String {
    if n == 0.0 {
        "$0.00".into()
    } else if n < 0.01 {
        format!("${}", to_fixed(n, 4))
    } else {
        format!("${}", to_fixed(n, 2))
    }
}

pub fn format_credits(n: f64) -> String {
    if n.fract() == 0.0 { grouped(n) } else { to_fixed(n, 2) }
}

fn catalog_source_label(src: Option<&str>) -> &'static str {
    match src {
        Some("provider_api") => "from provider API",
        Some("local_config") => "from local CLI config",
        Some("mixed") => "provider API + observed",
        Some("observed") => "observed in local logs",
        _ => "catalog unavailable",
    }
}

/// `formatDuration` with default options.
pub fn format_duration(seconds: Option<f64>) -> String {
    let Some(sec) = seconds.filter(|s| s.is_finite() && *s > 0.0) else { return "now".into() };
    let s = js_round(sec) as i64;
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{s}s")
    }
}

/// JS `Math.round` (half toward +infinity).
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// JS `Date.parse` for the ISO strings the snapshot carries.
pub fn parse_ms(iso: &str) -> Option<i64> {
    iso.parse::<Timestamp>().ok().map(|t| t.as_millisecond()).or_else(|| {
        // Date-only ISO strings are UTC midnight in JS.
        iso.parse::<Date>().ok().and_then(|d| d.to_zoned(TimeZone::UTC).ok()).map(|z| z.timestamp().as_millisecond())
    })
}

pub fn reset_seconds(cap: &Value, now: i64) -> f64 {
    let from_iso = cap
        .get("resets_at")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .and_then(parse_ms)
        .map(|ts| (((ts - now) as f64) / 1000.0).floor().max(0.0));
    from_iso.or_else(|| cap.get("reset_in_seconds").and_then(Value::as_f64)).unwrap_or(0.0)
}

pub fn format_reset_label(cap: &Value, now: i64) -> String {
    if cap.get("reset_unknown") == Some(&Value::Bool(true)) {
        return "unknown".into();
    }
    format_duration(Some(reset_seconds(cap, now)))
}

pub fn iso(ms: i64) -> String {
    Timestamp::from_millisecond(ms).map(|t| t.strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()).unwrap_or_default()
}

fn local_tz() -> TimeZone {
    TimeZone::system()
}

/// Local calendar date of an instant (`formatLocalDate`).
fn format_local_date(at: &str) -> String {
    match parse_ms(at).and_then(|ms| Timestamp::from_millisecond(ms).ok()) {
        Some(t) => t.to_zoned(local_tz()).date().strftime("%Y-%m-%d").to_string(),
        None => at.to_string(),
    }
}

fn format_date(at: Option<&str>) -> String {
    match at {
        None => "—".into(),
        Some(s) => match parse_ms(s) {
            Some(ms) => iso(ms)[..10].to_string(),
            None => s.to_string(),
        },
    }
}

fn format_until(at: Option<&str>, now: i64) -> String {
    let Some(s) = at else { return "no expiry".into() };
    match parse_ms(s) {
        Some(ts) => {
            let secs = js_round((ts - now) as f64 / 1000.0);
            if secs > 0.0 { format!("in {}", format_duration(Some(secs))) } else { "expired".into() }
        }
        None => s.to_string(),
    }
}

fn format_age(at: &str, now: i64) -> String {
    match parse_ms(at) {
        Some(ts) => format!("{} ago", format_duration(Some(js_round((now - ts) as f64 / 1000.0).max(0.0)))),
        None => "unknown".into(),
    }
}

/// `nextRenewal`: next local charge date on or after today, as an instant.
fn next_renewal(cycle: &str, date: &str, now: i64) -> Option<i64> {
    let parts: Vec<i32> = date.trim().split('-').filter_map(|p| p.parse().ok()).collect();
    let [year, month, day] = parts[..] else { return None };
    let anchor = Date::new(year as i16, month as i8, day as i8).ok()?;
    let tz = local_tz();
    let today = Timestamp::from_millisecond(now).ok()?.to_zoned(tz.clone()).date();
    let at = |d: Date| d.to_zoned(tz.clone()).ok().map(|z| z.timestamp().as_millisecond());
    if anchor >= today {
        return at(anchor);
    }
    if cycle == "weekly" {
        let days = (today - anchor).get_days() as f64;
        let weeks = (days / 7.0).ceil() as i64;
        return at(anchor.checked_add(jiff::Span::new().days(weeks * 7)).ok()?);
    }
    let step = if cycle == "annual" { 12 } else { 1 };
    let mut candidate = anchor;
    let mut k = 1;
    while candidate < today && k <= 1_200 {
        // addMonths clamps the day into the target month.
        let total = (anchor.month() as i64 - 1) + k * step;
        let (y, m) = (anchor.year() as i64 + total.div_euclid(12), total.rem_euclid(12) + 1);
        let first = Date::new(y as i16, m as i8, 1).ok()?;
        candidate = Date::new(y as i16, m as i8, (anchor.day()).min(first.days_in_month())).ok()?;
        k += 1;
    }
    if candidate >= today { at(candidate) } else { None }
}

/// `resolveRenewal`: (at, cycle, auto_renew).
pub fn resolve_renewal(rows: &[Value], billing: Option<&Value>, now: i64) -> Option<(String, Option<String>, Option<bool>)> {
    let reported: Vec<&Value> =
        rows.iter().filter_map(|b| b.get("renewal")).filter(|r| r.get("at").and_then(Value::as_str).and_then(parse_ms).is_some()).collect();
    let pick = |r: &Value| {
        (
            r["at"].as_str().unwrap().to_string(),
            r.get("cycle").and_then(Value::as_str).map(str::to_string),
            r.get("auto_renew").and_then(Value::as_bool),
        )
    };
    if let Some(exact) = reported.iter().find(|r| r.get("source").and_then(Value::as_str) == Some("provider_api")) {
        return Some(pick(exact));
    }
    if let Some(b) = billing {
        let cycle = b["cycle"].as_str().unwrap_or("monthly");
        if let Some(ms) = next_renewal(cycle, b["date"].as_str().unwrap_or(""), now) {
            return Some((iso(ms), Some(cycle.to_string()), None));
        }
    }
    reported.first().map(|r| pick(r))
}

/// `pad`: truncate with … (code points), pad to width.
fn pad(value: &str, width: usize, right: bool) -> String {
    let chars: Vec<char> = value.chars().collect();
    let s: String = if chars.len() > width { chars[..width - 1].iter().collect::<String>() + "…" } else { value.to_string() };
    let fill = " ".repeat(width.saturating_sub(s.encode_utf16().count()));
    if right { format!("{fill}{s}") } else { format!("{s}{fill}") }
}

fn status_color(status: &str) -> &'static str {
    match status {
        "unavailable" | "NONE" => "\x1b[1;90m",
        "cooldown" | "CRITICAL" => "\x1b[1;91m",
        "metered" | "LOW" => "\x1b[1;34m",
        "info" => "\x1b[36m",
        "HIGH" => "\x1b[1;33m",
        "MODERATE" => "\x1b[1;32m",
        _ => "",
    }
}

fn finite(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()),
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        _ => None,
    }
}

fn metered_value(b: &Value) -> String {
    let cap = &b["capacity"];
    let balance = finite(cap.get("balance_usd"));
    let credits = finite(cap.get("balance_credits"));
    let spend = finite(cap.get("spend_usd"));
    let period = cap.get("spend_period_label").and_then(Value::as_str);
    let limit = cap.get("limit_label").and_then(Value::as_str);
    let suffix = limit.filter(|l| !l.is_empty()).map(|l| format!(" · {l}")).unwrap_or_default();
    let period_s = period.filter(|p| !p.is_empty()).map(|p| format!(" ({p})")).unwrap_or_default();
    match (balance, spend) {
        (Some(bal), Some(sp)) => format!("{} available · {} spent{period_s}{suffix}", format_usd(bal), format_usd(sp)),
        (Some(bal), None) => format!("{} balance{suffix}", format_usd(bal)),
        _ => match (credits, spend) {
            (Some(c), _) => format!("{} credits{suffix}", format_credits(c)),
            (None, Some(sp)) => format!("{} spent{period_s}{suffix}", format_usd(sp)),
            _ => limit.unwrap_or("—").to_string(),
        },
    }
}

fn capacity_bar(used: f64) -> String {
    let clamped = used.clamp(0.0, 100.0);
    let filled = js_round(clamped / 100.0 * 10.0) as usize;
    format!("[{}{}]", "#".repeat(filled), "-".repeat(10 - filled))
}

fn row_for(b: &Value, reg: &Registry, is_next: bool, color: bool, now: i64) -> String {
    let wl = rules::window_label(spec_for(reg, provider(b)), b);
    let label = pad(if wl.is_empty() { b["model_id"].as_str().unwrap_or("") } else { &wl }, 16, false);
    let next = if is_next { "  <== NEXT" } else { "" };
    if b.get("unavailable") == Some(&Value::Bool(true)) {
        let reason = b.get("unavailable_reason").and_then(Value::as_str).or_else(|| b.get("notes").and_then(Value::as_str)).unwrap_or("unavailable");
        return format!("  {label}  {}  {reason}{next}", pad("UNAVAILABLE", 11, false));
    }
    let status = rules::bucket_status(b);
    let cell = pad(rules::status_label(status), 11, false);
    let painted = if color { format!("{}{cell}{ANSI_RESET}", status_color(status)) } else { cell };
    let cap = &b["capacity"];
    if b.get("info_only") == Some(&Value::Bool(true)) {
        let value = match cap.get("balance_count") {
            Some(n) => format!("{} {}", crate::json::stringify(n), cap.get("balance_unit_label").and_then(Value::as_str).unwrap_or("remaining")),
            None => b.get("notes").and_then(Value::as_str).or_else(|| cap.get("limit_label").and_then(Value::as_str)).unwrap_or("informational").to_string(),
        };
        return format!("  {label}  {painted}  {value}{next}");
    }
    if rules::is_metered(b) {
        return format!("  {label}  {painted}  {}{next}", metered_value(b));
    }
    let used_pct = cap["used_pct"].as_f64();
    let used = pad(&fmt_pct(used_pct), 7, true);
    let bar = capacity_bar(used_pct.unwrap_or(0.0));
    let reset = pad(&format_reset_label(cap, now), 9, true);
    let limit = cap.get("limit_label").and_then(Value::as_str).unwrap_or("");
    format!("  {label}  {painted}  {used} {bar} {reset}  {limit}{next}")
}

fn card_label(reg: &Registry, id: &str) -> String {
    reg.find(id).map(|c| c.label.clone()).unwrap_or_else(|| id.to_string())
}

fn provider_names(reg: &Registry, ids: &[String]) -> String {
    if ids.is_empty() { "—".into() } else { ids.iter().map(|p| card_label(reg, p)).collect::<Vec<_>>().join(", ") }
}

fn providers_of(group: &Value) -> Vec<String> {
    group["providers"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

fn model_key(m: &str) -> String {
    let lower = m.to_lowercase();
    lower.rsplit('/').next().unwrap_or(&lower).to_string()
}

fn usage_section(pm: &Value, reg: &Registry) -> Vec<String> {
    let mut out = vec![String::new()];
    let p = pm["provider"].as_str().unwrap_or("");
    let label = match pm.get("account").and_then(Value::as_str) {
        Some(a) if !a.is_empty() => format!("{} · {a}", card_label(reg, p)),
        _ => card_label(reg, p),
    };
    let catalog: Vec<&str> = pm["catalog"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let n = catalog.len();
    out.push(format!(
        "{}  ({n} model{} · {})",
        label.to_uppercase(),
        if n == 1 { "" } else { "s" },
        catalog_source_label(pm.get("catalog_source").and_then(Value::as_str))
    ));
    let usage = pm["usage"].as_array().cloned().unwrap_or_default();
    let note = pm.get("note").and_then(Value::as_str).filter(|s| !s.is_empty());
    if usage.is_empty() {
        let last = pm.get("last_activity").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|l| format!("logs last written {}", l.chars().take(10).collect::<String>()));
        let parts: Vec<String> = [Some("no usage in the last 24h".to_string()), last, note.map(str::to_string)].into_iter().flatten().collect();
        out.push(format!("  {}", parts.join(" · ")));
    } else {
        out.push(format!("  {} {} {} {}  reqs(24h)", pad("model", 26, false), pad("1h", 10, true), pad("5h", 10, true), pad("24h", 11, true)));
        for u in &usage {
            let w = &u["windows"];
            let t = |k: &str| fmt_tokens(w[k]["total"].as_f64());
            out.push(format!(
                "  {} {} {} {}  {}",
                pad(u["model"].as_str().unwrap_or(""), 26, false),
                pad(&t("h1"), 10, true),
                pad(&t("h5"), 10, true),
                pad(&t("h24"), 11, true),
                number(w["h24"]["requests"].as_f64().unwrap_or(f64::NAN))
            ));
        }
        let used: Vec<String> = usage.iter().map(|u| model_key(u["model"].as_str().unwrap_or(""))).collect();
        let unused: Vec<&str> = catalog.iter().copied().filter(|c| !used.contains(&model_key(c))).collect();
        if !unused.is_empty() {
            out.push(format!(
                "  (+{} catalog model{} with no traffic: {}{})",
                unused.len(),
                if unused.len() == 1 { "" } else { "s" },
                unused.iter().take(4).copied().collect::<Vec<_>>().join(", "),
                if unused.len() > 4 { ", …" } else { "" }
            ));
        }
    }
    if let Some(m) = pm.get("monthly").filter(|m| m.is_object()) {
        let models: Vec<String> = m["models"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                let id = x["model"].as_str().unwrap_or("");
                format!("{} {}", id.rsplit('/').next().unwrap_or(id), fmt_tokens(x["tokens"].as_f64()))
            })
            .take(4)
            .collect();
        out.push(format!("  monthly ({}): {} tokens · {}", m["period"].as_str().unwrap_or(""), fmt_tokens(m["total_tokens"].as_f64()), models.join(", ")));
    }
    if !usage.is_empty() {
        if let Some(nt) = note {
            out.push(format!("  note: {nt}"));
        }
    }
    out
}

/// `renderQuotaText(state, { color })`.
pub fn render(state: &Value, reg: &Registry, color: bool, now: i64) -> String {
    let s = rules::summarize(state, reg);
    let buckets = &s.counted;
    let top = s.top.as_ref();
    let rule = "=".repeat(WIDTH);
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("{}  ·  Multi-LLM Fleet  ·  v{APP_VERSION}", APP_NAME.to_uppercase()));
    lines.push(rule.clone());
    let generated = state["generated_at"].as_str().unwrap_or("");
    lines.push(format!(
        "source: {}    generated: {generated} ({})    providers: {}    windows: {}",
        state["source"].as_str().unwrap_or(""),
        format_age(generated, now),
        s.providers.len(),
        buckets.len()
    ));
    lines.push(String::new());
    lines.push(format!("PROVIDERS    {}", provider_names(reg, &s.providers)));
    lines.push(format!("CRITICAL     {}", provider_names(reg, &providers_of(&s.critical))));
    lines.push(format!("HIGH         {}", provider_names(reg, &providers_of(&s.high))));
    lines.push(format!("COOLDOWN     {}", provider_names(reg, &providers_of(&s.exhausted))));
    lines.push(format!("PAID BACKUP  {}", provider_names(reg, &providers_of(&s.backup))));
    lines.push(format!("METERED      {}", provider_names(reg, &providers_of(&s.metered))));
    lines.push(format!("UNAVAILABLE  {}", provider_names(reg, &providers_of(&s.unavailable))));
    lines.push(String::new());
    lines.push(format!("-- quota windows {}", "-".repeat(WIDTH - 18)));
    for p in &s.providers {
        let prow: Vec<Value> = buckets.iter().filter(|b| provider(b) == p).cloned().collect();
        if prow.is_empty() {
            continue;
        }
        let mut accounts: Vec<String> = Vec::new();
        for b in &prow {
            let a = b.get("account").and_then(Value::as_str).unwrap_or("").to_string();
            if !accounts.contains(&a) {
                accounts.push(a);
            }
        }
        let spec = spec_for(reg, p);
        for account in accounts {
            let own: Vec<Value> = prow.iter().filter(|b| b.get("account").and_then(Value::as_str).unwrap_or("") == account).cloned().collect();
            let rows = rules::order_buckets(spec, &own);
            let any_next = rows.iter().any(|r| rules::is_next_pick(r, top));
            let tag = if account.is_empty() { String::new() } else { format!(" · {account}") };
            lines.push(String::new());
            lines.push(format!(
                "{}{tag}  ({p}){}",
                provider_names(reg, std::slice::from_ref(p)).to_uppercase(),
                if any_next { "   * has next pick" } else { "" }
            ));
            if let Some(url) = spec.and_then(|c| c.get("url")).and_then(Value::as_str) {
                lines.push(format!("  {url}"));
            }
            match resolve_renewal(&rows, spec.and_then(|c| c.get("billing")), now) {
                Some((at, cycle, auto_renew)) => {
                    let when = if parse_ms(&at).is_some_and(|t| t > now) { format_until(Some(&at), now) } else { "past due".into() };
                    lines.push(format!(
                        "  {} {} ({when}){}",
                        if auto_renew == Some(false) { "ends" } else { "renews" },
                        format_local_date(&at),
                        cycle.filter(|c| !c.is_empty()).map(|c| format!(" · {c}")).unwrap_or_default()
                    ));
                }
                None if rows.iter().any(rules::is_plan_row) => lines.push("  renewal date not set".into()),
                None => {}
            }
            for b in &rows {
                lines.push(row_for(b, reg, rules::is_next_pick(b, top), color, now));
            }
            // resetCreditsOf: dedupe by id (last wins, first position), soonest expiry first.
            let mut credits: Vec<Value> = Vec::new();
            for b in &rows {
                for c in b.get("reset_credits").and_then(Value::as_array).into_iter().flatten() {
                    match credits.iter_mut().find(|x| x["id"] == c["id"]) {
                        Some(slot) => *slot = c.clone(),
                        None => credits.push(c.clone()),
                    }
                }
            }
            let exp = |c: &Value| c.get("expires_at").and_then(Value::as_str).and_then(parse_ms).map(|t| t as f64).unwrap_or(f64::INFINITY);
            credits.sort_by(|a, b| exp(a).partial_cmp(&exp(b)).unwrap_or(std::cmp::Ordering::Equal));
            if !credits.is_empty() {
                lines.push(format!("  usage-limit resets: {} available", credits.len()));
                for c in &credits {
                    let e = c.get("expires_at").and_then(Value::as_str);
                    lines.push(format!(
                        "    {} expires {} ({})",
                        pad(c.get("title").and_then(Value::as_str).unwrap_or("Rate-limit reset"), 30, false),
                        format_date(e),
                        format_until(e, now)
                    ));
                }
            }
        }
    }
    lines.push(String::new());
    lines.push(format!("-- token usage per model (rolling 1h / 5h / 24h) {}", "-".repeat(WIDTH - 48)));
    for pm in state["provider_models"].as_array().into_iter().flatten() {
        if s.hidden.iter().any(|h| Some(h.as_str()) == pm["provider"].as_str()) {
            continue;
        }
        lines.extend(usage_section(pm, reg));
    }
    lines.push(String::new());
    lines.push(rule);
    let count = |g: &Value| g["count"].as_u64().unwrap_or(0);
    lines.push(format!(
        "summary: {} windows · {} critical · {} high · {} cooldown · {} unavailable · {} metered",
        buckets.len(),
        count(&s.critical),
        count(&s.high),
        count(&s.exhausted),
        buckets.iter().filter(|b| b.get("unavailable") == Some(&Value::Bool(true))).count(),
        count(&s.metered)
    ));
    match top {
        Some(t) => {
            let detail = if rules::is_metered(t) {
                metered_value(t)
            } else {
                let used = t["capacity"]["used_pct"].as_f64().unwrap_or(0.0);
                format!("{} free, resets in {}", fmt_pct(Some(100.0 - used)), format_reset_label(&t["capacity"], now))
            };
            let name = t.get("display_name").and_then(Value::as_str).or_else(|| t["model_id"].as_str()).unwrap_or("");
            lines.push(format!("next   : -> {name} ({}) — {}, {detail}", provider(t), rules::status_label(rules::bucket_status(t))));
        }
        None => lines.push("next   : no routable window — everything is exhausted or unavailable".into()),
    }
    lines.push(String::new());
    lines.push("(JSON: /api/quota-state   ·   text: /api/quota-state?format=text or /api/summary   ·   color: add &color=1)".into());
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_fixed_matches_js() {
        assert_eq!(to_fixed(0.125, 2), "0.13");
        assert_eq!(to_fixed(1.005, 2), "1.00");
        assert_eq!(to_fixed(7.0, 1), "7.0");
        assert_eq!(to_fixed(99.95, 1), "100.0");
        assert_eq!(to_fixed(-0.04, 1), "-0.0");
        assert_eq!(to_fixed(12.5, 0), "13");
    }

    #[test]
    fn grouping() {
        assert_eq!(format_credits(1234567.0), "1,234,567");
        assert_eq!(format_credits(250.0), "250");
    }
}
