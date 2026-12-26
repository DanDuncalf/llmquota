//! The incremental local-transcript reader. Port of `UsageTracker` and the
//! record parsers in src/scraper/usage/local-usage.ts. The pulse snapshot
//! (`snapshot`/`buildUsagePulse`) arrives with the daemon's pulse scheduler (M6);
//! `last_seen` is already kept for it.

use super::local::{model_key, LocalUsage, UsageEvent};
use crate::ctx::Ctx;
use jiff::civil::date;
use jiff::tz::TimeZone;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const PULSE_BUCKET_MS: i64 = 15_000;
const PULSE_RETENTION_MS: f64 = 24.0 * 3_600_000.0 + 1_440_000.0;
const DISCOVERY_PRUNE_MS: f64 = 6.0 * 3_600_000.0;

/// `attributeProvider`.
pub fn attribute_provider(model: &str, hint: &str) -> String {
    let m = model.to_lowercase();
    let codex_head = m.starts_with("gpt") || m.starts_with("codex") || (m.len() >= 2 && m.as_bytes()[0] == b'o' && (b'1'..=b'4').contains(&m.as_bytes()[1]));
    let m2 = m.strip_prefix("m2").is_some_and(|r| r.starts_with('.') || r.starts_with('-'));
    let p = if m.starts_with("claude") {
        "anthropic"
    } else if codex_head || m.contains("codex") {
        "openai"
    } else if m.starts_with("kimi") || m.contains("moonshot") {
        "moonshot"
    } else if m.starts_with("minimax") || m.starts_with("abab") || m2 {
        "minimax"
    } else if m.starts_with("deepseek") {
        "deepseek"
    } else if m.starts_with("qwen") {
        "qwen"
    } else if m.contains('/') {
        let tail = model_key(&m);
        if tail.starts_with("kimi") || tail.contains("moonshot") {
            "moonshot"
        } else if tail.starts_with("qwen") {
            "qwen"
        } else if tail.starts_with("deepseek") {
            "deepseek"
        } else if tail.starts_with("minimax") {
            "minimax"
        } else {
            "deepinfra"
        }
    } else {
        hint
    };
    p.to_string()
}

/// `RawTokenRecord`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Raw {
    pub ts: f64,
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub model: Option<String>,
    pub id: Option<String>,
}

fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).filter(|f| f.is_finite()).unwrap_or(0.0)
}
fn s(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|x| !x.is_empty())
}
/// `obj(v)`: any object or array (JS `typeof v === 'object'`).
fn obj(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.is_object() || x.is_array())
}
fn get<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    obj(v).and_then(|o| o.get(k))
}
fn date_ms(v: Option<&Value>) -> Option<f64> {
    llmquota_core::text::parse_ms(s(v).unwrap_or("")).map(|m| m as f64)
}

pub fn parse_claude(o: &Value) -> Option<Raw> {
    if o.get("type").and_then(Value::as_str) != Some("assistant") {
        return None;
    }
    let msg = obj(o.get("message"))?;
    let usage = obj(msg.get("usage"))?;
    Some(Raw {
        ts: date_ms(o.get("timestamp"))?,
        input: num(usage.get("input_tokens")),
        output: num(usage.get("output_tokens")),
        cache_read: num(usage.get("cache_read_input_tokens")),
        cache_write: num(usage.get("cache_creation_input_tokens")),
        id: s(msg.get("id")).map(str::to_string),
        model: None,
    })
}

fn parse_codex(o: &Value) -> Option<Raw> {
    if o.get("type").and_then(Value::as_str) != Some("event_msg") {
        return None;
    }
    let payload = obj(o.get("payload"))?;
    if payload.get("type").and_then(Value::as_str) != Some("token_count") {
        return None;
    }
    let last = obj(get(payload.get("info"), "last_token_usage"))?;
    let ts = date_ms(o.get("timestamp"))?;
    let cached = num(last.get("cached_input_tokens"));
    Some(Raw {
        ts,
        input: (num(last.get("input_tokens")) - cached).max(0.0),
        output: num(last.get("output_tokens")) + num(last.get("reasoning_output_tokens")),
        cache_read: cached,
        cache_write: num(last.get("cache_write_input_tokens")),
        ..Default::default()
    })
}

fn parse_kimi(o: &Value) -> Option<Raw> {
    if o.get("type").and_then(Value::as_str) == Some("usage.record") {
        let usage = obj(o.get("usage"));
        let ts = num(o.get("time"));
        let usage = usage?;
        if ts == 0.0 {
            return None;
        }
        return Some(Raw {
            ts,
            input: num(usage.get("inputOther")),
            output: num(usage.get("output")),
            cache_read: num(usage.get("inputCacheRead")),
            cache_write: num(usage.get("inputCacheCreation")),
            model: s(o.get("model")).map(str::to_string),
            id: None,
        });
    }
    let msg = obj(o.get("message"))?;
    if msg.get("type").and_then(Value::as_str) != Some("StatusUpdate") {
        return None;
    }
    let usage = obj(get(msg.get("payload"), "token_usage"))?;
    let raw_ts = match o.get("timestamp") {
        Some(Value::Number(n)) => n.as_f64()?,
        other => date_ms(other)?,
    };
    if !raw_ts.is_finite() {
        return None;
    }
    Some(Raw {
        ts: if raw_ts < 1e11 { raw_ts * 1000.0 } else { raw_ts },
        input: num(usage.get("input_other")),
        output: num(usage.get("output")),
        cache_read: num(usage.get("input_cache_read")),
        cache_write: num(usage.get("input_cache_creation")),
        ..Default::default()
    })
}

fn parse_qwen(o: &Value) -> Option<Raw> {
    if o.get("type").and_then(Value::as_str) != Some("assistant") {
        return None;
    }
    let um = obj(o.get("usageMetadata"))?;
    let ts = date_ms(o.get("timestamp"))?;
    let cached = num(um.get("cachedContentTokenCount"));
    Some(Raw {
        ts,
        input: (num(um.get("promptTokenCount")) - cached).max(0.0),
        output: num(um.get("candidatesTokenCount")) + num(um.get("thoughtsTokenCount")),
        cache_read: cached,
        ..Default::default()
    })
}

pub fn parse_agy(o: &Value) -> Option<Raw> {
    if o.get("type").and_then(Value::as_str) != Some("PLANNER_RESPONSE") {
        return None;
    }
    let ts = date_ms(o.get("created_at"))?;
    let (input, cached, output) = (num(o.get("input_tokens")), num(o.get("cache_read_tokens")), num(o.get("output_tokens")));
    if input + cached + output <= 0.0 {
        return None;
    }
    Some(Raw { ts, input, output, cache_read: cached, ..Default::default() })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Src {
    Claude,
    Codex,
    Kimi,
    Qwen,
    Agy,
}

impl Src {
    const ALL: [Src; 5] = [Src::Claude, Src::Codex, Src::Kimi, Src::Qwen, Src::Agy];
    fn name(self) -> &'static str {
        match self {
            Src::Claude => "claude",
            Src::Codex => "codex",
            Src::Kimi => "kimi",
            Src::Qwen => "qwen",
            Src::Agy => "agy",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Src::Claude => "anthropic",
            Src::Codex => "openai",
            Src::Kimi => "moonshot",
            Src::Qwen => "qwen",
            Src::Agy => "gemini",
        }
    }
    fn roots(self, home: &Path) -> Vec<PathBuf> {
        match self {
            Src::Claude => vec![home.join(".claude").join("projects")],
            Src::Codex => vec![home.join(".codex").join("sessions")],
            Src::Kimi => vec![home.join(".kimi").join("sessions"), home.join(".kimi-code").join("sessions")],
            Src::Qwen => vec![home.join(".qwen").join("projects")],
            Src::Agy => vec![home.join(".gemini")],
        }
    }
    fn matches(self, name: &str) -> bool {
        match self {
            Src::Kimi => name == "wire.jsonl",
            Src::Agy => name == "transcript.jsonl",
            _ => name.ends_with(".jsonl"),
        }
    }
    fn parse(self, o: &Value) -> Option<Raw> {
        match self {
            Src::Claude => parse_claude(o),
            Src::Codex => parse_codex(o),
            Src::Kimi => parse_kimi(o),
            Src::Qwen => parse_qwen(o),
            Src::Agy => parse_agy(o),
        }
    }
    fn fallback_model(self) -> &'static str {
        match self {
            Src::Codex => "codex",
            Src::Agy => "gemini",
            _ => "",
        }
    }
}

/// `listAgyTranscripts`.
fn list_agy(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for app in ["antigravity-cli", "antigravity", "antigravity-ide"] {
        let Ok(rd) = std::fs::read_dir(root.join(app).join("brain")) else { continue };
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let f = e.path().join(".system_generated").join("logs").join("transcript.jsonl");
            if f.exists() {
                out.push(f);
            }
        }
    }
    out
}

fn mtime_ms(m: &std::fs::Metadata) -> f64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
fn birth_ms(p: &Path) -> f64 {
    std::fs::metadata(p).ok().and_then(|m| m.created().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// `new Date(y, mo - 1, d, h, mi, s, ms).getTime()` in the system time zone.
fn local_ms(y: i16, mo: i8, d: i8, h: i8, mi: i8, s: i8, ms: i32) -> Option<f64> {
    let dt = date(y, mo, d).at(h, mi, s, ms * 1_000_000);
    dt.to_zoned(TimeZone::system()).ok().map(|z| z.timestamp().as_millisecond() as f64)
}

/// `collectAgyConversationAccounts`.
pub fn collect_agy_accounts(text: &str, year: i16, into: &mut HashMap<String, (String, f64)>) {
    let line_re = regex_lite::Regex::new(r"^[IWEF](\d{2})(\d{2})\s+(\d{2}):(\d{2}):(\d{2})\.(\d+)").unwrap();
    let auth_re = regex_lite::Regex::new(r"applyAuthResult: email=([^,\s]+)").unwrap();
    let conv_re = regex_lite::Regex::new(r"(?i)(?:Created conversation|Streaming conversation|Starting conversation update stream for)\s+([0-9a-f-]{36})\b").unwrap();
    let mut email: Option<String> = None;
    for line in text.split('\n') {
        let Some(m) = line_re.captures(line) else { continue };
        let n = |i: usize| m[i].parse::<i32>().unwrap_or(0);
        let frac: String = format!("{:0<3}", &m[6]).chars().take(3).collect();
        let Some(ts) = local_ms(year, n(1) as i8, n(2) as i8, n(3) as i8, n(4) as i8, n(5) as i8, frac.parse().unwrap_or(0)) else { continue };
        if let Some(a) = auth_re.captures(line) {
            email = Some(a[1].to_lowercase());
            continue;
        }
        let Some(em) = &email else { continue };
        let Some(c) = conv_re.captures(line) else { continue };
        let id = c[1].to_lowercase();
        if into.get(&id).is_none_or(|(_, t)| ts < *t) {
            into.insert(id, (em.clone(), ts));
        }
    }
}

#[derive(Clone)]
struct Tracked {
    ev: UsageEvent,
    file: PathBuf,
    msg_id: Option<String>,
}

/// `UsageTracker`.
#[derive(Default)]
pub struct Tracker {
    offsets: Vec<(PathBuf, u64)>,
    file_sources: HashMap<PathBuf, Src>,
    file_model: HashMap<PathBuf, String>,
    events: Vec<Tracked>,
    seen_ids: HashSet<String>,
    initialized: bool,
    scanned: Vec<String>,
    missing: Vec<String>,
    source_latest: BTreeMap<String, f64>,
    source_files: BTreeMap<String, i64>,
    kimi_models: HashMap<PathBuf, (String, String)>,
    kimi_log: Option<(f64, Vec<(f64, String, String)>)>,
    /// Latest activity per pulse key (provider, or provider NUL account).
    pub last_seen: HashMap<String, i64>,
    agy_accounts: Option<(std::time::Instant, HashMap<String, String>)>,
}

fn add_unique(v: &mut Vec<String>, s: &str) {
    if !v.iter().any(|x| x == s) {
        v.push(s.to_string());
    }
}

impl Tracker {
    pub fn new() -> Tracker {
        Tracker::default()
    }

    /// Seed `last_seen` from the previous snapshot's pulse entries.
    pub fn seeded(seed: &[(String, Option<String>, i64)]) -> Tracker {
        let mut t = Tracker::default();
        for (p, a, ms) in seed {
            if *ms > 0 {
                t.last_seen.insert(pulse_key(p, a.as_deref()), *ms);
            }
        }
        t
    }

    fn offset(&self, f: &Path) -> Option<u64> {
        self.offsets.iter().find(|(p, _)| p == f).map(|(_, o)| *o)
    }
    fn set_offset(&mut self, f: &Path, o: u64) {
        match self.offsets.iter_mut().find(|(p, _)| p == f) {
            Some(e) => e.1 = o,
            None => self.offsets.push((f.to_path_buf(), o)),
        }
    }

    /// `poll`: the baseline walk on the first call, appended bytes after.
    pub fn poll(&mut self, ctx: &Ctx) {
        let now = ctx.now_ms() as f64;
        let max_read = ctx.num_env("USAGE_MAX_FILE_BYTES", 16.0 * 1024.0 * 1024.0);
        let cutoff = now - (ctx.num_env("USAGE_LOOKBACK_HOURS", 26.0) * 3_600_000.0).max(PULSE_RETENTION_MS);
        if !self.initialized {
            self.init(ctx, now, cutoff, max_read);
            self.initialized = true;
            return;
        }
        for src in Src::ALL {
            for root in src.roots(&ctx.home) {
                self.discover(src, &root, now - DISCOVERY_PRUNE_MS);
            }
        }
        for (file, prev) in self.offsets.clone() {
            let Some(&src) = self.file_sources.get(&file) else { continue };
            let Ok(st) = std::fs::metadata(&file) else {
                self.offsets.retain(|(p, _)| *p != file);
                self.file_sources.remove(&file);
                self.file_model.remove(&file);
                self.filter_events(|e| e.file != file);
                let n = self.source_files.entry(src.name().into()).or_insert(1);
                *n = (*n - 1).max(0);
                continue;
            };
            let mt = mtime_ms(&st);
            if mt > self.source_latest.get(src.name()).copied().unwrap_or(0.0) {
                self.source_latest.insert(src.name().into(), mt);
            }
            let size = st.len();
            if size == prev {
                continue;
            }
            if size < prev {
                self.filter_events(|e| e.file != file);
                self.read_append(ctx, &file, src, 0, size, false, cutoff, now);
                continue;
            }
            let start = if (size - prev) as f64 > max_read { (size as f64 - max_read).max(0.0) as u64 } else { prev };
            self.read_append(ctx, &file, src, start, size, start > prev, cutoff, now);
        }
        self.filter_events(|e| e.ev.ts as f64 >= cutoff);
    }

    fn filter_events(&mut self, keep: impl Fn(&Tracked) -> bool) {
        let before = self.events.len();
        self.events.retain(|e| keep(e));
        if self.events.len() != before {
            self.seen_ids = self.events.iter().filter_map(|e| e.msg_id.clone()).collect();
        }
    }

    /// `snapshot`: the pulse built from every retained event.
    pub fn snapshot(&self, now: i64) -> Value {
        let events: Vec<super::pulse::PulseEvent> = self
            .events
            .iter()
            .map(|e| super::pulse::PulseEvent {
                ts: e.ev.ts,
                provider: e.ev.provider.clone(),
                account: e.ev.account.clone(),
                model: e.ev.model.clone(),
                cached: e.ev.cache_read,
                output: e.ev.output,
                uncached: e.ev.input + e.ev.cache_write,
            })
            .collect();
        let mut last: Vec<(String, i64)> = self.last_seen.iter().map(|(k, v)| (k.clone(), *v)).collect();
        last.sort();
        super::pulse::build(&events, now, &last)
    }

    /// `localUsage`.
    pub fn local_usage(&self, now: i64) -> LocalUsage {
        let cutoff = now - 24 * 3_600_000;
        LocalUsage {
            events: self.events.iter().filter(|e| e.ev.ts >= cutoff).map(|e| e.ev.clone()).collect(),
            sources_scanned: self.scanned.clone(),
            sources_missing: self.missing.clone(),
            source_latest: self.source_latest.iter().map(|(k, v)| (k.clone(), *v as i64)).collect(),
            source_files: self.source_files.clone(),
        }
    }

    fn init(&mut self, ctx: &Ctx, now: f64, cutoff: f64, max_read: f64) {
        for src in Src::ALL {
            let mut scanned = false;
            let mut latest = self.source_latest.get(src.name()).copied().unwrap_or(0.0);
            let mut total = self.source_files.get(src.name()).copied().unwrap_or(0);
            for root in src.roots(&ctx.home) {
                if !root.exists() {
                    continue;
                }
                scanned = true;
                let files = if src == Src::Agy {
                    list_agy(&root)
                } else {
                    let mut v = Vec::new();
                    walk_all(src, &root, &mut v);
                    v
                };
                for file in files {
                    let Ok(st) = std::fs::metadata(&file) else { continue };
                    total += 1;
                    let mt = mtime_ms(&st);
                    if mt > latest {
                        latest = mt;
                    }
                    if self.offset(&file).is_some() {
                        continue;
                    }
                    self.file_sources.insert(file.clone(), src);
                    let size = st.len();
                    if size > 0 && mt >= cutoff {
                        let start = (size as f64 - max_read).max(0.0) as u64;
                        self.read_append(ctx, &file, src, start, size, start > 0, cutoff, now);
                    } else {
                        self.set_offset(&file, size);
                    }
                }
            }
            self.source_latest.insert(src.name().into(), latest);
            self.source_files.insert(src.name().into(), total);
            if scanned {
                add_unique(&mut self.scanned, src.name());
            } else {
                add_unique(&mut self.missing, src.name());
            }
        }
    }

    fn discover(&mut self, src: Src, root: &Path, dir_cutoff: f64) {
        if src == Src::Agy {
            if !root.exists() {
                return;
            }
            self.mark_scanned(src);
            for f in list_agy(root) {
                self.track_new(&f, src);
            }
            return;
        }
        let mut stack = vec![root.to_path_buf()];
        let mut saw_root = false;
        while let Some(dir) = stack.pop() {
            if src == Src::Kimi && dir != root {
                match std::fs::metadata(&dir) {
                    Ok(st) if mtime_ms(&st) < dir_cutoff => continue,
                    Ok(_) => {}
                    Err(_) => continue,
                }
            }
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            saw_root = true;
            for e in rd.flatten() {
                let Ok(ft) = e.file_type() else { continue };
                let p = e.path();
                if ft.is_dir() {
                    stack.push(p);
                } else if ft.is_file() && src.matches(&e.file_name().to_string_lossy()) && self.offset(&p).is_none() {
                    self.track_new(&p, src);
                }
            }
        }
        if saw_root {
            self.mark_scanned(src);
        }
    }

    fn mark_scanned(&mut self, src: Src) {
        if let Some(i) = self.missing.iter().position(|m| m == src.name()) {
            self.missing.remove(i);
            add_unique(&mut self.scanned, src.name());
        }
    }

    fn track_new(&mut self, file: &Path, src: Src) {
        if self.offset(file).is_some() {
            return;
        }
        let Ok(st) = std::fs::metadata(file) else { return };
        self.set_offset(file, 0);
        self.file_sources.insert(file.to_path_buf(), src);
        let mt = mtime_ms(&st);
        if mt > self.source_latest.get(src.name()).copied().unwrap_or(0.0) {
            self.source_latest.insert(src.name().into(), mt);
        }
        *self.source_files.entry(src.name().into()).or_insert(0) += 1;
    }

    #[allow(clippy::too_many_arguments)]
    fn read_append(&mut self, ctx: &Ctx, file: &Path, src: Src, start: u64, end: u64, skip_partial: bool, cutoff: f64, now: f64) {
        let Ok(buf) = read_range(file, start, end) else { return };
        if buf.is_empty() {
            self.set_offset(file, start);
            return;
        }
        let mut from = 0;
        if skip_partial {
            match buf.iter().position(|b| *b == b'\n') {
                Some(nl) => from = nl + 1,
                None => {
                    self.set_offset(file, start);
                    return;
                }
            }
        }
        let last_nl = match buf.iter().rposition(|b| *b == b'\n') {
            Some(n) if n >= from => n,
            _ => {
                self.set_offset(file, start);
                return;
            }
        };
        let text = String::from_utf8_lossy(&buf[from..=last_nl]).into_owned();
        let mut model = self.file_model.get(file).cloned().unwrap_or_default();
        for line in text.split('\n') {
            if line.is_empty() {
                continue;
            }
            let Ok(o) = llmquota_core::jsparse::parse(line) else { continue };
            self.ingest(ctx, file, src, &o, &mut model, cutoff, now);
        }
        self.file_model.insert(file.to_path_buf(), model);
        self.set_offset(file, start + last_nl as u64 + 1);
    }

    #[allow(clippy::too_many_arguments)]
    fn ingest(&mut self, ctx: &Ctx, file: &Path, src: Src, o: &Value, state_model: &mut String, cutoff: f64, now: f64) {
        let v = Some(o);
        let maybe = s(get(v, "model")).or_else(|| s(get(get(v, "payload"), "model"))).or_else(|| s(get(get(get(v, "payload"), "info"), "model"))).or_else(|| s(get(get(v, "message"), "model")));
        if let Some(m) = maybe {
            *state_model = m.to_string();
        }
        let Some(raw) = (if obj(v).is_some() { src.parse(o) } else { None }) else { return };
        if raw.ts < cutoff || raw.ts > now + PULSE_BUCKET_MS as f64 {
            return;
        }
        if raw.input + raw.output + raw.cache_read + raw.cache_write <= 0.0 {
            return;
        }
        let mut model = raw.model.clone().unwrap_or_default();
        let mut hint = src.hint().to_string();
        if src == Src::Kimi && model.is_empty() {
            let (m, h) = self.resolve_kimi(ctx, file);
            model = m;
            hint = h;
        }
        if model.is_empty() {
            model = if !state_model.is_empty() { state_model.clone() } else { src.fallback_model().to_string() };
        }
        if model.is_empty() || model == "<synthetic>" || model == "synthetic" {
            return;
        }
        let msg_id = if src == Src::Claude { raw.id.clone() } else { None };
        if let Some(id) = &msg_id {
            if !self.seen_ids.insert(id.clone()) {
                return;
            }
        }
        let provider = if src == Src::Agy { "gemini".to_string() } else { attribute_provider(&model, &hint) };
        let account = if src == Src::Agy { self.agy_account(ctx, file) } else { None };
        let ts = raw.ts as i64;
        let key = pulse_key(&provider, account.as_deref());
        if raw.ts > self.last_seen.get(&key).copied().unwrap_or(0) as f64 {
            self.last_seen.insert(key, ts);
        }
        self.events.push(Tracked {
            ev: UsageEvent { ts, model, provider, input: raw.input, output: raw.output, cache_read: raw.cache_read, cache_write: raw.cache_write, account },
            file: file.to_path_buf(),
            msg_id,
        });
    }

    fn agy_account(&mut self, ctx: &Ctx, file: &Path) -> Option<String> {
        let re = regex_lite::Regex::new(r"(?:^|[/\\])brain[/\\]([^/\\]+)[/\\]\.system_generated").unwrap();
        let path = file.to_string_lossy();
        let conv = re.captures(&path)?[1].to_lowercase();
        let fresh = self.agy_accounts.as_ref().is_some_and(|(at, _)| at.elapsed().as_millis() <= 60_000);
        if !fresh {
            let mut by_conv = HashMap::new();
            let dir = ctx.home.join(".gemini").join("antigravity-cli").join("log");
            let name_re = regex_lite::Regex::new(r"^cli-(\d{4})\d{4}_\d{6}\.log$").unwrap();
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let Some(m) = name_re.captures(&name) else { continue };
                    if let Ok(text) = std::fs::read(dir.join(&name)) {
                        collect_agy_accounts(&String::from_utf8_lossy(&text), m[1].parse().unwrap_or(1970), &mut by_conv);
                    }
                }
            }
            self.agy_accounts = Some((std::time::Instant::now(), by_conv.into_iter().map(|(k, (e, _))| (k, e)).collect()));
        }
        self.agy_accounts.as_ref().and_then(|(_, m)| m.get(&conv).cloned())
    }

    fn resolve_kimi(&mut self, ctx: &Ctx, file: &Path) -> (String, String) {
        let mut dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        if dir.parent().and_then(Path::file_name).is_some_and(|n| n == "subagents") {
            dir = dir.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or(dir);
        }
        if let Some(c) = self.kimi_models.get(&dir) {
            return c.clone();
        }
        let mut birth = birth_ms(&dir);
        if birth == 0.0 {
            birth = birth_ms(file);
        }
        let mut best: Option<(f64, (String, String))> = None;
        if birth > 0.0 {
            for (t, hint, model) in self.kimi_log(ctx) {
                let dt = (t - birth).abs();
                if dt > 5.0 * 60_000.0 {
                    continue;
                }
                if best.as_ref().is_none_or(|(b, _)| dt < *b) {
                    best = Some((dt, (model, hint)));
                }
            }
        }
        match best {
            Some((_, info)) => {
                self.kimi_models.insert(dir, info.clone());
                info
            }
            None => ("kimi".into(), "moonshot".into()),
        }
    }

    fn kimi_log(&mut self, ctx: &Ctx) -> Vec<(f64, String, String)> {
        let path = ctx.home.join(".kimi").join("logs").join("kimi.log");
        let Ok(st) = std::fs::metadata(&path) else {
            self.kimi_log = Some((-1.0, vec![]));
            return vec![];
        };
        let mt = mtime_ms(&st);
        if let Some((m, lines)) = &self.kimi_log {
            if *m == mt {
                return lines.clone();
            }
        }
        let mut out = Vec::new();
        let start = st.len().saturating_sub(2 * 1024 * 1024);
        if let Ok(buf) = read_range(&path, start, st.len()) {
            let mut text = String::from_utf8_lossy(&buf).into_owned();
            if start > 0 {
                if let Some(nl) = text.find('\n') {
                    text = text[nl + 1..].to_string();
                }
            }
            let re = regex_lite::Regex::new(r"^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2}):(\d{2})\.(\d{3}).*Using LLM model: provider='([^']+)' model='([^']+)'").unwrap();
            for line in text.split('\n') {
                let Some(m) = re.captures(line) else { continue };
                let n = |i: usize| m[i].parse::<i32>().unwrap_or(0);
                if let Some(t) = local_ms(n(1) as i16, n(2) as i8, n(3) as i8, n(4) as i8, n(5) as i8, n(6) as i8, n(7)) {
                    out.push((t, m[8].to_string(), m[9].to_string()));
                }
            }
            out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        }
        self.kimi_log = Some((mt, out.clone()));
        out
    }
}

/// `pulseKeyOf`.
pub fn pulse_key(provider: &str, account: Option<&str>) -> String {
    match account.filter(|a| !a.is_empty()) {
        Some(a) => format!("{provider}\u{0}{a}"),
        None => provider.to_string(),
    }
}

fn walk_all(src: Src, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            walk_all(src, &p, out);
        } else if ft.is_file() && src.matches(&e.file_name().to_string_lossy()) {
            out.push(p);
        }
    }
}

fn read_range(file: &Path, start: u64, end: u64) -> std::io::Result<Vec<u8>> {
    let len = end.saturating_sub(start) as usize;
    let mut buf = vec![0u8; len];
    if len == 0 {
        return Ok(buf);
    }
    let mut f = std::fs::File::open(file)?;
    f.seek(SeekFrom::Start(start))?;
    let mut off = 0;
    while off < len {
        let n = f.read(&mut buf[off..])?;
        if n == 0 {
            break;
        }
        off += n;
    }
    buf.truncate(off);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_models_like_ts() {
        for (m, h, want) in [
            ("claude-opus-4", "x", "anthropic"),
            ("o3-mini", "x", "openai"),
            ("gpt-5-codex", "x", "openai"),
            ("o5", "x", "x"),
            ("m2.5", "x", "minimax"),
            ("m2x", "x", "x"),
            ("Qwen/Qwen3-Coder", "x", "qwen"),
            ("meta-llama/llama-3", "x", "deepinfra"),
            ("gemini-2.5-pro", "gemini", "gemini"),
        ] {
            assert_eq!(attribute_provider(m, h), want, "{m}");
        }
    }

    #[test]
    fn agy_log_maps_conversations_to_the_signed_in_email() {
        let text = "I1220 17:00:00.12 auth applyAuthResult: email=Dan@Example.COM, tier=pro\nI1220 17:00:01.000 server Created conversation 1B4E28BA-2FA1-11D2-883F-0016D3CCA427\nnoise\n";
        let mut m = HashMap::new();
        collect_agy_accounts(text, 2026, &mut m);
        assert_eq!(m.get("1b4e28ba-2fa1-11d2-883f-0016d3cca427").map(|(e, _)| e.as_str()), Some("dan@example.com"));
    }
}
