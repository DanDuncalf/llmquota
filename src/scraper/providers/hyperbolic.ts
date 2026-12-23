// =============================================================================
// Hyperbolic — prepaid credit balance
// =============================================================================
//   GET https://api.hyperbolic.xyz/billing/get_current_balance
//   Authorization: Bearer <HYPERBOLIC_API_KEY>
//   → { credits: <number> }
//
// The endpoint is what Hyperbolic's own dashboard and the Eliza/AgentKit plugins
// call, but it is not in a published API reference and the unit of `credits` is
// only community-attested (one open-source adapter treats 1000 credits as $10).
// So the number is reported verbatim as `balance_credits` — never converted to
// USD, same rule as ChatGPT's credits. A zero balance is an UNAVAILABLE row so an
// empty wallet cannot win next_pick on a meter-only account.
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

const BALANCE_URL = 'https://api.hyperbolic.xyz/billing/get_current_balance';
const MODEL_ID = 'hyperbolic-balance';

export interface HyperbolicScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
}

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'hyperbolic',
    display_name: 'Hyperbolic',
    window_label: 'Credits',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

export async function scrapeHyperbolic(deps: HyperbolicScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const accounts = keyedAccounts('HYPERBOLIC_API_KEY', env);
  if (accounts.length === 0) return [fail('set HYPERBOLIC_API_KEY (app.hyperbolic.xyz → Settings → API Key)')];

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
      const credits = strictNumber(data?.credits);
      if (credits === undefined) {
        out.push(fail('Hyperbolic response had no valid credits field (shape changed)', suffix, account));
      } else if (credits <= 0) {
        out.push(fail(`Hyperbolic balance is ${roundMoney(credits, 2)} credits — top up to use it as backup`, suffix, account));
      } else {
        out.push(
          meteredBucket({
            provider: 'hyperbolic',
            model_id: `${MODEL_ID}${suffix}`,
            display_name: 'Hyperbolic',
            window_label: 'Credits',
            ...(account !== undefined ? { account } : {}),
            balance_credits: credits,
            backup_enabled: true,
            limit_label: 'Prepaid credits',
            notes: `${roundMoney(credits, 2)} credits (units as reported by Hyperbolic, not converted to USD)`,
          }),
        );
      }
    } catch (err) {
      out.push(fail(describeHttpFailure('Hyperbolic', err), suffix, account));
    }
  }
  return out;
}
