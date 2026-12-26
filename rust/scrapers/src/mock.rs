//! The drifting mock snapshot (`--mock`). Port of src/scraper/mock-generator.ts.
//! `PARITY_SEED` swaps `Math.random` for the same seeded mulberry32 the TS
//! test seam uses.

use crate::calculator::enrich;
use crate::cards::{gate_blocked_plan_windows, synthesize_unavailable};
use crate::ctx::Ctx;
use crate::tick::{PULSE_BUCKETS, PULSE_BUCKET_MS};
use llmquota_core::cards::load_registry;
use llmquota_core::text::iso;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::Path;

/// `Math.random`, or mulberry32 when `PARITY_SEED` is set.
pub struct Rng(Option<u32>);

impl Rng {
    pub fn from_env(ctx: &Ctx) -> Rng {
        Rng(ctx.var("PARITY_SEED").and_then(|s| crate::base::js_number(s)).map(|n| (n as i64) as u32))
    }
    pub fn next(&mut self) -> f64 {
        match &mut self.0 {
            Some(a) => {
                *a = a.wrapping_add(0x6d2b79f5);
                let mut t = *a;
                t = (t ^ (t >> 15)).wrapping_mul(t | 1);
                t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
                ((t ^ (t >> 14)) as f64) / 4294967296.0
            }
            None => {
                let mut b = [0u8; 8];
                let _ = getrandom_bytes(&mut b);
                (u64::from_le_bytes(b) >> 11) as f64 / (1u64 << 53) as f64
            }
        }
    }
}

fn getrandom_bytes(b: &mut [u8]) -> std::io::Result<()> {
    // Mock data needs no cryptographic randomness: mix the clock and a counter.
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0x9e3779b97f4a7c15);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut x = nanos ^ SEQ.fetch_add(0x9e3779b97f4a7c15, Ordering::Relaxed);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    b.copy_from_slice(&x.to_le_bytes()[..b.len()]);
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    None,
    Balance,
    Credits,
    Spend,
    Both,
}

struct T {
    id: &'static str,
    provider: &'static str,
    account: Option<&'static str>,
    display: &'static str,
    label: &'static str,
    tier: &'static str,
    hours: f64,
    limit: &'static str,
    floor: f64,
    ceil: f64,
    drift: f64,
    mode: Mode,
    start: f64,
}

#[allow(clippy::too_many_arguments)]
const fn t(id: &'static str, provider: &'static str, account: Option<&'static str>, display: &'static str, label: &'static str, tier: &'static str, hours: f64, limit: &'static str, floor: f64, ceil: f64, drift: f64, mode: Mode, start: f64) -> T {
    T { id, provider, account, display, label, tier, hours, limit, floor, ceil, drift, mode, start }
}

const RW: &str = "rolling_window";
const PF: &str = "periodic_fixed";
const MT: &str = "metered";
const N: Mode = Mode::None;

const TEMPLATES: &[T] = &[
    t("claude-5h", "anthropic", None, "Claude · 5-hour session", "5h session", RW, 5.0, "Pro plan", 5.0, 25.0, 0.8, N, 0.0),
    t("claude-weekly", "anthropic", None, "Claude · Weekly (all models)", "Weekly", PF, 168.0, "Pro plan", 10.0, 30.0, 0.06, N, 0.0),
    t("claude-backup", "anthropic", None, "Claude · Usage credits (backup)", "backup balance", MT, 0.0, "$25.00 monthly cap", 0.0, 0.0, 0.0, Mode::Balance, 12.5),
    t("chatgpt-5h", "openai", None, "ChatGPT Plus · 5-hour session", "5h session", RW, 5.0, "Plus plan", 1.0, 20.0, 0.9, N, 0.0),
    t("chatgpt-weekly", "openai", None, "ChatGPT Plus · Weekly", "Weekly", PF, 168.0, "Plus plan", 5.0, 25.0, 0.07, N, 0.0),
    t("chatgpt-backup", "openai", None, "ChatGPT · Credits (backup)", "backup balance", MT, 0.0, "extra usage credits", 0.0, 0.0, 0.0, Mode::Credits, 250.0),
    t("gemini-a-pro", "gemini", Some("you@example.com"), "Gemini · Gemini 2.5 Pro", "Gemini 2.5 Pro", RW, 24.0, "Gemini Code Assist · mock", 20.0, 55.0, 0.4, N, 0.0),
    t("gemini-a-flash", "gemini", Some("you@example.com"), "Gemini · Gemini 2.5 Flash", "Gemini 2.5 Flash", RW, 24.0, "Gemini Code Assist · mock", 10.0, 40.0, 0.3, N, 0.0),
    t("gemini-b-pro", "gemini", Some("second@example.com"), "Gemini · Gemini 2.5 Pro", "Gemini 2.5 Pro", RW, 24.0, "Gemini Code Assist · mock", 25.0, 60.0, 0.35, N, 0.0),
    t("gemini-b-flash", "gemini", Some("second@example.com"), "Gemini · Gemini 2.5 Flash", "Gemini 2.5 Flash", RW, 24.0, "Gemini Code Assist · mock", 15.0, 45.0, 0.25, N, 0.0),
    t("kimi-5h", "moonshot", None, "Moonshot · 5-hour session", "5h session", RW, 5.0, "Code Plan", 5.0, 30.0, 0.7, N, 0.0),
    t("kimi-weekly", "moonshot", None, "Moonshot · Weekly", "Weekly", PF, 168.0, "Code Plan", 8.0, 25.0, 0.05, N, 0.0),
    t("kimi-monthly", "moonshot", None, "Moonshot · Monthly", "Monthly", PF, 720.0, "Code Plan", 5.0, 20.0, 0.01, N, 0.0),
    t("kimi-backup", "moonshot", None, "Moonshot · Booster wallet (backup)", "backup balance", MT, 0.0, "$10.00 reserved · $5.13 used 2026-10", 0.0, 0.0, 0.0, Mode::Balance, 4.87),
    t("minimax-5h", "minimax", None, "MiniMax · 5-hour session", "5h session", RW, 5.0, "coding plan", 5.0, 30.0, 0.6, N, 0.0),
    t("minimax-weekly", "minimax", None, "MiniMax · Weekly", "Weekly", PF, 168.0, "coding plan", 10.0, 30.0, 0.04, N, 0.0),
    t("qwen-5h", "qwen", None, "Qwen · ModelStudio Token Plan", "token plan", RW, 5.0, "ModelStudio Token Plan", 4.0, 28.0, 0.55, N, 0.0),
    t("deepseek-balance", "deepseek", None, "DeepSeek · Metered balance", "metered balance", MT, 0.0, "Pay-as-you-go · prepaid", 0.0, 0.0, 0.0, Mode::Balance, 20.8),
    t("deepinfra-spend", "deepinfra", None, "DeepInfra · Metered (month to date)", "balance & spend", MT, 0.0, "Pay-as-you-go · month to date", 0.0, 0.0, 0.0, Mode::Both, 15.5),
];

fn js_round(x: f64) -> f64 {
    crate::base::js_round(x)
}
fn clamp(n: f64) -> f64 {
    n.min(100.0).max(0.0)
}

/// `secondsUntilSundayUtc`.
fn until_sunday(now: i64) -> f64 {
    let ts = jiff::Timestamp::from_millisecond(now).unwrap();
    let z = ts.to_zoned(jiff::tz::TimeZone::UTC);
    let dow = z.weekday().to_sunday_zero_offset() as i64;
    let days = (7 - dow) % 7;
    let days = if days == 0 { 7 } else { days };
    let next = z.date().checked_add(jiff::Span::new().days(days)).unwrap().to_zoned(jiff::tz::TimeZone::UTC).unwrap().timestamp().as_millisecond();
    (((next - now) as f64) / 1000.0).floor().max(0.0)
}

/// `secondsUntilMonthUtc`.
fn until_month(now: i64) -> f64 {
    let z = jiff::Timestamp::from_millisecond(now).unwrap().to_zoned(jiff::tz::TimeZone::UTC);
    let (y, m) = if z.month() == 12 { (z.year() + 1, 1) } else { (z.year(), z.month() + 1) };
    let next = jiff::civil::date(y, m, 1).to_zoned(jiff::tz::TimeZone::UTC).unwrap().timestamp().as_millisecond();
    (((next - now) as f64) / 1000.0).floor().max(0.0)
}

fn next_window(t: &T, now: i64) -> f64 {
    if t.tier == PF {
        return if t.hours > 168.0 { until_month(now) } else { until_sunday(now) };
    }
    t.hours * 3600.0
}

fn scenario(p: &str) -> &'static str {
    match p {
        "anthropic" | "moonshot" => "cooldown",
        "openai" => "backup",
        _ => "active",
    }
}

#[derive(Default, Clone, Copy)]
struct St {
    used: f64,
    reset: f64,
    balance: Option<f64>,
    credits: Option<f64>,
    spend: Option<f64>,
}

struct Gen<'a> {
    rng: &'a mut Rng,
    levels: HashMap<String, f64>,
    now: i64,
}

impl Gen<'_> {
    fn level(&mut self, t: &T) -> f64 {
        let key = format!("{}\u{0}{}", t.provider, t.account.unwrap_or(""));
        if let Some(l) = self.levels.get(&key) {
            return *l;
        }
        let s = scenario(t.provider);
        let l = if s == "cooldown" || s == "backup" { 97.0 + self.rng.next() * 3.0 } else { 20.0 + self.rng.next() * 60.0 };
        self.levels.insert(key, l);
        l
    }

    fn fresh(&mut self, t: &T) -> (f64, f64) {
        if t.tier == PF {
            return (self.level(t), next_window(t, self.now));
        }
        if t.tier == RW {
            let level = self.level(t);
            let s = scenario(t.provider);
            let hot = s == "cooldown" || s == "backup";
            let win = t.hours * 3600.0;
            let elapsed = if hot { 0.7 + self.rng.next() * 0.28 } else { self.rng.next() };
            let remaining = js_round(win * (1.0 - elapsed));
            let used = if hot { clamp(level * (0.85 + self.rng.next() * 0.14)) } else { clamp(level.min(elapsed * 100.0 + (self.rng.next() * 30.0 - 15.0))) };
            return (used, remaining);
        }
        (0.0, 0.0)
    }

    fn tick(&mut self, t: &T, prev: Option<St>) -> St {
        let Some(prev) = prev else {
            let (used, reset) = if t.tier == MT { (0.0, 0.0) } else { self.fresh(t) };
            return St {
                used,
                reset,
                balance: matches!(t.mode, Mode::Balance | Mode::Both).then_some(t.start),
                credits: (t.mode == Mode::Credits).then_some(t.start),
                spend: match t.mode {
                    Mode::Spend => Some(t.start),
                    Mode::Both => Some(0.05),
                    _ => None,
                },
            };
        };
        if t.tier == MT {
            return match t.mode {
                Mode::Both => {
                    let cost = 0.0008 + self.rng.next() * 0.0015;
                    St { balance: Some((prev.balance.unwrap_or(15.5) - cost).max(0.0)), spend: Some(js_round((prev.spend.unwrap_or(0.05) + cost) * 1000.0) / 1000.0), ..Default::default() }
                }
                Mode::Credits => {
                    let cost = 0.05 + self.rng.next() * 0.2;
                    St { credits: Some((js_round((prev.credits.unwrap_or(250.0) - cost) * 100.0) / 100.0).max(0.0)), ..Default::default() }
                }
                Mode::Spend => St { spend: Some(js_round((prev.spend.unwrap_or(0.0) + 0.004 + self.rng.next() * 0.01) * 1000.0) / 1000.0), ..Default::default() },
                _ => {
                    let cost = 0.0008 + self.rng.next() * 0.0015;
                    St { balance: Some((prev.balance.unwrap_or(0.0) - cost).max(0.0)), ..Default::default() }
                }
            };
        }
        let mut used = clamp(prev.used + t.drift * (0.7 + self.rng.next() * 0.6));
        let mut reset = prev.reset - 60.0;
        if reset <= 0.0 {
            used = t.floor + self.rng.next() * (t.ceil - t.floor);
            reset = next_window(t, self.now);
        }
        if used >= 99.5 {
            used = 99.9;
        }
        St { used, reset: reset.max(0.0), ..Default::default() }
    }
}

fn opt(m: &mut Map<String, Value>, k: &str, v: Option<Value>) {
    if let Some(v) = v {
        m.insert(k.into(), v);
    }
}

fn num(f: f64) -> Value {
    crate::base::num(f)
}

/// `generateMockState(OUTPUT_PATH)`.
pub fn generate(ctx: &Ctx, out: &Path, rng: &mut Rng) -> Value {
    let prev: Option<Value> = std::fs::read_to_string(out).ok().and_then(|t| llmquota_core::jsparse::parse(&t).ok());
    let prev_by: HashMap<String, Value> = prev
        .as_ref()
        .and_then(|p| p.get("buckets"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| b.get("model_id").and_then(Value::as_str).map(|id| (id.to_string(), b.clone())))
        .collect();
    let now = ctx.now_ms();
    let now_iso = iso(now);
    let reg = load_registry(&ctx.root, &ctx.data);
    let shown: Vec<&str> = reg.cards.iter().filter(|c| c.shown).map(|c| c.id.as_str()).collect();
    let mut gen = Gen { rng, levels: HashMap::new(), now };
    let mut buckets: Vec<Value> = Vec::new();
    for t in TEMPLATES.iter().filter(|t| shown.contains(&t.provider)) {
        let prev_state = prev_by.get(t.id).map(|pb| {
            let c = &pb["capacity"];
            St {
                used: c["used_pct"].as_f64().unwrap_or(f64::NAN),
                reset: c["reset_in_seconds"].as_f64().unwrap_or(f64::NAN),
                balance: c["balance_usd"].as_f64(),
                credits: c["balance_credits"].as_f64(),
                spend: c["spend_usd"].as_f64(),
            }
        });
        let next = gen.tick(t, prev_state);
        let reset = js_round(next.reset);
        let mut cap = Map::new();
        cap.insert("used_pct".into(), num(js_round(next.used * 10.0) / 10.0));
        cap.insert("reset_in_seconds".into(), num(reset));
        cap.insert("limit_window_hours".into(), num(t.hours));
        cap.insert("resets_at".into(), json!(iso(now + (reset * 1000.0) as i64)));
        opt(&mut cap, "balance_usd", next.balance.map(|b| num(js_round(b * 10000.0) / 10000.0)));
        opt(&mut cap, "balance_credits", next.credits.map(|b| num(js_round(b * 100.0) / 100.0)));
        opt(&mut cap, "spend_usd", next.spend.map(|b| num(js_round(b * 10000.0) / 10000.0)));
        if t.mode == Mode::Spend {
            let z = jiff::Timestamp::from_millisecond(now).unwrap().to_zoned(jiff::tz::TimeZone::UTC);
            cap.insert("spend_period_label".into(), json!(format!("{}.{:02}", z.year(), z.month())));
        }
        cap.insert("limit_label".into(), json!(t.limit));
        if t.tier == MT {
            cap.insert("backup_enabled".into(), json!(scenario(t.provider) != "cooldown"));
        }
        let mut b = Map::new();
        b.insert("model_id".into(), json!(t.id));
        b.insert("provider".into(), json!(t.provider));
        opt(&mut b, "account", t.account.map(|a| json!(a)));
        b.insert("display_name".into(), json!(t.display));
        b.insert("window_label".into(), json!(t.label));
        b.insert("tier_type".into(), json!(t.tier));
        b.insert("capacity".into(), Value::Object(cap));
        b.insert("last_updated".into(), json!(now_iso));
        b.insert("notes".into(), json!("Mock generator"));
        if t.id == "chatgpt-5h" {
            let credits: Vec<Value> = [3i64, 10, 18]
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    json!({
                        "id": format!("mock-reset-{i}"),
                        "title": "Full reset (Weekly + 5 hr)",
                        "description": "Mock banked rate-limit reset.",
                        "status": "available",
                        "granted_at": iso(now - (30 - d) * 86_400_000),
                        "expires_at": iso(now + d * 86_400_000),
                    })
                })
                .collect();
            b.insert("reset_credits".into(), Value::Array(credits));
        }
        buckets.push(enrich(Value::Object(b)));
    }
    let templated: Vec<String> = buckets.iter().filter_map(|b| b["provider"].as_str().map(str::to_string)).collect();
    for card in reg.cards.iter().filter(|c| c.shown && !templated.contains(&c.id)) {
        for raw in synthesize_unavailable(ctx, card, "mock mode - no mock template for this card") {
            buckets.push(enrich(raw));
        }
    }
    let gated = gate_blocked_plan_windows(buckets, |p| reg.find(p).map(|c| &c.value));
    let models = provider_models(&reg, gen.rng, now);
    let mut state = Map::new();
    state.insert("schema_version".into(), json!(1));
    state.insert("generated_at".into(), json!(now_iso));
    state.insert("source".into(), json!("mock"));
    state.insert("buckets".into(), Value::Array(gated));
    state.insert("provider_models".into(), Value::Array(models));
    state.insert("usage_pulse".into(), pulse(now));
    Value::Object(state)
}

fn tally(rng: &mut Rng, base: f64) -> Value {
    let mut jitter = |r: f64| js_round(base * r * (0.6 + rng.next() * 0.8));
    let input = jitter(0.35);
    let output = jitter(0.05);
    let cache_read = jitter(0.55);
    let cache_write = jitter(0.05);
    let requests = 3.0 + (rng.next() * 40.0).floor();
    json!({
        "input": num(input), "output": num(output), "cache_read": num(cache_read), "cache_write": num(cache_write),
        "total": num(input + output + cache_read + cache_write), "requests": num(requests),
    })
}

struct MockModels {
    provider: &'static str,
    catalog: &'static [&'static str],
    usage: &'static [(&'static str, f64)],
    catalog_source: &'static str,
    usage_source: &'static str,
    monthly: bool,
}

const MOCK_MODELS: &[MockModels] = &[
    MockModels { provider: "anthropic", catalog: &["claude-opus-5", "claude-sonnet-5", "claude-haiku-4-6", "claude-fable-5"], usage: &[("claude-opus-5", 480_000.0), ("claude-sonnet-5", 260_000.0)], catalog_source: "observed", usage_source: "local CLI logs", monthly: false },
    MockModels { provider: "openai", catalog: &["gpt-6-astra", "gpt-5.3-codex", "gpt-5.6-luna"], usage: &[("gpt-6-astra", 180_000.0)], catalog_source: "observed", usage_source: "local CLI logs", monthly: false },
    MockModels { provider: "moonshot", catalog: &["k3", "k3-256k", "kimi-for-coding", "kimi-for-coding-highspeed"], usage: &[("k3", 320_000.0), ("kimi-for-coding", 90_000.0)], catalog_source: "provider_api", usage_source: "local CLI logs", monthly: false },
    MockModels { provider: "minimax", catalog: &["MiniMax-M3", "MiniMax-M2.7", "MiniMax-M2.7-highspeed", "MiniMax-M2.5"], usage: &[("MiniMax-M2.7", 40_000.0)], catalog_source: "provider_api", usage_source: "local CLI logs", monthly: false },
    MockModels { provider: "deepinfra", catalog: &["moonshotai/Kimi-K3", "deepseek-ai/DeepSeek-V4", "meta-llama/Llama-3.3-70B-Instruct"], usage: &[], catalog_source: "provider_api", usage_source: "DeepInfra billing API (monthly)", monthly: true },
    MockModels { provider: "deepseek", catalog: &["deepseek-flash", "deepseek-v4-pro"], usage: &[("deepseek-v4-pro", 30_000.0)], catalog_source: "provider_api", usage_source: "local CLI logs", monthly: false },
    MockModels {
        provider: "qwen",
        catalog: &["qwen3.6-plus", "qwen3.7-max", "qwen3.6-flash", "deepseek-v4-pro", "kimi-k2.5", "glm-5.1", "MiniMax-M2.5"],
        usage: &[("qwen3.6-plus", 700_000.0), ("MiniMax-M2.7", 120_000.0), ("deepseek-v4-pro", 60_000.0)],
        catalog_source: "local_config",
        usage_source: "local CLI logs",
        monthly: false,
    },
];

/// `generateMockProviderModels`.
fn provider_models(reg: &llmquota_core::cards::Registry, rng: &mut Rng, now: i64) -> Vec<Value> {
    reg.cards
        .iter()
        .filter(|c| c.shown)
        .map(|c| {
            let spec = MOCK_MODELS.iter().find(|m| m.provider == c.id);
            let catalog: Vec<&str> = spec.map(|s| s.catalog.to_vec()).unwrap_or_default();
            let usage: Vec<Value> = spec
                .map(|s| s.usage)
                .unwrap_or(&[])
                .iter()
                .map(|(model, scale)| {
                    let h1 = tally(rng, *scale);
                    let h5 = tally(rng, scale * 3.0);
                    let h24 = tally(rng, scale * 9.0);
                    json!({ "model": model, "windows": { "h1": h1, "h5": h5, "h24": h24 }, "last_seen": iso(now), "in_catalog": catalog.contains(model) })
                })
                .collect();
            let mut m = Map::new();
            m.insert("provider".into(), json!(c.id));
            m.insert("catalog".into(), json!(catalog));
            m.insert("catalog_source".into(), json!(spec.map(|s| s.catalog_source).unwrap_or("unavailable")));
            m.insert("usage".into(), Value::Array(usage));
            m.insert("usage_source".into(), json!(spec.map(|s| s.usage_source).unwrap_or("none")));
            if spec.is_some_and(|s| s.monthly) {
                m.insert(
                    "monthly".into(),
                    json!({
                        "period": "MOCK",
                        "total_tokens": 24_000_000,
                        "models": [
                            { "model": "moonshotai/Kimi-K3", "tokens": 18_000_000, "cost_usd": 4.24 },
                            { "model": "deepseek-ai/DeepSeek-V4", "tokens": 6_000_000, "cost_usd": 1.11 },
                        ],
                    }),
                );
            }
            m.insert("note".into(), json!(if spec.is_some() { "Mock generator" } else { "no catalog and no local usage in the last 24h" }));
            Value::Object(m)
        })
        .collect()
}

struct Range(&'static [f64], f64, f64);
struct Profile {
    provider: &'static str,
    models: &'static [(&'static str, f64)],
    ranges: [Range; 4],
}

const PROFILES: &[Profile] = &[
    Profile { provider: "anthropic", models: &[("claude-opus-5", 0.68), ("claude-sonnet-5", 0.32)], ranges: [Range(&[0.14], 120.0, 0.1), Range(&[0.12, 0.34, 0.56], 110.0, 0.07), Range(&[0.2, 0.45, 0.66, 0.82], 180.0, 0.05), Range(&[0.15, 0.3, 0.5, 0.68, 0.82], 220.0, 0.035)] },
    Profile { provider: "openai", models: &[("gpt-6-astra", 1.0)], ranges: [Range(&[0.5, 0.82], 95.0, 0.08), Range(&[0.3, 0.55, 0.86], 100.0, 0.055), Range(&[0.15, 0.35, 0.55, 0.74, 0.9], 140.0, 0.045), Range(&[0.1, 0.3, 0.45, 0.62, 0.78, 0.9], 190.0, 0.03)] },
    Profile { provider: "moonshot", models: &[("k3", 1.0)], ranges: [Range(&[0.05], 70.0, 0.06), Range(&[0.08, 0.22], 75.0, 0.05), Range(&[0.1, 0.22, 0.35], 130.0, 0.04), Range(&[0.12, 0.25, 0.38, 0.55], 170.0, 0.03)] },
    Profile { provider: "gemini", models: &[("gemini-2.5-pro", 0.6), ("gemini-2.5-flash", 0.4)], ranges: [Range(&[0.32, 0.62], 48.0, 0.085), Range(&[0.2, 0.5, 0.78], 42.0, 0.07), Range(&[0.24, 0.46, 0.62, 0.84], 55.0, 0.05), Range(&[0.18, 0.36, 0.52, 0.7, 0.88], 80.0, 0.035)] },
    Profile { provider: "deepseek", models: &[("deepseek-v4-pro", 1.0)], ranges: [Range(&[0.72], 15.0, 0.06), Range(&[0.42, 0.74], 12.0, 0.055), Range(&[0.3, 0.64], 14.0, 0.045), Range(&[0.15, 0.4, 0.6, 0.82], 20.0, 0.03)] },
    Profile { provider: "deepinfra", models: &[("moonshotai/Kimi-K3", 0.7), ("deepseek-ai/DeepSeek-V4", 0.3)], ranges: [Range(&[], 0.0, 0.05), Range(&[0.3], 10.0, 0.05), Range(&[0.3, 0.72], 16.0, 0.045), Range(&[0.2, 0.55, 0.8], 30.0, 0.03)] },
];

/// (range_ms, bucket_ms, buckets) — `PULSE_RANGES`.
const RANGES: [(i64, i64, i64); 4] = [(PULSE_BUCKET_MS * PULSE_BUCKETS, PULSE_BUCKET_MS, PULSE_BUCKETS), (3_600_000, 60_000, 60), (28_800_000, 480_000, 60), (86_400_000, 1_440_000, 60)];

fn pulse_models(p: &Profile, r: &Range, buckets: i64, bucket_ms: i64, seed: f64) -> Vec<Value> {
    let sec = bucket_ms as f64 / 1000.0;
    p.models
        .iter()
        .enumerate()
        .map(|(mi, (id, share))| {
            let (mut cached, mut output, mut uncached) = (vec![], vec![], vec![]);
            for i in 0..buckets {
                let t = if buckets > 1 { (i as f64 + 0.5) / buckets as f64 } else { 0.5 };
                let mut act = 0.0;
                for c in r.0 {
                    let x = (t - c) / r.2;
                    act += (-(x * x)).exp();
                }
                let jitter = 0.55 + 0.45 * (seed * 3.1 + i as f64 * 2.3 + mi as f64 * 1.7).sin().abs();
                let rate = act * jitter * r.1 * share;
                cached.push(num(js_round(rate * sec * 0.82)));
                uncached.push(num(js_round(rate * sec * 0.1)));
                output.push(num(js_round(rate * sec * 0.08)));
            }
            json!({ "model": id, "cached": cached, "output": output, "uncached": uncached })
        })
        .collect()
}

/// `generateMockPulse`.
fn pulse(now: i64) -> Value {
    let base = RANGES[0];
    let end = (now.div_euclid(base.1) + 1) * base.1;
    let providers: Vec<Value> = PROFILES
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let bursts = p.ranges[0].0;
            let last = match bursts.last() {
                None => now - 3 * 3_600_000,
                Some(b) => now - js_round((1.0 - b) * base.0 as f64) as i64,
            };
            let views: Vec<Value> = RANGES[1..]
                .iter()
                .enumerate()
                .map(|(ri, (range, bms, n))| {
                    json!({ "range_ms": range, "bucket_ms": bms, "end_ms": (now.div_euclid(*bms) + 1) * bms, "models": pulse_models(p, &p.ranges[ri + 1], *n, *bms, (idx + 1) as f64) })
                })
                .collect();
            json!({ "provider": p.provider, "end_ms": end, "last_activity_ms": last, "models": pulse_models(p, &p.ranges[0], base.2, base.1, (idx + 1) as f64), "views": views })
        })
        .collect();
    json!({ "bucket_ms": base.1, "buckets": base.2, "providers": providers })
}

