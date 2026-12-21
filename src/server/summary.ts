// =============================================================================
// Shared dashboard summary derivation
// =============================================================================
// The JSON summary (GET /api/quota-state) and the plain-text report must count
// the same rows and providers. Both call summarizeState() so hidden cards,
// suppressed rows, availability and "next pick" cannot drift apart.
// =============================================================================

import { findCard, loadRegistry, sortProviders } from '../cards/registry.js';
import { providerAvailability } from '../lib/availability.js';
import { isFullyUnavailable, recommendedNext } from '../lib/recommend.js';
import { isCooldown } from '../lib/status.js';
import { isCriticalRow, isHighRow, isUsableMeteredRow } from '../lib/summary.js';
import { hiddenProviderIds, visibleRows } from '../lib/windows.js';
import type {
  NormalizedQuotaBucket,
  Provider,
  QuotaStateFile,
  StatusGroup,
} from '../types/quota.js';

export interface QuotaSummary {
  hidden: Set<string>;
  /** Hidden-card-filtered rows before suppressed-row removal (server total_buckets). */
  visibleBuckets: NormalizedQuotaBucket[];
  /** Rows shown on cards and counted by the panels, footer and text report. */
  countedBuckets: NormalizedQuotaBucket[];
  providers: Provider[];
  available: StatusGroup;
  backup: StatusGroup;
  critical: StatusGroup;
  high: StatusGroup;
  exhausted: StatusGroup;
  unavailable: StatusGroup;
  metered: StatusGroup;
  meteredFallback: boolean;
  topRecommendation?: NormalizedQuotaBucket;
}

function group(
  buckets: NormalizedQuotaBucket[],
  pred: (b: NormalizedQuotaBucket) => boolean,
): StatusGroup {
  const providers = new Set<Provider>();
  let count = 0;
  for (const b of buckets) {
    if (!pred(b)) continue;
    count += 1;
    providers.add(b.provider);
  }
  return { count, providers: sortProviders(providers) };
}

export function summarizeState(state: QuotaStateFile): QuotaSummary {
  const cards = loadRegistry().cards;
  const hidden = hiddenProviderIds(cards);
  const specFor = (provider: Provider) => findCard(provider);

  // Hidden cards are templates, not capacity: exclude them (and any stale
  // buckets they left in the snapshot) from every summary number.
  const visibleBuckets = state.buckets.filter((b) => !hidden.has(b.provider));
  // The card body suppresses a 0%-used 5h row whose weekly cap is already
  // spent; count the same rows so panel counts match the screen.
  const countedBuckets = visibleRows(visibleBuckets, specFor, state.buckets);
  const models = (state.provider_models ?? []).filter((m) => !hidden.has(m.provider));

  const providers = sortProviders([
    ...cards.filter((c) => c.shown).map((c) => c.id),
    ...visibleBuckets.map((b) => b.provider),
    ...models.map((m) => m.provider),
  ]);

  // UNAVAILABLE is a routing signal: a provider with any usable window is not
  // unavailable just because one declared row is dead.
  const fullyUnavailable = providers.filter((p) =>
    isFullyUnavailable(visibleBuckets.filter((b) => b.provider === p)),
  );

  const available: Provider[] = [];
  const backup: Provider[] = [];
  for (const provider of providers) {
    const status = providerAvailability(
      specFor(provider),
      visibleBuckets.filter((b) => b.provider === provider),
    );
    if (status === 'available' || status === 'backup') available.push(provider);
    if (status === 'backup') backup.push(provider);
  }

  return {
    hidden,
    visibleBuckets,
    countedBuckets,
    providers,
    available: { count: available.length, providers: available },
    backup: { count: backup.length, providers: backup },
    critical: group(countedBuckets, isCriticalRow),
    high: group(countedBuckets, isHighRow),
    exhausted: group(countedBuckets, isCooldown),
    unavailable: {
      count: countedBuckets.filter(
        (b) => b.unavailable && fullyUnavailable.includes(b.provider),
      ).length,
      providers: fullyUnavailable,
    },
    metered: group(countedBuckets, isUsableMeteredRow),
    meteredFallback: countedBuckets.some(isUsableMeteredRow),
    topRecommendation: recommendedNext(countedBuckets, specFor),
  };
}
