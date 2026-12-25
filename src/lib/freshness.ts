// =============================================================================
// Reading freshness — pure helpers shared by dashboard and refresh API
// =============================================================================
// A bucket's last_updated is when the provider measurement was fetched, which
// for cached readings (Claude 5-min cache, 429 backoff) is older than the row's
// presence in state.json. These helpers make that age visible without deriving
// any quota numbers.
// =============================================================================

export const STALE_READING_MS = 5 * 60_000;

export function formatDataAge(lastUpdated: string | undefined, nowMs: number): string | null {
  if (!lastUpdated) return null;
  const ts = Date.parse(lastUpdated);
  if (!Number.isFinite(ts)) return null;
  const diffSec = Math.max(0, Math.floor((nowMs - ts) / 1000));
  if (diffSec < 60) return `${diffSec}s ago`;
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}m ago`;
  return `${Math.floor(mins / 60)}h ago`;
}

export interface ReadingFreshness {
  ageLabel: string | null;
  isCached: boolean;
  isStale: boolean;
}

export function readingFreshness(
  row: { last_updated?: string; notes?: string },
  nowMs: number,
): ReadingFreshness {
  const isCached = typeof row.notes === 'string' && /^cached\b/i.test(row.notes);
  const ts = row.last_updated ? Date.parse(row.last_updated) : NaN;
  const ageMs = Number.isFinite(ts) ? nowMs - ts : 0;
  return {
    ageLabel: formatDataAge(row.last_updated, nowMs),
    isCached,
    isStale: isCached || ageMs >= STALE_READING_MS,
  };
}

export function formatRefreshCacheNotice(
  info: { cached: boolean; fetchedAt?: string; retryAt?: string },
  nowMs: number,
): string | null {
  if (!info.cached) return null;
  const age = formatDataAge(info.fetchedAt, nowMs);
  const fromPart = age ? `reading from ${age}` : 'last known reading';
  const retryMs = info.retryAt ? Date.parse(info.retryAt) : NaN;
  if (Number.isFinite(retryMs) && retryMs > nowMs) {
    const remainSec = Math.ceil((retryMs - nowMs) / 1000);
    const remain = remainSec < 60 ? `${remainSec}s` : `${Math.ceil(remainSec / 60)}m`;
    return `Served from cache (${fromPart}) — provider backoff active, retry in ${remain}`;
  }
  return `Served from cache (${fromPart}) — fresh fetch unavailable, kept last good data`;
}
