// =============================================================================
// Credential-file helpers
// =============================================================================
// Claude and Kimi both refresh OAuth tokens and write the rotated pair back to
// a CLI-owned file. Refresh tokens rotate: two writers (the daemon and a
// one-shot scrape) must not interleave, so the whole refresh runs under a lock
// file and the write is atomic. Gemini and ChatGPT do the same write without
// the lock. Keep that machinery here instead of copying it per provider.
// =============================================================================

import fs from 'node:fs';
import path from 'node:path';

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
