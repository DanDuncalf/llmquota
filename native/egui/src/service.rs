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

fn has_service(dir: &Path, is_file: &dyn Fn(&Path) -> bool) -> bool {
    is_file(&dir.join("scripts/service.mjs")) && is_file(&dir.join("package.json"))
}

pub fn find_repo_root(
    explicit: Option<&str>,
    cwd: &Path,
    exe: &Path,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        return if has_service(&p, is_file) { Some(p) } else { None };
    }
    for start in [cwd, exe.parent().unwrap_or(exe)] {
        for dir in start.ancestors() {
            if has_service(dir, is_file) {
                return Some(dir.to_path_buf());
            }
        }
    }
    None
}

pub fn node_program(
    os: &str,
    env_node: Option<&str>,
    program_files: Option<&str>,
    is_file: &dyn Fn(&Path) -> bool,
) -> String {
    if let Some(n) = env_node.map(str::trim).filter(|s| !s.is_empty()) {
        return n.to_string();
    }
    if os == "windows" {
        if let Some(pf) = program_files.map(str::trim).filter(|s| !s.is_empty()) {
            let candidate = Path::new(pf).join("nodejs").join("node.exe");
            if is_file(&candidate) {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    "node".to_string()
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

pub fn spawn_service_detached(root: &Path, node_bin: &str) -> std::io::Result<()> {
    spawn_detached(node_bin, &["scripts/service.mjs"], Some(root))
}

pub fn open_url_detached(url: &str) -> bool {
    let Some(argv) = browser_command(current_os(), url) else { return false; };
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    spawn_detached(refs[0], &refs[1..], None).is_ok()
}

pub fn resolve_node_program() -> String {
    node_program(
        current_os(),
        std::env::var("LLMQUOTA_NODE").ok().as_deref(),
        std::env::var("ProgramFiles").ok().as_deref(),
        &|p: &Path| p.is_file(),
    )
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
    fn repo_root_walks_up_and_honors_explicit() {
        let is_file = fake_fs(&[
            "/repo/scripts/service.mjs",
            "/repo/package.json",
            "/only-pkg/package.json",
        ]);
        assert_eq!(
            find_repo_root(None, Path::new("/repo/native/egui"), Path::new("/bin/app"), &is_file),
            Some(PathBuf::from("/repo"))
        );
        assert_eq!(
            find_repo_root(None, Path::new("/nowhere"), Path::new("/repo/target/release/llmquota-egui"), &is_file),
            Some(PathBuf::from("/repo"))
        );
        assert_eq!(
            find_repo_root(None, Path::new("/only-pkg/sub"), Path::new("/bin/app"), &is_file),
            None
        );
        assert_eq!(
            find_repo_root(Some("/only-pkg"), Path::new("/repo"), Path::new("/bin/app"), &is_file),
            None
        );
    }

    #[test]
    fn node_program_and_spawn_throttle() {
        let pf = if cfg!(windows) { "C:\\Program Files" } else { "/pf" };
        let expected_win = Path::new(pf).join("nodejs").join("node.exe");
        let expected_str = expected_win.to_string_lossy().into_owned();
        let is_win = |p: &Path| p == expected_win;
        let custom = Path::new("/custom").join("node-bin");
        assert_eq!(
            node_program("windows", custom.to_str(), Some(pf), &is_win),
            custom.to_string_lossy()
        );
        assert_eq!(node_program("windows", None, Some(pf), &is_win), expected_str);
        assert_eq!(node_program("windows", None, Some(pf), &|_| false), "node");
        assert_eq!(node_program("linux", None, None, &|_| true), "node");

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
