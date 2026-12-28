//! `llmquota [query] [flags]`: the agent query. Port of src/agent/cli.ts,
//! src/agent/config.ts and src/agent/source.ts.

use llmquota_core::agent::{self, Sort};
use llmquota_core::{cards, clock, json, settings};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "usage: llmquota [company|model] [--json] [--refresh|--no-refresh] [--no-models]
                [--sort default|available|underutilized|expiring]
       llmquota --list [--sort default|available|underutilized|expiring]

With no query, llmquota lists every vendor that has an active card.
Output is human-readable text by default; --json prints the full payload.

examples:
  llmquota
  llmquota claude
  llmquota gpt-6.1-sol
  llmquota kimi --json
  llmquota --list --refresh --json
  llmquota --list --sort available       # most remaining plan capacity first
  llmquota --list --sort underutilized   # lowest burn vs. elapsed window first
  llmquota --list --sort expiring        # window clock nearly out, ≥10% free left first

env:
  LLMQUOTA_STATE              explicit state.json path
  LLMQUOTA_API                dashboard API base (default: the local daemon's port, 8787)
  LLMQUOTA_AUTO_REFRESH       set 0 to disable implicit scrapes
  LLMQUOTA_MAX_AGE_SEC        staleness threshold for auto-refresh (default 300)
  LLMQUOTA_REFRESH_TIMEOUT_MS hard limit for a one-shot scrape (default 90000)";

struct Opts {
    list: bool,
    text: bool,
    refresh: Option<bool>,
    models: bool,
    sort: Sort,
    help: bool,
    words: Vec<String>,
}

/// `parseArgs`; Err is (message, exit code 2).
fn parse_args(argv: &[String]) -> Result<Opts, String> {
    let mut o = Opts { list: false, text: true, refresh: None, models: true, sort: Sort::Default, help: false, words: vec![] };
    let sort = |v: Option<&str>| Sort::parse(v.unwrap_or("")).ok_or_else(|| format!("unknown sort: {} (use default, available, underutilized or expiring)", v.unwrap_or("")));
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        if a == "--sort" {
            i += 1;
            o.sort = sort(argv.get(i).map(String::as_str))?;
        } else if let Some(v) = a.strip_prefix("--sort=") {
            o.sort = sort(Some(v))?;
        } else {
            match a {
                "--list" | "-l" | "--all" => o.list = true,
                "--text" | "--plain" => o.text = true,
                "--json" => o.text = false,
                "--refresh" => o.refresh = Some(true),
                "--no-refresh" => o.refresh = Some(false),
                "--no-models" => o.models = false,
                "--help" | "-h" => o.help = true,
                _ if a.starts_with('-') => return Err(format!("unknown flag: {a}")),
                _ => o.words.push(a.to_string()),
            }
        }
        i += 1;
    }
    Ok(o)
}

struct Config {
    root: PathBuf,
    data: PathBuf,
    state_path: PathBuf,
    agent_state_path: PathBuf,
    api_base: String,
    max_age_sec: f64,
    auto_refresh: bool,
    refresh_timeout_ms: f64,
}

fn num(v: Option<&String>, fallback: f64) -> f64 {
    match v {
        None => fallback,
        Some(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().ok().filter(|f| f.is_finite()).unwrap_or(fallback)
            }
        }
    }
}

impl Config {
    fn load() -> Config {
        let layout = llmquota_core::paths::Layout::current();
        let (root, data) = (layout.root.clone(), layout.data.clone());
        let env = layout.env();
        Config {
            state_path: env.get("LLMQUOTA_STATE").map(PathBuf::from).unwrap_or_else(|| data.join("state.json")),
            agent_state_path: env.get("LLMQUOTA_AGENT_STATE").map(PathBuf::from).unwrap_or_else(|| data.join("agent-state.json")),
            api_base: env.get("LLMQUOTA_API").cloned().unwrap_or_else(|| format!("http://127.0.0.1:{}", llmquota_platform::local_port(&data))).trim_end_matches('/').to_string(),
            max_age_sec: num(env.get("LLMQUOTA_MAX_AGE_SEC"), 300.0),
            auto_refresh: env.get("LLMQUOTA_AUTO_REFRESH").map(String::as_str) != Some("0"),
            refresh_timeout_ms: num(env.get("LLMQUOTA_REFRESH_TIMEOUT_MS"), 90_000.0),
            root,
            data,
        }
    }
}

fn is_state(v: &Value) -> bool {
    v.get("buckets").is_some_and(Value::is_array)
}

fn io_message(e: &std::io::Error, path: &Path) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => format!("ENOENT: no such file or directory, open '{}'", path.display()),
        std::io::ErrorKind::PermissionDenied => format!("EACCES: permission denied, open '{}'", path.display()),
        _ => e.to_string(),
    }
}

/// `readStateFile`: three tries, 120 ms apart.
fn read_state_file(at: &Path) -> Result<Value, String> {
    let mut last = String::from("unknown error");
    for attempt in 0..3 {
        let r = std::fs::read_to_string(at).map_err(|e| io_message(&e, at)).and_then(|t| llmquota_core::jsparse::parse(&t)).and_then(|v| if is_state(&v) { Ok(v) } else { Err("state.json has no buckets".into()) });
        match r {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(120));
        }
    }
    Err(format!("cannot read quota state at {}: {last}", at.display()))
}

struct Loaded {
    state: Value,
    source: &'static str,
    refreshed: bool,
    refresh_error: Option<String>,
}

async fn read_state(cfg: &Config) -> Result<(Value, &'static str), String> {
    let url = format!("{}/api/quota-state", cfg.api_base);
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_millis(2_500)).build().map_err(|e| e.to_string())?;
    if let Ok(res) = client.get(&url).send().await {
        if res.status().is_success() {
            if let Ok(text) = res.text().await {
                if let Ok(v) = llmquota_core::jsparse::parse(&text) {
                    if is_state(&v["state"]) {
                        return Ok((v["state"].clone(), "api"));
                    }
                }
            }
        }
    }
    Ok((read_state_file(&cfg.state_path)?, "file"))
}

/// `doRefresh`: a one-shot scrape by this same binary into the agent snapshot.
async fn refresh(cfg: &Config) -> Result<Value, String> {
    let out = &cfg.agent_state_path;
    let _ = std::fs::remove_file(out);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args(["scrape", "--once"])
        .current_dir(&cfg.root)
        .env("SCRAPE_OUT", out)
        .env("LLMQUOTA_ROOT", &cfg.root)
        .env("LLMQUOTA_DATA", &cfg.data)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let child = cmd.spawn().map_err(|e| e.to_string())?;
    let timeout = cfg.refresh_timeout_ms.max(0.0) as u64;
    let output = match tokio::time::timeout(Duration::from_millis(timeout), child.wait_with_output()).await {
        Ok(r) => r.map_err(|e| e.to_string())?,
        Err(_) => return Err(format!("scrape timed out after {}ms", json::number(cfg.refresh_timeout_ms))),
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: String = stderr.chars().rev().take(2_000).collect::<Vec<_>>().into_iter().rev().collect();
        let last = tail.trim().rsplit('\n').next().unwrap_or("").to_string();
        let code = output.status.code().map(|c| c.to_string()).unwrap_or_else(|| "null".into());
        return Err(format!("scraper exited {code}{}", if tail.trim().is_empty() { String::new() } else { format!(": {last}") }));
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    read_state_file(out)
}

/// With the daemon running, it does the scraping: ask it to refresh each
/// card (`POST /api/cards/:id/refresh`, the same call the clients make), then
/// read its state again. This process never calls a provider itself.
async fn refresh_via_daemon(cfg: &Config, state: &Value) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(cfg.refresh_timeout_ms.max(1_000.0) as u64))
        .build()
        .map_err(|e| e.to_string())?;
    let get = |path: &str| {
        let req = client.get(format!("{}{path}", cfg.api_base)).send();
        async move {
            let text = req.await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;
            llmquota_core::jsparse::parse(&text).map_err(|e| e.to_string())
        }
    };
    let token = get("/api/session").await?["token"]
        .as_str()
        .map(str::to_string)
        .ok_or("the llmquota server gave no session token")?;
    // The cards that have data: the server's limiter allows 30 refreshes a
    // minute, and a card with no sign-in has nothing to refresh.
    let mut ids: Vec<String> = Vec::new();
    for b in state["buckets"].as_array().into_iter().flatten() {
        if let Some(p) = b["provider"].as_str() {
            if !ids.iter().any(|i| i == p) {
                ids.push(p.to_string());
            }
        }
    }
    let calls = ids.iter().map(|id| {
        client
            .post(format!("{}/api/cards/{}/refresh", cfg.api_base, id))
            .bearer_auth(&token)
            .send()
    });
    let mut failed = Vec::new();
    for (id, r) in ids.iter().zip(futures_util::future::join_all(calls).await) {
        match r {
            Ok(res) if res.status().is_success() => {}
            Ok(res) => {
                let code = res.status().as_u16();
                let text = res.text().await.unwrap_or_default();
                let why = llmquota_core::jsparse::parse(&text).ok().and_then(|v| v["errors"][0].as_str().map(str::to_string));
                failed.push(format!("{id}: {}", why.unwrap_or_else(|| format!("HTTP {code}"))));
            }
            Err(e) => failed.push(format!("{id}: {e}")),
        }
    }
    let (state, _) = read_state(cfg).await?;
    // Every card failed: say why for the first (they usually share a cause).
    if !ids.is_empty() && failed.len() == ids.len() {
        return Err(format!("the llmquota server could not refresh: {}", failed[0]));
    }
    Ok(state)
}

async fn load_state(cfg: &Config, want: Option<bool>) -> Result<Loaded, String> {
    let (state, source) = read_state(cfg).await?;
    let age = agent::state_age_seconds(&state, clock::now_ms());
    let should = want == Some(true) || (want != Some(false) && cfg.auto_refresh && age.is_none_or(|a| a > cfg.max_age_sec));
    if !should {
        return Ok(Loaded { state, source, refreshed: false, refresh_error: None });
    }
    if source == "api" {
        return match refresh_via_daemon(cfg, &state).await {
            Ok(fresh) => Ok(Loaded { state: fresh, source, refreshed: true, refresh_error: None }),
            Err(e) => Ok(Loaded { state, source, refreshed: false, refresh_error: Some(e) }),
        };
    }
    // No daemon answered: this computer holds the provider sign-ins, so the
    // CLI scrapes here as its own one-shot server.
    match refresh(cfg).await {
        Ok(fresh) => Ok(Loaded { state: fresh, source: "file", refreshed: true, refresh_error: None }),
        Err(e) => Ok(Loaded { state, source, refreshed: false, refresh_error: Some(e) }),
    }
}

pub fn run(argv: &[String]) -> ExitCode {
    let opts = match parse_args(argv) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if opts.help {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let cfg = Config::load();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("tokio runtime");
    let loaded = match rt.block_on(load_state(&cfg, opts.refresh)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("llmquota: {e}");
            return ExitCode::from(1);
        }
    };
    let query = opts.words.join(" ").trim().to_string();
    let list_mode = opts.list || query.is_empty();
    let reg = cards::load_registry(&cfg.root, &cfg.data);
    let now = clock::now_ms();
    let alerts = agent::active_alerts(&reg, &loaded.state, &settings::load(&cfg.data).0["alerts"]);
    let mut payload = if list_mode {
        agent::list_state(&reg, &loaded.state, opts.sort, alerts, now)
    } else {
        agent::query_state(&reg, &loaded.state, &query, opts.models, opts.sort, alerts, now)
    };
    // attachLoaded
    payload["data"]["source"] = json!(loaded.source);
    payload["data"]["refreshed"] = json!(loaded.refreshed);
    if let Some(e) = &loaded.refresh_error {
        if let Some(w) = payload["warnings"].as_array_mut() {
            w.push(json!(format!("refresh failed: {e}")));
        }
    }
    let out = if opts.text { agent::render_text(&payload, list_mode) } else { json::stringify_pretty(&payload, 2) };
    println!("{out}");
    if loaded.refresh_error.is_some() && opts.refresh == Some(true) {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
