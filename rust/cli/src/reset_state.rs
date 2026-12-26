//! `llmquota reset-state [--keep]`: replace data/state.json with a fresh mock
//! snapshot. Port of src/scripts/reset-state.ts.

use llmquota_core::json::number;
use llmquota_core::text::to_fixed;
use llmquota_scrapers::ctx::Ctx;
use llmquota_scrapers::mock::{generate, Rng};
use std::path::PathBuf;
use std::process::ExitCode;

pub fn run(argv: &[String]) -> ExitCode {
    let root = std::env::var_os("LLMQUOTA_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let data = std::env::var_os("LLMQUOTA_DATA").map(PathBuf::from).unwrap_or_else(|| root.join("data"));
    if argv.iter().any(|a| a == "--keep") {
        println!("[reset-state] --keep flag is a no-op in the current implementation");
    }
    let path = data.join("state.json");
    let _ = std::fs::remove_file(&path);
    let ctx = Ctx::new(llmquota_core::env::load(&root), root, data);
    let state = generate(&ctx, &path, &mut Rng::from_env(&ctx));
    if let Err(e) = llmquota_scrapers::tick::write_state(&path, &state) {
        eprintln!("[reset-state] {e}");
        return ExitCode::from(1);
    }
    let buckets = state["buckets"].as_array().cloned().unwrap_or_default();
    println!("[reset-state] wrote {} buckets to data/state.json", buckets.len());
    for b in &buckets {
        let pad = |s: &str, w: usize| format!("{s}{}", " ".repeat(w.saturating_sub(s.encode_utf16().count())));
        let used = to_fixed(b["capacity"]["used_pct"].as_f64().unwrap_or(0.0), 1);
        println!(
            "  {} {} used={:>5}% reset={}s",
            pad(b["model_id"].as_str().unwrap_or(""), 20),
            pad(b["waste_risk"].as_str().unwrap_or(""), 10),
            used,
            number(b["capacity"]["reset_in_seconds"].as_f64().unwrap_or(0.0))
        );
    }
    ExitCode::SUCCESS
}
