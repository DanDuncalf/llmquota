// =============================================================================
// Local API hardening — token, host/origin guards, refresh rate limit
// =============================================================================
// The dashboard binds 127.0.0.1 and has no login, so the real attack surface is
// a malicious WEB PAGE in the user's browser, not the network:
//
//   * cors() is gone — nothing reflects Access-Control-Allow-Origin, so
//     cross-origin pages cannot read any response (SOP blocks them).
//   * hostGuard blocks DNS rebinding: a rebinding page talks to us with
//     Host: evil.attacker.com, which is not the loopback allowlist → 403
//     before any route runs.
//   * originGuard stops simple-request CSRF on mutations: a cross-origin
//     form/fetch can't set Authorization without a preflight, and any
//     mutation carrying a foreign Origin header is rejected outright.
//   * requireWriteToken is the backstop if CORS is ever reintroduced: every
//     mutating /api route demands the per-install token the UI obtains from
//     GET /api/session (readable only from a loopback same-origin page).
//
// Reads (GET) stay open on purpose: they hold nothing secret beyond the
// dashboard's own data, SOP already keeps them same-origin, and keeping them
// open preserves `curl 127.0.0.1:8787/api/health` and the agent layer's
// GET-only API path (its refresh is a local scrape spawn, not an API call).
// =============================================================================

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { NextFunction, Request, RequestHandler, Response } from 'express';

const here = path.dirname(fileURLToPath(import.meta.url));

/** Per-install write token, next to the other runtime state in data/. */
export const API_TOKEN_PATH = path.resolve(here, '../../data/api-token');

/** Load the token or mint a new one on first boot. Never logged. */
export function loadOrCreateApiToken(): string {
  try {
    const existing = fs.readFileSync(API_TOKEN_PATH, 'utf8').trim();
    if (existing) return existing;
  } catch {
    /* first boot */
  }
  const token = crypto.randomBytes(24).toString('base64url');
  fs.mkdirSync(path.dirname(API_TOKEN_PATH), { recursive: true });
  try {
    fs.writeFileSync(API_TOKEN_PATH, `${token}\n`, { mode: 0o600 });
  } catch {
    fs.writeFileSync(API_TOKEN_PATH, `${token}\n`);
  }
  return token;
}

/** Hostnames a browser may legitimately use to reach this server. */
const LOOPBACK_HOSTS = new Set(['127.0.0.1', 'localhost', '[::1]', '::1']);

/**
 * Reject requests whose Host header is not this server. This is the DNS-
 * rebinding defense: after a rebind the browser sends the attacker's Host,
 * which is never in the allowlist. `bindHost` (API_HOST) is allowed too so a
 * deliberate LAN bind still accepts that interface's address.
 */
export function hostGuard(port: number, bindHost: string): RequestHandler {
  const allowed = new Set(
    [`${bindHost}:${port}`, `127.0.0.1:${port}`, `localhost:${port}`, `[::1]:${port}`].map((h) =>
      h.toLowerCase(),
    ),
  );
  return (req, res, next) => {
    const host = (req.headers.host ?? '').toLowerCase();
    if (!host || !allowed.has(host)) {
      res.status(403).json({ ok: false, errors: ['forbidden host'] });
      return;
    }
    next();
  };
}

/**
 * Mutations must not carry a cross-origin Origin header. Absent Origin (curl,
 * local scripts, agent CLI) is fine — the token check still applies. A
 * foreign Origin means the request came from a web page on another site.
 */
export function originGuard(req: Request, res: Response, next: NextFunction): void {
  const raw = req.headers.origin;
  if (raw) {
    try {
      const hostname = new URL(raw).hostname.toLowerCase();
      if (!LOOPBACK_HOSTS.has(hostname)) {
        res.status(403).json({ ok: false, errors: ['cross-origin writes are not allowed'] });
        return;
      }
    } catch {
      res.status(403).json({ ok: false, errors: ['cross-origin writes are not allowed'] });
      return;
    }
  }
  next();
}

function tokensEqual(a: string, b: string): boolean {
  const ab = Buffer.from(a);
  const bb = Buffer.from(b);
  return ab.length === bb.length && crypto.timingSafeEqual(ab, bb);
}

/** Bearer-token check for mutating routes. See the header for the model. */
export function requireWriteToken(token: string): RequestHandler {
  return (req, res, next) => {
    const header = req.headers.authorization ?? '';
    const presented = header.startsWith('Bearer ') ? header.slice('Bearer '.length).trim() : '';
    if (!presented || !tokensEqual(presented, token)) {
      res.status(401).json({ ok: false, errors: ['missing or invalid API token'] });
      return;
    }
    next();
  };
}

export type RateLimitVerdict = { ok: true } | { ok: false; retryAfterSec: number; message: string };

/**
 * Throttle POST /api/cards/:id/refresh. A refresh fires an authenticated
 * scrape of a provider API with the user's stored credentials, so an unbounded
 * endpoint lets any page that somehow passes the guards hammer provider APIs
 * (and Claude's 429 backoff self-DoSes the dashboard). Per-card minimum
 * interval plus a global burst cap.
 */
export class RefreshRateLimiter {
  private readonly lastByCard = new Map<string, number>();
  private windowStart = Date.now();
  private windowCount = 0;

  constructor(
    private readonly minIntervalMs = 10_000,
    private readonly maxPerWindow = 30,
    private readonly windowMs = 60_000,
  ) {}

  check(cardId: string, now = Date.now()): RateLimitVerdict {
    if (now - this.windowStart >= this.windowMs) {
      this.windowStart = now;
      this.windowCount = 0;
    }
    this.windowCount += 1;
    if (this.windowCount > this.maxPerWindow) {
      return {
        ok: false,
        retryAfterSec: Math.ceil((this.windowMs - (now - this.windowStart)) / 1000),
        message: `refresh limit reached (${this.maxPerWindow}/${this.windowMs / 1000}s)`,
      };
    }
    const last = this.lastByCard.get(cardId) ?? 0;
    if (now - last < this.minIntervalMs) {
      return {
        ok: false,
        retryAfterSec: Math.ceil((this.minIntervalMs - (now - last)) / 1000),
        message: `refresh for "${cardId}" was just requested; try again shortly`,
      };
    }
    this.lastByCard.set(cardId, now);
    return { ok: true };
  }
}
