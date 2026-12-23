// =============================================================================
// Secret-free failure reasons for key-based scrapers
// =============================================================================
// Maps whatever `httpJsonMeta` threw to a short `unavailable_reason`. Only the
// provider name and HTTP status are interpolated: `err.message` and the
// upstream body can echo the credential back, so they never reach a reason.
// =============================================================================

import { HttpError } from './base.js';

export function describeHttpFailure(name: string, err: unknown): string {
  if (!(err instanceof HttpError)) {
    return `${name} request failed, timed out or returned invalid JSON`;
  }
  const { status } = err;
  if (status >= 300 && status < 400) return `${name} redirect not followed (HTTP ${status})`;
  if (status === 401 || status === 403) return `${name} key rejected (HTTP ${status})`;
  if (status === 429) {
    const wait = err.retryAfterSeconds;
    return wait !== undefined && wait > 0
      ? `${name} rate limited (HTTP 429) — retry in ${wait}s`
      : `${name} rate limited (HTTP 429)`;
  }
  return `${name} request failed (HTTP ${status})`;
}
