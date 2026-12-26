//! Fake `curl` and `gh` for scraper parity: copied into a PATH directory under
//! those names. Logs argv and stdin to `PARITY_SHIM_LOG` (JSON lines) and
//! answers from `PARITY_SHIM_CASSETTE`: a JSON list of
//! `{ "program", "contains": [..argv substrings..], "stdout", "stderr", "status" }`.
//! With no matching entry it exits 127 with a fixed message.

use std::io::{Read, Write};

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let program = std::path::Path::new(&argv[0]).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let args = &argv[1..];
    let mut stdin = String::new();
    // curl reads secrets from stdin (`-K -`/`--data @-`); gh never reads it.
    if args.iter().any(|a| a == "-" || a.ends_with("@-") || a == "-K") {
        let _ = std::io::stdin().read_to_string(&mut stdin);
    }
    if let Some(log) = std::env::var_os("PARITY_SHIM_LOG") {
        let entry = serde_json::json!({ "program": program, "args": args, "stdin_len": stdin.len() });
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
            let _ = writeln!(f, "{entry}");
        }
    }
    let cassette: serde_json::Value = std::env::var_os("PARITY_SHIM_CASSETTE")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Array(vec![]));
    let hit = cassette.as_array().into_iter().flatten().find(|e| {
        e["program"].as_str() == Some(&program)
            && e["contains"].as_array().into_iter().flatten().all(|c| args.iter().any(|a| Some(a.as_str()) == c.as_str() || a.contains(c.as_str().unwrap_or("\u{0}"))))
    });
    match hit {
        Some(e) => {
            print!("{}", e["stdout"].as_str().unwrap_or(""));
            eprint!("{}", e["stderr"].as_str().unwrap_or(""));
            std::process::exit(e["status"].as_i64().unwrap_or(0) as i32);
        }
        None => {
            eprintln!("parity: no {program} answer for {}", args.join(" "));
            std::process::exit(127);
        }
    }
}
