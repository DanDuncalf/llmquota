// =============================================================================
// Gemini App — consumer gemini.google.com usage pools via GraphQL GET
// =============================================================================
// Response carries an XSSI `)]}'` prefix and possibly `@defer` multi-chunk JSON,
// so read raw text via `fetch` + `res.text()` (`httpJsonMeta` would fail JSON.parse).
// Auth is a manual stateless `GEMINI_WEB_COOKIE` pasted from DevTools — no cookie
// store reads, SAPISIDHASH, RotateCookies or session rotation writes. `/u/N` slot
// comes only from `GEMINI_WEB_ACCOUNT_INDEX` (never auto-iterated) and `account`
// is stamped only from `GEMINI_WEB_LABEL`. Usage pools come only from plan
// `getUsageInfo` (`if_can_see_usage_limits` first, then `viewer.rpcs` — never
// `if_extra_usage_enabled`). `percentageUsed` is a 0–1 used fraction. Secrets and
// upstream body/error text never enter reasons or notes.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  parseRetryAfter,
  planWindowBucket,
  roundPct,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

const GEMINI_APP_PROVIDER = 'gemini-app';
const GEMINI_APP_DISPLAY = 'Gemini App';
const GEMINI_APP_PLACEHOLDER_ID = 'gemini-app-usage';
const GEMINI_USAGE_QUERY_SIGNATURE = '2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg=';
const GEMINI_USAGE_PATH = '/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery';

const GEMINI_APP_MISSING_COOKIE_REASON = 'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools';
const GEMINI_APP_SHAPE_REASON =
  'Gemini App response is not valid usage JSON or expected shape changed';
const GEMINI_APP_NO_POOLS_REASON =
  'Gemini App response had no 5h or weekly usage pools (shape changed)';
const GEMINI_APP_AUTH_EXPIRED_REASON =
  'Gemini App session expired or unauthenticated — refresh GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools';
const GEMINI_APP_AUTH_CODE_REASON =
  'Gemini App returned UNAUTHENTICATED/PERMISSION_DENIED — check GEMINI_WEB_COOKIE or GEMINI_WEB_ACCOUNT_INDEX slot';
const GEMINI_APP_POOL_PCT_REASON = 'Gemini App pool percentage missing or invalid in response';
const GEMINI_APP_POOL_RESET_REASON = 'Gemini App pool reset time missing or invalid in response';
const GEMINI_APP_REQUEST_FAILED_REASON = 'Gemini App request failed or timed out';
const GEMINI_APP_REDIRECT_LOGIN_REASON =
  'Gemini App session expired (redirect to Google login) — refresh GEMINI_WEB_COOKIE';
const GEMINI_APP_REDIRECT_CHALLENGE_REASON =
  'Google verification challenge required — open gemini.google.com/usage in a browser';

export interface GeminiAppScraperDeps {
  fetch?: typeof globalThis.fetch;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

type GeminiRecord = Record<string, unknown>;

interface GeminiWindowTarget {
  model_id: string;
  poolType: string;
  window_label: string;
  tier_type: 'rolling_window' | 'periodic_fixed';
  limit_window_hours: number;
}

const GEMINI_TARGETS: readonly GeminiWindowTarget[] = [
  {
    model_id: 'gemini-app-5h',
    poolType: 'GXU_FIVE_HOURLY',
    window_label: '5h session',
    tier_type: 'rolling_window',
    limit_window_hours: 5,
  },
  {
    model_id: 'gemini-app-weekly',
    poolType: 'GXU_WEEKLY',
    window_label: 'Weekly',
    tier_type: 'periodic_fixed',
    limit_window_hours: 168,
  },
];

function asGeminiRecord(value: unknown): GeminiRecord | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as GeminiRecord)
    : undefined;
}

function geminiAppUnavailable(args: {
  reason: string;
  model_id?: string;
  window_label?: string;
  tier_type?: 'rolling_window' | 'periodic_fixed';
}): RawBucket[] {
  return [
    unavailableBucket({
      model_id: args.model_id ?? GEMINI_APP_PLACEHOLDER_ID,
      provider: GEMINI_APP_PROVIDER,
      display_name: GEMINI_APP_DISPLAY,
      window_label: args.window_label ?? 'Usage',
      tier_type: args.tier_type ?? 'periodic_fixed',
      reason: args.reason,
    }),
  ];
}

function geminiAppPlaceholder(reason: string): RawBucket[] {
  return geminiAppUnavailable({ reason });
}

function findGeminiPlanUsageInfo(viewers: GeminiRecord[]): GeminiRecord | undefined {
  for (const viewer of viewers) {
    const canSee = asGeminiRecord(viewer.if_can_see_usage_limits);
    const info = asGeminiRecord(asGeminiRecord(canSee?.rpcs)?.getUsageInfo);
    if (info) return info;
  }
  for (const viewer of viewers) {
    const info = asGeminiRecord(asGeminiRecord(viewer.rpcs)?.getUsageInfo);
    if (info) return info;
  }
  return undefined;
}

function hasGeminiAuthCodeError(chunks: unknown[]): boolean {
  for (const chunk of chunks) {
    const errors = asGeminiRecord(chunk)?.errors;
    if (!Array.isArray(errors)) continue;
    for (const item of errors) {
      const status = asGeminiRecord(asGeminiRecord(asGeminiRecord(item)?.extensions)?.status);
      const code = strictNumber(status?.code);
      if (code === 7 || code === 16) return true;
    }
  }
  return false;
}

function parseGeminiAccountIndex(raw: unknown): number {
  if (typeof raw !== 'string') return 0;
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) return 0;
  const n = Number(trimmed);
  return Number.isSafeInteger(n) ? n : 0;
}

export function buildGeminiUsageUrl(accountIndex: number): string {
  const idx = Number.isInteger(accountIndex) && accountIndex >= 0 ? accountIndex : 0;
  const base = `https://gemini.google.com${idx > 0 ? `/u/${idx}` : ''}`;
  const qs = new URLSearchParams({
    query_signature: GEMINI_USAGE_QUERY_SIGNATURE,
    variables: JSON.stringify({
      g1Request: { entrypoints: ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER'] },
      workspaceRequest: { recommendationsForSurfaceRequests: [] },
      includeUsageLimits: true,
    }),
  });
  return `${base}${GEMINI_USAGE_PATH}?${qs.toString()}`;
}

export function parseGeminiUsageGraphql(text: string, nowMs: number): RawBucket[] {
  try {
    if (typeof text !== 'string' || !Number.isFinite(nowMs)) {
      return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);
    }
    const trimmed = text.trimStart();
    const body = trimmed.startsWith(")]}'") ? trimmed.slice(4).trim() : trimmed;
    const parsed: unknown = JSON.parse(body);
    const chunks: unknown[] = Array.isArray(parsed)
      ? parsed
      : asGeminiRecord(parsed)
        ? [parsed]
        : [];
    if (chunks.length === 0) return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);

    const viewers: GeminiRecord[] = [];
    for (const chunk of chunks) {
      const data = asGeminiRecord(asGeminiRecord(chunk)?.data);
      const viewer = asGeminiRecord(data?.viewer);
      if (viewer) viewers.push(viewer);
    }
    if (viewers.length === 0) return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);

    for (const viewer of viewers) {
      if (asGeminiRecord(viewer.status)?.rejectionReason === 'UNAUTHENTICATED') {
        return geminiAppPlaceholder(GEMINI_APP_AUTH_EXPIRED_REASON);
      }
    }

    const usageInfo = findGeminiPlanUsageInfo(viewers);
    if (!usageInfo) {
      return geminiAppPlaceholder(
        hasGeminiAuthCodeError(chunks)
          ? GEMINI_APP_AUTH_CODE_REASON
          : GEMINI_APP_SHAPE_REASON,
      );
    }

    const pools = Array.isArray(usageInfo.pools) ? usageInfo.pools : [];
    const firstPoolByType = new Map<string, GeminiRecord>();
    for (const rawPool of pools) {
      const pool = asGeminiRecord(rawPool);
      if (!pool) continue;
      if (
        pool.poolType === GEMINI_TARGETS[0].poolType ||
        pool.poolType === GEMINI_TARGETS[1].poolType
      ) {
        const poolType = pool.poolType as string;
        if (!firstPoolByType.has(poolType)) firstPoolByType.set(poolType, pool);
      }
    }

    const limitLabel = usageInfo.subscriptionTier === 'TIER1' ? 'Pro' : undefined;
    const lastUpdated = new Date(nowMs).toISOString();
    const rows: RawBucket[] = [];
    for (const target of GEMINI_TARGETS) {
      const pool = firstPoolByType.get(target.poolType);
      if (!pool) continue;
      const pctFrac = strictNumber(pool.percentageUsed);
      if (pctFrac === undefined || pctFrac < 0 || pctFrac > 1) {
        rows.push(
          ...geminiAppUnavailable({
            reason: GEMINI_APP_POOL_PCT_REASON,
            model_id: target.model_id,
            window_label: target.window_label,
            tier_type: target.tier_type,
          }),
        );
        continue;
      }
      const endRaw = asGeminiRecord(pool.gxu)?.windowRefreshesAt;
      const endMs = typeof endRaw === 'string' ? Date.parse(endRaw) : Number.NaN;
      if (!Number.isFinite(endMs)) {
        rows.push(
          ...geminiAppUnavailable({
            reason: GEMINI_APP_POOL_RESET_REASON,
            model_id: target.model_id,
            window_label: target.window_label,
            tier_type: target.tier_type,
          }),
        );
        continue;
      }
      rows.push(
        planWindowBucket({
          provider: GEMINI_APP_PROVIDER,
          model_id: target.model_id,
          display_name: GEMINI_APP_DISPLAY,
          window_label: target.window_label,
          tier_type: target.tier_type,
          used_pct: roundPct(pctFrac * 100),
          reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
          resets_at: new Date(endMs).toISOString(),
          limit_window_hours: target.limit_window_hours,
          ...(limitLabel !== undefined ? { limit_label: limitLabel } : {}),
          last_updated: lastUpdated,
        }),
      );
    }

    if (rows.length === 0) return geminiAppPlaceholder(GEMINI_APP_NO_POOLS_REASON);
    return rows;
  } catch {
    return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);
  }
}

export async function scrapeGeminiApp(deps?: GeminiAppScraperDeps): Promise<RawBucket[]> {
  const env = deps?.env ?? process.env;
  const labelRaw = typeof env.GEMINI_WEB_LABEL === 'string' ? env.GEMINI_WEB_LABEL.trim() : '';
  const label = labelRaw ? labelRaw : undefined;
  const withAccount = (rows: RawBucket[]): RawBucket[] =>
    label !== undefined ? rows.map((b) => ({ ...b, account: label })) : rows;

  try {
    const nowFn = deps?.nowMs ?? (() => Date.now());
    const atMs = nowFn();

    const cookie = typeof env.GEMINI_WEB_COOKIE === 'string' ? env.GEMINI_WEB_COOKIE.trim() : '';
    if (!cookie) return withAccount(geminiAppPlaceholder(GEMINI_APP_MISSING_COOKIE_REASON));

    const accountIndex = parseGeminiAccountIndex(env.GEMINI_WEB_ACCOUNT_INDEX);
    const url = buildGeminiUsageUrl(accountIndex);
    const base = `https://gemini.google.com${accountIndex > 0 ? `/u/${accountIndex}` : ''}`;
    const doFetch: typeof globalThis.fetch =
      deps?.fetch ?? ((input, init) => globalThis.fetch(input, init));

    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS);
    try {
      const res = await doFetch(url, {
        method: 'GET',
        redirect: 'manual',
        headers: { Cookie: cookie, Referer: `${base}/usage`, Accept: '*/*' },
        signal: ctrl.signal,
      });

      if (res.status >= 300 && res.status < 400) {
        const loc = res.headers.get('location') ?? '';
        let targetHost = '';
        let targetPath = '';
        try {
          const u = new URL(loc, 'https://gemini.google.com');
          targetHost = u.hostname.toLowerCase();
          targetPath = u.pathname.toLowerCase();
        } catch {
          targetHost = '';
          targetPath = '';
        }
        if (targetHost === 'accounts.google.com' || targetPath.includes('servicelogin')) {
          return withAccount(geminiAppPlaceholder(GEMINI_APP_REDIRECT_LOGIN_REASON));
        }
        if (targetHost.includes('google.') && targetPath.startsWith('/sorry')) {
          return withAccount(geminiAppPlaceholder(GEMINI_APP_REDIRECT_CHALLENGE_REASON));
        }
        return withAccount(
          geminiAppPlaceholder(`Gemini App redirect not followed (HTTP ${res.status})`),
        );
      }

      if (res.status === 429) {
        const retry = parseRetryAfter(res.headers.get('retry-after'), atMs);
        const reason =
          retry !== undefined && Number.isFinite(retry) && retry > 0
            ? `Gemini App rate limited (HTTP 429) — retry in ${retry}s`
            : 'Gemini App rate limited (HTTP 429)';
        return withAccount(geminiAppPlaceholder(reason));
      }

      if (res.status === 401 || res.status === 403) {
        return withAccount(
          geminiAppPlaceholder(
            `Gemini App cookie rejected (HTTP ${res.status}) — refresh GEMINI_WEB_COOKIE`,
          ),
        );
      }

      if (!res.ok) {
        return withAccount(
          geminiAppPlaceholder(`Gemini App request failed (HTTP ${res.status})`),
        );
      }

      const text = await res.text();
      return withAccount(parseGeminiUsageGraphql(text, atMs));
    } finally {
      clearTimeout(timer);
    }
  } catch {
    return withAccount(geminiAppPlaceholder(GEMINI_APP_REQUEST_FAILED_REASON));
  }
}
