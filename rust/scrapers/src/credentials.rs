//! Credential-file helpers and the shared self-refreshing OAuth loop.
//! Port of src/scraper/providers/credentials.ts.

use crate::http::Error;
use llmquota_core::{json, jsparse};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

/// `readJson`: parsed file or None when missing/unparseable.
pub fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    jsparse::parse(&text).ok()
}

/// `writeJsonAtomic`: PID-unique temp file + rename, parents created.
pub fn write_json_atomic(path: &Path, data: &Value, pretty: bool, mode: Option<u32>, backup_suffix: Option<&str>) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if let Some(sfx) = backup_suffix {
        let bak = std::path::PathBuf::from(format!("{}{sfx}", path.display()));
        if path.exists() && !bak.exists() {
            std::fs::copy(path, &bak)?;
        }
    }
    let tmp = std::path::PathBuf::from(format!("{}.{}.tmp", path.display(), std::process::id()));
    let text = if pretty { json::stringify_pretty(data, 2) } else { json::stringify(data) };
    std::fs::write(&tmp, text)?;
    #[cfg(unix)]
    if let Some(m) = mode {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(m))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    std::fs::rename(&tmp, path)
}

/// `withFileLock`: exclusive lock file, 30 s wait, stale locks broken.
pub async fn with_file_lock<T, F: std::future::Future<Output = Result<T, Error>>>(
    lock: &Path,
    timeout_message: &str,
    f: impl FnOnce() -> F,
) -> Result<T, Error> {
    if let Some(dir) = lock.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Error::msg(e.to_string()))?;
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(lock) {
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = std::fs::metadata(lock)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(30));
                if stale {
                    let _ = std::fs::remove_file(lock);
                }
                if std::time::Instant::now() > deadline {
                    return Err(Error::msg(timeout_message));
                }
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            Err(e) => return Err(Error::msg(e.to_string())),
        }
    }
    let r = f().await;
    let _ = std::fs::remove_file(lock);
    r
}

/// Per-provider pieces of `refreshOauthToken` (`OauthRefreshSpec`).
pub trait OauthRefresh {
    type Cred;
    fn read(&self) -> Option<Self::Cred>;
    fn write(&self, cred: &Self::Cred) -> Result<(), Error>;
    fn build_form(&self, cred: &Self::Cred) -> String;
    fn post_form(&self, form: String) -> impl std::future::Future<Output = Result<(u16, String), Error>>;
    fn is_fresh(&self, cred: &Self::Cred) -> bool;
    fn access_token(&self, cred: &Self::Cred) -> Option<String>;
    fn refresh_token(&self, cred: &Self::Cred) -> Option<String>;
    fn lock_path(&self) -> std::path::PathBuf;
    fn lock_timeout_message(&self) -> &'static str;
    fn no_refresh_token_error(&self) -> Error;
    fn rejected_error(&self, status: u16) -> Error;
    fn http_error(&self, status: u16) -> Error;
    fn apply_response(&self, cred: &Self::Cred, body: &str) -> Result<Self::Cred, Error>;
    fn log_tag(&self) -> &'static str;
    fn expiry_log(&self, cred: &Self::Cred) -> String;
}

/// `refreshOauthToken`.
pub async fn refresh_oauth_token<S: OauthRefresh>(spec: &S, force: bool) -> Result<Option<String>, Error> {
    let Some(first) = spec.read() else { return Ok(None) };
    let truthy = |o: Option<String>| o.filter(|s| !s.is_empty());
    if truthy(spec.access_token(&first)).is_none() && truthy(spec.refresh_token(&first)).is_none() {
        return Ok(None);
    }
    if !force && spec.is_fresh(&first) {
        return Ok(spec.access_token(&first));
    }
    if truthy(spec.refresh_token(&first)).is_none() {
        return Err(spec.no_refresh_token_error());
    }
    let stale = spec.access_token(&first);
    let lock = spec.lock_path();
    with_file_lock(&lock, spec.lock_timeout_message(), || async {
        let cur = spec.read().filter(|c| truthy(spec.refresh_token(c)).is_some()).ok_or_else(|| spec.no_refresh_token_error())?;
        if spec.is_fresh(&cur) && (!force || spec.access_token(&cur) != stale) {
            return Ok(spec.access_token(&cur));
        }
        let (status, body) = spec.post_form(spec.build_form(&cur)).await?;
        if !(200..300).contains(&status) {
            let head: String = body.chars().take(200).collect();
            eprintln!("[{}] token refresh failed: HTTP {status}: {head}", spec.log_tag());
            return Err(if status == 400 || status == 401 { spec.rejected_error(status) } else { spec.http_error(status) });
        }
        let next = spec.apply_response(&cur, &body)?;
        spec.write(&next)?;
        println!("[{}] OAuth token refreshed; expires {}", spec.log_tag(), spec.expiry_log(&next));
        Ok(spec.access_token(&next))
    })
    .await
}

/// Run a command, feeding `stdin`; returns (exit code, stdout, stderr).
pub async fn run(cmd: &str, args: &[&str], stdin: Option<&str>) -> Result<(i32, String, String), Error> {
    use tokio::io::AsyncWriteExt;
    let mut c = tokio::process::Command::new(cmd);
    c.args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = c.spawn().map_err(|e| Error::msg(format!("spawn {cmd} {}", io_code(&e))))?;
    if let Some(mut si) = child.stdin.take() {
        if let Some(s) = stdin {
            let _ = si.write_all(s.as_bytes()).await;
        }
    }
    let out = child.wait_with_output().await.map_err(|e| Error::msg(e.to_string()))?;
    Ok((out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned()))
}

/// Node's errno code for a spawn failure (`ENOENT`, `EACCES`, ...).
pub fn io_code(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::NotFound => "ENOENT",
        std::io::ErrorKind::PermissionDenied => "EACCES",
        _ => "EIO",
    }
}
