//! Local CLI usage: shared types, rollup and the tracker interface.
//! Port of the type/aggregation half of src/scraper/usage/local-usage.ts.
//! shortcut: the transcript tracker (SOURCES walk + incremental reads) lands in
//! M3 task 6; until then `Tracker::local_usage` returns what TS returns for a
//! home with no transcripts.

use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Comma-joined labels of every log source (`LOG_SOURCE_LABEL`).
pub const LOG_SOURCE_LABEL: &str = "Claude Code, Codex, Kimi Code, Qwen, Antigravity";

#[derive(Clone, Debug, Default)]
pub struct UsageEvent {
    pub ts: i64,
    pub model: String,
    pub provider: String,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub account: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub total: f64,
    pub requests: f64,
}

impl Tally {
    fn add(&mut self, e: &UsageEvent) {
        self.input += e.input;
        self.output += e.output;
        self.cache_read += e.cache_read;
        self.cache_write += e.cache_write;
        self.total += e.input + e.output + e.cache_read + e.cache_write;
        self.requests += 1.0;
    }
    pub fn to_json(&self) -> Value {
        use crate::base::num;
        json!({
            "input": num(self.input), "output": num(self.output), "cache_read": num(self.cache_read),
            "cache_write": num(self.cache_write), "total": num(self.total), "requests": num(self.requests),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct ModelRollup {
    pub provider: String,
    pub model: String,
    pub h1: Tally,
    pub h5: Tally,
    pub h24: Tally,
    pub last_seen: i64,
}

#[derive(Clone, Debug, Default)]
pub struct LocalUsage {
    pub events: Vec<UsageEvent>,
    pub sources_scanned: Vec<String>,
    pub sources_missing: Vec<String>,
    pub source_latest: BTreeMap<String, i64>,
    pub source_files: BTreeMap<String, i64>,
}

/// `rollup`: per provider+model 1h/5h/24h tallies, busiest first.
pub fn rollup(events: &[UsageEvent], now: i64) -> Vec<ModelRollup> {
    let (h1, h5, h24) = (now - 3_600_000, now - 5 * 3_600_000, now - 24 * 3_600_000);
    let mut out: Vec<ModelRollup> = Vec::new();
    for e in events.iter().filter(|e| e.ts >= h24) {
        let i = match out.iter().position(|r| r.provider == e.provider && r.model == e.model) {
            Some(i) => i,
            None => {
                out.push(ModelRollup { provider: e.provider.clone(), model: e.model.clone(), ..Default::default() });
                out.len() - 1
            }
        };
        let r = &mut out[i];
        r.h24.add(e);
        if e.ts >= h5 {
            r.h5.add(e);
        }
        if e.ts >= h1 {
            r.h1.add(e);
        }
        if e.ts > r.last_seen {
            r.last_seen = e.ts;
        }
    }
    out.sort_by(|a, b| b.h24.total.partial_cmp(&a.h24.total).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The incremental transcript reader (`UsageTracker`).
#[derive(Default)]
pub struct Tracker {
    usage: LocalUsage,
}

impl Tracker {
    pub fn new() -> Tracker {
        Tracker::default()
    }
    pub fn poll(&mut self) {}
    pub fn local_usage(&self) -> LocalUsage {
        self.usage.clone()
    }
}

/// `modelKey`: lower-cased last path segment.
pub fn model_key(m: &str) -> String {
    let l = m.to_lowercase();
    l.rsplit('/').next().unwrap_or(&l).to_string()
}
