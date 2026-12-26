//! One scrape tick: collect every shown card, catalogs and usage, finalize,
//! write the state file and process alerts. Port of src/scraper/index.ts
//! (`collectReal`, `tick`) and collect.ts (`collectCardBuckets`, `scrapeOneCard`).

use crate::alerts::process_alerts;
use crate::base::Bucket;
use crate::cards::{finalize, reconcile, synthesize_unavailable};
use crate::ctx::Ctx;
use crate::providers;
use crate::usage::build::{build, AccountCatalog, Input};
use crate::usage::catalogs::Catalog;
use crate::usage::catalogs::Cache;
use crate::usage::local::{rollup, Tracker};
use crate::usage::deepseek_platform;
use llmquota_core::cards::{load_registry, locale_compare, LoadedCard, Registry};
use llmquota_core::json;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const PULSE_BUCKET_MS: i64 = 15_000;
pub const PULSE_BUCKETS: i64 = 60;

/// What the quota tick and the pulse scheduler share (both touch the
/// transcript tracker and the published pulse).
#[derive(Default)]
pub struct Shared {
    pub tracker: Option<Tracker>,
    /// Last published pulse entry per card/provider key.
    pub published_pulse: Vec<(String, Value)>,
    pub last_published: std::collections::HashMap<String, i64>,
    pub pulse_initialized: bool,
    /// Shown card ids from the latest registry load.
    pub shown_card_ids: Vec<String>,
}

/// Daemon-lifetime state carried between ticks.
#[derive(Default)]
pub struct Engine {
    pub catalogs: Cache,
    pub shared: std::sync::Arc<std::sync::Mutex<Shared>>,
    /// `--mock`: the drifting mock generator instead of the scrapers.
    pub mock: Option<crate::mock::Rng>,
}

/// `pulseStateForWrite`.
pub fn pulse_state(sh: &Shared) -> Option<Value> {
    sh.tracker.as_ref()?;
    let mut ps: Vec<&Value> = sh.published_pulse.iter().map(|(_, v)| v).collect();
    ps.sort_by(|a, b| locale_compare(a["provider"].as_str().unwrap_or(""), b["provider"].as_str().unwrap_or("")));
    Some(json!({ "bucket_ms": PULSE_BUCKET_MS, "buckets": PULSE_BUCKETS, "providers": ps }))
}

/// `scrapeOneCard`: never fails; a failing scraper becomes UNAVAILABLE rows.
pub async fn scrape_one_card(ctx: &Ctx, card: &LoadedCard) -> Vec<Bucket> {
    match providers::scrape(ctx, &card.id).await {
        None => synthesize_unavailable(ctx, card, "no scraper registered for this card yet — showing the card without measurements"),
        Some(Ok(raw)) => reconcile(ctx, card, raw),
        Some(Err(e)) => {
            eprintln!("[scraper] {} failed: {}", card.id, e.message);
            synthesize_unavailable(ctx, card, &format!("scrape failed: {}", e.message))
        }
    }
}

async fn collect_card_buckets(ctx: &Ctx, reg: &Registry) -> Vec<Bucket> {
    let futs = reg.cards.iter().map(|c| async move { if c.shown { scrape_one_card(ctx, c).await } else { vec![] } });
    futures_join_all(futs).await.into_iter().flatten().collect()
}

/// `Promise.all` over a list of futures, results in input order.
pub async fn futures_join_all<F: std::future::Future>(futs: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let futs: Vec<_> = futs.into_iter().map(Box::pin).collect();
    let mut out = Vec::with_capacity(futs.len());
    // Drive all concurrently: poll them through a JoinSet-free select loop.
    let mut pending: Vec<Option<std::pin::Pin<Box<F>>>> = futs.into_iter().map(Some).collect();
    let mut results: Vec<Option<F::Output>> = (0..pending.len()).map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut done = true;
        for (i, slot) in pending.iter_mut().enumerate() {
            if let Some(f) = slot {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => {
                        results[i] = Some(v);
                        *slot = None;
                    }
                    std::task::Poll::Pending => done = false,
                }
            }
        }
        if done { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
    })
    .await;
    for r in results {
        out.push(r.expect("future finished"));
    }
    out
}

impl Engine {
    /// An engine that reads local transcripts (`new UsageTracker()`).
    pub fn with_tracker(tracker: Tracker) -> Engine {
        let e = Engine::default();
        e.shared.lock().unwrap().tracker = Some(tracker);
        e
    }

    fn pulse_state(&self) -> Option<Value> {
        pulse_state(&self.shared.lock().unwrap())
    }

    /// `collectReal`.
    pub async fn collect_real(&mut self, ctx: &Ctx) -> Value {
        let now_iso = ctx.now_iso();
        let reg = load_registry(&ctx.root, &ctx.data);
        for e in &reg.errors {
            eprintln!("[scraper] card error in {}: {}", e["file"].as_str().unwrap_or(""), e["message"].as_str().unwrap_or(""));
        }
        let now = ctx.now_ms();
        let end = (now.div_euclid(PULSE_BUCKET_MS) + 1) * PULSE_BUCKET_MS;
        let local = {
            let mut sh = self.shared.lock().unwrap();
            sh.shown_card_ids = reg.cards.iter().filter(|c| c.shown).map(|c| c.id.clone()).collect();
            for c in reg.cards.iter().filter(|c| c.shown) {
                if !sh.published_pulse.iter().any(|(k, _)| *k == c.id) {
                    sh.published_pulse.push((c.id.clone(), json!({ "provider": c.id, "end_ms": end, "last_activity_ms": now, "models": [] })));
                }
            }
            match sh.tracker.as_mut() {
                Some(t) => {
                    t.poll(ctx);
                    t.local_usage(ctx.now_ms())
                }
                None => Default::default(),
            }
        };
        let (raw, catalogs, monthly, platform, agy) = {
            let cache = &mut self.catalogs;
            let (raw, (catalogs, monthly), platform, agy) = tokio::join!(
                collect_card_buckets(ctx, &reg),
                async {
                    let c = cache.catalogs(ctx, &reg).await;
                    let m = cache.monthly(ctx).await;
                    (c, m)
                },
                deepseek_platform::fetch(ctx),
                crate::providers::gemini::fetch_model_catalogs(ctx)
            );
            (raw, catalogs, monthly, platform, agy)
        };
        let account_catalogs: Vec<AccountCatalog> = agy
            .into_iter()
            .map(|(account, (models, labels))| AccountCatalog {
                provider: "gemini".into(),
                account,
                catalog: Catalog { models, source: "provider_api", labels: Some(labels), error: None },
            })
            .collect();
        let buckets = finalize(raw, |p| reg.find(p).map(|c| &c.value));
        let rolls = rollup(&local.events, now);
        let provider_models = build(
            &reg,
            &Input { catalogs: &catalogs, rollups: &rolls, monthly: monthly.as_deref(), local: &local, platform: platform.as_ref(), account_catalogs: &account_catalogs, now },
        );
        let mut state = serde_json::Map::new();
        state.insert("schema_version".into(), json!(1));
        state.insert("generated_at".into(), json!(now_iso));
        state.insert("source".into(), json!("real"));
        state.insert("buckets".into(), Value::Array(buckets));
        state.insert("provider_models".into(), Value::Array(provider_models));
        if let Some(p) = self.pulse_state() {
            state.insert("usage_pulse".into(), p);
        }
        Value::Object(state)
    }

    /// `tick`: collect, write, alert.
    pub async fn tick(&mut self, ctx: &Ctx, out: &Path) -> std::io::Result<Value> {
        let t0 = std::time::Instant::now();
        let state = match self.mock.as_mut() {
            Some(rng) => crate::mock::generate(ctx, out, rng),
            None => self.collect_real(ctx).await,
        };
        write_state(out, &state)?;
        let reg = load_registry(&ctx.root, &ctx.data);
        process_alerts(&ctx.data, &state, &reg);
        let summary: Vec<String> = state["buckets"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|b| {
                format!(
                    "{}:{}/{}%",
                    b["model_id"].as_str().unwrap_or(""),
                    b["waste_risk"].as_str().unwrap_or(""),
                    llmquota_core::text::to_fixed(b["capacity"]["used_pct"].as_f64().unwrap_or(0.0), 1)
                )
            })
            .collect();
        println!(
            "[scraper:{}] wrote {} buckets to {} in {}ms — {}",
            state["source"].as_str().unwrap_or(""),
            state["buckets"].as_array().map_or(0, Vec::len),
            out.display(),
            t0.elapsed().as_millis(),
            summary.join("  ")
        );
        Ok(state)
    }
}

/// `writeJsonAtomicWithRetry`: pretty JSON via temp file + rename.
pub fn write_state(out: &Path, state: &Value) -> std::io::Result<()> {
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = PathBuf::from(format!("{}.{}.tmp", out.display(), std::process::id()));
    std::fs::write(&tmp, json::stringify_pretty(state, 2))?;
    let mut last = None;
    for attempt in 0..5 {
        match std::fs::rename(&tmp, out) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(50 * (attempt + 1)));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(last.unwrap())
}
