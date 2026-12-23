// =============================================================================
// Z.ai GLM Coding Plan scraper  (plan credit windows)
// =============================================================================
// The GLM Coding Plan is a credit-metered subscription with two stacked
// windows (per Z.ai's plan docs): a 5-hour credit cap and a weekly credit cap
// (Lite 2,000 / 10,000, Pro 12,000 / 60,000, Max 28,000 / 140,000).
//
//   GET https://api.z.ai/api/monitor/usage/quota/limit
//   Authorization: Bearer <ZAI_API_KEY>
//
// ⚠️ This endpoint is COMMUNITY-OBSERVED (used by tern-agent-quota, oh-my-pi
// and CodexBar), not published in Z.ai's docs, and NOT yet verified against a
// live account. The parser below is deliberately defensive: it accepts several
// field namings and both `{...}` and `{data: [...]}` envelopes, classifies
// each window as 5h vs weekly from its name first and its reset interval
// second, and refuses to invent numbers when nothing parses — the card then
// shows UNAVAILABLE with the payload problem instead of a bogus 0%.
// =============================================================================

import type { RawBucket } from './base.js';
import {
  accountModelSuffix,
  failBuckets,
  httpJson,
  keyedAccounts,
  keyAccountName,
  planWindowBucket,
  roundPct,
  unavailableFactory,
  HttpError,
} from './base.js';

const ENDPOINT = process.env.ZAI_USAGE_ENDPOINT ?? 'https://api.z.ai/api/monitor/usage/quota/limit';

interface ZaiWindow {
  /** Normalized view of one quota window. */
  name: string;
  limit: number;
  used: number;
  resetIso?: string;
  resetInSeconds?: number;
}

const UNAVAILABLE_SPEC = {
  model_id: 'zai-plan',
  provider: 'zai',
  display_name: 'Z.ai',
  window_label: 'plan quota',
  tier_type: 'rolling_window',
} as const;

const fail = failBuckets(UNAVAILABLE_SPEC);
const failOne = unavailableFactory(UNAVAILABLE_SPEC);

function pick(obj: Record<string, unknown>, keys: string[]): unknown {
  for (const k of keys) {
    const v = obj[k];
    if (v !== undefined && v !== null) return v;
  }
  return undefined;
}

function asNumber(v: unknown): number | undefined {
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  if (typeof v === 'string' && v.trim() !== '') {
    const n = Number.parseFloat(v);
    if (Number.isFinite(n)) return n;
  }
  return undefined;
}

/** Pull every quota-window-looking object out of an unknown payload. */
function extractWindowObjects(body: unknown): Record<string, unknown>[] {
  if (typeof body !== 'object' || body === null) return [];
  const bag = body as Record<string, unknown>;
  const candidates: unknown[] = [];
  for (const key of ['data', 'quota', 'quotas', 'usage', 'limits', 'result', 'list']) {
    const v = bag[key];
    if (Array.isArray(v)) candidates.push(...v);
    else if (typeof v === 'object' && v !== null) candidates.push(v);
  }
  // Flat payloads: the body itself or a single nested object holds the windows.
  candidates.push(bag);
  const out: Record<string, unknown>[] = [];
  for (const c of candidates) {
    if (Array.isArray(c)) {
      out.push(...c.filter((x): x is Record<string, unknown> => typeof x === 'object' && x !== null));
    } else if (typeof c === 'object' && c !== null) {
      out.push(c as Record<string, unknown>);
    }
  }
  return out;
}

function normalizeWindow(raw: Record<string, unknown>): ZaiWindow | null {
  const name = String(pick(raw, ['name', 'type', 'window', 'quota_name', 'label', 'scene']) ?? '');
  const limit = asNumber(pick(raw, ['limit', 'total', 'quota', 'total_quota', 'max', 'cap', 'total_credits']));
  const usedDirect = asNumber(pick(raw, ['used', 'usage', 'consumed', 'used_credits', 'current', 'consumption']));
  const remaining = asNumber(pick(raw, ['remaining', 'left', 'available', 'remain', 'remaining_credits']));
  if (limit === undefined || limit <= 0) return null;
  const used = usedDirect ?? (remaining !== undefined ? Math.max(0, limit - remaining) : undefined);
  if (used === undefined) return null;

  const resetIsoRaw = pick(raw, ['reset_at', 'reset_time', 'resetAt', 'end_time', 'endTime', 'expires_at', 'expire_time']);
  const resetIso = typeof resetIsoRaw === 'number' ? undefined : typeof resetIsoRaw === 'string' ? resetIsoRaw : undefined;
  const resetEpoch = typeof resetIsoRaw === 'number' ? resetIsoRaw : undefined;
  const resetInRaw = asNumber(pick(raw, ['reset_in_seconds', 'reset_in', 'resetSeconds', 'remaining_seconds']));
  return {
    name: name.toLowerCase(),
    limit,
    used,
    ...(resetIso && !Number.isNaN(Date.parse(resetIso)) ? { resetIso } : {}),
    ...(resetEpoch !== undefined
      ? { resetInSeconds: Math.max(0, Math.round(resetEpoch - Date.now() / 1000)) }
      : resetInRaw !== undefined
        ? { resetInSeconds: resetInRaw }
        : {}),
  };
}

/** 5h vs weekly classification: name first, reset interval as fallback. */
function windowKind(w: ZaiWindow): 'five_hour' | 'weekly' | null {
  if (/5\s*h|hour|session|rolling/.test(w.name)) return 'five_hour';
  if (/week/.test(w.name)) return 'weekly';
  const secs = w.resetInSeconds;
  if (secs !== undefined) {
    if (secs > 0 && secs <= 6 * 3600) return 'five_hour';
    if (secs > 24 * 3600) return 'weekly';
  }
  return null;
}

export async function scrapeZai(): Promise<RawBucket[]> {
  const accounts = keyedAccounts('ZAI_API_KEY');
  if (accounts.length === 0) return fail('no ZAI_API_KEY set');

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      out.push(...(await scrapeAccount(acct.key, { account, suffix })));
    } catch (err) {
      const reason =
        err instanceof HttpError && (err.status === 401 || err.status === 403)
          ? 'Z.ai key rejected'
          : `Z.ai quota fetch failed — ${(err as Error).message}`;
      console.warn('[zai]', reason);
      out.push(failOne(reason, { account }));
    }
  }
  return out;
}

async function scrapeAccount(
  apiKey: string,
  ids: { account?: string; suffix: string },
): Promise<RawBucket[]> {
  const body: unknown = await httpJson<unknown>(ENDPOINT, {
    headers: { Authorization: `Bearer ${apiKey}` },
  });

  const windows = extractWindowObjects(body)
    .map(normalizeWindow)
    .filter((w): w is ZaiWindow => w !== null);

  if (windows.length === 0) {
    throw new Error(
      'Z.ai quota response did not match the expected shape (endpoint is community-observed — please report the payload)',
    );
  }

  // Deduplicate by kind, keeping the parse with a reset when both exist.
  const byKind = new Map<'five_hour' | 'weekly', ZaiWindow>();
  for (const w of windows) {
    const kind = windowKind(w);
    if (!kind) continue;
    const prev = byKind.get(kind);
    if (!prev || (prev.resetInSeconds === undefined && w.resetInSeconds !== undefined)) {
      byKind.set(kind, w);
    }
  }

  const LABELS = {
    five_hour: { model_id: 'zai-5h', window_label: '5h credits', hours: 5 },
    weekly: { model_id: 'zai-weekly', window_label: 'weekly credits', hours: 168 },
  } as const;

  const buckets: RawBucket[] = [];
  for (const [kind, w] of byKind) {
    const meta = LABELS[kind];
    const usedPct = roundPct((w.used / w.limit) * 100);
    buckets.push(
      planWindowBucket({
        provider: 'zai',
        model_id: `${meta.model_id}${ids.suffix}`,
        display_name: `Z.ai · ${meta.window_label}${ids.account ? ` — ${ids.account}` : ''}`,
        window_label: meta.window_label,
        tier_type: 'rolling_window',
        used_pct: usedPct,
        limit_window_hours: meta.hours,
        reset_in_seconds: w.resetInSeconds ?? 0,
        ...(w.resetIso ? { resets_at: w.resetIso } : {}),
        ...(ids.account !== undefined ? { account: ids.account } : {}),
        limit_label: `${Math.round(w.limit).toLocaleString('en-US')} credits`,
        notes: `${Math.round(w.used).toLocaleString('en-US')} of ${Math.round(w.limit).toLocaleString('en-US')} credits used`,
      }),
    );
  }

  if (buckets.length === 0) {
    throw new Error(
      'Z.ai quota windows found but none classified as 5h/weekly (endpoint is community-observed — please report the payload)',
    );
  }
  return buckets;
}
