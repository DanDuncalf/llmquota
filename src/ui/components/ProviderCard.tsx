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
import type {
  NormalizedQuotaBucket,
  ProviderModels,
  TokenTally,
  UsageResetCredit,
} from '../../types/quota.js';
import { CapacityBar } from './CapacityBar.js';
import { CountdownTimer } from './CountdownTimer.js';
import { resolveRenewal } from '../../cards/renewal.js';
import type { ResolvedRenewal } from '../../cards/renewal.js';
import { fmtTokens, paletteOf, statusMeta } from '../lib/meta.js';
import { modelKey } from '../../types/quota.js';
import { summarizeMetered } from '../../lib/metered.js';
import { formatDuration } from '../../lib/time.js';
import { classifyWindow, isSuppressedWindow, orderBuckets } from '../../lib/windows.js';
import {
  describeWindow,
  displayOf,
  hostOf,
  labelOf,
  leadBucket,
  windowFor,
} from '../lib/specs.js';
import type { CardLike } from '../lib/specs.js';

/** Expanded catalogs taller than this get their own scrollbox. */
const CATALOG_SCROLL_THRESHOLD = 9;

function formatUsd(n: number | null | undefined): string {
  if (n == null) return '—';
  // Exactly zero is a real, common balance (a drained wallet) — show $0.00,
  // not the four-decimal form used for sub-cent tail balances.
  if (n === 0) return '$0.00';
  if (n < 0.01) return `$${n.toFixed(4)}`;
  return `$${n.toFixed(2)}`;
}

function formatCredits(n: number | null | undefined): string {
  if (n == null) return '—';
  return Number.isInteger(n) ? n.toLocaleString() : n.toFixed(2);
}

/**
 * Favicon candidates for the footer logo, in preference order: the provider's
 * own domain first, then the Google favicon service as a last resort (some
 * sites, e.g. chatgpt.com, only publish their icon at a hashed CDN path).
 * A failed candidate simply advances to the next one.
 */
function faviconCandidates(spec: CardLike): string[] {
  // Prefer the company site (the logo sits next to the company name and links
  // there); consoles live on product domains like claude.ai / chatgpt.com.
  const href = spec.website ?? spec.url;
  if (!href) return [];
  try {
    const { origin, host } = new URL(href);
    return [
      `${origin}/favicon.ico`,
      `${origin}/favicon.svg`,
      `https://www.google.com/s2/favicons?sz=64&domain=${encodeURIComponent(host)}`,
    ];
  } catch {
    return [];
  }
}

/** Small provider mark next to the footer's domain label. */
function ProviderLogo({ spec }: { spec: CardLike }) {
  const sources = useMemo(
    () => faviconCandidates(spec),
    [spec.website, spec.url, spec.id],
  );
  const [index, setIndex] = useState(0);
  useEffect(() => setIndex(0), [sources]);
  const src = sources[index];
  if (!src) return null;
  return (
    <img
      key={src}
      src={src}
      alt=""
      aria-hidden="true"
      loading="lazy"
      decoding="async"
      referrerPolicy="no-referrer"
      onError={() => setIndex((i) => i + 1)}
      className="h-3.5 w-3.5 shrink-0 rounded-[3px] object-contain opacity-80"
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

/** Merge banked reset credits across the card's buckets (dedupe by id), soonest first. */
function resetCreditsOf(buckets: NormalizedQuotaBucket[]): UsageResetCredit[] {
  const byId = new Map<string, UsageResetCredit>();
  for (const b of buckets) for (const c of b.reset_credits ?? []) byId.set(c.id, c);
  return [...byId.values()].sort((a, b) => {
    const at = a.expires_at ? Date.parse(a.expires_at) : Number.POSITIVE_INFINITY;
    const bt = b.expires_at ? Date.parse(b.expires_at) : Number.POSITIVE_INFINITY;
    return at - bt;
  });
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
  const sameYear = when.getFullYear() === new Date().getFullYear();
  const date = when.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    ...(sameYear ? {} : { year: 'numeric' as const }),
  });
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
    <div className="mt-3 pt-3 border-t border-surface-700/50">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[10px] uppercase tracking-wider text-zinc-500">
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
  const sameYear = when.getFullYear() === new Date().getFullYear();
  const date = when.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    ...(sameYear ? {} : { year: 'numeric' as const }),
  });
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

/** Shown on plan cards with no date: never leave the user guessing. */
function NoRenewal({ onEdit }: { onEdit?: () => void }) {
  return (
    <div
      className="mt-1 flex items-baseline gap-1 text-[10px] text-zinc-600"
      title="Set the billing date in Cards → Edit"
    >
      <span aria-hidden>⟳</span>
      <span>renewal date not set</span>
      {onEdit && (
        <button
          type="button"
          onClick={onEdit}
          title="Set this card's billing date in the card editor"
          className="text-accent-400 hover:text-accent-500 transition-colors"
        >
          set
        </button>
      )}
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
            <span className="text-[10px] uppercase tracking-wider text-zinc-500">
              prepaid credits
            </span>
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
            <span className="text-[10px] uppercase tracking-wider text-zinc-500">credits</span>
          </div>
          {caption && (
            <div
              className={`mt-0.5 text-[10px] text-zinc-500 ${
                compact ? 'leading-snug' : 'truncate'
              }`}
              title={caption}
            >
              {caption}
            </div>
          )}
        </>
      ) : hasBalance || hasSpend ? (
        <>
          <div className="flex items-baseline justify-between">
            <span className={compact ? 'stat-num text-base leading-none text-blue-300' : 'stat-num text-lg text-blue-300'}>
              {formatUsd(hasBalance ? balance : spend)}
            </span>
            <span className="text-[10px] uppercase tracking-wider text-zinc-500">
              {hasBalance ? 'balance' : 'spent'}
            </span>
          </div>
          {caption && (
            <div
              className={`mt-0.5 text-[10px] text-zinc-500 ${
                compact ? 'leading-snug' : 'truncate'
              }`}
              title={caption}
            >
              {caption}
            </div>
          )}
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
}: {
  bucket: NormalizedQuotaBucket;
  caption?: string;
  compact?: boolean;
  /** Declared window length, used when the scraper omitted limit_window_hours. */
  windowHours?: number;
  /** Hover explanation of the window (from describeWindow). */
  detail?: string;
}) {
  // Position of "now" inside a rolling window: reset_in_seconds is the time
  // left, so the elapsed share is 1 - remaining/window_length.
  const windowSeconds =
    (bucket.capacity.limit_window_hours ?? windowHours ?? 0) * 3600;
  const elapsedPct =
    windowSeconds > 0
      ? ((windowSeconds - bucket.capacity.reset_in_seconds) / windowSeconds) * 100
      : undefined;

  return (
    <>
      <CapacityBar used_pct={bucket.capacity.used_pct} elapsed_pct={elapsedPct} detail={detail} />
      <div className={`flex items-baseline justify-between text-[11px] ${compact ? 'mt-1' : 'mt-1.5'}`}>
        <span className="text-zinc-300">
          <span className={compact ? 'stat-num text-xl leading-none text-zinc-100' : 'stat-num text-zinc-100'}>
            {bucket.capacity.used_pct.toFixed(1)}
          </span>
          <span className="text-zinc-500"> % used</span>
        </span>
        <span className="text-zinc-500">
          resets{' '}
          <CountdownTimer
            reset_in_seconds={bucket.capacity.reset_in_seconds}
            resets_at={bucket.capacity.resets_at}
            className="text-zinc-300"
          />
        </span>
      </div>
      {caption && (
        <div
          className={`mt-0.5 text-[10px] text-zinc-500 ${
            compact ? 'leading-snug' : 'truncate'
          }`}
          title={caption}
        >
          {caption}
        </div>
      )}
    </>
  );
}

function WindowRow({
  spec,
  bucket,
  isNext,
  compact,
}: {
  spec: CardLike;
  bucket: NormalizedQuotaBucket;
  isNext: boolean;
  compact?: boolean;
}) {
  const isUnavailable = Boolean(bucket.unavailable);
  const isExhausted = bucket.routing_priority === 999 && !isUnavailable;
  const status = statusMeta(bucket.waste_risk, bucket.tier_type, isExhausted, isUnavailable);
  const display = displayOf(spec, bucket);
  const label = labelOf(spec, bucket);
  const detail = describeWindow(spec, bucket);
  const caption = bucket.capacity.limit_label ?? windowFor(spec, bucket)?.limit_label;

  return (
    <div
      className="py-2.5 border-t border-surface-700/50 first:border-t-0 first:pt-0"
      title={`${label} — ${detail}`}
    >
      <div className={`flex items-center justify-between gap-2 ${compact ? 'flex-wrap' : ''}`}>
        <span className="text-xs font-medium text-zinc-200 truncate cursor-help" title={`${label} — ${detail}`}>
          {label}
        </span>
        <div className="flex items-center gap-1.5 shrink-0">
          {isNext && (
            <span
              title="Highest routing priority right now"
              className="chip bg-amber-400/20 text-amber-200 border border-amber-400/50 !px-1.5 !py-0"
            >
              ★ NEXT
            </span>
          )}
          <span className={`chip ${status.chip} !px-2 !py-0.5`} title={`${status.description} · ${detail}`}>
            <span aria-hidden>{status.emoji}</span>
            {status.label}
          </span>
        </div>
      </div>

      <div className="mt-2">
        {isUnavailable ? (
          <p className="text-[11px] text-zinc-500 italic">
            {bucket.unavailable_reason ?? bucket.notes ?? 'unavailable'}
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
            windowHours={windowFor(spec, bucket)?.hours}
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
        compact ? 'flex-wrap gap-x-2 py-2' : 'py-2.5'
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
          title={bucket.unavailable_reason ?? bucket.notes ?? undefined}
        >
          {bucket.unavailable_reason ?? bucket.notes ?? 'unavailable'}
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
          {caption && (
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
          )}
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
  const [showCatalog, setShowCatalog] = useState(false);

  const usedKeys = new Set(models.usage.map((u) => modelKey(u.model)));
  const noTraffic = models.catalog.filter((m) => !usedKeys.has(modelKey(m)));

  // Provider-supplied labels (e.g. "K2.8 Preview"), keyed directly and by the
  // normalized model key so prefixed log ids resolve too ("kimi-code/k3").
  const catalogLabels = models.catalog_labels ?? {};
  const labelByKey = new Map<string, string>();
  for (const [id, label] of Object.entries(catalogLabels)) labelByKey.set(modelKey(id), label);
  const labelFor = (id: string): string =>
    catalogLabels[id] ?? labelByKey.get(modelKey(id)) ?? id;

  const lastActivity = models.last_activity
    ? `${Math.max(
        0,
        Math.round((Date.now() - Date.parse(models.last_activity)) / 86400000),
      )}d ago`
    : undefined;

  return (
    <div className="mt-3 pt-3 border-t border-surface-700/50">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[10px] uppercase tracking-wider text-zinc-500">Token usage</span>
        <span className="text-[10px] text-zinc-600">
          {models.catalog.length} model{models.catalog.length === 1 ? '' : 's'} ·{' '}
          {models.catalog_source === 'provider_api'
            ? 'provider API'
            : models.catalog_source === 'local_config'
              ? 'local config'
              : models.catalog_source === 'mixed'
                ? 'API + observed'
                : models.catalog_source === 'observed'
                  ? 'observed'
                  : 'no catalog'}
        </span>
      </div>

      {models.usage.length === 0 ? (
        <p className="mt-2 text-[11px] text-zinc-500 italic truncate" title={models.note}>
          no usage in the last 24h
          {lastActivity ? ` · logs last written ${lastActivity}` : ''}
          {models.note ? ` · ${models.note}` : ''}
        </p>
      ) : (
        <table className={`mt-2 w-full text-[11px] ${compact ? 'table-fixed' : ''}`}>
          <thead>
            <tr className="text-[10px] uppercase tracking-wider text-zinc-500">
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
                  {fmtTokens(u.windows.h1.total)}
                </td>
                <td
                  className={`py-1 pl-1 text-right font-mono text-zinc-300 ${compact ? 'text-[10px]' : ''}`}
                  title={tallyTitle(u.windows.h5)}
                >
                  {fmtTokens(u.windows.h5.total)}
                </td>
                <td
                  className={`py-1 pl-1 text-right font-mono text-zinc-200 ${compact ? 'text-[10px]' : ''}`}
                  title={tallyTitle(u.windows.h24)}
                >
                  {fmtTokens(u.windows.h24.total)}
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
              .map((m) => `${m.model.replace(/^.*\//, '')} ${fmtTokens(m.tokens)}`)
              .join(', ')}
          </span>
        </div>
      )}

      {/* Only offer the full catalog when it adds rows. When every catalog
          model already has a usage row, "Show all" would just repeat the
          table — and for an observed catalog that is always the case. */}
      {noTraffic.length > 0 && (
        <>
          <button
            onClick={() => setShowCatalog((v) => !v)}
            title={showCatalog ? 'Hide the full model catalog' : 'Show every model the provider offers'}
            className="mt-2 text-[11px] text-zinc-500 hover:text-zinc-300 transition-colors"
          >
            {showCatalog ? '▾' : '▸'} {showCatalog ? 'Hide' : 'Show'} all {models.catalog.length}{' '}
            models
            {noTraffic.length > 0 && ` (${noTraffic.length} no traffic)`}
          </button>
          {showCatalog && (
            <div
              className={`mt-1.5 flex flex-wrap gap-1 ${
                models.catalog.length > CATALOG_SCROLL_THRESHOLD
                  ? 'max-h-40 overflow-y-auto pr-1'
                  : ''
              }`}
              data-no-drag
            >
              {models.catalog.map((m) => {
                const label = catalogLabels[m];
                const used = usedKeys.has(modelKey(m));
                return (
                  <span
                    key={m}
                    className={`chip !px-1.5 !py-0 text-[10px] ${
                      used
                        ? 'bg-emerald-500/15 text-emerald-300 border border-emerald-500/40'
                        : 'bg-zinc-700/30 text-zinc-400 border border-zinc-600/40'
                    }`}
                    title={
                      label
                        ? `${label} · ${m} · ${used ? 'used in the last 24h' : 'no traffic in the last 24h'}`
                        : used
                          ? 'used in the last 24h'
                          : 'no traffic in the last 24h'
                    }
                  >
                    {label ?? m}
                  </span>
                );
              })}
            </div>
          )}
        </>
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
export interface CardMenuProps {
  busy: boolean;
  onRefresh: () => void;
  onHide: () => void;
  onEdit: () => void;
  /** Absent for shipped cards: their JSON is a git-tracked default, so the
   *  dashboard only allows hiding them. */
  onDelete?: () => void;
}

/** "☰" dropdown pinned to the card header. Closes on outside pointer-down. */
function CardMenu({ busy, onRefresh, onHide, onEdit, onDelete }: CardMenuProps) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', close);
    return () => document.removeEventListener('pointerdown', close);
  }, [open]);

  const itemCls =
    'block w-full text-left px-3 py-1.5 text-[11px] text-zinc-300 hover:bg-surface-700 hover:text-zinc-100 transition-colors disabled:opacity-40';
  const run = (fn: () => void) => () => {
    setOpen(false);
    fn();
  };

  return (
    <div ref={ref} className="relative shrink-0" onClick={(e) => e.stopPropagation()}>
      <button
        onClick={() => setOpen((v) => !v)}
        disabled={busy}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label="Card actions"
        title="Card actions"
        className="px-1.5 py-0.5 text-sm leading-none rounded border border-surface-700 text-zinc-500 hover:text-zinc-200 hover:bg-surface-700 transition-colors disabled:opacity-40"
      >
        {busy ? '…' : '☰'}
      </button>
      {open && (
        <div
          role="menu"
          className="absolute right-0 top-full mt-1 z-30 min-w-[8.5rem] rounded-md border border-surface-600 bg-surface-800 shadow-lg shadow-black/40 py-1"
        >
          <button role="menuitem" className={itemCls} disabled={busy} onClick={run(onRefresh)}>
            ↻ Refresh
          </button>
          <button role="menuitem" className={itemCls} disabled={busy} onClick={run(onHide)}>
            Hide
          </button>
          <button role="menuitem" className={itemCls} disabled={busy} onClick={run(onEdit)}>
            Edit
          </button>
          {onDelete && (
            <button
              role="menuitem"
              className={`${itemCls} text-red-300 hover:text-red-200 hover:bg-red-500/10`}
              disabled={busy}
              onClick={run(onDelete)}
            >
              Delete
            </button>
          )}
        </div>
      )}
    </div>
  );
}

interface Props {
  spec: CardLike;
  account?: string;
  buckets: NormalizedQuotaBucket[];
  models?: ProviderModels;
  topRecommendationId: string | undefined;
  /** "waiting for the scraper" hint when the card has no measurements yet. */
  pending?: boolean;
  drag?: DragProps;
  /** Hamburger actions (refresh / hide / edit / delete). */
  menu?: CardMenuProps;
  /** Narrow layout: tighter padding, wrapping headers, smaller table columns. */
  compact?: boolean;
}

export function ProviderCard({
  spec,
  account,
  buckets,
  models,
  topRecommendationId,
  pending,
  drag,
  menu,
  compact,
}: Props) {
  const palette = paletteOf(spec.palette);
  const lead = leadBucket(spec, buckets);
  const resetCredits = resetCreditsOf(buckets);
  const renewal = resolveRenewal(buckets, spec.billing);
  // Metered/prepaid cards have no renewal to report — say nothing rather than
  // nagging. Every card with a plan window gets a date or an explicit "not set".
  const tracksRenewal = buckets.some((b) => b.tier_type !== 'metered');
  const anyNext = buckets.some((b) => b.model_id === topRecommendationId);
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
  const visibleBuckets = orderedBuckets.filter(
    (b) => !isSuppressedWindow(spec, b, orderedBuckets),
  );
  const hasPlanWindows = orderedBuckets.some((b) => displayOf(spec, b) !== 'currency');
  // The header count must match the rows actually rendered: a window can be
  // reported but suppressed (0%-used 5h behind a spent weekly cap), and
  // counting it made the header disagree with the card body.
  const windowCount = visibleBuckets.length;
  // Meter-only cards (DeepInfra, DeepSeek) already label their single row
  // METERED STANDBY; repeating the same chip in the header says nothing.
  const hasPlanBuckets = buckets.some((b) => b.tier_type !== 'metered');

  // The whole card is draggable, but a drag that starts on a link, button or
  // the inner scrollbox must keep its native behaviour (click / scroll).
  const dragArmed = useRef(false);

  const leadStatus = lead
    ? statusMeta(
        lead.waste_risk,
        lead.tier_type,
        lead.routing_priority === 999 && !lead.unavailable,
        Boolean(lead.unavailable),
      )
    : null;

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
              e.dataTransfer.setData('text/plain', `${spec.id}:${account ?? ''}`);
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
      className={`card relative overflow-hidden flex flex-col ${compact ? '!p-3' : ''} ${cardTop} ${accentBar} ${dragState} ${
        drag ? 'cursor-grab active:cursor-grabbing' : ''
      } before:content-[''] transition-[box-shadow,opacity]`}
    >
      <header className={`flex items-center justify-between gap-2 ${compact ? 'flex-wrap' : ''}`}>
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
          {spec.url ? (
            <a
              href={spec.url}
              target="_blank"
              rel="noopener noreferrer"
              title={`Open ${spec.label} — ${host}`}
              aria-label={`Open ${spec.label} console in a new tab (${host})`}
              className={`chip ${palette.badge} hover:brightness-125 focus:outline-none focus:ring-2 focus:ring-white/30 transition`}
            >
              {spec.label}
              <span aria-hidden className="ml-1 opacity-60">
                ↗
              </span>
            </a>
          ) : (
            <span className={`chip ${palette.badge}`} title={spec.notes}>
              {spec.label}
            </span>
          )}
          <span
            title={`${windowCount} quota window${windowCount === 1 ? '' : 's'} shown for this card`}
            className="text-[10px] uppercase tracking-wider text-zinc-500"
          >
            {windowCount} window{windowCount === 1 ? '' : 's'}
          </span>
        </div>
        {leadStatus && hasPlanBuckets && (
          <span className={`chip ${leadStatus.chip} shrink-0`} title={leadStatus.description}>
            <span aria-hidden>{leadStatus.emoji}</span>
            {leadStatus.label}
          </span>
        )}
        {menu && <CardMenu {...menu} />}
      </header>

      {account && (
        <div className="mt-1 text-[10px] text-zinc-400 truncate" title={account}>
          {account}
        </div>
      )}

      {renewal ? (
        <RenewalLine renewal={renewal} />
      ) : tracksRenewal ? (
        <NoRenewal onEdit={menu?.onEdit} />
      ) : null}

      <div
        className={`mt-3 overflow-y-auto overscroll-contain pr-1 ${compact ? 'max-h-96' : 'max-h-80'}`}
        data-no-drag
      >
        {buckets.length === 0 ? (
          <p className="text-[11px] text-zinc-500 italic">
            {pending
              ? 'waiting for the scraper to report this card…'
              : 'no windows reported'}
          </p>
        ) : (
          visibleBuckets.map((b) =>
            hasPlanWindows && displayOf(spec, b) === 'currency' ? (
              <MeteredLine key={b.model_id} spec={spec} bucket={b} compact={compact} />
            ) : (
              <WindowRow
                key={b.model_id}
                spec={spec}
                bucket={b}
                isNext={b.model_id === topRecommendationId}
                compact={compact}
              />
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
            <ProviderLogo spec={spec} />
            <span className="truncate">{companyName}</span>
          </a>
        ) : (
          <span className="flex min-w-0 items-center gap-1.5 text-zinc-600" title={spec.notes}>
            <ProviderLogo spec={spec} />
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
