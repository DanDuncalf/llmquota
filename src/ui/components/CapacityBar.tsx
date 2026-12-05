// =============================================================================
// CapacityBar — progress bar (used vs. capacity) with window-elapsed marker
// =============================================================================
//
// Visual elements:
//   - Track: dim surface, full width
//   - Fill: gradient that shifts color based on used_pct
//   - Elapsed marker: hairline + tab-stop triangle at the elapsed fraction of
//     the window. Reading the fill against this marker shows whether the
//     allowance is being consumed ahead of or behind the clock.
// =============================================================================

interface Props {
  used_pct: number;
  /** Percent of the window's duration that has elapsed; renders the marker. */
  elapsed_pct?: number;
  /** Optional extra class appended to the gradient fill (e.g. custom accent). */
  fillClass?: string;
  /** Hide entirely if true (e.g. metered buckets). */
  hidden?: boolean;
  /** Optional tick label rendered below the bar. */
  tickLabel?: string;
  /** Hover explanation of the window (from describeWindow). */
  detail?: string;
}

function fillGradient(used_pct: number): string {
  return bandFor(used_pct).fill;
}

/**
 * Fill bands as Tailwind classes plus the gradient's hex stops. The stops are
 * the same Tailwind palette colors the classes compile to; they exist so the
 * elapsed marker can be derived from the bar's actual color instead of being
 * an unrelated white line.
 */
const FILL_BANDS = [
  { min: 95, fill: 'bg-gradient-to-r from-red-600 to-red-500', stops: ['#dc2626', '#ef4444'] },
  { min: 80, fill: 'bg-gradient-to-r from-orange-500 to-amber-500', stops: ['#f97316', '#f59e0b'] },
  { min: 60, fill: 'bg-gradient-to-r from-amber-500 to-yellow-400', stops: ['#f59e0b', '#facc15'] },
  { min: 40, fill: 'bg-gradient-to-r from-sky-500 to-cyan-400', stops: ['#0ea5e9', '#22d3ee'] },
  { min: 20, fill: 'bg-gradient-to-r from-emerald-500 to-teal-400', stops: ['#10b981', '#2dd4bf'] },
  { min: 0, fill: 'bg-gradient-to-r from-emerald-400 to-green-300', stops: ['#34d399', '#86efac'] },
] as const;

type FillBand = (typeof FILL_BANDS)[number];

function bandFor(used_pct: number): FillBand {
  return FILL_BANDS.find((b) => used_pct >= b.min) ?? FILL_BANDS[FILL_BANDS.length - 1];
}

function parseHex(hex: string): [number, number, number] {
  const n = Number.parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function rgbToHue([r, g, b]: [number, number, number]): number {
  const [rn, gn, bn] = [r / 255, g / 255, b / 255];
  const max = Math.max(rn, gn, bn);
  const d = max - Math.min(rn, gn, bn);
  if (d === 0) return 0;
  let h: number;
  if (max === rn) h = ((gn - bn) / d) % 6;
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;
  h *= 60;
  return h < 0 ? h + 360 : h;
}

/** Hue rotation in degrees, at full saturation and half lightness (the most
 *  vivid a hue gets without clipping toward white or black). */
function hslToHex(h: number, s: number, l: number): string {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const hp = (((h % 360) + 360) % 360) / 60;
  const x = c * (1 - Math.abs((hp % 2) - 1));
  const [r1, g1, b1] =
    hp < 1 ? [c, x, 0] : hp < 2 ? [x, c, 0] : hp < 3 ? [0, c, x]
    : hp < 4 ? [0, x, c] : hp < 5 ? [x, 0, c] : [c, 0, x];
  const m = l - c / 2;
  const toHex = (v: number) =>
    Math.round((v + m) * 255)
      .toString(16)
      .padStart(2, '0');
  return `#${toHex(r1)}${toHex(g1)}${toHex(b1)}`;
}

/**
 * The marker is the bar's own color rotated 120° (a third of the wheel), i.e.
 * a hue that always contrasts with the fill but still clearly belongs to it.
 * The gradient's two stops are averaged first so the marker tracks the whole
 * bar rather than one end of the gradient.
 */
function markerColor(used_pct: number): string {
  const stops = bandFor(used_pct).stops.map(parseHex);
  const avg: [number, number, number] = [
    (stops[0][0] + stops[1][0]) / 2,
    (stops[0][1] + stops[1][1]) / 2,
    (stops[0][2] + stops[1][2]) / 2,
  ];
  return hslToHex(rgbToHue(avg) + 120, 1, 0.5);
}

export function CapacityBar({
  used_pct,
  elapsed_pct,
  fillClass,
  hidden,
  tickLabel,
  detail,
}: Props) {
  if (hidden) {
    return (
      <div className="h-2 w-full rounded-full bg-surface-700/40 flex items-center justify-center">
        <span className="text-[10px] uppercase tracking-wider text-zinc-500">balance-based</span>
      </div>
    );
  }

  const pct = Math.max(0, Math.min(100, used_pct));
  const gradient = fillGradient(pct);
  const marker = markerColor(pct);
  const elapsed = elapsed_pct == null ? undefined : Math.max(0, Math.min(100, elapsed_pct));

  return (
    <div>
      <div className="relative">
        <div
          className="relative h-2.5 w-full rounded-full bg-surface-700/60 overflow-hidden"
          title={
            detail
              ? `${pct.toFixed(1)}% of this window's allowance is used — ${detail}`
              : `${pct.toFixed(1)}% of this window's allowance is used`
          }
        >
          <div
            className={`absolute inset-y-0 left-0 ${gradient} transition-all duration-700 ease-out ${fillClass ?? ''}`.trim()}
            style={{ width: `${pct}%`, filter: 'brightness(0.8)' }}
          />
          {/* 100% guideline */}
          <div className="absolute inset-y-0 right-0 w-px bg-zinc-600/80" />
        </div>
        {elapsed != null && (
          <div
            className="absolute inset-y-0 w-0"
            style={{
              left: `${elapsed}%`,
              // One shadow on the wrapper so the line and the triangle get the
              // exact same treatment — drop-shadow follows the triangle's
              // shape, unlike box-shadow. Larger than the old 2px hairline
              // shadow so the marker reads on both light and dark fills.
              filter:
                'drop-shadow(0 0 2px rgba(0,0,0,0.9)) drop-shadow(0 0 5px rgba(0,0,0,0.6))',
            }}
            title={`${elapsed.toFixed(0)}% of the window has elapsed · ${pct.toFixed(0)}% used — ${
              pct > elapsed ? 'ahead of' : pct < elapsed ? 'behind' : 'on'
            } the clock`}
          >
            {/* Same flat color as the triangle: a dark drop shadow made the
                1px line read as a different (greyer) shade than the triangle. */}
            <div
              className="absolute inset-y-0 left-0 w-px"
              style={{ backgroundColor: marker }}
            />
            {/* Center the 6px triangle on the 1px hairline, which spans [0, 1px]. */}
            <div
              className="absolute -top-1 left-[0.5px] -translate-x-1/2 border-x-[3px] border-t-[4px] border-x-transparent"
              style={{ borderTopColor: marker }}
            />
          </div>
        )}
      </div>
      {tickLabel && (
        <div className="mt-1 text-[10px] uppercase tracking-wider text-zinc-500">{tickLabel}</div>
      )}
    </div>
  );
}
