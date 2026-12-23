// =============================================================================
// Tiny TTL memo for slow-moving billing endpoints
// =============================================================================
// Spend/billing reports (Together, Fireworks, Hugging Face) lag real usage by up
// to an hour and are not meant to be polled every SCRAPE_INTERVAL. `memoTtl`
// keeps the last computed value per key (a credential hash, never the secret
// itself) for `ttlMs`; callers pick a long TTL for success and a short one for
// failure. `nowMs` is injected so tests never sleep.
// =============================================================================

import { createHash } from 'node:crypto';
import { HttpError } from './base.js';

export const SPEND_CACHE_TTL_MS = 300_000;
export const FAILURE_CACHE_TTL_MS = 60_000;

export interface TtlEntry<T> {
  value: T;
  expiresAtMs: number;
}
export type TtlCache<T> = Map<string, TtlEntry<T>>;

/** Short non-reversible cache key for a credential. */
export function hashKey(secret: string): string {
  return createHash('sha256').update(secret).digest('hex').slice(0, 16);
}

/** Cache TTL after a failure: one minute, or the provider's Retry-After when longer. */
export function failureTtlMs(err: unknown): number {
  const wait = err instanceof HttpError && err.status === 429 ? err.retryAfterSeconds : undefined;
  return wait !== undefined && wait * 1000 > FAILURE_CACHE_TTL_MS ? wait * 1000 : FAILURE_CACHE_TTL_MS;
}

export async function memoTtl<T>(
  cache: TtlCache<T>,
  key: string,
  nowMs: number,
  compute: () => Promise<{ value: T; ttlMs: number }>,
): Promise<T> {
  const hit = cache.get(key);
  if (hit !== undefined && nowMs < hit.expiresAtMs) return hit.value;
  const { value, ttlMs } = await compute();
  cache.set(key, { value, expiresAtMs: nowMs + ttlMs });
  return value;
}
