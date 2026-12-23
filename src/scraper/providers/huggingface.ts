// =============================================================================
// Hugging Face — month-to-date Inference Providers spend (INFO row, no balance)
// =============================================================================
//   GET https://huggingface.co/api/settings/billing/usage-v2?startDate=<unix>&endDate=<unix>
//   Authorization: Bearer <HF_TOKEN>      (classic read token, or fine-grained with Billing read)
//   → { usage: { inferenceProviders: { usedNanoUsd, includedNanoUsd, limitNanoUsd?, numRequests? } } }
//
// The path is in Hugging Face's OpenAPI spec but its response is undocumented;
// the field names are source-verified against CodexBar's huggingface plugin
// (which parses it defensively and was checked against live responses). Amounts
// are nano-USD: billable = max(0, used - included) / 1e9, exactly what the
// billing UI charges. The report cutoff is NOT a reset and the prepaid wallet is
// only visible to a browser session, so the row is an `info_only` spend count —
// never routable capacity. Results are memoized. Reasons never echo err.message.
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

const USAGE_URL = 'https://huggingface.co/api/settings/billing/usage-v2';
const MODEL_ID = 'huggingface-spend';
const SHAPE = 'Hugging Face billing response missing inferenceProviders usage (shape changed)';

export interface HuggingFaceScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  cache?: TtlCache<RawBucket[]>;
}

const defaultCache: TtlCache<RawBucket[]> = new Map();

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'huggingface',
    display_name: 'Hugging Face',
    window_label: 'Inference spend',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

const nanoUsd = (raw: unknown): number | undefined => {
  const n = strictNumber(raw);
  return n !== undefined && n >= 0 ? n / 1e9 : undefined;
};

export async function scrapeHuggingFace(deps: HuggingFaceScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const cache = deps.cache ?? defaultCache;
  const accounts = keyedAccounts('HF_TOKEN', env);
  if (accounts.length === 0) return [fail('set HF_TOKEN (huggingface.co/settings/tokens; a fine-grained token needs Billing read)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    const now = nowMs();
    const d = new Date(now);
    const start = Math.floor(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1) / 1000);
    out.push(
      ...(await memoTtl(cache, `${hashKey(acct.key)}:${suffix}:${start}`, now, async () => {
        try {
          const { data } = await fetchJson<unknown>(`${USAGE_URL}?startDate=${start}&endDate=${Math.floor(now / 1000)}`, {
            method: 'GET',
            redirect: 'manual',
            headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
          });
          const inf = (data as { usage?: { inferenceProviders?: Record<string, unknown> } } | null)?.usage?.inferenceProviders;
          const gross = nanoUsd(inf?.usedNanoUsd);
          const included = nanoUsd(inf?.includedNanoUsd);
          if (inf === undefined || inf === null || gross === undefined || included === undefined) {
            return { value: [fail(SHAPE, suffix, account)], ttlMs: failureTtlMs(undefined) };
          }
          const limit = nanoUsd(inf.limitNanoUsd) ?? 0;
          return {
            ttlMs: SPEND_CACHE_TTL_MS,
            value: [
              infoBucket({
                provider: 'huggingface',
                model_id: `${MODEL_ID}${suffix}`,
                display_name: 'Hugging Face',
                window_label: 'Inference spend',
                ...(account !== undefined ? { account } : {}),
                balance_count: roundMoney(Math.max(0, gross - included), 2),
                balance_unit_label: 'USD billable this month',
                notes:
                  `Inference Providers: $${gross.toFixed(2)} gross, $${included.toFixed(2)} included` +
                  (limit > 0 ? `, spending limit $${limit.toFixed(2)}` : '') +
                  '; prepaid wallet not readable with a token',
              }),
            ],
          };
        } catch (err) {
          const reason =
            err instanceof HttpError && err.status === 403
              ? 'Hugging Face token lacks billing access (HTTP 403) — use a classic read token or enable Billing read'
              : describeHttpFailure('Hugging Face', err);
          return { value: [fail(reason, suffix, account)], ttlMs: failureTtlMs(err) };
        }
      })),
    );
  }
  return out;
}
