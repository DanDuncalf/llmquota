// =============================================================================
// Shared provider helpers
// =============================================================================
// Common types and utilities used by every provider scraper. Only imports
// types (plus global fetch/Buffer for the HTTP and JWT helpers) so it can be
// unit-tested in isolation.
// =============================================================================

import type { NormalizedQuotaBucket, Provider, TierType } from '../../types/quota.js';

/** Shape a scraper produces BEFORE enrichment. Calculator fills in risk fields. */
export type RawBucket = Omit<
  NormalizedQuotaBucket,
  'waste_risk' | 'routing_priority' | 'waste_score'
>;

/** A provider scraper returns a list of raw buckets, possibly empty on error. */
export type ProviderScraper = () => Promise<RawBucket[]>;

/** Build a reset timestamp ISO string from now + offset seconds. */
export function futureIso(offsetSeconds: number): string {
  return new Date(Date.now() + offsetSeconds * 1000).toISOString();
}

/** Clamp a value into [min, max]. */
export function clamp(n: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, n));
}

/** Clamp a percentage to [0, 100] and round to one decimal place (0.1%). */
export function roundPct(n: number): number {
  return Math.round(clamp(n, 0, 100) * 10) / 10;
}

/**
 * Compute "seconds until reset" (plus an optional absolute reset timestamp)
 * from any of the timestamp shapes providers return. Exactly one input should
 * be set; `default` is the seconds returned when nothing usable is present.
 * Rounding matches each provider's original helper (epoch-ms/ISO use round,
 * epoch-sec keeps the integer difference, relative seconds pass through).
 */
export function resetSecondsFrom(input: {
  iso?: string;
  epochMs?: number;
  epochSec?: number;
  relativeSec?: number;
  default?: number;
}): { seconds: number; at?: string } {
  const fallback = input.default ?? 0;

  if (typeof input.epochMs === 'number' && input.epochMs > 0) {
    return {
      seconds: Math.max(0, Math.round((input.epochMs - Date.now()) / 1000)),
      at: new Date(input.epochMs).toISOString(),
    };
  }
  if (typeof input.epochSec === 'number') {
    return {
      seconds: Math.max(0, input.epochSec - Math.floor(Date.now() / 1000)),
      at: new Date(input.epochSec * 1000).toISOString(),
    };
  }
  if (typeof input.relativeSec === 'number') {
    return {
      seconds: input.relativeSec,
      at: new Date(Date.now() + input.relativeSec * 1000).toISOString(),
    };
  }
  if (typeof input.iso === 'string') {
    const ts = Date.parse(input.iso);
    if (Number.isNaN(ts)) return { seconds: fallback };
    return {
      seconds: Math.max(0, Math.round((ts - Date.now()) / 1000)),
      at: input.iso,
    };
  }
  return { seconds: fallback };
}

// -----------------------------------------------------------------------------
// HTTP helpers (network-bound — used only by real provider scrapers)
// -----------------------------------------------------------------------------

/** Default per-request timeout. Keeps a hung provider from stalling the tick. */
export const HTTP_TIMEOUT_MS = Number(process.env.SCRAPE_HTTP_TIMEOUT_MS ?? 15_000);

export class HttpError extends Error {
  constructor(
    readonly status: number,
    readonly url: string,
    readonly body: string,
    readonly retryAfterSeconds?: number,
  ) {
    super(`HTTP ${status} from ${url}`);
    this.name = 'HttpError';
  }
}

/** GET/POST a URL and parse JSON, with a hard timeout and retries. Throws HttpError on non-2xx. */
export async function httpJson<T>(
  url: string,
  init: RequestInit = {},
  timeoutMs: number = HTTP_TIMEOUT_MS,
): Promise<T> {
  const attempts = Math.max(1, Number(process.env.SCRAPE_HTTP_RETRIES ?? 3));
  let lastErr: unknown;

  for (let attempt = 1; attempt <= attempts; attempt++) {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), timeoutMs);
    try {
      const res = await fetch(url, { ...init, signal: ctrl.signal });
      const text = await res.text();
      if (!res.ok) throw new HttpError(res.status, url, text.slice(0, 400));
      return (text ? JSON.parse(text) : {}) as T;
    } catch (err) {
      lastErr = err;
      // Auth / not-found errors will never succeed on retry — fail fast.
      if (err instanceof HttpError && err.status < 500) throw err;
      if (attempt < attempts) {
        await new Promise((r) => setTimeout(r, 400 * attempt));
      }
    } finally {
      clearTimeout(timer);
    }
  }
  throw lastErr;
}

export interface HttpJsonResult<T> {
  data: T;
  status: number;
  headers: Headers;
}

/** Parse a Retry-After header value (integer seconds or HTTP date) into seconds from now. */
export function parseRetryAfter(raw: string | null, nowMs: number = Date.now()): number | undefined {
  if (raw === null) return undefined;
  const trimmed = raw.trim();
  if (/^\d+$/.test(trimmed)) return Number.parseInt(trimmed, 10);
  const at = Date.parse(trimmed);
  if (!Number.isFinite(at)) return undefined;
  return Math.max(0, Math.ceil((at - nowMs) / 1000));
}

/**
 * Single-attempt JSON fetch for new scrapers: does not auto-retry 429s, defaults
 * to manual redirects so credentials are never forwarded to another origin,
 * exposes response headers (Retry-After), and never echoes body text in parse
 * errors (upstream bodies can contain reflected tokens).
 */
export async function httpJsonMeta<T>(
  url: string,
  init: RequestInit = {},
  timeoutMs: number = HTTP_TIMEOUT_MS,
): Promise<HttpJsonResult<T>> {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(url, { redirect: 'manual', ...init, signal: ctrl.signal });
    const text = await res.text();
    if (!res.ok) {
      throw new HttpError(
        res.status,
        url,
        text.slice(0, 400),
        parseRetryAfter(res.headers.get('retry-after')),
      );
    }
    let data: T;
    try {
      data = (text ? JSON.parse(text) : {}) as T;
    } catch {
      const u = new URL(url);
      throw new Error(`invalid JSON response from ${u.origin}${u.pathname} (HTTP ${res.status})`);
    }
    return { data, status: res.status, headers: res.headers };
  } finally {
    clearTimeout(timer);
  }
}

/** Strict finite number from number or non-blank string (never "" -> 0). */
export function strictNumber(raw: unknown): number | undefined {
  if (typeof raw === 'number') return Number.isFinite(raw) ? raw : undefined;
  if (typeof raw !== 'string' || raw.trim() === '') return undefined;
  const n = Number(raw.trim());
  return Number.isFinite(n) ? n : undefined;
}

/** Normalize epoch seconds, epoch ms, or ISO string to epoch ms within 2001..2100. */
export function timestampMsFrom(raw: unknown): number | undefined {
  const inRange = (ms: number): boolean => {
    const y = new Date(ms).getUTCFullYear();
    return y >= 2001 && y <= 2100;
  };
  const n = strictNumber(raw);
  if (n !== undefined) {
    const ms = n >= 1e9 && n < 1e11 ? n * 1000 : n >= 1e12 && n < 1e13 ? n : undefined;
    return ms !== undefined && inRange(ms) ? ms : undefined;
  }
  if (typeof raw !== 'string') return undefined;
  const ms = Date.parse(raw);
  return Number.isFinite(ms) && inRange(ms) ? ms : undefined;
}

export interface MinorMoney {
  amount_minor?: number | null;
  currency?: string | null;
  exponent?: number | null;
}

/** Round to `digits` decimal places without floating-point dust. */
export function roundMoney(n: number, digits = 4): number {
  const f = 10 ** digits;
  return Math.round(n * f) / f;
}

/** Parse `{ amount_minor, exponent }` (or a plain number) into a major unit. */
export function parseMinorMoney(
  v: MinorMoney | number | null | undefined,
): number | undefined {
  if (v === null || v === undefined) return undefined;
  if (typeof v === 'number') return Number.isFinite(v) ? roundMoney(v) : undefined;
  if (typeof v.amount_minor === 'number' && Number.isFinite(v.amount_minor)) {
    const exp =
      typeof v.exponent === 'number' && Number.isFinite(v.exponent) ? v.exponent : 2;
    return roundMoney(v.amount_minor / 10 ** exp);
  }
  return undefined;
}

/** Parse a numeric string/number, returning undefined for null/garbage. */
export function parseNumeric(
  raw: string | number | null | undefined,
): number | undefined {
  if (raw === null || raw === undefined) return undefined;
  const n = typeof raw === 'number' ? raw : Number.parseFloat(String(raw).trim());
  return Number.isFinite(n) ? n : undefined;
}

/** Decode a JWT payload without verifying (we only need claims like `exp`). */
export function decodeJwt(token: string): Record<string, unknown> | null {
  const part = token.split('.')[1];
  if (!part) return null;
  try {
    return JSON.parse(
      Buffer.from(part, 'base64url').toString('utf8'),
    ) as Record<string, unknown>;
  } catch {
    return null;
  }
}

/** JWT `exp` claim in epoch seconds, or undefined when absent/unparseable. */
export function jwtExpSeconds(token: string): number | undefined {
  const exp = decodeJwt(token)?.exp;
  return typeof exp === 'number' ? exp : undefined;
}

// -----------------------------------------------------------------------------
// Multi-account API keys — the numbered-env-var convention
// -----------------------------------------------------------------------------
// Every KEY-based provider supports multiple accounts the same way: the base
// variable plus numbered siblings, with optional display labels:
//
//   OPENROUTER_API_KEY=sk-or-v1-aaa      OPENROUTER_API_LABEL=work
//   OPENROUTER_API_KEY_2=sk-or-v1-bbb    OPENROUTER_API_LABEL_2=personal
//
// A scraper loops the accounts and stamps `account` on every bucket, exactly
// like the Gemini scraper emits one bucket set per linked Google account:
// one card per PROVIDER, one row group per account. Reads stop at the first
// missing number (a gap ends the sequence). OAuth/session providers
// (Claude, ChatGPT, Kimi-login) are NOT covered — they need per-profile
// credential stores like ~/.gemini-profiles, not extra env vars.
// -----------------------------------------------------------------------------

export interface KeyAccount {
  key: string;
  /** 1-based position across <BASE>[_n]. */
  index: number;
  label?: string;
}

export function keyedAccounts(baseVar: string, env: NodeJS.ProcessEnv = process.env): KeyAccount[] {
  const out: KeyAccount[] = [];
  for (let i = 1; ; i++) {
    const varName = i === 1 ? baseVar : `${baseVar}_${i}`;
    const raw = env[varName];
    if (raw === undefined) break; // gap ends the sequence
    const key = raw.trim();
    if (!key) continue;
    const labelRaw = env[i === 1 ? `${baseVar}_LABEL` : `${baseVar}_LABEL_${i}`];
    const label = labelRaw?.trim() || undefined;
    out.push({ key, index: i, label });
  }
  return out;
}

/**
 * Display name for an account row. An explicit label always wins. A lone
 * unlabeled account stays unnamed so single-account cards render exactly as
 * before; with several accounts, unnamed ones fall back to a non-secret key
 * fingerprint (last 4 chars).
 */
export function keyAccountName(acct: KeyAccount, total: number): string | undefined {
  if (acct.label) return acct.label;
  if (total <= 1) return undefined;
  return `key ····${acct.key.slice(-4)}`;
}

/** Suffix that keeps model_ids unique across accounts (`-2`, `-3`, …). */
export function accountModelSuffix(acct: KeyAccount, total: number): string {
  return total > 1 && acct.index > 1 ? `-${acct.index}` : '';
}

/** Build an `unavailable` bucket so the UI can show *why* a window is missing. */
export function unavailableBucket(args: {
  model_id: string;
  provider: Provider;
  display_name: string;
  window_label?: string;
  tier_type: TierType;
  reason: string;
  limit_label?: string;
  account?: string;
}): RawBucket {
  return {
    model_id: args.model_id,
    provider: args.provider,
    ...(args.account !== undefined ? { account: args.account } : {}),
    display_name: args.display_name,
    window_label: args.window_label,
    tier_type: args.tier_type,
    capacity: {
      used_pct: 0,
      reset_in_seconds: 0,
      limit_label: args.limit_label,
    },
    last_updated: new Date().toISOString(),
    notes: args.reason,
    unavailable: true,
    unavailable_reason: args.reason,
  };
}

/** Identity fields of a provider's provider-level unavailable placeholder. */
export interface UnavailableSpec {
  model_id: string;
  provider: Provider;
  display_name: string;
  window_label?: string;
  tier_type: TierType;
  limit_label?: string;
}

/** Build a one-arg factory for a provider's unavailable placeholder bucket. */
export function unavailableFactory(
  spec: UnavailableSpec,
): (reason: string, overrides?: { window_label?: string; account?: string }) => RawBucket {
  return (reason, overrides) => unavailableBucket({ ...spec, ...overrides, reason });
}

/** Array-returning `unavailableFactory` for entrypoints that fail as a whole. */
export function failBuckets(spec: UnavailableSpec): (reason: string) => RawBucket[] {
  const one = unavailableFactory(spec);
  return (reason) => [one(reason)];
}

/**
 * Build a metered / backup-balance bucket in the single shape every provider
 * scraper returns. used_pct and reset_in_seconds are fixed at 0: metered rows
 * show money, not a percentage.
 */
export function meteredBucket(args: {
  provider: Provider;
  model_id: string;
  display_name: string;
  window_label: string;
  account?: string;
  balance_usd?: number;
  balance_credits?: number;
  spend_usd?: number;
  spend_period_label?: string;
  backup_enabled?: boolean;
  limit_label?: string;
  last_updated?: string;
  notes?: string;
}): RawBucket {
  return {
    model_id: args.model_id,
    provider: args.provider,
    ...(args.account !== undefined ? { account: args.account } : {}),
    display_name: args.display_name,
    window_label: args.window_label,
    tier_type: 'metered',
    capacity: {
      used_pct: 0,
      reset_in_seconds: 0,
      ...(args.balance_usd !== undefined ? { balance_usd: args.balance_usd } : {}),
      ...(args.balance_credits !== undefined ? { balance_credits: args.balance_credits } : {}),
      ...(args.spend_usd !== undefined ? { spend_usd: args.spend_usd } : {}),
      ...(args.spend_period_label !== undefined
        ? { spend_period_label: args.spend_period_label }
        : {}),
      ...(args.backup_enabled !== undefined ? { backup_enabled: args.backup_enabled } : {}),
      ...(args.limit_label !== undefined ? { limit_label: args.limit_label } : {}),
    },
    last_updated: args.last_updated ?? new Date().toISOString(),
    ...(args.notes !== undefined ? { notes: args.notes } : {}),
  };
}

/**
 * Build a plan-window bucket (rolling_window / periodic_fixed) in the single
 * shape every provider scraper returns, so providers don't hand-roll the same
 * object. `used_pct` arrives pre-rounded; the calculator fills the risk fields.
 */
export function planWindowBucket(args: {
  provider: Provider;
  model_id: string;
  display_name: string;
  window_label: string;
  tier_type: TierType;
  used_pct: number;
  reset_in_seconds: number;
  account?: string;
  resets_at?: string;
  reset_unknown?: boolean;
  limit_window_hours?: number;
  limit_label?: string;
  last_updated?: string;
  notes?: string;
}): RawBucket {
  return {
    model_id: args.model_id,
    provider: args.provider,
    ...(args.account !== undefined ? { account: args.account } : {}),
    display_name: args.display_name,
    window_label: args.window_label,
    tier_type: args.tier_type,
    capacity: {
      used_pct: args.used_pct,
      reset_in_seconds: args.reset_in_seconds,
      ...(args.limit_window_hours !== undefined
        ? { limit_window_hours: args.limit_window_hours }
        : {}),
      resets_at: args.resets_at,
      ...(args.reset_unknown ? { reset_unknown: true } : {}),
      ...(args.limit_label !== undefined ? { limit_label: args.limit_label } : {}),
    },
    last_updated: args.last_updated ?? new Date().toISOString(),
    ...(args.notes !== undefined ? { notes: args.notes } : {}),
  };
}

/**
 * Informational bucket (runtime status or remaining-only count). Stored with
 * metered tier so capacity shapes pass state Zod, but `info_only` overrides
 * status, routing, summary and alert rules everywhere via shared predicates.
 */
export function infoBucket(args: {
  provider: Provider;
  model_id: string;
  display_name: string;
  window_label: string;
  account?: string;
  balance_count?: number;
  balance_unit_label?: string;
  limit_label?: string;
  notes?: string;
  last_updated?: string;
}): RawBucket {
  return {
    model_id: args.model_id,
    provider: args.provider,
    ...(args.account !== undefined ? { account: args.account } : {}),
    display_name: args.display_name,
    window_label: args.window_label,
    tier_type: 'metered',
    info_only: true,
    capacity: {
      used_pct: 0,
      reset_in_seconds: 0,
      ...(args.balance_count !== undefined ? { balance_count: args.balance_count } : {}),
      ...(args.balance_unit_label !== undefined
        ? { balance_unit_label: args.balance_unit_label }
        : {}),
      ...(args.limit_label !== undefined ? { limit_label: args.limit_label } : {}),
    },
    last_updated: args.last_updated ?? new Date().toISOString(),
    ...(args.notes !== undefined ? { notes: args.notes } : {}),
  };
}