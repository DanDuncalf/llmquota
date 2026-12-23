// =============================================================================
// Scraper collection — registry + per-card collection
// =============================================================================
// Shared by the daemon (src/scraper/index.ts, every tick) and the API
// (src/server/index.ts, POST /api/cards/:id/refresh). Kept in its own module
// so importing it has no daemon-loop side effects.
// =============================================================================

import { reconcileCardWindows, synthesizeUnavailable } from './cards.js';
import { enrichBucket, sortByRoutingPriority } from './calculator.js';
import { gateBlockedPlanWindows } from '../lib/availability.js';
import { scrapeClaude } from './providers/claude.js';
import { scrapeChatGPT } from './providers/chatgpt.js';
import { scrapeGemini } from './providers/gemini.js';
import { scrapeKimi } from './providers/kimi.js';
import { scrapeMiniMax } from './providers/minimax.js';
import { scrapeDeepSeek } from './providers/deepseek.js';
import { scrapeDeepInfra } from './providers/deepinfra.js';
import { scrapeQwen } from './providers/qwen.js';
import { scrapeOpenRouter } from './providers/openrouter.js';
import { scrapeZai } from './providers/zai.js';
import { scrapeCopilot } from './providers/copilot.js';
import { scrapeCursor } from './providers/cursor.js';
import { scrapeWindsurf } from './providers/windsurf.js';
import { scrapeKiro } from './providers/kiro.js';
import { scrapeOllamaCloud } from './providers/ollama-cloud.js';
import { scrapeXai } from './providers/xai.js';
import { scrapeGeminiApp } from './providers/gemini-app.js';
import { scrapeTrae } from './providers/trae.js';
import { scrapePerplexity } from './providers/perplexity.js';
import { scrapeLlamaCpp } from './providers/llama-cpp.js';
import { scrapeNovita } from './providers/novita.js';
import { scrapeHyperbolic } from './providers/hyperbolic.js';
import { scrapeVercelAi } from './providers/vercel-ai.js';
import { scrapeOpenCodeZen } from './providers/opencode-zen.js';
import { scrapeTogether } from './providers/together.js';
import { scrapeFireworks } from './providers/fireworks.js';
import { scrapeHuggingFace } from './providers/huggingface.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
import type { LoadedCard } from '../cards/registry.js';
import type { NormalizedQuotaBucket, Provider } from '../types/quota.js';

// -----------------------------------------------------------------------------
// Scraper registry — keyed by card id. A card without an entry here still gets
// a card; it just has no measurements (JSON-only cards).
// -----------------------------------------------------------------------------
export const SCRAPERS: Record<string, ProviderScraper> = {
  anthropic: scrapeClaude,
  openai: scrapeChatGPT,
  gemini: scrapeGemini,
  moonshot: scrapeKimi,
  minimax: scrapeMiniMax,
  deepinfra: scrapeDeepInfra,
  deepseek: scrapeDeepSeek,
  qwen: scrapeQwen,
  openrouter: scrapeOpenRouter,
  zai: scrapeZai,
  'github-copilot': scrapeCopilot,
  'cursor': scrapeCursor,
  'windsurf': scrapeWindsurf,
  'kiro': scrapeKiro,
  'ollama-cloud': scrapeOllamaCloud,
  'xai': scrapeXai,
  'gemini-app': scrapeGeminiApp,
  'trae': scrapeTrae,
  'perplexity': scrapePerplexity,
  'llama-cpp': scrapeLlamaCpp,
  'novita': scrapeNovita,
  'hyperbolic': scrapeHyperbolic,
  'vercel-ai': scrapeVercelAi,
  'opencode-zen': scrapeOpenCodeZen,
  'together': scrapeTogether,
  'fireworks': scrapeFireworks,
  'huggingface': scrapeHuggingFace,
};

/** Scrape one card and reconcile the result with its declared windows. Never
 *  throws: a failing scraper becomes an UNAVAILABLE card. */
async function scrapeOneCard(card: LoadedCard): Promise<RawBucket[]> {
  const scraper = SCRAPERS[card.id];
  if (!scraper) {
    return synthesizeUnavailable(
      card,
      'no scraper registered for this card yet — showing the card without measurements',
    );
  }
  try {
    return reconcileCardWindows(card, await scraper());
  } catch (err) {
    console.error(`[scraper] ${card.id} failed:`, err);
    return synthesizeUnavailable(
      card,
      `scrape failed: ${err instanceof Error ? err.message : String(err)}`,
    );
  }
}

/**
 * Run the given cards' scrapers (hidden cards skipped — they are templates
 * that live in the Cards view only). Used by the daemon tick.
 */
export async function collectCardBuckets(cards: LoadedCard[]): Promise<RawBucket[]> {
  const results = await Promise.all(
    cards.map(async (card) => (card.shown ? scrapeOneCard(card) : [])),
  );
  return results.flat();
}

/**
 * Enrich → account-headroom gate → routing order. Every writer (daemon tick,
 * per-card refresh, mock generator) must run the same pipeline.
 */
export function finalizeBuckets(
  raw: RawBucket[],
  specFor: (provider: Provider) => LoadedCard | undefined,
): NormalizedQuotaBucket[] {
  return sortByRoutingPriority(
    gateBlockedPlanWindows(raw.map(enrichBucket), (provider) => specFor(provider)),
  );
}

/**
 * Scrape a single card NOW and return its enriched buckets — for the API's
 * per-card refresh. Unlike the daemon pass this runs even for hidden cards:
 * the caller decides whether merging them into state.json makes sense.
 */
export async function scrapeCardNow(card: LoadedCard): Promise<NormalizedQuotaBucket[]> {
  const raw = await scrapeOneCard(card);
  return finalizeBuckets(raw, (provider) => (provider === card.id ? card : undefined));
}
