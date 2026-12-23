// =============================================================================
// Perplexity consumer (perplexity) — remaining query counts via infoBucket
// =============================================================================
// Endpoint: GET https://www.perplexity.ai/rest/rate-limit/all (undocumented consumer
// web endpoint). It reports ONLY remaining_* query counts — no total denominators
// and no authoritative reset timestamps (limits are rolling: Pro Search weekly
// average-use, Research monthly rolling). Never infer denominators from observed
// peak remaining or plan price tables. All rows use infoBucket() (info_only: true,
// neutral INFO chip, no percent bar, never next_pick / headroom / backup) and omit
// resets_at and renewal.
//
// MVP scope is ONE read-only GET — never /rest/billing/credits (credit units are
// unverified USD vs Computer credits), never /api/user (subscription_tier plan
// label unverified; omitted), and NEVER /rest/sse/perplexity_ask or any SSE/chat
// probe (creates threads and burns real query quota). model_specific_limits,
// free_queries and sources.* are intentionally ignored in MVP.
//
// Raw fetch + res.text() (NOT httpJsonMeta): Cloudflare Bot Management challenges
// arrive with a `cf-mitigated: challenge` header OR an HTML `<html>Just a moment…`
// body (sometimes on HTTP 200 or 503). httpJsonMeta runs JSON.parse on 2xx text
// first and throws a generic non-HttpError parse Error, losing the cf-mitigated /
// HTML signal (and its HttpError carries body text we must never echo). Raw
// Response lets us inspect status, cf-mitigated and HTML markers directly, then
// return fixed non-secret strings. Same raw-text reason as gemini-app.ts XSSI.
//
// Auth: trimmed PERPLEXITY_SESSION_TOKEN wins -> Authorization: Bearer <token>
// and NO Cookie header. Otherwise trimmed PERPLEXITY_COOKIE -> Cookie header and
// NO Authorization. Optional PERPLEXITY_USER_AGENT overrides the default Chrome
// UA (pair UA with cf_clearance copied from the same browser). Credentials go
// ONLY to https://www.perplexity.ai with redirect: 'manual' and an HTTP_TIMEOUT_MS
// AbortController cleared in finally around BOTH fetch and res.text(). Never
// read browser cookie stores, never log, never interpolate body / location /
// err.message / cookie / token into unavailable_reason or notes.
//
// Cloudflare / ToS / TLS caveat: plain Node fetch has an unmodified TLS fingerprint
// and is frequently challenged (~50-60% unattended reliability). Fail cleanly to
// the fixed UNAVAILABLE Cloudflare reason; never add browser-TLS impersonation
// deps or bypass solvers and never retry 401/403/429 within a call. Poll only on
// normal minutes SCRAPE_INTERVAL cadence. Card ships shown: false.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  infoBucket,
  parseRetryAfter,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export interface PerplexityScraperDeps {
  fetch?: typeof globalThis.fetch;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

const PERPLEXITY_URL = 'https://www.perplexity.ai/rest/rate-limit/all';
const PERPLEXITY_DEFAULT_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

const PERPLEXITY_CF_REASON =
  'Perplexity Cloudflare challenge — paste a fresh session cookie or retry later';
const PERPLEXITY_MISSING_CRED_REASON =
  'set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools';
const PERPLEXITY_REQUEST_FAILED_REASON = 'Perplexity rate-limit request failed or timed out';
const PERPLEXITY_401_REASON =
  'Perplexity session token or cookie rejected (HTTP 401) — re-paste PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE';
const PERPLEXITY_INVALID_JSON_REASON = 'Perplexity response was not valid JSON (shape changed)';
const PERPLEXITY_EMPTY_COUNTS_REASON =
  'Perplexity response reported no remaining query counts (all remaining_* fields missing)';

const PERPLEXITY_FIELDS = [
  { key: 'remaining_pro', model_id: 'perplexity-pro', label: 'Pro Search' },
  { key: 'remaining_research', model_id: 'perplexity-research', label: 'Deep Research' },
  { key: 'remaining_labs', model_id: 'perplexity-labs', label: 'Labs' },
  { key: 'remaining_agentic_research', model_id: 'perplexity-agentic', label: 'Agentic Research' },
] as const;

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function perplexityPlaceholder(reason: string): RawBucket {
  return unavailableBucket({
    model_id: 'perplexity-usage',
    provider: 'perplexity',
    display_name: 'Perplexity',
    window_label: 'Query limits',
    tier_type: 'metered',
    reason,
  });
}

export function parsePerplexityRateLimits(payload: unknown): RawBucket[] {
  try {
    if (!isPlainRecord(payload)) return [];
    const rows: RawBucket[] = [];
    for (const field of PERPLEXITY_FIELDS) {
      const n = strictNumber(payload[field.key]);
      if (n === undefined || n < 0) continue;
      rows.push(
        infoBucket({
          provider: 'perplexity',
          model_id: field.model_id,
          display_name: 'Perplexity',
          window_label: field.label,
          balance_count: n,
          balance_unit_label: 'queries',
        }),
      );
    }
    return rows;
  } catch {
    return [];
  }
}

export async function scrapePerplexity(deps?: PerplexityScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const tok =
      typeof env.PERPLEXITY_SESSION_TOKEN === 'string' ? env.PERPLEXITY_SESSION_TOKEN.trim() : '';
    const ck = typeof env.PERPLEXITY_COOKIE === 'string' ? env.PERPLEXITY_COOKIE.trim() : '';
    if (!tok && !ck) {
      return [perplexityPlaceholder(PERPLEXITY_MISSING_CRED_REASON)];
    }
    const atMs = (deps?.nowMs ?? (() => Date.now()))();
    const customUa =
      typeof env.PERPLEXITY_USER_AGENT === 'string' ? env.PERPLEXITY_USER_AGENT.trim() : '';
    const ua = customUa || PERPLEXITY_DEFAULT_UA;

    const headers: Record<string, string> = tok
      ? {
          Authorization: 'Bearer ' + tok,
          Accept: 'application/json',
          Origin: 'https://www.perplexity.ai',
          Referer: 'https://www.perplexity.ai/',
          'X-App-ApiVersion': '2.18',
          'X-App-ApiClient': 'default',
          'User-Agent': ua,
        }
      : {
          Cookie: ck,
          Accept: 'application/json',
          Origin: 'https://www.perplexity.ai',
          Referer: 'https://www.perplexity.ai/',
          'X-App-ApiVersion': '2.18',
          'X-App-ApiClient': 'default',
          'User-Agent': ua,
        };

    const doFetch: typeof globalThis.fetch =
      deps?.fetch ?? ((input, init) => globalThis.fetch(input, init));
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS);
    try {
      const res = await doFetch(PERPLEXITY_URL, {
        method: 'GET',
        headers,
        redirect: 'manual',
        signal: ctrl.signal,
      });

      if (res.status >= 300 && res.status < 400) {
        return [perplexityPlaceholder(`Perplexity redirect not followed (HTTP ${res.status})`)];
      }
      if (res.status === 403 || res.headers.get('cf-mitigated') === 'challenge') {
        return [perplexityPlaceholder(PERPLEXITY_CF_REASON)];
      }
      if (res.status === 429) {
        const sec = parseRetryAfter(res.headers.get('retry-after'), atMs);
        return [
          perplexityPlaceholder(
            sec !== undefined && Number.isFinite(sec) && sec > 0
              ? `Perplexity rate limited (HTTP 429) — retry in ${sec}s`
              : 'Perplexity rate limited (HTTP 429)',
          ),
        ];
      }

      const text = await res.text();
      const lower = text.toLowerCase();
      if (lower.includes('<html') || lower.includes('just a moment')) {
        return [perplexityPlaceholder(PERPLEXITY_CF_REASON)];
      }
      if (res.status === 401) {
        return [perplexityPlaceholder(PERPLEXITY_401_REASON)];
      }
      if (!res.ok) {
        return [perplexityPlaceholder(`Perplexity rate-limit request failed (HTTP ${res.status})`)];
      }

      let parsed: unknown;
      try {
        parsed = JSON.parse(text);
      } catch {
        return [perplexityPlaceholder(PERPLEXITY_INVALID_JSON_REASON)];
      }
      const rows = parsePerplexityRateLimits(parsed);
      return rows.length > 0 ? rows : [perplexityPlaceholder(PERPLEXITY_EMPTY_COUNTS_REASON)];
    } finally {
      clearTimeout(timer);
    }
  } catch {
    return [perplexityPlaceholder(PERPLEXITY_REQUEST_FAILED_REASON)];
  }
}
