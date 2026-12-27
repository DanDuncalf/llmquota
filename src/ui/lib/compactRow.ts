// =============================================================================
// Compact list row — which numbers one dashboard row shows
// =============================================================================
// A row has room for two values: the 5h session and the longer cap beside it
// (weekly, else monthly, else daily), or — for a card without plan windows —
// its metered headline (balance > credits > spend). Cards whose windows are
// all pools of the same length (Antigravity's weeklies) show their first two.
// The native clients mirror these rules (rust/egui/src/compact.rs,
// cpp/src/core/compact.cpp); keep the three in step.
// =============================================================================

import type { NormalizedQuotaBucket } from '../../types/quota.js';
import {
  classifyWindow,
  isPlanRow,
  orderBuckets,
  visibleRows,
  windowHours,
} from '../../lib/windows.js';
import type { WindowKind } from '../../lib/windows.js';
import { summarizeMetered } from '../../lib/metered.js';
import { formatCredits, formatUsd } from '../../lib/format.js';
import { formatResetLabel } from '../../lib/time.js';
import { displayOf, labelOf } from './specs.js';
import type { CardLike } from './specs.js';

export type RowTone = 'normal' | 'warn' | 'danger' | 'money' | 'muted';

export interface RowValue {
  /** Short window tag shown before the number ("5h", "wk", "mo"). */
  tag: string;
  text: string;
  tone: RowTone;
  /** Hover text: the full window label, exact use and reset. */
  title: string;
}

export interface RowSummary {
  values: RowValue[];
  /** Every window unavailable (or none reported): the row says so and sinks. */
  unavailable: boolean;
}

const KIND_TAG: Partial<Record<WindowKind, string>> = {
  five_hour: '5h',
  weekly: 'wk',
  monthly: 'mo',
  daily: 'day',
};

/** Used-% color: amber from 70%, red from 90% (a spent window is red too). */
export function usedTone(usedPct: number): RowTone {
  if (usedPct >= 90) return 'danger';
  if (usedPct >= 70) return 'warn';
  return 'normal';
}

function tagOf(spec: CardLike, b: NormalizedQuotaBucket): string {
  const kind = classifyWindow(spec, b);
  const tag = KIND_TAG[kind];
  if (tag) return tag;
  const hours = windowHours(spec, b);
  if (hours) return hours % 24 === 0 ? `${hours / 24}d` : `${hours}h`;
  return labelOf(spec, b).split(/\s+/)[0]?.slice(0, 4).toLowerCase() ?? '';
}

function percentValue(spec: CardLike, b: NormalizedQuotaBucket): RowValue {
  const used = b.capacity.used_pct;
  return {
    tag: tagOf(spec, b),
    text: `${Math.round(used)}%`,
    tone: usedTone(used),
    title: `${labelOf(spec, b)}: ${used.toFixed(1)}% used · resets ${formatResetLabel(b.capacity)}`,
  };
}

/** The two plan windows a row shows, in card order. */
function pickPlanWindows(spec: CardLike, plan: NormalizedQuotaBucket[]): NormalizedQuotaBucket[] {
  const kinds = new Map(plan.map((b) => [b, classifyWindow(spec, b)] as const));
  const five = plan.find((b) => kinds.get(b) === 'five_hour');
  if (!five) return plan.slice(0, 2);
  const long =
    plan.find((b) => kinds.get(b) === 'weekly') ??
    plan.find((b) => kinds.get(b) === 'monthly') ??
    plan.find((b) => kinds.get(b) === 'daily') ??
    plan.find((b) => b !== five);
  return long ? [five, long] : [five];
}

/** The first word where two labels differ, each cut to 5 characters. */
export function distinctWords(a: string, b: string): [string, string] {
  const wa = a.split(/[\s·]+/).filter(Boolean);
  const wb = b.split(/[\s·]+/).filter(Boolean);
  const n = Math.max(wa.length, wb.length);
  for (let i = 0; i < n; i++) {
    if ((wa[i] ?? '') !== (wb[i] ?? '')) return [(wa[i] ?? '').slice(0, 5), (wb[i] ?? '').slice(0, 5)];
  }
  return ['', ''];
}

export function rowSummary(spec: CardLike, buckets: NormalizedQuotaBucket[]): RowSummary {
  const ordered = orderBuckets(spec, buckets);
  const visible = visibleRows(ordered, () => spec, ordered);
  const usable = visible.filter((b) => !b.unavailable && !b.info_only);

  const plan = usable.filter((b) => isPlanRow(b) && displayOf(spec, b) === 'percent');
  if (plan.length > 0) {
    const values = pickPlanWindows(spec, plan).map((b) => percentValue(spec, b));
    // Two pools of the same kind ("wk" twice): tag each with the first word
    // where their labels differ ("Gemini 2.5 Pro" / "Gemini 2.5 Flash").
    if (values.length === 2 && values[0].tag === values[1].tag) {
      const picked = pickPlanWindows(spec, plan);
      const [a, b] = distinctWords(labelOf(spec, picked[0]), labelOf(spec, picked[1]));
      if (a && b) {
        values[0].tag = a;
        values[1].tag = b;
      }
    }
    return { values, unavailable: false };
  }

  const money = usable.find((b) => displayOf(spec, b) === 'currency' || b.tier_type === 'metered');
  if (money) {
    const m = summarizeMetered(money.capacity);
    const { kind, value } = m.headline;
    if (kind !== 'none' && value !== null) {
      const text = kind === 'credits' ? formatCredits(value) : formatUsd(value);
      const word = kind === 'spend' ? `spent${m.spendPeriod ? ` ${m.spendPeriod}` : ''}` : kind;
      return {
        values: [{ tag: '', text, tone: 'money', title: `${labelOf(spec, money)}: ${text} ${word}` }],
        unavailable: false,
      };
    }
  }

  return { values: [], unavailable: usable.length === 0 };
}
