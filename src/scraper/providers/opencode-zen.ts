// =============================================================================
// OpenCode Zen card — OpenCode Go subscription windows (5h / weekly / monthly)
// =============================================================================
//   GET https://opencode.ai/zen/go/v1/usage
//   Authorization: Bearer <OPENCODE_API_KEY>
//   → { usage: { rolling|weekly|monthly: { status: "ok"|"rate-limited",
//                                          percent: 0..100 (USED, floored int),
//                                          resetsAt: ISO } } }
//
// Source-verified against two independent clients (oh-my-pi's opencode-go usage
// provider and CodexBar's OpenCodeGoUsageFetcher); the account endpoint lives on
// /zen/go even though inference does not. `percent` is already USED percent and
// `resetsAt` is computed server-side (the monthly window anchors on the
// subscription anniversary, so it declares no fixed hours). A key without a Go
// subscription gets 403. Pay-as-you-go Zen balance has no key-authenticated
// endpoint (console session only), so it is deliberately not read.
//
// Any request-level failure returns ONE undeclared placeholder
// (`opencode-go-usage`) so reconcileCardWindows adds no duplicate rows; a
// malformed single window is UNAVAILABLE on that window's own declared id.
// =============================================================================

import {
  HttpError,
  accountModelSuffix,
  httpJsonMeta,
  keyAccountName,
  keyedAccounts,
  planWindowBucket,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';

const USAGE_URL = 'https://opencode.ai/zen/go/v1/usage';
const NAME = 'OpenCode';

const WINDOWS = [
  { key: 'rolling', id: 'opencode-zen-5h', label: '5 hour', tier: 'rolling_window', hours: 5 },
  { key: 'weekly', id: 'opencode-zen-weekly', label: 'Weekly', tier: 'periodic_fixed', hours: 168 },
  { key: 'monthly', id: 'opencode-zen-monthly', label: 'Monthly', tier: 'periodic_fixed', hours: undefined },
] as const;

export interface OpenCodeZenScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function rec(v: unknown): Record<string, unknown> | undefined {
  return typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined;
}

function placeholder(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `opencode-go-usage${suffix}`,
    provider: 'opencode-zen',
    display_name: 'OpenCode Go',
    window_label: 'Go plan usage',
    tier_type: 'rolling_window',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

function parseWindows(data: unknown, nowMs: number, suffix: string, account?: string): RawBucket[] {
  const usage = rec(rec(data)?.usage);
  if (usage === undefined) return [placeholder('OpenCode response had no usage object (shape changed)', suffix, account)];
  return WINDOWS.map((w) => {
    const raw = rec(usage[w.key]);
    const percent = strictNumber(raw?.percent);
    const resetMs = timestampMsFrom(raw?.resetsAt);
    const status = raw?.status;
    if (percent === undefined || percent < 0 || percent > 100 || resetMs === undefined || (status !== 'ok' && status !== 'rate-limited')) {
      return unavailableBucket({
        model_id: `${w.id}${suffix}`,
        provider: 'opencode-zen',
        display_name: 'OpenCode Go',
        window_label: w.label,
        tier_type: w.tier,
        reason: `OpenCode ${w.label} window missing or malformed (shape changed)`,
        ...(account !== undefined ? { account } : {}),
      });
    }
    return planWindowBucket({
      provider: 'opencode-zen',
      model_id: `${w.id}${suffix}`,
      display_name: 'OpenCode Go',
      window_label: w.label,
      tier_type: w.tier,
      ...(account !== undefined ? { account } : {}),
      used_pct: status === 'rate-limited' ? 100 : percent,
      reset_in_seconds: Math.max(0, Math.round((resetMs - nowMs) / 1000)),
      resets_at: new Date(resetMs).toISOString(),
      ...(w.hours !== undefined ? { limit_window_hours: w.hours } : {}),
      ...(status === 'rate-limited' ? { notes: 'OpenCode reports this window as rate-limited' } : {}),
    });
  });
}

export async function scrapeOpenCodeZen(deps: OpenCodeZenScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const accounts = keyedAccounts('OPENCODE_API_KEY', env);
  if (accounts.length === 0) return [placeholder('set OPENCODE_API_KEY (opencode.ai → Zen → API Keys; needs an OpenCode Go subscription)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      const { data } = await fetchJson<unknown>(USAGE_URL, {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json', 'User-Agent': 'llmquota' },
      });
      out.push(...parseWindows(data, nowMs(), suffix, account));
    } catch (err) {
      const reason =
        err instanceof HttpError && err.status === 403
          ? `${NAME} key rejected (HTTP 403) — usage windows need an OpenCode Go subscription`
          : describeHttpFailure(NAME, err);
      out.push(placeholder(reason, suffix, account));
    }
  }
  return out;
}
