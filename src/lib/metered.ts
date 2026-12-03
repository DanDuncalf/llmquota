// =============================================================================
// Metered-balance selection
// =============================================================================
// A metered bucket can carry a USD balance, a credit-unit balance, a spend
// amount, or a combination. The UI card, the text report and the agent CLI all
// ask the same question — "what is the one headline number?" — so the
// precedence lives here once: balance > credits > spend.
// =============================================================================

import type { NormalizedQuotaBucket } from '../types/quota.js';

export type MeteredHeadlineKind = 'balance' | 'credits' | 'spend' | 'none';

export interface MeteredHeadline {
  kind: MeteredHeadlineKind;
  /** USD for balance/spend, raw credits for credits. */
  value: number | null;
  unit: 'usd' | 'credits' | null;
}

export interface MeteredSummary {
  balanceUsd: number | null;
  credits: number | null;
  spendUsd: number | null;
  spendPeriod: string | null;
  limitLabel: string | null;
  /** The single value a one-line surface should show. */
  headline: MeteredHeadline;
}

function num(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? v : null;
}

/** Precedence for the one headline number: balance > credits > spend. */
export function meteredHeadline(input: {
  balanceUsd?: number | null;
  credits?: number | null;
  spendUsd?: number | null;
}): MeteredHeadline {
  const balance = num(input.balanceUsd);
  if (balance !== null) return { kind: 'balance', value: balance, unit: 'usd' };
  const credits = num(input.credits);
  if (credits !== null) return { kind: 'credits', value: credits, unit: 'credits' };
  const spend = num(input.spendUsd);
  if (spend !== null) return { kind: 'spend', value: spend, unit: 'usd' };
  return { kind: 'none', value: null, unit: null };
}

export function summarizeMetered(
  capacity: NormalizedQuotaBucket['capacity'],
): MeteredSummary {
  const balanceUsd = num(capacity.balance_usd);
  const credits = num(capacity.balance_credits);
  const spendUsd = num(capacity.spend_usd);
  return {
    balanceUsd,
    credits,
    spendUsd,
    spendPeriod: capacity.spend_period_label ?? null,
    limitLabel: capacity.limit_label ?? null,
    headline: meteredHeadline({ balanceUsd, credits, spendUsd }),
  };
}
