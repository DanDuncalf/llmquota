// =============================================================================
// Assemble per-provider model catalogs + usage rollups for the state file
// =============================================================================
// Combines three inputs:
//   * catalogs  — model lists from provider APIs (where available)
//   * rollups   — per-model token usage from local CLI logs
//   * monthly   — billing-API tokens that are month-granularity (DeepInfra)
//
// Which log family / billing source feeds which card comes from the card
// registry (`usage.logs`, `usage.monthly`, `usage.platform` in the JSON), so a
// new card with local logs needs no edit in this file.
// =============================================================================

import { modelKey } from '../../types/quota.js';
import type { Provider, ProviderModels } from '../../types/quota.js';
import { loadRegistry } from '../../cards/registry.js';
import { rollup } from './local-usage.js';
import type { ModelRollup, LocalUsageResult } from './local-usage.js';
import { LOG_SOURCE_LABEL } from './local-usage.js';
import type { CatalogResult, MonthlyUsage } from './catalogs.js';
import type { DeepSeekPlatformUsage } from './deepseek-platform.js';

interface BuildInput {
  catalogs: Record<Provider, CatalogResult>;
  rollups: ModelRollup[];
  monthly: MonthlyUsage | null;
  local: LocalUsageResult;
  deepseekPlatform?: DeepSeekPlatformUsage | null;
  /** Per-account plan model catalogs (e.g. Antigravity accounts on different tiers). */
  accountCatalogs?: Array<{ provider: Provider; account: string; catalog: CatalogResult }>;
}

const EMPTY_CATALOG: CatalogResult = { models: [], source: 'unavailable' };

function usageSourceFor(provider: Provider, hasLocal: boolean, hasMonthly: boolean): string {
  const localLabel = `local CLI logs (${LOG_SOURCE_LABEL})`;
  if (hasMonthly) return `${provider} billing API (monthly)`;
  if (hasLocal) return localLabel;
  return 'none';
}

export function buildProviderModels(input: BuildInput): ProviderModels[] {
  const { catalogs, rollups, monthly, local, deepseekPlatform } = input;
  const cards = loadRegistry().cards.filter((card) => card.shown);

  /** log family → card id, from each card's `usage.logs`. */
  const sourceMap: Record<string, Provider> = {};
  for (const card of cards) {
    if (typeof card.usage.logs === 'string' && card.usage.logs) {
      sourceMap[card.usage.logs] = card.id;
    }
  }

  const platformCard = cards.find((c) => c.usage.platform)?.id;
  const monthlyCards = new Set(cards.filter((c) => c.usage.monthly).map((c) => c.id));

  // Only cards that declare a usage source get a provider-wide usage table;
  // account-scoped catalogs (Gemini/Antigravity) are appended per account below
  // from `input.accountCatalogs`.
  const providers = cards
    .filter((c) => c.usage.catalog || c.usage.logs || c.usage.monthly || c.usage.platform)
    .map((c) => c.id);

  const lastActivityFor = (provider: Provider): string | undefined => {
    let best = 0;
    for (const [source, p] of Object.entries(sourceMap)) {
      if (p !== provider) continue;
      const t = local.sourceLatest[source];
      if (t && t > best) best = t;
    }
    return best > 0 ? new Date(best).toISOString() : undefined;
  };

  const base = providers.map((provider) => {
    const cat = catalogs[provider] ?? EMPTY_CATALOG;
    const localRolls = rollups.filter((r) => r.provider === provider);
    const hasMonthly = monthlyCards.has(provider);

    const platformRolls =
      platformCard === provider ? deepseekPlatform?.rollups ?? [] : [];
    const platformUsed = platformRolls.length > 0;
    const observedRolls = platformUsed ? platformRolls : localRolls;

    // Union the advertised catalog with anything we've actually observed, so a
    // model you use but that isn't in the catalog still shows up. Compare on
    // modelKey() because log ids are often prefixed (e.g. "kimi-code/k3") —
    // without this, the prefixed log id would appear as a second catalog entry.
    const catalogKeys = new Set(cat.models.map(modelKey));
    const observedOnly = observedRolls
      .map((r) => r.model)
      .filter((m) => !catalogKeys.has(modelKey(m)));
    const catalog = [...new Set([...cat.models, ...observedOnly])].sort();

    let catalog_source: ProviderModels['catalog_source'] = cat.source;
    if ((cat.source === 'provider_api' || cat.source === 'local_config') && observedOnly.length > 0) {
      catalog_source = 'mixed';
    }

    const usage = observedRolls.map((r) => ({
      model: r.model,
      windows: { h1: r.h1, h5: r.h5, h24: r.h24 },
      last_seen: r.lastSeen ? new Date(r.lastSeen).toISOString() : undefined,
      in_catalog: catalogKeys.has(modelKey(r.model)),
    }));

    const notes: string[] = [];
    if (cat.source === 'unavailable' && cat.error) {
      notes.push(`catalog unavailable (${cat.error})`);
    }
    if (cat.source === 'observed') {
      notes.push('catalog inferred from local usage (no public model list for this provider)');
    }
    if (hasMonthly && !monthly) {
      notes.push('no token data returned by billing API');
    }
    if (platformUsed) {
      notes.push('platform usage is a calendar-day bucket (today), not a rolling 24h; 1h/5h unavailable');
    }
    if (platformCard === provider && deepseekPlatform?.error) {
      notes.push(deepseekPlatform.error);
    }

    return {
      provider,
      catalog,
      catalog_labels: cat.labels,
      catalog_source,
      usage,
      usage_source: platformUsed
        ? 'platform usage API (today)'
        : usageSourceFor(provider, localRolls.length > 0, hasMonthly),
      last_activity: platformUsed ? new Date().toISOString() : lastActivityFor(provider),
      monthly: hasMonthly && monthly ? monthly : undefined,
      note: notes.length > 0 ? notes.join(' · ') : undefined,
    } satisfies ProviderModels;
  }).map((pm) => {
    // Providers with no catalog and no usage at all get an explicit note.
    if (pm.catalog.length === 0 && pm.usage.length === 0 && !pm.note && !pm.monthly) {
      return {
        ...pm,
        note:
          local.sourcesMissing.length > 0
            ? `no catalog and no local usage logs (missing: ${local.sourcesMissing.join(', ')})`
            : 'no catalog and no local usage in the last 24h',
      };
    }
    return pm;
  });

  const nowMs = Date.now();
  const perAccount = (input.accountCatalogs ?? []).map(({ provider, account, catalog: acat }) => {
    const acctEvents = local.events.filter((e) => e.provider === provider && e.account === account);
    const acctRolls = rollup(acctEvents, nowMs);
    // Catalog order is the provider's plan order (Claude pools last) — never alphabetize it.
    const catalog = [...acat.models];
    const catalogKeys = new Set(catalog.map(modelKey));
    const usage = acctRolls.map((r) => ({
      model: r.model,
      windows: { h1: r.h1, h5: r.h5, h24: r.h24 },
      last_seen: r.lastSeen ? new Date(r.lastSeen).toISOString() : undefined,
      in_catalog: catalogKeys.has(modelKey(r.model)),
    }));
    const lastTs = acctEvents.reduce((m, e) => (e.ts > m ? e.ts : m), 0);
    return {
      provider,
      account,
      catalog,
      ...(acat.labels ? { catalog_labels: acat.labels } : {}),
      catalog_source: acat.source,
      usage,
      usage_source: usageSourceFor(provider, acctEvents.length > 0, false),
      ...(lastTs > 0 ? { last_activity: new Date(lastTs).toISOString() } : {}),
    } satisfies ProviderModels;
  });

  return [...base, ...perAccount];
}

/** Empty rollup helper re-exported for callers that need a zero tally. */
export { emptyTally } from './local-usage.js';
