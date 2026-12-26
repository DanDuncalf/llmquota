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
  label?: string;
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
  provider?: string;
  capacity?: { used_pct?: number; limit_window_hours?: number } | null;
}

/** True for a pay-as-you-go row (tier_type 'metered'). */
export function isMetered(b: { tier_type?: string }): boolean {
  return b.tier_type === 'metered';
}

/** True for a plan-cap row (rolling/periodic, not metered or informational). */
export function isPlanRow(b: { tier_type?: string; info_only?: boolean }): boolean {
  return !b.info_only && b.tier_type !== 'metered';
}

/** The declared window a bucket belongs to, if any. */
export function windowFor<T extends { id: string }>(
  spec: { windows: readonly T[] } | undefined,
  bucket: { model_id?: string },
): T | undefined {
  return spec?.windows.find((w) => w.id === bucket.model_id);
}

/** Row label: declared window label wins, then the scraper's own label. */
export function windowLabel(
  spec: BucketSpec | undefined,
  bucket: { model_id?: string; window_label?: string; display_name?: string },
): string {
  return (
    windowFor(spec, bucket)?.label ??
    bucket.window_label ??
    bucket.display_name ??
    bucket.model_id ??
    ''
  );
}

/** Window length in hours: declared on the card first, then the reported capacity. */
export function windowHours(
  spec: BucketSpec | undefined,
  bucket: { model_id?: string; capacity?: { limit_window_hours?: number } | null },
): number | undefined {
  return windowFor(spec, bucket)?.hours ?? bucket.capacity?.limit_window_hours;
}

/** Ids of hidden cards (`shown: false`): templates, never capacity. */
export function hiddenProviderIds(
  cards: readonly { id: string; shown?: boolean }[],
): Set<string> {
  return new Set(cards.filter((c) => c.shown === false).map((c) => c.id));
}

export function classifyWindow(
  spec: BucketSpec | undefined,
  bucket: ClassifiableBucket,
): WindowKind {
  const declared = windowFor(spec, bucket)?.kind;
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

/** Rows a card renders and the counters count: suppressed rows removed. */
export function visibleRows<T extends SuppressibleBucket>(
  rows: T[],
  specFor: (provider: string) => BucketSpec | undefined,
  context: T[] = rows,
): T[] {
  return rows.filter(
    (b) => !isSuppressedWindow(specFor(b.provider ?? ''), b, context),
  );
}

function orderIndexOf(spec: BucketSpec | undefined, bucket: OrderableBucket): number {
  const index = spec?.windows.findIndex((w) => w.id === bucket.model_id) ?? -1;
  return index === -1 ? (spec?.windows.length ?? 0) : index;
}

function hoursOf(spec: BucketSpec | undefined, bucket: OrderableBucket): number {
  return windowHours(spec, bucket) ?? 999;
}

/** Dynamic Antigravity rows: Gemini pool rows first, Claude/3p pool rows last. */
export function poolOrderRank(b: {
  provider?: string;
  window_label?: string;
  display_name?: string;
}): number {
  if (b.provider !== 'gemini') return 0;
  const label = `${b.window_label ?? ''} ${b.display_name ?? ''}`.toLowerCase();
  return label.includes('claude') || label.includes('gpt') ? 1 : 0;
}

/** Declared windows first (JSON order), then metered, then pool group, then window length. */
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
    const pr = poolOrderRank(a) - poolOrderRank(b);
    if (pr !== 0) return pr;
    const ah = hoursOf(spec, a);
    const bh = hoursOf(spec, b);
    if (ah !== bh) return ah - bh;
    return (b.capacity?.used_pct ?? 0) - (a.capacity?.used_pct ?? 0);
  });
}
