// =============================================================================
// Vercel AI Gateway — team credits + optional Token Pass 5-hour window
// =============================================================================
//   GET https://ai-gateway.vercel.sh/v1/credits
//   Authorization: Bearer <AI_GATEWAY_API_KEY>
//   → { balance: "95.50", total_used: "4.50",
//       token_pass: null | { remaining: "12.34", resets_at: ISO,
//         window: null | { limit: "4.00", used: "1.25", started_at: ISO|null, resets_at: ISO|null } } }
//
// Every amount is a decimal USD string (Vercel REST reference). `balance` is the
// team's prepaid AI Gateway Credits and excludes Token Pass credit; once the
// pass (or its 5h window) is spent, requests draw on that balance — so the
// balance is the funded backup and the window is the plan row.
//
// The window's free headroom is min(limit - used, pass.remaining): with $1 left
// for the month, at most 25% of a $4 window is really available (monthly reset
// then applies). An idle window has no reset time yet -> reset_unknown. A zero
// balance is an UNAVAILABLE row so an empty wallet cannot win next_pick.
// Reasons never interpolate err.message or the upstream body.
// =============================================================================

import {
  accountModelSuffix,
  httpJsonMeta,
  keyAccountName,
  keyedAccounts,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';

const CREDITS_URL = 'https://ai-gateway.vercel.sh/v1/credits';
const BALANCE_ID = 'vercel-ai-balance';
const PASS_ID = 'vercel-ai-5h';
const NAME = 'Vercel AI Gateway';

export interface VercelAiScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function rec(v: unknown): Record<string, unknown> | undefined {
  return typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined;
}

function fail(id: string, label: string, reason: string, suffix: string, account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${id}${suffix}`,
    provider: 'vercel-ai',
    display_name: NAME,
    window_label: label,
    tier_type: id === PASS_ID ? 'periodic_fixed' : 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

function buildRows(root: Record<string, unknown> | undefined, nowMs: number, suffix: string, account?: string): RawBucket[] {
  const balance = strictNumber(root?.balance);
  if (root === undefined || balance === undefined) {
    return [fail(BALANCE_ID, 'AI Gateway credits', `${NAME} response had no valid balance (shape changed)`, suffix, account)];
  }
  const rows: RawBucket[] = [];
  if (balance <= 0) {
    rows.push(fail(BALANCE_ID, 'AI Gateway credits', `${NAME} credits balance is $${balance.toFixed(2)} — add credits to use it as backup`, suffix, account));
  } else {
    const used = strictNumber(root.total_used);
    rows.push(
      meteredBucket({
        provider: 'vercel-ai',
        model_id: `${BALANCE_ID}${suffix}`,
        display_name: NAME,
        window_label: 'AI Gateway credits',
        ...(account !== undefined ? { account } : {}),
        balance_usd: roundMoney(balance),
        backup_enabled: true,
        limit_label: 'Prepaid credits',
        notes: `$${balance.toFixed(2)} credits left` + (used !== undefined ? ` · $${used.toFixed(2)} used to date` : ''),
      }),
    );
  }

  const pass = rec(root.token_pass);
  const win = rec(pass?.window);
  if (pass === undefined || win === undefined) return rows;
  const limit = strictNumber(win.limit);
  const used = strictNumber(win.used);
  if (limit === undefined || limit <= 0 || used === undefined || used < 0) {
    rows.push(fail(PASS_ID, 'Token Pass 5h', 'Vercel Token Pass window had invalid limit/used (shape changed)', suffix, account));
    return rows;
  }
  const remainingRaw = strictNumber(pass.remaining);
  const remaining = remainingRaw !== undefined && remainingRaw >= 0 ? remainingRaw : undefined;
  const windowFree = Math.max(0, limit - used);
  const monthlyBinds = remaining !== undefined && remaining < windowFree;
  const free = remaining !== undefined ? Math.min(windowFree, remaining) : windowFree;
  const resetMs = timestampMsFrom(monthlyBinds ? pass.resets_at : win.resets_at);
  rows.push(
    planWindowBucket({
      provider: 'vercel-ai',
      model_id: `${PASS_ID}${suffix}`,
      display_name: NAME,
      window_label: 'Token Pass 5h',
      tier_type: 'periodic_fixed',
      ...(account !== undefined ? { account } : {}),
      used_pct: roundPct((1 - free / limit) * 100),
      limit_window_hours: 5,
      ...(resetMs !== undefined
        ? {
            reset_in_seconds: Math.max(0, Math.round((resetMs - nowMs) / 1000)),
            resets_at: new Date(resetMs).toISOString(),
          }
        : { reset_in_seconds: 0, reset_unknown: true }),
      limit_label: `$${used.toFixed(2)} of $${limit.toFixed(2)} this window`,
      ...(remaining !== undefined ? { notes: `Token Pass $${remaining.toFixed(2)} left this month` } : {}),
    }),
  );
  return rows;
}

export async function scrapeVercelAi(deps: VercelAiScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const accounts = keyedAccounts('AI_GATEWAY_API_KEY', env);
  if (accounts.length === 0) {
    return [fail(BALANCE_ID, 'AI Gateway credits', 'set AI_GATEWAY_API_KEY (Vercel dashboard → AI Gateway → API Keys)', '')];
  }

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      const { data } = await fetchJson<unknown>(CREDITS_URL, {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
      });
      out.push(...buildRows(rec(data), nowMs(), suffix, account));
    } catch (err) {
      out.push(fail(BALANCE_ID, 'AI Gateway credits', describeHttpFailure(NAME, err), suffix, account));
    }
  }
  return out;
}
