// =============================================================================
// Palettes / status metadata — color helpers
// =============================================================================
// Cards declare a palette NAME in JSON (`"palette": "orange"`). The Tailwind
// class strings must stay here as literals: Tailwind's content scanner only
// reads .ts/.tsx sources, so class names loaded from JSON would never be
// emitted into the CSS bundle.
// =============================================================================

import type { PaletteName } from '../../cards/vocab.js';
import type { BucketStatus } from '../../lib/status.js';
import { fmtTokens } from '../../lib/format.js';

export { fmtTokens };

/** fmtTokens with at most three significant digits ("170M", not "170.03M"),
 *  so a narrow token table's columns never run into each other. */
export function fmtTokensShort(n: number): string {
  if (!Number.isFinite(n) || n < 1_000_000) return fmtTokens(n);
  const [v, unit] = n < 1_000_000_000 ? [n / 1_000_000, 'M'] : [n / 1_000_000_000, 'B'];
  return `${v >= 100 ? Math.round(v) : v >= 10 ? v.toFixed(1) : v.toFixed(2)}${unit}`;
}

export interface Palette {
  badge: string; // full chip classes
}

export const PALETTES: Record<PaletteName, Palette> = {
  orange: { badge: 'bg-orange-500/15 text-orange-300 border border-orange-500/40' },
  emerald: { badge: 'bg-emerald-500/15 text-emerald-300 border border-emerald-500/40' },
  indigo: { badge: 'bg-indigo-500/15 text-indigo-300 border border-indigo-500/40' },
  sky: { badge: 'bg-sky-500/15 text-sky-300 border border-sky-500/40' },
  fuchsia: { badge: 'bg-fuchsia-500/15 text-fuchsia-300 border border-fuchsia-500/40' },
  blue: { badge: 'bg-blue-500/15 text-blue-300 border border-blue-500/40' },
  teal: { badge: 'bg-teal-500/15 text-teal-300 border border-teal-500/40' },
  violet: { badge: 'bg-violet-500/15 text-violet-300 border border-violet-500/40' },
  rose: { badge: 'bg-rose-500/15 text-rose-300 border border-rose-500/40' },
  amber: { badge: 'bg-amber-500/15 text-amber-300 border border-amber-500/40' },
  zinc: { badge: 'bg-zinc-500/15 text-zinc-300 border border-zinc-500/40' },
};

/** Palette for a card; unknown names fall back to neutral. */
export function paletteOf(name: string | undefined): Palette {
  return PALETTES[name as PaletteName] ?? PALETTES.zinc;
}

/** "3 windows" / "1 window" — simple English pluralization for counts. */
export function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? '' : 's'}`;
}

/** Standard small uppercase label used across cards and forms. */
export const LABEL_CLS = 'text-[10px] uppercase tracking-wider text-zinc-500';

/** Drawn icon for a status chip (emoji such as the coin miss some fonts). */
export type StatusIcon = 'dot' | 'square' | 'coin' | 'bolt' | 'warn' | 'info';

export interface StatusMeta {
  emoji: string;
  icon: StatusIcon;
  /** Text color class for the icon (it fills with currentColor). */
  iconCls: string;
  /** Capacity-bar fill (gradient classes and its two hex stops): a window's
   *  status shows as the color of its bar. */
  bar: { fill: string; stops: readonly [string, string] };
  label: string;
  /** Full chip classes for the status pill. */
  chip: string;
  /** Color for the accent bar / ring around the card. */
  accent: string;
  description: string;
}

/**
 * Map a bucket's single status word (from `bucketStatus`) to its presentation.
 * The status precedence lives in `src/lib/status.ts`; this function
 * only chooses emoji/chip/label/description for a word already decided.
 */
export function statusMeta(status: BucketStatus): StatusMeta {
  switch (status) {
    case 'unavailable':
      return {
        icon: 'warn',
        iconCls: 'text-zinc-400',
        bar: { fill: 'bg-gradient-to-r from-zinc-600 to-zinc-500', stops: ['#52525b', '#71717a'] },
        emoji: '⚠️',
        label: 'UNAVAILABLE',
        chip: 'bg-zinc-600/20 text-zinc-400 border border-zinc-600/50',
        accent: 'before:bg-zinc-600',
        description: 'Could not read this window — see the note',
      };
    case 'cooldown':
      return {
        icon: 'dot',
        iconCls: 'text-red-500',
        bar: { fill: 'bg-gradient-to-r from-red-600 to-red-500', stops: ['#dc2626', '#ef4444'] },
        emoji: '🔴',
        label: 'COOLDOWN',
        chip: 'bg-red-500/20 text-red-300 border border-red-500/40',
        accent: 'before:bg-red-500',
        description: 'Quota exhausted — wait for reset',
      };
    case 'metered':
      return {
        icon: 'coin',
        iconCls: 'text-amber-400',
        bar: { fill: 'bg-gradient-to-r from-blue-600 to-blue-500', stops: ['#2563eb', '#3b82f6'] },
        emoji: '🪙',
        label: 'METERED STANDBY',
        chip: 'bg-blue-500/20 text-blue-300 border border-blue-500/40',
        accent: 'before:bg-blue-500',
        description: 'Pay-as-you-go — last-resort fallback',
      };
    case 'info':
      return {
        icon: 'info',
        iconCls: 'text-zinc-400',
        bar: { fill: 'bg-gradient-to-r from-zinc-500 to-zinc-400', stops: ['#71717a', '#a1a1aa'] },
        emoji: 'ℹ️',
        label: 'INFO',
        chip: 'bg-zinc-500/15 text-zinc-300 border border-zinc-500/40',
        accent: 'before:bg-zinc-500',
        description: 'Informational status — not quota capacity',
      };
    case 'CRITICAL':
      return {
        icon: 'bolt',
        iconCls: 'text-amber-400',
        bar: { fill: 'bg-gradient-to-r from-amber-500 to-amber-400', stops: ['#f59e0b', '#fbbf24'] },
        emoji: '⚡',
        label: 'HIGH PRIORITY',
        chip: 'bg-amber-500/20 text-amber-300 border border-amber-500/50 animate-pulse-slow',
        accent: 'before:bg-amber-500',
        description: 'Use now — expiring free capacity',
      };
    case 'HIGH':
      return {
        icon: 'square',
        iconCls: 'text-orange-500',
        bar: { fill: 'bg-gradient-to-r from-orange-500 to-orange-400', stops: ['#f97316', '#fb923c'] },
        emoji: '🟧',
        label: 'HIGH',
        chip: 'bg-orange-500/20 text-orange-300 border border-orange-500/40',
        accent: 'before:bg-orange-500',
        description: 'Prefer over MODERATE buckets',
      };
    case 'MODERATE':
      return {
        icon: 'dot',
        iconCls: 'text-emerald-500',
        bar: { fill: 'bg-gradient-to-r from-emerald-500 to-emerald-400', stops: ['#10b981', '#34d399'] },
        emoji: '🟢',
        label: 'ACTIVE',
        chip: 'bg-emerald-500/15 text-emerald-300 border border-emerald-500/40',
        accent: 'before:bg-emerald-500',
        description: 'Ready to accept requests',
      };
    case 'LOW':
      return {
        icon: 'square',
        iconCls: 'text-sky-500',
        bar: { fill: 'bg-gradient-to-r from-slate-500 to-slate-400', stops: ['#64748b', '#94a3b8'] },
        emoji: '🟦',
        label: 'LOW',
        chip: 'bg-zinc-500/15 text-zinc-300 border border-zinc-500/40',
        accent: 'before:bg-zinc-500',
        description: 'Mostly used — deprioritize',
      };
    case 'NONE':
      return {
        icon: 'dot',
        iconCls: 'text-zinc-400',
        bar: { fill: 'bg-gradient-to-r from-zinc-600 to-zinc-500', stops: ['#52525b', '#71717a'] },
        emoji: '⚪',
        label: 'UNAVAILABLE',
        chip: 'bg-zinc-500/15 text-zinc-300 border border-zinc-500/40',
        accent: 'before:bg-zinc-500',
        description: 'Not available right now',
      };
  }
}
