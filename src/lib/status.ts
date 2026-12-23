// =============================================================================
// Shared bucket status vocabulary
// =============================================================================
// PRIORITY and the bucket status helpers are used by the scraper (enrichment),
// the lib availability rules, the server, the agent and the UI. They live here
// so nothing outside the scraper has to import from src/scraper/.
// =============================================================================

import type { NormalizedQuotaBucket, WasteRiskLevel } from '../types/quota.js';

/** Routing priority constants — exported so the UI can render them consistently. */
export const PRIORITY = {
  CRITICAL: 1,
  HIGH: 5,
  MODERATE: 10,
  LOW: 20,
  UNKNOWN_RESET: 50,
  METERED_FALLBACK: 99,
  EXHAUSTED: 999,
  INFO_ONLY: 1000,
} as const;

/** Single status vocabulary shared by the text report and the UI chip. */
export type BucketStatus = 'unavailable' | 'cooldown' | 'metered' | 'info' | WasteRiskLevel;

/** A cooled-down (exhausted or unavailable) bucket gets the canonical stamp. */
export function markCooledDown<T extends object>(
  bucket: T,
): T & { waste_risk: WasteRiskLevel; routing_priority: number; waste_score: number } {
  return {
    ...bucket,
    waste_risk: 'NONE',
    routing_priority: PRIORITY.EXHAUSTED,
    waste_score: 0,
  };
}

/** "Cooldown" = the exhausted routing state, but not a missing credential. */
export function isCooldown(
  b: Pick<NormalizedQuotaBucket, 'unavailable' | 'routing_priority'>,
): boolean {
  return !b.unavailable && b.routing_priority === PRIORITY.EXHAUSTED;
}

/** Map a bucket to its single status word (precedence: unavailable → info → cooldown → metered → risk). */
export function bucketStatus(b: NormalizedQuotaBucket): BucketStatus {
  if (b.unavailable) return 'unavailable';
  if (b.info_only) return 'info';
  if (isCooldown(b)) return 'cooldown';
  if (b.tier_type === 'metered') return 'metered';
  return b.waste_risk;
}

/** All-caps status word used by the plain-text surfaces. */
export function bucketStatusLabel(status: BucketStatus): string {
  return STATUS_LABEL[status];
}

const STATUS_LABEL: Record<BucketStatus, string> = {
  unavailable: 'UNAVAILABLE',
  cooldown: 'COOLDOWN',
  metered: 'METERED',
  info: 'INFO',
  CRITICAL: 'CRITICAL',
  HIGH: 'HIGH',
  MODERATE: 'MODERATE',
  LOW: 'LOW',
  NONE: 'NONE',
};

/** Why a row is unavailable: scraper reason, then the card note, then a fallback. */
export function unavailableReason(
  b: { unavailable_reason?: string | null; notes?: string | null },
  fallback = 'unavailable',
): string {
  return b.unavailable_reason ?? b.notes ?? fallback;
}

/**
 * Sort buckets by routing_priority ascending (1 = top), with waste_score as a
 * tie-breaker (higher waste score wins within the same priority bucket).
 */
export function sortByRoutingPriority(
  buckets: NormalizedQuotaBucket[],
): NormalizedQuotaBucket[] {
  return [...buckets].sort((a, b) => {
    if (a.routing_priority !== b.routing_priority) {
      return a.routing_priority - b.routing_priority;
    }
    return b.waste_score - a.waste_score;
  });
}

/**
 * Pick the single best bucket to route the next request to:
 *   - lowest routing_priority
 *   - skip EXHAUSTED (999)
 *   - skip metered unless nothing else is available
 *   - skip anything the caller's `isEligible` predicate rejects (the server
 *     requires >= MIN_FREE_PCT headroom in every cap kind, so a 0%-used 5h
 *     session behind an exhausted weekly cap is not a candidate)
 *
 * Returns undefined if no bucket qualifies.
 */
export function pickTopRecommendation(
  buckets: NormalizedQuotaBucket[],
  isEligible: (b: NormalizedQuotaBucket) => boolean = () => true,
): NormalizedQuotaBucket | undefined {
  const candidates = sortByRoutingPriority(buckets).filter(
    (b) => b.routing_priority < PRIORITY.EXHAUSTED && isEligible(b),
  );
  return candidates[0];
}
