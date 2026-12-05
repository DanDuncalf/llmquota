// =============================================================================
// Window classification + ordering
// =============================================================================
// The agent payload and the UI both need to know which bucket is the 5-hour
// session, which is the weekly cap, and which is metered. The card spec is
// authoritative; the heuristics are only for dynamic cards (e.g. one row per
// Gemini account) or orphan providers with no card.
// =============================================================================

import { WINDOW_KINDS, type WindowKind } from '../cards/vocab.js';

export type { WindowKind };

export interface WindowSpec {
  id: string;
  kind?: string;
  hours?: number;
}

export interface BucketSpec {
  windows: readonly WindowSpec[];
}

/** Loose enough for both `NormalizedQuotaBucket` and the agent's partial input. */
export interface ClassifiableBucket {
  model_id?: string;
  window_label?: string;
  display_name?: string;
  tier_type?: string;
  capacity?: { limit_window_hours?: number } | null;
}

export interface OrderableBucket extends ClassifiableBucket {
  capacity?: { used_pct?: number; limit_window_hours?: number } | null;
}

/** True for a pay-as-you-go row (tier_type 'metered'). */
export function isMetered(b: { tier_type?: string }): boolean {
  return b.tier_type === 'metered';
}

/** True for a plan-cap row (rolling/periodic, not metered). */
export function isPlanRow(b: { tier_type?: string }): boolean {
  return b.tier_type !== 'metered';
}

function declaredWindow(
  spec: BucketSpec | undefined,
  bucket: { model_id?: string },
): WindowSpec | undefined {
  return spec?.windows.find((w) => w.id === bucket.model_id);
}

export function classifyWindow(
  spec: BucketSpec | undefined,
  bucket: ClassifiableBucket,
): WindowKind {
  const declared = declaredWindow(spec, bucket)?.kind;
  if (declared && (WINDOW_KINDS as readonly string[]).includes(declared)) {
    return declared as WindowKind;
  }

  const label = `${bucket.window_label ?? ''} ${bucket.display_name ?? ''}`.toLowerCase();
  const hours = bucket.capacity?.limit_window_hours;
  const id = bucket.model_id ?? '';
  if (
    hours === 5 ||
    /(^|\D)5\s*-?\s*(h|hour)/.test(label) ||
    /-5h$/.test(id)
  ) {
    return 'five_hour';
  }
  if (hours === 168 || /weekly|7\s*-?\s*(d|day)/.test(label)) return 'weekly';
  if (isMetered(bucket)) return 'metered';
  return 'other';
}

export function isWeeklyWindow(
  spec: BucketSpec | undefined,
  bucket: ClassifiableBucket,
): boolean {
  return classifyWindow(spec, bucket) === 'weekly';
}

export interface SuppressibleBucket extends ClassifiableBucket {
  provider?: string;
  account?: string;
  unavailable?: boolean;
  capacity?: { used_pct?: number; limit_window_hours?: number } | null;
}

/**
 * Rows the card body deliberately hides: a 0%-used 5h session behind a fully
 * spent weekly cap says nothing (the weekly row already explains the cooldown),
 * so the card drops it. Shared with the summary/text counters so "Cooldown 3"
 * always matches the three red rows on screen.
 */
export function isSuppressedWindow(
  spec: BucketSpec | undefined,
  bucket: SuppressibleBucket,
  rows: SuppressibleBucket[],
): boolean {
  if (bucket.unavailable || classifyWindow(spec, bucket) !== 'five_hour') return false;
  if ((bucket.capacity?.used_pct ?? 0) > 0) return false;
  return rows.some(
    (other) =>
      (other.provider ?? '') === (bucket.provider ?? '') &&
      (other.account ?? '') === (bucket.account ?? '') &&
      classifyWindow(spec, other) === 'weekly' &&
      (other.capacity?.used_pct ?? 0) >= 100,
  );
}

function orderIndexOf(spec: BucketSpec | undefined, bucket: OrderableBucket): number {
  const index = spec?.windows.findIndex((w) => w.id === bucket.model_id) ?? -1;
  return index === -1 ? (spec?.windows.length ?? 0) : index;
}

function hoursOf(spec: BucketSpec | undefined, bucket: OrderableBucket): number {
  return (
    declaredWindow(spec, bucket)?.hours ??
    bucket.capacity?.limit_window_hours ??
    999
  );
}

/** Declared windows first (JSON order), then metered, then by window length. */
export function orderBuckets<T extends OrderableBucket>(
  spec: BucketSpec | undefined,
  buckets: T[],
): T[] {
  return [...buckets].sort((a, b) => {
    const oa = orderIndexOf(spec, a);
    const ob = orderIndexOf(spec, b);
    if (oa !== ob) return oa - ob;
    const am = isMetered(a) ? 1 : 0;
    const bm = isMetered(b) ? 1 : 0;
    if (am !== bm) return am - bm;
    const ah = hoursOf(spec, a);
    const bh = hoursOf(spec, b);
    if (ah !== bh) return ah - bh;
    return (b.capacity?.used_pct ?? 0) - (a.capacity?.used_pct ?? 0);
  });
}
