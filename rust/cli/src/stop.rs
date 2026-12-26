//! `llmquota stop`: ask the running daemon to quit cleanly (replaces
//! scripts/stop-service.cmd). Reads the pid from `<data>/llmquotad.lock`.
//! shortcut: on Windows this ends the process with taskkill until the daemon's
//! named stop event lands with the tray (M6), so the logon task may restart it.

use std::process::ExitCode;
use std::time::{Duration, Instant};

#[cfg(unix)]
fn terminate(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe { kill(pid as i32, 15) == 0 }
}

#[cfg(windows)]
fn terminate(pid: u32) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("taskkill").args(["/PID", &pid.to_string(), "/F"]).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

pub fn run() -> ExitCode {
    let layout = llmquota_core::paths::Layout::current();
    let lock = layout.data.join("llmquotad.lock");
    let pid = std::fs::read_to_string(&lock).ok().and_then(|t| t.trim().parse::<u32>().ok());
    let Some(pid) = pid else {
        println!("llmquota: no daemon is running for {}", layout.data.display());
        return ExitCode::SUCCESS;
    };
    if !terminate(pid) {
        println!("llmquota: no daemon is running for {} (stale lock)", layout.data.display());
        let _ = std::fs::remove_file(&lock);
        return ExitCode::SUCCESS;
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while lock.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    if lock.exists() && cfg!(unix) {
        eprintln!("llmquota: the daemon (pid {pid}) did not stop within 10 s");
        return ExitCode::from(1);
    }
    let _ = std::fs::remove_file(&lock);
    println!("Stopped LLM Quota Dashboard.");
    ExitCode::SUCCESS
}
