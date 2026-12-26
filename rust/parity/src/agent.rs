//! Agent CLI parity (spec M5): run `llmquota [query] [flags]` against a
//! fixture snapshot with the dashboard API down and auto-refresh off, and
//! compare stdout, stderr and the exit code with the TypeScript CLI.

use crate::normalize;
use crate::sandbox::{Sandbox, PARITY_NOW_MS};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

pub struct Case {
    pub id: &'static str,
    pub fixture: &'static str,
    pub args: &'static [&'static str],
    /// Seconds after `PARITY_NOW` for the fake clock.
    pub later_s: i64,
    /// Extra environment for this case.
    pub env: &'static [(&'static str, &'static str)],
    /// The TypeScript script, and the Rust `llmquota` words before `args`.
    pub tool: (&'static str, &'static [&'static str]),
}

const QUERY: (&str, &[&str]) = ("src/agent/cli.ts", &[]);
const CARDS_CHECK: (&str, &[&str]) = ("src/scripts/cards-check.ts", &["cards", "check"]);
const RESET_STATE: (&str, &[&str]) = ("src/scripts/reset-state.ts", &["reset-state"]);

const fn c(id: &'static str, fixture: &'static str, args: &'static [&'static str]) -> Case {
    Case { id, fixture, args, later_s: 0, env: &[], tool: QUERY }
}

pub const CASES: &[Case] = &[
    c("list-text", "full", &[]),
    c("list-json", "full", &["--json"]),
    c("list-flag", "full", &["--list", "--json"]),
    c("sort-available", "full", &["--list", "--sort", "available", "--json"]),
    c("sort-underutilized", "full", &["--all", "--sort=underutilized", "--json"]),
    c("sort-expiring", "full", &["-l", "--sort", "expiring", "--json"]),
    c("sort-expiring-text", "full", &["--sort", "expiring"]),
    c("claude-text", "full", &["claude"]),
    c("claude-json", "full", &["claude", "--json"]),
    c("moonshot-json", "full", &["moonshot", "--json"]),
    c("kimi-text", "full", &["kimi", "--text"]),
    c("gemini-json", "full", &["gemini", "--json", "--no-models"]),
    c("account-json", "full", &["second@example", "--json"]),
    c("deepinfra-text", "full", &["deepinfra", "--plain"]),
    c("deepseek-sort", "full", &["deepseek", "--sort", "available", "--json"]),
    c("cursor-text", "full", &["cursor"]),
    c("model-partial", "full", &["sonnet", "--json"]),
    c("two-words", "full", &["open", "ai", "--json"]),
    c("unknown-text", "full", &["zzzz-nothing"]),
    c("unknown-json", "full", &["zzzz-nothing", "--json"]),
    c("help", "full", &["--help"]),
    c("bad-flag", "full", &["--bogus"]),
    c("bad-sort", "full", &["--sort", "fastest"]),
    c("no-refresh", "full", &["openai", "--no-refresh", "--json"]),
    Case { id: "stale-text", fixture: "full", args: &["claude"], later_s: 3 * 3600, env: &[], tool: QUERY },
    Case { id: "stale-list-json", fixture: "full", args: &["--json"], later_s: 20 * 60, env: &[], tool: QUERY },
    // A refresh that cannot finish in time keeps the snapshot and exits 1.
    Case { id: "refresh-timeout", fixture: "full", args: &["claude", "--refresh"], later_s: 0, env: &[("LLMQUOTA_REFRESH_TIMEOUT_MS", "1")], tool: QUERY },
    // Auto-refresh of a stale snapshot that times out still exits 0.
    Case { id: "auto-refresh-timeout", fixture: "full", args: &["--json"], later_s: 3600, env: &[("LLMQUOTA_AUTO_REFRESH", "1"), ("LLMQUOTA_REFRESH_TIMEOUT_MS", "1")], tool: QUERY },
    c("empty-dir", "empty", &["claude"]),
    c("mock-list", "mock", &["--json"]),
    c("extra-keys", "extra-keys", &[]),
    Case { id: "cards-check-full", fixture: "full", args: &[], later_s: 0, env: &[], tool: CARDS_CHECK },
    Case { id: "cards-check-broken", fixture: "cards", args: &[], later_s: 0, env: &[], tool: CARDS_CHECK },
    Case { id: "cards-check-empty", fixture: "empty", args: &[], later_s: 0, env: &[], tool: CARDS_CHECK },
    Case { id: "reset-state", fixture: "full", args: &["--keep"], later_s: 0, env: &[("PARITY_SEED", "3")], tool: RESET_STATE },
];

/// Run one case; `rust_cli` is the Rust `llmquota`, else the TypeScript CLI.
pub fn run(repo: &Path, case: &Case, rust_cli: Option<&Path>) -> Result<Value, String> {
    let sb = Sandbox::new(repo, &repo.join("rust/parity/fixtures").join(case.fixture)).map_err(|e| e.to_string())?;
    let clock = sb.root().join("clock");
    std::fs::write(&clock, (PARITY_NOW_MS + case.later_s * 1000).to_string()).map_err(|e| e.to_string())?;
    let seam = |f: &str| {
        let p = repo.join("rust/parity/seams").join(f).to_string_lossy().replace('\\', "/");
        if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") }
    };
    let mut cmd = match rust_cli {
        Some(bin) => {
            let mut c = Command::new(bin);
            c.args(case.tool.1);
            c
        }
        None => {
            let mut c = Command::new("node");
            c.args(["--import", &seam("fake-clock.mjs"), "--import", "tsx", case.tool.0]);
            c
        }
    };
    cmd.args(case.args).current_dir(sb.root()).env_clear();
    for key in ["PATH", "SystemRoot", "SYSTEMROOT", "TEMP", "TMP", "TMPDIR"] {
        if let Ok(v) = std::env::var(key) {
            cmd.env(key, v);
        }
    }
    cmd.env("HOME", sb.home())
        .env("USERPROFILE", sb.home())
        .env("TZ", "UTC")
        .env("LANG", "en_US.UTF-8")
        .env("PARITY_CLOCK_FILE", &clock)
        // Nothing listens on the discard port: the API probe fails fast.
        .env("LLMQUOTA_API", "http://127.0.0.1:9")
        .env("LLMQUOTA_AUTO_REFRESH", "0")
        .env("LLMQUOTA_ROOT", sb.root())
        .env("LLMQUOTA_DATA", sb.data());
    for (k, v) in case.env {
        cmd.env(k, v);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let roots = vec![sb.root().to_string_lossy().into_owned()];
    Ok(json!({
        "args": case.args,
        "fixture": case.fixture,
        "exit_code": out.status.code(),
        "stdout": normalize::text(&String::from_utf8_lossy(&out.stdout), &roots),
        "stderr": normalize::text(&String::from_utf8_lossy(&out.stderr), &roots),
    }))
}
