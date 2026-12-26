//! The long-running scraper: a quota tick every `SCRAPE_INTERVAL` seconds and
//! the per-card pulse scheduler every second. Port of `startDaemon`,
//! `seedPublishedPulse`, `startPulseLoop` and `mergePulseIntoDiskState` in
//! src/scraper/index.ts.

use crate::ctx::Ctx;
use crate::tick::{pulse_state, Engine, Shared, PULSE_BUCKET_MS};
use crate::usage::tracker::{pulse_key, Tracker};
use llmquota_core::cards::load_registry;
use llmquota_core::settings;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn key_of(p: &Value) -> String {
    pulse_key(p["provider"].as_str().unwrap_or(""), p["account"].as_str())
}

/// `seedPublishedPulse`: keep the last published graphs across a restart.
pub fn seed_published_pulse(ctx: &Ctx, out: &Path) -> Vec<(String, Value)> {
    let now = ctx.now_ms();
    let end = (now.div_euclid(PULSE_BUCKET_MS) + 1) * PULSE_BUCKET_MS;
    let mut published: Vec<(String, Value)> = Vec::new();
    let set = |published: &mut Vec<(String, Value)>, k: String, v: Value| match published.iter_mut().find(|(x, _)| *x == k) {
        Some(e) => e.1 = v,
        None => published.push((k, v)),
    };
    if let Some(raw) = std::fs::read_to_string(out).ok().and_then(|t| llmquota_core::jsparse::parse(&t).ok()) {
        if raw["source"] == "real" {
            for p in raw["usage_pulse"]["providers"].as_array().into_iter().flatten() {
                if p["provider"].as_str().is_some_and(|s| !s.is_empty()) && p["models"].is_array() {
                    set(&mut published, key_of(p), p.clone());
                }
            }
            for pm in raw["provider_models"].as_array().into_iter().flatten() {
                let Some(id) = pm["provider"].as_str() else { continue };
                if published.iter().any(|(k, _)| k == id) || !pm["usage_source"].as_str().is_some_and(|s| s.contains("local CLI")) {
                    continue;
                }
                let Some(last) = pm["last_activity"].as_str().and_then(llmquota_core::text::parse_ms) else { continue };
                set(&mut published, id.to_string(), json!({ "provider": id, "end_ms": end, "last_activity_ms": last, "models": [] }));
            }
        }
    }
    let reg = load_registry(&ctx.root, &ctx.data);
    for c in reg.cards.iter().filter(|c| c.shown) {
        if !published.iter().any(|(k, _)| *k == c.id) {
            published.push((c.id.clone(), json!({ "provider": c.id, "end_ms": end, "last_activity_ms": now, "models": [] })));
        }
    }
    published
}

/// `mergePulseIntoDiskState`: replace only `usage_pulse` in a real snapshot.
fn merge_pulse(out: &Path, pulse: Value) {
    let r = llmquota_core::state::with_state_lock(out, || -> Result<(), String> {
        let Ok(text) = std::fs::read_to_string(out) else { return Ok(()) };
        let mut raw = llmquota_core::jsparse::parse(&text)?;
        if raw["source"] != "real" {
            return Ok(());
        }
        raw["usage_pulse"] = pulse;
        crate::tick::write_state(out, &raw).map_err(|e| e.to_string())
    });
    if let Err(e) | Ok(Err(e)) = r.map(|x| x.map(|_| ())) {
        eprintln!("[scraper] pulse merge failed: {e}");
    }
}

/// One pass of the pulse scheduler: publish every card whose cadence is due.
pub fn pulse_pass(ctx: &Ctx, out: &Path, shared: &Mutex<Shared>) {
    let now = ctx.now_ms();
    let s = settings::load(&ctx.data);
    let mut sh = shared.lock().unwrap();
    if sh.tracker.is_none() {
        return;
    }
    let mut candidates: Vec<String> = sh.shown_card_ids.clone();
    for (k, _) in &sh.published_pulse {
        if !candidates.contains(k) {
            candidates.push(k.clone());
        }
    }
    let mut due: Vec<String> = Vec::new();
    for key in candidates {
        let entry = sh.published_pulse.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone());
        let card = entry.as_ref().and_then(|e| e["provider"].as_str().map(str::to_string)).unwrap_or_else(|| key.clone());
        let eff = settings::card_effective_seconds(&s, &card, entry.is_some(), entry.as_ref().and_then(|e| e["last_activity_ms"].as_f64()), now);
        let last = sh.last_published.get(&key).copied().unwrap_or(0);
        if !sh.pulse_initialized || (now - last) as f64 >= eff * 1000.0 {
            due.push(key);
        }
    }
    if due.is_empty() {
        return;
    }
    let snap = {
        let t = sh.tracker.as_mut().unwrap();
        t.poll(ctx);
        t.snapshot(now)
    };
    let fresh: Vec<Value> = snap["providers"].as_array().cloned().unwrap_or_default();
    let mut publish = due;
    for p in &fresh {
        let k = key_of(p);
        if !sh.last_published.contains_key(&k) && !publish.contains(&k) {
            publish.push(k);
        }
    }
    for key in publish {
        if let Some(entry) = fresh.iter().find(|p| key_of(p) == key) {
            match sh.published_pulse.iter_mut().find(|(k, _)| *k == key) {
                Some(e) => e.1 = entry.clone(),
                None => sh.published_pulse.push((key.clone(), entry.clone())),
            }
        }
        sh.last_published.insert(key, now);
    }
    sh.pulse_initialized = true;
    let pulse = pulse_state(&sh);
    drop(sh);
    if let Some(p) = pulse {
        merge_pulse(out, p);
    }
}

/// `startDaemon`: tick now, then every interval; pulse scheduler after the
/// first tick. Runs until the process ends.
pub async fn run(ctx: Arc<Ctx>, out: PathBuf, mut engine: Engine) {
    let interval = ctx.num_env("SCRAPE_INTERVAL", 60.0).max(10.0);
    let mode = if engine.mock.is_some() { "MOCK" } else { "REAL" };
    println!("[scraper] starting in {mode} mode, interval={}s", llmquota_core::json::number(interval));
    if engine.mock.is_none() {
        let seeded = seed_published_pulse(&ctx, &out);
        let seeds: Vec<(String, Option<String>, i64)> = seeded
            .iter()
            .map(|(_, p)| (p["provider"].as_str().unwrap_or("").to_string(), p["account"].as_str().map(str::to_string), p["last_activity_ms"].as_i64().unwrap_or(0)))
            .collect();
        let mut sh = engine.shared.lock().unwrap();
        sh.published_pulse = seeded;
        sh.tracker = Some(Tracker::seeded(&seeds));
    }
    if let Err(e) = engine.tick(&ctx, &out).await {
        eprintln!("[scraper] initial tick failed: {e}");
    }
    if engine.mock.is_none() {
        let (ctx2, out2, shared) = (ctx.clone(), out.clone(), engine.shared.clone());
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(1));
            loop {
                every.tick().await;
                let (c, o, s) = (ctx2.clone(), out2.clone(), shared.clone());
                let _ = tokio::task::spawn_blocking(move || pulse_pass(&c, &o, &s)).await;
            }
        });
    }
    let mut every = tokio::time::interval(Duration::from_millis((interval * 1000.0) as u64));
    every.tick().await;
    loop {
        every.tick().await;
        if let Err(e) = engine.tick(&ctx, &out).await {
            eprintln!("[scraper] tick failed: {e}");
        }
    }
}
