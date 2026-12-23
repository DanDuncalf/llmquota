// =============================================================================
// Kiro — quota scraper (KIRO_API_KEY monthly credits + postpaid overage spend)
// =============================================================================
// Reads AmazonCodeWhispererService.GetUsageLimits on q.us-east-1.amazonaws.com
// with a paid-plan API key (`ksk_…` from https://app.kiro.dev -> API Keys).
// `currentUsage` includes overage credits, so plan-only consumption subtracts
// `currentOverages`. `nextDateReset` is Unix seconds (can serialize in scientific
// notation like "1.7882208E9"), never milliseconds. Bonus pack `expiresAt` is
// independent rollover expiry and never used as a monthly reset. Overage is
// postpaid spend (`spend_usd` only — never `backup_enabled`/`balance_usd`).
// Pure parser never calls Date.now() and never throws. MVP is single-account
// KIRO_API_KEY only: no OAuth/SQLite token caches, no kiro-cli subprocess, and no
// `profileArn` body field. Secrets and error bodies never enter reasons/notes.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  HttpError,
  httpJsonMeta,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

const KIRO_USAGE_URL = 'https://q.us-east-1.amazonaws.com/';
const KIRO_REQUEST_BODY = '{"origin":"AI_EDITOR","resourceType":"AGENTIC_REQUEST"}';

export interface KiroScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function kiroUsageUnavailable(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'kiro-usage',
      provider: 'kiro',
      display_name: 'Kiro',
      window_label: 'Usage',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

function precisionOrInt(precisionRaw: unknown, intRaw: unknown): number | undefined {
  return strictNumber(precisionRaw) ?? strictNumber(intRaw);
}

function kiroResetEndMs(
  breakdown: Record<string, unknown>,
  root: Record<string, unknown>,
): number | undefined {
  const sec = strictNumber(breakdown.nextDateReset ?? root.nextDateReset);
  if (sec === undefined || sec < 1e9 || sec > 4.1e9) return undefined;
  return sec * 1000;
}

function kiroSubscriptionTitle(root: Record<string, unknown>): string | undefined {
  const raw = asRecord(root.subscriptionInfo)?.subscriptionTitle ?? root.subscriptionTitle;
  if (typeof raw !== 'string') return undefined;
  const trimmed = raw.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}

function kiroBonusSummary(bonuses: unknown): string | undefined {
  if (!Array.isArray(bonuses) || bonuses.length === 0) return undefined;
  const parts = bonuses.map((entry) => {
    const b = asRecord(entry);
    const name =
      b && typeof b.displayName === 'string' && b.displayName.trim()
        ? b.displayName.trim()
        : 'Bonus pack';
    const used = b ? precisionOrInt(b.currentUsageWithPrecision, b.currentUsage) : undefined;
    const limit = b ? precisionOrInt(b.usageLimitWithPrecision, b.usageLimit) : undefined;
    const expSec = b ? strictNumber(b.expiresAt) : undefined;
    const expText =
      expSec !== undefined && expSec >= 1e9 && expSec <= 4.1e9
        ? new Date(expSec * 1000).toISOString()
        : 'unknown';
    return `${name}: ${used ?? 'unknown'} / ${limit ?? 'unknown'} credits, expires ${expText}`;
  });
  return `Bonus packs (independent expiry, not monthly reset): ${parts.join('; ')}`;
}

function kiroOverageStatus(root: Record<string, unknown>): string {
  const raw = asRecord(root.overageConfiguration)?.overageStatus;
  return typeof raw === 'string' && raw.trim() ? raw.trim() : 'UNKNOWN';
}

function kiroOverageLimitLabel(b: Record<string, unknown>): string | undefined {
  const cap = precisionOrInt(b.overageCapWithPrecision, b.overageCap);
  const rate = strictNumber(b.overageRate);
  const parts: string[] = [];
  if (cap !== undefined && cap >= 0) parts.push(`Cap ${cap} credits`);
  if (rate !== undefined && rate >= 0) parts.push(`$${rate}/credit`);
  return parts.length > 0 ? parts.join(' · ') : undefined;
}

export function parseKiroUsageLimits(payload: unknown, nowMs: number): RawBucket[] {
  const root = asRecord(payload);
  if (!root || !Array.isArray(root.usageBreakdownList)) {
    return kiroUsageUnavailable('Kiro usage response schema mismatch');
  }
  const credits = root.usageBreakdownList
    .map((entry) => asRecord(entry))
    .filter((entry): entry is Record<string, unknown> => entry?.resourceType === 'CREDIT');
  if (credits.length !== 1) {
    return kiroUsageUnavailable('Kiro usage response schema mismatch');
  }
  const b = credits[0];

  const totalUsed = precisionOrInt(b.currentUsageWithPrecision, b.currentUsage);
  const overageUsed = precisionOrInt(b.currentOveragesWithPrecision, b.currentOverages) ?? 0;
  const planLimit = precisionOrInt(b.usageLimitWithPrecision, b.usageLimit);
  if (
    totalUsed === undefined ||
    overageUsed < 0 ||
    planLimit === undefined ||
    planLimit <= 0
  ) {
    return kiroUsageUnavailable('Kiro monthly credit usage/limit invalid');
  }
  const planUsed = totalUsed - overageUsed;
  if (!Number.isFinite(planUsed) || planUsed < 0) {
    return kiroUsageUnavailable('Kiro monthly credit usage/limit invalid');
  }

  const endMs = kiroResetEndMs(b, root);
  if (endMs === undefined) {
    return kiroUsageUnavailable('Kiro monthly reset timestamp missing or invalid');
  }

  const bonusNotes = kiroBonusSummary(b.bonuses);
  const overBonusLimit = planUsed > planLimit;
  if (overBonusLimit && !bonusNotes) {
    return kiroUsageUnavailable('Kiro plan usage exceeds monthly limit without bonus credits');
  }

  const title = kiroSubscriptionTitle(root);
  const planLabel = title ?? 'Kiro';
  const resetsAt = new Date(endMs).toISOString();
  const baseLabel = `${planUsed} / ${planLimit} credits · ${planLabel}`;
  const limitLabel = overBonusLimit ? `${baseLabel} (includes bonus credits)` : baseLabel;
  const baseNote = `${planLabel} monthly credits (plan-only excludes overage)`;

  const monthly: RawBucket = {
    ...planWindowBucket({
      provider: 'kiro',
      model_id: 'kiro-monthly',
      display_name: 'Kiro · Monthly credits',
      window_label: 'Monthly credits',
      tier_type: 'periodic_fixed',
      used_pct: roundPct((planUsed / planLimit) * 100),
      reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
      resets_at: resetsAt,
      limit_label: limitLabel,
      last_updated: new Date(nowMs).toISOString(),
      notes: bonusNotes ? `${baseNote}; ${bonusNotes}` : baseNote,
    }),
    renewal: {
      at: resetsAt,
      cycle: 'monthly',
      ...(title ? { plan: title } : {}),
      source: 'provider_api',
    },
  };

  const rows: RawBucket[] = [monthly];
  const overageCharges = strictNumber(b.overageCharges);
  if (overageCharges !== undefined && overageCharges >= 0) {
    rows.push(
      meteredBucket({
        provider: 'kiro',
        model_id: 'kiro-overage',
        display_name: 'Kiro · Overage',
        window_label: 'Overage',
        spend_usd: roundMoney(overageCharges),
        limit_label: kiroOverageLimitLabel(b),
        last_updated: new Date(nowMs).toISOString(),
        notes: `Overage billing status: ${kiroOverageStatus(root)} (postpaid spend, not prepaid backup)`,
      }),
    );
  }
  return rows;
}

function kiroHttpErrorReason(err: HttpError): string {
  if (err.status === 401 || err.status === 403) {
    return 'Kiro key rejected (HTTP 401/403)';
  }
  if (err.status === 429) {
    return typeof err.retryAfterSeconds === 'number' && Number.isFinite(err.retryAfterSeconds)
      ? `Kiro quota rate limited (HTTP 429) — retry after ${err.retryAfterSeconds}s`
      : 'Kiro quota rate limited (HTTP 429)';
  }
  if (err.status >= 300 && err.status < 400) {
    return `Kiro quota returned an unexpected redirect (HTTP ${err.status}) — refused to follow`;
  }
  return `Kiro quota request failed (HTTP ${err.status})`;
}

export async function scrapeKiro(deps?: KiroScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const apiKey = env.KIRO_API_KEY?.trim() ?? '';
    if (!apiKey) {
      return kiroUsageUnavailable('set KIRO_API_KEY from app.kiro.dev API Keys');
    }
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const nowMs = deps?.nowMs ?? (() => Date.now());
    const res = await fetchJson(
      KIRO_USAGE_URL,
      {
        method: 'POST',
        redirect: 'manual',
        headers: {
          'Content-Type': 'application/x-amz-json-1.0',
          'X-Amz-Target': 'AmazonCodeWhispererService.GetUsageLimits',
          tokentype: 'API_KEY',
          Authorization: `Bearer ${apiKey}`,
        },
        body: KIRO_REQUEST_BODY,
      },
      HTTP_TIMEOUT_MS,
    );
    return parseKiroUsageLimits(res.data, nowMs());
  } catch (err) {
    if (err instanceof HttpError) {
      return kiroUsageUnavailable(kiroHttpErrorReason(err));
    }
    return kiroUsageUnavailable('Kiro quota request failed or timed out');
  }
}
