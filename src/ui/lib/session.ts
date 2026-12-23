// =============================================================================
// Write-token session for the dashboard UI
// =============================================================================
// Mutating API routes require a per-install bearer token (see
// src/server/auth.ts). The UI learns it from GET /api/session, which answers
// without a token but only to a same-origin loopback page: no CORS headers are
// sent, and the server's hostGuard rejects DNS-rebinding Hosts. In dev the
// request goes through the Vite proxy, so it stays same-origin there too.
// =============================================================================

let sessionPromise: Promise<string> | null = null;

/** Fetch the write token once; every caller shares the same promise. */
export function getSessionToken(): Promise<string> {
  if (!sessionPromise) {
    sessionPromise = fetch('/api/session')
      .then((r) => {
        if (!r.ok) throw new Error(`HTTP ${r.status} from /api/session`);
        return r.json();
      })
      .then((body: unknown) => {
        const token = (body as { token?: unknown })?.token;
        if (typeof token !== 'string' || !token) throw new Error('/api/session returned no token');
        return token;
      });
  }
  return sessionPromise;
}
