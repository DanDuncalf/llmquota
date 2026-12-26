//! `llmquota gemini-login [--gemini] [--email you@x] [--no-open]`: link a
//! Google account for the Antigravity (or Gemini CLI) scraper with a loopback
//! OAuth flow. Port of src/scripts/gemini-login.ts. Unlike the TS script it
//! also reads `.env`, which is where its own error message sends people.

use llmquota_scrapers::providers::claude::form;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const BASE_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile";
const AGY_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/userinfo.profile https://www.googleapis.com/auth/cclog https://www.googleapis.com/auth/experimentsandconfigs https://www.googleapis.com/auth/aicode openid";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";

fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..chunk.len() + 1 {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    getrandom::getrandom(&mut b).expect("OS random source");
    b
}

/// `slugFromEmail`.
pub fn slug(email: &str) -> String {
    let local = email.split('@').next().unwrap_or(email).to_lowercase();
    let mut s = String::new();
    let mut dash = false;
    for c in local.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c) {
            s.push(c);
            dash = false;
        } else if !dash {
            s.push('-');
            dash = true;
        }
    }
    let t = s.trim_matches('-');
    if t.is_empty() { "account".into() } else { t.into() }
}

fn jwt_email(token: Option<&str>) -> Option<String> {
    let part = token?.split('.').nth(1)?;
    let bytes = llmquota_scrapers::base::base64url(part)?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    v.get("email").and_then(Value::as_str).map(str::to_string)
}

fn open_browser(url: &str) {
    let r = if cfg!(windows) {
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    let _ = r;
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn write_profile(root: &Path, email: &str, client: &str, scope: &str, tokens: &Value) -> std::io::Result<PathBuf> {
    let home = root.join(slug(email));
    let dir = home.join(".gemini");
    std::fs::create_dir_all(&dir)?;
    let creds_path = dir.join("oauth_creds.json");
    let mut creds = Map::new();
    creds.insert("access_token".into(), tokens["access_token"].clone());
    if let Some(r) = tokens.get("refresh_token").filter(|r| r.as_str().is_some_and(|s| !s.is_empty())) {
        creds.insert("refresh_token".into(), r.clone());
    }
    let expires = tokens["expires_in"].as_f64().unwrap_or(0.0);
    creds.insert("expiry_date".into(), json!(llmquota_core::clock::now_ms() as f64 + expires * 1000.0));
    if let Some(i) = tokens.get("id_token").filter(|r| r.as_str().is_some_and(|s| !s.is_empty())) {
        creds.insert("id_token".into(), i.clone());
    }
    creds.insert("scope".into(), tokens.get("scope").filter(|v| !v.is_null()).cloned().unwrap_or(json!(scope)));
    creds.insert("token_type".into(), tokens.get("token_type").filter(|v| !v.is_null()).cloned().unwrap_or(json!("Bearer")));
    let bak = PathBuf::from(format!("{}.bak-quota-dashboard", creds_path.display()));
    if creds_path.exists() && !bak.exists() {
        std::fs::copy(&creds_path, &bak)?;
    }
    let tmp = PathBuf::from(format!("{}.tmp", creds_path.display()));
    write_private(&tmp, &llmquota_core::json::stringify_pretty(&Value::Object(creds), 2))?;
    std::fs::rename(&tmp, &creds_path)?;
    let profile = json!({ "email": email, "client": client, "linked_at": llmquota_core::text::iso(llmquota_core::clock::now_ms()) });
    write_private(&home.join("profile.json"), &llmquota_core::json::stringify_pretty(&profile, 2))?;
    Ok(home)
}

struct Flow {
    client: &'static str,
    id: String,
    secret: String,
    scope: &'static str,
    expected: Option<String>,
    state: String,
    verifier: String,
    redirect: String,
    profiles: PathBuf,
    ctx: llmquota_scrapers::ctx::Ctx,
}

/// Handle one callback request: Ok(Some(body)) ends the flow with success.
async fn callback(flow: &Flow, target: &str) -> (u16, String, Option<Result<(), String>>) {
    let url = match reqwest::Url::parse(&format!("http://127.0.0.1{target}")) {
        Ok(u) => u,
        Err(_) => return (404, "Not found".into(), None),
    };
    if url.path() != "/oauth2callback" {
        return (404, "Not found".into(), None);
    }
    let q = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    let fail = |m: String| (400, format!("<h1>Sign-in failed</h1><p>{m}</p><p>You can close this tab.</p>"), Some(Err(m)));
    if let Some(e) = q("error").filter(|e| !e.is_empty()) {
        return fail(format!("{e}: {}", q("error_description").unwrap_or_default()));
    }
    if q("state").as_deref() != Some(flow.state.as_str()) {
        return fail("OAuth state mismatch — please re-run the login command.".into());
    }
    let Some(code) = q("code").filter(|c| !c.is_empty()) else { return fail("No authorization code returned by Google.".into()) };
    match exchange(flow, &code).await {
        Ok((email, home)) => {
            println!("\n[gemini-login] signed in as {email} ({} client)", flow.client);
            println!("[gemini-login] profile: {}", home.display());
            println!("[gemini-login] the dashboard will pick it up on the next scrape.");
            (200, format!("<h1>Signed in as {email}</h1><p>Credentials saved for LLMQuota. You can close this tab.</p>"), Some(Ok(())))
        }
        Err(m) => fail(m),
    }
}

async fn exchange(flow: &Flow, code: &str) -> Result<(String, PathBuf), String> {
    use llmquota_scrapers::http::{Body, Request};
    let http = &flow.ctx.http;
    let body = form(&[
        ("code", code),
        ("client_id", &flow.id),
        ("client_secret", &flow.secret),
        ("redirect_uri", &flow.redirect),
        ("grant_type", "authorization_code"),
        ("code_verifier", &flow.verifier),
    ]);
    let r = http.fetch(&Request::post(TOKEN_URL, Body::Text(body)).header("Content-Type", "application/x-www-form-urlencoded")).await.map_err(|e| e.message)?;
    if !r.ok() {
        let head: String = r.text.chars().take(300).collect();
        return Err(format!("token exchange failed (HTTP {}): {head}", r.status));
    }
    let tokens: Value = llmquota_core::jsparse::parse(&r.text)?;
    let mut email = jwt_email(tokens.get("id_token").and_then(Value::as_str));
    if !email.as_deref().is_some_and(|e| e.contains('@')) {
        let token = tokens["access_token"].as_str().unwrap_or("");
        if let Ok(info) = http.fetch(&Request::get("https://www.googleapis.com/oauth2/v2/userinfo").header("Authorization", format!("Bearer {token}"))).await {
            if info.ok() {
                email = llmquota_core::jsparse::parse(&info.text).ok().and_then(|v| v.get("email").and_then(Value::as_str).map(str::to_string));
            }
        }
    }
    let email = email.filter(|e| e.contains('@')).ok_or("Google did not return an email for this login.")?;
    if let Some(want) = &flow.expected {
        if email.to_lowercase() != want.to_lowercase() {
            return Err(format!("signed in as {email}, but {want} was expected — re-run and pick the right account"));
        }
    }
    let home = write_profile(&flow.profiles, &email, flow.client, flow.scope, &tokens).map_err(|e| e.to_string())?;
    Ok((email, home))
}

pub fn run(argv: &[String]) -> ExitCode {
    let root = std::env::var_os("LLMQUOTA_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let data = std::env::var_os("LLMQUOTA_DATA").map(PathBuf::from).unwrap_or_else(|| root.join("data"));
    let env = llmquota_core::env::load(&root);
    let flag = |n: &str| argv.iter().any(|a| a == &format!("--{n}"));
    let no_open = flag("no-open") || env.get("NO_BROWSER").map(String::as_str) == Some("true");
    let gemini = flag("gemini");
    let (client, id_var, secret_var, default_id, scope) = if gemini {
        ("gemini", "GEMINI_OAUTH_CLIENT_ID", "GEMINI_OAUTH_CLIENT_SECRET", "681255809395-oo8ft2oprdrnp9e3aqf6av3hmdib135j.apps.googleusercontent.com", BASE_SCOPE)
    } else {
        ("antigravity", "ANTIGRAVITY_OAUTH_CLIENT_ID", "ANTIGRAVITY_OAUTH_CLIENT_SECRET", "1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com", AGY_SCOPE)
    };
    let Some(secret) = env.get(secret_var).cloned() else {
        eprintln!("[gemini-login] {secret_var} is not set — add the {client} installed-app OAuth client secret to .env (see .env.example), or set it in the environment.");
        return ExitCode::from(1);
    };
    let expected = argv
        .iter()
        .position(|a| a == "--email")
        .and_then(|i| argv.get(i + 1).cloned())
        .or_else(|| argv.iter().find(|a| a.contains('@') && !a.starts_with("--")).cloned());
    let ctx = llmquota_scrapers::ctx::Ctx::new(env.clone(), root, data);
    let profiles = env.get("GEMINI_PROFILE_ROOT").map(PathBuf::from).unwrap_or_else(|| ctx.home.join(".gemini-profiles"));
    let verifier = b64url(&random(32));
    let state: String = random(32).iter().map(|b| format!("{b:02x}")).collect();
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    let result: Result<(), String> = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|_| "could not open the local OAuth callback port".to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let flow = Flow {
            client,
            id: env.get(id_var).cloned().unwrap_or_else(|| default_id.into()),
            secret,
            scope,
            expected: expected.clone(),
            state,
            verifier,
            redirect: format!("http://127.0.0.1:{port}/oauth2callback"),
            profiles,
            ctx,
        };
        let mut params: Vec<(&str, &str)> = vec![
            ("client_id", &flow.id),
            ("redirect_uri", &flow.redirect),
            ("response_type", "code"),
            ("scope", flow.scope),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", &flow.state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ];
        if let Some(e) = &expected {
            params.push(("login_hint", e));
        }
        let auth = format!("{AUTH_URL}?{}", form(&params));
        println!("[gemini-login] linking {} ({client} client)", expected.as_deref().unwrap_or("a Google account"));
        println!("\nOpen this URL and sign in:\n");
        println!("{auth}");
        println!();
        if !no_open {
            open_browser(&auth);
        }
        println!("[gemini-login] waiting for the Google callback… (Ctrl+C to cancel)");
        let serve = async {
            loop {
                let (mut sock, _) = listener.accept().await.map_err(|e| e.to_string())?;
                let mut buf = vec![0u8; 16 * 1024];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/").to_string();
                let (status, body, outcome) = callback(&flow, &target).await;
                let reason = match status {
                    200 => "OK",
                    400 => "Bad Request",
                    _ => "Not Found",
                };
                let ctype = if status == 404 { "text/plain" } else { "text/html; charset=utf-8" };
                let resp = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
                if let Some(r) = outcome {
                    return r;
                }
            }
        };
        match tokio::time::timeout(Duration::from_secs(600), serve).await {
            Ok(r) => r,
            Err(_) => Err("timed out after 10 minutes".into()),
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[gemini-login] {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_and_base64_match_node() {
        assert_eq!(slug("Dan.Duncalf+work@Example.com"), "dan.duncalf-work");
        assert_eq!(slug("@x.com"), "account");
        assert_eq!(slug("--a b--@x"), "a-b");
        assert_eq!(b64url(b"\xff\xfe\xfd\xfc"), "__79_A");
        assert_eq!(b64url(b"hi"), "aGk");
    }
}
