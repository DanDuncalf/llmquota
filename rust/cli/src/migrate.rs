//! `llmquota migrate [--from <checkout>] [--dry-run] [--no-autostart]`:
//! move from the Node service to llmquotad (spec M9 switch-over).
//!
//! 1. Refuses while the old Node service still answers on the port (stop it
//!    first with scripts/stop-service.cmd, or `launchctl bootout`).
//! 2. Copies the checkout's `data/` (state, settings, token, user cards,
//!    credentials) and its `.env` into this install's data folder, never
//!    overwriting a file that is already there. Skipped when both are the
//!    same folder (running from the checkout).
//! 3. Removes the old macOS LaunchAgent `com.llmquota.dashboard` and the old
//!    `systemd --user` unit `llmquota.service`, so two daemons never compete
//!    for the port. On Windows the logon task keeps its name and is updated
//!    in place by step 4.
//! 4. Turns on Launch at Login for the `llmquotad` next to this executable
//!    and starts it.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const SKIP: &[&str] = &["llmquotad.lock", "llmquotad.log", "llmquotad.log.old", "service.log", "service.log.old", "viewer.lock", "viewer.focus", "shutdown-notice", "app"];

/// Files to copy from `from` into `to`: (source, destination), skipping
/// logs, locks, temp files and anything the destination already has.
pub fn plan_copy(from: &Path, to: &Path) -> Vec<(PathBuf, PathBuf)> {
    fn walk(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let dated_log = llmquota_core::logs::parse_name(&name).is_some();
            if rel.as_os_str().is_empty() && (SKIP.contains(&name.as_str()) || dated_log) {
                continue;
            }
            if name.ends_with(".lock") || name.ends_with(".tmp") || name.contains(".tmp-") || name == ".gitkeep" {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                walk(&p, &rel.join(&name), out);
            } else {
                out.push(rel.join(&name));
            }
        }
    }
    let mut rels = Vec::new();
    walk(from, Path::new(""), &mut rels);
    rels.into_iter().map(|r| (from.join(&r), to.join(&r))).filter(|(_, d)| !d.exists()).collect()
}

fn run_quiet(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd).args(args).output().is_ok_and(|o| o.status.success())
}

/// Remove the Node-era auto-start entries (not the Windows task: same name).
fn remove_old_autostart(dry: bool) -> Vec<String> {
    let mut done = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        if let Some(plist) = home.as_ref().map(|h| h.join("Library/LaunchAgents/com.llmquota.dashboard.plist")).filter(|p| p.is_file()) {
            if !dry {
                let uid = Command::new("id").arg("-u").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
                run_quiet("launchctl", &["bootout", &format!("gui/{uid}/com.llmquota.dashboard")]);
                let _ = std::fs::remove_file(&plist);
            }
            done.push(format!("removed the old LaunchAgent {}", plist.display()));
        }
    } else if cfg!(unix) {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".config")));
        if let Some(unit) = base.map(|b| b.join("systemd/user/llmquota.service")).filter(|p| p.is_file()) {
            if !dry {
                run_quiet("systemctl", &["--user", "disable", "--now", "llmquota.service"]);
                let _ = std::fs::remove_file(&unit);
                run_quiet("systemctl", &["--user", "daemon-reload"]);
            }
            done.push(format!("removed the old systemd unit {}", unit.display()));
        }
    }
    done
}

/// The checkout to migrate from: `--from`, else `LLMQUOTA_ROOT`, else a
/// checkout above this executable.
fn find_checkout(from: Option<&str>) -> Option<PathBuf> {
    let is_checkout = |d: &Path| d.join("package.json").is_file() && d.join("scripts").join("service.mjs").is_file();
    if let Some(f) = from.or(std::env::var("LLMQUOTA_ROOT").ok().as_deref()).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(f);
        return is_checkout(&p).then_some(p);
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|d| is_checkout(d)).map(Path::to_path_buf)
}

pub fn run(args: &[String]) -> ExitCode {
    let dry = args.iter().any(|a| a == "--dry-run");
    let autostart = !args.iter().any(|a| a == "--no-autostart");
    let from = args.iter().position(|a| a == "--from").and_then(|i| args.get(i + 1)).map(String::as_str);
    let layout = llmquota_core::paths::Layout::current();
    let env = layout.env();
    let port = llmquota_platform::api_port(&|k| env.get(k).cloned());
    let say = |m: &str| println!("{}{m}", if dry { "[dry run] " } else { "" });

    // 1. The old service must be stopped first.
    let ours = layout.data.join("llmquotad.lock").exists();
    if llmquota_platform::probe(port, std::time::Duration::from_millis(800)) == llmquota_platform::Probe::Ours && !ours {
        eprintln!("llmquota: something already serves the dashboard on port {port}, most likely the Node service.");
        eprintln!("Stop it first (Windows: scripts\\stop-service.cmd; macOS: launchctl bootout gui/$(id -u)/com.llmquota.dashboard), then run llmquota migrate again.");
        return ExitCode::from(1);
    }

    // 2. Data and .env.
    match find_checkout(from) {
        Some(checkout) => {
            let old = checkout.join("data");
            let same = old.canonicalize().ok().zip(layout.data.canonicalize().ok()).is_some_and(|(a, b)| a == b) || old == layout.data;
            if same {
                say(&format!("data: already using {}", layout.data.display()));
            } else {
                let copies = plan_copy(&old, &layout.data);
                for (src, dst) in &copies {
                    if !dry {
                        if let Some(p) = dst.parent() {
                            let _ = std::fs::create_dir_all(p);
                        }
                        if let Err(e) = std::fs::copy(src, dst) {
                            eprintln!("llmquota: cannot copy {}: {e}", src.display());
                            return ExitCode::from(1);
                        }
                    }
                }
                say(&format!("data: copied {} file(s) from {} to {}", copies.len(), old.display(), layout.data.display()));
                let env_src = checkout.join(".env");
                if env_src.is_file() && !layout.env_file.exists() && env_src != layout.env_file {
                    if !dry {
                        let _ = std::fs::copy(&env_src, &layout.env_file);
                    }
                    say(&format!(".env: copied to {}", layout.env_file.display()));
                }
            }
        }
        None => say("data: no Node checkout found (pass --from <checkout>); nothing to copy"),
    }

    // 3. Old auto-start entries.
    for line in remove_old_autostart(dry) {
        say(&line);
    }

    // 4. New auto-start, then start.
    if autostart {
        match llmquota_platform::sibling_exe("llmquotad") {
            Some(exe) => {
                if !dry {
                    if let Err(e) = llmquota_platform::autostart::enable(&exe) {
                        eprintln!("llmquota: cannot turn on Launch at Login: {e}");
                        return ExitCode::from(1);
                    }
                }
                say(&format!("Launch at Login: {} --background", exe.display()));
                if !dry {
                    let _ = llmquota_platform::launch_daemon(&exe, None);
                }
                say("started llmquotad");
            }
            None => {
                eprintln!("llmquota: llmquotad is not next to this executable");
                return ExitCode::from(1);
            }
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    #[test]
    fn copy_plan_skips_logs_locks_and_existing_files() {
        let tmp = std::env::temp_dir().join(format!("llmq-migrate-{}", std::process::id()));
        let (from, to) = (tmp.join("old"), tmp.join("new"));
        for f in ["state.json", "settings.json", "api-token", "cards/mine.json", "service.log", "state.json.lock", "app/0.1/x", ".gitkeep", "kimi-refresh.lock"] {
            let p = from.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("settings.json"), "keep").unwrap();
        let plan: Vec<String> = super::plan_copy(&from, &to).into_iter().map(|(_, d)| d.strip_prefix(&to).unwrap().to_string_lossy().replace('\\', "/")).collect();
        assert_eq!(plan, vec!["api-token", "cards/mine.json", "state.json"]);
        let _ = std::fs::remove_dir_all(tmp);
    }
}
