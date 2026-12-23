// =============================================================================
// GitHub Copilot scraper  (monthly premium-request allowance)
// =============================================================================
// GitHub has no PUBLIC Copilot quota API. The community-observed route (used
// by tern-agent-quota and others) is an internal endpoint the GitHub CLI can
// call with its own login — we never touch gh's tokens:
//
//   gh api --hostname github.com /copilot_internal/user
//
// Shape VERIFIED LIVE (2026-12-21) on this machine. quota_snapshots is an
// OBJECT keyed by quota name (older community docs showed an ARRAY — the
// parser handles both):
//
//   { copilot_plan, token_based_billing, quota_reset_date_utc,
//     quota_snapshots: {
//       premium_interactions: {        // ← monthly premium requests
//         entitlement:       300,
//         percent_remaining: 97.7,
//         quota_remaining:   293,  remaining: 293,  credits_used: 7,
//         overage_count:     0,    unlimited: false, has_quota: true,
//         quota_reset_at:    1767225600,          // epoch SECONDS
//       },
//       chat: {...}, completions: {...} } }
//
// The parser tolerates missing fields and never invents percentages. Requires
// the `gh` CLI on PATH and logged in (gh auth login). Runs once per scrape
// tick like any scraper.
// =============================================================================

import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import type { RawBucket } from './base.js';
import { failBuckets, planWindowBucket, resetSecondsFrom, roundPct } from './base.js';

const execFileAsync = promisify(execFile);
const GH_BIN = process.env.GH_PATH ?? 'gh';
const GH_TIMEOUT_MS = 15_000;

interface CopilotQuotaSnapshot {
  quota_id?: string;
  entitlement?: number;
  percent_remaining?: number;
  overage_count?: number;
  overage_permitted?: boolean;
  unlimited?: boolean;
  has_quota?: boolean;
  quota_remaining?: number;
  remaining?: number;
  credits_used?: number;
  token_based_billing?: boolean;
  /** Epoch seconds (verified live: ~1.7e9). */
  quota_reset_at?: number;
  timestamp_utc?: string;
}

interface CopilotUserResponse {
  copilot_plan?: string;
  /**
   * Verified live (2026-12): an OBJECT keyed by quota name
   * ({ premium_interactions, chat, completions }); older community docs
   * showed an ARRAY. Handle both.
   */
  quota_snapshots?: CopilotQuotaSnapshot[] | Record<string, CopilotQuotaSnapshot>;
  token_based_billing?: boolean;
  quota_reset_date?: string;
  quota_reset_date_utc?: string;
}

/** Pick the premium-requests snapshot from either shape. */
function pickSnapshot(
  snapshots: CopilotUserResponse['quota_snapshots'],
): CopilotQuotaSnapshot | undefined {
  if (!snapshots) return undefined;
  if (Array.isArray(snapshots)) {
    return snapshots.find((s) => s.quota_id === 'premium_interactions') ?? snapshots[0];
  }
  return (
    snapshots.premium_interactions ?? snapshots.chat ?? Object.values(snapshots)[0]
  );
}

const fail = failBuckets({
  model_id: 'copilot-monthly',
  provider: 'github-copilot',
  display_name: 'GitHub Copilot',
  window_label: 'monthly premium requests',
  tier_type: 'periodic_fixed',
});

export async function scrapeCopilot(): Promise<RawBucket[]> {
  let stdout: string;
  try {
    const res = await execFileAsync(GH_BIN, ['api', '--hostname', 'github.com', '/copilot_internal/user'], {
      windowsHide: true,
      timeout: GH_TIMEOUT_MS,
      maxBuffer: 1024 * 1024,
    });
    stdout = res.stdout;
  } catch (err) {
    const e = err as NodeJS.ErrnoException & { stderr?: string; killed?: boolean; code?: number | string };
    if (e.code === 'ENOENT') {
      return fail('gh CLI not found — install GitHub CLI and run gh auth login');
    }
    if (e.killed) return fail('gh api timed out');
    const stderr = (e.stderr ?? '').trim();
    const lower = stderr.toLowerCase();
    let reason: string;
    if (lower.includes('not logged in') || lower.includes('authentication') || lower.includes('oauth')) {
      reason = 'gh not logged in — run gh auth login';
    } else if (lower.includes('404') || lower.includes('resource not accessible')) {
      reason = 'no Copilot subscription on this GitHub account';
    } else {
      reason = `gh api failed — ${stderr.split('\n').pop() ?? 'unknown error'}`;
    }
    console.warn('[copilot]', reason);
    return fail(reason);
  }

  let data: CopilotUserResponse;
  try {
    data = JSON.parse(stdout) as CopilotUserResponse;
  } catch {
    return fail('gh returned non-JSON (endpoint shape changed?)');
  }

  const snap = pickSnapshot(data.quota_snapshots);
  if (!snap) return fail('GitHub returned no Copilot quota snapshot');

  const unlimited = snap.unlimited === true;
  // has_quota=false means the monthly premium allowance does not apply to
  // this account (verified live: token-based billing accounts report
  // entitlement 0 / percent 0). Rendering that as "100% used" would be a
  // fabricated exhaustion — show the row as not-cap-limited instead.
  const capped = snap.has_quota !== false && !unlimited;
  const remaining =
    capped && typeof snap.percent_remaining === 'number' ? snap.percent_remaining : undefined;
  const usedPct =
    remaining === undefined ? 0 : roundPct(Math.max(0, Math.min(100, 100 - remaining)));
  // Top-level ISO date preferred (verified present live); snapshot epoch
  // seconds as fallback. 0 is "not set", not a timestamp, and >1e12 is ms.
  const epochSec =
    typeof snap.quota_reset_at === 'number' && snap.quota_reset_at > 0 && snap.quota_reset_at < 1e12
      ? snap.quota_reset_at
      : undefined;
  const reset = resetSecondsFrom({ iso: data.quota_reset_date_utc, epochSec, default: 0 });

  return [
    planWindowBucket({
      provider: 'github-copilot',
      model_id: 'copilot-monthly',
      display_name: 'GitHub Copilot · Premium requests',
      window_label: 'monthly premium requests',
      tier_type: 'periodic_fixed',
      used_pct: usedPct,
      limit_window_hours: 24 * 30,
      reset_in_seconds: reset.seconds,
      ...(reset.at ? { resets_at: reset.at } : {}),
      limit_label:
        typeof snap.entitlement === 'number' && snap.entitlement > 0
          ? `${snap.entitlement.toLocaleString('en-US')} premium requests / month`
          : 'premium requests / month',
      notes:
        (data.copilot_plan ? `plan: ${data.copilot_plan} · ` : '') +
        (!capped
          ? 'no monthly premium cap (token-based billing)'
          : remaining !== undefined
            ? `${roundPct(remaining)}% of the monthly allowance left`
            : 'remaining percentage not reported') +
        (typeof snap.credits_used === 'number' && snap.credits_used > 0
          ? ` · ${Math.round(snap.credits_used)} premium requests used`
          : '') +
        (snap.overage_count ? ` · ${snap.overage_count} overage requests` : ''),
    }),
  ];
}
