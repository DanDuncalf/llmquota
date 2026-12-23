// =============================================================================
// DeepSeek scraper  (metered pay-as-you-go)
// =============================================================================
//   GET https://api.deepseek.com/user/balance
//   Authorization: Bearer <DEEPSEEK_API_KEY>
//
// Returns the prepaid balance. Emits a single 'metered' bucket; the calculator
// assigns priority 99 (paid fallback). On failure we emit an `unavailable`
// bucket rather than inventing a balance.
// =============================================================================

import type { RawBucket } from './base.js';
import {
  accountModelSuffix,
  failBuckets,
  httpJson,
  keyedAccounts,
  keyAccountName,
  meteredBucket,
  unavailableFactory,
  HttpError,
} from './base.js';

const ENDPOINT = process.env.DEEPSEEK_BALANCE_ENDPOINT ?? 'https://api.deepseek.com/user/balance';

interface DeepSeekBalanceResponse {
  is_available?: boolean;
  balance_infos?: Array<{
    currency: string;
    available_balance?: string;
    total_balance?: string;
    granted_balance?: string;
    topped_up_balance?: string;
  }>;
}

const UNAVAILABLE_SPEC = {
  model_id: 'deepseek-balance',
  provider: 'deepseek',
  display_name: 'DeepSeek',
  window_label: 'metered balance',
  tier_type: 'metered',
} as const;

const fail = failBuckets(UNAVAILABLE_SPEC);
const failOne = unavailableFactory(UNAVAILABLE_SPEC);

export async function scrapeDeepSeek(): Promise<RawBucket[]> {
  const accounts = keyedAccounts('DEEPSEEK_API_KEY');
  if (accounts.length === 0) return fail('no DEEPSEEK_API_KEY set');

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      out.push(await scrapeAccount(acct.key, { account, suffix }));
    } catch (err) {
      const reason =
        err instanceof HttpError && err.status === 401
          ? 'DeepSeek key rejected'
          : `DeepSeek balance fetch failed — ${(err as Error).message}`;
      console.warn('[deepseek]', reason);
      out.push(failOne(reason, { account }));
    }
  }
  return out;
}

async function scrapeAccount(
  apiKey: string,
  ids: { account?: string; suffix: string },
): Promise<RawBucket> {
  const data = await httpJson<DeepSeekBalanceResponse>(ENDPOINT, {
    headers: { Authorization: `Bearer ${apiKey}` },
  });

  const usd = data.balance_infos?.find((b) => b.currency === 'USD') ?? data.balance_infos?.[0];
  if (!usd) throw new Error('DeepSeek returned no balance info');

  const balance = parseFloat(usd.available_balance ?? usd.total_balance ?? usd.topped_up_balance ?? '');
  const safe = Number.isFinite(balance) ? balance : 0;
  const cny = data.balance_infos?.find((b) => b.currency === 'CNY');
  const cnyVal = cny ? parseFloat(cny.available_balance ?? cny.total_balance ?? '') : NaN;

  return meteredBucket({
    model_id: `deepseek-balance${ids.suffix}`,
    provider: 'deepseek',
    display_name: `DeepSeek · Metered balance${ids.account ? ` — ${ids.account}` : ''}`,
    window_label: 'metered balance',
    ...(ids.account !== undefined ? { account: ids.account } : {}),
    balance_usd: safe,
    limit_label: 'Pay-as-you-go · prepaid',
    notes:
      `$${safe.toFixed(2)} ${usd.currency} available` +
      (Number.isFinite(cnyVal) ? ` · ¥${cnyVal.toFixed(2)}` : '') +
      (data.is_available === false ? ' (account flagged unavailable)' : ''),
  });
}
