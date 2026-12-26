//! Card specs and the card registry. Port of src/cards/{vocab,spec,registry}.ts.

use crate::zod::{self, obj, NumCheck, StrCheck, S};
use crate::{json, jsparse};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

pub const PALETTE_NAMES: &[&str] = &["orange", "emerald", "indigo", "sky", "fuchsia", "blue", "teal", "violet", "rose", "amber", "zinc"];
pub const WINDOW_KINDS: &[&str] = &["five_hour", "weekly", "daily", "monthly", "metered", "other"];
pub const WINDOW_TIERS: &[&str] = &["rolling_window", "periodic_fixed", "metered"];
pub const WINDOW_DISPLAYS: &[&str] = &["percent", "currency", "note"];
pub const BILLING_CYCLES: &[&str] = &["monthly", "annual", "weekly"];

/// `/^[a-z0-9][a-z0-9_-]{0,63}$/`
pub fn is_id(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

/// `/^\d{4}-\d{2}-\d{2}$/`
fn is_billing_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn http_url() -> S {
    let url = S::Str(vec![StrCheck::Url, StrCheck::Max(300)]);
    S::Refine(
        Box::new(url),
        |v| v.as_str().is_some_and(|u| u.to_ascii_lowercase().starts_with("http:") || u.to_ascii_lowercase().starts_with("https:")),
        "url must be http(s)",
    )
}

fn window_schema() -> S {
    obj(vec![
        ("id", S::Str(vec![StrCheck::Regex(is_id, "window id must be lowercase letters, digits, \"-\" or \"_\"")])),
        ("label", S::Str(vec![StrCheck::Min(1), StrCheck::Max(64)])),
        ("kind", S::Enum(WINDOW_KINDS).default(|| json!("other"))),
        ("tier", S::Enum(WINDOW_TIERS).default(|| json!("rolling_window"))),
        ("hours", S::Num(vec![NumCheck::Positive, NumCheck::Max(24.0 * 400.0)]).opt()),
        ("optional", S::Bool.opt()),
        ("display", S::Enum(WINDOW_DISPLAYS).default(|| json!("percent"))),
        ("limit_label", S::Str(vec![StrCheck::Max(120)]).opt()),
    ])
}

/// `CardSpecObjectSchema`.
pub fn card_schema() -> S {
    obj(vec![
        ("id", S::Str(vec![StrCheck::Regex(is_id, "id must be lowercase letters, digits, \"-\" or \"_\""), StrCheck::Max(64)])),
        ("label", S::Str(vec![StrCheck::Min(1), StrCheck::Max(64)])),
        ("company", S::Str(vec![StrCheck::Max(64)]).opt()),
        ("url", http_url().opt()),
        ("website", http_url().opt()),
        ("palette", S::Enum(PALETTE_NAMES).default(|| json!("zinc"))),
        ("order", S::Num(vec![NumCheck::Int, NumCheck::Min(0.0), NumCheck::Max(10_000.0)]).default(|| json!(1000))),
        ("aliases", S::Arr(Box::new(S::Str(vec![StrCheck::Min(1), StrCheck::Max(48)])), Some(32)).default(|| json!([]))),
        ("shown", S::Bool.default(|| json!(true))),
        (
            "billing",
            obj(vec![
                ("cycle", S::Enum(BILLING_CYCLES)),
                ("date", S::Str(vec![StrCheck::Regex(is_billing_date, "billing date must be YYYY-MM-DD")])),
                ("note", S::Str(vec![StrCheck::Max(120)]).opt()),
            ])
            .opt(),
        ),
        ("windows", S::Arr(Box::new(window_schema()), Some(24)).default(|| json!([]))),
        (
            "usage",
            obj(vec![
                ("catalog", S::Str(vec![StrCheck::Max(64)]).opt()),
                ("logs", S::Str(vec![StrCheck::Max(64)]).nullable().opt()),
                ("monthly", S::Bool.opt()),
                ("platform", S::Str(vec![StrCheck::Max(32)]).opt()),
            ])
            .default(|| json!({})),
        ),
        (
            "agent",
            obj(vec![
                ("harness", S::Str(vec![StrCheck::Max(32)]).opt()),
                ("serves", S::Arr(Box::new(S::Str(vec![StrCheck::Max(64)])), Some(200)).opt()),
            ])
            .opt(),
        ),
        ("notes", S::Str(vec![StrCheck::Max(500)]).opt()),
    ])
}

/// `CardSpecSchema`: the legacy `enabled` flag becomes `shown`, then the object schema.
pub fn parse_card(raw: &Value) -> Result<Value, Vec<Value>> {
    let mut input = raw.clone();
    if let Value::Object(m) = &mut input {
        if !m.contains_key("shown") {
            if let Some(Value::Bool(b)) = m.get("enabled").cloned() {
                m.shift_remove("enabled");
                m.insert("shown".into(), Value::Bool(b));
            }
        }
    }
    zod::safe_parse(&card_schema(), &input)
}

#[derive(Clone, Debug)]
pub struct LoadedCard {
    /// The parsed spec plus `source` and `source_path`, in output key order.
    pub value: Value,
    pub id: String,
    pub order: f64,
    pub label: String,
    pub shown: bool,
    pub shipped: bool,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default)]
pub struct Registry {
    pub cards: Vec<LoadedCard>,
    /// `{ file, message }` objects.
    pub errors: Vec<Value>,
    pub dirs: Vec<PathBuf>,
}

impl Registry {
    pub fn find(&self, id: &str) -> Option<&LoadedCard> {
        self.cards.iter().find(|c| c.id == id)
    }
    pub fn cards_json(&self) -> Value {
        Value::Array(self.cards.iter().map(|c| c.value.clone()).collect())
    }
    pub fn errors_json(&self) -> Value {
        Value::Array(self.errors.clone())
    }
    pub fn dirs_json(&self) -> Value {
        Value::Array(self.dirs.iter().map(|d| Value::String(path_str(d))).collect())
    }
}

pub fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Node's `path.resolve(root, p)` for the CARD_DIRS entries.
fn resolve(root: &Path, p: &str) -> PathBuf {
    let candidate = Path::new(p);
    let joined = if candidate.is_absolute() { candidate.to_path_buf() } else { root.join(candidate) };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `cardDirs()`: `CARD_DIRS` (`;`-separated, resolved against the root) or
/// `<root>/config/cards` then `<data>/cards`.
pub fn card_dirs(root: &Path, data: &Path) -> Vec<PathBuf> {
    match std::env::var("CARD_DIRS").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(raw) => raw.split(';').map(str::trim).filter(|s| !s.is_empty()).map(|p| resolve(root, p)).collect(),
        None => vec![root.join("config").join("cards"), data.join("cards")],
    }
}

/// JS `a.localeCompare(b)` for card labels and ids.
/// shortcut: an approximation of ICU root collation (whitespace < punctuation
/// < digits < letters, case-insensitive first, lowercase first on ties); exact
/// for the shipped labels, revisit if user labels sort differently from Node.
pub fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |s: &str| -> Vec<(u8, u32)> {
        s.chars()
            .map(|c| {
                let class = if c.is_whitespace() {
                    0
                } else if c.is_alphabetic() {
                    3
                } else if c.is_numeric() {
                    2
                } else {
                    1
                };
                (class, c.to_lowercase().next().unwrap_or(c) as u32)
            })
            .collect()
    };
    key(a).cmp(&key(b)).then_with(|| {
        let tert = |s: &str| s.chars().map(|c| if c.is_uppercase() { 1u8 } else { 0 }).collect::<Vec<_>>();
        tert(a).cmp(&tert(b))
    })
}

struct Cache {
    stamp: String,
    reg: Registry,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn json_names(dir: &Path) -> Option<Vec<String>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    Some(names)
}

/// `fingerprint(dirs)`: dir + name + mtime + size, so edits reload.
fn fingerprint(dirs: &[PathBuf]) -> String {
    dirs.iter()
        .map(|d| match json_names(d) {
            None => format!("{}:missing", d.display()),
            Some(names) => {
                let parts: Vec<String> = names
                    .iter()
                    .map(|n| match std::fs::metadata(d.join(n)) {
                        Ok(m) => {
                            let mt = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
                            format!("{n}:{mt}:{}", m.len())
                        }
                        Err(_) => format!("{n}:gone"),
                    })
                    .collect();
                format!("{}:{}", d.display(), parts.join(","))
            }
        })
        .collect::<Vec<_>>()
        .join("|")
}

/// `loadRegistry()`, with the same last-good-copy behavior for broken files.
pub fn load_registry(root: &Path, data: &Path) -> Registry {
    let dirs = card_dirs(root, data);
    let stamp = fingerprint(&dirs);
    let mut cache = CACHE.lock().unwrap();
    if let Some(c) = cache.as_ref().filter(|c| c.stamp == stamp) {
        return c.reg.clone();
    }
    let previous = cache.as_ref().map(|c| c.reg.clone());
    let mut by_id: Vec<LoadedCard> = Vec::new();
    let mut errors = Vec::new();
    for (index, dir) in dirs.iter().enumerate() {
        let Some(names) = json_names(dir) else { continue };
        for name in names {
            let file = dir.join(&name);
            let parsed = std::fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|text| jsparse::parse(&text))
                .and_then(|raw| parse_card(&raw).map_err(|issues| zod::error_message(&issues)))
                .and_then(|spec| {
                    let id = spec["id"].as_str().unwrap_or("").to_string();
                    if format!("{id}.json") != name { Err(format!("filename must be \"{id}.json\"")) } else { Ok(spec) }
                });
            match parsed {
                Ok(mut spec) => {
                    let m = spec.as_object_mut().unwrap();
                    m.insert("source".into(), json!(if index == 0 { "shipped" } else { "user" }));
                    m.insert("source_path".into(), json!(path_str(&file)));
                    let card = LoadedCard {
                        id: m["id"].as_str().unwrap().to_string(),
                        order: m["order"].as_f64().unwrap_or(1000.0),
                        label: m["label"].as_str().unwrap_or("").to_string(),
                        shown: m["shown"].as_bool().unwrap_or(true),
                        shipped: index == 0,
                        path: file.clone(),
                        value: spec,
                    };
                    upsert(&mut by_id, card);
                }
                Err(message) => {
                    errors.push(json!({ "file": path_str(&file), "message": message }));
                    if let Some(kept) = previous.as_ref().and_then(|p| p.cards.iter().find(|c| c.path == file)) {
                        upsert(&mut by_id, kept.clone());
                    }
                }
            }
        }
    }
    by_id.sort_by(|a, b| {
        a.order
            .partial_cmp(&b.order)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| locale_compare(&a.label, &b.label))
            .then_with(|| locale_compare(&a.id, &b.id))
    });
    let reg = Registry { cards: by_id, errors, dirs };
    *cache = Some(Cache { stamp, reg: reg.clone() });
    reg
}

/// JS `Map.set`: replace in place (keeping the first insertion position).
fn upsert(list: &mut Vec<LoadedCard>, card: LoadedCard) {
    match list.iter_mut().find(|c| c.id == card.id) {
        Some(slot) => *slot = card,
        None => list.push(card),
    }
}

/// Drop the cache after a write (`invalidateCards`).
pub fn invalidate() {
    *CACHE.lock().unwrap() = None;
}

/// `toFileJson`: the spec as written to disk.
pub fn to_file_json(card: &Value) -> Value {
    let c = card.as_object().cloned().unwrap_or_default();
    let mut out = Map::new();
    out.insert("id".into(), c["id"].clone());
    out.insert("label".into(), c["label"].clone());
    for k in ["company", "url", "website"] {
        if let Some(Value::String(s)) = c.get(k) {
            if !s.is_empty() {
                out.insert(k.into(), json!(s));
            }
        }
    }
    out.insert("palette".into(), c["palette"].clone());
    out.insert("order".into(), c["order"].clone());
    out.insert("aliases".into(), c["aliases"].clone());
    if c.get("shown") == Some(&json!(false)) {
        out.insert("shown".into(), json!(false));
    }
    if let Some(Value::Object(b)) = c.get("billing") {
        let mut billing = Map::new();
        billing.insert("cycle".into(), b["cycle"].clone());
        billing.insert("date".into(), b["date"].clone());
        if let Some(Value::String(n)) = b.get("note") {
            if !n.is_empty() {
                billing.insert("note".into(), json!(n));
            }
        }
        out.insert("billing".into(), Value::Object(billing));
    }
    let windows: Vec<Value> = c["windows"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|w| {
            let mut row = Map::new();
            for k in ["id", "label", "kind", "tier"] {
                row.insert(k.into(), w[k].clone());
            }
            if let Some(h) = w.get("hours") {
                row.insert("hours".into(), h.clone());
            }
            if w.get("optional") == Some(&json!(true)) {
                row.insert("optional".into(), json!(true));
            }
            row.insert("display".into(), w["display"].clone());
            if let Some(Value::String(l)) = w.get("limit_label") {
                if !l.is_empty() {
                    row.insert("limit_label".into(), json!(l));
                }
            }
            Value::Object(row)
        })
        .collect();
    out.insert("windows".into(), Value::Array(windows));
    if let Some(Value::Object(u)) = c.get("usage") {
        if !u.is_empty() {
            out.insert("usage".into(), Value::Object(u.clone()));
        }
    }
    if let Some(a) = c.get("agent") {
        out.insert("agent".into(), a.clone());
    }
    if let Some(Value::String(n)) = c.get("notes") {
        if !n.is_empty() {
            out.insert("notes".into(), json!(n));
        }
    }
    Value::Object(out)
}

/// `JSON.stringify(toFileJson(card), null, 2) + "\n"`.
pub fn file_text(card: &Value) -> String {
    json::stringify_pretty(&to_file_json(card), 2) + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert!(is_id("deepseek") && is_id("a_b-1") && !is_id("Bad Id") && !is_id("-x") && !is_id(""));
    }

    #[test]
    fn defaults_and_key_order() {
        let spec = parse_card(&json!({"label": "X", "id": "x", "enabled": false, "junk": 1})).unwrap();
        assert_eq!(
            json::stringify(&spec),
            r#"{"id":"x","label":"X","palette":"zinc","order":1000,"aliases":[],"shown":false,"windows":[],"usage":{}}"#
        );
    }

    #[test]
    fn zod_issue_shapes() {
        let issues = parse_card(&json!({"id": "Bad Id!", "windows": "nope"})).unwrap_err();
        let msg = zod::error_message(&issues);
        assert!(msg.starts_with("[\n  {\n    \"validation\": \"regex\",\n    \"code\": \"invalid_string\",\n    \"message\": \"id must be"), "{msg}");
        assert!(msg.contains("\"received\": \"undefined\",\n    \"path\": [\n      \"label\"\n    ],\n    \"message\": \"Required\""), "{msg}");
    }
}
