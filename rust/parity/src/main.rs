//! `parity` — record TypeScript goldens and check a server against them.
//!
//!   parity record [--tz <tz>]... [--only <scenario>]
//!   parity check  [--target ts|rust:<bin>] [--tz <tz>]... [--only <scenario>] [--match <id substring>]
//!   parity scrape record|check [--target ts|rust:<bin>] [--only <scenario>]
//!   parity agent  record|check [--target ts|rust:<bin>] [--only <case>]
//!   parity diff   [--a ts] [--b ts|rust:<bin>] [--tz <tz>]... [--repeat N] [--only <scenario>]
//!
//! Default time zones: America/Los_Angeles and UTC. See README.md.

mod agent;
mod corpus;
mod http;
mod normalize;
mod record;
mod replay;
mod scrape;
mod sandbox;
mod server;

use record::Recorded;
use serde_json::Value;
use server::Target;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_TZS: &[&str] = &["America/Los_Angeles", "UTC"];

struct Args {
    cmd: String,
    tzs: Vec<String>,
    only: Option<String>,
    matching: Option<String>,
    skip: Vec<String>,
    target: String,
    a: String,
    b: String,
    repeat: usize,
    /// Sub-command for `scrape` (record|check).
    cmd2: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().ok_or("usage: parity record|check|diff|scrape [options]")?;
    let cmd2 = if cmd == "scrape" || cmd == "agent" { it.next() } else { None };
    let mut a = Args { cmd, tzs: vec![], only: None, matching: None, skip: vec![], target: "ts".into(), a: "ts".into(), b: "ts".into(), repeat: 1, cmd2 };
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--tz" => a.tzs.push(val()?),
            "--only" => a.only = Some(val()?),
            "--match" => a.matching = Some(val()?),
            "--skip" => a.skip.push(val()?),
            "--target" => a.target = val()?,
            "--a" => a.a = val()?,
            "--b" => a.b = val()?,
            "--repeat" => a.repeat = val()?.parse().map_err(|_| "--repeat needs a number")?,
            other => return Err(format!("unknown option {other}")),
        }
    }
    if a.tzs.is_empty() {
        a.tzs = DEFAULT_TZS.iter().map(|s| s.to_string()).collect();
    }
    Ok(a)
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("repo root")
}

fn golden_dir(repo: &Path, tz: &str) -> PathBuf {
    repo.join("rust/parity/golden").join(tz.replace('/', "_"))
}

fn blob_dir(repo: &Path) -> PathBuf {
    repo.join("rust/parity/golden/blobs")
}

fn scenarios(only: &Option<String>, skip: &[String]) -> Vec<corpus::Scenario> {
    corpus::all()
        .into_iter()
        .filter(|s| only.as_ref().is_none_or(|o| match o.strip_suffix('*') {
            Some(prefix) => s.name.starts_with(prefix),
            None => &s.name == o,
        }))
        .filter(|s| !skip.contains(&s.name))
        .collect()
}

fn check_node_version(repo: &Path) -> Result<(), String> {
    let want = std::fs::read_to_string(repo.join("rust/parity/NODE_VERSION")).map_err(|e| e.to_string())?;
    let out = std::process::Command::new("node").arg("--version").output().map_err(|e| e.to_string())?;
    let have = String::from_utf8_lossy(&out.stdout);
    let major = have.trim().trim_start_matches('v').split('.').next().unwrap_or("").to_string();
    if major != want.trim() {
        return Err(format!("goldens are recorded with Node {} but node is {}", want.trim(), have.trim()));
    }
    Ok(())
}

fn record(args: &Args, repo: &Path) -> Result<(), String> {
    check_node_version(repo)?;
    let target = Target::Ts { repo: repo.to_path_buf() };
    std::fs::create_dir_all(blob_dir(repo)).map_err(|e| e.to_string())?;
    for tz in &args.tzs {
        let dir = golden_dir(repo, tz);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for sc in scenarios(&args.only, &args.skip) {
            let recs = record::run(&target, repo, &sc, tz).map_err(|e| format!("{}: {e}", sc.name))?;
            for (sha, text) in recs.iter().filter_map(|r| r.blob.as_ref()) {
                std::fs::write(blob_dir(repo).join(format!("{sha}.txt")), text).map_err(|e| e.to_string())?;
            }
            let values: Vec<&Value> = recs.iter().map(|r| &r.value).collect();
            let text = serde_json::to_string_pretty(&values).unwrap() + "\n";
            std::fs::write(dir.join(format!("{}.json", sc.name)), text).map_err(|e| e.to_string())?;
            println!("recorded {tz} {} ({} records)", sc.name, recs.len());
        }
    }
    Ok(())
}

/// Describe how two records differ, field by field, with a text excerpt for bodies.
fn describe(expected: &Value, actual: &Value, repo: &Path, live_blob: Option<&str>) -> String {
    let mut out = String::new();
    for key in ["status", "content_type", "headers", "body", "data_changes"] {
        if expected.get(key) != actual.get(key) {
            out.push_str(&format!(
                "    {key}: expected {}\n    {key}:   actual {}\n",
                serde_json::to_string(&expected.get(key)).unwrap(),
                serde_json::to_string(&actual.get(key)).unwrap()
            ));
            if key == "body" {
                let exp_text = expected["body"]["text"].as_str().map(str::to_string).or_else(|| {
                    expected["body"]["blob"]
                        .as_str()
                        .and_then(|sha| std::fs::read_to_string(blob_dir(repo).join(format!("{sha}.txt"))).ok())
                });
                let act_text = actual["body"]["text"].as_str().or(live_blob);
                if let (Some(e), Some(a)) = (exp_text, act_text) {
                    let at = e.bytes().zip(a.bytes()).position(|(x, y)| x != y).unwrap_or(e.len().min(a.len()));
                    let from = at.saturating_sub(80);
                    let clip = |s: &str| s.get(from..(at + 80).min(s.len())).unwrap_or("").to_string();
                    out.push_str(&format!("    first body difference at byte {at}:\n      expected …{}…\n        actual …{}…\n", clip(&e), clip(a)));
                }
            }
        }
    }
    out
}

/// Compare two record lists by id; returns the number of mismatches.
fn compare(name: &str, expected: &[Value], actual: &[Recorded], repo: &Path) -> usize {
    let mut bad = 0;
    for e in expected {
        let id = e["id"].as_str().unwrap_or("?");
        match actual.iter().find(|a| a.value["id"] == e["id"]) {
            None => {
                bad += 1;
                println!("  MISSING {name} :: {id}");
            }
            Some(a) if e != &a.value => {
                bad += 1;
                println!("  MISMATCH {name} :: {id}");
                print!("{}", describe(e, &a.value, repo, a.blob.as_ref().map(|(_, t)| t.as_str())));
            }
            Some(_) => {}
        }
    }
    for a in actual {
        if !expected.iter().any(|e| e["id"] == a.value["id"]) {
            bad += 1;
            println!("  EXTRA {name} :: {}", a.value["id"].as_str().unwrap_or("?"));
        }
    }
    bad
}

fn check(args: &Args, repo: &Path) -> Result<usize, String> {
    let target = Target::parse(&args.target, repo)?;
    let mut bad = 0;
    for tz in &args.tzs {
        for sc in scenarios(&args.only, &args.skip) {
            let path = golden_dir(repo, tz).join(format!("{}.json", sc.name));
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut expected: Vec<Value> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let mut actual = record::run(&target, repo, &sc, tz).map_err(|e| format!("{}: {e}", sc.name))?;
            if let Some(m) = &args.matching {
                // Every request is still sent; only the comparison narrows.
                expected.retain(|v| v["id"].as_str().is_some_and(|id| id.contains(m.as_str())));
                actual.retain(|r| r.value["id"].as_str().is_some_and(|id| id.contains(m.as_str())));
            }
            let n = compare(&format!("{tz}/{}", sc.name), &expected, &actual, repo);
            println!("{} {tz} {} ({} records)", if n == 0 { "ok  " } else { "FAIL" }, sc.name, actual.len());
            bad += n;
        }
    }
    Ok(bad)
}

fn diff(args: &Args, repo: &Path) -> Result<usize, String> {
    let (a, b) = (Target::parse(&args.a, repo)?, Target::parse(&args.b, repo)?);
    let mut bad = 0;
    for round in 1..=args.repeat {
        for tz in &args.tzs {
            for sc in scenarios(&args.only, &args.skip) {
                let ra = record::run(&a, repo, &sc, tz).map_err(|e| format!("{}: {e}", sc.name))?;
                let rb = record::run(&b, repo, &sc, tz).map_err(|e| format!("{}: {e}", sc.name))?;
                let expected: Vec<Value> = ra.into_iter().map(|r| r.value).collect();
                let n = compare(&format!("round {round} {tz}/{}", sc.name), &expected, &rb, repo);
                if n > 0 {
                    println!("FAIL round {round} {tz} {}", sc.name);
                }
                bad += n;
            }
        }
        println!("round {round}: {} mismatches so far", bad);
    }
    Ok(bad)
}

/// `parity scrape record|check [--only <scenario>]` (TypeScript side for now).
fn scrape_cmd(args: &Args, repo: &Path) -> Result<usize, String> {
    let mode = args.target.as_str();
    let rust_cli = match server::Target::parse(mode, repo)? {
        server::Target::Rust { bin } => Some(bin),
        server::Target::Ts { .. } => None,
    };
    if rust_cli.is_some() && args.cmd2.as_deref() == Some("record") {
        return Err("goldens are recorded from the TypeScript scraper only (--target ts)".into());
    }
    let mut bad = 0;
    for name in scrape::scenarios(repo) {
        if args.only.as_ref().is_some_and(|o| o != &name) {
            continue;
        }
        let before = bad;
        let got = scrape::run(repo, &name, rust_cli.as_deref())?;
        let golden = scrape::scenario_dir(repo, &name).join("golden.json");
        let text = serde_json::to_string_pretty(&got).unwrap() + "\n";
        if args.cmd2.as_deref() == Some("record") {
            std::fs::write(&golden, text).map_err(|e| e.to_string())?;
            println!("recorded scrape {name}");
        } else {
            let want: Value = serde_json::from_str(&std::fs::read_to_string(&golden).map_err(|e| format!("{}: {e}", golden.display()))?)
                .map_err(|e| e.to_string())?;
            for key in ["exit_code", "state", "requests", "shim_calls", "data_changes", "home_changes"] {
                if want.get(key) != got.get(key) {
                    bad += 1;
                    println!("  MISMATCH scrape {name} :: {key}");
                    print_first_diffs(want.get(key), got.get(key));
                }
            }
            println!("{} scrape {name} ({mode})", if bad == before { "ok  " } else { "FAIL" });
            if bad != before && std::env::var_os("PARITY_VERBOSE").is_some() {
                println!("{}", serde_json::to_string_pretty(&got).unwrap());
            }
        }
    }
    Ok(bad)
}

/// `parity agent record|check [--only <case>]`: the agent query CLI.
fn agent_cmd(args: &Args, repo: &Path) -> Result<usize, String> {
    let mode = args.target.as_str();
    let rust_cli = match server::Target::parse(mode, repo)? {
        server::Target::Rust { bin } => Some(bin),
        server::Target::Ts { .. } => None,
    };
    let record = args.cmd2.as_deref() == Some("record");
    if rust_cli.is_some() && record {
        return Err("goldens are recorded from the TypeScript CLI only (--target ts)".into());
    }
    let dir = repo.join("rust/parity/agent");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut bad = 0;
    for case in agent::CASES {
        if args.only.as_ref().is_some_and(|o| o != case.id) {
            continue;
        }
        let got = agent::run(repo, case, rust_cli.as_deref())?;
        let golden = dir.join(format!("{}.json", case.id));
        if record {
            std::fs::write(&golden, serde_json::to_string_pretty(&got).unwrap() + "\n").map_err(|e| e.to_string())?;
            println!("recorded agent {}", case.id);
            continue;
        }
        let want: Value = serde_json::from_str(&std::fs::read_to_string(&golden).map_err(|e| format!("{}: {e}", golden.display()))?).map_err(|e| e.to_string())?;
        let before = bad;
        for key in ["exit_code", "stdout", "stderr"] {
            if want.get(key) != got.get(key) {
                bad += 1;
                println!("  MISMATCH agent {} :: {key}", case.id);
                if std::env::var_os("PARITY_VERBOSE").is_some() {
                    println!("--- want\n{}\n--- got\n{}", want[key].as_str().unwrap_or(&want[key].to_string()), got[key].as_str().unwrap_or(&got[key].to_string()));
                }
            }
        }
        println!("{} agent {} ({mode})", if bad == before { "ok  " } else { "FAIL" }, case.id);
    }
    Ok(bad)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let repo = repo_root();
    normalize::init_version(&repo);
    let result = match args.cmd.as_str() {
        "record" => record(&args, &repo).map(|_| 0),
        "check" => check(&args, &repo),
        "diff" => diff(&args, &repo),
        "scrape" => scrape_cmd(&args, &repo),
        "agent" => agent_cmd(&args, &repo),
        "count" => {
            println!("{} requests in {} scenarios", corpus::request_count(), corpus::all().len());
            Ok(0)
        }
        other => Err(format!("unknown command {other}")),
    };
    match result {
        Ok(0) => ExitCode::SUCCESS,
        Ok(n) => {
            eprintln!("{n} mismatches");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// The first few lines where two JSON values differ (CI logs have no files).
fn print_first_diffs(want: Option<&Value>, got: Option<&Value>) {
    let pretty = |v: Option<&Value>| v.map(|v| serde_json::to_string_pretty(v).unwrap()).unwrap_or_default();
    let (w, g) = (pretty(want), pretty(got));
    let (wl, gl): (Vec<&str>, Vec<&str>) = (w.lines().collect(), g.lines().collect());
    let mut shown = 0;
    for i in 0..wl.len().max(gl.len()) {
        let (a, b) = (wl.get(i).copied().unwrap_or("<end>"), gl.get(i).copied().unwrap_or("<end>"));
        if a != b {
            println!("    line {}: want {}", i + 1, a.trim());
            println!("    line {}: got  {}", i + 1, b.trim());
            shown += 1;
            if shown == 8 {
                break;
            }
        }
    }
}
