//! Risk enrichment. Port of src/scraper/calculator.ts (thresholds live only here).

use serde_json::{json, Value};

pub const PRIORITY_CRITICAL: f64 = 1.0;
pub const PRIORITY_HIGH: f64 = 5.0;
pub const PRIORITY_MODERATE: f64 = 10.0;
pub const PRIORITY_LOW: f64 = 20.0;
pub const PRIORITY_UNKNOWN_RESET: f64 = 50.0;
pub const PRIORITY_METERED_FALLBACK: f64 = 99.0;
pub const PRIORITY_EXHAUSTED: f64 = 999.0;
pub const PRIORITY_INFO_ONLY: f64 = 1000.0;
const EXHAUSTED_PCT: f64 = 99.0;

pub fn waste_score(used_pct: f64, reset_in_seconds: f64) -> f64 {
    let free = (100.0 - used_pct).max(0.0);
    let hours = (reset_in_seconds / 3600.0).max(1.0 / 3600.0);
    free / hours
}

/// `classifyRisk` → (waste_risk, routing_priority, waste_score).
pub fn classify_risk(used: f64, reset: f64, tier: &str, reset_unknown: bool) -> (&'static str, f64, f64) {
    let score = waste_score(used, reset);
    let hours = reset / 3600.0;
    if used >= EXHAUSTED_PCT {
        return ("NONE", PRIORITY_EXHAUSTED, score);
    }
    if tier == "metered" {
        return ("NONE", PRIORITY_METERED_FALLBACK, score);
    }
    if reset_unknown {
        return ("NONE", PRIORITY_UNKNOWN_RESET, 0.0);
    }
    if hours < 24.0 && used < 40.0 {
        return ("CRITICAL", PRIORITY_CRITICAL, score);
    }
    if hours < 48.0 && used < 60.0 {
        return ("HIGH", PRIORITY_HIGH, score);
    }
    if used >= 80.0 {
        return ("LOW", PRIORITY_LOW, score);
    }
    ("MODERATE", PRIORITY_MODERATE, score)
}

fn num(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() < 9.007e15 { json!(f as i64) } else { json!(f) }
}

fn with_risk(mut b: Value, risk: &str, priority: f64, score: f64) -> Value {
    if let Value::Object(m) = &mut b {
        m.insert("waste_risk".into(), json!(risk));
        m.insert("routing_priority".into(), num(priority));
        m.insert("waste_score".into(), num(score));
    }
    b
}

/// `markCooledDown`.
pub fn mark_cooled_down(b: Value) -> Value {
    with_risk(b, "NONE", PRIORITY_EXHAUSTED, 0.0)
}

/// `enrichBucket`.
pub fn enrich(b: Value) -> Value {
    if b.get("unavailable") == Some(&Value::Bool(true)) {
        return mark_cooled_down(b);
    }
    if b.get("info_only") == Some(&Value::Bool(true)) {
        return with_risk(b, "NONE", PRIORITY_INFO_ONLY, 0.0);
    }
    let cap = &b["capacity"];
    let (risk, p, s) = classify_risk(
        cap["used_pct"].as_f64().unwrap_or(0.0),
        cap["reset_in_seconds"].as_f64().unwrap_or(0.0),
        b["tier_type"].as_str().unwrap_or(""),
        cap.get("reset_unknown") == Some(&Value::Bool(true)),
    );
    with_risk(b, risk, p, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_rules() {
        assert_eq!(classify_risk(10.0, 3600.0, "rolling_window", false).0, "CRITICAL");
        assert_eq!(classify_risk(50.0, 30.0 * 3600.0, "rolling_window", false).0, "HIGH");
        assert_eq!(classify_risk(85.0, 100.0 * 3600.0, "periodic_fixed", false).0, "LOW");
        assert_eq!(classify_risk(70.0, 100.0 * 3600.0, "periodic_fixed", false).0, "MODERATE");
        assert_eq!(classify_risk(99.0, 10.0, "rolling_window", false).1, PRIORITY_EXHAUSTED);
        assert_eq!(classify_risk(10.0, 10.0, "metered", false).1, PRIORITY_METERED_FALLBACK);
        assert_eq!(classify_risk(10.0, 0.0, "periodic_fixed", true), ("NONE", PRIORITY_UNKNOWN_RESET, 0.0));
    }
}
