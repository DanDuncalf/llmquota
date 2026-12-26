//! Provider scrapers, keyed by card id (`SCRAPERS` in collect.ts).

pub mod chatgpt;
pub mod claude;
pub mod deepinfra;
pub mod deepseek;
pub mod gemini;
pub mod kimi;
pub mod util;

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
        // shortcut: ported provider by provider in M4; until then the card
        // shows a clear failure rather than a silently different result.
        _ => Err(Error::msg("not ported to Rust yet")),
    })
}
