use std::path::{Path, PathBuf};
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

/// Find `llmquotad`: `--daemon` / `LLMQUOTAD` first, else next to this
/// executable (a release zip ships them together, and a workspace build puts
/// both in the same `rust/target/<profile>/`).
pub fn find_daemon(explicit: Option<&str>, beside_exe: Option<PathBuf>, is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    match explicit.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(PathBuf::from(raw)).filter(|p| is_file(p)),
        None => beside_exe,
    }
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

/// Whether a shutdown notice for local port `notice_port` should close a
/// client whose active target is `target_url` (`None` = this computer's
/// daemon on `local_port`). A client viewing a remote server stays open.
pub fn closes_for_local_shutdown(target_url: Option<&str>, local_port: u16, notice_port: u16) -> bool {
    match target_url {
        None => local_port == notice_port,
        Some(url) => {
            let Ok(u) = url::Url::parse(url) else { return false };
            let loopback = matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "::1" | "[::1]"));
            loopback && u.port_or_known_default() == Some(notice_port)
        }
    }
}

pub fn open_url_detached(url: &str) -> bool {
    browser_command(current_os(), url).is_some() && llmquota_platform::open_url(url).is_ok()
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
    fn daemon_from_flag_or_beside_the_exe() {
        let is_file = fake_fs(&["/custom/d"]);
        let beside = Some(PathBuf::from("/apps/llmquotad"));
        assert_eq!(find_daemon(None, beside.clone(), &is_file), beside);
        assert_eq!(find_daemon(Some("/custom/d"), beside.clone(), &is_file), Some(PathBuf::from("/custom/d")));
        assert_eq!(find_daemon(Some("/missing"), beside, &is_file), None);
        assert_eq!(find_daemon(None, None, &is_file), None);
    }

    #[test]
    fn spawn_throttle() {
        assert!(!should_spawn(true, None, 100_000));
        assert!(should_spawn(false, None, 0));
        assert!(!should_spawn(false, Some(1_000), 15_999));
        assert!(should_spawn(false, Some(1_000), 16_000));
    }

    #[test]
    fn closes_only_for_attached_local_daemon() {
        assert!(closes_for_local_shutdown(None, 8787, 8787));
        assert!(!closes_for_local_shutdown(None, 8788, 8787));
        assert!(closes_for_local_shutdown(Some("http://127.0.0.1:8787"), 8787, 8787));
        assert!(!closes_for_local_shutdown(Some("https://office.example.com:8787"), 8787, 8787));
        assert!(!closes_for_local_shutdown(Some("http://localhost:8790"), 8787, 8787));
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
