// =============================================================================
// Shared human duration formatting
// =============================================================================
// The UI, the text report and the agent payload all render countdowns. Keep one
// implementation so "2h 15m" cannot drift between surfaces.
// =============================================================================

export interface DurationOptions {
  /** Include seconds for sub-minute values (default true). */
  seconds?: boolean;
  /** Returned for null / non-finite / <= 0 durations (default "now"). */
  zero?: string;
}

export function formatDuration(
  seconds: number | null | undefined,
  opts: DurationOptions = {},
): string {
  const { seconds: withSeconds = true, zero = 'now' } = opts;
  if (seconds == null || !Number.isFinite(seconds) || seconds <= 0) return zero;
  const s = Math.round(seconds);
  const d = Math.floor(s / 86_400);
  const h = Math.floor((s % 86_400) / 3_600);
  const m = Math.floor((s % 3_600) / 60);
  if (d > 0) return `${d}d ${h}h`;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m`;
  return withSeconds ? `${s}s` : '0m';
}

/** Seconds from now until an ISO timestamp; null when missing or unparseable. */
export function secondsUntilIso(iso: string | null | undefined): number | null {
  if (!iso) return null;
  const ts = Date.parse(iso);
  if (!Number.isFinite(ts)) return null;
  return Math.max(0, Math.floor((ts - Date.now()) / 1000));
}

/** Seconds until a bucket resets: absolute resets_at wins over the snapshot's reset_in_seconds. */
export function resetSeconds(capacity: {
  resets_at?: string;
  reset_in_seconds?: number;
}): number {
  return secondsUntilIso(capacity.resets_at) ?? capacity.reset_in_seconds ?? 0;
}

/** Seconds until the next Sunday 00:00 UTC — used by weekly-cap mock windows. */
export function secondsUntilSundayUtc(now: Date = new Date()): number {
  const next = new Date(now);
  const daysUntilSunday = (7 - next.getUTCDay()) % 7;
  next.setUTCDate(next.getUTCDate() + (daysUntilSunday === 0 ? 7 : daysUntilSunday));
  next.setUTCHours(0, 0, 0, 0);
  return Math.max(0, Math.floor((next.getTime() - now.getTime()) / 1000));
}

/** Human label for time until reset: explicit "unknown" when reset timing is not reported. */
export function formatResetLabel(capacity: {
  resets_at?: string;
  reset_in_seconds?: number;
  reset_unknown?: boolean;
}): string {
  if (capacity.reset_unknown) return 'unknown';
  return formatDuration(resetSeconds(capacity));
}
