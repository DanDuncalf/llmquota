// =============================================================================
// Grok consumer (xai) — subscription pool + prepaid wallet via Grok CLI OAuth
// =============================================================================
// Card `xai` is CONSUMER Grok (SuperGrok / X Premium+ shared pool), NOT developer
// api.x.ai prepaid credits. Reads `GET cli-chat-proxy.grok.com/v1/billing?format=credits`
// with a Grok CLI OIDC bearer from `GROK_OAUTH_TOKEN` or a READ-ONLY `auth.json`.
// Grok CLI refresh tokens are lock-guarded and single-use: never refresh, never
// write auth.json. `creditUsagePercent` is percent USED (never `100 -`). Legacy
// cents apply only when `isUnifiedBillingUser === false`. `xai-prepaid` leaves
// `backup_enabled` unset until wallet spendability is verified on live accounts.
// =============================================================================

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  HTTP_TIMEOUT_MS,
  HttpError,
  httpJsonMeta,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

const GROK_BILLING_URL = 'https://cli-chat-proxy.grok.com/v1/billing?format=credits';
const GROK_SETTINGS_URL = 'https://cli-chat-proxy.grok.com/v1/settings';
const GROK_SCOPE_PREFIX = 'https://auth.x.ai::';
const GROK_FALLBACK_TTL_MS = 30 * 24 * 3600 * 1000;
const GROK_WEEKLY_MIN_H = 160;
const GROK_WEEKLY_MAX_H = 176;
const GROK_MONTHLY_MIN_H = 28 * 24;
const GROK_MONTHLY_MAX_H = 32 * 24;

const GROK_MISSING_TOKEN_REASON =
  'No Grok OAuth token found — run grok login or set GROK_OAUTH_TOKEN';
const GROK_EXPIRED_REASON =
  'Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN';
const GROK_FORBIDDEN_REASON =
  'Grok OAuth token forbidden (HTTP 403) — check plan access or run grok login';
const GROK_NO_DATA_REASON =
  'Grok billing response had no usable pool or wallet data';
const GROK_UNEXPECTED_REASON = 'Grok billing scrape failed unexpectedly';
const GROK_WALLET_NOTES =
  'Prepaid wallet balance; spendability as paid overflow unverified';

export interface GrokScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  readFile?: (path: string) => string;
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function grokPlaceholder(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'xai-billing',
      provider: 'xai',
      display_name: 'Grok',
      window_label: 'Billing',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

function grokBillingErrorReason(err: unknown): string {
  if (err instanceof HttpError) {
    if (err.status === 401) return GROK_EXPIRED_REASON;
    if (err.status === 403) return GROK_FORBIDDEN_REASON;
    if (err.status === 429) {
      const retry = err.retryAfterSeconds;
      return typeof retry === 'number' && Number.isFinite(retry) && retry > 0
        ? `Grok billing rate limit (HTTP 429) — retry in ${retry}s`
        : 'Grok billing rate limit (HTTP 429)';
    }
    return `Grok billing request failed (HTTP ${err.status})`;
  }
  return 'Grok billing request failed or timed out';
}

export function extractGrokOauthToken(
  authJson: unknown,
  nowMs: number,
): string | undefined {
  try {
    if (!isRecord(authJson) || !Number.isFinite(nowMs)) return undefined;
    for (const scopeKey of Object.keys(authJson)) {
      if (!scopeKey.startsWith(GROK_SCOPE_PREFIX)) continue;
      const entry = authJson[scopeKey];
      if (!isRecord(entry) || entry.auth_mode !== 'oidc') continue;
      if (entry.principal_type === 'Team') continue;
      if (isRecord(entry.metadata) && entry.metadata.principal_type === 'Team') continue;
      if (typeof entry.key !== 'string') continue;
      const token = entry.key.trim();
      if (!token) continue;

      if (entry.expires_at !== undefined) {
        const expMs = timestampMsFrom(entry.expires_at);
        if (expMs === undefined || expMs <= nowMs) continue;
      } else {
        const createdMs = timestampMsFrom(entry.create_time);
        if (createdMs === undefined || createdMs + GROK_FALLBACK_TTL_MS <= nowMs) continue;
      }
      return token;
    }
    return undefined;
  } catch {
    return undefined;
  }
}

interface GrokPeriod {
  startMs: number;
  endMs: number;
  hours: number;
}

function parsePeriodPair(startRaw: unknown, endRaw: unknown): GrokPeriod | undefined {
  if (typeof startRaw !== 'string' || typeof endRaw !== 'string') return undefined;
  const startMs = Date.parse(startRaw);
  const endMs = Date.parse(endRaw);
  if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || endMs <= startMs) {
    return undefined;
  }
  return { startMs, endMs, hours: (endMs - startMs) / 3_600_000 };
}

function unifiedWindowFor(typeRaw: unknown, hours: number): 'weekly' | 'monthly' | undefined {
  if (typeRaw === 'USAGE_PERIOD_TYPE_WEEKLY') return 'weekly';
  if (typeRaw === 'USAGE_PERIOD_TYPE_MONTHLY') return 'monthly';
  if (hours >= GROK_WEEKLY_MIN_H && hours <= GROK_WEEKLY_MAX_H) return 'weekly';
  if (hours >= GROK_MONTHLY_MIN_H && hours <= GROK_MONTHLY_MAX_H) return 'monthly';
  return undefined;
}

function grokProductNotes(productUsage: unknown, pct: number | undefined): string | undefined {
  if (pct === undefined || !Array.isArray(productUsage)) return undefined;
  const parts: string[] = [];
  let sum = 0;
  for (const item of productUsage) {
    if (!isRecord(item) || typeof item.product !== 'string') continue;
    const n = strictNumber(item.usagePercent);
    if (n === undefined || n < 0) continue;
    const label = item.product.trim().replace(/[^A-Za-z0-9 _.-]/g, '').slice(0, 40).trim();
    if (!label) continue;
    parts.push(`${label} ${roundPct(n)}%`);
    sum += n;
  }
  if (parts.length === 0 || Math.abs(sum - pct) > 1) return undefined;
  return `${parts.join(' · ')} of pool`;
}

function grokWalletRow(cfg: Record<string, unknown>, nowMs: number): RawBucket | undefined {
  if (!isRecord(cfg.prepaidBalance)) return undefined;
  const rawVal = cfg.prepaidBalance.val;
  const cents = rawVal === undefined ? 0 : strictNumber(rawVal);
  if (cents === undefined || cents <= 0) return undefined;
  const balanceUsd = roundMoney(cents / 100);
  if (balanceUsd <= 0) return undefined;
  return meteredBucket({
    provider: 'xai',
    model_id: 'xai-prepaid',
    display_name: 'Grok',
    window_label: 'Prepaid wallet',
    balance_usd: balanceUsd,
    last_updated: new Date(nowMs).toISOString(),
    notes: GROK_WALLET_NOTES,
  });
}

function grokPlanRow(args: {
  window: 'weekly' | 'monthly';
  usedPct: number;
  period: GrokPeriod;
  nowMs: number;
  planLabel: string;
  notes?: string;
}): RawBucket {
  const isWeekly = args.window === 'weekly';
  return planWindowBucket({
    provider: 'xai',
    model_id: isWeekly ? 'xai-weekly' : 'xai-monthly',
    display_name: 'Grok',
    window_label: isWeekly ? 'Weekly' : 'Monthly',
    tier_type: 'periodic_fixed',
    used_pct: args.usedPct,
    reset_in_seconds: Math.max(0, Math.round((args.period.endMs - args.nowMs) / 1000)),
    resets_at: new Date(args.period.endMs).toISOString(),
    limit_window_hours: Math.round(args.period.hours * 10) / 10,
    last_updated: new Date(args.nowMs).toISOString(),
    ...(args.planLabel ? { limit_label: args.planLabel } : {}),
    ...(args.notes !== undefined ? { notes: args.notes } : {}),
  });
}

export function parseGrokBilling(
  payload: unknown,
  nowMs: number,
  opts?: { planLabel?: string },
): RawBucket[] {
  try {
    if (!Number.isFinite(nowMs) || !isRecord(payload) || !isRecord(payload.config)) return [];
    const cfg = payload.config;
    const planLabel =
      typeof opts?.planLabel === 'string'
        ? opts.planLabel.trim().slice(0, 40).trim()
        : '';
    const rawPct = strictNumber(cfg.creditUsagePercent);
    const validPct = rawPct !== undefined && rawPct >= 0 && rawPct <= 100 ? rawPct : undefined;
    const productNotes = grokProductNotes(cfg.productUsage, validPct);

    let planRow: RawBucket | undefined;
    if (cfg.isUnifiedBillingUser === false) {
      const limitCents = isRecord(cfg.monthlyLimit) ? strictNumber(cfg.monthlyLimit.val) : undefined;
      const usedCents = isRecord(cfg.used) ? strictNumber(cfg.used.val) : undefined;
      const period = parsePeriodPair(cfg.billingPeriodStart, cfg.billingPeriodEnd);
      if (
        limitCents !== undefined &&
        limitCents > 0 &&
        usedCents !== undefined &&
        usedCents >= 0 &&
        period
      ) {
        const windowKind =
          period.hours >= GROK_WEEKLY_MIN_H && period.hours <= GROK_WEEKLY_MAX_H
            ? 'weekly'
            : 'monthly';
        planRow = grokPlanRow({
          window: windowKind,
          usedPct: roundPct((usedCents / limitCents) * 100),
          period,
          nowMs,
          planLabel,
          ...(productNotes !== undefined ? { notes: productNotes } : {}),
        });
      }
    } else {
      const periodObj = isRecord(cfg.currentPeriod) ? cfg.currentPeriod : undefined;
      const period = periodObj ? parsePeriodPair(periodObj.start, periodObj.end) : undefined;
      const windowKind =
        period && periodObj ? unifiedWindowFor(periodObj.type, period.hours) : undefined;
      const usedPct =
        cfg.creditUsagePercent === undefined
          ? cfg.isUnifiedBillingUser === true
            ? 0
            : undefined
          : validPct !== undefined
            ? roundPct(validPct)
            : undefined;
      if (period && windowKind && usedPct !== undefined) {
        planRow = grokPlanRow({
          window: windowKind,
          usedPct,
          period,
          nowMs,
          planLabel,
          ...(productNotes !== undefined ? { notes: productNotes } : {}),
        });
      }
    }

    const rows: RawBucket[] = [];
    if (planRow) rows.push(planRow);
    const walletRow = grokWalletRow(cfg, nowMs);
    if (walletRow) rows.push(walletRow);
    return rows;
  } catch {
    return [];
  }
}

export async function scrapeXai(deps?: GrokScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const nowFn = deps?.nowMs ?? (() => Date.now());
    const readFile = deps?.readFile ?? ((p: string): string => fs.readFileSync(p, 'utf8'));

    let token = (env.GROK_OAUTH_TOKEN ?? '').trim();
    if (!token) {
      const explicitPath = (env.GROK_AUTH_PATH ?? '').trim();
      const grokHome = (env.GROK_HOME ?? '').trim();
      const authPath = explicitPath
        ? explicitPath
        : grokHome
          ? path.join(grokHome, 'auth.json')
          : path.join(os.homedir(), '.grok', 'auth.json');

      let authText: string;
      try {
        authText = readFile(authPath);
      } catch {
        return grokPlaceholder(GROK_MISSING_TOKEN_REASON);
      }
      let authJson: unknown;
      try {
        authJson = JSON.parse(authText) as unknown;
      } catch {
        return grokPlaceholder(GROK_MISSING_TOKEN_REASON);
      }
      const extracted = extractGrokOauthToken(authJson, nowFn());
      if (!extracted) return grokPlaceholder(GROK_MISSING_TOKEN_REASON);
      token = extracted;
    }

    const headers = {
      Authorization: `Bearer ${token}`,
      'x-xai-token-auth': 'xai-grok-cli',
      Accept: 'application/json',
    };

    let billingPayload: unknown;
    try {
      const res = await fetchJson(
        GROK_BILLING_URL,
        { method: 'GET', redirect: 'manual', headers },
        HTTP_TIMEOUT_MS,
      );
      billingPayload = res.data;
    } catch (err) {
      return grokPlaceholder(grokBillingErrorReason(err));
    }

    let planLabel: string | undefined;
    try {
      const settingsRes = await fetchJson(
        GROK_SETTINGS_URL,
        { method: 'GET', redirect: 'manual', headers },
        HTTP_TIMEOUT_MS,
      );
      if (isRecord(settingsRes.data) && typeof settingsRes.data.subscription_tier_display === 'string') {
        const trimmed = settingsRes.data.subscription_tier_display.trim();
        if (trimmed) planLabel = trimmed;
      }
    } catch {
      planLabel = undefined;
    }

    const parsed = parseGrokBilling(billingPayload, nowFn(), planLabel ? { planLabel } : {});
    return parsed.length > 0 ? parsed : grokPlaceholder(GROK_NO_DATA_REASON);
  } catch {
    return grokPlaceholder(GROK_UNEXPECTED_REASON);
  }
}
