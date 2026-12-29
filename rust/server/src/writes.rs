//! Mutations: Express's JSON body parser, the write guards and the PUT,
//! DELETE and POST routes. Port of src/server/{index,auth}.ts write paths.

use crate::express::{self, Resp};
use crate::App;
use hyper::HeaderMap;
use llmquota_core::zod::{self, obj, record, NumCheck, StrCheck, S};
use llmquota_core::{cards, clock, json, jsparse, logs, settings};
use serde_json::{json, Value};
use std::sync::Mutex;

const LIMIT: usize = 100 * 1024;

const STRICT_FRAMES: &str = "\n    at JSON.parse (<anonymous>)\n    at createStrictSyntaxError (node_modules/body-parser/lib/types/json.js:169:10)\n    at parse (node_modules/body-parser/lib/types/json.js:90:15)\n    at node_modules/body-parser/lib/read.js:146:18\n    at AsyncResource.runInAsyncScope (node:async_hooks:214:14)\n    at invokeCallback (node_modules/raw-body/index.js:238:16)\n    at done (node_modules/raw-body/index.js:227:7)\n    at IncomingMessage.onEnd (node_modules/raw-body/index.js:287:7)\n    at IncomingMessage.emit (node:events:519:28)\n    at endReadableNT (node:internal/streams/readable:1698:12)";
const PARSE_FRAMES: &str = "\n    at JSON.parse (<anonymous>)\n    at parse (node_modules/body-parser/lib/types/json.js:96:19)\n    at node_modules/body-parser/lib/read.js:146:18\n    at AsyncResource.runInAsyncScope (node:async_hooks:214:14)\n    at invokeCallback (node_modules/raw-body/index.js:238:16)\n    at done (node_modules/raw-body/index.js:227:7)\n    at IncomingMessage.onEnd (node_modules/raw-body/index.js:287:7)\n    at IncomingMessage.emit (node:events:519:28)\n    at endReadableNT (node:internal/streams/readable:1698:12)\n    at process.processTicksAndRejections (node:internal/process/task_queues:89:21)";

/// The `type-is` check `express.json()` makes: media type exactly application/json.
fn is_json(h: &HeaderMap) -> bool {
    h.get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("application/json"))
        .unwrap_or(false)
}

/// `createStrictSyntaxError`: parse the body with everything from the first
/// character replaced by '#', then put the original text back into V8's message.
fn strict_message(body: &str, first: char) -> String {
    let index = body.find(first).unwrap_or(0);
    let hashes = body[index..].chars().count();
    let partial = format!("{}{}", &body[..index], "#".repeat(hashes));
    let msg = jsparse::parse(&partial).err().unwrap_or_default();
    let tail: Vec<char> = body[index..].chars().collect();
    let mut out = String::new();
    let mut chars = msg.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            let mut n = 1;
            while chars.peek() == Some(&'#') {
                chars.next();
                n += 1;
            }
            out.extend(tail.iter().take(n));
        } else {
            out.push(c);
        }
    }
    out
}

impl App {
    /// `express.json()`: `Ok(body)` (`{}` when there is nothing to parse) or the error page.
    pub(crate) fn parse_body(&self, h: &HeaderMap, body: &[u8]) -> Result<Value, Resp> {
        let has_body = h.contains_key("transfer-encoding") || h.get("content-length").is_some();
        if !is_json(h) || !has_body {
            return Ok(json!({}));
        }
        if body.len() > LIMIT {
            let stack = format!(
                "PayloadTooLargeError: request entity too large\n    at readStream (node_modules/raw-body/index.js:163:17)\n    at getRawBody (node_modules/raw-body/index.js:116:12)\n    at read (node_modules/body-parser/lib/read.js:80:3)\n    at jsonParser (node_modules/body-parser/lib/types/json.js:142:5)\n    at Layer.handle [as handle_request] (node_modules/express/lib/router/layer.js:95:5)\n    at trim_prefix (node_modules/express/lib/router/index.js:328:13)\n    at node_modules/express/lib/router/index.js:286:9\n    at Function.process_params (node_modules/express/lib/router/index.js:346:12)\n    at next (node_modules/express/lib/router/index.js:280:10)\n    at <anonymous> ({}/src/server/auth.ts:75:5)",
                self.cfg.root.display()
            );
            return Err(express::error_page(413, &stack, &[]));
        }
        let text = String::from_utf8_lossy(body);
        if text.is_empty() {
            return Ok(json!({}));
        }
        let first = text.chars().find(|c| !matches!(c, ' ' | '\t' | '\n' | '\r'));
        if let Some(f) = first.filter(|f| *f != '{' && *f != '[') {
            let stack = format!("SyntaxError: {}{STRICT_FRAMES}", strict_message(&text, f));
            return Err(express::error_page(400, &stack, &[]));
        }
        jsparse::parse(&text).map_err(|msg| express::error_page(400, &format!("SyntaxError: {msg}{PARSE_FRAMES}"), &[]))
    }

    /// `originGuard` then `requireWriteToken`.
    pub(crate) fn write_guards(&self, h: &HeaderMap) -> Option<Resp> {
        if let Some(origin) = h.get("origin") {
            let host = origin.to_str().ok().and_then(url_hostname);
            if !host.is_some_and(|hn| matches!(hn.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1")) {
                return Some(express::json(h, 403, r#"{"ok":false,"errors":["cross-origin writes are not allowed"]}"#.into()));
            }
        }
        let header = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
        let presented = header.strip_prefix("Bearer ").map(str::trim).unwrap_or("");
        if presented.is_empty() || presented != self.token {
            return Some(express::json(h, 401, r#"{"ok":false,"errors":["missing or invalid API token"]}"#.into()));
        }
        None
    }

    pub(crate) fn settings_put(&self, h: &HeaderMap, body: &Value) -> Resp {
        let issues = match zod::safe_parse(&settings_patch_schema(), body) {
            Ok(patch) => {
                let next = apply_patch(settings::load(&self.cfg.data), &patch);
                let _ = settings::save(&self.cfg.data, &next);
                let st = self.read_state();
                let mut out = serde_json::Map::new();
                out.insert("ok".into(), json!(true));
                if let Value::Object(view) = self.pulse_settings_view(st.as_ref()) {
                    out.extend(view);
                }
                return express::json(h, 200, json::stringify(&Value::Object(out)));
            }
            Err(issues) => issues,
        };
        let errors = zod::issue_lines(&issues, "settings");
        express::json(h, 400, json::stringify(&json!({ "ok": false, "errors": errors })))
    }

    pub(crate) fn card_put(&self, h: &HeaderMap, id: &str, body: &Value) -> Resp {
        let mut input = match body {
            Value::Object(m) => m.clone(),
            _ => serde_json::Map::new(), // arrays spread to nothing here
        };
        input.insert("id".into(), json!(id));
        let spec = match cards::parse_card(&Value::Object(input)) {
            Ok(s) => s,
            Err(issues) => {
                let errors = zod::issue_lines(&issues, "(root)");
                return express::json(h, 400, json::stringify(&json!({ "ok": false, "errors": errors })));
            }
        };
        let id = spec["id"].as_str().unwrap_or("").to_string();
        let existed = self.registry().find(&id).is_some();
        let dirs = cards::card_dirs(&self.cfg.root, &self.cfg.data);
        let dir = dirs.last().cloned().unwrap_or_default();
        let file = dir.join(format!("{id}.json"));
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            let tmp = dir.join(format!("{id}.json.tmp"));
            std::fs::write(&tmp, cards::file_text(&spec))?;
            std::fs::rename(&tmp, &file)
        };
        if let Err(e) = write() {
            let msg = format!("cannot write {}: {e}", file.display());
            return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [msg] })));
        }
        cards::invalidate();
        match self.registry().find(&id) {
            Some(card) => express::json(h, if existed { 200 } else { 201 }, json::stringify(&json!({ "ok": true, "card": card.value, "errors": [] }))),
            None => express::json(h, 500, r#"{"ok":false,"errors":["card vanished after write"]}"#.into()),
        }
    }

    pub(crate) fn card_delete(&self, h: &HeaderMap, id: &str) -> Resp {
        let reg = self.registry();
        let Some(card) = reg.find(id) else {
            return express::json(h, 404, json::stringify(&json!({ "ok": false, "errors": [format!("no card \"{id}\"")] })));
        };
        let writable = reg.dirs.last().map(|d| cards::path_str(d)).unwrap_or_default();
        if card.shipped {
            let msg = format!(
                "\"{id}\" is a shipped default ({}) and cannot be deleted. Hide it instead (shown: false); edits are saved as a user override in {writable}.",
                cards::path_str(&card.path)
            );
            return express::json(h, 409, json::stringify(&json!({ "ok": false, "errors": [msg] })));
        }
        if let Err(e) = std::fs::remove_file(&card.path) {
            let msg = format!("cannot delete {}: {e}", card.path.display());
            return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [msg] })));
        }
        cards::invalidate();
        express::json(h, 200, json::stringify(&json!({ "ok": true, "file": cards::path_str(&card.path), "errors": [] })))
    }

    pub(crate) async fn card_refresh(&self, h: &HeaderMap, id: &str) -> Resp {
        if let Err((retry, msg)) = self.limiter.lock().unwrap().check(id, clock::now_ms()) {
            let mut r = express::json(h, 429, json::stringify(&json!({ "ok": false, "errors": [msg] })));
            r.headers_mut().insert("retry-after", retry.to_string().parse().unwrap());
            return r;
        }
        let reg = self.registry();
        let Some(card) = reg.find(id) else {
            return express::json(h, 404, json::stringify(&json!({ "ok": false, "errors": [format!("no card \"{id}\"")] })));
        };
        let Some(st) = self.read_state() else {
            return express::json(h, 503, r#"{"ok":false,"errors":["state.json not found or invalid"]}"#.into());
        };
        if st["source"] != "real" {
            return express::json(h, 409, r#"{"ok":false,"errors":["state snapshot is mock — refresh is disabled in mock mode"]}"#.into());
        }
        self.card_refresh_real(h, card, st).await
    }

    /// `POST /api/cards/select`: batch-update card `shown` overrides and mark
    /// onboarding complete (owner-only, write-token guarded).
    pub(crate) fn cards_select(&self, h: &HeaderMap, body: &Value) -> Resp {
        let mark_done = || -> std::io::Result<()> {
            std::fs::create_dir_all(&self.cfg.data)?;
            std::fs::write(self.cfg.data.join("onboarding-done"), b"")
        };

        if body.get("dismiss_only").and_then(Value::as_bool) == Some(true) {
            if let Err(e) = mark_done() {
                let msg = format!("cannot write onboarding-done: {e}");
                return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [msg] })));
            }
            return express::json(h, 200, json::stringify(&json!({ "ok": true, "changed": 0 })));
        }

        let Some(arr) = body.get("shown").and_then(Value::as_array) else {
            return express::json(h, 400, json::stringify(&json!({ "ok": false, "errors": ["shown must be an array of card ids"] })));
        };
        let mut wanted = std::collections::HashSet::new();
        for v in arr {
            let Some(id) = v.as_str() else {
                return express::json(h, 400, json::stringify(&json!({ "ok": false, "errors": ["shown must be an array of card ids"] })));
            };
            wanted.insert(id.to_string());
        }

        let reg = self.registry();
        let dirs = cards::card_dirs(&self.cfg.root, &self.cfg.data);
        let dir = dirs.last().cloned().unwrap_or_default();
        let mut changed: usize = 0;
        let mut applied_shown: Vec<String> = Vec::new();

        for card in &reg.cards {
            let want = wanted.contains(&card.id);
            if want {
                applied_shown.push(card.id.clone());
            }
            if card.shown == want {
                continue;
            }
            let mut obj = card.value.as_object().cloned().unwrap_or_default();
            obj.remove("source");
            obj.remove("source_path");
            obj.remove("data_method");
            obj.insert("id".into(), json!(card.id));
            obj.insert("shown".into(), json!(want));
            let spec = match cards::parse_card(&Value::Object(obj)) {
                Ok(s) => s,
                Err(issues) => {
                    let errors = zod::issue_lines(&issues, &card.id);
                    return express::json(h, 400, json::stringify(&json!({ "ok": false, "errors": errors })));
                }
            };
            let file = dir.join(format!("{}.json", card.id));
            let tmp = dir.join(format!("{}.json.tmp", card.id));
            let write = || -> std::io::Result<()> {
                std::fs::create_dir_all(&dir)?;
                std::fs::write(&tmp, cards::file_text(&spec))?;
                std::fs::rename(&tmp, &file)
            };
            if let Err(e) = write() {
                let msg = format!("cannot write {}: {e}", file.display());
                return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [msg] })));
            }
            changed += 1;
        }
        cards::invalidate();
        if let Err(e) = mark_done() {
            let msg = format!("cannot write onboarding-done: {e}");
            return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [msg] })));
        }
        express::json(h, 200, json::stringify(&json!({ "ok": true, "shown": applied_shown, "changed": changed })))
    }
}

/// `new URL(origin).hostname`, lowercased; `None` when it would throw.
fn url_hostname(origin: &str) -> Option<String> {
    let (scheme, rest) = origin.split_once("://")?;
    if scheme.is_empty() || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port.split_inclusive(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() || host.contains(' ') {
        return None;
    }
    Some(host.to_lowercase())
}

/// `RefreshRateLimiter` (src/server/auth.ts): 10 s per card, 30 per 60 s.
pub struct RateLimiter {
    last_by_card: Vec<(String, i64)>,
    window_start: i64,
    window_count: u32,
}

impl RateLimiter {
    pub fn new(now: i64) -> RateLimiter {
        RateLimiter { last_by_card: Vec::new(), window_start: now, window_count: 0 }
    }

    pub fn check(&mut self, card: &str, now: i64) -> Result<(), (i64, String)> {
        if now - self.window_start >= 60_000 {
            self.window_start = now;
            self.window_count = 0;
        }
        self.window_count += 1;
        if self.window_count > 30 {
            let retry = ((60_000 - (now - self.window_start)) as f64 / 1000.0).ceil() as i64;
            return Err((retry, "refresh limit reached (30/60s)".into()));
        }
        let last = self.last_by_card.iter().find(|(c, _)| c == card).map(|(_, t)| *t).unwrap_or(0);
        if now - last < 10_000 {
            let retry = ((10_000 - (now - last)) as f64 / 1000.0).ceil() as i64;
            return Err((retry, format!("refresh for \"{card}\" was just requested; try again shortly")));
        }
        match self.last_by_card.iter_mut().find(|(c, _)| c == card) {
            Some(slot) => slot.1 = now,
            None => self.last_by_card.push((card.to_string(), now)),
        }
        Ok(())
    }
}

pub type Limiter = Mutex<RateLimiter>;

fn refresh_value() -> S {
    S::Num(vec![NumCheck::Int, NumCheck::Min(settings::PULSE_REFRESH_MIN), NumCheck::Max(settings::PULSE_REFRESH_MAX)])
}
fn view_value() -> S {
    S::Num(vec![NumCheck::Int, NumCheck::Min(settings::PULSE_VIEW_MIN), NumCheck::Max(settings::PULSE_VIEW_MAX)])
}
fn threshold_value() -> S {
    S::Num(vec![NumCheck::Int, NumCheck::Min(settings::ALERT_THRESHOLD_MIN), NumCheck::Max(settings::ALERT_THRESHOLD_MAX)])
}

/// `PulseSettingsPatchSchema`.
fn settings_patch_schema() -> S {
    obj(vec![
        ("refresh_seconds", refresh_value().opt()),
        ("view_seconds", view_value().opt()),
        ("smart_quiet", S::Bool.opt()),
        ("cards", record(refresh_value().nullable()).opt()),
        ("card_views", record(view_value().nullable()).opt()),
        ("account_aliases", record(record(S::Str(vec![StrCheck::Max(settings::ALIAS_MAX)]).nullable())).opt()),
        (
            "alerts",
            obj(vec![
                ("enabled", S::Bool.opt()),
                ("used_pct_threshold", threshold_value().opt()),
                ("notify_unavailable", S::Bool.opt()),
                ("toast", S::Bool.opt()),
                ("cards", record(threshold_value().nullable()).opt()),
            ])
            .opt(),
        ),
        (
            "logs",
            obj(vec![
                ("enabled", S::Bool.opt()),
                ("keep", S::Num(vec![NumCheck::Int, NumCheck::Min(logs::KEEP_MIN), NumCheck::Max(logs::KEEP_MAX)]).opt()),
                ("hours", S::Num(vec![NumCheck::Int, NumCheck::Min(logs::HOURS_MIN), NumCheck::Max(logs::HOURS_MAX)]).opt()),
            ])
            .opt(),
        ),
    ])
}

/// `applyPulseSettingsPatch`: only present keys change; null clears an override.
fn apply_patch(mut s: settings::SettingsFile, patch: &Value) -> settings::SettingsFile {
    let m = &mut s.0;
    for key in ["refresh_seconds", "view_seconds", "smart_quiet"] {
        if let Some(v) = patch.get(key) {
            m.insert(key.into(), v.clone());
        }
    }
    let merge = |target: &mut Value, src: Option<&Value>| {
        if let (Some(Value::Object(src)), Value::Object(t)) = (src, target) {
            for (id, v) in src {
                if v.is_null() {
                    t.shift_remove(id);
                } else {
                    t.insert(id.clone(), v.clone());
                }
            }
        }
    };
    if let Some(a) = patch.get("alerts") {
        let alerts = m.get_mut("alerts").unwrap();
        for key in ["enabled", "used_pct_threshold", "notify_unavailable", "toast"] {
            if let Some(v) = a.get(key) {
                alerts[key] = v.clone();
            }
        }
        merge(&mut alerts["cards"], a.get("cards"));
    }
    if let Some(l) = patch.get("logs") {
        let logs = m.entry("logs").or_insert_with(settings::default_logs);
        for key in ["enabled", "keep", "hours"] {
            if let Some(v) = l.get(key) {
                logs[key] = v.clone();
            }
        }
    }
    merge(m.get_mut("cards").unwrap(), patch.get("cards"));
    merge(m.get_mut("card_views").unwrap(), patch.get("card_views"));
    if let Some(Value::Object(cards)) = patch.get("account_aliases") {
        let aliases = m.get_mut("account_aliases").unwrap();
        for (id, accounts) in cards {
            if let Value::Object(accounts) = accounts {
                for (account, v) in accounts {
                    settings::set_alias(aliases, id, account, &settings::clean_alias(v));
                }
            }
        }
    }
    s
}
