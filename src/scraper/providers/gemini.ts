// =============================================================================
// Google Gemini scraper  (Code Assist quota, one card per Google account)
// =============================================================================
// Google retired Gemini CLI's individual (free) tier — a personal OAuth token
// now gets UNSUPPORTED_CLIENT from loadCodeAssist. The same Code Assist quota is
// still served to the Antigravity client, so each linked account records which
// OAuth client it belongs to:
//
//   client: "antigravity"  → Antigravity OAuth client (default for new links)
//   client: "gemini"       → Gemini CLI OAuth client (legacy / paid GCP projects)
//
// Credentials live in Gemini CLI's own format at:
//
//   <GEMINI_CLI_HOME>/.gemini/oauth_creds.json
//   { access_token, refresh_token, expiry_date, id_token?, scope, token_type }
//
// Endpoints (Cloud Code Assist):
//   POST https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist
//   POST https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary
//   POST https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota
//
// retrieveUserQuota returns the real per-model buckets; models in a pool share
// one weekly limit, so we collapse them to one row per pool. The summary is kept
// as a fallback for legacy Gemini CLI accounts. The daily deployment is the one
// the Antigravity client itself uses — the production deployment can return a
// placeholder "all 100%, resets in 7d" summary for Starter-tier accounts, which
// must not be trusted.
//
// Multi-account: each account gets its own GEMINI_CLI_HOME under
// ~/.gemini-profiles/<slug> (created by `npm run gemini-login -- <email>`).
// Accounts can also be supplied with GEMINI_CLI_HOMES=/home/a,/home/b.
// =============================================================================

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { RawBucket } from './base.js';
import {
  httpJson,
  unavailableBucket,
  HttpError,
  clamp,
  futureIso,
  decodeJwt,
  planWindowBucket,
  failBuckets,
  roundPct,
} from './base.js';
import { readJson, writeJsonAtomic } from './credentials.js';
import { APP_VERSION } from '../../version.js';

const HOME = os.homedir();
const PROFILE_ROOT = process.env.GEMINI_PROFILE_ROOT ?? path.join(HOME, '.gemini-profiles');
const DEFAULT_CODE_ASSIST = 'https://cloudcode-pa.googleapis.com/v1internal';
const DAILY_CODE_ASSIST = 'https://daily-cloudcode-pa.googleapis.com/v1internal';
const TOKEN_URL = 'https://oauth2.googleapis.com/token';

// Both clients are public installed-app clients (embedded in the open-source
// CLIs); the client IDs are public and the "secrets" are not confidential. They
// still stay out of this repo because GitHub secret scanning blocks them, so
// the secrets come from .env (see .env.example).
const CLIENTS = {
  gemini: {
    id:
      process.env.GEMINI_OAUTH_CLIENT_ID ??
      '681255809395-oo8ft2oprdrnp9e3aqf6av3hmdib135j.apps.googleusercontent.com',
    secret: process.env.GEMINI_OAUTH_CLIENT_SECRET,
    secretVar: 'GEMINI_OAUTH_CLIENT_SECRET',
  },
  antigravity: {
    id:
      process.env.ANTIGRAVITY_OAUTH_CLIENT_ID ??
      '1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com',
    secret: process.env.ANTIGRAVITY_OAUTH_CLIENT_SECRET,
    secretVar: 'ANTIGRAVITY_OAUTH_CLIENT_SECRET',
  },
} as const;

const DEFAULT_RESET_SECONDS = 24 * 3600;

// -----------------------------------------------------------------------------
// Types
// -----------------------------------------------------------------------------
export type GeminiClientKind = keyof typeof CLIENTS;

export interface GeminiAccount {
  id: string;
  email: string;
  /** GEMINI_CLI_HOME for this account (contains .gemini/oauth_creds.json). */
  home: string;
  credsPath: string;
  client: GeminiClientKind;
  /** Optional GCP project override from profile.json. */
  project?: string;
}

interface OauthCreds {
  access_token?: string;
  refresh_token?: string;
  expiry_date?: number;
  id_token?: string;
  scope?: string;
  token_type?: string;
}

interface ProfileFile {
  email?: string;
  client?: GeminiClientKind;
  project?: string;
}

interface GeminiTier {
  id?: string;
  name?: string;
  isDefault?: boolean;
  userDefinedCloudaicompanionProject?: boolean;
}

interface LoadCodeAssistResponse {
  currentTier?: GeminiTier | null;
  paidTier?: GeminiTier | null;
  allowedTiers?: GeminiTier[] | null;
  cloudaicompanionProject?: string | null;
  ineligibleTiers?: Array<{ reasonCode?: string; reasonMessage?: string }> | null;
}

interface BucketInfo {
  modelId?: string;
  remainingFraction?: number;
  remainingAmount?: string;
  resetTime?: string;
  bucketId?: string;
  displayName?: string;
  window?: string;
}

interface QuotaSummaryGroup {
  displayName?: string;
  description?: string;
  buckets?: BucketInfo[];
}

export interface RetrieveUserQuotaSummaryResponse {
  groups?: QuotaSummaryGroup[];
}

interface RetrieveUserQuotaResponse {
  buckets?: BucketInfo[];
}

// -----------------------------------------------------------------------------
// Discovery
// -----------------------------------------------------------------------------
export function jwtPayload(token: string | undefined): Record<string, unknown> | null {
  if (!token) return null;
  return decodeJwt(token);
}

function emailFromCreds(creds: OauthCreds | null): string | undefined {
  const payload = jwtPayload(creds?.id_token);
  const email = payload?.email;
  return typeof email === 'string' && email.includes('@') ? email : undefined;
}

function slugFromEmail(email: string): string {
  const local = email.split('@')[0] ?? email;
  return local.toLowerCase().replace(/[^a-z0-9._-]+/g, '-').replace(/^-+|-+$/g, '') || 'account';
}

function accountFromHome(home: string, meta?: ProfileFile | null): GeminiAccount | null {
  const credsPath = path.join(home, '.gemini', 'oauth_creds.json');
  const creds = readJson<OauthCreds>(credsPath);
  const email = meta?.email ?? emailFromCreds(creds);
  if (!email) return null;
  return {
    id: slugFromEmail(email),
    email,
    home,
    credsPath,
    client: meta?.client ?? 'gemini',
    project: meta?.project,
  };
}

/**
 * Every Gemini account the dashboard knows about:
 *   * explicit GEMINI_CLI_HOMES entries (comma separated),
 *   * the default CLI home (~/.gemini),
 *   * each profile under GEMINI_PROFILE_ROOT (created by gemini-login).
 * Profiles without credentials are listed too (profile.json metadata), so their
 * cards explain how to sign in instead of disappearing.
 */
export function discoverGeminiAccounts(): GeminiAccount[] {
  const homes: string[] = [];

  const explicit = process.env.GEMINI_CLI_HOMES?.trim();
  if (explicit) {
    for (const h of explicit.split(',')) {
      const trimmed = h.trim();
      if (trimmed) homes.push(path.resolve(trimmed));
    }
  }

  // Profiles created by gemini-login win over the default ~/.gemini home: a
  // stale Gemini CLI login there must not shadow the Antigravity profile.
  try {
    for (const entry of fs.readdirSync(PROFILE_ROOT, { withFileTypes: true })) {
      if (entry.isDirectory()) homes.push(path.join(PROFILE_ROOT, entry.name));
    }
  } catch {
    /* no profiles yet */
  }

  homes.push(HOME); // default GEMINI_CLI_HOME, lowest priority

  const byEmail = new Map<string, GeminiAccount>();
  for (const home of homes) {
    const meta = readJson<ProfileFile>(path.join(home, 'profile.json'));
    const acct = accountFromHome(home, meta);
    if (!acct) continue;
    const existing = byEmail.get(acct.email);
    if (!existing || (!fs.existsSync(existing.credsPath) && fs.existsSync(acct.credsPath))) {
      byEmail.set(acct.email, acct);
    }
  }

  return [...byEmail.values()].sort((a, b) => a.email.localeCompare(b.email));
}

// -----------------------------------------------------------------------------
// Credentials + refresh
// -----------------------------------------------------------------------------
function persistCreds(acct: GeminiAccount, creds: OauthCreds): void {
  try {
    writeJsonAtomic(acct.credsPath, creds, {
      mode: 0o600,
      backupSuffix: '.bak-quota-dashboard',
    });
  } catch (err) {
    console.warn(`[gemini] could not persist refreshed credentials for ${acct.email}:`, err);
  }
}

function projectOverride(acct: GeminiAccount): string | undefined {
  const map = process.env.GEMINI_ACCOUNT_PROJECTS;
  if (map) {
    for (const pair of map.split(',')) {
      const [email, project] = pair.split('=').map((s) => s.trim());
      if (email && project && email.toLowerCase() === acct.email.toLowerCase()) return project;
    }
  }
  const envKey = `GEMINI_PROJECT_${acct.id.toUpperCase().replace(/[^A-Z0-9]/g, '_')}`;
  return acct.project ?? process.env[envKey] ?? process.env.GOOGLE_CLOUD_PROJECT;
}

async function refreshAccessToken(acct: GeminiAccount, creds: OauthCreds): Promise<OauthCreds> {
  if (!creds.refresh_token) {
    throw new Error('no refresh token — run `npm run gemini-login -- ' + acct.email + '`');
  }
  const client = CLIENTS[acct.client];
  if (!client.secret) {
    throw new Error(`${client.secretVar} is not set — cannot refresh the ${acct.client} token`);
  }
  const body = new URLSearchParams({
    client_id: client.id,
    client_secret: client.secret,
    refresh_token: creds.refresh_token,
    grant_type: 'refresh_token',
  });

  let res: {
    access_token: string;
    expires_in: number;
    refresh_token?: string;
    id_token?: string;
    scope?: string;
    token_type?: string;
  };
  try {
    res = await httpJson(TOKEN_URL, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: body.toString(),
    });
  } catch (err) {
    if (err instanceof HttpError && (err.status === 400 || err.status === 401)) {
      throw new Error(
        'refresh token rejected — sign in again with `npm run gemini-login -- ' + acct.email + '`',
      );
    }
    throw err;
  }

  const next: OauthCreds = {
    ...creds,
    access_token: res.access_token,
    expiry_date: Date.now() + res.expires_in * 1000,
    refresh_token: res.refresh_token ?? creds.refresh_token,
    id_token: res.id_token ?? creds.id_token,
    scope: res.scope ?? creds.scope,
    token_type: res.token_type ?? creds.token_type ?? 'Bearer',
  };
  persistCreds(acct, next);
  return next;
}

async function accessToken(acct: GeminiAccount, forceRefresh = false): Promise<string> {
  let creds = readJson<OauthCreds>(acct.credsPath);
  if (!creds?.access_token && !creds?.refresh_token) {
    throw new Error(`not signed in — run \`npm run gemini-login -- ${acct.email}\``);
  }

  const expired =
    !creds.access_token ||
    (typeof creds.expiry_date === 'number' && creds.expiry_date - 60_000 < Date.now());

  if (forceRefresh || expired) {
    creds = await refreshAccessToken(acct, creds);
  }
  return creds.access_token as string;
}

// -----------------------------------------------------------------------------
// Code Assist calls
// -----------------------------------------------------------------------------
// Code Assist gates the full Antigravity pool summary on a versioned CLI UA:
// bare `antigravity` (or versionless `antigravity/cli`) gets a partial summary
// with only the 3p Claude/GPT group at 100% and no Gemini weekly bucket, while
// unrecognized UAs get HTTP 403 (#3501). Keep the `/cli/<semver>` prefix intact.
const ANTIGRAVITY_USER_AGENT =
  'antigravity/cli/1.6.4 (aidev_client; os_type=windows; arch=amd64; auth_method=consumer)';

export function requestHeaders(acct: GeminiAccount, token: string): Record<string, string> {
  return {
    Authorization: `Bearer ${token}`,
    'Content-Type': 'application/json',
    'User-Agent': acct.client === 'antigravity' ? ANTIGRAVITY_USER_AGENT : `llmquota/${APP_VERSION}`,
  };
}

async function codeAssistPost<T>(
  acct: GeminiAccount,
  token: string,
  base: string,
  method: string,
  body: object,
): Promise<T> {
  return httpJson<T>(`${base}:${method}`, {
    method: 'POST',
    headers: requestHeaders(acct, token),
    body: JSON.stringify(body),
  });
}

async function withAuthRetry<T>(
  acct: GeminiAccount,
  fn: (token: string) => Promise<T>,
): Promise<T> {
  let token = await accessToken(acct);
  try {
    return await fn(token);
  } catch (err) {
    if (err instanceof HttpError && err.status === 401) {
      token = await accessToken(acct, true);
      return fn(token);
    }
    throw err;
  }
}

function loadMetadata(acct: GeminiAccount, project?: string): object {
  if (acct.client === 'antigravity') {
    return {
      ideType: 'ANTIGRAVITY',
      ideName: 'antigravity',
      platform: 'WINDOWS_AMD64',
      pluginType: 'GEMINI',
      ...(project ? { duetProject: project } : {}),
    };
  }
  return {
    ideType: 'IDE_UNSPECIFIED',
    platform: 'PLATFORM_UNSPECIFIED',
    pluginType: 'GEMINI',
    ...(project ? { duetProject: project } : {}),
  };
}

async function loadAssistPlan(
  acct: GeminiAccount,
): Promise<{ project?: string; tier: string; tierId?: string }> {
  const projectHint = projectOverride(acct);
  const res = await withAuthRetry(acct, (token) =>
    codeAssistPost<LoadCodeAssistResponse>(acct, token, DEFAULT_CODE_ASSIST, 'loadCodeAssist', {
      ...(projectHint ? { cloudaicompanionProject: projectHint } : {}),
      metadata: loadMetadata(acct, projectHint),
    }),
  );

  const tierId = res.paidTier?.id ?? res.currentTier?.id ?? undefined;
  const tier =
    res.paidTier?.name ??
    res.currentTier?.name ??
    tierId ??
    'Gemini Code Assist';

  const project = projectHint ?? res.cloudaicompanionProject ?? undefined;
  return { project, tier, tierId };
}

const QUOTA_UNAVAILABLE_SPEC = {
  model_id: 'gemini-quota',
  provider: 'gemini',
  display_name: 'Antigravity',
  window_label: 'quota',
  tier_type: 'rolling_window',
} as const;

const fail = failBuckets(QUOTA_UNAVAILABLE_SPEC);

/** Try each host in order until `hasData` accepts a response. */
async function codeAssistFallback<T>(
  acct: GeminiAccount,
  method: string,
  hosts: string[],
  body: object,
  hasData: (res: T) => boolean,
): Promise<T> {
  let lastErr: unknown;
  for (const base of hosts) {
    try {
      const res = await withAuthRetry(acct, (token) =>
        codeAssistPost<T>(acct, token, base, method, body),
      );
      if (hasData(res)) return res;
    } catch (err) {
      lastErr = err;
    }
  }
  if (lastErr) throw lastErr;
  return {} as T;
}

async function fetchQuotaSummary(
  acct: GeminiAccount,
  project: string | undefined,
): Promise<RetrieveUserQuotaSummaryResponse> {
  // Prefer the production deployment; the daily one sometimes omits a group.
  return codeAssistFallback<RetrieveUserQuotaSummaryResponse>(
    acct,
    'retrieveUserQuotaSummary',
    [DEFAULT_CODE_ASSIST, DAILY_CODE_ASSIST],
    project ? { project } : {},
    (res) => (res.groups ?? []).some((g) => (g.buckets ?? []).length > 0),
  );
}

async function fetchPerModelQuota(
  acct: GeminiAccount,
  project: string | undefined,
): Promise<RetrieveUserQuotaResponse> {
  // Daily first: that is the deployment Antigravity's quota manager polls, and
  // the only one that carries live per-model consumption for Starter accounts.
  return codeAssistFallback<RetrieveUserQuotaResponse>(
    acct,
    'retrieveUserQuota',
    [DAILY_CODE_ASSIST, DEFAULT_CODE_ASSIST],
    project ? { project } : {},
    (res) => (res.buckets ?? []).length > 0,
  );
}

// -----------------------------------------------------------------------------
// Presentation
// -----------------------------------------------------------------------------
const cap = (s: string): string => s.charAt(0).toUpperCase() + s.slice(1);

/** Model id → quota pool. Models in a pool share one weekly limit. */
function poolOf(modelId: string): string {
  const m = modelId.toLowerCase();
  if (m.startsWith('gemini')) return 'Gemini';
  if (m.startsWith('claude') || m.startsWith('gpt')) return 'Claude';
  return cap(m.split('-')[0] || 'quota');
}

function windowLabel(bucket: BucketInfo): string {
  const raw = `${bucket.window ?? ''} ${bucket.bucketId ?? ''} ${bucket.displayName ?? ''}`.toLowerCase();
  if (raw.includes('week')) return 'Weekly';
  if (raw.includes('5h') || raw.includes('five') || raw.includes('session')) return '5h session';
  if (raw.includes('day') || raw.includes('daily')) return 'Daily';
  return bucket.displayName ?? bucket.window ?? 'quota';
}

const FIVE_HOUR_MAX_RESET_SECONDS = 6 * 3600;

function isStarterTier(tier: string, tierId?: string): boolean {
  return tierId === 'free-tier' || /\bstarter\b/i.test(tier);
}

function resetSecondsAt(
  iso: string | undefined,
  nowMs: number,
): { seconds: number; hasReset: boolean } {
  if (typeof iso === 'string') {
    const ts = Date.parse(iso);
    if (Number.isFinite(ts)) {
      return { seconds: Math.max(0, Math.round((ts - nowMs) / 1000)), hasReset: true };
    }
  }
  return { seconds: DEFAULT_RESET_SECONDS, hasReset: false };
}

function summaryWindowHours(label: string): number | undefined {
  if (label === '5h session') return 5;
  if (label === 'Weekly') return 168;
  if (label === 'Daily') return 24;
  return undefined;
}

function usedPct(bucket: BucketInfo): number {
  const fraction =
    typeof bucket.remainingFraction === 'number' ? clamp(bucket.remainingFraction, 0, 1) : 1;
  return roundPct((1 - fraction) * 100);
}

/** Group labels: both pools are reported by their headline model family. */
function poolLabel(group: QuotaSummaryGroup): string {
  const text = `${group.displayName ?? ''} ${group.description ?? ''}`.toLowerCase();
  if (text.includes('gemini')) return 'Gemini';
  if (text.includes('claude') || text.includes('gpt') || text.includes('3p')) return 'Claude';
  return group.displayName?.replace(/\s*models?$/i, '') ?? 'Quota';
}

export function summaryBuckets(
  acct: Pick<GeminiAccount, 'id' | 'email'>,
  summary: RetrieveUserQuotaSummaryResponse,
  tier: string,
  nowMs: number = Date.now(),
): RawBucket[] {
  const nowIso = new Date(nowMs).toISOString();
  const out: RawBucket[] = [];

  for (const group of summary.groups ?? []) {
    const pool = poolLabel(group);
    for (const bucket of group.buckets ?? []) {
      if (typeof bucket.remainingFraction !== 'number') continue;
      const label = windowLabel(bucket);
      const windowSlug =
        label === '5h session' ? '5h' : label.toLowerCase().replace(/[^a-z0-9]+/g, '-');
      const hours = summaryWindowHours(label);
      const { seconds, hasReset } = resetSecondsAt(bucket.resetTime, nowMs);
      out.push(
        planWindowBucket({
          model_id: `gemini-${acct.id}-${pool.toLowerCase().replace(/[^a-z0-9]+/g, '-')}-${windowSlug}`,
          provider: 'gemini',
          account: acct.email,
          display_name: `Antigravity · ${pool} · ${label}`,
          window_label: `${pool} · ${label}`,
          tier_type: 'rolling_window',
          used_pct: usedPct(bucket),
          reset_in_seconds: hasReset ? seconds : 0,
          ...(hours !== undefined ? { limit_window_hours: hours } : {}),
          ...(hasReset ? { resets_at: bucket.resetTime } : { reset_unknown: true }),
          limit_label: tier,
          last_updated: nowIso,
          notes: `${acct.email} · ${tier}`,
        }),
      );
    }
  }

  return out;
}

/** Add summary pools the per-model response omitted (or didn't have at all),
 *  without duplicating a pool+window already reported with a live reset. */
export function mergeAccountRows(primary: RawBucket[], extra: RawBucket[]): RawBucket[] {
  const seenLabels = new Set(primary.map((r) => r.window_label));
  const seenIds = new Set(primary.map((r) => r.model_id));
  const out = [...primary];
  for (const row of extra) {
    if (seenLabels.has(row.window_label) || seenIds.has(row.model_id)) continue;
    out.push(row);
    seenLabels.add(row.window_label);
    seenIds.add(row.model_id);
  }
  return out;
}

/**
 * Collapse per-model buckets into one row per pool. Paid tiers (e.g. Google AI
 * Pro) expose a 5h rolling reset on `retrieveUserQuota` while Starter accounts
 * expose a 7-day weekly reset; classify ≤6h resets on non-Starter tiers as
 * `5h session` (`5h`) so the UI pace marker and labels match the actual clock.
 */
export function poolBuckets(
  acct: Pick<GeminiAccount, 'id' | 'email'>,
  quota: RetrieveUserQuotaResponse,
  tier: string,
  tierId?: string,
  nowMs: number = Date.now(),
): RawBucket[] {
  // The per-model endpoint reports the same fraction for every model in a
  // pool (Gemini models share one limit; Claude-family and GPT models share
  // another), so collapse them to one row per pool using the most-consumed
  // member.
  const byPool = new Map<string, BucketInfo>();
  for (const b of quota.buckets ?? []) {
    if (!b.modelId) continue;
    // chat_*, tab_* etc. are internal buckets: no reset time, never selectable.
    if (!b.resetTime && (b.remainingFraction ?? 1) >= 1) continue;
    const pool = poolOf(b.modelId);
    const prev = byPool.get(pool);
    const bFrac = b.remainingFraction ?? 1;
    const pFrac = prev?.remainingFraction ?? 1;
    if (!prev || bFrac < pFrac) byPool.set(pool, b);
  }

  const nowIso = new Date(nowMs).toISOString();
  const starter = isStarterTier(tier, tierId);
  return [...byPool.entries()]
    .sort(([, a], [, b]) => usedPct(b) - usedPct(a)) // most used first
    .map(([pool, b]) => {
      const { seconds, hasReset } = resetSecondsAt(b.resetTime, nowMs);
      const isFiveHour = hasReset && seconds <= FIVE_HOUR_MAX_RESET_SECONDS && !starter;
      const windowSlug = isFiveHour ? '5h' : 'weekly';
      const windowName = isFiveHour ? '5h session' : 'Weekly';
      const windowHours = isFiveHour ? 5 : 168;
      const poolSlug = pool.toLowerCase().replace(/[^a-z0-9]+/g, '-');
      const remaining = b.remainingAmount ? `${b.remainingAmount} left` : undefined;
      return planWindowBucket({
        model_id: `gemini-${acct.id}-${poolSlug}-${windowSlug}`,
        provider: 'gemini',
        account: acct.email,
        display_name: `Antigravity · ${pool} · ${windowName}`,
        window_label: `${pool} · ${windowName}`,
        tier_type: 'rolling_window',
        used_pct: usedPct(b),
        reset_in_seconds: seconds,
        limit_window_hours: windowHours,
        resets_at: b.resetTime ?? new Date(nowMs + seconds * 1000).toISOString(),
        limit_label: [tier, remaining].filter(Boolean).join(' · '),
        last_updated: nowIso,
        notes: `${acct.email} · ${tier} · ${pool} pool`,
      });
    });
}

export interface AntigravityModelCatalog {
  models: string[];
  labels: Record<string, string>;
}

interface FetchAvailableModelsResponse {
  models?: Record<string, { displayName?: string; disabled?: boolean }>;
  agentModelSorts?: Array<{ groups?: Array<{ modelIds?: string[] }> }>;
}

/**
 * Pure mapper for Code Assist `fetchAvailableModels`.
 *
 * Antigravity's model picker builds its list from `agentModelSorts[].groups[].modelIds`
 * and greys out `models[id].disabled === true` entries (also named `*-disabled`,
 * tagged "Available on paid plans. Not included with your current plan"). Those
 * disabled entries are NOT usable under the account's plan, so drop them.
 * `agentModelSorts` lists Gemini first and Claude last; keep that within-group
 * order while guaranteeing Claude/GPT pool models come after Gemini models.
 */
export function parseAntigravityAvailableModels(payload: unknown): AntigravityModelCatalog {
  try {
    if (!payload || typeof payload !== 'object' || Array.isArray(payload)) {
      return { models: [], labels: {} };
    }
    const res = payload as FetchAvailableModelsResponse;
    const modelsMap = res.models && typeof res.models === 'object' ? res.models : {};
    const enabled = (id: string): boolean => {
      const entry = modelsMap[id];
      return Boolean(entry) && entry.disabled !== true && !id.endsWith('-disabled') && !id.startsWith('tab_');
    };

    const ordered: string[] = [];
    const seen = new Set<string>();
    for (const sort of res.agentModelSorts ?? []) {
      for (const group of sort?.groups ?? []) {
        for (const id of group?.modelIds ?? []) {
          if (typeof id === 'string' && enabled(id) && !seen.has(id)) {
            seen.add(id);
            ordered.push(id);
          }
        }
      }
    }

    const candidates =
      ordered.length > 0
        ? ordered
        : Object.keys(modelsMap).filter((id) => enabled(id) && typeof modelsMap[id]?.displayName === 'string');

    const models = [
      ...candidates.filter((id) => poolOf(id) !== 'Claude'),
      ...candidates.filter((id) => poolOf(id) === 'Claude'),
    ];
    const labels: Record<string, string> = {};
    for (const id of models) {
      const label = modelsMap[id]?.displayName;
      if (typeof label === 'string' && label) labels[id] = label;
    }
    return { models, labels };
  } catch {
    return { models: [], labels: {} };
  }
}

const MODEL_CATALOG_TTL_MS = Number(process.env.CATALOG_TTL_MS ?? 15 * 60 * 1000);
let antigravityCatalogCache: {
  at: number;
  data: Array<{ account: string; catalog: AntigravityModelCatalog }>;
} | null = null;

/** Per-account available model lists from Code Assist `fetchAvailableModels` (15-min cache). */
export async function fetchAntigravityModelCatalogs(): Promise<
  Array<{ account: string; catalog: AntigravityModelCatalog }>
> {
  if (antigravityCatalogCache && Date.now() - antigravityCatalogCache.at < MODEL_CATALOG_TTL_MS) {
    return antigravityCatalogCache.data;
  }
  const out: Array<{ account: string; catalog: AntigravityModelCatalog }> = [];
  await Promise.all(
    discoverGeminiAccounts().map(async (acct) => {
      if (acct.client !== 'antigravity' || !fs.existsSync(acct.credsPath)) return;
      try {
        const project = projectOverride(acct);
        const res = await codeAssistFallback<FetchAvailableModelsResponse>(
          acct,
          'fetchAvailableModels',
          [DAILY_CODE_ASSIST, DEFAULT_CODE_ASSIST],
          project ? { project } : {},
          (r) => Object.keys(r?.models ?? {}).length > 0,
        );
        const catalog = parseAntigravityAvailableModels(res);
        if (catalog.models.length > 0) out.push({ account: acct.email, catalog });
      } catch (err) {
        console.warn(`[gemini] ${acct.email} model catalog fetch failed:`, (err as Error).message);
      }
    }),
  );
  out.sort((a, b) => a.account.localeCompare(b.account));
  if (out.length > 0) antigravityCatalogCache = { at: Date.now(), data: out };
  return out;
}

function accountFailure(acct: GeminiAccount, reason: string): RawBucket {
  return unavailableBucket({
    model_id: `gemini-${acct.id}-quota`,
    provider: 'gemini',
    display_name: 'Antigravity',
    window_label: 'quota',
    tier_type: 'rolling_window',
    reason: `${acct.email}: ${reason}`,
    account: acct.email,
  });
}

// -----------------------------------------------------------------------------
// Entrypoint
// -----------------------------------------------------------------------------
export async function scrapeGemini(): Promise<RawBucket[]> {
  const accounts = discoverGeminiAccounts();
  if (accounts.length === 0) {
    return fail('no Gemini accounts — run `npm run gemini-login -- <email>` to link one');
  }

  const results = await Promise.all(
    accounts.map(async (acct): Promise<RawBucket[]> => {
      if (!fs.existsSync(acct.credsPath)) {
        return [
          accountFailure(acct, `not signed in — run \`npm run gemini-login -- ${acct.email}\``),
        ];
      }
      try {
        const plan = await loadAssistPlan(acct);

        // Per-model buckets carry live rolling resets, but omit pools on some
        // tiers (Starter per-model has no Claude buckets at all). The summary
        // carries the 5h/weekly pool split (3p-5h / 3p-weekly) — merge in the
        // summary pools per-model omitted rather than returning early.
        const perModel = await fetchPerModelQuota(acct, plan.project);
        const rows = poolBuckets(acct, perModel, plan.tier, plan.tierId);
        let summaryRows: RawBucket[] = [];
        try {
          const summary = await fetchQuotaSummary(acct, plan.project);
          summaryRows = summaryBuckets(acct, summary, plan.tier);
        } catch (err) {
          if (rows.length === 0) throw err;
          console.warn(`[gemini] ${acct.email} summary merge failed:`, (err as Error).message);
        }

        const merged = mergeAccountRows(rows, summaryRows);
        if (merged.length > 0) return merged;

        return [accountFailure(acct, 'Code Assist returned no quota buckets')];
      } catch (err) {
        const message = (err as Error).message || String(err);
        console.warn(`[gemini] ${acct.email} failed:`, message);
        return [accountFailure(acct, `quota fetch failed — ${message}`)];
      }
    }),
  );

  return results.flat();
}
