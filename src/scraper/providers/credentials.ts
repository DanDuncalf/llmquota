// =============================================================================
// Credential-file helpers
// =============================================================================
// Tolerant JSON read/write for CLI-owned credential files, plus the shared
// self-refreshing OAuth loop. Claude and Kimi both refresh OAuth tokens and
// write the rotated pair back: refresh tokens rotate, so two writers (the daemon
// and a one-shot scrape) must not interleave — the whole refresh runs under a
// lock file and the write is atomic. `refreshOauthToken` centralizes that loop
// instead of copying it per provider; Gemini and ChatGPT refresh with client
// secrets / no lock, so they keep their own thin wrappers. `readJson` is the
// shared tolerant file read used by the providers.
// =============================================================================

import fs from 'node:fs';
import path from 'node:path';

/** Read and parse a JSON file, returning null when missing or unparseable. */
export function readJson<T>(file: string): T | null {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8')) as T;
  } catch {
    return null;
  }
}

/**
 * Run `fn` while holding an exclusive lock file. `timeoutMessage` is the error
 * thrown after 30 s of waiting, so each provider can name itself.
 */
export async function withFileLock<T>(
  lockPath: string,
  timeoutMessage: string,
  fn: () => Promise<T>,
): Promise<T> {
  fs.mkdirSync(path.dirname(lockPath), { recursive: true });
  const deadline = Date.now() + 30_000;
  for (;;) {
    try {
      fs.closeSync(fs.openSync(lockPath, 'wx'));
      break;
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code !== 'EEXIST') throw e;
      // A crashed holder must not wedge us forever.
      try {
        if (Date.now() - fs.statSync(lockPath).mtimeMs > 30_000) {
          fs.rmSync(lockPath, { force: true });
        }
      } catch { /* raced with the holder releasing it */ }
      if (Date.now() > deadline) throw new Error(timeoutMessage);
      await new Promise((r) => setTimeout(r, 400));
    }
  }
  try {
    return await fn();
  } finally {
    try { fs.rmSync(lockPath, { force: true }); } catch { /* ignore */ }
  }
}

export interface AtomicJsonWriteOptions {
  /** File mode, e.g. 0o600 for credential files. */
  mode?: number;
  /** Pretty-print (default true); set false to match a compact existing file. */
  pretty?: boolean;
  /**
   * Preserve the pre-write file as `<file><suffix>` the first time (e.g.
   * ".bak-quota-dashboard"). Never overwrites an existing backup.
   */
  backupSuffix?: string;
}

/** Write JSON via a PID-unique temp file and rename, creating parent dirs. */
export function writeJsonAtomic(
  file: string,
  data: unknown,
  opts: AtomicJsonWriteOptions = {},
): void {
  const { mode, pretty = true, backupSuffix } = opts;
  fs.mkdirSync(path.dirname(file), { recursive: true });
  if (backupSuffix && fs.existsSync(file) && !fs.existsSync(`${file}${backupSuffix}`)) {
    fs.copyFileSync(file, `${file}${backupSuffix}`);
  }
  const tmp = `${file}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(data, null, pretty ? 2 : undefined), {
    encoding: 'utf8',
    ...(mode !== undefined ? { mode } : {}),
  });
  fs.renameSync(tmp, file);
}

/** Per-provider pieces for the shared self-refreshing OAuth loop. */
export interface OauthRefreshSpec<C> {
  /** Read the stored login; null when there is none at all. */
  read: () => C | null;
  /** Persist the updated login (atomic). Must run BEFORE the token is used. */
  write: (cred: C) => void;
  /** Build the URL-encoded form body from the stored refresh token. */
  buildForm: (cred: C) => string;
  /** POST the form; returns the HTTP status and raw body. */
  postForm: (form: string) => Promise<{ status: number; body: string }>;
  /** True when the stored access token is still usable. */
  isFresh: (cred: C) => boolean;
  /** The stored access token. */
  accessToken: (cred: C) => string | undefined;
  /** The stored refresh token. */
  refreshToken: (cred: C) => string | undefined;
  /** Lock file guarding the refresh (rotating refresh tokens must not race). */
  lockPath: string;
  /** Error after waiting too long for the lock. */
  lockTimeoutMessage: string;
  /** Called when no usable login exists: return null, or throw to fail. */
  noLogin: () => null;
  /** Error when a login exists but has no refresh token. */
  noRefreshTokenError: () => Error;
  /** Error when the token endpoint rejects the refresh (400/401). */
  rejectedError: (status: number) => Error;
  /** Error for any other non-2xx status. */
  httpError: (status: number) => Error;
  /** Parse the raw response body into an updated login (throws if unusable). */
  applyResponse: (cred: C, body: string) => C;
  /** Provider tag for log lines, e.g. "claude". */
  logTag: string;
  /** ISO expiry string for the "refreshed" log line, from the new login. */
  expiryLog: (cred: C) => string;
}

/**
 * Shared self-refreshing OAuth loop for Claude and Kimi. Re-reads under the
 * lock (a live CLI or a racing scrape may have refreshed first), refreshes only
 * when still stale, and persists BEFORE returning the new access token because
 * refresh tokens rotate (the old one is already dead).
 */
export async function refreshOauthToken<C>(
  spec: OauthRefreshSpec<C>,
  force: boolean,
): Promise<string | null> {
  const first = spec.read();
  if (!first || (!spec.accessToken(first) && !spec.refreshToken(first))) {
    return spec.noLogin();
  }
  if (!force && spec.isFresh(first)) return spec.accessToken(first)!;
  if (!spec.refreshToken(first)) throw spec.noRefreshTokenError();
  const staleAccess = spec.accessToken(first);

  return withFileLock(spec.lockPath, spec.lockTimeoutMessage, async () => {
    // Someone else may have refreshed while we waited for the lock.
    const cur = spec.read();
    if (!cur || !spec.refreshToken(cur)) throw spec.noRefreshTokenError();
    if (spec.isFresh(cur) && (!force || spec.accessToken(cur) !== staleAccess)) {
      return spec.accessToken(cur)!;
    }

    const form = spec.buildForm(cur);
    const { status, body } = await spec.postForm(form);

    if (status < 200 || status >= 300) {
      console.warn(`[${spec.logTag}] token refresh failed: HTTP ${status}: ${body.slice(0, 200)}`);
      if (status === 400 || status === 401) throw spec.rejectedError(status);
      throw spec.httpError(status);
    }

    const next = spec.applyResponse(cur, body);
    // Persist BEFORE using it: the old refresh token is already dead.
    spec.write(next);
    console.log(`[${spec.logTag}] OAuth token refreshed; expires ${spec.expiryLog(next)}`);
    return spec.accessToken(next)!;
  });
}
