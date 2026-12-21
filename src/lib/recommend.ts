// =============================================================================
// Shared "next pick" + availability predicates for the API/agent surfaces
// =============================================================================
// The server (JSON summary), the text renderer and the agent layer all answer
// "which window should I route to next?". They must agree, so the selection and
// the "no usable window" test live here once.
// =============================================================================

import { pickTopRecommendation } from './status.js';
import { nextPickEligible } from './availability.js';
import type { NormalizedQuotaBucket, Provider } from '../types/quota.js';
import type { BucketSpec } from './windows.js';

export function recommendedNext(
  buckets: NormalizedQuotaBucket[],
  specFor: (provider: Provider) => BucketSpec | undefined,
): NormalizedQuotaBucket | undefined {
  return pickTopRecommendation(buckets, nextPickEligible(specFor, buckets));
}

/** Identity key for one quota row: provider + account + window id. */
export function bucketKey(b: {
  provider?: string;
  account?: string;
  model_id?: string;
}): string {
  return `${b.provider ?? ''}\u0000${b.account ?? ''}\u0000${b.model_id ?? ''}`;
}

/** True when `b` is the dashboard's next-pick bucket. */
export function isNextPick(
  b: { provider?: string; account?: string; model_id?: string },
  top: { provider?: string; account?: string; model_id?: string } | null | undefined,
): boolean {
  return Boolean(top) && bucketKey(b) === bucketKey(top!);
}

/** A provider with rows but no usable one at all (every bucket unavailable). */
export function isFullyUnavailable(rows: NormalizedQuotaBucket[]): boolean {
  return rows.length > 0 && rows.every((b) => b.unavailable);
}
