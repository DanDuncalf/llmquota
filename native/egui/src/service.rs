use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn current_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn validate_base_url(raw: &str) -> Result<String, String> {
    let u = url::Url::parse(raw.trim()).map_err(|_| "base URL must be http:// on loopback".to_string())?;
    if u.scheme() != "http" {
        return Err("base URL must use http://".into());
    }
    let host = u.host_str().unwrap_or("").trim_matches(['[', ']']);
    if !matches!(host, "127.0.0.1" | "localhost" | "::1") {
        return Err("base URL host must be 127.0.0.1, localhost or [::1]".into());
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("base URL must not contain credentials".into());
    }
    if u.query().is_some() || u.fragment().is_some() {
        return Err("base URL must not contain query or fragment".into());
    }
    let path = u.path();
    if path != "/" && !path.is_empty() {
        return Err("base URL must not include a path".into());
    }
    let port = u.port().unwrap_or(8787);
    let host_fmt = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    Ok(format!("http://{host_fmt}:{port}"))
}

/// The daemon executable's file name on this OS.
pub fn daemon_file_name(os: &str) -> &'static str {
    if os == "windows" { "llmquotad.exe" } else { "llmquotad" }
}

/// Find `llmquotad`: `--daemon` / `LLMQUOTAD` first; then next to this
/// executable (a release zip ships them together); then a Rust build in a
/// checkout above `cwd` or the exe (`rust/target/{release,debug}`), or under
/// an explicit `--repo-root`.
pub fn find_daemon(
    explicit: Option<&str>,
    repo_root: Option<&str>,
    cwd: &Path,
    exe: &Path,
    os: &str,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        return if is_file(&p) { Some(p) } else { None };
    }
    let name = daemon_file_name(os);
    if let Some(dir) = exe.parent() {
        let p = dir.join(name);
        if is_file(&p) {
            return Some(p);
        }
    }
    // Both builds may exist: take the newer one (release first on a tie).
    let in_checkout = |dir: &Path| {
        let found: Vec<PathBuf> = ["release", "debug"].iter().map(|profile| dir.join("rust").join("target").join(profile).join(name)).filter(|p| is_file(p)).collect();
        let mtime = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        found.iter().fold(None::<&PathBuf>, |best, p| match best {
            Some(b) if mtime(p) <= mtime(b) => Some(b),
            _ => Some(p),
        }).cloned()
    };
    if let Some(root) = repo_root.map(str::trim).filter(|s| !s.is_empty()) {
        return in_checkout(Path::new(root));
    }
    for start in [cwd, exe.parent().unwrap_or(exe)] {
        for dir in start.ancestors() {
            if let Some(p) = in_checkout(dir) {
                return Some(p);
            }
        }
    }
    None
}

pub fn should_spawn(healthy: bool, last_spawn_ms: Option<u64>, now_ms: u64) -> bool {
    if healthy {
        return false;
    }
    match last_spawn_ms {
        None => true,
        Some(t) => now_ms.saturating_sub(t) >= 15_000,
    }
}

pub fn browser_command(os: &str, url: &str) -> Option<Vec<String>> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    if parsed.host_str().is_none() {
        return None;
    }
    let args: Vec<String> = match os {
        "windows" => vec!["rundll32".into(), "url.dll,FileProtocolHandler".into(), url.to_string()],
        "macos" => vec!["open".into(), url.to_string()],
        _ => vec!["xdg-open".into(), url.to_string()],
    };
    Some(args)
}

/// Start the daemon the way its Launch at Login entry would (so the restart
/// policy applies), else detached. `llmquotad --launch` returns at once.
pub fn launch_daemon(daemon: &Path) -> std::io::Result<()> {
    spawn_detached(&daemon.to_string_lossy(), &["--launch"], None)
}

/// The daemon's data folder (`llmquotad --print-data-dir`), where the
/// viewer preferences live.
pub fn daemon_data_dir(daemon: &Path) -> Option<PathBuf> {
    let mut cmd = Command::new(daemon);
    cmd.arg("--print-data-dir").stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

pub fn open_url_detached(url: &str) -> bool {
    let Some(argv) = browser_command(current_os(), url) else { return false; };
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    spawn_detached(refs[0], &refs[1..], None).is_ok()
}

fn reap_in_thread(mut child: Child) {
    thread::spawn(move || {
        let _ = child.wait();
    });
}

fn spawn_detached(program: &str, args: &[&str], cwd: Option<&Path>) -> std::io::Result<()> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let child = cmd.spawn()?;
    reap_in_thread(child);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn fake_fs(paths: &[&str]) -> impl Fn(&Path) -> bool {
        let set: HashSet<PathBuf> = paths.iter().map(PathBuf::from).collect();
        move |p: &Path| set.contains(p)
    }

    #[test]
    fn base_url_accepts_only_loopback_http() {
        assert_eq!(validate_base_url("http://127.0.0.1:8787").unwrap(), "http://127.0.0.1:8787");
        assert_eq!(validate_base_url(" http://127.0.0.1:8787/ ").unwrap(), "http://127.0.0.1:8787");
        assert_eq!(validate_base_url("http://localhost").unwrap(), "http://localhost:8787");
        assert_eq!(validate_base_url("http://[::1]:8787").unwrap(), "http://[::1]:8787");
        assert!(validate_base_url("https://127.0.0.1:8787").is_err());
        assert!(validate_base_url("http://evil.example:8787").is_err());
        assert!(validate_base_url("http://user:pw@127.0.0.1:8787").is_err());
        assert!(validate_base_url("http://127.0.0.1:8787/api").is_err());
        assert!(validate_base_url("http://127.0.0.1:8787/?x=1").is_err());
    }

    #[test]
    fn daemon_found_beside_exe_then_in_a_checkout() {
        let is_file = fake_fs(&[
            "/apps/llmquotad",
            "/repo/rust/target/debug/llmquotad",
            "/repo/rust/target/release/llmquotad.exe",
            "/custom/d",
        ]);
        let find = |explicit, root, cwd: &str, exe: &str, os| find_daemon(explicit, root, Path::new(cwd), Path::new(exe), os, &is_file);
        assert_eq!(find(None, None, "/x", "/apps/llmquota-egui", "linux"), Some(PathBuf::from("/apps/llmquotad")));
        assert_eq!(find(None, None, "/repo/native/egui", "/bin/app", "linux"), Some(PathBuf::from("/repo/rust/target/debug/llmquotad")));
        assert_eq!(find(None, None, "/x", "/repo/native/egui/target/release/llmquota-egui", "windows"), Some(PathBuf::from("/repo/rust/target/release/llmquotad.exe")));
        assert_eq!(find(None, Some("/repo"), "/x", "/bin/app", "linux"), Some(PathBuf::from("/repo/rust/target/debug/llmquotad")));
        assert_eq!(find(None, Some("/nowhere"), "/repo", "/bin/app", "linux"), None);
        assert_eq!(find(Some("/custom/d"), None, "/x", "/bin/app", "linux"), Some(PathBuf::from("/custom/d")));
        assert_eq!(find(Some("/missing"), None, "/repo", "/apps/x", "linux"), None);
        assert_eq!(find(None, None, "/x", "/bin/app", "linux"), None);
    }

    #[test]
    fn spawn_throttle() {
        assert!(!should_spawn(true, None, 100_000));
        assert!(should_spawn(false, None, 0));
        assert!(!should_spawn(false, Some(1_000), 15_999));
        assert!(should_spawn(false, Some(1_000), 16_000));
    }

    #[test]
    fn browser_command_blocks_non_http_urls() {
        assert_eq!(browser_command("linux", "javascript:alert(1)"), None);
        assert_eq!(browser_command("windows", "file:///C:/Windows/win.ini"), None);
        assert_eq!(browser_command("linux", "not a url"), None);
        assert_eq!(
            browser_command("windows", "https://claude.ai").unwrap(),
            vec!["rundll32", "url.dll,FileProtocolHandler", "https://claude.ai"]
        );
        assert_eq!(browser_command("macos", "https://claude.ai").unwrap(), vec!["open", "https://claude.ai"]);
        assert_eq!(browser_command("linux", "https://claude.ai").unwrap(), vec!["xdg-open", "https://claude.ai"]);
    }
}
