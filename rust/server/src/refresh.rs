//! `POST /api/cards/:id/refresh`: scrape one card now and merge it into
//! state.json. Port of the route in src/server/index.ts, `scrapeCardNow`
//! (src/scraper/collect.ts), `formatRefreshCacheNotice` (src/lib/freshness.ts),
//! `withStateFileLock` (src/atomic-write.ts) and `recordCardRefresh`.

use crate::express::{self, Resp};
use crate::App;
use hyper::HeaderMap;
use llmquota_core::rules::sort_by_routing_priority;
use llmquota_core::text::parse_ms;
use llmquota_core::{cards, clock, json, settings};
use llmquota_scrapers::cards::{finalize, reconcile};
use llmquota_scrapers::ctx::Ctx;
use llmquota_scrapers::providers::claude;
use llmquota_scrapers::tick::{scrape_one_card, write_state};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// What `scrapeCardNow` returns besides the buckets.
struct Meta {
    cached: bool,
    message: Option<String>,
}

/// `formatDataAge`.
fn data_age(last: Option<&str>, now: i64) -> Option<String> {
    let ts = parse_ms(last?)?;
    let sec = ((now - ts) as f64 / 1000.0).floor().max(0.0) as i64;
    Some(if sec < 60 {
        format!("{sec}s ago")
    } else if sec / 60 < 60 {
        format!("{}m ago", sec / 60)
    } else {
        format!("{}h ago", sec / 3600)
    })
}

/// `formatRefreshCacheNotice`.
fn cache_notice(cached: bool, fetched_at: Option<&str>, retry_at: Option<&str>, now: i64) -> Option<String> {
    if !cached {
        return None;
    }
    let from = match data_age(fetched_at, now) {
        Some(age) => format!("reading from {age}"),
        None => "last known reading".into(),
    };
    match retry_at.and_then(parse_ms).filter(|r| *r > now) {
        Some(r) => {
            let sec = ((r - now) as f64 / 1000.0).ceil() as i64;
            let remain = if sec < 60 { format!("{sec}s") } else { format!("{}m", (sec as f64 / 60.0).ceil() as i64) };
            Some(format!("Served from cache ({from}) — provider backoff active, retry in {remain}"))
        }
        None => Some(format!("Served from cache ({from}) — fresh fetch unavailable, kept last good data")),
    }
}

/// `scrapeCardNow(card, { force: true })`.
async fn scrape_card_now(ctx: &Ctx, card: &cards::LoadedCard) -> (Vec<Value>, Meta) {
    let (raw, meta) = if card.id == "anthropic" {
        let r = claude::scrape_with_meta(ctx, true).await;
        let notice = cache_notice(r.cached, r.fetched_at.as_deref(), r.retry_at.as_deref(), clock::now_ms());
        (reconcile(ctx, card, r.buckets), Meta { cached: r.cached, message: notice })
    } else {
        (scrape_one_card(ctx, card).await, Meta { cached: false, message: None })
    };
    let buckets = finalize(raw, |p| (p == card.id).then_some(&card.value));
    (buckets, meta)
}

/// `withStateFileLock`: a mkdir mutex next to state.json, broken when stale.
fn with_state_lock<T>(state: &Path, f: impl FnOnce() -> T) -> Result<T, String> {
    let lock = std::path::PathBuf::from(format!("{}.lock", state.display()));
    let deadline = std::time::Instant::now() + Duration::from_millis(3_000);
    loop {
        match std::fs::create_dir(&lock) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::time::Instant::now() >= deadline {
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

impl App {
    /// The scrape half of the route, after the limiter, card, state and mode checks.
    pub(crate) async fn card_refresh_real(&self, h: &HeaderMap, card: &cards::LoadedCard, state: Value) -> Resp {
        let ctx = Ctx::new(self.env.clone(), self.cfg.root.clone(), self.cfg.data.clone());
        let (buckets, meta) = scrape_card_now(&ctx, card).await;
        let path = self.cfg.data.join("state.json");
        let merged = with_state_lock(&path, || {
            let mut current = self.read_state().unwrap_or(state);
            let kept: Vec<Value> = current["buckets"].as_array().into_iter().flatten().filter(|b| b["provider"] != card.id.as_str()).cloned().chain(buckets.iter().cloned()).collect();
            current["buckets"] = Value::Array(sort_by_routing_priority(&kept));
            write_state(&path, &current).map_err(|e| e.to_string())
        });
        if let Err(msg) = merged.and_then(|r| r) {
            eprintln!("[api] refresh {} failed: {msg}", card.id);
            return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [format!("scrape failed: {msg}")] })));
        }
        // recordCardRefresh: a manual refresh puts the card back on its cadence.
        let mut s = settings::load(&self.cfg.data);
        s.0.entry("resets").or_insert_with(|| json!({}))[card.id.as_str()] = json!(clock::now_ms());
        let _ = settings::save(&self.cfg.data, &s);
        let mut body = serde_json::Map::new();
        body.insert("ok".into(), json!(true));
        body.insert("buckets".into(), json!(buckets.len()));
        body.insert("cached".into(), json!(meta.cached));
        if let Some(m) = meta.message {
            body.insert("message".into(), json!(m));
        }
        body.insert("errors".into(), json!([]));
        express::json(h, 200, json::stringify(&Value::Object(body)))
    }
}
