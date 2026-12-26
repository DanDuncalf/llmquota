//! `llmquota stop`: ask the running daemon to quit cleanly (replaces
//! scripts/stop-service.cmd). On macOS and Linux it sends SIGTERM to the pid
//! in `<data>/llmquotad.lock`; on Windows it sets the daemon's named stop
//! event, because a forced kill counts as a failure and the logon task would
//! restart it (and the locked file cannot be read there anyway).

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Ask the daemon for `data` to stop. None: no daemon is running.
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

pub fn run() -> ExitCode {
    let layout = llmquota_core::paths::Layout::current();
    let lock = layout.data.join("llmquotad.lock");
    let Some(who) = ask_to_stop(&lock, &layout.data) else {
        // A lock left by a crash is not held by anyone; tidy it.
        if std::fs::remove_file(&lock).is_ok() {
            println!("llmquota: no daemon is running for {} (removed a stale lock)", layout.data.display());
        } else {
            println!("llmquota: no daemon is running for {}", layout.data.display());
        }
        return ExitCode::SUCCESS;
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while lock.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    if lock.exists() {
        eprintln!("llmquota: {who} did not stop within 10 s");
        return ExitCode::from(1);
    }
    println!("Stopped LLM Quota Dashboard.");
    ExitCode::SUCCESS
}
