// =============================================================================
// Express API server
// =============================================================================
// Endpoints:
//   GET /api/quota-state              → { state, summary }  (JSON)
//   GET /api/quota-state?format=text  → grouped text table   (text/plain)
//   GET /                            → same text table
//   GET /api/summary                  → alias for the text table
//   GET /api/health                   → liveness + state freshness
//   POST /api/cards/:id/refresh       → re-scrape one card into state.json
//
// Reads data/state.json fresh on every request (no caching) so the dashboard
// always sees the latest snapshot written by the scraper daemon. CORS is open
// by default because this is a local dev tool — bind only to 127.0.0.1.
// =============================================================================

// Load .env before reading any configuration.
import '../env.js';

import express from 'express';
import cors from 'cors';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { z } from 'zod';
import { StateSchema } from '../types/state-schema.js';
import { renderQuotaText, wantsText, wantsColor } from './text-render.js';
import { summarizeState } from './summary.js';
import { deleteCard, findCard, loadRegistry, saveCard } from '../cards/registry.js';
import { scrapeCardNow } from '../scraper/collect.js';
import { sortByRoutingPriority } from '../scraper/calculator.js';
import {
  applyPulseSettingsPatch,
  buildPulseSettingsView,
  loadPulseSettingsFile,
  recordCardRefresh,
  savePulseSettingsFile,
} from '../settings/pulseSettings.js';
import { isValidPulseView, PULSE_REFRESH_MAX, PULSE_REFRESH_MIN } from '../lib/pulse.js';
import type { CardLoadError, LoadedCard } from '../cards/registry.js';
import type {
  NormalizedQuotaBucket,
  Provider,
  PulseSettingsView,
  QuotaStateFile,
  StatusGroup,
} from '../types/quota.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const STATE_PATH = path.resolve(__dirname, '../../data/state.json');

const PORT = Number(process.env.API_PORT ?? 8787);
const HOST = process.env.API_HOST ?? '127.0.0.1';

const PulseViewSchema = z
  .number()
  .int()
  .refine(isValidPulseView, { message: 'unsupported graph view' });

const PulseSettingsPatchSchema = z.object({
  refresh_seconds: z.number().int().min(PULSE_REFRESH_MIN).max(PULSE_REFRESH_MAX).optional(),
  view_seconds: PulseViewSchema.optional(),
  smart_quiet: z.boolean().optional(),
  cards: z
    .record(
      z.string(),
      z.number().int().min(PULSE_REFRESH_MIN).max(PULSE_REFRESH_MAX).nullable(),
    )
    .optional(),
  card_views: z.record(z.string(), PulseViewSchema.nullable()).optional(),
});

// -----------------------------------------------------------------------------
// Helpers
// -----------------------------------------------------------------------------
function readState(): QuotaStateFile | null {
  try {
    if (!fs.existsSync(STATE_PATH)) return null;
    const raw = fs.readFileSync(STATE_PATH, 'utf8');
    const parsed = JSON.parse(raw);
    return StateSchema.parse(parsed) as QuotaStateFile;
  } catch (err) {
    console.error('[api] failed to read/validate state.json:', err);
    return null;
  }
}

interface DashboardResponse {
  state: QuotaStateFile;
  /** Card specs travel with the data so the UI can render without a rebuild. */
  cards: LoadedCard[];
  card_errors: CardLoadError[];
  /** Global/per-card refresh settings + computed effective cadence. */
  pulse_settings: PulseSettingsView;
  summary: {
    total_buckets: number;
    total_providers: number;
    providers: Provider[];
    available: StatusGroup;
    backup: StatusGroup;
    critical: StatusGroup;
    high: StatusGroup;
    exhausted: StatusGroup;
    unavailable: StatusGroup;
    metered: StatusGroup;
    metered_fallback: boolean;
    top_recommendation?: NormalizedQuotaBucket;
  };
}

function pulseSettingsView(state: QuotaStateFile | null): PulseSettingsView {
  const registry = loadRegistry();
  const ids = new Set<string>([
    ...registry.cards.map((c) => c.id),
    ...(state?.usage_pulse?.providers ?? []).map((p) => p.provider),
    ...(state?.buckets ?? []).map((b) => b.provider),
  ]);
  return buildPulseSettingsView(loadPulseSettingsFile(), state, [...ids]);
}

function buildResponse(state: QuotaStateFile, providerFilter?: string): DashboardResponse {
  const registry = loadRegistry();
  const summary = summarizeState(state);

  // Per-card polling sends ?provider=<id>; the summary is still computed over
  // the full snapshot so status panels stay correct, while the card payload
  // only carries that provider's buckets/models/pulse.
  const outState: QuotaStateFile = providerFilter
    ? {
        ...state,
        buckets: state.buckets.filter((b) => b.provider === providerFilter),
        provider_models: state.provider_models?.filter((m) => m.provider === providerFilter),
        usage_pulse: state.usage_pulse
          ? {
              ...state.usage_pulse,
              providers: state.usage_pulse.providers.filter(
                (p) => p.provider === providerFilter,
              ),
            }
          : undefined,
      }
    : state;

  return {
    state: outState,
    cards: registry.cards,
    card_errors: registry.errors,
    pulse_settings: pulseSettingsView(state),
    summary: {
      total_buckets: summary.visibleBuckets.length,
      total_providers: summary.providers.length,
      providers: summary.providers,
      available: summary.available,
      backup: summary.backup,
      critical: summary.critical,
      high: summary.high,
      exhausted: summary.exhausted,
      unavailable: summary.unavailable,
      metered: summary.metered,
      metered_fallback: summary.meteredFallback,
      top_recommendation: summary.topRecommendation,
    },
  };
}

// -----------------------------------------------------------------------------
// Server
// -----------------------------------------------------------------------------
const app = express();
app.use(cors({ origin: true, credentials: false }));
app.use(express.json());

app.get('/api/quota-state', (req, res) => {
  const state = readState();
  if (!state) {
    return res.status(503).json({
      error: 'state_unavailable',
      message: 'state.json not found or invalid — is the scraper running?',
    });
  }
  if (wantsText(req)) {
    res.type('text/plain; charset=utf-8').send(renderQuotaText(state, { color: wantsColor(req) }));
    return;
  }
  const provider =
    typeof req.query.provider === 'string' && req.query.provider ? req.query.provider : undefined;
  res.json(buildResponse(state, provider));
});

// Refresh-rate settings (global default + per-card overrides + smart quiet).
app.get('/api/settings', (_req, res) => {
  res.json(pulseSettingsView(readState()));
});

app.put('/api/settings', (req, res) => {
  const parsed = PulseSettingsPatchSchema.safeParse(req.body);
  if (!parsed.success) {
    return res.status(400).json({
      ok: false,
      errors: parsed.error.issues.map((i) => `${i.path.join('.') || 'settings'}: ${i.message}`),
    });
  }
  const next = applyPulseSettingsPatch(loadPulseSettingsFile(), parsed.data);
  savePulseSettingsFile(next);
  res.json({ ok: true, ...pulseSettingsView(readState()) });
});

// Convenience alias + bare-root text view so `curl 127.0.0.1:8787` just works.
const textHandler = (req: express.Request, res: express.Response) => {
  const state = readState();
  if (!state) {
    res
      .status(503)
      .type('text/plain; charset=utf-8')
      .send('state.json not found or invalid — is the scraper running?\n');
    return;
  }
  res.type('text/plain; charset=utf-8').send(renderQuotaText(state, { color: wantsColor(req) }));
};

app.get('/api/summary', textHandler);
app.get('/', textHandler);

app.get('/api/health', (_req, res) => {
  const state = readState();
  const registry = loadRegistry();
  const cardIds = new Set(registry.cards.map((c) => c.id));
  const bucketProviders = new Set((state?.buckets ?? []).map((b) => b.provider));

  res.json({
    ok: true,
    state_present: Boolean(state),
    state_generated_at: state?.generated_at ?? null,
    bucket_count: state?.buckets.length ?? 0,
    provider_count: bucketProviders.size,
    model_count: state
      ? (state.provider_models ?? []).reduce((s, m) => s + m.usage.length, 0)
      : 0,
    card_count: registry.cards.length,
    card_errors: registry.errors,
    // Data with no card (still rendered generically) and cards with no data
    // (JSON-only cards, or a scraper that has not ticked yet).
    orphan_providers: [...bucketProviders].filter((p) => !cardIds.has(p)),
    cards_without_data: registry.cards
      .filter((c) => c.shown)
      .map((c) => c.id)
      .filter((id) => !bucketProviders.has(id)),
    cards_hidden: registry.cards.filter((c) => !c.shown).length,
    card_dirs: registry.dirs,
  });
});

// -----------------------------------------------------------------------------
// Card CRUD — cards are JSON files; these endpoints edit them in place.
// -----------------------------------------------------------------------------
app.get('/api/cards', (_req, res) => {
  const registry = loadRegistry();
  res.json({
    cards: registry.cards,
    errors: registry.errors,
    dirs: registry.dirs,
    writable_dir: registry.dirs[registry.dirs.length - 1],
  });
});

// PUT is an upsert: the id in the path is authoritative, so a card can never be
// written to a different file than the one requested.
app.put('/api/cards/:id', (req, res) => {
  const result = saveCard(req.params.id, req.body);
  if (!result.ok) {
    return res.status(result.status).json({ ok: false, errors: result.errors });
  }
  res.status(result.status).json({ ok: true, card: result.card, errors: [] });
});

app.delete('/api/cards/:id', (req, res) => {
  const result = deleteCard(req.params.id);
  if (!result.ok) {
    return res.status(result.status).json({ ok: false, errors: result.errors });
  }
  res.json({ ok: true, file: result.file, errors: [] });
});

// Scrape one card on demand and merge its fresh buckets into state.json, so
// the dashboard grid updates immediately instead of waiting for the next
// daemon tick. Only quota buckets are replaced — provider_models (catalogs /
// local log rollups) refresh on the next full tick. `generated_at` stays the
// daemon's tick time: a per-card refresh does not make the rest of the
// snapshot fresher than it is.
app.post('/api/cards/:id/refresh', async (req, res) => {
  const card = findCard(req.params.id);
  if (!card) return res.status(404).json({ ok: false, errors: [`no card "${req.params.id}"`] });

  const state = readState();
  if (!state) {
    return res.status(503).json({ ok: false, errors: ['state.json not found or invalid'] });
  }
  if (state.source !== 'real') {
    return res
      .status(409)
      .json({ ok: false, errors: ['state snapshot is mock — refresh is disabled in mock mode'] });
  }

  try {
    const fresh = await scrapeCardNow(card);
    // Read-modify-write against the daemon's file: the atomic rename keeps a
    // reader from seeing a torn write; a daemon tick landing mid-merge is
    // re-written on its next pass (60s), which is acceptable for a local tool.
    const current = readState() ?? state;
    current.buckets = sortByRoutingPriority([
      ...current.buckets.filter((b) => b.provider !== card.id),
      ...fresh,
    ]);
    const tmp = `${STATE_PATH}.${process.pid}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(current, null, 2), 'utf8');
    fs.renameSync(tmp, STATE_PATH);
    // A manual card Refresh resets smart-quiet: the card goes back to its
    // configured cadence immediately (and stays there until it is quiet 5m
    // again). The scraper scheduler picks this up on its next 1s pass.
    recordCardRefresh(card.id);
    res.json({ ok: true, buckets: fresh.length, errors: [] });
  } catch (err) {
    console.error(`[api] refresh ${card.id} failed:`, err);
    res.status(500).json({
      ok: false,
      errors: [`scrape failed: ${err instanceof Error ? err.message : String(err)}`],
    });
  }
});

app.listen(PORT, HOST, () => {
  console.log(`[api] listening on http://${HOST}:${PORT}`);
  console.log(`[api]   GET /api/quota-state            (JSON)`);
  console.log(`[api]   GET /api/quota-state?provider=<id> (one card slice, full summary)`);
  console.log(`[api]   GET /api/quota-state?format=text (text table)`);
  console.log(`[api]   GET /api/settings               (refresh-rate settings + schedule)`);
  console.log(`[api]   PUT /api/settings               (update global/card rates, smart quiet)`);
  console.log(`[api]   GET /api/summary                (text table alias)`);
  console.log(`[api]   GET /api/health`);
  console.log(`[api]   GET /api/cards`);
  console.log(`[api]   PUT /api/cards/:id    (create/update one card JSON)`);
  console.log(`[api]   DELETE /api/cards/:id (remove one card JSON)`);
  console.log(`[api]   POST /api/cards/:id/refresh (re-scrape one card into state.json)`);
  console.log(`[api]   cards → ${loadRegistry().dirs.join(', ')}`);
  console.log(`[api]   state.json → ${STATE_PATH}`);
});
