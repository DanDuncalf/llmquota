//! Provider scrapers, keyed by card id (`SCRAPERS` in collect.ts).

pub mod chatgpt;
pub mod chutes;
pub mod claude;
pub mod cloud_cn;
pub mod cloud_global;
pub mod copilot;
pub mod cursor;
pub mod deepinfra;
pub mod deepseek;
pub mod gateway;
pub mod gemini;
pub mod gemini_app;
pub mod groq;
pub mod keyed;
pub mod kimi;
pub mod kiro;
pub mod llama_cpp;
pub mod lmstudio;
pub mod mistral;
pub mod ollama;
pub mod ollama_local;
pub mod perplexity;
pub mod minimax;
pub mod prepaid;
pub mod replicate;
pub mod requesty;
pub mod sign;
pub mod siliconflow;
pub mod spend;
pub mod trae;
pub mod util;
pub mod windsurf;
pub mod xai;

use crate::base::Bucket;
use crate::ctx::Ctx;
use crate::http::Error;


/// Run the scraper registered for `id`; None when no scraper exists.
pub async fn scrape(ctx: &Ctx, id: &str) -> Option<Result<Vec<Bucket>, Error>> {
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
        "ollama" => ollama_local::scrape(ctx).await,
        "lmstudio" => lmstudio::scrape(ctx).await,
        "llama-cpp" => llama_cpp::scrape(ctx).await,
        "requesty" => requesty::scrape(ctx).await,
        "chutes" => chutes::scrape(ctx).await,
        "vertex" => cloud_global::vertex(ctx).await,
        "azure-openai" => cloud_global::azure_openai(ctx).await,
        "bedrock" => cloud_global::bedrock(ctx).await,
        "volcengine" => cloud_cn::volcengine(ctx).await,
        "hunyuan" => cloud_cn::hunyuan(ctx).await,
        "baidu" => cloud_cn::baidu(ctx).await,
        "groq" => groq::scrape(ctx).await,
        "mistral" => mistral::scrape(ctx).await,
        "replicate" => replicate::scrape(ctx).await,
        "siliconflow" => siliconflow::scrape(ctx).await,
        _ => return None,
    })
}

/// How the scraper for card `id` gets its numbers, in a few words for the
/// Cards table's Data column; None when no scraper exists (a template card).
pub fn data_method(id: &str) -> Option<&'static str> {
    Some(match id {
        "anthropic" => "Claude Code sign-in",
        "openai" => "Codex sign-in",
        "gemini" => "Antigravity sign-in",
        "moonshot" => "Kimi sign-in or API key",
        "github-copilot" => "GitHub CLI sign-in",
        "cursor" => "Cursor app sign-in",
        "windsurf" => "Windsurf app sign-in",
        "kiro" => "Kiro sign-in",
        "trae" => "Trae app sign-in",
        "xai" => "Grok sign-in",
        "gemini-app" | "perplexity" | "groq" | "replicate" | "siliconflow" => "Browser cookie",
        "mistral" => "Browser cookie or API key",
        "llama-cpp" | "ollama" | "lmstudio" => "Local server",
        "vertex" | "azure-openai" => "Cloud CLI or OAuth",
        "bedrock" | "volcengine" | "hunyuan" | "baidu" => "Cloud AK/SK",
        "deepinfra" | "deepseek" | "minimax" | "qwen" | "openrouter" | "zai" | "novita" | "hyperbolic" | "together"
        | "fireworks" | "huggingface" | "opencode-zen" | "vercel-ai" | "ollama-cloud" | "requesty" | "chutes" => "API key",
        _ => return None,
    })
}

#[cfg(test)]
mod data_method_tests {
    #[test]
    fn every_scraper_has_a_data_method() {
        let ids = include_str!("mod.rs");
        let start = ids.find("Some(match id {").unwrap();
        let end = ids[start..].find("_ => return None").unwrap() + start;
        for line in ids[start..end].lines() {
            if let Some(id) = line.trim().strip_prefix('"').and_then(|l| l.split('"').next()) {
                assert!(super::data_method(id).is_some(), "{id} has a scraper but no data method");
            }
        }
        assert_eq!(super::data_method("cerebras"), None);
    }
}
