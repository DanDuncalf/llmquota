//! `llmquota cards check`: validate every card file. Port of
//! src/scripts/cards-check.ts.

use llmquota_core::cards::{self, path_str};
use serde_json::Value;
use std::path::PathBuf;
use std::process::ExitCode;

fn pad_end(s: &str, w: usize) -> String {
    format!("{s}{}", " ".repeat(w.saturating_sub(s.encode_utf16().count())))
}

pub fn run() -> ExitCode {
    let root = std::env::var_os("LLMQUOTA_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let data = std::env::var_os("LLMQUOTA_DATA").map(PathBuf::from).unwrap_or_else(|| root.join("data"));
    let reg = cards::load_registry(&root, &data);
    let mut failed = false;
    let mut fail = |m: String| {
        failed = true;
        eprintln!("  FAIL  {m}");
    };
    println!("card dirs: {}", reg.dirs.iter().map(|d| path_str(d)).collect::<Vec<_>>().join(", "));
    println!("cards: {} ({} shown)", reg.cards.len(), reg.cards.iter().filter(|c| c.shown).count());
    for card in &reg.cards {
        let windows: Vec<&Value> = card.value.get("windows").and_then(Value::as_array).map(|w| w.iter().collect()).unwrap_or_default();
        let mut seen: Vec<&str> = Vec::new();
        for w in &windows {
            let id = w.get("id").and_then(Value::as_str).unwrap_or("");
            if seen.contains(&id) {
                fail(format!("{}: duplicate window id \"{id}\"", card.id));
            }
            seen.push(id);
        }
        for w in windows.iter().filter(|w| w.get("tier").and_then(Value::as_str) == Some("metered") && w.get("display").and_then(Value::as_str) == Some("percent")) {
            eprintln!("  warn  {}/{}: metered tier but display \"percent\"", card.id, w.get("id").and_then(Value::as_str).unwrap_or(""));
        }
        println!(
            "  {}  {} {} {:>2}w  {}",
            if card.shown { "ok  " } else { "tmpl" },
            pad_end(&card.id, 14),
            pad_end(&card.label, 18),
            windows.len(),
            card.value.get("source").and_then(Value::as_str).unwrap_or("")
        );
    }
    for e in &reg.errors {
        fail(format!("{}: {}", e["file"].as_str().unwrap_or(""), e["message"].as_str().unwrap_or("")));
    }
    let state = std::fs::read_to_string(data.join("state.json")).ok().and_then(|t| llmquota_core::jsparse::parse(&t).ok());
    match state {
        Some(st) => {
            let mut present: Vec<String> = Vec::new();
            for b in st.get("buckets").and_then(Value::as_array).into_iter().flatten() {
                let p = b.get("provider").and_then(Value::as_str).unwrap_or("").to_string();
                if !present.contains(&p) {
                    present.push(p);
                }
            }
            let orphans: Vec<&String> = present.iter().filter(|p| !p.is_empty() && reg.find(p).is_none()).collect();
            let without: Vec<&String> = reg.cards.iter().filter(|c| c.shown).map(|c| &c.id).filter(|id| !present.contains(id)).collect();
            if !orphans.is_empty() {
                eprintln!("  warn  buckets with no card (render generically): {}", orphans.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
            }
            if !without.is_empty() {
                println!("  note  cards with no data in the last snapshot: {}", without.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
            }
        }
        None => println!("  note  no readable data/state.json — skipped the snapshot cross-check"),
    }
    if failed {
        eprintln!("cards:check FAILED");
        return ExitCode::from(1);
    }
    println!("cards:check OK");
    ExitCode::SUCCESS
}
