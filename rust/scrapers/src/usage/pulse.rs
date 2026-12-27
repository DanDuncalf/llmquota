//! The header token pulse: per-provider stacked token series. Port of
//! src/scraper/usage/pulse.ts (`buildUsagePulse`).

use crate::tick::{PULSE_BUCKETS, PULSE_BUCKET_MS};
use llmquota_core::cards::locale_compare;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// `PulseEvent`.
#[derive(Clone, Debug)]
pub struct PulseEvent {
    pub ts: i64,
    pub provider: String,
    pub account: Option<String>,
    pub model: String,
    pub cached: f64,
    pub output: f64,
    pub uncached: f64,
}

impl PulseEvent {
    fn total(&self) -> f64 {
        self.cached + self.output + self.uncached
    }
    fn key(&self) -> String {
        super::tracker::pulse_key(&self.provider, self.account.as_deref())
    }
}

/// `PULSE_RANGES`: (range_ms, bucket_ms, buckets).
pub const RANGES: [(i64, i64, usize); 4] =
    [(PULSE_BUCKET_MS * PULSE_BUCKETS, PULSE_BUCKET_MS, PULSE_BUCKETS as usize), (3_600_000, 60_000, 60), (28_800_000, 480_000, 60), (86_400_000, 1_440_000, 60)];

fn range_models(events: &[&PulseEvent], end: i64, spec: (i64, i64, usize)) -> Vec<Value> {
    let start = end - spec.0;
    let mut order: Vec<String> = Vec::new();
    let mut series: HashMap<String, (Vec<f64>, Vec<f64>, Vec<f64>, f64)> = HashMap::new();
    for e in events {
        if e.ts < start || e.ts >= end {
            continue;
        }
        let idx = (e.ts - start).div_euclid(spec.1);
        if idx < 0 || idx as usize >= spec.2 {
            continue;
        }
        let s = series.entry(e.model.clone()).or_insert_with(|| {
            order.push(e.model.clone());
            (vec![0.0; spec.2], vec![0.0; spec.2], vec![0.0; spec.2], 0.0)
        });
        let i = idx as usize;
        s.0[i] += e.cached;
        s.1[i] += e.output;
        s.2[i] += e.uncached;
        s.3 += e.total();
    }
    let mut list: Vec<(String, (Vec<f64>, Vec<f64>, Vec<f64>, f64))> = order.into_iter().map(|m| { let s = series.remove(&m).unwrap(); (m, s) }).filter(|(_, s)| s.3 > 0.0).collect();
    list.sort_by(|a, b| b.1 .3.partial_cmp(&a.1 .3).unwrap_or(std::cmp::Ordering::Equal));
    let arr = |v: &[f64]| Value::Array(v.iter().map(|x| crate::base::num(*x)).collect());
    list.into_iter().map(|(m, s)| json!({ "model": m, "cached": arr(&s.0), "output": arr(&s.1), "uncached": arr(&s.2) })).collect()
}

/// `buildUsagePulse`.
pub fn build(events: &[PulseEvent], now: i64, last_activity: &[(String, i64)]) -> Value {
    let (range, bucket, n) = RANGES[0];
    let end = (now.div_euclid(bucket) + 1) * bucket;
    let mut last: HashMap<String, i64> = HashMap::new();
    let mut keys: Vec<String> = Vec::new();
    let add = |keys: &mut Vec<String>, k: &str| {
        if !keys.iter().any(|x| x == k) {
            keys.push(k.to_string());
        }
    };
    for (k, ts) in last_activity {
        if *ts > 0 {
            last.insert(k.clone(), *ts);
            add(&mut keys, k);
        }
    }
    for e in events {
        if e.total() <= 0.0 {
            continue;
        }
        let k = e.key();
        add(&mut keys, &k);
        if e.ts > last.get(&k).copied().unwrap_or(0) {
            last.insert(k, e.ts);
        }
    }
    keys.sort_by(|a, b| locale_compare(a, b));
    let providers: Vec<Value> = keys
        .iter()
        .map(|key| {
            let (provider, account) = match key.find('\u{0}') {
                Some(i) => (&key[..i], Some(&key[i + 1..]).filter(|a| !a.is_empty())),
                None => (key.as_str(), None),
            };
            let own: Vec<&PulseEvent> = events.iter().filter(|e| e.key() == *key && e.total() > 0.0).collect();
            let models = range_models(&own, end, (range, bucket, n));
            let views: Vec<Value> = RANGES[1..]
                .iter()
                .filter_map(|spec| {
                    let view_end = (now.div_euclid(spec.1) + 1) * spec.1;
                    let vm = range_models(&own, view_end, *spec);
                    (!vm.is_empty()).then(|| json!({ "range_ms": spec.0, "bucket_ms": spec.1, "end_ms": view_end, "models": vm }))
                })
                .collect();
            let mut m = Map::new();
            m.insert("provider".into(), json!(provider));
            if let Some(a) = account {
                m.insert("account".into(), json!(a));
            }
            m.insert("end_ms".into(), json!(end));
            m.insert("last_activity_ms".into(), json!(last.get(key).copied().unwrap_or(end)));
            m.insert("models".into(), Value::Array(models));
            if !views.is_empty() {
                m.insert("views".into(), Value::Array(views));
            }
            Value::Object(m)
        })
        .collect();
    json!({ "bucket_ms": bucket, "buckets": n, "providers": providers })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vectors recorded from the TypeScript `buildUsagePulse` before the
    /// TypeScript scraper was removed; now a fixed fixture.
    #[test]
    fn matches_typescript_vectors() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../parity/vectors/pulse.json");
        let cases: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for c in cases.as_array().unwrap() {
            let events: Vec<PulseEvent> = c["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| PulseEvent {
                    ts: e["ts"].as_i64().unwrap(),
                    provider: e["provider"].as_str().unwrap().into(),
                    account: e["account"].as_str().map(str::to_string),
                    model: e["model"].as_str().unwrap().into(),
                    cached: e["cached"].as_f64().unwrap(),
                    output: e["output"].as_f64().unwrap(),
                    uncached: e["uncached"].as_f64().unwrap(),
                })
                .collect();
            let last: Vec<(String, i64)> = c["last"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_i64().unwrap())).collect();
            let got = build(&events, c["now"].as_i64().unwrap(), &last);
            assert_eq!(llmquota_core::json::stringify(&got), llmquota_core::json::stringify(&c["result"]), "case {}", c["name"]);
        }
    }
}
