// =============================================================================
// Token-rate pulse — shared constants and rate helpers
// =============================================================================
// The card header sparkline shows local agent-token throughput on a 15-second
// grid. The expanded graph can also show 1-hour, 8-hour and 24-hour ranges,
// pre-aggregated on coarser bucket grids by the scraper. Constants live here
// so the scraper's pulse sampler, the API validation, the settings store and
// the UI all agree.

export const PULSE_BUCKET_MS = 15_000;

/** 60 buckets × 15s = a 15-minute domain. */
export const PULSE_BUCKETS = 60;

export const PULSE_DOMAIN_MS = PULSE_BUCKET_MS * PULSE_BUCKETS;

/** Three stacked token kinds the graph draws. */
export type PulseStack = 'cached' | 'output' | 'uncached';

// -----------------------------------------------------------------------------
// Graph ranges
// -----------------------------------------------------------------------------
// Every range is a 60-bar chart; only the bucket width changes. The 15-minute
// range is the live base series (the card header sparkline); the longer ranges
// are attached to each provider as `views`.

export interface PulseRangeSpec {
  /** Window length in ms. */
  range_ms: number;
  bucket_ms: number;
  buckets: number;
}

export const PULSE_RANGES: readonly PulseRangeSpec[] = [
  { range_ms: PULSE_DOMAIN_MS, bucket_ms: PULSE_BUCKET_MS, buckets: PULSE_BUCKETS },
  { range_ms: 60 * 60 * 1000, bucket_ms: 60_000, buckets: 60 },
  { range_ms: 8 * 60 * 60 * 1000, bucket_ms: 480_000, buckets: 60 },
  { range_ms: 24 * 60 * 60 * 1000, bucket_ms: 1_440_000, buckets: 60 },
];

/** How much event history the tracker keeps so the longest range can be built. */
export const PULSE_RETENTION_MS =
  PULSE_RANGES[PULSE_RANGES.length - 1].range_ms +
  PULSE_RANGES[PULSE_RANGES.length - 1].bucket_ms;

/** Range lengths in seconds (the settings unit) offered by the view picker. */
export const PULSE_VIEW_OPTIONS = PULSE_RANGES.map((r) => r.range_ms / 1000) as readonly number[];
export const PULSE_VIEW_DEFAULT = PULSE_VIEW_OPTIONS[0];

export function pulseRangeFor(viewSeconds: number): PulseRangeSpec | undefined {
  return PULSE_RANGES.find((r) => r.range_ms === viewSeconds * 1000);
}

/** Key for a pulse series: bare provider when unscoped, else provider\0account. */
export function pulseKeyOf(p: { provider: string; account?: string }): string {
  return p.account ? `${p.provider}\u0000${p.account}` : p.provider;
}

/** Custom graph views: any whole number of seconds from 5 minutes to the
 *  24 hours of history the tracker keeps. The four presets are drawn from
 *  their own grids; other lengths crop the next longer grid (see pulseFrame). */
export const PULSE_VIEW_MIN = 300;
export const PULSE_VIEW_MAX = 86_400;

export function isValidPulseView(value: unknown): value is number {
  return (
    typeof value === 'number' &&
    Number.isInteger(value) &&
    value >= PULSE_VIEW_MIN &&
    value <= PULSE_VIEW_MAX
  );
}

/** "15 min", "90 min", "1 hour", "8 hours", "24 hours": option label for menus/selects. */
export function formatPulseView(seconds: number): string {
  if (seconds < 3600 || seconds % 3600 !== 0) return `${Math.round(seconds / 60)} min`;
  if (seconds === 3600) return '1 hour';
  return `${seconds / 3600} hours`;
}

/** Compact span for chart labels: "15m", "1h", "8h", "24h". */
export function formatPulseSpan(seconds: number): string {
  if (seconds % 3600 === 0) return `${seconds / 3600}h`;
  return `${Math.round(seconds / 60)}m`;
}

/** One graph frame for a view length: the models on a bucket grid. */
export interface PulseFrame {
  models: Array<{ model: string; cached: number[]; output: number[]; uncached: number[] }>;
  bucket_ms: number;
  buckets: number;
  /** What the frame covers, in seconds (buckets * bucket_ms / 1000). */
  range_seconds: number;
}

/**
 * The series a graph view draws. A preset view uses its own grid; any other
 * length takes the shortest stored grid that covers it and keeps its newest
 * buckets (at least 1). The 15-minute grid is the provider's base series.
 */
export function pulseFrame(
  pulse: {
    models: PulseFrame['models'];
    views?: Array<{ range_ms: number; bucket_ms: number; models: PulseFrame['models'] }>;
  },
  viewSeconds: number,
): PulseFrame {
  const wanted = Math.min(PULSE_VIEW_MAX, Math.max(PULSE_VIEW_MIN, Math.round(viewSeconds))) * 1000;
  const range = PULSE_RANGES.find((r) => r.range_ms >= wanted) ?? PULSE_RANGES[PULSE_RANGES.length - 1];
  const models =
    range === PULSE_RANGES[0]
      ? pulse.models
      : (pulse.views?.find((v) => v.range_ms === range.range_ms)?.models ?? []);
  const buckets = Math.max(1, Math.min(range.buckets, Math.round(wanted / range.bucket_ms)));
  const crop = (xs: number[]) => (xs.length > buckets ? xs.slice(xs.length - buckets) : xs);
  return {
    models:
      buckets === range.buckets
        ? models
        : models.map((m) => ({ model: m.model, cached: crop(m.cached), output: crop(m.output), uncached: crop(m.uncached) })),
    bucket_ms: range.bucket_ms,
    buckets,
    range_seconds: (buckets * range.bucket_ms) / 1000,
  };
}

// -----------------------------------------------------------------------------
// Refresh-rate settings
// -----------------------------------------------------------------------------
// Rates are stored as seconds internally. The UI offers the fixed option list
// below; the API accepts any whole number in [MIN, MAX] so hand-edited
// settings files don't break validation.

export const PULSE_REFRESH_OPTIONS = [10, 20, 60, 120, 300] as const;
export const PULSE_REFRESH_DEFAULT = 20;
export const PULSE_REFRESH_MIN = 10;
export const PULSE_REFRESH_MAX = 300;

/** A card with no token activity for this long enters the smart quiet cadence. */
export const PULSE_QUIET_AFTER_MS = 5 * 60 * 1000;
/** The slow cadence a quiet card temporarily adopts (5 minutes). */
export const PULSE_QUIET_REFRESH_SECONDS = 300;

export function isValidPulseRefresh(value: unknown): value is number {
  return (
    typeof value === 'number' &&
    Number.isInteger(value) &&
    value >= PULSE_REFRESH_MIN &&
    value <= PULSE_REFRESH_MAX
  );
}

/** "20s", "1 min", "2 min", "5 min" — compact option label for menus/selects. */
export function formatPulseRefresh(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  if (seconds % 60 === 0) return `${seconds / 60} min`;
  return `${(seconds / 60).toFixed(1)} min`;
}
