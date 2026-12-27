// =============================================================================
// Express API server
// =============================================================================
// Endpoints:
//   GET /api/quota-state              → { state, summary }  (JSON)
//   GET /api/quota-state?format=text  → grouped text table   (text/plain)
//   GET /                             → the dashboard UI (built dist-ui/)
//   GET /api/session                  → { token } — per-install write token
//   GET /api/summary                  → the text table
//   GET /api/health                   → liveness + state freshness
//   PUT/POST/DELETE /api/*            → mutations; need the write token
//   POST /api/cards/:id/refresh       → re-scrape one card into state.json
//   GET /api/cards/:id/logo           → the card's site logo (PNG) for native clients
//
// Reads data/state.json fresh on every request (no caching) so the dashboard
// always sees the latest snapshot written by the scraper daemon.
//
// Security model (local tool, no login): the server binds 127.0.0.1 and the
// adversary is a malicious web page in the user's browser. There is NO cors
// middleware — SOP keeps cross-origin pages from reading anything. hostGuard
// blocks DNS rebinding (foreign Host → 403), originGuard + requireWriteToken
// block cross-origin mutations (see src/server/auth.ts). GETs stay open so
// curl and the agent layer (GET-only) keep working. Bind only to 127.0.0.1.
// =============================================================================

// Load .env before reading any configuration.
import '../env.js';

import express from 'express';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { z } from 'zod';
import { StateSchema } from '../types/state-schema.js';
import { renderQuotaText, wantsText, wantsColor } from './text-render.js';
import {
  writeJsonAtomicWithRetry,
  withStateFileLock,
} from '../atomic-write.js';
import { summarizeState } from './summary.js';
import { computeActiveAlerts } from '../lib/alerts.js';
import { deleteCard, findCard, loadRegistry, saveCard } from '../cards/registry.js';
import { scrapeCardNow } from '../scraper/collect.js';
import { sortByRoutingPriority } from '../scraper/calculator.js';
import {
  API_TOKEN_PATH,
  hostGuard,
  loadOrCreateApiToken,
  originGuard,
  RefreshRateLimiter,
  requireWriteToken,
} from './auth.js';
import {
  applyPulseSettingsPatch,
  buildPulseSettingsView,
  loadPulseSettingsFile,
  recordCardRefresh,
  savePulseSettingsFile,
} from '../settings/pulseSettings.js';
import { PULSE_REFRESH_MAX, PULSE_REFRESH_MIN, PULSE_VIEW_MAX, PULSE_VIEW_MIN } from '../lib/pulse.js';
import { ALERT_THRESHOLD_MAX, ALERT_THRESHOLD_MIN, ALIAS_MAX } from '../settings/pulseSettings.js';
import type { CardLoadError, LoadedCard } from '../cards/registry.js';
import type {
  ActiveAlert,
  NormalizedQuotaBucket,
  Provider,
  PulseSettingsView,
  QuotaStateFile,
  StatusGroup,
} from '../types/quota.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const STATE_PATH = path.resolve(__dirname, '../../data/state.json');
const DIST_DIR = path.resolve(__dirname, '../../dist-ui');

const PORT = Number(process.env.API_PORT ?? 8787);
const HOST = process.env.API_HOST ?? '127.0.0.1';

// Per-install write token (created on first boot) + refresh throttle. See
// src/server/auth.ts for why reads stay open and writes are gated.
const apiToken = loadOrCreateApiToken();
const refreshLimiter = new RefreshRateLimiter();

const PulseViewSchema = z.number().int().min(PULSE_VIEW_MIN).max(PULSE_VIEW_MAX);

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
  account_aliases: z
    .record(z.string(), z.record(z.string(), z.string().max(ALIAS_MAX).nullable()))
    .optional(),
  alerts: z
    .object({
      enabled: z.boolean().optional(),
      used_pct_threshold: z.number().int().min(ALERT_THRESHOLD_MIN).max(ALERT_THRESHOLD_MAX).optional(),
      notify_unavailable: z.boolean().optional(),
      toast: z.boolean().optional(),
      cards: z
        .record(z.string(), z.number().int().min(ALERT_THRESHOLD_MIN).max(ALERT_THRESHOLD_MAX).nullable())
        .optional(),
    })
    .optional(),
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
  /** Currently active alerts (derived from this snapshot + alert settings). */
  alerts: ActiveAlert[];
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
  const alertSettings = loadPulseSettingsFile().alerts;
  const alerts = computeActiveAlerts({
    buckets: state.buckets,
    settings: alertSettings,
    unavailableProviders: new Set(summary.unavailable.providers),
    isShown: (p) => registry.cards.find((c) => c.id === p)?.shown === true,
    specFor: (p) => registry.cards.find((c) => c.id === p),
  });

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
    alerts,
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
app.disable('x-powered-by');
app.use(hostGuard(PORT, HOST));
app.use(express.json());

// Hand out the write token to the dashboard UI. No token is required to read
// this endpoint, but hostGuard (DNS-rebinding defense) runs first and the
// missing CORS headers keep it readable only from a same-origin loopback page.
app.get('/api/session', (_req, res) => {
  res.json({ token: apiToken });
});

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

app.put('/api/settings', originGuard, requireWriteToken(apiToken), (req, res) => {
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

// Text report — the root URL serves the dashboard UI, so the plain-text view
// lives here (and on /api/quota-state?format=text, or any GET with an
// Accept: text/plain header).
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
app.put('/api/cards/:id', originGuard, requireWriteToken(apiToken), (req, res) => {
  const result = saveCard(req.params.id, req.body);
  if (!result.ok) {
    return res.status(result.status).json({ ok: false, errors: result.errors });
  }
  res.status(result.status).json({ ok: true, card: result.card, errors: [] });
});

app.delete('/api/cards/:id', originGuard, requireWriteToken(apiToken), (req, res) => {
  const result = deleteCard(req.params.id);
  if (!result.ok) {
    return res.status(result.status).json({ ok: false, errors: result.errors });
  }
  res.json({ ok: true, file: result.file, errors: [] });
});

// The card's site logo as a small PNG, for the native clients (they have no
// TLS stack and no ICO decoder). Fetched from Google's favicon service for the
// card's website (else its console url) host, cached in memory: a day when
// found, ten minutes when not. Never echoes the upstream body or error.
const LOGO_TTL_MS = 24 * 60 * 60 * 1000;
const LOGO_MISS_TTL_MS = 10 * 60 * 1000;
const LOGO_MAX_BYTES = 256 * 1024;
const logoCache = new Map<string, { at: number; png: Buffer | null }>();

function logoHostOf(card: { website?: string; url?: string }): string | null {
  const target = card.website ?? card.url;
  if (!target) return null;
  try {
    return new URL(target).host || null;
  } catch {
    return null;
  }
}

async function fetchLogo(host: string): Promise<Buffer | null> {
  const hit = logoCache.get(host);
  if (hit && Date.now() - hit.at < (hit.png ? LOGO_TTL_MS : LOGO_MISS_TTL_MS)) return hit.png;
  let png: Buffer | null = null;
  try {
    const res = await fetch(
      `https://www.google.com/s2/favicons?sz=64&domain=${encodeURIComponent(host)}`,
      { signal: AbortSignal.timeout(10_000), redirect: 'follow' },
    );
    const type = res.headers.get('content-type') ?? '';
    if (res.ok && type.startsWith('image/png')) {
      const buf = Buffer.from(await res.arrayBuffer());
      if (buf.length > 0 && buf.length <= LOGO_MAX_BYTES) png = buf;
    }
  } catch {
    png = null;
  }
  logoCache.set(host, { at: Date.now(), png });
  return png;
}

app.get('/api/cards/:id/logo', async (req, res) => {
  const card = findCard(req.params.id);
  const host = card ? logoHostOf(card) : null;
  const png = host ? await fetchLogo(host) : null;
  if (!png) return res.status(404).json({ ok: false, errors: ['no logo for this card'] });
  res.setHeader('Cache-Control', 'max-age=86400');
  res.type('png').send(png);
});

// Scrape one card on demand (force-bypassing per-scraper freshness caches, but
// never provider rate-limit backoffs) and merge its buckets into state.json,
// so the dashboard grid updates immediately instead of waiting for the next
// daemon tick. Only quota buckets are replaced — provider_models (catalogs /
// local log rollups) refresh on the next full tick. `generated_at` stays the
// daemon's tick time: a per-card refresh does not make the rest of the
// snapshot fresher than it is.
app.post(
  '/api/cards/:id/refresh',
  originGuard,
  requireWriteToken(apiToken),
  async (req, res) => {
    // A refresh fires an authenticated provider scrape with the user's stored
    // credentials — throttle it before doing any work (see auth.ts).
    const verdict = refreshLimiter.check(req.params.id);
    if (!verdict.ok) {
      res.setHeader('Retry-After', String(verdict.retryAfterSec));
      return res.status(429).json({ ok: false, errors: [verdict.message] });
    }

    const card = findCard(req.params.id);
    if (!card)
      return res.status(404).json({ ok: false, errors: [`no card "${req.params.id}"`] });

    const state = readState();
    if (!state) {
      return res.status(503).json({ ok: false, errors: ['state.json not found or invalid'] });
    }
    if (state.source !== 'real') {
      return res
        .status(409)
        .json({
          ok: false,
          errors: ['state snapshot is mock — refresh is disabled in mock mode'],
        });
    }

    try {
      const result = await scrapeCardNow(card, { force: true });
      // Read-modify-write against the daemon's file, inside the shared merge
      // lock (see src/atomic-write.ts): the pulse publisher rewrites this
      // file every couple of seconds, and without the lock a publish landing
      // inside this read→write window would silently discard these fresh
      // buckets. A daemon tick landing mid-merge is re-written on its next
      // pass (60s), which is acceptable for a local tool.
      withStateFileLock(STATE_PATH, () => {
        const current = readState() ?? state;
        current.buckets = sortByRoutingPriority([
          ...current.buckets.filter((b) => b.provider !== card.id),
          ...result.buckets,
        ]);
        writeJsonAtomicWithRetry(STATE_PATH, current);
      });
      // A manual card Refresh resets smart-quiet: the card goes back to its
      // configured cadence immediately (and stays there until it is quiet 5m
      // again). The scraper scheduler picks this up on its next 1s pass.
      recordCardRefresh(card.id);
      res.json({
        ok: true,
        buckets: result.buckets.length,
        cached: result.meta.cached,
        ...(result.meta.message !== undefined ? { message: result.meta.message } : {}),
        errors: [],
      });
    } catch (err) {
      console.error(`[api] refresh ${card.id} failed:`, err);
      res.status(500).json({
        ok: false,
        errors: [`scrape failed: ${err instanceof Error ? err.message : String(err)}`],
      });
    }
  },
);

// -----------------------------------------------------------------------------
// Dashboard UI — the built React app, served by this same origin.
// -----------------------------------------------------------------------------
const indexHtml = path.join(DIST_DIR, 'index.html');
if (fs.existsSync(indexHtml)) {
  // Hashed assets under /assets are immutable; index.html must stay fresh.
  app.use(
    express.static(DIST_DIR, {
      index: false,
      setHeaders: (res, filePath) => {
        if (filePath.includes(`${path.sep}assets${path.sep}`)) {
          res.setHeader('Cache-Control', 'public, max-age=31536000, immutable');
        } else {
          res.setHeader('Cache-Control', 'no-cache');
        }
      },
    }),
  );
} else {
  console.warn(`[api] dist-ui not built — run "npm run ui:build"; dashboard UI unavailable at /`);
}

// SPA fallback: any non-API GET serves the app shell. Without a built dist-ui
// this falls through to Express's default 404.
app.get(/^(?!\/api(?:\/|$)).*/, (_req, res, next) => {
  if (fs.existsSync(indexHtml)) res.sendFile(indexHtml);
  else next();
});

app.listen(PORT, HOST, () => {
  console.log(`[api] listening on http://${HOST}:${PORT}`);
  console.log(`[api]   GET /                             (dashboard UI from dist-ui/)`);
  console.log(`[api]   GET /api/session                ({ token } — UI bootstrap)`);
  console.log(`[api]   GET /api/quota-state            (JSON)`);
  console.log(`[api]   GET /api/quota-state?provider=<id> (one card slice, full summary)`);
  console.log(`[api]   GET /api/quota-state?format=text (text table)`);
  console.log(`[api]   GET /api/settings               (refresh-rate settings + schedule)`);
  console.log(`[api]   PUT /api/settings               (token + loopback Origin required)`);
  console.log(`[api]   GET /api/summary                (text table)`);
  console.log(`[api]   GET /api/health`);
  console.log(`[api]   GET /api/cards`);
  console.log(`[api]   PUT /api/cards/:id    (create/update one card JSON, token required)`);
  console.log(`[api]   DELETE /api/cards/:id (remove one card JSON, token required)`);
  console.log(`[api]   POST /api/cards/:id/refresh (re-scrape one card, token + rate limit)`);
  console.log(`[api]   write token → ${API_TOKEN_PATH}`);
  console.log(`[api]   cards → ${loadRegistry().dirs.join(', ')}`);
  console.log(`[api]   state.json → ${STATE_PATH}`);
});
