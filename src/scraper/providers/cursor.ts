// =============================================================================
// Cursor — quota scraper (phase 1: User API key exchange + cookie fallback)
// =============================================================================
// User API key (`crsr_…` from cursor.com/dashboard/api, NOT a Team Admin key) is
// exchanged in memory for a ~1h JWT on api2.cursor.sh. Pure parsers map legacy
// two-pool monthly usage and unified weekly usage; `usage-summary` covers
// Enterprise/pooled cents allowances when period percent fields are absent.
// `resetSecondsFrom` is never used in pure parsers — callers pass `nowMs`.
// Secrets (API key, cookie, JWT, derived cookie header) are never logged or
// placed into `unavailable_reason`/`notes`.
// =============================================================================

import { createHash } from 'node:crypto';
import type { QuotaRenewal } from '../../types/quota.js';
import {
  HTTP_TIMEOUT_MS,
  HttpError,
  decodeJwt,
  httpJsonMeta,
  jwtExpSeconds,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export const CURSOR_QUOTA_CACHE_TTL_MS = 120_000;
const CURSOR_JWT_MIN_REMAINING_MS = 300_000;

const CURSOR_EXCHANGE_URL = 'https://api2.cursor.sh/auth/exchange_user_api_key';
const CURSOR_RPC_BASE = 'https://api2.cursor.sh/aiserver.v1.DashboardService';
const CURSOR_USAGE_SUMMARY_URL = 'https://cursor.com/api/usage-summary';
const UNIFIED_MEMBERSHIP_TYPES = new Set(['plus', 'premium', 'super', 'unified_ultra']);

export interface CursorTokenCacheEntry {
  accessToken: string;
  expMs: number;
}

export interface CursorQuotaCacheEntry {
  atMs: number;
  buckets: RawBucket[];
}

export interface CursorCaches {
  tokens: Map<string, CursorTokenCacheEntry>;
  quota: Map<string, CursorQuotaCacheEntry>;
}

export function createCursorCaches(): CursorCaches {
  return { tokens: new Map(), quota: new Map() };
}

// Module-level singleton for zero-arg daemon calls. Tests inject `deps.caches`.
const defaultCaches = createCursorCaches();

export interface CursorScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  caches?: CursorCaches;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function sha256Hex(value: string): string {
  return createHash('sha256').update(value).digest('hex');
}

function cursorPlanRow(args: {
  model_id: string;
  window_label: string;
  used_pct: number;
  reset_end_ms?: number;
  limit_window_hours?: number;
  limit_label?: string;
  notes?: string;
  nowMs: number;
}): RawBucket {
  return planWindowBucket({
    provider: 'cursor',
    model_id: args.model_id,
    display_name: `Cursor · ${args.window_label}`,
    window_label: args.window_label,
    tier_type: 'periodic_fixed',
    used_pct: roundPct(args.used_pct),
    reset_in_seconds:
      args.reset_end_ms !== undefined
        ? Math.max(0, Math.round((args.reset_end_ms - args.nowMs) / 1000))
        : 0,
    resets_at: args.reset_end_ms !== undefined ? new Date(args.reset_end_ms).toISOString() : undefined,
    reset_unknown: args.reset_end_ms === undefined ? true : undefined,
    limit_window_hours: args.limit_window_hours,
    limit_label: args.limit_label,
    last_updated: new Date(args.nowMs).toISOString(),
    notes: args.notes,
  });
}

export function parseCursorPeriodUsage(
  payload: unknown,
  nowMs: number,
  opts?: {
    unified: boolean;
    weeklyResetMs?: number;
    planName?: string;
    renewal?: QuotaRenewal;
  },
): RawBucket[] {
  const root = asRecord(payload);
  if (!root) return [];
  const planUsage = asRecord(root.planUsage);
  const startMs = timestampMsFrom(root.billingCycleStart);
  const endMs = timestampMsFrom(root.billingCycleEnd);
  const limitWindowHours =
    startMs !== undefined && endMs !== undefined && endMs > startMs
      ? (endMs - startMs) / 3_600_000
      : undefined;
  const notes = opts?.planName !== undefined ? `Plan: ${opts.planName}` : undefined;
  const rows: RawBucket[] = [];

  if (opts?.unified === true) {
    const total = planUsage ? strictNumber(planUsage.totalPercentUsed) : undefined;
    const auto = planUsage ? strictNumber(planUsage.autoPercentUsed) : undefined;
    const pct = total ?? auto;
    if (pct !== undefined) {
      const weeklyEndMs =
        opts.weeklyResetMs !== undefined &&
        Number.isFinite(opts.weeklyResetMs) &&
        opts.weeklyResetMs > 0
          ? opts.weeklyResetMs
          : undefined;
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-unified-weekly',
          window_label: 'Weekly',
          used_pct: pct,
          reset_end_ms: weeklyEndMs,
          limit_window_hours: 168,
          notes,
          nowMs,
        }),
      );
    }
  } else if (planUsage) {
    const auto = strictNumber(planUsage.autoPercentUsed);
    const api = strictNumber(planUsage.apiPercentUsed);
    if (auto !== undefined) {
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-models-monthly',
          window_label: 'Cursor Models',
          used_pct: auto,
          reset_end_ms: endMs,
          limit_window_hours: limitWindowHours,
          notes,
          nowMs,
        }),
      );
    }
    if (api !== undefined) {
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-api-monthly',
          window_label: 'Other Models',
          used_pct: api,
          reset_end_ms: endMs,
          limit_window_hours: limitWindowHours,
          notes,
          nowMs,
        }),
      );
    }
  }

  if (rows.length > 0 && opts?.renewal) {
    rows[0] = { ...rows[0], renewal: opts.renewal };
  }
  return rows;
}

export function parseCursorUsageSummary(summary: unknown, nowMs: number): RawBucket[] {
  const root = asRecord(summary);
  if (!root) return [];
  const individual = asRecord(root.individualUsage);
  const team = asRecord(root.teamUsage);
  const candidates: Array<{ raw?: Record<string, unknown>; label: string }> = [
    { raw: individual ? asRecord(individual.overall) : undefined, label: 'overall' },
    { raw: team ? asRecord(team.pooled) : undefined, label: 'pooled' },
  ];
  for (const candidate of candidates) {
    const pool = candidate.raw;
    if (!pool || pool.enabled === false) continue;
    const usedCents = strictNumber(pool.used);
    const limitCents = strictNumber(pool.limit);
    if (usedCents === undefined || limitCents === undefined || limitCents <= 0) continue;

    const startMs = timestampMsFrom(root.billingCycleStart);
    const endMs = timestampMsFrom(root.billingCycleEnd);
    const limitWindowHours =
      startMs !== undefined && endMs !== undefined && endMs > startMs
        ? (endMs - startMs) / 3_600_000
        : undefined;
    const row = cursorPlanRow({
      model_id: 'cursor-models-monthly',
      window_label: 'Cursor Models',
      used_pct: (usedCents / limitCents) * 100,
      reset_end_ms: endMs,
      limit_window_hours: limitWindowHours,
      limit_label: `$${(usedCents / 100).toFixed(2)} of $${(limitCents / 100).toFixed(2)}`,
      notes: `Enterprise ${candidate.label} allowance`,
      nowMs,
    });
    if (endMs !== undefined) {
      row.renewal = { at: new Date(endMs).toISOString(), cycle: 'monthly', source: 'provider_api' };
    }
    return [row];
  }
  return [];
}

function cursorCreditBalanceUsd(complat: unknown): number | undefined {
  const root = asRecord(complat);
  const cents = root ? strictNumber(root.usdRemainingCents) : undefined;
  if (cents === undefined || cents <= 0) return undefined;
  return roundMoney(cents / 100);
}

/** Normalize a pasted WorkosCursorSessionToken cookie (bare, named, or full header). */
function cursorSessionCookieHeader(raw: string): string | undefined {
  let value = raw.trim();
  if (!value) return undefined;
  if (value.includes('=')) {
    const pair = value
      .split(';')
      .map((s) => s.trim())
      .find((s) => s.startsWith('WorkosCursorSessionToken='));
    if (!pair) return undefined;
    value = pair.slice('WorkosCursorSessionToken='.length).trim();
  } else if (value.includes(';')) {
    return undefined;
  }
  if (!value) return undefined;
  let decoded = value;
  try {
    decoded = decodeURIComponent(value);
  } catch {
    decoded = value;
  }
  return `WorkosCursorSessionToken=${encodeURIComponent(decoded)}`;
}

/** Same-account cookie derived from the exchanged JWT's sub `<team|user>` segment. */
function cursorDerivedCookieHeader(accessToken: string): string | undefined {
  const claims = decodeJwt(accessToken);
  const sub = claims && typeof claims.sub === 'string' ? claims.sub : '';
  const parts = sub
    .split('|')
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
  const userId = parts.length > 0 ? parts[parts.length - 1] : undefined;
  if (!userId) return undefined;
  return `WorkosCursorSessionToken=${encodeURIComponent(`${userId}::${accessToken}`)}`;
}

function cursorErrorReason(err: unknown, secrets: string[]): string {
  if (err instanceof HttpError) {
    if (err.status === 429) {
      return err.retryAfterSeconds !== undefined
        ? `Cursor rate limited the request (HTTP 429) — retry after ${err.retryAfterSeconds}s`
        : 'Cursor rate limited the request (HTTP 429)';
    }
    if (err.status === 401 || err.status === 403) {
      return (
        `Cursor authentication failed (HTTP ${err.status}) — ` +
        'use a User API key (crsr_…, not an Admin key) in CURSOR_API_KEY or refresh CURSOR_COOKIE'
      );
    }
    if (err.status >= 300 && err.status < 400) {
      return `Cursor returned an unexpected redirect (HTTP ${err.status}) — refused to follow`;
    }
    return `Cursor request failed (HTTP ${err.status})`;
  }
  const raw = err instanceof Error ? err.message : String(err);
  let safe = raw;
  for (const secret of [...secrets].sort((a, b) => b.length - a.length)) {
    if (secret) safe = safe.split(secret).join('<redacted>');
  }
  safe = safe
    .replace(/Bearer\s+[A-Za-z0-9._~+/=-]+/gi, 'Bearer <redacted>')
    .replace(/sessionKey=[^\s;&]+/gi, 'sessionKey=<redacted>')
    .replace(/Cookie:[^\r\n]*/gi, 'Cookie: <redacted>');
  return `Cursor scrape failed: ${safe.slice(0, 180)}`;
}

export async function scrapeCursor(deps?: CursorScraperDeps): Promise<RawBucket[]> {
  const placeholder = (reason: string): RawBucket[] => [
    unavailableBucket({
      model_id: 'cursor-usage',
      provider: 'cursor',
      display_name: 'Cursor',
      window_label: 'Usage',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
  const secretValues: string[] = [];

  try {
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const env = deps?.env ?? process.env;
    const nowMsFn = deps?.nowMs ?? (() => Date.now());
    const caches = deps?.caches ?? defaultCaches;

    const apiKey = env.CURSOR_API_KEY?.trim() || undefined;
    const cookieRaw = env.CURSOR_COOKIE?.trim() || undefined;
    const teamId = env.CURSOR_TEAM_ID?.trim() || undefined;

    if (!apiKey && !cookieRaw) {
      return placeholder(
        'Set CURSOR_API_KEY (User API key crsr_… from https://cursor.com/dashboard/api) or CURSOR_COOKIE in .env',
      );
    }

    const identityHash = apiKey ? sha256Hex(apiKey) : sha256Hex(cookieRaw ?? '');
    const cacheKey = `${apiKey ? 'key' : 'cookie'}:${identityHash}:${teamId ?? ''}`;
    const cached = caches.quota.get(cacheKey);
    const cacheNow = nowMsFn();
    if (cached && cacheNow - cached.atMs >= 0 && cacheNow - cached.atMs < CURSOR_QUOTA_CACHE_TTL_MS) {
      return cached.buckets.map((b) => ({ ...b }));
    }

    if (apiKey) secretValues.push(apiKey);
    if (cookieRaw) {
      secretValues.push(cookieRaw);
      const normalized = cursorSessionCookieHeader(cookieRaw);
      if (normalized) secretValues.push(normalized);
    }

    const fetchSummary = async (cookieHeader: string): Promise<unknown> => {
      const res = await fetchJson(
        CURSOR_USAGE_SUMMARY_URL,
        {
          method: 'GET',
          redirect: 'manual',
          headers: { Cookie: cookieHeader, Accept: 'application/json' },
        },
        HTTP_TIMEOUT_MS,
      );
      return res.data;
    };

    if (apiKey) {
      const keyHash = sha256Hex(apiKey);
      const getAccessToken = async (force: boolean): Promise<string> => {
        const hit = caches.tokens.get(keyHash);
        const now = nowMsFn();
        if (!force && hit && hit.expMs - now >= CURSOR_JWT_MIN_REMAINING_MS) {
          return hit.accessToken;
        }
        const res = await fetchJson(
          CURSOR_EXCHANGE_URL,
          {
            method: 'POST',
            redirect: 'manual',
            headers: {
              Authorization: `Bearer ${apiKey}`,
              'Content-Type': 'application/json',
            },
            body: '{}',
          },
          HTTP_TIMEOUT_MS,
        );
        const body = asRecord(res.data);
        const token = body && typeof body.accessToken === 'string' ? body.accessToken : '';
        if (!token) throw new Error('Cursor token exchange returned no accessToken');
        secretValues.push(token);
        const expSec = jwtExpSeconds(token);
        const expMs = expSec !== undefined ? expSec * 1000 : nowMsFn() + 3_600_000;
        caches.tokens.set(keyHash, { accessToken: token, expMs });
        return token;
      };

      const postRpc = async (path: string, bearer: string): Promise<unknown> => {
        const res = await fetchJson(
          `${CURSOR_RPC_BASE}/${path}`,
          {
            method: 'POST',
            redirect: 'manual',
            headers: {
              Authorization: `Bearer ${bearer}`,
              'Content-Type': 'application/json',
              'Connect-Protocol-Version': '1',
              ...(teamId ? { 'x-cursor-team-id': teamId } : {}),
            },
            body: '{}',
          },
          HTTP_TIMEOUT_MS,
        );
        return res.data;
      };

      const callAuthedRpc = async (
        path: string,
      ): Promise<{ data: unknown; bearer: string }> => {
        const firstBearer = await getAccessToken(false);
        try {
          return { data: await postRpc(path, firstBearer), bearer: firstBearer };
        } catch (err) {
          if (err instanceof HttpError && err.status === 401) {
            const retryBearer = await getAccessToken(true);
            return { data: await postRpc(path, retryBearer), bearer: retryBearer };
          }
          throw err;
        }
      };

      const periodResult = await callAuthedRpc('GetCurrentPeriodUsage');
      const bearer = periodResult.bearer;
      const periodRoot = asRecord(periodResult.data);

      const planData = await postRpc('GetPlanInfo', bearer).catch(() => undefined);
      const complatData = await postRpc('GetComplatCreditBalance', bearer).catch(() => undefined);

      const planRoot = asRecord(planData);
      const planInfo = planRoot ? asRecord(planRoot.planInfo) : undefined;
      const planName =
        planInfo && typeof planInfo.planName === 'string' && planInfo.planName.trim()
          ? planInfo.planName.trim()
          : undefined;
      const membership =
        planInfo && typeof planInfo.membershipType === 'string'
          ? planInfo.membershipType
          : planRoot && typeof planRoot.membershipType === 'string'
            ? planRoot.membershipType
            : undefined;
      const periodField = planInfo?.includedUsagePeriod;
      const unified =
        planInfo?.isMerged === true ||
        periodField === 'INCLUDED_USAGE_PERIOD_WEEKLY' ||
        periodField === 2 ||
        (membership !== undefined &&
          (UNIFIED_MEMBERSHIP_TYPES.has(membership) || membership.startsWith('unified_')));

      const weeklyResetMs = planInfo ? timestampMsFrom(planInfo.includedUsageResetsAt) : undefined;
      const billingEndMs = periodRoot ? timestampMsFrom(periodRoot.billingCycleEnd) : undefined;
      const renewal: QuotaRenewal | undefined =
        billingEndMs !== undefined
          ? {
              at: new Date(billingEndMs).toISOString(),
              cycle: 'monthly',
              ...(planName ? { plan: planName } : {}),
              source: 'provider_api',
            }
          : undefined;

      let rows = parseCursorPeriodUsage(periodResult.data, nowMsFn(), {
        unified,
        ...(weeklyResetMs !== undefined ? { weeklyResetMs } : {}),
        ...(planName !== undefined ? { planName } : {}),
        ...(renewal !== undefined ? { renewal } : {}),
      });

      // Enterprise / TOKEN_BASED_CONTRACT lacks planUsage percent fields: fall back
      // to usage-summary using a cookie derived from THIS account's JWT only.
      if (rows.length === 0) {
        const derivedCookie = cursorDerivedCookieHeader(bearer);
        if (derivedCookie) {
          secretValues.push(derivedCookie);
          try {
            rows = parseCursorUsageSummary(await fetchSummary(derivedCookie), nowMsFn());
          } catch {
            rows = [];
          }
        }
      }

      if (rows.length === 0) {
        return placeholder(
          'Cursor reported no plan usage percent fields and no usage-summary allowance — check plan support or credentials',
        );
      }

      const creditsUsd = cursorCreditBalanceUsd(complatData);
      if (creditsUsd !== undefined) {
        rows.push(
          meteredBucket({
            provider: 'cursor',
            model_id: 'cursor-credits',
            display_name: 'Cursor · Prepaid credits',
            window_label: 'Prepaid credits',
            balance_usd: creditsUsd,
            backup_enabled: true,
            limit_label: `$${creditsUsd.toFixed(2)} remaining`,
            last_updated: new Date(nowMsFn()).toISOString(),
            notes: 'Cursor prepaid credit balance',
          }),
        );
      }

      caches.quota.set(cacheKey, { atMs: nowMsFn(), buckets: rows });
      return rows;
    }

    const cookieHeader = cursorSessionCookieHeader(cookieRaw ?? '');
    if (!cookieHeader) {
      return placeholder(
        'CURSOR_COOKIE is invalid — paste the WorkosCursorSessionToken cookie value or full Cookie header',
      );
    }
    const rows = parseCursorUsageSummary(await fetchSummary(cookieHeader), nowMsFn());
    if (rows.length === 0) {
      return placeholder('Cursor usage-summary returned no overall or pooled allowance for this cookie session');
    }
    caches.quota.set(cacheKey, { atMs: nowMsFn(), buckets: rows });
    return rows;
  } catch (err) {
    return placeholder(cursorErrorReason(err, secretValues));
  }
}
