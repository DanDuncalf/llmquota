// =============================================================================
// Shared "next pick" + availability predicates for the API/agent surfaces
// =============================================================================
// The server (JSON summary), the text renderer and the agent layer all answer
// "which window should I route to next?". They must agree, so the selection and
// the "no usable window" test live here once.
// =============================================================================

import { pickTopRecommendation } from '../scraper/calculator.js';
import { nextPickEligible } from './availability.js';
import type { NormalizedQuotaBucket, Provider } from '../types/quota.js';
import type { BucketSpec } from './windows.js';

export function recommendedNext(
  buckets: NormalizedQuotaBucket[],
  specFor: (provider: Provider) => BucketSpec | undefined,
): NormalizedQuotaBucket | undefined {
  return pickTopRecommendation(buckets, nextPickEligible(specFor, buckets));
}

/** A provider with rows but no usable one at all (every bucket unavailable). */
export function isFullyUnavailable(rows: NormalizedQuotaBucket[]): boolean {
  return rows.length > 0 && rows.every((b) => b.unavailable);
}
