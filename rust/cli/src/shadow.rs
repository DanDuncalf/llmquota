//! `llmquota shadow <a/state.json> <b/state.json> [--tolerance <pct points>]`
//! compares the snapshots of two daemons that scrape the same accounts (the
//! M9 shadow run: the TS service on :8787 and llmquotad on :8788 with its own
//! data folder). The two scrape at different moments, so used percentages
//! may drift by a little and reset times by a minute; anything else is a
//! difference to explain. Exit 1 when one is found.

use serde_json::Value;
use std::process::ExitCode;

#[derive(Debug, PartialEq)]
pub enum Finding {
    /// A bucket only one side has.
    Missing { id: String, only_in: &'static str },
    /// A field that should be identical is not.
    Field { id: String, field: String, a: String, b: String },
    /// A number moved more than the tolerance.
    Drift { id: String, field: String, a: f64, b: f64 },
}

fn s(v: &Value) -> String {
    match v {
        Value::Null => "∅".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn get<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |v, k| &v[k])
}

fn time_ms(v: &Value) -> Option<i64> {
    let t = v.as_str()?.parse::<jiff::Timestamp>().ok()?;
    Some(t.as_millisecond())
}

/// Every difference between two state.json values.
pub fn compare(a: &Value, b: &Value, tolerance: f64) -> Vec<Finding> {
    let index = |v: &Value| -> Vec<(String, Value)> {
        v["buckets"].as_array().map(|bs| bs.iter().map(|b| (b["model_id"].as_str().unwrap_or("").to_string(), b.clone())).collect()).unwrap_or_default()
    };
    let (ia, ib) = (index(a), index(b));
    let mut out = Vec::new();
    for (id, _) in &ia {
        if !ib.iter().any(|(k, _)| k == id) {
            out.push(Finding::Missing { id: id.clone(), only_in: "A" });
        }
    }
    for (id, _) in &ib {
        if !ia.iter().any(|(k, _)| k == id) {
            out.push(Finding::Missing { id: id.clone(), only_in: "B" });
        }
    }
    const SAME: &[&str] = &["provider", "display_name", "window_label", "tier_type", "error", "capacity.limit_window_hours", "capacity.limit_label", "capacity.unit", "renewal.cycle", "renewal.plan"];
    for (id, ba) in &ia {
        let Some((_, bb)) = ib.iter().find(|(k, _)| k == id) else { continue };
        for f in SAME {
            let (x, y) = (get(ba, f), get(bb, f));
            if x != y {
                out.push(Finding::Field { id: id.clone(), field: f.to_string(), a: s(x), b: s(y) });
            }
        }
        for f in ["capacity.used_pct"] {
            if let (Some(x), Some(y)) = (get(ba, f).as_f64(), get(bb, f).as_f64()) {
                if (x - y).abs() > tolerance {
                    out.push(Finding::Drift { id: id.clone(), field: f.to_string(), a: x, b: y });
                }
            } else if get(ba, f).is_null() != get(bb, f).is_null() {
                out.push(Finding::Field { id: id.clone(), field: f.to_string(), a: s(get(ba, f)), b: s(get(bb, f)) });
            }
        }
        let (x, y) = (get(ba, "capacity.resets_at"), get(bb, "capacity.resets_at"));
        match (time_ms(x), time_ms(y)) {
            (Some(p), Some(q)) if (p - q).abs() > 120_000 => out.push(Finding::Field { id: id.clone(), field: "capacity.resets_at".into(), a: s(x), b: s(y) }),
            (None, Some(_)) | (Some(_), None) => out.push(Finding::Field { id: id.clone(), field: "capacity.resets_at".into(), a: s(x), b: s(y) }),
            _ => {}
        }
    }
    out
}

pub fn run(args: &[String]) -> ExitCode {
    let mut files = Vec::new();
    let mut tolerance = 2.0;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--tolerance" {
            tolerance = it.next().and_then(|t| t.parse().ok()).unwrap_or(tolerance);
        } else {
            files.push(a.clone());
        }
    }
    let [fa, fb] = files.as_slice() else {
        eprintln!("usage: llmquota shadow <a/state.json> <b/state.json> [--tolerance <points>]");
        return ExitCode::from(2);
    };
    let read = |f: &str| -> Result<Value, String> { serde_json::from_slice(&std::fs::read(f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| format!("{f}: {e}")) };
    let (a, b) = match (read(fa), read(fb)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("llmquota: {e}");
            return ExitCode::from(2);
        }
    };
    println!("A: {fa} (generated {})", s(&a["generated_at"]));
    println!("B: {fb} (generated {})", s(&b["generated_at"]));
    let found = compare(&a, &b, tolerance);
    let n = a["buckets"].as_array().map_or(0, Vec::len);
    if found.is_empty() {
        println!("{n} buckets match (used % within {tolerance} points, reset times within 2 minutes).");
        return ExitCode::SUCCESS;
    }
    for f in &found {
        match f {
            Finding::Missing { id, only_in } => println!("  {id}: only in {only_in}"),
            Finding::Field { id, field, a, b } => println!("  {id}: {field} differs: A {a} · B {b}"),
            Finding::Drift { id, field, a, b } => println!("  {id}: {field} drifted: A {a} · B {b}"),
        }
    }
    println!("{} difference(s) across {n} buckets.", found.len());
    ExitCode::from(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bucket(id: &str, used: f64, resets: &str) -> Value {
        json!({ "model_id": id, "provider": "openai", "display_name": id, "window_label": "5h", "tier_type": "rolling_window", "capacity": { "used_pct": used, "resets_at": resets, "limit_window_hours": 5 } })
    }

    #[test]
    fn small_drift_passes_and_real_differences_show() {
        let a = json!({ "buckets": [bucket("x", 10.0, "2026-12-20T19:00:00.000Z"), bucket("y", 50.0, "2026-12-20T19:00:00.000Z")] });
        let b = json!({ "buckets": [bucket("x", 11.5, "2026-12-20T19:01:00.000Z"), bucket("z", 1.0, "2026-12-20T19:00:00.000Z")] });
        let f = compare(&a, &b, 2.0);
        assert_eq!(f, vec![Finding::Missing { id: "y".into(), only_in: "A" }, Finding::Missing { id: "z".into(), only_in: "B" }]);
        let mut c = b.clone();
        c["buckets"][0]["capacity"]["used_pct"] = json!(20.0);
        c["buckets"][0]["tier_type"] = json!("monthly");
        c["buckets"][0]["capacity"]["resets_at"] = json!("2026-12-20T20:00:00.000Z");
        let f = compare(&a, &c, 2.0);
        assert!(f.contains(&Finding::Field { id: "x".into(), field: "tier_type".into(), a: "rolling_window".into(), b: "monthly".into() }));
        assert!(f.contains(&Finding::Drift { id: "x".into(), field: "capacity.used_pct".into(), a: 10.0, b: 20.0 }));
        assert!(f.iter().any(|x| matches!(x, Finding::Field { field, .. } if field == "capacity.resets_at")));
    }
}
