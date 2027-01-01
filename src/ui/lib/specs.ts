// =============================================================================
// Card spec helpers (client side)
// =============================================================================
// The dashboard renders from card specs received over HTTP. Anything a card
// does not declare still renders — via these fallbacks — so a bucket whose
// provider has no card (or a card whose window was added later) never breaks
// the page.
// =============================================================================

import type { CardSpec, CardWindow, WindowDisplay } from '../../cards/spec.js';
import type { NormalizedQuotaBucket } from '../../types/quota.js';
import { classifyWindow, windowFor as sharedWindowFor, windowHours, windowLabel } from '../../lib/windows.js';
import type { LoadedCard } from './api.js';

export interface CardLike extends CardSpec {
  source?: 'shipped' | 'user';
}

/** Generic spec for buckets whose provider has no card file. */
export function fallbackSpec(provider: string): CardLike {
  return {
    id: provider,
    label: provider,
    palette: 'zinc',
    order: 10_000,
    aliases: [],
    shown: true,
    windows: [],
    usage: {},
  };
}

export function specMap(cards?: LoadedCard[] | CardLike[]): Map<string, CardLike> {
  const map = new Map<string, CardLike>();
  for (const card of cards ?? []) map.set(card.id, card);
  return map;
}

export function specFor(map: Map<string, CardLike>, provider: string): CardLike {
  return map.get(provider) ?? fallbackSpec(provider);
}

/** The declared window a bucket belongs to, if any. */
export function windowFor(spec: CardLike, bucket: NormalizedQuotaBucket): CardWindow | undefined {
  return sharedWindowFor(spec, bucket);
}

/**
 * Display primitive for a row: declared by the window, else inferred from the
 * tier (metered rows show money, everything else shows a percentage bar).
 */
export function displayOf(spec: CardLike, bucket: NormalizedQuotaBucket): WindowDisplay {
  return windowFor(spec, bucket)?.display ?? (bucket.tier_type === 'metered' ? 'currency' : 'percent');
}

/** Row label: declared window label wins, then the scraper's own label. */
/**
 * Whether a window shows as a dial in the Dials style: a percent window with a
 * reading. Balances, notes, informational and unavailable windows keep their rows.
 */
export function isDialWindow(spec: CardLike, bucket: NormalizedQuotaBucket): boolean {
  return !bucket.info_only && !bucket.unavailable && displayOf(spec, bucket) === 'percent';
}

/** Items in order, with each run of consecutive `isDial` items gathered into one array. */
export function groupDialRuns<T>(items: readonly T[], isDial: (item: T) => boolean): (T | T[])[] {
  const out: (T | T[])[] = [];
  for (const item of items) {
    const last = out[out.length - 1];
    if (!isDial(item)) out.push(item);
    else if (Array.isArray(last)) last.push(item);
    else out.push([item]);
  }
  return out;
}

export function labelOf(spec: CardLike, bucket: NormalizedQuotaBucket): string {
  return windowLabel(spec, bucket) || bucket.model_id;
}

/** "deepinfra.com" for a console URL; empty string when the card has none. */
export function hostOf(url: string | undefined): string {
  if (!url) return '';
  try {
    return new URL(url).host.replace(/^www\./, '');
  } catch {
    return url;
  }
}

/**
 * Hover explanation for one quota window: what the row actually measures and
 * how it refills. Provider-specific specifics live in the card's label and
 * caption; this is the generic semantics of the window kind.
 */
export function describeWindow(spec: CardLike, bucket: NormalizedQuotaBucket): string {
  if (bucket.info_only) return 'Informational status — not quota capacity and not used for routing.';
  switch (classifyWindow(spec, bucket)) {
    case 'five_hour':
      return 'Rolling session allowance: the clock starts with your first request and the full allowance returns when the session expires. Unused capacity does not carry over.';
    case 'weekly':
      return 'Seven-day cap on total plan usage. It refills when the week rolls over — using less early does not start a new window.';
    case 'monthly':
      return 'Monthly cap on total plan usage. It refills at the start of the next billing period — using less early does not start a new window.';
    case 'metered':
      return 'Pay-as-you-go balance used only after the plan\'s included quota is spent. It drains with usage and does not refill on a timer.';
    default: {
      const hours = windowHours(spec, bucket);
      return hours
        ? `Rolling ${hours}-hour allowance: resets ${hours} hours after the window starts; unused capacity does not carry over.`
        : 'Quota window reported by the provider; the card does not declare its length.';
    }
  }
}

/** The bucket that should headline this card. */
export function leadBucket(
  spec: CardLike,
  buckets: NormalizedQuotaBucket[],
): NormalizedQuotaBucket | undefined {
  const routable = buckets.filter((b) => !b.unavailable);
  const base = routable.length > 0 ? routable : buckets;
  // Plan windows headline a plan card: a metered backup row has a lower priority
  // number than a cooled-down plan (99 vs 999) but is not the card's plan status.
  const plan = base.filter((b) => b.tier_type !== 'metered');
  const pool = plan.length > 0 ? plan : base;
  return [...pool].sort((a, b) => a.routing_priority - b.routing_priority)[0];
}
