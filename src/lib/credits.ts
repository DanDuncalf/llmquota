// =============================================================================
// Banked usage-limit resets
// =============================================================================
// Used by the UI card (mirrored by the Rust text renderer): merge resets across a card's
// buckets, dedupe by id, soonest-expiring first.
// =============================================================================

import type { NormalizedQuotaBucket, UsageResetCredit } from '../types/quota.js';

export function resetCreditsOf(buckets: NormalizedQuotaBucket[]): UsageResetCredit[] {
  const byId = new Map<string, UsageResetCredit>();
  for (const b of buckets) for (const c of b.reset_credits ?? []) byId.set(c.id, c);
  return [...byId.values()].sort((a, b) => {
    const at = a.expires_at ? Date.parse(a.expires_at) : Number.POSITIVE_INFINITY;
    const bt = b.expires_at ? Date.parse(b.expires_at) : Number.POSITIVE_INFINITY;
    return at - bt;
  });
}
