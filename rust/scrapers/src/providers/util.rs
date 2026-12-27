//! Shared failure text and TTL caches. Port of failure-reason.ts and ttl-cache.ts.

use crate::http::Error;
use crate::base::{strict_number, timestamp_ms_from};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

pub const SPEND_CACHE_TTL_MS: i64 = 300_000;
pub const FAILURE_CACHE_TTL_MS: i64 = 60_000;

/// `describeHttpFailure`: status-only reasons, never echoing bodies.
pub fn describe_http_failure(name: &str, e: &Error) -> String {
    let Some(status) = e.status.filter(|_| e.http) else {
        return format!("{name} request failed, timed out or returned invalid JSON");
    };
    match status {
        300..=399 => format!("{name} redirect not followed (HTTP {status})"),
        401 | 403 => format!("{name} key rejected (HTTP {status})"),
        429 => match e.retry_after.filter(|w| *w > 0) {
            Some(w) => format!("{name} rate limited (HTTP 429) — retry in {w}s"),
            None => format!("{name} rate limited (HTTP 429)"),
        },
        _ => format!("{name} request failed (HTTP {status})"),
    }
}

/// `hashKey`: first 16 hex chars of sha256(secret).
pub fn hash_key(secret: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(secret.as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `failureTtlMs`.
pub fn failure_ttl_ms(e: &Error) -> i64 {
    let wait = if e.http && e.status == Some(429) { e.retry_after } else { None };
    match wait {
        Some(w) if w * 1000 > FAILURE_CACHE_TTL_MS => w * 1000,
        _ => FAILURE_CACHE_TTL_MS,
    }
}

/// A process-wide TTL cache (`TtlCache` + `memoTtl`).
pub struct TtlCache<T: Clone> {
    map: Mutex<HashMap<String, (T, i64)>>,
}

impl<T: Clone> Default for TtlCache<T> {
    fn default() -> Self {
        TtlCache { map: Mutex::new(HashMap::new()) }
    }
}

impl<T: Clone> TtlCache<T> {
    pub fn get(&self, key: &str, now: i64) -> Option<T> {
        self.map.lock().unwrap().get(key).filter(|(_, exp)| now < *exp).map(|(v, _)| v.clone())
    }
    pub fn set(&self, key: &str, v: T, expires: i64) {
        self.map.lock().unwrap().insert(key.to_string(), (v, expires));
    }
}

/// The value if it is a JSON object (TS `isRecord`).
pub fn rec(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object())
}

/// `a ?? b` for optional JSON fields.
pub fn nn<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    a.filter(|v| !v.is_null()).or(b)
}

/// A strict number field (TS `strictNumber`).
pub fn sn(v: Option<&Value>) -> Option<f64> {
    strict_number(v.unwrap_or(&Value::Null))
}

/// A timestamp field in epoch ms (TS `timestampMsFrom`).
pub fn ts(v: Option<&Value>) -> Option<f64> {
    timestamp_ms_from(v.unwrap_or(&Value::Null))
}
