// =============================================================================
// Shared numeric coercion
// =============================================================================
// One place for "turn a possibly-missing value into a finite number". The
// metered summary, the local-log rollups and the DeepSeek platform usage all
// need the same thing but previously returned different fallbacks (null vs 0)
// and accepted different inputs (number-only vs string-coercing).

/**
 * Coerce a number, a non-empty numeric string, or null/undefined into a finite
 * number; return null for anything else. Empty strings and non-numbers are
 * deliberately null (not 0) so callers can distinguish "no value" from zero.
 */
export function toFiniteNumber(v: unknown): number | null {
  if (typeof v === 'number') return Number.isFinite(v) ? v : null;
  if (typeof v === 'string' && v.trim() !== '') {
    const n = Number(v);
    return Number.isFinite(n) ? n : null;
  }
  return null;
}
