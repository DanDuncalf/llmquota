// =============================================================================
// Atomic JSON file writes with a short retry + a cross-process merge lock
// =============================================================================
// tmp + rename keeps readers from seeing a torn write. On Windows the
// destination rename EPERMs when another handle (a concurrent reader,
// indexer, antivirus) holds the target file open for the instant of the
// rename; the lock clears in milliseconds, so a few spaced attempts absorb
// it. Shared by every writer of data/state.json — the scraper daemon's tick
// and per-card pulse merges, one-shot scrapes (including the agent layer's),
// and the API server's per-card refresh merge. Those run unattended, so a
// transient EPERM must not drop a tick's snapshot.
//
// withStateFileLock serializes the READ-MODIFY-WRITE cycles (pulse publish,
// per-card refresh) across the two processes that write state.json. Without
// it the last writer wins with a stale snapshot: a pulse publish landing
// inside the refresh merge's read→write window silently discards the fresh
// card buckets. The lock is a mkdir mutex (atomic on Windows and POSIX); if
// a holder dies or stalls past the stale threshold, the lock is broken and
// writers fall back to last-writer-wins — never a torn file, since the
// tmp+rename write underneath stays atomic.
// =============================================================================

import fs from 'node:fs';
import path from 'node:path';

const WRITE_ATTEMPTS = 5;
const RETRY_DELAY_MS = 150;

export function writeJsonAtomicWithRetry(filePath: string, value: unknown): void {
  const json = JSON.stringify(value, null, 2);
  const tmp = `${filePath}.${process.pid}.tmp`;
  let lastErr: unknown;
  for (let attempt = 0; attempt < WRITE_ATTEMPTS; attempt++) {
    try {
      fs.writeFileSync(tmp, json, 'utf8');
      fs.renameSync(tmp, filePath);
      return;
    } catch (err) {
      lastErr = err;
      try {
        if (fs.existsSync(tmp)) fs.unlinkSync(tmp);
      } catch {
        /* tmp handle may be the locked one — the next attempt rewrites it */
      }
      // No point sleeping after the last attempt — fail fast instead.
      if (attempt < WRITE_ATTEMPTS - 1) {
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, RETRY_DELAY_MS);
      }
    }
  }
  throw lastErr;
}

// -----------------------------------------------------------------------------
// Merge lock
// -----------------------------------------------------------------------------
const LOCK_POLL_MS = 20;
const LOCK_TIMEOUT_MS = 3_000;
/** A holder older than this died or stalled — break the lock and take over. */
const LOCK_STALE_MS = 1_500;

/**
 * Run `fn` holding an exclusive lock next to `statePath`. Only wrap
 * read-modify-write cycles; whole-snapshot writes (the daemon tick) need no
 * lock — losing an interleaved merge there is the documented ≤1 tick
 * tradeoff, and the next scrape rewrites it anyway.
 */
export function withStateFileLock<T>(statePath: string, fn: () => T): T {
  const lockPath = `${statePath}.lock`;
  const deadline = Date.now() + LOCK_TIMEOUT_MS;
  for (;;) {
    try {
      fs.mkdirSync(lockPath); // atomic create — EEXIST means someone holds it
      break;
    } catch (err) {
      if ((err as NodeJS.ErrnoException).code !== 'EEXIST') throw err; // e.g. EPERM — not contention
      if (Date.now() >= deadline) {
        throw new Error(`timed out waiting for ${path.basename(lockPath)}`);
      }
      let stale = false;
      try {
        stale = fs.statSync(lockPath).mtimeMs < Date.now() - LOCK_STALE_MS;
      } catch {
        /* released between mkdir and stat — retry the mkdir */
      }
      if (stale) {
        try {
          fs.rmdirSync(lockPath);
        } catch {
          /* another process broke it first — retry the mkdir */
        }
        continue;
      }
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, LOCK_POLL_MS);
    }
  }
  try {
    return fn();
  } finally {
    try {
      fs.rmdirSync(lockPath);
    } catch {
      /* already broken/released — nothing to clean */
    }
  }
}
