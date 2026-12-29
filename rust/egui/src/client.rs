use crate::model::{DashboardResponse, DiscoverResponse};
use crate::service::{now_ms, should_spawn};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum PollOutcome {
    Ready(DashboardResponse),
    StatePending,
    Offline,
}

/// True when `/api/health` explicitly says the server is shutting down.
pub fn health_says_shutting_down(status: u16, body: &str) -> bool {
    if status != 200 {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v.get("shutting_down").and_then(|b| b.as_bool())).unwrap_or(false)
}

/// Asks this target's own server whether it is in graceful shutdown right now.
pub fn query_server_shutting_down(target: &Target) -> bool {
    let agent = agent_for(target.fp.as_deref(), Duration::from_secs(1));
    let url = format!("{}/api/health", target.base.trim_end_matches('/'));
    let (status, body) = get_keyed(&agent, &url, target.key.as_deref());
    health_says_shutting_down(status, &body)
}

pub fn classify_quota_response(status: u16, body: &str) -> PollOutcome {
    if status == 503 {
        return PollOutcome::StatePending;
    }
    if status != 200 {
        return PollOutcome::Offline;
    }
    match serde_json::from_str::<DashboardResponse>(body) {
        Ok(d) => PollOutcome::Ready(d),
        Err(_) => PollOutcome::Offline,
    }
}

fn format_retry_after(prefix: &str, retry_after: Option<&str>) -> String {
    let sec = retry_after
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n > 0.0);
    match sec {
        Some(s) => format!("{prefix} rate limited - retry in {}s", s.ceil() as u64),
        None => format!("{prefix} rate limited - retry shortly"),
    }
}

pub fn format_refresh_result(status: u16, retry_after: Option<&str>) -> String {
    match status {
        200 => "refreshed".to_string(),
        401 => "refresh unauthorized (HTTP 401)".to_string(),
        409 => "refresh rejected: snapshot is mock data (HTTP 409)".to_string(),
        429 => format_retry_after("refresh", retry_after),
        0 => "refresh failed - API unreachable".to_string(),
        other => format!("refresh failed (HTTP {other})"),
    }
}

pub fn format_write_result(label: &str, ok_msg: &str, status: u16, retry_after: Option<&str>) -> String {
    match status {
        200..=299 => ok_msg.to_string(),
        400 => format!("{label} rejected (HTTP 400)"),
        401 => format!("{label} unauthorized (HTTP 401)"),
        409 => format!("{label} conflict (HTTP 409)"),
        429 => format_retry_after(label, retry_after),
        0 => format!("{label} failed - API unreachable"),
        other => format!("{label} failed (HTTP {other})"),
    }
}

pub fn is_valid_card_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=64).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
}

#[derive(Debug)]
pub enum Command {
    FetchNow,
    RefreshCard(String),
    RetryService,
    PutSettings(serde_json::Value),
    SetCardShown {
        card_id: String,
        body: serde_json::Value,
    },
    /// Talk to another server from now on (the server list's switch).
    SetTarget(Target),
    /// This machine's remote access settings (`GET /api/access`).
    FetchAccess,
    SetLan(bool),
    /// HTTPS for other devices (this machine only).
    SetTls(bool),
    ResetKey(String),
    /// The port dialog's OK: keep this port, or move the daemon to it.
    SetPort(u16),
    /// Read-only local provider discovery (`GET /api/discover`).
    Discover,
    /// Batch-update shown cards and mark onboarding complete (`POST /api/cards/select`).
    SelectCards {
        shown: Vec<String>,
        dismiss_only: bool,
    },
}

/// Which llmquota server the worker talks to. Only the local one may be
/// started, and only a remote one sends a key (`X-LLMQuota-Key`).
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub base: String,
    pub key: Option<String>,
    /// An https:// server's certificate fingerprint, from its link.
    pub fp: Option<String>,
}

impl Target {
    pub fn local(base: String) -> Target {
        Target { base, key: None, fp: None }
    }
}

/// An agent for one server: an https:// one trusts only the certificate in
/// its link. No redirects, so a key never follows one elsewhere.
pub fn agent_for(fp: Option<&str>, read: Duration) -> ureq::Agent {
    let mut b = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(2)).timeout_read(read).redirects(0);
    if let Some(fp) = fp {
        b = b.tls_config(llmquota_core::pin::client_config(fp));
    }
    b.build()
}

/// The words for a connection that failed because the certificate isn't the
/// one in the link.
pub fn pin_problem(e: &ureq::Error) -> bool {
    e.to_string().contains("doesn't match its link")
}

#[derive(Debug)]
pub enum WorkerEvent {
    Status { text: String, ready: bool },
    Snapshot(Box<DashboardResponse>),
    ActionDone { card_id: Option<String>, message: String },
    /// A remote server's answer about its key: the role it grants, or the
    /// error code (`key_invalid`, `lan_off`, `too_many_attempts`, ...).
    Remote { role: Option<String>, problem: Option<String> },
    /// `GET /api/access` on this machine (keys, links, LAN switch).
    Access(serde_json::Value),
    /// The daemon on this machine moved port (from `endpoint.json`).
    LocalBase(String),
    /// The version the server reports (None from one too old to say).
    ServerVersion(Option<String>),
    /// The daemon rolled off `wanted` (another program holds it) onto `port`,
    /// and this client is the one to show the port dialog.
    PortPrompt { wanted: u16, port: u16 },
    /// Result of `GET /api/discover` on the local server.
    Discover(Result<DiscoverResponse, String>),
    /// Result of `POST /api/cards/select` on the local server.
    CardsSelected(Result<String, String>),
}

pub struct WorkerHandle {
    pub tx: mpsc::Sender<Command>,
    pub rx: mpsc::Receiver<WorkerEvent>,
}

/// `follow`: the daemon's data folder, whose `endpoint.json` says which port
/// the local daemon serves on (None when `--base-url` fixed the address).
pub fn spawn_worker(base_url: String, daemon: Option<PathBuf>, daemon_error: Option<String>, follow: Option<PathBuf>) -> WorkerHandle {
    spawn_worker_for(Target::local(base_url), daemon, daemon_error, follow)
}

/// As `spawn_worker`, talking to `start` from the first request. With a
/// remote server on screen at launch, the worker never polls (or starts) the
/// daemon on this computer before it hears about the server.
pub fn spawn_worker_for(start: Target, daemon: Option<PathBuf>, daemon_error: Option<String>, follow: Option<PathBuf>) -> WorkerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
    let (ev_tx, ev_rx) = mpsc::channel::<WorkerEvent>();
    thread::spawn(move || run_loop(start, daemon, daemon_error, follow, cmd_rx, ev_tx));
    WorkerHandle { tx: cmd_tx, rx: ev_rx }
}

pub const KEY_HEADER: &str = "X-LLMQuota-Key";

fn get_text(agent: &ureq::Agent, url: &str) -> (u16, String) {
    get_keyed(agent, url, None)
}

fn get_keyed(agent: &ureq::Agent, url: &str, key: Option<&str>) -> (u16, String) {
    let (code, body, _) = get_versioned(agent, url, key);
    (code, body)
}

/// The server's version, from the header on every llmquotad response.
pub const VERSION_HEADER: &str = "x-llmquota-version";

/// As `get_keyed`, with the server's version when it sent one.
fn get_versioned(agent: &ureq::Agent, url: &str, key: Option<&str>) -> (u16, String, Option<String>) {
    let mut req = agent.get(url).set("Accept", "application/json");
    if let Some(k) = key {
        req = req.set(KEY_HEADER, k);
    }
    let version = |res: &ureq::Response| res.header(VERSION_HEADER).map(str::to_owned);
    match req.call() {
        Ok(res) => {
            let code = res.status();
            let v = version(&res);
            let body = res.into_string().unwrap_or_default();
            (code, body, v)
        }
        Err(ureq::Error::Status(code, res)) => {
            let v = version(&res);
            let body = res.into_string().unwrap_or_default();
            (code, body, v)
        }
        // A certificate other than the link's reads as a refusal (495, as
        // nginx calls a certificate error), so the window asks for a new link.
        Err(e) if pin_problem(&e) => (495, r#"{"error":"cert_mismatch"}"#.into(), None),
        Err(ureq::Error::Transport(_)) => (0, String::new(), None),
    }
}

fn fetch_token(agent: &ureq::Agent, base: &str) -> Option<String> {
    let (code, body) = get_text(agent, &format!("{base}/api/session"));
    if code != 200 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    v.get("token")
        .and_then(|t| t.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn send_authed_json_once(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    token: &str,
    body: &str,
) -> (u16, Option<String>) {
    let req = match method {
        "PUT" => agent.put(url),
        _ => agent.post(url),
    };
    // A remote server takes its admin key instead of the local write token.
    let req = match token.strip_prefix("key:") {
        Some(key) => req.set(KEY_HEADER, key),
        None => req.set("Authorization", &format!("Bearer {token}")),
    };
    let res = req
        .set("Content-Type", "application/json")
        .set("Accept", "application/json")
        .send_string(body);
    match res {
        Ok(r) => (r.status(), None),
        Err(ureq::Error::Status(code, r)) => (code, r.header("retry-after").map(str::to_owned)),
        Err(ureq::Error::Transport(_)) => (0, None),
    }
}

fn call_with_token_retry(
    agent: &ureq::Agent,
    base: &str,
    token_cache: &mut Option<String>,
    method: &str,
    path: &str,
    body: &str,
) -> Result<(u16, Option<String>), &'static str> {
    if let Some(key) = token_cache.clone().filter(|t| t.starts_with("key:")) {
        return Ok(send_authed_json_once(agent, method, &format!("{base}{path}"), &key, body));
    }
    if token_cache.is_none() {
        *token_cache = fetch_token(agent, base);
    }
    let Some(first_token) = token_cache.clone() else {
        return Err("could not read /api/session token");
    };
    let url = format!("{base}{path}");
    let (mut code, mut retry) = send_authed_json_once(agent, method, &url, &first_token, body);
    if code == 401 {
        *token_cache = fetch_token(agent, base);
        if let Some(t2) = token_cache.clone() {
            let (c2, r2) = send_authed_json_once(agent, method, &url, &t2, body);
            code = c2;
            retry = r2;
            if code == 401 {
                *token_cache = None;
            }
        }
    }
    Ok((code, retry))
}

fn do_refresh_card(agent: &ureq::Agent, base: &str, token_cache: &mut Option<String>, card_id: &str) -> String {
    if !is_valid_card_id(card_id) {
        return format!("{card_id}: invalid card id");
    }
    let path = format!("/api/cards/{card_id}/refresh");
    match call_with_token_retry(agent, base, token_cache, "POST", &path, "{}") {
        Ok((code, retry)) => format!("{card_id}: {}", format_refresh_result(code, retry.as_deref())),
        Err(msg) => format!("{card_id}: {msg}"),
    }
}

fn do_put_settings(
    agent: &ureq::Agent,
    base: &str,
    token_cache: &mut Option<String>,
    patch: &serde_json::Value,
) -> (bool, String) {
    let body = serde_json::to_string(patch).unwrap_or_else(|_| "{}".to_string());
    match call_with_token_retry(agent, base, token_cache, "PUT", "/api/settings", &body) {
        Ok((code, retry)) => (
            (200..=299).contains(&code),
            format_write_result("settings update", "Settings updated", code, retry.as_deref()),
        ),
        Err(msg) => (false, format!("settings update: {msg}")),
    }
}

fn do_set_card_shown(
    agent: &ureq::Agent,
    base: &str,
    token_cache: &mut Option<String>,
    card_id: &str,
    body_val: &serde_json::Value,
) -> (bool, String) {
    if !is_valid_card_id(card_id) {
        return (false, format!("{card_id}: invalid card id"));
    }
    let verb = match body_val.get("shown").and_then(|v| v.as_bool()) {
        Some(false) => "hidden",
        Some(true) => "shown",
        None => "updated",
    };
    let ok_msg = format!("{card_id}: {verb}");
    let body = serde_json::to_string(body_val).unwrap_or_else(|_| "{}".to_string());
    let path = format!("/api/cards/{card_id}");
    match call_with_token_retry(agent, base, token_cache, "PUT", &path, &body) {
        Ok((code, retry)) => {
            let ok = (200..=299).contains(&code);
            let msg = if ok {
                ok_msg
            } else {
                format!(
                    "{card_id}: {}",
                    format_write_result("card update", "", code, retry.as_deref())
                )
            };
            (ok, msg)
        }
        Err(msg) => (false, format!("{card_id}: {msg}")),
    }
}

fn send_status(
    ev_tx: &mpsc::Sender<WorkerEvent>,
    last: &mut Option<String>,
    text: String,
    ready: bool,
) -> bool {
    if last.as_deref() != Some(text.as_str()) {
        *last = Some(text.clone());
        ev_tx.send(WorkerEvent::Status { text, ready }).is_ok()
    } else {
        true
    }
}

/// What the window says about a remote server's refusal, by error code.
pub fn key_problem_message(code: &str, alias: &str) -> String {
    match code {
        "key_required" | "key_invalid" => format!("{alias} rejected this computer's key. It may have been reset."),
        "lan_off" => format!("{alias} has LAN connections turned off."),
        "too_many_attempts" => "Too many wrong keys from this computer. Try again later.".into(),
        "tls_required" => format!("{alias} now uses HTTPS. Paste its new https:// link."),
        "cert_mismatch" => format!("{alias}'s certificate doesn't match the link this computer has. Paste its new link."),
        other => format!("{alias} refused this computer ({other})."),
    }
}

/// The error code in a remote server's refusal (401, 403 or 429).
fn refusal_code(status: u16, body: &str) -> Option<String> {
    let tls_required = status == 400 && body.contains("tls_required");
    if !matches!(status, 401 | 403 | 429 | 495) && !tls_required {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    v.get("error").and_then(|e| e.as_str()).map(str::to_owned).or_else(|| Some(format!("HTTP {status}")))
}

/// `base` with its port replaced (`http://127.0.0.1:8787` → `:8788`).
pub fn with_port(base: &str, port: u16) -> String {
    let (scheme, rest) = base.split_once("://").unwrap_or(("http", base));
    let host = match rest.rfind(':') {
        Some(i) if !rest[i..].contains(']') => &rest[..i],
        _ => rest,
    };
    format!("{scheme}://{host}:{port}")
}

fn run_loop(
    start: Target,
    daemon: Option<PathBuf>,
    daemon_error: Option<String>,
    follow: Option<PathBuf>,
    cmd_rx: mpsc::Receiver<Command>,
    ev_tx: mpsc::Sender<WorkerEvent>,
) {
    let mut agent = agent_for(start.fp.as_deref(), Duration::from_secs(15));
    let mut refresh_agent = agent_for(start.fp.as_deref(), Duration::from_secs(60));
    let mut base_url = start.base;
    let mut server_version: Option<String> = None;
    let mut token: Option<String> = start.key.as_ref().map(|k| format!("key:{k}"));
    let mut key: Option<String> = start.key;
    let mut role_known = false;
    let mut last_spawn_ms: Option<u64> = None;
    let mut first_spawn_ms: Option<u64> = None;
    let mut next_poll = Instant::now();
    let mut last_status: Option<String> = None;
    let mut pending_actions: Vec<(Option<String>, String)> = Vec::new();
    let mut port_checked = false;

    loop {
        let wait = next_poll
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(250));
        match cmd_rx.recv_timeout(wait) {
            Ok(cmd) => {
                let mut batch = vec![cmd];
                for c in cmd_rx.try_iter() {
                    batch.push(c);
                }
                for c in batch {
                    match c {
                        Command::FetchNow => {
                            last_status = None;
                            next_poll = Instant::now();
                        }
                        Command::RetryService => {
                            last_spawn_ms = None;
                            last_status = None;
                            next_poll = Instant::now();
                        }
                        Command::SetTarget(t) => {
                            agent = agent_for(t.fp.as_deref(), Duration::from_secs(15));
                            refresh_agent = agent_for(t.fp.as_deref(), Duration::from_secs(60));
                            base_url = t.base;
                            token = t.key.as_ref().map(|k| format!("key:{k}"));
                            key = t.key;
                            role_known = false;
                            last_spawn_ms = None;
                            first_spawn_ms = None;
                            last_status = None;
                            next_poll = Instant::now();
                        }
                        Command::FetchAccess => {
                            let (code, body) = get_text(&agent, &format!("{base_url}/api/access"));
                            if let (200, Ok(v)) = (code, serde_json::from_str::<serde_json::Value>(&body)) {
                                if ev_tx.send(WorkerEvent::Access(v)).is_err() {
                                    return;
                                }
                            }
                        }
                        Command::Discover => {
                            let res = if key.is_some() {
                                Err("discovery is local-only".into())
                            } else {
                                let (code, body) = get_text(&agent, &format!("{base_url}/api/discover"));
                                if code == 200 {
                                    serde_json::from_str::<DiscoverResponse>(&body)
                                        .map_err(|e| format!("invalid discovery response: {e}"))
                                } else {
                                    Err(format!("discovery failed (HTTP {code})"))
                                }
                            };
                            if ev_tx.send(WorkerEvent::Discover(res)).is_err() {
                                return;
                            }
                        }
                        Command::SelectCards { shown, dismiss_only } => {
                            let res = if key.is_some() {
                                Err("card selection is local-only".into())
                            } else {
                                let payload = if dismiss_only {
                                    serde_json::json!({ "dismiss_only": true })
                                } else {
                                    serde_json::json!({ "shown": shown })
                                };
                                let body_str = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
                                match call_with_token_retry(&refresh_agent, &base_url, &mut token, "POST", "/api/cards/select", &body_str) {
                                    Ok((200..=299, _)) => {
                                        if !dismiss_only {
                                            next_poll = Instant::now();
                                        }
                                        Ok(if dismiss_only {
                                            String::new()
                                        } else {
                                            format!("Updated cards ({} shown)", shown.len())
                                        })
                                    }
                                    Ok((code, retry)) => Err(format_write_result("card selection", "", code, retry.as_deref())),
                                    Err(msg) => Err(format!("card selection: {msg}")),
                                }
                            };
                            if ev_tx.send(WorkerEvent::CardsSelected(res)).is_err() {
                                return;
                            }
                        }
                        Command::SetLan(_) | Command::SetTls(_) | Command::ResetKey(_) => {
                            let (method, path, body, label) = match &c {
                                Command::SetLan(on) => ("PUT", "/api/access", format!(r#"{{"lan":{on}}}"#), "LAN connections"),
                                Command::SetTls(on) => ("PUT", "/api/access", format!(r#"{{"tls":{on}}}"#), "HTTPS"),
                                Command::ResetKey(role) => ("POST", "/api/access/reset", format!(r#"{{"key":"{role}"}}"#), "key reset"),
                                _ => unreachable!(),
                            };
                            let msg = match call_with_token_retry(&refresh_agent, &base_url, &mut token, method, path, &body) {
                                Ok((code, retry)) => format_write_result(
                                    label,
                                    match label {
                                        "key reset" => "Key reset: share the new link",
                                        "HTTPS" => "HTTPS updated: share the new links",
                                        _ => "LAN connections updated",
                                    },
                                    code,
                                    retry.as_deref(),
                                ),
                                Err(m) => format!("{label}: {m}"),
                            };
                            let (code, text) = get_text(&agent, &format!("{base_url}/api/access"));
                            if let (200, Ok(v)) = (code, serde_json::from_str::<serde_json::Value>(&text)) {
                                let _ = ev_tx.send(WorkerEvent::Access(v));
                            }
                            if ev_tx.send(WorkerEvent::ActionDone { card_id: None, message: msg }).is_err() {
                                return;
                            }
                        }
                        Command::SetPort(port) => {
                            let body = format!(r#"{{"port":{port}}}"#);
                            let msg = match call_with_token_retry(&refresh_agent, &base_url, &mut token, "PUT", "/api/access", &body) {
                                Ok((200, _)) if base_url.ends_with(&format!(":{port}")) => format!("Keeping port {port}"),
                                Ok((200, _)) => format!("llmquota now uses port {port}"),
                                Ok((409, _)) => format!("Port {port} is in use by another program"),
                                Ok((code, retry)) => format_write_result("Port", "Port saved", code, retry.as_deref()),
                                Err(m) => format!("Port: {m}"),
                            };
                            next_poll = Instant::now() + Duration::from_millis(1500);
                            if ev_tx.send(WorkerEvent::ActionDone { card_id: None, message: msg }).is_err() {
                                return;
                            }
                        }
                        Command::RefreshCard(id) => {
                            let msg = do_refresh_card(&refresh_agent, &base_url, &mut token, &id);
                            if ev_tx
                                .send(WorkerEvent::ActionDone { card_id: Some(id), message: msg })
                                .is_err()
                            {
                                return;
                            }
                            next_poll = Instant::now();
                        }
                        Command::PutSettings(patch) => {
                            let (ok, msg) = do_put_settings(&refresh_agent, &base_url, &mut token, &patch);
                            if ok {
                                pending_actions.push((None, msg));
                                next_poll = Instant::now();
                            } else if ev_tx
                                .send(WorkerEvent::ActionDone { card_id: None, message: msg })
                                .is_err()
                            {
                                return;
                            }
                        }
                        Command::SetCardShown { card_id, body } => {
                            let (ok, msg) =
                                do_set_card_shown(&refresh_agent, &base_url, &mut token, &card_id, &body);
                            if ok {
                                pending_actions.push((Some(card_id), msg));
                                next_poll = Instant::now();
                            } else if ev_tx
                                .send(WorkerEvent::ActionDone {
                                    card_id: Some(card_id),
                                    message: msg,
                                })
                                .is_err()
                            {
                                return;
                            }
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if Instant::now() < next_poll {
            continue;
        }
        // The local daemon says in endpoint.json which port it serves on.
        if let (Some(dir), None) = (&follow, &key) {
            if let Some(p) = llmquota_platform::endpoint_port(dir) {
                let moved = with_port(&base_url, p);
                if moved != base_url {
                    base_url = moved;
                    token = None;
                    last_status = None;
                    if ev_tx.send(WorkerEvent::LocalBase(base_url.clone())).is_err() {
                        return;
                    }
                }
            }
        }

        let (code, body, version) = get_versioned(&agent, &format!("{base_url}/api/quota-state?format=json"), key.as_deref());
        // The server's version, for the title: sent when it changes (a new
        // server, or the same one updated).
        if code != 0 && version != server_version {
            server_version = version.clone();
            if ev_tx.send(WorkerEvent::ServerVersion(version)).is_err() {
                return;
            }
        }
        if let Some(problem) = key.as_ref().and(refusal_code(code, &body)) {
            role_known = false;
            if ev_tx.send(WorkerEvent::Remote { role: None, problem: Some(problem.clone()) }).is_err() {
                return;
            }
            if !send_status(&ev_tx, &mut last_status, key_problem_message(&problem, "The server"), false) {
                return;
            }
            // Don't hammer a server that refuses this key: retry in 5 minutes or on Retry.
            next_poll = Instant::now() + Duration::from_secs(300);
            continue;
        }
        if code == 200 && key.is_some() && !role_known {
            let (c, b) = get_keyed(&agent, &format!("{base_url}/api/access"), key.as_deref());
            let role = (c == 200).then(|| serde_json::from_str::<serde_json::Value>(&b).ok()).flatten().and_then(|v| v["role"].as_str().map(str::to_owned));
            role_known = true;
            if ev_tx.send(WorkerEvent::Remote { role, problem: None }).is_err() {
                return;
            }
        }
        let delay = match classify_quota_response(code, &body) {
            PollOutcome::Ready(d) => {
                last_spawn_ms = None;
                first_spawn_ms = None;
                if ev_tx.send(WorkerEvent::Snapshot(Box::new(d))).is_err() {
                    return;
                }
                // Once per run: did the local daemon roll off a busy port?
                if key.is_none() && !port_checked {
                    port_checked = true;
                    let (c, b) = get_text(&agent, &format!("{base_url}/api/access?claim=1"));
                    if let (200, Ok(v)) = (c, serde_json::from_str::<serde_json::Value>(&b)) {
                        let num = |k: &str| v[k].as_u64().and_then(|p| u16::try_from(p).ok());
                        if let (true, Some(wanted), Some(port)) = (v["port_prompt"] == true, num("port_wanted"), num("port")) {
                            if ev_tx.send(WorkerEvent::PortPrompt { wanted, port }).is_err() {
                                return;
                            }
                        }
                    }
                }
                if !send_status(&ev_tx, &mut last_status, format!("Connected ({base_url})"), true) {
                    return;
                }
                Duration::from_secs(15)
            }
            PollOutcome::StatePending => {
                if !send_status(
                    &ev_tx,
                    &mut last_status,
                    "API up - waiting for scraper first snapshot (state.json) ...".into(),
                    false,
                ) {
                    return;
                }
                Duration::from_secs(3)
            }
            PollOutcome::Offline => {
                let text = if code == 200 {
                    "API returned an unreadable quota snapshot - retrying".into()
                } else if code != 0 {
                    format!("API responded HTTP {code} - retrying")
                } else if key.is_some() {
                    // A remote server is never started from here.
                    format!("Can't reach {base_url}. It may be off, or its LAN connections are off.")
                } else if should_spawn(false, last_spawn_ms, now_ms()) {
                    match &daemon {
                        Some(exe) => {
                            let now = now_ms();
                            last_spawn_ms = Some(now);
                            match llmquota_platform::launch_daemon(exe, None) {
                                Ok(()) => {
                                    if first_spawn_ms.is_none() {
                                        first_spawn_ms = Some(now);
                                    }
                                    format!("Started {}", exe.display())
                                }
                                Err(e) => format!("Could not launch {}: {e}", exe.display()),
                            }
                        }
                        None => daemon_error
                            .clone()
                            .unwrap_or_else(|| "API offline - llmquotad not found (pass --daemon or set LLMQUOTAD)".into()),
                    }
                } else {
                    let long_wait = first_spawn_ms
                        .map(|t| now_ms().saturating_sub(t) > 45_000)
                        .unwrap_or(false);
                    if long_wait {
                        format!("Service did not answer on {base_url} after 45s - check the newest llmquotad log in the data folder")
                    } else {
                        format!("Waiting for llmquota API on {base_url} ...")
                    }
                };
                if !send_status(&ev_tx, &mut last_status, text, false) {
                    return;
                }
                Duration::from_secs(2)
            }
        };
        for (card_id, message) in pending_actions.drain(..) {
            if ev_tx.send(WorkerEvent::ActionDone { card_id, message }).is_err() {
                return;
            }
        }
        next_poll = Instant::now() + delay;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fixture_json;

    #[test]
    fn with_port_swaps_only_the_port() {
        assert_eq!(with_port("http://127.0.0.1:8787", 8788), "http://127.0.0.1:8788");
        assert_eq!(with_port("http://localhost", 9000), "http://localhost:9000");
        assert_eq!(with_port("http://[::1]:8787", 8790), "http://[::1]:8790");
        assert_eq!(with_port("http://[::1]", 8790), "http://[::1]:8790");
    }

    #[test]
    fn classify_quota_response_handles_all_states() {
        match classify_quota_response(200, fixture_json()) {
            PollOutcome::Ready(d) => {
                assert_eq!(d.state.buckets.len(), 7);
                assert_eq!(d.cards.len(), 3);
            }
            _ => panic!("expected Ready for 200 fixture"),
        }
        assert!(matches!(
            classify_quota_response(503, "{\"error\":\"state_unavailable\"}"),
            PollOutcome::StatePending
        ));
        assert!(matches!(classify_quota_response(200, "<html>bad</html>"), PollOutcome::Offline));
        assert!(matches!(classify_quota_response(500, "{}"), PollOutcome::Offline));
        match classify_quota_response(200, "{}") {
            PollOutcome::Ready(d) => assert_eq!(d.state.buckets.len(), 0),
            _ => panic!("empty object uses serde defaults"),
        }
    }

    #[test]
    fn dashboard_snapshot_accepts_fractional_activity_milliseconds() {
        let body = r#"{"state":{"usage_pulse":{"providers":[{"provider":"gemini",
            "end_ms":1762000005000,"last_activity_ms":1762000000000.5}]}}}"#;
        let PollOutcome::Ready(dashboard) = classify_quota_response(200, body) else {
            panic!("expected a valid quota snapshot")
        };
        assert_eq!(
            dashboard.state.usage_pulse.unwrap().providers[0].last_activity_ms,
            Some(1762000000000.5)
        );
    }

    #[test]
    fn refresh_result_messages_cover_rate_limit_and_errors() {
        assert_eq!(format_refresh_result(200, None), "refreshed");
        assert_eq!(
            format_refresh_result(429, Some("8")),
            "refresh rate limited - retry in 8s"
        );
        assert_eq!(
            format_refresh_result(429, Some("7.2")),
            "refresh rate limited - retry in 8s"
        );
        assert_eq!(
            format_refresh_result(429, None),
            "refresh rate limited - retry shortly"
        );
        assert_eq!(
            format_refresh_result(409, None),
            "refresh rejected: snapshot is mock data (HTTP 409)"
        );
        assert_eq!(format_refresh_result(0, None), "refresh failed - API unreachable");
        assert_eq!(format_refresh_result(403, None), "refresh failed (HTTP 403)");
    }

    #[test]
    fn offline_worker_emits_status_without_root_and_stops_on_drop() {
        // Port 1 on loopback refuses TCP immediately; daemon None guarantees 0 process spawns.
        let handle = spawn_worker("http://127.0.0.1:1".into(), None, Some("no root configured".into()), None);
        let mut got_status = false;
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            if let Ok(ev) = handle.rx.recv_timeout(Duration::from_millis(500)) {
                if let WorkerEvent::Status { text, ready } = ev {
                    assert!(!ready);
                    assert_eq!(text, "no root configured");
                    got_status = true;
                    break;
                }
            }
        }
        assert!(got_status, "worker did not emit offline status within 4s");
        drop(handle.tx);
        drop(handle.rx);
        thread::sleep(Duration::from_millis(100));
    }

    #[test]
    fn write_result_and_card_id_validation() {
        assert_eq!(
            format_write_result("settings update", "Settings updated", 200, None),
            "Settings updated"
        );
        assert_eq!(
            format_write_result("card update", "ok", 201, None),
            "ok"
        );
        assert_eq!(
            format_write_result("settings update", "Settings updated", 400, None),
            "settings update rejected (HTTP 400)"
        );
        assert_eq!(
            format_write_result("settings update", "Settings updated", 401, None),
            "settings update unauthorized (HTTP 401)"
        );
        assert_eq!(
            format_write_result("settings update", "Settings updated", 409, None),
            "settings update conflict (HTTP 409)"
        );
        assert_eq!(
            format_write_result("settings update", "Settings updated", 429, Some("4.1")),
            "settings update rate limited - retry in 5s"
        );
        assert_eq!(
            format_write_result("settings update", "Settings updated", 0, None),
            "settings update failed - API unreachable"
        );
        assert_eq!(
            format_write_result("card update", "ok", 302, None),
            "card update failed (HTTP 302)"
        );

        assert!(is_valid_card_id("deepseek"));
        assert!(is_valid_card_id("gemini-app"));
        assert!(is_valid_card_id("z_ai_1"));
        assert!(!is_valid_card_id(""));
        assert!(!is_valid_card_id("../evil"));
        assert!(!is_valid_card_id("a/b"));
        assert!(!is_valid_card_id("DeepSeek"));
        assert!(!is_valid_card_id("-bad"));
    }

    #[derive(Debug)]
    struct RecordedReq {
        method: String,
        path: String,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl RecordedReq {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        }
    }

    struct LoopbackServer {
        base_url: String,
        addr: std::net::SocketAddr,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        recorded: std::sync::Arc<std::sync::Mutex<Vec<RecordedReq>>>,
        join: Option<thread::JoinHandle<()>>,
    }

    impl LoopbackServer {
        fn start<F>(handler: F) -> Self
        where
            F: Fn(&RecordedReq) -> (u16, &'static str, &'static str, String) + Send + 'static,
        {
            use std::io::{Read, Write};
            use std::net::TcpListener;
            use std::sync::{
                atomic::{AtomicBool, Ordering},
                Arc, Mutex,
            };

            let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
            let addr = listener.local_addr().expect("local_addr");
            let stop = Arc::new(AtomicBool::new(false));
            let recorded = Arc::new(Mutex::new(Vec::new()));
            let stop_c = Arc::clone(&stop);
            let rec_c = Arc::clone(&recorded);

            let join = thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop_c.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = stream else { break };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 1024];
                    let mut header_end = None;
                    while header_end.is_none() {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                buf.extend_from_slice(&chunk[..n]);
                                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                    header_end = Some(pos);
                                }
                            }
                        }
                    }
                    let Some(hend) = header_end else { continue };
                    let head_str = String::from_utf8_lossy(&buf[..hend]).to_string();
                    let mut lines = head_str.split("\r\n");
                    let req_line = lines.next().unwrap_or("");
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let path = parts.next().unwrap_or("").to_string();
                    let mut headers = Vec::new();
                    let mut content_len: usize = 0;
                    for line in lines {
                        if let Some((k, v)) = line.split_once(':') {
                            let k = k.trim().to_string();
                            let v = v.trim().to_string();
                            if k.eq_ignore_ascii_case("content-length") {
                                content_len = v.parse().unwrap_or(0);
                            }
                            headers.push((k, v));
                        }
                    }
                    let body_start = hend + 4;
                    while buf.len() < body_start + content_len {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => buf.extend_from_slice(&chunk[..n]),
                        }
                    }
                    let body = String::from_utf8_lossy(
                        &buf[body_start..(body_start + content_len).min(buf.len())],
                    )
                    .to_string();

                    let req = RecordedReq {
                        method,
                        path,
                        headers,
                        body,
                    };
                    let (status, reason, extra_hdrs, resp_body) = handler(&req);
                    rec_c.lock().unwrap().push(req);

                    let resp = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n{extra_hdrs}\r\n{resp_body}",
                        resp_body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            });

            Self {
                base_url: format!("http://{addr}"),
                addr,
                stop,
                recorded,
                join: Some(join),
            }
        }
    }

    impl Drop for LoopbackServer {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = std::net::TcpStream::connect(self.addr);
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    fn recv_until<F>(rx: &mpsc::Receiver<WorkerEvent>, mut pred: F) -> WorkerEvent
    where
        F: FnMut(&WorkerEvent) -> bool,
    {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(250)) {
                if pred(&ev) {
                    return ev;
                }
            }
        }
        panic!("timed out waiting for expected WorkerEvent");
    }

    #[test]
    fn worker_put_writes_use_lazy_token_retry_no_origin_and_reload_on_success() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let session_calls = AtomicUsize::new(0);
        let settings_calls = AtomicUsize::new(0);

        let srv = LoopbackServer::start(move |req| match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/quota-state?format=json") => (200, "OK", "", "{}".to_string()),
            ("GET", "/api/session") => {
                let n = session_calls.fetch_add(1, Ordering::SeqCst);
                let tok = if n == 0 { "tok-1" } else { "tok-2" };
                (200, "OK", "", format!("{{\"token\":\"{tok}\"}}"))
            }
            ("PUT", "/api/settings") => {
                let n = settings_calls.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    // Force a single 401 token refresh & retry
                    (401, "Unauthorized", "", "{\"ok\":false}".to_string())
                } else if n == 1 {
                    (200, "OK", "", "{\"ok\":true}".to_string())
                } else {
                    (429, "Too Many Requests", "Retry-After: 5\r\n", "{}".to_string())
                }
            }
            ("PUT", "/api/cards/deepseek") => (200, "OK", "", "{\"ok\":true}".to_string()),
            _ => (404, "Not Found", "", "{}".to_string()),
        });

        let handle = spawn_worker(srv.base_url.clone(), None, None, None);

        // Wait for initial Snapshot + Connected status
        recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Snapshot(_)));

        // 1. PutSettings hits 401 on tok-1, refreshes /api/session -> tok-2, succeeds on retry & reloads
        // Snapshot must publish before ActionDone so UI controls never re-enable on stale state.
        handle
            .tx
            .send(Command::PutSettings(serde_json::json!({ "view_seconds": 3600 })))
            .unwrap();
        match recv_until(&handle.rx, |ev| {
            matches!(ev, WorkerEvent::Snapshot(_) | WorkerEvent::ActionDone { .. })
        }) {
            WorkerEvent::Snapshot(_) => {}
            other => panic!("expected Snapshot before ActionDone, got {other:?}"),
        }
        match recv_until(&handle.rx, |ev| {
            matches!(ev, WorkerEvent::Snapshot(_) | WorkerEvent::ActionDone { .. })
        }) {
            WorkerEvent::ActionDone { card_id, message } => {
                assert_eq!(card_id, None);
                assert_eq!(message, "Settings updated");
            }
            other => panic!("expected ActionDone after Snapshot, got {other:?}"),
        }

        // 2. SetCardShown reuses cached tok-2, returns 200 -> reloads Snapshot first, then "deepseek: hidden"
        handle
            .tx
            .send(Command::SetCardShown {
                card_id: "deepseek".into(),
                body: serde_json::json!({ "id": "deepseek", "shown": false }),
            })
            .unwrap();
        match recv_until(&handle.rx, |ev| {
            matches!(ev, WorkerEvent::Snapshot(_) | WorkerEvent::ActionDone { .. })
        }) {
            WorkerEvent::Snapshot(_) => {}
            other => panic!("expected Snapshot before ActionDone, got {other:?}"),
        }
        match recv_until(&handle.rx, |ev| {
            matches!(ev, WorkerEvent::Snapshot(_) | WorkerEvent::ActionDone { .. })
        }) {
            WorkerEvent::ActionDone { card_id, message } => {
                assert_eq!(card_id.as_deref(), Some("deepseek"));
                assert_eq!(message, "deepseek: hidden");
            }
            other => panic!("expected ActionDone after Snapshot, got {other:?}"),
        }

        // 3. Invalid card_id rejected locally without hitting the server
        handle
            .tx
            .send(Command::SetCardShown {
                card_id: "../bad".into(),
                body: serde_json::json!({ "shown": true }),
            })
            .unwrap();
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::ActionDone { .. })) {
            WorkerEvent::ActionDone { card_id, message } => {
                assert_eq!(card_id.as_deref(), Some("../bad"));
                assert_eq!(message, "../bad: invalid card id");
            }
            _ => unreachable!(),
        }

        // 4. Rate-limited PutSettings reports Retry-After safely and does NOT trigger extra reload
        handle
            .tx
            .send(Command::PutSettings(serde_json::json!({ "smart_quiet": true })))
            .unwrap();
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::ActionDone { .. })) {
            WorkerEvent::ActionDone { card_id, message } => {
                assert_eq!(card_id, None);
                assert_eq!(message, "settings update rate limited - retry in 5s");
            }
            _ => unreachable!(),
        }
        assert!(
            handle.rx.recv_timeout(Duration::from_millis(350)).is_err(),
            "failed write must not trigger immediate snapshot reload"
        );

        drop(handle.tx);
        drop(handle.rx);

        let reqs = srv.recorded.lock().unwrap();
        let puts: Vec<&RecordedReq> = reqs.iter().filter(|r| r.method == "PUT").collect();
        assert_eq!(puts.len(), 4);
        assert_eq!(puts[0].path, "/api/settings");
        assert_eq!(puts[0].header("authorization"), Some("Bearer tok-1"));
        assert_eq!(puts[0].header("origin"), None);
        assert_eq!(puts[1].path, "/api/settings");
        assert_eq!(puts[1].header("authorization"), Some("Bearer tok-2"));
        assert_eq!(puts[1].header("content-type"), Some("application/json"));
        assert_eq!(puts[1].header("origin"), None);
        assert!(puts[1].body.contains("\"view_seconds\":3600"));
        assert_eq!(puts[2].path, "/api/cards/deepseek");
        assert_eq!(puts[2].header("authorization"), Some("Bearer tok-2"));
        assert_eq!(puts[2].header("origin"), None);
        assert!(puts[2].body.contains("\"shown\":false"));

        // Exactly 2 /api/session fetches total (lazy initial + one 401 refresh)
        let session_gets = reqs
            .iter()
            .filter(|r| r.method == "GET" && r.path == "/api/session")
            .count();
        assert_eq!(session_gets, 2);
    }

    #[test]
    fn worker_refuses_redirects_and_hides_error_bodies() {
        let srv = LoopbackServer::start(move |req| match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/quota-state?format=json") => (200, "OK", "", "{}".to_string()),
            ("GET", "/api/session") => (200, "OK", "", "{\"token\":\"tok-safe\"}".to_string()),
            ("PUT", "/api/settings") => (
                302,
                "Found",
                "Location: http://127.0.0.1:9/evil\r\n",
                "REDIRECT_SECRET".to_string(),
            ),
            ("PUT", "/api/cards/openai") => (
                400,
                "Bad Request",
                "",
                "{\"errors\":[\"INTERNAL_SECRET_DETAIL\"]}".to_string(),
            ),
            _ => (404, "Not Found", "", "{}".to_string()),
        });

        let handle = spawn_worker(srv.base_url.clone(), None, None, None);
        recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Snapshot(_)));

        handle
            .tx
            .send(Command::PutSettings(serde_json::json!({ "refresh_seconds": 30 })))
            .unwrap();
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::ActionDone { .. })) {
            WorkerEvent::ActionDone { message, .. } => {
                assert_eq!(message, "settings update failed (HTTP 302)");
                assert!(!message.contains("REDIRECT_SECRET"));
            }
            _ => unreachable!(),
        }

        handle
            .tx
            .send(Command::SetCardShown {
                card_id: "openai".into(),
                body: serde_json::json!({ "id": "openai", "shown": true }),
            })
            .unwrap();
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::ActionDone { .. })) {
            WorkerEvent::ActionDone { card_id, message } => {
                assert_eq!(card_id.as_deref(), Some("openai"));
                assert_eq!(message, "openai: card update rejected (HTTP 400)");
                assert!(!message.contains("INTERNAL_SECRET_DETAIL"));
            }
            _ => unreachable!(),
        }

        assert!(
            handle.rx.recv_timeout(Duration::from_millis(350)).is_err(),
            "302/400 failed writes must not trigger immediate snapshot reload"
        );
        drop(handle.tx);
        drop(handle.rx);
    }

    #[test]
    fn fetch_now_reemits_pending_status_and_write_completes_after_pending_poll() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let polls = AtomicUsize::new(0);

        let srv = LoopbackServer::start(move |req| match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/quota-state?format=json") => {
                let n = polls.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    (200, "OK", "", "{}".to_string())
                } else {
                    (503, "Service Unavailable", "", "{\"error\":\"state_unavailable\"}".to_string())
                }
            }
            ("GET", "/api/session") => (200, "OK", "", "{\"token\":\"tok-1\"}".to_string()),
            ("PUT", "/api/settings") => (200, "OK", "", "{\"ok\":true}".to_string()),
            _ => (404, "Not Found", "", "{}".to_string()),
        });

        let handle = spawn_worker(srv.base_url.clone(), None, None, None);
        recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Snapshot(_)));

        // Succeeding write whose follow-up snapshot attempt gets 503 still emits Status then ActionDone.
        handle
            .tx
            .send(Command::PutSettings(serde_json::json!({ "refresh_seconds": 30 })))
            .unwrap();
        match recv_until(&handle.rx, |ev| {
            matches!(ev, WorkerEvent::Status { ready: false, .. } | WorkerEvent::ActionDone { .. })
        }) {
            WorkerEvent::Status { ready, .. } => assert!(!ready),
            other => panic!("expected pending Status before ActionDone, got {other:?}"),
        }
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::ActionDone { .. })) {
            WorkerEvent::ActionDone { card_id, message } => {
                assert_eq!(card_id, None);
                assert_eq!(message, "Settings updated");
            }
            _ => unreachable!(),
        }

        // Manual FetchNow while already pending must re-emit Status even with identical text.
        handle.tx.send(Command::FetchNow).unwrap();
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Status { ready: false, .. })) {
            WorkerEvent::Status { ready, .. } => assert!(!ready),
            _ => unreachable!(),
        }

        drop(handle.tx);
        drop(handle.rx);
    }

    /// A remote server: the key rides on every request, a refusal is
    /// reported by code, the role comes from /api/access, admin writes carry
    /// the key instead of the write token, and the daemon is never started.
    /// Against a running llmquotad with HTTPS on (LQ_HTTPS_TEST_LINK = its
    /// read-only https:// link).
    #[test]
    fn https_link_pins_the_certificate() {
        let Ok(raw) = std::env::var("LQ_HTTPS_TEST_LINK") else { return };
        let l = llmquota_core::link::Link::parse(&raw).unwrap();
        let url = format!("{}/api/access", l.base_url());
        let ok = get_keyed(&agent_for(l.fp.as_deref(), Duration::from_secs(5)), &url, Some(&l.key));
        assert_eq!(ok.0, 200, "{}", ok.1);
        assert!(ok.1.contains(r#""role":"read""#));
        let wrong = "A".repeat(llmquota_core::link::FP_LEN);
        let bad = get_keyed(&agent_for(Some(&wrong), Duration::from_secs(5)), &url, Some(&l.key));
        assert_eq!(refusal_code(bad.0, &bad.1).as_deref(), Some("cert_mismatch"));
        // The http:// link to the same server gets a clear refusal.
        let plain = get_keyed(&agent_for(None, Duration::from_secs(5)), &url.replacen("https://", "http://", 1), Some(&l.key));
        assert_eq!(refusal_code(plain.0, &plain.1).as_deref(), Some("tls_required"));
    }

    #[test]
    fn https_refusals_ask_for_a_new_link() {
        assert_eq!(refusal_code(495, r#"{"error":"cert_mismatch"}"#).as_deref(), Some("cert_mismatch"));
        assert_eq!(refusal_code(400, r#"{"ok":false,"error":"tls_required"}"#).as_deref(), Some("tls_required"));
        assert_eq!(refusal_code(400, r#"{"ok":false,"errors":["bad body"]}"#), None);
        assert!(key_problem_message("tls_required", "Office").contains("https://"));
        assert!(key_problem_message("cert_mismatch", "Office").starts_with("Office's certificate"));
    }

    #[test]
    fn remote_target_sends_the_key_and_reports_refusals() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let refuse = std::sync::Arc::new(AtomicBool::new(true));
        let r2 = refuse.clone();
        let srv = LoopbackServer::start(move |req| match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/quota-state?format=json") if r2.load(Ordering::SeqCst) => (401, "Unauthorized", "", "{\"ok\":false,\"error\":\"key_invalid\"}".to_string()),
            ("GET", "/api/quota-state?format=json") => (200, "OK", "", "{}".to_string()),
            ("GET", "/api/access") => (200, "OK", "", "{\"ok\":true,\"local\":false,\"role\":\"admin\"}".to_string()),
            ("PUT", "/api/settings") => (200, "OK", "", "{\"ok\":true}".to_string()),
            _ => (404, "Not Found", "", "{}".to_string()),
        });
        let handle = spawn_worker("http://127.0.0.1:1".into(), None, Some("no daemon".into()), None);
        handle.tx.send(Command::SetTarget(Target { base: srv.base_url.clone(), key: Some("KEY1".into()), fp: None })).unwrap();
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Remote { .. })) {
            WorkerEvent::Remote { role, problem } => assert_eq!((role, problem.as_deref()), (None, Some("key_invalid"))),
            _ => unreachable!(),
        }
        refuse.store(false, Ordering::SeqCst);
        handle.tx.send(Command::RetryService).unwrap();
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Remote { role: Some(_), .. })) {
            WorkerEvent::Remote { role, problem } => assert_eq!((role.as_deref(), problem), (Some("admin"), None)),
            _ => unreachable!(),
        }
        recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Snapshot(_)));
        handle.tx.send(Command::PutSettings(serde_json::json!({ "refresh_seconds": 30 }))).unwrap();
        recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::ActionDone { .. }));
        let reqs = srv.recorded.lock().unwrap();
        assert!(reqs.iter().all(|r| r.header("x-llmquota-key") == Some("KEY1")), "every request carries the key");
        assert!(reqs.iter().all(|r| r.header("authorization").is_none() && r.path != "/api/session"), "no write token for a remote server");
        assert!(reqs.iter().any(|r| r.method == "PUT"));
        assert_eq!(key_problem_message("lan_off", "Office"), "Office has LAN connections turned off.");
    }

    #[test]
    fn health_shutdown_flag_parsing() {
        assert!(health_says_shutting_down(200, r#"{"ok":true,"shutting_down":true}"#));
        assert!(!health_says_shutting_down(200, r#"{"ok":true}"#));
        assert!(!health_says_shutting_down(200, r#"{"shutting_down":false}"#));
        assert!(!health_says_shutting_down(503, r#"{"shutting_down":true}"#));
        assert!(!health_says_shutting_down(200, "not json"));
    }

    /// Opened on a remote server, the worker's first request goes there: the
    /// daemon on this computer is never polled or started for it.
    #[test]
    fn starting_on_a_remote_server_never_starts_the_daemon() {
        let handle = spawn_worker_for(
            Target { base: "http://127.0.0.1:1".into(), key: Some("KEY1".into()), fp: None },
            Some(PathBuf::from("/nonexistent/llmquotad")),
            None,
            None,
        );
        match recv_until(&handle.rx, |ev| matches!(ev, WorkerEvent::Status { ready: false, .. })) {
            WorkerEvent::Status { text, .. } => assert!(text.starts_with("Can't reach http://127.0.0.1:1"), "{text}"),
            _ => unreachable!(),
        }
    }
}
