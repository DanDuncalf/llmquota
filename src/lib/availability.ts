// =============================================================================
// Provider availability — plan headroom vs paid backup
// =============================================================================
// The dashboard summary answers "can I use this provider right now?".
// `routing_priority !== 999` alone is not enough: a window must keep at least
// MIN_FREE_PCT available, and Claude's 5h and weekly caps stack, so a drained
// 5h session blocks the account even while the weekly row still shows room.
// The backup balance is a second route, but only when the provider toggle is on
// and the balance is funded. These rules are shared by the API summary (and any
// future text/agent surface), so they live here.
// =============================================================================

import { PRIORITY, markCooledDown } from './status.js';
import { freePct } from './format.js';
import type { NormalizedQuotaBucket, Provider } from '../types/quota.js';
import { classifyWindow, isMetered, isPlanRow } from './windows.js';
import type { BucketSpec } from './windows.js';

/**
 * A metered row carries paid overflow only when the provider says the
 * toggle/wallet is on *and* there is a funded balance behind it. A disabled
 * Claude backup still shows its purchased credits, but they cannot be spent.
 */
export function usableBackup(b: NormalizedQuotaBucket): boolean {
  if (b.info_only || b.unavailable || isPlanRow(b)) return false;
  if (b.capacity.backup_enabled !== true) return false;
  if ((b.capacity.balance_usd ?? 0) > 0 || (b.capacity.balance_credits ?? 0) > 0) return true;
  // "Unlimited credits" reports no number because there is no cap to report.
  return /unlimited/i.test(b.capacity.limit_label ?? '');
}

/**
 * Free percentage a plan window (and every cap kind of its account) must
 * retain before the router will send anything to it. A window at 95% used is
 * technically not exhausted, but the remaining 5% is not enough to be the
 * "next pick" — treat it as cooled down.
 */
export const MIN_FREE_PCT = 10;

/** A plan window with enough free headroom to take a request on its own. */
export function hasRoutingHeadroom(b: NormalizedQuotaBucket): boolean {
  if (b.unavailable || isMetered(b)) return false;
  // The account gate below marks blocked windows 999 even when their own bar
  // still has room; never count those as headroom again.
  if (b.routing_priority === PRIORITY.EXHAUSTED) return false;
  return freePct(b.capacity.used_pct) >= MIN_FREE_PCT;
}

/**
 * One account has plan headroom when every cap *kind* has a window with at
 * least MIN_FREE_PCT available. Claude's 5h and weekly caps stack, so a drained
 * 5h session blocks the account even while the weekly row still shows room.
 * Antigravity's per-pool weeklies share a kind, so one routable pool is enough.
 */
export function accountHasHeadroom(
  spec: BucketSpec | undefined,
  rows: NormalizedQuotaBucket[],
): boolean {
  const plan = rows.filter((b) => !b.unavailable && isPlanRow(b));
  if (plan.length === 0) return false;

  const byKind = new Map<string, NormalizedQuotaBucket[]>();
  for (const b of plan) {
    const kind = classifyWindow(spec, b);
    const list = byKind.get(kind);
    if (list) list.push(b);
    else byKind.set(kind, [b]);
  }
  for (const group of byKind.values()) {
    if (!group.some(hasRoutingHeadroom)) return false;
  }
  return true;
}

/** Stable key for one provider + account (account '' for single-login providers). */
export function accountKey(b: { provider: Provider; account?: string }): string {
  return `${b.provider}\u0000${b.account ?? ''}`;
}

function groupByAccount(
  buckets: NormalizedQuotaBucket[],
): Map<string, NormalizedQuotaBucket[]> {
  const byAccount = new Map<string, NormalizedQuotaBucket[]>();
  for (const b of buckets) {
    const key = accountKey(b);
    const list = byAccount.get(key);
    if (list) list.push(b);
    else byAccount.set(key, [b]);
  }
  return byAccount;
}

/** Per-account plan headroom, so several callers don't re-derive it. */
function accountHeadroomMap(
  buckets: NormalizedQuotaBucket[],
  specFor: (provider: Provider) => BucketSpec | undefined,
): Map<string, boolean> {
  const headroom = new Map<string, boolean>();
  for (const [key, rows] of groupByAccount(buckets)) {
    headroom.set(key, accountHasHeadroom(specFor(rows[0].provider), rows));
  }
  return headroom;
}

/**
 * Apply the account-level 10% rule to a scrape's routing fields.
 *
 * `classifyRisk()` only sees one window, so a 0%-used 5h session behind an
 * exhausted weekly cap is scored CRITICAL even though no request can be served
 * (the stacked cap is spent). Here the account's cap kinds are checked, and
 * every plan window of an account that fails is marked exhausted (999) with no
 * waste risk: it is cooled down, not expiring capacity.
 *
 * Metered rows are never touched — they are the paid fallback, and their own
 * balance/headroom is reported by the provider, not derived from a usage cap.
 */
export function gateBlockedPlanWindows(
  buckets: NormalizedQuotaBucket[],
  specFor: (provider: Provider) => BucketSpec | undefined,
): NormalizedQuotaBucket[] {
  const blocked = new Set<string>();
  for (const [key, rows] of groupByAccount(buckets)) {
    if (!rows.some(isPlanRow)) continue;
    if (!accountHasHeadroom(specFor(rows[0].provider), rows)) blocked.add(key);
  }
  if (blocked.size === 0) return buckets;

  return buckets.map((b) => {
    if (b.unavailable || b.info_only || isMetered(b) || !blocked.has(accountKey(b))) return b;
    return markCooledDown(b);
  });
}

/**
 * Eligibility predicate for "next pick": plan windows must be at least
 * MIN_FREE_PCT free themselves *and* belong to an account that clears every
 * cap kind. On accounts with plan windows a metered row is eligible as the
 * paid backup only via `usableBackup` (enabled `backup_enabled` and funded
 * balance/credits); pure meter-only accounts without plan rows keep their
 * non-unavailable metered rows eligible. Priority (99) keeps paid backups
 * behind every usable plan window, so they only win when no plan window
 * qualifies.
 */
export function nextPickEligible(
  specFor: (provider: Provider) => BucketSpec | undefined,
  buckets: NormalizedQuotaBucket[],
): (b: NormalizedQuotaBucket) => boolean {
  const headroom = accountHeadroomMap(buckets, specFor);
  const planKeys = new Set<string>();
  for (const b of buckets) {
    if (isPlanRow(b)) planKeys.add(accountKey(b));
  }

  return (b) => {
    if (b.info_only) return false;
    if (isMetered(b)) return planKeys.has(accountKey(b)) ? usableBackup(b) : !b.unavailable;
    return hasRoutingHeadroom(b) && headroom.get(accountKey(b)) === true;
  };
}

export type ProviderAvailability = 'available' | 'backup' | 'cooldown' | 'unavailable' | 'info';

/** Provider-level routing status over all of its buckets, across accounts. */
export function providerAvailability(
  spec: BucketSpec | undefined,
  rows: NormalizedQuotaBucket[],
): ProviderAvailability {
  if (rows.length === 0) return 'unavailable';

  const nonInfo = rows.filter((b) => !b.info_only);
  if (nonInfo.length === 0) {
    return rows.some((b) => !b.unavailable) ? 'info' : 'unavailable';
  }

  const planRows = nonInfo.filter(isPlanRow);
  if (planRows.length === 0) {
    // Meter-only providers (DeepInfra, DeepSeek) are usable while a row reports.
    return nonInfo.some((b) => !b.unavailable) ? 'available' : 'unavailable';
  }

  const byAccount = new Map<string, NormalizedQuotaBucket[]>();
  for (const b of planRows) {
    if (b.unavailable) continue;
    const key = b.account ?? '';
    const list = byAccount.get(key);
    if (list) list.push(b);
    else byAccount.set(key, [b]);
  }

  if ([...byAccount.values()].some((own) => accountHasHeadroom(spec, own))) return 'available';
  if (rows.some(usableBackup)) return 'backup';
  return nonInfo.some((b) => !b.unavailable) ? 'cooldown' : 'unavailable';
}
