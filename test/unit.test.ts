// =============================================================================
// Unit tests — pure logic, no I/O
// =============================================================================
//   npm test   (runs `tsx --test test/unit.test.ts`)
//
// Exercises the pure helpers the web UI shares (availability
// rules, window classification, metered selection, time/numbers/format,
// recommendation, and billing renewal) against in-memory fixtures only. No
// filesystem, no network, no data/state.json.
// =============================================================================

import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
  PRIORITY,
  markCooledDown,
  isCooldown,
  bucketStatus,
  sortByRoutingPriority,
  pickTopRecommendation,
} from '../src/lib/status.js';

import {
  MIN_FREE_PCT,
  usableBackup,
  hasRoutingHeadroom,
  accountHasHeadroom,
  gateBlockedPlanWindows,
  nextPickEligible,
  providerAvailability,
} from '../src/lib/availability.js';

import {
  classifyWindow,
  isSuppressedWindow,
  orderBuckets,
  isMetered,
  isPlanRow,
} from '../src/lib/windows.js';
import type { BucketSpec, OrderableBucket } from '../src/lib/windows.js';

import { meteredHeadline, summarizeMetered } from '../src/lib/metered.js';
import { formatDuration, secondsUntilIso, secondsUntilSundayUtc } from '../src/lib/time.js';
import { toFiniteNumber } from '../src/lib/numbers.js';
import { fmtTokens } from '../src/lib/format.js';
import { isFullyUnavailable, recommendedNext } from '../src/lib/recommend.js';
import { nextRenewal, resolveRenewal } from '../src/cards/renewal.js';
import {
  compareAvailability,
  compareUtilization,
  elapsedPctOf,
  rankAvailability,
  rankUtilization,
} from '../src/lib/utilization.js';
import {
  formatPulseView,
  isValidPulseView,
  PULSE_BUCKET_MS,
  PULSE_BUCKETS,
  PULSE_DOMAIN_MS,
  pulseFrame,
  pulseKeyOf,
} from '../src/lib/pulse.js';
import type { NormalizedQuotaBucket, Provider } from '../src/types/quota.js';

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/** A valid in-memory bucket with sensible defaults; override any field. */
let seq = 0;
function mkBucket(overrides: Partial<NormalizedQuotaBucket> = {}): NormalizedQuotaBucket {
  return {
    model_id: `window-${seq++}`,
    provider: 'test',
    display_name: 'Test window',
    tier_type: 'rolling_window',
    capacity: { used_pct: 50, reset_in_seconds: 3600 * 48 },
    waste_risk: 'MODERATE',
    waste_score: 1,
    routing_priority: PRIORITY.MODERATE,
    last_updated: new Date().toISOString(),
    ...overrides,
  };
}

/** A card spec declaring a 5-hour session and a weekly cap, keyed by model_id. */
const PLAN_SPEC: BucketSpec = {
  windows: [
    { id: 'five_hour', kind: 'five_hour', hours: 5 },
    { id: 'weekly', kind: 'weekly', hours: 168 },
  ],
};

const specFor = (_provider: Provider): BucketSpec | undefined => PLAN_SPEC;

// ---------------------------------------------------------------------------
// src/lib/status.ts
// ---------------------------------------------------------------------------

test('markCooledDown stamps a new object, leaving other fields intact', () => {
  const original = mkBucket({ provider: 'kimi', display_name: 'Weekly' });
  const out = markCooledDown(original);
  assert.notEqual(out, original);
  assert.equal(out.waste_risk, 'NONE');
  assert.equal(out.routing_priority, PRIORITY.EXHAUSTED);
  assert.equal(out.waste_score, 0);
  assert.equal(out.provider, 'kimi');
  assert.equal(out.display_name, 'Weekly');
});

test('isCooldown true only for EXHAUSTED && !unavailable', () => {
  assert.equal(isCooldown({ unavailable: false, routing_priority: PRIORITY.EXHAUSTED }), true);
  assert.equal(isCooldown({ unavailable: true, routing_priority: PRIORITY.EXHAUSTED }), false);
  assert.equal(isCooldown({ unavailable: false, routing_priority: PRIORITY.MODERATE }), false);
});

test('bucketStatus precedence', () => {
  assert.equal(
    bucketStatus(mkBucket({ unavailable: true, routing_priority: PRIORITY.EXHAUSTED, waste_risk: 'NONE' })),
    'unavailable',
  );
  assert.equal(
    bucketStatus(mkBucket({ unavailable: false, routing_priority: PRIORITY.EXHAUSTED, waste_risk: 'NONE' })),
    'cooldown',
  );
  assert.equal(
    bucketStatus(
      mkBucket({ unavailable: false, routing_priority: PRIORITY.METERED_FALLBACK, waste_risk: 'NONE', tier_type: 'metered' }),
    ),
    'metered',
  );
  assert.equal(
    bucketStatus(mkBucket({ unavailable: false, routing_priority: PRIORITY.CRITICAL, waste_risk: 'CRITICAL' })),
    'CRITICAL',
  );
});

test('sortByRoutingPriority ascending with waste_score tiebreak', () => {
  const a = mkBucket({ routing_priority: PRIORITY.HIGH, waste_score: 10 });
  const b = mkBucket({ routing_priority: PRIORITY.CRITICAL, waste_score: 5 });
  const c = mkBucket({ routing_priority: PRIORITY.HIGH, waste_score: 20 });
  const sorted = sortByRoutingPriority([a, b, c]);

  assert.deepEqual(
    sorted.map((x) => x.routing_priority),
    [PRIORITY.CRITICAL, PRIORITY.HIGH, PRIORITY.HIGH],
  );
  assert.equal(sorted[1].waste_score, 20);
  assert.equal(sorted[2].waste_score, 10);
  // original order is untouched
  assert.equal(sortByRoutingPriority([a, b, c])[0], b);
});

test('pickTopRecommendation skips EXHAUSTED and applies predicate', () => {
  const critical = mkBucket({ routing_priority: PRIORITY.CRITICAL, waste_score: 5 });
  const exhausted = mkBucket({ routing_priority: PRIORITY.EXHAUSTED, waste_score: 999 });
  const high = mkBucket({ routing_priority: PRIORITY.HIGH, waste_score: 10 });

  assert.equal(pickTopRecommendation([exhausted, critical, high]), critical);
  assert.equal(
    pickTopRecommendation([exhausted, critical, high], (b) => b.routing_priority !== PRIORITY.CRITICAL),
    high,
  );
  assert.equal(pickTopRecommendation([exhausted]), undefined);
  assert.equal(pickTopRecommendation([critical], () => false), undefined);
});

test('Claude stacking: 5h headroom + weekly at 100% blocks the account', () => {
  const five = mkBucket({
    model_id: 'five_hour',
    provider: 'claude',
    account: '',
    tier_type: 'rolling_window',
    capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 },
    routing_priority: PRIORITY.CRITICAL,
    waste_risk: 'CRITICAL',
  });
  const weekly = mkBucket({
    model_id: 'weekly',
    provider: 'claude',
    account: '',
    tier_type: 'periodic_fixed',
    capacity: { used_pct: 100, reset_in_seconds: 3600 * 168 },
    routing_priority: PRIORITY.EXHAUSTED,
    waste_risk: 'NONE',
  });

  assert.equal(accountHasHeadroom(PLAN_SPEC, [five, weekly]), false);

  const gated = gateBlockedPlanWindows([five, weekly], specFor);
  const gatedFive = gated.find((b) => b.model_id === 'five_hour')!;
  assert.equal(gatedFive.routing_priority, PRIORITY.EXHAUSTED);
  assert.equal(gatedFive.waste_risk, 'NONE');
});

test('monthly cap stacks with 5h/weekly and blocks the account when spent', () => {
  const spec: BucketSpec = {
    windows: [
      { id: 'five_hour', kind: 'five_hour', hours: 5 },
      { id: 'weekly', kind: 'weekly', hours: 168 },
      { id: 'monthly', kind: 'monthly', hours: 720 },
    ],
  };
  const five = mkBucket({ model_id: 'five_hour', provider: 'moonshot', tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, routing_priority: PRIORITY.CRITICAL });
  const weekly = mkBucket({ model_id: 'weekly', provider: 'moonshot', tier_type: 'periodic_fixed', capacity: { used_pct: 5, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.MODERATE });
  const monthly = mkBucket({ model_id: 'monthly', provider: 'moonshot', tier_type: 'periodic_fixed', capacity: { used_pct: 100, reset_in_seconds: 3600 * 720 }, routing_priority: PRIORITY.EXHAUSTED });

  assert.equal(accountHasHeadroom(spec, [five, weekly, monthly]), false);
  assert.equal(providerAvailability(spec, [five, weekly, monthly]), 'cooldown');
  const gated = gateBlockedPlanWindows([five, weekly, monthly], () => spec);
  assert.ok(gated.every((b) => b.routing_priority === PRIORITY.EXHAUSTED));
});

test('hasRoutingHeadroom requires >= MIN_FREE_PCT free', () => {
  assert.equal(MIN_FREE_PCT, 10);

  const at95 = mkBucket({ tier_type: 'rolling_window', capacity: { used_pct: 95, reset_in_seconds: 3600 }, routing_priority: PRIORITY.MODERATE });
  assert.equal(hasRoutingHeadroom(at95), false); // 5% free < 10%

  const at80 = mkBucket({ tier_type: 'rolling_window', capacity: { used_pct: 80, reset_in_seconds: 3600 }, routing_priority: PRIORITY.MODERATE });
  assert.equal(hasRoutingHeadroom(at80), true); // 20% free >= 10%

  assert.equal(hasRoutingHeadroom(mkBucket({ unavailable: true })), false);
  assert.equal(hasRoutingHeadroom(mkBucket({ tier_type: 'metered' })), false);
  assert.equal(
    hasRoutingHeadroom(mkBucket({ routing_priority: PRIORITY.EXHAUSTED, tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600 } })),
    false,
  );
});

test('usableBackup requires metered + enabled + funded', () => {
  const meteredCap = (extra: Record<string, unknown> = {}) => ({
    used_pct: 0,
    reset_in_seconds: 0,
    backup_enabled: true,
    ...extra,
  });

  assert.equal(usableBackup(mkBucket({ tier_type: 'metered', capacity: meteredCap({ balance_usd: 5 }) })), true);
  assert.equal(usableBackup(mkBucket({ tier_type: 'metered', capacity: meteredCap({ balance_credits: 10 }) })), true);
  assert.equal(usableBackup(mkBucket({ tier_type: 'metered', capacity: meteredCap({ limit_label: 'Unlimited' }) })), true);

  assert.equal(
    usableBackup(mkBucket({ tier_type: 'metered', capacity: { used_pct: 0, reset_in_seconds: 0, balance_usd: 5, backup_enabled: false } })),
    false,
  );
  assert.equal(
    usableBackup(mkBucket({ tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600, balance_usd: 5, backup_enabled: true } })),
    false,
  );
  assert.equal(usableBackup(mkBucket({ tier_type: 'metered', capacity: { used_pct: 0, reset_in_seconds: 0, backup_enabled: true } })), false);
});

test('nextPickEligible false for a headroom-less plan window', () => {
  const five = mkBucket({
    model_id: 'five_hour', provider: 'claude', account: '', tier_type: 'rolling_window',
    capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, routing_priority: PRIORITY.CRITICAL,
  });
  const weekly = mkBucket({
    model_id: 'weekly', provider: 'claude', account: '', tier_type: 'periodic_fixed',
    capacity: { used_pct: 100, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.EXHAUSTED,
  });
  const eligible = nextPickEligible(specFor, [five, weekly]);
  assert.equal(eligible(five), false); // own bar has room, but the account cap kind is spent
  assert.equal(eligible(weekly), false);

  const five2 = mkBucket({
    model_id: 'five_hour', provider: 'openai', account: '', tier_type: 'rolling_window',
    capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, routing_priority: PRIORITY.CRITICAL,
  });
  const weekly2 = mkBucket({
    model_id: 'weekly', provider: 'openai', account: '', tier_type: 'periodic_fixed',
    capacity: { used_pct: 0, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.MODERATE,
  });
  assert.equal(nextPickEligible(specFor, [five2, weekly2])(five2), true);
});

test('providerAvailability representative cases', () => {
  assert.equal(providerAvailability(PLAN_SPEC, []), 'unavailable');

  // available: every cap kind has headroom
  const availFive = mkBucket({ model_id: 'five_hour', provider: 'p', account: '', tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, routing_priority: PRIORITY.CRITICAL });
  const availWeekly = mkBucket({ model_id: 'weekly', provider: 'p', account: '', tier_type: 'periodic_fixed', capacity: { used_pct: 0, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.MODERATE });
  assert.equal(providerAvailability(PLAN_SPEC, [availFive, availWeekly]), 'available');

  // cooldown: account blocked, no usable backup
  const cdFive = mkBucket({ model_id: 'five_hour', provider: 'p', account: '', tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, routing_priority: PRIORITY.CRITICAL });
  const cdWeekly = mkBucket({ model_id: 'weekly', provider: 'p', account: '', tier_type: 'periodic_fixed', capacity: { used_pct: 100, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.EXHAUSTED });
  assert.equal(providerAvailability(PLAN_SPEC, [cdFive, cdWeekly]), 'cooldown');

  // backup: blocked plan + funded metered backup
  const bkFive = mkBucket({ model_id: 'five_hour', provider: 'p', account: '', tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, routing_priority: PRIORITY.CRITICAL });
  const bkWeekly = mkBucket({ model_id: 'weekly', provider: 'p', account: '', tier_type: 'periodic_fixed', capacity: { used_pct: 100, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.EXHAUSTED });
  const bkMetered = mkBucket({ model_id: 'metered', provider: 'p', account: '', tier_type: 'metered', capacity: { used_pct: 0, reset_in_seconds: 0, balance_usd: 5, backup_enabled: true } });
  assert.equal(providerAvailability(PLAN_SPEC, [bkFive, bkWeekly, bkMetered]), 'backup');

  // unavailable: every row unavailable
  const ua = mkBucket({ model_id: 'five_hour', provider: 'p', account: '', tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, unavailable: true });
  assert.equal(providerAvailability(PLAN_SPEC, [ua]), 'unavailable');
});

// ---------------------------------------------------------------------------
// src/lib/windows.ts
// ---------------------------------------------------------------------------

test('classifyWindow returns expected kinds', () => {
  assert.equal(classifyWindow(undefined, { capacity: { limit_window_hours: 5 } }), 'five_hour');
  assert.equal(classifyWindow(undefined, { window_label: '5h session' }), 'five_hour');
  assert.equal(classifyWindow(undefined, { capacity: { limit_window_hours: 168 } }), 'weekly');
  assert.equal(classifyWindow(undefined, { window_label: 'weekly' }), 'weekly');
  assert.equal(classifyWindow(undefined, { tier_type: 'metered' }), 'metered');
  assert.equal(classifyWindow(undefined, { capacity: { limit_window_hours: 24 } }), 'other');
});

test('classifyWindow forwards a declared daily/monthly kind', () => {
  const spec: BucketSpec = { windows: [{ id: 'daily', kind: 'daily' }, { id: 'monthly', kind: 'monthly' }] };
  assert.equal(classifyWindow(spec, { model_id: 'daily' }), 'daily');
  assert.equal(classifyWindow(spec, { model_id: 'monthly' }), 'monthly');
});

test('isSuppressedWindow hides a 0% 5h row behind a spent weekly cap', () => {
  const spec: BucketSpec = {
    windows: [
      { id: 'five_hour', kind: 'five_hour', hours: 5 },
      { id: 'weekly', kind: 'weekly', hours: 168 },
    ],
  };
  const five = { provider: 'claude', account: '', model_id: 'five_hour', capacity: { used_pct: 0 } };
  const weekly = { provider: 'claude', account: '', model_id: 'weekly', capacity: { used_pct: 100 } };

  assert.equal(isSuppressedWindow(spec, five, [five, weekly]), true);

  const weekly99 = { ...weekly, capacity: { used_pct: 99 } };
  assert.equal(isSuppressedWindow(spec, five, [five, weekly99]), false);

  const fiveUsed = { ...five, capacity: { used_pct: 5 } };
  assert.equal(isSuppressedWindow(spec, fiveUsed, [fiveUsed, weekly]), false);

  const weeklyOther = { ...weekly, account: 'other' };
  assert.equal(isSuppressedWindow(spec, five, [five, weeklyOther]), false);
});

test('orderBuckets sorts declared windows first, metered last', () => {
  const spec: BucketSpec = {
    windows: [
      { id: 'weekly', kind: 'weekly', hours: 168 },
      { id: 'five_hour', kind: 'five_hour', hours: 5 },
    ],
  };
  const buckets: OrderableBucket[] = [
    { model_id: 'metered', tier_type: 'metered', capacity: { limit_window_hours: 999, used_pct: 0 } },
    { model_id: 'orphan', capacity: { limit_window_hours: 24, used_pct: 10 } },
    { model_id: 'five_hour', capacity: { limit_window_hours: 5, used_pct: 10 } },
    { model_id: 'weekly', capacity: { limit_window_hours: 168, used_pct: 10 } },
  ];
  const sorted = orderBuckets(spec, buckets);
  assert.deepEqual(sorted.map((b) => b.model_id), ['weekly', 'five_hour', 'orphan', 'metered']);
});

test('isMetered and isPlanRow basics', () => {
  assert.equal(isMetered({ tier_type: 'metered' }), true);
  assert.equal(isMetered({ tier_type: 'rolling_window' }), false);
  assert.equal(isMetered({}), false);
  assert.equal(isPlanRow({ tier_type: 'metered' }), false);
  assert.equal(isPlanRow({ tier_type: 'rolling_window' }), true);
  assert.equal(isPlanRow({}), true);
});

// ---------------------------------------------------------------------------
// src/lib/metered.ts
// ---------------------------------------------------------------------------

test('meteredHeadline precedence balance > credits > spend', () => {
  assert.deepEqual(meteredHeadline({ balanceUsd: 3, credits: 4, spendUsd: 5 }), { kind: 'balance', value: 3, unit: 'usd' });
  assert.deepEqual(meteredHeadline({ credits: 4, spendUsd: 5 }), { kind: 'credits', value: 4, unit: 'credits' });
  assert.deepEqual(meteredHeadline({ spendUsd: 5 }), { kind: 'spend', value: 5, unit: 'usd' });
  assert.deepEqual(meteredHeadline({}), { kind: 'none', value: null, unit: null });
  assert.deepEqual(meteredHeadline({ balanceUsd: null, credits: null, spendUsd: 5 }), { kind: 'spend', value: 5, unit: 'usd' });
});

test('summarizeMetered null fallbacks', () => {
  const empty = summarizeMetered({ used_pct: 0, reset_in_seconds: 0 });
  assert.equal(empty.balanceUsd, null);
  assert.equal(empty.credits, null);
  assert.equal(empty.spendUsd, null);
  assert.equal(empty.spendPeriod, null);
  assert.equal(empty.limitLabel, null);
  assert.deepEqual(empty.headline, { kind: 'none', value: null, unit: null });

  const filled = summarizeMetered({
    used_pct: 0,
    reset_in_seconds: 0,
    balance_credits: 12,
    spend_period_label: '2026.10',
    limit_label: 'unlimited',
  });
  assert.equal(filled.balanceUsd, null);
  assert.equal(filled.credits, 12);
  assert.equal(filled.spendUsd, null);
  assert.equal(filled.spendPeriod, '2026.10');
  assert.equal(filled.limitLabel, 'unlimited');
  assert.deepEqual(filled.headline, { kind: 'credits', value: 12, unit: 'credits' });
});

// ---------------------------------------------------------------------------
// src/lib/time.ts
// ---------------------------------------------------------------------------

test('formatDuration sub-minute, minutes, hours, days', () => {
  assert.equal(formatDuration(45), '45s');
  assert.equal(formatDuration(45, { seconds: false }), '0m');
  assert.equal(formatDuration(90), '1m');
  assert.equal(formatDuration(3599), '59m');
  assert.equal(formatDuration(3600), '1h 0m');
  assert.equal(formatDuration(7260), '2h 1m');
  assert.equal(formatDuration(86400), '1d 0h');
  assert.equal(formatDuration(90061), '1d 1h');
});

test('formatDuration zero/null handling', () => {
  assert.equal(formatDuration(0), 'now');
  assert.equal(formatDuration(null), 'now');
  assert.equal(formatDuration(undefined), 'now');
  assert.equal(formatDuration(NaN), 'now');
  assert.equal(formatDuration(-5), 'now');
  assert.equal(formatDuration(0, { zero: 'expired' }), 'expired');
});

test('secondsUntilIso clamps past instants and rejects missing dates', () => {
  const now = Date.now();
  // 90s out — the wall clock can cross a second boundary between building the
  // instant and the call, so the honest expectation is 89–90, not exactly 90.
  const future = secondsUntilIso(new Date(now + 90_000).toISOString());
  assert.ok(future === 89 || future === 90, `expected 89–90, got ${future}`);
  assert.equal(secondsUntilIso(new Date(now - 90_000).toISOString()), 0);
  assert.equal(secondsUntilIso(null), null);
  assert.equal(secondsUntilIso(undefined), null);
  assert.equal(secondsUntilIso('not-a-date'), null);
});

test('secondsUntilSundayUtc range and fixed date', () => {
  assert.ok(secondsUntilSundayUtc() >= 0 && secondsUntilSundayUtc() <= 7 * 86400);
  // 2026-01-05 is a Monday → next Sunday is 6 days away
  assert.equal(secondsUntilSundayUtc(new Date('2026-01-05T00:00:00.000Z')), 6 * 86400);
  // 2026-01-11 is a Sunday → the next Sunday is 7 days away
  assert.equal(secondsUntilSundayUtc(new Date('2026-01-11T00:00:00.000Z')), 7 * 86400);
});

// ---------------------------------------------------------------------------
// src/lib/numbers.ts
// ---------------------------------------------------------------------------

test('toFiniteNumber coercion', () => {
  assert.equal(toFiniteNumber(42), 42);
  assert.equal(toFiniteNumber(0), 0);
  assert.equal(toFiniteNumber('42'), 42);
  assert.equal(toFiniteNumber('3.14'), 3.14);
  assert.equal(toFiniteNumber(''), null);
  assert.equal(toFiniteNumber('   '), null);
  assert.equal(toFiniteNumber(NaN), null);
  assert.equal(toFiniteNumber(Infinity), null);
  assert.equal(toFiniteNumber(null), null);
  assert.equal(toFiniteNumber(undefined), null);
  assert.equal(toFiniteNumber('abc'), null);
});

// ---------------------------------------------------------------------------
// src/lib/format.ts
// ---------------------------------------------------------------------------

test('fmtTokens compact formatting', () => {
  assert.equal(fmtTokens(0), '—');
  assert.equal(fmtTokens(undefined), '—');
  assert.equal(fmtTokens(NaN), '—');
  assert.equal(fmtTokens(-3), '—');
  assert.equal(fmtTokens(999), '999');
  assert.equal(fmtTokens(1234), '1.2k');
  assert.equal(fmtTokens(10000), '10k');
  assert.equal(fmtTokens(1234567), '1.23M');
  assert.equal(fmtTokens(1234567890), '1.23B');
});

// ---------------------------------------------------------------------------
// src/lib/recommend.ts
// ---------------------------------------------------------------------------

test('isFullyUnavailable', () => {
  assert.equal(isFullyUnavailable([]), false);
  assert.equal(isFullyUnavailable([mkBucket({ unavailable: true }), mkBucket({ unavailable: true })]), true);
  assert.equal(isFullyUnavailable([mkBucket({ unavailable: true }), mkBucket({ unavailable: false })]), false);
});

test('recommendedNext returns a bucket or undefined', () => {
  const five = mkBucket({ model_id: 'five_hour', provider: 'claude', account: '', tier_type: 'rolling_window', capacity: { used_pct: 0, reset_in_seconds: 3600 * 5 }, routing_priority: PRIORITY.CRITICAL });
  const weekly = mkBucket({ model_id: 'weekly', provider: 'claude', account: '', tier_type: 'periodic_fixed', capacity: { used_pct: 0, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.MODERATE });
  assert.equal(recommendedNext([five, weekly], specFor), five);

  const blockedWeekly = mkBucket({ model_id: 'weekly', provider: 'claude', account: '', tier_type: 'periodic_fixed', capacity: { used_pct: 100, reset_in_seconds: 3600 * 168 }, routing_priority: PRIORITY.EXHAUSTED });
  assert.equal(recommendedNext([five, blockedWeekly], specFor), undefined);
});

// ---------------------------------------------------------------------------
// src/cards/renewal.ts
// ---------------------------------------------------------------------------

test('nextRenewal weekly step', () => {
  const d = nextRenewal('weekly', '2026-01-05', new Date(2026, 0, 20));
  assert.ok(d);
  assert.equal(d.getFullYear(), 2026);
  assert.equal(d.getMonth(), 0);
  assert.equal(d.getDate(), 26);
});

test('nextRenewal monthly step', () => {
  const d = nextRenewal('monthly', '2026-01-15', new Date(2026, 1, 20));
  assert.ok(d);
  assert.equal(d.getMonth(), 2); // March
  assert.equal(d.getDate(), 15);
});

test('nextRenewal annual step', () => {
  const d = nextRenewal('annual', '2026-03-10', new Date(2027, 3, 1));
  assert.ok(d);
  assert.equal(d.getFullYear(), 2028);
  assert.equal(d.getMonth(), 2); // March
  assert.equal(d.getDate(), 10);
});

test('nextRenewal Jan 31 → Feb 28 clamping', () => {
  const d = nextRenewal('monthly', '2026-01-31', new Date(2026, 1, 10));
  assert.ok(d);
  assert.equal(d.getMonth(), 1); // February
  assert.equal(d.getDate(), 28);
});

test('nextRenewal invalid date → null', () => {
  assert.equal(nextRenewal('monthly', '2026-02-31', new Date(2026, 2, 1)), null);
});

test('nextRenewal past anchor rolls forward, future anchor returns as-is', () => {
  // past anchor rolls forward one monthly step
  const past = nextRenewal('monthly', '2026-01-15', new Date(2026, 1, 20));
  assert.equal(past?.getMonth(), 2);

  // future anchor is already "next", returned unchanged
  const future = nextRenewal('monthly', '2026-12-01', new Date(2026, 6, 1));
  assert.equal(future?.getMonth(), 11);
  assert.equal(future?.getDate(), 1);
});

test('resolveRenewal provider_api wins', () => {
  const buckets = [
    { renewal: { at: '2026-05-01T00:00:00.000Z', source: 'provider_api' as const, cycle: 'monthly' } },
    { renewal: { at: '2026-06-01T00:00:00.000Z', source: 'derived' as const } },
  ];
  const r = resolveRenewal(buckets, { cycle: 'monthly', date: '2026-04-01' }, new Date(2026, 0, 1));
  assert.equal(r?.source, 'provider_api');
  assert.equal(r?.at, '2026-05-01T00:00:00.000Z');
});

test('resolveRenewal declared billing', () => {
  const now = new Date(2026, 1, 20);
  const expectedAt = nextRenewal('monthly', '2026-01-15', now)!.toISOString();
  const r = resolveRenewal([], { cycle: 'monthly', date: '2026-01-15', note: 'n' }, now);
  assert.equal(r?.source, 'declared');
  assert.equal(r?.cycle, 'monthly');
  assert.equal(r?.note, 'n');
  assert.equal(r?.at, expectedAt);
});

test('resolveRenewal derived fallback', () => {
  const r = resolveRenewal([{ renewal: { at: '2026-06-01T00:00:00.000Z', source: 'derived' as const } }], null, new Date(2026, 0, 1));
  assert.equal(r?.source, 'derived');
  assert.equal(r?.at, '2026-06-01T00:00:00.000Z');

  const rNoSource = resolveRenewal([{ renewal: { at: '2026-06-01T00:00:00.000Z' } }], null, new Date(2026, 0, 1));
  assert.equal(rNoSource?.source, 'derived');
});

// ---------------------------------------------------------------------------
// Token-rate pulse buckets
// ---------------------------------------------------------------------------

test('elapsedPctOf computes the elapsed share of a window', () => {
  assert.equal(elapsedPctOf(168, (168 * 3600) / 2), 50);
  assert.equal(elapsedPctOf(5, 0), 100);
  assert.equal(elapsedPctOf(undefined, 60), null);
});

test('rankUtilization: burn relative to the clock beats raw used%', () => {
  // Claude weekly 35% used at half-week vs ChatGPT weekly 20% used at 3%.
  const claude = rankUtilization([{ hours: 168, usedPct: 35, elapsedPct: 50 }]);
  const chatgpt = rankUtilization([{ hours: 168, usedPct: 20, elapsedPct: 3 }]);
  assert.deepEqual(claude, { tier: 'plan', score: 15 });
  assert.deepEqual(chatgpt, { tier: 'plan', score: -17 });
  assert.ok(compareUtilization(claude, chatgpt) < 0);
});

test('rankUtilization uses the highest-level plan window', () => {
  const rank = rankUtilization([
    { hours: 5, usedPct: 0, elapsedPct: 90 },
    { hours: 168, usedPct: 35, elapsedPct: 50 },
  ]);
  assert.deepEqual(rank, { tier: 'plan', score: 15 });
});

test('rankUtilization orders metered/exhausted before unavailable', () => {
  const plan = rankUtilization([{ hours: 168, usedPct: 35, elapsedPct: 50 }]);
  const metered = rankUtilization([{ metered: true, usedPct: 0, balanceUsd: 12.5 }]);
  const exhausted = rankUtilization([
    { hours: 5, usedPct: 0, elapsedPct: 20 },
    { hours: 720, usedPct: 100, elapsedPct: 90 },
  ]);
  const unavailable = rankUtilization([{ unavailable: true, usedPct: 0 }]);
  assert.equal(metered.tier, 'metered');
  assert.equal(exhausted.tier, 'exhausted');
  assert.equal(unavailable.tier, 'unavailable');
  assert.ok(compareUtilization(plan, exhausted) < 0);
  assert.ok(compareUtilization(metered, exhausted) < 0);
  assert.ok(compareUtilization(metered, unavailable) < 0);
  assert.ok(compareUtilization(exhausted, unavailable) < 0);
});

test('rankAvailability picks most free capacity on the highest-level plan window', () => {
  const a = rankAvailability([
    { hours: 5, usedPct: 0, elapsedPct: 80 },
    { hours: 168, usedPct: 20, elapsedPct: 10 },
  ]);
  const b = rankAvailability([{ hours: 168, usedPct: 50 }]);
  assert.deepEqual(a, { tier: 'plan', score: 80 });
  assert.deepEqual(b, { tier: 'plan', score: 50 });
  assert.ok(compareAvailability(a, b) < 0);
});

test('rankAvailability/rankUtilization treat gated plan windows as last', () => {
  const blocked = rankAvailability([
    { hours: 720, usedPct: 20, routingPriority: 999 },
    { hours: 5, usedPct: 0, routingPriority: 999 },
  ]);
  assert.equal(blocked.tier, 'unavailable');
  const withBackup = rankAvailability([
    { hours: 168, usedPct: 100, routingPriority: 999 },
    { metered: true, balanceUsd: 5 },
  ]);
  assert.equal(withBackup.tier, 'metered');
  const util = rankUtilization([
    { hours: 720, usedPct: 20, routingPriority: 999, elapsedPct: 50 },
  ]);
  assert.equal(util.tier, 'exhausted');
});

// ---------------------------------------------------------------------------
// Pulse refresh settings + smart quiet
// ---------------------------------------------------------------------------

test('pulseFrame: presets use their grid, custom views crop the next longer one', () => {
  const series = (n: number) => Array.from({ length: n }, (_, i) => i + 1);
  const pulse = {
    models: [{ model: 'm', cached: series(60), output: series(60), uncached: series(60) }],
    views: [
      { range_ms: 3_600_000, bucket_ms: 60_000, models: [{ model: 'm', cached: series(60), output: series(60), uncached: series(60) }] },
      { range_ms: 28_800_000, bucket_ms: 480_000, models: [{ model: 'm', cached: series(60), output: series(60), uncached: series(60) }] },
    ],
  };
  const base = pulseFrame(pulse, 900);
  assert.equal(base.buckets, 60);
  assert.equal(base.bucket_ms, 15_000);
  const five = pulseFrame(pulse, 300);
  assert.equal(five.buckets, 20);
  assert.equal(five.range_seconds, 300);
  assert.deepEqual(five.models[0].output.slice(0, 2), [41, 42]);
  const twoHours = pulseFrame(pulse, 7200);
  assert.equal(twoHours.bucket_ms, 480_000);
  assert.equal(twoHours.buckets, 15);
  assert.equal(twoHours.models[0].cached.at(-1), 60);
  const day = pulseFrame(pulse, 43_200);
  assert.deepEqual(day.models, []);
  assert.equal(day.buckets, 30);
});

import { computeActiveAlerts, diffAlertArrivals, diffAlertEdges, planAlertNotifications, resolveAlertThreshold } from '../src/lib/alerts.js';
import type { ActiveAlert, AlertSettings, NormalizedQuotaBucket } from '../src/types/quota.js';

test('alerts: edge detection fires once, re-arms after clearing', () => {
  const a = (id: string): ActiveAlert => ({ id, kind: 'threshold', provider: 'x', message: id });
  const first = diffAlertEdges([a('one'), a('two')], new Set());
  assert.deepEqual(first.fresh.map((f) => f.id), ['one', 'two']);
  assert.deepEqual(first.nextFired.sort(), ['one', 'two']);
  // Same set next tick: nothing fresh.
  const second = diffAlertEdges([a('one'), a('two')], new Set(first.nextFired));
  assert.equal(second.fresh.length, 0);
  // 'one' cleared then returns: it fires again.
  const third = diffAlertEdges([a('two')], new Set(second.nextFired));
  assert.equal(third.fresh.length, 0);
  const fourth = diffAlertEdges([a('one'), a('two')], new Set(third.nextFired));
  assert.deepEqual(fourth.fresh.map((f) => f.id), ['one']);
});

test('alerts: first observation arms silently — standing alerts are not changes', () => {
  const a = (id: string): ActiveAlert => ({ id, kind: 'threshold', provider: 'x', message: id });
  const active = [a('threshold:x-5h'), a('unavailable:y')];
  const plan = planAlertNotifications({
    active,
    fired: new Set(),
    hasFiredState: false, // no data/alerts.json yet
    enabled: true,
  });
  assert.equal(plan.notify.length, 0);
  assert.deepEqual(plan.nextFired.sort(), ['threshold:x-5h', 'unavailable:y']);
});

test('alerts: after arming, only new arrivals notify; re-arm after clearing', () => {
  const a = (id: string): ActiveAlert => ({ id, kind: 'threshold', provider: 'x', message: id });
  const armed = new Set(['unavailable:openrouter']);
  // Standing alert: silent.
  const standing = planAlertNotifications({
    active: [a('unavailable:openrouter')],
    fired: armed,
    hasFiredState: true,
    enabled: true,
  });
  assert.equal(standing.notify.length, 0);
  // New arrival while the old one still stands: only the new one notifies.
  const arrival = planAlertNotifications({
    active: [a('unavailable:openrouter'), a('threshold:claude-5h')],
    fired: armed,
    hasFiredState: true,
    enabled: true,
  });
  assert.deepEqual(arrival.notify.map((n) => n.id), ['threshold:claude-5h']);
  // Clears, then returns: notifies again.
  const cleared = planAlertNotifications({
    active: [a('unavailable:openrouter')],
    fired: new Set(arrival.nextFired),
    hasFiredState: true,
    enabled: true,
  });
  assert.equal(cleared.notify.length, 0);
  const returned = planAlertNotifications({
    active: [a('threshold:claude-5h'), a('unavailable:openrouter')],
    fired: new Set(cleared.nextFired),
    hasFiredState: true,
    enabled: true,
  });
  assert.deepEqual(returned.notify.map((n) => n.id), ['threshold:claude-5h']);
});

test('alerts: disabled arms transitions silently (no replay on re-enable)', () => {
  const a = (id: string): ActiveAlert => ({ id, kind: 'threshold', provider: 'x', message: id });
  const muted = planAlertNotifications({
    active: [a('threshold:x-5h')],
    fired: new Set(),
    hasFiredState: true,
    enabled: false,
  });
  assert.equal(muted.notify.length, 0);
  assert.deepEqual(muted.nextFired, ['threshold:x-5h']);
  // Re-enable while still standing: still silent (already armed).
  const reenabled = planAlertNotifications({
    active: [a('threshold:x-5h')],
    fired: new Set(muted.nextFired),
    hasFiredState: true,
    enabled: true,
  });
  assert.equal(reenabled.notify.length, 0);
});

test('alerts: client-side fired set arms silently, then only new arrivals notify', () => {
  const a = (id: string): ActiveAlert => ({ id, kind: 'threshold', provider: 'x', message: id });
  // First observation (no stored fired set): arm silently.
  const first = diffAlertArrivals([a('threshold:x-5h'), a('unavailable:y')], null);
  assert.equal(first.fresh.length, 0);
  assert.deepEqual([...first.seen].sort(), ['threshold:x-5h', 'unavailable:y']);
  // Standing alert on the next poll: silent.
  const standing = diffAlertArrivals([a('unavailable:y')], first.seen);
  assert.equal(standing.fresh.length, 0);
  // New arrival notifies; the seen set tracks the ACTIVE set only.
  const arrival = diffAlertArrivals(
    [a('unavailable:y'), a('threshold:z-weekly')],
    standing.seen,
  );
  assert.deepEqual(arrival.fresh.map((n) => n.id), ['threshold:z-weekly']);
  // Clears and later returns: the id left the seen set, so it notifies again.
  const cleared = diffAlertArrivals([a('unavailable:y')], arrival.seen);
  assert.equal(cleared.fresh.length, 0);
  const returned = diffAlertArrivals(
    [a('unavailable:y'), a('threshold:z-weekly')],
    cleared.seen,
  );
  assert.deepEqual(returned.fresh.map((n) => n.id), ['threshold:z-weekly']);
});

// -----------------------------------------------------------------------------
// Claude curl config + secret redaction (cookie never travels in argv)
// -----------------------------------------------------------------------------
import * as statusLib from '../src/lib/status.js';
import { statusMeta } from '../src/ui/lib/meta.js';
import { describeWindow, fallbackSpec } from '../src/ui/lib/specs.js';
import * as timeLib from '../src/lib/time.js';

test('formatResetLabel: unknown flag wins over placeholder zero seconds and resets_at', () => {
  assert.equal(timeLib.formatResetLabel({ reset_in_seconds: 0, reset_unknown: true }), 'unknown');
  assert.equal(
    timeLib.formatResetLabel({
      resets_at: new Date(Date.now() + 3600_000).toISOString(),
      reset_in_seconds: 0,
      reset_unknown: true,
    }),
    'unknown',
  );
  assert.equal(timeLib.formatResetLabel({ reset_in_seconds: 3600 }), '1h 0m');
});

// -----------------------------------------------------------------------------
// WP-01 Cursor: pure parsers, plan pools, exchange/cookie transport, caches
// -----------------------------------------------------------------------------
import * as cursorFs from 'node:fs';
import { CardSpecSchema } from '../src/cards/spec.js';
import type { QuotaRenewal } from '../src/types/quota.js';

import * as windsurfFs from 'node:fs';

import * as kiroFs from 'node:fs';
import * as expiringMod from '../src/lib/utilization.js';
import { MIN_FREE_PCT as expMinFree } from '../src/lib/availability.js';

const H = 3600;
const expCardClaude = () => [
  { hours: 168, usedPct: 90, resetInSeconds: Math.round(11.32 * H), routingPriority: 10 },
  { hours: 5, usedPct: 12, resetInSeconds: Math.round(4.82 * H), routingPriority: 1 },
];
const expCardAgy = () => [{ hours: 5, usedPct: 3.1, resetInSeconds: Math.round(4.2 * H), routingPriority: 1 }];
const expCardKimi = () => [
  { hours: 5, usedPct: 1.9, resetInSeconds: Math.round(4.35 * H), routingPriority: 1 },
  { hours: 168, usedPct: 26.9, resetInSeconds: Math.round(18.35 * H), routingPriority: 10 },
  { hours: 720, usedPct: 31.7, resetInSeconds: Math.round(27.77 * 24 * H), routingPriority: 20 },
];

test('expiring: Claude weekly (clock nearly spent, 10% free) beats Kimi and Antigravity 5h', () => {
  const a = expiringMod.rankExpiring(expCardClaude());
  const b = expiringMod.rankExpiring(expCardAgy());
  const c = expiringMod.rankExpiring(expCardKimi());
  for (const r of [a, b, c]) assert.equal(r.tier, 'plan');
  assert.ok(Math.abs(a.score - 93.3) < 0.5, `claude score ${a.score}`);
  assert.equal(a.remainingPct, expMinFree);
  assert.ok(expiringMod.compareExpiring(a, b) < 0);
  assert.ok(expiringMod.compareExpiring(a, c) < 0);
  // Kimi's weekly (18.35h of 168h left, ~89% elapsed, 73% free) is itself a
  // genuine candidate, so by the all-windows rule it outranks Antigravity's young 5h.
  assert.ok(Math.abs(c.score - (100 - (18.35 / 168) * 100)) < 0.01);
  assert.ok(expiringMod.compareExpiring(c, b) < 0);
  // Kimi's monthly bar alone (usage far ahead of a mostly-unspent clock) ranks last.
  const kimiMonthly = expiringMod.rankExpiring([expCardKimi()[2]]);
  assert.ok(kimiMonthly.score < 10);
  assert.ok(expiringMod.compareExpiring(b, kimiMonthly) < 0);
});

test('expiring: window clock fraction beats a shorter absolute countdown', () => {
  const r = expiringMod.rankExpiring([
    { hours: 5, usedPct: 20, resetInSeconds: 4 * H }, // 80% of clock left
    { hours: 168, usedPct: 20, resetInSeconds: 8 * H }, // ~4.8% left, longer countdown
  ]);
  assert.equal(r.tier, 'plan');
  assert.ok(Math.abs(r.score - (100 - (8 / 168) * 100)) < 1e-9);
});

test('expiring: almost-nothing-left floor excludes <10% free, includes 11%', () => {
  const low = expiringMod.rankExpiring([{ hours: 5, usedPct: 91, resetInSeconds: 180, routingPriority: 10 }]);
  assert.equal(low.tier, 'exhausted');
  assert.ok(Math.abs(low.score - 9) < 1e-9);
  const ok = expiringMod.rankExpiring([{ hours: 5, usedPct: 89, resetInSeconds: 180, routingPriority: 10 }]);
  assert.equal(ok.tier, 'plan');
  assert.ok(Math.abs(ok.remainingPct - 11) < 1e-9);
  // A floor-failing row never hides a valid sibling, nor wins over it.
  const mixed = expiringMod.rankExpiring([
    { hours: 5, usedPct: 95, resetInSeconds: 30 },
    { hours: 168, usedPct: 50, resetInSeconds: 100 * H },
  ]);
  assert.equal(mixed.tier, 'plan');
  assert.equal(mixed.remainingPct, 50);
});

test('expiring: tie-breaks pick more headroom, then shorter countdown; comparator ties', () => {
  // Same elapsed% (50%) on two windows of different length: more free % wins.
  const r = expiringMod.rankExpiring([
    { hours: 10, usedPct: 60, resetInSeconds: 5 * H },
    { hours: 20, usedPct: 30, resetInSeconds: 10 * H },
  ]);
  assert.equal(r.score, 50);
  assert.equal(r.remainingPct, 70);
  // Fully equal clock and headroom: shorter countdown is chosen (same rank either way).
  const r2 = expiringMod.rankExpiring([
    { hours: 20, usedPct: 30, resetInSeconds: 10 * H },
    { hours: 10, usedPct: 30, resetInSeconds: 5 * H },
  ]);
  assert.deepEqual(r2, { tier: 'plan', score: 50, remainingPct: 70 });
  const p = (score: number, remainingPct: number) => ({ tier: 'plan' as const, score, remainingPct });
  assert.ok(expiringMod.compareExpiring(p(90, 40), p(90, 20)) < 0);
  assert.ok(expiringMod.compareExpiring(p(80, 20), p(90, 20)) > 0);
  assert.equal(expiringMod.compareExpiring(p(90, 20), p(90, 20)), 0);
});

test('expiring: decoys never qualify as plan candidates', () => {
  const good = { hours: 168, usedPct: 50, resetInSeconds: 84 * H };
  const bad = { hours: 5, usedPct: 10, resetInSeconds: 60, routingPriority: 1 };
  const r = expiringMod.rankExpiring([
    good,
    { ...bad, infoOnly: true, metered: true },
    { ...bad, metered: true },
    { ...bad, infoOnly: true },
    { ...bad, unavailable: true },
    { ...bad, usedPct: 99 },
    { ...bad, usedPct: 100 },
    { ...bad, routingPriority: PRIORITY.EXHAUSTED },
    { ...bad, resetUnknown: true, resetInSeconds: 0 },
    { ...bad, hours: 0 },
    { ...bad, hours: undefined },
    { ...bad, hours: null },
    { ...bad, hours: Number.NaN },
    { ...bad, resetInSeconds: -5 },
    { ...bad, resetInSeconds: Number.POSITIVE_INFINITY },
    { ...bad, resetInSeconds: null },
  ]);
  assert.deepEqual(r, { tier: 'plan', score: 50, remainingPct: 50 });
  // Decoys alone never make a plan.
  const only = expiringMod.rankExpiring([
    { ...bad, hours: 0 },
    { ...bad, resetUnknown: true, resetInSeconds: 0 },
    { ...bad, usedPct: 100 },
  ]);
  assert.equal(only.tier, 'exhausted');
  assert.equal(only.score, 90);
});

test('expiring: fallback tiers exhausted, metered, unavailable', () => {
  const unknown = expiringMod.rankExpiring([{ usedPct: 30, resetInSeconds: 0, resetUnknown: true }]);
  const spent = expiringMod.rankExpiring([{ hours: 5, usedPct: 100, resetInSeconds: 100 }]);
  assert.equal(unknown.tier, 'exhausted');
  assert.equal(unknown.score, 70);
  assert.equal(spent.tier, 'exhausted');
  assert.equal(spent.score, 0);
  assert.ok(expiringMod.compareExpiring(unknown, spent) < 0);

  const metered = expiringMod.rankExpiring([
    { metered: true, balanceUsd: 12 },
    { metered: true, infoOnly: true, balanceUsd: 999 },
  ]);
  assert.deepEqual(metered, { tier: 'metered', score: 12, remainingPct: 0 });
  const info = expiringMod.rankExpiring([{ metered: true, infoOnly: true, balanceUsd: null }]);
  assert.deepEqual(info, { tier: 'unavailable', score: 0, remainingPct: 0 });
  assert.deepEqual(expiringMod.rankExpiring([]), { tier: 'unavailable', score: 0, remainingPct: 0 });

  const p = { tier: 'plan' as const, score: 1, remainingPct: 10 };
  assert.ok(expiringMod.compareExpiring(p, metered) < 0);
  assert.ok(expiringMod.compareExpiring(metered, unknown) < 0);
  assert.ok(expiringMod.compareExpiring(unknown, info) < 0);
  assert.ok(expiringMod.compareExpiring(info, p) > 0);
});

import {
  formatDataAge,
  formatRefreshCacheNotice,
  readingFreshness,
} from '../src/lib/freshness.js';

test('formatDataAge formats reading ages and rejects invalid timestamps', () => {
  const base = Date.parse('2026-12-25T07:20:00.000Z');
  assert.equal(formatDataAge(new Date(base).toISOString(), base + 45_000), '45s ago');
  assert.equal(formatDataAge(new Date(base).toISOString(), base + 4 * 60_000), '4m ago');
  assert.equal(formatDataAge(new Date(base).toISOString(), base + (2 * 60 + 3) * 60_000), '2h ago');
  assert.equal(formatDataAge(new Date(base + 10_000).toISOString(), base), '0s ago');
  assert.equal(formatDataAge(undefined, base), null);
  assert.equal(formatDataAge('not-a-date', base), null);
});

test('readingFreshness flags cached readings and readings older than 5 minutes', () => {
  const base = Date.parse('2026-12-25T07:20:00.000Z');
  const fresh = readingFreshness(
    { last_updated: new Date(base - 60_000).toISOString(), notes: 'OAuth (Claude Code token)' },
    base,
  );
  assert.deepEqual(fresh, { ageLabel: '1m ago', isCached: false, isStale: false });

  const cached = readingFreshness(
    { last_updated: new Date(base - 60_000).toISOString(), notes: 'cached Dec 25, 07:19 AM' },
    base,
  );
  assert.deepEqual(cached, { ageLabel: '1m ago', isCached: true, isStale: true });

  const oldLive = readingFreshness(
    { last_updated: new Date(base - 6 * 60_000).toISOString(), notes: 'OAuth (Claude Code token)' },
    base,
  );
  assert.deepEqual(oldLive, { ageLabel: '6m ago', isCached: false, isStale: true });
});

test('formatRefreshCacheNotice only speaks when cached data was served', () => {
  const base = Date.parse('2026-12-25T07:20:00.000Z');
  assert.equal(formatRefreshCacheNotice({ cached: false }, base), null);
  assert.equal(
    formatRefreshCacheNotice(
      {
        cached: true,
        fetchedAt: new Date(base - 4 * 60_000).toISOString(),
        retryAt: new Date(base + 120_000).toISOString(),
      },
      base,
    ),
    'Served from cache (reading from 4m ago) — provider backoff active, retry in 2m',
  );
  assert.equal(
    formatRefreshCacheNotice(
      { cached: true, fetchedAt: new Date(base - 4 * 60_000).toISOString() },
      base,
    ),
    'Served from cache (reading from 4m ago) — fresh fetch unavailable, kept last good data',
  );
});

// -----------------------------------------------------------------------------
// Antigravity summary merge: Claude 5h + weekly pools omitted by per-model API
// -----------------------------------------------------------------------------
test('orderBuckets: Antigravity dynamic pool rows list Claude pools after Gemini pools', () => {
  const mk = (model_id: string, window_label: string, hours: number) => ({
    model_id, window_label, display_name: `Antigravity · ${window_label}`, provider: 'gemini', account: 'a@example.com',
    tier_type: 'rolling_window', capacity: { used_pct: 0, limit_window_hours: hours },
  });
  const rows = [
    mk('m1', 'Claude · 5h session', 5),
    mk('m2', 'Claude · Weekly', 168),
    mk('m3', 'Gemini · Weekly', 168),
    mk('m4', 'Gemini · 5h session', 5),
  ];
  assert.deepEqual(orderBuckets({ windows: [] }, rows).map((r) => r.window_label), [
    'Gemini · 5h session',
    'Gemini · Weekly',
    'Claude · 5h session',
    'Claude · Weekly',
  ]);
});

import { LOGO_FLATTEN_MS, LOGO_UNTANGLE_MS, hoverMotion, leaveMotion, logoPaths } from '../src/ui/lib/logo.js';

test('logo: hover knots the thread then untangles it; leaving flattens the wave', () => {
  assert.deepEqual(hoverMotion(0), { loop: 1, wave: 0, animating: true });
  const done = hoverMotion(LOGO_UNTANGLE_MS + 1);
  assert.equal(done.loop, 0);
  assert.equal(done.wave, 1);
  assert.equal(done.animating, false);
  assert.equal(leaveMotion(0, 1).wave, 1);
  assert.deepEqual(leaveMotion(LOGO_FLATTEN_MS + 1, 1), { loop: 0, wave: 0, animating: false });
});

test('logo: at rest the paths are the plain mark; knotted swings back', () => {
  const rest = logoPaths(0, 0);
  assert.deepEqual(rest.curve[0], [3, 7]);
  assert.ok(Math.abs(rest.curve.at(-1)![0] - 21) < 1e-9 && Math.abs(rest.curve.at(-1)![1] - 14) < 1e-9);
  assert.ok(rest.line.every(([, y]) => y === 12));
  const knotted = logoPaths(1, 0).curve;
  const mid = knotted.slice(Math.floor(knotted.length / 3), Math.floor((knotted.length * 2) / 3));
  assert.ok(Math.min(...mid.map(([x]) => x)) < 9);
});

// ---------------------------------------------------------------------------
// Remote access links (src/ui/lib/access.ts): the table shared with rust/core
// and the C++ client, and the key the page picks out of its address.
// ---------------------------------------------------------------------------
import * as linksFs from 'node:fs';
import {
  formatLink,
  isLoopbackHost,
  keyProblemMessage,
  normalizeKey,
  parseLink,
  takeKeyFromHash,
} from '../src/ui/lib/access.js';

test('links: the table shared with rust/core and the C++ client', () => {
  const table = JSON.parse(linksFs.readFileSync(new URL('../rust/vectors/links.json', import.meta.url), 'utf8')) as {
    cases: { link: string; ok?: Record<string, unknown>; error?: string }[];
  };
  assert.ok(table.cases.length >= 20);
  for (const c of table.cases) {
    const r = parseLink(c.link);
    if (c.ok) {
      assert.ok(r.ok, `${c.link} should parse`);
      if (!r.ok) continue;
      const ok = c.ok;
      assert.equal(r.link.https, ok.https, c.link);
      assert.equal(r.link.host, ok.host, c.link);
      assert.equal(r.link.port, ok.port, c.link);
      assert.equal(r.link.key, ok.key, c.link);
      assert.equal(r.link.fp, ok.fp, c.link);
      assert.equal(r.link.name, ok.name, c.link);
      if (typeof ok.format === 'string') assert.equal(formatLink(r.link), ok.format, c.link);
      const again = parseLink(formatLink(r.link));
      assert.ok(again.ok);
      if (again.ok) assert.deepEqual(again.link, r.link, c.link);
    } else {
      assert.equal(r.ok, false, `${c.link} should fail`);
      if (!r.ok) assert.equal(r.error, c.error, c.link);
    }
  }
});

test('keys: tolerant pasting, never more than 128 bits', () => {
  assert.equal(normalizeKey('3qz7-k9m2-d4x8-v1r6-t0n5-b2c7-hf'), '3QZ7K9M2D4X8V1R6T0N5B2C7HF');
  assert.equal(normalizeKey('3QZ7K9M2D4X8VIR6TON5B2C7HF'), '3QZ7K9M2D4X8V1R6T0N5B2C7HF');
  assert.equal(normalizeKey('8QZ7K9M2D4X8V1R6T0N5B2C7HF'), null);
  assert.equal(normalizeKey('3QZ7K9M2D4X8V1R6T0N5B2C7H'), null);
  assert.equal(normalizeKey('3QZ7K9M2D4X8V1R6T0N5B2C7HU'), null);
});

test('the page takes the key out of its address and keeps the rest', () => {
  assert.deepEqual(takeKeyFromHash('#key=3qz7k9m2d4x8v1r6t0n5b2c7hf&name=Office'), { key: '3QZ7K9M2D4X8V1R6T0N5B2C7HF', rest: '' });
  assert.deepEqual(takeKeyFromHash('#remote-access&key=3QZ7K9M2D4X8V1R6T0N5B2C7HF'), {
    key: '3QZ7K9M2D4X8V1R6T0N5B2C7HF',
    rest: 'remote-access',
  });
  // A bad key still leaves the address bar, but nothing is kept.
  assert.deepEqual(takeKeyFromHash('#key=nope'), { key: null, rest: '' });
  assert.equal(takeKeyFromHash('#remote-access'), null);
  assert.equal(takeKeyFromHash(''), null);
});

test('loopback pages need no key; refusals read plainly', () => {
  for (const h of ['localhost', '127.0.0.1', '[::1]']) assert.ok(isLoopbackHost(h));
  assert.equal(isLoopbackHost('192.168.0.99'), false);
  assert.match(keyProblemMessage('key_invalid'), /reset/);
  assert.match(keyProblemMessage('lan_off'), /LAN connections turned off/);
  assert.match(keyProblemMessage('weird'), /\(weird\)/);
});

import { serverVersionMismatch } from '../src/ui/lib/api.js';

test('the server version shows only when it differs from the page', () => {
  assert.equal(serverVersionMismatch('v0.14.3', '0.14.3'), null);
  assert.equal(serverVersionMismatch('v0.14.3', null), null);
  assert.equal(serverVersionMismatch('v0.14.3', '0.14.4'), 'v0.14.4');
});

import { claimRollover, releaseRollover } from '../src/ui/lib/rollover.js';

import { isShutdownNotice } from '../src/ui/lib/api.js';

test('shutdown health notice is recognized only when shutting_down is true', () => {
  assert.equal(isShutdownNotice({ ok: true, shutting_down: true }), true);
  assert.equal(isShutdownNotice({ ok: true }), false);
  assert.equal(isShutdownNotice({ ok: true, shutting_down: false }), false);
  assert.equal(isShutdownNotice(null), false);
  assert.equal(isShutdownNotice('shutting_down'), false);
});

test('rollovers: claiming one closes every other open rollover, never itself', () => {
  const closed: string[] = [];
  try {
    claimRollover('test-a', () => closed.push('a'));
    claimRollover('test-a', () => closed.push('a'));
    assert.deepEqual(closed, []);

    claimRollover('test-b', () => closed.push('b'));
    assert.deepEqual(closed, ['a']);

    claimRollover('test-c', () => closed.push('c'));
    assert.deepEqual(closed, ['a', 'b']);

    releaseRollover('test-c');
    claimRollover('test-a', () => closed.push('a2'));
    assert.deepEqual(closed, ['a', 'b']);
  } finally {
    releaseRollover('test-a');
    releaseRollover('test-b');
    releaseRollover('test-c');
  }
});

import { dialAngleAt, dialUsedPct, shortDuration } from '../src/ui/lib/dial.js';

test('dials: the arc runs clockwise from the lower left to the lower right', () => {
  assert.equal(dialAngleAt(0), 135);
  assert.equal(dialAngleAt(0.5), 270);
  assert.equal(dialAngleAt(1), 405);
  assert.equal(dialUsedPct(22), 22);
  assert.equal(dialUsedPct(130), 100);
  assert.equal(shortDuration(2 * 3600 + 5 * 60), '2h 5m');
  assert.equal(shortDuration(86_400 + 14 * 3600), '1d 14h');
});

import { setGraphView } from '../src/ui/lib/cardOrder.js';

test('graph ranges: the server\'s until the first change here, then only this page\'s', () => {
  const server = { view_seconds: 21600, card_views: { claude: 3600, kimi: null } };
  let views = setGraphView(null, server, 'kimi', 86400);
  assert.deepEqual(views, { view_seconds: 21600, cards: { claude: 3600, kimi: 86400 } });
  views = setGraphView(views, server, 'claude', null);
  views = setGraphView(views, server, null, 900);
  assert.deepEqual(views, { view_seconds: 900, cards: { kimi: 86400 } });
});
