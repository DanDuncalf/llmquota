// =============================================================================
// Billing / renewal dates — shared by the UI, the text renderer and the agent
// =============================================================================
// Two sources, one resolver:
//
//   1. A scraper that can read the provider's billing API attaches
//      `renewal: { at, cycle, auto_renew, source: 'provider_api' }` to a bucket.
//      This is an exact date and always wins.
//   2. Every other card may declare `billing: { cycle, date }` in its JSON.
//      `date` is any known charge date (past or future); the NEXT one is
//      computed from `cycle`, so it never goes stale.
//
// Nothing here derives a cadence: monthly/annual/weekly comes from the provider
// or from the card author, never from a guess. Keep this module dependency-free
// (no zod, no React) so the browser and the server can both use it.
// =============================================================================

import type { QuotaRenewal } from '../types/quota.js';
import { BILLING_DATE_PATTERN } from './vocab.js';
import type { BillingCycle } from './vocab.js';

/** A card's declared billing schedule (config/cards/<id>.json → `billing`). */
export interface CardBilling {
  cycle: BillingCycle;
  /** YYYY-MM-DD — any known charge date; the next one is computed. */
  date: string;
  /** Free-form caption, e.g. "Max 5x · $100/mo". */
  note?: string;
}

export type ResolvedRenewal = Omit<QuotaRenewal, 'source'> & {
  source: 'provider_api' | 'derived' | 'declared';
};

/** Anything carrying a scraper-reported renewal (a bucket, in practice). */
export interface RenewalCarrier {
  renewal?: QuotaRenewal;
}

function daysInMonth(year: number, monthIndex: number): number {
  return new Date(year, monthIndex + 1, 0).getDate();
}

/** Add whole months, clamping the day to the target month (Jan 31 → Feb 28). */
function addMonths(base: Date, months: number): Date {
  const target = new Date(base.getFullYear(), base.getMonth() + months, 1);
  const day = Math.min(base.getDate(), daysInMonth(target.getFullYear(), target.getMonth()));
  return new Date(target.getFullYear(), target.getMonth(), day);
}

/**
 * Next charge date on or after today, computed from a known charge date.
 * Returns null for an unparseable / impossible date ("2026-02-31").
 *
 * Local-time dates are intentional: a billing day is a calendar day on this
 * machine, not a UTC instant.
 */
export function nextRenewal(
  cycle: BillingCycle,
  date: string,
  now: Date = new Date(),
): Date | null {
  const m = BILLING_DATE_PATTERN.exec(date.trim());
  if (!m) return null;
  // The shared pattern has no capture groups, so pull the fields out of the
  // full match instead of reading m[1..3].
  const [year, month, day] = m[0].split('-').map(Number);
  if (month < 1 || month > 12 || day < 1 || day > 31) return null;

  const anchor = new Date(year, month - 1, day);
  // Reject rolled-over dates like 2026-02-31 (which JS turns into Mar 3).
  if (
    anchor.getFullYear() !== year ||
    anchor.getMonth() !== month - 1 ||
    anchor.getDate() !== day
  ) {
    return null;
  }

  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (anchor.getTime() >= today.getTime()) return anchor;

  if (cycle === 'weekly') {
    const weeks = Math.ceil((today.getTime() - anchor.getTime()) / (7 * 86_400_000));
    return new Date(year, month - 1, day + weeks * 7);
  }

  const step = cycle === 'annual' ? 12 : 1;
  let candidate = anchor;
  // Anchors are real dates, so this settles within a few dozen iterations.
  for (let k = 1; candidate.getTime() < today.getTime() && k <= 1_200; k++) {
    candidate = addMonths(anchor, k * step);
  }
  return candidate.getTime() >= today.getTime() ? candidate : null;
}

/**
 * Pick the renewal to show for one card:
 *   provider-reported exact date  →  card-declared schedule  →  nothing.
 * Derived renewals are used only when no exact/declared date exists.
 */
export function resolveRenewal(
  buckets: readonly RenewalCarrier[],
  billing?: CardBilling | null,
  now: Date = new Date(),
): ResolvedRenewal | null {
  const reported = buckets
    .map((b) => b.renewal)
    .filter((r): r is QuotaRenewal => Boolean(r?.at) && !Number.isNaN(Date.parse(r!.at)));

  // An exact provider date always wins.
  const exact = reported.find((r) => r.source === 'provider_api');
  if (exact) return { ...exact, source: 'provider_api' };

  // A date you entered on the card beats an estimate.
  if (billing) {
    const next = nextRenewal(billing.cycle, billing.date, now);
    if (next) {
      return {
        at: next.toISOString(),
        cycle: billing.cycle,
        ...(billing.note ? { note: billing.note } : {}),
        source: 'declared',
      };
    }
  }

  const estimated = reported[0];
  return estimated ? { ...estimated, source: estimated.source ?? 'derived' } : null;
}
