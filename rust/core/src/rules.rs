//! Routing and status rules over buckets (as JSON values, so output keeps the
//! snapshot's exact shape). Ports of src/lib/{windows,status,availability,
//! recommend,summary,alerts}.ts and src/server/summary.ts.

use crate::cards::{locale_compare, Registry};
use crate::json;
use serde_json::{json, Map, Value};

pub const PRIORITY_EXHAUSTED: f64 = 999.0;
pub const MIN_FREE_PCT: f64 = 10.0;
const WINDOW_KINDS: &[&str] = crate::cards::WINDOW_KINDS;

fn s<'a>(b: &'a Value, k: &str) -> Option<&'a str> {
    b.get(k).and_then(Value::as_str)
}
fn flag(b: &Value, k: &str) -> bool {
    b.get(k).and_then(Value::as_bool).unwrap_or(false)
}
fn cap_f(b: &Value, k: &str) -> Option<f64> {
    b.get("capacity").and_then(|c| c.get(k)).and_then(Value::as_f64)
}
fn used(b: &Value) -> f64 {
    cap_f(b, "used_pct").unwrap_or(0.0)
}
pub fn provider(b: &Value) -> &str {
    s(b, "provider").unwrap_or("")
}
fn account(b: &Value) -> &str {
    s(b, "account").unwrap_or("")
}

// ---------------------------------------------------------------- windows.ts

pub fn is_metered(b: &Value) -> bool {
    s(b, "tier_type") == Some("metered")
}

pub fn is_plan_row(b: &Value) -> bool {
    !flag(b, "info_only") && !is_metered(b)
}

pub fn window_for<'a>(spec: Option<&'a Value>, b: &Value) -> Option<&'a Value> {
    let id = s(b, "model_id")?;
    spec?.get("windows")?.as_array()?.iter().find(|w| s(w, "id") == Some(id))
}

pub fn window_label(spec: Option<&Value>, b: &Value) -> String {
    window_for(spec, b)
        .and_then(|w| s(w, "label"))
        .or_else(|| s(b, "window_label"))
        .or_else(|| s(b, "display_name"))
        .or_else(|| s(b, "model_id"))
        .unwrap_or("")
        .to_string()
}

pub fn window_hours(spec: Option<&Value>, b: &Value) -> Option<f64> {
    window_for(spec, b).and_then(|w| w.get("hours")).and_then(Value::as_f64).or_else(|| cap_f(b, "limit_window_hours"))
}

/// `/(^|\D)<digit>\s*-?\s*<unit>/` on a lowercased label.
fn digit_unit(label: &str, digit: char, unit: char) -> bool {
    let c: Vec<char> = label.chars().collect();
    (0..c.len()).any(|i| {
        if c[i] != digit || (i > 0 && c[i - 1].is_ascii_digit()) {
            return false;
        }
        let mut j = i + 1;
        while j < c.len() && c[j].is_whitespace() {
            j += 1;
        }
        if j < c.len() && c[j] == '-' {
            j += 1;
        }
        while j < c.len() && c[j].is_whitespace() {
            j += 1;
        }
        j < c.len() && c[j] == unit
    })
}

pub fn classify_window(spec: Option<&Value>, b: &Value) -> &'static str {
    if let Some(k) = window_for(spec, b).and_then(|w| s(w, "kind")) {
        if let Some(known) = WINDOW_KINDS.iter().find(|x| **x == k) {
            return known;
        }
    }
    let label = format!("{} {}", s(b, "window_label").unwrap_or(""), s(b, "display_name").unwrap_or("")).to_lowercase();
    let hours = cap_f(b, "limit_window_hours");
    let id = s(b, "model_id").unwrap_or("");
    if hours == Some(5.0) || digit_unit(&label, '5', 'h') || id.ends_with("-5h") {
        return "five_hour";
    }
    if hours == Some(168.0) || label.contains("weekly") || digit_unit(&label, '7', 'd') {
        return "weekly";
    }
    if is_metered(b) {
        return "metered";
    }
    "other"
}

pub fn is_suppressed_window(spec: Option<&Value>, b: &Value, rows: &[Value]) -> bool {
    if flag(b, "unavailable") || classify_window(spec, b) != "five_hour" || used(b) > 0.0 {
        return false;
    }
    rows.iter().any(|o| {
        provider(o) == provider(b) && account(o) == account(b) && classify_window(spec, o) == "weekly" && used(o) >= 100.0
    })
}

pub fn visible_rows(rows: &[Value], reg: &Registry, context: &[Value]) -> Vec<Value> {
    rows.iter().filter(|b| !is_suppressed_window(spec_for(reg, provider(b)), b, context)).cloned().collect()
}

pub fn spec_for<'a>(reg: &'a Registry, p: &str) -> Option<&'a Value> {
    reg.find(p).map(|c| &c.value)
}

fn order_index(spec: Option<&Value>, b: &Value) -> usize {
    let windows = spec.and_then(|sp| sp.get("windows")).and_then(Value::as_array);
    match windows {
        Some(w) => w.iter().position(|x| s(x, "id") == s(b, "model_id")).unwrap_or(w.len()),
        None => 0,
    }
}

fn pool_order_rank(b: &Value) -> i32 {
    if provider(b) != "gemini" {
        return 0;
    }
    let label = format!("{} {}", s(b, "window_label").unwrap_or(""), s(b, "display_name").unwrap_or("")).to_lowercase();
    i32::from(label.contains("claude") || label.contains("gpt"))
}

/// `orderBuckets` (a stable sort, like V8's TimSort).
pub fn order_buckets(spec: Option<&Value>, rows: &[Value]) -> Vec<Value> {
    let mut out = rows.to_vec();
    out.sort_by(|a, b| {
        order_index(spec, a)
            .cmp(&order_index(spec, b))
            .then((is_metered(a) as i32).cmp(&(is_metered(b) as i32)))
            .then(pool_order_rank(a).cmp(&pool_order_rank(b)))
            .then_with(|| {
                let (ah, bh) = (window_hours(spec, a).unwrap_or(999.0), window_hours(spec, b).unwrap_or(999.0));
                ah.partial_cmp(&bh).unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| used(b).partial_cmp(&used(a)).unwrap_or(std::cmp::Ordering::Equal))
    });
    out
}

// ----------------------------------------------------------------- status.ts

pub fn routing_priority(b: &Value) -> f64 {
    b.get("routing_priority").and_then(Value::as_f64).unwrap_or(0.0)
}

pub fn is_cooldown(b: &Value) -> bool {
    !flag(b, "unavailable") && routing_priority(b) == PRIORITY_EXHAUSTED
}

/// `bucketStatus`.
pub fn bucket_status(b: &Value) -> &str {
    if flag(b, "unavailable") {
        "unavailable"
    } else if flag(b, "info_only") {
        "info"
    } else if is_cooldown(b) {
        "cooldown"
    } else if is_metered(b) {
        "metered"
    } else {
        s(b, "waste_risk").unwrap_or("NONE")
    }
}

pub fn status_label(status: &str) -> &'static str {
    match status {
        "unavailable" => "UNAVAILABLE",
        "cooldown" => "COOLDOWN",
        "metered" => "METERED",
        "info" => "INFO",
        "CRITICAL" => "CRITICAL",
        "HIGH" => "HIGH",
        "MODERATE" => "MODERATE",
        "LOW" => "LOW",
        _ => "NONE",
    }
}

pub fn sort_by_routing_priority(rows: &[Value]) -> Vec<Value> {
    let mut out = rows.to_vec();
    let score = |b: &Value| b.get("waste_score").and_then(Value::as_f64).unwrap_or(f64::NAN);
    out.sort_by(|a, b| {
        routing_priority(a)
            .partial_cmp(&routing_priority(b))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| score(b).partial_cmp(&score(a)).unwrap_or(std::cmp::Ordering::Equal))
    });
    out
}

// ----------------------------------------------------------- availability.ts

pub fn usable_backup(b: &Value) -> bool {
    if flag(b, "info_only") || flag(b, "unavailable") || is_plan_row(b) {
        return false;
    }
    if b.get("capacity").and_then(|c| c.get("backup_enabled")) != Some(&Value::Bool(true)) {
        return false;
    }
    if cap_f(b, "balance_usd").unwrap_or(0.0) > 0.0 || cap_f(b, "balance_credits").unwrap_or(0.0) > 0.0 {
        return true;
    }
    b.get("capacity").and_then(|c| s(c, "limit_label")).unwrap_or("").to_lowercase().contains("unlimited")
}

pub fn has_routing_headroom(b: &Value) -> bool {
    if flag(b, "unavailable") || is_metered(b) || routing_priority(b) == PRIORITY_EXHAUSTED {
        return false;
    }
    100.0 - used(b) >= MIN_FREE_PCT
}

pub fn account_has_headroom(spec: Option<&Value>, rows: &[&Value]) -> bool {
    let plan: Vec<&&Value> = rows.iter().filter(|b| !flag(b, "unavailable") && is_plan_row(b)).collect();
    if plan.is_empty() {
        return false;
    }
    let mut kinds: Vec<(&str, Vec<&Value>)> = Vec::new();
    for b in plan {
        let k = classify_window(spec, b);
        match kinds.iter_mut().find(|(kk, _)| *kk == k) {
            Some((_, list)) => list.push(b),
            None => kinds.push((k, vec![b])),
        }
    }
    kinds.iter().all(|(_, g)| g.iter().any(|b| has_routing_headroom(b)))
}

fn account_key(b: &Value) -> String {
    format!("{}\u{0}{}", provider(b), account(b))
}

fn group_by_account(rows: &[Value]) -> Vec<(String, Vec<&Value>)> {
    let mut out: Vec<(String, Vec<&Value>)> = Vec::new();
    for b in rows {
        let k = account_key(b);
        match out.iter_mut().find(|(kk, _)| *kk == k) {
            Some((_, l)) => l.push(b),
            None => out.push((k, vec![b])),
        }
    }
    out
}

/// `nextPickEligible`.
fn next_pick_eligible<'a>(reg: &'a Registry, rows: &'a [Value]) -> impl Fn(&Value) -> bool + 'a {
    let headroom: Vec<(String, bool)> =
        group_by_account(rows).into_iter().map(|(k, l)| (k, account_has_headroom(spec_for(reg, provider(l[0])), &l))).collect();
    let plan_keys: Vec<String> = rows.iter().filter(|b| is_plan_row(b)).map(account_key).collect();
    move |b: &Value| {
        if flag(b, "info_only") {
            return false;
        }
        if is_metered(b) {
            return if plan_keys.contains(&account_key(b)) { usable_backup(b) } else { !flag(b, "unavailable") };
        }
        has_routing_headroom(b) && headroom.iter().any(|(k, h)| *k == account_key(b) && *h)
    }
}

/// `providerAvailability`.
pub fn provider_availability(spec: Option<&Value>, rows: &[&Value]) -> &'static str {
    if rows.is_empty() {
        return "unavailable";
    }
    let non_info: Vec<&Value> = rows.iter().copied().filter(|b| !flag(b, "info_only")).collect();
    if non_info.is_empty() {
        return if rows.iter().any(|b| !flag(b, "unavailable")) { "info" } else { "unavailable" };
    }
    let plan: Vec<&Value> = non_info.iter().copied().filter(|b| is_plan_row(b)).collect();
    if plan.is_empty() {
        return if non_info.iter().any(|b| !flag(b, "unavailable")) { "available" } else { "unavailable" };
    }
    let mut by_account: Vec<(&str, Vec<&Value>)> = Vec::new();
    for b in plan.iter().copied().filter(|b| !flag(b, "unavailable")) {
        match by_account.iter_mut().find(|(k, _)| *k == account(b)) {
            Some((_, l)) => l.push(b),
            None => by_account.push((account(b), vec![b])),
        }
    }
    if by_account.iter().any(|(_, own)| account_has_headroom(spec, own)) {
        return "available";
    }
    if rows.iter().any(|b| usable_backup(b)) {
        return "backup";
    }
    if non_info.iter().any(|b| !flag(b, "unavailable")) { "cooldown" } else { "unavailable" }
}

/// `recommendedNext`.
pub fn recommended_next(rows: &[Value], reg: &Registry) -> Option<Value> {
    let eligible = next_pick_eligible(reg, rows);
    sort_by_routing_priority(rows).into_iter().find(|b| routing_priority(b) < PRIORITY_EXHAUSTED && eligible(b))
}

pub fn is_next_pick(b: &Value, top: Option<&Value>) -> bool {
    top.is_some_and(|t| provider(b) == provider(t) && account(b) == account(t) && s(b, "model_id") == s(t, "model_id"))
}

// ------------------------------------------------------------ server/summary

/// `sortProviders`: deduplicated, card display order, unknown ids last.
pub fn sort_providers(reg: &Registry, ids: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut uniq: Vec<String> = Vec::new();
    for id in ids {
        if !uniq.contains(&id) {
            uniq.push(id);
        }
    }
    let rank = |id: &str| reg.cards.iter().position(|c| c.id == id).unwrap_or(reg.cards.len());
    uniq.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| locale_compare(a, b)));
    uniq
}

pub struct Summary {
    pub hidden: Vec<String>,
    pub visible: Vec<Value>,
    pub counted: Vec<Value>,
    pub providers: Vec<String>,
    pub available: Value,
    pub backup: Value,
    pub critical: Value,
    pub high: Value,
    pub exhausted: Value,
    pub unavailable: Value,
    pub unavailable_providers: Vec<String>,
    pub metered: Value,
    pub metered_fallback: bool,
    pub top: Option<Value>,
}

fn group(reg: &Registry, rows: &[Value], pred: impl Fn(&Value) -> bool) -> Value {
    let hits: Vec<&Value> = rows.iter().filter(|b| pred(b)).collect();
    json!({ "count": hits.len(), "providers": sort_providers(reg, hits.iter().map(|b| provider(b).to_string())) })
}

fn ok_row(b: &Value) -> bool {
    !flag(b, "unavailable") && !flag(b, "info_only")
}

/// `summarizeState`.
pub fn summarize(state: &Value, reg: &Registry) -> Summary {
    let hidden: Vec<String> = reg.cards.iter().filter(|c| !c.shown).map(|c| c.id.clone()).collect();
    let all: Vec<Value> = state["buckets"].as_array().cloned().unwrap_or_default();
    let visible: Vec<Value> = all.iter().filter(|b| !hidden.iter().any(|h| h == provider(b))).cloned().collect();
    let counted = visible_rows(&visible, reg, &all);
    let models: Vec<String> = state["provider_models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| s(m, "provider").unwrap_or("").to_string())
        .filter(|p| !hidden.contains(p))
        .collect();
    let providers = sort_providers(
        reg,
        reg.cards
            .iter()
            .filter(|c| c.shown)
            .map(|c| c.id.clone())
            .chain(visible.iter().map(|b| provider(b).to_string()))
            .chain(models),
    );
    let rows_of = |p: &str| -> Vec<&Value> { visible.iter().filter(|b| provider(b) == p).collect() };
    let fully_unavailable: Vec<String> = providers
        .iter()
        .filter(|p| {
            let r = rows_of(p);
            !r.is_empty() && r.iter().all(|b| flag(b, "unavailable"))
        })
        .cloned()
        .collect();
    let mut available = Vec::new();
    let mut backup = Vec::new();
    for p in &providers {
        let st = provider_availability(spec_for(reg, p), &rows_of(p));
        if st == "available" || st == "backup" {
            available.push(p.clone());
        }
        if st == "backup" {
            backup.push(p.clone());
        }
    }
    let unavailable_count =
        counted.iter().filter(|b| flag(b, "unavailable") && fully_unavailable.iter().any(|p| p == provider(b))).count();
    Summary {
        available: json!({ "count": available.len(), "providers": available }),
        backup: json!({ "count": backup.len(), "providers": backup }),
        critical: group(reg, &counted, |b| ok_row(b) && s(b, "waste_risk") == Some("CRITICAL")),
        high: group(reg, &counted, |b| ok_row(b) && s(b, "waste_risk") == Some("HIGH")),
        exhausted: group(reg, &counted, is_cooldown),
        unavailable: json!({ "count": unavailable_count, "providers": fully_unavailable }),
        unavailable_providers: fully_unavailable,
        metered: group(reg, &counted, |b| ok_row(b) && is_metered(b)),
        metered_fallback: counted.iter().any(|b| ok_row(b) && is_metered(b)),
        top: recommended_next(&counted, reg),
        hidden,
        visible,
        counted,
        providers,
    }
}

// ---------------------------------------------------------------- alerts.ts

/// `computeActiveAlerts`.
pub fn active_alerts(buckets: &[Value], alert_settings: &Value, unavailable: &[String], reg: &Registry) -> Vec<Value> {
    if alert_settings["enabled"] != Value::Bool(true) {
        return vec![];
    }
    let shown = |p: &str| reg.find(p).is_some_and(|c| c.shown);
    let mut alerts = Vec::new();
    for b in buckets {
        if flag(b, "unavailable") || flag(b, "info_only") || is_metered(b) || !shown(provider(b)) {
            continue;
        }
        if is_suppressed_window(spec_for(reg, provider(b)), b, buckets) {
            continue;
        }
        let threshold = match alert_settings["cards"].get(provider(b)) {
            Some(v) if v.is_number() => v.as_f64().unwrap(),
            _ => alert_settings["used_pct_threshold"].as_f64().unwrap_or(90.0),
        };
        let u = used(b);
        if u < threshold {
            continue;
        }
        let mut a = Map::new();
        a.insert("id".into(), json!(format!("threshold:{}", s(b, "model_id").unwrap_or("undefined"))));
        a.insert("kind".into(), json!("threshold"));
        a.insert("provider".into(), json!(provider(b)));
        if let Some(acc) = b.get("account") {
            a.insert("account".into(), acc.clone());
        }
        a.insert("model_id".into(), b["model_id"].clone());
        if let Some(wl) = b.get("window_label") {
            a.insert("window_label".into(), wl.clone());
        }
        a.insert("used_pct".into(), b["capacity"]["used_pct"].clone());
        a.insert("threshold".into(), json_num(threshold));
        let mut msg = format!("{} at {}%", s(b, "display_name").unwrap_or("undefined"), json::number(u));
        if let Some(wl) = s(b, "window_label").filter(|w| !w.is_empty()) {
            msg.push_str(&format!(" ({wl})"));
        }
        msg.push_str(&format!(" — threshold {}%", json::number(threshold)));
        if let Some(acc) = s(b, "account").filter(|w| !w.is_empty()) {
            msg.push_str(&format!(" [{acc}]"));
        }
        a.insert("message".into(), json!(msg));
        alerts.push(Value::Object(a));
    }
    if alert_settings["notify_unavailable"] == Value::Bool(true) {
        for p in unavailable {
            if shown(p) {
                alerts.push(json!({ "id": format!("unavailable:{p}"), "kind": "unavailable", "provider": p, "message": format!("{p} is unavailable — no usable window") }));
            }
        }
    }
    alerts
}

fn json_num(f: f64) -> Value {
    if f.fract() == 0.0 { json!(f as i64) } else { json!(f) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_by_label_and_id() {
        assert_eq!(classify_window(None, &json!({"window_label": "5h session"})), "five_hour");
        assert_eq!(classify_window(None, &json!({"window_label": "15h"})), "other");
        assert_eq!(classify_window(None, &json!({"model_id": "x-5h"})), "five_hour");
        assert_eq!(classify_window(None, &json!({"display_name": "7 - day cap"})), "weekly");
        assert_eq!(classify_window(None, &json!({"tier_type": "metered"})), "metered");
    }
}
