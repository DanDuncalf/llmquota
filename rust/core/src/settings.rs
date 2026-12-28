//! Pulse refresh and alert settings (`data/settings.json`).
//! Port of src/settings/pulseSettings.ts and the constants in src/lib/pulse.ts.

use serde_json::{json, Map, Value};
use std::path::Path;

pub const PULSE_REFRESH_DEFAULT: i64 = 20;
pub const PULSE_REFRESH_MIN: f64 = 10.0;
pub const PULSE_REFRESH_MAX: f64 = 300.0;
pub const PULSE_VIEW_OPTIONS: [i64; 4] = [900, 3600, 28800, 86400];
pub const PULSE_VIEW_MIN: f64 = 300.0;
pub const PULSE_VIEW_MAX: f64 = 86400.0;
/// Longest account alias in UTF-16 units (`ALIAS_MAX`).
pub const ALIAS_MAX: usize = 40;
pub const PULSE_QUIET_AFTER_MS: i64 = 5 * 60 * 1000;
pub const PULSE_QUIET_REFRESH_SECONDS: i64 = 300;
pub const ALERT_THRESHOLD_MIN: f64 = 1.0;
pub const ALERT_THRESHOLD_MAX: f64 = 100.0;
pub const ALERT_THRESHOLD_DEFAULT: i64 = 90;

fn int_in(v: &Value, lo: f64, hi: f64) -> Option<i64> {
    let f = v.as_f64()?;
    (f.fract() == 0.0 && f >= lo && f <= hi).then_some(f as i64)
}

pub fn is_valid_refresh(v: &Value) -> bool {
    int_in(v, PULSE_REFRESH_MIN, PULSE_REFRESH_MAX).is_some()
}

pub fn is_valid_view(v: &Value) -> bool {
    int_in(v, PULSE_VIEW_MIN, PULSE_VIEW_MAX).is_some()
}

/// `cleanAlias`: control characters removed, trimmed, at most ALIAS_MAX
/// UTF-16 units; "" means none.
pub fn clean_alias(v: &Value) -> String {
    let Some(s) = v.as_str() else { return String::new() };
    let kept: String = s.chars().filter(|&c| !(c <= '\u{1f}' || c == '\u{7f}')).collect();
    let trimmed = kept.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let mut out = String::new();
    let mut units = 0;
    for c in trimmed.chars() {
        units += c.len_utf16();
        if units > ALIAS_MAX {
            break;
        }
        out.push(c);
    }
    out
}

/// Merge one alias into `card id -> account -> alias`; "" removes it (and an
/// emptied card). `__proto__` keys are skipped, as in the TypeScript.
pub fn set_alias(aliases: &mut Value, id: &str, account: &str, alias: &str) {
    if id == "__proto__" || account == "__proto__" {
        return;
    }
    let Value::Object(map) = aliases else { return };
    if alias.is_empty() {
        if let Some(Value::Object(accounts)) = map.get_mut(id) {
            accounts.shift_remove(account);
            if accounts.is_empty() {
                map.shift_remove(id);
            }
        }
        return;
    }
    let entry = map.entry(id.to_string()).or_insert_with(|| json!({}));
    if let Value::Object(accounts) = entry {
        accounts.insert(account.to_string(), json!(alias));
    }
}

fn is_valid_threshold(v: &Value) -> bool {
    int_in(v, ALERT_THRESHOLD_MIN, ALERT_THRESHOLD_MAX).is_some()
}

/// The settings file in memory: an object with the TypeScript key order
/// (version, refresh_seconds, view_seconds, smart_quiet, cards, card_views,
/// alerts, account_aliases, resets).
#[derive(Clone, Debug)]
pub struct SettingsFile(pub Map<String, Value>);

pub fn default_logs() -> Value {
    json!({"enabled": true, "keep": crate::logs::KEEP_DEFAULT, "hours": crate::logs::HOURS_DEFAULT})
}

pub fn is_valid_log_keep(v: &Value) -> bool {
    int_in(v, crate::logs::KEEP_MIN, crate::logs::KEEP_MAX).is_some()
}

pub fn is_valid_log_hours(v: &Value) -> bool {
    int_in(v, crate::logs::HOURS_MIN, crate::logs::HOURS_MAX).is_some()
}

/// The `logs` object with bad or missing values at their defaults.
pub fn sanitize_logs(raw: Option<&Value>) -> Value {
    let mut base = default_logs();
    let Some(Value::Object(j)) = raw else { return base };
    if let Some(Value::Bool(x)) = j.get("enabled") {
        base["enabled"] = json!(x);
    }
    if let Some(v) = j.get("keep").filter(|v| is_valid_log_keep(v)) {
        base["keep"] = v.clone();
    }
    if let Some(v) = j.get("hours").filter(|v| is_valid_log_hours(v)) {
        base["hours"] = v.clone();
    }
    base
}

pub fn default_alerts() -> Value {
    json!({"enabled": true, "used_pct_threshold": ALERT_THRESHOLD_DEFAULT, "notify_unavailable": true, "toast": true, "cards": {}})
}

pub fn defaults() -> SettingsFile {
    let v = json!({
        "version": 1,
        "refresh_seconds": PULSE_REFRESH_DEFAULT,
        "view_seconds": PULSE_VIEW_OPTIONS[0],
        "smart_quiet": true,
        "cards": {},
        "card_views": {},
        "alerts": default_alerts(),
        "account_aliases": {},
        "resets": {},
        "logs": default_logs(),
    });
    SettingsFile(v.as_object().unwrap().clone())
}

/// `sanitizeAlertSettings`.
pub fn sanitize_alerts(raw: Option<&Value>) -> Value {
    let mut base = default_alerts();
    let Some(Value::Object(j)) = raw else { return base };
    let b = base.as_object_mut().unwrap();
    for key in ["enabled", "notify_unavailable", "toast"] {
        if let Some(Value::Bool(x)) = j.get(key) {
            b.insert(key.into(), json!(x));
        }
    }
    if let Some(t) = j.get("used_pct_threshold").filter(|v| is_valid_threshold(v)) {
        b.insert("used_pct_threshold".into(), t.clone());
    }
    if let Some(Value::Object(cards)) = j.get("cards") {
        let out = b["cards"].as_object_mut().unwrap();
        for (id, v) in cards {
            if v.is_null() || is_valid_threshold(v) {
                out.insert(id.clone(), v.clone());
            }
        }
    }
    base
}

/// `loadPulseSettingsFile`: a missing or corrupt file yields defaults.
pub fn load(data: &Path) -> SettingsFile {
    let mut base = defaults();
    let Ok(text) = std::fs::read_to_string(data.join("settings.json")) else { return base };
    let Ok(Value::Object(j)) = crate::jsparse::parse(&text) else { return base };
    let b = &mut base.0;
    if let Some(v) = j.get("refresh_seconds").filter(|v| is_valid_refresh(v)) {
        b.insert("refresh_seconds".into(), v.clone());
    }
    if let Some(v) = j.get("view_seconds").filter(|v| is_valid_view(v)) {
        b.insert("view_seconds".into(), v.clone());
    }
    if let Some(Value::Bool(x)) = j.get("smart_quiet") {
        b.insert("smart_quiet".into(), json!(x));
    }
    for (key, valid) in [("cards", is_valid_refresh as fn(&Value) -> bool), ("card_views", is_valid_view)] {
        if let Some(Value::Object(m)) = j.get(key) {
            let out = b[key].as_object_mut().unwrap();
            for (id, v) in m {
                if valid(v) {
                    out.insert(id.clone(), v.clone());
                }
            }
        }
    }
    b.insert("alerts".into(), sanitize_alerts(j.get("alerts")));
    b.insert("logs".into(), sanitize_logs(j.get("logs")));
    if let Some(Value::Object(m)) = j.get("account_aliases") {
        let out = b.get_mut("account_aliases").unwrap();
        for (id, accounts) in m {
            if let Value::Object(accounts) = accounts {
                for (account, v) in accounts {
                    let alias = clean_alias(v);
                    if !alias.is_empty() {
                        set_alias(out, id, account, &alias);
                    }
                }
            }
        }
    }
    if let Some(Value::Object(m)) = j.get("resets") {
        let out = b["resets"].as_object_mut().unwrap();
        for (id, v) in m {
            if v.as_f64().is_some_and(f64::is_finite) {
                out.insert(id.clone(), v.clone());
            }
        }
    }
    base
}

/// `savePulseSettingsFile`: pretty JSON, tmp + rename.
pub fn save(data: &Path, s: &SettingsFile) -> std::io::Result<()> {
    std::fs::create_dir_all(data)?;
    let path = data.join("settings.json");
    let tmp = data.join("settings.json.tmp");
    std::fs::write(&tmp, crate::json::stringify_pretty(&Value::Object(s.0.clone()), 2))?;
    std::fs::rename(tmp, path)
}

impl SettingsFile {
    /// `publicPulseSettings`.
    pub fn public(&self) -> Value {
        let s = &self.0;
        json!({
            "refresh_seconds": s["refresh_seconds"],
            "view_seconds": s["view_seconds"],
            "smart_quiet": s["smart_quiet"],
            "cards": s["cards"],
            "card_views": s["card_views"],
            "alerts": s["alerts"],
            "account_aliases": s["account_aliases"],
            "logs": s["logs"],
        })
    }

    /// The daemon's log settings.
    pub fn logs(&self) -> crate::logs::LogSettings {
        let l = sanitize_logs(self.0.get("logs"));
        crate::logs::LogSettings {
            enabled: l["enabled"].as_bool().unwrap_or(true),
            keep: l["keep"].as_u64().unwrap_or(crate::logs::KEEP_DEFAULT as u64) as usize,
            hours: l["hours"].as_u64().unwrap_or(crate::logs::HOURS_DEFAULT as u64) as u32,
        }
    }

    fn configured(&self, id: &str) -> Value {
        match self.0["cards"].get(id) {
            Some(v) if is_valid_refresh(v) => v.clone(),
            _ => self.0["refresh_seconds"].clone(),
        }
    }
}

/// `computeCardSchedule`: effective seconds between pulse publishes for one card.
pub fn card_effective_seconds(s: &SettingsFile, card_id: &str, eligible: bool, last_activity: Option<f64>, now: i64) -> f64 {
    let configured = s.configured(card_id).as_f64().unwrap_or(PULSE_REFRESH_DEFAULT as f64);
    let last_activity = last_activity.unwrap_or(now as f64);
    let last_reset = s.0["resets"].get(card_id).and_then(Value::as_f64).unwrap_or(0.0);
    let quiet = s.0["smart_quiet"].as_bool().unwrap_or(true)
        && eligible
        && now as f64 - last_activity >= PULSE_QUIET_AFTER_MS as f64
        && now as f64 - last_reset >= PULSE_QUIET_AFTER_MS as f64;
    if quiet { PULSE_QUIET_REFRESH_SECONDS as f64 } else { configured }
}

/// `buildPulseSchedule`.
pub fn schedule(s: &SettingsFile, state: Option<&Value>, card_ids: &[String], now: i64) -> Value {
    // Latest-activity pulse entry per provider (later entries win ties).
    let mut by_provider: Map<String, Value> = Map::new();
    if let Some(providers) = state.and_then(|st| st["usage_pulse"]["providers"].as_array()) {
        for p in providers {
            let id = p["provider"].as_str().unwrap_or("").to_string();
            let act = |v: &Value| v["last_activity_ms"].as_f64().unwrap_or(0.0);
            if by_provider.get(&id).is_none_or(|prev| act(p) >= act(prev)) {
                by_provider.insert(id, p.clone());
            }
        }
    }
    let smart_quiet = s.0["smart_quiet"].as_bool().unwrap_or(true);
    let mut out = Map::new();
    for id in card_ids {
        let pulse = by_provider.get(id);
        let configured = s.configured(id);
        let last_activity = pulse.and_then(|p| p["last_activity_ms"].as_f64()).unwrap_or(now as f64);
        let last_reset = s.0["resets"].get(id).and_then(Value::as_f64).unwrap_or(0.0);
        let quiet = smart_quiet
            && pulse.is_some()
            && now as f64 - last_activity >= PULSE_QUIET_AFTER_MS as f64
            && now as f64 - last_reset >= PULSE_QUIET_AFTER_MS as f64;
        out.insert(
            id.clone(),
            json!({
                "configured_seconds": configured,
                "effective_seconds": if quiet { json!(PULSE_QUIET_REFRESH_SECONDS) } else { configured.clone() },
                "quiet": quiet,
            }),
        );
    }
    Value::Object(out)
}

/// `buildPulseSettingsView`.
pub fn view(s: &SettingsFile, state: Option<&Value>, card_ids: &[String], now: i64) -> Value {
    json!({ "settings": s.public(), "schedule": schedule(s, state, card_ids, now) })
}
