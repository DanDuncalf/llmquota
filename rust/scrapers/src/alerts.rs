//! Edge-fired alert bookkeeping. Port of src/scraper/alerts.ts.

use llmquota_core::cards::Registry;
use llmquota_core::rules::{active_alerts, summarize};
use llmquota_core::{json, jsparse, settings};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

fn load_fired(path: &Path) -> HashSet<String> {
    let Ok(text) = std::fs::read_to_string(path) else { return HashSet::new() };
    match jsparse::parse(&text) {
        Ok(v) => v["fired"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        Err(_) => HashSet::new(),
    }
}

/// `processAlerts`: compute the active set, log arrivals, persist fired ids.
pub fn process_alerts(data: &Path, state: &Value, reg: &Registry) -> Vec<Value> {
    if state["source"] != "real" {
        return vec![];
    }
    let file = settings::load(data).0.get("alerts").cloned().unwrap_or_else(settings::default_alerts);
    let enabled = file["enabled"] == Value::Bool(true);
    let mut eff = file.clone();
    eff["enabled"] = json!(true);
    let summary = summarize(state, reg);
    let buckets = state["buckets"].as_array().cloned().unwrap_or_default();
    let active = active_alerts(&buckets, &eff, &summary.unavailable_providers, reg);

    let path = data.join("alerts.json");
    let has_state = path.exists();
    let fired = load_fired(&path);
    let next: Vec<String> = active.iter().filter_map(|a| a["id"].as_str().map(str::to_string)).collect();
    if has_state && enabled {
        for a in active.iter().filter(|a| !fired.contains(a["id"].as_str().unwrap_or(""))) {
            println!("[alerts] {}", a["message"].as_str().unwrap_or(""));
        }
    }
    let text = json::stringify_pretty(&json!({ "fired": next }), 2);
    let tmp = data.join("alerts.json.tmp");
    let r = std::fs::create_dir_all(data).and_then(|_| std::fs::write(&tmp, text)).and_then(|_| std::fs::rename(&tmp, &path));
    if let Err(e) = r {
        eprintln!("[alerts] failed to persist fired ids: {e}");
    }
    active
}
