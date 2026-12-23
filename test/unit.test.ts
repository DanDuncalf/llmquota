// =============================================================================
// Unit tests — pure logic, no I/O
// =============================================================================
//   npm test   (runs `tsx --test test/unit.test.ts`)
//
// Exercises the pure cross-layer helpers (waste-risk calculator, availability
// rules, window classification, metered selection, time/numbers/format,
// recommendation, and billing renewal) against in-memory fixtures only. No
// filesystem, no network, no data/state.json.
// =============================================================================

import { test } from 'node:test';
import assert from 'node:assert/strict';

import {
  PRIORITY,
  classifyRisk,
  computeWasteScore,
  enrichBucket,
  markCooledDown,
  isCooldown,
  bucketStatus,
  sortByRoutingPriority,
  pickTopRecommendation,
} from '../src/scraper/calculator.js';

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
import { buildUsagePulse } from '../src/scraper/usage/pulse.js';
import {
  compareAvailability,
  compareUtilization,
  elapsedPctOf,
  rankAvailability,
  rankUtilization,
} from '../src/lib/utilization.js';
import { attributeProvider, parseAgyRecord } from '../src/scraper/usage/local-usage.js';
import {
  formatPulseView,
  isValidPulseView,
  PULSE_BUCKET_MS,
  PULSE_BUCKETS,
  PULSE_DOMAIN_MS,
} from '../src/lib/pulse.js';
import {
  applyPulseSettingsPatch,
  computeCardSchedule,
  defaultPulseSettings,
} from '../src/settings/pulseSettings.js';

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
// src/scraper/calculator.ts
// ---------------------------------------------------------------------------

test('classifyRisk boundaries', () => {
  // used_pct >= 99 → exhausted (NONE / EXHAUSTED)
  const exhausted = classifyRisk(99, 3600 * 48, 'rolling_window');
  assert.equal(exhausted.waste_risk, 'NONE');
  assert.equal(exhausted.routing_priority, PRIORITY.EXHAUSTED);

  // 98 is not exhausted: hours >= 48 and used >= 80 → LOW
  const ninetyEight = classifyRisk(98, 3600 * 48, 'rolling_window');
  assert.equal(ninetyEight.waste_risk, 'LOW');
  assert.equal(ninetyEight.routing_priority, PRIORITY.LOW);

  // metered tier → paid fallback (NONE / METERED_FALLBACK), regardless of used
  const metered = classifyRisk(50, 0, 'metered');
  assert.equal(metered.waste_risk, 'NONE');
  assert.equal(metered.routing_priority, PRIORITY.METERED_FALLBACK);

  // hours < 24 && used < 40 → CRITICAL
  const critical = classifyRisk(30, 3600 * 23, 'rolling_window');
  assert.equal(critical.waste_risk, 'CRITICAL');
  assert.equal(critical.routing_priority, PRIORITY.CRITICAL);

  // used 40 at 23h is NOT CRITICAL (fails used < 40) → HIGH
  const notCritical = classifyRisk(40, 3600 * 23, 'rolling_window');
  assert.equal(notCritical.waste_risk, 'HIGH');

  // hours < 48 && used < 60 → HIGH
  const high = classifyRisk(50, 3600 * 47, 'rolling_window');
  assert.equal(high.waste_risk, 'HIGH');
  assert.equal(high.routing_priority, PRIORITY.HIGH);

  // used 60 at 47h is NOT HIGH (fails used < 60) → MODERATE
  const notHigh = classifyRisk(60, 3600 * 47, 'rolling_window');
  assert.equal(notHigh.waste_risk, 'MODERATE');

  // used >= 80 → LOW
  const low = classifyRisk(85, 3600 * 100, 'rolling_window');
  assert.equal(low.waste_risk, 'LOW');
  assert.equal(low.routing_priority, PRIORITY.LOW);

  // otherwise → MODERATE
  const moderate = classifyRisk(50, 3600 * 100, 'rolling_window');
  assert.equal(moderate.waste_risk, 'MODERATE');
  assert.equal(moderate.routing_priority, PRIORITY.MODERATE);
});

test('enrichBucket unavailable branch', () => {
  const raw = mkBucket({ unavailable: true });
  const out = enrichBucket(raw);
  assert.equal(out.waste_risk, 'NONE');
  assert.equal(out.routing_priority, PRIORITY.EXHAUSTED);
  assert.equal(out.waste_score, 0);
});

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

test('computeWasteScore formula', () => {
  // free_pct / hours_until_reset
  assert.equal(computeWasteScore(50, 3600), 50);
  assert.equal(computeWasteScore(0, 7200), 50);
  assert.equal(computeWasteScore(100, 7200), 0);
  // reset clamped to a minimum of 1 second → hours = 1/3600
  assert.ok(Math.abs(computeWasteScore(0, 0) - 360000) < 1e-6);
});

// ---------------------------------------------------------------------------
// src/lib/availability.ts
// ---------------------------------------------------------------------------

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

test('buildUsagePulse buckets events on the 15s grid over the 15m domain', () => {
  const now = 1_700_000_000_000;
  const end = (Math.floor(now / PULSE_BUCKET_MS) + 1) * PULSE_BUCKET_MS;
  const start = end - PULSE_DOMAIN_MS;
  const pulse = buildUsagePulse(
    [
      { ts: end - PULSE_BUCKET_MS + 1000, provider: 'anthropic', model: 'claude-a', cached: 100, output: 10, uncached: 5 },
      { ts: end - PULSE_BUCKET_MS + 2000, provider: 'anthropic', model: 'claude-b', cached: 0, output: 7, uncached: 0 },
      { ts: start + 500, provider: 'anthropic', model: 'claude-a', cached: 1, output: 2, uncached: 3 },
      // outside the domain on both ends - must be ignored
      { ts: start - 1, provider: 'anthropic', model: 'claude-a', cached: 999, output: 0, uncached: 0 },
      { ts: end - 10, provider: 'openai', model: 'gpt-x', cached: 999, output: 0, uncached: 0 },
    ],
    now,
  );

  assert.equal(pulse.bucket_ms, PULSE_BUCKET_MS);
  assert.equal(pulse.buckets, PULSE_BUCKETS);
  assert.deepEqual(pulse.providers.map((p) => p.provider), ['anthropic', 'openai']);

  const anthropic = pulse.providers[0];
  assert.equal(anthropic.end_ms, end);
  assert.equal(anthropic.last_activity_ms, end - 13_000);
  assert.deepEqual(anthropic.models.map((m) => m.model).sort(), ['claude-a', 'claude-b']);
  const a = anthropic.models.find((m) => m.model === 'claude-a')!;
  assert.equal(a.cached.length, PULSE_BUCKETS);
  assert.equal(a.cached[0], 1);
  assert.equal(a.output[0], 2);
  assert.equal(a.uncached[0], 3);
  assert.equal(a.cached[PULSE_BUCKETS - 1], 100);
  assert.equal(a.output[PULSE_BUCKETS - 1], 10);
  assert.equal(a.uncached[PULSE_BUCKETS - 1], 5);
  assert.equal(a.cached.reduce((s, n) => s + n, 0), 101);

  const openai = pulse.providers[1];
  assert.equal(openai.models[0].cached[PULSE_BUCKETS - 1], 999);
});

test('buildUsagePulse drops zero providers/models', () => {
  const now = 1_700_000_000_000;
  const pulse = buildUsagePulse(
    [{ ts: now, provider: 'anthropic', model: 'claude-a', cached: 0, output: 0, uncached: 0 }],
    now,
  );
  assert.equal(pulse.providers.length, 0);
});

test('buildUsagePulse keeps quiet providers with last_activity and zero arrays', () => {
  const now = 1_700_000_000_000;
  const old = now - 30 * 60 * 1000;
  const pulse = buildUsagePulse([], now, { anthropic: old });
  assert.equal(pulse.providers.length, 1);
  const p = pulse.providers[0];
  assert.equal(p.provider, 'anthropic');
  assert.equal(p.models.length, 0);
  assert.equal(p.last_activity_ms, old);
});

test('buildUsagePulse attaches 1h/8h/24h views on coarser grids', () => {
  const now = 1_700_000_000_000;
  const past = (minutesAgo: number): number => now - minutesAgo * 60_000;
  const pulse = buildUsagePulse(
    [
      { ts: past(40), provider: 'anthropic', model: 'claude-a', cached: 0, output: 10, uncached: 0 },
      { ts: past(180), provider: 'anthropic', model: 'claude-b', cached: 0, output: 20, uncached: 0 },
      { ts: past(1200), provider: 'anthropic', model: 'claude-c', cached: 0, output: 30, uncached: 0 },
      { ts: past(3000), provider: 'anthropic', model: 'claude-d', cached: 0, output: 40, uncached: 0 },
    ],
    now,
  );
  const p = pulse.providers.find((x) => x.provider === 'anthropic')!;
  // Nothing inside the 15-minute base window, but views still carry the day.
  assert.equal(p.models.length, 0);
  assert.equal(p.last_activity_ms, past(40));
  const views = p.views ?? [];
  assert.deepEqual(views.map((v) => v.range_ms), [3_600_000, 28_800_000, 86_400_000]);

  const hour = views[0];
  assert.equal(hour.bucket_ms, 60_000);
  assert.equal(hour.end_ms, (Math.floor(now / 60_000) + 1) * 60_000);
  assert.deepEqual(hour.models.map((m) => m.model), ['claude-a']);
  assert.equal(hour.models[0].output.length, 60);
  assert.equal(hour.models[0].output.reduce((s, n) => s + n, 0), 10);

  const eight = views[1];
  assert.equal(eight.bucket_ms, 480_000);
  assert.deepEqual(eight.models.map((m) => m.model), ['claude-b', 'claude-a']);

  const day = views[2];
  assert.equal(day.bucket_ms, 1_440_000);
  assert.deepEqual(day.models.map((m) => m.model), ['claude-c', 'claude-b', 'claude-a']);
  // The 50-hour-old event is older than every view.
  assert.ok(day.models.every((m) => m.model !== 'claude-d'));
});

test('parseAgyRecord maps Antigravity transcript usage into the three stacks', () => {
  const rec = parseAgyRecord({
    type: 'PLANNER_RESPONSE',
    created_at: '2026-12-18T17:45:22Z',
    model: 'gemini-4-neon-high',
    input_tokens: 5693,
    cache_read_tokens: 30970,
    output_tokens: 217,
  });
  assert.ok(rec);
  assert.equal(rec.ts, Date.parse('2026-12-18T17:45:22Z'));
  // input_tokens is fresh input (excludes cache reads) in the agy transcript.
  assert.equal(rec.input, 5693);
  assert.equal(rec.cacheRead, 30970);
  assert.equal(rec.output, 217);
  assert.equal(rec.cacheWrite, 0);
  assert.equal(parseAgyRecord({ type: 'USER_INPUT', input_tokens: 10 }), null);
  assert.equal(
    parseAgyRecord({ type: 'PLANNER_RESPONSE', created_at: '2026-12-18T17:45:22Z', input_tokens: 0, cache_read_tokens: 0, output_tokens: 0 }),
    null,
  );
});

test('attributeProvider maps DeepInfra org/model ids to deepinfra', () => {
  assert.equal(attributeProvider('zai-org/GLM-5.2', 'deepinfra'), 'deepinfra');
  assert.equal(attributeProvider('claude-sonnet-5-5', 'deepinfra'), 'anthropic');
});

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

test('pulse settings default to 20s with smart quiet on', () => {
  const s = defaultPulseSettings();
  assert.equal(s.refresh_seconds, 20);
  assert.equal(s.smart_quiet, true);
  assert.deepEqual(s.cards, {});
});

test('computeCardSchedule: override, smart-quiet and refresh reset', () => {
  const now = 1_700_000_000_000;
  const base = applyPulseSettingsPatch(defaultPulseSettings(), { cards: { anthropic: 30 } });

  // Active card -> configured override.
  const active = computeCardSchedule(base, 'anthropic', {
    eligible: true,
    lastActivityMs: now - 60_000,
    now,
  });
  assert.equal(active.configured_seconds, 30);
  assert.equal(active.effective_seconds, 30);
  assert.equal(active.quiet, false);

  // Quiet >=5m -> temporary 5-minute cadence.
  const quiet = computeCardSchedule(base, 'anthropic', {
    eligible: true,
    lastActivityMs: now - 6 * 60_000,
    now,
  });
  assert.equal(quiet.effective_seconds, 300);
  assert.equal(quiet.quiet, true);

  // Manual Refresh within 5m resets back to the configured rate.
  const reset = computeCardSchedule(base, 'anthropic', {
    eligible: true,
    lastActivityMs: now - 6 * 60_000,
    now,
    resets: { anthropic: now - 60_000 },
  });
  assert.equal(reset.effective_seconds, 30);
  assert.equal(reset.quiet, false);

  // No local token telemetry -> smart quiet never applies.
  const ineligible = computeCardSchedule(base, 'gemini', {
    eligible: false,
    lastActivityMs: 0,
    now,
  });
  assert.equal(ineligible.effective_seconds, 20);
  assert.equal(ineligible.quiet, false);
});

test('applyPulseSettingsPatch: null clears a card override', () => {
  const withCard = applyPulseSettingsPatch(defaultPulseSettings(), {
    refresh_seconds: 30,
    smart_quiet: false,
    cards: { anthropic: 60 },
  });
  assert.equal(withCard.refresh_seconds, 30);
  assert.equal(withCard.smart_quiet, false);
  assert.equal(withCard.cards.anthropic, 60);
  const cleared = applyPulseSettingsPatch(withCard, { cards: { anthropic: null } });
  assert.equal('anthropic' in cleared.cards, false);
});

test('pulse settings: graph view default and per-card overrides', () => {
  const s = defaultPulseSettings();
  assert.equal(s.view_seconds, 900);
  assert.deepEqual(s.card_views, {});

  const updated = applyPulseSettingsPatch(s, {
    view_seconds: 86_400,
    card_views: { anthropic: 3600, openai: 28_800 },
  });
  assert.equal(updated.view_seconds, 86_400);
  assert.deepEqual(updated.card_views, { anthropic: 3600, openai: 28_800 });

  const cleared = applyPulseSettingsPatch(updated, { card_views: { anthropic: null } });
  assert.equal('anthropic' in cleared.card_views, false);
  assert.equal(cleared.card_views.openai, 28_800);

  assert.equal(formatPulseView(900), '15 min');
  assert.equal(formatPulseView(3600), '1 hour');
  assert.equal(formatPulseView(28_800), '8 hours');
  assert.equal(formatPulseView(86_400), '24 hours');
  assert.equal(isValidPulseView(900), true);
  assert.equal(isValidPulseView(1234), false);
});

// -----------------------------------------------------------------------------
// Multi-account API keys (numbered env-var convention)
// -----------------------------------------------------------------------------
import {
  accountModelSuffix,
  keyedAccounts,
  keyAccountName,
} from '../src/scraper/providers/base.js';

function withEnv(vars: Record<string, string | undefined>, fn: () => void): void {
  const saved: Record<string, string | undefined> = {};
  for (const [k, v] of Object.entries(vars)) {
    saved[k] = process.env[k];
    if (v === undefined) delete process.env[k];
    else process.env[k] = v;
  }
  try {
    fn();
  } finally {
    for (const [k, v] of Object.entries(saved)) {
      if (v === undefined) delete process.env[k];
      else process.env[k] = v;
    }
  }
}

const ACCT_BASE = 'TESTPROVIDER_API_KEY';

test('keyedAccounts: single unlabeled key', () => {
  withEnv({ [ACCT_BASE]: 'sk-aaaa', [ACCT_BASE + '_2']: undefined, [ACCT_BASE + '_LABEL']: undefined }, () => {
    const accts = keyedAccounts(ACCT_BASE);
    assert.equal(accts.length, 1);
    assert.equal(accts[0].index, 1);
    assert.equal(accts[0].label, undefined);
  });
});

test('keyedAccounts: numbered keys with labels, gap ends the sequence', () => {
  withEnv(
    {
      [ACCT_BASE]: 'sk-aaaa',
      [ACCT_BASE + '_LABEL']: 'work',
      [ACCT_BASE + '_2']: 'sk-bbbb',
      [ACCT_BASE + '_LABEL_2']: 'personal',
      // _3 missing on purpose — the sequence must stop cleanly at the gap
      [ACCT_BASE + '_4']: 'sk-dddd',
    },
    () => {
      const accts = keyedAccounts(ACCT_BASE);
      assert.equal(accts.length, 2);
      assert.deepEqual(
        accts.map((a) => [a.index, a.label]),
        [
          [1, 'work'],
          [2, 'personal'],
        ],
      );
    },
  );
});

test('keyedAccounts: empty values are skipped, nothing set yields none', () => {
  withEnv({ [ACCT_BASE]: '  ', [ACCT_BASE + '_2']: undefined, [ACCT_BASE + '_LABEL']: undefined }, () => {
    assert.equal(keyedAccounts(ACCT_BASE).length, 0);
  });
  withEnv({ [ACCT_BASE]: undefined }, () => {
    assert.equal(keyedAccounts(ACCT_BASE).length, 0);
  });
});

test('keyAccountName: label wins; single unlabeled stays unnamed; multi falls back to key fingerprint', () => {
  const labeled = { key: 'sk-secretvalue', index: 1, label: 'work' };
  assert.equal(keyAccountName(labeled, 1), 'work');
  const solo = { key: 'sk-secretvalue', index: 1 };
  assert.equal(keyAccountName(solo, 1), undefined);
  assert.equal(keyAccountName(solo, 2), 'key ····alue');
});

test('accountModelSuffix: only extra accounts get a numeric suffix', () => {
  assert.equal(accountModelSuffix({ key: 'k', index: 1 }, 1), '');
  assert.equal(accountModelSuffix({ key: 'k', index: 1 }, 3), '');
  assert.equal(accountModelSuffix({ key: 'k', index: 2 }, 3), '-2');
  assert.equal(accountModelSuffix({ key: 'k', index: 3 }, 3), '-3');
});

// -----------------------------------------------------------------------------
// Alerts — threshold + unavailable derivation, edge detection, settings merge
// -----------------------------------------------------------------------------
import { computeActiveAlerts, diffAlertArrivals, diffAlertEdges, planAlertNotifications, resolveAlertThreshold } from '../src/lib/alerts.js';
import {
  applyPulseSettingsPatch,
  defaultAlertSettings,
  defaultPulseSettings,
  sanitizeAlertSettings,
} from '../src/settings/pulseSettings.js';
import type { ActiveAlert, AlertSettings, NormalizedQuotaBucket } from '../src/types/quota.js';

function alertBucket(
  partial: Partial<NormalizedQuotaBucket> & { used_pct?: number },
): NormalizedQuotaBucket {
  const { used_pct, capacity, ...rest } = partial;
  return {
    model_id: 'x-5h',
    provider: 'x',
    display_name: 'X · 5h',
    window_label: '5h session',
    tier_type: 'rolling_window',
    capacity: { used_pct: used_pct ?? 50, reset_in_seconds: 3600, ...capacity },
    last_updated: '2026-12-21T00:00:00.000Z',
    waste_risk: 'NONE',
    routing_priority: 10,
    waste_score: 0,
    ...rest,
  } as NormalizedQuotaBucket;
}

function alertSettings(partial: Partial<AlertSettings> = {}): AlertSettings {
  return { ...defaultAlertSettings(), ...partial };
}

const ARGS = {
  unavailableProviders: new Set<string>(),
  isShown: () => true,
  specFor: () => undefined,
};

test('alerts: threshold fires at/above the global used-% and names the window', () => {
  const active = computeActiveAlerts({
    buckets: [alertBucket({ model_id: 'x-5h', used_pct: 92 })],
    settings: alertSettings({ used_pct_threshold: 90 }),
    ...ARGS,
  });
  assert.equal(active.length, 1);
  assert.equal(active[0].kind, 'threshold');
  assert.equal(active[0].id, 'threshold:x-5h');
  assert.equal(active[0].used_pct, 92);
  assert.match(active[0].message, /92%/);
  assert.match(active[0].message, /threshold 90%/);
});

test('alerts: below threshold and disabled master switch produce nothing', () => {
  assert.equal(
    computeActiveAlerts({
      buckets: [alertBucket({ used_pct: 89 })],
      settings: alertSettings({ used_pct_threshold: 90 }),
      ...ARGS,
    }).length,
    0,
  );
  assert.equal(
    computeActiveAlerts({
      buckets: [alertBucket({ used_pct: 100 })],
      settings: alertSettings({ enabled: false }),
      ...ARGS,
    }).length,
    0,
  );
});

test('alerts: per-card override beats the global threshold, null inherits', () => {
  const settings = alertSettings({ used_pct_threshold: 90, cards: { x: 75, y: null } });
  assert.equal(resolveAlertThreshold(settings, 'x'), 75);
  assert.equal(resolveAlertThreshold(settings, 'y'), 90);
  assert.equal(resolveAlertThreshold(settings, 'z'), 90);
  const active = computeActiveAlerts({
    buckets: [alertBucket({ provider: 'x', model_id: 'x-5h', used_pct: 80 })],
    settings,
    ...ARGS,
  });
  assert.equal(active.length, 1); // 80% < global 90% but >= per-card 75%
});

test('alerts: metered rows, unavailable buckets and hidden cards never alert', () => {
  const buckets = [
    alertBucket({ model_id: 'm-balance', tier_type: 'metered' as const }),
    alertBucket({ model_id: 'x-5h', used_pct: 100, unavailable: true }),
  ];
  assert.equal(
    computeActiveAlerts({
      buckets,
      settings: alertSettings(),
      ...ARGS,
      isShown: (p) => p !== 'hidden',
    }).length,
    0,
  );
  const hidden = computeActiveAlerts({
    buckets: [alertBucket({ provider: 'hidden', model_id: 'hidden-5h', used_pct: 100 })],
    settings: alertSettings(),
    ...ARGS,
    isShown: (p) => p !== 'hidden',
  });
  assert.equal(hidden.length, 0);
});

test('alerts: unavailable providers alert only when enabled and shown', () => {
  const base = { buckets: [], settings: alertSettings(), specFor: () => undefined, ...ARGS };
  const active = computeActiveAlerts({
    ...base,
    unavailableProviders: new Set(['openrouter']),
  });
  assert.equal(active.length, 1);
  assert.equal(active[0].kind, 'unavailable');
  assert.equal(active[0].id, 'unavailable:openrouter');
  assert.equal(
    computeActiveAlerts({
      ...base,
      settings: alertSettings({ notify_unavailable: false }),
      unavailableProviders: new Set(['openrouter']),
    }).length,
    0,
  );
  assert.equal(
    computeActiveAlerts({
      ...base,
      unavailableProviders: new Set(['openrouter']),
      isShown: () => false,
    }).length,
    0,
  );
});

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

test('alert settings: patch merge and sanitize', () => {
  const s = defaultPulseSettings();
  const patched = applyPulseSettingsPatch(s, {
    alerts: { enabled: false, used_pct_threshold: 75, cards: { anthropic: 60, openai: null } },
  });
  assert.equal(patched.alerts.enabled, false);
  assert.equal(patched.alerts.used_pct_threshold, 75);
  assert.equal(patched.alerts.cards.anthropic, 60);
  assert.equal('openai' in patched.alerts.cards, false); // null cleared
  // Untouched keys keep defaults.
  assert.equal(patched.alerts.notify_unavailable, true);

  const sanitized = sanitizeAlertSettings({
    enabled: 1,
    used_pct_threshold: 500,
    notify_unavailable: false,
    cards: { ok: 80, bad: 'x', nil: null },
  });
  assert.equal(sanitized.enabled, true); // non-boolean ignored
  assert.equal(sanitized.used_pct_threshold, 90); // out of range ignored
  assert.equal(sanitized.notify_unavailable, false);
  assert.equal(sanitized.cards.ok, 80);
  assert.equal('bad' in sanitized.cards, false);
  assert.equal(sanitized.cards.nil, null);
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
import { buildCurlCookieConfig, redactSecret } from '../src/scraper/providers/claude.js';

test('buildCurlCookieConfig: escapes quotes/backslashes and rejects config injection', () => {
  assert.equal(
    buildCurlCookieConfig('cookie-value-123'),
    'header = "Cookie: sessionKey=cookie-value-123"\n',
  );
  assert.equal(
    buildCurlCookieConfig('a"b\\c'),
    'header = "Cookie: sessionKey=a\\"b\\\\c"\n',
  );
  assert.throws(() => buildCurlCookieConfig('ok\nverbose'), /line breaks/);
  assert.throws(() => buildCurlCookieConfig('bad\r\nheader'), /line breaks/);
  assert.throws(() => buildCurlCookieConfig('bad\0value'), /line breaks/);
});

test('redactSecret: replaces every occurrence without touching surrounding text', () => {
  const secret = 'cookie-value-123';
  assert.equal(
    redactSecret(`failed with ${secret}; retry ${secret} later`, secret),
    'failed with <redacted>; retry <redacted> later',
  );
  assert.equal(redactSecret('no secret here', secret), 'no secret here');
  assert.equal(redactSecret('no secret here', undefined), 'no secret here');
});
