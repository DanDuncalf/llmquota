// =============================================================================
// Windsurf / Devin Desktop — quota scraper (Route A daily/weekly + overage)
// =============================================================================
// Route A (app.devin.ai JSON) is the sole daily/weekly source in MVP: its
// daily_percentage/weekly_percentage fields are already USED percent (never
// 100 - x). Route B (server.codeium.com Connect JSON) supplies planEnd renewal,
// legacy BILLING_STRATEGY_CREDITS monthly credits, and a micros overage fallback
// only when Route A omits both overage fields. Pure mappers never call Date.now()
// for reset math — callers pass nowMs. Secrets are never written to reasons/notes.
// =============================================================================

import type { QuotaRenewal } from '../../types/quota.js';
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

const ROUTE_A_HOST = 'https://app.devin.ai';
const ROUTE_B_URL =
  'https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus';
const WINDOW_RESET_TZ_PATTERN = /([zZ]|[+-]\d{2}:?\d{2})$/;
const MAX_PCT_OVERSHOOT = 100.0001;

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function windsurfResetMs(raw: unknown, nowMs: number): number | undefined {
  if (
    typeof raw === 'string' &&
    strictNumber(raw) === undefined &&
    !WINDOW_RESET_TZ_PATTERN.test(raw.trim())
  ) {
    return undefined;
  }
  const ms = timestampMsFrom(raw);
  return ms !== undefined && ms > nowMs ? ms : undefined;
}

function windsurfUsedPct(raw: unknown): number | undefined {
  const n = strictNumber(raw);
  if (n === undefined || n < 0 || n > MAX_PCT_OVERSHOOT) return undefined;
  return roundPct(Math.min(100, n));
}

function windsurfOverageUsdFromRouteA(root: Record<string, unknown>): number | undefined {
  const dollars = strictNumber(root.overage_balance);
  const cents = dollars === undefined ? strictNumber(root.overage_balance_cents) : undefined;
  const balance =
    dollars !== undefined ? dollars : cents !== undefined ? cents / 100 : undefined;
  if (balance === undefined || balance <= 0) return undefined;
  const rounded = roundMoney(balance);
  return rounded > 0 ? rounded : undefined;
}

function windsurfMeteredOverageRow(balanceUsd: number, nowMs: number): RawBucket {
  return meteredBucket({
    provider: 'windsurf',
    model_id: 'windsurf-overage',
    display_name: 'Windsurf · On-demand credits',
    window_label: 'On-demand credits',
    balance_usd: balanceUsd,
    backup_enabled: balanceUsd > 0,
    last_updated: new Date(nowMs).toISOString(),
    notes: 'Rolls over; spent after included quota',
  });
}

function windsurfWindowUnavailable(
  modelId: string,
  windowLabel: string,
  reason: string,
): RawBucket {
  return unavailableBucket({
    model_id: modelId,
    provider: 'windsurf',
    display_name: `Windsurf · ${windowLabel}`,
    window_label: windowLabel,
    tier_type: 'periodic_fixed',
    reason,
  });
}

function windsurfQuotaPlaceholder(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'windsurf-quota',
      provider: 'windsurf',
      display_name: 'Windsurf',
      window_label: 'Windsurf quota',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

export function parseWindsurfQuotaUsage(
  payload: unknown,
  nowMs: number,
  renewal?: QuotaRenewal,
): RawBucket[] {
  const root = asRecord(payload);
  if (!root) return [];
  const rows: RawBucket[] = [];
  const isQuotaPlan = root.is_quota_plan === true && root.has_quota_allocation !== false;

  if (isQuotaPlan) {
    const windows = [
      {
        modelId: 'windsurf-daily',
        label: 'Daily',
        hours: 24,
        hidden: root.hide_daily_quota === true,
        pct: windsurfUsedPct(root.daily_percentage),
        endMs: windsurfResetMs(root.daily_reset_at, nowMs),
      },
      {
        modelId: 'windsurf-weekly',
        label: 'Weekly',
        hours: 168,
        hidden: root.hide_weekly_quota === true,
        pct: windsurfUsedPct(root.weekly_percentage),
        endMs: windsurfResetMs(root.weekly_reset_at, nowMs),
      },
    ];
    for (const w of windows) {
      if (w.hidden) continue;
      if (w.pct === undefined) {
        rows.push(
          windsurfWindowUnavailable(
            w.modelId,
            w.label,
            `Windsurf ${w.label.toLowerCase()} percentage missing or invalid`,
          ),
        );
      } else if (w.endMs === undefined) {
        rows.push(
          windsurfWindowUnavailable(
            w.modelId,
            w.label,
            `Windsurf ${w.label.toLowerCase()} reset timestamp missing, invalid, or in the past`,
          ),
        );
      } else {
        rows.push(
          planWindowBucket({
            provider: 'windsurf',
            model_id: w.modelId,
            display_name: `Windsurf · ${w.label}`,
            window_label: w.label,
            tier_type: 'periodic_fixed',
            used_pct: w.pct,
            reset_in_seconds: Math.max(0, Math.round((w.endMs - nowMs) / 1000)),
            resets_at: new Date(w.endMs).toISOString(),
            limit_window_hours: w.hours,
            last_updated: new Date(nowMs).toISOString(),
          }),
        );
      }
    }

    if (renewal) {
      const firstPlanIdx = rows.findIndex((r) => r.tier_type !== 'metered' && !r.unavailable);
      if (firstPlanIdx >= 0) {
        rows[firstPlanIdx] = { ...rows[firstPlanIdx], renewal };
      }
    }
  }

  const overageUsd = windsurfOverageUsdFromRouteA(root);
  if (overageUsd !== undefined) {
    rows.push(windsurfMeteredOverageRow(overageUsd, nowMs));
  }
  return rows;
}

export interface WindsurfOrgPath {
  pathSegment: string;
  orgHeaderId?: string;
  altPathSegment?: string;
}

export function windsurfOrgPath(orgInput: string): WindsurfOrgPath {
  const input = orgInput.trim();
  if (input.startsWith('organizations/')) {
    const inner = input.slice('organizations/'.length);
    return {
      pathSegment: input,
      ...(inner ? { orgHeaderId: inner } : {}),
    };
  }
  if (input.startsWith('org/')) {
    return { pathSegment: input };
  }
  if (input.startsWith('org_') || input.startsWith('org-')) {
    return {
      pathSegment: `organizations/${input}`,
      orgHeaderId: input,
      altPathSegment: `org/${input}`,
    };
  }
  return {
    pathSegment: `org/${input}`,
    altPathSegment: `organizations/${input}`,
  };
}

function windsurfRouteBParts(payload: unknown): {
  planStatus?: Record<string, unknown>;
  planInfo?: Record<string, unknown>;
} {
  const root = asRecord(payload);
  const planStatus = root ? asRecord(root.planStatus) : undefined;
  const planInfo = root
    ? asRecord(root.planInfo) ?? (planStatus ? asRecord(planStatus.planInfo) : undefined)
    : undefined;
  return { planStatus, planInfo };
}

function windsurfSafePlanName(
  planInfo: Record<string, unknown> | undefined,
  secret?: string,
): string | undefined {
  const raw = planInfo && typeof planInfo.planName === 'string' ? planInfo.planName.trim() : '';
  if (!raw) return undefined;
  if (secret && raw.includes(secret)) return undefined;
  return raw;
}

function windsurfPlanEndRenewal(
  payload: unknown,
  nowMs: number,
  secret?: string,
): QuotaRenewal | undefined {
  const { planStatus, planInfo } = windsurfRouteBParts(payload);
  const endMs = timestampMsFrom(planStatus?.planEnd ?? planInfo?.planEnd);
  if (endMs === undefined || endMs <= nowMs) return undefined;
  const planName = windsurfSafePlanName(planInfo, secret);
  return {
    at: new Date(endMs).toISOString(),
    cycle: 'monthly',
    ...(planName !== undefined ? { plan: planName } : {}),
    source: 'provider_api',
  };
}

export function parseWindsurfLegacyCredits(payload: unknown, nowMs: number): RawBucket[] {
  const { planStatus, planInfo } = windsurfRouteBParts(payload);
  if (!planInfo || !planStatus || planInfo.billingStrategy !== 'BILLING_STRATEGY_CREDITS') {
    return [];
  }
  const monthly = strictNumber(planInfo.monthlyPromptCredits);
  const used = strictNumber(planStatus.usedPromptCredits);
  if (monthly === undefined || monthly <= 0 || used === undefined || used < 0) return [];
  const renewal = windsurfPlanEndRenewal(payload, nowMs);
  if (!renewal) return [];
  const endMs = Date.parse(renewal.at);
  const row = planWindowBucket({
    provider: 'windsurf',
    model_id: 'windsurf-monthly-credits',
    display_name: 'Windsurf · Monthly credits',
    window_label: 'Monthly credits',
    tier_type: 'periodic_fixed',
    used_pct: roundPct((used / monthly) * 100),
    reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
    resets_at: new Date(endMs).toISOString(),
    last_updated: new Date(nowMs).toISOString(),
  });
  return [{ ...row, renewal }];
}

export function windsurfOverageFromMicros(
  payload: unknown,
  nowMs: number,
): RawBucket | undefined {
  const { planStatus } = windsurfRouteBParts(payload);
  const micros = strictNumber(planStatus?.overageBalanceMicros);
  if (micros === undefined || micros <= 0) return undefined;
  const usd = roundMoney(micros / 1_000_000);
  return usd > 0 ? windsurfMeteredOverageRow(usd, nowMs) : undefined;
}

export interface WindsurfScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function windsurfRouteBInit(apiKey: string): RequestInit {
  return {
    method: 'POST',
    redirect: 'manual',
    headers: {
      'Content-Type': 'application/json',
      'Connect-Protocol-Version': '1',
      Accept: 'application/json',
    },
    body: JSON.stringify({
      metadata: {
        apiKey,
        ideName: 'devin',
        ideVersion: '1.108.2',
        extensionName: 'devin',
        extensionVersion: '1.108.2',
        locale: 'en',
      },
    }),
  };
}

function windsurfErrorReason(err: unknown): string {
  if (err instanceof HttpError) {
    if (err.status === 401 || err.status === 403) {
      return 'run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)';
    }
    if (err.status === 429) {
      return err.retryAfterSeconds !== undefined
        ? `Windsurf quota rate limited (HTTP 429) — retry after ${err.retryAfterSeconds}s`
        : 'Windsurf quota rate limited (HTTP 429)';
    }
    if (err.status >= 300 && err.status < 400) {
      return `Windsurf quota returned an unexpected redirect (HTTP ${err.status}) — refused to follow`;
    }
    return `Windsurf quota request failed (HTTP ${err.status})`;
  }
  return 'Windsurf quota request failed or timed out';
}

export async function scrapeWindsurf(deps?: WindsurfScraperDeps): Promise<RawBucket[]> {
  try {
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const env = deps?.env ?? process.env;
    const nowMs = (deps?.nowMs ?? (() => Date.now()))();
    const apiKey = env.WINDSURF_API_KEY?.trim() ?? '';
    const orgInput = env.DEVIN_ORG_ID?.trim() ?? '';

    if (!apiKey) {
      return windsurfQuotaPlaceholder('set WINDSURF_API_KEY from devin auth login CLI credentials');
    }
    if (!orgInput) {
      return windsurfQuotaPlaceholder('set DEVIN_ORG_ID for Windsurf quota');
    }

    const org = windsurfOrgPath(orgInput);
    const routeAUrl = (pathSegment: string): string =>
      `${ROUTE_A_HOST}/api/${pathSegment}/billing/quota/usage`;
    const routeAHeaders: Record<string, string> = {
      Authorization: `Bearer ${apiKey}`,
      Accept: 'application/json',
      ...(org.orgHeaderId !== undefined ? { 'x-cog-org-id': org.orgHeaderId } : {}),
    };
    const getRouteA = async (pathSegment: string): Promise<unknown> =>
      (
        await fetchJson(
          routeAUrl(pathSegment),
          { method: 'GET', redirect: 'manual', headers: routeAHeaders },
          HTTP_TIMEOUT_MS,
        )
      ).data;

    let routeAPayload: unknown;
    try {
      routeAPayload = await getRouteA(org.pathSegment);
    } catch (err) {
      if (
        err instanceof HttpError &&
        err.status === 404 &&
        org.altPathSegment !== undefined &&
        org.altPathSegment !== org.pathSegment
      ) {
        try {
          routeAPayload = await getRouteA(org.altPathSegment);
        } catch (altErr) {
          return windsurfQuotaPlaceholder(windsurfErrorReason(altErr));
        }
      } else {
        return windsurfQuotaPlaceholder(windsurfErrorReason(err));
      }
    }

    let routeBPayload: unknown;
    try {
      routeBPayload = (await fetchJson(ROUTE_B_URL, windsurfRouteBInit(apiKey), HTTP_TIMEOUT_MS)).data;
    } catch {
      routeBPayload = undefined;
    }

    const legacyRows = parseWindsurfLegacyCredits(routeBPayload, nowMs).map((row) => {
      if (!row.renewal?.plan?.includes(apiKey)) return row;
      const { plan: _redactedPlan, ...safeRenewal } = row.renewal;
      return { ...row, renewal: safeRenewal };
    });
    const renewal =
      legacyRows.length === 0 ? windsurfPlanEndRenewal(routeBPayload, nowMs, apiKey) : undefined;
    const routeARows = parseWindsurfQuotaUsage(
      routeAPayload,
      nowMs,
      legacyRows.length > 0 ? undefined : renewal,
    );
    const combined = [...routeARows, ...legacyRows];

    const routeARoot = asRecord(routeAPayload);
    if (
      routeARoot &&
      !('overage_balance' in routeARoot) &&
      !('overage_balance_cents' in routeARoot) &&
      !combined.some((r) => r.model_id === 'windsurf-overage')
    ) {
      const microsRow = windsurfOverageFromMicros(routeBPayload, nowMs);
      if (microsRow) combined.push(microsRow);
    }

    if (combined.length === 0) {
      if (!routeARoot) {
        return windsurfQuotaPlaceholder('invalid Windsurf quota response');
      }
      return windsurfQuotaPlaceholder(
        'Windsurf plan has no active quota allocation or positive overage balance',
      );
    }
    return combined;
  } catch (err) {
    return windsurfQuotaPlaceholder(windsurfErrorReason(err));
  }
}
