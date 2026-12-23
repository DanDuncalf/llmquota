// =============================================================================
// MiniMax scraper  (MiniMax coding / token plan)
// =============================================================================
//   GET https://api.minimax.io/v1/token_plan/remains          (intl)
//   GET https://api.minimaxi.com/v1/token_plan/remains        (CN)
//   Authorization: Bearer <MINIMAX_API_KEY>   (a coding-plan key: sk-cp-…)
//
// Response:
//   {
//     "model_remains": [{
//        "model_name": "MiniMax-M3",
//        "current_interval_total_count": 1500,
//        "current_interval_usage_count": 300,          // semantics contested!
//        "current_interval_remaining_percent": 80,     // <- authoritative: % LEFT
//        "current_weekly_remaining_percent": 42,
//        "remains_time": 1000, "weekly_remains_time": 427670466,
//        "end_time": <ms>, "weekly_end_time": <ms>
//     }],
//     "base_resp": { "status_code": 0, "status_msg": "success" }
//   }
//
// MiniMax's percent fields are "% remaining", so used% = 100 - remaining%.
// We prefer the explicit *_remaining_percent fields and only fall back to the
// count fields when they're absent.
// When there is no active plan the API returns status_code 2062 and
// model_remains: null — we surface that as an `unavailable` card.
// =============================================================================

import type { RawBucket } from './base.js';
import {
  accountModelSuffix,
  failBuckets,
  httpJson,
  keyedAccounts,
  keyAccountName,
  HttpError,
  planWindowBucket,
  resetSecondsFrom,
  roundPct,
  unavailableFactory,
} from './base.js';

const ENDPOINT =
  process.env.MINIMAX_USAGE_ENDPOINT ?? 'https://api.minimax.io/v1/token_plan/remains';

interface ModelRemain {
  model_name?: string;
  current_interval_total_count?: number;
  current_interval_usage_count?: number;
  current_interval_remaining_percent?: number;
  current_weekly_remaining_percent?: number;
  remains_time?: number;
  weekly_remains_time?: number;
  end_time?: number;
  weekly_end_time?: number;
}

interface MiniMaxResponse {
  model_remains?: ModelRemain[] | null;
  data?: { model_remains?: ModelRemain[] | null } | null;
  base_resp?: { status_code?: number; status_msg?: string } | null;
}

/** used% from MiniMax's remaining-percent fields (preferred), else counts. */
function usedPct(o: ModelRemain, kind: 'interval' | 'weekly'): number | null {
  const remaining =
    kind === 'interval' ? o.current_interval_remaining_percent : o.current_weekly_remaining_percent;
  if (typeof remaining === 'number' && Number.isFinite(remaining)) {
    return roundPct(100 - remaining);
  }
  const total = o.current_interval_total_count;
  const used = o.current_interval_usage_count;
  if (typeof total === 'number' && total > 0 && typeof used === 'number') {
    return roundPct((used / total) * 100);
  }
  return null;
}

function resetFrom(ms: number | undefined, seconds: number | undefined): { seconds: number; at?: string } {
  if (typeof ms === 'number' && ms > 0) return resetSecondsFrom({ epochMs: ms });
  if (typeof seconds === 'number' && seconds > 0) return resetSecondsFrom({ relativeSec: seconds });
  return { seconds: 0 };
}

const UNAVAILABLE_SPEC = {
  model_id: 'minimax-plan',
  provider: 'minimax',
  display_name: 'MiniMax',
  window_label: 'coding plan',
  tier_type: 'rolling_window',
} as const;

const fail = failBuckets(UNAVAILABLE_SPEC);
const failOne = unavailableFactory(UNAVAILABLE_SPEC);

export async function scrapeMiniMax(): Promise<RawBucket[]> {
  const accounts = keyedAccounts('MINIMAX_API_KEY');
  if (accounts.length === 0) {
    return fail('no MINIMAX_API_KEY set');
  }

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      out.push(...(await scrapeAccount(acct.key, { account, suffix })));
    } catch (err) {
      const reason =
        err instanceof HttpError && err.status === 401
          ? 'MiniMax key rejected — needs a coding-plan key (sk-cp-…)'
          : `MiniMax usage fetch failed — ${(err as Error).message}`;
      console.warn('[minimax]', reason);
      out.push(failOne(reason, { account }));
    }
  }
  return out;
}

async function scrapeAccount(
  apiKey: string,
  ids: { account?: string; suffix: string },
): Promise<RawBucket[]> {
  const data = await httpJson<MiniMaxResponse>(ENDPOINT, {
    headers: { Authorization: `Bearer ${apiKey}`, 'Content-Type': 'application/json' },
  });

  const status = data.base_resp?.status_code ?? 0;
  const remains = data.model_remains ?? data.data?.model_remains ?? null;

  if (status !== 0 || !remains || remains.length === 0) {
    const msg = data.base_resp?.status_msg ?? 'no active token plan subscription';
    throw new Error(msg);
  }

  // Prefer the chat-model entry (highest interval total).
  const entry =
    remains.find((r) => (r.current_interval_total_count ?? 0) > 0) ?? remains[0];
  const model = entry.model_name ?? 'MiniMax';

  const buckets: RawBucket[] = [];
  const intervalUsed = usedPct(entry, 'interval');
  const weeklyUsed = usedPct(entry, 'weekly');

  if (intervalUsed !== null) {
    const r = resetFrom(entry.end_time, entry.remains_time);
    buckets.push(
      planWindowBucket({
        provider: 'minimax',
        model_id: `minimax-5h${ids.suffix}`,
        display_name: `MiniMax · 5-hour session${ids.account ? ` — ${ids.account}` : ''}`,
        window_label: '5h session',
        tier_type: 'rolling_window',
        used_pct: intervalUsed,
        reset_in_seconds: r.seconds,
        limit_window_hours: 5,
        resets_at: r.at,
        ...(ids.account !== undefined ? { account: ids.account } : {}),
        limit_label: `${model} coding plan`,
        notes: model,
      }),
    );
  }

  if (weeklyUsed !== null) {
    const r = resetFrom(entry.weekly_end_time, entry.weekly_remains_time);
    buckets.push(
      planWindowBucket({
        provider: 'minimax',
        model_id: `minimax-weekly${ids.suffix}`,
        display_name: `MiniMax · Weekly${ids.account ? ` — ${ids.account}` : ''}`,
        window_label: 'Weekly',
        tier_type: 'periodic_fixed',
        used_pct: weeklyUsed,
        reset_in_seconds: r.seconds,
        limit_window_hours: 168,
        resets_at: r.at,
        ...(ids.account !== undefined ? { account: ids.account } : {}),
        limit_label: `${model} coding plan`,
        notes: model,
      }),
    );
  }

  if (buckets.length === 0) {
    throw new Error('MiniMax returned no usable usage fields');
  }

  return buckets;
}
