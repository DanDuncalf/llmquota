//! The agent query payloads and text output. Port of src/agent/normalize.ts,
//! src/agent/providers.ts, the payload half of src/agent/source.ts and the
//! renderer in src/agent/cli.ts.

use crate::cards::{locale_compare, Registry};
use crate::json::number;
use crate::rules::{self, PRIORITY_EXHAUSTED};
use crate::text::{format_credits, format_duration, format_reset_label, format_usd, parse_ms, reset_seconds, resolve_renewal};
use serde_json::{json, Map, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Default,
    Available,
    Underutilized,
    Expiring,
}

impl Sort {
    pub fn parse(s: &str) -> Option<Sort> {
        Some(match s {
            "default" => Sort::Default,
            "available" => Sort::Available,
            "underutilized" => Sort::Underutilized,
            "expiring" => Sort::Expiring,
            _ => return None,
        })
    }
}

/// `ProviderMeta`.
pub struct Meta {
    pub id: String,
    pub label: String,
    pub company: String,
    pub harness: Option<String>,
    pub catalog: Option<Vec<Value>>,
    pub billing: Option<Value>,
    pub aliases: Vec<String>,
}

/// `providers()`: every card, hidden ones included, in registry order.
pub fn providers(reg: &Registry) -> Vec<Meta> {
    reg.cards
        .iter()
        .map(|c| {
            let v = &c.value;
            let aliases: Vec<String> = v.get("aliases").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
            Meta {
                id: c.id.clone(),
                label: c.label.clone(),
                company: v.get("company").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| c.label.clone()),
                aliases: if aliases.is_empty() { vec![c.id.clone(), c.label.to_lowercase()] } else { aliases },
                harness: v.pointer("/agent/harness").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
                catalog: v.pointer("/agent/serves").and_then(Value::as_array).cloned(),
                billing: v.get("billing").filter(|b| !b.is_null()).cloned(),
            }
        })
        .collect()
}

fn provider_meta(reg: &Registry, id: &str) -> Meta {
    providers(reg).into_iter().find(|p| p.id == id).unwrap_or(Meta {
        id: id.into(),
        label: id.into(),
        company: id.into(),
        harness: None,
        catalog: None,
        billing: None,
        aliases: vec![id.into()],
    })
}

/// `aliasMatches`.
pub fn alias_matches(query: &str, alias: &str) -> bool {
    let q = query.to_lowercase();
    let q = q.trim();
    let a = alias.to_lowercase();
    if q.is_empty() {
        return false;
    }
    if q == a {
        return true;
    }
    if a.chars().count() <= 3 || q.chars().count() <= 3 {
        return false;
    }
    q.contains(&a) || a.contains(q)
}

fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `round(n, digits)`.
fn round(n: Option<f64>, digits: i32) -> Value {
    match n.filter(|n| n.is_finite()) {
        Some(n) => {
            let f = 10f64.powi(digits);
            json!(js_round(n * f) / f)
        }
        None => Value::Null,
    }
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}
fn st<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}
fn flag(v: &Value, k: &str) -> bool {
    v.get(k) == Some(&Value::Bool(true))
}
fn or_null(v: Option<&Value>) -> Value {
    v.filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null)
}

fn spec<'a>(reg: &'a Registry, p: &str) -> Option<&'a Value> {
    rules::spec_for(reg, p)
}

/// `normalizeWindow`.
fn normalize_window(reg: &Registry, b: &Value, now: i64) -> Value {
    let empty = json!({});
    let cap = b.get("capacity").filter(|c| c.is_object()).unwrap_or(&empty);
    let unavailable = flag(b, "unavailable");
    let info = flag(b, "info_only");
    let used = if unavailable || info { Value::Null } else { round(f(cap, "used_pct"), 1) };
    let reset_in = if flag(cap, "reset_unknown") || info { Value::Null } else { json!(reset_seconds(cap, now)) };
    let sp = spec(reg, rules::provider(b));
    let label = rules::window_label(sp, b);
    let mut m = Map::new();
    m.insert("id".into(), json!(st(b, "model_id").unwrap_or("")));
    m.insert("label".into(), json!(if label.is_empty() { st(b, "model_id").unwrap_or("").to_string() } else { label }));
    m.insert("kind".into(), json!(rules::classify_window(sp, b)));
    if let Some(t) = b.get("tier_type").filter(|t| !t.is_null()) {
        m.insert("tier_type".into(), t.clone());
    }
    let remaining = match used.as_f64() {
        Some(u) => round(Some(100.0 - u), 1),
        None => Value::Null,
    };
    m.insert("used_pct".into(), used);
    m.insert("remaining_pct".into(), remaining);
    m.insert("limit_window_hours".into(), or_null(cap.get("limit_window_hours")));
    m.insert("limit_label".into(), or_null(cap.get("limit_label")));
    m.insert("resets_at".into(), or_null(cap.get("resets_at")));
    m.insert("reset_in_seconds".into(), reset_in);
    m.insert("reset_in".into(), json!(if info { String::new() } else { format_reset_label(cap, now) }));
    let money = |k: &str| match cap.get(k).filter(|v| !v.is_null()) {
        Some(v) => round(v.as_f64(), 2),
        None => Value::Null,
    };
    m.insert("dollars_left".into(), money("balance_usd"));
    m.insert("credits_left".into(), money("balance_credits"));
    m.insert("dollars_spent".into(), money("spend_usd"));
    m.insert("spend_period".into(), or_null(cap.get("spend_period_label")));
    m.insert("risk".into(), json!(st(b, "waste_risk").unwrap_or("NONE")));
    m.insert("routing_priority".into(), b.get("routing_priority").filter(|v| !v.is_null()).cloned().unwrap_or(json!(PRIORITY_EXHAUSTED)));
    m.insert("available".into(), json!(!unavailable));
    m.insert("unavailable_reason".into(), or_null(b.get("unavailable_reason")));
    m.insert("notes".into(), or_null(b.get("notes")));
    if info {
        m.insert("info_only".into(), json!(true));
        m.insert("remaining_count".into(), or_null(cap.get("balance_count")));
        m.insert("count_unit".into(), or_null(cap.get("balance_unit_label")));
    }
    m.insert("updated_at".into(), or_null(b.get("last_updated")));
    Value::Object(m)
}

fn compact_tally(t: Option<&Value>) -> Value {
    match t.filter(|t| !t.is_null()) {
        Some(t) => json!({ "total": t.get("total").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)), "requests": t.get("requests").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)) }),
        None => Value::Null,
    }
}

fn normalize_models(pm: Option<&Value>) -> Vec<Value> {
    pm.and_then(|p| p.get("usage")).and_then(Value::as_array).into_iter().flatten().map(|m| {
        let w = m.get("windows");
        json!({
            "model": or_null(m.get("model")),
            "display_name": or_null(m.get("display_name")),
            "last_seen": or_null(m.get("last_seen")),
            "in_catalog": or_null(m.get("in_catalog")),
            "tokens": {
                "h1": compact_tally(w.and_then(|w| w.get("h1"))),
                "h5": compact_tally(w.and_then(|w| w.get("h5"))),
                "h24": compact_tally(w.and_then(|w| w.get("h24"))),
            },
        })
    }).collect()
}

fn acct(b: &Value) -> Option<&str> {
    b.get("account").and_then(Value::as_str)
}

/// `normalizeOne`.
fn normalize_one(reg: &Registry, meta: &Meta, own: &[Value], pm: Option<&Value>, account: Option<&str>, now: i64) -> Option<Value> {
    let card = reg.find(&meta.id);
    if card.is_some_and(|c| !c.shown) {
        return None;
    }
    let sp = card.map(|c| &c.value);
    let visible = rules::order_buckets(sp, &rules::visible_rows(own, reg, own));
    let windows: Vec<Value> = visible.iter().map(|b| normalize_window(reg, b, now)).collect();
    let five = windows.iter().position(|w| w["kind"] == "five_hour");
    let weekly = windows.iter().position(|w| w["kind"] == "weekly");
    let metered: Vec<&Value> = windows.iter().filter(|w| w["kind"] == "metered").collect();
    let first = |k: &str, truthy: bool| -> Value {
        metered.iter().map(|w| &w[k]).find(|v| if truthy { v.as_str().is_some_and(|s| !s.is_empty()) } else { !v.is_null() }).cloned().unwrap_or(Value::Null)
    };
    let renewal = resolve_renewal(own, meta.billing.as_ref(), now);
    let refs: Vec<&Value> = own.iter().collect();
    let availability = rules::provider_availability(sp, &refs);
    let has_plan = own.iter().any(rules::is_plan_row);
    let status = match availability {
        "unavailable" | "info" | "cooldown" | "backup" => availability,
        _ if has_plan => "available",
        _ => "metered",
    };
    let plan_windows: Vec<&Value> = windows.iter().filter(|w| rules::is_plan_row(w)).collect();
    let risk = plan_windows
        .iter()
        .copied()
        .reduce(|worst, w| if w["routing_priority"].as_f64().unwrap_or(0.0) < worst["routing_priority"].as_f64().unwrap_or(0.0) { w } else { worst })
        .map(|w| w["risk"].clone())
        .unwrap_or(json!("NONE"));
    let mut m = Map::new();
    m.insert("provider".into(), json!(meta.id));
    if let Some(h) = &meta.harness {
        m.insert("harness".into(), json!(h));
    }
    if let Some(a) = account {
        m.insert("account".into(), json!(a));
    }
    m.insert("company".into(), json!(meta.company));
    m.insert("display_name".into(), json!(match account {
        Some(a) => format!("{} — {a}", meta.label),
        None => meta.label.clone(),
    }));
    m.insert("status".into(), json!(status));
    m.insert("dollars_left".into(), first("dollars_left", false));
    m.insert("credits_left".into(), first("credits_left", false));
    m.insert("dollars_spent".into(), first("dollars_spent", false));
    m.insert("spend_period".into(), first("spend_period", true));
    let (at, cycle, auto) = match renewal {
        Some((a, c, r)) => (json!(a), c.map(Value::String).unwrap_or(Value::Null), r.map(Value::Bool).unwrap_or(Value::Null)),
        None => (Value::Null, Value::Null, Value::Null),
    };
    m.insert("renews_at".into(), at);
    m.insert("renewal_cycle".into(), cycle);
    m.insert("auto_renew".into(), auto);
    m.insert("five_hour".into(), five.map(|i| windows[i].clone()).unwrap_or(Value::Null));
    m.insert("weekly".into(), weekly.map(|i| windows[i].clone()).unwrap_or(Value::Null));
    m.insert("windows".into(), Value::Array(windows.iter().enumerate().filter(|(i, _)| Some(*i) != five && Some(*i) != weekly).map(|(_, w)| w.clone()).collect()));
    m.insert(
        "unavailable_reason".into(),
        if availability != "unavailable" { Value::Null } else { own.iter().find_map(|b| b.get("unavailable_reason").filter(|r| r.as_str().is_some_and(|s| !s.is_empty()))).cloned().unwrap_or(Value::Null) },
    );
    m.insert("risk".into(), risk);
    m.insert("models".into(), Value::Array(normalize_models(pm)));
    let pm_catalog = pm.and_then(|p| p.get("catalog")).and_then(Value::as_array).filter(|c| !c.is_empty()).cloned();
    let catalog = pm_catalog.or_else(|| if meta.harness.is_some() { meta.catalog.clone() } else { None });
    let size = catalog.as_ref().map(|c| c.len()).unwrap_or(0);
    if let Some(c) = catalog {
        m.insert("catalog".into(), Value::Array(c));
    }
    m.insert("catalog_size".into(), json!(size));
    Some(Value::Object(m))
}

// ------------------------------------------------------------ utilization.ts

struct UWin {
    hours: Option<f64>,
    metered: bool,
    unavailable: bool,
    used: Option<f64>,
    elapsed: Option<f64>,
    balance: Option<f64>,
    priority: f64,
    reset_in: Option<f64>,
    reset_unknown: bool,
    info: bool,
}

fn elapsed_pct(hours: Option<f64>, reset_in: f64) -> Option<f64> {
    let h = hours.filter(|h| *h > 0.0 && h.is_finite())?;
    Some(((1.0 - reset_in / (h * 3600.0)) * 100.0).clamp(0.0, 100.0))
}

fn uwins(reg: &Registry, provider: &str, own: &[Value], now: i64) -> Vec<UWin> {
    let sp = spec(reg, provider);
    let empty = json!({});
    own.iter()
        .map(|b| {
            let cap = b.get("capacity").filter(|c| c.is_object()).unwrap_or(&empty);
            let hours = rules::window_hours(sp, b);
            let unknown = flag(cap, "reset_unknown");
            UWin {
                hours,
                metered: rules::is_metered(b),
                unavailable: flag(b, "unavailable"),
                used: f(cap, "used_pct"),
                elapsed: if unknown { None } else { elapsed_pct(hours, reset_seconds(cap, now)) },
                balance: f(cap, "balance_usd"),
                priority: f(b, "routing_priority").unwrap_or(0.0),
                reset_in: if unknown { None } else { Some(reset_seconds(cap, now)) },
                reset_unknown: unknown,
                info: flag(b, "info_only"),
            }
        })
        .collect()
}

const EXHAUSTED_PCT: f64 = 99.0;

fn max(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::NEG_INFINITY, f64::max)
}

fn plan_windows(ws: &[UWin]) -> (Vec<&UWin>, Vec<&UWin>) {
    let plans: Vec<&UWin> = ws.iter().filter(|w| !w.metered && !w.unavailable && w.used.is_some_and(f64::is_finite)).collect();
    let hours: Vec<f64> = plans.iter().map(|w| w.hours.filter(|h| *h > 0.0).unwrap_or(0.0)).collect();
    let mh = max(hours.iter().copied());
    let top: Vec<&UWin> = if mh > 0.0 { plans.iter().zip(&hours).filter(|(_, h)| **h == mh).map(|(w, _)| *w).collect() } else { plans };
    let open = top.iter().copied().filter(|w| w.used.unwrap_or(0.0) < EXHAUSTED_PCT && w.priority < PRIORITY_EXHAUSTED).collect();
    (top, open)
}

fn metered_score<'a>(ws: impl Iterator<Item = &'a UWin>) -> Option<f64> {
    let b: Vec<f64> = ws.filter(|w| w.metered && !w.unavailable).map(|w| w.balance.filter(|b| b.is_finite()).unwrap_or(-1.0)).collect();
    if b.is_empty() { None } else { Some(max(b.into_iter())) }
}

fn score(w: &UWin) -> f64 {
    let used = w.used.unwrap_or(0.0);
    match w.elapsed.filter(|e| e.is_finite()) {
        Some(e) => e - used,
        None => 100.0 - used,
    }
}

/// (tier order, score, remaining) — lower tier first, then higher score.
type Rank = (u8, f64, f64);

fn rank(sort: Sort, ws: &[UWin]) -> Rank {
    match sort {
        Sort::Default => (0, 0.0, 0.0),
        Sort::Underutilized => {
            let (top, open) = plan_windows(ws);
            if !open.is_empty() {
                (0, max(open.iter().map(|w| score(w))), 0.0)
            } else if !top.is_empty() {
                (2, max(top.iter().map(|w| score(w))), 0.0)
            } else if let Some(b) = metered_score(ws.iter()) {
                (1, b, 0.0)
            } else {
                (3, 0.0, 0.0)
            }
        }
        Sort::Available => {
            let (_, open) = plan_windows(ws);
            if !open.is_empty() {
                (0, max(open.iter().map(|w| 100.0 - w.used.unwrap_or(0.0))), 0.0)
            } else if let Some(b) = metered_score(ws.iter()) {
                (1, b, 0.0)
            } else {
                (2, 0.0, 0.0)
            }
        }
        Sort::Expiring => {
            let plans: Vec<&UWin> = ws.iter().filter(|w| !w.metered && !w.info && !w.unavailable && w.used.is_some_and(f64::is_finite)).collect();
            let mut best: Option<(f64, f64, f64)> = None;
            for w in &plans {
                let used = w.used.unwrap();
                let Some(reset) = w.reset_in.filter(|r| r.is_finite() && *r >= 0.0) else { continue };
                if used >= EXHAUSTED_PCT || w.priority >= PRIORITY_EXHAUSTED || w.reset_unknown || 100.0 - used < rules::MIN_FREE_PCT {
                    continue;
                }
                let Some(el) = elapsed_pct(w.hours, reset) else { continue };
                let c = (el, 100.0 - used, reset);
                if best.is_none_or(|b| c.0 > b.0 || (c.0 == b.0 && (c.1 > b.1 || (c.1 == b.1 && c.2 < b.2)))) {
                    best = Some(c);
                }
            }
            if let Some(b) = best {
                (0, b.0, b.1)
            } else if let Some(bal) = metered_score(ws.iter().filter(|w| !w.info)) {
                (1, bal, 0.0)
            } else if !plans.is_empty() {
                let free = max(plans.iter().map(|w| (100.0 - w.used.unwrap()).max(0.0)));
                (2, free, free)
            } else {
                (3, 0.0, 0.0)
            }
        }
    }
}

fn cmp_rank(a: &Rank, b: &Rank) -> std::cmp::Ordering {
    a.0.cmp(&b.0).then_with(|| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal)).then_with(|| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal))
}

/// `normalizeProviders`.
pub fn normalize_providers(reg: &Registry, state: &Value, sort: Sort, now: i64) -> Vec<Value> {
    let buckets: Vec<Value> = state.get("buckets").and_then(Value::as_array).cloned().unwrap_or_default();
    let pms: Vec<Value> = state.get("provider_models").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut entries: Vec<(Value, Rank)> = Vec::new();
    for meta in providers(reg) {
        let own_all: Vec<Value> = buckets.iter().filter(|b| st(b, "provider") == Some(&meta.id)).cloned().collect();
        let models = pms.iter().find(|p| st(p, "provider") == Some(&meta.id));
        let mut accounts: Vec<Option<&str>> = Vec::new();
        for b in &own_all {
            let a = acct(b);
            if !accounts.contains(&a) {
                accounts.push(a);
            }
        }
        if accounts.is_empty() {
            if let Some(m) = models {
                if let Some(n) = normalize_one(reg, &meta, &[], Some(m), None, now) {
                    entries.push((n, rank(sort, &[])));
                }
            }
            continue;
        }
        for a in accounts {
            let own: Vec<Value> = own_all.iter().filter(|b| acct(b) == a).cloned().collect();
            let am = pms.iter().find(|p| st(p, "provider") == Some(&meta.id) && acct(p) == a).or_else(|| pms.iter().find(|p| st(p, "provider") == Some(&meta.id) && acct(p).is_none_or(str::is_empty)));
            if let Some(n) = normalize_one(reg, &meta, &own, am, a, now) {
                let ws = uwins(reg, &meta.id, &own, now);
                entries.push((n, rank(sort, &ws)));
            }
        }
    }
    if sort != Sort::Default {
        entries.sort_by(|a, b| {
            cmp_rank(&a.1, &b.1)
                .then_with(|| locale_compare(a.0["display_name"].as_str().unwrap_or(""), b.0["display_name"].as_str().unwrap_or("")))
                .then_with(|| locale_compare(a.0["provider"].as_str().unwrap_or(""), b.0["provider"].as_str().unwrap_or("")))
        });
    }
    entries.into_iter().map(|e| e.0).collect()
}

fn model_names(p: &Value, state: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        if !names.iter().any(|n| n == s) {
            names.push(s.to_string());
        }
    };
    for m in p["models"].as_array().into_iter().flatten() {
        if let Some(s) = m["model"].as_str() {
            add(s);
        }
        if let Some(d) = m["display_name"].as_str().filter(|d| !d.is_empty()) {
            add(d);
        }
    }
    for m in p.get("catalog").and_then(Value::as_array).into_iter().flatten() {
        if let Some(s) = m.as_str() {
            add(s);
        }
    }
    let pms = state.get("provider_models").and_then(Value::as_array);
    let prov = p["provider"].as_str();
    let pa = p.get("account").and_then(Value::as_str);
    let pm = pms
        .and_then(|l| l.iter().find(|x| st(x, "provider") == prov && acct(x) == pa))
        .or_else(|| pms.and_then(|l| l.iter().find(|x| st(x, "provider") == prov && acct(x).is_none_or(str::is_empty))));
    for m in pm.and_then(|x| x.get("catalog")).and_then(Value::as_array).into_iter().flatten() {
        if let Some(s) = m.as_str() {
            add(s);
        }
    }
    names
}

fn entry_key(p: &Value) -> String {
    format!("{}\u{0}{}", p["provider"].as_str().unwrap_or(""), p.get("account").and_then(Value::as_str).unwrap_or(""))
}

/// `stateAgeSeconds`; `None` is JS `Infinity`.
pub fn state_age_seconds(state: &Value, now: i64) -> Option<f64> {
    let ts = state.get("generated_at").and_then(Value::as_str).and_then(parse_ms)?;
    Some(js_round((now - ts) as f64 / 1000.0).max(0.0))
}

fn build_meta(state: &Value, now: i64) -> Map<String, Value> {
    let age = state_age_seconds(state, now);
    let mut m = Map::new();
    m.insert("generated_at".into(), or_null(state.get("generated_at")));
    m.insert("age_seconds".into(), age.map(|a| json!(a)).unwrap_or(Value::Null));
    m.insert("age".into(), json!(age.map(|a| format_duration(Some(a))).unwrap_or_else(|| "unknown".into())));
    m.insert("stale".into(), json!(age.is_none_or(|a| a > 300.0)));
    m
}

fn stale_warning(age: Option<f64>, hint: bool) -> Option<String> {
    if age.is_some_and(|a| a <= 900.0) {
        return None;
    }
    let dur = match age {
        Some(a) => format_duration(Some(a)),
        None => "Infinityd NaNh".to_string(),
    };
    Some(format!("snapshot is {dur} old{}", if hint { " — dashboard scraper may not be running; pass refresh:true for a fresh scrape" } else { "" }))
}

/// `activeAlerts`.
pub fn active_alerts(reg: &Registry, state: &Value, alert_settings: &Value) -> Vec<Value> {
    let buckets: Vec<Value> = state.get("buckets").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut s = state.clone();
    s["buckets"] = Value::Array(buckets.clone());
    let sum = rules::summarize(&s, reg);
    rules::active_alerts(&buckets, alert_settings, &sum.unavailable_providers, reg)
}

/// `recommendedNext`.
pub fn recommended_next(reg: &Registry, state: &Value, now: i64) -> Value {
    let all: Vec<Value> = state.get("buckets").and_then(Value::as_array).cloned().unwrap_or_default();
    let shown: Vec<Value> = all.iter().filter(|b| reg.find(rules::provider(b)).is_none_or(|c| c.shown)).cloned().collect();
    let visible = rules::visible_rows(&shown, reg, &all);
    let Some(top) = rules::recommended_next(&visible, reg) else { return Value::Null };
    let meta = provider_meta(reg, st(&top, "provider").unwrap_or(""));
    let account = acct(&top).filter(|a| !a.is_empty());
    let metered = rules::is_metered(&top);
    let cap = top.get("capacity").cloned().unwrap_or(json!({}));
    let mut m = Map::new();
    m.insert("provider".into(), json!(st(&top, "provider").unwrap_or(&meta.id)));
    if let Some(h) = &meta.harness {
        m.insert("harness".into(), json!(h));
    }
    if let Some(a) = account {
        m.insert("account".into(), json!(a));
    }
    m.insert("display_name".into(), json!(match account {
        Some(a) => format!("{} — {a}", meta.label),
        None => meta.label.clone(),
    }));
    m.insert("window".into(), json!(st(&top, "window_label").or_else(|| st(&top, "display_name")).unwrap_or("")));
    if let Some(t) = top.get("tier_type").filter(|t| !t.is_null()) {
        m.insert("tier_type".into(), t.clone());
    }
    let used = f(&cap, "used_pct");
    m.insert("used_pct".into(), if metered { Value::Null } else { round(used, 1) });
    m.insert("remaining_pct".into(), if metered { Value::Null } else { round(Some(100.0 - used.unwrap_or(0.0)), 1) });
    m.insert("resets_at".into(), if metered { Value::Null } else { or_null(cap.get("resets_at")) });
    m.insert("reset_in".into(), json!(if metered { String::new() } else { format_reset_label(&cap, now) }));
    m.insert("risk".into(), json!(st(&top, "waste_risk").unwrap_or("NONE")));
    Value::Object(m)
}

/// `queryState`.
pub fn query_state(reg: &Registry, state: &Value, query: &str, include_models: bool, sort: Sort, alerts: Vec<Value>, now: i64) -> Value {
    let all = normalize_providers(reg, state, sort, now);
    let q = query.trim();
    let ql = q.to_lowercase();
    let age = state_age_seconds(state, now);
    let mut matched_by = Value::Null;
    let mut matches: Vec<&Value> = Vec::new();
    let mut model_matches: Vec<(String, Vec<String>)> = Vec::new();
    if !q.is_empty() {
        for p in &all {
            if let Some(n) = model_names(p, state).into_iter().find(|n| n.to_lowercase() == ql) {
                model_matches.push((entry_key(p), vec![n]));
            }
        }
        if !model_matches.is_empty() {
            matched_by = json!("model");
            matches = all.iter().filter(|p| model_matches.iter().any(|(k, _)| *k == entry_key(p))).collect();
        }
    }
    if matches.is_empty() && !q.is_empty() {
        let acc: Vec<&Value> = all
            .iter()
            .filter(|p| {
                let Some(a) = p.get("account").and_then(Value::as_str).filter(|a| !a.is_empty()) else { return false };
                if ql.chars().count() < 4 {
                    return false;
                }
                let email = a.to_lowercase();
                let local = email.split('@').next().unwrap_or("").to_string();
                email == ql || local == ql || email.contains(&ql) || local.contains(&ql)
            })
            .collect();
        if !acc.is_empty() {
            matched_by = json!("account");
            matches = acc;
        }
    }
    if matches.is_empty() && !q.is_empty() {
        let ids: Vec<String> = providers(reg).into_iter().filter(|p| p.aliases.iter().any(|a| alias_matches(&ql, a))).map(|p| p.id).collect();
        if !ids.is_empty() {
            matched_by = json!("provider");
            matches = all.iter().filter(|p| ids.iter().any(|i| p["provider"] == i.as_str())).collect();
        }
    }
    if matches.is_empty() && !q.is_empty() {
        for p in &all {
            let names: Vec<String> = model_names(p, state).into_iter().filter(|m| m.to_lowercase().contains(&ql)).collect();
            if !names.is_empty() {
                let k = entry_key(p);
                model_matches.retain(|(x, _)| *x != k);
                model_matches.push((k, names));
            }
        }
        if !model_matches.is_empty() {
            matched_by = json!("model");
            matches = all.iter().filter(|p| model_matches.iter().any(|(k, _)| *k == entry_key(p))).collect();
        }
    }
    let providers_out: Vec<Value> = matches
        .iter()
        .map(|p| {
            let mut o = p.as_object().cloned().unwrap_or_default();
            if !include_models {
                o.insert("models".into(), json!([]));
            }
            if let Some((_, names)) = model_matches.iter().find(|(k, _)| *k == entry_key(p)) {
                o.insert("matched_models".into(), json!(names));
            }
            Value::Object(o)
        })
        .collect();
    let mut warnings: Vec<String> = Vec::new();
    if q.is_empty() {
        warnings.push("no query supplied — use a company (\"claude\") or model (\"kimi-for-coding\") name".into());
    }
    if !q.is_empty() && providers_out.is_empty() {
        let mut sugg: Vec<String> = all.iter().map(|p| p["display_name"].as_str().unwrap_or("").to_string()).collect();
        for p in &all {
            for m in p["models"].as_array().into_iter().flatten().take(2) {
                sugg.push(m["model"].as_str().unwrap_or("").to_string());
            }
        }
        warnings.push(format!("no provider or model matched \"{q}\""));
        warnings.push(format!("try one of: {}", sugg.join(", ")));
    }
    if let Some(w) = stale_warning(age, true) {
        warnings.push(w);
    }
    let mut data = build_meta(state, now);
    data.insert("source".into(), state.get("source").filter(|s| !s.is_null()).cloned().unwrap_or(json!("real")));
    json!({
        "ok": true,
        "query": if q.is_empty() { Value::Null } else { json!(q) },
        "matched_by": matched_by,
        "data": data,
        "providers": providers_out,
        "recommended_next": recommended_next(reg, state, now),
        "alerts": alerts,
        "warnings": warnings,
    })
}

/// `listState`.
pub fn list_state(reg: &Registry, state: &Value, sort: Sort, alerts: Vec<Value>, now: i64) -> Value {
    let providers_out: Vec<Value> = normalize_providers(reg, state, sort, now)
        .into_iter()
        .map(|mut p| {
            let models: Vec<Value> = p["models"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| {
                    let h24 = &m["tokens"]["h24"];
                    json!({
                        "model": m["model"],
                        "h24_total": h24.get("total").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)),
                        "h24_requests": h24.get("requests").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)),
                    })
                })
                .collect();
            p["models"] = Value::Array(models);
            p
        })
        .collect();
    let age = state_age_seconds(state, now);
    let warnings: Vec<String> = stale_warning(age, false).into_iter().collect();
    json!({
        "ok": true,
        "data": build_meta(state, now),
        "providers": providers_out,
        "recommended_next": recommended_next(reg, state, now),
        "alerts": alerts,
        "warnings": warnings,
    })
}

// ------------------------------------------------------------------ cli.ts

fn pad_end(s: &str, w: usize) -> String {
    let n = s.encode_utf16().count();
    format!("{s}{}", " ".repeat(w.saturating_sub(n)))
}
fn pad_start(s: &str, w: usize) -> String {
    let n = s.encode_utf16().count();
    format!("{}{s}", " ".repeat(w.saturating_sub(n)))
}
/// JS template interpolation of a JSON value.
fn js(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => number(n.as_f64().unwrap_or(0.0)),
        Value::Bool(b) => b.to_string(),
        _ => v.to_string(),
    }
}
fn unavailable_reason(w: &Value) -> String {
    w.get("unavailable_reason").filter(|v| !v.is_null()).or_else(|| w.get("notes").filter(|v| !v.is_null())).map(js).unwrap_or_else(|| "unknown".into())
}
fn nn(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

fn pct_line(label: &str, w: &Value) -> String {
    let padded = pad_end(label, 14);
    let available = w["available"] == Value::Bool(true);
    let gone = format!("  {padded}  UNAVAILABLE — {}", unavailable_reason(w));
    if flag(w, "info_only") {
        if !available {
            return gone;
        }
        if !w["remaining_count"].is_null() && w.get("remaining_count").is_some() {
            let unit = w.get("count_unit").filter(|v| !v.is_null()).map(js).unwrap_or_else(|| "remaining".into());
            return format!("  {padded}  {} {unit}", js(&w["remaining_count"]));
        }
        let note = w.get("notes").filter(|v| !v.is_null()).or_else(|| w.get("limit_label").filter(|v| !v.is_null())).map(js).unwrap_or_else(|| "informational".into());
        return format!("  {padded}  {note}");
    }
    if w["kind"] == "metered" {
        if !available {
            return gone;
        }
        if let Some(b) = nn(&w["dollars_left"]) {
            return format!("  {padded}  {} left", format_usd(b));
        }
        if let Some(c) = nn(&w["credits_left"]) {
            return format!("  {padded}  {} credits", format_credits(c));
        }
        if let Some(sp) = nn(&w["dollars_spent"]) {
            let period = w.get("spend_period").filter(|v| !v.is_null()).map(js).unwrap_or_else(|| "current period".into());
            return format!("  {padded}  {} spent ({period})", format_usd(sp));
        }
        let fallback = w.get("limit_label").filter(|v| !v.is_null()).or_else(|| w.get("notes").filter(|v| !v.is_null())).map(js).unwrap_or_else(|| "metered".into());
        return format!("  {padded}  {fallback}");
    }
    if !available {
        return gone;
    }
    format!("  {padded}  used {}%  left {}%  resets in {}", pad_start(&js(&w["used_pct"]), 5), pad_start(&js(&w["remaining_pct"]), 5), js(&w["reset_in"]))
}

/// `renderText`.
pub fn render_text(payload: &Value, list_mode: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    let data = &payload["data"];
    let age = data.get("age").filter(|v| !v.is_null()).map(js).unwrap_or_else(|| "unknown".into());
    lines.push(format!("LLM utilization — snapshot {age} old{}", if data["stale"] == Value::Bool(true) { " (STALE)" } else { "" }));
    if let Some(q) = payload.get("query").and_then(Value::as_str).filter(|q| !q.is_empty()) {
        let by = payload.get("matched_by").filter(|v| !v.is_null()).map(js).unwrap_or_else(|| "nothing".into());
        lines.push(format!("query: {q} (matched by {by})"));
    }
    lines.push(String::new());
    let providers = payload["providers"].as_array().cloned().unwrap_or_default();
    for p in &providers {
        lines.push(format!("{} ({})  [{}]", js(&p["display_name"]), js(&p["company"]), js(&p["status"])));
        if !p["five_hour"].is_null() {
            lines.push(pct_line("5h session", &p["five_hour"]));
        }
        if !p["weekly"].is_null() {
            lines.push(pct_line("weekly", &p["weekly"]));
        }
        for w in p["windows"].as_array().into_iter().flatten() {
            lines.push(pct_line(w["label"].as_str().unwrap_or(""), w));
        }
        let any_gone = [&p["five_hour"], &p["weekly"]].into_iter().chain(p["windows"].as_array().into_iter().flatten()).any(|w| !w.is_null() && w["available"] != Value::Bool(true));
        if let Some(r) = p["unavailable_reason"].as_str().filter(|r| !r.is_empty()) {
            if !any_gone {
                lines.push(format!("  UNAVAILABLE — {r}"));
            }
        }
        let models = p["models"].as_array().cloned().unwrap_or_default();
        if !list_mode && !models.is_empty() {
            lines.push("  models (24h tokens):".into());
            for m in &models {
                let (total, reqs) = if m.get("h24_total").is_some() {
                    (m["h24_total"].clone(), m["h24_requests"].clone())
                } else {
                    let t = &m["tokens"]["h24"];
                    (t.get("total").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)), t.get("requests").filter(|v| !v.is_null()).cloned().unwrap_or(json!(0)))
                };
                lines.push(format!("    {} {}  {} reqs", pad_end(&js(&m["model"]), 34), pad_start(&js(&total), 12), js(&reqs)));
            }
        }
        lines.push(String::new());
    }
    let warnings: Vec<String> = payload["warnings"].as_array().into_iter().flatten().map(js).collect();
    if providers.is_empty() {
        lines.push("no matches".into());
        for w in &warnings {
            lines.push(format!("  {w}"));
        }
        lines.push(String::new());
    }
    let r = &payload["recommended_next"];
    if !r.is_null() {
        lines.push(if rules::is_metered(r) {
            format!("next: {} {} — metered fallback", js(&r["display_name"]), js(&r["window"]))
        } else {
            format!("next: {} {} — {}% left, resets in {}", js(&r["display_name"]), js(&r["window"]), js(&r["remaining_pct"]), js(&r["reset_in"]))
        });
    }
    for w in &warnings {
        lines.push(format!("warning: {w}"));
    }
    lines.join("\n").trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_matching_follows_ts() {
        assert!(alias_matches("Claude", "claude"));
        assert!(!alias_matches("gem", "gemini"));
        assert!(alias_matches("open ai", "open"));
        assert!(!alias_matches("", "x"));
    }
}
