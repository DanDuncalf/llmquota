//! llmquotad — the per-user daemon: the HTTP server and the scraper loop in
//! one process (spec M6). Takes `<data>/llmquotad.lock`; a second copy, or a
//! port that already answers `/api/health` like llmquota, exits 0 so the
//! logon task and launchd never restart-loop.
//!
//!   llmquotad [--background] [--data-dir <path>] [--port <n>] [--mock] [--no-tray]
//!   llmquotad --launch                  start it like the login entry would, then exit
//!   llmquotad --stop                    ask the running daemon to quit cleanly
//!   llmquotad --restart                 stop the running daemon, then start it again
//!   llmquotad --status                  show whether the daemon is running and autostart state
//!   llmquotad --autostart on|off|status manage Launch at Login
//!   llmquotad --print-data-dir          where the daemon keeps its files
//!
//! The tray runs on the main thread (Windows, macOS) or its own D-Bus thread
//! (Linux); `--no-tray` or `LLMQUOTA_NO_TRAY=1` runs headless, and a desktop
//! with no tray host falls back to headless with a log line.
//!
//! The port is `API_PORT`, else 8787. When another program holds it, the
//! daemon serves on the next free port and saves it in `<data>/port.json`, so
//! it keeps that port (and remote links keep working); the tray opens the port
//! dialog once, unless a client shows it first. `--port <n>` serves on `n` and
//! saves it the same way. A port changed in the dialog restarts the daemon.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AutostartCmd {
    On,
    Off,
    Status,
}

struct Args {
    /// HTTP server only: no scraper, lock or log (what the parity suite
    /// compares with the TS server).
    server_only: bool,
    background: bool,
    no_tray: bool,
    /// Start the daemon the way the OS entry would, else detached, and exit.
    launch: bool,
    stop: bool,
    restart: bool,
    status: bool,
    autostart: Option<AutostartCmd>,
    print_data_dir: bool,
    data_dir: Option<PathBuf>,
    mock: bool,
    /// `--port <n>`: serve on `n` from now on (saved in port.json).
    port: Option<u16>,
}

fn parse_autostart(s: &str) -> Result<AutostartCmd, String> {
    match s.trim() {
        "on" => Ok(AutostartCmd::On),
        "off" => Ok(AutostartCmd::Off),
        "status" => Ok(AutostartCmd::Status),
        other => Err(format!("--autostart must be 'on', 'off', or 'status', not {other}")),
    }
}

fn parse_port(s: &str) -> Result<u16, String> {
    s.trim().parse::<i64>().ok().and_then(llmquota_core::port::valid_choice).ok_or_else(|| format!("--port must be a whole number from 1024 to 65535, not {s}"))
}

/// Bind the first free port from `start`: one that nothing answers on and
/// that binds. Returns the listener and its port.
fn bind_rolling(host: &str, start: u16) -> Result<(std::net::TcpListener, u16), String> {
    let mut last = String::new();
    for p in llmquota_core::port::candidates(start) {
        if p != start && llmquota_platform::probe(p, Duration::from_millis(300)) != llmquota_platform::Probe::Nothing {
            last = format!("{host}:{p} is in use");
            continue;
        }
        match std::net::TcpListener::bind((host, p)) {
            Ok(l) => return Ok((l, p)),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse || e.kind() == std::io::ErrorKind::PermissionDenied => last = format!("{host}:{p}: {e}"),
            Err(e) => return Err(format!("cannot listen on {host}:{p}: {e}")),
        }
    }
    Err(format!("no free port from {start} to {}: {last}", start.saturating_add(llmquota_core::port::ROLL_LIMIT)))
}

fn parse_args() -> Result<Args, String> {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from<I: IntoIterator<Item = String>>(args: I) -> Result<Args, String> {
    let mut a = Args {
        server_only: false,
        background: false,
        no_tray: false,
        launch: false,
        stop: false,
        restart: false,
        status: false,
        autostart: None,
        print_data_dir: false,
        data_dir: None,
        mock: false,
        port: None,
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--background" => a.background = true,
            "--mock" => a.mock = true,
            "--server-only" => a.server_only = true,
            "--no-tray" => a.no_tray = true,
            "--launch" => a.launch = true,
            "--stop" => a.stop = true,
            "--restart" => a.restart = true,
            "--status" => a.status = true,
            "--autostart" => a.autostart = Some(parse_autostart(&it.next().ok_or("--autostart needs 'on', 'off', or 'status'")?)?),
            s if s.starts_with("--autostart=") => a.autostart = Some(parse_autostart(&s["--autostart=".len()..])?),
            "--print-data-dir" => a.print_data_dir = true,
            "--port" => a.port = Some(parse_port(&it.next().ok_or("--port needs a number")?)?),
            s if s.starts_with("--port=") => a.port = Some(parse_port(&s["--port=".len()..])?),
            "--data-dir" => a.data_dir = Some(it.next().ok_or("--data-dir needs a path")?.into()),
            s if s.starts_with("--data-dir=") => a.data_dir = Some(s["--data-dir=".len()..].into()),
            "--help" | "-h" => return Err("usage: llmquotad [--background] [--data-dir <path>] [--port <n>] [--mock] [--no-tray] [--server-only] | --launch | --stop | --restart | --status | --autostart on|off|status | --print-data-dir".into()),
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(a)
}

#[cfg(unix)]
fn ask_to_stop(lock: &Path, _data: &Path) -> Option<String> {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let pid = std::fs::read_to_string(lock).ok()?.trim().parse::<i32>().ok()?;
    (unsafe { kill(pid, 15) } == 0).then(|| format!("pid {pid}"))
}

#[cfg(windows)]
fn ask_to_stop(_lock: &Path, data: &Path) -> Option<String> {
    llmquota_platform::stop::signal(data).then(|| "the daemon".to_string())
}

fn stop_daemon(data: &Path) -> ExitCode {
    let lock = data.join("llmquotad.lock");
    let Some(who) = ask_to_stop(&lock, data) else {
        if std::fs::remove_file(&lock).is_ok() {
            println!("llmquotad: no daemon is running for {} (removed a stale lock)", data.display());
        } else {
            println!("llmquotad: no daemon is running for {}", data.display());
        }
        return ExitCode::SUCCESS;
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while lock.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    if lock.exists() {
        eprintln!("llmquotad: {who} did not stop within 10 s");
        return ExitCode::from(1);
    }
    println!("Stopped LLM Quota Dashboard.");
    ExitCode::SUCCESS
}

/// `[YYYY-MM-DD HH:MM:SS]` in local time, as service.mjs stamps its log.
fn stamp() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S").to_string()
}

/// The log file stdout and stderr go to now (kept open: on Windows the
/// standard handles point at it), and when it started.
struct LogSink {
    file: Option<std::fs::File>,
    start: Option<jiff::civil::DateTime>,
    /// The null device while logging is off.
    null: Option<std::fs::File>,
}

static LOG: std::sync::Mutex<LogSink> = std::sync::Mutex::new(LogSink { file: None, start: None, null: None });

/// Older builds wrote `llmquotad.log` (and `.old`): give them dated names so
/// they join the rotation and go oldest first like the rest.
fn adopt_legacy_logs(data: &Path) {
    for name in ["llmquotad.log.old", "llmquotad.log"] {
        let path = data.join(name);
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(16 * 1024)]).into_owned();
        let stamped = head.lines().find_map(|l| {
            let t = l.strip_prefix('[')?.get(..19)?;
            jiff::civil::DateTime::strptime("%Y-%m-%d %H:%M:%S", t).ok()
        });
        let modified = || {
            let t = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
            let ts = jiff::Timestamp::try_from(t).ok()?;
            Some(ts.to_zoned(jiff::tz::TimeZone::system()).datetime())
        };
        if let Some(at) = stamped.or_else(modified) {
            let to = data.join(llmquota_core::logs::file_name(at));
            if !to.exists() {
                let _ = std::fs::rename(&path, to);
            }
        }
    }
}

/// Apply the log settings: on, off, or a new file when the current one's
/// period is over (then delete the oldest past `keep`). Runs at start and
/// every 30 s. Changing the settings deletes nothing until a new file starts.
fn log_tick(data: &Path) {
    use llmquota_core::logs;
    let s = llmquota_core::settings::load(data).logs();
    let now = jiff::Zoned::now().datetime();
    let mut sink = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if !s.enabled {
        if sink.file.is_some() || sink.null.is_none() {
            if sink.file.is_some() {
                println!("[{}] llmquotad: logging turned off in Settings", stamp());
            }
            let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(null) {
                redirect_output(&f);
                sink.null = Some(f);
            }
            sink.file = None;
            sink.start = None;
        }
        return;
    }
    if let (Some(_), Some(start)) = (&sink.file, sink.start) {
        if !logs::is_due(start, now, s.hours) {
            return;
        }
    }
    // Carry on in the newest file while its period lasts (a restart), else
    // start a new one and delete the oldest.
    let (start, path, fresh) = match sink.file.is_none().then(|| logs::current(data, now, s.hours)).flatten() {
        Some((at, path)) => (at, path, false),
        None => (now, data.join(logs::file_name(now)), true),
    };
    if sink.file.is_some() {
        println!("[{}] llmquotad: log continues in {}", stamp(), path.file_name().unwrap_or_default().to_string_lossy());
    }
    let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    redirect_output(&f);
    let was_off = sink.null.is_some();
    sink.file = Some(f);
    sink.start = Some(start);
    sink.null = None;
    drop(sink);
    if was_off {
        println!("[{}] llmquotad: logging turned on in Settings", stamp());
    }
    if fresh {
        for (p, e) in logs::prune(data, s.keep) {
            eprintln!("[{}] llmquotad: cannot delete old log {}: {e}", stamp(), p.display());
        }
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
            llmquota_platform::attach_parent_console();
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if args.print_data_dir || args.autostart.is_some() || args.stop || args.restart || args.status {
        llmquota_platform::attach_parent_console();
    }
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
    if let Some(cmd) = args.autostart {
        return match cmd {
            AutostartCmd::On => match llmquota_platform::autostart::enable(&exe) {
                Ok(()) => {
                    println!("Launch at Login is on: {} --background", exe.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("llmquotad: cannot update Launch at Login: {e}");
                    ExitCode::from(1)
                }
            },
            AutostartCmd::Off => match llmquota_platform::autostart::disable() {
                Ok(()) => {
                    println!("Launch at Login is off.");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("llmquotad: cannot update Launch at Login: {e}");
                    ExitCode::from(1)
                }
            },
            AutostartCmd::Status => {
                println!("Launch at Login is {}.", if llmquota_platform::autostart::is_enabled() { "on" } else { "off" });
                ExitCode::SUCCESS
            }
        };
    }
    if args.status {
        let port = llmquota_platform::local_port(&layout.data);
        let running = llmquota_platform::probe(port, Duration::from_millis(500)) == llmquota_platform::Probe::Ours;
        let auto = if llmquota_platform::autostart::is_enabled() { "on" } else { "off" };
        if running {
            println!("LLMQuota daemon is running at http://127.0.0.1:{port}/");
        } else {
            println!("LLMQuota daemon is stopped.");
        }
        println!("Launch at Login: {auto}");
        println!("Data dir: {}", layout.data.display());
        return if running { ExitCode::SUCCESS } else { ExitCode::from(1) };
    }
    if args.stop {
        return stop_daemon(&layout.data);
    }
    if args.restart {
        let stopped = stop_daemon(&layout.data);
        if stopped != ExitCode::SUCCESS {
            return stopped;
        }
        return match llmquota_platform::launch_daemon(&exe, args.data_dir.as_ref().map(|_| layout.data.as_path())) {
            Ok(()) => {
                println!("Restarted LLM Quota Dashboard.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("llmquotad: cannot restart {}: {e}", exe.display());
                ExitCode::from(1)
            }
        };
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
    // The wanted port, then the one saved after a roll or a choice.
    let wanted = llmquota_platform::api_port(&|k| std::env::var(k).ok());
    let saved = llmquota_core::port::load(&layout.data);
    let start = args.port.unwrap_or_else(|| llmquota_core::port::start(wanted, saved.as_ref()));
    let host = std::env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    if llmquota_platform::probe(start, Duration::from_millis(1500)) == llmquota_platform::Probe::Ours {
        println!("llmquotad: :{start} is already served — leaving it alone");
        return ExitCode::SUCCESS;
    }
    let _ = lock.set_len(0);
    let _ = lock.rewind();
    let _ = write!(lock, "{}", std::process::id());
    let _ = lock.flush();

    // In the background, output goes to dated log files (Settings: on or
    // off, how many to keep, hours per file); in a console it stays there.
    if args.background {
        adopt_legacy_logs(&layout.data);
        log_tick(&layout.data);
        let data = layout.data.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            log_tick(&data);
        });
    }
    println!("[{}] llmquotad {} starting: root {}, data {}", stamp(), llmquota_core::text::APP_VERSION, layout.root.display(), layout.data.display());
    let (listener, port) = match bind_rolling(&host, start) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[{}] llmquotad: {e}", stamp());
            return ExitCode::from(1);
        }
    };
    // Keep a rolled or chosen port for the next start (links carry it).
    let keep = match args.port {
        Some(asked) if port != wanted => Some(llmquota_core::port::Saved { port, wanted, confirmed: port == asked }),
        Some(_) => None,
        None => llmquota_core::port::after_bind(wanted, port, saved.as_ref()),
    };
    match keep {
        Some(k) => {
            if let Err(e) = llmquota_core::port::save(&layout.data, &k) {
                eprintln!("[{}] llmquotad: cannot save port.json: {e}", stamp());
            }
        }
        None => llmquota_core::port::clear(&layout.data),
    }
    let confirmed = keep.is_none_or(|k| k.confirmed);
    if port != start {
        println!("[{}] llmquotad: port {start} is in use by another program; serving on {port} from now on (saved in port.json)", stamp());
    }
    let port_state = llmquota_server::port::PortState::new(wanted, port, confirmed);
    let restart = Arc::new(AtomicBool::new(false));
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
    let daemon = rt.spawn(run_daemon(listener, host.clone(), layout.clone(), args.mock, (lan.clone(), tls.clone(), port_state.clone(), restart.clone()), quit.clone(), stop.clone()));

    let want_tray = !args.no_tray && std::env::var("LLMQUOTA_NO_TRAY").map_or(true, |v| v != "1");
    if want_tray {
        let shown = if host == "0.0.0.0" || host == "::" { "127.0.0.1" } else { host.as_str() };
        let cfg = llmquota_platform::tray::TrayConfig {
            url: format!("http://{shown}:{port}/"),
            daemon_exe: exe.clone(),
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
        // A rolled port the user has not seen: show the port dialog in the
        // browser, unless a client claims it first (it shows its own).
        if port_state.rolled() && !port_state.confirmed() {
            let ps = port_state.clone();
            let url = format!("{}#port", cfg.url);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(6));
                if ps.claim() {
                    if let Err(e) = llmquota_platform::open_url(&url) {
                        eprintln!("[{}] llmquotad: cannot open the port dialog: {e}", stamp());
                    }
                }
            });
        }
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
    // The port dialog chose another port: start again on it (port.json has it).
    if restart.load(Ordering::SeqCst) {
        // Same options, less any --port (port.json now holds the choice).
        let mut again = Vec::new();
        let mut skip = false;
        for a in std::env::args().skip(1) {
            if std::mem::take(&mut skip) || a.starts_with("--port=") {
                continue;
            }
            if a == "--port" {
                skip = true;
                continue;
            }
            again.push(a);
        }
        if !again.iter().any(|a| a == "--background") {
            again.push("--background".into());
        }
        let refs: Vec<&str> = again.iter().map(String::as_str).collect();
        println!("[{}] llmquotad: restarting on the new port", stamp());
        if let Err(e) = llmquota_platform::spawn_detached(&exe, &refs) {
            eprintln!("[{}] llmquotad: cannot restart: {e}", stamp());
            return ExitCode::from(1);
        }
    }
    ExitCode::from(code)
}

/// The server and the scraper loop until a signal, the tray's Quit or
/// `llmquota stop`; sets `stop` on the way out so the tray closes too.
type Remote = (Arc<llmquota_server::lan::Lan>, Arc<llmquota_server::tls::Tls>, Arc<llmquota_server::port::PortState>, Arc<AtomicBool>);

async fn run_daemon(listener: std::net::TcpListener, host: String, layout: paths::Layout, mock_flag: bool, remote: Remote, quit: Arc<tokio::sync::Notify>, stop: Arc<AtomicBool>) -> u8 {
    let code = serve_and_scrape(listener, host, layout, mock_flag, remote, quit).await;
    stop.store(true, Ordering::SeqCst);
    code
}

async fn serve_and_scrape(listener: std::net::TcpListener, host: String, layout: paths::Layout, mock_flag: bool, (lan, tls, port_state, restart): Remote, quit: Arc<tokio::sync::Notify>) -> u8 {
    let port = port_state.serving;
    let listener = match listener.set_nonblocking(true).and_then(|()| tokio::net::TcpListener::from_std(listener)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[{}] llmquotad: cannot listen on {host}:{port}: {e}", stamp());
            return 1;
        }
    };
    // Clear any notice left by a previous run before clients attach.
    let _ = std::fs::remove_file(layout.data.join("shutdown-notice"));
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
    let ps = port_state.clone();
    let notice_path = layout.data.join("shutdown-notice");
    let shutdown = async move {
        let graceful_quit = tokio::select! {
            _ = shutdown_signal() => true,
            _ = quit.notified() => true,
            _ = ps.restart_notify.notified() => false,
        };
        if graceful_quit {
            // Tell attached native clients (notice file) and browser tabs
            // (/api/health `shutting_down`) first, then keep serving briefly so
            // every client hears it before the listener closes.
            let _ = std::fs::write(&notice_path, format!("{port}\n"));
            tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
        } else {
            restart.store(true, Ordering::SeqCst);
        }
    };
    if tls.is_enabled() {
        println!("[{}] llmquotad: HTTPS on for other devices (this machine stays on plain HTTP)", stamp());
    }
    let served = llmquota_server::serve_with_port(listener, cfg, lan, tls, port_state, shutdown).await;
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

#[cfg(test)]
mod tests {
    use super::parse_args_from;

    fn parse(args: &[&str]) -> Result<super::Args, String> {
        parse_args_from(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_stop_and_autostart_flags() {
        use super::AutostartCmd;
        let stop = parse(&["--stop"]).unwrap();
        assert!(stop.stop);
        assert_eq!(stop.autostart, None);

        let restart = parse(&["--restart"]).unwrap();
        assert!(restart.restart);
        let status = parse(&["--status"]).unwrap();
        assert!(status.status);

        assert_eq!(parse(&["--autostart", "on"]).unwrap().autostart, Some(AutostartCmd::On));
        assert_eq!(parse(&["--autostart=off"]).unwrap().autostart, Some(AutostartCmd::Off));
        assert_eq!(parse(&["--autostart", "status"]).unwrap().autostart, Some(AutostartCmd::Status));
        assert!(parse(&["--autostart", "maybe"]).is_err());
        assert!(parse(&["--autostart"]).is_err());
    }

    #[test]
    fn parses_existing_flags() {
        let a = parse(&["--background", "--port=9000", "--mock", "--no-tray"]).unwrap();
        assert!(a.background && a.mock && a.no_tray && !a.stop);
        assert_eq!(a.port, Some(9000));
    }
}
