// =============================================================================
// Ollama Cloud — monthly USD credit allowance, legacy pools, purchased credits
// =============================================================================
// Reads documented `GET https://ollama.com/api/balance` with `OLLAMA_API_KEY`
// (Bearer sent ONLY to `ollama.com`). When the key is unset/blank, falls back to
// the local signed-in daemon proxy `<OLLAMA_HOST>/api/balance` WITHOUT any
// Authorization header (the daemon signs upstream with its ed25519 machine key).
// `/api/balance` is limited to 10 req/min per user shared across keys/devices, so
// non-empty successful results are cached >=60s and HTTP 429 Retry-After sets a
// cached backoff window. Pure parser never calls Date.now()/resetSecondsFrom —
// callers pass `nowMs`. Secrets and upstream error bodies are never placed in
// `unavailable_reason`/`notes` and never logged.
// =============================================================================

import { createHash } from 'node:crypto';
import {
  HTTP_TIMEOUT_MS,
  HttpError,
  httpJsonMeta,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export const OLLAMA_BALANCE_CACHE_TTL_MS = 60_000;
export const OLLAMA_CLOUD_BALANCE_URL = 'https://ollama.com/api/balance';
export const DEFAULT_OLLAMA_HOST = 'http://127.0.0.1:11434';

const DEFAULT_429_BACKOFF_MS = 60_000;
const ALLOWANCE_TOLERANCE_USD = 1e-6;

export interface OllamaCacheEntry {
  fetchedAtMs: number;
  buckets: RawBucket[];
  backoffUntilMs?: number;
}

export interface OllamaCaches {
  balances: Map<string, OllamaCacheEntry>;
}

export function createOllamaCaches(): OllamaCaches {
  return { balances: new Map() };
}

// Module-level singleton for zero-arg daemon calls (`scrapeOllamaCloud()`).
// Tests inject `deps.caches` (fresh `createOllamaCaches()`) unless deliberately
// exercising the shared default bag.
const defaultCaches = createOllamaCaches();

export interface OllamaScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  caches?: OllamaCaches;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

/** Validate `http:`/`https:` base URL, strip trailing slashes; blank -> default. */
export function normalizeOllamaHost(host?: string): string | undefined {
  const trimmed = (host ?? '').trim();
  if (!trimmed) return DEFAULT_OLLAMA_HOST;
  try {
    const u = new URL(trimmed);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return undefined;
    if (u.username || u.password) return undefined;
    return trimmed.replace(/\/+$/, '');
  } catch {
    return undefined;
  }
}

function ollamaPlaceholder(reason: string): RawBucket {
  return unavailableBucket({
    model_id: 'ollama-balance',
    provider: 'ollama-cloud',
    display_name: 'Ollama Cloud',
    window_label: 'Balance',
    tier_type: 'periodic_fixed',
    reason,
  });
}

/**
 * Pure mapper for `/api/balance` modern credit, legacy session/weekly and
 * purchased wallet shapes. Returns only parsed rows (never the provider-level
 * `ollama-balance` placeholder); returns `[]` when no valid included pool or
 * positive purchased wallet exists so the wrapper emits the placeholder.
 */
export function parseOllamaBalance(payload: unknown, nowMs: number): RawBucket[] {
  const root = asRecord(payload);
  if (!root) return [];
  const inc = asRecord(root.included);
  const rows: RawBucket[] = [];
  const lastUpdated = new Date(nowMs).toISOString();

  if (inc) {
    const allowance = strictNumber(inc.allowance_usd);
    // allowance_usd === 0 is an explicit pay-as-you-go capability signal: omit.
    if (allowance !== undefined && allowance > 0) {
      const bal = strictNumber(inc.balance_usd);
      const endMs = timestampMsFrom(asRecord(inc.period)?.until);
      if (
        bal !== undefined &&
        bal >= 0 &&
        bal <= allowance + ALLOWANCE_TOLERANCE_USD &&
        endMs !== undefined
      ) {
        rows.push(
          planWindowBucket({
            provider: 'ollama-cloud',
            model_id: 'ollama-monthly',
            display_name: 'Ollama Cloud',
            window_label: 'Monthly credits',
            tier_type: 'periodic_fixed',
            used_pct: roundPct((100 * (allowance - bal)) / allowance),
            reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
            resets_at: new Date(endMs).toISOString(),
            limit_label: `$${bal.toFixed(2)} of $${allowance.toFixed(2)} left`,
            last_updated: lastUpdated,
          }),
        );
      }
    }

    const legacyPools = [
      { key: 'session', model_id: 'ollama-session', window_label: 'Session', hours: 5 },
      { key: 'weekly', model_id: 'ollama-weekly', window_label: 'Weekly', hours: 168 },
    ] as const;
    for (const lp of legacyPools) {
      const poolRaw = inc[lp.key];
      if (poolRaw === undefined || poolRaw === null) continue;
      const pool = asRecord(poolRaw);
      const remaining = pool ? strictNumber(pool.remaining_percent) : undefined;
      const resetMs = pool ? timestampMsFrom(pool.resets_at) : undefined;
      // Global Constraint 6: an expected-but-malformed legacy pool is never
      // silently omitted as optional — emit its declared window unavailable row.
      if (remaining === undefined || remaining < 0 || remaining > 100 || resetMs === undefined) {
        rows.push(
          unavailableBucket({
            model_id: lp.model_id,
            provider: 'ollama-cloud',
            display_name: 'Ollama Cloud',
            window_label: lp.window_label,
            tier_type: 'periodic_fixed',
            reason: `Ollama ${lp.window_label.toLowerCase()} pool missing valid remaining_percent or resets_at`,
          }),
        );
        continue;
      }
      rows.push(
        planWindowBucket({
          provider: 'ollama-cloud',
          model_id: lp.model_id,
          display_name: 'Ollama Cloud',
          window_label: lp.window_label,
          tier_type: 'periodic_fixed',
          used_pct: roundPct(100 - remaining),
          reset_in_seconds: Math.max(0, Math.round((resetMs - nowMs) / 1000)),
          resets_at: new Date(resetMs).toISOString(),
          limit_window_hours: lp.hours,
          last_updated: lastUpdated,
        }),
      );
    }
  }

  const purchasedBal = strictNumber(asRecord(root.purchased)?.balance_usd);
  if (purchasedBal !== undefined && purchasedBal > 0) {
    rows.push(
      meteredBucket({
        provider: 'ollama-cloud',
        model_id: 'ollama-purchased',
        display_name: 'Ollama Cloud · Purchased',
        window_label: 'Purchased credits',
        balance_usd: roundMoney(purchasedBal),
        backup_enabled: true,
        last_updated: lastUpdated,
        notes: 'Drawn after included credits; unexpired credits only',
      }),
    );
  }

  return rows;
}

function failureReason(err: unknown, mode: 'direct' | 'local'): string {
  if (err instanceof HttpError) {
    if (err.status === 401) {
      return mode === 'direct'
        ? 'Ollama Cloud key rejected (HTTP 401)'
        : 'Local Ollama proxy authentication failed (HTTP 401) — set OLLAMA_API_KEY';
    }
    if (err.status === 403) {
      return mode === 'direct'
        ? 'Ollama Cloud account forbidden or suspended (HTTP 403)'
        : 'Local Ollama proxy access forbidden (HTTP 403) — set OLLAMA_API_KEY';
    }
    if (err.status === 404) {
      return mode === 'local'
        ? 'Local Ollama proxy has no /api/balance route — set OLLAMA_API_KEY or upgrade/sign in to local Ollama'
        : 'Ollama Cloud balance endpoint not found (HTTP 404)';
    }
    if (err.status === 429) {
      const r = err.retryAfterSeconds;
      return typeof r === 'number' && Number.isFinite(r) && r > 0
        ? `Ollama Cloud rate limit (HTTP 429) — retry in ${r}s`
        : 'Ollama Cloud rate limit (HTTP 429)';
    }
    return mode === 'direct'
      ? `Ollama Cloud balance request failed (HTTP ${err.status})`
      : `Local Ollama proxy balance request failed (HTTP ${err.status})`;
  }
  return mode === 'direct'
    ? 'Ollama Cloud balance request failed or timed out'
    : 'Local Ollama proxy balance request failed or timed out — check OLLAMA_HOST or set OLLAMA_API_KEY';
}

function copyBuckets(rows: RawBucket[]): RawBucket[] {
  return rows.map((b) => ({ ...b, capacity: { ...b.capacity } }));
}

export async function scrapeOllamaCloud(deps?: OllamaScraperDeps): Promise<RawBucket[]> {
  try {
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const env = deps?.env ?? process.env;
    const nowMs = deps?.nowMs ?? (() => Date.now());
    const caches = deps?.caches ?? defaultCaches;
    const apiKey = (env.OLLAMA_API_KEY ?? '').trim();
    const mode: 'direct' | 'local' = apiKey ? 'direct' : 'local';

    let url: string;
    let init: RequestInit;
    let cacheKey: string;
    if (mode === 'direct') {
      url = OLLAMA_CLOUD_BALANCE_URL;
      init = {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${apiKey}`, Accept: 'application/json' },
      };
      cacheKey = `key:${createHash('sha256').update(apiKey).digest('hex')}`;
    } else {
      const base = normalizeOllamaHost(env.OLLAMA_HOST);
      if (!base) {
        return [ollamaPlaceholder('OLLAMA_HOST must be a valid http(s) URL without embedded credentials')];
      }
      url = `${base}/api/balance`;
      init = {
        method: 'GET',
        redirect: 'manual',
        headers: { Accept: 'application/json' },
      };
      cacheKey = `local:${base}`;
    }

    const atMs = nowMs();
    const cached = caches.balances.get(cacheKey);
    if (cached) {
      if (cached.backoffUntilMs !== undefined && atMs < cached.backoffUntilMs) {
        return copyBuckets(cached.buckets);
      }
      if (
        cached.backoffUntilMs === undefined &&
        atMs - cached.fetchedAtMs < OLLAMA_BALANCE_CACHE_TTL_MS
      ) {
        return copyBuckets(cached.buckets);
      }
    }

    try {
      const res = await fetchJson(url, init, HTTP_TIMEOUT_MS);
      const parsed = parseOllamaBalance(res.data, atMs);
      if (parsed.length === 0) {
        const root = asRecord(res.data);
        const inc = root ? asRecord(root.included) : undefined;
        const allowance = inc ? strictNumber(inc.allowance_usd) : undefined;
        if (allowance !== undefined && allowance > 0) {
          return [ollamaPlaceholder('Ollama balance reported an invalid included balance or reset period')];
        }
        return [ollamaPlaceholder('Ollama balance reported no included allowance or funded credits')];
      }
      if (parsed.some((b) => !b.unavailable)) {
        caches.balances.set(cacheKey, { fetchedAtMs: atMs, buckets: copyBuckets(parsed) });
      }
      return parsed;
    } catch (err) {
      const row = ollamaPlaceholder(failureReason(err, mode));
      if (err instanceof HttpError && err.status === 429) {
        const r = err.retryAfterSeconds;
        const backoffMs =
          typeof r === 'number' && Number.isFinite(r) && r > 0
            ? r * 1000
            : DEFAULT_429_BACKOFF_MS;
        caches.balances.set(cacheKey, {
          fetchedAtMs: atMs,
          buckets: [row],
          backoffUntilMs: atMs + backoffMs,
        });
      }
      return [row];
    }
  } catch {
    return [ollamaPlaceholder('Ollama Cloud balance scrape failed unexpectedly')];
  }
}
