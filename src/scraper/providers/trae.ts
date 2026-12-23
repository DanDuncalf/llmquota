// =============================================================================
// Trae Intl & CN — entitlements scraper (existing card `trae`)
// =============================================================================
// Intl (`api-sg-central.trae.ai` or `api-us-east.trae.ai`) sends `TRAE_ACCESS_TOKEN`
// with the literal `Cloud-IDE-JWT ` scheme (NOT Bearer) plus Cloud-IDE headers and
// combines basic+bonus USD on one `trae-usage` row (`renewal` from `end_time`).
// CN (`api.trae.cn` only) trades `TRAE_COOKIE` for an in-memory `Result.Token` via
// GetUserToken, then POSTs v2 `user_current_entitlement_list` with MANDATORY
// `require_usage: true` (omitting it lets usage amounts come back absent and look
// like 0 used). Never call `ExchangeToken` — it spends/rotates Trae's refresh token
// and signs the IDE out. Never fall back across regions or call ide_user_ent_usage.
// CN `usage_summary` credits have no authoritative aggregate reset: pack expiries
// are bonus/promo expiries, so rows carry `reset_unknown: true` (priority 50 NONE,
// never `resets_at` from a pack). Enterprise JWTs are skipped locally before
// fetching because enterprise hosts 404 and personal endpoints return a personal
// free pack. Secrets and upstream messages never enter reasons, notes or logs.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  HttpError,
  httpJsonMeta,
  infoBucket,
  planWindowBucket,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import type { QuotaRenewal } from '../../types/quota.js';

const TRAE_INTL_SG_BASE = 'https://api-sg-central.trae.ai';
const TRAE_INTL_US_BASE = 'https://api-us-east.trae.ai';
const TRAE_CN_ORIGIN = 'https://www.trae.cn';
const TRAE_CN_API_BASE = 'https://api.trae.cn';
const TRAE_INTL_ENT_PATH = '/trae/api/v1/pay/user_current_entitlement_list';
const TRAE_CN_ENT_PATH = '/trae/api/v2/pay/user_current_entitlement_list';
const TRAE_CN_TOKEN_PATH = '/cloudide/api/v3/common/GetUserToken';
const TRAE_APP_ID = '6eefa01c-1036-4c7e-9ca5-d891f63bfcd8';
const TRAE_IDE_VERSION = '3.5.51';

const TRAE_MISSING_INTL_TOKEN_REASON = 'set TRAE_ACCESS_TOKEN (IDE JWT from Trae intl) for TRAE_REGION=intl';
const TRAE_MISSING_CN_COOKIE_REASON = 'set TRAE_COOKIE from a signed-in api.trae.cn request for TRAE_REGION=cn';
const TRAE_ENTERPRISE_REASON = 'Trae enterprise seat quota is not exposed by consumer endpoints';
const TRAE_CN_SESSION_REASON = 'Trae CN session expired — re-paste TRAE_COOKIE';
const TRAE_INTL_SESSION_REASON = 'Trae intl token expired — re-paste TRAE_ACCESS_TOKEN';
const TRAE_DEVICE_REASON = 'Trae entitlement request rejected (code 4014) — check token or TRAE_DEVICE_ID';
const TRAE_REQUEST_FAILED_REASON = 'Trae entitlement request failed or timed out';
const TRAE_INTL_EMPTY_REASON = 'Trae intl entitlement response had no active quota pack (shape or limit changed)';
const TRAE_CN_EMPTY_REASON = 'Trae CN entitlement response had no usable credit quota or active pack data';
const TRAE_UNLIMITED_NOTES = 'Unlimited credits per active plan pack (no fixed quota denominator)';

export interface TraeScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

type TraeFetchJson = typeof httpJsonMeta;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return isRecord(value) ? value : undefined;
}

function nonBlankString(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}

function optionalTraeAmount(raw: unknown): number | undefined {
  if (raw === undefined || raw === null) return 0;
  const n = strictNumber(raw);
  return n !== undefined && n >= 0 ? n : undefined;
}

function traePackList(root: Record<string, unknown>): unknown[] {
  if (Array.isArray(root.user_entitlement_pack_list)) return root.user_entitlement_pack_list;
  const data = asRecord(root.data);
  if (data && Array.isArray(data.user_entitlement_pack_list)) return data.user_entitlement_pack_list;
  return [];
}

function traePlaceholder(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'trae-entitlements',
      provider: 'trae',
      display_name: 'Trae',
      window_label: 'Plan allowance',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

export function isTraeEnterpriseJwt(jwt: string): boolean {
  try {
    if (typeof jwt !== 'string') return false;
    const parts = jwt.split('.');
    if (parts.length !== 3 || !parts[0] || !parts[1] || !parts[2]) return false;
    if (!/^[A-Za-z0-9_-]+$/.test(parts[1])) return false;
    const parsed: unknown = JSON.parse(Buffer.from(parts[1], 'base64url').toString('utf8'));
    const data = isRecord(parsed) ? asRecord(parsed.data) : undefined;
    if (!data) return false;
    if (data.tob_tenant_id) return true;
    return typeof data.tenant_id === 'string' && data.tenant_id.startsWith('tob');
  } catch {
    return false;
  }
}

export function parseTraeIntlEntitlements(payload: unknown, nowMs: number): RawBucket[] {
  try {
    const root = asRecord(payload);
    if (!root || !Number.isFinite(nowMs)) return [];
    for (const item of traePackList(root)) {
      const pack = asRecord(item);
      const base = pack ? asRecord(pack.entitlement_base_info) : undefined;
      const quota = base ? asRecord(base.quota) : undefined;
      if (!pack || !base || !quota) continue;
      const basicLimit = strictNumber(quota.basic_usage_limit);
      if (basicLimit === undefined || basicLimit < 0) continue;
      const bonusRaw = quota.bonus_usage_limit;
      const bonusLimit =
        bonusRaw === undefined || bonusRaw === null ? 0 : strictNumber(bonusRaw);
      if (bonusLimit === undefined || bonusLimit < 0) continue;
      const total = basicLimit + bonusLimit;
      if (!Number.isFinite(total) || total <= 0) continue;
      const endMs = timestampMsFrom(base.end_time);
      if (endMs === undefined || endMs <= nowMs) continue;
      if (pack.usage !== undefined && pack.usage !== null && !isRecord(pack.usage)) continue;
      const usage = asRecord(pack.usage);
      const basicUsed = optionalTraeAmount(usage?.basic_usage_amount);
      const bonusUsed = optionalTraeAmount(usage?.bonus_usage_amount);
      if (basicUsed === undefined || bonusUsed === undefined) continue;
      const used = basicUsed + bonusUsed;
      if (!Number.isFinite(used)) continue;
      const startMs = timestampMsFrom(base.start_time);
      const windowHours =
        startMs !== undefined && endMs > startMs ? (endMs - startMs) / 3_600_000 : undefined;
      const resetsAt = new Date(endMs).toISOString();
      const planName = nonBlankString(pack.display_desc) ?? nonBlankString(base.display_desc);
      const renewal: QuotaRenewal = {
        at: resetsAt,
        cycle: 'monthly',
        ...(planName !== undefined ? { plan: planName } : {}),
        source: 'provider_api',
      };
      const limitLabel =
        `$${used.toFixed(2)} of $${total.toFixed(2)} used ` +
        `(basic $${basicUsed}/$${basicLimit}, bonus $${bonusUsed}/$${bonusLimit})`;
      return [
        {
          ...planWindowBucket({
            provider: 'trae',
            model_id: 'trae-usage',
            display_name: 'Trae',
            window_label: 'Plan allowance',
            tier_type: 'periodic_fixed',
            used_pct: roundPct((used / total) * 100),
            reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
            resets_at: resetsAt,
            ...(windowHours !== undefined ? { limit_window_hours: windowHours } : {}),
            limit_label: limitLabel.slice(0, 120),
            last_updated: new Date(nowMs).toISOString(),
          }),
          renewal,
        },
      ];
    }
    return [];
  } catch {
    return [];
  }
}

function traeCnRow(
  used: number,
  total: number,
  dollar: boolean,
  notes: string | undefined,
  nowMs: number,
): RawBucket {
  return planWindowBucket({
    provider: 'trae',
    model_id: 'trae-usage',
    display_name: 'Trae',
    window_label: 'Plan allowance',
    tier_type: 'periodic_fixed',
    used_pct: roundPct((used / total) * 100),
    reset_in_seconds: 0,
    reset_unknown: true,
    limit_label: dollar ? `${used} / ${total} USD` : `${used} / ${total} credits`,
    last_updated: new Date(nowMs).toISOString(),
    ...(notes !== undefined ? { notes } : {}),
  });
}

export function parseTraeCnEntitlements(payload: unknown, nowMs: number): RawBucket[] {
  try {
    const root = asRecord(payload);
    if (!root || !Number.isFinite(nowMs)) return [];
    const packs = traePackList(root);
    const summary = asRecord(root.usage_summary);
    if (root.is_credits_billing === true && summary) {
      const total = strictNumber(summary.total_amount);
      const used = strictNumber(summary.consumed_amount);
      if (total !== undefined && total > 0 && used !== undefined && used >= 0) {
        const labels: string[] = [];
        for (const item of packs) {
          const pack = asRecord(item);
          if (!pack || pack.group_type !== 0 || (pack.status !== undefined && pack.status !== 1)) {
            continue;
          }
          const label = nonBlankString(pack.display_desc);
          if (label !== undefined) labels.push(label);
        }
        return [
          traeCnRow(used, total, false, labels.length > 0 ? labels.join(' · ') : undefined, nowMs),
        ];
      }
    }

    let total = 0;
    let used = 0;
    for (const item of packs) {
      const pack = asRecord(item);
      if (!pack || (pack.status !== undefined && pack.status !== 1)) continue;
      const base = asRecord(pack.entitlement_base_info);
      const quota = asRecord(base?.quota);
      const extraQuota = asRecord(asRecord(asRecord(pack.product_extra)?.subscription_extra)?.quota);
      const limit = strictNumber(quota?.credits_limit ?? extraQuota?.credits_limit);
      if (limit === undefined) continue;
      const endMs =
        timestampMsFrom(base?.end_time) ??
        timestampMsFrom(pack.expire_time) ??
        timestampMsFrom(base?.expire_time);
      if (endMs === undefined || endMs <= nowMs) continue;
      if (limit === -1) {
        return [
          infoBucket({
            provider: 'trae',
            model_id: 'trae-usage',
            display_name: 'Trae',
            window_label: 'Plan allowance',
            limit_label: 'Unlimited',
            notes: TRAE_UNLIMITED_NOTES,
            last_updated: new Date(nowMs).toISOString(),
          }),
        ];
      }
      if (limit <= 0) continue;
      if (pack.usage !== undefined && pack.usage !== null && !isRecord(pack.usage)) continue;
      const packUsed = optionalTraeAmount(asRecord(pack.usage)?.credits_amount);
      if (packUsed === undefined) continue;
      total += limit;
      used += packUsed;
    }
    if (!Number.isFinite(total) || total <= 0 || !Number.isFinite(used)) return [];
    return [traeCnRow(used, total, root.is_dollar_usage_billing === true, undefined, nowMs)];
  } catch {
    return [];
  }
}

function traeBusinessCode(data: unknown): number | undefined {
  const code = strictNumber(asRecord(data)?.code);
  return code !== undefined && code !== 0 ? code : undefined;
}

function traeRateCodeReason(code: number): string {
  return `Trae entitlement rate/quota limited (code ${code}) — back off and retry later`;
}

function traeBusinessCodeReason(code: number, region: 'intl' | 'cn'): string {
  if (code === 4014) return TRAE_DEVICE_REASON;
  if (code === 4008 || code === 4011) return traeRateCodeReason(code);
  if (code === 1001) return region === 'cn' ? TRAE_CN_SESSION_REASON : TRAE_INTL_SESSION_REASON;
  return `Trae entitlement request rejected (code ${code})`;
}

function traeHttpErrorReason(err: unknown, region: 'intl' | 'cn'): string {
  if (err instanceof HttpError) {
    if (err.status === 401 || err.status === 403) {
      const envName = region === 'cn' ? 'TRAE_COOKIE' : 'TRAE_ACCESS_TOKEN';
      return `Trae credential rejected or expired (HTTP ${err.status}) — refresh ${envName}`;
    }
    if (err.status === 429) {
      if (
        typeof err.retryAfterSeconds === 'number' &&
        Number.isFinite(err.retryAfterSeconds) &&
        err.retryAfterSeconds > 0
      ) {
        return `Trae entitlement rate limited (HTTP 429) — retry after ${err.retryAfterSeconds}s`;
      }
      return 'Trae entitlement rate limited (HTTP 429)';
    }
    return `Trae entitlement request failed (HTTP ${err.status})`;
  }
  return TRAE_REQUEST_FAILED_REASON;
}

async function scrapeTraeIntl(
  env: NodeJS.ProcessEnv,
  fetchJson: TraeFetchJson,
  atMs: number,
): Promise<RawBucket[]> {
  const token = (env.TRAE_ACCESS_TOKEN ?? '').trim();
  if (!token) return traePlaceholder(TRAE_MISSING_INTL_TOKEN_REASON);
  if (isTraeEnterpriseJwt(token)) return traePlaceholder(TRAE_ENTERPRISE_REASON);

  const base =
    (env.TRAE_GLOBAL_CLUSTER ?? '').trim().toLowerCase() === 'us'
      ? TRAE_INTL_US_BASE
      : TRAE_INTL_SG_BASE;
  const deviceId = (env.TRAE_DEVICE_ID ?? '').trim();
  const res = await fetchJson<unknown>(
    `${base}${TRAE_INTL_ENT_PATH}`,
    {
      method: 'POST',
      redirect: 'manual',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json',
        Authorization: `Cloud-IDE-JWT ${token}`,
        'X-Cloudide-Token': token,
        'x-ide-token': token,
        'x-app-id': TRAE_APP_ID,
        'x-app-version': TRAE_IDE_VERSION,
        'x-ide-version': TRAE_IDE_VERSION,
        ...(deviceId ? { 'x-device-id': deviceId } : {}),
      },
      body: '{}',
    },
    HTTP_TIMEOUT_MS,
  );
  const code = traeBusinessCode(res.data);
  if (code !== undefined) return traePlaceholder(traeBusinessCodeReason(code, 'intl'));
  const rows = parseTraeIntlEntitlements(res.data, atMs);
  return rows.length > 0 ? rows : traePlaceholder(TRAE_INTL_EMPTY_REASON);
}

async function scrapeTraeCn(
  env: NodeJS.ProcessEnv,
  fetchJson: TraeFetchJson,
  atMs: number,
): Promise<RawBucket[]> {
  const cookie = (env.TRAE_COOKIE ?? '').trim();
  if (!cookie) return traePlaceholder(TRAE_MISSING_CN_COOKIE_REASON);

  const exchange = await fetchJson<unknown>(
    `${TRAE_CN_API_BASE}${TRAE_CN_TOKEN_PATH}`,
    {
      method: 'POST',
      redirect: 'manual',
      headers: {
        Cookie: cookie,
        'Content-Type': 'application/json',
        Origin: TRAE_CN_ORIGIN,
        Referer: `${TRAE_CN_ORIGIN}/`,
      },
      body: '{}',
    },
    HTTP_TIMEOUT_MS,
  );
  const code1 = traeBusinessCode(exchange.data);
  const tokenValue = asRecord(asRecord(exchange.data)?.Result)?.Token;
  const jwt = typeof tokenValue === 'string' ? tokenValue.trim() : '';
  if (code1 !== undefined || !jwt) {
    if (code1 === 4014) return traePlaceholder(TRAE_DEVICE_REASON);
    if (code1 === 4008 || code1 === 4011) return traePlaceholder(traeRateCodeReason(code1));
    return traePlaceholder(TRAE_CN_SESSION_REASON);
  }
  if (isTraeEnterpriseJwt(jwt)) return traePlaceholder(TRAE_ENTERPRISE_REASON);

  const res = await fetchJson<unknown>(
    `${TRAE_CN_API_BASE}${TRAE_CN_ENT_PATH}`,
    {
      method: 'POST',
      redirect: 'manual',
      headers: {
        Authorization: `Cloud-IDE-JWT ${jwt}`,
        Cookie: cookie,
        'Content-Type': 'application/json',
        Origin: TRAE_CN_ORIGIN,
        Referer: `${TRAE_CN_ORIGIN}/`,
      },
      body: JSON.stringify({ require_usage: true, full_data: true }),
    },
    HTTP_TIMEOUT_MS,
  );
  const code2 = traeBusinessCode(res.data);
  if (code2 !== undefined) return traePlaceholder(traeBusinessCodeReason(code2, 'cn'));
  const rows = parseTraeCnEntitlements(res.data, atMs);
  return rows.length > 0 ? rows : traePlaceholder(TRAE_CN_EMPTY_REASON);
}

export async function scrapeTrae(deps?: TraeScraperDeps): Promise<RawBucket[]> {
  const env = deps?.env ?? process.env;
  const region: 'intl' | 'cn' =
    (env.TRAE_REGION ?? '').trim().toLowerCase() === 'cn' ? 'cn' : 'intl';
  try {
    const atMs = (deps?.nowMs ?? (() => Date.now()))();
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    if (region === 'cn') return await scrapeTraeCn(env, fetchJson, atMs);
    return await scrapeTraeIntl(env, fetchJson, atMs);
  } catch (err) {
    return traePlaceholder(traeHttpErrorReason(err, region));
  }
}
