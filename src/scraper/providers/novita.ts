// =============================================================================
// Novita AI — prepaid credit balance
// =============================================================================
//   GET https://api.novita.ai/openapi/v1/billing/balance/detail
//   Authorization: Bearer <NOVITA_API_KEY>
//   → { availableBalance, cashBalance, creditLimit, pendingCharges, outstandingInvoices }
//
// Every amount is an integer STRING in 1/10000 USD (Novita docs: "10000 = $1.00").
// `availableBalance` is what a request can spend (cash top-ups plus the credit
// limit), so it is the balance row. A zero or negative balance is emitted as an
// UNAVAILABLE row, not a $0 metered row: a meter-only account's non-unavailable
// metered row is next-pick eligible, and an empty wallet must not win that.
// Reasons never interpolate err.message or the upstream body.
// =============================================================================

import {
  accountModelSuffix,
  httpJsonMeta,
  keyAccountName,
  keyedAccounts,
  meteredBucket,
  roundMoney,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';

const BALANCE_URL = 'https://api.novita.ai/openapi/v1/billing/balance/detail';
const MODEL_ID = 'novita-balance';

export interface NovitaScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
}

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'novita',
    display_name: 'Novita AI',
    window_label: 'Balance',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

/** 1/10000 USD string -> USD, or undefined when absent or not a finite number. */
function usd(raw: unknown): number | undefined {
  const n = strictNumber(raw);
  return n === undefined ? undefined : roundMoney(n / 10_000);
}

export async function scrapeNovita(deps: NovitaScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const accounts = keyedAccounts('NOVITA_API_KEY', env);
  if (accounts.length === 0) return [fail('set NOVITA_API_KEY (novita.ai console → API Keys)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      const { data } = await fetchJson<Record<string, unknown>>(BALANCE_URL, {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
      });
      const available = usd(data?.availableBalance);
      if (available === undefined) {
        out.push(fail('Novita response had no valid availableBalance (shape changed)', suffix, account));
      } else if (available <= 0) {
        out.push(fail(`Novita balance is $${available.toFixed(2)} — top up to use it as backup`, suffix, account));
      } else {
        const cash = usd(data.cashBalance);
        const credit = usd(data.creditLimit);
        out.push(
          meteredBucket({
            provider: 'novita',
            model_id: `${MODEL_ID}${suffix}`,
            display_name: 'Novita AI',
            window_label: 'Balance',
            ...(account !== undefined ? { account } : {}),
            balance_usd: available,
            backup_enabled: true,
            limit_label: 'Prepaid credits',
            notes:
              cash !== undefined && credit !== undefined
                ? `$${available.toFixed(2)} available ($${cash.toFixed(2)} cash + $${credit.toFixed(2)} credit limit)`
                : `$${available.toFixed(2)} available`,
          }),
        );
      }
    } catch (err) {
      out.push(fail(describeHttpFailure('Novita', err), suffix, account));
    }
  }
  return out;
}
