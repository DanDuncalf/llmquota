// =============================================================================
// "Most underutilized" ranking — burn vs. the window clock
// =============================================================================
// Raw used% alone punishes a weekly cap that is almost over: 35% used with half
// the week gone is more wasteful (capacity will expire unused) than 20% used
// with 3% gone. The gap is `elapsed% - used%` on the card's highest-level plan
// window (longest duration, e.g. weekly over 5h, monthly over weekly).
//
// Ordering: usable plan cards first (largest positive gap = most underutilized),
// then metered cards and cards whose highest-level bar is exhausted, then
// unavailable cards. Shared by the dashboard card sort and the CLI sort.
// =============================================================================

import { MIN_FREE_PCT } from './availability.js';
import { PRIORITY } from './status.js';

/** Used% at/above this counts as an exhausted bar (matches the risk calculator). */
const EXHAUSTED_PCT = 99;

export type UtilizationTier = 'plan' | 'metered' | 'exhausted' | 'unavailable';

export interface UtilizationWindow {
  /** Window length in hours; picks the highest-level bar and computes elapsed%. */
  hours?: number | null;
  metered?: boolean;
  unavailable?: boolean;
  usedPct?: number | null;
  /** Percent of the window already elapsed; null when duration is unknown. */
  elapsedPct?: number | null;
  /** Prepaid/credit balance for metered cards (higher balance first). */
  balanceUsd?: number | null;
  /** Account-level gate marks blocked plan windows EXHAUSTED (999). */
  routingPriority?: number;
  /** Seconds to reset; null/absent when unknown. */
  resetInSeconds?: number | null;
  /** Reset clock is a placeholder (`reset_unknown`): never an expiring candidate. */
  resetUnknown?: boolean;
  /** Informational row (counts/spend), neither plan nor metered capacity. */
  infoOnly?: boolean;
}

export interface UtilizationRank {
  tier: UtilizationTier;
  /** Plan/exhausted: elapsed% - used% (higher = more underutilized). Metered: balance. */
  score: number;
}

/** Percent of a window elapsed given its length and seconds left before reset. */
export function elapsedPctOf(
  hours: number | null | undefined,
  resetInSeconds: number,
): number | null {
  if (!hours || hours <= 0 || !Number.isFinite(hours)) return null;
  const elapsed = 1 - resetInSeconds / (hours * 3600);
  return Math.max(0, Math.min(100, elapsed * 100));
}

function windowScore(w: UtilizationWindow): number {
  const used = w.usedPct ?? 0;
  if (typeof w.elapsedPct === 'number' && Number.isFinite(w.elapsedPct)) {
    return w.elapsedPct - used;
  }
  // No window clock (dynamic/unreported duration): fall back to raw free %.
  return 100 - used;
}

function highestLevelWindows(windows: UtilizationWindow[]): UtilizationWindow[] {
  const hours = windows.map((w) => (typeof w.hours === 'number' && w.hours > 0 ? w.hours : 0));
  const maxHours = Math.max(...hours);
  return maxHours > 0 ? windows.filter((_, i) => hours[i] === maxHours) : windows;
}

function planWindows(windows: UtilizationWindow[]): {
  top: UtilizationWindow[];
  open: UtilizationWindow[];
} {
  const plans = windows.filter(
    (w) =>
      !w.metered &&
      !w.unavailable &&
      typeof w.usedPct === 'number' &&
      Number.isFinite(w.usedPct),
  );
  const top = highestLevelWindows(plans);
  const open = top.filter(
    (w) =>
      (w.usedPct ?? 0) < EXHAUSTED_PCT &&
      (w.routingPriority ?? 0) < PRIORITY.EXHAUSTED,
  );
  return { top, open };
}

function meteredScore(windows: UtilizationWindow[]): number | null {
  const metered = windows.filter((w) => w.metered && !w.unavailable);
  if (metered.length === 0) return null;
  const balances = metered.map((w) =>
    typeof w.balanceUsd === 'number' && Number.isFinite(w.balanceUsd) ? w.balanceUsd : -1,
  );
  return Math.max(...balances);
}

/** Rank one card/account's rows for the most-underutilized order. */
export function rankUtilization(windows: UtilizationWindow[]): UtilizationRank {
  const { top, open } = planWindows(windows);
  if (open.length > 0) {
    return { tier: 'plan', score: Math.max(...open.map(windowScore)) };
  }
  if (top.length > 0) {
    return { tier: 'exhausted', score: Math.max(...top.map(windowScore)) };
  }

  const balance = meteredScore(windows);
  if (balance !== null) return { tier: 'metered', score: balance };
  return { tier: 'unavailable', score: 0 };
}

const TIER_ORDER: Record<UtilizationTier, number> = {
  plan: 0,
  metered: 1,
  exhausted: 2,
  unavailable: 3,
};

/** Ascending comparator: most underutilized plan first, unavailable last. */
export function compareUtilization(a: UtilizationRank, b: UtilizationRank): number {
  const ta = TIER_ORDER[a.tier];
  const tb = TIER_ORDER[b.tier];
  if (ta !== tb) return ta - tb;
  if (a.score !== b.score) return b.score - a.score;
  return 0;
}

// -----------------------------------------------------------------------------
// Most available plan capacity
// -----------------------------------------------------------------------------
// Plan quotas are reported as percentages, not token counts, so the honest
// comparable metric is the remaining % of the highest-level plan window (the
// total budget for the period). Token caps are not exposed by any provider
// here; inventing a token number would fabricate data. Meter-only cards are
// ranked by balance after usable plans; exhausted/unavailable cards go last.

export type AvailabilityTier = 'plan' | 'metered' | 'unavailable';

export interface AvailabilityRank {
  tier: AvailabilityTier;
  /** Plan: free %; metered: balance (higher = more available). */
  score: number;
}

export function rankAvailability(windows: UtilizationWindow[]): AvailabilityRank {
  const { open } = planWindows(windows);
  if (open.length > 0) {
    return {
      tier: 'plan',
      score: Math.max(...open.map((w) => 100 - (w.usedPct ?? 0))),
    };
  }
  const balance = meteredScore(windows);
  if (balance !== null) return { tier: 'metered', score: balance };
  return { tier: 'unavailable', score: 0 };
}

const AVAILABILITY_TIER_ORDER: Record<AvailabilityTier, number> = {
  plan: 0,
  metered: 1,
  unavailable: 2,
};

/** Ascending comparator: most free plan capacity first, then metered, then unavailable. */
export function compareAvailability(a: AvailabilityRank, b: AvailabilityRank): number {
  const ta = AVAILABILITY_TIER_ORDER[a.tier];
  const tb = AVAILABILITY_TIER_ORDER[b.tier];
  if (ta !== tb) return ta - tb;
  if (a.score !== b.score) return b.score - a.score;
  return 0;
}

// -----------------------------------------------------------------------------
// "Use it or lose it" — window clock nearly spent while real headroom remains
// -----------------------------------------------------------------------------
// Score = elapsed% of a window's OWN clock (equivalently: least fraction of its
// time left), so a weekly bar with 6% of the week left outranks a 5h bar with
// 80% of its block left regardless of absolute countdowns. A window is only a
// candidate with >= MIN_FREE_PCT still free ("unless almost nothing is left").
// ALL usable plan windows on the card compete; gate-blocked (999), exhausted
// (>=99%), metered, info_only, unavailable, reset_unknown and unknown-duration
// rows never do. Ties between candidate rows: more free %, then shorter
// countdown. compareExpiring breaks equal card scores on remainingPct too.
// Tiers: plan > metered (balance) > exhausted (max remaining %, incl. low
// headroom/unknown-reset/gated plan rows) > unavailable (incl. info_only-only).

export interface ExpiringRank {
  tier: UtilizationTier;
  /** plan: window clock elapsed %; metered: balance; exhausted: remaining %. */
  score: number;
  /** Free % of the scoring row (plan/exhausted); 0 otherwise. */
  remainingPct: number;
}

const finite = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n);

export function rankExpiring(windows: UtilizationWindow[]): ExpiringRank {
  const plans = windows.filter(
    (w) => !w.metered && !w.infoOnly && !w.unavailable && finite(w.usedPct),
  );
  let best: { el: number; free: number; reset: number } | null = null;
  for (const w of plans) {
    const used = w.usedPct as number;
    if (
      used >= EXHAUSTED_PCT ||
      (w.routingPriority ?? 0) >= PRIORITY.EXHAUSTED ||
      w.resetUnknown === true ||
      !finite(w.resetInSeconds) ||
      w.resetInSeconds < 0 ||
      100 - used < MIN_FREE_PCT
    ) {
      continue;
    }
    const el = elapsedPctOf(w.hours, w.resetInSeconds);
    if (el === null) continue;
    const c = { el, free: 100 - used, reset: w.resetInSeconds };
    if (
      !best ||
      c.el > best.el ||
      (c.el === best.el && (c.free > best.free || (c.free === best.free && c.reset < best.reset)))
    ) {
      best = c;
    }
  }
  if (best) return { tier: 'plan', score: best.el, remainingPct: best.free };
  const balance = meteredScore(windows.filter((w) => !w.infoOnly));
  if (balance !== null) return { tier: 'metered', score: balance, remainingPct: 0 };
  if (plans.length > 0) {
    const free = Math.max(...plans.map((w) => Math.max(0, 100 - (w.usedPct as number))));
    return { tier: 'exhausted', score: free, remainingPct: free };
  }
  return { tier: 'unavailable', score: 0, remainingPct: 0 };
}

/** Ascending comparator: least window time left with headroom first. */
export function compareExpiring(a: ExpiringRank, b: ExpiringRank): number {
  const ta = TIER_ORDER[a.tier];
  const tb = TIER_ORDER[b.tier];
  if (ta !== tb) return ta - tb;
  if (a.score !== b.score) return b.score - a.score;
  if (a.remainingPct !== b.remainingPct) return b.remainingPct - a.remainingPct;
  return 0;
}
