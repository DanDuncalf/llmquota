use crate::model::DashboardResponse;
use crate::service::{now_ms, resolve_node_program, should_spawn, spawn_service_detached};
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

pub fn format_refresh_result(status: u16, retry_after: Option<&str>) -> String {
    match status {
        200 => "refreshed".to_string(),
        401 => "refresh unauthorized (HTTP 401)".to_string(),
        409 => "refresh rejected: snapshot is mock data (HTTP 409)".to_string(),
        429 => {
            let sec = retry_after
                .and_then(|s| s.trim().parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n > 0.0);
            match sec {
                Some(s) => format!("refresh rate limited - retry in {}s", s.ceil() as u64),
                None => "refresh rate limited - retry shortly".to_string(),
            }
        }
        0 => "refresh failed - API unreachable".to_string(),
        other => format!("refresh failed (HTTP {other})"),
    }
}

#[derive(Debug)]
pub enum Command {
    FetchNow,
    RefreshCard(String),
    RetryService,
}

#[derive(Debug)]
pub enum WorkerEvent {
    Status { text: String, ready: bool },
    Snapshot(Box<DashboardResponse>),
    ActionDone { card_id: Option<String>, message: String },
}

pub struct WorkerHandle {
    pub tx: mpsc::Sender<Command>,
    pub rx: mpsc::Receiver<WorkerEvent>,
}

pub fn spawn_worker(base_url: String, repo_root: Option<PathBuf>, repo_error: Option<String>) -> WorkerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
    let (ev_tx, ev_rx) = mpsc::channel::<WorkerEvent>();
    thread::spawn(move || run_loop(base_url, repo_root, repo_error, cmd_rx, ev_tx));
    WorkerHandle { tx: cmd_tx, rx: ev_rx }
}

fn get_text(agent: &ureq::Agent, url: &str) -> (u16, String) {
    match agent.get(url).set("Accept", "application/json").call() {
        Ok(res) => {
            let code = res.status();
            let body = res.into_string().unwrap_or_default();
            (code, body)
        }
        Err(ureq::Error::Status(code, res)) => {
            let body = res.into_string().unwrap_or_default();
            (code, body)
        }
        Err(ureq::Error::Transport(_)) => (0, String::new()),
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

fn post_refresh_once(agent: &ureq::Agent, base: &str, token: &str, card_id: &str) -> (u16, Option<String>) {
    let url = format!("{base}/api/cards/{card_id}/refresh");
    let res = agent
        .post(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .send_string("{}");
    match res {
        Ok(r) => (r.status(), None),
        Err(ureq::Error::Status(code, r)) => (code, r.header("retry-after").map(str::to_owned)),
        Err(ureq::Error::Transport(_)) => (0, None),
    }
}

fn do_refresh_card(agent: &ureq::Agent, base: &str, token_cache: &mut Option<String>, card_id: &str) -> String {
    if token_cache.is_none() {
        *token_cache = fetch_token(agent, base);
    }
    let Some(first_token) = token_cache.clone() else {
        return format!("{card_id}: could not read /api/session token");
    };
    let (mut code, mut retry) = post_refresh_once(agent, base, &first_token, card_id);
    if code == 401 {
        *token_cache = fetch_token(agent, base);
        if let Some(t2) = token_cache.clone() {
            let (c2, r2) = post_refresh_once(agent, base, &t2, card_id);
            code = c2;
            retry = r2;
        }
    }
    format!("{card_id}: {}", format_refresh_result(code, retry.as_deref()))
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

fn run_loop(
    base_url: String,
    repo_root: Option<PathBuf>,
    repo_error: Option<String>,
    cmd_rx: mpsc::Receiver<Command>,
    ev_tx: mpsc::Sender<WorkerEvent>,
) {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(15))
        .redirects(0)
        .build();
    let refresh_agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(60))
        .redirects(0)
        .build();
    let node_bin = resolve_node_program();
    let mut token: Option<String> = None;
    let mut last_spawn_ms: Option<u64> = None;
    let mut first_spawn_ms: Option<u64> = None;
    let mut next_poll = Instant::now();
    let mut last_status: Option<String> = None;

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
                        Command::FetchNow => next_poll = Instant::now(),
                        Command::RetryService => {
                            last_spawn_ms = None;
                            next_poll = Instant::now();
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
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if Instant::now() < next_poll {
            continue;
        }

        let (code, body) = get_text(&agent, &format!("{base_url}/api/quota-state?format=json"));
        let delay = match classify_quota_response(code, &body) {
            PollOutcome::Ready(d) => {
                last_spawn_ms = None;
                first_spawn_ms = None;
                if ev_tx.send(WorkerEvent::Snapshot(Box::new(d))).is_err() {
                    return;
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
                let text = if code != 0 {
                    format!("API responded HTTP {code} - retrying")
                } else if should_spawn(false, last_spawn_ms, now_ms()) {
                    match &repo_root {
                        Some(root) => {
                            let now = now_ms();
                            last_spawn_ms = Some(now);
                            match spawn_service_detached(root, &node_bin) {
                                Ok(()) => {
                                    if first_spawn_ms.is_none() {
                                        first_spawn_ms = Some(now);
                                    }
                                    format!("Started service.mjs in {}", root.display())
                                }
                                Err(e) => format!("Could not launch {node_bin} scripts/service.mjs: {e}"),
                            }
                        }
                        None => repo_error
                            .clone()
                            .unwrap_or_else(|| "API offline - repo root unknown (pass --repo-root or set LLMQUOTA_ROOT)".into()),
                    }
                } else {
                    let long_wait = first_spawn_ms
                        .map(|t| now_ms().saturating_sub(t) > 45_000)
                        .unwrap_or(false);
                    if long_wait {
                        "Service did not answer on :8787 after 45s - check data/service.log (port may be occupied)".into()
                    } else {
                        "Waiting for llmquota API on 127.0.0.1:8787 ...".into()
                    }
                };
                if !send_status(&ev_tx, &mut last_status, text, false) {
                    return;
                }
                Duration::from_secs(2)
            }
        };
        next_poll = Instant::now() + delay;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fixture_json;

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
        // Port 1 on loopback refuses TCP immediately; repo_root None guarantees 0 process spawns.
        let handle = spawn_worker("http://127.0.0.1:1".into(), None, Some("no root configured".into()));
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
}
