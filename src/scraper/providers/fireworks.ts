// =============================================================================
// Fireworks AI — last-30-days spend (INFO row, no balance)
// =============================================================================
//   GET https://api.fireworks.ai/v1/accounts                       (slug discovery)
//   GET https://api.fireworks.ai/v1/accounts/{slug}/billing/summary?startTime=…&endTime=…
//   Authorization: Bearer <FIREWORKS_API_KEY>
//   → { lineItems: [{ totalCost: { currencyCode: "USD", units: "0", nanos: 530000000 } }] }
//
// Source-verified against CodexBar's fireworks plugin (the same two calls). The
// cost is Google-Money shaped: `units` (integer STRING) + `nanos / 1e9`, USD only.
// Fireworks exposes NO credit balance API, so the row is an `info_only` count —
// never routable capacity. A key that sees several accounts needs
// FIREWORKS_ACCOUNT_SLUG[_n] (we never guess which org to meter). With a slug set
// discovery is skipped. Results are memoized. Reasons never echo err.message.
// =============================================================================

import {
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

const API = 'https://api.fireworks.ai/v1/accounts';
const MODEL_ID = 'fireworks-spend';
const DAY_MS = 86_400_000;

export interface FireworksScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  cache?: TtlCache<RawBucket[]>;
}

const defaultCache: TtlCache<RawBucket[]> = new Map();

class Reason extends Error {}

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'fireworks',
    display_name: 'Fireworks AI',
    window_label: '30-day spend',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

/** Last path segment of an `accounts/<slug>` resource name, or undefined. */
function slugOf(entry: unknown): string | undefined {
  const rec = typeof entry === 'object' && entry !== null ? (entry as Record<string, unknown>) : {};
  for (const k of ['accountId', 'id', 'name']) {
    const v = rec[k];
    if (typeof v === 'string' && v.trim()) return v.trim().split('/').filter(Boolean).pop();
  }
  return undefined;
}

/** USD total of rated line items; throws Reason when nothing in the report is usable. */
function sumUsd(data: unknown): number {
  const items = (data as { lineItems?: unknown } | null)?.lineItems;
  if (items === undefined || items === null) return 0;
  if (!Array.isArray(items)) throw new Reason('Fireworks billing summary had no lineItems array (shape changed)');
  let sum = 0;
  let valid = 0;
  for (const item of items) {
    const cost = (item as { totalCost?: Record<string, unknown> } | null)?.totalCost;
    const units = strictNumber(cost?.units);
    const nanos = strictNumber(cost?.nanos);
    if (cost?.currencyCode !== 'USD' || units === undefined || nanos === undefined) continue;
    sum += units + nanos / 1e9;
    valid++;
  }
  if (items.length > 0 && valid === 0) throw new Reason('Fireworks billing summary had no rated USD line items (shape changed)');
  return sum;
}

async function fetchSpend(
  fetchJson: typeof httpJsonMeta,
  key: string,
  slugEnv: string | undefined,
  nowMs: number,
): Promise<number> {
  const init = {
    method: 'GET',
    redirect: 'manual',
    headers: { Authorization: `Bearer ${key}`, Accept: 'application/json' },
  } as const;
  let slug = slugEnv;
  if (slug === undefined) {
    const { data } = await fetchJson<{ accounts?: unknown }>(API, init);
    const list = Array.isArray(data?.accounts) ? data.accounts : [];
    const slugs = [...new Set(list.map(slugOf).filter((s): s is string => s !== undefined))];
    if (slugs.length === 0) throw new Reason('Fireworks key sees no accounts — check the key or set FIREWORKS_ACCOUNT_SLUG');
    if (slugs.length > 1) throw new Reason('Fireworks key sees several accounts — set FIREWORKS_ACCOUNT_SLUG to the one to meter');
    slug = slugs[0];
  }
  const range = `startTime=${encodeURIComponent(new Date(nowMs - 30 * DAY_MS).toISOString())}&endTime=${encodeURIComponent(new Date(nowMs).toISOString())}`;
  const { data } = await fetchJson<unknown>(`${API}/${encodeURIComponent(slug)}/billing/summary?${range}`, init);
  return sumUsd(data);
}

export async function scrapeFireworks(deps: FireworksScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const cache = deps.cache ?? defaultCache;
  const accounts = keyedAccounts('FIREWORKS_API_KEY', env);
  if (accounts.length === 0) return [fail('set FIREWORKS_API_KEY (app.fireworks.ai → API Keys)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    const slugEnv = env[acct.index === 1 ? 'FIREWORKS_ACCOUNT_SLUG' : `FIREWORKS_ACCOUNT_SLUG_${acct.index}`]?.trim() || undefined;
    const now = nowMs();
    out.push(
      ...(await memoTtl(cache, `${hashKey(acct.key)}:${suffix}:${slugEnv ?? ''}`, now, async () => {
        try {
          const usd = await fetchSpend(fetchJson, acct.key, slugEnv, now);
          return {
            ttlMs: SPEND_CACHE_TTL_MS,
            value: [
              infoBucket({
                provider: 'fireworks',
                model_id: `${MODEL_ID}${suffix}`,
                display_name: 'Fireworks AI',
                window_label: '30-day spend',
                ...(account !== undefined ? { account } : {}),
                balance_count: roundMoney(usd, 2),
                balance_unit_label: 'USD spent, last 30 days',
                notes: 'Rated billing summary; Fireworks exposes no credit balance API',
              }),
            ],
          };
        } catch (err) {
          const reason = err instanceof Reason ? err.message : describeHttpFailure('Fireworks', err);
          return { value: [fail(reason, suffix, account)], ttlMs: failureTtlMs(err) };
        }
      })),
    );
  }
  return out;
}
