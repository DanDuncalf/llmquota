// =============================================================================
// Moonshot / Kimi Code scraper  (Kimi Code Plan)
// =============================================================================
//   GET https://api.kimi.com/coding/v1/usages
//   Authorization: Bearer <KIMI_API_KEY>      (a Kimi *Code* key: sk-kimi-…)
//
// Response gives both a clean normalized form and raw windows:
//
//   "usages": {
//     "limit_5h": { "used_ratio": 0.3281, "reset_time": "…Z" },
//     "limit_7d": { "used_ratio": 0.152,  "reset_time": "…Z" },
//     "limit_month_total": { "used_ratio": 0.42, "reset_time": "…Z" },
//     "limit_month_code":  { "used_ratio": 0.11, "reset_time": "…Z" }
//   }
//
// Legacy plans also carry a monthly cap (`limit_month_total`; `limit_month_code`
// is its Code-only share). It stacks with the 5h/weekly barriers: when the
// monthly bar is spent the account is cooled down even if both shorter bars
// still have room. The Code endpoint does not always include that field, so we
// fall back to the Kimi web Subscription page endpoint (`GetSubscriptionStats`,
// whose `subscriptionBalance.amountUsedRatio` is the shared monthly total).
//
// The same response also carries the backup wallet used when the plan runs
// out (booster_wallet). Its balance amounts are micro-cents, i.e. 1e-8 USD
// (amount 1e9 = $10.00), NOT micro-USD — dividing by 1e6 overstates the
// wallet by 100x. The separate `monthlyUsed.priceInCents` is plain cents:
//
//   "booster_wallet": {
//     "balance": { "amount": "1000000000", "amountLeft": "465710000",
//                  "unit": "UNIT_CURRENCY" },
//     "monthlyUsed": { "currency": "USD", "priceInCents": "513" },
//     "grantMoneyLeft": { "currency": "USD", "priceInCents": "200" },
//     "grantMoneyTotal": { "currency": "USD", "priceInCents": "200" },
//     "allowTopup": true
//   }
//
// We show amountLeft as a metered backup row so the pay-as-you-go fallback is
// visible next to the plan windows. `amountLeft` excludes `grantMoneyLeft`
// (the promotional bonus — plain cents, unlike the micro-cent wallet), so the
// bonus has to be added back or the card under-reports the usable balance.
// The API omits zero-valued fields: a drained booster reports `amount` but no
// `amountLeft`, which means $0 remaining (not "unavailable"); a still-funded
// wallet always includes it.
//
// We prefer `usages` (used_ratio is already 0-1) and fall back to
// `limits[]` + `usage` (string limit/used) for older/newer shapes.
//
// Credentials: a KIMI_API_KEY / MOONSHOT_API_KEY (Kimi *Code* key, sk-kimi-…)
// is used if set. Otherwise we read the Kimi Code CLI's own OAuth login from
// <data-root>/credentials/kimi-code.json — the stored access token is itself
// accepted as Bearer here, and the scraper refreshes it via the CLI's OAuth
// endpoint when it has expired (see below). That is what keeps this card alive
// when no Kimi session has run for a while: the env var KIMI_API_KEY only
// exists inside a live Kimi session, but the CLI's credential file persists.
//
// NOTE: Kimi *Code* keys only work against api.kimi.com/coding/v1 — a
// platform.moonshot.ai key returns 401 here.
// =============================================================================

import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import type { RawBucket } from './base.js';
import {
  decodeJwt,
  httpJson,
  unavailableBucket,
  HttpError,
  parseNumeric,
  planWindowBucket,
  resetSecondsFrom,
} from './base.js';
import { readJson, refreshOauthToken, withFileLock, writeJsonAtomic } from './credentials.js';
import type { OauthRefreshSpec } from './credentials.js';

const ENDPOINT = process.env.KIMI_USAGE_ENDPOINT ?? 'https://api.kimi.com/coding/v1/usages';

interface RatioWindow {
  used_ratio: number;
  reset_time?: string;
}

interface RawWindow {
  limit?: string | number;
  used?: string | number;
  remaining?: string | number;
  resetTime?: string;
}

interface KimiUsageResponse {
  usages?: {
    limit_5h?: RatioWindow;
    limit_7d?: RatioWindow;
    limit_month_total?: RatioWindow;
    limit_month_code?: RatioWindow;
    [key: string]: RatioWindow | undefined;
  };
  usage?: RawWindow;
  limits?: Array<{
    window?: { duration?: number; timeUnit?: string };
    detail?: RawWindow;
  }>;
  booster_wallet?: BoosterWallet;
}

interface Money {
  currency?: string;
  priceInCents?: string | number;
}

interface BoosterWallet {
  balance?: {
    feature?: string;
    type?: string;
    amount?: string | number;
    amountLeft?: string | number;
    unit?: string;
    periodStart?: string;
    periodEnd?: string;
  };
  status?: string;
  allowTopup?: boolean;
  topupLimit?: Money;
  monthlyUsed?: Money;
  // Promotional credits, tracked separately from balance.amountLeft and
  // denominated in plain cents. They are spendable on top of the wallet.
  grantMoneyLeft?: Money;
  grantMoneyTotal?: Money;
}

// 1 unit = 1e-6 cent = 1e-8 USD  →  100,000,000 units per dollar.
const WALLET_UNITS_PER_USD = 100_000_000;

function usdFromWalletUnits(v: string | number | undefined): number | undefined {
  const n = Number(v);
  if (!Number.isFinite(n)) return undefined;
  return Math.round((n / WALLET_UNITS_PER_USD) * 100) / 100;
}

function usdFromCents(v: string | number | undefined): number | undefined {
  const n = Number(v);
  if (!Number.isFinite(n)) return undefined;
  return Math.round(n) / 100;
}

function usd(n: number): string {
  return n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

function currentPeriod(): string {
  const d = new Date();
  return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, '0')}`;
}

function resetSeconds(iso: string | undefined): { seconds: number; at?: string } {
  return resetSecondsFrom({ iso });
}

function rawToPct(w: RawWindow): number {
  const limit = parseNumeric(w.limit) ?? 0;
  const used = parseNumeric(w.used) ?? 0;
  if (limit <= 0) return 0;
  return Math.round(Math.max(0, Math.min(100, (used / limit) * 100)) * 10) / 10;
}

function ratioToPct(r: number): number {
  return Math.round(Math.max(0, Math.min(100, r * 100)) * 10) / 10;
}

function bucket(
  modelId: string,
  windowLabel: string,
  displayName: string,
  tier: 'rolling_window' | 'periodic_fixed',
  hours: number,
  usedPct: number,
  resetIso: string | undefined,
  limitLabel = 'Code Plan',
): RawBucket {
  const { seconds, at } = resetSeconds(resetIso);
  return planWindowBucket({
    provider: 'moonshot',
    model_id: modelId,
    display_name: displayName,
    window_label: windowLabel,
    tier_type: tier,
    used_pct: usedPct,
    reset_in_seconds: seconds,
    limit_window_hours: hours,
    resets_at: at,
    limit_label: limitLabel,
    notes: limitLabel,
  });
}

// -----------------------------------------------------------------------------
// OAuth credential file (self-refreshing), mirroring the Claude scraper
// -----------------------------------------------------------------------------
// The Kimi Code CLI stores its login as
// {access_token, refresh_token, expires_at, scope, token_type, expires_in} in
// <data-root>/credentials/kimi-code.json, where data-root is $KIMI_CODE_HOME,
// ~/.kimi-code (current default), or ~/.kimi (legacy — this machine's CLI
// still writes here). Access tokens live only ~15 min and are normally
// refreshed by the CLI while a session runs; with no session running the file
// goes stale, so we refresh it ourselves and write the rotated pair back
// atomically. Refresh tokens ROTATE (the old one dies on use), hence the
// lock file: the daemon and one-shot scrapes can run concurrently, and so can
// a live Kimi session — re-read under the lock and refresh only when still
// stale. The client id is the CLI's public installed-app id; no secret.
const OAUTH_TOKEN_URL = `${(
  process.env.KIMI_CODE_OAUTH_HOST ??
  process.env.KIMI_OAUTH_HOST ??
  'https://auth.kimi.com'
).replace(/\/+$/, '')}/api/oauth/token`;
const OAUTH_CLIENT_ID = '17e5f671-d194-4dfb-9706-5516cb48c098';
const REFRESH_SKEW_MS = 2 * 60_000;
const REFRESH_LOCK_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../../../data/kimi-refresh.lock',
);
const LOGIN_HINT = 'Kimi login expired — run `kimi` and /login once';

// -----------------------------------------------------------------------------
// Monthly total quota — Kimi web subscription stats
// -----------------------------------------------------------------------------
// The CLI `/usages` endpoint reports 5h + weekly (+ wallet) for this account,
// while the monthly total cap shared with Kimi web lives behind the membership
// gateway. It authenticates with the kimi.ai web user token, not the CLI OAuth
// token. A refresh token (from kimi.ai localStorage `refresh_token`) is enough:
// we exchange it at auth.kimi.com and cache the pair in `kimi-web.json` when a
// credential file exists. `KIMI_WEB_TOKEN` is the env-seeded escape hatch.
const WEB_HOST = (process.env.KIMI_WEB_HOST ?? 'https://www.kimi.ai').replace(/\/+$/, '');
const WEB_AUTH_HOST = (process.env.KIMI_WEB_AUTH_HOST ?? 'https://auth.kimi.com').replace(/\/+$/, '');
const WEB_STATS_URL = `${WEB_HOST}/apiv2/kimi.gateway.membership.v2.MembershipService/GetSubscriptionStats`;
const WEB_REFRESH_URL = `${WEB_AUTH_HOST}/api/account.gateway.v1.AuthService/RefreshToken`;
const WEB_REFRESH_LOCK_PATH = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  '../../../data/kimi-web-refresh.lock',
);

interface KimiWebCredential {
  access_token?: string;
  refresh_token?: string;
  expires_at?: number;
}

interface KimiWebBalance {
  amountUsedRatio?: number | string;
  kimiCodeUsedRatio?: number | string;
  expireTime?: string;
  upcomingExpiration?: { timestamp?: string };
  amount_used_ratio?: number | string;
  kimi_code_used_ratio?: number | string;
  expire_time?: string;
  upcoming_expiration?: { timestamp?: string };
}

interface KimiWebStats {
  subscriptionBalance?: KimiWebBalance;
  subscription_balance?: KimiWebBalance;
  notice?: { resetTime?: string; reset_time?: string };
}

let webCredentialCache: KimiWebCredential | null = null;

function kimiWebCredentialPaths(): string[] {
  if (process.env.KIMI_WEB_CREDENTIALS_PATH) return [process.env.KIMI_WEB_CREDENTIALS_PATH];
  const dirs: string[] = [];
  if (process.env.KIMI_CODE_HOME) dirs.push(process.env.KIMI_CODE_HOME);
  dirs.push(path.join(os.homedir(), '.kimi-code'), path.join(os.homedir(), '.kimi'));
  return dirs.map((dir) => path.join(dir, 'credentials', 'kimi-web.json'));
}

function readKimiWebCredential(): { cred: KimiWebCredential; file?: string } | null {
  for (const file of kimiWebCredentialPaths()) {
    const data = readJson<KimiWebCredential>(file);
    if (data && (data.access_token || data.refresh_token)) return { cred: data, file };
  }
  return null;
}

function jwtExpiry(token: string): number | undefined {
  const exp = decodeJwt(token)?.exp;
  return typeof exp === 'number' ? exp : undefined;
}

function webAccessFresh(cred: KimiWebCredential): boolean {
  if (!cred.access_token) return false;
  const exp = cred.expires_at ?? jwtExpiry(cred.access_token);
  return exp !== undefined && exp * 1000 - 60_000 > Date.now();
}

/** Web refresh tokens live months (vs 15-minute access tokens); their iat/exp
 *  span tells us which one an env token is. */
function looksLikeRefreshToken(token: string): boolean {
  const claims = decodeJwt(token);
  return (
    typeof claims?.iat === 'number' &&
    typeof claims?.exp === 'number' &&
    claims.exp - claims.iat > 86_400
  );
}

function envWebToken(): string | undefined {
  const token = (process.env.KIMI_WEB_TOKEN ?? process.env.KIMI_WEB_REFRESH_TOKEN)?.trim();
  return token || undefined;
}

async function postWebTokenRefresh(refreshToken: string): Promise<KimiWebCredential> {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 15_000);
  try {
    const res = await fetch(WEB_REFRESH_URL, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json',
        'x-msh-platform': 'web',
      },
      body: JSON.stringify({ refresh_token: refreshToken }),
      signal: ctrl.signal,
    });
    const text = await res.text();
    if (!res.ok) throw new HttpError(res.status, WEB_REFRESH_URL, text.slice(0, 400));
    const body = JSON.parse(text) as {
      accessToken?: string;
      access_token?: string;
      refreshToken?: string;
      refresh_token?: string;
    };
    const access = body.accessToken ?? body.access_token;
    if (!access) throw new Error('Kimi web token refresh returned no access token');
    const refresh = body.refreshToken ?? body.refresh_token ?? refreshToken;
    const expiresAt = jwtExpiry(access) ?? Math.floor(Date.now() / 1000) + 900;
    return { access_token: access, refresh_token: refresh, expires_at: expiresAt };
  } finally {
    clearTimeout(timer);
  }
}

async function refreshWebCredential(
  refreshToken: string,
  file: string | undefined,
): Promise<KimiWebCredential> {
  if (!file) {
    webCredentialCache = await postWebTokenRefresh(refreshToken);
    return webCredentialCache;
  }
  return withFileLock(
    WEB_REFRESH_LOCK_PATH,
    'timed out waiting for Kimi web token refresh lock',
    async () => {
      const current = readKimiWebCredential();
      if (current && webAccessFresh(current.cred)) {
        webCredentialCache = current.cred;
        return current.cred;
      }
      const next = await postWebTokenRefresh(current?.cred.refresh_token ?? refreshToken);
      writeJsonAtomic(file, next, { mode: 0o600 });
      webCredentialCache = next;
      return next;
    },
  );
}

async function resolveKimiWebAccessToken(force = false): Promise<string> {
  if (!force && webCredentialCache && webAccessFresh(webCredentialCache)) {
    return webCredentialCache.access_token!;
  }
  const envToken = envWebToken();
  const stored = readKimiWebCredential();
  if (!force && stored && webAccessFresh(stored.cred)) {
    webCredentialCache = stored.cred;
    return stored.cred.access_token!;
  }
  const storedRefresh = stored?.cred.refresh_token;
  const envRefresh = envToken && looksLikeRefreshToken(envToken) ? envToken : undefined;
  const refreshToken = storedRefresh ?? envRefresh;
  if (refreshToken) {
    const next = await refreshWebCredential(refreshToken, stored?.file);
    return next.access_token!;
  }
  if (envToken) return envToken;
  throw new Error(
    'no Kimi web session token — set KIMI_WEB_TOKEN (refresh_token from kimi.ai localStorage) or write ~/.kimi/credentials/kimi-web.json',
  );
}

async function fetchKimiWebStats(token: string): Promise<KimiWebStats> {
  return httpJson<KimiWebStats>(WEB_STATS_URL, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${token}`,
      'Content-Type': 'application/json',
      Accept: 'application/json',
      'x-msh-platform': 'web',
    },
    body: '{}',
  });
}

async function fetchKimiWebMonthly(): Promise<{
  usedPct: number;
  resetIso: string | undefined;
  codePct: number | undefined;
}> {
  let token = await resolveKimiWebAccessToken();
  let stats: KimiWebStats;
  try {
    stats = await fetchKimiWebStats(token);
  } catch (err) {
    if (!(err instanceof HttpError && err.status === 401)) throw err;
    token = await resolveKimiWebAccessToken(true);
    stats = await fetchKimiWebStats(token);
  }
  const bal = stats.subscriptionBalance ?? stats.subscription_balance;
  if (!bal) throw new Error('Kimi web stats returned no subscription balance');
  // Proto JSON omits zero-valued fields: a present balance with no ratio means
  // 0% used, not an unavailable row.
  const ratio = parseNumeric(bal.amountUsedRatio ?? bal.amount_used_ratio) ?? 0;
  const codeRatio = parseNumeric(bal.kimiCodeUsedRatio ?? bal.kimi_code_used_ratio);
  return {
    usedPct: ratioToPct(ratio),
    resetIso:
      bal.expireTime ??
      bal.expire_time ??
      bal.upcomingExpiration?.timestamp ??
      bal.upcoming_expiration?.timestamp ??
      stats.notice?.resetTime ??
      stats.notice?.reset_time,
    codePct: codeRatio !== undefined ? ratioToPct(codeRatio) : undefined,
  };
}

interface KimiCredentialFile {
  file: string;
  data: {
    access_token?: string;
    refresh_token?: string;
    expires_at?: number;
    scope?: string;
    token_type?: string;
    expires_in?: number;
    [k: string]: unknown;
  };
}

function kimiCredentialPaths(): string[] {
  if (process.env.KIMI_CREDENTIALS_PATH) return [process.env.KIMI_CREDENTIALS_PATH];
  const paths: string[] = [];
  if (process.env.KIMI_CODE_HOME) {
    paths.push(path.join(process.env.KIMI_CODE_HOME, 'credentials', 'kimi-code.json'));
  }
  paths.push(path.join(os.homedir(), '.kimi-code', 'credentials', 'kimi-code.json'));
  paths.push(path.join(os.homedir(), '.kimi', 'credentials', 'kimi-code.json'));
  return paths;
}

/** First credential file that actually holds a token (some slots are emptied
 *  leftovers from the CLI's data-root migration — existence alone proves
 *  nothing). */
function readKimiCredential(): KimiCredentialFile | null {
  for (const file of kimiCredentialPaths()) {
    const data = readJson<KimiCredentialFile['data']>(file);
    if (data && (data.access_token || data.refresh_token)) return { file, data };
  }
  return null;
}

function writeKimiCredential(cred: KimiCredentialFile): void {
  writeJsonAtomic(cred.file, cred.data, { mode: 0o600 });
}

function tokenIsFresh(data: KimiCredentialFile['data']): boolean {
  return (
    !!data.access_token &&
    (data.expires_at === undefined || data.expires_at * 1000 - REFRESH_SKEW_MS > Date.now())
  );
}

/** POST form-urlencoded with a hard timeout. fetch is fine here (auth.kimi.com
 *  does not filter TLS fingerprints the way claude.ai does). */
async function postRefreshForm(
  form: string,
): Promise<{ status: number; body: string }> {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 15_000);
  try {
    const res = await fetch(OAUTH_TOKEN_URL, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/x-www-form-urlencoded',
        Accept: 'application/json',
      },
      body: form,
      signal: ctrl.signal,
    });
    return { status: res.status, body: await res.text() };
  } finally {
    clearTimeout(timer);
  }
}

const KIMI_OAUTH_REFRESH: OauthRefreshSpec<KimiCredentialFile> = {
  read: readKimiCredential,
  write: writeKimiCredential,
  buildForm: (cred) =>
    new URLSearchParams({
      client_id: OAUTH_CLIENT_ID,
      grant_type: 'refresh_token',
      refresh_token: cred.data.refresh_token!,
    }).toString(),
  postForm: postRefreshForm,
  isFresh: (cred) => tokenIsFresh(cred.data),
  accessToken: (cred) => cred.data.access_token,
  refreshToken: (cred) => cred.data.refresh_token,
  lockPath: REFRESH_LOCK_PATH,
  lockTimeoutMessage: 'timed out waiting for Kimi token refresh lock',
  noLogin: () => {
    throw new Error('no Kimi Code credential file found (run `kimi` to log in)');
  },
  noRefreshTokenError: () => new Error(`${LOGIN_HINT} (no refresh token stored)`),
  rejectedError: (status) => new Error(`${LOGIN_HINT} (refresh rejected, HTTP ${status})`),
  httpError: (status) => new Error(`Kimi token refresh failed: HTTP ${status}`),
  applyResponse: (cred, body) => {
    const tok = JSON.parse(body) as {
      access_token?: string;
      refresh_token?: string;
      expires_in?: number;
      scope?: string;
      token_type?: string;
    };
    if (!tok.access_token) throw new Error('Kimi token refresh returned no access_token');
    return {
      ...cred,
      data: {
        ...cred.data,
        access_token: tok.access_token,
        refresh_token: tok.refresh_token ?? cred.data.refresh_token,
        // the CLI writes expires_at as float epoch seconds — keep that shape
        expires_at: Date.now() / 1000 + (tok.expires_in ?? cred.data.expires_in ?? 900),
        ...(tok.scope !== undefined ? { scope: tok.scope } : {}),
        ...(tok.token_type !== undefined ? { token_type: tok.token_type } : {}),
        ...(tok.expires_in !== undefined ? { expires_in: tok.expires_in } : {}),
      },
    };
  },
  logTag: 'kimi',
  expiryLog: (cred) => new Date(cred.data.expires_at! * 1000).toISOString(),
};

/**
 * Return a usable access token from the CLI's credential file, refreshing
 * (and persisting) it when expired or about to be. `force` refreshes even if
 * the stored token looks fresh — used after the usage API rejected it with
 * 401. Throws when a login exists but cannot be refreshed.
 */
async function resolveKimiAccessToken(force: boolean): Promise<string> {
  return (await refreshOauthToken(KIMI_OAUTH_REFRESH, force))!;
}

export async function scrapeKimi(): Promise<RawBucket[]> {
  let apiKey = process.env.KIMI_API_KEY ?? process.env.MOONSHOT_API_KEY;
  let oauthMode = false;
  if (!apiKey) {
    if (!readKimiCredential()) {
      return [
        fail('no KIMI_API_KEY set and no Kimi Code credential file found (run `kimi` to log in)'),
      ];
    }
    oauthMode = true;
    try {
      apiKey = await resolveKimiAccessToken(false);
    } catch (err) {
      const reason = err instanceof Error ? err.message : String(err);
      console.warn('[kimi]', reason);
      return [fail(reason)];
    }
  }

  let data: KimiUsageResponse;
  try {
    data = await fetchUsage(apiKey);
  } catch (err) {
    // The usage API rejected the token — force-refresh the OAuth login and
    // try exactly once more before giving up for this tick.
    if (oauthMode && err instanceof HttpError && err.status === 401) {
      try {
        apiKey = await resolveKimiAccessToken(true);
        data = await fetchUsage(apiKey);
      } catch (retryErr) {
        return [kimiUnavailable(retryErr)];
      }
    } else {
      return [kimiUnavailable(err)];
    }
  }

  const buckets: RawBucket[] = [];
  const u = data.usages;

  if (u?.limit_5h) {
    buckets.push(
      bucket('kimi-5h', '5h session', 'Moonshot · 5-hour session', 'rolling_window', 5, ratioToPct(u.limit_5h.used_ratio), u.limit_5h.reset_time, 'Code Plan'),
    );
  }
  if (u?.limit_7d) {
    buckets.push(
      bucket('kimi-weekly', 'Weekly', 'Moonshot · Weekly', 'periodic_fixed', 168, ratioToPct(u.limit_7d.used_ratio), u.limit_7d.reset_time, 'Code Plan'),
    );
  }
  // Legacy plans expose a monthly cap alongside 5h/weekly. Prefer the total;
  // if only the Code share is reported, use that so the cap is never ignored.
  const monthly = u?.limit_month_total ?? u?.limit_month_code;
  let monthlyReported = false;
  if (monthly) {
    buckets.push(
      bucket('kimi-monthly', 'Monthly', 'Moonshot · Monthly', 'periodic_fixed', 720, ratioToPct(monthly.used_ratio), monthly.reset_time, 'Code Plan'),
    );
    monthlyReported = true;
  }

  // Fallback for shapes without `usages`.
  // Backup wallet: the USD balance Kimi uses after the plan allowance is spent.
  const wallet = data.booster_wallet;
  const walletBalance = wallet?.balance;
  if (
    walletBalance?.unit === 'UNIT_CURRENCY' &&
    (walletBalance.amountLeft !== undefined || walletBalance.amount !== undefined)
  ) {
    const walletLeft = usdFromWalletUnits(walletBalance.amountLeft);
    const reserved = usdFromWalletUnits(walletBalance.amount);
    const monthlyUsed = usdFromCents(wallet?.monthlyUsed?.priceInCents);
    // Bonus grant is plain cents and sits outside balance.amountLeft.
    const bonus = usdFromCents(wallet?.grantMoneyLeft?.priceInCents);
    // Zero-valued proto fields are omitted: once the booster is drained the
    // response carries `amount` but no `amountLeft` (an active wallet with cash
    // still reports it). Treat the omission as $0 rather than losing the row —
    // the grant may still leave something spendable.
    const walletUsd = walletBalance.amountLeft === undefined ? 0 : walletLeft;
    const left =
      walletUsd === undefined || bonus === undefined
        ? walletUsd
        : Math.round((walletUsd + bonus) * 100) / 100;

    const details = [
      reserved !== undefined ? `$${usd(reserved)} reserved` : undefined,
      walletBalance.amountLeft === undefined ? 'booster used up' : undefined,
      bonus ? `incl. $${usd(bonus)} bonus` : undefined,
      monthlyUsed !== undefined ? `$${usd(monthlyUsed)} used ${currentPeriod()}` : undefined,
    ].filter(Boolean);

    if (left !== undefined) {
      buckets.push({
        model_id: 'kimi-backup',
        provider: 'moonshot',
        display_name: 'Kimi · Booster wallet (backup)',
        window_label: 'backup balance',
        tier_type: 'metered',
        capacity: {
          used_pct: 0,
          reset_in_seconds: 0,
          balance_usd: left,
          backup_enabled: true,
          limit_label: details.join(' · '),
        },
        last_updated: new Date().toISOString(),
        notes: 'Kimi backup balance (used after the plan quota)',
      });
    }
  }

  if (buckets.length === 0) {
    const short = data.limits?.[0];
    if (short?.detail) {
      const mins = short.window?.duration ?? 300;
      buckets.push(
        bucket('kimi-5h', '5h session', 'Moonshot · 5-hour session', 'rolling_window', Math.round((mins / 60) * 10) / 10, rawToPct(short.detail), short.detail.resetTime, 'Code Plan'),
      );
    }
    if (data.usage) {
      buckets.push(
        bucket('kimi-weekly', 'Weekly', 'Moonshot · Weekly', 'periodic_fixed', 168, rawToPct(data.usage), data.usage.resetTime, 'Code Plan'),
      );
    }
  }

  // The Code endpoint does not always carry the shared monthly total; fill it
  // from the Kimi web subscription stats endpoint when it is missing.
  if (!monthlyReported) {
    try {
      const web = await fetchKimiWebMonthly();
      buckets.push(
        bucket(
          'kimi-monthly',
          'Monthly',
          'Moonshot · Monthly',
          'periodic_fixed',
          720,
          web.usedPct,
          web.resetIso,
          web.codePct !== undefined ? `Code Plan · Code ${web.codePct}%` : 'Code Plan',
        ),
      );
      monthlyReported = true;
    } catch (err) {
      const reason = `Kimi monthly quota unavailable — ${err instanceof Error ? err.message : String(err)}`;
      console.warn('[kimi]', reason);
      if (buckets.length > 0) {
        buckets.push(
          unavailableBucket({
            model_id: 'kimi-monthly',
            provider: 'moonshot',
            display_name: 'Moonshot · Monthly',
            window_label: 'Monthly',
            tier_type: 'periodic_fixed',
            reason,
            limit_label: 'Code Plan',
          }),
        );
      }
    }
  }

  if (buckets.length === 0) {
    return [fail('Kimi returned no usage windows for this account')];
  }

  return buckets;
}

function fetchUsage(apiKey: string): Promise<KimiUsageResponse> {
  return httpJson<KimiUsageResponse>(ENDPOINT, {
    headers: { Authorization: `Bearer ${apiKey}` },
  });
}

const KIMI_UNAVAILABLE_SPEC = {
  model_id: 'kimi-usage',
  provider: 'moonshot',
  display_name: 'Kimi',
  window_label: 'plan windows',
  tier_type: 'rolling_window',
} as const;

function fail(reason: string): RawBucket {
  return unavailableBucket({ ...KIMI_UNAVAILABLE_SPEC, reason });
}

function kimiUnavailable(err: unknown): RawBucket {
  const reason =
    err instanceof HttpError && err.status === 401 && !process.env.KIMI_API_KEY && !process.env.MOONSHOT_API_KEY
      ? 'Kimi OAuth token rejected — is the Kimi Code login still valid?'
      : err instanceof HttpError && err.status === 401
        ? 'Kimi Code key rejected (need a Kimi Code key, sk-kimi-…)'
        : `Kimi usage fetch failed — ${(err as Error).message}`;
  console.warn('[kimi]', reason);
  return fail(reason);
}
