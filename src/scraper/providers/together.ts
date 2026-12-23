// =============================================================================
// Together AI — month-to-date spend (INFO row, no balance)
// =============================================================================
//   GET https://api.together.ai/v1/billing/usage?month=YYYY-MM&granularity=day&limit=1000
//   Authorization: Bearer <TOGETHER_API_KEY>        (a PROJECT API key)
//   → { currency: "USD", next_cursor: null|string,
//       data: [{ line_items: [{ type: "usage"|"fixed", cost: "<decimal USD string>" }] }] }
//
// Official OpenAPI (docs.together.ai/reference/billing-usage). It reports spend
// through yesterday (UTC), not a balance or a limit, so the row is an `info_only`
// count — it must never look like routable capacity. Line-item `cost` already
// includes usage covered by credits (`applied_credit` only names the credit).
// One month fits one page at day granularity (<=31 windows, limit 1000); an
// unexpected `next_cursor` is reported instead of silently under-counting.
// Results are memoized (billing lags up to 1h). Reasons never echo err.message.
// =============================================================================

import {
  HttpError,
  accountModelSuffix,
  httpJsonMeta,
  infoBucket,
  keyAccountName,
  keyedAccounts,
  roundMoney,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';
import { SPEND_CACHE_TTL_MS, failureTtlMs, hashKey, memoTtl } from './ttl-cache.js';
import type { TtlCache } from './ttl-cache.js';

const USAGE_URL = 'https://api.together.ai/v1/billing/usage';
const MODEL_ID = 'together-spend';

export interface TogetherScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  cache?: TtlCache<RawBucket[]>;
}

const defaultCache: TtlCache<RawBucket[]> = new Map();

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'together',
    display_name: 'Together AI',
    window_label: 'Month-to-date spend',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

/** Sum every line-item cost, or a reason string when the report is not trustworthy. */
function sumCosts(data: unknown): number | string {
  const root = typeof data === 'object' && data !== null ? (data as Record<string, unknown>) : undefined;
  if (root === undefined || !Array.isArray(root.data)) return 'Together billing response had no data array (shape changed)';
  if (root.currency !== 'USD') return 'Together billing report was not in USD (shape changed)';
  if (root.next_cursor !== null && root.next_cursor !== undefined) return 'Together billing usage was paginated unexpectedly (more than 1000 windows)';
  let sum = 0;
  for (const win of root.data as unknown[]) {
    const items = (win as { line_items?: unknown } | null)?.line_items;
    if (!Array.isArray(items)) return 'Together billing window had no line_items (shape changed)';
    for (const item of items) {
      const cost = strictNumber((item as { cost?: unknown } | null)?.cost);
      if (cost === undefined || cost < 0) return 'Together billing line item had an invalid cost (shape changed)';
      sum += cost;
    }
  }
  return sum;
}

export async function scrapeTogether(deps: TogetherScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const cache = deps.cache ?? defaultCache;
  const accounts = keyedAccounts('TOGETHER_API_KEY', env);
  if (accounts.length === 0) return [fail('set TOGETHER_API_KEY (a project API key from api.together.ai → Settings → API Keys)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    const now = nowMs();
    const month = new Date(now).toISOString().slice(0, 7);
    out.push(
      ...(await memoTtl(cache, `${hashKey(acct.key)}:${suffix}:${month}`, now, async () => {
        try {
          const { data } = await fetchJson<unknown>(`${USAGE_URL}?month=${month}&granularity=day&limit=1000`, {
            method: 'GET',
            redirect: 'manual',
            headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
          });
          const sum = sumCosts(data);
          if (typeof sum === 'string') return { value: [fail(sum, suffix, account)], ttlMs: failureTtlMs(undefined) };
          return {
            ttlMs: SPEND_CACHE_TTL_MS,
            value: [
              infoBucket({
                provider: 'together',
                model_id: `${MODEL_ID}${suffix}`,
                display_name: 'Together AI',
                window_label: 'Month-to-date spend',
                ...(account !== undefined ? { account } : {}),
                balance_count: roundMoney(sum, 2),
                balance_unit_label: 'USD spent this month',
                notes: `Project billing through yesterday (UTC), credit-covered usage included; Together exposes no balance (${month})`,
              }),
            ],
          };
        } catch (err) {
          const reason =
            err instanceof HttpError && err.status === 403
              ? 'Together key rejected (HTTP 403) — billing usage needs a project API key'
              : describeHttpFailure('Together', err);
          return { value: [fail(reason, suffix, account)], ttlMs: failureTtlMs(err) };
        }
      })),
    );
  }
  return out;
}
