//! `StateSchema` (src/types/state-schema.ts): validates `state.json` and, like
//! Zod, returns it with unknown keys stripped and keys in schema order.

use crate::zod::{self, arr, num, obj, record, str, NumCheck, StrCheck, S};
use serde_json::{json, Value};
use std::path::Path;

fn provider_id() -> S {
    S::Str(vec![StrCheck::Min(1), StrCheck::Max(64)])
}

fn token_tally() -> S {
    obj(vec![("input", num()), ("output", num()), ("cache_read", num()), ("cache_write", num()), ("total", num()), ("requests", num())])
}

fn pulse_model() -> S {
    obj(vec![("model", str()), ("cached", arr(num())), ("output", arr(num())), ("uncached", arr(num()))])
}

pub fn schema() -> S {
    let bucket = obj(vec![
        ("model_id", str()),
        ("provider", provider_id()),
        ("account", str().opt()),
        ("display_name", str().opt()),
        ("window_label", str().opt()),
        ("tier_type", S::Enum(&["rolling_window", "periodic_fixed", "metered"])),
        (
            "capacity",
            obj(vec![
                ("used_pct", S::Num(vec![NumCheck::Min(0.0), NumCheck::Max(100.0)])),
                ("reset_in_seconds", S::Num(vec![NumCheck::Min(0.0)])),
                ("limit_window_hours", num().opt()),
                ("resets_at", str().opt()),
                ("balance_usd", num().opt()),
                ("balance_credits", num().opt()),
                ("spend_usd", num().opt()),
                ("spend_period_label", str().opt()),
                ("limit_label", str().opt()),
                ("backup_enabled", S::Bool.opt()),
                ("balance_count", S::Num(vec![NumCheck::Min(0.0)]).opt()),
                ("balance_unit_label", S::Str(vec![StrCheck::Max(32)]).opt()),
                ("reset_unknown", S::Bool.opt()),
            ]),
        ),
        ("waste_risk", S::Enum(&["CRITICAL", "HIGH", "MODERATE", "LOW", "NONE"])),
        ("routing_priority", num()),
        ("waste_score", num().opt()),
        ("last_updated", str()),
        ("notes", str().opt()),
        (
            "reset_credits",
            arr(obj(vec![
                ("id", str()),
                ("title", str().opt()),
                ("description", str().opt()),
                ("status", str().opt()),
                ("reset_type", str().opt()),
                ("granted_at", str().opt()),
                ("expires_at", str().opt()),
            ]))
            .opt(),
        ),
        (
            "renewal",
            obj(vec![
                ("at", str()),
                ("cycle", str().opt()),
                ("auto_renew", S::Bool.opt()),
                ("plan", str().opt()),
                ("source", S::Enum(&["provider_api", "derived"]).opt()),
                ("note", str().opt()),
            ])
            .opt(),
        ),
        ("unavailable", S::Bool.opt()),
        ("info_only", S::Bool.opt()),
        ("unavailable_reason", str().opt()),
    ]);
    let model_usage = obj(vec![
        ("model", str()),
        ("display_name", str().opt()),
        ("windows", obj(vec![("h1", token_tally()), ("h5", token_tally()), ("h24", token_tally())])),
        ("last_seen", str().opt()),
        ("in_catalog", S::Bool.opt()),
    ]);
    let provider_models = obj(vec![
        ("provider", provider_id()),
        ("account", str().opt()),
        ("catalog", arr(str())),
        ("catalog_source", S::Enum(&["provider_api", "local_config", "observed", "mixed", "unavailable"])),
        ("catalog_labels", record(str()).opt()),
        ("usage", arr(model_usage)),
        ("usage_source", str()),
        ("last_activity", str().opt()),
        (
            "monthly",
            obj(vec![
                ("period", str()),
                ("total_tokens", num()),
                ("models", arr(obj(vec![("model", str()), ("tokens", num()), ("cost_usd", num())]))),
            ])
            .opt(),
        ),
        ("note", str().opt()),
    ]);
    let pulse_view = obj(vec![("range_ms", num()), ("bucket_ms", num()), ("end_ms", num()), ("models", arr(pulse_model()))]);
    let usage_pulse = obj(vec![
        ("bucket_ms", num()),
        ("buckets", num()),
        (
            "providers",
            arr(obj(vec![
                ("provider", provider_id()),
                ("account", str().opt()),
                ("end_ms", num()),
                ("last_activity_ms", num().opt()),
                ("models", arr(pulse_model())),
                ("views", arr(pulse_view).opt()),
            ])),
        ),
    ]);
    obj(vec![
        ("schema_version", S::Literal(json!(1))),
        ("generated_at", str()),
        ("source", S::Enum(&["mock", "real"])),
        ("buckets", arr(bucket)),
        ("provider_models", arr(provider_models).opt()),
        ("usage_pulse", usage_pulse.opt()),
    ])
}

/// `readState()`: the validated snapshot, or `None` when missing or invalid.
pub fn read_state(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    let raw = crate::jsparse::parse(&text).ok()?;
    zod::safe_parse(&schema(), &raw).ok()
}

/// `withStateFileLock`: a mkdir mutex next to state.json, broken when stale
/// (1.5 s), given up after 3 s.
pub fn with_state_lock<T>(state: &Path, f: impl FnOnce() -> T) -> Result<T, String> {
    use std::time::{Duration, Instant};
    let lock = std::path::PathBuf::from(format!("{}.lock", state.display()));
    let deadline = Instant::now() + Duration::from_millis(3_000);
    loop {
        match std::fs::create_dir(&lock) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if Instant::now() >= deadline {
                    return Err(format!("timed out waiting for {}", lock.file_name().and_then(|n| n.to_str()).unwrap_or("")));
                }
                let stale = std::fs::metadata(&lock)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_millis(1_500));
                if stale {
                    let _ = std::fs::remove_dir(&lock);
                    continue;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let out = f();
    let _ = std::fs::remove_dir(&lock);
    Ok(out)
}
