// =============================================================================
// Scraper daemon — orchestrator
// =============================================================================
// Runs every SCRAPE_INTERVAL seconds (default 60). Real provider scrapers are
// the default; pass --mock (or set USE_REAL_SCRAPERS=0) to use the local mock
// generator instead.
//
// The list of cards is DATA: it comes from the card registry (config/cards/ +
// data/cards/), re-read on every tick. A card with no registered scraper still
// renders — as UNAVAILABLE, with a reason — so adding a card is a JSON-only
// operation until you want real numbers for it.
//
// Usage:
//   npm run scrape          # real data (default)
//   npm run scrape:mock     # force mock
//   npm run dev             # scraper (real) + server + UI
//   npm run dev:mock        # scraper (mock) + server + UI
// =============================================================================

// Load .env before any module reads process.env at import time.
import '../env.js';

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { generateMockState } from './mock-generator.js';
import { collectCardBuckets, finalizeBuckets } from './collect.js';
import { loadRegistry } from '../cards/registry.js';
import { collectLocalUsage, rollup } from './usage/local-usage.js';
import { PulseTracker } from './usage/pulse.js';
import { PULSE_BUCKET_MS, PULSE_BUCKETS } from '../lib/pulse.js';
import { fetchCatalogs, fetchDeepInfraMonthly } from './usage/catalogs.js';
import { fetchDeepSeekPlatformUsage } from './usage/deepseek-platform.js';
import { buildProviderModels } from './usage/build.js';
import {
  computeCardSchedule,
  loadPulseSettingsFile,
} from '../settings/pulseSettings.js';
import type {
  QuotaStateFile,
  UsagePulse,
  UsagePulseProvider,
} from '../types/quota.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const STATE_PATH = path.resolve(__dirname, '../../data/state.json');

/**
 * Where this tick writes. The daemon owns data/state.json; out-of-band callers
 * (the agent's one-shot refresh, scripts) pass --out=PATH or SCRAPE_OUT so they
 * can never clobber a fresher daemon snapshot — or worse, overwrite it with a
 * degraded one when their process happens to lack provider credentials.
 */
function resolveOutputPath(argv: string[]): string {
  const inline = argv.find((a) => a.startsWith('--out='));
  const fromArg = inline ? inline.slice('--out='.length) : undefined;
  const chosen = fromArg ?? process.env.SCRAPE_OUT;
  return chosen ? path.resolve(chosen) : STATE_PATH;
}
const OUTPUT_PATH = resolveOutputPath(process.argv.slice(2));

// -----------------------------------------------------------------------------
// CLI flags
// -----------------------------------------------------------------------------
// Real data is the DEFAULT. Use --mock (or USE_REAL_SCRAPERS=0) for the
// drifting mock generator.
const args = new Set(process.argv.slice(2));
const hasFlagMock = args.has('--mock');
const hasFlagReal = args.has('--real');
const envForcedMock = process.env.USE_REAL_SCRAPERS === '0';
const useMock = hasFlagMock || (!hasFlagReal && envForcedMock);

const intervalSec = Math.max(10, Number(process.env.SCRAPE_INTERVAL ?? 60));
const oneShot = args.has('--once');

// Token-rate pulse sampler: only the live daemon needs it (one-shot agent
// refreshes write an agent snapshot that never renders the sparkline, and a
// baseline walk of the local session trees costs a few seconds).
let pulseTracker: PulseTracker | null = null;
/** Last published graph per card/provider; published on each card's schedule. */
const publishedPulse = new Map<string, UsagePulseProvider>();
const lastPulsePublishedAt = new Map<string, number>();
let pulseBusy = false;
let pulseInitialized = false;
/** Shown card ids from the most recent registry load (pulse scheduling set). */
let shownCardIds: string[] = [];
const PULSE_SCHEDULER_MS = 1000;

function pulseStateForWrite(): UsagePulse | undefined {
  if (!pulseTracker) return undefined;
  return {
    bucket_ms: PULSE_BUCKET_MS,
    buckets: PULSE_BUCKETS,
    providers: [...publishedPulse.values()].sort((a, b) =>
      a.provider.localeCompare(b.provider),
    ),
  };
}

/** Preserve the last published graphs across a daemon restart until refreshed. */
function seedPublishedPulse(): void {
  const end = (Math.floor(Date.now() / PULSE_BUCKET_MS) + 1) * PULSE_BUCKET_MS;
  try {
    if (fs.existsSync(OUTPUT_PATH)) {
      const raw = JSON.parse(fs.readFileSync(OUTPUT_PATH, 'utf8')) as Partial<QuotaStateFile>;
      if (raw.source === 'real') {
        for (const p of raw.usage_pulse?.providers ?? []) {
          if (p.provider && Array.isArray(p.models)) publishedPulse.set(p.provider, p);
        }
        // A provider that was active >15m before boot has no pulse entry in the
        // old snapshot (and the baseline walk skips old files), but its last
        // local-log activity is still known from provider_models. Seed an idle
        // entry so its card still shows the black graph (and smart-quiet can
        // recognise it).
        for (const pm of raw.provider_models ?? []) {
          if (publishedPulse.has(pm.provider)) continue;
          if (!pm.usage_source?.includes('local CLI')) continue;
          const last = pm.last_activity ? Date.parse(pm.last_activity) : NaN;
          if (!Number.isFinite(last)) continue;
          publishedPulse.set(pm.provider, {
            provider: pm.provider,
            end_ms: end,
            last_activity_ms: last,
            models: [],
          });
        }
      }
    }
  } catch {
    /* start empty */
  }
  // Every shown card gets an idle pulse entry so its header graph renders even
  // if no local transcript has ever reported tokens for that provider (DeepInfra
  // via a DeepInfra-configured Kimi model, Antigravity via the agy transcripts).
  // The tracker replaces it with real buckets as soon as that source moves.
  try {
    for (const card of loadRegistry().cards) {
      if (!card.shown || publishedPulse.has(card.id)) continue;
      publishedPulse.set(card.id, {
        provider: card.id,
        end_ms: end,
        last_activity_ms: Date.now(),
        models: [],
      });
    }
  } catch {
    /* start empty */
  }
}

// -----------------------------------------------------------------------------
// Real-mode orchestrator
// -----------------------------------------------------------------------------
async function collectReal(): Promise<QuotaStateFile> {
  const nowIso = new Date().toISOString();

  // Reload cards every tick so a card added/edited on disk shows up within one
  // interval, with no daemon restart.
  const registry = loadRegistry();
  shownCardIds = registry.cards.filter((c) => c.shown).map((c) => c.id);
  for (const e of registry.errors) {
    console.error(`[scraper] card error in ${e.file}: ${e.message}`);
  }
  // A card added while the daemon is running also needs the idle graph entry.
  const end = (Math.floor(Date.now() / PULSE_BUCKET_MS) + 1) * PULSE_BUCKET_MS;
  for (const id of shownCardIds) {
    if (publishedPulse.has(id)) continue;
    publishedPulse.set(id, { provider: id, end_ms: end, last_activity_ms: Date.now(), models: [] });
  }

  // Card quotas, provider model catalogs, and local token usage are all
  // independent — run them together.
  const [quotaResults, localUsage, catalogs, diMonthly, deepseekPlatform] = await Promise.all([
    collectCardBuckets(registry.cards),
    safeCall('local-usage', collectLocalUsage, {
      events: [],
      sourcesScanned: [],
      sourcesMissing: [],
      sourceLatest: {},
      sourceFiles: {},
    }),
    safeCall('catalogs', fetchCatalogs, null),
    safeCall('deepinfra-monthly', fetchDeepInfraMonthly, null),
    safeCall('deepseek-platform', fetchDeepSeekPlatformUsage, null),
  ]);

  const buckets = finalizeBuckets(quotaResults, (provider) =>
    registry.cards.find((c) => c.id === provider),
  );

  const provider_models = catalogs
    ? buildProviderModels({
        catalogs,
        rollups: rollup(localUsage.events),
        monthly: diMonthly,
        local: localUsage,
        deepseekPlatform,
      })
    : undefined;

  return {
    schema_version: 1,
    generated_at: nowIso,
    source: 'real',
    buckets,
    provider_models,
    // Published per card on its own refresh cadence by the pulse scheduler —
    // never recompute all cards here or a 60s quota tick would bypass slow
    // card rates and smart-quiet.
    usage_pulse: pulseStateForWrite(),
  };
}

async function safeCall<T>(name: string, fn: () => Promise<T>, fallback: T): Promise<T> {
  try {
    return await fn();
  } catch (err) {
    console.error(`[scraper] ${name} failed:`, err);
    return fallback;
  }
}

function writeState(state: QuotaStateFile): void {
  fs.mkdirSync(path.dirname(OUTPUT_PATH), { recursive: true });
  const tmp = `${OUTPUT_PATH}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(state, null, 2), 'utf8');
  fs.renameSync(tmp, OUTPUT_PATH);
}

// -----------------------------------------------------------------------------
// Daemon loop
// -----------------------------------------------------------------------------
async function tick(): Promise<void> {
  const t0 = Date.now();
  const state = useMock ? generateMockState(OUTPUT_PATH) : await collectReal();
  writeState(state);
  const dt = Date.now() - t0;
  const summary = state.buckets
    .map((b) => `${b.model_id}:${b.waste_risk}/${b.capacity.used_pct.toFixed(1)}%`)
    .join('  ');
  console.log(
    `[scraper:${state.source}] wrote ${state.buckets.length} buckets to ${OUTPUT_PATH} in ${dt}ms — ${summary}`,
  );
}

// The pulse scheduler publishes due cards into state.json without re-running
// the quota scrapers: read the current snapshot (preserving a server-side
// per-card refresh), replace only usage_pulse, and write atomically.
function mergePulseIntoDiskState(pulse: UsagePulse): void {
  try {
    if (!fs.existsSync(OUTPUT_PATH)) return;
    const raw = JSON.parse(fs.readFileSync(OUTPUT_PATH, 'utf8')) as Partial<QuotaStateFile>;
    if (!raw || raw.source !== 'real') return;
    raw.usage_pulse = pulse;
    writeState(raw as QuotaStateFile);
  } catch (err) {
    console.error('[scraper] pulse merge failed:', err);
  }
}

function startPulseLoop(): void {
  const tracker = pulseTracker;
  if (!tracker) return;
  const scheduler = async (): Promise<void> => {
    if (pulseBusy) return;
    const now = Date.now();
    const settings = loadPulseSettingsFile();
    const candidates = new Set<string>([...shownCardIds, ...publishedPulse.keys()]);
    const due: string[] = [];
    for (const id of candidates) {
      const entry = publishedPulse.get(id);
      const sched = computeCardSchedule(settings, id, {
        eligible: Boolean(entry),
        lastActivityMs: entry?.last_activity_ms,
        now,
        resets: settings.resets,
      });
      const last = lastPulsePublishedAt.get(id) ?? 0;
      if (!pulseInitialized || now - last >= sched.effective_seconds * 1000) due.push(id);
    }
    if (due.length === 0) return;

    pulseBusy = true;
    try {
      await tracker.poll();
      const snap = tracker.snapshot(now);
      const byProvider = new Map(snap.providers.map((p) => [p.provider, p] as const));
      const publishIds = new Set(due);
      // A provider seen for the first time (or whose movement surfaced during
      // another card's poll) publishes immediately; its cadence starts now.
      for (const p of snap.providers) {
        if (!lastPulsePublishedAt.has(p.provider)) publishIds.add(p.provider);
      }
      for (const provider of publishIds) {
        const entry = byProvider.get(provider);
        if (entry) publishedPulse.set(provider, entry);
        lastPulsePublishedAt.set(provider, now);
      }
      pulseInitialized = true;
      mergePulseIntoDiskState(pulseStateForWrite() as UsagePulse);
    } catch (err) {
      console.error('[scraper] pulse poll failed:', err);
    } finally {
      pulseBusy = false;
    }
  };
  void scheduler();
  setInterval(() => void scheduler(), PULSE_SCHEDULER_MS);
}

function startDaemon(): void {
  console.log(
    `[scraper] starting in ${useMock ? 'MOCK' : 'REAL'} mode, interval=${intervalSec}s`,
  );
  if (!useMock && !oneShot) {
    seedPublishedPulse();
    pulseTracker = new PulseTracker(
      [...publishedPulse.values()].map((p) => ({
        provider: p.provider,
        last_activity_ms: p.last_activity_ms,
      })),
    );
  }
  // Run once immediately so the dashboard has data on first paint. The pulse
  // baseline walk runs after it so the first quota snapshot is not delayed.
  tick()
    .catch((err) => console.error('[scraper] initial tick failed:', err))
    .finally(() => startPulseLoop());
  setInterval(() => {
    tick().catch((err) => console.error('[scraper] tick failed:', err));
  }, intervalSec * 1000);
}

function runOnce(): void {
  tick()
    .then(() => {
      console.log('[scraper] one-shot complete');
      process.exit(0);
    })
    .catch((err) => {
      console.error('[scraper] one-shot failed:', err);
      process.exit(1);
    });
}

// --once flag → exit after first tick (useful for cron jobs)
if (args.has('--once')) {
  runOnce();
} else {
  startDaemon();
}