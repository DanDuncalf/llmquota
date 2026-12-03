// =============================================================================
// Card → bucket reconciliation
// =============================================================================
// The card spec declares which windows a card HAS. The scraper supplies the
// measurements. This module bridges the two so a card never silently loses a
// row when a provider stops reporting it:
//
//   card declares 2 windows, scraper returns 1  → the missing one is UNAVAILABLE
//   the missing window is marked `optional` (a plan-dependent cap) → omitted
//   card declares 0 windows (dynamic, e.g. one row per Google account) → as-is
//   scraper returned a provider-level placeholder (id not declared by the card,
//     e.g. claude-usage) → as-is; that bucket is the card explaining itself
//   scraper returned an unavailable *declared* window (e.g. a disabled backup
//     row) → still synthesize the other missing declared windows
//   no scraper registered for the card → every declared window UNAVAILABLE
//
// Never fabricates a number: synthesized buckets carry used_pct 0 + unavailable.
// =============================================================================

import { unavailableBucket } from './providers/base.js';
import type { RawBucket } from './providers/base.js';
import type { LoadedCard } from '../cards/registry.js';
import type { CardWindow } from '../cards/spec.js';

/** One declared window, rendered as UNAVAILABLE with a reason. */
export function bucketForWindow(
  card: LoadedCard,
  window: CardWindow,
  reason: string,
): RawBucket {
  return unavailableBucket({
    model_id: window.id,
    provider: card.id,
    display_name: `${card.label} · ${window.label}`,
    window_label: window.label,
    tier_type: window.tier,
    reason,
    limit_label: window.limit_label,
  });
}

/**
 * Every declared window as UNAVAILABLE. Cards that declare no windows get a
 * single placeholder row so the card still explains itself.
 */
export function synthesizeUnavailable(card: LoadedCard, reason: string): RawBucket[] {
  if (card.windows.length === 0) {
    return [
      unavailableBucket({
        model_id: `${card.id}-plan`,
        provider: card.id,
        display_name: card.label,
        window_label: card.label,
        tier_type: 'rolling_window',
        reason,
        limit_label: card.notes,
      }),
    ];
  }
  return card.windows.map((w) => bucketForWindow(card, w, reason));
}

/**
 * Add UNAVAILABLE rows for declared windows the scraper did not report.
 * Windows marked `optional` are skipped: their absence means this plan does
 * not have that cap, not that something failed.
 *
 * Skipped when the scraper returned a provider-level placeholder (an
 * unavailable bucket whose id is not one of the card's declared windows): a
 * single claude-usage / kimi-usage row has told the whole story, and adding a
 * row per declared window on top of it would just be noise. An unavailable
 * *declared* window (the disabled Claude/ChatGPT backup row) does not suppress
 * the other promised rows.
 */
export function reconcileCardWindows(
  card: LoadedCard,
  delivered: RawBucket[],
): RawBucket[] {
  if (card.windows.length === 0) return delivered;
  const declared = new Set(card.windows.map((w) => w.id));
  const explainedByPlaceholder = delivered.some(
    (b) => b.unavailable && !declared.has(b.model_id),
  );
  if (explainedByPlaceholder) return delivered;
  const seen = new Set(delivered.map((b) => b.model_id));
  // Optional windows describe a capability some plans have and some do not
  // (ChatGPT's 5h cap). Omitted by the provider = not on this plan, so hide it
  // rather than nagging with UNAVAILABLE on a card that is otherwise healthy.
  const missing = card.windows.filter((w) => !w.optional && !seen.has(w.id));
  return [
    ...delivered,
    ...missing.map((w) => bucketForWindow(card, w, 'not reported by provider')),
  ];
}
