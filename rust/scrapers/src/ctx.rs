//! Everything a scraper reads from the outside world, in one place, so tests
//! can build it by hand and scrapers never touch the process environment.

use crate::http::Http;
use std::collections::HashMap;
use std::path::PathBuf;

pub struct Ctx {
    /// Process environment with `.env` underneath (real variables win).
    pub env: HashMap<String, String>,
    /// `os.homedir()`.
    pub home: PathBuf,
    /// Repo or install root (config/cards, .env).
    pub root: PathBuf,
    /// Data dir (state.json, alerts.json, settings, caches).
    pub data: PathBuf,
    pub http: Http,
}

impl Ctx {
    pub fn new(env: HashMap<String, String>, root: PathBuf, data: PathBuf) -> Ctx {
        let home = home_from(&env);
        let http = Http::new(&env);
        Ctx { env, home, root, data, http }
    }

    /// `process.env[k]`, treating a missing variable as None. An empty value
    /// is Some(""), so callers that use JS truthiness must use `var_set`.
    pub fn var(&self, k: &str) -> Option<&str> {
        self.env.get(k).map(String::as_str)
    }

    /// Where the scraper writes the snapshot: `SCRAPE_OUT`, else `<data>/state.json`.
    pub fn state_out(&self) -> std::path::PathBuf {
        match self.var("SCRAPE_OUT") {
            Some(p) => std::path::absolute(p).unwrap_or_else(|_| std::path::PathBuf::from(p)),
            None => self.data.join("state.json"),
        }
    }

    /// JS truthiness of `process.env[k]`.
    pub fn var_set(&self, k: &str) -> Option<&str> {
        self.var(k).filter(|v| !v.is_empty())
    }

    pub fn now_ms(&self) -> i64 {
        llmquota_core::clock::now_ms()
    }

    pub fn now_iso(&self) -> String {
        llmquota_core::text::iso(self.now_ms())
    }
}

/// Node's `os.homedir()`: HOME on Unix, USERPROFILE on Windows.
pub fn home_from(env: &HashMap<String, String>) -> PathBuf {
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env.get(key).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

impl Ctx {
    /// `Number(process.env[k] ?? default)` (garbage falls back to default).
    pub fn num_env(&self, k: &str, default: f64) -> f64 {
        match self.var(k) {
            Some(v) => crate::base::js_number(v).unwrap_or(default),
            None => default,
        }
    }

    /// `process.env[k] ?? default` as a path.
    pub fn path_env(&self, k: &str, default: std::path::PathBuf) -> std::path::PathBuf {
        self.var(k).map(std::path::PathBuf::from).unwrap_or(default)
    }

    /// An OAuth refresh lock file. `LLMQUOTA_LOCK_DIR` lets a shadow daemon
    /// with its own data folder share the Node service's locks (both refresh
    /// the same rotating tokens).
    pub fn lock_path(&self, name: &str) -> std::path::PathBuf {
        self.path_env("LLMQUOTA_LOCK_DIR", self.data.clone()).join(name)
    }
}

/// `d.toLocaleString(undefined, { month: 'short', day: 'numeric', hour:
/// '2-digit', minute: '2-digit' })` in en-US: "Dec 20, 06:00 PM".
pub fn short_time(iso_str: &str) -> String {
    match llmquota_core::text::parse_ms(iso_str).and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok()) {
        Some(t) => t.to_zoned(jiff::tz::TimeZone::system()).strftime("%b %-d, %I:%M %p").to_string(),
        None => iso_str.to_string(),
    }
}
