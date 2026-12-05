// =============================================================================
// Shared human number formatting
// =============================================================================
// Compact token counts and other "human" number strings. The text report and
// the UI both render token tables, so the formatting lives here once.

/** Compact token counts: 1234 → 1.2k, 1_234_567 → 1.23M. */
export function fmtTokens(n: number | undefined): string {
  if (n === undefined || !Number.isFinite(n) || n <= 0) return '—';
  if (n < 1000) return String(Math.round(n));
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  if (n < 1_000_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  return `${(n / 1_000_000_000).toFixed(2)}B`;
}
