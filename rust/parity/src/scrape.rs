//! One-shot scrape parity (spec, parity layer 5): run a tick against the
//! replay server, the shims and a fake home, and collect what it produced.

use crate::normalize;
use crate::replay::Replay;
use crate::sandbox::{copy_dir, Sandbox, PARITY_NOW_MS};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn scenario_dir(repo: &Path, name: &str) -> PathBuf {
    repo.join("rust/parity/scrape").join(name)
}

pub fn scenarios(repo: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(repo.join("rust/parity/scrape"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn read_json(p: &Path) -> Value {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(b) = std::fs::read(&p) {
                out.insert(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), b);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

fn diff(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>, roots: &[String], skip: &[&str]) -> Value {
    let mut out = serde_json::Map::new();
    for k in before.keys().chain(after.keys()) {
        if skip.contains(&k.as_str()) || out.contains_key(k) || before.get(k) == after.get(k) {
            continue;
        }
        let show = |b: Option<&Vec<u8>>| match b {
            None => Value::Null,
            Some(b) => match std::str::from_utf8(b) {
                Ok(s) => json!(normalize::text(s, roots)),
                Err(_) => json!(format!("<{} bytes>", b.len())),
            },
        };
        out.insert(k.clone(), json!({ "before": show(before.get(k)), "after": show(after.get(k)) }));
    }
    Value::Object(out)
}

/// Run one scrape for `name` (the TypeScript scraper, or `rust_cli`'s
/// `scrape --once`); returns the comparable result.
pub fn run(repo: &Path, name: &str, rust_cli: Option<&Path>) -> Result<Value, String> {
    let dir = scenario_dir(repo, name);
    let fixture = if dir.join("data").is_dir() { dir.join("data") } else { repo.join("rust/parity/fixtures/empty") };
    let sb = Sandbox::new(repo, &fixture).map_err(|e| e.to_string())?;
    if dir.join("home").is_dir() {
        copy_dir(&dir.join("home"), &sb.home()).map_err(|e| e.to_string())?;
    }
    let bin = sb.root().join("bin");
    std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let shim = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(format!("parity-shim{}", std::env::consts::EXE_SUFFIX));
    for name in ["curl", "gh"] {
        std::fs::copy(&shim, bin.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))).map_err(|e| format!("shim: {e}"))?;
    }
    let replay = Replay::start(&read_json(&dir.join("cassette.json"))).map_err(|e| e.to_string())?;
    let clock = sb.root().join("clock");
    std::fs::write(&clock, PARITY_NOW_MS.to_string()).map_err(|e| e.to_string())?;
    let shim_log = sb.root().join("shim-log.jsonl");
    let out = sb.root().join("out.json");
    let (data_before, home_before) = (snapshot(&sb.data()), snapshot(&sb.home()));

    let seam = |f: &str| {
        let p = repo.join("rust/parity/seams").join(f).to_string_lossy().replace('\\', "/");
        if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") }
    };
    let mut cmd = match rust_cli {
        Some(bin) => {
            let mut c = Command::new(bin);
            c.args(["scrape", "--once"]);
            c
        }
        None => {
            let mut c = Command::new("node");
            c.args(["--import", &seam("fake-clock.mjs"), "--import", &seam("fetch-replay.mjs"), "--import", "tsx", "src/scraper/index.ts", "--once"]);
            c
        }
    };
    cmd.arg(format!("--out={}", out.display())).current_dir(sb.root()).env_clear();
    if rust_cli.is_some() {
        cmd.env("LLMQUOTA_ROOT", sb.root()).env("LLMQUOTA_DATA", sb.data());
    }
    for key in ["SystemRoot", "SYSTEMROOT", "TEMP", "TMP", "TMPDIR"] {
        if let Ok(v) = std::env::var(key) {
            cmd.env(key, v);
        }
    }
    let path = std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())))
        .map_err(|e| e.to_string())?;
    cmd.env("PATH", path)
        .env("HOME", sb.home())
        .env("USERPROFILE", sb.home())
        .env("TZ", "UTC")
        .env("LANG", "en_US.UTF-8")
        .env("PARITY_CLOCK_FILE", &clock)
        .env("PARITY_UPSTREAM", replay.url())
        .env("PARITY_SHIM_LOG", &shim_log)
        .env("PARITY_SHIM_CASSETTE", dir.join("shims.json"));
    for (k, v) in read_json(&dir.join("env.json")).as_object().into_iter().flatten() {
        cmd.env(k, v.as_str().unwrap_or(""));
    }
    if std::env::var_os("PARITY_VERBOSE").is_none() {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(180);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            return Err(format!("{name}: scrape did not finish in 180 s"));
        }
        std::thread::sleep(Duration::from_millis(100));
    };

    let mut roots = vec![sb.root().to_string_lossy().into_owned()];
    if let Ok(c) = sb.root().canonicalize() {
        roots.push(c.to_string_lossy().into_owned());
    }
    let state = std::fs::read_to_string(&out).map(|t| normalize::text(&t, &roots)).unwrap_or_default();
    let mut shims: Vec<String> = std::fs::read_to_string(&shim_log).unwrap_or_default().lines().map(|l| normalize::text(l, &roots)).collect();
    shims.sort();
    let requests: Vec<Value> = replay
        .sorted_log()
        .into_iter()
        .map(|v| serde_json::from_str(&normalize::text(&v.to_string(), &roots)).unwrap_or(v))
        .collect();
    Ok(json!({
        "exit_code": status.code(),
        "state": serde_json::from_str::<Value>(&state).unwrap_or(Value::String(state)),
        "requests": requests,
        "shim_calls": shims.iter().map(|l| serde_json::from_str::<Value>(l).unwrap_or(json!(l))).collect::<Vec<_>>(),
        "data_changes": diff(&data_before, &snapshot(&sb.data()), &roots, &[]),
        "home_changes": diff(&home_before, &snapshot(&sb.home()), &roots, &[]),
    }))
}
