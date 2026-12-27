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
import { attributeProvider, parseAgyRecord, parseClaudeRecord, UsageTracker, collectAgyConversationAccounts } from '../src/scraper/usage/local-usage.js';
import {
  formatPulseView,
  isValidPulseView,
  PULSE_BUCKET_MS,
  PULSE_BUCKETS,
  PULSE_DOMAIN_MS,
  pulseFrame,
  pulseKeyOf,
} from '../src/lib/pulse.js';
import {
  applyPulseSettingsPatch,
  cleanAlias,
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
  assert.equal(formatPulseView(5400), '90 min');
  assert.equal(isValidPulseView(900), true);
  assert.equal(isValidPulseView(1234), true);
  assert.equal(isValidPulseView(299), false);
  assert.equal(isValidPulseView(86_401), false);
  assert.equal(isValidPulseView(900.5), false);
});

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

test('account aliases: trimmed, cleared by null or blank, never on the prototype', () => {
  const s = defaultPulseSettings();
  const a = applyPulseSettingsPatch(s, {
    account_aliases: { gemini: { 'you@example.com': '  Work ', 'second@example.com': 'Personal' } },
  });
  assert.deepEqual(a.account_aliases, { gemini: { 'you@example.com': 'Work', 'second@example.com': 'Personal' } });
  const b = applyPulseSettingsPatch(a, { account_aliases: { gemini: { 'you@example.com': null, 'second@example.com': ' ' } } });
  assert.deepEqual(b.account_aliases, {});
  const c = applyPulseSettingsPatch(s, { account_aliases: { __proto__: { x: 'y' } } as never });
  assert.equal(({} as Record<string, unknown>).x, undefined);
  assert.deepEqual(c.account_aliases, {});
  assert.equal(cleanAlias('a\u0007b'), 'ab');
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


// -----------------------------------------------------------------------------
// Scraper foundation: strict parsers, Retry-After, httpJsonMeta, info/reset buckets
// -----------------------------------------------------------------------------
import * as scraperBase from '../src/scraper/providers/base.js';

test('strictNumber: finite numbers and non-blank numeric strings only', () => {
  assert.equal(scraperBase.strictNumber(0), 0);
  assert.equal(scraperBase.strictNumber('46.4'), 46.4);
  assert.equal(scraperBase.strictNumber(' 0 '), 0);
  assert.equal(scraperBase.strictNumber(''), undefined);
  assert.equal(scraperBase.strictNumber('   '), undefined);
  assert.equal(scraperBase.strictNumber(null), undefined);
  assert.equal(scraperBase.strictNumber(true), undefined);
  assert.equal(scraperBase.strictNumber('abc'), undefined);
  assert.equal(scraperBase.strictNumber(Number.NaN), undefined);
  assert.equal(scraperBase.strictNumber(Infinity), undefined);
});

test('timestampMsFrom: epoch seconds, epoch ms, ISO, and implausible values', () => {
  assert.equal(scraperBase.timestampMsFrom('1788220800'), 1788220800000);
  assert.equal(scraperBase.timestampMsFrom(1788220800000), 1788220800000);
  assert.equal(
    scraperBase.timestampMsFrom('2026-09-01T00:00:00.000Z'),
    Date.parse('2026-09-01T00:00:00.000Z'),
  );
  assert.equal(scraperBase.timestampMsFrom(0), undefined);
  assert.equal(scraperBase.timestampMsFrom('0'), undefined);
  assert.equal(scraperBase.timestampMsFrom('not-a-date'), undefined);
  assert.equal(scraperBase.timestampMsFrom(null), undefined);
});

test('parseRetryAfter: integer seconds and HTTP dates relative to nowMs', () => {
  const nowMs = Date.UTC(2026, 0, 1, 0, 0, 0);
  assert.equal(scraperBase.parseRetryAfter('17', nowMs), 17);
  assert.equal(scraperBase.parseRetryAfter(' 0 ', nowMs), 0);
  assert.equal(
    scraperBase.parseRetryAfter(new Date(nowMs + 5000).toUTCString(), nowMs),
    5,
  );
  assert.equal(scraperBase.parseRetryAfter('garbage', nowMs), undefined);
  assert.equal(scraperBase.parseRetryAfter(null, nowMs), undefined);
});

test('httpJsonMeta: single attempt, manual redirect default, Retry-After on HttpError, no body echo on bad JSON', async () => {
  const originalFetch = globalThis.fetch;
  try {
    let calls = 0;
    let seenRedirect: RequestInit['redirect'];
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      calls += 1;
      seenRedirect = init?.redirect;
      return new Response('{"ok":true}', {
        status: 200,
        headers: { 'Content-Type': 'application/json', 'X-Test': 'yes' },
      });
    }) as typeof fetch;
    const ok = await scraperBase.httpJsonMeta<{ ok: boolean }>('https://example.invalid/v1/billing');
    assert.deepEqual(ok.data, { ok: true });
    assert.equal(ok.status, 200);
    assert.equal(ok.headers.get('x-test'), 'yes');
    assert.equal(seenRedirect, 'manual');
    assert.equal(calls, 1);

    globalThis.fetch = (async () => {
      calls += 1;
      return new Response('{"error":"slow down"}', {
        status: 429,
        headers: { 'Retry-After': '17' },
      });
    }) as typeof fetch;
    await assert.rejects(
      scraperBase.httpJsonMeta('https://example.invalid/v1/billing'),
      (err: unknown) => {
        assert.ok(err instanceof scraperBase.HttpError);
        assert.equal(err.status, 429);
        assert.equal(err.retryAfterSeconds, 17);
        return true;
      },
    );
    assert.equal(calls, 2, '429 must not be auto-retried by httpJsonMeta');

    globalThis.fetch = (async () =>
      new Response('not-json-secret-xyz', { status: 200 })) as typeof fetch;
    await assert.rejects(
      scraperBase.httpJsonMeta('https://example.invalid/v1/billing'),
      (err: unknown) => {
        assert.ok(err instanceof Error);
        assert.ok(!err.message.includes('secret-xyz'), 'parse error leaked body text');
        assert.match(err.message, /invalid JSON response/);
        return true;
      },
    );
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('infoBucket and planWindowBucket build schema-shaped buckets with optional flags', () => {
  const info = scraperBase.infoBucket({
    provider: 'perplexity',
    model_id: 'perplexity-pro',
    display_name: 'Perplexity · Pro Search',
    window_label: 'Pro Search',
    balance_count: 600,
    balance_unit_label: 'queries',
    notes: 'rolling count',
  });
  assert.equal(info.info_only, true);
  assert.equal(info.tier_type, 'metered');
  assert.equal(info.capacity.used_pct, 0);
  assert.equal(info.capacity.reset_in_seconds, 0);
  assert.equal(info.capacity.balance_count, 600);
  assert.equal(info.capacity.balance_unit_label, 'queries');

  const w = scraperBase.planWindowBucket({
    provider: 'trae',
    model_id: 'trae-usage',
    display_name: 'Trae · Plan credits',
    window_label: 'Plan credits',
    tier_type: 'periodic_fixed',
    used_pct: 20,
    reset_in_seconds: 0,
    reset_unknown: true,
  });
  assert.equal(w.capacity.reset_unknown, true);
  assert.equal(w.info_only, undefined);
});

// -----------------------------------------------------------------------------
// info_only routing, status, summary predicates, and alert exclusions
// -----------------------------------------------------------------------------
import * as statusLib from '../src/lib/status.js';
import { isUsableMeteredRow, isHighRow, isCriticalRow } from '../src/lib/summary.js';

function makeInfoRow() {
  return enrichBucket(
    scraperBase.infoBucket({
      provider: 'perplexity',
      model_id: 'perplexity-pro',
      display_name: 'Perplexity · Pro Search',
      window_label: 'Pro Search',
      balance_count: 600,
      balance_unit_label: 'queries',
    }),
  );
}

test('info_only: bucket status is info and info rows are never plan rows', () => {
  const info = makeInfoRow();
  assert.equal(bucketStatus(info), 'info');
  assert.equal(statusLib.bucketStatusLabel('info'), 'INFO');
  assert.equal(isPlanRow(info), false);
  assert.equal(info.routing_priority, PRIORITY.INFO_ONLY);
  assert.equal(info.waste_risk, 'NONE');
});

test('info_only: never next pick, never backup, never summary metered/critical/high', () => {
  const info = makeInfoRow();
  assert.equal(nextPickEligible(() => undefined, [info])(info), false);
  assert.equal(pickTopRecommendation([info], () => true), undefined);
  assert.equal(pickTopRecommendation([info]), undefined);
  const cashInfo = { ...info, capacity: { ...info.capacity, balance_usd: 50, backup_enabled: true } };
  assert.equal(usableBackup(cashInfo), false);
  const hotInfo = { ...info, capacity: { ...info.capacity, used_pct: 100 } };
  assert.equal(isUsableMeteredRow(hotInfo), false);
  assert.equal(isCriticalRow({ ...hotInfo, waste_risk: 'CRITICAL' }), false);
  assert.equal(isHighRow({ ...hotInfo, waste_risk: 'HIGH' }), false);
});

test('info_only: providerAvailability is info when only info rows exist, ignores info in plan math', () => {
  const info = makeInfoRow();
  assert.equal(providerAvailability(undefined, [info]), 'info');
  assert.equal(providerAvailability(undefined, [{ ...info, unavailable: true }]), 'unavailable');

  const weekSpec = { windows: [{ id: 'x-weekly', kind: 'weekly' }] };
  const weekFull = enrichBucket(
    scraperBase.planWindowBucket({
      provider: 'x',
      model_id: 'x-weekly',
      display_name: 'X · Weekly',
      window_label: 'Weekly',
      tier_type: 'periodic_fixed',
      used_pct: 100,
      reset_in_seconds: 86400 * 6,
      limit_window_hours: 168,
    }),
  );
  assert.equal(accountHasHeadroom(weekSpec, [weekFull, info]), false);
  const gated = gateBlockedPlanWindows([weekFull, info], () => weekSpec);
  const keptInfo = gated.find((b) => b.model_id === 'perplexity-pro');
  assert.ok(keptInfo);
  assert.equal(keptInfo.routing_priority, PRIORITY.INFO_ONLY, 'gate must not cooldown info rows');

  const weekWithRoom = enrichBucket(
    scraperBase.planWindowBucket({
      provider: 'x',
      model_id: 'x-weekly',
      display_name: 'X · Weekly',
      window_label: 'Weekly',
      tier_type: 'periodic_fixed',
      used_pct: 50,
      reset_in_seconds: 86400 * 3,
      limit_window_hours: 168,
    }),
  );
  assert.equal(accountHasHeadroom(weekSpec, [weekWithRoom, info]), true);
});

test('info_only: never fires threshold alerts even above threshold (both metered storage and plan tier types)', () => {
  const info = makeInfoRow();
  const settings = {
    enabled: true,
    used_pct_threshold: 90,
    notify_unavailable: true,
    toast: true,
    cards: {},
  };
  const alertArgs = {
    settings,
    unavailableProviders: new Set<string>(),
    isShown: () => true,
    specFor: () => undefined,
  };
  const over = { ...info, capacity: { ...info.capacity, used_pct: 100 } };
  assert.deepEqual(computeActiveAlerts({ buckets: [over], ...alertArgs }), []);
  // Exercise the info_only guard directly with a non-metered tier too (at RED
  // the metered tier guard alone skips `over`, so only this variant fails).
  const planTierOver = { ...over, tier_type: 'periodic_fixed' as const };
  assert.deepEqual(computeActiveAlerts({ buckets: [planTierOver], ...alertArgs }), []);
});

// -----------------------------------------------------------------------------
// info_only rendering: status chip meta, hover text, and plain-text report
// -----------------------------------------------------------------------------
import { statusMeta } from '../src/ui/lib/meta.js';
import { describeWindow, fallbackSpec } from '../src/ui/lib/specs.js';
import { renderQuotaText } from '../src/server/text-render.js';

test('info_only UI meta and describeWindow label informational rows neutrally', () => {
  const m = statusMeta('info');
  assert.equal(m.label, 'INFO');
  assert.match(m.chip, /zinc-500/);
  const info = makeInfoRow();
  assert.equal(
    describeWindow(fallbackSpec('perplexity'), info),
    'Informational status — not quota capacity and not used for routing.',
  );
});

test('info_only text report renders INFO and count label without percent bar', () => {
  // 'perplexity' is a hidden template (shown:false) and filtered out of summaries;
  // use the shipped shown 'anthropic' card so the row is in visibleBuckets.
  const info = {
    ...makeInfoRow(),
    provider: 'anthropic',
    model_id: 'info-test-row',
    display_name: 'Anthropic · Info Probe',
    window_label: 'Info Probe',
  };
  const text = renderQuotaText({
    schema_version: 1,
    generated_at: new Date().toISOString(),
    source: 'mock',
    buckets: [info],
  });
  const rowLine = text.split('\n').find((l) => l.includes('Info Probe')) ?? '';
  assert.ok(rowLine.length > 0, 'expected an info row line in text report');
  assert.match(rowLine, /INFO/);
  assert.ok(rowLine.includes('600 queries'), `expected count label in: ${rowLine}`);
  assert.ok(!rowLine.includes('%'), `info row rendered a percentage: ${rowLine}`);
});

// -----------------------------------------------------------------------------
// capacity.reset_unknown: classifier neutrality and shared reset label
// -----------------------------------------------------------------------------
import * as timeLib from '../src/lib/time.js';

test('reset_unknown: classifyRisk and enrichBucket never score CRITICAL from zero reset seconds', () => {
  const unknown = classifyRisk(20, 0, 'periodic_fixed', true);
  assert.deepEqual(unknown, { waste_risk: 'NONE', routing_priority: 50, waste_score: 0 });
  const known = classifyRisk(20, 0, 'periodic_fixed');
  assert.equal(known.waste_risk, 'CRITICAL', '3-arg behavior must stay unchanged');

  const row = enrichBucket(
    scraperBase.planWindowBucket({
      provider: 'trae',
      model_id: 'trae-usage',
      display_name: 'Trae · Plan credits',
      window_label: 'Plan credits',
      tier_type: 'periodic_fixed',
      used_pct: 20,
      reset_in_seconds: 0,
      reset_unknown: true,
    }),
  );
  assert.equal(row.waste_risk, 'NONE');
  assert.equal(row.routing_priority, PRIORITY.UNKNOWN_RESET);
  assert.equal(row.routing_priority, 50);
  assert.equal(accountHasHeadroom(undefined, [row]), true);
  assert.equal(nextPickEligible(() => undefined, [row])(row), true);
});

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
import * as cursorMod from '../src/scraper/providers/cursor.js';
import { CardSpecSchema } from '../src/cards/spec.js';
import { reconcileCardWindows } from '../src/scraper/cards.js';
import { finalizeBuckets, SCRAPERS } from '../src/scraper/collect.js';
import type { LoadedCard } from '../src/cards/registry.js';
import type { QuotaRenewal } from '../src/types/quota.js';

interface CursorCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function cursorTestCard(): LoadedCard {
  const raw = JSON.parse(
    cursorFs.readFileSync(new URL('../config/cards/cursor.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/cursor.json',
  };
}

function cursorMakeJwt(expSec: number, sub = 'user_1|abc'): string {
  const header = Buffer.from(JSON.stringify({ alg: 'none', typ: 'JWT' })).toString('base64url');
  const body = Buffer.from(JSON.stringify({ exp: expSec, sub })).toString('base64url');
  return `${header}.${body}.sig`;
}

function cursorMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: CursorCallRecord[] } {
  const calls: CursorCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

test('cursor: card spec declares four optional windows and ships hidden', () => {
  const card = cursorTestCard();
  assert.equal(card.id, 'cursor');
  assert.equal(card.shown, false);
  assert.equal(card.palette, 'emerald');
  assert.equal(card.url, 'https://cursor.com/dashboard/api');
  assert.deepEqual(card.aliases, ['cursor', 'cursor pro', 'anysphere']);
  assert.doesNotMatch(card.notes ?? '', /console-only/i);
  assert.deepEqual(
    card.windows.map((w) => ({
      id: w.id,
      label: w.label,
      kind: w.kind,
      tier: w.tier,
      hours: w.hours,
      optional: w.optional,
      display: w.display,
    })),
    [
      { id: 'cursor-models-monthly', label: 'Cursor Models', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'cursor-api-monthly', label: 'Other Models', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'cursor-unified-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, optional: true, display: 'percent' },
      { id: 'cursor-credits', label: 'Prepaid credits', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );
});

test('cursor: legacy two pools map percent units, reset, renewal, and headroom', () => {
  const nowMs = 1771000000000;
  const card = cursorTestCard();
  const specFor = (p: string) => (p === 'cursor' ? card : undefined);
  const renewal: QuotaRenewal = {
    at: new Date(1771077734000).toISOString(),
    cycle: 'monthly',
    source: 'provider_api',
  };
  const period = {
    billingCycleStart: '1768399334000',
    billingCycleEnd: '1771077734000',
    planUsage: { autoPercentUsed: 12.5, apiPercentUsed: 37.5, totalPercentUsed: 25 },
  };
  const rows = cursorMod.parseCursorPeriodUsage(period, nowMs, { unified: false, renewal });
  assert.equal(rows.length, 2);
  assert.deepEqual(rows.map((r) => r.model_id), ['cursor-models-monthly', 'cursor-api-monthly']);
  assert.equal(rows[0].provider, 'cursor');
  assert.equal(rows[0].account, undefined);
  assert.equal(rows[0].capacity.used_pct, 12.5);
  assert.notEqual(rows[0].capacity.used_pct, 1250);
  assert.notEqual(rows[0].capacity.used_pct, 0.125);
  assert.equal(rows[1].capacity.used_pct, 37.5);
  assert.notEqual(rows[1].capacity.used_pct, 1250);
  assert.notEqual(rows[1].capacity.used_pct, 0.125);
  for (const row of rows) {
    assert.equal(row.tier_type, 'periodic_fixed');
    assert.equal(row.capacity.limit_window_hours, 744);
    assert.equal(Date.parse(row.capacity.resets_at ?? ''), 1771077734000);
    assert.equal(row.capacity.resets_at, new Date(1771077734000).toISOString());
    assert.equal(row.capacity.reset_in_seconds, Math.round((1771077734000 - nowMs) / 1000));
    assert.equal(row.capacity.reset_in_seconds, 77734);
    assert.equal(row.capacity.reset_unknown, undefined);
    assert.equal(row.unavailable, undefined);
  }
  assert.deepEqual(rows[0].renewal, renewal);
  assert.equal(rows[1].renewal, undefined);
  assert.equal(rows.some((r) => r.capacity.used_pct === 25), false, 'totalPercentUsed must not be a 3rd legacy bar');
  const enriched = finalizeBuckets(rows, specFor);
  assert.equal(accountHasHeadroom(card, enriched), true);

  const withoutOpts = cursorMod.parseCursorPeriodUsage(period, nowMs);
  assert.equal(withoutOpts.length, 2);
  assert.equal(withoutOpts[0].renewal, undefined);
});

test('cursor: same-kind monthly pools give headroom when one is exhausted and gate to 999', () => {
  const nowMs = 1771000000000;
  const card = cursorTestCard();
  const specFor = (p: string) => (p === 'cursor' ? card : undefined);

  for (const [autoPct, apiPct] of [[100, 40], [40, 100]] as const) {
    const raw = cursorMod.parseCursorPeriodUsage(
      {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: autoPct, apiPercentUsed: apiPct },
      },
      nowMs,
      { unified: false },
    );
    const gated = finalizeBuckets(raw, specFor);
    const autoRow = gated.find((b) => b.model_id === 'cursor-models-monthly')!;
    const apiRow = gated.find((b) => b.model_id === 'cursor-api-monthly')!;
    const exhausted = autoPct === 100 ? autoRow : apiRow;
    const usable = autoPct === 100 ? apiRow : autoRow;
    assert.equal(exhausted.routing_priority, 999);
    assert.equal(exhausted.waste_risk, 'NONE');
    assert.notEqual(usable.routing_priority, 999);
    assert.equal(accountHasHeadroom(card, gated), true, 'one pool per monthly kind suffices');
    const eligible = nextPickEligible(specFor, gated);
    assert.equal(eligible(usable), true);
    assert.equal(eligible(exhausted), false);
  }

  const bothFull = finalizeBuckets(
    cursorMod.parseCursorPeriodUsage(
      {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: 100, apiPercentUsed: 100 },
      },
      nowMs,
      { unified: false },
    ),
    specFor,
  );
  assert.equal(accountHasHeadroom(card, bothFull), false);
  assert.ok(bothFull.every((b) => b.routing_priority === 999));
});

test('cursor: missing period percentages return [] from pure parser', () => {
  const nowMs = 1771000000000;
  assert.deepEqual(
    cursorMod.parseCursorPeriodUsage(
      {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { limit: 40000 },
      },
      nowMs,
      { unified: false },
    ),
    [],
  );
  assert.deepEqual(cursorMod.parseCursorPeriodUsage({}, nowMs, { unified: false }), []);
  assert.deepEqual(cursorMod.parseCursorPeriodUsage(null, nowMs, { unified: false }), []);
  assert.deepEqual(
    cursorMod.parseCursorPeriodUsage({ planUsage: { limit: 40000 } }, nowMs, { unified: true }),
    [],
  );
  assert.deepEqual(
    cursorMod.parseCursorPeriodUsage(
      { planUsage: { autoPercentUsed: '' } },
      nowMs,
      { unified: false },
    ),
    [],
  );
});

test('cursor: unified weekly pool uses totalPercentUsed, weekly reset, and monthly renewal', () => {
  const nowMs = 1771000000000;
  const weeklyResetMs = 1771500000000;
  const renewal: QuotaRenewal = {
    at: new Date(1771077734000).toISOString(),
    cycle: 'monthly',
    plan: 'Pro+',
    source: 'provider_api',
  };
  const rows = cursorMod.parseCursorPeriodUsage(
    {
      billingCycleStart: '1768399334000',
      billingCycleEnd: '1771077734000',
      planUsage: { totalPercentUsed: 25, autoPercentUsed: 30, apiPercentUsed: 50 },
    },
    nowMs,
    { unified: true, weeklyResetMs, planName: 'Pro+', renewal },
  );
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'cursor-unified-weekly');
  assert.equal(row.window_label, 'Weekly');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 25);
  assert.equal(row.capacity.limit_window_hours, 168);
  assert.equal(row.capacity.resets_at, new Date(weeklyResetMs).toISOString());
  assert.equal(Date.parse(row.capacity.resets_at ?? ''), weeklyResetMs);
  assert.equal(row.capacity.reset_in_seconds, 500000);
  assert.equal(row.renewal?.at, new Date(1771077734000).toISOString());
  assert.equal(row.renewal?.cycle, 'monthly');
  assert.equal(row.renewal?.plan, 'Pro+');
  assert.equal(row.renewal?.source, 'provider_api');

  const fallbackAuto = cursorMod.parseCursorPeriodUsage(
    { billingCycleEnd: '1771077734000', planUsage: { autoPercentUsed: 30 } },
    nowMs,
    { unified: true },
  );
  assert.equal(fallbackAuto.length, 1);
  assert.equal(fallbackAuto[0].capacity.used_pct, 30);
  assert.equal(fallbackAuto[0].capacity.reset_unknown, true);
  assert.equal(fallbackAuto[0].capacity.resets_at, undefined);
  assert.equal(fallbackAuto[0].renewal, undefined);
});

test('cursor: usage-summary Enterprise cents map 71/10000 to 0.7 and never fabricate legacy 0%', () => {
  const sNow = Date.parse('2026-02-10T00:00:00.000Z');
  assert.equal(scraperBase.roundPct(71), 71);
  assert.equal(scraperBase.roundPct((71 / 10000) * 100), 0.7);

  const rows = cursorMod.parseCursorUsageSummary(
    {
      billingCycleStart: '2026-02-01T00:00:00.000Z',
      billingCycleEnd: '2026-03-03T00:00:00.000Z',
      individualUsage: { overall: { enabled: true, used: 71, limit: 10000, remaining: 9929 } },
    },
    sNow,
  );
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'cursor-models-monthly');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 0.7);
  assert.equal(row.capacity.limit_window_hours, 720);
  assert.equal(row.capacity.resets_at, '2026-03-03T00:00:00.000Z');
  assert.equal(
    row.capacity.reset_in_seconds,
    Math.max(0, Math.round((Date.parse('2026-03-03T00:00:00.000Z') - sNow) / 1000)),
  );
  assert.equal(row.capacity.limit_label, '$0.71 of $100.00');
  assert.equal(row.renewal?.at, '2026-03-03T00:00:00.000Z');
  assert.equal(row.renewal?.cycle, 'monthly');
  assert.equal(row.renewal?.source, 'provider_api');

  const pooled = cursorMod.parseCursorUsageSummary(
    {
      individualUsage: { overall: { enabled: false, used: 9999, limit: 10000 } },
      teamUsage: { pooled: { used: 2500, limit: 10000 } },
    },
    sNow,
  );
  assert.equal(pooled.length, 1);
  assert.equal(pooled[0].capacity.used_pct, 25);

  assert.deepEqual(cursorMod.parseCursorUsageSummary({ maxRequestUsage: null }, sNow), []);
  assert.deepEqual(
    cursorMod.parseCursorUsageSummary(
      { billingCycleEnd: '2026-03-03T00:00:00.000Z', maxRequestUsage: null },
      sNow,
    ),
    [],
  );
  assert.deepEqual(
    cursorMod.parseCursorUsageSummary(
      { individualUsage: { overall: { enabled: true, used: 71 } } },
      sNow,
    ),
    [],
  );
  assert.deepEqual(
    cursorMod.parseCursorUsageSummary(
      { individualUsage: { overall: { enabled: true, used: 0, limit: 0 } } },
      sNow,
    ),
    [],
  );
  assert.deepEqual(cursorMod.parseCursorUsageSummary(null, sNow), []);
});

test('cursor: full scraper with missing period and summary fields yields lone cursor-usage placeholder', async () => {
  const nowMs = 1771000000000;
  const apiKey = 'crsr_fake_missing_pct_123';
  const jwt = cursorMakeJwt(Math.floor(nowMs / 1000) + 3600);
  const { fetchJson, calls } = cursorMakeFetch((url) => {
    if (url === 'https://api2.cursor.sh/auth/exchange_user_api_key') {
      return { accessToken: jwt, refreshToken: 'refresh-should-be-ignored' };
    }
    if (url === 'https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage') {
      return {
        billingCycleEnd: '1771077734000',
        planUsage: { limit: 40000 },
      };
    }
    if (url === 'https://api2.cursor.sh/aiserver.v1.DashboardService/GetPlanInfo') {
      return { planInfo: { isMerged: false } };
    }
    if (url === 'https://api2.cursor.sh/aiserver.v1.DashboardService/GetComplatCreditBalance') {
      return {};
    }
    if (url === 'https://cursor.com/api/usage-summary') {
      return {};
    }
    throw new Error(`unexpected url ${url}`);
  });
  const result = await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(result.length, 1);
  assert.equal(result[0].model_id, 'cursor-usage');
  assert.equal(result[0].provider, 'cursor');
  assert.equal(result[0].unavailable, true);
  assert.equal(result[0].tier_type, 'periodic_fixed');
  assert.ok(typeof result[0].unavailable_reason === 'string' && result[0].unavailable_reason.length > 0);

  const serialized = JSON.stringify(result);
  assert.ok(!serialized.includes(apiKey), 'unavailable output leaked API key');
  assert.ok(!serialized.includes(jwt), 'unavailable output leaked JWT');

  const summaryCalls = calls.filter((c) => c.url === 'https://cursor.com/api/usage-summary');
  assert.equal(summaryCalls.length, 1, 'wrapper must attempt usage-summary fallback');
  const summaryInit = summaryCalls[0].init ?? {};
  assert.equal(summaryInit.method, 'GET');
  assert.equal(summaryInit.redirect, 'manual');
  const summaryHeaders = (summaryInit.headers ?? {}) as Record<string, string>;
  assert.deepEqual(Object.keys(summaryHeaders).sort(), ['Accept', 'Cookie']);
  assert.ok(summaryHeaders['Cookie'].startsWith('WorkosCursorSessionToken='));
  assert.equal(
    decodeURIComponent(summaryHeaders['Cookie'].slice('WorkosCursorSessionToken='.length)),
    `abc::${jwt}`,
  );

  const reconciled = reconcileCardWindows(cursorTestCard(), result);
  assert.deepEqual(reconciled, result);
  assert.equal(reconciled.length, 1);
});

test('cursor: prepaid credits from complat emit funded metered row and omit zero credits', async () => {
  const nowMs = 1771000000000;
  const periodFixture = {
    billingCycleStart: '1768399334000',
    billingCycleEnd: '1771077734000',
    planUsage: { autoPercentUsed: 12.5, apiPercentUsed: 37.5 },
  };

  for (const scenario of [
    { label: 'positive', data: { usdRemainingCents: 2500 }, expectedUsd: 25 as number | undefined },
    { label: 'zero', data: { usdRemainingCents: 0 }, expectedUsd: undefined },
    { label: 'absent', data: {}, expectedUsd: undefined },
  ]) {
    const { fetchJson } = cursorMakeFetch((url) => {
      if (url.endsWith('/auth/exchange_user_api_key')) {
        return { accessToken: cursorMakeJwt(Math.floor(nowMs / 1000) + 3600) };
      }
      if (url.endsWith('GetCurrentPeriodUsage')) return periodFixture;
      if (url.endsWith('GetPlanInfo')) return {};
      if (url.endsWith('GetComplatCreditBalance')) return scenario.data;
      throw new Error(`unexpected url ${url}`);
    });
    const rows = await cursorMod.scrapeCursor({
      fetchJson,
      env: { CURSOR_API_KEY: 'crsr_fake_credits_key' },
      nowMs: () => nowMs,
      caches: cursorMod.createCursorCaches(),
    });
    assert.ok(rows.every((r) => !r.unavailable), `${scenario.label} dropped plan rows`);
    const creditRows = rows.filter((r) => r.model_id === 'cursor-credits');
    if (scenario.expectedUsd !== undefined) {
      assert.equal(creditRows.length, 1);
      const credit = creditRows[0];
      assert.equal(credit.tier_type, 'metered');
      assert.equal(credit.capacity.balance_usd, 25);
      assert.equal(credit.capacity.balance_usd, scenario.expectedUsd);
      assert.equal(credit.capacity.backup_enabled, true);
      assert.equal(credit.capacity.reset_in_seconds, 0);
      assert.equal(credit.capacity.resets_at, undefined);
      assert.equal(credit.renewal, undefined);
      assert.equal(usableBackup(enrichBucket(credit)), true);
    } else {
      assert.equal(creditRows.length, 0, `${scenario.label} must omit $0 optional credits row`);
      assert.equal(rows.length, 2);
    }
  }

  const failing = cursorMakeFetch((url) => {
    if (url.endsWith('/auth/exchange_user_api_key')) {
      return { accessToken: cursorMakeJwt(Math.floor(nowMs / 1000) + 3600) };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) return periodFixture;
    if (url.endsWith('GetComplatCreditBalance')) {
      throw new scraperBase.HttpError(500, url, 'server error');
    }
    return {};
  });
  const rows = await cursorMod.scrapeCursor({
    fetchJson: failing.fetchJson,
    env: { CURSOR_API_KEY: 'crsr_fake_credits_key' },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(rows.length, 2, 'complat failure is best-effort and never drops plan rows');
});

test('cursor: exchange JWT cache, quota cache, auth headers, and team id', async () => {
  const t0 = 1768400000000;
  const apiKey = 'crsr_fake_key_123';
  const jwt1 = cursorMakeJwt(Math.floor(t0 / 1000) + 3600);
  let now = t0;
  let exchangeCalls = 0;
  const respond = (url: string) => {
    if (url === 'https://api2.cursor.sh/auth/exchange_user_api_key') {
      exchangeCalls += 1;
      return { accessToken: jwt1, refreshToken: 'rt-never-used' };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) {
      return {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: 12.5, apiPercentUsed: 37.5 },
      };
    }
    if (url.endsWith('GetPlanInfo')) return { planInfo: { planName: 'Pro+', isMerged: false } };
    if (url.endsWith('GetComplatCreditBalance')) return {};
    throw new Error(`unexpected url ${url}`);
  };
  const { fetchJson, calls } = cursorMakeFetch(respond);
  const caches = cursorMod.createCursorCaches();
  assert.equal(cursorMod.CURSOR_QUOTA_CACHE_TTL_MS, 120_000);

  const first = await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(first.length, 2);
  assert.equal(exchangeCalls, 1);
  assert.equal(calls.length, 4, '1 exchange + 3 RPCs (period, plan info, credits)');

  const exchangeCall = calls[0];
  const exHeaders = (exchangeCall.init?.headers ?? {}) as Record<string, string>;
  assert.equal(exchangeCall.url, 'https://api2.cursor.sh/auth/exchange_user_api_key');
  assert.equal(exchangeCall.init?.method, 'POST');
  assert.equal(exchangeCall.init?.body, '{}');
  assert.equal(exchangeCall.init?.redirect, 'manual');
  assert.equal(exchangeCall.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.deepEqual(Object.keys(exHeaders).sort(), ['Authorization', 'Content-Type']);
  assert.equal(exHeaders['Authorization'], `Bearer ${apiKey}`);
  assert.equal(exHeaders['Content-Type'], 'application/json');

  for (const rpc of calls.slice(1)) {
    const h = (rpc.init?.headers ?? {}) as Record<string, string>;
    assert.equal(rpc.init?.method, 'POST');
    assert.equal(rpc.init?.body, '{}');
    assert.equal(rpc.init?.redirect, 'manual');
    assert.equal(h['Authorization'], `Bearer ${jwt1}`);
    assert.equal(h['Content-Type'], 'application/json');
    assert.equal(h['Connect-Protocol-Version'], '1');
    assert.equal(h['x-cursor-team-id'], undefined);
    assert.ok(!h['Authorization'].includes(apiKey), 'raw crsr_ key sent on RPC');
    assert.ok(!Object.keys(h).some((k) => k.toLowerCase().startsWith('x-cursor-client-')));
  }

  await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(calls.length, 4, 'immediate repeat within 120s quota cache issues zero fetches');

  now = t0 + 121_000;
  const afterQuotaTtl = await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(afterQuotaTtl.length, 2);
  assert.equal(exchangeCalls, 1, 'JWT still fresh after 121s — no re-exchange');
  assert.equal(calls.length, 7, 'quota cache expiry re-fetches the 3 RPCs only');

  now = t0 + 3_301_000; // 299s before JWT exp -> inside the 5-minute refresh margin
  await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(exchangeCalls, 2, 're-exchanges when exp - now < 5 min');

  const teamMock = cursorMakeFetch(respond);
  await cursorMod.scrapeCursor({
    fetchJson: teamMock.fetchJson,
    env: { CURSOR_API_KEY: apiKey, CURSOR_TEAM_ID: 'team-42' },
    nowMs: () => t0,
    caches: cursorMod.createCursorCaches(),
  });
  const teamEx = teamMock.calls.find((c) => c.url.endsWith('exchange_user_api_key'))!;
  const teamExHeaders = (teamEx.init?.headers ?? {}) as Record<string, string>;
  assert.equal(teamExHeaders['x-cursor-team-id'], undefined);
  assert.deepEqual(Object.keys(teamExHeaders).sort(), ['Authorization', 'Content-Type']);
  for (const rpc of teamMock.calls.filter((c) => c.url.includes('DashboardService'))) {
    const h = (rpc.init?.headers ?? {}) as Record<string, string>;
    assert.equal(h['x-cursor-team-id'], 'team-42');
  }
});

test('cursor: re-exchanges once on RPC 401, retries once, and never sends raw API key as bearer', async () => {
  const nowMs = 1768400000000;
  const apiKey = 'crsr_fake_401_key';
  const jwt1 = cursorMakeJwt(Math.floor(nowMs / 1000) + 3600);
  const jwt2 = cursorMakeJwt(Math.floor(nowMs / 1000) + 7200);

  let exOnce = 0;
  let periodOnce = 0;
  const onceBearers: Array<string | undefined> = [];
  const onceMock = cursorMakeFetch((url, init) => {
    if (url.endsWith('/auth/exchange_user_api_key')) {
      exOnce += 1;
      return { accessToken: exOnce === 1 ? jwt1 : jwt2 };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) {
      periodOnce += 1;
      const h = (init?.headers ?? {}) as Record<string, string>;
      onceBearers.push(h['Authorization']);
      if (periodOnce === 1) throw new scraperBase.HttpError(401, url, 'unauthorized');
      return {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: 5, apiPercentUsed: 6 },
      };
    }
    return {};
  });
  const onceResult = await cursorMod.scrapeCursor({
    fetchJson: onceMock.fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(onceResult.length, 2);
  assert.ok(onceResult.every((r) => !r.unavailable));
  assert.equal(exOnce, 2);
  assert.equal(periodOnce, 2);
  assert.deepEqual(onceBearers, [`Bearer ${jwt1}`, `Bearer ${jwt2}`]);
  assert.ok(!JSON.stringify(onceResult).includes(apiKey));

  let exAlways = 0;
  let periodAlways = 0;
  const alwaysMock = cursorMakeFetch((url) => {
    if (url.endsWith('/auth/exchange_user_api_key')) {
      exAlways += 1;
      return { accessToken: exAlways === 1 ? jwt1 : jwt2 };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) {
      periodAlways += 1;
      throw new scraperBase.HttpError(401, url, 'unauthorized');
    }
    return {};
  });
  const alwaysResult = await cursorMod.scrapeCursor({
    fetchJson: alwaysMock.fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(alwaysResult.length, 1);
  assert.equal(alwaysResult[0].model_id, 'cursor-usage');
  assert.equal(alwaysResult[0].unavailable, true);
  assert.equal(exAlways, 2, 'initial exchange + one forced re-exchange, never a loop');
  assert.equal(periodAlways, 2, 'initial RPC + one retry, never a loop');
  assert.ok(!JSON.stringify(alwaysResult).includes(apiKey));
  assert.ok(!JSON.stringify(alwaysResult).includes(jwt1));
  assert.ok(!JSON.stringify(alwaysResult).includes(jwt2));
});

test('cursor: explicit CURSOR_API_KEY failure never falls back to CURSOR_COOKIE and redacts secrets', async () => {
  const apiKey = 'crsr_fail_key_999';
  const cookie = 'cookie-secret-abc123';
  const failing = cursorMakeFetch(() => {
    throw new Error(
      `reject ${apiKey} ${cookie} sessionKey=sess-secret-777 Bearer bearer-secret-xyz Cookie: sid=topsecret`,
    );
  });
  const result = await cursorMod.scrapeCursor({
    fetchJson: failing.fetchJson,
    env: { CURSOR_API_KEY: apiKey, CURSOR_COOKIE: cookie },
    nowMs: () => 1768400000000,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(result.length, 1);
  assert.equal(result[0].model_id, 'cursor-usage');
  assert.equal(result[0].unavailable, true);
  assert.equal(failing.calls.length, 1, 'only exchange attempted — never cookie or RPC calls');
  assert.equal(failing.calls[0].url, 'https://api2.cursor.sh/auth/exchange_user_api_key');
  const reason = result[0].unavailable_reason ?? '';
  assert.ok(!reason.includes(apiKey), 'API key leaked into unavailable_reason');
  assert.ok(!reason.includes(cookie), 'cookie leaked into unavailable_reason');
  assert.ok(!reason.includes('sess-secret-777'), 'sessionKey value leaked');
  assert.ok(!reason.includes('bearer-secret-xyz'), 'generic Bearer token leaked');
  assert.ok(!reason.includes('topsecret'), 'Cookie header value leaked');
  assert.ok(reason.includes('<redacted>'), 'secret substring was not redacted');
  const serialized = JSON.stringify(result);
  assert.ok(!serialized.includes(apiKey));
  assert.ok(!serialized.includes(cookie));
  assert.ok(!serialized.includes('sess-secret-777'));
  assert.ok(!serialized.includes('bearer-secret-xyz'));
  assert.ok(!serialized.includes('topsecret'));

  const forbidden = cursorMakeFetch((url) => {
    throw new scraperBase.HttpError(403, url, `forbidden body ${apiKey}`);
  });
  const res403 = await cursorMod.scrapeCursor({
    fetchJson: forbidden.fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => 1768400000000,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(res403[0].unavailable, true);
  assert.ok(res403[0].unavailable_reason?.includes('403'));
  assert.ok(!JSON.stringify(res403).includes(apiKey), '403 HttpError body leaked key');
});

test('cursor: CURSOR_COOKIE path when CURSOR_API_KEY absent calls usage-summary with cookie header only', async () => {
  const summaryFixture = {
    billingCycleEnd: '2026-03-03T00:00:00.000Z',
    individualUsage: { overall: { enabled: true, used: 71, limit: 10000, remaining: 9929 } },
  };
  const rawCookies = [
    'user::tok123',
    'WorkosCursorSessionToken=user%3A%3Atok123',
    'foo=1; WorkosCursorSessionToken=user%3A%3Atok123; bar=2',
  ];
  for (const rawCookie of rawCookies) {
    const { fetchJson, calls } = cursorMakeFetch((url) => {
      if (url === 'https://cursor.com/api/usage-summary') return summaryFixture;
      throw new Error(`cookie path must not call ${url}`);
    });
    const result = await cursorMod.scrapeCursor({
      fetchJson,
      env: { CURSOR_COOKIE: rawCookie },
      nowMs: () => Date.parse('2026-02-10T00:00:00.000Z'),
      caches: cursorMod.createCursorCaches(),
    });
    assert.equal(calls.length, 1, 'cookie path makes exactly one usage-summary GET');
    assert.equal(calls[0].url, 'https://cursor.com/api/usage-summary');
    assert.equal(calls[0].init?.method, 'GET');
    assert.equal(calls[0].init?.redirect, 'manual');
    const headers = (calls[0].init?.headers ?? {}) as Record<string, string>;
    assert.deepEqual(Object.keys(headers).sort(), ['Accept', 'Cookie']);
    assert.equal(headers['Cookie'], 'WorkosCursorSessionToken=user%3A%3Atok123');
    assert.equal(headers['Authorization'], undefined);
    assert.equal(result.length, 1);
    assert.equal(result[0].model_id, 'cursor-models-monthly');
    assert.equal(result[0].capacity.used_pct, 0.7);
  }

  const noCred = cursorMakeFetch(() => {
    throw new Error('no fetch allowed without credentials');
  });
  const emptyResult = await cursorMod.scrapeCursor({
    fetchJson: noCred.fetchJson,
    env: {},
    nowMs: () => 1768400000000,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(emptyResult.length, 1);
  assert.equal(emptyResult[0].model_id, 'cursor-usage');
  assert.equal(emptyResult[0].unavailable, true);
  assert.equal(noCred.calls.length, 0, 'missing credentials must not call transport');
});

test('cursor: 429 Retry-After and 3xx manual redirect surface unavailable without retry loops or secret leaks', async () => {
  const originalFetch = globalThis.fetch;
  const apiKey = 'crsr_secret_rate_429';
  try {
    let fetches429 = 0;
    const inits429: RequestInit[] = [];
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      fetches429 += 1;
      if (init) inits429.push(init);
      return new Response('{"message":"slow down"}', {
        status: 429,
        headers: { 'Content-Type': 'application/json', 'Retry-After': '30' },
      });
    }) as typeof fetch;

    const res429 = await cursorMod.scrapeCursor({
      env: { CURSOR_API_KEY: apiKey },
      nowMs: () => 1768400000000,
      caches: cursorMod.createCursorCaches(),
    });
    assert.equal(fetches429, 1, '429 must not be retried in a loop');
    assert.equal(res429.length, 1);
    assert.equal(res429[0].model_id, 'cursor-usage');
    assert.equal(res429[0].unavailable, true);
    assert.ok(res429[0].unavailable_reason?.includes('429'));
    assert.ok(res429[0].unavailable_reason?.includes('30'));
    assert.ok(!JSON.stringify(res429).includes(apiKey), 'key leaked on 429');
    assert.equal(inits429[0].redirect, 'manual');

    let fetches302 = 0;
    const urls302: string[] = [];
    globalThis.fetch = (async (url: unknown, init?: RequestInit) => {
      fetches302 += 1;
      urls302.push(String(url));
      assert.equal(init?.redirect, 'manual');
      return new Response('', {
        status: 302,
        headers: { location: 'https://evil.example.com/steal' },
      });
    }) as typeof fetch;

    const res302 = await cursorMod.scrapeCursor({
      env: { CURSOR_API_KEY: apiKey },
      nowMs: () => 1768400000000,
      caches: cursorMod.createCursorCaches(),
    });
    assert.equal(fetches302, 1, '302 must not follow Location');
    assert.deepEqual(urls302, ['https://api2.cursor.sh/auth/exchange_user_api_key']);
    assert.equal(res302.length, 1);
    assert.equal(res302[0].model_id, 'cursor-usage');
    assert.equal(res302[0].unavailable, true);
    assert.match(res302[0].unavailable_reason ?? '', /302|redirect/i);
    assert.ok(!JSON.stringify(res302).includes(apiKey), 'key leaked on 302');
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('cursor: reconcileCardWindows skips optional absences and keeps lone placeholder plus SCRAPERS registration', () => {
  const card = cursorTestCard();
  const partial = cursorMod.parseCursorPeriodUsage(
    {
      billingCycleStart: '1768399334000',
      billingCycleEnd: '1771077734000',
      planUsage: { apiPercentUsed: 40 },
    },
    1771000000000,
    { unified: false },
  );
  assert.equal(partial.length, 1);
  assert.equal(partial[0].model_id, 'cursor-api-monthly');
  const reconciledPartial = reconcileCardWindows(card, partial);
  assert.deepEqual(reconciledPartial, partial);
  assert.equal(reconciledPartial.length, 1);

  const placeholder = [
    scraperBase.unavailableBucket({
      model_id: 'cursor-usage',
      provider: 'cursor',
      display_name: 'Cursor',
      window_label: 'Usage',
      tier_type: 'periodic_fixed',
      reason: 'test placeholder',
    }),
  ];
  const reconciledPlaceholder = reconcileCardWindows(card, placeholder);
  assert.deepEqual(reconciledPlaceholder, placeholder);
  assert.equal(reconciledPlaceholder.length, 1);

  assert.equal(typeof SCRAPERS['cursor'], 'function');
  assert.equal(SCRAPERS['cursor'], cursorMod.scrapeCursor);
});

// -----------------------------------------------------------------------------
// WP-02 Windsurf: pure parsers, org paths, transport hygiene, card registration
// -----------------------------------------------------------------------------
import * as windsurfMod from '../src/scraper/providers/windsurf.js';

function windsurfNowMs(): number {
  return Date.parse('2026-09-14T00:00:00.000Z');
}

function windsurfProPayload(): Record<string, unknown> {
  return {
    daily_percentage: 2,
    weekly_percentage: 1,
    daily_reset_at: '2026-09-14T00:00:00-08:00',
    weekly_reset_at: '2026-09-20T00:00:00-08:00',
    hide_daily_quota: false,
    has_quota_allocation: true,
    is_quota_plan: true,
    overage_balance: 10,
  };
}

const windsurfKindSpec = {
  windows: [
    { id: 'windsurf-daily', label: 'Daily', kind: 'daily', hours: 24 },
    { id: 'windsurf-weekly', label: 'Weekly', kind: 'weekly', hours: 168 },
    { id: 'windsurf-monthly-credits', label: 'Monthly credits', kind: 'monthly' },
    { id: 'windsurf-overage', label: 'On-demand credits', kind: 'metered' },
  ],
};

test('windsurf: Pro Route A maps used percentages, offset resets, overage, and stacked headroom', () => {
  const nowMs = windsurfNowMs();
  const renewal: QuotaRenewal = {
    at: '2026-10-01T00:00:00.000Z',
    cycle: 'monthly',
    source: 'provider_api',
  };
  const rows = windsurfMod.parseWindsurfQuotaUsage(windsurfProPayload(), nowMs, renewal);
  assert.equal(rows.length, 3);
  assert.deepEqual(rows.map((r) => r.model_id), [
    'windsurf-daily',
    'windsurf-weekly',
    'windsurf-overage',
  ]);

  const daily = rows[0];
  const weekly = rows[1];
  const overage = rows[2];
  assert.equal(daily.provider, 'windsurf');
  assert.equal(daily.account, undefined);
  assert.equal(daily.tier_type, 'periodic_fixed');
  assert.equal(daily.capacity.used_pct, 2);
  assert.notEqual(daily.capacity.used_pct, 98);
  assert.equal(daily.capacity.limit_window_hours, 24);
  assert.equal(daily.capacity.resets_at, '2026-09-14T08:00:00.000Z');
  assert.equal(daily.capacity.reset_in_seconds, 28800);
  assert.equal(daily.unavailable, undefined);

  assert.equal(weekly.tier_type, 'periodic_fixed');
  assert.equal(weekly.capacity.used_pct, 1);
  assert.notEqual(weekly.capacity.used_pct, 99);
  assert.equal(weekly.capacity.limit_window_hours, 168);
  assert.equal(weekly.capacity.resets_at, '2026-09-20T08:00:00.000Z');
  assert.equal(weekly.capacity.reset_in_seconds, 547200);

  assert.equal(overage.tier_type, 'metered');
  assert.equal(overage.window_label, 'On-demand credits');
  assert.equal(overage.capacity.balance_usd, 10);
  assert.equal(overage.capacity.backup_enabled, true);
  assert.equal(overage.capacity.reset_in_seconds, 0);
  assert.equal(overage.capacity.resets_at, undefined);
  assert.equal(overage.notes, 'Rolls over; spent after included quota');

  assert.deepEqual(daily.renewal, renewal);
  assert.equal(weekly.renewal, undefined);
  assert.equal(overage.renewal, undefined);
  assert.equal(rows.filter((r) => r.renewal !== undefined).length, 1);

  const enriched = finalizeBuckets(rows, () => undefined);
  assert.equal(accountHasHeadroom(windsurfKindSpec, enriched), true);
  const eligible = nextPickEligible(() => windsurfKindSpec, enriched);
  assert.equal(eligible(enriched.find((b) => b.model_id === 'windsurf-daily')!), true);
  assert.equal(eligible(enriched.find((b) => b.model_id === 'windsurf-weekly')!), true);

  const noRenewal = windsurfMod.parseWindsurfQuotaUsage(windsurfProPayload(), nowMs);
  assert.ok(noRenewal.every((r) => r.renewal === undefined));
});

test('windsurf: distinct daily and weekly kinds stack and gate exhausted account to 999', () => {
  const fixture = { ...windsurfProPayload(), daily_percentage: 95 };
  const rows = windsurfMod.parseWindsurfQuotaUsage(fixture, windsurfNowMs());
  const specFor = () => windsurfKindSpec;
  const gated = finalizeBuckets(rows, specFor);
  assert.equal(accountHasHeadroom(windsurfKindSpec, gated), false);
  const daily = gated.find((b) => b.model_id === 'windsurf-daily')!;
  const weekly = gated.find((b) => b.model_id === 'windsurf-weekly')!;
  const overage = gated.find((b) => b.model_id === 'windsurf-overage')!;
  assert.equal(daily.routing_priority, 999);
  assert.equal(daily.waste_risk, 'NONE');
  assert.equal(weekly.routing_priority, 999);
  assert.equal(weekly.waste_risk, 'NONE');
  const eligible = nextPickEligible(specFor, gated);
  assert.equal(eligible(daily), false);
  assert.equal(eligible(weekly), false);
  assert.equal(eligible(overage), true);
  assert.equal(overage.routing_priority, 99);
});

test('windsurf: Max hide_daily_quota and hide_weekly_quota omit optional windows', () => {
  const nowMs = windsurfNowMs();
  const maxRows = windsurfMod.parseWindsurfQuotaUsage(
    {
      ...windsurfProPayload(),
      hide_daily_quota: true,
      overage_balance: undefined,
    },
    nowMs,
  );
  assert.deepEqual(maxRows.map((r) => r.model_id), ['windsurf-weekly']);
  assert.equal(maxRows.filter((r) => r.model_id === 'windsurf-daily').length, 0);

  const weeklyHidden = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), hide_weekly_quota: true, overage_balance: undefined },
    nowMs,
  );
  assert.deepEqual(weeklyHidden.map((r) => r.model_id), ['windsurf-daily']);
});

test('windsurf: malformed or past-reset expected windows emit declared unavailable rows plus valid weekly', () => {
  const nowMs = windsurfNowMs();
  const renewal: QuotaRenewal = {
    at: '2026-10-01T00:00:00.000Z',
    cycle: 'monthly',
    source: 'provider_api',
  };
  const rows = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_percentage: 'nope' },
    nowMs,
    renewal,
  );
  assert.equal(rows.length, 3);
  assert.equal(rows[0].model_id, 'windsurf-daily');
  assert.equal(rows[0].unavailable, true);
  assert.equal(typeof rows[0].unavailable_reason, 'string');
  assert.ok(rows[0].unavailable_reason!.length > 0);
  assert.equal(rows[0].renewal, undefined);
  assert.equal(rows[1].model_id, 'windsurf-weekly');
  assert.equal(rows[1].unavailable, undefined);
  assert.equal(rows[1].capacity.used_pct, 1);
  assert.deepEqual(rows[1].renewal, renewal);

  const weeklyHiddenMalformed = windsurfMod.parseWindsurfQuotaUsage(
    {
      ...windsurfProPayload(),
      hide_weekly_quota: true,
      daily_percentage: 'nope',
      overage_balance: 0,
    },
    nowMs,
  );
  assert.equal(weeklyHiddenMalformed.length, 1);
  assert.equal(weeklyHiddenMalformed[0].model_id, 'windsurf-daily');
  assert.equal(weeklyHiddenMalformed[0].unavailable, true);

  for (const badReset of [
    '2026-09-13T23:00:00Z',
    '2026-09-14T00:00:00',
    'not-a-date',
    undefined,
  ]) {
    const bad = windsurfMod.parseWindsurfQuotaUsage(
      { ...windsurfProPayload(), daily_reset_at: badReset, overage_balance: undefined },
      nowMs,
    );
    assert.equal(bad.length, 2);
    assert.equal(bad[0].model_id, 'windsurf-daily');
    assert.equal(bad[0].unavailable, true);
    assert.equal(bad[1].model_id, 'windsurf-weekly');
    assert.equal(bad[1].unavailable, undefined);
  }

  for (const badPct of [-5, 101, '', 'NaN', undefined]) {
    const bad = windsurfMod.parseWindsurfQuotaUsage(
      { ...windsurfProPayload(), daily_percentage: badPct, overage_balance: undefined },
      nowMs,
    );
    assert.equal(bad[0].model_id, 'windsurf-daily');
    assert.equal(bad[0].unavailable, true);
  }

  const tinyOvershoot = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_percentage: 100.00001, overage_balance: undefined },
    nowMs,
  );
  assert.equal(tinyOvershoot[0].unavailable, undefined);
  assert.equal(tinyOvershoot[0].capacity.used_pct, 100);

  const epochSecRows = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_reset_at: (nowMs + 3_600_000) / 1000 },
    nowMs,
  );
  assert.equal(epochSecRows[0].capacity.reset_in_seconds, 3600);
  assert.equal(epochSecRows[0].capacity.resets_at, new Date(nowMs + 3_600_000).toISOString());
});

test('windsurf: non-quota plan and overage dollars/cents precedence rules', () => {
  const nowMs = windsurfNowMs();
  assert.deepEqual(
    windsurfMod.parseWindsurfQuotaUsage(
      {
        ...windsurfProPayload(),
        is_quota_plan: false,
        has_quota_allocation: false,
        overage_balance: 0,
      },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(windsurfMod.parseWindsurfQuotaUsage(null, nowMs), []);

  const nonQuotaOverage = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), is_quota_plan: false, overage_balance: 12.5 },
    nowMs,
  );
  assert.equal(nonQuotaOverage.length, 1);
  assert.equal(nonQuotaOverage[0].model_id, 'windsurf-overage');
  assert.equal(nonQuotaOverage[0].capacity.balance_usd, 12.5);

  const centsFallback = windsurfMod.parseWindsurfQuotaUsage(
    (() => {
      const p = windsurfProPayload();
      delete p.overage_balance;
      return { ...p, overage_balance_cents: 2500 };
    })(),
    nowMs,
  );
  assert.equal(centsFallback.length, 3);
  const centsOverage = centsFallback.find((r) => r.model_id === 'windsurf-overage')!;
  assert.equal(centsOverage.capacity.balance_usd, 25);
  assert.equal(centsOverage.capacity.backup_enabled, true);
  assert.equal(centsOverage.capacity.resets_at, undefined);

  const zeroOverride = windsurfProPayload();
  zeroOverride.overage_balance = 0;
  zeroOverride.overage_balance_cents = 2500;
  const zeroRows = windsurfMod.parseWindsurfQuotaUsage(zeroOverride, nowMs);
  assert.equal(zeroRows.filter((r) => r.model_id === 'windsurf-overage').length, 0);
  assert.equal(zeroRows.length, 2);
});

test('windsurf: windsurfOrgPath normalizes org ids, slugs, verbatim prefixes, and alternates', () => {
  assert.deepEqual(windsurfMod.windsurfOrgPath('org_abc'), {
    pathSegment: 'organizations/org_abc',
    orgHeaderId: 'org_abc',
    altPathSegment: 'org/org_abc',
  });
  assert.deepEqual(windsurfMod.windsurfOrgPath('  org_abc  '), {
    pathSegment: 'organizations/org_abc',
    orgHeaderId: 'org_abc',
    altPathSegment: 'org/org_abc',
  });
  assert.deepEqual(windsurfMod.windsurfOrgPath('org-xyz'), {
    pathSegment: 'organizations/org-xyz',
    orgHeaderId: 'org-xyz',
    altPathSegment: 'org/org-xyz',
  });
  const slug = windsurfMod.windsurfOrgPath('team-slug');
  assert.deepEqual(slug, {
    pathSegment: 'org/team-slug',
    altPathSegment: 'organizations/team-slug',
  });
  assert.equal('orgHeaderId' in slug, false);
  assert.deepEqual(windsurfMod.windsurfOrgPath('org/existing'), {
    pathSegment: 'org/existing',
  });
  assert.deepEqual(windsurfMod.windsurfOrgPath('organizations/existing'), {
    pathSegment: 'organizations/existing',
    orgHeaderId: 'existing',
  });
});

function windsurfLegacyRouteB(): Record<string, unknown> {
  return {
    planStatus: {
      usedPromptCredits: 250,
      availablePromptCredits: -1,
      planEnd: '2026-10-01T00:00:00.000Z',
      dailyQuotaRemainingPercent: 88,
      weeklyQuotaRemainingPercent: 77,
      overageBalanceMicros: '1829587876',
    },
    planInfo: {
      billingStrategy: 'BILLING_STRATEGY_CREDITS',
      planName: 'Legacy Enterprise',
      monthlyPromptCredits: 1000,
    },
  };
}

test('windsurf: legacy BILLING_STRATEGY_CREDITS maps monthly ratio, planEnd renewal, and micros overage', () => {
  const nowMs = windsurfNowMs();
  const rows = windsurfMod.parseWindsurfLegacyCredits(windsurfLegacyRouteB(), nowMs);
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'windsurf-monthly-credits');
  assert.equal(row.provider, 'windsurf');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 25);
  assert.equal(row.capacity.resets_at, '2026-10-01T00:00:00.000Z');
  assert.equal(row.capacity.reset_in_seconds, 1468800);
  assert.equal(row.capacity.limit_window_hours, undefined);
  assert.equal(row.capacity.limit_label, undefined);
  assert.equal(row.notes, undefined);
  assert.notEqual(row.capacity.resets_at, '2026-09-14T08:00:00.000Z');
  assert.notEqual(row.capacity.resets_at, '2026-09-20T08:00:00.000Z');
  assert.deepEqual(row.renewal, {
    at: '2026-10-01T00:00:00.000Z',
    cycle: 'monthly',
    plan: 'Legacy Enterprise',
    source: 'provider_api',
  });
  assert.equal(rows.filter((r) => r.renewal !== undefined).length, 1);
  assert.ok(!rows.some((r) => r.model_id === 'windsurf-daily' || r.model_id === 'windsurf-weekly'));

  const overage = windsurfMod.windsurfOverageFromMicros(windsurfLegacyRouteB(), nowMs);
  assert.ok(overage !== undefined);
  assert.equal(overage.model_id, 'windsurf-overage');
  assert.equal(overage.tier_type, 'metered');
  assert.equal(overage.capacity.balance_usd, 1829.5879);
  assert.equal(
    overage.capacity.balance_usd,
    scraperBase.roundMoney(Number('1829587876') / 1_000_000),
  );
  assert.equal(overage.capacity.backup_enabled, true);
  assert.equal(overage.capacity.resets_at, undefined);
  assert.equal(overage.renewal, undefined);
  assert.equal(windsurfMod.windsurfOverageFromMicros({ planStatus: { overageBalanceMicros: '0' } }, nowMs), undefined);
  assert.equal(windsurfMod.windsurfOverageFromMicros({ planStatus: { overageBalanceMicros: '-5' } }, nowMs), undefined);
  assert.equal(windsurfMod.windsurfOverageFromMicros({ planStatus: { overageBalanceMicros: 'bad' } }, nowMs), undefined);

  const base = windsurfLegacyRouteB();
  const baseStatus = base.planStatus as Record<string, unknown>;
  const baseInfo = base.planInfo as Record<string, unknown>;
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planStatus: { ...baseStatus, usedPromptCredits: -1 } },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planInfo: { ...baseInfo, monthlyPromptCredits: 0 } },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planInfo: { ...baseInfo, billingStrategy: 'BILLING_STRATEGY_QUOTA' } },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planStatus: { ...baseStatus, planEnd: '2026-09-13T00:00:00.000Z' } },
      nowMs,
    ),
    [],
  );
  const missingEndStatus = { ...baseStatus };
  delete missingEndStatus.planEnd;
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits({ ...base, planStatus: missingEndStatus }, nowMs),
    [],
  );

  const nested = windsurfMod.parseWindsurfLegacyCredits(
    {
      planStatus: {
        usedPromptCredits: 250,
        planEnd: '2026-10-01T00:00:00.000Z',
        planInfo: {
          billingStrategy: 'BILLING_STRATEGY_CREDITS',
          monthlyPromptCredits: 1000,
          planName: 'Nested Plan',
        },
      },
    },
    nowMs,
  );
  assert.equal(nested.length, 1);
  assert.equal(nested[0].capacity.used_pct, 25);
  assert.equal(nested[0].renewal?.plan, 'Nested Plan');

  const topLevelWins = windsurfMod.parseWindsurfLegacyCredits(
    {
      planInfo: { billingStrategy: 'BILLING_STRATEGY_QUOTA' },
      planStatus: {
        usedPromptCredits: 250,
        planEnd: '2026-10-01T00:00:00.000Z',
        planInfo: { billingStrategy: 'BILLING_STRATEGY_CREDITS', monthlyPromptCredits: 1000 },
      },
    },
    nowMs,
  );
  assert.deepEqual(topLevelWins, []);
});

import * as windsurfFs from 'node:fs';

interface WindsurfCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function windsurfTestCard(): LoadedCard {
  const raw = JSON.parse(
    windsurfFs.readFileSync(new URL('../config/cards/windsurf.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/windsurf.json',
  };
}

function windsurfMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: WindsurfCallRecord[] } {
  const calls: WindsurfCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

const windsurfRouteBEndpoint =
  'https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus';

test('windsurf: card spec declares four optional windows, ships hidden, and registers SCRAPERS', () => {
  const card = windsurfTestCard();
  assert.equal(card.id, 'windsurf');
  assert.equal(card.company, 'Codeium');
  assert.equal(card.shown, false);
  assert.equal(card.palette, 'fuchsia');
  assert.equal(card.url, 'https://app.devin.ai/');
  assert.equal(card.website, 'https://codeium.com');
  assert.deepEqual(card.aliases, ['windsurf', 'codeium', 'cascade']);
  assert.doesNotMatch(card.notes ?? '', /no public usage API/i);
  assert.deepEqual(
    card.windows.map((w) => ({
      id: w.id,
      label: w.label,
      kind: w.kind,
      tier: w.tier,
      hours: w.hours,
      optional: w.optional,
      display: w.display,
    })),
    [
      { id: 'windsurf-daily', label: 'Daily', kind: 'daily', tier: 'periodic_fixed', hours: 24, optional: true, display: 'percent' },
      { id: 'windsurf-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, optional: true, display: 'percent' },
      { id: 'windsurf-monthly-credits', label: 'Monthly credits', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'windsurf-overage', label: 'On-demand credits', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );

  assert.equal(typeof SCRAPERS['windsurf'], 'function');
  assert.equal(SCRAPERS['windsurf'], windsurfMod.scrapeWindsurf);

  const maxRows = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), hide_daily_quota: true, overage_balance: undefined },
    windsurfNowMs(),
  );
  assert.deepEqual(reconcileCardWindows(card, maxRows), maxRows);
  assert.equal(reconcileCardWindows(card, maxRows).length, 1);

  const malformed = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_percentage: 'nope', overage_balance: undefined },
    windsurfNowMs(),
  );
  assert.deepEqual(reconcileCardWindows(card, malformed), malformed);
  assert.equal(reconcileCardWindows(card, malformed).length, 2);
});

test('windsurf: scraper missing env fails cleanly with undeclared placeholder and zero fetches', async () => {
  const noKey = windsurfMakeFetch(() => {
    throw new Error('transport must not be called');
  });
  const r1 = await windsurfMod.scrapeWindsurf({ fetchJson: noKey.fetchJson, env: {} });
  assert.equal(noKey.calls.length, 0);
  assert.equal(r1.length, 1);
  assert.equal(r1[0].model_id, 'windsurf-quota');
  assert.equal(r1[0].unavailable, true);
  assert.ok(r1[0].unavailable_reason?.includes('WINDSURF_API_KEY'));

  const fakeKey = 'devin-session-token$fake-missing-org-key';
  const noOrg = windsurfMakeFetch(() => {
    throw new Error('transport must not be called');
  });
  const r2 = await windsurfMod.scrapeWindsurf({
    fetchJson: noOrg.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: '   ' },
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(noOrg.calls.length, 0);
  assert.equal(r2.length, 1);
  assert.equal(r2[0].model_id, 'windsurf-quota');
  assert.equal(r2[0].unavailable, true);
  assert.equal(r2[0].unavailable_reason, 'set DEVIN_ORG_ID for Windsurf quota');
  assert.ok(!JSON.stringify(r2).includes(fakeKey));
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), r2), r2);
});

test('windsurf: scraper org URLs, x-cog-org-id headers, Route A sole daily/weekly, and Route B request shape', async () => {
  const fakeKey = 'devin-session-token$fake-url-header-key';
  const nowMs = windsurfNowMs();
  const cases = [
    {
      org: 'org_abc',
      url: 'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage',
      headerId: 'org_abc' as string | undefined,
    },
    {
      org: 'team-slug',
      url: 'https://app.devin.ai/api/org/team-slug/billing/quota/usage',
      headerId: undefined,
    },
    {
      org: 'org/existing',
      url: 'https://app.devin.ai/api/org/existing/billing/quota/usage',
      headerId: undefined,
    },
    {
      org: 'organizations/existing',
      url: 'https://app.devin.ai/api/organizations/existing/billing/quota/usage',
      headerId: 'existing',
    },
  ];

  for (const tc of cases) {
    const mock = windsurfMakeFetch((url) => {
      if (url.startsWith('https://app.devin.ai/')) {
        return { ...windsurfProPayload(), overage_balance: 0 };
      }
      if (url === windsurfRouteBEndpoint) {
        return {
          planStatus: { dailyQuotaRemainingPercent: 99, weeklyQuotaRemainingPercent: 33 },
          planInfo: {
            billingStrategy: 'BILLING_STRATEGY_QUOTA',
            planName: 'Pro',
            planEnd: '2026-10-01T00:00:00.000Z',
          },
        };
      }
      throw new Error(`unexpected url ${url}`);
    });
    const rows = await windsurfMod.scrapeWindsurf({
      fetchJson: mock.fetchJson,
      env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: tc.org },
      nowMs: () => nowMs,
    });
    assert.equal(mock.calls.length, 2);
    const routeA = mock.calls[0];
    assert.equal(routeA.url, tc.url);
    assert.ok(new URL(routeA.url).host === 'app.devin.ai');
    assert.equal(routeA.init?.method, 'GET');
    assert.equal(routeA.init?.redirect, 'manual');
    assert.equal(routeA.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    const headersA = (routeA.init?.headers ?? {}) as Record<string, string>;
    assert.equal(headersA.Authorization, `Bearer ${fakeKey}`);
    assert.equal(headersA.Accept, 'application/json');
    if (tc.headerId !== undefined) {
      assert.equal(headersA['x-cog-org-id'], tc.headerId);
      assert.deepEqual(Object.keys(headersA).sort(), ['Accept', 'Authorization', 'x-cog-org-id']);
    } else {
      assert.equal('x-cog-org-id' in headersA, false);
      assert.deepEqual(Object.keys(headersA).sort(), ['Accept', 'Authorization']);
    }

    const routeB = mock.calls[1];
    assert.equal(routeB.url, windsurfRouteBEndpoint);
    assert.equal(routeB.init?.method, 'POST');
    assert.equal(routeB.init?.redirect, 'manual');
    assert.equal(routeB.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    const headersB = (routeB.init?.headers ?? {}) as Record<string, string>;
    assert.deepEqual(Object.keys(headersB).sort(), [
      'Accept',
      'Connect-Protocol-Version',
      'Content-Type',
    ]);
    assert.equal(headersB['Content-Type'], 'application/json');
    assert.equal(headersB['Connect-Protocol-Version'], '1');
    assert.equal(headersB.Accept, 'application/json');
    assert.equal('Authorization' in headersB, false);
    assert.deepEqual(JSON.parse(String(routeB.init?.body)), {
      metadata: {
        apiKey: fakeKey,
        ideName: 'devin',
        ideVersion: '1.108.2',
        extensionName: 'devin',
        extensionVersion: '1.108.2',
        locale: 'en',
      },
    });

    assert.equal(rows.length, 2, 'Route B remaining percents must not add daily/weekly rows');
    const daily = rows.find((r) => r.model_id === 'windsurf-daily')!;
    const weekly = rows.find((r) => r.model_id === 'windsurf-weekly')!;
    assert.equal(daily.capacity.used_pct, 2);
    assert.equal(weekly.capacity.used_pct, 1);
    assert.notEqual(weekly.capacity.used_pct, 67);
    assert.equal(rows.filter((r) => r.renewal !== undefined).length, 1);
    assert.deepEqual(daily.renewal, {
      at: '2026-10-01T00:00:00.000Z',
      cycle: 'monthly',
      plan: 'Pro',
      source: 'provider_api',
    });
    assert.equal(daily.capacity.resets_at, '2026-09-14T08:00:00.000Z');
    assert.equal(weekly.renewal, undefined);
    assert.ok(!JSON.stringify(rows).includes(fakeKey));
  }
});

test('windsurf: 404 makes at most one alternate org attempt while 401/403/429 make one request and skip Route B', async () => {
  const fakeKey = 'devin-session-token$fake-fallback-key';
  const nowMs = windsurfNowMs();
  const env = { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'org_abc' };

  for (const status of [401, 403, 429]) {
    const mock = windsurfMakeFetch((url) => {
      if (url === windsurfRouteBEndpoint) {
        throw new Error('Route B must never be called after Route A failure');
      }
      throw new scraperBase.HttpError(status, url, `body reflects ${fakeKey}`, status === 429 ? 45 : undefined);
    });
    const result = await windsurfMod.scrapeWindsurf({
      fetchJson: mock.fetchJson,
      env,
      nowMs: () => nowMs,
    });
    assert.equal(mock.calls.length, 1, `HTTP ${status} must not retry or fall back`);
    assert.equal(mock.calls[0].url, 'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage');
    assert.equal(result.length, 1);
    assert.equal(result[0].model_id, 'windsurf-quota');
    assert.equal(result[0].unavailable, true);
    if (status === 401 || status === 403) {
      assert.equal(
        result[0].unavailable_reason,
        'run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)',
      );
    } else {
      assert.ok(result[0].unavailable_reason?.includes('429'));
      assert.ok(result[0].unavailable_reason?.includes('45'));
    }
    assert.ok(!JSON.stringify(result).includes(fakeKey));
    assert.ok(!result[0].unavailable_reason?.includes('body reflects'));
  }

  const always404 = windsurfMakeFetch((url) => {
    throw new scraperBase.HttpError(404, url, `not found ${fakeKey}`);
  });
  const r404 = await windsurfMod.scrapeWindsurf({
    fetchJson: always404.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(always404.calls.length, 2);
  assert.deepEqual(always404.calls.map((c) => c.url), [
    'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage',
    'https://app.devin.ai/api/org/org_abc/billing/quota/usage',
  ]);
  for (const c of always404.calls) {
    const h = (c.init?.headers ?? {}) as Record<string, string>;
    assert.equal(h['x-cog-org-id'], 'org_abc');
  }
  assert.equal(r404.length, 1);
  assert.equal(r404[0].model_id, 'windsurf-quota');
  assert.equal(r404[0].unavailable, true);
  assert.ok(!JSON.stringify(r404).includes(fakeKey));
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), r404), r404);

  const alt200 = windsurfMakeFetch((url) => {
    if (url === 'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage') {
      throw new scraperBase.HttpError(404, url, 'missing');
    }
    if (url === 'https://app.devin.ai/api/org/org_abc/billing/quota/usage') {
      return windsurfProPayload();
    }
    return {};
  });
  const rAlt = await windsurfMod.scrapeWindsurf({
    fetchJson: alt200.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.deepEqual(alt200.calls.map((c) => c.url), [
    'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage',
    'https://app.devin.ai/api/org/org_abc/billing/quota/usage',
    windsurfRouteBEndpoint,
  ]);
  assert.ok(rAlt.some((r) => r.model_id === 'windsurf-weekly' && !r.unavailable));

  const slug404 = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    if (url.endsWith('/api/org/team-slug/billing/quota/usage')) {
      throw new scraperBase.HttpError(404, url, 'missing');
    }
    if (url.endsWith('/api/organizations/team-slug/billing/quota/usage')) {
      return windsurfProPayload();
    }
    throw new Error(`unexpected url ${url}`);
  });
  const rSlug = await windsurfMod.scrapeWindsurf({
    fetchJson: slug404.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'team-slug' },
    nowMs: () => nowMs,
  });
  const routeACalls = slug404.calls.filter((c) => c.url.startsWith('https://app.devin.ai/'));
  assert.deepEqual(routeACalls.map((c) => c.url), [
    'https://app.devin.ai/api/org/team-slug/billing/quota/usage',
    'https://app.devin.ai/api/organizations/team-slug/billing/quota/usage',
  ]);
  for (const c of routeACalls) {
    const h = (c.init?.headers ?? {}) as Record<string, string>;
    assert.equal('x-cog-org-id' in h, false);
  }
  assert.ok(rSlug.some((r) => r.model_id === 'windsurf-daily' && !r.unavailable));

  const explicitOrg = windsurfMakeFetch((url) => {
    throw new scraperBase.HttpError(404, url, 'missing');
  });
  await windsurfMod.scrapeWindsurf({
    fetchJson: explicitOrg.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'org/existing' },
    nowMs: () => nowMs,
  });
  assert.equal(explicitOrg.calls.length, 1, 'explicit org/ prefix has no alternate path');
});

test('windsurf: scraper non-quota plan vs hidden-weekly malformed daily placeholder rules', async () => {
  const env = { WINDSURF_API_KEY: 'devin-session-token$fake-nonquota', DEVIN_ORG_ID: 'team-slug' };
  const noOverage = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    return { ...windsurfProPayload(), is_quota_plan: false, has_quota_allocation: false, overage_balance: 0 };
  });
  const rEmpty = await windsurfMod.scrapeWindsurf({
    fetchJson: noOverage.fetchJson,
    env,
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(noOverage.calls.length, 2);
  assert.equal(rEmpty.length, 1);
  assert.equal(rEmpty[0].model_id, 'windsurf-quota');
  assert.equal(rEmpty[0].unavailable, true);
  assert.match(rEmpty[0].unavailable_reason ?? '', /quota allocation/);
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), rEmpty), rEmpty);

  const withOverage = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    return { ...windsurfProPayload(), is_quota_plan: false, has_quota_allocation: false, overage_balance: 7.5 };
  });
  const rOverage = await windsurfMod.scrapeWindsurf({
    fetchJson: withOverage.fetchJson,
    env,
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(rOverage.length, 1);
  assert.equal(rOverage[0].model_id, 'windsurf-overage');
  assert.equal(rOverage[0].unavailable, undefined);
  assert.equal(rOverage[0].capacity.balance_usd, 7.5);
  assert.equal(rOverage[0].capacity.backup_enabled, true);

  const malformedHiddenWeekly = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    return { ...windsurfProPayload(), hide_weekly_quota: true, daily_percentage: 'nope', overage_balance: 0 };
  });
  const rMalformedDailyOnly = await windsurfMod.scrapeWindsurf({
    fetchJson: malformedHiddenWeekly.fetchJson,
    env,
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(rMalformedDailyOnly.length, 1);
  assert.equal(rMalformedDailyOnly[0].model_id, 'windsurf-daily');
  assert.equal(rMalformedDailyOnly[0].unavailable, true);
  assert.notEqual(rMalformedDailyOnly[0].model_id, 'windsurf-quota');
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), rMalformedDailyOnly), rMalformedDailyOnly);
});

test('windsurf: Route B legacy credits, micros fallback, and renewal combine without duplicate overage', async () => {
  const env = { WINDSURF_API_KEY: 'devin-session-token$fake-combine', DEVIN_ORG_ID: 'org_abc' };
  const nowMs = windsurfNowMs();

  const both = windsurfMakeFetch((url) => (url === windsurfRouteBEndpoint ? windsurfLegacyRouteB() : windsurfProPayload()));
  const rowsBoth = await windsurfMod.scrapeWindsurf({ fetchJson: both.fetchJson, env, nowMs: () => nowMs });
  assert.deepEqual(rowsBoth.map((r) => r.model_id), [
    'windsurf-daily',
    'windsurf-weekly',
    'windsurf-overage',
    'windsurf-monthly-credits',
  ]);
  assert.equal(rowsBoth.filter((r) => r.model_id === 'windsurf-overage').length, 1);
  assert.equal(
    rowsBoth.find((r) => r.model_id === 'windsurf-overage')!.capacity.balance_usd,
    10,
  );
  assert.equal(rowsBoth.filter((r) => r.renewal !== undefined).length, 1);
  const monthly = rowsBoth.find((r) => r.model_id === 'windsurf-monthly-credits')!;
  assert.equal(monthly.renewal?.at, '2026-10-01T00:00:00.000Z');
  assert.equal(monthly.capacity.used_pct, 25);
  assert.equal(monthly.capacity.resets_at, '2026-10-01T00:00:00.000Z');
  assert.equal(rowsBoth[0].renewal, undefined);
  assert.equal(rowsBoth[1].renewal, undefined);

  const microsMock = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return windsurfLegacyRouteB();
    const p = windsurfProPayload();
    delete p.overage_balance;
    return p;
  });
  const rowsMicros = await windsurfMod.scrapeWindsurf({
    fetchJson: microsMock.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(rowsMicros.filter((r) => r.model_id === 'windsurf-overage').length, 1);
  assert.equal(
    rowsMicros.find((r) => r.model_id === 'windsurf-overage')!.capacity.balance_usd,
    1829.5879,
  );

  const zeroA = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return windsurfLegacyRouteB();
    return { ...windsurfProPayload(), overage_balance: 0 };
  });
  const rowsZeroA = await windsurfMod.scrapeWindsurf({
    fetchJson: zeroA.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(rowsZeroA.filter((r) => r.model_id === 'windsurf-overage').length, 0);

  const bFails = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) {
      throw new scraperBase.HttpError(500, url, `route b body ${env.WINDSURF_API_KEY}`);
    }
    return windsurfProPayload();
  });
  const rowsBFail = await windsurfMod.scrapeWindsurf({
    fetchJson: bFails.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(rowsBFail.length, 3);
  assert.ok(rowsBFail.every((r) => !r.unavailable));
  assert.ok(rowsBFail.every((r) => r.renewal === undefined));
});

test('windsurf: Route A 401 is never masked by Route B success or legacy credits', async () => {
  const fakeKey = 'devin-session-token$fake-auth-401-key';
  const mock = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return windsurfLegacyRouteB();
    throw new scraperBase.HttpError(401, url, `unauthorized ${fakeKey}`);
  });
  const rows = await windsurfMod.scrapeWindsurf({
    fetchJson: mock.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'org_abc' },
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(mock.calls.length, 1, 'Route A 401 stops before alternate org path and before Route B');
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'windsurf-quota');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].unavailable_reason, 'run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)');
  assert.ok(!JSON.stringify(rows).includes(fakeKey));
});

test('windsurf: transport hygiene rejects redirects without loops and never leaks keys or error bodies', async () => {
  const fakeKey = 'devin-session-token$fake-transport-hygiene-key';
  const nowMs = windsurfNowMs();
  const env = { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'team-slug' };

  const netFail = windsurfMakeFetch(() => {
    throw new Error(`socket failed carrying secret ${fakeKey}`);
  });
  const rNet = await windsurfMod.scrapeWindsurf({ fetchJson: netFail.fetchJson, env, nowMs: () => nowMs });
  assert.equal(netFail.calls.length, 1);
  assert.equal(rNet[0].unavailable_reason, 'Windsurf quota request failed or timed out');
  assert.ok(!JSON.stringify(rNet).includes(fakeKey));

  const planLeak = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) {
      return {
        planInfo: {
          billingStrategy: 'BILLING_STRATEGY_QUOTA',
          planName: `Plan ${fakeKey}`,
          planEnd: '2026-10-01T00:00:00.000Z',
        },
      };
    }
    return windsurfProPayload();
  });
  const rPlan = await windsurfMod.scrapeWindsurf({ fetchJson: planLeak.fetchJson, env, nowMs: () => nowMs });
  assert.ok(!JSON.stringify(rPlan).includes(fakeKey));
  assert.equal(rPlan.filter((r) => r.renewal !== undefined).length, 1);
  assert.equal(rPlan.find((r) => r.renewal !== undefined)?.renewal?.plan, undefined);

  const planLeakLegacy = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) {
      return {
        planInfo: {
          billingStrategy: 'BILLING_STRATEGY_CREDITS',
          planName: `Legacy ${fakeKey}`,
          monthlyPromptCredits: 1000,
        },
        planStatus: {
          usedPromptCredits: 250,
          planEnd: '2026-10-01T00:00:00.000Z',
        },
      };
    }
    return windsurfProPayload();
  });
  const rPlanLegacy = await windsurfMod.scrapeWindsurf({
    fetchJson: planLeakLegacy.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.ok(!JSON.stringify(rPlanLegacy).includes(fakeKey));
  const legacyMonthly = rPlanLegacy.find((r) => r.model_id === 'windsurf-monthly-credits')!;
  assert.equal(legacyMonthly.capacity.used_pct, 25);
  assert.equal(legacyMonthly.renewal?.at, '2026-10-01T00:00:00.000Z');
  assert.equal(legacyMonthly.renewal?.plan, undefined);
  assert.equal(rPlanLegacy.filter((r) => r.renewal !== undefined).length, 1);

  assert.ok(scraperBase.HTTP_TIMEOUT_MS >= 10_000 && scraperBase.HTTP_TIMEOUT_MS <= 15_000);
  const originalFetch = globalThis.fetch;
  try {
    let fetches302 = 0;
    const inits302: RequestInit[] = [];
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      fetches302 += 1;
      if (init) inits302.push(init);
      return new Response(`redirect body ${fakeKey}`, {
        status: 302,
        headers: { location: 'https://evil.example.com/steal' },
      });
    }) as typeof fetch;
    const r302 = await windsurfMod.scrapeWindsurf({ env, nowMs: () => nowMs });
    assert.equal(fetches302, 1);
    assert.equal(r302.length, 1);
    assert.equal(r302[0].model_id, 'windsurf-quota');
    assert.equal(r302[0].unavailable, true);
    assert.match(r302[0].unavailable_reason ?? '', /302|redirect/);
    assert.ok(!JSON.stringify(r302).includes(fakeKey));
    assert.equal(inits302[0].redirect, 'manual');
    assert.ok(inits302[0].signal instanceof AbortSignal);

    let fetches429 = 0;
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      fetches429 += 1;
      assert.equal(init?.redirect, 'manual');
      return new Response(`slow down ${fakeKey}`, {
        status: 429,
        headers: { 'Retry-After': '30' },
      });
    }) as typeof fetch;
    const r429 = await windsurfMod.scrapeWindsurf({ env, nowMs: () => nowMs });
    assert.equal(fetches429, 1);
    assert.equal(r429[0].unavailable, true);
    assert.ok(r429[0].unavailable_reason?.includes('429'));
    assert.ok(r429[0].unavailable_reason?.includes('30'));
    assert.ok(!JSON.stringify(r429).includes(fakeKey));

    let fetchesBadJson = 0;
    globalThis.fetch = (async () => {
      fetchesBadJson += 1;
      return new Response(`not json ${fakeKey}`, {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      });
    }) as typeof fetch;
    const rJson = await windsurfMod.scrapeWindsurf({ env, nowMs: () => nowMs });
    assert.equal(fetchesBadJson, 1);
    assert.equal(rJson[0].unavailable, true);
    assert.ok(!JSON.stringify(rJson).includes(fakeKey));
    assert.ok(!rJson[0].unavailable_reason?.includes('not json'));
  } finally {
    globalThis.fetch = originalFetch;
  }
});

// -----------------------------------------------------------------------------
// WP-03 Kiro: monthly credits (overage-subtracted), overage spend, API-key POST
// -----------------------------------------------------------------------------
import * as kiroMod from '../src/scraper/providers/kiro.js';
import * as kiroFs from 'node:fs';
import { StateSchema } from '../src/types/state-schema.js';

interface KiroCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function kiroNowMs(): number {
  return 1788220800000 - 3600_000;
}

function kiroBasePayload(): Record<string, unknown> {
  return {
    daysUntilReset: 0,
    nextDateReset: 1788220800,
    overageConfiguration: { overageStatus: 'ENABLED' },
    subscriptionInfo: {
      subscriptionTitle: 'KIRO POWER',
      type: 'Q_DEVELOPER_STANDALONE_POWER',
      overageCapability: 'OVERAGE_CAPABLE',
    },
    usageBreakdownList: [
      {
        resourceType: 'CREDIT',
        displayName: 'Credit',
        unit: 'INVOCATIONS',
        currency: 'USD',
        usageLimit: 10000,
        usageLimitWithPrecision: 10000,
        currentUsage: 13603,
        currentUsageWithPrecision: 13603.49,
        currentOverages: 3603,
        currentOveragesWithPrecision: 3603.49,
        overageCap: 10000,
        overageCapWithPrecision: 10000,
        overageRate: 0.04,
        overageCharges: 144.139711109352,
        nextDateReset: 1788220800,
        bonuses: [],
        overageCredits: [],
      },
    ],
  };
}

function kiroBreakdownOf(payload: Record<string, unknown>): Record<string, unknown> {
  const list = payload.usageBreakdownList as Array<Record<string, unknown>>;
  return list[0];
}

function kiroTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/kiro.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/kiro.json',
  };
}

function kiroSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'kiro' ? card : undefined);
}

function kiroMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: KiroCallRecord[] } {
  const calls: KiroCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function kiroAssertPlaceholder(
  rows: ReturnType<typeof kiroMod.parseKiroUsageLimits>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'kiro-usage');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].provider, 'kiro');
  assert.equal(rows[0].tier_type, 'periodic_fixed');
  assert.equal(rows[0].account, undefined);
  if (expectedReason !== undefined) {
    assert.equal(rows[0].unavailable_reason, expectedReason);
  } else {
    assert.ok((rows[0].unavailable_reason ?? '').length > 0);
  }
  const reconciled = reconcileCardWindows(kiroTestCard(), rows);
  assert.equal(reconciled, rows);
  assert.equal(reconciled.length, 1);
}

test('kiro: matrix 1 overage-subtracted plan math, renewal, overage spend_usd, and finalize pipeline', () => {
  const nowMs = kiroNowMs();
  const rows = kiroMod.parseKiroUsageLimits(kiroBasePayload(), nowMs);
  assert.equal(rows.length, 2);
  const monthly = rows[0];
  const overage = rows[1];

  assert.equal(monthly.model_id, 'kiro-monthly');
  assert.equal(monthly.provider, 'kiro');
  assert.equal(monthly.window_label, 'Monthly credits');
  assert.equal(monthly.tier_type, 'periodic_fixed');
  assert.equal(monthly.account, undefined);
  assert.equal(monthly.unavailable, undefined);
  assert.equal(monthly.capacity.used_pct, 100);
  assert.notEqual(monthly.capacity.used_pct, 136);
  assert.ok(!JSON.stringify(rows).includes('"used_pct":136'));
  assert.equal(monthly.capacity.resets_at, new Date(1788220800000).toISOString());
  assert.equal(monthly.capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(monthly.capacity.reset_in_seconds, 3600);
  assert.equal(monthly.capacity.limit_label, '10000 / 10000 credits · KIRO POWER');
  assert.ok(monthly.capacity.limit_label?.includes('KIRO POWER'));
  assert.ok(monthly.notes?.includes('KIRO POWER'));
  assert.equal(monthly.last_updated, new Date(nowMs).toISOString());
  assert.deepEqual(monthly.renewal, {
    at: '2026-09-01T00:00:00.000Z',
    cycle: 'monthly',
    plan: 'KIRO POWER',
    source: 'provider_api',
  });
  assert.equal(monthly.renewal?.at, monthly.capacity.resets_at);

  assert.equal(overage.model_id, 'kiro-overage');
  assert.equal(overage.provider, 'kiro');
  assert.equal(overage.tier_type, 'metered');
  assert.equal(overage.window_label, 'Overage');
  assert.equal(overage.capacity.spend_usd, 144.1397);
  assert.equal(overage.capacity.spend_usd, scraperBase.roundMoney(144.139711109352));
  assert.equal(overage.capacity.backup_enabled, undefined);
  assert.equal('backup_enabled' in overage.capacity, false);
  assert.equal(overage.capacity.balance_usd, undefined);
  assert.equal('balance_usd' in overage.capacity, false);
  assert.equal('resets_at' in overage.capacity, false);
  assert.equal(overage.renewal, undefined);
  assert.equal(overage.capacity.limit_label, 'Cap 10000 credits · $0.04/credit');
  assert.equal(overage.notes, 'Overage billing status: ENABLED (postpaid spend, not prepaid backup)');

  const card = kiroTestCard();
  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 2);
  const finalized = finalizeBuckets(reconciled, kiroSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));

  const enrichedMonthly = finalized.find((b) => b.model_id === 'kiro-monthly');
  const enrichedOverage = finalized.find((b) => b.model_id === 'kiro-overage');
  assert.ok(enrichedMonthly);
  assert.ok(enrichedOverage);
  assert.equal(accountHasHeadroom(card, finalized), false);
  assert.equal(enrichedMonthly.routing_priority, 999);
  assert.equal(nextPickEligible(kiroSpecFor(card), finalized)(enrichedMonthly), false);
  assert.equal(usableBackup(enrichedOverage), false);
  assert.equal(usableBackup(enrichBucket(overage)), false);
});

test('kiro: matrix 2 mid-month 25% usage, integer fallback, and headroom', () => {
  const card = kiroTestCard();

  const p1 = kiroBasePayload();
  const b1 = kiroBreakdownOf(p1);
  b1.currentUsageWithPrecision = 2500;
  b1.currentOveragesWithPrecision = 0;
  const r1 = kiroMod.parseKiroUsageLimits(p1, kiroNowMs());
  assert.equal(r1[0].model_id, 'kiro-monthly');
  assert.equal(r1[0].capacity.used_pct, 25);
  assert.equal(r1[0].capacity.limit_label, '2500 / 10000 credits · KIRO POWER');
  const enriched1 = finalizeBuckets(r1, kiroSpecFor(card));
  assert.equal(accountHasHeadroom(card, enriched1), true);
  const m1 = enriched1.find((b) => b.model_id === 'kiro-monthly');
  assert.ok(m1);
  assert.notEqual(m1.routing_priority, 999);
  assert.equal(nextPickEligible(kiroSpecFor(card), enriched1)(m1), true);

  const p2 = kiroBasePayload();
  const b2 = kiroBreakdownOf(p2);
  delete b2.currentOveragesWithPrecision;
  b2.currentOverages = 0;
  delete b2.usageLimitWithPrecision;
  delete b2.currentUsageWithPrecision;
  b2.usageLimit = 10000;
  b2.currentUsage = 2500;
  assert.equal(kiroMod.parseKiroUsageLimits(p2, kiroNowMs())[0].capacity.used_pct, 25);

  const p3 = kiroBasePayload();
  const b3 = kiroBreakdownOf(p3);
  delete b3.currentOveragesWithPrecision;
  delete b3.currentOverages;
  delete b3.usageLimitWithPrecision;
  delete b3.currentUsageWithPrecision;
  b3.usageLimit = 10000;
  b3.currentUsage = 2500;
  assert.equal(kiroMod.parseKiroUsageLimits(p3, kiroNowMs())[0].capacity.used_pct, 25);

  const p4 = kiroBasePayload();
  const b4 = kiroBreakdownOf(p4);
  b4.usageLimitWithPrecision = null;
  b4.currentUsageWithPrecision = 'garbage';
  b4.currentOveragesWithPrecision = null;
  b4.usageLimit = 10000;
  b4.currentUsage = 2500;
  b4.currentOverages = 0;
  assert.equal(kiroMod.parseKiroUsageLimits(p4, kiroNowMs())[0].capacity.used_pct, 25);

  const p5 = kiroBasePayload();
  const b5 = kiroBreakdownOf(p5);
  delete b5.usageLimitWithPrecision;
  delete b5.currentUsageWithPrecision;
  delete b5.currentOveragesWithPrecision;
  b5.usageLimit = '10000';
  b5.currentUsage = '2500';
  b5.currentOverages = '0';
  assert.equal(kiroMod.parseKiroUsageLimits(p5, kiroNowMs())[0].capacity.used_pct, 25);

  const p6 = kiroBasePayload();
  const b6 = kiroBreakdownOf(p6);
  delete b6.currentOveragesWithPrecision;
  delete b6.currentUsageWithPrecision;
  delete b6.usageLimitWithPrecision;
  b6.usageLimit = 10000;
  b6.currentUsage = 2600;
  b6.currentOverages = 100;
  assert.equal(kiroMod.parseKiroUsageLimits(p6, kiroNowMs())[0].capacity.used_pct, 25);
});

test('kiro: matrix 3 scientific-notation epoch seconds, root fallback, precedence, invalid reset', () => {
  const pA = kiroBasePayload();
  kiroBreakdownOf(pA).nextDateReset = '1.7882208E9';
  const rA = kiroMod.parseKiroUsageLimits(pA, kiroNowMs());
  assert.equal(rA[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(rA[0].capacity.resets_at, new Date(1788220800000).toISOString());
  assert.equal(rA[0].capacity.reset_in_seconds, 3600);
  assert.equal(rA[0].renewal?.at, '2026-09-01T00:00:00.000Z');

  const pB = kiroBasePayload();
  delete kiroBreakdownOf(pB).nextDateReset;
  pB.nextDateReset = '1.7882208E9';
  const rB = kiroMod.parseKiroUsageLimits(pB, kiroNowMs());
  assert.equal(rB[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(rB[0].capacity.reset_in_seconds, 3600);

  const pC = kiroBasePayload();
  pC.nextDateReset = 1788224400;
  kiroBreakdownOf(pC).nextDateReset = 1788220800;
  const rC = kiroMod.parseKiroUsageLimits(pC, kiroNowMs());
  assert.equal(rC[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(rC[0].capacity.reset_in_seconds, 3600);

  const pD = kiroBasePayload();
  delete kiroBreakdownOf(pD).nextDateReset;
  delete pD.nextDateReset;
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pD, kiroNowMs()),
    'Kiro monthly reset timestamp missing or invalid',
  );

  const pE = kiroBasePayload();
  kiroBreakdownOf(pE).nextDateReset = 1788220800000;
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pE, kiroNowMs()),
    'Kiro monthly reset timestamp missing or invalid',
  );

  const pF = kiroBasePayload();
  kiroBreakdownOf(pF).nextDateReset = 999999999;
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pF, kiroNowMs()),
    'Kiro monthly reset timestamp missing or invalid',
  );
});

test('kiro: matrix 4 missing/non-unique CREDIT breakdown and invalid limits return lone kiro-usage', () => {
  const schemaReason = 'Kiro usage response schema mismatch';
  const limitsReason = 'Kiro monthly credit usage/limit invalid';

  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits({ usageBreakdownList: [] }, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(
      { usageBreakdownList: [{ resourceType: 'FLOW', usageLimit: 100, currentUsage: 10, nextDateReset: 1788220800 }] },
      kiroNowMs(),
    ),
    schemaReason,
  );

  const pTwo = kiroBasePayload();
  const baseB = kiroBreakdownOf(pTwo);
  pTwo.usageBreakdownList = [baseB, { ...baseB }];
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pTwo, kiroNowMs()), schemaReason);

  const pNoList = kiroBasePayload();
  delete pNoList.usageBreakdownList;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pNoList, kiroNowMs()), schemaReason);

  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits({ usageBreakdownList: 'bad' }, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(null, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(undefined, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(42, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits('not-an-object', kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits([], kiroNowMs()), schemaReason);

  const pZero = kiroBasePayload();
  const bZero = kiroBreakdownOf(pZero);
  bZero.usageLimitWithPrecision = 0;
  bZero.usageLimit = 0;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pZero, kiroNowMs()), limitsReason);

  const pNeg = kiroBasePayload();
  const bNeg = kiroBreakdownOf(pNeg);
  bNeg.currentUsageWithPrecision = 100;
  bNeg.currentOveragesWithPrecision = 500;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pNeg, kiroNowMs()), limitsReason);

  const pMissingUsed = kiroBasePayload();
  const bMissingUsed = kiroBreakdownOf(pMissingUsed);
  delete bMissingUsed.currentUsageWithPrecision;
  delete bMissingUsed.currentUsage;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pMissingUsed, kiroNowMs()), limitsReason);

  const pCoexist = kiroBasePayload();
  const bCoexist = kiroBreakdownOf(pCoexist);
  pCoexist.usageBreakdownList = [
    bCoexist,
    { resourceType: 'FLOW', usageLimit: 999, currentUsage: 999 },
  ];
  const coexistRows = kiroMod.parseKiroUsageLimits(pCoexist, kiroNowMs());
  assert.equal(coexistRows.length, 2);
  assert.equal(coexistRows[0].model_id, 'kiro-monthly');
  assert.equal(coexistRows[0].capacity.used_pct, 100);
  assert.equal(coexistRows[1].model_id, 'kiro-overage');
});

test('kiro: card spec declares monthly optional false and overage optional true, hidden metadata, SCRAPERS', () => {
  const card = kiroTestCard();
  assert.equal(card.id, 'kiro');
  assert.equal(card.label, 'Kiro');
  assert.equal(card.company, 'AWS');
  assert.equal(card.shown, false);
  assert.equal(card.url, 'https://app.kiro.dev');
  assert.equal(card.website, 'https://aws.amazon.com');
  assert.equal(card.palette, 'indigo');
  assert.equal(card.order, 170);
  assert.deepEqual(card.aliases, ['kiro', 'aws kiro']);
  assert.doesNotMatch(card.notes ?? '', /quota shown in the app only/i);
  assert.match(card.notes ?? '', /KIRO_API_KEY/);

  assert.deepEqual(
    card.windows.map((w) => ({
      id: w.id,
      label: w.label,
      kind: w.kind,
      tier: w.tier,
      hours: w.hours,
      optional: w.optional,
      display: w.display,
    })),
    [
      { id: 'kiro-monthly', label: 'Monthly credits', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: false, display: 'percent' },
      { id: 'kiro-overage', label: 'Overage', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );

  assert.equal(typeof SCRAPERS['kiro'], 'function');
  assert.equal(SCRAPERS['kiro'], kiroMod.scrapeKiro);

  const pNoOverage = kiroBasePayload();
  delete kiroBreakdownOf(pNoOverage).overageCharges;
  const rowsNoOverage = kiroMod.parseKiroUsageLimits(pNoOverage, kiroNowMs());
  assert.equal(rowsNoOverage.length, 1);
  assert.deepEqual(reconcileCardWindows(card, rowsNoOverage), rowsNoOverage);
  assert.equal(reconcileCardWindows(card, rowsNoOverage).length, 1);

  const synthFromEmpty = reconcileCardWindows(card, []);
  assert.equal(synthFromEmpty.length, 1);
  assert.equal(synthFromEmpty[0].model_id, 'kiro-monthly');
  assert.equal(synthFromEmpty[0].unavailable, true);

  const placeholder = kiroMod.parseKiroUsageLimits({ usageBreakdownList: [] }, kiroNowMs());
  assert.equal(reconcileCardWindows(card, placeholder), placeholder);
});

test('kiro: matrix 5 request contract — URL, POST, headers, body without profileArn, timeout, as-is result', async () => {
  const fakeKey = 'ksk_test_fake';
  const mock = kiroMakeFetch(() => kiroBasePayload());
  const res = await kiroMod.scrapeKiro({
    fetchJson: mock.fetchJson,
    env: { KIRO_API_KEY: ` ${fakeKey} ` },
    nowMs: () => kiroNowMs(),
  });

  assert.equal(mock.calls.length, 1);
  const call = mock.calls[0];
  assert.equal(call.url, 'https://q.us-east-1.amazonaws.com/');
  assert.equal(new URL(call.url).host, 'q.us-east-1.amazonaws.com');
  assert.equal(new URL(call.url).pathname, '/');
  assert.ok(!call.url.includes(fakeKey));
  assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.equal(call.init?.method, 'POST');
  assert.equal(call.init?.redirect, 'manual');
  assert.deepEqual(call.init?.headers, {
    'Content-Type': 'application/x-amz-json-1.0',
    'X-Amz-Target': 'AmazonCodeWhispererService.GetUsageLimits',
    tokentype: 'API_KEY',
    Authorization: 'Bearer ksk_test_fake',
  });
  assert.equal(typeof call.init?.body, 'string');
  const parsedBody = JSON.parse(String(call.init?.body)) as Record<string, unknown>;
  assert.deepEqual(parsedBody, { origin: 'AI_EDITOR', resourceType: 'AGENTIC_REQUEST' });
  assert.equal('profileArn' in parsedBody, false);

  assert.deepEqual(res, kiroMod.parseKiroUsageLimits(kiroBasePayload(), kiroNowMs()));

  const secondKey = 'fake-kiro-secret-999';
  const res2 = await kiroMod.scrapeKiro({
    fetchJson: mock.fetchJson,
    env: { KIRO_API_KEY: fakeKey, KIRO_API_KEY_2: secondKey },
    nowMs: () => kiroNowMs(),
  });
  assert.equal(mock.calls.length, 2);
  assert.ok(!JSON.stringify(mock.calls[1].init?.headers).includes(secondKey));
  assert.ok(!JSON.stringify(res2).includes(fakeKey));
  assert.ok(!JSON.stringify(res2).includes(secondKey));

  const mockBad = kiroMakeFetch(() => ({ usageBreakdownList: [] }));
  const rBad = await kiroMod.scrapeKiro({
    fetchJson: mockBad.fetchJson,
    env: { KIRO_API_KEY: fakeKey },
    nowMs: () => kiroNowMs(),
  });
  kiroAssertPlaceholder(rBad, 'Kiro usage response schema mismatch');
});

test('kiro: matrix 6 missing key zero fetches and 401/403/429/500/timeout secrecy without retries', async () => {
  const missingFetch = kiroMakeFetch(() => {
    throw new Error('transport must not be called');
  });
  const noKey1 = await kiroMod.scrapeKiro({ fetchJson: missingFetch.fetchJson, env: {} });
  kiroAssertPlaceholder(noKey1, 'set KIRO_API_KEY from app.kiro.dev API Keys');
  const noKey2 = await kiroMod.scrapeKiro({ fetchJson: missingFetch.fetchJson, env: { KIRO_API_KEY: '   ' } });
  kiroAssertPlaceholder(noKey2, 'set KIRO_API_KEY from app.kiro.dev API Keys');
  assert.equal(missingFetch.calls.length, 0);

  const fakeKey = 'fake-kiro-secret-999';
  const endpoint = 'https://q.us-east-1.amazonaws.com/';
  const cases: Array<{ label: string; err: unknown; reason: string }> = [
    {
      label: '401',
      err: new scraperBase.HttpError(401, endpoint, `denied body ${fakeKey}`),
      reason: 'Kiro key rejected (HTTP 401/403)',
    },
    {
      label: '403',
      err: new scraperBase.HttpError(403, endpoint, `forbidden body ${fakeKey}`),
      reason: 'Kiro key rejected (HTTP 401/403)',
    },
    {
      label: '429-with-retry-after',
      err: new scraperBase.HttpError(429, endpoint, `slow down ${fakeKey}`, 45),
      reason: 'Kiro quota rate limited (HTTP 429) — retry after 45s',
    },
    {
      label: '429-no-retry-after',
      err: new scraperBase.HttpError(429, endpoint, `slow down ${fakeKey}`),
      reason: 'Kiro quota rate limited (HTTP 429)',
    },
    {
      label: '500',
      err: new scraperBase.HttpError(500, endpoint, `service exploded ${fakeKey}`),
      reason: 'Kiro quota request failed (HTTP 500)',
    },
    {
      label: '302-http-error',
      err: new scraperBase.HttpError(302, endpoint, `redirect ${fakeKey}`),
      reason: 'Kiro quota returned an unexpected redirect (HTTP 302) — refused to follow',
    },
    {
      label: 'network-error',
      err: new Error(`network socket failed carrying bearer ${fakeKey}`),
      reason: 'Kiro quota request failed or timed out',
    },
    {
      label: 'abort-timeout',
      err: Object.assign(new Error(`aborted request ${fakeKey}`), { name: 'AbortError' }),
      reason: 'Kiro quota request failed or timed out',
    },
  ];

  for (const item of cases) {
    const mock = kiroMakeFetch(() => {
      throw item.err;
    });
    const r = await kiroMod.scrapeKiro({
      fetchJson: mock.fetchJson,
      env: { KIRO_API_KEY: fakeKey },
      nowMs: () => kiroNowMs(),
    });
    kiroAssertPlaceholder(r, item.reason);
    assert.equal(mock.calls.length, 1, `${item.label} must not retry`);
    assert.ok(!JSON.stringify(r).includes(fakeKey), `${item.label} leaked fake key`);
    assert.ok(!r[0].notes?.includes(fakeKey));
  }
});

test('kiro: matrix 6 real httpJsonMeta stubbed global fetch enforces manual redirect and single 429 call', async () => {
  const fakeKey = 'fake-kiro-secret-999';
  const env = { KIRO_API_KEY: fakeKey };
  const originalFetch = globalThis.fetch;
  try {
    const urls302: string[] = [];
    const inits302: Array<RequestInit | undefined> = [];
    globalThis.fetch = (async (url: unknown, init?: RequestInit) => {
      urls302.push(String(url));
      inits302.push(init);
      return new Response(`redirect body ${fakeKey}`, {
        status: 302,
        headers: { location: 'https://evil.example.com/steal' },
      });
    }) as typeof fetch;
    const r302 = await kiroMod.scrapeKiro({ env, nowMs: () => kiroNowMs() });
    assert.equal(urls302.length, 1);
    assert.deepEqual(urls302, ['https://q.us-east-1.amazonaws.com/']);
    assert.equal(inits302[0]?.redirect, 'manual');
    assert.ok(inits302[0]?.signal instanceof AbortSignal);
    kiroAssertPlaceholder(r302);
    assert.ok(r302[0].unavailable_reason?.includes('302'));
    assert.match(r302[0].unavailable_reason ?? '', /redirect/);
    assert.ok(!JSON.stringify(r302).includes(fakeKey));

    let calls429 = 0;
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      calls429 += 1;
      assert.equal(init?.redirect, 'manual');
      return new Response(`slow down ${fakeKey}`, {
        status: 429,
        headers: { 'Retry-After': '30' },
      });
    }) as typeof fetch;
    const r429 = await kiroMod.scrapeKiro({ env, nowMs: () => kiroNowMs() });
    assert.equal(calls429, 1);
    kiroAssertPlaceholder(r429, 'Kiro quota rate limited (HTTP 429) — retry after 30s');
    assert.ok(!JSON.stringify(r429).includes(fakeKey));

    let callsBadJson = 0;
    globalThis.fetch = (async () => {
      callsBadJson += 1;
      return new Response(`not json ${fakeKey}`, {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      });
    }) as typeof fetch;
    const rJson = await kiroMod.scrapeKiro({ env, nowMs: () => kiroNowMs() });
    assert.equal(callsBadJson, 1);
    kiroAssertPlaceholder(rJson, 'Kiro quota request failed or timed out');
    assert.ok(!JSON.stringify(rJson).includes(fakeKey));
    assert.ok(!rJson[0].unavailable_reason?.includes('not json'));
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('kiro: matrix 7 bonuses clamp+label and notes summary, bonus expiry never reset, over-limit rules', () => {
  const nowMs = kiroNowMs();
  const pBonus = kiroBasePayload();
  const bBonus = kiroBreakdownOf(pBonus);
  bBonus.currentUsageWithPrecision = 12000;
  bBonus.currentOveragesWithPrecision = 0;
  bBonus.bonuses = [
    {
      displayName: 'Add-on credits',
      currentUsage: 2000,
      currentUsageWithPrecision: 2000.5,
      usageLimit: 5000,
      usageLimitWithPrecision: 5000,
      expiresAt: 1819776000,
    },
  ];
  const rows = kiroMod.parseKiroUsageLimits(pBonus, nowMs);
  assert.equal(rows[0].model_id, 'kiro-monthly');
  const monthly = rows[0];
  assert.equal(monthly.capacity.used_pct, 100);
  assert.ok(monthly.capacity.used_pct <= 100);
  assert.equal(monthly.capacity.limit_label, '12000 / 10000 credits · KIRO POWER (includes bonus credits)');
  assert.equal(
    monthly.notes,
    'KIRO POWER monthly credits (plan-only excludes overage); Bonus packs (independent expiry, not monthly reset): Add-on credits: 2000.5 / 5000 credits, expires 2027-09-01T05:20:00.000Z',
  );
  assert.equal(monthly.capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.notEqual(monthly.capacity.resets_at, '2027-09-01T05:20:00.000Z');
  assert.equal(monthly.renewal?.at, '2026-09-01T00:00:00.000Z');
  assert.equal(monthly.renewal?.cycle, 'monthly');
  assert.equal(monthly.renewal?.plan, 'KIRO POWER');

  const card = kiroTestCard();
  const finalized = finalizeBuckets(rows, kiroSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));

  const pUnder = kiroBasePayload();
  const bUnder = kiroBreakdownOf(pUnder);
  bUnder.currentUsageWithPrecision = 2500;
  bUnder.currentOveragesWithPrecision = 0;
  bUnder.bonuses = bBonus.bonuses;
  const rUnder = kiroMod.parseKiroUsageLimits(pUnder, nowMs);
  assert.equal(rUnder[0].capacity.used_pct, 25);
  assert.equal(rUnder[0].capacity.limit_label, '2500 / 10000 credits · KIRO POWER');
  assert.ok(rUnder[0].notes?.includes('Add-on credits'));
  assert.equal(rUnder[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');

  bBonus.currentUsageWithPrecision = 12000;
  bBonus.bonuses = [];
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pBonus, nowMs),
    'Kiro plan usage exceeds monthly limit without bonus credits',
  );

  delete bBonus.bonuses;
  const noBonuses = kiroMod.parseKiroUsageLimits(pBonus, nowMs);
  kiroAssertPlaceholder(
    noBonuses,
    'Kiro plan usage exceeds monthly limit without bonus credits',
  );
  assert.ok(!JSON.stringify(noBonuses).includes('"used_pct":120'));
});

test('kiro: overage optional emission conditions and subscriptionTitle paths', () => {
  const nowMs = kiroNowMs();

  const pAbsent = kiroBasePayload();
  delete kiroBreakdownOf(pAbsent).overageCharges;
  assert.equal(kiroMod.parseKiroUsageLimits(pAbsent, nowMs).length, 1);

  const pNeg = kiroBasePayload();
  kiroBreakdownOf(pNeg).overageCharges = -1;
  assert.equal(kiroMod.parseKiroUsageLimits(pNeg, nowMs).length, 1);

  const pBad = kiroBasePayload();
  kiroBreakdownOf(pBad).overageCharges = 'abc';
  assert.equal(kiroMod.parseKiroUsageLimits(pBad, nowMs).length, 1);

  const pZero = kiroBasePayload();
  const bZero = kiroBreakdownOf(pZero);
  bZero.overageCharges = 0;
  delete bZero.overageCapWithPrecision;
  delete bZero.overageCap;
  delete bZero.overageRate;
  pZero.overageConfiguration = { overageStatus: 'DISABLED' };
  const rZero = kiroMod.parseKiroUsageLimits(pZero, nowMs);
  assert.equal(rZero.length, 2);
  assert.equal(rZero[1].model_id, 'kiro-overage');
  assert.equal(rZero[1].capacity.spend_usd, 0);
  assert.equal(rZero[1].capacity.backup_enabled, undefined);
  assert.equal(rZero[1].capacity.limit_label, undefined);
  assert.equal(rZero[1].notes, 'Overage billing status: DISABLED (postpaid spend, not prepaid backup)');
  assert.equal(usableBackup(enrichBucket(rZero[1])), false);

  const pNoStatus = kiroBasePayload();
  delete pNoStatus.overageConfiguration;
  const rNoStatus = kiroMod.parseKiroUsageLimits(pNoStatus, nowMs);
  assert.equal(rNoStatus[1].notes, 'Overage billing status: UNKNOWN (postpaid spend, not prepaid backup)');

  const pBothTitles = kiroBasePayload();
  pBothTitles.subscriptionTitle = 'ROOT TITLE';
  assert.equal(kiroMod.parseKiroUsageLimits(pBothTitles, nowMs)[0].renewal?.plan, 'KIRO POWER');

  const pRootOnly = kiroBasePayload();
  delete (pRootOnly.subscriptionInfo as Record<string, unknown>).subscriptionTitle;
  pRootOnly.subscriptionTitle = 'KIRO PRO';
  const rRoot = kiroMod.parseKiroUsageLimits(pRootOnly, nowMs);
  assert.equal(rRoot[0].renewal?.plan, 'KIRO PRO');
  assert.equal(rRoot[0].capacity.limit_label, '10000 / 10000 credits · KIRO PRO');

  const pBlank = kiroBasePayload();
  (pBlank.subscriptionInfo as Record<string, unknown>).subscriptionTitle = '   ';
  pBlank.subscriptionTitle = '   ';
  const rBlank = kiroMod.parseKiroUsageLimits(pBlank, nowMs);
  assert.equal(rBlank[0].renewal?.plan, undefined);
  assert.equal(rBlank[0].renewal && 'plan' in rBlank[0].renewal, false);
  assert.equal(rBlank[0].renewal?.cycle, 'monthly');
  assert.equal(rBlank[0].renewal?.source, 'provider_api');
  assert.equal(rBlank[0].capacity.limit_label, '10000 / 10000 credits · Kiro');
});

// -----------------------------------------------------------------------------
// WP-04 Ollama Cloud: monthly USD credits, legacy pools, purchased wallet
// -----------------------------------------------------------------------------
import * as ollamaCloudMod from '../src/scraper/providers/ollama-cloud.js';

interface OllamaCloudCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function ollamaCloudNowMs(): number {
  return Date.parse('2026-10-15T09:30:00Z') - 7200_000;
}

function ollamaCloudModernPayload(): Record<string, unknown> {
  return {
    included: {
      balance_usd: 72.5,
      allowance_usd: 100,
      period: { from: '2026-09-15T09:30:00Z', until: '2026-10-15T09:30:00Z' },
    },
    purchased: { balance_usd: 25 },
  };
}

function ollamaCloudLegacyPayload(): Record<string, unknown> {
  return {
    included: {
      session: { remaining_percent: 75, resets_at: '2026-10-01T07:00:00Z' },
      weekly: { remaining_percent: 40, resets_at: '2026-10-05T00:00:00Z' },
    },
    purchased: { balance_usd: 25 },
  };
}

function ollamaCloudTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/ollama-cloud.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/ollama-cloud.json',
  };
}

function ollamaCloudSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'ollama-cloud' ? card : undefined);
}

function ollamaCloudMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: OllamaCloudCallRecord[] } {
  const calls: OllamaCloudCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function ollamaCloudAssertPlaceholder(
  rows: ReturnType<typeof ollamaCloudMod.parseOllamaBalance>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'ollama-balance');
  assert.equal(rows[0].provider, 'ollama-cloud');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].tier_type, 'periodic_fixed');
  assert.equal(rows[0].account, undefined);
  assert.ok(!['ollama-monthly', 'ollama-session', 'ollama-weekly', 'ollama-purchased'].includes(rows[0].model_id));
  if (expectedReason !== undefined) {
    assert.equal(rows[0].unavailable_reason, expectedReason);
  } else {
    assert.ok((rows[0].unavailable_reason ?? '').length > 0);
  }
}

test('ollama-cloud: matrix 1 modern credit plan math, labels, schema, headroom and backup', () => {
  const nowMs = ollamaCloudNowMs();
  const rows = ollamaCloudMod.parseOllamaBalance(ollamaCloudModernPayload(), nowMs);
  assert.equal(rows.length, 2);
  const monthly = rows.find((b) => b.model_id === 'ollama-monthly');
  const purchased = rows.find((b) => b.model_id === 'ollama-purchased');
  assert.ok(monthly);
  assert.ok(purchased);

  assert.equal(monthly.provider, 'ollama-cloud');
  assert.equal(monthly.account, undefined);
  assert.equal(monthly.tier_type, 'periodic_fixed');
  assert.equal(monthly.window_label, 'Monthly credits');
  assert.equal(monthly.capacity.used_pct, 27.5);
  assert.equal(monthly.capacity.resets_at, '2026-10-15T09:30:00.000Z');
  assert.equal(monthly.capacity.reset_in_seconds, 7200);
  assert.equal(monthly.capacity.limit_label, '$72.50 of $100.00 left');
  assert.equal(monthly.capacity.limit_label?.includes('$72.50'), true);
  assert.equal(monthly.capacity.limit_label?.includes('$100.00'), true);
  assert.equal('balance_usd' in monthly.capacity, false);
  assert.equal(monthly.capacity.limit_window_hours, undefined);
  assert.equal(monthly.renewal, undefined);
  assert.equal(monthly.last_updated, new Date(nowMs).toISOString());

  assert.equal(purchased.tier_type, 'metered');
  assert.equal(purchased.capacity.balance_usd, 25);
  assert.equal(purchased.capacity.backup_enabled, true);
  assert.equal(purchased.notes, 'Drawn after included credits; unexpired credits only');
  assert.equal('resets_at' in purchased.capacity, false);
  assert.equal(purchased.renewal, undefined);

  const card = ollamaCloudTestCard();
  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 2);
  const finalized = finalizeBuckets(reconciled, ollamaCloudSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));

  const finMonthly = finalized.find((b) => b.model_id === 'ollama-monthly');
  const finPurchased = finalized.find((b) => b.model_id === 'ollama-purchased');
  assert.ok(finMonthly);
  assert.ok(finPurchased);
  assert.equal(usableBackup(finPurchased), true);
  assert.equal(accountHasHeadroom(card, finalized), true);
  assert.equal(nextPickEligible(ollamaCloudSpecFor(card), finalized)(finMonthly), true);
});

test('ollama-cloud: matrix 2 legacy session and weekly invert remaining percent and preserve resets_at', () => {
  const nowMs = Date.parse('2026-10-01T05:00:00Z');
  const rows = ollamaCloudMod.parseOllamaBalance(ollamaCloudLegacyPayload(), nowMs);
  assert.equal(rows.length, 3);
  const session = rows.find((b) => b.model_id === 'ollama-session');
  const weekly = rows.find((b) => b.model_id === 'ollama-weekly');
  assert.ok(session);
  assert.ok(weekly);

  assert.equal(session.capacity.used_pct, 25);
  assert.equal(session.window_label, 'Session');
  assert.equal(session.capacity.resets_at, '2026-10-01T07:00:00.000Z');
  assert.equal(session.capacity.reset_in_seconds, 7200);
  assert.notEqual(session.capacity.reset_in_seconds, 5 * 3600);
  assert.equal(session.capacity.limit_window_hours, 5);
  assert.equal(session.renewal, undefined);

  assert.equal(weekly.capacity.used_pct, 60);
  assert.equal(weekly.window_label, 'Weekly');
  assert.equal(weekly.capacity.resets_at, '2026-10-05T00:00:00.000Z');
  assert.equal(weekly.capacity.reset_in_seconds, Math.round((Date.parse('2026-10-05T00:00:00Z') - nowMs) / 1000));
  assert.equal(weekly.capacity.limit_window_hours, 168);

  const card = ollamaCloudTestCard();
  const finalized = finalizeBuckets(reconcileCardWindows(card, rows), ollamaCloudSpecFor(card));
  assert.equal(accountHasHeadroom(card, finalized), true);

  const spentWeekly = ollamaCloudLegacyPayload();
  ((spentWeekly.included as Record<string, unknown>).weekly as Record<string, unknown>).remaining_percent = 0;
  const spentRows = finalizeBuckets(
    ollamaCloudMod.parseOllamaBalance(spentWeekly, nowMs),
    ollamaCloudSpecFor(card),
  );
  const spentWeeklyRow = spentRows.find((b) => b.model_id === 'ollama-weekly');
  assert.ok(spentWeeklyRow);
  assert.equal(spentWeeklyRow.capacity.used_pct, 100);
  assert.equal(accountHasHeadroom(card, spentRows), false);
  const spentSessionRow = spentRows.find((b) => b.model_id === 'ollama-session');
  assert.ok(spentSessionRow);
  assert.equal(spentSessionRow.routing_priority, 999);
});

test('ollama-cloud: malformed present legacy pool emits declared unavailable row without hiding valid sibling', () => {
  const nowMs = Date.parse('2026-10-01T05:00:00Z');
  const payload = ollamaCloudLegacyPayload();
  const inc = payload.included as Record<string, unknown>;
  (inc.session as Record<string, unknown>).remaining_percent = 105;
  delete (payload as Record<string, unknown>).purchased;
  const rows = ollamaCloudMod.parseOllamaBalance(payload, nowMs);
  assert.deepEqual(rows.map((b) => b.model_id).sort(), ['ollama-session', 'ollama-weekly']);
  const sessionRows = rows.filter((b) => b.model_id === 'ollama-session');
  assert.equal(sessionRows[0].unavailable, true);
  assert.ok((sessionRows[0].unavailable_reason ?? '').length > 0);
  const weeklyRow = rows.find((b) => b.model_id === 'ollama-weekly');
  assert.ok(weeklyRow);
  assert.equal(weeklyRow.capacity.used_pct, 60);

  const badSessionType = ollamaCloudLegacyPayload();
  (badSessionType.included as Record<string, unknown>).session = 'corrupt';
  delete (badSessionType as Record<string, unknown>).purchased;
  const r2 = ollamaCloudMod.parseOllamaBalance(badSessionType, nowMs);
  assert.deepEqual(r2.map((b) => b.model_id).sort(), ['ollama-session', 'ollama-weekly']);
  const card = ollamaCloudTestCard();
  const reconciled = reconcileCardWindows(card, r2);
  assert.equal(reconciled.length, 2);
  assert.equal(reconciled.some((b) => b.model_id === 'ollama-monthly'), false);
});

test('ollama-cloud: matrix 3 zero allowance and matrix 5 invalid modern math yield lone ollama-balance placeholder', async () => {
  const nowMs = ollamaCloudNowMs();
  const payg = { included: { allowance_usd: 0, balance_usd: 0 }, purchased: { balance_usd: 0 } };
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(payg, nowMs), []);

  const overBalWithWallet = ollamaCloudModernPayload();
  (overBalWithWallet.included as Record<string, unknown>).balance_usd = 130;
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(overBalWithWallet, nowMs).map((b) => b.model_id), ['ollama-purchased']);

  const overBal = ollamaCloudModernPayload();
  (overBal.included as Record<string, unknown>).balance_usd = 130;
  overBal.purchased = { balance_usd: 0 };
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(overBal, nowMs), []);

  const noUntil = ollamaCloudModernPayload();
  delete ((noUntil.included as Record<string, unknown>).period as Record<string, unknown>).until;
  delete noUntil.purchased;
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(noUntil, nowMs), []);
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(null, nowMs), []);
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance('bad', nowMs), []);

  const noAllowanceReason = 'Ollama balance reported no included allowance or funded credits';
  const invalidIncludedReason = 'Ollama balance reported an invalid included balance or reset period';
  const card = ollamaCloudTestCard();
  for (const [payload, reason] of [
    [payg, noAllowanceReason],
    [overBal, invalidIncludedReason],
    [noUntil, invalidIncludedReason],
  ] as const) {
    const mock = ollamaCloudMakeFetch(() => payload);
    const res = await ollamaCloudMod.scrapeOllamaCloud({
      fetchJson: mock.fetchJson,
      env: { OLLAMA_API_KEY: 'ollama_test_fake_key_payg' },
      nowMs: () => nowMs,
      caches: ollamaCloudMod.createOllamaCaches(),
    });
    ollamaCloudAssertPlaceholder(res, reason);
    assert.equal(mock.calls.length, 1);
    assert.equal(reconcileCardWindows(card, res), res);
    assert.equal(res[0].unavailable_reason?.includes('ollama_test_fake_key_payg'), false);
  }

  const emptyMock = ollamaCloudMakeFetch(() => payg);
  const emptyCaches = ollamaCloudMod.createOllamaCaches();
  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: emptyMock.fetchJson, env: { OLLAMA_API_KEY: 'k_empty' }, nowMs: () => nowMs, caches: emptyCaches });
  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: emptyMock.fetchJson, env: { OLLAMA_API_KEY: 'k_empty' }, nowMs: () => nowMs, caches: emptyCaches });
  assert.equal(emptyMock.calls.length, 2, 'empty placeholder responses are never cached');

  const zeroAllowanceFundedWallet = {
    included: { allowance_usd: 0, balance_usd: 0 },
    purchased: { balance_usd: 15 },
  };
  const walletRows = ollamaCloudMod.parseOllamaBalance(zeroAllowanceFundedWallet, nowMs);
  assert.equal(walletRows.length, 1);
  assert.equal(walletRows[0].model_id, 'ollama-purchased');
  assert.equal(walletRows[0].capacity.balance_usd, 15);
});

test('ollama-cloud: matrix 4 zero or negative purchased omitted and never a usable backup', () => {
  const nowMs = ollamaCloudNowMs();
  for (const value of [0, -3, 'bad']) {
    const payload = ollamaCloudModernPayload();
    (payload.purchased as Record<string, unknown>).balance_usd = value;
    const rows = ollamaCloudMod.parseOllamaBalance(payload, nowMs);
    assert.deepEqual(rows.map((b) => b.model_id), ['ollama-monthly']);
    assert.equal(rows.some((b) => !b.unavailable && b.tier_type === 'metered' && b.capacity.balance_usd === 0), false);
    const card = ollamaCloudTestCard();
    const finalized = finalizeBuckets(rows, ollamaCloudSpecFor(card));
    assert.equal(finalized.some((b) => usableBackup(b)), false);
  }

  const noPurchased = ollamaCloudModernPayload();
  delete noPurchased.purchased;
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(noPurchased, nowMs).map((b) => b.model_id), ['ollama-monthly']);

  const precise = ollamaCloudModernPayload();
  (precise.purchased as Record<string, unknown>).balance_usd = 25.123456;
  const preciseRow = ollamaCloudMod.parseOllamaBalance(precise, nowMs).find((b) => b.model_id === 'ollama-purchased');
  assert.ok(preciseRow);
  assert.equal(preciseRow.capacity.balance_usd, 25.1235);
});

test('ollama-cloud: card JSON identity, windows, SCRAPERS entry, local ollama untouched and partial reconcile', () => {
  const card = ollamaCloudTestCard();
  assert.equal(card.id, 'ollama-cloud');
  assert.equal(card.label, 'Ollama Cloud');
  assert.equal(card.company, 'Ollama');
  assert.equal(card.url, 'https://ollama.com/settings');
  assert.equal(card.website, 'https://ollama.com');
  assert.equal(card.palette, 'amber');
  assert.equal(card.order, 442);
  assert.deepEqual(card.aliases, ['ollama cloud', 'ollama turbo', 'ollama pro cloud']);
  assert.equal(card.shown, false);
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.usage, {});
  assert.deepEqual(
    card.windows.map((w) => ({
      id: w.id,
      label: w.label,
      kind: w.kind,
      tier: w.tier,
      hours: w.hours,
      optional: w.optional,
      display: w.display,
    })),
    [
      { id: 'ollama-monthly', label: 'Monthly credits', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'ollama-session', label: 'Session', kind: 'five_hour', tier: 'periodic_fixed', hours: 5, optional: true, display: 'percent' },
      { id: 'ollama-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, optional: true, display: 'percent' },
      { id: 'ollama-purchased', label: 'Purchased credits', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );

  const localOllama = CardSpecSchema.parse(
    JSON.parse(kiroFs.readFileSync(new URL('../config/cards/ollama.json', import.meta.url), 'utf8')),
  );
  assert.equal(localOllama.id, 'ollama');
  assert.deepEqual(localOllama.aliases, ['ollama', 'local models']);
  assert.deepEqual(localOllama.windows, []);
  assert.equal(localOllama.shown, false);

  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.equal(SCRAPERS['ollama-cloud'], ollamaCloudMod.scrapeOllamaCloud);
  assert.equal(SCRAPERS['ollama'], undefined);

  const monthlyOnly = ollamaCloudMod.parseOllamaBalance(ollamaCloudModernPayload(), ollamaCloudNowMs()).filter(
    (b) => b.model_id === 'ollama-monthly',
  );
  const reconciledPartial = reconcileCardWindows(card, monthlyOnly);
  assert.equal(reconciledPartial.length, 1);
  assert.equal(reconciledPartial[0].model_id, 'ollama-monthly');
});

test('ollama-cloud: matrix 6 direct key path sends Bearer only to ollama.com /api/balance with manual redirect', async () => {
  const fakeKey = 'ollama_test_fake_key_direct';
  const mock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  const rows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: `  ${fakeKey}  `, OLLAMA_HOST: 'http://127.0.0.1:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(rows.length, 2);
  assert.equal(mock.calls.length, 1);
  const call = mock.calls[0];
  assert.equal(call.url, 'https://ollama.com/api/balance');
  assert.equal(call.url.endsWith('/api/balance'), true);
  assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.equal(call.init?.method, 'GET');
  assert.equal(call.init?.redirect, 'manual');
  assert.deepEqual(call.init?.headers, {
    Authorization: `Bearer ${fakeKey}`,
    Accept: 'application/json',
  });
  assert.equal(JSON.stringify(rows).includes(fakeKey), false);
  for (const r of rows) assert.equal(r.account, undefined);
});

test('ollama-cloud: matrix 6 normalizeOllamaHost and local fallback send no Authorization and handle 404 cleanly', async () => {
  assert.equal(ollamaCloudMod.normalizeOllamaHost(undefined), 'http://127.0.0.1:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('   '), 'http://127.0.0.1:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('http://localhost:11434/'), 'http://localhost:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('http://127.0.0.1:11434/base/'), 'http://127.0.0.1:11434/base');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('https://ollama.example.internal:11434///'), 'https://ollama.example.internal:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('ftp://localhost:11434'), undefined);
  assert.equal(ollamaCloudMod.normalizeOllamaHost('not a url'), undefined);
  assert.equal(ollamaCloudMod.normalizeOllamaHost('http://user:pw@localhost:11434'), undefined);

  const assertNoAuth = (init?: RequestInit): void => {
    const headers = (init?.headers ?? {}) as Record<string, string>;
    assert.deepEqual(headers, { Accept: 'application/json' });
    assert.equal(Object.keys(headers).some((k) => k.toLowerCase() === 'authorization'), false);
  };

  const localMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  const localRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: localMock.fetchJson,
    env: { OLLAMA_HOST: 'http://127.0.0.1:11434/' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(localRows.length, 2);
  assert.equal(localMock.calls.length, 1);
  assert.equal(localMock.calls[0].url, 'http://127.0.0.1:11434/api/balance');
  assertNoAuth(localMock.calls[0].init);

  const blankKeyMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: blankKeyMock.fetchJson,
    env: { OLLAMA_API_KEY: '   ' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(blankKeyMock.calls.length, 1);
  assert.equal(blankKeyMock.calls[0].url, 'http://127.0.0.1:11434/api/balance');
  assertNoAuth(blankKeyMock.calls[0].init);

  const badHostMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  const badHostRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: badHostMock.fetchJson,
    env: { OLLAMA_HOST: 'ftp://localhost:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(badHostMock.calls.length, 0);
  ollamaCloudAssertPlaceholder(badHostRows);

  const notFoundMock = ollamaCloudMakeFetch(() => {
    throw new scraperBase.HttpError(404, 'http://127.0.0.1:11434/api/balance', '404 page not found');
  });
  const nfRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: notFoundMock.fetchJson,
    env: { OLLAMA_HOST: 'http://127.0.0.1:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  ollamaCloudAssertPlaceholder(nfRows);
  assert.equal(notFoundMock.calls.length, 1);
  assert.ok((nfRows[0].unavailable_reason ?? '').includes('set OLLAMA_API_KEY or upgrade/sign in to local Ollama'));
  assertNoAuth(notFoundMock.calls[0].init);

  const netErrMock = ollamaCloudMakeFetch(() => {
    throw new Error('connect ECONNREFUSED 127.0.0.1:11434');
  });
  const netRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: netErrMock.fetchJson,
    env: { OLLAMA_HOST: 'http://127.0.0.1:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  ollamaCloudAssertPlaceholder(netRows);
  assert.equal(netErrMock.calls.length, 1);
  assert.ok((netRows[0].unavailable_reason ?? '').includes('OLLAMA_API_KEY'));
  assert.ok((netRows[0].unavailable_reason ?? '').toLowerCase().includes('local ollama proxy'));
});

test('ollama-cloud: matrix 6 >=60s cache TTL with fake clock refreshes at exact +60s and isolates credentials', async () => {
  let clock = ollamaCloudNowMs();
  let payload = ollamaCloudModernPayload();
  const mock = ollamaCloudMakeFetch(() => payload);
  const caches = ollamaCloudMod.createOllamaCaches();
  assert.equal(ollamaCloudMod.OLLAMA_BALANCE_CACHE_TTL_MS, 60_000);

  const r1 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 1);

  clock += 30_000;
  const r2 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 1);
  assert.deepEqual(r2.map((b) => [b.model_id, b.capacity.used_pct, b.capacity.balance_usd]), r1.map((b) => [b.model_id, b.capacity.used_pct, b.capacity.balance_usd]));

  r2[0].capacity.used_pct = 99;
  const r2b = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(r2b[0].capacity.used_pct, 27.5, 'caller mutation must not corrupt cached buckets');

  clock += 30_000;
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 2, 'exact +60s boundary refreshes (< TTL)');

  clock += 61_000;
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 3);

  payload = ollamaCloudLegacyPayload();
  const otherKeyRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_b' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 4, 'different key never shares cached balance');
  assert.equal(otherKeyRows.some((b) => b.model_id === 'ollama-session'), true);

  const sharedDefaultMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  let defaultClock = ollamaCloudNowMs();
  const d1 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: sharedDefaultMock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_default_cache_unique_key_7f3a' },
    nowMs: () => defaultClock,
  });
  defaultClock += 5_000;
  const d2 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: sharedDefaultMock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_default_cache_unique_key_7f3a' },
    nowMs: () => defaultClock,
  });
  assert.equal(d1.length, 2);
  assert.equal(d2.length, 2);
  assert.equal(sharedDefaultMock.calls.length, 1, 'omitted caches uses module-level defaultCaches');
});

test('ollama-cloud: matrix 7 429 with Retry-After 30 caches backoff without network for 30s', async () => {
  let clock = 1_800_000_000_000;
  let rateLimited = true;
  const mock = ollamaCloudMakeFetch(() => {
    if (rateLimited) {
      throw new scraperBase.HttpError(429, 'https://ollama.com/api/balance', 'rate limited secret body', 30);
    }
    return ollamaCloudModernPayload();
  });
  const caches = ollamaCloudMod.createOllamaCaches();
  const env = { OLLAMA_API_KEY: 'ollama_429_secret_key' };

  const r1 = await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: mock.fetchJson, env, nowMs: () => clock, caches });
  ollamaCloudAssertPlaceholder(r1, 'Ollama Cloud rate limit (HTTP 429) — retry in 30s');
  assert.ok(r1[0].unavailable_reason?.includes('rate limit'));
  assert.ok(r1[0].unavailable_reason?.includes('30'));
  assert.equal(mock.calls.length, 1);

  clock += 10_000;
  const r2 = await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: mock.fetchJson, env, nowMs: () => clock, caches });
  ollamaCloudAssertPlaceholder(r2, 'Ollama Cloud rate limit (HTTP 429) — retry in 30s');
  assert.equal(mock.calls.length, 1, 'second call inside Retry-After must not hit network');

  rateLimited = false;
  clock += 21_000;
  const r3 = await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: mock.fetchJson, env, nowMs: () => clock, caches });
  assert.equal(mock.calls.length, 2, 'after Retry-After window expires, next call fetches again');
  assert.equal(r3[0].model_id, 'ollama-monthly');
  assert.equal(JSON.stringify([r1, r2, r3]).includes('ollama_429_secret_key'), false);
});

test('ollama-cloud: matrix 7 plain 429 default backoff, 401/503/redirect/network failures never leak key or throw', async () => {
  const fakeKey = 'ollama_secret_key_999';
  let clock = 1_800_000_000_000;

  const plain429Mock = ollamaCloudMakeFetch(() => {
    throw new scraperBase.HttpError(429, 'https://ollama.com/api/balance', fakeKey);
  });
  const caches429 = ollamaCloudMod.createOllamaCaches();
  const q1 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: plain429Mock.fetchJson,
    env: { OLLAMA_API_KEY: fakeKey },
    nowMs: () => clock,
    caches: caches429,
  });
  ollamaCloudAssertPlaceholder(q1, 'Ollama Cloud rate limit (HTTP 429)');
  clock += 30_000;
  const q2 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: plain429Mock.fetchJson,
    env: { OLLAMA_API_KEY: fakeKey },
    nowMs: () => clock,
    caches: caches429,
  });
  ollamaCloudAssertPlaceholder(q2, 'Ollama Cloud rate limit (HTTP 429)');
  assert.equal(plain429Mock.calls.length, 1, 'plain 429 uses default 60s backoff');

  const cases: Array<{ status: number; expected: string }> = [
    { status: 401, expected: 'Ollama Cloud key rejected (HTTP 401)' },
    { status: 403, expected: 'Ollama Cloud account forbidden or suspended (HTTP 403)' },
    { status: 503, expected: 'Ollama Cloud balance request failed (HTTP 503)' },
    { status: 302, expected: 'Ollama Cloud balance request failed (HTTP 302)' },
  ];
  for (const c of cases) {
    const mock = ollamaCloudMakeFetch(() => {
      throw new scraperBase.HttpError(c.status, 'https://ollama.com/api/balance', `reflected ${fakeKey}`);
    });
    const res = await ollamaCloudMod.scrapeOllamaCloud({
      fetchJson: mock.fetchJson,
      env: { OLLAMA_API_KEY: fakeKey },
      nowMs: () => clock,
      caches: ollamaCloudMod.createOllamaCaches(),
    });
    ollamaCloudAssertPlaceholder(res, c.expected);
    assert.equal(mock.calls.length, 1, `HTTP ${c.status} must never auto-retry`);
    assert.equal(JSON.stringify(res).includes(fakeKey), false);
  }

  const netMock = ollamaCloudMakeFetch(() => {
    throw new Error(`network down with ${fakeKey}`);
  });
  const netRes = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: netMock.fetchJson,
    env: { OLLAMA_API_KEY: fakeKey },
    nowMs: () => clock,
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  ollamaCloudAssertPlaceholder(netRes, 'Ollama Cloud balance request failed or timed out');
  assert.equal(netMock.calls.length, 1);
  assert.equal(JSON.stringify(netRes).includes(fakeKey), false);
});

test('ollama-cloud: matrix 8 /api/me omitted — every call is GET on a URL ending /api/balance only', async () => {
  const log: OllamaCloudCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    log.push({ url, init, timeoutMs });
    if (url.includes('ollama.com')) return { data: ollamaCloudModernPayload(), status: 200, headers: new Headers() };
    return { data: ollamaCloudLegacyPayload(), status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  const caches = ollamaCloudMod.createOllamaCaches();

  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson, env: { OLLAMA_API_KEY: 'ollama_m8_key' }, nowMs: () => 1000, caches });
  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson, env: { OLLAMA_HOST: 'http://localhost:11434' }, nowMs: () => 1000, caches });

  const failingFetch = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    log.push({ url, init, timeoutMs });
    throw new scraperBase.HttpError(405, url, 'method not allowed');
  }) as typeof scraperBase.httpJsonMeta;
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: failingFetch,
    env: { OLLAMA_API_KEY: 'ollama_m8_key_2' },
    nowMs: () => 1000,
    caches,
  });

  assert.equal(log.length, 3);
  for (const entry of log) {
    assert.equal(entry.url.endsWith('/api/balance'), true, `unexpected URL ${entry.url}`);
    assert.equal(entry.init?.method, 'GET');
    assert.notEqual(entry.init?.method, 'POST');
    assert.equal(entry.url.includes('/api/me'), false);
    assert.equal(entry.url.includes('/api/usage'), false);
  }
});

// -----------------------------------------------------------------------------
// WP-05 Grok consumer (xai): billing pool, legacy cents, prepaid wallet, OIDC
// -----------------------------------------------------------------------------
import * as grokMod from '../src/scraper/providers/xai.js';

interface GrokCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function grokNowMs(): number {
  return Date.parse('2026-12-22T00:00:00.000Z') - 3600_000;
}

function grokWeeklyPayload(): Record<string, unknown> {
  return {
    config: {
      creditUsagePercent: 32.5,
      isUnifiedBillingUser: true,
      currentPeriod: {
        type: 'USAGE_PERIOD_TYPE_WEEKLY',
        start: '2026-12-15T00:00:00.000Z',
        end: '2026-12-22T00:00:00.000Z',
      },
    },
  };
}

function grokConfigOf(payload: Record<string, unknown>): Record<string, unknown> {
  return payload.config as Record<string, unknown>;
}

function grokTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/xai.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/xai.json',
  };
}

function grokSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'xai' ? card : undefined);
}

function grokMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: GrokCallRecord[] } {
  const calls: GrokCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function grokAssertPlaceholder(
  rows: ReturnType<typeof grokMod.parseGrokBilling>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  const b = rows[0];
  assert.equal(b.model_id, 'xai-billing');
  assert.equal(b.provider, 'xai');
  assert.equal(b.display_name, 'Grok');
  assert.equal(b.window_label, 'Billing');
  assert.equal(b.tier_type, 'periodic_fixed');
  assert.equal(b.unavailable, true);
  assert.equal(b.account, undefined);
  assert.ok(!['xai-weekly', 'xai-monthly', 'xai-prepaid'].includes(b.model_id));
  if (expectedReason !== undefined) {
    assert.equal(b.unavailable_reason, expectedReason);
  } else {
    assert.ok((b.unavailable_reason ?? '').length > 0);
  }
}

function grokAssertStateSchema(buckets: NormalizedQuotaBucket[], nowMs: number): void {
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets,
  });
  assert.equal(parsed.success, true, parsed.success ? '' : JSON.stringify(parsed.error.issues));
}

test('grok: matrix 1 unified weekly maps used percent, duration, reset, card spec and hidden monthly', () => {
  const nowMs = grokNowMs();
  const payload = grokWeeklyPayload();
  grokConfigOf(payload).onDemandUsed = { val: 95 };
  grokConfigOf(payload).onDemandCap = { val: 100 };
  const rows = grokMod.parseGrokBilling(payload, nowMs);
  assert.equal(rows.length, 1);
  const w = rows[0];
  assert.equal(w.model_id, 'xai-weekly');
  assert.equal(w.provider, 'xai');
  assert.equal(w.display_name, 'Grok');
  assert.equal(w.window_label, 'Weekly');
  assert.equal(w.tier_type, 'periodic_fixed');
  assert.equal(w.capacity.used_pct, 32.5);
  assert.equal(w.capacity.used_pct === 100 - 32.5, false);
  assert.equal(w.capacity.limit_window_hours, 168);
  assert.equal(w.capacity.resets_at, '2026-12-22T00:00:00.000Z');
  assert.equal(w.capacity.reset_in_seconds, 3600);
  assert.equal(w.last_updated, new Date(nowMs).toISOString());
  assert.equal(w.renewal, undefined);
  assert.equal('renewal' in w, false);
  assert.equal(w.notes, undefined);
  assert.equal(w.capacity.limit_label, undefined);
  assert.equal(w.account, undefined);
  assert.equal('waste_risk' in w, false);
  assert.equal('routing_priority' in w, false);

  const card = grokTestCard();
  assert.equal(card.id, 'xai');
  assert.equal(card.label, 'Grok');
  assert.equal(card.company, 'xAI');
  assert.equal(card.url, 'https://grok.com/?_s=usage');
  assert.equal(card.website, 'https://x.ai');
  assert.equal(card.palette, 'rose');
  assert.equal(card.order, 100);
  assert.deepEqual(card.aliases, ['xai', 'x.ai', 'grok', 'grok-code']);
  assert.equal(card.shown, false);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.equal(card.notes?.includes('no public quota API'), false);
  assert.deepEqual(card.windows.map((win) => win.id), ['xai-weekly', 'xai-monthly', 'xai-prepaid']);
  assert.ok(card.windows.every((win) => win.optional === true));
  assert.equal(card.windows[0].hours, 168);
  assert.equal(card.windows[1].hours, undefined);
  assert.equal(card.windows[2].kind, 'metered');
  assert.equal(card.windows[2].display, 'currency');

  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 1, 'optional xai-monthly and xai-prepaid stay hidden');
  assert.equal(reconciled[0].model_id, 'xai-weekly');
  const fin = finalizeBuckets(reconciled, grokSpecFor(card));
  grokAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);
  assert.equal(nextPickEligible(grokSpecFor(card), fin)(fin[0]), true);
});

test('grok: matrix 2 proto3 omitted zero percent only for unified with valid period', async () => {
  const nowMs = grokNowMs();
  const zeroUnified = grokWeeklyPayload();
  delete grokConfigOf(zeroUnified).creditUsagePercent;
  const zeroRows = grokMod.parseGrokBilling(zeroUnified, nowMs);
  assert.equal(zeroRows.length, 1);
  assert.equal(zeroRows[0].model_id, 'xai-weekly');
  assert.equal(zeroRows[0].capacity.used_pct, 0);
  assert.equal(zeroRows[0].capacity.resets_at, '2026-12-22T00:00:00.000Z');
  assert.equal(zeroRows[0].capacity.reset_in_seconds, 3600);

  const noPeriodZero = grokWeeklyPayload();
  delete grokConfigOf(noPeriodZero).creditUsagePercent;
  delete grokConfigOf(noPeriodZero).currentPeriod;
  assert.deepEqual(grokMod.parseGrokBilling(noPeriodZero, nowMs), []);

  const legacyFalseOmitted = grokWeeklyPayload();
  grokConfigOf(legacyFalseOmitted).isUnifiedBillingUser = false;
  delete grokConfigOf(legacyFalseOmitted).creditUsagePercent;
  assert.deepEqual(grokMod.parseGrokBilling(legacyFalseOmitted, nowMs), []);

  const flagAbsentOmitted = grokWeeklyPayload();
  delete grokConfigOf(flagAbsentOmitted).isUnifiedBillingUser;
  delete grokConfigOf(flagAbsentOmitted).creditUsagePercent;
  assert.deepEqual(grokMod.parseGrokBilling(flagAbsentOmitted, nowMs), []);

  for (const badPct of [-1, 100.5, 'garbage', null]) {
    const p = grokWeeklyPayload();
    grokConfigOf(p).creditUsagePercent = badPct;
    assert.deepEqual(grokMod.parseGrokBilling(p, nowMs), [], `bad percent ${String(badPct)} rejected`);
  }

  const exact100 = grokWeeklyPayload();
  grokConfigOf(exact100).creditUsagePercent = 100;
  const p100 = grokMod.parseGrokBilling(exact100, nowMs);
  assert.equal(p100[0].capacity.used_pct, 100);
  const card = grokTestCard();
  const fin100 = finalizeBuckets(p100, grokSpecFor(card));
  assert.equal(accountHasHeadroom(card, fin100), false);
  assert.equal(fin100[0].routing_priority, 999);
  grokAssertStateSchema(fin100, nowMs);

  const noDataReason = 'Grok billing response had no usable pool or wallet data';
  for (const emptyPayload of [legacyFalseOmitted, noPeriodZero, { creditUsagePercent: 10 }, null]) {
    const billingMock = grokMakeFetch(() => emptyPayload);
    const res = await grokMod.scrapeXai({
      fetchJson: billingMock.fetchJson,
      env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-m2' },
      nowMs: () => nowMs,
      readFile: () => {
        throw new Error('readFile must not run with env token');
      },
    });
    grokAssertPlaceholder(res, noDataReason);
    assert.equal(billingMock.calls.length, 2, 'HTTP 200 billing attempts best-effort settings before empty parser placeholder');
    const rec = reconcileCardWindows(card, res);
    assert.equal(rec.length, 1);
    assert.equal(rec[0].model_id, 'xai-billing');
    assert.equal(rec[0], res[0]);
  }
});

test('grok: matrix 3 legacy monthly cents fallback, duration rule and explicit legacy precedence', async () => {
  const nowMs = Date.parse('2026-12-11T00:00:00.000Z');
  const legacy = {
    config: {
      isUnifiedBillingUser: false,
      creditUsagePercent: 99,
      monthlyLimit: { val: 20000 },
      used: { val: 5000 },
      billingPeriodStart: '2026-12-01T00:00:00.000Z',
      billingPeriodEnd: '2026-12-31T00:00:00.000Z',
    },
  };
  const rows = grokMod.parseGrokBilling(legacy, nowMs);
  assert.equal(rows.length, 1);
  const m = rows[0];
  assert.equal(m.model_id, 'xai-monthly');
  assert.equal(m.window_label, 'Monthly');
  assert.equal(m.tier_type, 'periodic_fixed');
  assert.equal(m.capacity.used_pct, 25);
  assert.equal(m.capacity.limit_window_hours, 720);
  assert.equal(m.capacity.resets_at, '2026-12-31T00:00:00.000Z');
  assert.equal(m.capacity.reset_in_seconds, 1_728_000);
  assert.equal(m.renewal, undefined);

  const card = grokTestCard();
  assert.equal(reconcileCardWindows(card, rows).length, 1);
  const fin = finalizeBuckets(reconcileCardWindows(card, rows), grokSpecFor(card));
  grokAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);

  const legacyWeekly = {
    config: {
      isUnifiedBillingUser: false,
      monthlyLimit: { val: '8000' },
      used: { val: '2000' },
      billingPeriodStart: '2026-12-08T00:00:00.000Z',
      billingPeriodEnd: '2026-12-15T00:00:00.000Z',
    },
  };
  const wRows = grokMod.parseGrokBilling(legacyWeekly, nowMs);
  assert.equal(wRows.length, 1);
  assert.equal(wRows[0].model_id, 'xai-weekly');
  assert.equal(wRows[0].window_label, 'Weekly');
  assert.equal(wRows[0].capacity.used_pct, 25);
  assert.equal(wRows[0].capacity.limit_window_hours, 168);

  const unifiedIgnoresLegacy = grokWeeklyPayload();
  grokConfigOf(unifiedIgnoresLegacy).monthlyLimit = { val: 20000 };
  grokConfigOf(unifiedIgnoresLegacy).used = { val: 5000 };
  const uRows = grokMod.parseGrokBilling(unifiedIgnoresLegacy, nowMs);
  assert.equal(uRows.length, 1);
  assert.equal(uRows[0].model_id, 'xai-weekly');
  assert.equal(uRows[0].capacity.used_pct, 32.5);

  const badLegacies: unknown[] = [
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 0 }, used: { val: 0 }, billingPeriodStart: '2026-12-01T00:00:00.000Z', billingPeriodEnd: '2026-12-31T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, used: { val: -1 }, billingPeriodStart: '2026-12-01T00:00:00.000Z', billingPeriodEnd: '2026-12-31T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, billingPeriodStart: '2026-12-01T00:00:00.000Z', billingPeriodEnd: '2026-12-31T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, used: { val: 100 }, billingPeriodStart: '2026-12-31T00:00:00.000Z', billingPeriodEnd: '2026-12-01T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, used: { val: 100 } } },
  ];
  for (const bad of badLegacies) {
    assert.deepEqual(grokMod.parseGrokBilling(bad, nowMs), []);
    const mock = grokMakeFetch(() => bad);
    const res = await grokMod.scrapeXai({ fetchJson: mock.fetchJson, env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-m3' }, nowMs: () => nowMs });
    grokAssertPlaceholder(res, 'Grok billing response had no usable pool or wallet data');
    assert.equal(mock.calls.length, 2);
  }
});

test('grok: matrix 4 productUsage notes rule, tolerance, sanitization and circular safety', () => {
  const nowMs = grokNowMs();
  const base = grokWeeklyPayload();
  grokConfigOf(base).productUsage = [
    { product: 'GrokChat', usagePercent: 20 },
    { product: 'GrokBuild', usagePercent: 12.5 },
  ];
  const rows = grokMod.parseGrokBilling(base, nowMs);
  assert.equal(rows.length, 1, 'product shares never emit extra buckets');
  assert.equal(rows[0].model_id, 'xai-weekly');
  assert.equal(rows[0].notes, 'GrokChat 20% · GrokBuild 12.5% of pool');
  const card = grokTestCard();
  grokAssertStateSchema(finalizeBuckets(rows, grokSpecFor(card)), nowMs);

  const near = grokWeeklyPayload();
  grokConfigOf(near).productUsage = [{ product: 'GrokChat', usagePercent: 33.4 }];
  assert.equal(grokMod.parseGrokBilling(near, nowMs)[0].notes, 'GrokChat 33.4% of pool');

  for (const badSum of [33.6, 31.4, 0]) {
    const p = grokWeeklyPayload();
    grokConfigOf(p).productUsage = [{ product: 'GrokChat', usagePercent: badSum }];
    const r = grokMod.parseGrokBilling(p, nowMs);
    assert.equal(r.length, 1);
    assert.equal(r[0].notes, undefined, `sum ${badSum} outside ±1 pt omitted`);
  }

  const omittedPct = grokWeeklyPayload();
  delete grokConfigOf(omittedPct).creditUsagePercent;
  grokConfigOf(omittedPct).productUsage = [{ product: 'GrokChat', usagePercent: 0.5 }];
  const omittedRows = grokMod.parseGrokBilling(omittedPct, nowMs);
  assert.equal(omittedRows[0].capacity.used_pct, 0);
  assert.equal(omittedRows[0].notes, undefined, 'omitted proto percent is not an explicit pct for notes');

  const messy = grokWeeklyPayload();
  grokConfigOf(messy).productUsage = [
    { product: '  Grok! Chat\n ', usagePercent: '20' },
    { product: 'GrokBuild', usagePercent: 12.5 },
    null,
    { product: 'BadShare', usagePercent: 'oops' },
    'not-an-object',
  ];
  assert.equal(grokMod.parseGrokBilling(messy, nowMs)[0].notes, 'Grok Chat 20% · GrokBuild 12.5% of pool');

  const longName = 'X'.repeat(120);
  const longProd = grokWeeklyPayload();
  grokConfigOf(longProd).productUsage = [{ product: longName, usagePercent: 32.5 }];
  const longNotes = grokMod.parseGrokBilling(longProd, nowMs)[0].notes ?? '';
  assert.equal(longNotes, `${'X'.repeat(40)} 32.5% of pool`);

  const circular = grokWeeklyPayload();
  const cycCfg = grokConfigOf(circular);
  cycCfg.productUsage = [{ product: 'GrokChat', usagePercent: 32.5 }];
  cycCfg.self = cycCfg;
  circular.self = circular;
  const circRows = grokMod.parseGrokBilling(circular, nowMs);
  assert.equal(circRows.length, 1);
  assert.equal(circRows[0].notes, 'GrokChat 32.5% of pool');
  assert.equal(JSON.stringify(circRows).includes('self'), false);
});

test('grok: matrix 5 prepaid wallet positive-only, {} proto zero, backup_enabled unset and non-backup', async () => {
  const nowMs = grokNowMs();
  const withWallet = grokWeeklyPayload();
  grokConfigOf(withWallet).prepaidBalance = { val: 1500 };
  const rows = grokMod.parseGrokBilling(withWallet, nowMs);
  assert.equal(rows.length, 2);
  assert.equal(rows[0].model_id, 'xai-weekly');
  const w = rows[1];
  assert.equal(w.model_id, 'xai-prepaid');
  assert.equal(w.provider, 'xai');
  assert.equal(w.display_name, 'Grok');
  assert.equal(w.window_label, 'Prepaid wallet');
  assert.equal(w.tier_type, 'metered');
  assert.equal(w.capacity.balance_usd, 15);
  assert.equal(w.capacity.backup_enabled, undefined);
  assert.equal('backup_enabled' in w.capacity, false);
  assert.equal('resets_at' in w.capacity, false);
  assert.equal('balance_credits' in w.capacity, false);
  assert.equal(w.renewal, undefined);
  assert.equal(w.unavailable, undefined);
  assert.equal(w.notes, 'Prepaid wallet balance; spendability as paid overflow unverified');

  const card = grokTestCard();
  const fin = finalizeBuckets(reconcileCardWindows(card, rows), grokSpecFor(card));
  assert.equal(fin.length, 2);
  const finWallet = fin.find((b) => b.model_id === 'xai-prepaid');
  assert.ok(finWallet);
  assert.equal(usableBackup(finWallet), false);
  grokAssertStateSchema(fin, nowMs);

  for (const absentBal of [{ val: 0 }, {}, { val: -50 }, { val: 'bad' }, null, [{ val: 1500 }]]) {
    const p = grokWeeklyPayload();
    grokConfigOf(p).prepaidBalance = absentBal;
    const r = grokMod.parseGrokBilling(p, nowMs);
    assert.equal(r.length, 1, `${JSON.stringify(absentBal)} wallet omitted`);
    assert.equal(r[0].model_id, 'xai-weekly');
  }

  const walletOnly = { config: { prepaidBalance: { val: 2500 } } };
  const wOnlyRows = grokMod.parseGrokBilling(walletOnly, nowMs);
  assert.equal(wOnlyRows.length, 1);
  assert.equal(wOnlyRows[0].model_id, 'xai-prepaid');
  assert.equal(wOnlyRows[0].capacity.balance_usd, 25);
  assert.equal(reconcileCardWindows(card, wOnlyRows).length, 1);
  const finOnly = finalizeBuckets(wOnlyRows, grokSpecFor(card));
  assert.equal(usableBackup(finOnly[0]), false);
  grokAssertStateSchema(finOnly, nowMs);

  const frac = { config: { prepaidBalance: { val: 123.45 } } };
  assert.equal(grokMod.parseGrokBilling(frac, nowMs)[0].capacity.balance_usd, 1.2345);

  const mock = grokMakeFetch((url) => {
    if (url === 'https://cli-chat-proxy.grok.com/v1/billing?format=credits') return walletOnly;
    throw new scraperBase.HttpError(500, url, 'settings down');
  });
  const scraped = await grokMod.scrapeXai({
    fetchJson: mock.fetchJson,
    env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-wallet' },
    nowMs: () => nowMs,
  });
  assert.equal(scraped.length, 1);
  assert.equal(scraped[0].model_id, 'xai-prepaid');
  assert.equal(scraped[0].capacity.balance_usd, 25);
});

test('grok: matrix 6 extractGrokOauthToken selects non-expired auth.x.ai OIDC entry, never dev key or Team', () => {
  const nowMs = grokNowMs();
  const futureIso = new Date(nowMs + 3600_000).toISOString();
  const fixture = {
    'xai::api_key': { key: 'xai-developer-key', auth_mode: 'oidc', expires_at: futureIso },
    'xai-development-key': { key: 'xai-dev-2' },
    api_key: { key: 'bare-api-key' },
    'https://other.example.com::client': { key: 'other-scope', auth_mode: 'oidc', expires_at: futureIso },
    'https://auth.x.ai::client': { key: 'oidc-token', auth_mode: 'oidc', expires_at: futureIso, refresh_token: 'rt-never-return' },
  };
  assert.equal(grokMod.extractGrokOauthToken(fixture, nowMs), 'oidc-token');

  const expired = {
    'https://auth.x.ai::expired': { key: 'expired-token', auth_mode: 'oidc', expires_at: new Date(nowMs - 1000).toISOString() },
    'https://auth.x.ai::exact-now': { key: 'exact-now-token', auth_mode: 'oidc', expires_at: nowMs },
  };
  assert.equal(grokMod.extractGrokOauthToken(expired, nowMs), undefined);

  const teamAndFallbacks = {
    'https://auth.x.ai::team': { key: 'team-tok', auth_mode: 'oidc', expires_at: futureIso, principal_type: 'Team' },
    'https://auth.x.ai::team-meta': { key: 'team-meta-tok', auth_mode: 'oidc', expires_at: futureIso, metadata: { principal_type: 'Team' } },
    'https://auth.x.ai::wrong-mode': { key: 'api-mode-tok', auth_mode: 'api_key', expires_at: futureIso },
    'https://auth.x.ai::bad-exp': { key: 'bad-exp-tok', auth_mode: 'oidc', expires_at: 'not-a-date', create_time: new Date(nowMs - 1000).toISOString() },
    'https://auth.x.ai::rt-only': { refresh_token: 'rt-only-secret', auth_mode: 'oidc', expires_at: futureIso },
    'https://auth.x.ai::ok': { key: '  chosen-oidc-token  ', auth_mode: 'oidc', expires_at: Math.floor(nowMs / 1000) + 3600 },
  };
  assert.equal(grokMod.extractGrokOauthToken(teamAndFallbacks, nowMs), 'chosen-oidc-token');

  const fallbackOk = {
    'https://auth.x.ai::created': {
      key: 'create-time-token',
      auth_mode: 'oidc',
      create_time: new Date(nowMs - 29 * 24 * 3600 * 1000).toISOString(),
    },
  };
  assert.equal(grokMod.extractGrokOauthToken(fallbackOk, nowMs), 'create-time-token');
  const fallbackTooOld = {
    'https://auth.x.ai::created': {
      key: 'too-old-token',
      auth_mode: 'oidc',
      create_time: Math.floor((nowMs - 30 * 24 * 3600 * 1000) / 1000),
    },
  };
  assert.equal(grokMod.extractGrokOauthToken(fallbackTooOld, nowMs), undefined);
  assert.equal(
    grokMod.extractGrokOauthToken({ 'https://auth.x.ai::no-time': { key: 'k', auth_mode: 'oidc' } }, nowMs),
    undefined,
  );

  const insertionOrder = {
    'https://auth.x.ai::z-first-inserted': { key: 'first-tok', auth_mode: 'oidc', expires_at: futureIso },
    'https://auth.x.ai::a-second-inserted': { key: 'second-tok', auth_mode: 'oidc', expires_at: futureIso },
  };
  assert.equal(grokMod.extractGrokOauthToken(insertionOrder, nowMs), 'first-tok');

  for (const bad of [null, [], 'str', 42, undefined, {}, { 'https://auth.x.ai::blank': { key: '   ', auth_mode: 'oidc', expires_at: futureIso } }]) {
    assert.equal(grokMod.extractGrokOauthToken(bad, nowMs), undefined);
  }
});

test('grok: matrix 6 credential precedence, auth.json path resolution and file failure secrecy', async () => {
  const nowMs = grokNowMs();
  const authFileJson = JSON.stringify({
    'https://auth.x.ai::client': {
      key: 'file-oidc-bearer',
      auth_mode: 'oidc',
      expires_at: new Date(nowMs + 3600_000).toISOString(),
    },
  });

  const envMock = grokMakeFetch(() => grokWeeklyPayload());
  let envReads = 0;
  const envRows = await grokMod.scrapeXai({
    fetchJson: envMock.fetchJson,
    env: { GROK_OAUTH_TOKEN: '  env-grok-oauth-bearer  ', GROK_AUTH_PATH: 'should/not/be/read.json' },
    nowMs: () => nowMs,
    readFile: () => {
      envReads += 1;
      return authFileJson;
    },
  });
  assert.equal(envReads, 0, 'env GROK_OAUTH_TOKEN must never read auth.json');
  assert.equal(envRows[0].model_id, 'xai-weekly');
  assert.equal((envMock.calls[0].init?.headers as Record<string, string>).Authorization, 'Bearer env-grok-oauth-bearer');

  const explicitPaths: string[] = [];
  const explicitRows = await grokMod.scrapeXai({
    fetchJson: grokMakeFetch(() => grokWeeklyPayload()).fetchJson,
    env: { GROK_AUTH_PATH: 'custom-dir/custom-auth.json', GROK_HOME: 'home-dir' },
    nowMs: () => nowMs,
    readFile: (p) => {
      explicitPaths.push(p);
      return authFileJson;
    },
  });
  assert.deepEqual(explicitPaths, ['custom-dir/custom-auth.json']);
  assert.equal(explicitRows[0].model_id, 'xai-weekly');

  const homePaths: string[] = [];
  await grokMod.scrapeXai({
    fetchJson: grokMakeFetch(() => grokWeeklyPayload()).fetchJson,
    env: { GROK_HOME: 'grok-home-test' },
    nowMs: () => nowMs,
    readFile: (p) => {
      homePaths.push(p);
      return authFileJson;
    },
  });
  assert.equal(homePaths.length, 1);
  assert.match(homePaths[0], /^grok-home-test[\\/]auth\.json$/);

  const defaultPaths: string[] = [];
  await grokMod.scrapeXai({
    fetchJson: grokMakeFetch(() => grokWeeklyPayload()).fetchJson,
    env: {},
    nowMs: () => nowMs,
    readFile: (p) => {
      defaultPaths.push(p);
      return authFileJson;
    },
  });
  assert.equal(defaultPaths.length, 1);
  assert.match(defaultPaths[0], /[\\/]\.grok[\\/]auth\.json$/);

  const missingReason = 'No Grok OAuth token found — run grok login or set GROK_OAUTH_TOKEN';
  const readPaths: string[] = [];
  for (const reader of [
    () => { throw new Error('ENOENT: fake-grok-oauth-leak-probe'); },
    () => '{broken-json',
    () => JSON.stringify({ 'xai::api_key': { key: 'xai-developer-key' } }),
  ]) {
    const mock = grokMakeFetch(() => grokWeeklyPayload());
    const res = await grokMod.scrapeXai({
      fetchJson: mock.fetchJson,
      env: { GROK_AUTH_PATH: 'missing-auth.json' },
      nowMs: () => nowMs,
      readFile: (p) => {
        readPaths.push(p);
        return reader();
      },
    });
    grokAssertPlaceholder(res, missingReason);
    assert.equal(mock.calls.length, 0, 'zero HTTP calls when no token resolved');
    assert.equal(JSON.stringify(res).includes('fake-grok-oauth-leak-probe'), false);
    assert.equal(JSON.stringify(res).includes('xai-developer-key'), false);
  }
  assert.equal(readPaths.length, 3);

  const providerFn: import('../src/scraper/providers/base.js').ProviderScraper = grokMod.scrapeXai;
  assert.equal(typeof providerFn, 'function');
});

test('grok: matrix 7 transport URL, headers, timeout, manual redirect and best-effort /v1/settings label', async () => {
  const nowMs = grokNowMs();
  const token = 'fake-grok-oauth-token-123';
  const mock = grokMakeFetch((url) => {
    if (url === 'https://cli-chat-proxy.grok.com/v1/billing?format=credits') return grokWeeklyPayload();
    if (url === 'https://cli-chat-proxy.grok.com/v1/settings') return { subscription_tier_display: 'SuperGrok' };
    throw new Error(`unexpected URL ${url}`);
  });
  const rows = await grokMod.scrapeXai({ fetchJson: mock.fetchJson, env: { GROK_OAUTH_TOKEN: token }, nowMs: () => nowMs });
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'xai-weekly');
  assert.equal(rows[0].capacity.limit_label, 'SuperGrok');
  assert.equal(rows[0].capacity.used_pct, 32.5);
  assert.equal('waste_risk' in rows[0], false);
  assert.equal(mock.calls.length, 2);

  assert.equal(mock.calls[0].url, 'https://cli-chat-proxy.grok.com/v1/billing?format=credits');
  assert.equal(mock.calls[1].url, 'https://cli-chat-proxy.grok.com/v1/settings');
  for (const call of mock.calls) {
    assert.equal(call.url.startsWith('https://cli-chat-proxy.grok.com/'), true);
    assert.equal(call.url.includes('api.x.ai'), false);
    assert.equal(call.url.includes(token), false);
    assert.equal(call.init?.method, 'GET');
    assert.equal(call.init?.redirect, 'manual');
    assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    assert.ok(call.timeoutMs && call.timeoutMs >= 10_000);
    assert.deepEqual(call.init?.headers, {
      Authorization: `Bearer ${token}`,
      'x-xai-token-auth': 'xai-grok-cli',
      Accept: 'application/json',
    });
  }

  const directLabel = grokMod.parseGrokBilling(grokWeeklyPayload(), nowMs, { planLabel: '  SuperGrok Heavy  ' });
  assert.equal(directLabel[0].capacity.limit_label, 'SuperGrok Heavy');

  for (const settingsOutcome of [
    'throw',
    'empty-object',
    'non-string',
    'nested-only',
    'blank-string',
  ] as const) {
    const settingsMock = grokMakeFetch((url) => {
      if (url.endsWith('/v1/billing?format=credits')) return grokWeeklyPayload();
      if (settingsOutcome === 'throw') throw new scraperBase.HttpError(500, url, `settings body ${token}`);
      if (settingsOutcome === 'empty-object') return {};
      if (settingsOutcome === 'non-string') return { subscription_tier_display: 42 };
      if (settingsOutcome === 'nested-only') return { settings: { subscription_tier_display: 'NestedIgnored' } };
      return { subscription_tier_display: '   ' };
    });
    const res = await grokMod.scrapeXai({ fetchJson: settingsMock.fetchJson, env: { GROK_OAUTH_TOKEN: token }, nowMs: () => nowMs });
    assert.equal(res.length, 1, `billing rows survive settings ${settingsOutcome}`);
    assert.equal(res[0].model_id, 'xai-weekly');
    assert.equal(res[0].capacity.used_pct, 32.5);
    assert.equal(res[0].capacity.limit_label, undefined);
    assert.equal(settingsMock.calls.length, 2);
    assert.equal(JSON.stringify(res).includes(token), false);
  }
});

test('grok: matrix 7 HTTP error mapping exact reasons, Retry-After, no retry/settings call, no token leak', async () => {
  const nowMs = grokNowMs();
  const token = 'fake-grok-oauth-secret-leak-check';
  const url = 'https://cli-chat-proxy.grok.com/v1/billing?format=credits';
  const cases: Array<{ err: unknown; reason: string }> = [
    { err: new scraperBase.HttpError(401, `${url}&token=${token}`, `unauthorized ${token}`), reason: 'Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN' },
    { err: new scraperBase.HttpError(403, url, `forbidden ${token}`), reason: 'Grok OAuth token forbidden (HTTP 403) — check plan access or run grok login' },
    { err: new scraperBase.HttpError(429, url, `limited ${token}`, 30), reason: 'Grok billing rate limit (HTTP 429) — retry in 30s' },
    { err: new scraperBase.HttpError(429, url, `limited ${token}`), reason: 'Grok billing rate limit (HTTP 429)' },
    { err: new scraperBase.HttpError(429, url, 'limited', 0), reason: 'Grok billing rate limit (HTTP 429)' },
    { err: new scraperBase.HttpError(302, url, `redirect ${token}`), reason: 'Grok billing request failed (HTTP 302)' },
    { err: new scraperBase.HttpError(503, url, `down ${token}`), reason: 'Grok billing request failed (HTTP 503)' },
    { err: new Error(`network timeout with bearer ${token}`), reason: 'Grok billing request failed or timed out' },
  ];
  for (const c of cases) {
    const mock = grokMakeFetch(() => {
      throw c.err;
    });
    const res = await grokMod.scrapeXai({
      fetchJson: mock.fetchJson,
      env: { GROK_OAUTH_TOKEN: token },
      nowMs: () => nowMs,
      readFile: () => {
        throw new Error('readFile must not run');
      },
    });
    grokAssertPlaceholder(res, c.reason);
    assert.equal(mock.calls.length, 1, 'billing failure makes exactly 1 HTTP call (no settings, no retry)');
    assert.equal(JSON.stringify(res).includes(token), false);
    assert.equal(JSON.stringify(res).includes(String(c.err)), false);
  }
});

test('grok: pure parser envelope, period selection, duration bands, past reset clamp and registration', async () => {
  const nowMs = grokNowMs();
  for (const bad of [null, [], 'str', 42, { creditUsagePercent: 10 }, { config: null }, { config: [] }]) {
    assert.deepEqual(grokMod.parseGrokBilling(bad, nowMs), []);
    assert.deepEqual(grokMod.parseGrokBilling(bad, Number.NaN), []);
  }
  assert.deepEqual(grokMod.parseGrokBilling(grokWeeklyPayload(), Number.NaN), []);

  const noTypeWeekly = grokWeeklyPayload();
  delete (grokConfigOf(noTypeWeekly).currentPeriod as Record<string, unknown>).type;
  assert.equal(grokMod.parseGrokBilling(noTypeWeekly, nowMs)[0].model_id, 'xai-weekly');

  const noTypeMonthly = grokWeeklyPayload();
  grokConfigOf(noTypeMonthly).currentPeriod = {
    start: '2026-12-01T00:00:00.000Z',
    end: '2026-12-31T00:00:00.000Z',
  };
  const mRows = grokMod.parseGrokBilling(noTypeMonthly, nowMs);
  assert.equal(mRows[0].model_id, 'xai-monthly');
  assert.equal(mRows[0].window_label, 'Monthly');
  assert.equal(mRows[0].capacity.limit_window_hours, 720);

  const explicitWeeklyLongPeriod = grokWeeklyPayload();
  grokConfigOf(explicitWeeklyLongPeriod).currentPeriod = {
    type: 'USAGE_PERIOD_TYPE_WEEKLY',
    start: '2026-12-01T00:00:00.000Z',
    end: '2026-12-31T00:00:00.000Z',
  };
  assert.equal(grokMod.parseGrokBilling(explicitWeeklyLongPeriod, nowMs)[0].model_id, 'xai-weekly');
  assert.equal(grokMod.parseGrokBilling(explicitWeeklyLongPeriod, nowMs)[0].capacity.limit_window_hours, 720);

  const oneDayPeriod = grokWeeklyPayload();
  grokConfigOf(oneDayPeriod).currentPeriod = {
    type: 'USAGE_PERIOD_TYPE_DAILY',
    start: '2026-12-21T00:00:00.000Z',
    end: '2026-12-22T00:00:00.000Z',
  };
  assert.deepEqual(grokMod.parseGrokBilling(oneDayPeriod, nowMs), []);
  assert.equal(reconcileCardWindows(grokTestCard(), grokMod.parseGrokBilling(oneDayPeriod, nowMs)).length, 0);

  const pastEnd = grokWeeklyPayload();
  const pastRows = grokMod.parseGrokBilling(pastEnd, Date.parse('2026-12-22T00:05:00.000Z'));
  assert.equal(pastRows[0].capacity.reset_in_seconds, 0);
  assert.equal(pastRows[0].capacity.resets_at, '2026-12-22T00:00:00.000Z');

  assert.equal(SCRAPERS.xai, grokMod.scrapeXai);
  assert.equal(typeof SCRAPERS['xai'], 'function');
  const mock = grokMakeFetch((url) => {
    if (url.endsWith('/v1/billing?format=credits')) return grokWeeklyPayload();
    return { subscription_tier_display: 'SuperGrok' };
  });
  const viaRegistry = await grokMod.scrapeXai({ fetchJson: mock.fetchJson, env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-reg' }, nowMs: () => nowMs });
  assert.equal(viaRegistry.length, 1);
  assert.equal(viaRegistry[0].provider, 'xai');
  assert.equal('waste_risk' in viaRegistry[0], false, 'wrapper returns raw buckets without enrichBucket');
  assert.equal(viaRegistry[0].account, undefined);
});

// -----------------------------------------------------------------------------
// WP-06 Gemini App consumer (gemini-app): GraphQL usage pools, URL and transport
// -----------------------------------------------------------------------------

import * as geminiAppMod from '../src/scraper/providers/gemini-app.js';

interface GeminiAppCallRecord {
  url: string;
  init?: RequestInit;
}

const geminiAppReasons = {
  missingCookie: 'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools',
  shape: 'Gemini App response is not valid usage JSON or expected shape changed',
  noPools: 'Gemini App response had no 5h or weekly usage pools (shape changed)',
  authExpired:
    'Gemini App session expired or unauthenticated — refresh GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools',
  authCode:
    'Gemini App returned UNAUTHENTICATED/PERMISSION_DENIED — check GEMINI_WEB_COOKIE or GEMINI_WEB_ACCOUNT_INDEX slot',
  poolPct: 'Gemini App pool percentage missing or invalid in response',
  poolReset: 'Gemini App pool reset time missing or invalid in response',
  requestFailed: 'Gemini App request failed or timed out',
  redirectLogin: 'Gemini App session expired (redirect to Google login) — refresh GEMINI_WEB_COOKIE',
  redirectChallenge: 'Google verification challenge required — open gemini.google.com/usage in a browser',
} as const;

function geminiAppNowMs(): number {
  return Date.parse('2026-12-22T12:00:00.000Z');
}

function geminiAppInfo(
  fivePct: unknown,
  weekPct: unknown,
  fiveReset?: unknown,
  weekReset?: unknown,
): Record<string, unknown> {
  const nowMs = geminiAppNowMs();
  return {
    subscriptionTier: 'TIER1',
    pools: [
      {
        poolType: 'GXU_FIVE_HOURLY',
        percentageUsed: fivePct,
        remainingCredits: 37,
        gxu: {
          windowRefreshesAt: fiveReset === undefined ? new Date(nowMs + 3_600_000).toISOString() : fiveReset,
        },
      },
      {
        poolType: 'GXU_WEEKLY',
        percentageUsed: weekPct,
        remainingCredits: 999,
        gxu: {
          windowRefreshesAt: weekReset === undefined ? new Date(nowMs + 86_400_000).toISOString() : weekReset,
        },
      },
    ],
  };
}

function geminiAppPlanViewer(info: unknown, extraInfo?: unknown): Record<string, unknown> {
  return {
    if_can_see_usage_limits:
      info === undefined ? {} : { rpcs: { getUsageInfo: info } },
    ...(extraInfo !== undefined
      ? { if_extra_usage_enabled: { rpcs: { getUsageInfo: extraInfo } } }
      : {}),
  };
}

function geminiAppBody(chunks: unknown, xssi = true): string {
  return (xssi ? ")]}'\n\n" : '') + JSON.stringify(chunks);
}

function geminiAppTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/gemini-app.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/gemini-app.json',
  };
}

function geminiAppSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'gemini-app' ? card : undefined);
}

function geminiAppFetchStub(
  respond: (url: string, init?: RequestInit) => Response | Promise<Response>,
): { fetch: typeof globalThis.fetch; calls: GeminiAppCallRecord[] } {
  const calls: GeminiAppCallRecord[] = [];
  const fetchImpl = (async (input: unknown, init?: RequestInit) => {
    const url =
      typeof input === 'string'
        ? input
        : input instanceof URL
          ? input.href
          : (input as Request).url;
    calls.push({ url, init });
    return respond(url, init);
  }) as typeof globalThis.fetch;
  return { fetch: fetchImpl, calls };
}

function geminiAppOkResponse(): Response {
  const body = geminiAppBody([
    { data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4)) } },
  ]);
  return new Response(body, {
    status: 200,
    headers: { 'content-type': 'application/json; charset=UTF-8' },
  });
}

function geminiAppAssertPlaceholder(
  rows: Array<import('../src/scraper/providers/base.js').RawBucket>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  const b = rows[0];
  assert.equal(b.model_id, 'gemini-app-usage');
  assert.equal(b.provider, 'gemini-app');
  assert.equal(b.display_name, 'Gemini App');
  assert.equal(b.window_label, 'Usage');
  assert.equal(b.tier_type, 'periodic_fixed');
  assert.equal(b.unavailable, true);
  assert.ok(!['gemini-app-5h', 'gemini-app-weekly'].includes(b.model_id));
  if (expectedReason !== undefined) {
    assert.equal(b.unavailable_reason, expectedReason);
  } else {
    assert.ok((b.unavailable_reason ?? '').length > 0);
  }
}

function geminiAppAssertStateSchema(buckets: NormalizedQuotaBucket[], nowMs: number): void {
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets,
  });
  assert.equal(parsed.success, true, parsed.success ? '' : JSON.stringify(parsed.error.issues));
}

test('gemini-app: matrix 1 multi-chunk @defer XSSI maps fractions, resets, Pro tier, StateSchema and headroom', () => {
  const nowMs = geminiAppNowMs();
  const iso5 = new Date(nowMs + 3_600_000).toISOString();
  const isoW = new Date(nowMs + 86_400_000).toISOString();
  const info = geminiAppInfo(0.24, 0.4, iso5, isoW);
  const text =
    ")]}'\n\n" +
    JSON.stringify([
      { data: { viewer: { if_can_see_usage_limits: { rpcs: {} }, name: 'deferred-first-chunk' } } },
      { data: { viewer: { if_can_see_usage_limits: { rpcs: { getUsageInfo: info } } } } },
    ]);

  const rows = geminiAppMod.parseGeminiUsageGraphql(text, nowMs);
  assert.equal(rows.length, 2);
  const [r5, rw] = rows;
  assert.equal(r5.model_id, 'gemini-app-5h');
  assert.equal(r5.provider, 'gemini-app');
  assert.equal(r5.display_name, 'Gemini App');
  assert.equal(r5.window_label, '5h session');
  assert.equal(r5.tier_type, 'rolling_window');
  assert.equal(r5.capacity.used_pct, 24);
  assert.equal(r5.capacity.limit_window_hours, 5);
  assert.equal(r5.capacity.resets_at, iso5);
  assert.equal(r5.capacity.reset_in_seconds, 3600);
  assert.equal(r5.capacity.limit_label, 'Pro');
  assert.equal(r5.unavailable, undefined);

  assert.equal(rw.model_id, 'gemini-app-weekly');
  assert.equal(rw.window_label, 'Weekly');
  assert.equal(rw.tier_type, 'periodic_fixed');
  assert.equal(rw.capacity.used_pct, 40);
  assert.equal(rw.capacity.limit_window_hours, 168);
  assert.equal(rw.capacity.resets_at, isoW);
  assert.equal(rw.capacity.reset_in_seconds, 86400);
  assert.equal(rw.capacity.limit_label, 'Pro');

  for (const b of rows) {
    assert.equal(b.account, undefined);
    assert.equal('account' in b, false);
    assert.equal('renewal' in b, false);
    assert.equal('waste_risk' in b, false);
    assert.equal('routing_priority' in b, false);
    assert.equal('waste_score' in b, false);
  }

  const card = geminiAppTestCard();
  const rec = reconcileCardWindows(card, rows);
  assert.equal(rec.length, 2);
  assert.deepEqual(rec, rows);
  assert.equal(rec[0] === rows[0], true);
  assert.equal(rec[1] === rows[1], true);
  const fin = finalizeBuckets(rec, geminiAppSpecFor(card));
  geminiAppAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);
  const eligible = nextPickEligible(geminiAppSpecFor(card), fin);
  assert.ok(fin.every((b) => eligible(b)));

  const otherTier = geminiAppInfo(0.24, 0.4, iso5, isoW);
  otherTier.subscriptionTier = 'TIER2_UNVERIFIED';
  const otherRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(otherTier) } }]),
    nowMs,
  );
  assert.equal(otherRows.length, 2);
  for (const b of otherRows) assert.equal(b.capacity.limit_label, undefined);
  assert.equal(JSON.stringify(otherRows).includes('Pro'), false);

  const missingTier = geminiAppInfo(0.24, 0.4, iso5, isoW);
  delete missingTier.subscriptionTier;
  assert.equal(
    geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: missingTier } } } }]),
      nowMs,
    )[0].capacity.limit_label,
    undefined,
  );

  const pastReset = geminiAppInfo(0.24, 0.4, new Date(nowMs - 60_000).toISOString(), isoW);
  const pastRow = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(pastReset) } }]),
    nowMs,
  )[0];
  assert.equal(pastRow.capacity.reset_in_seconds, 0);
  assert.equal(pastRow.capacity.resets_at, new Date(nowMs - 60_000).toISOString());
});

test('gemini-app: matrix 2 genuine zero, null and out-of-range percent emit exact declared rows without fabricated 0%', () => {
  const nowMs = geminiAppNowMs();
  const card = geminiAppTestCard();

  const zeroRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(0, 0.4)) } }]),
    nowMs,
  );
  assert.equal(zeroRows.length, 2);
  assert.equal(zeroRows[0].model_id, 'gemini-app-5h');
  assert.equal(zeroRows[0].unavailable, undefined);
  assert.equal(zeroRows[0].capacity.used_pct, 0);
  assert.equal(zeroRows[1].capacity.used_pct, 40);

  const nullRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(null, 0.4)) } }]),
    nowMs,
  );
  assert.equal(nullRows.length, 2);
  assert.equal(nullRows[0].model_id, 'gemini-app-5h');
  assert.equal(nullRows[0].unavailable, true);
  assert.equal(nullRows[0].unavailable_reason, geminiAppReasons.poolPct);
  assert.equal(nullRows[0].notes, geminiAppReasons.poolPct);
  assert.equal(bucketStatus(enrichBucket(nullRows[0])), 'unavailable');
  assert.equal(nullRows[1].model_id, 'gemini-app-weekly');
  assert.equal(nullRows[1].unavailable, undefined);
  assert.equal(nullRows[1].capacity.used_pct, 40);
  assert.deepEqual(reconcileCardWindows(card, nullRows), nullRows);
  geminiAppAssertStateSchema(finalizeBuckets(nullRows, geminiAppSpecFor(card)), nowMs);

  for (const bad of [null, undefined, '', 'bad', -0.01, 1.01, Number.NaN, Number.POSITIVE_INFINITY, {}, []]) {
    const r = geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(bad, 0.4)) } }]),
      nowMs,
    );
    assert.equal(r.length, 2, `bad fraction ${String(bad)} still returns sibling weekly`);
    assert.equal(r[0].model_id, 'gemini-app-5h');
    assert.equal(r[0].unavailable, true);
    assert.equal(r[0].unavailable_reason, geminiAppReasons.poolPct);
    assert.equal(r[1].model_id, 'gemini-app-weekly');
    assert.equal(r[1].unavailable, undefined);
    assert.equal(r[1].capacity.used_pct, 40);
  }

  const stringFrac = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo('0.25', 0.5)) } }]),
    nowMs,
  );
  assert.equal(stringFrac[0].capacity.used_pct, 25);
  assert.equal(stringFrac[1].capacity.used_pct, 50);

  const drainedWeekly = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 1)) } }]),
    nowMs,
  );
  assert.equal(drainedWeekly.every((b) => b.unavailable !== true), true);
  const finFull = finalizeBuckets(drainedWeekly, geminiAppSpecFor(card));
  geminiAppAssertStateSchema(finFull, nowMs);
  assert.equal(accountHasHeadroom(card, finFull), false);
  assert.ok(finFull.every((b) => b.routing_priority === 999));
  const eligibleFull = nextPickEligible(geminiAppSpecFor(card), finFull);
  assert.ok(finFull.every((b) => !eligibleFull(b)));
});

test('gemini-app: matrix 3 ignores if_extra_usage_enabled, uses plan paths in priority order and viewer.rpcs fallback', () => {
  const nowMs = geminiAppNowMs();
  const extraInfo = geminiAppInfo(0.99, 0.99);

  const planFirst = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      {
        data: {
          viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4), extraInfo),
        },
      },
    ]),
    nowMs,
  );
  assert.equal(planFirst.length, 2);
  assert.deepEqual(planFirst.map((b) => b.capacity.used_pct), [24, 40]);
  assert.equal(planFirst.some((b) => b.capacity.used_pct === 99), false);

  const fallbackViewer: Record<string, unknown> = {
    if_can_see_usage_limits: { rpcs: { getUsageInfo: null } },
    rpcs: { getUsageInfo: geminiAppInfo(0.24, 0.4) },
    if_extra_usage_enabled: { rpcs: { getUsageInfo: extraInfo } },
  };
  const fallbackRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: fallbackViewer } }]),
    nowMs,
  );
  assert.equal(fallbackRows.length, 2);
  assert.deepEqual(fallbackRows.map((b) => b.capacity.used_pct), [24, 40]);

  const extraOnly = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { data: { viewer: { if_extra_usage_enabled: { rpcs: { getUsageInfo: extraInfo } } } } },
    ]),
    nowMs,
  );
  geminiAppAssertPlaceholder(extraOnly, geminiAppReasons.shape);
  assert.equal(extraOnly.some((b) => b.capacity.used_pct === 99), false);

  const crossPriority = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { data: { viewer: { rpcs: { getUsageInfo: geminiAppInfo(0.55, 0.55) } } } },
      { data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4), extraInfo) } },
    ]),
    nowMs,
  );
  assert.deepEqual(crossPriority.map((b) => b.capacity.used_pct), [24, 40]);

  const crossFallback = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { data: { viewer: { if_can_see_usage_limits: {} } } },
      { data: { viewer: { rpcs: { getUsageInfo: geminiAppInfo(0.24, 0.4) } } } },
    ]),
    nowMs,
  );
  assert.deepEqual(crossFallback.map((b) => b.capacity.used_pct), [24, 40]);

  const arrayUsageInfo = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: [geminiAppInfo(0.24, 0.4)] } } } }]),
    nowMs,
  );
  geminiAppAssertPlaceholder(arrayUsageInfo, geminiAppReasons.shape);
});

test('gemini-app: matrix 4 unauthenticated viewer and GraphQL 7/16 errors emit lone placeholder with slot hint and no leak', () => {
  const nowMs = geminiAppNowMs();
  const card = geminiAppTestCard();
  const cookie = 'gemini-cookie-secret-abcdef';

  const rejectedViewer = geminiAppPlanViewer(geminiAppInfo(0.24, 0.4));
  rejectedViewer.status = { rejectionReason: 'UNAUTHENTICATED' };
  const rejected = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: rejectedViewer } }]),
    nowMs,
  );
  geminiAppAssertPlaceholder(rejected, geminiAppReasons.authExpired);
  assert.equal(bucketStatus(enrichBucket(rejected[0])), 'unavailable');
  const recRejected = reconcileCardWindows(card, rejected);
  assert.equal(recRejected.length, 1);
  assert.equal(recRejected[0] === rejected[0], true);

  const code16Body = geminiAppBody([
    {
      data: { viewer: { rpcs: { getUsageInfo: null } } },
      errors: [
        {
          message: `reflected message containing ${cookie}`,
          extensions: { status: { code: 16, message: cookie } },
        },
      ],
    },
  ]);
  const code16 = geminiAppMod.parseGeminiUsageGraphql(code16Body, nowMs);
  geminiAppAssertPlaceholder(code16, geminiAppReasons.authCode);
  assert.ok(code16[0].unavailable_reason!.includes('GEMINI_WEB_ACCOUNT_INDEX'));
  assert.ok(code16[0].unavailable_reason!.includes('UNAUTHENTICATED'));
  assert.equal(JSON.stringify(code16).includes(cookie), false);
  const rec16 = reconcileCardWindows(card, code16);
  assert.equal(rec16.length, 1);
  assert.equal(rec16[0] === code16[0], true);

  const code7LaterChunk = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { errors: [{ extensions: { status: { code: '7' } } }] },
      { data: { viewer: {} } },
    ]),
    nowMs,
  );
  geminiAppAssertPlaceholder(code7LaterChunk, geminiAppReasons.authCode);

  const code7WithValidPools = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      {
        data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4)) },
        errors: [{ extensions: { status: { code: 7 } } }],
      },
    ]),
    nowMs,
  );
  assert.deepEqual(code7WithValidPools.map((b) => b.capacity.used_pct), [24, 40]);

  const nonAuthErrorNoPools = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      {
        data: { viewer: {} },
        errors: [{ message: cookie, extensions: { status: { code: 13 } } }],
      },
    ]),
    nowMs,
  );
  geminiAppAssertPlaceholder(nonAuthErrorNoPools, geminiAppReasons.shape);
  assert.equal(JSON.stringify(nonAuthErrorNoPools).includes(cookie), false);
});

test('gemini-app: parser never throws on bad XSSI, HTML, primitives, missing viewer/pools and non-finite nowMs', () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'gemini-cookie-secret-abcdef';
  const weirdTexts = [
    '',
    '   \n\t',
    ")]}'",
    `)]}'\n\n{broken-json-${cookie}`,
    `<html><body>ServiceLogin ${cookie}</body></html>`,
    'null',
    '{}',
    '[]',
    '42',
    'true',
    '"just a string"',
    '[null, 1, "x", [], {}]',
    JSON.stringify({ data: { viewer: null } }),
    JSON.stringify({ data: null }),
    JSON.stringify({ data: { viewer: {} } }),
    JSON.stringify([{ data: { viewer: {} } }, null, 'chunk-string']),
  ];
  for (const text of weirdTexts) {
    const rows = geminiAppMod.parseGeminiUsageGraphql(text, nowMs);
    geminiAppAssertPlaceholder(rows);
    assert.equal(JSON.stringify(rows).includes(cookie), false, `input ${text.slice(0, 24)} not echoed`);
    const rec = reconcileCardWindows(geminiAppTestCard(), rows);
    assert.equal(rec.length, 1);
    assert.equal(rec[0] === rows[0], true);
  }

  assert.equal(geminiAppMod.parseGeminiUsageGraphql(`)]}'\n\n{bad-${cookie}`, nowMs)[0].unavailable_reason, geminiAppReasons.shape);
  assert.equal(geminiAppMod.parseGeminiUsageGraphql('<html>ServiceLogin</html>', nowMs)[0].unavailable_reason, geminiAppReasons.shape);

  for (const pools of [[], 'not-an-array', null, [{ poolType: 'GXU_OTHER', percentageUsed: 0.5 }], [null, 7, 'pool']]) {
    const info = { pools, subscriptionTier: 'TIER1' };
    const rows = geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: info } } } }]),
      nowMs,
    );
    geminiAppAssertPlaceholder(rows, geminiAppReasons.noPools);
  }
  const infoNoPools = { subscriptionTier: 'TIER1' };
  geminiAppAssertPlaceholder(
    geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: infoNoPools } } } }]),
      nowMs,
    ),
    geminiAppReasons.noPools,
  );

  for (const badNow of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
    geminiAppAssertPlaceholder(
      geminiAppMod.parseGeminiUsageGraphql(
        geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4)) } }]),
        badNow,
      ),
      geminiAppReasons.shape,
    );
  }
});

test('gemini-app: pool reset validation, first-pool dedupe, unknown poolType and remainingCredits ignored', () => {
  const nowMs = geminiAppNowMs();

  for (const badReset of [null, 'not-a-date', '', 1766408400, { epoch: 1766408400 }]) {
    const info = geminiAppInfo(0.24, 0.4, badReset);
    const rows = geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: geminiAppPlanViewer(info) } }]),
      nowMs,
    );
    assert.equal(rows.length, 2);
    assert.equal(rows[0].model_id, 'gemini-app-5h');
    assert.equal(rows[0].unavailable, true);
    assert.equal(rows[0].unavailable_reason, geminiAppReasons.poolReset);
    assert.equal(rows[1].model_id, 'gemini-app-weekly');
    assert.equal(rows[1].unavailable, undefined);
    assert.equal(rows[1].capacity.used_pct, 40);
  }

  const noGxu = geminiAppInfo(0.24, 0.4);
  (noGxu.pools as Array<Record<string, unknown>>)[0].gxu = undefined;
  const noGxuRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(noGxu) } }]),
    nowMs,
  );
  assert.equal(noGxuRows[0].unavailable, true);
  assert.equal(noGxuRows[0].unavailable_reason, geminiAppReasons.poolReset);

  const badWeeklyReset = geminiAppInfo(0.24, 0.4, undefined, '2026-99-99T99:99');
  const bwRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(badWeeklyReset) } }]),
    nowMs,
  );
  assert.equal(bwRows.length, 2);
  assert.equal(bwRows[0].model_id, 'gemini-app-5h');
  assert.equal(bwRows[0].capacity.used_pct, 24);
  assert.equal(bwRows[1].model_id, 'gemini-app-weekly');
  assert.equal(bwRows[1].unavailable, true);
  assert.equal(bwRows[1].unavailable_reason, geminiAppReasons.poolReset);

  const dupInfo = geminiAppInfo(0.24, 0.4);
  const pools = dupInfo.pools as Array<Record<string, unknown>>;
  const fiveFirst = pools[0];
  const weeklyFirst = pools[1];
  dupInfo.pools = [
    weeklyFirst,
    { poolType: 'GXU_MONTHLY', percentageUsed: 0.99, gxu: { windowRefreshesAt: new Date(nowMs + 999_000).toISOString() } },
    fiveFirst,
    { ...fiveFirst, percentageUsed: 0.88 },
    { ...weeklyFirst, percentageUsed: 0.77 },
  ];
  const dedupRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(dupInfo) } }]),
    nowMs,
  );
  assert.equal(dedupRows.length, 2);
  assert.deepEqual(dedupRows.map((b) => b.model_id), ['gemini-app-5h', 'gemini-app-weekly']);
  assert.deepEqual(dedupRows.map((b) => b.capacity.used_pct), [24, 40]);
});

test('gemini-app: matrix 5 buildGeminiUsageUrl URLSearchParams encoding, exact variables and slot paths', () => {
  const expectedVars = {
    g1Request: { entrypoints: ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER'] },
    workspaceRequest: { recommendationsForSurfaceRequests: [] },
    includeUsageLimits: true,
  };
  const sig = '2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg=';

  const url0 = geminiAppMod.buildGeminiUsageUrl(0);
  const u0 = new URL(url0);
  assert.equal(u0.origin, 'https://gemini.google.com');
  assert.equal(u0.pathname, '/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery');
  assert.equal(u0.searchParams.get('query_signature'), sig);
  const varsRaw = u0.searchParams.get('variables');
  assert.ok(varsRaw !== null);
  assert.deepEqual(JSON.parse(varsRaw!), expectedVars);
  const parsedVars = JSON.parse(varsRaw!);
  assert.equal(parsedVars.includeUsageLimits, true);
  assert.deepEqual(parsedVars.g1Request.entrypoints, ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER']);
  assert.deepEqual(parsedVars.workspaceRequest.recommendationsForSurfaceRequests, []);
  assert.deepEqual([...u0.searchParams.keys()].sort(), ['query_signature', 'variables']);
  assert.equal(url0.includes('/u/'), false);
  assert.equal(url0.includes('query_signature=2/5l'), false, 'slash is percent-encoded in raw query string');

  const url2 = geminiAppMod.buildGeminiUsageUrl(2);
  const u2 = new URL(url2);
  assert.equal(u2.pathname, '/u/2/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery');
  assert.equal(u2.searchParams.get('query_signature'), sig);
  assert.deepEqual(JSON.parse(u2.searchParams.get('variables')!), expectedVars);

  for (const badIdx of [-1, -7, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
    assert.equal(geminiAppMod.buildGeminiUsageUrl(badIdx), url0);
  }
  assert.equal(new URL(geminiAppMod.buildGeminiUsageUrl(3)).pathname, '/u/3/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery');
});

test('gemini-app: matrix 6 wrapper request contract, Referer, slot env fallback, label-only account and missing cookie', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'cookie-value-123';

  const stub0 = geminiAppFetchStub(() => geminiAppOkResponse());
  let nowCalls = 0;
  const rows0 = await geminiAppMod.scrapeGeminiApp({
    fetch: stub0.fetch,
    env: { GEMINI_WEB_COOKIE: `  ${cookie}  ` },
    nowMs: () => {
      nowCalls += 1;
      return nowMs;
    },
  });
  assert.equal(nowCalls, 1, 'nowMs called exactly once per invocation');
  assert.equal(rows0.length, 2);
  assert.deepEqual(rows0.map((b) => b.capacity.used_pct), [24, 40]);
  assert.equal('waste_risk' in rows0[0], false);
  for (const b of rows0) {
    assert.equal(b.account, undefined);
    assert.equal('account' in b, false);
  }
  assert.equal(stub0.calls.length, 1);
  const call0 = stub0.calls[0];
  assert.equal(call0.url, geminiAppMod.buildGeminiUsageUrl(0));
  assert.equal(call0.url.includes(cookie), false);
  assert.equal(call0.url.includes(encodeURIComponent(cookie)), false);
  assert.equal(call0.init?.method, 'GET');
  assert.equal(call0.init?.redirect, 'manual');
  assert.ok(call0.init?.signal instanceof AbortSignal);
  assert.deepEqual(call0.init?.headers, {
    Cookie: cookie,
    Referer: 'https://gemini.google.com/usage',
    Accept: '*/*',
  });

  const stub2 = geminiAppFetchStub(() => geminiAppOkResponse());
  const rows2 = await geminiAppMod.scrapeGeminiApp({
    fetch: stub2.fetch,
    env: {
      GEMINI_WEB_COOKIE: cookie,
      GEMINI_WEB_ACCOUNT_INDEX: '2',
      GEMINI_WEB_LABEL: '  work-gemini  ',
    },
    nowMs: () => nowMs,
  });
  assert.equal(stub2.calls.length, 1);
  assert.equal(stub2.calls[0].url, geminiAppMod.buildGeminiUsageUrl(2));
  assert.deepEqual(stub2.calls[0].init?.headers, {
    Cookie: cookie,
    Referer: 'https://gemini.google.com/u/2/usage',
    Accept: '*/*',
  });
  for (const b of rows2) {
    assert.equal(b.account, 'work-gemini');
    assert.equal(b.account!.includes('u/2'), false);
  }

  const stubSlotOnly = geminiAppFetchStub(() => geminiAppOkResponse());
  const slotOnlyRows = await geminiAppMod.scrapeGeminiApp({
    fetch: stubSlotOnly.fetch,
    env: { GEMINI_WEB_COOKIE: cookie, GEMINI_WEB_ACCOUNT_INDEX: '3' },
    nowMs: () => nowMs,
  });
  assert.equal(slotOnlyRows[0].account, undefined);
  assert.equal(JSON.stringify(slotOnlyRows).includes('u/3'), false);
  assert.equal(
    (stubSlotOnly.calls[0].init?.headers as Record<string, string>).Referer,
    'https://gemini.google.com/u/3/usage',
  );

  for (const badIdx of ['abc', '-2', '1.5', '', '   ', '999999999999999999999999', '+2']) {
    const stub = geminiAppFetchStub(() => geminiAppOkResponse());
    await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie, GEMINI_WEB_ACCOUNT_INDEX: badIdx },
      nowMs: () => nowMs,
    });
    assert.equal(stub.calls.length, 1);
    assert.equal(stub.calls[0].url, geminiAppMod.buildGeminiUsageUrl(0), `index ${badIdx} defaults to 0`);
    assert.equal(
      (stub.calls[0].init?.headers as Record<string, string>).Referer,
      'https://gemini.google.com/usage',
    );
  }

  for (const env of [{}, { GEMINI_WEB_COOKIE: '   ' }]) {
    const stub = geminiAppFetchStub(() => {
      throw new Error('fetch must not be called without cookie');
    });
    const rows = await geminiAppMod.scrapeGeminiApp({ fetch: stub.fetch, env, nowMs: () => nowMs });
    geminiAppAssertPlaceholder(rows, 'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools');
    assert.equal(stub.calls.length, 0);
  }

  const labelFailStub = geminiAppFetchStub(
    () => new Response(`forbidden ${cookie}`, { status: 403 }),
  );
  const labelFailRows = await geminiAppMod.scrapeGeminiApp({
    fetch: labelFailStub.fetch,
    env: { GEMINI_WEB_COOKIE: cookie, GEMINI_WEB_LABEL: 'labeled-session' },
    nowMs: () => nowMs,
  });
  assert.equal(labelFailRows[0].account, 'labeled-session');
  assert.equal(JSON.stringify(labelFailRows).includes(cookie), false);

  const providerFn: import('../src/scraper/providers/base.js').ProviderScraper = geminiAppMod.scrapeGeminiApp;
  assert.equal(typeof providerFn, 'function');
});

test('gemini-app: matrix 6 manual 3xx redirect classification by host/path once without following or echoing location', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'cookie-value-123';
  const cases: Array<{ status: number; location: string; reason: string }> = [
    {
      status: 302,
      location: `https://accounts.google.com/o/oauth2/v2/auth?continue=${encodeURIComponent(cookie)}`,
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 302,
      location: 'https://accounts.google.com/ServiceLogin?service=mail',
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 303,
      location: 'https://gemini.google.com/ServiceLogin?next=/app',
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 302,
      location: './ServiceLogin?from=relative',
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 302,
      location: `https://www.google.com/sorry/index?continue=${encodeURIComponent(cookie)}`,
      reason: geminiAppReasons.redirectChallenge,
    },
    {
      status: 307,
      location: `https://gemini.google.com/u/2/usage?token=${cookie}`,
      reason: 'Gemini App redirect not followed (HTTP 307)',
    },
    {
      status: 308,
      location: '',
      reason: 'Gemini App redirect not followed (HTTP 308)',
    },
  ];

  for (const c of cases) {
    const stub = geminiAppFetchStub(
      () => new Response(null, { status: c.status, headers: { location: c.location } }),
    );
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, c.reason);
    assert.equal(stub.calls.length, 1, 'redirect Location is never fetched');
    assert.equal(stub.calls[0].init?.redirect, 'manual');
    assert.equal(JSON.stringify(rows).includes(cookie), false);
    if (c.location !== '') {
      assert.equal((rows[0].unavailable_reason ?? '').includes(c.location), false);
    }
  }
});

test('gemini-app: matrix 6 HTTP 401/403/429/other status, network/abort/text failures exact reasons and secrecy', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'gemini-cookie-secret-abcdef';
  const httpDate = new Date(nowMs + 45_000).toUTCString();
  const cases: Array<{ status: number; headers?: Record<string, string>; reason: string }> = [
    {
      status: 401,
      reason: 'Gemini App cookie rejected (HTTP 401) — refresh GEMINI_WEB_COOKIE',
    },
    {
      status: 403,
      reason: 'Gemini App cookie rejected (HTTP 403) — refresh GEMINI_WEB_COOKIE',
    },
    {
      status: 429,
      headers: { 'retry-after': '30' },
      reason: 'Gemini App rate limited (HTTP 429) — retry in 30s',
    },
    {
      status: 429,
      reason: 'Gemini App rate limited (HTTP 429)',
    },
    {
      status: 429,
      headers: { 'retry-after': '0' },
      reason: 'Gemini App rate limited (HTTP 429)',
    },
    {
      status: 429,
      headers: { 'retry-after': httpDate },
      reason: 'Gemini App rate limited (HTTP 429) — retry in 45s',
    },
    { status: 500, reason: 'Gemini App request failed (HTTP 500)' },
    { status: 503, reason: 'Gemini App request failed (HTTP 503)' },
  ];

  for (const c of cases) {
    const stub = geminiAppFetchStub(
      () => new Response(`upstream body containing cookie ${cookie}`, { status: c.status, headers: c.headers }),
    );
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, c.reason);
    assert.equal(stub.calls.length, 1, 'never retries HTTP failure');
    assert.equal(JSON.stringify(rows).includes(cookie), false);
  }

  for (const err of [
    new Error(`connect ECONNRESET while sending ${cookie}`),
    Object.assign(new Error(`aborted request ${cookie}`), { name: 'AbortError' }),
  ]) {
    const stub = geminiAppFetchStub(() => {
      throw err;
    });
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, geminiAppReasons.requestFailed);
    assert.equal(stub.calls.length, 1);
    assert.equal(JSON.stringify(rows).includes(cookie), false);
  }

  const textFailStub = geminiAppFetchStub(
    () =>
      ({
        status: 200,
        ok: true,
        headers: new Headers(),
        text: async () => {
          throw new Error(`body stream failed with ${cookie}`);
        },
      }) as unknown as Response,
  );
  const textFailRows = await geminiAppMod.scrapeGeminiApp({
    fetch: textFailStub.fetch,
    env: { GEMINI_WEB_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  geminiAppAssertPlaceholder(textFailRows, geminiAppReasons.requestFailed);
  assert.equal(JSON.stringify(textFailRows).includes(cookie), false);
});

test('gemini-app: matrix 6 invalid HTML and non-JSON bodies yield schema reason and never echo cookie', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'gemini-cookie-secret-abcdef';
  const card = geminiAppTestCard();
  const bodies = [
    `<html><head><title>ServiceLogin</title></head><body>${cookie} Just a moment...</body></html>`,
    `{"partial": broken ${cookie}`,
    `not-json-at-all ${cookie}`,
    JSON.stringify(cookie),
    'null',
    '42',
    '[]',
    JSON.stringify({ data: null }),
  ];

  for (const body of bodies) {
    const stub = geminiAppFetchStub(
      () => new Response(body, { status: 200, headers: { 'content-type': 'text/html' } }),
    );
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, geminiAppReasons.shape);
    assert.ok(/JSON|shape/.test(rows[0].unavailable_reason ?? ''));
    assert.equal(JSON.stringify(rows).includes(cookie), false, 'body echo of cookie never surfaces');
    assert.equal(stub.calls.length, 1);
    assert.equal(reconcileCardWindows(card, rows).length, 1);
  }
});

test('gemini-app: card JSON identity, hidden windows, three Google cards distinct and exact module exports', () => {
  const card = geminiAppTestCard();
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/gemini-app.json', import.meta.url), 'utf8'),
  ) as Record<string, unknown>;

  assert.equal(card.id, 'gemini-app');
  assert.equal(card.label, 'Gemini App');
  assert.equal(card.company, 'Google');
  assert.equal(card.url, 'https://gemini.google.com/usage');
  assert.equal(card.website, 'https://www.google.com');
  assert.equal(card.palette, 'sky');
  assert.equal(card.order, 40);
  assert.deepEqual(card.aliases, [
    'gemini app',
    'gemini web',
    'gemini advanced',
    'gemini.google.com',
  ]);
  assert.equal(card.shown, false);
  assert.equal(raw.shown, false);
  assert.equal(card.billing, undefined);
  assert.equal('billing' in raw, false);
  assert.deepEqual(card.usage, {});
  assert.equal(
    card.notes,
    'Consumer Gemini web app 5-hour and weekly compute pools (gemini.google.com/usage). Needs GEMINI_WEB_COOKIE copied from DevTools; separate from Antigravity and AI Studio.',
  );
  assert.deepEqual(card.windows, [
    {
      id: 'gemini-app-5h',
      label: '5h session',
      kind: 'five_hour',
      tier: 'rolling_window',
      hours: 5,
      optional: true,
      display: 'percent',
    },
    {
      id: 'gemini-app-weekly',
      label: 'Weekly',
      kind: 'weekly',
      tier: 'periodic_fixed',
      hours: 168,
      optional: true,
      display: 'percent',
    },
  ]);
  assert.equal(raw.windows instanceof Array, true);
  for (const w of card.windows) assert.equal(w.display, 'percent');

  for (const a of ['google', 'google ai', 'google gemini']) {
    assert.equal(card.aliases.includes(a), false, `alias ${a} not stolen`);
  }

  const geminiCard = CardSpecSchema.parse(
    JSON.parse(kiroFs.readFileSync(new URL('../config/cards/gemini.json', import.meta.url), 'utf8')),
  );
  const googleCard = CardSpecSchema.parse(
    JSON.parse(kiroFs.readFileSync(new URL('../config/cards/google.json', import.meta.url), 'utf8')),
  );
  assert.equal(geminiCard.id, 'gemini');
  assert.equal(geminiCard.label, 'Antigravity');
  assert.equal(geminiCard.url, 'https://antigravity.google.com/remote');
  assert.equal(geminiCard.shown, true);
  assert.equal(googleCard.id, 'google');
  assert.equal(googleCard.label, 'Gemini');
  assert.equal(googleCard.shown, false);
  assert.notEqual(card.id, geminiCard.id);
  assert.notEqual(card.id, googleCard.id);
  assert.equal(card.source, 'shipped');

  assert.deepEqual(Object.keys(geminiAppMod).sort(), [
    'buildGeminiUsageUrl',
    'parseGeminiUsageGraphql',
    'scrapeGeminiApp',
  ]);
});

test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.ok(Object.keys(SCRAPERS).length >= 20);
  assert.equal(SCRAPERS['gemini-app'], geminiAppMod.scrapeGeminiApp);
  assert.equal(typeof SCRAPERS['gemini-app'], 'function');
  assert.equal(typeof SCRAPERS['gemini'], 'function');
  assert.notEqual(SCRAPERS['gemini'], SCRAPERS['gemini-app']);
  assert.equal('google' in SCRAPERS, false);
  assert.equal(SCRAPERS['ollama'], undefined);
  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.notEqual(SCRAPERS['ollama-cloud'], SCRAPERS['gemini-app']);
});

// -----------------------------------------------------------------------------
// WP-07 Trae Intl & CN (trae): entitlements parsers, cookie/JWT transport, guard
// -----------------------------------------------------------------------------

import * as traeMod from '../src/scraper/providers/trae.js';

interface TraeCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

const traeExpectedReasons = {
  missingIntlToken: 'set TRAE_ACCESS_TOKEN (IDE JWT from Trae intl) for TRAE_REGION=intl',
  missingCnCookie: 'set TRAE_COOKIE from a signed-in api.trae.cn request for TRAE_REGION=cn',
  enterprise: 'Trae enterprise seat quota is not exposed by consumer endpoints',
  cnSession: 'Trae CN session expired — re-paste TRAE_COOKIE',
  device4014: 'Trae entitlement request rejected (code 4014) — check token or TRAE_DEVICE_ID',
  rate4008: 'Trae entitlement rate/quota limited (code 4008) — back off and retry later',
  rate4011: 'Trae entitlement rate/quota limited (code 4011) — back off and retry later',
  requestFailed: 'Trae entitlement request failed or timed out',
  intlEmpty: 'Trae intl entitlement response had no active quota pack (shape or limit changed)',
  cnEmpty: 'Trae CN entitlement response had no usable credit quota or active pack data',
} as const;

function traeNowMs(): number {
  return 1788500000000;
}

function traeMakeJwt(payload: unknown): string {
  return `eyJhbGciOiJIUzI1NiJ9.${Buffer.from(JSON.stringify(payload)).toString('base64url')}.sig`;
}

function traeIntlFixture(): Record<string, unknown> {
  return {
    user_entitlement_pack_list: [
      {
        display_desc: 'Pro',
        package_name: 'must-not-be-used',
        entitlement_base_info: {
          start_time: 1786000000,
          end_time: 1788592000,
          quota: { basic_usage_limit: 20, bonus_usage_limit: 5 },
        },
        usage: { basic_usage_amount: 5, bonus_usage_amount: 1 },
      },
    ],
  };
}

function traeCnPack(limit: unknown, usedAmount?: unknown, endSec = 1789000000): Record<string, unknown> {
  return {
    group_type: 0,
    status: 1,
    display_desc: 'Pro pack',
    entitlement_base_info: {
      end_time: endSec,
      quota: { credits_limit: limit },
    },
    ...(usedAmount === undefined ? {} : { usage: { credits_amount: usedAmount } }),
  };
}

function traeTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/trae.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/trae.json',
  };
}

function traeSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'trae' ? card : undefined);
}

function traeMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: TraeCallRecord[] } {
  const calls: TraeCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function traeAssertPlaceholder(rows: import('../src/scraper/providers/base.js').RawBucket[], expectedReason?: string): void {
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'trae-entitlements');
  assert.equal(rows[0].provider, 'trae');
  assert.equal(rows[0].display_name, 'Trae');
  assert.equal(rows[0].window_label, 'Plan allowance');
  assert.equal(rows[0].tier_type, 'periodic_fixed');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].unavailable_reason, expectedReason ?? rows[0].unavailable_reason);
  const reconciled = reconcileCardWindows(traeTestCard(), rows);
  assert.equal(reconciled.length, 1);
  assert.equal(reconciled[0], rows[0]);
}

function traeAssertStateSchema(buckets: NormalizedQuotaBucket[], nowMs: number): void {
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));
}

test('trae: matrix 1 Intl combined USD allowance, split label, renewal and derived window hours', () => {
  const endSec = 1788592000;
  const nowMs = (endSec - 7200) * 1000;
  const rows = traeMod.parseTraeIntlEntitlements(traeIntlFixture(), nowMs);
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'trae-usage');
  assert.equal(row.provider, 'trae');
  assert.equal(row.display_name, 'Trae');
  assert.equal(row.window_label, 'Plan allowance');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 24);
  assert.equal(row.capacity.reset_unknown, undefined);
  assert.equal(row.capacity.resets_at, new Date(1788592000000).toISOString());
  assert.equal(row.capacity.reset_in_seconds, 7200);
  assert.equal(row.capacity.limit_window_hours, (1788592000 - 1786000000) / 3600);
  assert.equal(row.capacity.limit_window_hours, 720);
  assert.equal(row.capacity.limit_label, '$6.00 of $25.00 used (basic $5/$20, bonus $1/$5)');
  assert.ok((row.capacity.limit_label ?? '').includes('$'));
  assert.ok((row.capacity.limit_label ?? '').length <= 120);
  assert.deepEqual(row.renewal, {
    at: new Date(1788592000000).toISOString(),
    cycle: 'monthly',
    plan: 'Pro',
    source: 'provider_api',
  });
  assert.equal(row.renewal?.at, row.capacity.resets_at);
  assert.equal('waste_risk' in row, false);

  const shorter = traeIntlFixture() as { user_entitlement_pack_list: Array<{ entitlement_base_info: { start_time: number } }> };
  shorter.user_entitlement_pack_list[0].entitlement_base_info.start_time = endSec - 3600;
  assert.equal(traeMod.parseTraeIntlEntitlements(shorter, nowMs)[0].capacity.limit_window_hours, 1);

  const noStart = traeIntlFixture();
  const baseOnly = (noStart.user_entitlement_pack_list as Array<Record<string, unknown>>)[0].entitlement_base_info as Record<string, unknown>;
  delete baseOnly.start_time;
  const noStartRow = traeMod.parseTraeIntlEntitlements(noStart, nowMs)[0];
  assert.equal(noStartRow.capacity.limit_window_hours, undefined);

  const baseFallbackLabel = traeIntlFixture();
  const packs = baseFallbackLabel.user_entitlement_pack_list as Array<Record<string, unknown>>;
  delete packs[0].display_desc;
  (packs[0].entitlement_base_info as Record<string, unknown>).display_desc = 'Base Plan';
  assert.equal(traeMod.parseTraeIntlEntitlements(baseFallbackLabel, nowMs)[0].renewal?.plan, 'Base Plan');

  const card = traeTestCard();
  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 1);
  assert.equal(reconciled[0], rows[0]);
  const fin = finalizeBuckets(rows, traeSpecFor(card));
  traeAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);
});

test('trae: matrix 2 Intl end_time normalization, data fallback, invalid packs and wrapper placeholder', async () => {
  const nowMs = traeNowMs();
  const expectedIso = new Date(1788592000000).toISOString();
  for (const endRaw of [1788592000, '1788592000000', 1788592000000]) {
    const payload = traeIntlFixture();
    (payload.user_entitlement_pack_list as Array<Record<string, unknown>>)[0].entitlement_base_info = {
      start_time: 1786000000,
      end_time: endRaw,
      quota: { basic_usage_limit: 20, bonus_usage_limit: 5 },
    };
    const rows = traeMod.parseTraeIntlEntitlements(payload, nowMs);
    assert.equal(rows.length, 1);
    assert.equal(rows[0].capacity.resets_at, expectedIso);
  }

  const wrappedData = {
    data: {
      user_entitlement_pack_list: (traeIntlFixture().user_entitlement_pack_list as unknown[]),
    },
  };
  assert.equal(traeMod.parseTraeIntlEntitlements(wrappedData, nowMs)[0].capacity.resets_at, expectedIso);

  const baseOf = (mutate: (pack: Record<string, unknown>, base: Record<string, unknown>, quota: Record<string, unknown>) => void): Record<string, unknown> => {
    const payload = traeIntlFixture();
    const pack = (payload.user_entitlement_pack_list as Array<Record<string, unknown>>)[0];
    const base = pack.entitlement_base_info as Record<string, unknown>;
    const quota = base.quota as Record<string, unknown>;
    mutate(pack, base, quota);
    return payload;
  };
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, base) => { delete base.quota; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, _b, q) => { q.basic_usage_limit = 0; q.bonus_usage_limit = 0; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, _b, q) => { q.bonus_usage_limit = 'abc'; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, b) => { b.end_time = 1700000000; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((p) => { p.usage = { basic_usage_amount: 'bad' }; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(null, nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(traeIntlFixture(), Number.NaN), []);

  const mock = traeMakeFetch(() => ({ user_entitlement_pack_list: [{ entitlement_base_info: { end_time: 1788592000 } }] }));
  const rows = await traeMod.scrapeTrae({
    fetchJson: mock.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: traeMakeJwt({ sub: 'u1' }) },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(rows, traeExpectedReasons.intlEmpty);
  assert.equal(JSON.stringify(rows).includes('trae-usage'), false);
});

test('trae: matrix 3 CN aggregate credits use reset_unknown and enrich to priority 50 NONE', () => {
  const nowMs = 1788500000000;
  const payload = {
    is_credits_billing: true,
    usage_summary: { total_amount: 2000, consumed_amount: 500 },
    user_entitlement_pack_list: [
      { group_type: 0, status: 1, display_desc: 'Pro', entitlement_base_info: { end_time: 1789000000 } },
      { group_type: 0, status: 1, display_desc: 'Addon', entitlement_base_info: { end_time: 1789100000 } },
      { group_type: 1, status: 1, display_desc: 'BonusGroup', entitlement_base_info: { end_time: 1789200000 } },
      { group_type: 0, status: 0, display_desc: 'InactivePlan', entitlement_base_info: { end_time: 1789300000 } },
    ],
  };
  const rows = traeMod.parseTraeCnEntitlements(payload, nowMs);
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'trae-usage');
  assert.equal(row.capacity.used_pct, 25);
  assert.equal(row.capacity.reset_unknown, true);
  assert.equal(row.capacity.reset_in_seconds, 0);
  assert.equal(row.capacity.resets_at, undefined);
  assert.equal(row.renewal, undefined);
  assert.equal(row.capacity.limit_label, '500 / 2000 credits');
  assert.ok(!row.capacity.limit_label?.includes('$'));
  assert.equal(row.notes, 'Pro · Addon');

  const enriched = enrichBucket(row);
  assert.equal(enriched.waste_risk, 'NONE');
  assert.equal(enriched.routing_priority, 50);
  assert.equal(PRIORITY.UNKNOWN_RESET, 50);
  assert.equal(enriched.routing_priority, PRIORITY.UNKNOWN_RESET);
  assert.equal(enriched.waste_score, 0);
  assert.notEqual(enriched.waste_risk, 'CRITICAL');

  const card = traeTestCard();
  const fin = finalizeBuckets(rows, traeSpecFor(card));
  assert.equal(fin[0].routing_priority, 50);
  traeAssertStateSchema(fin, nowMs);
  assert.equal(reconcileCardWindows(card, rows).length, 1);

  const noLabels = traeMod.parseTraeCnEntitlements({ is_credits_billing: true, usage_summary: { total_amount: 100, consumed_amount: 10 }, user_entitlement_pack_list: [] }, nowMs);
  assert.equal(noLabels[0].notes, undefined);
});

test('trae: matrix 4 CN pack-sum fallback filters packs and handles total_amount <= 0 and USD label', () => {
  const nowMs = traeNowMs();
  const twoPacks = [
    traeCnPack(1000, 200, 1788592000),
    {
      group_type: 1,
      status: 1,
      entitlement_base_info: { end_time: '1788592000' },
      product_extra: { subscription_extra: { quota: { credits_limit: 500 } } },
      usage: { credits_amount: 50 },
    },
    traeCnPack(0, 999),
    traeCnPack(5000, 1, 1700000000),
    traeCnPack('abc', 400),
    traeCnPack(-5, 5),
  ];
  const missingFlag = traeMod.parseTraeCnEntitlements({ user_entitlement_pack_list: twoPacks }, nowMs);
  assert.equal(missingFlag.length, 1);
  assert.equal(missingFlag[0].model_id, 'trae-usage');
  assert.equal(missingFlag[0].capacity.used_pct, 16.7);
  assert.equal(missingFlag[0].capacity.limit_label, '250 / 1500 credits');
  assert.equal(missingFlag[0].capacity.reset_unknown, true);
  assert.equal(missingFlag[0].capacity.resets_at, undefined);
  assert.equal(missingFlag[0].renewal, undefined);

  const ignoredSummary = traeMod.parseTraeCnEntitlements({
    is_credits_billing: false,
    usage_summary: { total_amount: 99999, consumed_amount: 1 },
    user_entitlement_pack_list: twoPacks,
  }, nowMs);
  assert.equal(ignoredSummary[0].capacity.limit_label, '250 / 1500 credits');

  const zeroAggregate = traeMod.parseTraeCnEntitlements({
    is_credits_billing: true,
    usage_summary: { total_amount: 0, consumed_amount: 0 },
    user_entitlement_pack_list: twoPacks,
  }, nowMs);
  assert.equal(zeroAggregate[0].capacity.limit_label, '250 / 1500 credits');
  assert.equal(zeroAggregate[0].capacity.used_pct, 16.7);

  const omittedUsage = traeMod.parseTraeCnEntitlements({ user_entitlement_pack_list: [traeCnPack(1000, undefined)] }, nowMs);
  assert.equal(omittedUsage[0].capacity.used_pct, 0);
  assert.equal(omittedUsage[0].capacity.limit_label, '0 / 1000 credits');

  const badUsage = traeMod.parseTraeCnEntitlements({
    user_entitlement_pack_list: [traeCnPack(500, 'abc'), traeCnPack(500, 100, 1788600000)],
  }, nowMs);
  assert.equal(badUsage[0].capacity.limit_label, '100 / 500 credits');
  assert.equal(badUsage[0].capacity.used_pct, 20);

  const expireFallback = traeMod.parseTraeCnEntitlements({
    user_entitlement_pack_list: [{ status: 1, quota: undefined, expire_time: 1789000000, product_extra: { subscription_extra: { quota: { credits_limit: 300 } } }, usage: { credits_amount: 60 } }],
  }, nowMs);
  assert.equal(expireFallback[0].capacity.limit_label, '60 / 300 credits');

  const usd = traeMod.parseTraeCnEntitlements({ is_dollar_usage_billing: true, user_entitlement_pack_list: twoPacks }, nowMs);
  assert.equal(usd[0].capacity.limit_label, '250 / 1500 USD');
  assert.ok(!usd[0].capacity.limit_label?.includes('credits'));
});

test('trae: matrix 4 CN unlimited credits_limit -1 emits infoBucket and empty data returns lone placeholder', async () => {
  const nowMs = traeNowMs();
  const card = traeTestCard();
  const unlimited = traeMod.parseTraeCnEntitlements({
    user_entitlement_pack_list: [traeCnPack(-1, undefined, 1789000000), traeCnPack(1000, 100, 1789000000)],
  }, nowMs);
  assert.equal(unlimited.length, 1);
  assert.equal(unlimited[0].model_id, 'trae-usage');
  assert.equal(unlimited[0].info_only, true);
  assert.equal(unlimited[0].tier_type, 'metered');
  assert.equal(unlimited[0].capacity.limit_label, 'Unlimited');
  assert.equal(unlimited[0].capacity.balance_unit_label, undefined);
  assert.equal(unlimited[0].capacity.balance_count, undefined);
  assert.ok((unlimited[0].notes ?? '').includes('Unlimited'));
  const finInfo = finalizeBuckets(unlimited, traeSpecFor(card));
  assert.equal(bucketStatus(finInfo[0]), 'info');
  assert.equal(nextPickEligible(traeSpecFor(card), finInfo)(finInfo[0]), false);
  assert.equal(accountHasHeadroom(card, finInfo), false);
  assert.equal(reconcileCardWindows(card, unlimited).length, 1);
  traeAssertStateSchema(finInfo, nowMs);

  assert.deepEqual(traeMod.parseTraeCnEntitlements({ user_entitlement_pack_list: [traeCnPack(-1, undefined, 1700000000)] }, nowMs), []);
  assert.deepEqual(traeMod.parseTraeCnEntitlements({ is_credits_billing: true, usage_summary: { total_amount: -1, consumed_amount: 0 } }, nowMs), []);
  assert.deepEqual(traeMod.parseTraeCnEntitlements(null, nowMs), []);

  let emptyIdx = 0;
  const emptyMock = traeMakeFetch(() => { emptyIdx += 1; return emptyIdx === 1 ? { Result: { Token: 'fake-cn-jwt' } } : { is_credits_billing: true, usage_summary: { total_amount: 0, consumed_amount: 0 }, user_entitlement_pack_list: [] }; });
  const res = await traeMod.scrapeTrae({
    fetchJson: emptyMock.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: 'fake-cn-cookie=1' },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(res, traeExpectedReasons.cnEmpty);
});

test('trae: matrix 5 enterprise JWT guard skips Intl fetch and stops CN before entitlement call', async () => {
  const nowMs = traeNowMs();
  const tobJwt = traeMakeJwt({ data: { tob_tenant_id: 'tob_123' } });
  const tenantTobJwt = traeMakeJwt({ data: { tenant_id: 'tob_enterprise' } });
  assert.equal(traeMod.isTraeEnterpriseJwt(tobJwt), true);
  assert.equal(traeMod.isTraeEnterpriseJwt(tenantTobJwt), true);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ data: { tenant_id: 'user_1' } })), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ data: { tob_tenant_id: '' } })), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ sub: 'u1' })), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt(null)), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ data: [] })), false);
  for (const bad of ['garbage', 'a.b', 'a..c', '', 'e30.!!!.sig']) {
    assert.equal(traeMod.isTraeEnterpriseJwt(bad), false, bad);
  }
  assert.equal(traeMod.isTraeEnterpriseJwt(null as unknown as string), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(123 as unknown as string), false);

  const spy = traeMakeFetch(() => {
    throw new Error('fetch must not be called for enterprise token');
  });
  const intlRows = await traeMod.scrapeTrae({
    fetchJson: spy.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: tobJwt },
    nowMs: () => nowMs,
  });
  assert.equal(spy.calls.length, 0);
  traeAssertPlaceholder(intlRows, traeExpectedReasons.enterprise);
  assert.equal(JSON.stringify(intlRows).includes(tobJwt), false);

  const personalJwt = traeMakeJwt({ sub: 'u1' });
  assert.equal(traeMod.isTraeEnterpriseJwt(personalJwt), false);
  const okMock = traeMakeFetch(() => traeIntlFixture());
  const okRows = await traeMod.scrapeTrae({
    fetchJson: okMock.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: personalJwt },
    nowMs: () => nowMs,
  });
  assert.equal(okMock.calls.length, 1);
  assert.equal(okRows[0].model_id, 'trae-usage');

  let cnCalls = 0;
  const cnFetch = traeMakeFetch(() => {
    cnCalls += 1;
    return { Result: { Token: tobJwt } };
  });
  const cnRows = await traeMod.scrapeTrae({
    fetchJson: cnFetch.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: 'fake-cn-cookie=enterprise' },
    nowMs: () => nowMs,
  });
  assert.equal(cnCalls, 1);
  traeAssertPlaceholder(cnRows, traeExpectedReasons.enterprise);
  assert.equal(JSON.stringify(cnRows).includes(tobJwt), false);
});

test('trae: matrix 6 CN cookie exchange and v2 entitlement exact requests and no secret leakage', async () => {
  const nowMs = traeNowMs();
  const rawCookie = '  session_fake=cn-cookie-secret-123; other=x  ';
  const trimmedCookie = rawCookie.trim();
  let idx = 0;
  const mock = traeMakeFetch(() => {
    idx += 1;
    if (idx === 1) return { Result: { Token: '  fake-cn-jwt  ' } };
    return {
      is_credits_billing: true,
      usage_summary: { total_amount: 2000, consumed_amount: 500 },
      user_entitlement_pack_list: [{ group_type: 0, status: 1, display_desc: 'Pro' }],
    };
  });
  const rows = await traeMod.scrapeTrae({
    fetchJson: mock.fetchJson,
    env: { TRAE_REGION: ' CN ', TRAE_COOKIE: rawCookie, TRAE_GLOBAL_CLUSTER: 'us', TRAE_ACCESS_TOKEN: 'must-be-ignored' },
    nowMs: () => nowMs,
  });
  assert.equal(mock.calls.length, 2);
  assert.deepEqual(mock.calls.map((c) => c.url), [
    'https://api.trae.cn/cloudide/api/v3/common/GetUserToken',
    'https://api.trae.cn/trae/api/v2/pay/user_current_entitlement_list',
  ]);
  const c1 = mock.calls[0];
  assert.equal(c1.init?.method, 'POST');
  assert.equal(c1.init?.redirect, 'manual');
  assert.equal(c1.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.deepEqual(c1.init?.headers, {
    Cookie: trimmedCookie,
    'Content-Type': 'application/json',
    Origin: 'https://www.trae.cn',
    Referer: 'https://www.trae.cn/',
  });
  assert.equal(c1.init?.body, '{}');

  const c2 = mock.calls[1];
  assert.equal(c2.init?.method, 'POST');
  assert.equal(c2.init?.redirect, 'manual');
  assert.equal(c2.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.deepEqual(c2.init?.headers, {
    Authorization: 'Cloud-IDE-JWT fake-cn-jwt',
    Cookie: trimmedCookie,
    'Content-Type': 'application/json',
    Origin: 'https://www.trae.cn',
    Referer: 'https://www.trae.cn/',
  });
  const authHeader = (c2.init?.headers as Record<string, string>).Authorization;
  assert.ok(authHeader.startsWith('Cloud-IDE-JWT '));
  assert.ok(!authHeader.startsWith('Bearer '));
  assert.deepEqual(JSON.parse(String(c2.init?.body)), { require_usage: true, full_data: true });
  assert.equal(JSON.parse(String(c2.init?.body)).require_usage, true);
  for (const c of mock.calls) assert.equal(c.url.includes('ExchangeToken'), false);

  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'trae-usage');
  assert.equal(rows[0].capacity.used_pct, 25);
  const outText = JSON.stringify(rows);
  assert.equal(outText.includes('fake-cn-jwt'), false);
  assert.equal(outText.includes(trimmedCookie), false);
  assert.equal(outText.includes('session_fake'), false);
});

test('trae: matrix 6 CN GetUserToken code/missing Token and HTTP failure mapping without leaks', async () => {
  const nowMs = traeNowMs();
  const cookie = 'session_fake=cn-cookie-supersecret';
  for (const [body, expected] of [
    [{ code: 1001 }, traeExpectedReasons.cnSession],
    [{ code: 1001, Result: { Token: 'should-not-be-used' } }, traeExpectedReasons.cnSession],
    [{ Result: {} }, traeExpectedReasons.cnSession],
    [{ Result: { Token: '   ' } }, traeExpectedReasons.cnSession],
    [{ code: 4014, message: `reflect ${cookie}` }, traeExpectedReasons.device4014],
    [{ code: 4008, message: cookie }, traeExpectedReasons.rate4008],
    [{ code: 4011 }, traeExpectedReasons.rate4011],
    [{ code: 9999 }, traeExpectedReasons.cnSession],
  ] as Array<[unknown, string]>) {
    const mock = traeMakeFetch(() => body);
    const rows = await traeMod.scrapeTrae({
      fetchJson: mock.fetchJson,
      env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    assert.equal(mock.calls.length, 1, JSON.stringify(body));
    traeAssertPlaceholder(rows, expected);
    assert.equal(JSON.stringify(rows).includes(cookie), false);
    assert.equal(JSON.stringify(rows).includes('reflect'), false);
  }

  const http401 = traeMakeFetch(() => {
    throw new scraperBase.HttpError(401, 'https://api.trae.cn/cloudide/api/v3/common/GetUserToken', `body ${cookie}`);
  });
  const r401 = await traeMod.scrapeTrae({
    fetchJson: http401.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  assert.equal(http401.calls.length, 1);
  traeAssertPlaceholder(r401, 'Trae credential rejected or expired (HTTP 401) — refresh TRAE_COOKIE');
  assert.equal(JSON.stringify(r401).includes(cookie), false);

  let n = 0;
  const http429Call2 = traeMakeFetch(() => {
    n += 1;
    if (n === 1) return { Result: { Token: 'fake-cn-jwt-secret-xyz' } };
    throw new scraperBase.HttpError(429, 'https://api.trae.cn/trae/api/v2/pay/user_current_entitlement_list', `bad ${cookie} fake-cn-jwt-secret-xyz`, 45);
  });
  const r429 = await traeMod.scrapeTrae({
    fetchJson: http429Call2.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  assert.equal(http429Call2.calls.length, 2);
  traeAssertPlaceholder(r429, 'Trae entitlement rate limited (HTTP 429) — retry after 45s');
  assert.equal(JSON.stringify(r429).includes(cookie), false);
  assert.equal(JSON.stringify(r429).includes('fake-cn-jwt-secret-xyz'), false);

  const timeout = traeMakeFetch(() => {
    throw new Error(`socket timeout with ${cookie}`);
  });
  const rTimeout = await traeMod.scrapeTrae({
    fetchJson: timeout.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(rTimeout, traeExpectedReasons.requestFailed);

  let cnBizN = 0;
  const cnBiz = traeMakeFetch(() => {
    cnBizN += 1;
    return cnBizN === 1 ? { code: 0, Result: { Token: 'fake-cn-jwt' } } : { code: 1001, message: cookie };
  });
  const rCnBiz = await traeMod.scrapeTrae({
    fetchJson: cnBiz.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  assert.equal(cnBiz.calls.length, 2);
  traeAssertPlaceholder(rCnBiz, traeExpectedReasons.cnSession);
  assert.equal(JSON.stringify(rCnBiz).includes(cookie), false);
});

test('trae: matrix 7 Intl cluster hosts, exact headers, device-id toggle, region isolation and 4014', async () => {
  const nowMs = traeNowMs();
  const token = traeMakeJwt({ sub: 'intl-user-1' });
  for (const [cluster, expectedHost, deviceId, expectDevice] of [
    [undefined, 'api-sg-central.trae.ai', undefined, false],
    ['sg', 'api-sg-central.trae.ai', undefined, false],
    [' US ', 'api-us-east.trae.ai', ' device-abc ', true],
    ['bogus', 'api-sg-central.trae.ai', '', false],
  ] as Array<[string | undefined, string, string | undefined, boolean]>) {
    const mock = traeMakeFetch(() => traeIntlFixture());
    const env: Record<string, string> = { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token };
    if (cluster !== undefined) env.TRAE_GLOBAL_CLUSTER = cluster;
    if (deviceId !== undefined) env.TRAE_DEVICE_ID = deviceId;
    const rows = await traeMod.scrapeTrae({ fetchJson: mock.fetchJson, env, nowMs: () => nowMs });
    assert.equal(mock.calls.length, 1);
    const call = mock.calls[0];
    assert.equal(call.url, `https://${expectedHost}/trae/api/v1/pay/user_current_entitlement_list`);
    assert.ok(!call.url.includes('trae.cn'));
    assert.equal(call.init?.method, 'POST');
    assert.equal(call.init?.redirect, 'manual');
    assert.equal(call.init?.body, '{}');
    assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    const expectedHeaders: Record<string, string> = {
      'Content-Type': 'application/json',
      Accept: 'application/json',
      Authorization: `Cloud-IDE-JWT ${token}`,
      'X-Cloudide-Token': token,
      'x-ide-token': token,
      'x-app-id': '6eefa01c-1036-4c7e-9ca5-d891f63bfcd8',
      'x-app-version': '3.5.51',
      'x-ide-version': '3.5.51',
    };
    if (expectDevice) expectedHeaders['x-device-id'] = deviceId?.trim() ?? '';
    assert.deepEqual(call.init?.headers, expectedHeaders);
    assert.equal('x-device-id' in (call.init?.headers as Record<string, string>), expectDevice);
    assert.equal(rows[0].model_id, 'trae-usage');
  }

  const biz4014 = traeMakeFetch(() => ({ code: 4014, message: `reflected ${token}` }));
  const r4014 = await traeMod.scrapeTrae({
    fetchJson: biz4014.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token, TRAE_DEVICE_ID: 'dev1' },
    nowMs: () => nowMs,
  });
  assert.equal(biz4014.calls.length, 1);
  traeAssertPlaceholder(r4014, traeExpectedReasons.device4014);
  assert.equal(JSON.stringify(r4014).includes(token), false);

  const http401 = traeMakeFetch(() => {
    throw new scraperBase.HttpError(401, 'https://api-sg-central.trae.ai/trae/api/v1/pay/user_current_entitlement_list', token);
  });
  const r401 = await traeMod.scrapeTrae({
    fetchJson: http401.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token },
    nowMs: () => nowMs,
  });
  assert.equal(http401.calls.length, 1);
  traeAssertPlaceholder(r401, 'Trae credential rejected or expired (HTTP 401) — refresh TRAE_ACCESS_TOKEN');
  assert.equal(JSON.stringify(r401).includes(token), false);

  const http500 = traeMakeFetch(() => {
    throw new scraperBase.HttpError(503, 'https://api-sg-central.trae.ai/x', token);
  });
  const r500 = await traeMod.scrapeTrae({
    fetchJson: http500.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(r500, 'Trae entitlement request failed (HTTP 503)');
});

test('trae: missing credentials and unknown region never cross regions or call transport', async () => {
  const nowMs = traeNowMs();
  const spy = traeMakeFetch(() => {
    throw new Error('no transport expected');
  });
  const missingIntl = await traeMod.scrapeTrae({
    fetchJson: spy.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: '  ', TRAE_COOKIE: 'cookie-set-but-not-intl' },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(missingIntl, traeExpectedReasons.missingIntlToken);

  const missingCn = await traeMod.scrapeTrae({
    fetchJson: spy.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: ' ', TRAE_ACCESS_TOKEN: traeMakeJwt({ sub: 'u1' }), TRAE_GLOBAL_CLUSTER: 'us' },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(missingCn, traeExpectedReasons.missingCnCookie);
  assert.equal(spy.calls.length, 0);

  const unknownRegion = traeMakeFetch(() => traeIntlFixture());
  await traeMod.scrapeTrae({
    fetchJson: unknownRegion.fetchJson,
    env: { TRAE_REGION: 'us', TRAE_ACCESS_TOKEN: traeMakeJwt({ sub: 'u1' }) },
    nowMs: () => nowMs,
  });
  assert.equal(unknownRegion.calls.length, 1);
  assert.ok(unknownRegion.calls[0].url.startsWith('https://api-sg-central.trae.ai/'));
  assert.ok(!unknownRegion.calls.some((c) => c.url.includes('ide_user_ent_usage') || c.url.includes('ExchangeToken')));
});

test('trae: card spec, SCRAPERS registration, reconciliation, StateSchema and pure parser safety', () => {
  const rawCard = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/trae.json', import.meta.url), 'utf8'),
  ) as Record<string, unknown>;
  assert.equal('billing' in rawCard, false);
  const rawWindows = rawCard.windows as Array<Record<string, unknown>>;
  assert.equal(rawWindows.length, 1);
  assert.equal('hours' in rawWindows[0], false);

  const card = traeTestCard();
  assert.equal(card.id, 'trae');
  assert.equal(card.label, 'Trae');
  assert.equal(card.company, 'ByteDance');
  assert.equal(card.url, 'https://www.trae.ai/');
  assert.equal(card.website, 'https://www.bytedance.com');
  assert.equal(card.palette, 'orange');
  assert.equal(card.order, 190);
  assert.deepEqual(card.aliases, ['trae', 'trae ai']);
  assert.equal(card.shown, false);
  assert.deepEqual(card.windows, [
    {
      id: 'trae-usage',
      label: 'Plan allowance',
      kind: 'monthly',
      tier: 'periodic_fixed',
      optional: true,
      display: 'percent',
    },
  ]);
  assert.ok(!(card.notes ?? '').includes('console-only'));
  assert.ok((card.notes ?? '').length <= 500);

  assert.ok(Object.keys(SCRAPERS).length >= 20);
  assert.equal(SCRAPERS['trae'], traeMod.scrapeTrae);
  assert.equal(typeof SCRAPERS['trae'], 'function');
  assert.equal(typeof SCRAPERS['gemini-app'], 'function');
  assert.deepEqual(Object.keys(traeMod).sort(), [
    'isTraeEnterpriseJwt',
    'parseTraeCnEntitlements',
    'parseTraeIntlEntitlements',
    'scrapeTrae',
  ]);

  assert.deepEqual(traeMod.parseTraeCnEntitlements(Symbol('x'), traeNowMs()), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(123, traeNowMs()), []);
});

// -----------------------------------------------------------------------------
// WP-08 Perplexity consumer (perplexity): remaining-only query infoBucket rows
// -----------------------------------------------------------------------------

import * as perplexityMod from '../src/scraper/providers/perplexity.js';

type PerplexityRawBucket = import('../src/scraper/providers/base.js').RawBucket;

interface PerplexityCallRecord {
  url: string;
  init?: RequestInit;
}

const perplexityAllUrls: string[] = [];
const perplexityTokenSecret = 'eyJfake.perplexity-secret-abcdef.sig';
const perplexityCookieSecret = '__Secure-next-auth.session-token=perplexity-secret-abcdef.cookiepart';
const perplexityDefaultUa =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

const perplexityExpectedReasons = {
  missingCred: 'set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools',
  cloudflare: 'Perplexity Cloudflare challenge — paste a fresh session cookie or retry later',
  requestFailed: 'Perplexity rate-limit request failed or timed out',
  unauthorized:
    'Perplexity session token or cookie rejected (HTTP 401) — re-paste PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE',
  invalidJson: 'Perplexity response was not valid JSON (shape changed)',
  emptyCounts:
    'Perplexity response reported no remaining query counts (all remaining_* fields missing)',
} as const;

const perplexityAtMs = Date.parse('2026-12-22T12:00:00.000Z');

function perplexityTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/perplexity.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/perplexity.json',
  };
}

function perplexitySpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'perplexity' ? card : undefined);
}

function perplexityFetchSpy(
  respond: (url: string, init?: RequestInit) => Response | Promise<Response>,
): { calls: PerplexityCallRecord[]; fetchFn: typeof globalThis.fetch } {
  const calls: PerplexityCallRecord[] = [];
  const fetchFn = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url =
      typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    calls.push({ url, init });
    perplexityAllUrls.push(url);
    return respond(url, init);
  }) as typeof globalThis.fetch;
  return { calls, fetchFn };
}

function perplexityAssertPlaceholder(
  rows: PerplexityRawBucket[],
  expectedReason: string,
): void {
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'perplexity-usage');
  assert.equal(row.provider, 'perplexity');
  assert.equal(row.display_name, 'Perplexity');
  assert.equal(row.window_label, 'Query limits');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.unavailable, true);
  assert.equal(row.unavailable_reason, expectedReason);
  assert.equal(row.notes, expectedReason);
  assert.equal(row.info_only, undefined);
  assert.equal(row.capacity.limit_label, undefined);
  assert.equal(row.capacity.balance_count, undefined);
  assert.equal(row.capacity.balance_usd, undefined);
  assert.equal(typeof row.last_updated, 'string');
  assert.equal('waste_risk' in row, false, 'wrapper must return raw unenriched buckets');
  assert.equal('routing_priority' in row, false);
  const enriched = enrichBucket(row);
  assert.equal(bucketStatus(enriched), 'unavailable');
}

function perplexityAssertNoSecrets(rows: PerplexityRawBucket[]): void {
  const serialized = JSON.stringify(rows);
  assert.ok(!serialized.includes('perplexity-secret-abcdef'), 'secret substring leaked in output');
  assert.ok(!serialized.includes(perplexityTokenSecret), 'token leaked in output');
  assert.ok(!serialized.includes(perplexityCookieSecret), 'cookie leaked in output');
}

function perplexityFinalizeAndValidate(
  card: LoadedCard,
  rawRows: PerplexityRawBucket[],
): NormalizedQuotaBucket[] {
  const fin = finalizeBuckets(rawRows, perplexitySpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date().toISOString(),
    source: 'real',
    buckets: fin,
  });
  assert.equal(
    parsed.success,
    true,
    parsed.success ? '' : JSON.stringify(parsed.error.issues),
  );
  return fin;
}

test('perplexity: card spec declares 4 optional note windows, keeps identity and exports exact surface', () => {
  const card = perplexityTestCard();
  assert.equal(card.id, 'perplexity');
  assert.equal(card.label, 'Perplexity');
  assert.equal(card.company, 'Perplexity AI');
  assert.equal(card.url, 'https://www.perplexity.ai/settings/account');
  assert.equal(card.website, 'https://www.perplexity.ai');
  assert.equal(card.palette, 'blue');
  assert.equal(card.order, 180);
  assert.deepEqual(card.aliases, ['perplexity', 'pplx', 'sonar']);
  assert.equal(card.shown, false);
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.usage, {});
  assert.deepEqual(card.windows, [
    { id: 'perplexity-pro', label: 'Pro Search', kind: 'other', tier: 'metered', optional: true, display: 'note' },
    { id: 'perplexity-research', label: 'Deep Research', kind: 'other', tier: 'metered', optional: true, display: 'note' },
    { id: 'perplexity-labs', label: 'Labs', kind: 'other', tier: 'metered', optional: true, display: 'note' },
    { id: 'perplexity-agentic', label: 'Agentic Research', kind: 'other', tier: 'metered', optional: true, display: 'note' },
  ]);
  assert.ok(!card.windows.some((w) => w.id === 'perplexity-credits'));
  assert.ok(!(card.notes ?? '').includes('no usage API'));
  assert.ok(!(card.notes ?? '').includes('console-only'));
  assert.ok((card.notes ?? '').includes('/rest/rate-limit/all'));
  assert.ok((card.notes ?? '').length <= 500);

  const providerScraper: import('../src/scraper/providers/base.js').ProviderScraper =
    perplexityMod.scrapePerplexity;
  assert.equal(typeof providerScraper, 'function');
  assert.deepEqual(Object.keys(perplexityMod).sort(), [
    'parsePerplexityRateLimits',
    'scrapePerplexity',
  ]);
  assert.deepEqual(
    [
      scraperBase.strictNumber('') === undefined,
      scraperBase.strictNumber('600') === 600,
      scraperBase.strictNumber(null) === undefined,
      scraperBase.strictNumber(true) === undefined,
    ],
    [true, true, true, true],
  );
});

test('perplexity: full fixture maps 4 counts in fixed order as non-routing info_only rows (matrix 1)', () => {
  const card = perplexityTestCard();
  const payload = {
    remaining_agentic_research: 0,
    model_specific_limits: { 'gpt-5.2': { remaining: 50 } },
    remaining_labs: 25,
    free_queries: { available: true, remaining_detail: { kind: 'exact', remaining: 10 } },
    remaining_research: 10,
    remaining_pro: 600,
  };
  const rows = perplexityMod.parsePerplexityRateLimits(payload);
  assert.equal(rows.length, 4);
  assert.deepEqual(rows.map((r) => r.model_id), [
    'perplexity-pro',
    'perplexity-research',
    'perplexity-labs',
    'perplexity-agentic',
  ]);
  assert.deepEqual(rows.map((r) => r.capacity.balance_count), [600, 10, 25, 0]);
  assert.deepEqual(rows.map((r) => r.window_label), ['Pro Search', 'Deep Research', 'Labs', 'Agentic Research']);
  for (const row of rows) {
    assert.equal(row.provider, 'perplexity');
    assert.equal(row.display_name, 'Perplexity');
    assert.equal(row.tier_type, 'metered');
    assert.equal(row.info_only, true);
    assert.equal(row.unavailable, undefined);
    assert.equal(typeof row.capacity.balance_count, 'number');
    assert.equal(row.capacity.balance_unit_label, 'queries');
    assert.equal(row.capacity.limit_label, undefined);
    assert.equal('limit_label' in row.capacity, false);
    assert.equal('resets_at' in row.capacity, false, 'no reset timestamp fabricated');
    assert.equal(row.capacity.resets_at, undefined);
    assert.equal(row.capacity.reset_in_seconds, 0);
    assert.equal(row.renewal, undefined);
    assert.equal(row.capacity.balance_usd, undefined);
    assert.equal(row.capacity.backup_enabled, undefined);
    assert.equal(row.notes, undefined);
    assert.equal(row.account, undefined);
    assert.equal(typeof row.last_updated, 'string');
    assert.equal('waste_risk' in row, false);
  }

  const enriched = rows.map(enrichBucket);
  for (const e of enriched) {
    assert.equal(bucketStatus(e), 'info');
    assert.equal(statusLib.bucketStatusLabel(bucketStatus(e)), 'INFO');
    assert.equal(statusMeta(bucketStatus(e)).label, 'INFO');
    assert.equal(e.waste_risk, 'NONE');
    assert.equal(e.routing_priority, 1000);
    assert.equal(e.routing_priority, PRIORITY.INFO_ONLY);
    assert.equal(e.waste_score, 0);
    assert.equal(usableBackup(e), false);
    assert.equal(nextPickEligible(perplexitySpecFor(card), enriched)(e), false);
  }
  assert.equal(accountHasHeadroom(card, enriched), false);
  assert.equal(accountHasHeadroom(card, enriched), accountHasHeadroom(card, []));
  assert.equal(providerAvailability(card, enriched), 'info');
  assert.equal(providerAvailability(card, enriched.filter((r) => r.model_id === 'perplexity-pro')), 'info');

  const reconciled = reconcileCardWindows(card, enriched);
  assert.equal(reconciled.length, 4);
  assert.deepEqual(reconciled.map((r) => r.model_id), rows.map((r) => r.model_id));

  const fin = perplexityFinalizeAndValidate(card, rows);
  assert.equal(fin.length, 4);
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(fin.every((b) => nextPickEligible(perplexitySpecFor(card), fin)(b) === false), true);

  // renderQuotaText filters hidden cards (perplexity shown:false) via summarizeState,
  // so project onto a shown provider id just like Foundation test line 1585.
  const text = renderQuotaText({
    schema_version: 1,
    generated_at: new Date(perplexityAtMs).toISOString(),
    source: 'real',
    buckets: fin.map((b) => ({ ...b, provider: 'anthropic' })),
  });
  const proLine = text.split('\n').find((l) => l.includes('Pro Search')) ?? '';
  assert.ok(proLine.length > 0, 'expected Pro Search line in text report');
  assert.ok(proLine.includes('INFO'), proLine);
  assert.ok(proLine.includes('600 queries'), proLine);
  assert.ok(!proLine.includes('%'), `info row rendered percent: ${proLine}`);
  assert.ok(!proLine.includes('['), `info row rendered bar: ${proLine}`);
  const agentLine = text.split('\n').find((l) => l.includes('Agentic Research')) ?? '';
  assert.ok(agentLine.includes('0 queries'), agentLine);
  assert.ok(!agentLine.includes('%'), agentLine);
});

test('perplexity: partial and labs-only fields emit only present rows and omit other optional windows (matrix 2)', () => {
  const card = perplexityTestCard();
  const proOnly = perplexityMod.parsePerplexityRateLimits({
    remaining_pro: 42,
    model_specific_limits: { 'gpt-5.2': { remaining: 999 } },
  });
  assert.equal(proOnly.length, 1);
  assert.equal(proOnly[0].model_id, 'perplexity-pro');
  assert.equal(proOnly[0].capacity.balance_count, 42);
  const reconciledPro = reconcileCardWindows(card, proOnly);
  assert.equal(reconciledPro.length, 1);
  assert.equal(reconciledPro.some((r) => r.unavailable), false);

  const labsOnly = perplexityMod.parsePerplexityRateLimits({ remaining_labs: 3 });
  assert.equal(labsOnly.length, 1);
  assert.equal(labsOnly[0].model_id, 'perplexity-labs');
  assert.equal(labsOnly[0].capacity.balance_count, 3);
  assert.equal(reconcileCardWindows(card, labsOnly).length, 1);

  const agenticOnly = perplexityMod.parsePerplexityRateLimits({ remaining_agentic_research: 7 });
  assert.equal(agenticOnly.length, 1);
  assert.equal(agenticOnly[0].model_id, 'perplexity-agentic');
  assert.equal(agenticOnly[0].capacity.balance_count, 7);
  assert.equal(reconcileCardWindows(card, agenticOnly).length, 1);
});

test('perplexity: parser strict count rules reject blank/null/negative/garbage and accept zero and numeric strings (matrices 3 and 4)', () => {
  const emptyInputs: unknown[] = [
    {},
    { remaining_pro: null, remaining_research: 'n/a' },
    { remaining_pro: '' },
    { remaining_pro: '   ' },
    { remaining_pro: true, remaining_research: false },
    { remaining_pro: NaN, remaining_research: Infinity },
    { remaining_pro: -1, remaining_labs: -0.5 },
    { model_specific_limits: { 'gpt-5.2': { remaining: 50 } }, free_queries: { remaining: 10 } },
    { sources: { source_to_limit: { web: 10 } } },
    null,
    undefined,
    [],
    'remaining_pro=600',
    123,
    Symbol('x'),
  ];
  for (const input of emptyInputs) {
    assert.deepEqual(perplexityMod.parsePerplexityRateLimits(input), [], String(input));
  }

  const mixed = perplexityMod.parsePerplexityRateLimits({
    remaining_pro: '',
    remaining_research: -1,
    remaining_labs: 'abc',
    remaining_agentic_research: 0,
  });
  assert.equal(mixed.length, 1);
  assert.equal(mixed[0].model_id, 'perplexity-agentic');
  assert.equal(mixed[0].capacity.balance_count, 0);

  const strings = perplexityMod.parsePerplexityRateLimits({
    remaining_pro: '600',
    remaining_research: '0',
  });
  assert.equal(strings.length, 2);
  assert.equal(strings[0].model_id, 'perplexity-pro');
  assert.equal(strings[0].capacity.balance_count, 600);
  assert.equal(typeof strings[0].capacity.balance_count, 'number');
  assert.equal(strings[1].model_id, 'perplexity-research');
  assert.equal(strings[1].capacity.balance_count, 0);

  const mixedValid = perplexityMod.parsePerplexityRateLimits({ remaining_pro: '', remaining_research: 5 });
  assert.equal(mixedValid.length, 1);
  assert.equal(mixedValid[0].model_id, 'perplexity-research');
  assert.equal(mixedValid[0].capacity.balance_count, 5);
});

test('perplexity: full scraper returns lone perplexity-usage placeholder on empty parser results or bad JSON (matrix 3)', async () => {
  const card = perplexityTestCard();
  const bodies = [
    JSON.stringify({}),
    JSON.stringify({ remaining_pro: null, remaining_research: 'n/a' }),
    JSON.stringify({ remaining_pro: '' }),
    JSON.stringify({ model_specific_limits: { 'gpt-5.2': { remaining: 50 } }, free_queries: { available: true } }),
    JSON.stringify(null),
    JSON.stringify([]),
  ];
  for (const body of bodies) {
    const spy = perplexityFetchSpy(() => new Response(body, { status: 200 }));
    const res = await perplexityMod.scrapePerplexity({
      fetch: spy.fetchFn,
      env: { PERPLEXITY_COOKIE: perplexityCookieSecret },
      nowMs: () => perplexityAtMs,
    });
    perplexityAssertPlaceholder(res, perplexityExpectedReasons.emptyCounts);
    perplexityAssertNoSecrets(res);
    assert.equal(spy.calls.length, 1);
    assert.equal(reconcileCardWindows(card, res).length, 1);
    assert.equal(reconcileCardWindows(card, res)[0].model_id, 'perplexity-usage');
    perplexityFinalizeAndValidate(card, res);
  }

  const badJsonSpy = perplexityFetchSpy(
    () => new Response(`{"broken": perplexity-secret-abcdef`, { status: 200 }),
  );
  const badJson = await perplexityMod.scrapePerplexity({
    fetch: badJsonSpy.fetchFn,
    env: { PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret },
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(badJson, perplexityExpectedReasons.invalidJson);
  perplexityAssertNoSecrets(badJson);
  assert.equal(badJsonSpy.calls.length, 1);
  assert.equal(reconcileCardWindows(card, badJson).length, 1);
});

test('perplexity: Cloudflare 403, cf-mitigated and reflected HTML challenge bodies map to exact safe reason (matrix 5)', async () => {
  const card = perplexityTestCard();
  const env = {
    PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret,
    PERPLEXITY_COOKIE: perplexityCookieSecret,
  };
  const cases: Array<() => Response> = [
    () =>
      new Response('<html><title>Just a moment...</title></html>', {
        status: 403,
        headers: { 'cf-mitigated': 'challenge' },
      }),
    () => new Response('Forbidden perplexity-secret-abcdef', { status: 403 }),
    () =>
      new Response(`<html><body>Just a moment... ${perplexityCookieSecret} ${perplexityTokenSecret}</body></html>`, {
        status: 200,
      }),
    () =>
      new Response(`<HTML><BODY>Just A Moment... perplexity-secret-abcdef</BODY></HTML>`, {
        status: 503,
      }),
    () =>
      new Response(`{"remaining_pro":600,"echo":"${perplexityCookieSecret}"}`, {
        status: 200,
        headers: { 'cf-mitigated': 'challenge' },
      }),
  ];
  for (const makeRes of cases) {
    const spy = perplexityFetchSpy(() => makeRes());
    const res = await perplexityMod.scrapePerplexity({
      fetch: spy.fetchFn,
      env,
      nowMs: () => perplexityAtMs,
    });
    perplexityAssertPlaceholder(res, perplexityExpectedReasons.cloudflare);
    assert.ok(res[0].unavailable_reason?.includes('Cloudflare'));
    assert.ok(res[0].unavailable_reason?.includes('challenge'));
    perplexityAssertNoSecrets(res);
    assert.equal(spy.calls.length, 1);
    assert.equal(reconcileCardWindows(card, res).length, 1);
    perplexityFinalizeAndValidate(card, res);
  }
});

test('perplexity: Bearer precedence, exact headers, UA override and raw GET contract (matrix 6)', async () => {
  const fullFixture = {
    remaining_pro: 600,
    remaining_research: 10,
    remaining_labs: 25,
    remaining_agentic_research: 0,
  };
  const spy = perplexityFetchSpy(() => new Response(JSON.stringify(fullFixture), { status: 200 }));

  const bothRows = await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: {
      PERPLEXITY_SESSION_TOKEN: `  ${perplexityTokenSecret}  `,
      PERPLEXITY_COOKIE: perplexityCookieSecret,
    },
    nowMs: () => perplexityAtMs,
  });
  assert.equal(bothRows.length, 4);
  assert.equal(bothRows.every((r) => !('waste_risk' in r) && !r.unavailable), true);
  assert.deepEqual(spy.calls[0].init?.headers, {
    Authorization: `Bearer ${perplexityTokenSecret}`,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': perplexityDefaultUa,
  });
  const bearerHeaders = spy.calls[0].init?.headers as Record<string, string>;
  assert.equal('Cookie' in bearerHeaders, false);
  assert.ok(bearerHeaders['User-Agent'].includes('Chrome/'));

  await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret },
    nowMs: () => perplexityAtMs,
  });
  assert.deepEqual(spy.calls[1].init?.headers, {
    Authorization: `Bearer ${perplexityTokenSecret}`,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': perplexityDefaultUa,
  });

  await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_COOKIE: `  ${perplexityCookieSecret}  ` },
    nowMs: () => perplexityAtMs,
  });
  const cookieHeaders = spy.calls[2].init?.headers as Record<string, string>;
  assert.deepEqual(cookieHeaders, {
    Cookie: perplexityCookieSecret,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': perplexityDefaultUa,
  });
  assert.equal('Authorization' in cookieHeaders, false);

  const customUa = 'CustomChromeUA/131.0 (paired with cf_clearance)';
  await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_COOKIE: perplexityCookieSecret, PERPLEXITY_USER_AGENT: `  ${customUa}  ` },
    nowMs: () => perplexityAtMs,
  });
  assert.deepEqual(spy.calls[3].init?.headers, {
    Cookie: perplexityCookieSecret,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': customUa,
  });

  assert.equal(spy.calls.length, 4);
  for (const call of spy.calls) {
    assert.equal(call.url, 'https://www.perplexity.ai/rest/rate-limit/all');
    assert.equal(call.init?.method, 'GET');
    assert.equal(call.init?.redirect, 'manual');
    assert.ok(call.init?.signal instanceof AbortSignal);
    assert.equal(call.init?.signal.aborted, false);
    assert.ok(scraperBase.HTTP_TIMEOUT_MS >= 10_000 && scraperBase.HTTP_TIMEOUT_MS <= 15_000);
  }
});

test('perplexity: missing credentials make zero HTTP calls and manual 3xx redirects are never followed (matrix 6)', async () => {
  const card = perplexityTestCard();
  for (const env of [{}, { PERPLEXITY_SESSION_TOKEN: '   ', PERPLEXITY_COOKIE: '' }]) {
    const spy = perplexityFetchSpy(() => new Response('{}', { status: 200 }));
    const res = await perplexityMod.scrapePerplexity({
      fetch: spy.fetchFn,
      env,
      nowMs: () => perplexityAtMs,
    });
    perplexityAssertPlaceholder(res, perplexityExpectedReasons.missingCred);
    assert.equal(spy.calls.length, 0);
    assert.equal(reconcileCardWindows(card, res).length, 1);
  }

  const spy = perplexityFetchSpy(
    () =>
      new Response('redirect perplexity-secret-abcdef', {
        status: 302,
        headers: { location: 'https://www.perplexity.ai/login?next=perplexity-secret-abcdef' },
      }),
  );
  const res = await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_COOKIE: perplexityCookieSecret },
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(res, 'Perplexity redirect not followed (HTTP 302)');
  perplexityAssertNoSecrets(res);
  assert.ok(!JSON.stringify(res).includes('login'));
  assert.ok(!JSON.stringify(res).includes('perplexity.ai/login'));
  assert.equal(spy.calls.length, 1);
});

test('perplexity: 429 single-attempt Retry-After, 401, non-2xx, network and text failures never throw or leak (matrix 6)', async () => {
  const card = perplexityTestCard();
  const env = { PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret, PERPLEXITY_COOKIE: perplexityCookieSecret };

  const retrySpy = perplexityFetchSpy(
    () => new Response('slow down perplexity-secret-abcdef', { status: 429, headers: { 'Retry-After': '30' } }),
  );
  const retryRes = await perplexityMod.scrapePerplexity({ fetch: retrySpy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(retryRes, 'Perplexity rate limited (HTTP 429) — retry in 30s');
  perplexityAssertNoSecrets(retryRes);
  assert.equal(retrySpy.calls.length, 1);
  assert.equal(reconcileCardWindows(card, retryRes).length, 1);

  const bare429Spy = perplexityFetchSpy(() => new Response('rate limit', { status: 429 }));
  const bare429 = await perplexityMod.scrapePerplexity({ fetch: bare429Spy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(bare429, 'Perplexity rate limited (HTTP 429)');
  assert.equal(bare429Spy.calls.length, 1);

  const zeroRetrySpy = perplexityFetchSpy(
    () => new Response('rate limit', { status: 429, headers: { 'Retry-After': '0' } }),
  );
  const zeroRetry = await perplexityMod.scrapePerplexity({ fetch: zeroRetrySpy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(zeroRetry, 'Perplexity rate limited (HTTP 429)');
  assert.equal(zeroRetrySpy.calls.length, 1);

  const httpDateSpy = perplexityFetchSpy(
    () =>
      new Response('rate limit', {
        status: 429,
        headers: { 'Retry-After': new Date(perplexityAtMs + 45_000).toUTCString() },
      }),
  );
  const httpDateRes = await perplexityMod.scrapePerplexity({
    fetch: httpDateSpy.fetchFn,
    env,
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(httpDateRes, 'Perplexity rate limited (HTTP 429) — retry in 45s');
  assert.equal(httpDateSpy.calls.length, 1);

  const auth401Spy = perplexityFetchSpy(
    () => new Response(`{"error":"bad token ${perplexityTokenSecret}"}`, { status: 401 }),
  );
  const auth401 = await perplexityMod.scrapePerplexity({ fetch: auth401Spy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(auth401, perplexityExpectedReasons.unauthorized);
  perplexityAssertNoSecrets(auth401);
  assert.equal(auth401Spy.calls.length, 1);

  const fail500Spy = perplexityFetchSpy(
    () => new Response('Internal Error perplexity-secret-abcdef', { status: 500 }),
  );
  const fail500 = await perplexityMod.scrapePerplexity({ fetch: fail500Spy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(fail500, 'Perplexity rate-limit request failed (HTTP 500)');
  perplexityAssertNoSecrets(fail500);
  assert.equal(fail500Spy.calls.length, 1);

  const throwSpy = perplexityFetchSpy(() => {
    throw new Error(`socket hang up ${perplexityTokenSecret}`);
  });
  const throwRes = await perplexityMod.scrapePerplexity({ fetch: throwSpy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(throwRes, perplexityExpectedReasons.requestFailed);
  perplexityAssertNoSecrets(throwRes);
  assert.equal(throwSpy.calls.length, 1);

  const textFailSpy = perplexityFetchSpy(() => {
    const res = new Response('ok', { status: 200 });
    res.text = async () => {
      throw new Error(`body read failed ${perplexityCookieSecret}`);
    };
    return res;
  });
  const textFailRes = await perplexityMod.scrapePerplexity({
    fetch: textFailSpy.fetchFn,
    env,
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(textFailRes, perplexityExpectedReasons.requestFailed);
  perplexityAssertNoSecrets(textFailRes);
  assert.equal(textFailSpy.calls.length, 1);
});

test('perplexity: SCRAPERS registers only perplexity and all test transport URLs stay on rate-limit/all', () => {
  assert.equal(SCRAPERS['perplexity'], perplexityMod.scrapePerplexity);
  assert.equal(typeof SCRAPERS['perplexity'], 'function');
  assert.equal(typeof SCRAPERS['trae'], 'function');
  assert.equal(typeof SCRAPERS['gemini-app'], 'function');
  assert.equal(typeof SCRAPERS['gemini'], 'function');
  assert.equal('google' in SCRAPERS, false);
  assert.ok(perplexityAllUrls.length >= 20, 'expected transport spies to have recorded URLs');
  for (const url of perplexityAllUrls) {
    assert.equal(url, 'https://www.perplexity.ai/rest/rate-limit/all');
    assert.ok(!url.includes('/rest/sse/'));
    assert.ok(!url.includes('/rest/billing/'));
    assert.ok(!url.includes('/api/user'));
    assert.ok(!url.includes('perplexity-secret-abcdef'));
  }
});

// -----------------------------------------------------------------------------
// WP-09 llama.cpp local runtime (llama-cpp): runtime status infoBucket rows
// -----------------------------------------------------------------------------

import * as llamaCppMod from '../src/scraper/providers/llama-cpp.js';

type LlamaCppRawBucket = import('../src/scraper/providers/base.js').RawBucket;

interface LlamaCppCallRecord {
  url: string;
  init?: RequestInit;
}

const llamaCppAllCalls: LlamaCppCallRecord[] = [];
const llamaCppNowMs = 1_765_000_000_000;
const llamaCppKeyA = 'llama_cpp_key_AAA';
const llamaCppKeyB = 'llama_api_key_BBB';
const llamaCppPromFixture = [
  '# HELP llamacpp:requests_processing Requests',
  '# TYPE llamacpp:requests_processing gauge',
  'llamacpp:requests_processing 2',
  'llamacpp:requests_deferred 3',
  'llamacpp:prompt_tokens_total 1500',
  'llamacpp:prompt_tokens_cached_total 800',
  'llamacpp:spec_decode_num_accepted_tokens_per_pos_total{position="1"} 4',
  'badline',
  '',
].join('\n');

function llamaCppTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/llama-cpp.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/llama-cpp.json',
  };
}

function llamaCppSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'llama-cpp' ? card : undefined);
}

function llamaCppHeader(init: RequestInit | undefined, name: string): string | undefined {
  const h = init?.headers;
  if (!h) return undefined;
  if (h instanceof Headers) return h.get(name) ?? undefined;
  if (Array.isArray(h)) {
    const found = h.find(([k]) => k.toLowerCase() === name.toLowerCase());
    return found ? String(found[1]) : undefined;
  }
  const rec = h as Record<string, string>;
  for (const k of Object.keys(rec)) {
    if (k.toLowerCase() === name.toLowerCase()) return rec[k];
  }
  return undefined;
}

function llamaCppFetchSpy(
  respond: (url: string, init?: RequestInit) => Response | Promise<Response>,
): { calls: LlamaCppCallRecord[]; fetchFn: typeof globalThis.fetch } {
  const calls: LlamaCppCallRecord[] = [];
  const fetchFn = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url =
      typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    calls.push({ url, init });
    llamaCppAllCalls.push({ url, init });
    return respond(url, init);
  }) as typeof globalThis.fetch;
  return { calls, fetchFn };
}

function llamaCppProps(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    model_alias: 'qwen-local',
    total_slots: 2,
    default_generation_settings: { n_ctx: 4096 },
    endpoint_slots: true,
    endpoint_metrics: false,
    is_sleeping: false,
    ...overrides,
  };
}

function llamaCppAssertInfoRow(row: LlamaCppRawBucket): void {
  assert.equal(row.model_id, 'llama-cpp-runtime');
  assert.equal(row.provider, 'llama-cpp');
  assert.equal(row.display_name, 'llama.cpp');
  assert.equal(row.window_label, 'Runtime status');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.info_only, true);
  assert.equal(row.unavailable, undefined);
  assert.equal(typeof row.notes, 'string');
  assert.ok((row.notes ?? '').length > 0);
  assert.equal(typeof row.last_updated, 'string');
  assert.equal(row.capacity.limit_label, undefined);
  assert.equal('resets_at' in row.capacity, false);
  assert.equal(row.renewal, undefined);
}

function llamaCppAssertUnavailable(res: LlamaCppRawBucket[], expectedReason?: string): void {
  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'llama-cpp-runtime');
  assert.equal(row.provider, 'llama-cpp');
  assert.equal(row.display_name, 'llama.cpp');
  assert.equal(row.window_label, 'Runtime status');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.unavailable, true);
  assert.equal(row.info_only, undefined);
  assert.equal(typeof row.unavailable_reason, 'string');
  assert.equal(row.notes, row.unavailable_reason);
  assert.equal(row.capacity.limit_label, undefined);
  if (expectedReason !== undefined) assert.equal(row.unavailable_reason, expectedReason);
}

function llamaCppAssertStateSchema(
  card: LoadedCard,
  res: LlamaCppRawBucket[],
): NormalizedQuotaBucket[] {
  const finalized = finalizeBuckets(res, llamaCppSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(llamaCppNowMs).toISOString(),
    source: 'real' as const,
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));
  return finalized;
}

test('llama-cpp: module surface, card window contract and SCRAPERS registration', () => {
  const card = llamaCppTestCard();
  assert.equal(card.id, 'llama-cpp');
  assert.equal(card.label, 'llama.cpp');
  assert.equal(card.company, 'ggml-org');
  assert.equal(card.url, 'http://127.0.0.1:9931/');
  assert.equal(card.website, 'https://github.com/ggml-org/llama.cpp');
  assert.equal(card.palette, 'teal');
  assert.equal(card.order, 445);
  assert.deepEqual(card.aliases, ['llama.cpp', 'llama-server', 'llama cpp', 'llamacpp']);
  assert.equal(card.shown, false);
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.usage, {});
  assert.deepEqual(card.windows, [
    { id: 'llama-cpp-runtime', label: 'Runtime status', kind: 'other', tier: 'metered', optional: true, display: 'note' },
  ]);
  assert.ok((card.notes ?? '').includes('LLAMA_CPP_BASE_URL'));
  assert.ok((card.notes ?? '').includes('LLAMA_CPP_API_KEY'));
  assert.ok((card.notes ?? '').includes('LLAMA_API_KEY'));
  assert.ok((card.notes ?? '').includes('9931'));
  assert.ok((card.notes ?? '').length <= 500);

  const providerScraper: import('../src/scraper/providers/base.js').ProviderScraper =
    llamaCppMod.scrapeLlamaCpp;
  assert.equal(typeof providerScraper, 'function');
  assert.deepEqual(Object.keys(llamaCppMod).sort(), [
    'buildLlamaRuntimeInfo',
    'parseLlamaPromMetrics',
    'scrapeLlamaCpp',
  ]);
  assert.equal(SCRAPERS['llama-cpp'], llamaCppMod.scrapeLlamaCpp);
  assert.equal(typeof SCRAPERS['perplexity'], 'function');
  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.equal('ollama' in SCRAPERS, false, 'local Ollama stays a scraperless template');
});

test('llama-cpp: parseLlamaPromMetrics matrix 1 exact 4 series and strict label-free rules', () => {
  const parsed = llamaCppMod.parseLlamaPromMetrics(llamaCppPromFixture);
  assert.deepEqual(parsed, {
    'llamacpp:requests_processing': 2,
    'llamacpp:requests_deferred': 3,
    'llamacpp:prompt_tokens_total': 1500,
    'llamacpp:prompt_tokens_cached_total': 800,
  });
  assert.notEqual(parsed['llamacpp:prompt_tokens_total'], 2300, 'cached tokens never summed in');

  const extra = llamaCppMod.parseLlamaPromMetrics(
    [
      '# HELP llamacpp:foo help',
      'go_goroutines 5',
      'llamacpp:requests_processing NaN',
      'llamacpp:requests_deferred +Inf',
      'llamacpp:prompt_tokens_total Infinity',
      'llamacpp:prompt_tokens_cached_total 12abc',
      'llamacpp:prompt_tokens_cached_total',
      'llamacpp:labeled{a="1"} 9',
      'llamacpp:ok_metric 7 1730000000000',
      '  llamacpp:crlf_metric  1.5  ',
    ].join('\r\n'),
  );
  assert.deepEqual(extra, { 'llamacpp:ok_metric': 7, 'llamacpp:crlf_metric': 1.5 });
  assert.deepEqual(llamaCppMod.parseLlamaPromMetrics(''), {});
  assert.deepEqual(llamaCppMod.parseLlamaPromMetrics(null as unknown as string), {});
  assert.deepEqual(llamaCppMod.parseLlamaPromMetrics(undefined as unknown as string), {});
});

test('llama-cpp: buildLlamaRuntimeInfo matrix 2 busy row, secret safety, info_only routing and schema', () => {
  const card = llamaCppTestCard();
  const props = {
    ...llamaCppProps(),
    model_path: 'C:/private/secret-model.gguf',
    model_ftype: 'Q4_K - Medium',
  };
  const slots = [
    { id: 0, is_processing: true, n_ctx: 4096, n_prompt_tokens: 100, prompt: 'SECRET PROMPT DO NOT LOG' },
    { id: 1, is_processing: false, n_ctx: 4096, generated: 'GENERATED SECRET', prompt: 'SECOND SECRET' },
  ];
  const row = llamaCppMod.buildLlamaRuntimeInfo({ props, slots });
  llamaCppAssertInfoRow(row);
  assert.equal(row.notes, 'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot');
  assert.equal('balance_count' in row.capacity, false);
  assert.equal(row.capacity.balance_count, undefined);
  assert.equal('balance_unit_label' in row.capacity, false);
  assert.equal('limit_label' in row.capacity, false);

  const blob = [row.notes, row.capacity.limit_label, JSON.stringify(row.capacity), JSON.stringify(row)].join('\n');
  for (const forbidden of ['SECRET PROMPT', 'SECOND SECRET', 'GENERATED SECRET', 'C:/private', 'secret-model.gguf', 'model_path']) {
    assert.ok(!blob.includes(forbidden), `leaked ${forbidden}`);
  }

  const enriched = enrichBucket(row);
  assert.equal(bucketStatus(enriched), 'info');
  assert.equal(enriched.waste_risk, 'NONE');
  assert.equal(enriched.routing_priority, PRIORITY.INFO_ONLY);
  assert.equal(enriched.waste_score, 0);
  const eligible = nextPickEligible(llamaCppSpecFor(card), [enriched]);
  assert.equal(eligible(enriched), false);
  assert.equal(pickTopRecommendation([enriched], eligible), undefined);
  assert.equal(accountHasHeadroom(card, [enriched]), false);
  assert.equal(usableBackup(enriched), false);
  assert.equal(providerAvailability(card, [enriched]), 'info');
  llamaCppAssertStateSchema(card, [row]);
});

test('llama-cpp: buildLlamaRuntimeInfo sleeping, strict slot booleans and model_alias fallback', () => {
  const sleeping = llamaCppMod.buildLlamaRuntimeInfo({
    props: llamaCppProps({ is_sleeping: true }),
    slots: [{ is_processing: true }, { is_processing: false }],
  });
  llamaCppAssertInfoRow(sleeping);
  assert.equal(sleeping.notes, 'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot · sleeping');

  const fallbackAlias = llamaCppMod.buildLlamaRuntimeInfo({
    props: llamaCppProps({ model_alias: '   ' }),
    slots: [
      { is_processing: 'true', prompt: 'SECRET PROMPT' },
      { is_processing: true },
    ],
  });
  assert.equal(fallbackAlias.notes, 'ready · model model loaded · 1/2 slots busy · n_ctx 4096/slot');
  assert.ok(!fallbackAlias.notes.includes('SECRET PROMPT'));

  const emptyProps = llamaCppMod.buildLlamaRuntimeInfo({ props: null });
  llamaCppAssertInfoRow(emptyProps);
  assert.equal(emptyProps.notes, 'ready · model model loaded');
  assert.doesNotThrow(() =>
    llamaCppMod.buildLlamaRuntimeInfo(Symbol('x') as unknown as { props: unknown }),
  );
});

test('llama-cpp: buildLlamaRuntimeInfo matrix 3 disabled endpoints use total_slots without fabricating busy', () => {
  const props = {
    model_alias: 'qwen-local',
    total_slots: 4,
    default_generation_settings: { n_ctx: 8192 },
    endpoint_slots: false,
    endpoint_metrics: false,
    is_sleeping: false,
  };
  const row = llamaCppMod.buildLlamaRuntimeInfo({ props, slots: undefined, metrics: undefined });
  llamaCppAssertInfoRow(row);
  assert.equal(row.notes, 'ready · model qwen-local · 4 total slots · n_ctx 8192/slot');
  assert.ok(row.notes.includes('4') && row.notes.includes('8192'));
  assert.ok(!row.notes.includes('slots busy'), 'busy count must not be fabricated when slots omitted');
  assert.ok(!row.notes.includes('0/4'));

  const sleepingRow = llamaCppMod.buildLlamaRuntimeInfo({ props: { ...props, is_sleeping: true } });
  assert.ok(/sleeping/i.test(sleepingRow.notes ?? ''));
  assert.equal(sleepingRow.notes, 'ready · model qwen-local · 4 total slots · n_ctx 8192/slot · sleeping');

  const deferred = llamaCppMod.buildLlamaRuntimeInfo({
    props,
    metrics: { 'llamacpp:requests_deferred': 3, requests_deferred: 99 },
  });
  assert.ok(deferred.notes?.endsWith(' · requests_deferred 3'));
  const zeroDeferred = llamaCppMod.buildLlamaRuntimeInfo({
    props,
    metrics: { 'llamacpp:requests_deferred': 0 },
  });
  assert.ok(zeroDeferred.notes?.endsWith(' · requests_deferred 0'));
  const negativeDeferred = llamaCppMod.buildLlamaRuntimeInfo({
    props,
    metrics: { 'llamacpp:requests_deferred': -1 },
  });
  assert.ok(!negativeDeferred.notes?.includes('requests_deferred'));
});

test('llama-cpp: scrapeLlamaCpp default port 9931, endpoint flag gating and no query params', async () => {
  const card = llamaCppTestCard();
  const routed1 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(llamaCppProps()), { status: 200 });
    if (path === '/slots') return new Response(JSON.stringify([{ is_processing: true }]), { status: 200 });
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res1 = await llamaCppMod.scrapeLlamaCpp({ fetch: routed1.fetchFn, env: {} });
  llamaCppAssertInfoRow(res1[0]);
  assert.equal(res1.length, 1);
  assert.deepEqual(routed1.calls.map((c) => c.url), [
    'http://127.0.0.1:9931/health',
    'http://127.0.0.1:9931/props',
    'http://127.0.0.1:9931/slots',
  ]);
  for (const c of routed1.calls) {
    assert.equal(c.init?.method, 'GET');
    assert.equal(c.init?.redirect, 'manual');
    assert.ok(c.init?.signal);
    assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
    assert.equal(new URL(c.url).search, '');
    assert.ok(!c.url.includes('fail_on_no_slot'));
  }
  llamaCppAssertStateSchema(card, res1);

  const spy2 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') {
      return new Response(JSON.stringify(llamaCppProps({ endpoint_slots: false, endpoint_metrics: true })), { status: 200 });
    }
    if (path === '/metrics') {
      return new Response('llamacpp:requests_deferred 4\n', { status: 200, headers: { 'content-type': 'text/plain' } });
    }
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res2 = await llamaCppMod.scrapeLlamaCpp({ fetch: spy2.fetchFn, env: {} });
  llamaCppAssertInfoRow(res2[0]);
  assert.deepEqual(spy2.calls.map((c) => c.url), [
    'http://127.0.0.1:9931/health',
    'http://127.0.0.1:9931/props',
    'http://127.0.0.1:9931/metrics',
  ]);
  assert.ok(res2[0].notes?.includes('requests_deferred 4'));

  const omittedFlags = llamaCppProps();
  delete omittedFlags.endpoint_slots;
  delete omittedFlags.endpoint_metrics;
  const spy3 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(omittedFlags), { status: 200 });
    if (path === '/slots') return new Response('[]', { status: 200 });
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res3 = await llamaCppMod.scrapeLlamaCpp({ fetch: spy3.fetchFn, env: {} });
  llamaCppAssertInfoRow(res3[0]);
  assert.deepEqual(spy3.calls.map((c) => new URL(c.url).pathname), ['/health', '/props', '/slots']);
});

test('llama-cpp: scrapeLlamaCpp LLAMA_CPP_BASE_URL override slash strip, 501 tolerance and plain-text metrics', async () => {
  const propsBoth = llamaCppProps({ endpoint_slots: true, endpoint_metrics: true });
  const both501 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path === '/slots') return new Response('slots disabled', { status: 501 });
    if (path === '/metrics') return new Response('metrics disabled', { status: 501 });
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res501 = await llamaCppMod.scrapeLlamaCpp({
    fetch: both501.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  assert.equal(res501.length, 1);
  llamaCppAssertInfoRow(res501[0]);
  assert.equal(res501[0].notes, 'ready · model qwen-local · 2 total slots · n_ctx 4096/slot');
  assert.deepEqual(both501.calls.map((c) => c.url), [
    'http://127.0.0.1:8080/health',
    'http://127.0.0.1:8080/props',
    'http://127.0.0.1:8080/slots',
    'http://127.0.0.1:8080/metrics',
  ]);
  for (const c of both501.calls) {
    assert.ok(!c.url.includes('fail_on_no_slot'));
    assert.equal(new URL(c.url).search, '');
    assert.equal(c.init?.method, 'GET');
    assert.equal(c.init?.redirect, 'manual');
  }

  const slots501PromOk = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path === '/slots') return new Response('no slots endpoint', { status: 501 });
    if (path === '/metrics') {
      return new Response('# TYPE llamacpp:requests_deferred gauge\nllamacpp:requests_deferred 3\n', {
        status: 200,
        headers: { 'content-type': 'text/plain' },
      });
    }
    throw new Error(`unexpected fetch path ${path}`);
  });
  const resPlain = await llamaCppMod.scrapeLlamaCpp({
    fetch: slots501PromOk.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  llamaCppAssertInfoRow(resPlain[0]);
  assert.equal(resPlain[0].notes, 'ready · model qwen-local · 2 total slots · n_ctx 4096/slot · requests_deferred 3');

  const flakySub = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path === '/slots') return new Response('{"not":"an array"}', { status: 200 });
    throw new Error('metrics socket reset');
  });
  const resFlaky = await llamaCppMod.scrapeLlamaCpp({
    fetch: flakySub.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  llamaCppAssertInfoRow(resFlaky[0]);
  assert.equal(resFlaky[0].notes, 'ready · model qwen-local · 2 total slots · n_ctx 4096/slot');

  const subPathCalls: string[] = [];
  const subPath = llamaCppFetchSpy((url) => {
    subPathCalls.push(url);
    const path = new URL(url).pathname;
    if (path.endsWith('/health')) return new Response('ok', { status: 200 });
    if (path.endsWith('/props')) return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path.endsWith('/slots')) return new Response('[]', { status: 200 });
    if (path.endsWith('/metrics')) return new Response('llamacpp:requests_deferred 1\n', { status: 200 });
    throw new Error(`unexpected subpath url ${url}`);
  });
  const resSub = await llamaCppMod.scrapeLlamaCpp({
    fetch: subPath.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/custom/llm/' },
  });
  llamaCppAssertInfoRow(resSub[0]);
  assert.deepEqual(subPathCalls, [
    'http://127.0.0.1:8080/custom/llm/health',
    'http://127.0.0.1:8080/custom/llm/props',
    'http://127.0.0.1:8080/custom/llm/slots',
    'http://127.0.0.1:8080/custom/llm/metrics',
  ]);
});

test('llama-cpp: scrapeLlamaCpp API key precedence, header scoping and zero key leakage', async () => {
  const propsAll = llamaCppProps({ endpoint_slots: true, endpoint_metrics: true });
  const respondAll = (url: string): Response => {
    const path = new URL(url).pathname;
    if (path.endsWith('/health')) return new Response('{"status":"ok"}', { status: 200 });
    if (path.endsWith('/props')) return new Response(JSON.stringify(propsAll), { status: 200 });
    if (path.endsWith('/slots')) return new Response('[{"is_processing":true}]', { status: 200 });
    if (path.endsWith('/metrics')) return new Response('llamacpp:requests_deferred 2\n', { status: 200 });
    throw new Error(`unexpected url ${url}`);
  };

  const bothSpy = llamaCppFetchSpy((url) => respondAll(url));
  const bothRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: bothSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA, LLAMA_API_KEY: llamaCppKeyB },
  });
  llamaCppAssertInfoRow(bothRes[0]);
  for (const c of bothSpy.calls) {
    const path = new URL(c.url).pathname;
    if (path === '/health') {
      assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
      assert.equal('Authorization' in ((c.init?.headers as Record<string, string>) ?? {}), false);
    } else {
      assert.equal(llamaCppHeader(c.init, 'Authorization'), 'Bearer ' + llamaCppKeyA);
      assert.ok(llamaCppHeader(c.init, 'Authorization')?.includes(llamaCppKeyB) === false);
    }
    assert.ok(!c.url.includes(llamaCppKeyA));
    assert.ok(!c.url.includes(llamaCppKeyB));
  }
  const bothOut = JSON.stringify(bothRes);
  assert.ok(!bothOut.includes(llamaCppKeyA) && !bothOut.includes(llamaCppKeyB));

  const fallbackSpy = llamaCppFetchSpy((url) => respondAll(url));
  const fallbackRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: fallbackSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: '   ', LLAMA_API_KEY: llamaCppKeyB },
  });
  llamaCppAssertInfoRow(fallbackRes[0]);
  for (const c of fallbackSpy.calls) {
    const path = new URL(c.url).pathname;
    if (path === '/health') assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
    else assert.equal(llamaCppHeader(c.init, 'Authorization'), 'Bearer ' + llamaCppKeyB);
    assert.ok(!c.url.includes(llamaCppKeyB));
  }

  const noKeySpy = llamaCppFetchSpy((url) => respondAll(url));
  const noKeyRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: noKeySpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: '', LLAMA_API_KEY: '   ' },
  });
  llamaCppAssertInfoRow(noKeyRes[0]);
  for (const c of noKeySpy.calls) {
    assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
    assert.equal('Authorization' in ((c.init?.headers as Record<string, string>) ?? {}), false);
  }

  const echo401Spy = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    return new Response(`{"error":{"message":"Invalid API Key ${llamaCppKeyA}"}}`, { status: 401 });
  });
  const echo401 = await llamaCppMod.scrapeLlamaCpp({
    fetch: echo401Spy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
  });
  llamaCppAssertUnavailable(echo401, 'invalid API key — set LLAMA_CPP_API_KEY');
  assert.ok(!JSON.stringify(echo401).includes(llamaCppKeyA));
});

test('llama-cpp: scrapeLlamaCpp invalid or credential-bearing LLAMA_CPP_BASE_URL makes zero fetches', async () => {
  const card = llamaCppTestCard();
  const badBases = [
    'not a url',
    'ftp://127.0.0.1:9931',
    'javascript:alert(1)',
    'http://127.0.0.1:9931?x=1',
    'http://127.0.0.1:9931/#frag',
    `http://user:${llamaCppKeyA}@127.0.0.1:9931`,
  ];
  for (const bad of badBases) {
    const spy = llamaCppFetchSpy(() => new Response('ok', { status: 200 }));
    const res = await llamaCppMod.scrapeLlamaCpp({
      fetch: spy.fetchFn,
      env: { LLAMA_CPP_BASE_URL: bad, LLAMA_CPP_API_KEY: llamaCppKeyA },
    });
    llamaCppAssertUnavailable(res, 'LLAMA_CPP_BASE_URL must be a valid http(s) URL without embedded credentials');
    assert.equal(spy.calls.length, 0, `expected 0 fetches for ${bad}`);
    assert.ok(!JSON.stringify(res).includes(llamaCppKeyA));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    assert.equal(reconcileCardWindows(card, res).length, 1);
    llamaCppAssertStateSchema(card, res);
  }

  const blankSpy = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(llamaCppProps()), { status: 200 });
    if (path === '/slots') return new Response('[]', { status: 200 });
    throw new Error(`unexpected path ${path}`);
  });
  const blankRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: blankSpy.fetchFn,
    env: { LLAMA_CPP_BASE_URL: '   ' },
  });
  llamaCppAssertInfoRow(blankRes[0]);
  assert.equal(blankSpy.calls[0]?.url, 'http://127.0.0.1:9931/health');
});

test('llama-cpp: scrapeLlamaCpp health network failure and 503 loading map to exact unavailable reasons', async () => {
  const card = llamaCppTestCard();
  const netSpy = llamaCppFetchSpy(() => {
    throw new Error('connect ECONNREFUSED ' + llamaCppKeyA);
  });
  const netRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: netSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
  });
  llamaCppAssertUnavailable(netRes, 'llama-server unreachable at http://127.0.0.1:9931');
  assert.equal(netSpy.calls.length, 1);
  assert.equal(netSpy.calls[0]?.url, 'http://127.0.0.1:9931/health');
  const netReason = netRes[0].unavailable_reason ?? '';
  assert.ok(netReason.includes('unreachable') && netReason.includes('http://127.0.0.1:9931'));
  assert.ok(!netReason.includes('ECONNREFUSED'));
  assert.ok(!JSON.stringify(netRes).includes(llamaCppKeyA));
  assert.deepEqual(reconcileCardWindows(card, netRes), netRes);
  assert.equal(reconcileCardWindows(card, netRes).length, 1);
  const netFin = llamaCppAssertStateSchema(card, netRes);
  assert.equal(bucketStatus(netFin[0]), 'unavailable');
  assert.equal(nextPickEligible(llamaCppSpecFor(card), netFin)(netFin[0]), false);

  const net8080Spy = llamaCppFetchSpy(async () => {
    throw new Error('fetch failed');
  });
  const net8080 = await llamaCppMod.scrapeLlamaCpp({
    fetch: net8080Spy.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  llamaCppAssertUnavailable(net8080, 'llama-server unreachable at http://127.0.0.1:8080');
  assert.equal(net8080Spy.calls.length, 1);

  const textFailSpy = llamaCppFetchSpy(() => {
    const res = new Response('ok', { status: 200 });
    res.text = async () => {
      throw new Error('body stream failed ' + llamaCppKeyA);
    };
    return res;
  });
  const textFailRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: textFailSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
  });
  llamaCppAssertUnavailable(textFailRes, 'llama-server unreachable at http://127.0.0.1:9931');
  assert.equal(textFailSpy.calls.length, 1);
  assert.ok(!JSON.stringify(textFailRes).includes(llamaCppKeyA));
  llamaCppAssertStateSchema(card, textFailRes);

  const load503Spy = llamaCppFetchSpy(() =>
    new Response('{"error":{"message":"Loading model","type":"unavailable_error","code":503}}', {
      status: 503,
      headers: { 'content-type': 'application/json' },
    }),
  );
  const load503 = await llamaCppMod.scrapeLlamaCpp({
    fetch: load503Spy.fetchFn,
    env: { LLAMA_CPP_API_KEY: 'llama_wrong_key_CCC' },
  });
  llamaCppAssertUnavailable(load503, 'llama-server loading model');
  assert.equal(load503Spy.calls.length, 1, 'must not fetch /props when /health is 503');
  const loadReason = load503[0].unavailable_reason ?? '';
  assert.ok(/loading/i.test(loadReason));
  assert.ok(!loadReason.includes('API key'));
  assert.ok(!JSON.stringify(load503).includes('llama_wrong_key_CCC'));
  assert.deepEqual(reconcileCardWindows(card, load503), load503);
  assert.equal(reconcileCardWindows(card, load503).length, 1);
  llamaCppAssertStateSchema(card, load503);
});

test('llama-cpp: scrapeLlamaCpp props 401/403, non-JSON, redirect and props network failures stay on declared id', async () => {
  const card = llamaCppTestCard();
  const runPropsCase = async (
    respondProps: (url: string) => Response | Promise<Response>,
  ): Promise<{ res: LlamaCppRawBucket[]; calls: LlamaCppCallRecord[] }> => {
    const spy = llamaCppFetchSpy((url) => {
      const path = new URL(url).pathname;
      if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
      if (path === '/props') return respondProps(url);
      throw new Error(`unexpected extra fetch after failed /props: ${url}`);
    });
    const res = await llamaCppMod.scrapeLlamaCpp({
      fetch: spy.fetchFn,
      env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
    });
    return { res, calls: spy.calls };
  };

  const c401 = await runPropsCase(
    () => new Response(`{"error":{"message":"Invalid API Key ${llamaCppKeyA}"}}`, { status: 401 }),
  );
  llamaCppAssertUnavailable(c401.res, 'invalid API key — set LLAMA_CPP_API_KEY');
  assert.equal(c401.calls.length, 2, '401 on /props must not fetch /slots or /metrics');
  assert.equal(llamaCppHeader(c401.calls[1]?.init, 'Authorization'), 'Bearer ' + llamaCppKeyA);
  assert.ok(c401.res[0].unavailable_reason?.includes('API key'));
  assert.ok(c401.res[0].unavailable_reason?.includes('LLAMA_CPP_API_KEY'));
  assert.ok(!JSON.stringify(c401.res).includes(llamaCppKeyA));
  assert.deepEqual(reconcileCardWindows(card, c401.res), c401.res);
  assert.equal(reconcileCardWindows(card, c401.res).length, 1);
  llamaCppAssertStateSchema(card, c401.res);

  const c403 = await runPropsCase(() => new Response('Forbidden', { status: 403 }));
  llamaCppAssertUnavailable(c403.res, 'invalid API key — set LLAMA_CPP_API_KEY');
  assert.equal(c403.calls.length, 2);

  const cBadJson = await runPropsCase(() => new Response(`not json ${llamaCppKeyA}`, { status: 200 }));
  llamaCppAssertUnavailable(cBadJson.res, 'llama-server /props returned an unexpected response');
  assert.ok(!JSON.stringify(cBadJson.res).includes(llamaCppKeyA));
  llamaCppAssertStateSchema(card, cBadJson.res);

  const cArray = await runPropsCase(() => new Response('[1,2]', { status: 200 }));
  llamaCppAssertUnavailable(cArray.res, 'llama-server /props returned an unexpected response');
  const cNull = await runPropsCase(() => new Response('null', { status: 200 }));
  llamaCppAssertUnavailable(cNull.res, 'llama-server /props returned an unexpected response');

  const cRedirect = await runPropsCase(
    () => new Response('', { status: 302, headers: { location: 'http://127.0.0.1:8080/evil' } }),
  );
  llamaCppAssertUnavailable(cRedirect.res, 'llama-server /props returned an unexpected response');
  assert.equal(cRedirect.calls.length, 2);
  assert.ok(!JSON.stringify(cRedirect.res).includes('8080/evil'));

  const c503 = await runPropsCase(() => new Response('Loading model', { status: 503 }));
  llamaCppAssertUnavailable(c503.res, 'llama-server loading model');
  assert.equal(c503.calls.length, 2);

  const cThrow = await runPropsCase(() => {
    throw new Error(`props socket hang up ${llamaCppKeyA}`);
  });
  llamaCppAssertUnavailable(
    cThrow.res,
    'llama-server unreachable or timed out reading /props at http://127.0.0.1:9931',
  );
  assert.equal(cThrow.calls.length, 2);
  assert.ok(!JSON.stringify(cThrow.res).includes(llamaCppKeyA));
  llamaCppAssertStateSchema(card, cThrow.res);
});

test('llama-cpp: healthy and unavailable results pass StateSchema, single-row reconcile and transport allowlist', async () => {
  const card = llamaCppTestCard();
  const happySpy = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') {
      return new Response(JSON.stringify(llamaCppProps({ endpoint_metrics: true })), { status: 200 });
    }
    if (path === '/slots') {
      return new Response(
        JSON.stringify([{ is_processing: true, prompt: 'SECRET PROMPT' }, { is_processing: false }]),
        { status: 200 },
      );
    }
    if (path === '/metrics') {
      return new Response(llamaCppPromFixture, { status: 200, headers: { 'content-type': 'text/plain' } });
    }
    throw new Error(`unexpected url ${url}`);
  });
  const happy = await llamaCppMod.scrapeLlamaCpp({
    fetch: happySpy.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:9931' },
  });
  assert.equal(happy.length, 1);
  llamaCppAssertInfoRow(happy[0]);
  assert.equal(happy[0].notes, 'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot · requests_deferred 3');
  assert.deepEqual(reconcileCardWindows(card, happy), happy);
  assert.equal(reconcileCardWindows(card, happy).length, 1);
  const happyFin = llamaCppAssertStateSchema(card, happy);
  assert.equal(bucketStatus(happyFin[0]), 'info');
  assert.equal(providerAvailability(card, happyFin), 'info');
  assert.equal(nextPickEligible(llamaCppSpecFor(card), happyFin)(happyFin[0]), false);

  assert.ok(llamaCppAllCalls.length >= 50, `expected rich transport coverage, got ${llamaCppAllCalls.length}`);
  const allowedPaths = ['/health', '/props', '/slots', '/metrics'];
  for (const c of llamaCppAllCalls) {
    assert.equal(c.init?.method, 'GET', `non-GET ${c.url}`);
    assert.equal(c.init?.redirect, 'manual', `redirect not manual on ${c.url}`);
    assert.ok(c.init?.signal, `missing abort signal on ${c.url}`);
    assert.equal(new URL(c.url).search, '', `unexpected query string on ${c.url}`);
    let p = new URL(c.url).pathname;
    if (p.startsWith('/custom/llm/')) p = p.slice('/custom/llm'.length);
    assert.ok(allowedPaths.includes(p), `forbidden endpoint path ${p}`);
    assert.ok(!c.url.includes('fail_on_no_slot'));
    assert.ok(!c.url.includes('/models'));
    assert.ok(!c.url.includes('chat/completions'));
    assert.ok(!c.url.includes(llamaCppKeyA) && !c.url.includes(llamaCppKeyB));
    assert.ok(!c.url.includes('llama_wrong_key_CCC'));
  }
});

// -----------------------------------------------------------------------------
// Final whole-branch review regression tests
// -----------------------------------------------------------------------------

import * as finalReviewAgentMod from '../src/agent/normalize.js';

function finalReviewTraeIntlPayload(usage?: unknown, includeUsage = true): Record<string, unknown> {
  const pack: Record<string, unknown> = {
    display_desc: 'Pro',
    entitlement_base_info: {
      start_time: 1786000000,
      end_time: 1788592000,
      quota: { basic_usage_limit: 20, bonus_usage_limit: 5 },
    },
  };
  if (includeUsage) pack.usage = usage;
  return { user_entitlement_pack_list: [pack] };
}

test('final-review: nextPickEligible requires funded enabled backup on accounts with plan rows', () => {
  const card = kiroTestCard();
  const specFor = kiroSpecFor(card);
  const monthlyRaw = scraperBase.planWindowBucket({
    provider: 'kiro',
    model_id: 'kiro-monthly',
    display_name: 'Kiro',
    window_label: 'Monthly credits',
    tier_type: 'periodic_fixed',
    used_pct: 100,
    reset_in_seconds: 3600,
  });
  const overageRaw = scraperBase.meteredBucket({
    provider: 'kiro',
    model_id: 'kiro-overage',
    display_name: 'Kiro',
    window_label: 'Overage',
    spend_usd: 0,
    notes: 'Overage billing status: DISABLED',
  });
  const fin = finalizeBuckets([monthlyRaw, overageRaw], specFor);
  const overageRow = fin.find((b) => b.model_id === 'kiro-overage');
  assert.ok(overageRow);
  assert.equal(usableBackup(overageRow), false);
  assert.equal(providerAvailability(card, fin), 'cooldown');
  assert.equal(nextPickEligible(specFor, fin)(overageRow), false);
  assert.equal(recommendedNext(fin, specFor), undefined);

  const fundedRaw = scraperBase.meteredBucket({
    provider: 'kiro',
    model_id: 'kiro-overage',
    display_name: 'Kiro',
    window_label: 'Overage',
    balance_usd: 10,
    backup_enabled: true,
  });
  const finFunded = finalizeBuckets([monthlyRaw, fundedRaw], specFor);
  const fundedRow = finFunded.find((b) => b.model_id === 'kiro-overage');
  assert.ok(fundedRow);
  assert.equal(usableBackup(fundedRow), true);
  assert.equal(nextPickEligible(specFor, finFunded)(fundedRow), true);
  assert.equal(recommendedNext(finFunded, specFor)?.model_id, 'kiro-overage');

  const meterOnlyRaw = scraperBase.meteredBucket({
    provider: 'deepinfra',
    model_id: 'deepinfra-balance',
    display_name: 'DeepInfra',
    window_label: 'Balance',
    balance_usd: 5,
  });
  const meterOnlyFin = finalizeBuckets([meterOnlyRaw], () => undefined);
  assert.equal(nextPickEligible(() => undefined, meterOnlyFin)(meterOnlyFin[0]), true);
});

test('final-review: Grok wallet without backup_enabled never wins next_pick over exhausted plan', () => {
  const card = grokTestCard();
  const specFor = grokSpecFor(card);
  const weeklyRaw = scraperBase.planWindowBucket({
    provider: 'xai',
    model_id: 'xai-weekly',
    display_name: 'Grok',
    window_label: 'Weekly',
    tier_type: 'periodic_fixed',
    used_pct: 100,
    reset_in_seconds: 3600,
  });
  const walletRaw = scraperBase.meteredBucket({
    provider: 'xai',
    model_id: 'xai-prepaid',
    display_name: 'Grok',
    window_label: 'Prepaid wallet',
    balance_usd: 15,
  });
  const fin = finalizeBuckets([weeklyRaw, walletRaw], specFor);
  const walletRow = fin.find((b) => b.model_id === 'xai-prepaid');
  assert.ok(walletRow);
  assert.equal(providerAvailability(card, fin), 'cooldown');
  assert.equal(usableBackup(walletRow), false);
  assert.equal(nextPickEligible(specFor, fin)(walletRow), false);
  assert.equal(recommendedNext(fin, specFor), undefined);
});

test('final-review: Trae parsers reject present non-object usage container instead of 0% bars', async () => {
  const nowMs = 1788592000 * 1000 - 7200_000;
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(finalReviewTraeIntlPayload('abc'), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(finalReviewTraeIntlPayload([]), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(finalReviewTraeIntlPayload(42), nowMs), []);

  const omitted = traeMod.parseTraeIntlEntitlements(finalReviewTraeIntlPayload(undefined, false), nowMs);
  assert.equal(omitted.length, 1);
  assert.equal(omitted[0].model_id, 'trae-usage');
  assert.equal(omitted[0].capacity.used_pct, 0);
  assert.equal(omitted[0].unavailable, undefined);

  const badIntl = finalReviewTraeIntlPayload('abc');
  const scraped = await traeMod.scrapeTrae({
    fetchJson: traeMakeFetch(() => badIntl).fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: 'fake-token-for-trae-guard' },
    nowMs: () => nowMs,
  });
  assert.equal(scraped.length, 1);
  assert.equal(scraped[0].model_id, 'trae-entitlements');
  assert.equal(scraped[0].unavailable, true);

  const endSec = 1789000000;
  const badCnPack = {
    group_type: 0,
    status: 1,
    display_desc: 'Bad container',
    entitlement_base_info: { end_time: endSec, quota: { credits_limit: 1000 } },
    usage: 'abc',
  };
  const goodCnPack = {
    group_type: 0,
    status: 1,
    display_desc: 'Good pack',
    entitlement_base_info: { end_time: endSec, quota: { credits_limit: 500 } },
    usage: { credits_amount: 50 },
  };
  const cnMixed = traeMod.parseTraeCnEntitlements(
    { user_entitlement_pack_list: [badCnPack, goodCnPack] },
    nowMs,
  );
  assert.equal(cnMixed.length, 1);
  assert.equal(cnMixed[0].capacity.limit_label, '50 / 500 credits');
  assert.equal(cnMixed[0].capacity.used_pct, 10);
  assert.deepEqual(
    traeMod.parseTraeCnEntitlements({ user_entitlement_pack_list: [badCnPack] }, nowMs),
    [],
  );
});

test('final-review: scrapeGeminiApp stamps GEMINI_WEB_LABEL account on thrown fetch failure rows', async () => {
  const rows = await geminiAppMod.scrapeGeminiApp({
    env: { GEMINI_WEB_COOKIE: 'cookie-value-123', GEMINI_WEB_LABEL: 'work' },
    fetch: (async () => {
      throw new Error('socket reset cookie-value-123');
    }) as unknown as typeof fetch,
    nowMs: () => 1788220800000,
  });
  assert.equal(rows.length, 1);
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].account, 'work');
  assert.ok(!JSON.stringify(rows).includes('cookie-value-123'));
});

test('final-review: agent normalizeProviders exposes info_only and reset_unknown contracts additively', () => {
  const infoRow = enrichBucket(
    scraperBase.infoBucket({
      provider: 'anthropic',
      model_id: 'claude-info-probe',
      display_name: 'Claude Info',
      window_label: 'Info',
      balance_count: 7,
      balance_unit_label: 'queries',
    }),
  );
  const infoList = finalReviewAgentMod.normalizeProviders({ buckets: [infoRow] });
  const infoProvider = infoList.find((p) => p.provider === 'anthropic');
  assert.ok(infoProvider);
  assert.equal(infoProvider.status, 'info');
  const infoWin = infoProvider.windows.find((w) => w.id === 'claude-info-probe');
  assert.ok(infoWin);
  assert.equal(infoWin.info_only, true);
  assert.equal(infoWin.used_pct, null);
  assert.equal(infoWin.remaining_pct, null);
  assert.equal(infoWin.remaining_count, 7);
  assert.equal(infoWin.count_unit, 'queries');
  assert.equal(infoWin.reset_in_seconds, null);
  assert.equal(infoWin.reset_in, '');

  const ruRow = enrichBucket(
    scraperBase.planWindowBucket({
      provider: 'anthropic',
      model_id: 'claude-ru-probe',
      display_name: 'Claude RU',
      window_label: 'Monthly probe',
      tier_type: 'periodic_fixed',
      used_pct: 20,
      reset_in_seconds: 0,
      reset_unknown: true,
    }),
  );
  const ruList = finalReviewAgentMod.normalizeProviders({ buckets: [ruRow] });
  const ruProvider = ruList.find((p) => p.provider === 'anthropic');
  assert.ok(ruProvider);
  const ruWin = ruProvider.windows.find((w) => w.id === 'claude-ru-probe');
  assert.ok(ruWin);
  assert.equal(ruWin.reset_in_seconds, null);
  assert.equal(ruWin.reset_in, 'unknown');
  assert.equal('info_only' in ruWin, false);
});

import * as geminiMod from '../src/scraper/providers/gemini.js';

test('gemini (Antigravity): Google AI Pro <=6h resets classify as 5h session with accurate elapsed pace', () => {
  const nowMs = Date.parse('2026-12-23T01:13:22Z');
  const rows = geminiMod.poolBuckets(
    { id: 'phil', email: 'phil@example.com' },
    {
      buckets: [
        { modelId: 'gemini-3-flash', remainingFraction: 0.945, resetTime: '2026-12-23T05:53:22Z' },
        { modelId: 'claude-sonnet-5-5-high', remainingFraction: 1, resetTime: '2026-12-23T06:13:22Z' },
      ],
    },
    'Google AI Pro',
    'g1-pro-tier',
    nowMs,
  );
  assert.equal(rows.length, 2);
  const gem = rows[0];
  assert.equal(gem.model_id, 'gemini-phil-gemini-5h');
  assert.equal(gem.window_label, 'Gemini · 5h session');
  assert.equal(gem.display_name, 'Antigravity · Gemini · 5h session');
  assert.equal(gem.capacity.limit_window_hours, 5);
  assert.equal(gem.capacity.used_pct, 5.5);
  assert.equal(classifyWindow(undefined, gem), 'five_hour');
  const elapsed = elapsedPctOf(gem.capacity.limit_window_hours, gem.capacity.reset_in_seconds);
  assert.ok(elapsed !== null && elapsed > 6 && elapsed < 7, `expected ~6.7% elapsed, got ${elapsed}`);

  const claude = rows[1];
  assert.equal(claude.model_id, 'gemini-phil-claude-5h');
  assert.equal(claude.capacity.limit_window_hours, 5);
  assert.equal(classifyWindow(undefined, claude), 'five_hour');
});

test('gemini (Antigravity): Starter tier stays Weekly even under 6h, and >6h paid resets stay Weekly', () => {
  const nowMs = Date.parse('2026-12-23T01:13:22Z');
  const starterNearEnd = geminiMod.poolBuckets(
    { id: 'starter', email: 'starter@example.com' },
    {
      buckets: [
        { modelId: 'gemini-3-flash', remainingFraction: 0.8, resetTime: '2026-12-23T05:00:00Z' },
      ],
    },
    'Antigravity Starter Quota',
    'free-tier',
    nowMs,
  );
  assert.equal(starterNearEnd[0].model_id, 'gemini-starter-gemini-weekly');
  assert.equal(starterNearEnd[0].window_label, 'Gemini · Weekly');
  assert.equal(starterNearEnd[0].capacity.limit_window_hours, 168);
  assert.equal(classifyWindow(undefined, starterNearEnd[0]), 'weekly');

  const proWeekly = geminiMod.poolBuckets(
    { id: 'phil', email: 'phil@example.com' },
    {
      buckets: [
        { modelId: 'gemini-3-flash', remainingFraction: 0.1, resetTime: '2026-12-30T00:13:22Z' },
      ],
    },
    'Google AI Pro',
    'g1-pro-tier',
    nowMs,
  );
  assert.equal(proWeekly[0].model_id, 'gemini-phil-gemini-weekly');
  assert.equal(proWeekly[0].capacity.limit_window_hours, 168);
  assert.equal(classifyWindow(undefined, proWeekly[0]), 'weekly');
});

test('gemini (Antigravity): agent normalizeProviders exposes five_hour for Pro 5h and weekly for Starter', () => {
  const nowMs = Date.parse('2026-12-23T01:13:22Z');
  const proRows = geminiMod
    .poolBuckets(
      { id: 'phil', email: 'phil@example.com' },
      {
        buckets: [
          { modelId: 'gemini-3-flash', remainingFraction: 0.945, resetTime: '2026-12-23T05:53:22Z' },
          { modelId: 'claude-sonnet-5-5-high', remainingFraction: 1, resetTime: '2026-12-23T06:13:22Z' },
        ],
      },
      'Google AI Pro',
      'g1-pro-tier',
      nowMs,
    )
    .map(enrichBucket);
  const starterRows = geminiMod
    .poolBuckets(
      { id: 'starter', email: 'starter@example.com' },
      {
        buckets: [
          { modelId: 'gemini-3-flash', remainingFraction: 1, resetTime: '2026-12-30T01:13:22Z' },
        ],
      },
      'Antigravity Starter Quota',
      'free-tier',
      nowMs,
    )
    .map(enrichBucket);

  const list = finalReviewAgentMod.normalizeProviders({ buckets: [...proRows, ...starterRows] });
  const pro = list.find((p) => p.provider === 'gemini' && p.account === 'phil@example.com');
  const starter = list.find((p) => p.provider === 'gemini' && p.account === 'starter@example.com');
  assert.ok(pro);
  assert.equal(pro.status, 'available');
  assert.equal(pro.five_hour?.id, 'gemini-phil-gemini-5h');
  assert.equal(pro.five_hour?.limit_window_hours, 5);
  assert.equal(pro.weekly, null);
  assert.equal(pro.windows.length, 1);
  assert.equal(pro.windows[0].id, 'gemini-phil-claude-5h');

  assert.ok(starter);
  assert.equal(starter.status, 'available');
  assert.equal(starter.weekly?.id, 'gemini-starter-gemini-weekly');
  assert.equal(starter.weekly?.limit_window_hours, 168);
  assert.equal(starter.five_hour, null);
});

// -----------------------------------------------------------------------------
// remaining-scrapers: shared test helpers (every name is prefixed `rs`)
// -----------------------------------------------------------------------------
import { describeHttpFailure } from '../src/scraper/providers/failure-reason.js';

type RsRaw = import('../src/scraper/providers/base.js').RawBucket;

/** 2025-12-06T05:46:40.000Z — the fixed clock every remaining-scrapers test uses. */
const rsNowMs = 1_765_000_000_000;

function rsCard(id: string): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL(`../config/cards/${id}.json`, import.meta.url), 'utf8'),
  ) as unknown;
  return { ...CardSpecSchema.parse(raw), source: 'shipped', source_path: `config/cards/${id}.json` };
}

function rsSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === card.id ? card : undefined);
}

interface RsCall {
  url: string;
  init?: RequestInit;
}

/** Stand-in for `httpJsonMeta`: `respond` returns the JSON body or throws (use rsHttpError). */
function rsFetchJson(respond: (url: string, init?: RequestInit) => unknown): {
  calls: RsCall[];
  fetchJson: typeof scraperBase.httpJsonMeta;
} {
  const calls: RsCall[] = [];
  const fetchJson = (async (url: string, init?: RequestInit) => {
    calls.push({ url, init });
    return { data: respond(url, init), status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { calls, fetchJson };
}

function rsHeaders(init: RequestInit | undefined): Record<string, string> {
  return (init?.headers ?? {}) as Record<string, string>;
}

/** An `HttpError` whose body deliberately contains a secret-looking string. */
function rsHttpError(status: number, retryAfterSeconds?: number): Error {
  return new scraperBase.HttpError(status, 'https://upstream.test/x', 'BODY-LEAK-test-key-123', retryAfterSeconds);
}

/** finalizeBuckets + StateSchema round-trip, as the daemon does after reconcile. */
function rsFinalize(card: LoadedCard, res: RsRaw[]): NormalizedQuotaBucket[] {
  const finalized = finalizeBuckets(res, rsSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(rsNowMs).toISOString(),
    source: 'real' as const,
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));
  return finalized;
}

/** Every reason/notes string on a result, for secret-leak assertions. */
function rsText(res: RsRaw[]): string {
  return res.map((b) => `${b.unavailable_reason ?? ''}|${b.notes ?? ''}|${b.capacity.limit_label ?? ''}`).join('\n');
}

test('remaining-scrapers: keyedAccounts reads an injected env and ignores process.env', () => {
  const env = {
    RS_KEY: ' key-a ',
    RS_KEY_LABEL: 'work',
    RS_KEY_2: 'key-b',
    RS_KEY_4: 'after-gap',
  } as NodeJS.ProcessEnv;
  assert.deepEqual(scraperBase.keyedAccounts('RS_KEY', env), [
    { key: 'key-a', index: 1, label: 'work' },
    { key: 'key-b', index: 2, label: undefined },
  ]);
  assert.deepEqual(scraperBase.keyedAccounts('RS_KEY', {} as NodeJS.ProcessEnv), []);
});

test('remaining-scrapers: describeHttpFailure maps statuses to secret-free reasons', () => {
  assert.equal(describeHttpFailure('Acme', rsHttpError(401)), 'Acme key rejected (HTTP 401)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(403)), 'Acme key rejected (HTTP 403)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(429)), 'Acme rate limited (HTTP 429)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(429, 7)), 'Acme rate limited (HTTP 429) — retry in 7s');
  assert.equal(describeHttpFailure('Acme', rsHttpError(302)), 'Acme redirect not followed (HTTP 302)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(503)), 'Acme request failed (HTTP 503)');
  assert.equal(
    describeHttpFailure('Acme', new Error('invalid JSON response from https://x.test/p (HTTP 200)')),
    'Acme request failed, timed out or returned invalid JSON',
  );
  for (const status of [401, 429, 500]) {
    assert.ok(!describeHttpFailure('Acme', rsHttpError(status)).includes('BODY-LEAK'));
  }
});

// -----------------------------------------------------------------------------
// novita: prepaid balance in 1/10000 USD
// -----------------------------------------------------------------------------
import * as novitaMod from '../src/scraper/providers/novita.js';

const novitaUrl = 'https://api.novita.ai/openapi/v1/billing/balance/detail';
const novitaEnv = { NOVITA_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;
const novitaBody = {
  availableBalance: '1000000',
  cashBalance: '800000',
  creditLimit: '200000',
  pendingCharges: '0',
  outstandingInvoices: '0',
};

test('novita: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('novita');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'novita',
      label: 'Novita AI',
      company: 'Novita',
      url: 'https://novita.ai/billing',
      website: 'https://novita.ai',
      palette: 'teal',
      order: 250,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['novita', 'novita ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'novita-balance', label: 'Balance', kind: 'metered', tier: 'metered', display: 'currency' },
  ]);
  assert.ok((card.notes ?? '').includes('NOVITA_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(novitaMod), ['scrapeNovita']);
  const asScraper: scraperBase.ProviderScraper = novitaMod.scrapeNovita;
  assert.equal(SCRAPERS['novita'], asScraper);
});

test('novita: healthy 1/10000 USD balance is a funded backup row with scoped headers', async () => {
  const card = rsCard('novita');
  const { calls, fetchJson } = rsFetchJson(() => novitaBody);
  const res = await novitaMod.scrapeNovita({ fetchJson, env: novitaEnv });

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, novitaUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'novita-balance');
  assert.equal(row.provider, 'novita');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.account, undefined);
  assert.equal(row.capacity.balance_usd, 100);
  assert.equal(row.capacity.backup_enabled, true);
  assert.equal(row.capacity.limit_label, 'Prepaid credits');
  assert.equal(row.notes, '$100.00 available ($80.00 cash + $20.00 credit limit)');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(usableBackup(fin[0]), true);
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), true);
});

test('novita: zero, negative and malformed balances never become fake money', async () => {
  const card = rsCard('novita');
  const cases: Array<[unknown, string]> = [
    [{ ...novitaBody, availableBalance: '0' }, 'Novita balance is $0.00 — top up to use it as backup'],
    [{ ...novitaBody, availableBalance: '-5000' }, 'Novita balance is $-0.50 — top up to use it as backup'],
    [{ ...novitaBody, availableBalance: 'abc' }, 'Novita response had no valid availableBalance (shape changed)'],
    [{ ...novitaBody, availableBalance: '' }, 'Novita response had no valid availableBalance (shape changed)'],
    [{ ...novitaBody, availableBalance: null }, 'Novita response had no valid availableBalance (shape changed)'],
    [{ cashBalance: '800000' }, 'Novita response had no valid availableBalance (shape changed)'],
    [null, 'Novita response had no valid availableBalance (shape changed)'],
  ];
  for (const [body, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => body);
    const res = await novitaMod.scrapeNovita({ fetchJson, env: novitaEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'novita-balance');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_usd, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    const fin = rsFinalize(card, res);
    assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  }
});

test('novita: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('novita');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Novita key rejected (HTTP 401)'],
    [rsHttpError(403), 'Novita key rejected (HTTP 403)'],
    [rsHttpError(429, 7), 'Novita rate limited (HTTP 429) — retry in 7s'],
    [rsHttpError(302), 'Novita redirect not followed (HTTP 302)'],
    [rsHttpError(503), 'Novita request failed (HTTP 503)'],
    [new Error('invalid JSON response test-key-123'), 'Novita request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await novitaMod.scrapeNovita({ fetchJson, env: novitaEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'novita-balance');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('novita: numbered keys stamp account names and suffix model ids independently', async () => {
  const env = {
    NOVITA_API_KEY: 'test-key-1111',
    NOVITA_API_KEY_LABEL: 'work',
    NOVITA_API_KEY_2: 'test-key-2222',
  } as NodeJS.ProcessEnv;
  const { calls, fetchJson } = rsFetchJson((_url, init) =>
    rsHeaders(init).Authorization === 'Bearer test-key-2222' ? { availableBalance: '0' } : novitaBody,
  );
  const res = await novitaMod.scrapeNovita({ fetchJson, env });
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account, b.unavailable === true]),
    [
      ['novita-balance', 'work', false],
      ['novita-balance-2', 'key ····2222', true],
    ],
  );
  assert.equal(res[0].capacity.balance_usd, 100);
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('novita'), res);
});

test('novita: no key makes zero fetches and one placeholder on the declared id', async () => {
  const card = rsCard('novita');
  for (const env of [{}, { NOVITA_API_KEY: '   ' }] as NodeJS.ProcessEnv[]) {
    const { calls, fetchJson } = rsFetchJson(() => novitaBody);
    const res = await novitaMod.scrapeNovita({ fetchJson, env });
    assert.equal(calls.length, 0);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'novita-balance');
    assert.equal(res[0].unavailable_reason, 'set NOVITA_API_KEY (novita.ai console → API Keys)');
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

// -----------------------------------------------------------------------------
// hyperbolic: prepaid credits, reported verbatim (never converted to USD)
// -----------------------------------------------------------------------------
import * as hyperbolicMod from '../src/scraper/providers/hyperbolic.js';

const hyperbolicUrl = 'https://api.hyperbolic.xyz/billing/get_current_balance';
const hyperbolicEnv = { HYPERBOLIC_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

test('hyperbolic: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('hyperbolic');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'hyperbolic',
      label: 'Hyperbolic',
      company: 'Hyperbolic',
      url: 'https://app.hyperbolic.xyz/settings',
      website: 'https://hyperbolic.xyz',
      palette: 'fuchsia',
      order: 270,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['hyperbolic', 'hyperbolic ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'hyperbolic-balance', label: 'Credits', kind: 'metered', tier: 'metered', display: 'currency' },
  ]);
  assert.ok((card.notes ?? '').includes('HYPERBOLIC_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(hyperbolicMod), ['scrapeHyperbolic']);
  const asScraper: scraperBase.ProviderScraper = hyperbolicMod.scrapeHyperbolic;
  assert.equal(SCRAPERS['hyperbolic'], asScraper);
});

test('hyperbolic: credits are reported verbatim as a funded backup row', async () => {
  const card = rsCard('hyperbolic');
  const { calls, fetchJson } = rsFetchJson(() => ({ credits: 1000 }));
  const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env: hyperbolicEnv });

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, hyperbolicUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'hyperbolic-balance');
  assert.equal(row.provider, 'hyperbolic');
  assert.equal(row.capacity.balance_credits, 1000);
  assert.equal(row.capacity.balance_usd, undefined);
  assert.equal(row.capacity.backup_enabled, true);
  assert.equal(row.notes, '1000 credits (units as reported by Hyperbolic, not converted to USD)');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(usableBackup(fin[0]), true);
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), true);
});

test('hyperbolic: zero, negative and malformed credits never become fake money', async () => {
  const card = rsCard('hyperbolic');
  const shape = 'Hyperbolic response had no valid credits field (shape changed)';
  const cases: Array<[unknown, string]> = [
    [{ credits: 0 }, 'Hyperbolic balance is 0 credits — top up to use it as backup'],
    [{ credits: -12.5 }, 'Hyperbolic balance is -12.5 credits — top up to use it as backup'],
    [{ credits: 'abc' }, shape],
    [{ credits: '' }, shape],
    [{ credits: null }, shape],
    [{ balance: 5 }, shape],
    [null, shape],
  ];
  for (const [body, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => body);
    const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env: hyperbolicEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'hyperbolic-balance');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_credits, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    const fin = rsFinalize(card, res);
    assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  }
});

test('hyperbolic: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('hyperbolic');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Hyperbolic key rejected (HTTP 401)'],
    [rsHttpError(403), 'Hyperbolic key rejected (HTTP 403)'],
    [rsHttpError(429), 'Hyperbolic rate limited (HTTP 429)'],
    [rsHttpError(307), 'Hyperbolic redirect not followed (HTTP 307)'],
    [rsHttpError(500), 'Hyperbolic request failed (HTTP 500)'],
    [new Error('socket hang up test-key-123'), 'Hyperbolic request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env: hyperbolicEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'hyperbolic-balance');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('hyperbolic: numbered keys stamp account names and suffix model ids independently', async () => {
  const env = {
    HYPERBOLIC_API_KEY: 'test-key-1111',
    HYPERBOLIC_API_KEY_2: 'test-key-2222',
    HYPERBOLIC_API_KEY_LABEL_2: 'lab',
  } as NodeJS.ProcessEnv;
  const { calls, fetchJson } = rsFetchJson((_url, init) => {
    if (rsHeaders(init).Authorization === 'Bearer test-key-1111') throw rsHttpError(401);
    return { credits: 250 };
  });
  const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env });
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account, b.unavailable === true]),
    [
      ['hyperbolic-balance', 'key ····1111', true],
      ['hyperbolic-balance-2', 'lab', false],
    ],
  );
  assert.equal(res[1].capacity.balance_credits, 250);
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('hyperbolic'), res);
});

test('hyperbolic: no key makes zero fetches and one placeholder on the declared id', async () => {
  const card = rsCard('hyperbolic');
  for (const env of [{}, { HYPERBOLIC_API_KEY: '' }] as NodeJS.ProcessEnv[]) {
    const { calls, fetchJson } = rsFetchJson(() => ({ credits: 1 }));
    const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env });
    assert.equal(calls.length, 0);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'hyperbolic-balance');
    assert.equal(res[0].unavailable_reason, 'set HYPERBOLIC_API_KEY (app.hyperbolic.xyz → Settings → API Key)');
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

// -----------------------------------------------------------------------------
// vercel-ai: team credits (funded backup) + Token Pass 5h plan window
// -----------------------------------------------------------------------------
import * as vercelAiMod from '../src/scraper/providers/vercel-ai.js';

const vercelUrl = 'https://ai-gateway.vercel.sh/v1/credits';
const vercelEnv = { AI_GATEWAY_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

function vercelBody(pass: unknown, balance: unknown = '95.50'): Record<string, unknown> {
  return { balance, total_used: '4.50', token_pass: pass };
}

const vercelPass = {
  remaining: '12.34',
  resets_at: '2025-12-31T00:00:00.000Z',
  window: {
    limit: '4.00',
    used: '1.25',
    started_at: '2025-12-06T00:46:40.000Z',
    resets_at: '2025-12-06T10:46:40.000Z',
  },
};

async function vercelRun(body: unknown, env: NodeJS.ProcessEnv = vercelEnv) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await vercelAiMod.scrapeVercelAi({ fetchJson, env, nowMs: () => rsNowMs });
  return { calls, res };
}

test('vercel-ai: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('vercel-ai');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'vercel-ai',
      label: 'Vercel AI Gateway',
      company: 'Vercel',
      url: 'https://vercel.com/dashboard/ai-gateway',
      website: 'https://vercel.com',
      palette: 'rose',
      order: 430,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['vercel', 'ai gateway', 'vercel ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'vercel-ai-5h', label: 'Token Pass 5h', kind: 'five_hour', tier: 'periodic_fixed', hours: 5, display: 'percent', optional: true },
    { id: 'vercel-ai-balance', label: 'AI Gateway credits', kind: 'metered', tier: 'metered', display: 'currency' },
  ]);
  assert.ok((card.notes ?? '').includes('AI_GATEWAY_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(vercelAiMod), ['scrapeVercelAi']);
  const asScraper: scraperBase.ProviderScraper = vercelAiMod.scrapeVercelAi;
  assert.equal(SCRAPERS['vercel-ai'], asScraper);
});

test('vercel-ai: credits plus a Token Pass window give a funded backup and a real plan row', async () => {
  const card = rsCard('vercel-ai');
  const { calls, res } = await vercelRun(vercelBody(vercelPass));

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, vercelUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.deepEqual(res.map((b) => b.model_id), ['vercel-ai-balance', 'vercel-ai-5h']);
  const [bal, win] = res;
  assert.equal(bal.capacity.balance_usd, 95.5);
  assert.equal(bal.capacity.backup_enabled, true);
  assert.equal(bal.notes, '$95.50 credits left · $4.50 used to date');
  // free = min(4 - 1.25, 12.34) = 2.75 of 4 -> 31.25% used (rounds to 31.3)
  assert.equal(win.tier_type, 'periodic_fixed');
  assert.equal(win.capacity.used_pct, 31.3);
  assert.equal(win.capacity.limit_window_hours, 5);
  assert.equal(win.capacity.resets_at, '2025-12-06T10:46:40.000Z');
  assert.equal(win.capacity.reset_in_seconds, 18000);
  assert.equal(win.capacity.limit_label, '$1.25 of $4.00 this window');
  assert.equal(win.notes, 'Token Pass $12.34 left this month');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  const spec = rsSpecFor(card);
  assert.equal(accountHasHeadroom(card, fin), true);
  assert.equal(usableBackup(fin.find((b) => b.model_id === 'vercel-ai-balance')!), true);
  assert.equal(nextPickEligible(spec, fin)(fin.find((b) => b.model_id === 'vercel-ai-5h')!), true);
});

test('vercel-ai: monthly pass credit caps the window headroom and owns the reset', async () => {
  const pass = { ...vercelPass, remaining: '1.00', window: { ...vercelPass.window, used: '0' } };
  const { res } = await vercelRun(vercelBody(pass));
  const win = res.find((b) => b.model_id === 'vercel-ai-5h')!;
  // free = min(4, 1) = 1 of 4 -> 75% used, and the monthly reset applies
  assert.equal(win.capacity.used_pct, 75);
  assert.equal(win.capacity.resets_at, '2025-12-31T00:00:00.000Z');
  assert.equal(win.capacity.reset_in_seconds, Math.round((Date.parse('2025-12-31T00:00:00.000Z') - rsNowMs) / 1000));

  const spent = await vercelRun(vercelBody({ ...pass, remaining: '0' }));
  assert.equal(spent.res.find((b) => b.model_id === 'vercel-ai-5h')!.capacity.used_pct, 100);
});

test('vercel-ai: idle window is reset_unknown, and no pass or no window emits only credits', async () => {
  const card = rsCard('vercel-ai');
  const idle = { ...vercelPass, window: { limit: '4.00', used: '0', started_at: null, resets_at: null } };
  const { res } = await vercelRun(vercelBody(idle));
  const win = res.find((b) => b.model_id === 'vercel-ai-5h')!;
  assert.equal(win.capacity.used_pct, 0);
  assert.equal(win.capacity.reset_unknown, true);
  assert.equal(win.capacity.reset_in_seconds, 0);
  assert.equal(win.capacity.resets_at, undefined);
  const fin = rsFinalize(card, res);
  const finWin = fin.find((b) => b.model_id === 'vercel-ai-5h')!;
  assert.equal(finWin.waste_risk, 'NONE');
  assert.equal(finWin.routing_priority, PRIORITY.UNKNOWN_RESET);

  for (const pass of [null, undefined, { remaining: '5.00', resets_at: '2025-12-31T00:00:00.000Z', window: null }]) {
    const r = await vercelRun(vercelBody(pass));
    assert.deepEqual(r.res.map((b) => b.model_id), ['vercel-ai-balance']);
    assert.deepEqual(reconcileCardWindows(card, r.res), r.res);
  }
});

test('vercel-ai: zero credits and malformed fields never become fake money or fake percentages', async () => {
  const card = rsCard('vercel-ai');
  const shape = 'Vercel AI Gateway response had no valid balance (shape changed)';
  for (const body of [vercelBody(null, 'abc'), vercelBody(null, ''), vercelBody(null, null), null, { total_used: '1' }]) {
    const { res } = await vercelRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'vercel-ai-balance');
    assert.equal(res[0].unavailable_reason, shape);
    assert.deepEqual(reconcileCardWindows(card, res), res);
  }

  // $0 credits: the wallet row is UNAVAILABLE but the healthy pass window still reports.
  const zero = await vercelRun(vercelBody(vercelPass, '0'));
  assert.deepEqual(zero.res.map((b) => [b.model_id, b.unavailable === true]), [
    ['vercel-ai-balance', true],
    ['vercel-ai-5h', false],
  ]);
  assert.equal(zero.res[0].unavailable_reason, 'Vercel AI Gateway credits balance is $0.00 — add credits to use it as backup');
  assert.equal(usableBackup(rsFinalize(card, zero.res)[0]), false);

  // Bad limit/used: unavailable on the exact window id, credits unaffected.
  const winBad = (w: Record<string, unknown>) => vercelBody({ ...vercelPass, window: { ...vercelPass.window, ...w } });
  for (const w of [{ limit: '0' }, { limit: 'abc' }, { used: '-1' }, { used: '' }, { limit: null }]) {
    const { res } = await vercelRun(winBad(w));
    assert.deepEqual(res.map((b) => [b.model_id, b.unavailable === true]), [
      ['vercel-ai-balance', false],
      ['vercel-ai-5h', true],
    ]);
    assert.equal(res[1].unavailable_reason, 'Vercel Token Pass window had invalid limit/used (shape changed)');
    assert.equal(res[1].capacity.used_pct, 0);
    rsFinalize(card, res);
  }
});

test('vercel-ai: HTTP failures collapse to one declared-id row with secret-free reasons', async () => {
  const card = rsCard('vercel-ai');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Vercel AI Gateway key rejected (HTTP 401)'],
    [rsHttpError(403), 'Vercel AI Gateway key rejected (HTTP 403)'],
    [rsHttpError(429, 9), 'Vercel AI Gateway rate limited (HTTP 429) — retry in 9s'],
    [rsHttpError(301), 'Vercel AI Gateway redirect not followed (HTTP 301)'],
    [rsHttpError(502), 'Vercel AI Gateway request failed (HTTP 502)'],
    [new Error('invalid JSON test-key-123'), 'Vercel AI Gateway request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await vercelAiMod.scrapeVercelAi({ fetchJson, env: vercelEnv, nowMs: () => rsNowMs });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'vercel-ai-balance');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('vercel-ai: numbered keys suffix both row ids per account', async () => {
  const env = {
    AI_GATEWAY_API_KEY: 'test-key-1111',
    AI_GATEWAY_API_KEY_LABEL: 'team-a',
    AI_GATEWAY_API_KEY_2: 'test-key-2222',
    AI_GATEWAY_API_KEY_LABEL_2: 'team-b',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await vercelRun(vercelBody(vercelPass), env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['vercel-ai-balance', 'team-a'],
      ['vercel-ai-5h', 'team-a'],
      ['vercel-ai-balance-2', 'team-b'],
      ['vercel-ai-5h-2', 'team-b'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('vercel-ai'), res);
});

test('vercel-ai: no key makes zero fetches and one placeholder on the declared id', async () => {
  const card = rsCard('vercel-ai');
  const { calls, res } = await vercelRun(vercelBody(vercelPass), {} as NodeJS.ProcessEnv);
  assert.equal(calls.length, 0);
  assert.equal(res.length, 1);
  assert.equal(res[0].model_id, 'vercel-ai-balance');
  assert.equal(res[0].unavailable_reason, 'set AI_GATEWAY_API_KEY (Vercel dashboard → AI Gateway → API Keys)');
  assert.deepEqual(reconcileCardWindows(card, res), res);
  rsFinalize(card, res);
});

// -----------------------------------------------------------------------------
// opencode-zen: OpenCode Go 5h / weekly / monthly USED-percent windows
// -----------------------------------------------------------------------------
import * as openCodeZenMod from '../src/scraper/providers/opencode-zen.js';

const openCodeUrl = 'https://opencode.ai/zen/go/v1/usage';
const openCodeEnv = { OPENCODE_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

function openCodeBody(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    usage: {
      rolling: { status: 'ok', percent: 12, resetsAt: '2025-12-06T09:46:40.000Z' },
      weekly: { status: 'ok', percent: 40, resetsAt: '2025-12-10T05:46:40.000Z' },
      monthly: { status: 'ok', percent: 7, resetsAt: '2026-01-02T05:46:40.000Z' },
      ...overrides,
    },
  };
}

async function openCodeRun(body: unknown, env: NodeJS.ProcessEnv = openCodeEnv) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await openCodeZenMod.scrapeOpenCodeZen({ fetchJson, env, nowMs: () => rsNowMs });
  return { calls, res };
}

test('opencode-zen: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('opencode-zen');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'opencode-zen',
      label: 'OpenCode Zen',
      company: 'OpenCode',
      url: 'https://opencode.ai/',
      website: 'https://opencode.ai',
      palette: 'orange',
      order: 410,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['opencode', 'opencode zen', 'zen']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'opencode-zen-5h', label: '5 hour', kind: 'five_hour', tier: 'rolling_window', hours: 5, display: 'percent', optional: true },
    { id: 'opencode-zen-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, display: 'percent', optional: true },
    { id: 'opencode-zen-monthly', label: 'Monthly', kind: 'monthly', tier: 'periodic_fixed', display: 'percent', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('OPENCODE_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(openCodeZenMod), ['scrapeOpenCodeZen']);
  const asScraper: scraperBase.ProviderScraper = openCodeZenMod.scrapeOpenCodeZen;
  assert.equal(SCRAPERS['opencode-zen'], asScraper);
});

test('opencode-zen: healthy windows carry USED percent, server resets and fixed hours', async () => {
  const card = rsCard('opencode-zen');
  const { calls, res } = await openCodeRun(openCodeBody());

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, openCodeUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), {
    Authorization: 'Bearer test-key-123',
    Accept: 'application/json',
    'User-Agent': 'llmquota',
  });

  assert.deepEqual(
    res.map((b) => [b.model_id, b.tier_type, b.capacity.used_pct, b.capacity.reset_in_seconds, b.capacity.limit_window_hours]),
    [
      ['opencode-zen-5h', 'rolling_window', 12, 14400, 5],
      ['opencode-zen-weekly', 'periodic_fixed', 40, 345600, 168],
      ['opencode-zen-monthly', 'periodic_fixed', 7, 2_332_800, undefined],
    ],
  );
  assert.equal(res[0].capacity.resets_at, '2025-12-06T09:46:40.000Z');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(accountHasHeadroom(card, fin), true);
  assert.ok(fin.every((b) => nextPickEligible(rsSpecFor(card), fin)(b)));
  assert.equal(providerAvailability(card, fin), 'available');
});

test('opencode-zen: rate-limited status forces 100% and a drained 5h gates the account', async () => {
  const card = rsCard('opencode-zen');
  const body = openCodeBody({ rolling: { status: 'rate-limited', percent: 63, resetsAt: '2025-12-06T09:46:40.000Z' } });
  const { res } = await openCodeRun(body);
  assert.equal(res[0].capacity.used_pct, 100);
  assert.equal(res[0].notes, 'OpenCode reports this window as rate-limited');
  const fin = rsFinalize(card, res);
  assert.equal(accountHasHeadroom(card, fin), false);
  assert.ok(fin.every((b) => b.routing_priority === PRIORITY.EXHAUSTED));
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[1]), false);
});

test('opencode-zen: a malformed window is UNAVAILABLE on its own id and never a fake bar', async () => {
  const card = rsCard('opencode-zen');
  const bad: unknown[] = [
    { status: 'ok', percent: 'abc', resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: '', resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: 101, resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: -1, resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: 40, resetsAt: 'not-a-date' },
    { status: 'ok', percent: 40 },
    { status: 'paused', percent: 40, resetsAt: '2025-12-10T05:46:40.000Z' },
    null,
  ];
  for (const weekly of bad) {
    const { res } = await openCodeRun(openCodeBody({ weekly }));
    assert.deepEqual(res.map((b) => [b.model_id, b.unavailable === true]), [
      ['opencode-zen-5h', false],
      ['opencode-zen-weekly', true],
      ['opencode-zen-monthly', false],
    ]);
    assert.equal(res[1].unavailable_reason, 'OpenCode Weekly window missing or malformed (shape changed)');
    assert.equal(res[1].capacity.used_pct, 0);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('opencode-zen: request failures and a missing usage object give ONE undeclared placeholder', async () => {
  const card = rsCard('opencode-zen');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'OpenCode key rejected (HTTP 401)'],
    [rsHttpError(403), 'OpenCode key rejected (HTTP 403) — usage windows need an OpenCode Go subscription'],
    [rsHttpError(429, 3), 'OpenCode rate limited (HTTP 429) — retry in 3s'],
    [rsHttpError(302), 'OpenCode redirect not followed (HTTP 302)'],
    [rsHttpError(500), 'OpenCode request failed (HTTP 500)'],
    [new Error('invalid JSON test-key-123'), 'OpenCode request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await openCodeZenMod.scrapeOpenCodeZen({ fetchJson, env: openCodeEnv, nowMs: () => rsNowMs });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'opencode-go-usage');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res, 'placeholder must suppress synthesized rows');
    rsFinalize(card, res);
  }
  for (const body of [{}, { usage: null }, { usage: [] }, null]) {
    const { res } = await openCodeRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'opencode-go-usage');
    assert.equal(res[0].unavailable_reason, 'OpenCode response had no usage object (shape changed)');
  }
});

test('opencode-zen: numbered keys suffix every id and no key makes zero fetches', async () => {
  const env = {
    OPENCODE_API_KEY: 'test-key-1111',
    OPENCODE_API_KEY_2: 'test-key-2222',
    OPENCODE_API_KEY_LABEL_2: 'team',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await openCodeRun(openCodeBody(), env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['opencode-zen-5h', 'key ····1111'],
      ['opencode-zen-weekly', 'key ····1111'],
      ['opencode-zen-monthly', 'key ····1111'],
      ['opencode-zen-5h-2', 'team'],
      ['opencode-zen-weekly-2', 'team'],
      ['opencode-zen-monthly-2', 'team'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('opencode-zen'), res);

  const none = await openCodeRun(openCodeBody(), {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res.length, 1);
  assert.equal(none.res[0].model_id, 'opencode-go-usage');
  assert.equal(
    none.res[0].unavailable_reason,
    'set OPENCODE_API_KEY (opencode.ai → Zen → API Keys; needs an OpenCode Go subscription)',
  );
});

// -----------------------------------------------------------------------------
// ttl-cache: shared memo for the month-to-date spend scrapers
// -----------------------------------------------------------------------------
import * as ttlCacheMod from '../src/scraper/providers/ttl-cache.js';

test('ttl-cache: memoTtl reuses a value until it expires, per key', async () => {
  const cache: ttlCacheMod.TtlCache<string> = new Map();
  let n = 0;
  const compute = (ttlMs: number) => async () => ({ value: `v${++n}`, ttlMs });
  assert.equal(await ttlCacheMod.memoTtl(cache, 'a', 1000, compute(500)), 'v1');
  assert.equal(await ttlCacheMod.memoTtl(cache, 'a', 1499, compute(500)), 'v1');
  assert.equal(await ttlCacheMod.memoTtl(cache, 'b', 1499, compute(500)), 'v2');
  assert.equal(await ttlCacheMod.memoTtl(cache, 'a', 1500, compute(500)), 'v3');
  assert.equal(n, 3);
});

test('ttl-cache: failureTtlMs honors a longer Retry-After and hashKey never echoes the secret', () => {
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(401)), 60_000);
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(429)), 60_000);
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(429, 30)), 60_000);
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(429, 600)), 600_000);
  assert.equal(ttlCacheMod.failureTtlMs(new Error('boom')), 60_000);
  assert.equal(ttlCacheMod.SPEND_CACHE_TTL_MS, 300_000);
  const h = ttlCacheMod.hashKey('test-key-123');
  assert.match(h, /^[0-9a-f]{16}$/);
  assert.equal(h, ttlCacheMod.hashKey('test-key-123'));
  assert.notEqual(h, ttlCacheMod.hashKey('test-key-124'));
});

// -----------------------------------------------------------------------------
// together: month-to-date spend as an INFO row (no balance exposed)
// -----------------------------------------------------------------------------
import * as togetherMod from '../src/scraper/providers/together.js';

const togetherUrl = 'https://api.together.ai/v1/billing/usage?month=2025-12&granularity=day&limit=1000';
const togetherEnv = { TOGETHER_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

function togetherBody(extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    object: 'list',
    currency: 'USD',
    next_cursor: null,
    data: [
      {
        date: '2025-12-04',
        line_items: [
          { type: 'usage', cost: '1.25', applied_credit: { type: 'PREPAID' } },
          { type: 'usage', cost: '0.50' },
        ],
      },
      { date: '2025-12-05', line_items: [{ type: 'fixed', cost: '2.00' }] },
    ],
    ...extra,
  };
}

async function togetherRun(body: unknown, env: NodeJS.ProcessEnv = togetherEnv, cache?: ttlCacheMod.TtlCache<scraperBase.RawBucket[]>) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await togetherMod.scrapeTogether({ fetchJson, env, nowMs: () => rsNowMs, cache: cache ?? new Map() });
  return { calls, res };
}

test('together: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('together');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'together',
      label: 'Together AI',
      company: 'Together',
      url: 'https://api.together.xyz/settings/billing',
      website: 'https://www.together.ai',
      palette: 'rose',
      order: 210,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['together', 'togetherai', 'together ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'together-spend', label: 'Month-to-date spend', kind: 'other', tier: 'metered', display: 'note', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('TOGETHER_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(togetherMod), ['scrapeTogether']);
  const asScraper: scraperBase.ProviderScraper = togetherMod.scrapeTogether;
  assert.equal(SCRAPERS['together'], asScraper);
});

test('together: line-item costs sum into a non-routing INFO row with the exact request', async () => {
  const card = rsCard('together');
  const { calls, res } = await togetherRun(togetherBody());

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, togetherUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'together-spend');
  assert.equal(row.info_only, true);
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.capacity.balance_count, 3.75);
  assert.equal(row.capacity.balance_unit_label, 'USD spent this month');
  assert.equal(row.capacity.backup_enabled, undefined);
  assert.equal(row.capacity.balance_usd, undefined);
  assert.equal(row.capacity.spend_usd, undefined);
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(bucketStatus(fin[0]), 'info');
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  assert.equal(usableBackup(fin[0]), false);
  assert.equal(accountHasHeadroom(card, fin), accountHasHeadroom(card, []));

  const empty = await togetherRun({ ...togetherBody(), data: [] });
  assert.equal(empty.res[0].capacity.balance_count, 0);
});

test('together: unusable reports become UNAVAILABLE, never a guessed total', async () => {
  const card = rsCard('together');
  const cases: Array<[unknown, string]> = [
    [{ ...togetherBody(), currency: 'EUR' }, 'Together billing report was not in USD (shape changed)'],
    [{ ...togetherBody(), next_cursor: 'abc' }, 'Together billing usage was paginated unexpectedly (more than 1000 windows)'],
    [{ ...togetherBody(), data: 'nope' }, 'Together billing response had no data array (shape changed)'],
    [{ ...togetherBody(), data: [{ date: 'x' }] }, 'Together billing window had no line_items (shape changed)'],
    [{ ...togetherBody(), data: [{ line_items: [{ cost: 'abc' }] }] }, 'Together billing line item had an invalid cost (shape changed)'],
    [{ ...togetherBody(), data: [{ line_items: [{ cost: '' }] }] }, 'Together billing line item had an invalid cost (shape changed)'],
    [{ ...togetherBody(), data: [{ line_items: [{ cost: '-1' }] }] }, 'Together billing line item had an invalid cost (shape changed)'],
    [null, 'Together billing response had no data array (shape changed)'],
  ];
  for (const [body, reason] of cases) {
    const { res } = await togetherRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'together-spend');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_count, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('together: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('together');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Together key rejected (HTTP 401)'],
    [rsHttpError(403), 'Together key rejected (HTTP 403) — billing usage needs a project API key'],
    [rsHttpError(429, 4), 'Together rate limited (HTTP 429) — retry in 4s'],
    [rsHttpError(308), 'Together redirect not followed (HTTP 308)'],
    [rsHttpError(404), 'Together request failed (HTTP 404)'],
    [new Error('invalid JSON test-key-123'), 'Together request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await togetherMod.scrapeTogether({ fetchJson, env: togetherEnv, nowMs: () => rsNowMs, cache: new Map() });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'together-spend');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('together: results are memoized per key and month, failures for a shorter time', async () => {
  const cache: ttlCacheMod.TtlCache<scraperBase.RawBucket[]> = new Map();
  let now = rsNowMs;
  let fail = false;
  const { calls, fetchJson } = rsFetchJson(() => {
    if (fail) throw rsHttpError(500);
    return togetherBody();
  });
  const run = () => togetherMod.scrapeTogether({ fetchJson, env: togetherEnv, nowMs: () => now, cache });
  await run();
  now += 299_000;
  await run();
  assert.equal(calls.length, 1, 'inside the 5 minute TTL: no refetch');
  now += 2_000;
  fail = true;
  const failed = await run();
  assert.equal(calls.length, 2, 'after the TTL: one refetch');
  assert.equal(failed[0].unavailable, true);
  now += 59_000;
  await run();
  assert.equal(calls.length, 2, 'failures are cached for 60 seconds');
  now += 2_000;
  fail = false;
  const healed = await run();
  assert.equal(calls.length, 3);
  assert.equal(healed[0].info_only, true);
});

test('together: numbered keys suffix ids, and no key makes zero fetches', async () => {
  const env = {
    TOGETHER_API_KEY: 'test-key-1111',
    TOGETHER_API_KEY_LABEL: 'proj-a',
    TOGETHER_API_KEY_2: 'test-key-2222',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await togetherRun(togetherBody(), env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['together-spend', 'proj-a'],
      ['together-spend-2', 'key ····2222'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('together'), res);

  const none = await togetherRun(togetherBody(), {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res[0].model_id, 'together-spend');
  assert.equal(
    none.res[0].unavailable_reason,
    'set TOGETHER_API_KEY (a project API key from api.together.ai → Settings → API Keys)',
  );
});

// -----------------------------------------------------------------------------
// fireworks: 30-day rated spend as an INFO row (no balance exposed)
// -----------------------------------------------------------------------------
import * as fireworksMod from '../src/scraper/providers/fireworks.js';

const fireworksEnv = { FIREWORKS_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;
const fireworksSummaryUrl =
  'https://api.fireworks.ai/v1/accounts/acme/billing/summary?startTime=2025-11-06T05%3A46%3A40.000Z&endTime=2025-12-06T05%3A46%3A40.000Z';

const fireworksSummary = {
  lineItems: [
    { totalCost: { currencyCode: 'USD', units: '0', nanos: 530_000_000 } },
    { totalCost: { currencyCode: 'USD', units: '2', nanos: 250_000_000 } },
    { totalCost: { currencyCode: 'EUR', units: '99', nanos: 0 } },
    { sku: 'unrated' },
  ],
};

function fireworksRespond(opts: { accounts?: unknown; summary?: unknown } = {}) {
  return (url: string): unknown => {
    if (url === 'https://api.fireworks.ai/v1/accounts') return opts.accounts ?? { accounts: [{ name: 'accounts/acme' }] };
    if (url.startsWith('https://api.fireworks.ai/v1/accounts/') && url.includes('/billing/summary?')) {
      return opts.summary ?? fireworksSummary;
    }
    throw new Error(`unexpected url ${url}`);
  };
}

async function fireworksRun(respond: (url: string) => unknown, env: NodeJS.ProcessEnv = fireworksEnv) {
  const { calls, fetchJson } = rsFetchJson(respond);
  const res = await fireworksMod.scrapeFireworks({ fetchJson, env, nowMs: () => rsNowMs, cache: new Map() });
  return { calls, res };
}

test('fireworks: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('fireworks');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'fireworks',
      label: 'Fireworks AI',
      company: 'Fireworks',
      url: 'https://fireworks.ai/account/billing',
      website: 'https://fireworks.ai',
      palette: 'violet',
      order: 240,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['fireworks', 'fireworks ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'fireworks-spend', label: '30-day spend', kind: 'other', tier: 'metered', display: 'note', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('FIREWORKS_API_KEY'));
  assert.ok((card.notes ?? '').includes('FIREWORKS_ACCOUNT_SLUG'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(fireworksMod), ['scrapeFireworks']);
  const asScraper: scraperBase.ProviderScraper = fireworksMod.scrapeFireworks;
  assert.equal(SCRAPERS['fireworks'], asScraper);
});

test('fireworks: discovery then billing summary sums USD units+nanos into a non-routing INFO row', async () => {
  const card = rsCard('fireworks');
  const { calls, res } = await fireworksRun(fireworksRespond());

  assert.deepEqual(calls.map((c) => c.url), ['https://api.fireworks.ai/v1/accounts', fireworksSummaryUrl]);
  for (const c of calls) {
    assert.equal(c.init?.method, 'GET');
    assert.equal(c.init?.redirect, 'manual');
    assert.deepEqual(rsHeaders(c.init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });
  }

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'fireworks-spend');
  assert.equal(row.info_only, true);
  assert.equal(row.capacity.balance_count, 2.78);
  assert.equal(row.capacity.balance_unit_label, 'USD spent, last 30 days');
  assert.equal(row.capacity.backup_enabled, undefined);
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(bucketStatus(fin[0]), 'info');
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  assert.equal(usableBackup(fin[0]), false);
  assert.equal(accountHasHeadroom(card, fin), accountHasHeadroom(card, []));
});

test('fireworks: FIREWORKS_ACCOUNT_SLUG skips discovery, empty summary is $0, multi-account asks for a slug', async () => {
  const withSlug = { ...fireworksEnv, FIREWORKS_ACCOUNT_SLUG: ' acme ' } as NodeJS.ProcessEnv;
  const { calls, res } = await fireworksRun(fireworksRespond({ summary: {} }), withSlug);
  assert.deepEqual(calls.map((c) => c.url), [fireworksSummaryUrl]);
  assert.equal(res[0].capacity.balance_count, 0);

  const several = await fireworksRun(fireworksRespond({ accounts: { accounts: [{ name: 'accounts/a' }, { accountId: 'b' }] } }));
  assert.equal(several.calls.length, 1, 'no billing call when the account is ambiguous');
  assert.equal(several.res[0].unavailable_reason, 'Fireworks key sees several accounts — set FIREWORKS_ACCOUNT_SLUG to the one to meter');

  const none = await fireworksRun(fireworksRespond({ accounts: {} }));
  assert.equal(none.res[0].unavailable_reason, 'Fireworks key sees no accounts — check the key or set FIREWORKS_ACCOUNT_SLUG');
});

test('fireworks: unusable summaries become UNAVAILABLE, never a guessed total', async () => {
  const card = rsCard('fireworks');
  const cases: Array<[unknown, string]> = [
    [{ lineItems: 'nope' }, 'Fireworks billing summary had no lineItems array (shape changed)'],
    [{ lineItems: [{ totalCost: { currencyCode: 'EUR', units: '1', nanos: 0 } }] }, 'Fireworks billing summary had no rated USD line items (shape changed)'],
    [{ lineItems: [{ totalCost: { currencyCode: 'USD', units: 'abc', nanos: 0 } }] }, 'Fireworks billing summary had no rated USD line items (shape changed)'],
    [{ lineItems: [{ totalCost: { currencyCode: 'USD', units: '', nanos: 5 } }] }, 'Fireworks billing summary had no rated USD line items (shape changed)'],
  ];
  for (const [summary, reason] of cases) {
    const { res } = await fireworksRun(fireworksRespond({ summary }));
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'fireworks-spend');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_count, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('fireworks: HTTP failures on either call stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('fireworks');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Fireworks key rejected (HTTP 401)'],
    [rsHttpError(403), 'Fireworks key rejected (HTTP 403)'],
    [rsHttpError(429, 5), 'Fireworks rate limited (HTTP 429) — retry in 5s'],
    [rsHttpError(302), 'Fireworks redirect not followed (HTTP 302)'],
    [rsHttpError(404), 'Fireworks request failed (HTTP 404)'],
    [new Error('invalid JSON test-key-123'), 'Fireworks request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    for (const failAt of ['https://api.fireworks.ai/v1/accounts', 'billing/summary']) {
      const { fetchJson } = rsFetchJson((url) => {
        if (url.includes(failAt) && (failAt !== 'https://api.fireworks.ai/v1/accounts' || url === failAt)) throw err;
        return fireworksRespond()(url);
      });
      const res = await fireworksMod.scrapeFireworks({ fetchJson, env: fireworksEnv, nowMs: () => rsNowMs, cache: new Map() });
      assert.equal(res.length, 1);
      assert.equal(res[0].model_id, 'fireworks-spend');
      assert.equal(res[0].unavailable_reason, reason);
      assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
      assert.deepEqual(reconcileCardWindows(card, res), res);
      rsFinalize(card, res);
    }
  }
});

test('fireworks: results are memoized for 5 minutes, per key and slug', async () => {
  const cache: ttlCacheMod.TtlCache<scraperBase.RawBucket[]> = new Map();
  let now = rsNowMs;
  const { calls, fetchJson } = rsFetchJson(fireworksRespond());
  const run = (env: NodeJS.ProcessEnv = fireworksEnv) => fireworksMod.scrapeFireworks({ fetchJson, env, nowMs: () => now, cache });
  await run();
  assert.equal(calls.length, 2);
  now += 299_000;
  await run();
  assert.equal(calls.length, 2, 'inside the TTL: no refetch');
  await run({ ...fireworksEnv, FIREWORKS_ACCOUNT_SLUG: 'acme' } as NodeJS.ProcessEnv);
  assert.equal(calls.length, 3, 'a slug override is a different cache entry');
  now += 2_000;
  await run();
  assert.equal(calls.length, 5, 'after the TTL both calls repeat');
});

test('fireworks: numbered keys read per-account slugs, and no key makes zero fetches', async () => {
  const env = {
    FIREWORKS_API_KEY: 'test-key-1111',
    FIREWORKS_ACCOUNT_SLUG: 'acme',
    FIREWORKS_API_KEY_2: 'test-key-2222',
    FIREWORKS_API_KEY_LABEL_2: 'other',
    FIREWORKS_ACCOUNT_SLUG_2: 'other-co',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await fireworksRun(fireworksRespond(), env);
  assert.deepEqual(
    calls.map((c) => c.url.split('/billing')[0]),
    ['https://api.fireworks.ai/v1/accounts/acme', 'https://api.fireworks.ai/v1/accounts/other-co'],
  );
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['fireworks-spend', 'key ····1111'],
      ['fireworks-spend-2', 'other'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('fireworks'), res);

  const none = await fireworksRun(fireworksRespond(), {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res[0].model_id, 'fireworks-spend');
  assert.equal(none.res[0].unavailable_reason, 'set FIREWORKS_API_KEY (app.fireworks.ai → API Keys)');
});

// -----------------------------------------------------------------------------
// huggingface: month-to-date billable Inference Providers spend as an INFO row
// -----------------------------------------------------------------------------
import * as huggingFaceMod from '../src/scraper/providers/huggingface.js';

// 2025-12-01T00:00:00Z = 1764547200 ; rsNowMs / 1000 = 1765000000
const hfUrl = 'https://huggingface.co/api/settings/billing/usage-v2?startDate=1764547200&endDate=1765000000';
const hfEnv = { HF_TOKEN: 'test-key-123' } as NodeJS.ProcessEnv;

function hfBody(inference: unknown): unknown {
  return { usage: { inferenceProviders: inference } };
}
const hfHealthy = hfBody({
  usedNanoUsd: 3_500_000_000,
  includedNanoUsd: 2_000_000_000,
  limitNanoUsd: 10_000_000_000,
  numRequests: 42,
});

async function hfRun(body: unknown, env: NodeJS.ProcessEnv = hfEnv) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await huggingFaceMod.scrapeHuggingFace({ fetchJson, env, nowMs: () => rsNowMs, cache: new Map() });
  return { calls, res };
}

test('huggingface: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('huggingface');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'huggingface',
      label: 'Hugging Face',
      company: 'Hugging Face',
      url: 'https://huggingface.co/settings/billing',
      website: 'https://huggingface.co',
      palette: 'emerald',
      order: 370,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['huggingface', 'hf', 'hugging face inference']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'huggingface-spend', label: 'Inference spend', kind: 'other', tier: 'metered', display: 'note', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('HF_TOKEN'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(huggingFaceMod), ['scrapeHuggingFace']);
  const asScraper: scraperBase.ProviderScraper = huggingFaceMod.scrapeHuggingFace;
  assert.equal(SCRAPERS['huggingface'], asScraper);
});

test('huggingface: billable is max(0, used - included) in nano-USD, as a non-routing INFO row', async () => {
  const card = rsCard('huggingface');
  const { calls, res } = await hfRun(hfHealthy);

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, hfUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'huggingface-spend');
  assert.equal(row.info_only, true);
  assert.equal(row.capacity.balance_count, 1.5);
  assert.equal(row.capacity.balance_unit_label, 'USD billable this month');
  assert.equal(row.capacity.backup_enabled, undefined);
  assert.equal(
    row.notes,
    'Inference Providers: $3.50 gross, $2.00 included, spending limit $10.00; prepaid wallet not readable with a token',
  );
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(bucketStatus(fin[0]), 'info');
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  assert.equal(usableBackup(fin[0]), false);
  assert.equal(accountHasHeadroom(card, fin), accountHasHeadroom(card, []));

  const covered = await hfRun(hfBody({ usedNanoUsd: 500_000_000, includedNanoUsd: 2_000_000_000 }));
  assert.equal(covered.res[0].capacity.balance_count, 0, 'usage inside the included amount bills $0');
  assert.ok(!(covered.res[0].notes ?? '').includes('spending limit'));
});

test('huggingface: missing or malformed amounts become UNAVAILABLE, never a $0 guess', async () => {
  const card = rsCard('huggingface');
  const bad: unknown[] = [
    hfBody({ usedNanoUsd: 'abc', includedNanoUsd: 0 }),
    hfBody({ usedNanoUsd: '', includedNanoUsd: 0 }),
    hfBody({ usedNanoUsd: -1, includedNanoUsd: 0 }),
    hfBody({ usedNanoUsd: 5 }),
    hfBody({ includedNanoUsd: 5 }),
    hfBody(null),
    { usage: {} },
    { usage: null },
    null,
    [],
  ];
  for (const body of bad) {
    const { res } = await hfRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'huggingface-spend');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, 'Hugging Face billing response missing inferenceProviders usage (shape changed)');
    assert.equal(res[0].capacity.balance_count, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('huggingface: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('huggingface');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Hugging Face key rejected (HTTP 401)'],
    [rsHttpError(403), 'Hugging Face token lacks billing access (HTTP 403) — use a classic read token or enable Billing read'],
    [rsHttpError(429, 8), 'Hugging Face rate limited (HTTP 429) — retry in 8s'],
    [rsHttpError(302), 'Hugging Face redirect not followed (HTTP 302)'],
    [rsHttpError(500), 'Hugging Face request failed (HTTP 500)'],
    [new Error('invalid JSON test-key-123'), 'Hugging Face request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await huggingFaceMod.scrapeHuggingFace({ fetchJson, env: hfEnv, nowMs: () => rsNowMs, cache: new Map() });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'huggingface-spend');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('huggingface: results are memoized per token and month, and the month rolls the key', async () => {
  const cache: ttlCacheMod.TtlCache<scraperBase.RawBucket[]> = new Map();
  let now = rsNowMs;
  const { calls, fetchJson } = rsFetchJson(() => hfHealthy);
  const run = () => huggingFaceMod.scrapeHuggingFace({ fetchJson, env: hfEnv, nowMs: () => now, cache });
  await run();
  now += 299_000;
  await run();
  assert.equal(calls.length, 1, 'inside the 5 minute TTL: no refetch');
  now += 2_000;
  await run();
  assert.equal(calls.length, 2, 'after the TTL: one refetch');
  now = Date.UTC(2026, 0, 1, 0, 0, 5);
  await run();
  assert.equal(calls.length, 3);
  assert.ok(calls[2].url.includes(`startDate=${Date.UTC(2026, 0, 1) / 1000}&`));
});

test('huggingface: numbered tokens suffix ids, and no token makes zero fetches', async () => {
  const env = {
    HF_TOKEN: 'test-key-1111',
    HF_TOKEN_LABEL: 'me',
    HF_TOKEN_2: 'test-key-2222',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await hfRun(hfHealthy, env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['huggingface-spend', 'me'],
      ['huggingface-spend-2', 'key ····2222'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('huggingface'), res);

  const none = await hfRun(hfHealthy, {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res[0].model_id, 'huggingface-spend');
  assert.equal(
    none.res[0].unavailable_reason,
    'set HF_TOKEN (huggingface.co/settings/tokens; a fine-grained token needs Billing read)',
  );
});

// -----------------------------------------------------------------------------
// scraperless audit: the 20 cards that intentionally keep no scraper
// -----------------------------------------------------------------------------
test('scraperless audit: 20 audited cards stay unregistered and SCRAPERS has exactly 27 keys', () => {
  const scraperless = [
    'azure-openai', 'baidu', 'bedrock', 'cerebras', 'chutes', 'cohere', 'google', 'groq', 'hunyuan', 'lambda',
    'lmstudio', 'mistral', 'nebius', 'ollama', 'replicate', 'requesty', 'sambanova', 'siliconflow', 'vertex', 'volcengine',
  ];
  const scrapers = ['novita', 'hyperbolic', 'vercel-ai', 'opencode-zen', 'together', 'fireworks', 'huggingface'];
  assert.equal(scraperless.length, 20);
  assert.equal(Object.keys(SCRAPERS).length, 27);
  for (const id of scraperless) {
    assert.equal(id in SCRAPERS, false, `${id} must stay scraperless`);
    const card = rsCard(id);
    assert.equal(card.shown, false, `${id} ships hidden`);
    assert.deepEqual(card.windows, [], `${id} declares no windows`);
  }
  for (const id of scrapers) {
    assert.equal(typeof SCRAPERS[id], 'function', `${id} must be registered`);
    assert.equal(rsCard(id).shown, false, `${id} ships hidden`);
  }
  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.equal(SCRAPERS['ollama'], undefined);
  assert.equal(scraperless.filter((id) => scrapers.includes(id)).length, 0);
});

// -----------------------------------------------------------------------------
// expiring: "Use it or lose it" sort (least window clock left, >= MIN_FREE_PCT free)
// -----------------------------------------------------------------------------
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

test('expiring: gated account 5h bar (999) is exhausted via real pipeline', () => {
  const card = rsCard('anthropic');
  const mk = (id: string, label: string, used: number, reset: number, hours: number) =>
    enrichBucket(
      scraperBase.planWindowBucket({
        provider: 'anthropic',
        model_id: id,
        display_name: 'Claude',
        window_label: label,
        tier_type: 'periodic_fixed',
        used_pct: used,
        reset_in_seconds: reset,
        limit_window_hours: hours,
      }),
    );
  // Weekly spent blocks the 5h bar (nearly out of clock, 20% used) -> stamped 999.
  const gated = gateBlockedPlanWindows(
    [mk('claude-5h', '5h', 20, 600, 5), mk('claude-weekly', 'Weekly', 100, 100000, 168)],
    rsSpecFor(card),
  );
  const open = gateBlockedPlanWindows([mk('claude-5h', '5h', 70, 14000, 5)], rsSpecFor(card));
  assert.equal(gated.find((b) => b.model_id === 'claude-5h')!.routing_priority, PRIORITY.EXHAUSTED);
  const toWin = (b: (typeof gated)[number]) => ({
    hours: b.capacity.limit_window_hours ?? null,
    usedPct: b.capacity.used_pct,
    resetInSeconds: b.capacity.reset_in_seconds,
    routingPriority: b.routing_priority,
  });
  const g = expiringMod.rankExpiring(gated.map(toWin));
  const o = expiringMod.rankExpiring(open.map(toWin));
  assert.equal(g.tier, 'exhausted');
  assert.equal(o.tier, 'plan');
  assert.ok(expiringMod.compareExpiring(o, g) < 0);
});

const expState = () => {
  const mk = (provider: string, id: string, used: number, reset: number, hours: number) =>
    enrichBucket(
      scraperBase.planWindowBucket({
        provider,
        model_id: id,
        display_name: provider,
        window_label: `${hours}h`,
        tier_type: 'periodic_fixed',
        used_pct: used,
        reset_in_seconds: reset,
        limit_window_hours: hours,
      }),
    );
  // anthropic: weekly 90% used w/ 11.3h left (clock ~93% gone) + 5h bar.
  // moonshot: monthly 31.7% used w/ most of the month left, young 5h bar.
  return {
    buckets: [
      mk('anthropic', 'claude-5h', 12, Math.round(4.82 * H), 5),
      mk('anthropic', 'claude-weekly', 90, Math.round(11.32 * H), 168),
      mk('moonshot', 'kimi-5h', 1.9, Math.round(4.35 * H), 5),
      mk('moonshot', 'kimi-weekly', 26.9, Math.round(18.35 * H), 168),
      mk('moonshot', 'kimi-monthly', 31.7, Math.round(27.77 * 24 * H), 720),
      mk('openai', 'chatgpt-weekly', 10, 300000, 168),
    ],
  };
};

test('expiring: normalizeProviders/listState order by window clock, differ from underutilized, no new keys', () => {
  const state = expState();
  const ids = (s: 'underutilized' | 'expiring') =>
    finalReviewAgentMod.normalizeProviders(state, s).map((p) => p.provider);
  const exp = ids('expiring');
  const under = ids('underutilized');
  assert.deepEqual(exp.slice(0, 3), ['anthropic', 'moonshot', 'openai']);
  assert.equal(under[0], 'openai');
  const list = finalReviewAgentMod.listState(state, { sort: 'expiring' });
  assert.deepEqual(list.providers.slice(0, 3).map((p) => p.provider), ['anthropic', 'moonshot', 'openai']);
  assert.deepEqual(
    Object.keys(finalReviewAgentMod.normalizeProviders(state, 'expiring')[0]),
    Object.keys(finalReviewAgentMod.normalizeProviders(state, 'default')[0]),
  );
});

test('expiring: queryState accepts sort expiring', () => {
  const res = finalReviewAgentMod.queryState(expState(), 'claude', { sort: 'expiring' });
  assert.equal(res.ok, true);
  assert.ok(res.providers.every((p) => p.provider === 'anthropic'));
  assert.ok(res.providers.length >= 1);
});

type TrackerIngestBridge = {
  ingestLine: (
    file: string,
    source: unknown,
    o: Record<string, unknown>,
    state: { model: string },
    cutoff: number,
    now: number,
  ) => void;
  filterEvents: (keep: (e: { file: string; msgId?: string }) => boolean) => void;
};

function claudeLine(msgId: string, ts: string, uuid: string, out = 100) {
  return {
    type: 'assistant',
    uuid,
    timestamp: ts,
    message: {
      id: msgId,
      model: 'claude-opus-5-6',
      usage: {
        input_tokens: 10,
        output_tokens: out,
        cache_read_input_tokens: 500,
        cache_creation_input_tokens: 50,
      },
    },
  };
}

test('local-usage: Claude content-block lines sharing message.id count once in usage and pulse', () => {
  const tracker = new UsageTracker();
  const bridge = tracker as unknown as TrackerIngestBridge;
  const src = { name: 'claude', hint: 'anthropic', parse: parseClaudeRecord };
  const now = Date.parse('2026-12-24T20:00:00Z');
  const cutoff = now - 26 * 3600 * 1000;
  const state = { model: '' };
  const ts = '2026-12-24T19:59:00.000Z';

  bridge.ingestLine('/p/a.jsonl', src, claudeLine('msg_1', ts, 'u1'), state, cutoff, now);
  bridge.ingestLine('/p/a.jsonl', src, claudeLine('msg_1', ts, 'u2'), state, cutoff, now);
  bridge.ingestLine('/p/a.jsonl', src, claudeLine('msg_2', ts, 'u3'), state, cutoff, now);

  const events = tracker.usageEvents(now);
  assert.equal(events.length, 2);
  const expectedTotal = 10 + 100 + 500 + 50;
  assert.equal(events.reduce((s, e) => s + e.input + e.output + e.cacheRead + e.cacheWrite, 0), 2 * expectedTotal);

  const pulse = tracker.snapshot(now);
  const anthropic = pulse.providers.find((p) => p.provider === 'anthropic');
  assert.ok(anthropic);
  const model = anthropic.models.find((m) => m.model === 'claude-opus-5-6');
  assert.ok(model);
  const modelTotal = [...model.cached, ...model.output, ...model.uncached].reduce((a, b) => a + b, 0);
  assert.equal(modelTotal, 2 * expectedTotal);
});

test('local-usage: Claude message.id dedupe survives separate batches and clears on file drop', () => {
  const tracker = new UsageTracker();
  const bridge = tracker as unknown as TrackerIngestBridge;
  const src = { name: 'claude', hint: 'anthropic', parse: parseClaudeRecord };
  const now = Date.parse('2026-12-24T20:00:00Z');
  const cutoff = now - 26 * 3600 * 1000;
  const ts = '2026-12-24T19:59:30.000Z';

  bridge.ingestLine('/p/a.jsonl', src, claudeLine('msg_a', ts, 'u1'), { model: '' }, cutoff, now);
  bridge.ingestLine('/p/a.jsonl', src, claudeLine('msg_a', ts, 'u2'), { model: '' }, cutoff, now);
  bridge.ingestLine('/p/b.jsonl', src, claudeLine('msg_b', ts, 'u3'), { model: '' }, cutoff, now);
  assert.equal(tracker.usageEvents(now).length, 2);

  bridge.filterEvents((e) => e.file !== '/p/a.jsonl');
  assert.equal(tracker.usageEvents(now).length, 1);

  bridge.ingestLine('/p/a.jsonl', src, claudeLine('msg_a', ts, 'u4'), { model: '' }, cutoff, now);
  bridge.ingestLine('/p/b.jsonl', src, claudeLine('msg_b', ts, 'u5'), { model: '' }, cutoff, now);
  assert.equal(tracker.usageEvents(now).length, 2);
});

test('pulse: per-account Antigravity events build separate provider+account series and views', () => {
  const now = Date.parse('2026-12-24T20:00:00Z');
  const mk = (account: string | undefined, model: string, uncached: number) => ({
    ts: now - 60_000,
    provider: 'gemini',
    ...(account ? { account } : {}),
    model,
    cached: 0,
    output: 0,
    uncached,
  });
  const pulse = buildUsagePulse([
    mk('philround65535@gmail.com', 'gemini-4-hydrogen-high', 100),
    mk('dan.duncalf@gmail.com', 'gemini-3-pro', 50),
    mk(undefined, 'gemini-unscoped', 7),
  ], now);

  const entries = pulse.providers.filter((p) => p.provider === 'gemini');
  assert.equal(entries.length, 3);
  const byAcct = new Map(entries.map((p) => [p.account ?? '', p]));
  assert.equal(byAcct.get('philround65535@gmail.com')?.models[0]?.uncached.reduce((a, b) => a + b, 0), 100);
  assert.equal(byAcct.get('dan.duncalf@gmail.com')?.models[0]?.uncached.reduce((a, b) => a + b, 0), 50);
  assert.equal(byAcct.get('')?.models[0]?.uncached.reduce((a, b) => a + b, 0), 7);

  const philView = byAcct.get('philround65535@gmail.com')?.views?.[0];
  assert.ok(philView);
  assert.equal(philView.models[0]?.model, 'gemini-4-hydrogen-high');

  assert.notEqual(
    pulseKeyOf({ provider: 'gemini', account: 'dan.duncalf@gmail.com' }),
    pulseKeyOf({ provider: 'gemini' }),
  );
  assert.equal(pulseKeyOf({ provider: 'anthropic' }), 'anthropic');
});

test('agy logs: collectAgyConversationAccounts maps conversations to the active auth email', () => {
  const text = [
    'I1224 08:00:00.000000     1 server.go:1] Streaming conversation 11111111-1111-1111-1111-111111111111',
    'I1224 09:06:20.743684     265 server_oauth.go:390] applyAuthResult: email=philround65535@gmail.com, authMethod=consumer, quotaProject=',
    'I1224 09:06:47.007856    1368 server.go:1629] Created conversation 22922dae-2672-47c4-8f7a-4aa79ee36f34 (backend=BACKEND_TYPE_UNSPECIFIED)',
    'I1224 10:00:00.000000     265 server_oauth.go:390] applyAuthResult: email=dan.duncalf@gmail.com, authMethod=consumer, quotaProject=',
    'I1224 10:05:00.000000    1368 server.go:4456] GetConversationDetail: found conversation 33333333-3333-3333-3333-333333333333 (active=true)',
    'I1224 10:06:00.000000    1368 server.go:2344] Starting conversation update stream for 33333333-3333-3333-3333-333333333333',
  ].join('\n');
  const map = collectAgyConversationAccounts(text, 2026, new Map());
  assert.equal(map.get('22922dae-2672-47c4-8f7a-4aa79ee36f34')?.email, 'philround65535@gmail.com');
  assert.equal(map.get('33333333-3333-3333-3333-333333333333')?.email, 'dan.duncalf@gmail.com');
  assert.equal(map.has('11111111-1111-1111-1111-111111111111'), false);
  assert.equal(map.size, 2);
  const expectedTs = new Date(2026, 11, 24, 9, 6, 47, 7).getTime();
  assert.equal(map.get('22922dae-2672-47c4-8f7a-4aa79ee36f34')?.ts, expectedTs);
});

test('UsageTracker: agy events carry account into snapshot per account', () => {
  const tracker = new UsageTracker();
  (tracker as unknown as { agyAccountFor: (file: string) => string | undefined }).agyAccountFor =
    (file) => (file.includes('conv-phil') ? 'philround65535@gmail.com' : file.includes('conv-dan') ? 'dan.duncalf@gmail.com' : undefined);
  const bridge = tracker as unknown as TrackerIngestBridge;
  const agySrc = { name: 'agy', hint: 'gemini', providerOverride: 'gemini', parse: parseAgyRecord };
  const now = Date.parse('2026-12-24T20:00:00Z');
  const cutoff = now - 26 * 3600_000;
  const rec = (inTok: number, outTok: number) => ({
    type: 'PLANNER_RESPONSE',
    created_at: '2026-12-24T19:58:00.000Z',
    input_tokens: inTok,
    cache_read_tokens: 0,
    output_tokens: outTok,
  });
  bridge.ingestLine('/fake/.gemini/antigravity-cli/brain/conv-phil/.system_generated/logs/transcript.jsonl', agySrc, rec(100, 20), { model: 'gemini-4-hydrogen-high' }, cutoff, now);
  bridge.ingestLine('/fake/.gemini/antigravity-cli/brain/conv-dan/.system_generated/logs/transcript.jsonl', agySrc, rec(50, 10), { model: 'gemini-3-pro' }, cutoff, now);

  const snap = tracker.snapshot(now);
  const gem = snap.providers.filter((p) => p.provider === 'gemini');
  assert.equal(gem.length, 2);
  const phil = gem.find((p) => p.account === 'philround65535@gmail.com');
  const dan = gem.find((p) => p.account === 'dan.duncalf@gmail.com');
  assert.ok(phil && dan);
  assert.equal(phil.models[0]?.model, 'gemini-4-hydrogen-high');
  assert.equal(dan.models[0]?.model, 'gemini-3-pro');
});


// -----------------------------------------------------------------------------
// Claude cache freshness, forced manual refresh, and reading-age indicators
// -----------------------------------------------------------------------------
import {
  scrapeClaudeWithMeta,
  type ClaudeUsageCache,
  type ClaudeUsageResponse,
} from '../src/scraper/providers/claude.js';
import { scrapeCardNow } from '../src/scraper/collect.js';
import {
  formatDataAge,
  formatRefreshCacheNotice,
  readingFreshness,
} from '../src/lib/freshness.js';

function claudeTestUsage(fiveHourPct: number): ClaudeUsageResponse {
  return {
    five_hour: {
      utilization: fiveHourPct,
      resets_at: '2027-01-01T08:00:00.000Z',
    },
    seven_day: {
      utilization: 68,
      resets_at: '2026-12-30T18:00:00.000Z',
    },
    extra_usage: { is_enabled: false, user_disabled: true },
  };
}

function claudeTestCard(): LoadedCard {
  const raw = JSON.parse(
    cursorFs.readFileSync(new URL('../config/cards/anthropic.json', import.meta.url), 'utf8'),
  ) as unknown;
  return { ...(raw as object), source: 'shipped', source_path: 'test' } as LoadedCard;
}

test('claude cache: serves readings younger than 5 min from cache without fetching', async () => {
  const fetchedMs = Date.parse('2026-12-25T07:20:00.000Z');
  const nowMs = fetchedMs + 60_000;
  const cache: ClaudeUsageCache = {
    fetched_at: new Date(fetchedMs).toISOString(),
    source: 'OAuth (Claude Code token)',
    usage: claudeTestUsage(81),
  };
  let fetchCalls = 0;
  const res = await scrapeClaudeWithMeta({
    deps: {
      nowMs: () => nowMs,
      readCache: () => cache,
      readOrgUuid: () => null,
      writeCache: () => {},
      getOauthToken: async () => 'test-token',
      fetchOauthUsage: async () => {
        fetchCalls += 1;
        return claudeTestUsage(90);
      },
    },
  });
  assert.equal(fetchCalls, 0);
  assert.equal(res.cached, true);
  assert.equal(res.cacheReason, 'min_interval');
  assert.equal(res.fetchedAt, cache.fetched_at);
  assert.equal(res.buckets.find((b) => b.model_id === 'claude-5h')?.capacity.used_pct, 81);
});

test('claude force refresh: bypasses the 5-minute cache and persists live usage', async () => {
  const fetchedMs = Date.parse('2026-12-25T07:20:00.000Z');
  const nowMs = fetchedMs + 60_000;
  const cache: ClaudeUsageCache = {
    fetched_at: new Date(fetchedMs).toISOString(),
    source: 'OAuth (Claude Code token)',
    usage: claudeTestUsage(81),
  };
  let fetchCalls = 0;
  let written: ClaudeUsageCache | null = null;
  const res = await scrapeClaudeWithMeta({
    force: true,
    deps: {
      nowMs: () => nowMs,
      readCache: () => cache,
      readOrgUuid: () => null,
      writeCache: (c) => {
        written = c;
      },
      getOauthToken: async () => 'test-token',
      fetchOauthUsage: async () => {
        fetchCalls += 1;
        return claudeTestUsage(90);
      },
    },
  });
  assert.equal(fetchCalls, 1);
  assert.equal(res.cached, false);
  assert.equal(res.cacheReason, undefined);
  assert.equal(res.fetchedAt, new Date(nowMs).toISOString());
  assert.equal(res.buckets.find((b) => b.model_id === 'claude-5h')?.capacity.used_pct, 90);
  assert.equal((written as ClaudeUsageCache | null)?.usage?.five_hour?.utilization, 90);
});

test('claude force refresh: still honors an active retry_at backoff and flags cached result', async () => {
  const fetchedMs = Date.parse('2026-12-25T07:20:00.000Z');
  const nowMs = fetchedMs + 30_000;
  const retryAt = new Date(nowMs + 120_000).toISOString();
  const cache: ClaudeUsageCache = {
    fetched_at: new Date(fetchedMs).toISOString(),
    source: 'OAuth (Claude Code token)',
    usage: claudeTestUsage(81),
    retry_at: retryAt,
  };
  let fetchCalls = 0;
  const res = await scrapeClaudeWithMeta({
    force: true,
    deps: {
      nowMs: () => nowMs,
      readCache: () => cache,
      readOrgUuid: () => null,
      writeCache: () => {},
      getOauthToken: async () => 'test-token',
      fetchOauthUsage: async () => {
        fetchCalls += 1;
        return claudeTestUsage(90);
      },
    },
  });
  assert.equal(fetchCalls, 0);
  assert.equal(res.cached, true);
  assert.equal(res.cacheReason, 'backoff');
  assert.equal(res.retryAt, retryAt);
  assert.equal(res.buckets.find((b) => b.model_id === 'claude-5h')?.capacity.used_pct, 81);
});

test('claude force refresh: a 429 fallback to cached data reports cached with retryAt', async () => {
  const fetchedMs = Date.parse('2026-12-25T07:20:00.000Z');
  const nowMs = fetchedMs + 60_000;
  const cache: ClaudeUsageCache = {
    fetched_at: new Date(fetchedMs).toISOString(),
    source: 'OAuth (Claude Code token)',
    usage: claudeTestUsage(81),
  };
  let fetchCalls = 0;
  const origWarn = console.warn;
  console.warn = () => {};
  let res: Awaited<ReturnType<typeof scrapeClaudeWithMeta>>;
  try {
    res = await scrapeClaudeWithMeta({
      force: true,
      deps: {
        nowMs: () => nowMs,
        readCache: () => cache,
        readOrgUuid: () => null,
        writeCache: () => {},
        getOauthToken: async () => 'test-token',
        fetchOauthUsage: async () => {
          fetchCalls += 1;
          throw Object.assign(new Error('rate limited'), { status: 429 });
        },
      },
    });
  } finally {
    console.warn = origWarn;
  }
  assert.equal(fetchCalls, 1);
  assert.equal(res.cached, true);
  assert.equal(res.cacheReason, 'fetch_failed');
  assert.equal(res.retryAt, new Date(nowMs + 10 * 60_000).toISOString());
  assert.equal(res.buckets.find((b) => b.model_id === 'claude-5h')?.capacity.used_pct, 81);
});

test('scrapeCardNow: passes force to Claude and returns cache metadata with notice', async () => {
  const card = claudeTestCard();
  let seenForce: boolean | undefined;
  const fetchedAt = new Date(Date.now() - 60_000).toISOString();
  const retryAt = new Date(Date.now() + 120_000).toISOString();
  const result = await scrapeCardNow(card, {
    force: true,
    claudeScrape: async (opts) => {
      seenForce = opts?.force;
      return {
        buckets: [
          {
            model_id: 'claude-5h',
            provider: 'anthropic',
            display_name: 'Claude · 5-hour session',
            window_label: '5h session',
            tier_type: 'rolling_window',
            capacity: { used_pct: 81, reset_in_seconds: 3600 },
            limit_window_hours: 5,
            last_updated: fetchedAt,
            notes: `cached ${fetchedAt}`,
          } as Parameters<typeof enrichBucket>[0],
        ],
        cached: true,
        cacheReason: 'backoff',
        fetchedAt,
        retryAt,
      };
    },
  });
  assert.equal(seenForce, true);
  assert.ok(result.buckets.length >= 1);
  assert.equal(result.meta.cached, true);
  assert.equal(result.meta.retryAt, retryAt);
  assert.ok(result.meta.message?.includes('Served from cache'));
});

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
test('gemini (Antigravity): summaryBuckets emits 5h/weekly Claude rows and reset_unknown when resetTime omitted', () => {
  const nowMs = Date.parse('2026-12-25T20:00:00.000Z');
  const summary = {
    groups: [
      {
        displayName: 'Claude and GPT models',
        description: 'Models within this group: Claude Opus, Claude Sonnet, GPT-OSS',
        buckets: [
          { bucketId: '3p-weekly', displayName: 'Weekly Limit Remaining', window: 'weekly', remainingFraction: 1 },
          { bucketId: '3p-5h', displayName: 'Five Hour Limit Remaining', window: '5h', remainingFraction: 0.75 },
        ],
      },
    ],
  };
  const rows = geminiMod.summaryBuckets({ id: 'dan', email: 'dan@example.com' }, summary, 'Antigravity Starter Quota', nowMs);
  assert.equal(rows.length, 2);
  const wk = rows.find((r) => r.model_id === 'gemini-dan-claude-weekly');
  const fh = rows.find((r) => r.model_id === 'gemini-dan-claude-5h');
  assert.ok(wk && fh);
  assert.equal(fh.window_label, 'Claude · 5h session');
  assert.equal(fh.capacity.limit_window_hours, 5);
  assert.equal(fh.capacity.used_pct, 25);
  assert.equal(fh.capacity.reset_unknown, true);
  assert.equal(fh.capacity.reset_in_seconds, 0);
  assert.equal(fh.capacity.resets_at, undefined);
  assert.equal(wk.window_label, 'Claude · Weekly');
  assert.equal(wk.capacity.limit_window_hours, 168);
  assert.equal(wk.capacity.reset_unknown, true);
  assert.equal(classifyWindow(undefined, fh), 'five_hour');
  assert.equal(classifyWindow(undefined, wk), 'weekly');

  const enriched = enrichBucket(fh);
  assert.equal(enriched.waste_risk, 'NONE');
  assert.equal(enriched.routing_priority, 50);

  const withReset = geminiMod.summaryBuckets(
    { id: 'dan', email: 'dan@example.com' },
    { groups: [{ displayName: 'Claude and GPT models', buckets: [{ bucketId: '3p-weekly', window: 'weekly', remainingFraction: 0.5, resetTime: '2026-12-28T20:00:00.000Z' }] }] },
    'Antigravity Starter Quota',
    nowMs,
  );
  assert.equal(withReset[0].capacity.resets_at, '2026-12-28T20:00:00.000Z');
  assert.equal(withReset[0].capacity.reset_unknown, undefined);
});

test('gemini (Antigravity): mergeAccountRows adds missing Claude pools to Starter per-model weekly without duplicates', () => {
  const nowMs = Date.parse('2026-12-25T20:00:00.000Z');
  const perModel = geminiMod.poolBuckets(
    { id: 'dan', email: 'dan@example.com' },
    { buckets: [{ modelId: 'gemini-3-flash', remainingFraction: 1, resetTime: '2027-01-01T20:00:00Z' }] },
    'Antigravity Starter Quota',
    'free-tier',
    nowMs,
  );
  const summaryRows = geminiMod.summaryBuckets(
    { id: 'dan', email: 'dan@example.com' },
    {
      groups: [
        { displayName: 'Gemini Models', buckets: [{ bucketId: 'gemini-weekly', window: 'weekly', remainingFraction: 1, resetTime: '2027-01-01T20:00:00Z' }] },
        { displayName: 'Claude and GPT models', buckets: [
          { bucketId: '3p-weekly', window: 'weekly', remainingFraction: 1 },
          { bucketId: '3p-5h', window: '5h', remainingFraction: 1 },
        ] },
      ],
    },
    'Antigravity Starter Quota',
    nowMs,
  );
  const merged = geminiMod.mergeAccountRows(perModel, summaryRows);
  assert.equal(merged.length, 3);
  assert.deepEqual(new Set(merged.map((r) => r.window_label)), new Set(['Gemini · Weekly', 'Claude · Weekly', 'Claude · 5h session']));
  assert.ok(merged.some((r) => r.model_id === 'gemini-dan-claude-5h'));
  assert.equal(merged.filter((r) => r.window_label === 'Gemini · Weekly').length, 1);

  // Pro per-model already supplies Claude 5h: summary adds only Claude weekly, never a duplicate 5h.
  const proPerModel = geminiMod.poolBuckets(
    { id: 'phil', email: 'phil@example.com' },
    {
      buckets: [
        { modelId: 'claude-sonnet-5-5-high', remainingFraction: 0.9, resetTime: '2026-12-26T01:00:00Z' },
        { modelId: 'gemini-3-flash', remainingFraction: 0.95, resetTime: '2026-12-26T01:00:00Z' },
      ],
    },
    'Google AI Pro',
    'g1-pro-tier',
    nowMs,
  );
  const proSummary = geminiMod.summaryBuckets(
    { id: 'phil', email: 'phil@example.com' },
    { groups: [{ displayName: 'Claude and GPT models', buckets: [
      { bucketId: '3p-weekly', window: 'weekly', remainingFraction: 0.77 },
      { bucketId: '3p-5h', window: '5h', remainingFraction: 0.1 },
    ] }] },
    'Google AI Pro',
    nowMs,
  );
  const proMerged = geminiMod.mergeAccountRows(proPerModel, proSummary);
  assert.equal(proMerged.length, 3);
  assert.equal(proMerged.filter((r) => r.window_label === 'Claude · 5h session').length, 1);
  assert.equal(proMerged.find((r) => r.window_label === 'Claude · 5h session')?.capacity.used_pct, 10);
  const proWeekly = proMerged.find((r) => r.model_id === 'gemini-phil-claude-weekly');
  assert.ok(proWeekly);
  assert.equal(proWeekly.capacity.used_pct, 23);
  assert.equal(proWeekly.capacity.reset_unknown, true);
});


test('gemini (Antigravity): antigravity accounts send versioned CLI User-Agent (bare antigravity UA gets partial summary)', () => {
  const acct = { id: 'phil', email: 'phil@example.com', home: '', credsPath: '', client: 'antigravity' as const };
  const ua = geminiMod.requestHeaders(acct, 'tok')['User-Agent'];
  assert.match(ua, /^antigravity\/cli\/\d+\.\d+\.\d+/);
  assert.notEqual(ua, 'antigravity');
});

test('gemini (Antigravity): full summary + per-model merge reports Gemini Weekly 77% remaining and Claude Weekly separately', () => {
  const nowMs = Date.parse('2026-12-26T01:30:00.000Z');
  const perModel = geminiMod.poolBuckets(
    { id: 'philround65535', email: 'philround65535@gmail.com' },
    {
      buckets: [
        { modelId: 'claude-sonnet-5-5-high', remainingFraction: 1, resetTime: '2026-12-26T06:30:00Z' },
        { modelId: 'gemini-3-flash', remainingFraction: 1, resetTime: '2026-12-26T06:30:00Z' },
        { modelId: 'tab_flash_lite_preview', remainingFraction: 1 },
      ],
    },
    'Google AI Pro',
    'g1-pro-tier',
    nowMs,
  );
  const summaryRows = geminiMod.summaryBuckets(
    { id: 'philround65535', email: 'philround65535@gmail.com' },
    {
      groups: [
        {
          displayName: 'Gemini Models',
          buckets: [
            { bucketId: 'gemini-weekly', displayName: 'Weekly Limit Remaining', window: 'weekly', remainingFraction: 0.77117854, resetTime: '2026-12-30T00:53:22Z' },
            { bucketId: 'gemini-5h', displayName: 'Five Hour Limit Remaining', window: '5h', remainingFraction: 1, resetTime: '2026-12-26T06:30:00Z' },
          ],
        },
        {
          displayName: 'Claude and GPT models',
          buckets: [
            { bucketId: '3p-weekly', displayName: 'Weekly Limit Remaining', window: 'weekly', remainingFraction: 1 },
            { bucketId: '3p-5h', displayName: 'Five Hour Limit Remaining', window: '5h', remainingFraction: 1 },
          ],
        },
      ],
    },
    'Google AI Pro',
    nowMs,
  );

  const merged = geminiMod.mergeAccountRows(perModel, summaryRows);
  assert.equal(merged.length, 4);
  const gemWeekly = merged.find((r) => r.model_id === 'gemini-philround65535-gemini-weekly');
  assert.ok(gemWeekly);
  assert.equal(gemWeekly.window_label, 'Gemini · Weekly');
  assert.equal(gemWeekly.capacity.used_pct, 22.9);
  assert.equal(gemWeekly.capacity.resets_at, '2026-12-30T00:53:22Z');
  assert.equal(gemWeekly.capacity.reset_unknown, undefined);
  assert.equal(gemWeekly.capacity.reset_in_seconds, 343402);
  assert.equal(classifyWindow(undefined, gemWeekly), 'weekly');

  const claudeWeekly = merged.find((r) => r.model_id === 'gemini-philround65535-claude-weekly');
  assert.ok(claudeWeekly);
  assert.equal(claudeWeekly.capacity.used_pct, 0);
  assert.equal(claudeWeekly.capacity.reset_unknown, true);
  assert.equal(classifyWindow(undefined, claudeWeekly), 'weekly');

  assert.equal(merged.filter((r) => r.window_label === 'Gemini · 5h session').length, 1);
  assert.equal(merged.filter((r) => r.window_label === 'Claude · 5h session').length, 1);
  assert.equal(isSuppressedWindow(undefined, gemWeekly, merged), false);
});


// -----------------------------------------------------------------------------
// Antigravity plan-aware model catalogs + Claude-last ordering
// -----------------------------------------------------------------------------
import { buildProviderModels } from '../src/scraper/usage/build.js';
import type { CatalogResult } from '../src/scraper/usage/catalogs.js';

function agyFamFixture(): Record<string, unknown> {
  return {
    agentModelSorts: [
      {
        displayName: 'Recommended',
        groups: [
          {
            modelIds: [
              'claude-opus-5-5-low',
              'gemini-4-neon-high',
              'gemini-4-neon-medium',
              'claude-sonnet-5-5-high',
              'claude-opus-5-5-disabled',
            ],
          },
        ],
      },
    ],
    models: {
      'claude-opus-5-5-low': { displayName: 'Claude Opus 5.5 (Low)' },
      'gemini-4-neon-high': { displayName: 'Gemini Neon (High)' },
      'gemini-4-neon-medium': { displayName: 'Gemini Neon (Medium)' },
      'claude-sonnet-5-5-high': { displayName: 'Claude Sonnet 5.5 (High)' },
      'claude-opus-5-5-disabled': { displayName: 'Claude Opus 5.5', disabled: true },
      'gemini-4-carbon-disabled': { displayName: 'Gemini Carbon', disabled: true },
      tab_flash_lite_preview: { displayName: 'Tab' },
    },
  };
}

test('gemini (Antigravity): parseAntigravityAvailableModels drops disabled models and lists Claude last', () => {
  const cat = geminiMod.parseAntigravityAvailableModels(agyFamFixture());
  assert.deepEqual(cat.models, [
    'gemini-4-neon-high',
    'gemini-4-neon-medium',
    'claude-opus-5-5-low',
    'claude-sonnet-5-5-high',
  ]);
  assert.equal(cat.labels['gemini-4-neon-high'], 'Gemini Neon (High)');
  assert.equal(cat.labels['claude-opus-5-5-low'], 'Claude Opus 5.5 (Low)');
  assert.ok(!('claude-opus-5-5-disabled' in cat.labels));

  const starter = geminiMod.parseAntigravityAvailableModels({
    agentModelSorts: [{ displayName: 'Recommended', groups: [{ modelIds: ['gemini-helium-high', 'claude-opus-5-5-disabled'] }] }],
    models: {
      'gemini-helium-high': { displayName: 'Gemini Helium (High)' },
      'claude-opus-5-5-disabled': { displayName: 'Claude Opus 5.5', disabled: true },
    },
  });
  assert.deepEqual(starter.models, ['gemini-helium-high']);

  assert.deepEqual(geminiMod.parseAntigravityAvailableModels({}), { models: [], labels: {} });
  assert.deepEqual(geminiMod.parseAntigravityAvailableModels(null), { models: [], labels: {} });
});

test('buildProviderModels: per-account accountCatalogs preserve curated order and scope usage by account', () => {
  const nowMs = Date.now();
  const mkEvent = (account: string, model: string, tokens: number) => ({
    ts: nowMs - 10_000, model, provider: 'gemini', input: tokens, output: 0, cacheRead: 0, cacheWrite: 0, account,
  });
  const local = {
    events: [
      mkEvent('pro@example.com', 'claude-opus-5-5-low', 100),
      mkEvent('pro@example.com', 'gemini-4-neon-high', 200),
      mkEvent('starter@example.com', 'gemini-helium-high', 50),
    ],
    sourcesScanned: [], sourcesMissing: [], sourceLatest: {}, sourceFiles: {},
  };
  const catalogs: Record<string, CatalogResult> = {};
  const pms = buildProviderModels({
    catalogs,
    rollups: [],
    monthly: null,
    local,
    accountCatalogs: [
      { provider: 'gemini', account: 'pro@example.com', catalog: { models: ['gemini-4-neon-high', 'claude-opus-5-5-low'], labels: { 'claude-opus-5-5-low': 'Claude Opus 5.5 (Low)' }, source: 'provider_api' } },
      { provider: 'gemini', account: 'starter@example.com', catalog: { models: ['gemini-helium-high'], source: 'provider_api' } },
    ],
  } as never);
  const gemPms = pms.filter((p) => p.provider === 'gemini');
  assert.equal(gemPms.length, 2);
  const pro = gemPms.find((p) => p.account === 'pro@example.com')!;
  const starter = gemPms.find((p) => p.account === 'starter@example.com')!;
  assert.deepEqual(pro.catalog, ['gemini-4-neon-high', 'claude-opus-5-5-low']);
  assert.equal(pro.catalog_source, 'provider_api');
  assert.equal(pro.catalog_labels?.['claude-opus-5-5-low'], 'Claude Opus 5.5 (Low)');
  assert.deepEqual(pro.usage.map((u) => u.model).sort(), ['claude-opus-5-5-low', 'gemini-4-neon-high']);
  assert.deepEqual(starter.catalog, ['gemini-helium-high']);
  assert.deepEqual(starter.usage.map((u) => u.model), ['gemini-helium-high']);
});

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

test('gemini (Antigravity): normalizeProviders uses per-account plan catalogs and lists Claude rows last', () => {
  const mkB = (model_id: string, window_label: string, hours: number) => ({
    model_id, window_label, display_name: `Antigravity · ${window_label}`, provider: 'gemini', account: 'pro@example.com',
    tier_type: 'rolling_window', capacity: { used_pct: 0, limit_window_hours: hours, reset_in_seconds: hours * 3600 },
    waste_risk: 'LOW', routing_priority: 20,
  });
  const state = {
    buckets: [
      mkB('gemini-pro-claude-5h', 'Claude · 5h session', 5),
      mkB('gemini-pro-gemini-5h', 'Gemini · 5h session', 5),
      mkB('gemini-pro-gemini-weekly', 'Gemini · Weekly', 168),
      mkB('gemini-pro-claude-weekly', 'Claude · Weekly', 168),
      { ...mkB('gemini-starter-gemini-weekly', 'Gemini · Weekly', 168), account: 'starter@example.com' },
    ],
    provider_models: [
      { provider: 'gemini', account: 'pro@example.com', catalog: ['gemini-4-neon-high', 'claude-opus-5-5-high'], catalog_labels: {}, catalog_source: 'provider_api', usage: [], usage_source: 'local' },
      { provider: 'gemini', account: 'starter@example.com', catalog: ['gemini-helium-high'], catalog_labels: {}, catalog_source: 'provider_api', usage: [], usage_source: 'local' },
    ],
  };
  const list = finalReviewAgentMod.normalizeProviders(state as never);
  const pro = list.find((p) => p.provider === 'gemini' && p.account === 'pro@example.com')!;
  const starter = list.find((p) => p.provider === 'gemini' && p.account === 'starter@example.com')!;
  assert.deepEqual(pro.catalog, ['gemini-4-neon-high', 'claude-opus-5-5-high']);
  assert.deepEqual(starter.catalog, ['gemini-helium-high']);
  assert.equal(starter.catalog_size, 1);
  assert.equal(pro.five_hour?.label, 'Gemini · 5h session');
  assert.deepEqual(pro.windows.map((w) => w.label), ['Claude · 5h session', 'Claude · Weekly']);

  const q = finalReviewAgentMod.queryState(state as never, 'claude-opus-5-5-high');
  assert.equal(q.matched_by, 'model');
  assert.ok(q.providers.every((p) => p.account !== 'starter@example.com'));
  assert.ok(q.providers.some((p) => p.account === 'pro@example.com'));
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
