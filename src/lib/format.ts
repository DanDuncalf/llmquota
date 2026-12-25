// =============================================================================
// Shared human number formatting
// =============================================================================
// Compact token counts, percentages, money and catalog labels. The text report,
// the agent CLI and the UI all render the same numbers, so the formatting lives
// here once.

/** Compact token counts: 1234 → 1.2k, 1_234_567 → 1.23M. */
export function fmtTokens(n: number | undefined): string {
  if (n === undefined || !Number.isFinite(n) || n <= 0) return '—';
  if (n < 1000) return String(Math.round(n));
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  if (n < 1_000_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  return `${(n / 1_000_000_000).toFixed(2)}B`;
}

/** Free percentage of a quota window: 100 - used_pct. */
export function freePct(usedPct: number | null | undefined): number {
  return 100 - (usedPct ?? 0);
}

/** Percentage with one decimal by default: 7 → "7.0%". */
export function fmtPct(n: number | null | undefined, digits = 1): string {
  if (n == null || !Number.isFinite(n)) return '—';
  return `${n.toFixed(digits)}%`;
}

/** USD for metered balances: $0.00, and four decimals for sub-cent tails. */
export function formatUsd(n: number | null | undefined): string {
  if (n == null) return '—';
  if (n === 0) return '$0.00';
  if (n < 0.01) return `$${n.toFixed(4)}`;
  return `$${n.toFixed(2)}`;
}

/** Credit-unit balances: integers get thousands separators, fractions 2dp. */
export function formatCredits(n: number | null | undefined): string {
  if (n == null) return '—';
  return Number.isInteger(n) ? n.toLocaleString() : n.toFixed(2);
}

/** Last path segment of a provider model id ("kimi-code/k3" → "k3"). */
export function shortModelId(id: string): string {
  return id.replace(/^.*\//, '');
}

/** Remaining share of a weekly plan window, for display alongside % used. */
export function weeklyRemainingText(usedPct: number): string {
  const rem = Number.isFinite(usedPct) ? Math.min(100, Math.max(0, 100 - usedPct)) : 100;
  return `${Number(rem.toFixed(1))}%`;
}

export type CatalogSource = 'provider_api' | 'local_config' | 'observed' | 'mixed' | 'unavailable';

/** Human label for how a provider's model catalog was obtained. */
export function catalogSourceLabel(source: string | undefined, long = false): string {
  const src = source as CatalogSource | undefined;
  if (long) {
    return src === 'provider_api'
      ? 'from provider API'
      : src === 'local_config'
        ? 'from local CLI config'
        : src === 'mixed'
          ? 'provider API + observed'
          : src === 'observed'
            ? 'observed in local logs'
            : 'catalog unavailable';
  }
  return src === 'provider_api'
    ? 'provider API'
    : src === 'local_config'
      ? 'local config'
      : src === 'mixed'
        ? 'API + observed'
        : src === 'observed'
          ? 'observed'
          : 'no catalog';
}
