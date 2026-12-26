//! `llmquota`: the command line. `llmquota [query] [flags]` is the agent
//! query (src/agent/cli.ts); `llmquota scrape` runs the scrapers.

use llmquota_scrapers::ctx::Ctx;
use llmquota_scrapers::tick::Engine;
use llmquota_scrapers::usage::local::Tracker;
use std::path::PathBuf;
use std::process::ExitCode;

mod cards_check;
mod gemini_login;
mod query;
mod reset_state;
mod stop;
mod autostart;
mod shadow;
mod migrate;


fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scrape") => scrape(&args[1..]),
        Some("query") => query::run(&args[1..]),
        Some("stop") => stop::run(),
        Some("autostart") => autostart::run(args.get(1).map(String::as_str)),
        Some("shadow") => shadow::run(&args[1..]),
        Some("migrate") => migrate::run(&args[1..]),
        Some("reset-state") => reset_state::run(&args[1..]),
        Some("gemini-login") => gemini_login::run(&args[1..]),
        Some("cards") if args.get(1).map(String::as_str) == Some("check") => cards_check::run(),
        _ => query::run(&args),
    }
}

fn scrape(args: &[String]) -> ExitCode {
    let layout = llmquota_core::paths::Layout::current();
    let (root, data) = (layout.root.clone(), layout.data.clone());
    let env = layout.env();
    let once = args.iter().any(|a| a == "--once");
    let mock = args.iter().any(|a| a == "--mock") || (!args.iter().any(|a| a == "--real") && env.get("USE_REAL_SCRAPERS").is_some_and(|v| v == "0"));
    let out = args
        .iter()
        .find_map(|a| a.strip_prefix("--out="))
        .map(str::to_string)
        .or_else(|| env.get("SCRAPE_OUT").cloned())
        .map(|p| std::path::absolute(&p).unwrap_or_else(|_| PathBuf::from(p)))
        .unwrap_or_else(|| data.join("state.json"));
    let ctx = Ctx::new(env, root, data);
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    if !once {
        let engine = if mock { Engine { mock: Some(llmquota_scrapers::mock::Rng::from_env(&ctx)), ..Default::default() } } else { Engine::default() };
        rt.block_on(llmquota_scrapers::daemon::run(std::sync::Arc::new(ctx), out, engine));
        return ExitCode::SUCCESS;
    }
    // One-shot scrapes still need the usage tables: a throwaway tracker.
    let mut engine = if mock {
        Engine { mock: Some(llmquota_scrapers::mock::Rng::from_env(&ctx)), ..Default::default() }
    } else {
        Engine::with_tracker(Tracker::new())
    };
    match rt.block_on(engine.tick(&ctx, &out)) {
        Ok(_) => {
            println!("[scraper] one-shot complete");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("[scraper] one-shot failed: {e}");
            ExitCode::from(1)
        }
    }
}
