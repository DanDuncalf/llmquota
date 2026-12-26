//! llmquotad — the per-user daemon: the HTTP server and the scraper loop in
//! one process (spec M6). Takes `<data>/llmquotad.lock`; a second copy, or a
//! port that already answers `/api/health` like llmquota, exits 0 so the
//! logon task and launchd never restart-loop.
//!
//!   llmquotad [--background] [--data-dir <path>] [--mock] [--no-tray]
//!
//! The tray runs on the main thread (Windows, macOS) or its own D-Bus thread
//! (Linux); `--no-tray` or `LLMQUOTA_NO_TRAY=1` runs headless, and a desktop
//! with no tray host falls back to headless with a log line.

#![cfg_attr(windows, windows_subsystem = "windows")]

use llmquota_core::paths;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

struct Args {
    /// HTTP server only: no scraper, lock or log (what the parity suite
    /// compares with the TS server).
    server_only: bool,
    background: bool,
    no_tray: bool,
    data_dir: Option<PathBuf>,
    mock: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { server_only: false, background: false, no_tray: false, data_dir: None, mock: false };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--background" => a.background = true,
            "--mock" => a.mock = true,
            "--server-only" => a.server_only = true,
            "--no-tray" => a.no_tray = true,
            "--data-dir" => a.data_dir = Some(it.next().ok_or("--data-dir needs a path")?.into()),
            s if s.starts_with("--data-dir=") => a.data_dir = Some(s["--data-dir=".len()..].into()),
            "--help" | "-h" => return Err("usage: llmquotad [--background] [--data-dir <path>] [--mock] [--no-tray] [--server-only]".into()),
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(a)
}

/// `[YYYY-MM-DD HH:MM:SS]` in local time, as service.mjs stamps its log.
fn stamp() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// service.mjs `rotateIfStale`: keep one day per file, the previous as `.old`.
fn rotate_if_stale(log: &Path) {
    let Ok(text) = std::fs::read(log).map(|b| String::from_utf8_lossy(&b[..b.len().min(16 * 1024)]).into_owned()) else { return };
    let day = text.lines().find_map(|l| l.strip_prefix('[').and_then(|r| r.get(..10)).filter(|d| d.len() == 10 && d.as_bytes()[4] == b'-').map(str::to_string));
    let today = stamp()[..10].to_string();
    if day.is_some_and(|d| d != today) {
        let old = PathBuf::from(format!("{}.old", log.display()));
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(log, old);
    }
}

/// Send stdout and stderr to the log file (no console at login).
fn redirect_output(file: &std::fs::File) {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        unsafe extern "C" {
            fn dup2(old: i32, new: i32) -> i32;
        }
        unsafe {
            dup2(file.as_raw_fd(), 1);
            dup2(file.as_raw_fd(), 2);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        unsafe extern "system" {
            fn SetStdHandle(which: u32, handle: *mut core::ffi::c_void) -> i32;
        }
        unsafe {
            SetStdHandle(-11i32 as u32, file.as_raw_handle());
            SetStdHandle(-12i32 as u32, file.as_raw_handle());
        }
    }
}

/// Fill the process environment from `.env` without overriding real variables.
/// Runs before any thread starts.
fn load_env_file(path: &Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    for (k, v) in llmquota_core::env::parse(&text) {
        if std::env::var_os(&k).is_none() {
            // SAFETY: called from main before the runtime spawns threads.
            unsafe { std::env::set_var(k, v) };
        }
    }
}

/// Does `127.0.0.1:<port>` answer `/api/health` with the llmquota shape?
fn llmquota_answers(port: u16) -> bool {
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(1500)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(1500)));
    if s.write_all(format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").as_bytes()).is_err() {
        return false;
    }
    let mut buf = String::new();
    let _ = s.read_to_string(&mut buf);
    buf.starts_with("HTTP/1.1 200") && buf.contains("\"state_present\"") && buf.contains("\"card_count\"")
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// A GUI-subsystem exe has no console; borrow the terminal's when there is one.
fn attach_parent_console() {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        unsafe {
            AttachConsole(u32::MAX);
        }
    }
}

fn main() -> ExitCode {
    attach_parent_console();
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if args.server_only {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime");
        return match rt.block_on(llmquota_server::serve(llmquota_server::Config::from_env())) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("llmquotad: {e}");
                ExitCode::from(1)
            }
        };
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("llmquotad"));
    let layout = paths::resolve(&exe, args.data_dir.as_deref(), &paths::process_var);
    if let Err(e) = std::fs::create_dir_all(&layout.data) {
        eprintln!("llmquotad: cannot create {}: {e}", layout.data.display());
        return ExitCode::from(1);
    }
    load_env_file(&layout.env_file);

    let lock_path = layout.data.join("llmquotad.lock");
    let mut lock = match std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&lock_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("llmquotad: cannot open {}: {e}", lock_path.display());
            return ExitCode::from(1);
        }
    };
    if lock.try_lock().is_err() {
        println!("llmquotad: another llmquotad already runs for {}", layout.data.display());
        return ExitCode::SUCCESS;
    }
    let port: u16 = std::env::var("API_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8787);
    let host = std::env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    if llmquota_answers(port) {
        println!("llmquotad: :{port} is already served — leaving it alone");
        return ExitCode::SUCCESS;
    }
    let _ = lock.set_len(0);
    let _ = lock.rewind();
    let _ = write!(lock, "{}", std::process::id());
    let _ = lock.flush();

    let log_path = layout.data.join("llmquotad.log");
    if args.background {
        rotate_if_stale(&log_path);
        if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
            redirect_output(&f);
            std::mem::forget(f);
        }
    }
    println!("[{}] llmquotad {} starting: root {}, data {}", stamp(), llmquota_core::text::APP_VERSION, layout.root.display(), layout.data.display());

    let stop = Arc::new(AtomicBool::new(false));
    let quit = Arc::new(tokio::sync::Notify::new());
    {
        let quit = quit.clone();
        llmquota_platform::stop::listen(&layout.data, move || quit.notify_one());
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime");
    let daemon = rt.spawn(run_daemon(host.clone(), port, layout.clone(), args.mock, quit.clone(), stop.clone()));

    let want_tray = !args.no_tray && std::env::var("LLMQUOTA_NO_TRAY").map_or(true, |v| v != "1");
    if want_tray {
        let shown = if host == "0.0.0.0" || host == "::" { "127.0.0.1" } else { host.as_str() };
        let cfg = llmquota_platform::tray::TrayConfig {
            url: format!("http://{shown}:{port}/"),
            daemon_exe: exe.clone(),
            viewer_exe: llmquota_platform::sibling_exe("llmquota-app"),
        };
        let q = quit.clone();
        if let Err(e) = llmquota_platform::tray::run(cfg, stop.clone(), move || q.notify_one()) {
            println!("[{}] llmquotad: no tray ({e}); running headless", stamp());
        }
        if stop.load(Ordering::SeqCst) {
            quit.notify_one();
        }
    }
    let code = rt.block_on(daemon).unwrap_or(1);
    println!("[{}] llmquotad: stopped", stamp());
    let _ = lock.unlock();
    drop(lock);
    let _ = std::fs::remove_file(&lock_path);
    ExitCode::from(code)
}

/// The server and the scraper loop until a signal, the tray's Quit or
/// `llmquota stop`; sets `stop` on the way out so the tray closes too.
async fn run_daemon(host: String, port: u16, layout: paths::Layout, mock_flag: bool, quit: Arc<tokio::sync::Notify>, stop: Arc<AtomicBool>) -> u8 {
    let code = serve_and_scrape(host, port, layout, mock_flag, quit).await;
    stop.store(true, Ordering::SeqCst);
    code
}

async fn serve_and_scrape(host: String, port: u16, layout: paths::Layout, mock_flag: bool, quit: Arc<tokio::sync::Notify>) -> u8 {
    let listener = match tokio::net::TcpListener::bind((host.as_str(), port)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[{}] llmquotad: cannot listen on {host}:{port}: {e}", stamp());
            return 1;
        }
    };
    let env = llmquota_core::env::load(&layout.root);
    let mock = mock_flag || (env.get("USE_REAL_SCRAPERS").map(String::as_str) == Some("0"));
    let ctx = llmquota_scrapers::ctx::Ctx::new(env, layout.root.clone(), layout.data.clone());
    let out = ctx
        .var("SCRAPE_OUT")
        .map(|p| std::path::absolute(p).unwrap_or_else(|_| PathBuf::from(p)))
        .unwrap_or_else(|| layout.data.join("state.json"));
    let engine = if mock {
        llmquota_scrapers::tick::Engine { mock: Some(llmquota_scrapers::mock::Rng::from_env(&ctx)), ..Default::default() }
    } else {
        llmquota_scrapers::tick::Engine::default()
    };
    let scraper = tokio::spawn(llmquota_scrapers::daemon::run(Arc::new(ctx), out, engine));
    let cfg = llmquota_server::Config { host: host.clone(), port, root: layout.root.clone(), data: layout.data.clone() };
    println!("[{}] llmquotad: serving http://{host}:{port}/", stamp());
    let shutdown = async move {
        tokio::select! {
            _ = shutdown_signal() => {}
            _ = quit.notified() => {}
        }
    };
    let served = llmquota_server::serve_on(listener, cfg, shutdown).await;
    scraper.abort();
    let _ = scraper.await;
    match served {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("[{}] llmquotad: server stopped: {e}", stamp());
            1
        }
    }
}
