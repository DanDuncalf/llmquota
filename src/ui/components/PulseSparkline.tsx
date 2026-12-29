// =============================================================================
// PulseSparkline — stacked token-rate graph for a provider card
// =============================================================================
// Small sparkline in the card header; hovering/focusing opens the larger graph
// with metrics. The card setting picks the range (15 min / 1 h / 8 h / 24 h);
// 15 min is the live base series and longer ranges are pre-aggregated views on
// coarser bucket grids. Three disjoint stacks sit on the theme's surface
// background (dark or light); idle buckets draw no bar. Stack order is output,
// uncached, cached — the cached read is rendered on top. Colors are the
// Okabe–Ito colorblind-safe trio (orange, sky blue, bluish green) rather than a
// red/green pair over the theme's surface background; heights use sqrt
// compression so small stacks stay visible.
// When the selected range has no tokens at all, nothing is drawn (no empty
// black box) so the header's provider name keeps the space.
// =============================================================================

import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { catalogLabelFor } from '../../types/quota.js';
import type {
  ProviderModels,
  UsagePulseModel,
  UsagePulseProvider,
} from '../../types/quota.js';
import {
  formatPulseView,
  formatPulseSpan,
  PULSE_RANGES,
  PULSE_VIEW_DEFAULT,
  pulseFrame,
} from '../../lib/pulse.js';
import { fmtTokens } from '../lib/meta.js';
import { claimRollover, releaseRollover } from '../lib/rollover.js';

/** Axis ticks across the selected range: thirds for 15m, quarters otherwise. */
function xAxisTicks(
  rangeSeconds: number,
): Array<{ frac: number; label: string; anchor: 'start' | 'middle' | 'end' }> {
  const steps = rangeSeconds <= PULSE_RANGES[0].range_ms / 1000 ? 3 : 4;
  const out: Array<{ frac: number; label: string; anchor: 'start' | 'middle' | 'end' }> = [];
  for (let i = 0; i <= steps; i++) {
    const frac = i / steps;
    out.push({
      frac,
      label: i === steps ? 'now' : `-${formatPulseSpan(Math.round(rangeSeconds * (1 - frac)))}`,
      anchor: i === 0 ? 'start' : i === steps ? 'end' : 'middle',
    });
  }
  return out;
}

/** Bottom → top drawing order; cached reads are intentionally the top band. */
const STACKS = [
  { key: 'output', label: 'Output', color: '#E69F00' },
  { key: 'uncached', label: 'Uncached in', color: '#56B4E9' },
  { key: 'cached', label: 'Cached in', color: '#009E73' },
] as const;

type StackKey = (typeof STACKS)[number]['key'];

interface Bucket {
  cached: number;
  output: number;
  uncached: number;
  total: number;
}

interface ModelStat {
  model: string;
  total: number;
  peak: number;
  cached: number;
  output: number;
  uncached: number;
}

interface PulseView {
  buckets: Bucket[];
  models: ModelStat[];
  /** Peak tokens in one bucket (linear; drives bar elevation + y-axis). */
  peak: number;
  peakTokPerSec: number;
  nowTokPerSec: number;
  totals: { cached: number; output: number; uncached: number; total: number };
  /** Bucket width for the rendered range (drives tokens/s). */
  bucketMs: number;
}

const visualWeight = (v: number): number => (v > 0 ? Math.sqrt(v) : 0);

function buildView(models: UsagePulseModel[], bucketMs: number, bucketCount: number): PulseView {
  const n = Math.max(
    1,
    bucketCount,
    ...models.map((m) => Math.max(m.cached.length, m.output.length, m.uncached.length)),
  );
  const buckets: Bucket[] = Array.from({ length: n }, () => ({
    cached: 0,
    output: 0,
    uncached: 0,
    total: 0,
  }));
  const stats: ModelStat[] = [];
  const totals = { cached: 0, output: 0, uncached: 0, total: 0 };

  for (const m of models) {
    let cached = 0;
    let output = 0;
    let uncached = 0;
    let peak = 0;
    for (let i = 0; i < n; i++) {
      const c = m.cached[i] ?? 0;
      const o = m.output[i] ?? 0;
      const u = m.uncached[i] ?? 0;
      const total = c + o + u;
      buckets[i].cached += c;
      buckets[i].output += o;
      buckets[i].uncached += u;
      buckets[i].total += total;
      cached += c;
      output += o;
      uncached += u;
      if (total > peak) peak = total;
    }
    const total = cached + output + uncached;
    stats.push({ model: m.model, total, peak, cached, output, uncached });
    totals.cached += cached;
    totals.output += output;
    totals.uncached += uncached;
    totals.total += total;
  }

  let peak = 0;
  for (const b of buckets) if (b.total > peak) peak = b.total;
  const perSecond = bucketMs / 1000;
  return {
    buckets,
    models: stats.filter((m) => m.total > 0).sort((a, b) => b.total - a.total),
    peak,
    peakTokPerSec: peak / perSecond,
    nowTokPerSec: (buckets[buckets.length - 1]?.total ?? 0) / perSecond,
    totals,
    bucketMs,
  };
}

function fmtRate(tokPerSec: number): string {
  if (tokPerSec >= 10_000) return `${Math.round(tokPerSec / 1000)}k`;
  if (tokPerSec >= 1000) return `${(tokPerSec / 1000).toFixed(1)}k`;
  if (tokPerSec >= 10) return `${Math.round(tokPerSec)}`;
  if (tokPerSec <= 0) return '0';
  if (tokPerSec < 0.01) return '<0.01';
  if (tokPerSec >= 1) return `${tokPerSec.toFixed(1).replace(/\.0$/, '')}`;
  return `${tokPerSec.toFixed(2).replace(/0+$/, '').replace(/\.$/, '')}`;
}

/** Axis tick labels use enough precision that a small positive scale never
 *  rounds to a column of zeroes (e.g. a 0.4 tok/s peak gets 0.1 steps). */
function fmtAxisTick(value: number, peak: number): string {
  if (value <= 0) return '0';
  if (value >= 1000) return fmtRate(value);
  if (peak >= 100) return fmtRate(value);
  const step = peak / 4;
  const decimals = step >= 1 ? 0 : step >= 0.1 ? 1 : step >= 0.01 ? 2 : 3;
  return value.toFixed(decimals);
}

function StackedBars({
  view,
  width,
  height,
  gapRatio = 0.22,
}: {
  view: PulseView;
  width: number;
  height: number;
  gapRatio?: number;
}) {
  const n = view.buckets.length;
  const unit = width / n;
  const barW = Math.max(0.35, unit * (1 - gapRatio));
  // Elevation is linear total tokens/s, so the y-axis is a true scale.
  const scale = view.peak > 0 ? height / view.peak : 0;
  const minSegment = height < 30 ? 1.5 : 2.5;

  return (
    <>
      {view.buckets.map((b, i) => {
        if (b.total <= 0) return null;
        const x = i * unit + (unit - barW) / 2;
        const barH = Math.min(height, b.total * scale);
        const active = STACKS.map((s) => ({ s, v: b[s.key as StackKey] })).filter((x) => x.v > 0);
        if (active.length === 0) return null;

        // Split barH by sqrt weight, then give every non-zero stack at least
        // minSegment (trimming the surplus from the largest stack so the bar
        // total still matches the linear elevation).
        const weights = active.map((x) => visualWeight(x.v));
        const wsum = weights.reduce((a, c) => a + c, 0) || 1;
        const minH = Math.min(minSegment, barH / active.length);
        const hs = active.map((_, idx) => Math.max(minH, barH * (weights[idx] / wsum)));
        let sum = hs.reduce((a, c) => a + c, 0);
        if (sum > barH) {
          let excess = sum - barH;
          const order = hs.map((_, idx) => idx).sort((a, c) => hs[c] - hs[a]);
          for (const idx of order) {
            if (excess <= 0) break;
            const take = Math.min(Math.max(0, hs[idx] - minH), excess);
            hs[idx] -= take;
            excess -= take;
          }
          sum = hs.reduce((a, c) => a + c, 0);
          if (sum > barH) {
            const k = barH / sum;
            for (let idx = 0; idx < hs.length; idx++) hs[idx] *= k;
          }
        }

        let y = height;
        return (
          <g key={i}>
            {active.map(({ s }, idx) => {
              const hh = hs[idx];
              if (hh <= 0) return null;
              y -= hh;
              return <rect key={s.key} x={x} y={y} width={barW} height={hh} fill={s.color} />;
            })}
          </g>
        );
      })}
    </>
  );
}

export function PulseSparkline({
  pulse,
  models,
  refreshNote,
  viewSeconds = PULSE_VIEW_DEFAULT,
}: {
  pulse?: UsagePulseProvider;
  models?: ProviderModels;
  refreshNote?: string;
  /** Selected graph range in seconds (15 min / 1 h / 8 h / 24 h). */
  viewSeconds?: number;
}) {
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const rolloverId = useId();
  const btnRef = useRef<HTMLButtonElement>(null);
  const closeTimer = useRef<number | undefined>(undefined);

  const view = useMemo(() => {
    if (!pulse) return null;
    const frame = pulseFrame(pulse, viewSeconds);
    return { ...buildView(frame.models, frame.bucket_ms, frame.buckets), rangeSeconds: frame.range_seconds };
  }, [pulse, viewSeconds]);

  useEffect(
    () => () => {
      if (closeTimer.current) window.clearTimeout(closeTimer.current);
      releaseRollover(rolloverId);
    },
    [rolloverId],
  );

  // No tokens anywhere in the selected range → draw nothing; the provider
  // chip then takes the full header width instead of a scrunched name next to
  // an empty graph.
  if (!pulse || !view || view.totals.total <= 0) return null;

  const labelFor = (id: string): string => catalogLabelFor(models?.catalog_labels, id);

  const open = () => {
    if (closeTimer.current) window.clearTimeout(closeTimer.current);
    const r = btnRef.current?.getBoundingClientRect();
    if (!r) return;
    const width = 286;
    const left = Math.max(8, Math.min(r.left, window.innerWidth - width - 8));
    const top = Math.max(8, Math.min(r.bottom + 6, window.innerHeight - 330));
    claimRollover(rolloverId, () => setPos(null));
    setPos({ left, top });
  };
  const closeSoon = () => {
    if (closeTimer.current) window.clearTimeout(closeTimer.current);
    closeTimer.current = window.setTimeout(() => {
      releaseRollover(rolloverId);
      setPos(null);
    }, 150);
  };

  const hasScale = view.peak > 0;
  const rangeSeconds = view.rangeSeconds;
  const spanShort = formatPulseSpan(rangeSeconds);
  const spanLabel = formatPulseView(rangeSeconds);
  const spanWords = rangeSeconds === 900 ? '15 minutes' : spanLabel;
  const ticks = xAxisTicks(rangeSeconds);
  const W = 72;
  const H = 20;
  const LW = 262;
  const LH = 112;
  const CHART_TOP = 4;
  const CHART_H = 90;
  const AXIS_LEFT = 32;
  const CHART_W = LW - AXIS_LEFT - 2;
  const CHART_BOTTOM = CHART_TOP + CHART_H;

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        aria-label={
          view.totals.total > 0
            ? `Token activity: peak ${fmtRate(view.peakTokPerSec)} tokens per second over the last ${spanWords}`
            : `Token activity: idle over the last ${spanWords}`
        }
        onMouseEnter={open}
        onMouseLeave={closeSoon}
        onFocus={open}
        onBlur={closeSoon}
        className="inline-flex shrink-0 items-center rounded-sm focus:outline-none focus-visible:ring-1 focus-visible:ring-zinc-500/60"
      >
        <svg width={W} height={H} viewBox={`0 0 ${W} ${H}`} aria-hidden>
          <rect x="0" y="0" width={W} height={H} rx="2" className="fill-surface-900" />
          <StackedBars view={view} width={W} height={H} />
          <rect x="0.5" y="0.5" width={W - 1} height={H - 1} rx="2" fill="none" className="stroke-surface-700" strokeWidth="1" />
        </svg>
      </button>

      {pos &&
        createPortal(
          <div
            role="dialog"
            aria-label={`Token activity over the last ${spanWords}`}
            onMouseEnter={() => {
              if (closeTimer.current) window.clearTimeout(closeTimer.current);
            }}
            onMouseLeave={closeSoon}
            style={{ position: 'fixed', left: pos.left, top: pos.top, width: 286 }}
            className="z-[100] rounded-lg border border-surface-600 bg-surface-800 p-3 shadow-2xl"
          >
            <div className="flex items-baseline justify-between gap-2 text-[10px] text-zinc-400">
              <span>
                {view.totals.total > 0
                  ? `Tokens / s · last ${spanLabel}`
                  : `Idle · no tokens in the last ${spanLabel}`}
              </span>
              <span
                className="text-zinc-500"
                title="Bar height is total tokens/s on a linear scale to the peak bucket; each bar splits by square-root weight so small output/uncached bands stay visible."
              >
                peak <span className="font-mono text-zinc-300">{fmtRate(view.peakTokPerSec)}</span>
                <span className="text-zinc-600"> · √ split</span>
              </span>
            </div>

            <svg width={LW} height={LH} viewBox={`0 0 ${LW} ${LH}`} className="mt-1.5 w-full">
              <rect
                x={AXIS_LEFT}
                y={CHART_TOP}
                width={CHART_W}
                height={CHART_H}
                rx="2"
                className="fill-surface-900"
              />
              {hasScale &&
                [0, 0.25, 0.5, 0.75, 1].map((frac) => {
                  const y = CHART_BOTTOM - frac * CHART_H;
                  return (
                    <g key={frac}>
                      {frac > 0 && (
                        <line
                          x1={AXIS_LEFT}
                          x2={AXIS_LEFT + CHART_W}
                          y1={y}
                          y2={y}
                          stroke="#27272a"
                          strokeWidth="0.75"
                        />
                      )}
                      <line
                        x1={AXIS_LEFT - 3}
                        x2={AXIS_LEFT}
                        y1={y}
                        y2={y}
                        stroke="#52525b"
                        strokeWidth="0.75"
                      />
                      <text
                        x={AXIS_LEFT - 5}
                        y={y + 2.4}
                        fontSize="7.5"
                        fill="#a1a1aa"
                        textAnchor="end"
                      >
                        {fmtAxisTick(view.peakTokPerSec * frac, view.peakTokPerSec)}
                      </text>
                    </g>
                  );
                })}
              {hasScale && (
                <text x="1" y={CHART_BOTTOM + 2} fontSize="7" fill="#71717a">
                  tok/s
                </text>
              )}
              {ticks.map((t) => {
                const x = AXIS_LEFT + t.frac * CHART_W;
                return (
                  <g key={t.label}>
                    {t.frac > 0 && t.frac < 1 && (
                      <line
                        x1={x}
                        x2={x}
                        y1={CHART_TOP}
                        y2={CHART_BOTTOM}
                        stroke="#27272a"
                        strokeWidth="0.75"
                      />
                    )}
                    <line
                      x1={x}
                      x2={x}
                      y1={CHART_BOTTOM}
                      y2={CHART_BOTTOM + 2}
                      stroke="#52525b"
                      strokeWidth="0.75"
                    />
                    <text
                      x={x}
                      y={LH - 2}
                      fontSize="8"
                      fill="#71717a"
                      textAnchor={t.anchor}
                    >
                      {t.label}
                    </text>
                  </g>
                );
              })}
              <g transform={`translate(${AXIS_LEFT} ${CHART_TOP})`}>
                <StackedBars view={view} width={CHART_W} height={CHART_H} gapRatio={0.18} />
              </g>
              <rect
                x={AXIS_LEFT + 0.5}
                y={CHART_TOP + 0.5}
                width={CHART_W - 1}
                height={CHART_H - 1}
                rx="2"
                fill="none"
                className="stroke-surface-700"
                strokeWidth="1"
              />
              <line
                x1={AXIS_LEFT}
                x2={AXIS_LEFT + CHART_W}
                y1={CHART_BOTTOM}
                y2={CHART_BOTTOM}
                stroke="#3f3f46"
                strokeWidth="0.75"
              />
            </svg>

            <div className="mt-2 grid grid-cols-3 gap-1.5 text-[10px]">
              {STACKS.map((s) => (
                <div key={s.key} className="min-w-0">
                  <div className="flex items-center gap-1 text-zinc-400">
                    <span
                      aria-hidden
                      className="inline-block h-2 w-2 shrink-0 rounded-sm"
                      style={{ backgroundColor: s.color }}
                    />
                    <span className="truncate">{s.label}</span>
                  </div>
                  <div className="pl-3 font-mono text-zinc-200">
                    {fmtTokens(view.totals[s.key])}
                    <span className="text-zinc-600">
                      {' '}
                      {view.totals.total > 0
                        ? `${Math.round((view.totals[s.key] / view.totals.total) * 100)}%`
                        : '0%'}
                    </span>
                  </div>
                </div>
              ))}
            </div>

            <div className="mt-1.5 flex justify-between text-[10px] text-zinc-500">
              <span>
                now <span className="font-mono text-zinc-300">{fmtRate(view.nowTokPerSec)}</span>{' '}
                tok/s
              </span>
              <span>
                {spanShort} total{' '}
                <span className="font-mono text-zinc-300">{fmtTokens(view.totals.total)}</span>
              </span>
            </div>

            {refreshNote && (
              <div className="mt-1 text-[10px] text-zinc-600">{refreshNote}</div>
            )}

            {view.models.length > 0 && (
              <div className="mt-2 space-y-0.5 border-t border-surface-700/60 pt-2">
                {view.models.slice(0, 4).map((m) => (
                  <div key={m.model} className="flex items-center justify-between gap-2 text-[10px]">
                    <span className="truncate text-zinc-400" title={m.model}>
                      {labelFor(m.model)}
                    </span>
                    <span className="shrink-0 font-mono text-zinc-300">
                      {fmtTokens(m.total)} · {fmtRate(m.peak / (view.bucketMs / 1000))}/s
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>,
          document.body,
        )}
    </>
  );
}
