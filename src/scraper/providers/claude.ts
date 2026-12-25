// =============================================================================
// Anthropic / Claude scraper  (Claude Pro / Max plan windows)
// =============================================================================
// Claude exposes the same usage payload two ways:
//
//   1. OAuth (Claude Code token)
//        GET https://api.anthropic.com/api/oauth/usage
//        Authorization: Bearer <oauth token>
//        anthropic-beta: oauth-2025-04-20
//      Token sources, in order:
//        - CLAUDE_CODE_OAUTH_TOKEN env
//        - ~/.claude/.credentials.json  →  claudeAiOauth.accessToken
//
//   2. Web session (whatever you're logged into claude.ai with)
//        GET https://claude.ai/api/organizations/{org_uuid}/usage
//        Cookie: sessionKey=<value>
//      Needs CLAUDE_SESSION_KEY. The org UUID is auto-read from
//      ~/.claude.json (oauthAccount.organizationUuid) unless CLAUDE_ORG_UUID
//      is set explicitly.
//
// Both return { five_hour, seven_day, seven_day_sonnet, seven_day_opus,
// extra_usage }, where each window is { utilization (0-100), resets_at } or
// null when the plan doesn't expose it.
//
// If neither credential is present we emit an `unavailable` bucket so the card
// still renders (greyed) instead of silently vanishing.
// =============================================================================

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import type { MinorMoney, RawBucket } from './base.js';
import {
  httpJson,
  parseMinorMoney,
  roundMoney,
  unavailableBucket,
  unavailableFactory,
  meteredBucket,
  roundPct,
  planWindowBucket,
  resetSecondsFrom,
} from './base.js';
import { readJson, refreshOauthToken, writeJsonAtomic } from './credentials.js';
import type { OauthRefreshSpec } from './credentials.js';
import { APP_VERSION } from '../../version.js';

interface UsageWindow {
  utilization: number;
  resets_at: string | null;
}

interface ClaudeExtraUsage {
  is_enabled?: boolean | null;
  monthly_limit?: number | null;
  used_credits?: number | null;
  utilization?: number | null;
  currency?: string | null;
  decimal_places?: number | null;
  disabled_reason?: string | null;
  user_disabled?: boolean | null;
  spend_limit_reached?: boolean | null;
  credits_can_pay?: string | null;
}

interface ClaudeSpend {
  used?: MinorMoney | number | null;
  limit?: MinorMoney | number | null;
  cap?: MinorMoney | number | null;
  balance?: MinorMoney | number | null;
  enabled?: boolean | null;
  disabled_reason?: string | null;
}

interface ClaudePrepaidCredits {
  /** Minor units in the same currency (1867 = $18.67 when exponent is 2). */
  amount?: number | null;
  currency?: string | null;
  balance?: {
    money?: MinorMoney | null;
    credits?: { amount_minor?: number | null; exponent?: number | null } | null;
  } | null;
  /** Whole-dollar balance the API also reports; less precise than `balance`. */
  balance_credits?: number | null;
  next_expires_at?: string | null;
}

interface ClaudeOverageSpendLimit {
  is_enabled?: boolean | null;
  monthly_credit_limit?: number | null;
  used_credits?: number | null;
  currency?: string | null;
}

export interface ClaudeUsageResponse {
  five_hour?: UsageWindow | null;
  seven_day?: UsageWindow | null;
  seven_day_sonnet?: UsageWindow | null;
  seven_day_opus?: UsageWindow | null;
  extra_usage?: ClaudeExtraUsage | null;
  spend?: ClaudeSpend | null;
  /**
   * Attached by the scraper: usage-credit balance from the prepaid endpoint.
   * The OAuth usage payload hides it when extra usage is off, so this is the
   * only source for a purchased-but-disabled balance.
   */
  prepaid?: ClaudePrepaidCredits | null;
  overage?: ClaudeOverageSpendLimit | null;
}

const CLAUDE_CREDENTIALS = () =>
  process.env.CLAUDE_CREDENTIALS_PATH ?? path.join(os.homedir(), '.claude', '.credentials.json');
const CLAUDE_CONFIG = () =>
  process.env.CLAUDE_CONFIG_PATH ?? path.join(os.homedir(), '.claude.json');

// -----------------------------------------------------------------------------
// Last-known-usage cache + rate limiting
// -----------------------------------------------------------------------------
// api.anthropic.com/api/oauth/usage rate-limits aggressively. A full scrape can
// run far more often than that (the daemon every 60s, and each `llmquota
// --refresh` spawns a one-shot scrape), so a transient 429 must not blank the
// card. Keep the last good payload on disk and back off after a rate limit.
const CACHE_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../../../data/claude-usage-cache.json',
);

export interface ClaudeUsageCache {
  fetched_at: string;
  source: string;
  usage: ClaudeUsageResponse | null;
  /** When set and in the future, do not call the usage endpoint. */
  retry_at?: string;
  /** Human-readable reason for the last failure (shown on the card). */
  last_error?: string;
}

const MIN_FETCH_INTERVAL_MS = Math.max(
  0,
  Number(process.env.CLAUDE_MIN_FETCH_INTERVAL_MS ?? 5 * 60_000),
);
const RATE_LIMIT_BACKOFF_MS = Math.max(
  0,
  Number(process.env.CLAUDE_RATE_LIMIT_BACKOFF_MS ?? 10 * 60_000),
);
const CACHE_MAX_AGE_MS = Math.max(
  0,
  Number(process.env.CLAUDE_CACHE_MAX_AGE_MS ?? 6 * 3_600_000),
);

function readCache(): ClaudeUsageCache | null {
  const parsed = readJson<ClaudeUsageCache>(CACHE_PATH);
  return parsed?.fetched_at ? parsed : null;
}

function writeCache(cache: ClaudeUsageCache): void {
  try {
    writeJsonAtomic(CACHE_PATH, cache);
  } catch (err) {
    console.warn('[claude] failed to write usage cache:', err);
  }
}

function cacheAgeMs(cache: ClaudeUsageCache, now: number): number {
  const t = Date.parse(cache.fetched_at);
  return Number.isFinite(t) ? now - t : Number.POSITIVE_INFINITY;
}

/** The scraper only renders these two windows; a cache without them is useless. */
function hasWindows(usage: ClaudeUsageResponse | null | undefined): boolean {
  return !!(usage?.five_hour?.resets_at || usage?.seven_day?.resets_at);
}

/** Compact timestamp for the row label, e.g. "Nov 10, 10:14 AM". */
function shortTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

// -----------------------------------------------------------------------------
// OAuth token management (self-refreshing)
// -----------------------------------------------------------------------------
// Claude Code access tokens live only a few hours and are normally refreshed by
// the `claude` CLI when *it* runs. This dashboard may run for days without the
// CLI being launched, so it refreshes the token itself using the refresh token
// in ~/.claude/.credentials.json, and writes the rotated pair back so the CLI
// stays logged in. Refresh tokens ROTATE: every refresh invalidates the old one,
// so the write-back is atomic and the whole refresh is guarded by a lock file
// (the daemon and one-shot `--refresh` scrapes can run concurrently).
const OAUTH_TOKEN_URL = 'https://platform.claude.com/v1/oauth/token';
// Public client id of the Claude Code app — no client secret is involved.
const OAUTH_CLIENT_ID = '9d1c250a-e61b-44d9-88ed-5944d1962f5e';
const REFRESH_SKEW_MS = 5 * 60_000;
const REFRESH_LOCK_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../../../data/claude-refresh.lock',
);
const LOGIN_HINT = 'Claude login expired — run `claude`, then /login, once';

/** Thrown when the stored login can no longer be refreshed automatically. */
export class ClaudeAuthError extends Error {}

interface StoredOauth {
  accessToken?: string;
  refreshToken?: string;
  expiresAt?: number;
  scopes?: string[];
  [k: string]: unknown;
}

function readCredsFile(): { raw: Record<string, unknown>; oauth: StoredOauth } | null {
  const raw = readJson<Record<string, unknown>>(CLAUDE_CREDENTIALS());
  if (!raw) return null;
  const oauth = raw.claudeAiOauth as StoredOauth | undefined;
  return oauth ? { raw, oauth } : null;
}

function writeCredsFile(raw: Record<string, unknown>): void {
  writeJsonAtomic(CLAUDE_CREDENTIALS(), raw, { mode: 0o600, pretty: false });
}

function tokenIsFresh(o: StoredOauth | undefined): boolean {
  return !!(o?.accessToken && (!o.expiresAt || o.expiresAt - REFRESH_SKEW_MS > Date.now()));
}

/** POST a form body to the OAuth endpoint with curl (body via stdin, so the
 *  refresh token never shows up in a process listing). Unlike the claude.ai web
 *  endpoint, platform.claude.com is not behind the same Cloudflare
 *  TLS-fingerprint filter; curl is kept here for the stdin body. */
function curlPostForm(url: string, form: string): Promise<{ status: number; body: string }> {
  return new Promise((resolve, reject) => {
    const child = spawn(
      'curl',
      ['-sS', '-m', '20', '-w', '\n%{http_code}', '-X', 'POST', url,
       '-H', 'Content-Type: application/x-www-form-urlencoded',
       `-H`, `User-Agent: llmquota/${APP_VERSION} (personal local usage tracker)`,
       '--data-binary', '@-'],
      { stdio: ['pipe', 'pipe', 'pipe'] },
    );
    let out = '';
    let err = '';
    child.stdout.on('data', (d) => (out += d));
    child.stderr.on('data', (d) => (err += d));
    child.on('error', reject);
    child.on('close', (code) => {
      if (code !== 0) return reject(new Error(`curl exited ${code}: ${err.trim().slice(0, 200)}`));
      const lines = out.split('\n');
      const status = Number(lines.pop()?.trim() ?? '0');
      resolve({ status, body: lines.join('\n').trim() });
    });
    child.stdin.end(form);
  });
}

const CLAUDE_OAUTH_REFRESH: OauthRefreshSpec<{ raw: Record<string, unknown>; oauth: StoredOauth }> = {
  read: readCredsFile,
  write: (cred) => writeCredsFile({ ...cred.raw, claudeAiOauth: cred.oauth }),
  buildForm: (cred) =>
    new URLSearchParams({
      grant_type: 'refresh_token',
      refresh_token: cred.oauth.refreshToken!,
      client_id: OAUTH_CLIENT_ID,
    }).toString(),
  postForm: (form) => curlPostForm(OAUTH_TOKEN_URL, form),
  isFresh: (cred) => tokenIsFresh(cred.oauth),
  accessToken: (cred) => cred.oauth.accessToken,
  refreshToken: (cred) => cred.oauth.refreshToken,
  lockPath: REFRESH_LOCK_PATH,
  lockTimeoutMessage: 'timed out waiting for Claude token refresh lock',
  noLogin: () => null,
  noRefreshTokenError: () => new ClaudeAuthError(`${LOGIN_HINT} (no refresh token stored)`),
  rejectedError: (status) =>
    // invalid_grant: refresh token revoked/rotated elsewhere — needs a real login.
    new ClaudeAuthError(`${LOGIN_HINT} (refresh rejected, HTTP ${status})`),
  httpError: (status) => new Error(`Claude token refresh failed: HTTP ${status}`),
  applyResponse: (cred, body) => {
    const tok = JSON.parse(body) as {
      access_token?: string;
      refresh_token?: string;
      expires_in?: number;
      scope?: string;
    };
    if (!tok.access_token) throw new Error('Claude token refresh returned no access_token');
    const next: StoredOauth = {
      ...cred.oauth,
      accessToken: tok.access_token,
      refreshToken: tok.refresh_token ?? cred.oauth.refreshToken,
      expiresAt: Date.now() + (tok.expires_in ?? 3600) * 1000,
    };
    if (tok.scope) next.scopes = tok.scope.split(' ').filter(Boolean);
    return { raw: cred.raw, oauth: next };
  },
  logTag: 'claude',
  expiryLog: (cred) => new Date(cred.oauth.expiresAt!).toISOString(),
};

/**
 * Return a usable OAuth access token, refreshing (and persisting) it when it is
 * expired or about to be. `force` refreshes even if the stored token looks
 * valid — used after the API rejects it with 401/403.
 * Returns null when there is no OAuth login at all; throws ClaudeAuthError when
 * a login exists but cannot be refreshed.
 */
export async function getOauthToken(force = false): Promise<string | null> {
  if (process.env.CLAUDE_CODE_OAUTH_TOKEN) return process.env.CLAUDE_CODE_OAUTH_TOKEN;
  return refreshOauthToken(CLAUDE_OAUTH_REFRESH, force);
}

/** Read the Claude org UUID (needed for the claude.ai web endpoint). */
function readOrgUuid(): string | null {
  if (process.env.CLAUDE_ORG_UUID) return process.env.CLAUDE_ORG_UUID;
  const parsed = readJson<{ oauthAccount?: { organizationUuid?: string } }>(CLAUDE_CONFIG());
  return parsed?.oauthAccount?.organizationUuid ?? null;
}

async function fetchOauthUsage(token: string): Promise<ClaudeUsageResponse> {
  return httpJson<ClaudeUsageResponse>('https://api.anthropic.com/api/oauth/usage', {
    headers: {
      Authorization: `Bearer ${token}`,
      'anthropic-beta': 'oauth-2025-04-20',
      'Content-Type': 'application/json',
    },
  });
}

/**
 * Purchased usage credits, independent of whether extra usage is switched on.
 * `api.anthropic.com/api/oauth/usage` blanks `spend.balance` and
 * `extra_usage.*` when the toggle is off, so this is the only way to show a
 * balance that exists but is currently disabled. Needs the org UUID (from
 * ~/.claude.json or CLAUDE_ORG_UUID).
 */
async function fetchOauthPrepaidCredits(
  token: string,
  orgUuid: string,
): Promise<ClaudePrepaidCredits> {
  return httpJson<ClaudePrepaidCredits>(
    `https://api.anthropic.com/api/oauth/organizations/${orgUuid}/prepaid/credits`,
    {
      headers: {
        Authorization: `Bearer ${token}`,
        'anthropic-beta': 'oauth-2025-04-20',
        'Content-Type': 'application/json',
      },
    },
  );
}

/** Escape a session key as a single curl `-K` config line (stdin only). */
export function buildCurlCookieConfig(sessionKey: string): string {
  if (/[\r\n\0]/.test(sessionKey)) {
    throw new Error('CLAUDE_SESSION_KEY must not contain line breaks or NUL bytes');
  }
  const escaped = sessionKey.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
  return `header = "Cookie: sessionKey=${escaped}"\n`;
}

export function redactSecret(text: string, secret?: string): string {
  return secret ? text.split(secret).join('<redacted>') : text;
}

export async function curlGetJson<T>(url: string, sessionKey: string): Promise<T> {
  // claude.ai sits behind Cloudflare, whose bot protection 403s Node's
  // `fetch` (undici TLS fingerprint). Plain curl passes, so shell out to it
  // for the claude.ai web endpoint. The cookie goes via `-K -` config on stdin:
  // putting it in argv leaks it to process listings AND to Node's execFile
  // rejection message / `.cmd`, which lands verbatim in service.log.
  const stdout = await new Promise<string>((resolve, reject) => {
    const child = spawn(
      'curl',
      [
        '-sS',
        '-m', '15',
        '-w', '\n%{http_code}',
        url,
        '-H', 'Content-Type: application/json',
        '-H', `User-Agent: llmquota/${APP_VERSION} (personal local usage tracker)`,
        '-K', '-',
      ],
      { stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true },
    );
    let out = '';
    let err = '';
    let size = 0;
    let tooBig = false;
    child.stdout.on('data', (d: Buffer) => {
      if (tooBig) return;
      size += d.length;
      if (size > 2 * 1024 * 1024) {
        tooBig = true;
        child.kill();
        return;
      }
      out += d.toString('utf8');
    });
    child.stderr.on('data', (d: Buffer) => {
      err = (err + d.toString('utf8')).slice(-4096);
    });
    // If curl exits before reading the config, an EPIPE on stdin is expected;
    // `close` below reports the real exit status.
    child.stdin.on('error', () => {});
    child.on('error', (e) => {
      reject(new Error(redactSecret(`curl failed to start: ${e.message}`, sessionKey)));
    });
    child.on('close', (code) => {
      if (tooBig) return reject(new Error('curl output exceeded 2 MiB'));
      if (code !== 0) {
        const detail = redactSecret(err.trim().slice(0, 200), sessionKey);
        return reject(new Error(`curl exited ${code ?? 'signal'}${detail ? `: ${detail}` : ''}`));
      }
      resolve(out);
    });
    child.stdin.end(buildCurlCookieConfig(sessionKey));
  });
  const lines = stdout.split('\n');
  const status = Number(lines.pop()?.trim() ?? '0');
  const body = lines.join('\n').trim();
  if (status < 200 || status >= 300) {
    const err = new Error(`HTTP ${status} from ${url}: ${redactSecret(body.slice(0, 200), sessionKey)}`) as Error & {
      status?: number;
    };
    err.status = status;
    throw err;
  }
  return JSON.parse(body) as T;
}

async function fetchWebUsage(sessionKey: string, orgUuid: string): Promise<ClaudeUsageResponse> {
  const base = `https://claude.ai/api/organizations/${orgUuid}`;
  const usage = await curlGetJson<ClaudeUsageResponse>(`${base}/usage`, sessionKey);
  const [prepaidRes, overageRes] = await Promise.allSettled([
    curlGetJson<ClaudePrepaidCredits>(`${base}/prepaid/credits`, sessionKey),
    curlGetJson<ClaudeOverageSpendLimit>(`${base}/overage_spend_limit`, sessionKey),
  ]);
  if (prepaidRes.status === 'fulfilled' && prepaidRes.value) usage.prepaid = prepaidRes.value;
  if (overageRes.status === 'fulfilled' && overageRes.value) usage.overage = overageRes.value;
  return usage;
}

function resetSeconds(w: UsageWindow): number {
  return resetSecondsFrom({ iso: w.resets_at ?? undefined }).seconds;
}

function windowBucket(
  modelId: string,
  windowLabel: string,
  displayName: string,
  tier: 'rolling_window' | 'periodic_fixed',
  hours: number,
  w: UsageWindow,
  note: string,
  lastUpdated: string = new Date().toISOString(),
): RawBucket {
  return planWindowBucket({
    provider: 'anthropic',
    model_id: modelId,
    display_name: displayName,
    window_label: windowLabel,
    tier_type: tier,
    used_pct: roundPct(w.utilization),
    reset_in_seconds: resetSeconds(w),
    limit_window_hours: hours,
    resets_at: w.resets_at ?? undefined,
    limit_label: note,
    last_updated: lastUpdated,
    notes: note,
  });
}

function parseScaledUnits(
  val: number | null | undefined,
  decimalPlaces?: number | null,
): number | undefined {
  if (val === null || val === undefined) return undefined;
  return parseMinorMoney({ amount_minor: val, exponent: decimalPlaces });
}

/**
 * Purchased usage-credit balance in USD. This is the number shown under
 * claude.ai/settings/billing and it survives the extra-usage toggle being off,
 * unlike `spend.balance` / `extra_usage.*` (which the usage endpoint blanks).
 */
function parsePrepaidCredits(p?: ClaudePrepaidCredits | null): number | undefined {
  if (!p) return undefined;
  const fromMinor = parseMinorMoney(p.balance?.credits);
  if (fromMinor !== undefined) return fromMinor;
  // The claude.ai web variant of this endpoint returns the same minor units in
  // a flat `amount` field.
  if (typeof p.amount === 'number' && Number.isFinite(p.amount)) {
    return roundMoney(p.amount / 100);
  }
  if (typeof p.balance_credits === 'number' && Number.isFinite(p.balance_credits)) {
    return roundMoney(p.balance_credits, 2);
  }
  return undefined;
}

function buildBackupBucket(usage: ClaudeUsageResponse, lastUpdated: string): RawBucket {
  const extra = usage.extra_usage;
  const spend = usage.spend;
  const overage = usage.overage;
  const prepaidUsd = parsePrepaidCredits(usage.prepaid);

  // The prepaid endpoint wins: it reports the purchased balance even while the
  // extra-usage toggle is off, which is exactly when `spend.balance` is null.
  const balanceUsd = prepaidUsd ?? parseMinorMoney(spend?.balance);
  const spendUsd =
    parseMinorMoney(spend?.used) ??
    parseScaledUnits(extra?.used_credits, extra?.decimal_places) ??
    parseScaledUnits(overage?.used_credits, 2);
  const limitUsd =
    parseMinorMoney(spend?.limit) ??
    parseMinorMoney(spend?.cap) ??
    parseScaledUnits(extra?.monthly_limit, extra?.decimal_places) ??
    parseScaledUnits(overage?.monthly_credit_limit, 2);

  const enabled =
    spend?.enabled === true || extra?.is_enabled === true || overage?.is_enabled === true;
  const disabledReason = spend?.disabled_reason ?? extra?.disabled_reason ?? undefined;

  if (balanceUsd !== undefined) {
    const capPart = limitUsd !== undefined ? `$${limitUsd.toFixed(2)} monthly cap` : undefined;
    // A balance can exist while the toggle is off (purchased credits). Say so;
    // the number is real, it just is not being spent yet.
    const offPart = !enabled
      ? disabledReason
        ? `extra usage disabled (${disabledReason})`
        : 'extra usage off'
      : undefined;
    const label = [capPart, offPart].filter(Boolean).join(' · ') || 'Usage credits · prepaid';
    return meteredBucket({
      model_id: 'claude-backup',
      provider: 'anthropic',
      display_name: 'Claude · Usage credits (backup)',
      window_label: 'backup balance',
      balance_usd: balanceUsd,
      // The toggle decides whether the balance can actually be spent; the
      // dashboard must not count off-balance credits as paid headroom.
      backup_enabled: enabled,
      // Spend only makes sense while extra usage is on; off-balance credits
      // are a balance, not a spend.
      spend_usd: enabled ? spendUsd : undefined,
      limit_label: label,
      last_updated: lastUpdated,
      notes: enabled
        ? 'Claude usage credits (used after the plan quota)'
        : 'Claude usage credits — extra usage is currently turned off',
    });
  }

  if (enabled) {
    const used = spendUsd ?? 0;
    const capPart = limitUsd !== undefined ? `$${limitUsd.toFixed(2)} monthly cap` : 'Extra usage enabled';
    const leftPart =
      limitUsd !== undefined ? `$${Math.max(0, limitUsd - used).toFixed(2)} cap left` : undefined;
    return meteredBucket({
      model_id: 'claude-backup',
      provider: 'anthropic',
      display_name: 'Claude · Extra usage (backup)',
      window_label: 'backup balance',
      spend_usd: used,
      backup_enabled: true,
      limit_label: [capPart, leftPart].filter(Boolean).join(' · '),
      last_updated: lastUpdated,
      notes: 'Claude extra usage (pay-as-you-go after the plan quota)',
    });
  }

  const reason = extra?.user_disabled
    ? 'extra usage disabled by user'
    : disabledReason
      ? `extra usage disabled (${disabledReason})`
      : spend != null || extra != null
        ? 'extra usage not enabled'
        : 'not reported by provider';

  return unavailableBucket({
    model_id: 'claude-backup',
    provider: 'anthropic',
    display_name: 'Claude · Backup balance',
    window_label: 'backup balance',
    tier_type: 'metered',
    reason,
  });
}

function buildBuckets(
  usage: ClaudeUsageResponse,
  source: string,
  lastUpdated: string,
  note: string = source,
): RawBucket[] {
  const buckets: RawBucket[] = [];

  // The 5h session only exists while you are using Claude: it starts on the
  // first message and lasts 5h. Between sessions the endpoint reports
  // `five_hour: { utilization: 0, resets_at: null }`, and a cached payload can
  // outlive its own session (`resets_at` in the past). Both mean "no session
  // running — the full 5h allowance is there", so render an idle row rather
  // than dropping it (which reconcileCardWindows() turns into UNAVAILABLE
  // "not reported by provider" for most of the day).
  if (usage.five_hour) {
    const fh = usage.five_hour;
    const resetTs = fh.resets_at ? Date.parse(fh.resets_at) : NaN;
    const expired = Number.isFinite(resetTs) && resetTs <= Date.now();
    if (fh.resets_at && !expired) {
      buckets.push(
        windowBucket('claude-5h', '5h session', 'Claude · 5-hour session', 'rolling_window', 5, fh, note, lastUpdated),
      );
    } else {
      const idleNote = `no active session — 5h window starts on next message · ${note}`;
      const idle = windowBucket(
        'claude-5h',
        '5h session',
        'Claude · 5-hour session',
        'rolling_window',
        5,
        // An expired session has rolled over: its old utilization no longer applies.
        { utilization: expired ? 0 : fh.utilization ?? 0, resets_at: null },
        idleNote,
        lastUpdated,
      );
      // Nothing is counting down; a fresh session would run the full 5h.
      idle.capacity.reset_in_seconds = 5 * 3600;
      buckets.push(idle);
    }
  }

  // Anthropic reports a window with `resets_at: null` when there is no active
  // window (e.g. the weekly cap is exhausted). Rendering that as a 0% window
  // makes the calculator call it CRITICAL and mark it ★ NEXT, so skip it.
  if (usage.seven_day?.resets_at) {
    buckets.push(
      windowBucket(
        'claude-weekly',
        'Weekly',
        'Claude · Weekly (all models)',
        'periodic_fixed',
        168,
        usage.seven_day,
        note,
        lastUpdated,
      ),
    );
  }

  if (buckets.length > 0 || usage.spend != null || usage.extra_usage != null || usage.prepaid != null) {
    const backup = buildBackupBucket(usage, lastUpdated);
    if (buckets.length > 0 || !backup.unavailable) {
      buckets.push(backup);
    }
  }

  return buckets;
}

const USAGE_UNAVAILABLE_SPEC = {
  model_id: 'claude-usage',
  provider: 'anthropic',
  display_name: 'Claude',
  tier_type: 'rolling_window',
} as const;

const unavailable = unavailableFactory(USAGE_UNAVAILABLE_SPEC);

export interface ClaudeScraperDeps {
  readCache?: () => ClaudeUsageCache | null;
  writeCache?: (cache: ClaudeUsageCache) => void;
  getOauthToken?: (force?: boolean) => Promise<string | null>;
  fetchOauthUsage?: (token: string) => Promise<ClaudeUsageResponse>;
  fetchWebUsage?: (sessionKey: string, orgUuid: string) => Promise<ClaudeUsageResponse>;
  readOrgUuid?: () => string | null;
  nowMs?: () => number;
}

export type ClaudeCacheReason = 'backoff' | 'min_interval' | 'fetch_failed';

export interface ClaudeScrapeResult {
  buckets: RawBucket[];
  cached: boolean;
  cacheReason?: ClaudeCacheReason;
  fetchedAt?: string;
  retryAt?: string;
}

/**
 * `force` (per-card manual Refresh) skips the MIN_FETCH_INTERVAL_MS cache only;
 * an active `retry_at` backoff from a 429 or auth failure still wins so a manual
 * click cannot hammer Anthropic into a fresh 10-minute lockout.
 */
export async function scrapeClaudeWithMeta(
  opts: { force?: boolean; deps?: ClaudeScraperDeps } = {},
): Promise<ClaudeScrapeResult> {
  const deps = opts.deps ?? {};
  const readCacheFn = deps.readCache ?? readCache;
  const writeCacheFn = deps.writeCache ?? writeCache;
  const nowMsFn = deps.nowMs ?? (() => Date.now());
  const getOauthTokenFn = deps.getOauthToken ?? getOauthToken;
  const fetchOauthUsageFn = deps.fetchOauthUsage ?? fetchOauthUsage;
  const fetchWebUsageFn = deps.fetchWebUsage ?? fetchWebUsage;
  const readOrgUuidFn = deps.readOrgUuid ?? readOrgUuid;

  const cache = readCacheFn();
  const now = nowMsFn();
  const cacheIsFresh = !!(
    cache?.usage &&
    hasWindows(cache.usage) &&
    cacheAgeMs(cache, now) <= CACHE_MAX_AGE_MS
  );
  const retryAt = cache?.retry_at ? Date.parse(cache.retry_at) : NaN;

  // 1. Still backing off from a previous failure (429 or a dead login) — skip
  //    the network entirely. This check must run before getOauthToken(): an
  //    expired refresh token would otherwise be re-submitted to the OAuth
  //    endpoint on every tick (once a minute from the daemon), which the
  //    backoff exists to prevent.
  if (cache && Number.isFinite(retryAt) && retryAt > now) {
    if (cacheIsFresh && cache.usage) {
      return {
        buckets: buildBuckets(
          cache.usage,
          cache.source,
          cache.fetched_at,
          `cached ${shortTime(cache.fetched_at)} · rate limited`,
        ),
        cached: true,
        cacheReason: 'backoff',
        fetchedAt: cache.fetched_at,
        ...(cache.retry_at !== undefined ? { retryAt: cache.retry_at } : {}),
      };
    }
    return {
      buckets: [
        unavailable(
          `${cache.last_error ?? 'Claude usage rate limited'} — retrying after ${shortTime(cache.retry_at!)}`,
        ),
      ],
      cached: false,
    };
  }

  let oauth: string | null = null;
  let authProblem: string | null = null;
  try {
    oauth = await getOauthTokenFn();
  } catch (err) {
    authProblem = (err as Error).message;
    console.warn('[claude] OAuth unavailable:', authProblem);
  }
  const sessionKey = process.env.CLAUDE_SESSION_KEY;
  const orgUuid = readOrgUuidFn();

  if (!oauth && !(sessionKey && orgUuid)) {
    const reason = authProblem
      ? authProblem
      : !orgUuid
      ? 'no Claude org UUID — log into Claude Code once, or set CLAUDE_ORG_UUID'
      : 'no Claude credential — set CLAUDE_SESSION_KEY (claude.ai cookie) or CLAUDE_CODE_OAUTH_TOKEN';
    return { buckets: [unavailable(reason, { window_label: 'plan windows' })], cached: false };
  }

  // 2. Poll at most once per MIN_FETCH_INTERVAL_MS, however often the scraper
  //    is invoked — except when a user explicitly presses Refresh on the card.
  const lastGood = cache ? Date.parse(cache.fetched_at) : NaN;
  if (
    !opts.force &&
    cacheIsFresh &&
    cache?.usage &&
    Number.isFinite(lastGood) &&
    now - lastGood < MIN_FETCH_INTERVAL_MS
  ) {
    return {
      buckets: buildBuckets(cache.usage, cache.source, cache.fetched_at, `cached ${shortTime(cache.fetched_at)}`),
      cached: true,
      cacheReason: 'min_interval',
      fetchedAt: cache.fetched_at,
    };
  }

  let usage: ClaudeUsageResponse | null = null;
  let source = '';

  try {
    if (oauth) {
      try {
        usage = await fetchOauthUsageFn(oauth);
      } catch (e) {
        const st = (e as { status?: number }).status;
        // Token rejected despite looking valid (revoked / clock skew): refresh once and retry.
        if ((st === 401 || st === 403) && !process.env.CLAUDE_CODE_OAUTH_TOKEN) {
          oauth = await getOauthTokenFn(true);
          usage = await fetchOauthUsageFn(oauth!);
        } else {
          throw e;
        }
      }
      source = 'OAuth (Claude Code token)';
      // Purchased credits live behind a separate endpoint: the usage payload
      // blanks `spend.balance` / `extra_usage.*` while extra usage is off, so
      // this is the only way to show a balance that exists but is disabled.
      // Non-fatal — the plan windows are already usable.
      if (usage && oauth && orgUuid) {
        try {
          usage.prepaid = await fetchOauthPrepaidCredits(oauth, orgUuid);
        } catch (err) {
          console.warn('[claude] prepaid credits fetch failed:', (err as Error).message);
        }
      }
    } else if (sessionKey && orgUuid) {
      usage = await fetchWebUsageFn(sessionKey, orgUuid);
      source = 'claude.ai web session';
    }
  } catch (err) {
    const safeMessage = redactSecret((err as Error)?.message ?? String(err), sessionKey);
    console.warn('[claude] usage fetch failed:', safeMessage);

    const status = (err as { status?: number }).status;
    const isAuthFailure = err instanceof ClaudeAuthError || status === 401 || status === 403;
    // 429 needs a real backoff; network errors / 5xx are worth retrying soon.
    const transient = status === 429 || status === undefined || status >= 500;
    // Don't hammer the token endpoint every minute with a dead login.
    const AUTH_BACKOFF_MS = 2 * 60_000;
    const friendly = isAuthFailure
      ? (err instanceof ClaudeAuthError ? err.message : authProblem ?? LOGIN_HINT)
      : undefined;
    const nextRetryAt = transient
      ? new Date(now + RATE_LIMIT_BACKOFF_MS).toISOString()
      : isAuthFailure
        ? new Date(now + AUTH_BACKOFF_MS).toISOString()
        : cache?.retry_at;

    writeCacheFn({
      fetched_at: cache?.fetched_at ?? new Date(now).toISOString(),
      source: cache?.source ?? '',
      usage: cache?.usage ?? null,
      ...(nextRetryAt !== undefined ? { retry_at: nextRetryAt } : {}),
      last_error: friendly,
    });

    if (transient && cacheIsFresh && cache?.usage) {
      return {
        buckets: buildBuckets(
          cache.usage,
          cache.source,
          cache.fetched_at,
          `cached ${shortTime(cache.fetched_at)} · fetch failed`,
        ),
        cached: true,
        cacheReason: 'fetch_failed',
        fetchedAt: cache.fetched_at,
        ...(nextRetryAt !== undefined ? { retryAt: nextRetryAt } : {}),
      };
    }

    return { buckets: [unavailable(friendly ?? `Claude usage fetch failed — ${safeMessage}`)], cached: false };
  }

  if (!usage) {
    return {
      buckets: [
        unavailable(
          'no Claude credential — set CLAUDE_SESSION_KEY (claude.ai cookie) or CLAUDE_CODE_OAUTH_TOKEN',
          { window_label: 'plan windows' },
        ),
      ],
      cached: false,
    };
  }

  const fetchedAt = new Date(now).toISOString();
  writeCacheFn({ fetched_at: fetchedAt, source, usage });

  const buckets = buildBuckets(usage, source, fetchedAt);
  if (buckets.length === 0) {
    return {
      buckets: [unavailable('Claude reported no plan windows for this account', { window_label: 'plan windows' })],
      cached: false,
    };
  }

  return { buckets, cached: false, fetchedAt };
}

export async function scrapeClaude(): Promise<RawBucket[]> {
  return (await scrapeClaudeWithMeta()).buckets;
}
