//! llmquota-app — the desktop viewer (spec M7). Finds the daemon on
//! `/api/health`, starts it if nothing answers (through the Launch at Login
//! entry when there is one, so its restart policy applies, else a detached
//! `llmquotad --background`), then shows the dashboard in a webview. Closing
//! the window leaves the daemon and tray running. A second launch brings the
//! open window to the front. Without a webview runtime it opens the browser.

#![cfg_attr(windows, windows_subsystem = "windows")]

use llmquota_platform::Probe;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;

const TITLE: &str = "LLM Quota Dashboard";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct WindowState {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        WindowState { x: f64::NAN, y: f64::NAN, width: 440.0, height: 600.0, maximized: false }
    }
}

fn load_state(path: &Path) -> WindowState {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<WindowState>(&b).ok()).filter(|s| s.width >= 200.0 && s.height >= 150.0).unwrap_or_default()
}

fn save_state(path: &Path, s: &WindowState) {
    if let Ok(text) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(path, text + "\n");
    }
}

/// Start the daemon: through the OS entry when installed, else detached.
fn start_daemon() -> Result<(), String> {
    let exe = llmquota_platform::sibling_exe("llmquotad").ok_or("llmquotad is not next to llmquota-app")?;
    llmquota_platform::launch_daemon(&exe, None).map_err(|e| format!("cannot start {}: {e}", exe.display()))
}

/// Wait for the daemon: 100 ms doubling to 1 s, for up to `limit`. The port
/// is read again each time, since a daemon just started writes `endpoint.json`.
fn wait_for_daemon(data: &Path, port: u16, limit: Duration) -> Probe {
    let end = Instant::now() + limit;
    let mut delay = Duration::from_millis(100);
    loop {
        let port = llmquota_platform::endpoint_port(data).unwrap_or(port);
        match llmquota_platform::probe(port, Duration::from_millis(500)) {
            Probe::Nothing if Instant::now() < end => {
                std::thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_secs(1));
            }
            other => return other,
        }
    }
}

fn error_page(message: &str) -> String {
    let esc = message.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<!doctype html><meta charset=utf-8><title>{TITLE}</title><body style=\"font:15px system-ui,sans-serif;margin:3em;color:#ddd;background:#111\"><h2>{TITLE} could not open</h2><p>{esc}</p></body>"
    )
}

/// What the window should show: the dashboard, or an error page.
enum Content {
    Url(String),
    Error(String),
}

fn resolve_content(data: &Path, port: u16) -> Content {
    let url = format!("http://127.0.0.1:{port}/");
    match llmquota_platform::probe(port, Duration::from_millis(500)) {
        Probe::Ours => Content::Url(url),
        Probe::Other => Content::Error(format!("Another program is using port {port}, so the dashboard cannot start there. Close that program, or set API_PORT in the .env file in your llmquota data folder.")),
        Probe::Nothing => {
            if let Err(e) = start_daemon() {
                return Content::Error(e);
            }
            match wait_for_daemon(data, port, Duration::from_secs(20)) {
                Probe::Ours => Content::Url(format!("http://127.0.0.1:{}/", llmquota_platform::local_port(data))),
                Probe::Other => Content::Error(format!("Another program answered on port {port} instead of the dashboard.")),
                Probe::Nothing => Content::Error(format!("The dashboard did not start within 20 seconds. Its log is the newest llmquotad-<date>.log in your llmquota data folder.")),
            }
        }
    }
}

fn main() {
    let layout = llmquota_core::paths::Layout::current();
    let _ = std::fs::create_dir_all(&layout.data);
    // Never read `.env` here: it holds provider keys, and only the daemon needs them.
    let port = llmquota_platform::local_port(&layout.data);

    // Single instance: the first copy holds viewer.lock and watches for
    // viewer.focus, which a second copy touches before it exits.
    let lock_path = layout.data.join("viewer.lock");
    let focus_path = layout.data.join("viewer.focus");
    let lock = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(&lock_path);
    let Ok(lock) = lock else { return };
    if lock.try_lock().is_err() {
        let _ = std::fs::write(&focus_path, b"");
        return;
    }
    let _ = std::fs::remove_file(&focus_path);

    let content = resolve_content(&layout.data, port);
    if !llmquota_platform::webview_runtime_present() {
        if let Content::Url(url) = &content {
            let _ = llmquota_platform::open_url(url);
        }
        return;
    }
    run_window(content, &layout.data.join("viewer.json"), &focus_path);
    drop(lock);
}

/// Messages the page sends through `window.ipc.postMessage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UserEvent {
    /// The dashboard's Always on top setting, for the view it shows now.
    OnTop(bool),
}

/// The page's message, if it is one the viewer knows (anything else is ignored).
fn parse_ipc(body: &str) -> Option<UserEvent> {
    match body {
        "on_top:1" => Some(UserEvent::OnTop(true)),
        "on_top:0" => Some(UserEvent::OnTop(false)),
        _ => None,
    }
}

fn run_window(content: Content, state_path: &PathBuf, focus_path: &Path) {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let mut state = load_state(state_path);
    let (icon_rgba, icon_w, icon_h) = llmquota_platform::icon_rgba();
    let window_icon = tao::window::Icon::from_rgba(icon_rgba, icon_w, icon_h).ok();
    let mut builder = WindowBuilder::new().with_title(TITLE).with_window_icon(window_icon).with_inner_size(LogicalSize::new(state.width, state.height)).with_maximized(state.maximized);
    if state.x.is_finite() && state.y.is_finite() {
        builder = builder.with_position(LogicalPosition::new(state.x, state.y));
    }
    let window = match builder.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("llmquota-app: cannot open a window: {e}");
            if let Content::Url(url) = &content {
                let _ = llmquota_platform::open_url(url);
            }
            return;
        }
    };
    let wb = match &content {
        Content::Url(url) => wry::WebViewBuilder::new().with_url(url),
        Content::Error(msg) => wry::WebViewBuilder::new().with_html(error_page(msg)),
    };
    let wb = wb
        .with_new_window_req_handler(|url, _| {
            if url.starts_with("https://") || url.starts_with("http://") {
                let _ = llmquota_platform::open_url(&url);
            }
            wry::NewWindowResponse::Deny
        })
        .with_ipc_handler(move |req| {
            if let Some(ev) = parse_ipc(req.body()) {
                let _ = proxy.send_event(ev);
            }
        });
    #[cfg(not(any(windows, target_os = "macos", target_os = "ios", target_os = "android")))]
    let built = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        wb.build_gtk(window.default_vbox().expect("tao gtk window has a vbox"))
    };
    #[cfg(any(windows, target_os = "macos", target_os = "ios", target_os = "android"))]
    let built = wb.build(&window);
    let _webview = match built {
        Ok(w) => w,
        Err(e) => {
            // No WebView2 on this Windows, for example: use the browser.
            eprintln!("llmquota-app: no webview ({e}); opening the browser");
            if let Content::Url(url) = &content {
                let _ = llmquota_platform::open_url(url);
            }
            return;
        }
    };

    let state_path = state_path.clone();
    let focus_path = focus_path.to_path_buf();
    event_loop.run(move |event, _, cf| {
        *cf = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(500));
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if std::fs::remove_file(&focus_path).is_ok() {
                    window.set_minimized(false);
                    window.set_visible(true);
                    window.set_focus();
                }
            }
            Event::WindowEvent { event: WindowEvent::Moved(_) | WindowEvent::Resized(_), .. } => {
                let scale = window.scale_factor();
                state.maximized = window.is_maximized();
                if !state.maximized && !window.is_minimized() {
                    if let Ok(pos) = window.outer_position() {
                        let p = pos.to_logical::<f64>(scale);
                        state.x = p.x;
                        state.y = p.y;
                    }
                    let size = window.inner_size().to_logical::<f64>(scale);
                    state.width = size.width;
                    state.height = size.height;
                }
            }
            Event::UserEvent(UserEvent::OnTop(on)) => window.set_always_on_top(on),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                save_state(&state_path, &state);
                *cf = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_state_round_trips_and_rejects_tiny_sizes() {
        let dir = std::env::temp_dir().join(format!("llmq-viewer-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("viewer.json");
        assert_eq!(load_state(&p).width, 440.0);
        let s = WindowState { x: 10.0, y: 20.0, width: 900.0, height: 700.0, maximized: true };
        save_state(&p, &s);
        assert_eq!(load_state(&p), s);
        std::fs::write(&p, r#"{"x":0,"y":0,"width":10,"height":10,"maximized":false}"#).unwrap();
        assert_eq!(load_state(&p).width, 440.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_the_known_page_messages_count() {
        assert_eq!(parse_ipc("on_top:1"), Some(UserEvent::OnTop(true)));
        assert_eq!(parse_ipc("on_top:0"), Some(UserEvent::OnTop(false)));
        assert_eq!(parse_ipc("on_top:2"), None);
        assert_eq!(parse_ipc("open:https://example.com"), None);
    }

    #[test]
    fn error_page_escapes_markup() {
        assert!(error_page("a <b> & c").contains("a &lt;b&gt; &amp; c"));
    }
}
