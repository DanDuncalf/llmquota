// =============================================================================
// OpenRouter scraper  (prepaid credit balance across ALL upstream models)
// =============================================================================
// OpenRouter is an aggregator, not a per-model quota system: one prepaid
// credit pool is drawn down by every request, at each model's own per-token
// price (:free variants exist but are not spendable headroom). So this is a
// single METERED bucket, like DeepSeek/DeepInfra — there are no 5h/weekly
// windows to track.
//
//   GET https://openrouter.ai/api/v1/credits
//     Authorization: Bearer <OPENROUTER_API_KEY>   (sk-or-v1-…)
//     → { data: { total_credits, total_usage } }     (account lifetime, USD)
//
//   GET https://openrouter.ai/api/v1/auth/key
//     → { data: { label, usage, limit, is_free_tier, rate_limit } }
//       usage/limit are THIS KEY's spend and optional credit cap (limit is
//       null unless the key has one). is_free_tier marks accounts with no
//       purchased credits (200 free requests/day — not paid headroom, so the
//       bucket's backup_enabled stays false in that state).
//
// Both endpoints documented in OpenRouter's API reference; also the pair used
// by tern-agent-quota (which calls the key endpoint /api/v1/key — the older
// alias; auth/key is the documented path).
//
// backup_enabled = balance is funded: OpenRouter is a valid paid-overflow
// route only while the pool has money in it (same semantics as claude-backup).
// =============================================================================

import type { RawBucket } from './base.js';
import {
  accountModelSuffix,
  failBuckets,
  httpJson,
  keyedAccounts,
  keyAccountName,
  meteredBucket,
  roundMoney,
  unavailableFactory,
  HttpError,
} from './base.js';

const CREDITS_URL = process.env.OPENROUTER_CREDITS_URL ?? 'https://openrouter.ai/api/v1/credits';
const KEY_URL = process.env.OPENROUTER_KEY_URL ?? 'https://openrouter.ai/api/v1/auth/key';

interface CreditsResponse {
  data?: { total_credits?: number; total_usage?: number };
}

interface KeyResponse {
  data?: {
    label?: string;
    usage?: number;
    limit?: number | null;
    is_free_tier?: boolean;
    rate_limit?: { requests?: number; interval?: string } | null;
  };
}

const UNAVAILABLE_SPEC = {
  model_id: 'openrouter-balance',
  provider: 'openrouter',
  display_name: 'OpenRouter',
  window_label: 'credit balance',
  tier_type: 'metered',
} as const;

const fail = failBuckets(UNAVAILABLE_SPEC);
const failOne = unavailableFactory(UNAVAILABLE_SPEC);

export async function scrapeOpenRouter(): Promise<RawBucket[]> {
  const accounts = keyedAccounts('OPENROUTER_API_KEY');
  if (accounts.length === 0) return fail('no OPENROUTER_API_KEY set');

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      out.push(await scrapeAccount(acct.key, { account, suffix }));
    } catch (err) {
      const reason = err instanceof HttpError && (err.status === 401 || err.status === 403)
        ? 'OpenRouter key rejected'
        : `OpenRouter credits fetch failed — ${(err as Error).message}`;
      console.warn('[openrouter]', reason);
      out.push(failOne(reason, { account }));
    }
  }
  return out;
}

async function scrapeAccount(
  apiKey: string,
  ids: { account?: string; suffix: string },
): Promise<RawBucket> {
  const headers = { Authorization: `Bearer ${apiKey}` };

  const credits = await httpJson<CreditsResponse>(CREDITS_URL, { headers });
  const total = credits.data?.total_credits;
  const used = credits.data?.total_usage;
  if (typeof total !== 'number' || typeof used !== 'number') {
    throw new Error('OpenRouter /credits returned no totals');
  }
  const balance = roundMoney(Math.max(0, total - used));

  // Key-level detail — spend cap, free-tier flag, rate limit. Non-fatal.
  let keyNote = '';
  let freeTier = false;
  try {
    const key = await httpJson<KeyResponse>(KEY_URL, { headers });
    const d = key.data;
    if (d) {
      freeTier = d.is_free_tier === true;
      const bits: string[] = [];
      if (d.label) bits.push(`key "${d.label}"`);
      if (typeof d.usage === 'number') bits.push(`key used $${roundMoney(d.usage)}`);
      if (typeof d.limit === 'number') bits.push(`key cap $${roundMoney(d.limit)}`);
      if (d.rate_limit?.requests) bits.push(`≤${d.rate_limit.requests} req/${d.rate_limit.interval ?? 's'}`);
      keyNote = bits.join(' · ');
    }
  } catch {
    /* non-fatal — account balance is the headline */
  }

  const funded = balance > 0;
  return meteredBucket({
    model_id: `openrouter-balance${ids.suffix}`,
    provider: 'openrouter',
    display_name: `OpenRouter · Credit balance${ids.account ? ` — ${ids.account}` : ''}`,
    window_label: 'credit balance',
    ...(ids.account !== undefined ? { account: ids.account } : {}),
    balance_usd: balance,
    // Funded pool = usable paid overflow; empty/free-tier pool is not.
    backup_enabled: funded,
    limit_label: freeTier ? 'free tier (no credits)' : 'prepaid · all models',
    notes:
      `$${balance.toFixed(2)} left of $${roundMoney(total).toFixed(2)} purchased` +
      ` · lifetime used $${roundMoney(used).toFixed(2)}` +
      (freeTier ? ' · free tier: 200 req/day' : '') +
      (keyNote ? ` · ${keyNote}` : ''),
  });
}
