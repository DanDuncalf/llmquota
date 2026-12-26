//! Provider scrapers, keyed by card id (`SCRAPERS` in collect.ts).

pub mod chatgpt;
pub mod claude;
pub mod copilot;
pub mod cursor;
pub mod deepinfra;
pub mod deepseek;
pub mod gateway;
pub mod gemini;
pub mod gemini_app;
pub mod keyed;
pub mod kimi;
pub mod kiro;
pub mod llama_cpp;
pub mod ollama;
pub mod perplexity;
pub mod minimax;
pub mod prepaid;
pub mod spend;
pub mod trae;
pub mod util;
pub mod windsurf;
pub mod xai;

use crate::base::Bucket;
use crate::ctx::Ctx;
use crate::http::Error;

/// Every card id with a registered scraper in the TS build.
pub const SCRAPER_IDS: &[&str] = &[
    "anthropic", "openai", "gemini", "moonshot", "minimax", "deepinfra", "deepseek", "qwen", "openrouter", "zai",
    "github-copilot", "cursor", "windsurf", "kiro", "ollama-cloud", "xai", "gemini-app", "trae", "perplexity",
    "llama-cpp", "novita", "hyperbolic", "vercel-ai", "opencode-zen", "together", "fireworks", "huggingface",
];

/// Run the scraper registered for `id`; None when no scraper exists.
pub async fn scrape(ctx: &Ctx, id: &str) -> Option<Result<Vec<Bucket>, Error>> {
    if !SCRAPER_IDS.contains(&id) {
        return None;
    }
    Some(match id {
        "anthropic" => claude::scrape(ctx).await,
        "openai" => chatgpt::scrape(ctx).await,
        "deepinfra" => deepinfra::scrape(ctx).await,
        "deepseek" => deepseek::scrape(ctx).await,
        "moonshot" => kimi::scrape(ctx).await,
        "gemini" => gemini::scrape(ctx).await,
        "minimax" => minimax::scrape(ctx).await,
        "qwen" => minimax::scrape_qwen(ctx).await,
        "openrouter" => keyed::openrouter(ctx).await,
        "zai" => keyed::zai(ctx).await,
        "novita" => prepaid::novita(ctx).await,
        "hyperbolic" => prepaid::hyperbolic(ctx).await,
        "together" => spend::together(ctx).await,
        "fireworks" => spend::fireworks(ctx).await,
        "huggingface" => spend::huggingface(ctx).await,
        "opencode-zen" => gateway::opencode(ctx).await,
        "vercel-ai" => gateway::vercel(ctx).await,
        "perplexity" => perplexity::scrape(ctx).await,
        "github-copilot" => copilot::scrape(ctx).await,
        "cursor" => cursor::scrape(ctx).await,
        "windsurf" => windsurf::scrape(ctx).await,
        "kiro" => kiro::scrape(ctx).await,
        "trae" => trae::scrape(ctx).await,
        "xai" => xai::scrape(ctx).await,
        "gemini-app" => gemini_app::scrape(ctx).await,
        "ollama-cloud" => ollama::scrape(ctx).await,
        "llama-cpp" => llama_cpp::scrape(ctx).await,
        // shortcut: ported provider by provider in M4; until then the card
        // shows a clear failure rather than a silently different result.
        _ => Err(Error::msg("not ported to Rust yet")),
    })
}
