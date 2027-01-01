// =============================================================================
// ProviderCard — one card per subscription, rendered from a card spec
// =============================================================================
// Everything provider-specific arrives in `spec` (id, label, url, palette,
// windows[]). This component never branches on a provider id: row bodies are
// chosen by the window's declared `display` primitive.
//
// Contains:
//   * one row per quota window, in the order the card declares them
//   * a token-usage table: models × (1h / 5h / 24h), when the card has one
//   * banked usage-limit resets (ChatGPT)
// =============================================================================

import { useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import type {
  NormalizedQuotaBucket,
  ProviderModels,
  TokenTally,
  UsagePulseProvider,
  UsageResetCredit,
} from '../../types/quota.js';
import { CapacityBar } from './CapacityBar.js';
import { PulseSparkline } from './PulseSparkline.js';
import { CardOptions } from './CardOptions.js';
import type { CardAliasInfo, CardOptionsProps } from './CardOptions.js';
import { CountdownTimer } from './CountdownTimer.js';
import { resolveRenewal } from '../../cards/renewal.js';
import type { ResolvedRenewal } from '../../cards/renewal.js';
import { fmtTokens, fmtTokensShort, LABEL_CLS, plural, statusMeta } from '../lib/meta.js';
import type { StatusIcon, StatusMeta } from '../lib/meta.js';
import { catalogLabelFor, modelKey } from '../../types/quota.js';
import { catalogSourceLabel, formatCredits, formatUsd, shortModelId } from '../../lib/format.js';
import { resetCreditsOf } from '../../lib/credits.js';
import { summarizeMetered } from '../../lib/metered.js';
import { isNextPick } from '../../lib/recommend.js';
import { formatDuration } from '../../lib/time.js';
import { readingFreshness } from '../../lib/freshness.js';
import { formatPulseRefresh } from '../../lib/pulse.js';
import { isPlanRow, orderBuckets, visibleRows, windowFor, windowHours } from '../../lib/windows.js';
import { bucketStatus, unavailableReason } from '../../lib/status.js';
import { fetchCardLogo } from '../lib/api.js';
import { cardKey } from '../lib/cardOrder.js';
import { ProviderChip } from './ProviderChip.js';
import {
  describeWindow,
  displayOf,
  groupDialRuns,
  hostOf,
  isDialWindow,
  labelOf,
  leadBucket,
} from '../lib/specs.js';
import {
  DIAL_CELL_H,
  DIAL_CELL_W,
  DIAL_RADIUS,
  DIAL_RESET_DY,
  DIAL_SIZE,
  DIAL_START_DEG,
  DIAL_STROKE,
  DIAL_SWEEP_DEG,
  DIAL_TICK_IN,
  DIAL_TICK_OUT,
  DIAL_TICKS,
  DIAL_MARK_IN,
  DIAL_TITLE_H,
  dialAngleAt,
  dialArcPath,
  dialUsedPct,
  dialPoint,
  shortDuration,
} from '../lib/dial.js';
import type { CardLike } from '../lib/specs.js';


/** "Dec 5" (same year) or "Dec 5, 2024" — the card's short date form. */
function shortDate(when: Date): string {
  const sameYear = when.getFullYear() === new Date().getFullYear();
  return when.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    ...(sameYear ? {} : { year: 'numeric' as const }),
  });
}

/** Map a bucket to its chip presentation via the shared `bucketStatus` word. */
function statusOf(bucket: NormalizedQuotaBucket): StatusMeta {
  return statusMeta(bucketStatus(bucket));
}

/** Status pill: emoji + label, chip-colored, with a hover explanation. */
function StatusChip({
  status,
  detail,
  className = '',
}: {
  status: StatusMeta;
  detail?: string;
  className?: string;
}) {
  return (
    <span
      className={`chip ${status.chip}${className ? ` ${className}` : ''}`}
      title={detail ? `${status.description} · ${detail}` : status.description}
    >
      <StatusGlyph icon={status.icon} className={status.iconCls} />
      {status.label}
    </span>
  );
}

/** Drawn status icons: emoji such as the coin are missing from some fonts. */
function StatusGlyph({ icon, className }: { icon: StatusIcon; className: string }) {
  return (
    <svg aria-hidden viewBox="0 0 12 12" className={`h-3 w-3 shrink-0 ${className}`} fill="currentColor">
      {icon === 'dot' ? (
        <circle cx="6" cy="6" r="4.5" />
      ) : icon === 'square' ? (
        <rect x="1.5" y="1.5" width="9" height="9" rx="1.5" />
      ) : icon === 'coin' ? (
        <>
          <circle cx="6" cy="6" r="5" />
          <circle cx="6" cy="6" r="3" fill="none" stroke="rgb(0 0 0 / 0.35)" strokeWidth="1" />
        </>
      ) : icon === 'bolt' ? (
        <path d="M7 0.5 1.8 7h3.4L4.6 11.5 10.2 5H6.6z" />
      ) : icon === 'warn' ? (
        <path d="M6 0.8 11.4 10.7H0.6z M5.4 4.2v3.4h1.2V4.2z M5.4 8.4v1.2h1.2V8.4z" fillRule="evenodd" />
      ) : (
        <path d="M6 0.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11zM5.4 5h1.2v4H5.4zM5.4 2.8h1.2V4H5.4z" fillRule="evenodd" />
      )}
    </svg>
  );
}

/** Small caption line under a row body; `inline` renders the metered variant. */
function Caption({
  caption,
  compact,
  inline,
}: {
  caption?: string;
  compact?: boolean;
  inline?: boolean;
}) {
  if (!caption) return null;
  if (inline) {
    return (
      <span
        className={
          compact
            ? 'min-w-0 basis-full text-[10px] leading-tight text-zinc-500'
            : 'min-w-0 truncate text-[10px] text-zinc-500'
        }
        title={caption}
      >
        · {caption}
      </span>
    );
  }
  return (
    <div
      className={`mt-0.5 text-[10px] text-zinc-500 ${compact ? 'leading-snug' : 'truncate'}`}
      title={caption}
    >
      {caption}
    </div>
  );
}

/** Small provider mark: the card footer's logo and the compact list's row icon. */
export function ProviderLogo({
  spec,
  className = 'h-3.5 w-3.5 opacity-80',
  fallback = null,
}: {
  spec: CardLike;
  /** Unused: the server picks the site (the card's website, else its url). */
  href?: string;
  className?: string;
  /** Shown when the card has no site or the server found no logo. */
  fallback?: ReactNode;
}) {
  // The server fetches the logo: this page talks to llmquota only.
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setSrc(null);
    void fetchCardLogo(spec.id).then((url) => {
      if (live) setSrc(url);
    });
    return () => {
      live = false;
    };
  }, [spec.id]);
  if (!src) return <>{fallback}</>;
  return (
    <img
      src={src}
      alt=""
      aria-hidden="true"
      decoding="async"
      className={`shrink-0 rounded-[3px] object-contain ${className}`}
    />
  );
}

function tallyTitle(t: TokenTally): string {
  return [
    `input ${t.input.toLocaleString()}`,
    `output ${t.output.toLocaleString()}`,
    `cache read ${t.cache_read.toLocaleString()}`,
    `cache write ${t.cache_write.toLocaleString()}`,
    `total ${t.total.toLocaleString()}`,
    `${t.requests} records`,
  ].join('\n');
}

function creditExpiry(iso: string | undefined): {
  date: string;
  remaining: string;
  urgent: boolean;
  title: string;
} {
  if (!iso) return { date: 'no expiry', remaining: '', urgent: false, title: 'No expiry reported' };
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return { date: iso, remaining: '', urgent: false, title: iso };

  const when = new Date(ts);
  const date = shortDate(when);
  const secs = Math.round((ts - Date.now()) / 1000);

  return {
    date,
    remaining: secs > 0 ? `in ${formatDuration(secs, { seconds: false, zero: '0m' })}` : 'expired',
    urgent: secs >= 0 && secs < 3 * 86400,
    title: `Expires ${when.toLocaleString()}`,
  };
}

/** Banked usage-limit resets (ChatGPT) with their expiry dates. */
function ResetCredits({ credits }: { credits: UsageResetCredit[] }) {
  return (
    <div className="mt-2 pt-2 border-t border-surface-700/50">
      <div className="flex items-center justify-between gap-2">
        <span className={LABEL_CLS}>
          Usage limit resets
        </span>
        <span
          title="Banked usage-limit resets available to redeem"
          className="chip bg-amber-400/10 text-amber-200 border border-amber-400/30 !px-1.5 !py-0 text-[10px]"
        >
          <span aria-hidden>↺</span> {credits.length} available
        </span>
      </div>
      <ul className="mt-1.5 space-y-1">
        {credits.map((c) => {
          const exp = creditExpiry(c.expires_at);
          return (
            <li key={c.id} className="flex items-baseline justify-between gap-2 text-[11px]">
              <span className="min-w-0 truncate text-zinc-300" title={c.description ?? c.title}>
                {c.title ?? 'Rate-limit reset'}
              </span>
              <span className="shrink-0 whitespace-nowrap" title={exp.title}>
                <span className="text-zinc-500">expires </span>
                <span className="text-zinc-300">{exp.date}</span>
                {exp.remaining && (
                  <span className={exp.urgent ? 'text-amber-300' : 'text-zinc-500'}>
                    {' '}
                    · {exp.remaining}
                  </span>
                )}
              </span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function renewalWhen(iso: string): {
  date: string;
  relative: string;
  urgent: boolean;
  full: string;
} | null {
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return null;
  const when = new Date(ts);
  const date = shortDate(when);
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((start(when) - start(new Date())) / 86_400_000);
  return {
    date,
    relative: days > 0 ? `in ${days}d` : days === 0 ? 'today' : 'past due',
    urgent: days >= 0 && days <= 3,
    full: when.toLocaleDateString(undefined, {
      weekday: 'short',
      year: 'numeric',
      month: 'short',
      day: 'numeric',
    }),
  };
}

/** Billing date line: `renews Dec 8 · monthly · in 10d`. */
function RenewalLine({ renewal }: { renewal: ResolvedRenewal }) {
  const when = renewalWhen(renewal.at);
  if (!when) return null;
  const ends = renewal.auto_renew === false;
  const title = [
    `${ends ? 'Ends' : 'Renews'} ${when.full}`,
    renewal.cycle,
    renewal.plan,
    renewal.note,
    renewal.source === 'provider_api'
      ? 'reported by the provider'
      : renewal.source === 'declared'
        ? 'set on the card'
        : 'estimated',
  ]
    .filter(Boolean)
    .join(' · ');

  return (
    <div
      className="mt-1 flex flex-wrap items-baseline gap-x-1 text-[10px] text-zinc-500"
      title={title}
    >
      <span aria-hidden className={when.urgent ? 'text-amber-300' : 'text-zinc-600'}>
        ⟳
      </span>
      <span>{ends ? 'ends' : 'renews'}</span>
      <span className={when.urgent ? 'text-amber-200' : 'text-zinc-300'}>
        {renewal.source === 'derived' ? '~' : ''}
        {when.date}
      </span>
      {renewal.cycle && <span className="text-zinc-600">· {renewal.cycle}</span>}
      <span className={when.urgent ? 'text-amber-300/80' : 'text-zinc-600'}>· {when.relative}</span>
    </div>
  );
}

// -----------------------------------------------------------------------------
// Row bodies — the card's `display` field picks one of these primitives.
// -----------------------------------------------------------------------------
function CurrencyBody({
  bucket,
  caption,
  compact,
}: {
  bucket: NormalizedQuotaBucket;
  caption?: string;
  compact?: boolean;
}) {
  const m = summarizeMetered(bucket.capacity);
  const { balanceUsd: balance, spendUsd: spend, spendPeriod: period } = m;
  const hasBalance = balance !== null;
  const hasSpend = spend !== null;
  return (
    <>
      {hasBalance && hasSpend ? (
        <>
          <div className="flex items-baseline justify-between">
            <span className={compact ? 'stat-num text-base leading-none text-blue-300' : 'stat-num text-lg text-blue-300'}>
              {formatUsd(balance)}
            </span>
            <span className={LABEL_CLS}>balance</span>
          </div>
          {/* Label and amount stay on one line: a lone right-aligned value
             under the balance reads as belonging to the balance above, not to
             the period it measures (DeepInfra's balance + spend window). */}
          <div
            className={`mt-1 text-[11px] ${compact ? 'leading-snug' : 'truncate'}`}
            title={caption}
          >
            <span className="text-zinc-500">{period ? `spent ${period}` : 'spent'}</span>
            <span className="font-mono text-zinc-300"> · {formatUsd(spend)}</span>
            {caption && <span className="text-zinc-600"> · {caption}</span>}
          </div>
        </>
      ) : m.headline.kind === 'credits' ? (
        <>
          <div className="flex items-baseline justify-between">
            <span className={compact ? 'stat-num text-base leading-none text-blue-300' : 'stat-num text-lg text-blue-300'}>
              {formatCredits(m.credits)}
            </span>
            <span className={LABEL_CLS}>credits</span>
          </div>
          <Caption caption={caption} compact={compact} />
        </>
      ) : hasBalance || hasSpend ? (
        <>
          <div className="flex items-baseline justify-between">
            <span className={compact ? 'stat-num text-base leading-none text-blue-300' : 'stat-num text-lg text-blue-300'}>
              {formatUsd(hasBalance ? balance : spend)}
            </span>
            <span className={LABEL_CLS}>
              {hasBalance ? 'balance' : 'spent'}
            </span>
          </div>
          <Caption caption={caption} compact={compact} />
        </>
      ) : (
        <p className="text-[11px] text-zinc-400">{caption ?? bucket.notes ?? '—'}</p>
      )}
    </>
  );
}

function PercentBody({
  bucket,
  caption,
  compact,
  windowHours,
  detail,
  status,
}: {
  bucket: NormalizedQuotaBucket;
  caption?: string;
  compact?: boolean;
  /** The window's status word: the bar is drawn in its color. */
  status?: StatusMeta;
  /** Declared window length, used when the scraper omitted limit_window_hours. */
  windowHours?: number;
  /** Hover explanation of the window (from describeWindow). */
  detail?: string;
}) {
  // Position of "now" inside a rolling window: reset_in_seconds is the time
  // left, so the elapsed share is 1 - remaining/window_length.
  const windowSeconds = (windowHours ?? 0) * 3600;
  const elapsedPct =
    windowSeconds > 0 && !bucket.capacity.reset_unknown
      ? ((windowSeconds - bucket.capacity.reset_in_seconds) / windowSeconds) * 100
      : undefined;

  return (
    <>
      <CapacityBar
        used_pct={bucket.capacity.used_pct}
        elapsed_pct={elapsedPct}
        detail={status ? `${status.label.toLowerCase()} · ${detail ?? ''}` : detail}
        bar={status?.bar}
      />
      <div className={`flex items-baseline justify-between text-[11px] ${compact ? 'mt-0.5' : 'mt-1'}`}>
        <span className="text-zinc-300">
          <span className={compact ? 'stat-num text-xl leading-none text-zinc-100' : 'stat-num text-zinc-100'}>
            {bucket.capacity.used_pct.toFixed(1)}
          </span>
          <span className="text-zinc-500"> % used</span>
        </span>
        <span className="text-zinc-500">
          {bucket.capacity.reset_unknown ? (
            'reset unknown'
          ) : (
            <>
              resets{' '}
              <CountdownTimer
                reset_in_seconds={bucket.capacity.reset_in_seconds}
                resets_at={bucket.capacity.resets_at}
                className="text-zinc-300"
              />
            </>
          )}
        </span>
      </div>
      <Caption caption={caption} compact={compact} />
    </>
  );
}

/**
 * One gauge: the window's name, the arc of what's used with its tick ring and
 * the alert mark, "22% used" inside, the time to the reset in the arc's
 * opening (docs/dashboard.md#dials).
 */
function Dial({
  spec,
  bucket,
  isNext,
  alertMark,
}: {
  spec: CardLike;
  bucket: NormalizedQuotaBucket;
  isNext: boolean;
  /** The card's alert threshold (% used), or null while alerts are off. */
  alertMark: number | null;
}) {
  const status = statusOf(bucket);
  const label = labelOf(spec, bucket);
  const used = dialUsedPct(bucket.capacity.used_pct);
  const cx = DIAL_CELL_W / 2;
  const cy = DIAL_TITLE_H + DIAL_SIZE / 2;
  const end = DIAL_START_DEG + DIAL_SWEEP_DEG;
  const ticks = Array.from({ length: DIAL_TICKS }, (_, i) => dialAngleAt(i / (DIAL_TICKS - 1)));
  const markDeg = alertMark === null ? null : dialAngleAt(dialUsedPct(alertMark) / 100);
  const half = DIAL_STROKE / 2 + 2;
  // From resets_at where the scraper gave it (like the native clients), so the
  // time stays right between polls.
  const resetsAt = bucket.capacity.resets_at ? Date.parse(bucket.capacity.resets_at) : NaN;
  const resetSecs = Number.isFinite(resetsAt) ? (resetsAt - Date.now()) / 1000 : bucket.capacity.reset_in_seconds;
  const reset = bucket.capacity.reset_unknown ? 'reset unknown' : `reset in ${shortDuration(resetSecs)}`;
  return (
    <svg
      width={DIAL_CELL_W}
      height={DIAL_CELL_H}
      viewBox={`0 0 ${DIAL_CELL_W} ${DIAL_CELL_H}`}
      className="shrink-0"
      role="img"
      aria-label={`${label}: ${used.toFixed(0)}% used, ${reset}`}
    >
      <title>{`${label}: ${bucket.capacity.used_pct.toFixed(1)}% used, ${(100 - used).toFixed(0)}% left — ${status.label.toLowerCase()}\n${describeWindow(spec, bucket)}`}</title>
      <text
        x={cx}
        y={8}
        textAnchor="middle"
        dominantBaseline="central"
        className={isNext ? 'fill-amber-200' : 'fill-zinc-200'}
        fontSize={12}
      >
        {isNext ? `★ ${label}` : label}
      </text>
      {ticks.map((deg) => {
        const [x0, y0] = dialPoint(cx, cy, DIAL_TICK_IN, deg);
        const [x1, y1] = dialPoint(cx, cy, DIAL_TICK_OUT, deg);
        return <line key={deg} x1={x0} y1={y0} x2={x1} y2={y1} className="stroke-zinc-600" strokeWidth={1} />;
      })}
      <path
        d={dialArcPath(cx, cy, DIAL_RADIUS, DIAL_START_DEG, end)}
        fill="none"
        className="stroke-surface-700/50"
        strokeWidth={DIAL_STROKE}
      />
      {used > 0 && (
        <path
          d={dialArcPath(cx, cy, DIAL_RADIUS, DIAL_START_DEG, dialAngleAt(used / 100))}
          fill="none"
          stroke={status.bar.stops[1]}
          strokeWidth={DIAL_STROKE}
        />
      )}
      {markDeg !== null && (
        <line
          x1={dialPoint(cx, cy, DIAL_MARK_IN, markDeg)[0]}
          y1={dialPoint(cx, cy, DIAL_MARK_IN, markDeg)[1]}
          x2={dialPoint(cx, cy, DIAL_RADIUS + half, markDeg)[0]}
          y2={dialPoint(cx, cy, DIAL_RADIUS + half, markDeg)[1]}
          stroke="#f59e0b"
          strokeWidth={2}
        />
      )}
      <text x={cx} y={cy - 4} textAnchor="middle" dominantBaseline="central" className="stat-num fill-zinc-100" fontSize={22}>
        {`${used.toFixed(0)}%`}
      </text>
      <text x={cx} y={cy + 14} textAnchor="middle" dominantBaseline="central" className="fill-zinc-400" fontSize={11}>
        left
      </text>
      <text x={cx} y={cy + DIAL_RESET_DY} textAnchor="middle" dominantBaseline="central" className="fill-zinc-500" fontSize={11}>
        {reset}
      </text>
    </svg>
  );
}

function WindowRow({
  spec,
  bucket,
  isNext,
  compact,
  hideLabel,
}: {
  spec: CardLike;
  bucket: NormalizedQuotaBucket;
  isNext: boolean;
  compact?: boolean;
  /** A card's only balance row needs no heading: the card says what it is. */
  hideLabel?: boolean;
}) {
  const isUnavailable = Boolean(bucket.unavailable);
  const status = statusOf(bucket);
  const display = displayOf(spec, bucket);
  const label = labelOf(spec, bucket);
  const detail = describeWindow(spec, bucket);
  const caption = bucket.capacity.limit_label ?? windowFor(spec, bucket)?.limit_label;

  // Status is said once, under the card name; a window's own status shows as
  // its bar color (and in the hover text), and its age only when it is stale.
  return (
    <div
      className="py-1.5 border-t border-surface-700/50 first:border-t-0 first:pt-0"
      title={`${label} — ${status.label.toLowerCase()} — ${detail}`}
    >
      {(!hideLabel || isNext) && (
        <div className={`flex items-center justify-between gap-2 ${compact ? 'flex-wrap' : ''}`}>
          {!hideLabel && (
            <span className="text-xs font-medium text-zinc-200 truncate cursor-help">{label}</span>
          )}
          {isNext && (
            <span
              title="Next pick: the window to use next"
              className="chip bg-amber-400/20 text-amber-200 border border-amber-400/50 !px-1.5 !py-0 shrink-0"
            >
              ★ NEXT
            </span>
          )}
        </div>
      )}

      <div className={hideLabel && !isNext ? '' : 'mt-1'}>
        {isUnavailable ? (
          <p className="text-[11px] text-zinc-500 italic">
            {unavailableReason(bucket)}
          </p>
        ) : bucket.info_only ? (
          <p className="text-[11px] text-zinc-300">
            {bucket.capacity.balance_count !== undefined
              ? `${bucket.capacity.balance_count} ${bucket.capacity.balance_unit_label ?? 'remaining'}`
              : (bucket.notes ?? caption ?? '—')}
          </p>
        ) : display === 'currency' ? (
          <CurrencyBody bucket={bucket} caption={caption} compact={compact} />
        ) : display === 'note' ? (
          <p className="text-[11px] text-zinc-400">{bucket.notes ?? caption ?? '—'}</p>
        ) : (
          <PercentBody
            bucket={bucket}
            caption={caption}
            compact={compact}
            status={status}
            windowHours={windowHours(spec, bucket)}
            detail={detail}
          />
        )}
      </div>
    </div>
  );
}

/**
 * Compact single-line row for a metered bucket (backup balance / prepaid
 * credits) on a card that also has plan windows. The number sits beside the
 * label instead of below it, keeping the row short enough that it stays above
 * the card's scroll fold. Cards whose only rows are metered keep WindowRow.
 */
function MeteredLine({ spec, bucket, compact }: { spec: CardLike; bucket: NormalizedQuotaBucket; compact?: boolean }) {
  const isUnavailable = Boolean(bucket.unavailable);
  const m = summarizeMetered(bucket.capacity);
  const label = labelOf(spec, bucket);
  const caption = m.limitLabel ?? windowFor(spec, bucket)?.limit_label;
  const headline = m.headline;
  const stat =
    headline.kind === 'balance'
      ? { value: formatUsd(headline.value), unit: undefined }
      : headline.kind === 'credits'
        ? { value: formatCredits(headline.value), unit: 'credits' }
        : headline.kind === 'spend'
          ? { value: formatUsd(headline.value), unit: 'spent' }
          : null;

  return (
    <div
      className={`flex items-center gap-2 border-t border-surface-700/50 first:border-t-0 first:pt-0 ${
        compact ? 'flex-wrap gap-x-2 py-1' : 'py-1.5'
      }`}
      title={`${label} — ${describeWindow(spec, bucket)}`}
    >
      <span
        className="shrink-0 text-xs font-medium text-zinc-200 cursor-help"
        title={`${label} — ${describeWindow(spec, bucket)}`}
      >
        {label}
      </span>
      {isUnavailable ? (
        <span
          className="min-w-0 truncate text-[11px] italic text-zinc-500"
          title={unavailableReason(bucket)}
        >
          {unavailableReason(bucket)}
        </span>
      ) : stat ? (
        <>
          <span
            className={`stat-num shrink-0 text-blue-300 ${
              compact ? 'text-base leading-none' : 'text-lg'
            }`}
          >
            {stat.value}
          </span>
          {stat.unit && (
            <span className="shrink-0 text-[9px] uppercase tracking-wider text-zinc-500">
              {stat.unit}
            </span>
          )}
          <Caption caption={caption} compact={compact} inline />
        </>
      ) : (
        <span className="min-w-0 truncate text-[11px] text-zinc-400">
          {caption ?? bucket.notes ?? '—'}
        </span>
      )}
    </div>
  );
}

function UsageTable({ models, compact }: { models: ProviderModels; compact?: boolean }) {
  const labelFor = (id: string): string => catalogLabelFor(models.catalog_labels, id);

  // Nothing used in 24h and no monthly total: the section would only say so.
  if (models.usage.length === 0 && !models.monthly) return null;

  return (
    <div className="mt-2 pt-2 border-t border-surface-700/50">
      <div className="flex items-center justify-between gap-2">
        <span className={LABEL_CLS}>Token usage</span>
        <span className="text-[10px] text-zinc-600">
          {plural(models.catalog.length, 'model')} ·{' '}
          {catalogSourceLabel(models.catalog_source)}
        </span>
      </div>

      {models.usage.length === 0 ? null : (
        <table className={`mt-1 w-full text-[11px] ${compact ? 'table-fixed' : ''}`}>
          <thead>
            <tr className={LABEL_CLS}>
              <th className="text-left font-normal">model</th>
              <th
                className={`text-right font-normal ${compact ? 'w-10' : 'w-12'}`}
                title="Tokens used in the last hour"
              >
                1h
              </th>
              <th
                className={`text-right font-normal ${compact ? 'w-10' : 'w-12'}`}
                title="Tokens used in the last 5 hours"
              >
                5h
              </th>
              <th
                className={`text-right font-normal ${compact ? 'w-11' : 'w-14'}`}
                title="Tokens used in the last 24 hours"
              >
                24h
              </th>
            </tr>
          </thead>
          <tbody>
            {models.usage.map((u) => (
              <tr key={u.model} className="border-t border-surface-700/40">
                <td
                  className={`py-1 pr-2 text-zinc-300 ${
                    compact ? 'break-words leading-tight' : 'truncate max-w-[9rem]'
                  }`}
                  title={u.model}
                >
                  {labelFor(u.model)}
                </td>
                <td
                  className={`py-1 pl-1 text-right font-mono text-zinc-400 ${compact ? 'text-[10px]' : ''}`}
                  title={tallyTitle(u.windows.h1)}
                >
                  {fmtTokensShort(u.windows.h1.total)}
                </td>
                <td
                  className={`py-1 pl-1 text-right font-mono text-zinc-300 ${compact ? 'text-[10px]' : ''}`}
                  title={tallyTitle(u.windows.h5)}
                >
                  {fmtTokensShort(u.windows.h5.total)}
                </td>
                <td
                  className={`py-1 pl-1 text-right font-mono text-zinc-200 ${compact ? 'text-[10px]' : ''}`}
                  title={tallyTitle(u.windows.h24)}
                >
                  {fmtTokensShort(u.windows.h24.total)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {models.monthly && (
        <div
          className="mt-2 text-[11px] text-zinc-400"
          title={`Total tokens recorded in ${models.monthly.period}`}
        >
          <span className="text-zinc-500">monthly {models.monthly.period}: </span>
          <span className="font-mono text-zinc-200">{fmtTokens(models.monthly.total_tokens)}</span>
          <span className="text-zinc-500">
            {' '}
            ·{' '}
            {models.monthly.models
              .slice(0, 2)
              .map((m) => `${shortModelId(m.model)} ${fmtTokens(m.tokens)}`)
              .join(', ')}
          </span>
        </div>
      )}

      {models.usage.length > 0 && models.note && (
        <p className="mt-2 text-[10px] text-zinc-600">{models.note}</p>
      )}
    </div>
  );
}

interface DragProps {
  dragging: boolean;
  isOver: boolean;
  onDragStart: () => void;
  onDragOver: () => void;
  onDrop: () => void;
  onDragEnd: () => void;
}

/** Actions offered by the card's hamburger menu. All callbacks are fire-and-
 *  forget: the parent owns the async work and reloads the dashboard. */
export interface CardRefreshInfo {
  /** Global default rate (what "Default" resolves to). */
  globalSeconds: number;
  /** Explicit per-card override, or null when inheriting the default. */
  overrideSeconds: number | null;
  configuredSeconds: number;
  /** Effective cadence right now (5 min while smart-quiet is active). */
  effectiveSeconds: number;
  quiet: boolean;
  onChange: (seconds: number | null) => void;
}

/** Per-card graph-range state + change handler (hamburger menu). */
export interface CardViewInfo {
  /** Global default range in seconds (what "Default" resolves to). */
  globalSeconds: number;
  /** Explicit per-card override, or null when inheriting the default. */
  overrideSeconds: number | null;
  /** Effective range right now (override ?? global). */
  effectiveSeconds: number;
  onChange: (seconds: number | null) => void;
}

/** Per-card alert-threshold state + change handler (hamburger menu). */
export interface CardAlertInfo {
  /** Global default threshold (what "Default" resolves to). */
  globalThreshold: number;
  /** Explicit per-card override, or null when inheriting the global value. */
  overrideThreshold: number | null;
  onChange: (pct: number | null) => void;
}

/** The card's ☰ pane props (see CardOptions). */
export type CardMenuProps = Omit<CardOptionsProps, 'refresh' | 'view' | 'alerts' | 'alias'>;

interface Props {
  spec: CardLike;
  account?: string;
  buckets: NormalizedQuotaBucket[];
  models?: ProviderModels;
  /** Token-rate series for the header sparkline. */
  pulse?: UsagePulseProvider;
  /** Per-card refresh-rate state + change handler (hamburger menu). */
  refresh?: CardRefreshInfo;
  /** Per-card graph-range state + change handler (hamburger menu). */
  view?: CardViewInfo;
  /** Per-card alert-threshold state + change handler (hamburger menu). */
  alerts?: CardAlertInfo;
  topRecommendation?: NormalizedQuotaBucket;
  /** "waiting for the scraper" hint when the card has no measurements yet. */
  pending?: boolean;
  drag?: DragProps;
  /** Hamburger actions (refresh / hide / edit / delete). */
  menu?: CardMenuProps;
  /** Narrow layout: tighter padding, wrapping headers, smaller table columns. */
  compact?: boolean;
  /** Settings -> Card style is Dials: percent windows show as gauges. */
  dials?: boolean;
  /** The card's alert threshold (% used), marked on each dial; null while alerts are off. */
  alertMark?: number | null;
  /** The account's display name and its editor in the ☰ pane. */
  alias?: CardAliasInfo;
}

export function ProviderCard({
  spec,
  account,
  buckets,
  models,
  pulse,
  refresh,
  view,
  alerts,
  topRecommendation,
  pending,
  drag,
  menu,
  compact,
  alias,
  dials,
  alertMark = null,
}: Props) {
  const lead = leadBucket(spec, buckets);
  const resetCredits = resetCreditsOf(buckets);
  const renewal = resolveRenewal(buckets, spec.billing);
  // Every reading older than STALE_READING_MS (or served from a cache) gets
  // one age note under the name; fresh cards say nothing (the title bar has
  // the update time).
  const staleAge = useMemo(() => {
    const now = Date.now();
    let worst: { label: string; ts: number } | null = null;
    for (const b of buckets) {
      if (b.unavailable) continue;
      const f = readingFreshness(b, now);
      const ts = Date.parse(b.last_updated);
      if (f.isStale && f.ageLabel && (!worst || ts < worst.ts)) worst = { label: `${f.isCached ? 'cached · ' : ''}${f.ageLabel}`, ts };
    }
    return worst?.label ?? null;
  }, [buckets]);
  const anyNext = buckets.some((b) => isNextPick(b, topRecommendation));
  const host = hostOf(spec.url);
  // Footer identity links to the company's own site when declared; a card that
  // only has a console URL still gets a working link rather than dead text.
  const companyName = spec.company || spec.label || host || spec.id;
  const companyHref = spec.website ?? spec.url;
  const companyHost = hostOf(companyHref);
  // Metered rows on a card that also has plan windows render as one compact
  // line (label and number side by side), so the backup balance stays above
  // the scroll fold without stealing width from the plan windows.
  const orderedBuckets = orderBuckets(spec, buckets);
  // A 5h session at 0% tells you nothing when the weekly cap is already spent:
  // the session has no headroom to use. Hide that row (per account, so a
  // multi-account card keeps sessions whose own weekly still has room).
  const visibleBuckets = visibleRows(orderedBuckets, () => spec, orderedBuckets);
  const hasNonCurrencyRows = orderedBuckets.some((b) => b.info_only || displayOf(spec, b) !== 'currency');

  // The whole card is draggable, but a drag that starts on a link, button or
  // the inner scrollbox must keep its native behaviour (click / scroll).
  const dragArmed = useRef(false);

  const leadStatus = lead ? statusOf(lead) : null;

  /** A window as its row: metered lines beside plan windows, else a full row. */
  const windowRow = (b: NormalizedQuotaBucket) =>
    !b.info_only && hasNonCurrencyRows && displayOf(spec, b) === 'currency' ? (
      <MeteredLine key={b.model_id} spec={spec} bucket={b} compact={compact} />
    ) : (
      <WindowRow
        key={b.model_id}
        spec={spec}
        bucket={b}
        isNext={isNextPick(b, topRecommendation)}
        compact={compact}
        hideLabel={!hasNonCurrencyRows && visibleBuckets.length === 1}
      />
    );

  const cardTop = anyNext ? 'card-top ring-2 ring-amber-400/70' : '';
  const accentBar = `before:absolute before:left-0 before:top-0 before:bottom-0 before:w-0.5 ${
    leadStatus?.accent ?? 'before:bg-zinc-600'
  }`;
  const dragState = drag
    ? drag.dragging
      ? 'opacity-40'
      : drag.isOver
        ? 'ring-2 ring-emerald-400/70'
        : ''
    : '';

  return (
    <article
      draggable={Boolean(drag)}
      onPointerDown={
        drag
          ? (e) => {
              const el = e.target as HTMLElement;
              // A scroll box that actually overflows keeps its native scroll
              // gesture; one that fits (most cards) still drags from anywhere.
              const scroller = el.closest<HTMLElement>('[data-no-drag]');
              const scrolling = Boolean(
                scroller && scroller.scrollHeight > scroller.clientHeight + 1,
              );
              dragArmed.current =
                !scrolling && !el.closest('a, button, input, select, textarea');
            }
          : undefined
      }
      onDragStart={
        drag
          ? (e) => {
              if (!dragArmed.current) {
                e.preventDefault();
                return;
              }
              e.dataTransfer.effectAllowed = 'move';
              // Some browsers refuse to start a drag without payload data.
              e.dataTransfer.setData('text/plain', cardKey(spec.id, account));
              drag.onDragStart();
            }
          : undefined
      }
      onDragEnd={
        drag
          ? () => {
              dragArmed.current = false;
              drag.onDragEnd();
            }
          : undefined
      }
      onDragOver={
        drag
          ? (e) => {
              e.preventDefault();
              e.dataTransfer.dropEffect = 'move';
              drag.onDragOver();
            }
          : undefined
      }
      onDrop={
        drag
          ? (e) => {
              e.preventDefault();
              drag.onDrop();
            }
          : undefined
      }
      className={`card relative overflow-hidden flex flex-col ${compact ? '!p-3' : '!py-3'} ${cardTop} ${accentBar} ${dragState} ${
        drag ? 'cursor-grab active:cursor-grabbing' : ''
      } before:content-[''] transition-[box-shadow,opacity]`}
    >
      {/* Top row is always provider (+ drag handle + pulse) on the left and the
          menu pinned right; wrapping stays inside the left group so the menu
          never moves off the upper-right corner on narrow cards. */}
      <header className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          {drag && (
            <span
              aria-hidden
              title="Drag to reorder the cards"
              className="shrink-0 text-zinc-600 hover:text-zinc-300 select-none leading-none text-sm tracking-tighter"
            >
              ⠿
            </span>
          )}
          <ProviderChip spec={spec} arrow host={host} className="min-w-0" />
          <PulseSparkline
            pulse={pulse}
            models={models}
            viewSeconds={view?.effectiveSeconds}
            refreshNote={
              refresh
                ? refresh.quiet
                  ? `quiet · every ${formatPulseRefresh(refresh.effectiveSeconds)}`
                  : `refreshing every ${formatPulseRefresh(refresh.effectiveSeconds)}`
                : undefined
            }
          />
        </div>
        {menu && <CardOptions {...menu} refresh={refresh} view={view} alerts={alerts} alias={alias} />}
      </header>

      {leadStatus && (
        <div className="mt-1 flex items-center gap-2">
          <StatusChip status={leadStatus} />
          {staleAge && (
            <span className="text-[10px] text-amber-300" title="The newest reading on this card is this old">
              {staleAge}
            </span>
          )}
        </div>
      )}

      {(alias?.value || account) && (
        <div
          className={`mt-1 truncate text-[10px] ${alias?.value ? 'font-medium text-zinc-200' : 'text-zinc-400'}`}
          title={account}
        >
          {alias?.value || account}
        </div>
      )}

      {renewal && <RenewalLine renewal={renewal} />}

      <div
        className={`mt-2 overflow-y-auto overscroll-contain pr-1 ${compact ? 'max-h-96' : 'max-h-80'}`}
        data-no-drag
      >
        {buckets.length === 0 ? (
          <p className="text-[11px] text-zinc-500 italic">
            {pending
              ? 'waiting for the scraper to report this card…'
              : 'no windows reported'}
          </p>
        ) : (
          groupDialRuns(visibleBuckets, (b) => Boolean(dials) && isDialWindow(spec, b)).map((item) =>
            Array.isArray(item) ? (
              // Dials: each run of percent windows, as many to a line as fit, centred.
              <div key={item.map((b) => b.model_id).join('|')} className="flex flex-wrap justify-center">
                {item.map((b) => (
                  <Dial key={b.model_id} spec={spec} bucket={b} isNext={isNextPick(b, topRecommendation)} alertMark={alertMark} />
                ))}
              </div>
            ) : (
              windowRow(item)
            ),
          )
        )}
      </div>

      {resetCredits.length > 0 && <ResetCredits credits={resetCredits} />}

      {models && <UsageTable models={models} compact={compact} />}

      <footer className="mt-auto pt-2 border-t border-surface-700/50 flex items-center justify-between gap-2 text-[10px] shrink-0">
        {companyHref ? (
          <a
            href={companyHref}
            target="_blank"
            rel="noopener noreferrer"
            title={`Open ${companyName} — ${companyHost}`}
            aria-label={`Open ${companyName} in a new tab (${companyHost})`}
            className="flex min-w-0 items-center gap-1.5 text-zinc-600 hover:text-zinc-300 transition-colors"
          >
            <ProviderLogo spec={spec} href={companyHref} />
            <span className="truncate">{companyName}</span>
          </a>
        ) : (
          <span className="flex min-w-0 items-center gap-1.5 text-zinc-600" title={spec.notes}>
            <ProviderLogo spec={spec} href={companyHref} />
            <span className="truncate">{companyName}</span>
          </span>
        )}
        {spec.url ? (
          <a
            href={spec.url}
            target="_blank"
            rel="noopener noreferrer"
            title={`Open the ${spec.label} console (${host}) in a new tab`}
            className="text-zinc-400 hover:text-zinc-100 transition-colors shrink-0"
          >
            open console ↗
          </a>
        ) : (
          <span className="text-zinc-700 shrink-0">no console url</span>
        )}
      </footer>
    </article>
  );
}
