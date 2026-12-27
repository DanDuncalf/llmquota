//! llmquotad — the per-user daemon: the HTTP server and the scraper loop in
//! one process (spec M6). Takes `<data>/llmquotad.lock`; a second copy, or a
//! port that already answers `/api/health` like llmquota, exits 0 so the
//! logon task and launchd never restart-loop.
//!
//!   llmquotad [--background] [--data-dir <path>] [--mock] [--no-tray]
//!   llmquotad --launch          start it like the login entry would, then exit
//!   llmquotad --print-data-dir  where the daemon keeps its files
//!
//! The tray runs on the main thread (Windows, macOS) or its own D-Bus thread
//! (Linux); `--no-tray` or `LLMQUOTA_NO_TRAY=1` runs headless, and a desktop
//! with no tray host falls back to headless with a log line.

#![cfg_attr(windows, windows_subsystem = "windows")]

use llmquota_core::paths;

mod assets {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}

/// Write the embedded UI and cards into `dir` (once per version; a partial
/// copy from a crash is completed). Returns the number of files written.
fn unpack_assets(dir: &Path) -> std::io::Result<usize> {
    let mut wrote = 0;
    for (rel, bytes) in assets::ASSETS {
        let path = dir.join(rel);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp-unpack");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
        wrote += 1;
    }
    Ok(wrote)
}
use std::io::{Seek, Write};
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
    /// Start the daemon the way the OS entry would, else detached, and exit.
    launch: bool,
    print_data_dir: bool,
    data_dir: Option<PathBuf>,
    mock: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { server_only: false, background: false, no_tray: false, launch: false, print_data_dir: false, data_dir: None, mock: false };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--background" => a.background = true,
            "--mock" => a.mock = true,
            "--server-only" => a.server_only = true,
            "--no-tray" => a.no_tray = true,
            "--launch" => a.launch = true,
            "--print-data-dir" => a.print_data_dir = true,
            "--data-dir" => a.data_dir = Some(it.next().ok_or("--data-dir needs a path")?.into()),
            s if s.starts_with("--data-dir=") => a.data_dir = Some(s["--data-dir=".len()..].into()),
            "--help" | "-h" => return Err("usage: llmquotad [--background] [--data-dir <path>] [--mock] [--no-tray] [--server-only] | --launch | --print-data-dir".into()),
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

/// A GUI-subsystem exe has no console; borrow the terminal's when there is
/// one, keeping handles a parent already gave us (a pipe, a file).
fn attach_parent_console() {
    #[cfg(windows)]
    {
        use core::ffi::c_void;
        unsafe extern "system" {
            fn AttachConsole(pid: u32) -> i32;
            fn GetStdHandle(which: u32) -> *mut c_void;
            fn SetStdHandle(which: u32, h: *mut c_void) -> i32;
            fn GetFileType(h: *mut c_void) -> u32;
        }
        const OUT: u32 = -11i32 as u32;
        const ERR: u32 = -12i32 as u32;
        unsafe {
            let valid = |h: *mut c_void| !h.is_null() && h as isize != -1 && GetFileType(h) != 0;
            let (out, err) = (GetStdHandle(OUT), GetStdHandle(ERR));
            let (out_ok, err_ok) = (valid(out), valid(err));
            if out_ok && err_ok {
                return;
            }
            if AttachConsole(u32::MAX) != 0 {
                if out_ok {
                    SetStdHandle(OUT, out);
                }
                if err_ok {
                    SetStdHandle(ERR, err);
                }
            }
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
    let mut layout = paths::resolve(&exe, args.data_dir.as_deref(), &paths::process_var);
    if args.print_data_dir {
        println!("{}", layout.data.display());
        return ExitCode::SUCCESS;
    }
    if args.launch {
        return match llmquota_platform::launch_daemon(&exe, args.data_dir.as_ref().map(|_| layout.data.as_path())) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("llmquotad: cannot start {}: {e}", exe.display());
                ExitCode::from(1)
            }
        };
    }
    if let Err(e) = std::fs::create_dir_all(&layout.data) {
        eprintln!("llmquotad: cannot create {}: {e}", layout.data.display());
        return ExitCode::from(1);
    }
    load_env_file(&layout.env_file);
    // An installed copy has no checkout above it: serve the embedded UI.
    if !layout.has_assets() {
        let dir = layout.unpacked_assets();
        match unpack_assets(&dir) {
            Ok(_) => {
                layout.use_unpacked_assets();
            }
            Err(e) => eprintln!("llmquotad: cannot unpack the dashboard into {}: {e}", dir.display()),
        }
    }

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
    let port = llmquota_platform::api_port(&|k| std::env::var(k).ok());
    let host = std::env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    if llmquota_platform::probe(port, Duration::from_millis(1500)) == llmquota_platform::Probe::Ours {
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
    // Make the remote access keys now; a bad LLMQUOTA_ACCESS_KEY or
    // LLMQUOTA_ADMIN_KEY stops the daemon rather than run with a key nobody knows.
    if let Err(e) = llmquota_core::access::Keys::load_or_create(&layout.data, &|k| std::env::var(k).ok()) {
        eprintln!("[{}] llmquotad: {e}", stamp());
        return ExitCode::from(2);
    }

    let stop = Arc::new(AtomicBool::new(false));
    let quit = Arc::new(tokio::sync::Notify::new());
    {
        let quit = quit.clone();
        llmquota_platform::stop::listen(&layout.data, move || quit.notify_one());
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime");
    let lan = llmquota_server::lan::Lan::load(&layout.data, port);
    let tls = llmquota_server::tls::Tls::load(&layout.data);
    let daemon = rt.spawn(run_daemon(host.clone(), port, layout.clone(), args.mock, (lan.clone(), tls.clone()), quit.clone(), stop.clone()));

    let want_tray = !args.no_tray && std::env::var("LLMQUOTA_NO_TRAY").map_or(true, |v| v != "1");
    if want_tray {
        let shown = if host == "0.0.0.0" || host == "::" { "127.0.0.1" } else { host.as_str() };
        let cfg = llmquota_platform::tray::TrayConfig {
            url: format!("http://{shown}:{port}/"),
            daemon_exe: exe.clone(),
            viewer_exe: llmquota_platform::sibling_exe("llmquota-app"),
            lan: llmquota_platform::tray::LanControl {
                is_on: Box::new({
                    let lan = lan.clone();
                    move || lan.is_enabled()
                }),
                set: Box::new({
                    let lan = lan.clone();
                    move |on| lan.set_enabled(on).map_err(|e| e.to_string())
                }),
                read_link: Box::new({
                    let lan = lan.clone();
                    let tls = tls.clone();
                    let data = layout.data.clone();
                    move || {
                        let mut url = lan.network_url()?;
                        let fp = tls.fingerprint().map(|fp| format!("&fp={fp}")).unwrap_or_default();
                        if !fp.is_empty() {
                            url = url.replacen("http://", "https://", 1);
                        }
                        let keys = llmquota_core::access::Keys::load_or_create(&data, &|k| std::env::var(k).ok()).ok()?;
                        let mut link = llmquota_core::link::Link::parse(&format!("{url}#key={}{fp}", keys.read.key)).ok()?;
                        link.name = llmquota_server::lan::hostname();
                        Some(link.format())
                    }
                }),
            },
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
type Remote = (Arc<llmquota_server::lan::Lan>, Arc<llmquota_server::tls::Tls>);

async fn run_daemon(host: String, port: u16, layout: paths::Layout, mock_flag: bool, remote: Remote, quit: Arc<tokio::sync::Notify>, stop: Arc<AtomicBool>) -> u8 {
    let code = serve_and_scrape(host, port, layout, mock_flag, remote, quit).await;
    stop.store(true, Ordering::SeqCst);
    code
}

async fn serve_and_scrape(host: String, port: u16, layout: paths::Layout, mock_flag: bool, (lan, tls): Remote, quit: Arc<tokio::sync::Notify>) -> u8 {
    let listener = match tokio::net::TcpListener::bind((host.as_str(), port)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[{}] llmquotad: cannot listen on {host}:{port}: {e}", stamp());
            return 1;
        }
    };
    // Clients on this machine learn the port here, never from `.env`.
    let endpoint = format!("{{\n  \"port\": {port},\n  \"pid\": {}\n}}\n", std::process::id());
    if let Err(e) = std::fs::write(layout.data.join("endpoint.json"), endpoint) {
        eprintln!("[{}] llmquotad: cannot write endpoint.json: {e}", stamp());
    }
    let env = llmquota_core::env::load(&layout.root);
    let mock = mock_flag || (env.get("USE_REAL_SCRAPERS").map(String::as_str) == Some("0"));
    let ctx = llmquota_scrapers::ctx::Ctx::new(env, layout.root.clone(), layout.data.clone());
    let out = ctx.state_out();
    let engine = if mock {
        llmquota_scrapers::tick::Engine::mock(&ctx)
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
    if tls.is_enabled() {
        println!("[{}] llmquotad: HTTPS on for other devices (this machine stays on plain HTTP)", stamp());
    }
    let served = llmquota_server::serve_with(listener, cfg, lan, tls, shutdown).await;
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
