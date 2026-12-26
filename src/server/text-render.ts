// =============================================================================
// Plain-text renderer for LLMQuota
// =============================================================================
// Three sections:
//   1. header + status summary (each status lists the providers behind it)
//   2. quota windows, grouped one block per provider
//   3. token usage per model over 1h / 5h / 24h
//
// ASCII grid (plus optional ANSI color) so it survives cmd.exe, PowerShell,
// git-bash, and `| less`.
//
//   curl -s http://127.0.0.1:8787/api/summary            # grouped table
//   curl -s 'http://127.0.0.1:8787/api/summary?color=1'  # with ANSI color
// =============================================================================

import { bucketStatus, bucketStatusLabel, unavailableReason } from '../lib/status.js';
import type { BucketStatus } from '../lib/status.js';
import { cardLabel, findCard } from '../cards/registry.js';
import { resolveRenewal } from '../cards/renewal.js';
import { summarizeMetered } from '../lib/metered.js';
import {
  catalogSourceLabel,
  fmtTokens,
  formatCredits,
  formatUsd,
  fmtPct,
  freePct,
  shortModelId,
} from '../lib/format.js';
import { resetCreditsOf } from '../lib/credits.js';
import { isNextPick } from '../lib/recommend.js';
import { formatDuration, formatResetLabel } from '../lib/time.js';
import { isMetered, isPlanRow, orderBuckets, windowLabel } from '../lib/windows.js';
import { summarizeState } from './summary.js';
import { APP_NAME, APP_VERSION_LABEL } from '../version.js';
import { modelKey } from '../types/quota.js';
import type {
  NormalizedQuotaBucket,
  Provider,
  ProviderModels,
  QuotaStateFile,
} from '../types/quota.js';

const ROW = { window: 16, risk: 11, used: 7, bar: 12, reset: 9 };

const ANSI_RESET = '\x1b[0m';
const STATUS_COLOR: Record<BucketStatus, string> = {
  unavailable: '\x1b[1;90m',
  cooldown: '\x1b[1;91m',
  metered: '\x1b[1;34m',
  info: '\x1b[36m',
  CRITICAL: '\x1b[1;91m',
  HIGH: '\x1b[1;33m',
  MODERATE: '\x1b[1;32m',
  LOW: '\x1b[1;34m',
  NONE: '\x1b[1;90m',
};

const WIDTH = 94;

function pad(value: string, width: number, align: 'left' | 'right' = 'left'): string {
  const chars = [...value];
  const s = chars.length > width ? `${chars.slice(0, width - 1).join('')}…` : value;
  return align === 'right' ? s.padStart(width) : s.padEnd(width);
}

function formatAge(iso: string): string {
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return 'unknown';
  return `${formatDuration(Math.max(0, Math.round((Date.now() - ts) / 1000)))} ago`;
}

/** "2026-10-22" for an ISO timestamp, or "—". */
function formatDate(iso: string | undefined): string {
  if (!iso) return '—';
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return iso;
  return new Date(ts).toISOString().slice(0, 10);
}

/** Local calendar date — billing days are local, not UTC instants. */
function formatLocalDate(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** "in 3d 2h" / "expired" for an ISO timestamp. */
function formatUntil(iso: string | undefined): string {
  if (!iso) return 'no expiry';
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return iso;
  const seconds = Math.round((ts - Date.now()) / 1000);
  return seconds > 0 ? `in ${formatDuration(seconds)}` : 'expired';
}

function capacityBar(usedPct: number, width = 10): string {
  const clamped = Math.min(100, Math.max(0, usedPct));
  const filled = Math.round((clamped / 100) * width);
  return `[${'#'.repeat(filled)}${'-'.repeat(width - filled)}]`;
}

const statusLabel = (b: NormalizedQuotaBucket): string => bucketStatusLabel(bucketStatus(b));

function meteredValue(b: NormalizedQuotaBucket): string {
  const m = summarizeMetered(b.capacity);
  const suffix = m.limitLabel ? ` · ${m.limitLabel}` : '';
  if (m.balanceUsd !== null && m.spendUsd !== null) {
    const period = m.spendPeriod ? ` (${m.spendPeriod})` : '';
    return `${formatUsd(m.balanceUsd)} available · ${formatUsd(m.spendUsd)} spent${period}${suffix}`;
  }
  if (m.balanceUsd !== null) return `${formatUsd(m.balanceUsd)} balance${suffix}`;
  if (m.credits !== null) return `${formatCredits(m.credits)} credits${suffix}`;
  if (m.spendUsd !== null) {
    const period = m.spendPeriod ? ` (${m.spendPeriod})` : '';
    return `${formatUsd(m.spendUsd)} spent${period}${suffix}`;
  }
  return m.limitLabel ?? '—';
}

function rowFor(b: NormalizedQuotaBucket, isNext: boolean, color: boolean): string {
  const label = pad(windowLabel(findCard(b.provider), b) || b.model_id, ROW.window);
  const nextTag = isNext ? '  <== NEXT' : '';

  if (b.unavailable) {
    return `  ${label}  ${pad('UNAVAILABLE', ROW.risk)}  ${unavailableReason(b)}${nextTag}`;
  }

  const status = bucketStatus(b);
  const statusCell = pad(statusLabel(b), ROW.risk);
  const painted = color ? `${STATUS_COLOR[status]}${statusCell}${ANSI_RESET}` : statusCell;

  if (b.info_only) {
    const value = b.capacity.balance_count !== undefined
      ? `${b.capacity.balance_count} ${b.capacity.balance_unit_label ?? 'remaining'}`
      : (b.notes ?? b.capacity.limit_label ?? 'informational');
    return `  ${label}  ${painted}  ${value}${nextTag}`;
  }

  if (isMetered(b)) {
    return `  ${label}  ${painted}  ${meteredValue(b)}${nextTag}`;
  }

  const used = pad(fmtPct(b.capacity.used_pct), ROW.used, 'right');
  const bar = capacityBar(b.capacity.used_pct);
  const reset = pad(formatResetLabel(b.capacity), ROW.reset, 'right');
  return `  ${label}  ${painted}  ${used} ${bar} ${reset}  ${b.capacity.limit_label ?? ''}${nextTag}`;
}

/** "Kimi, ChatGPT" or "—". Labels come from the card registry. */
function providerNames(providers: Provider[]): string {
  if (providers.length === 0) return '—';
  return providers.map((p) => cardLabel(p)).join(', ');
}

function usageSection(pm: ProviderModels): string[] {
  const out: string[] = [];
  const label = pm.account ? `${cardLabel(pm.provider)} · ${pm.account}` : cardLabel(pm.provider);
  const srcLabel = catalogSourceLabel(pm.catalog_source, true);

  out.push('');
  out.push(`${label.toUpperCase()}  (${pm.catalog.length} model${pm.catalog.length === 1 ? '' : 's'} · ${srcLabel})`);

  if (pm.usage.length === 0) {
    const last = pm.last_activity
      ? `logs last written ${pm.last_activity.slice(0, 10)}`
      : undefined;
    out.push(
      `  ${['no usage in the last 24h', last, pm.note].filter(Boolean).join(' · ')}`,
    );
  } else {
    out.push(`  ${pad('model', 26)} ${pad('1h', 10, 'right')} ${pad('5h', 10, 'right')} ${pad('24h', 11, 'right')}  reqs(24h)`);
    for (const u of pm.usage) {
      out.push(
        `  ${pad(u.model, 26)} ${pad(fmtTokens(u.windows.h1.total), 10, 'right')} ` +
          `${pad(fmtTokens(u.windows.h5.total), 10, 'right')} ${pad(fmtTokens(u.windows.h24.total), 11, 'right')}  ` +
          `${u.windows.h24.requests}`,
      );
    }
    // Models in the catalog that saw no traffic — summarised, not listed.
    const usedKeys = new Set(pm.usage.map((u) => modelKey(u.model)));
    const unusedCatalog = pm.catalog.filter((c) => !usedKeys.has(modelKey(c)));
    if (unusedCatalog.length > 0) {
      out.push(`  (+${unusedCatalog.length} catalog model${unusedCatalog.length === 1 ? '' : 's'} with no traffic: ${unusedCatalog.slice(0, 4).join(', ')}${unusedCatalog.length > 4 ? ', …' : ''})`);
    }
  }

  if (pm.monthly) {
    out.push(
      `  monthly (${pm.monthly.period}): ${fmtTokens(pm.monthly.total_tokens)} tokens · ` +
        `${pm.monthly.models.map((m) => `${shortModelId(m.model)} ${fmtTokens(m.tokens)}`).slice(0, 4).join(', ')}`,
    );
  }
  if (pm.usage.length > 0 && pm.note) out.push(`  note: ${pm.note}`);
  return out;
}

export function renderQuotaText(state: QuotaStateFile, opts: { color?: boolean } = {}): string {
  const color = opts.color ?? false;
  const s = summarizeState(state);
  const buckets = s.countedBuckets;
  const top = s.topRecommendation;
  const order = s.providers;

  const rule = '='.repeat(WIDTH);
  const lines: string[] = [];

  lines.push(`${APP_NAME.toUpperCase()}  ·  Multi-LLM Fleet  ·  ${APP_VERSION_LABEL}`);
  lines.push(rule);
  lines.push(
    `source: ${state.source}    generated: ${state.generated_at} (${formatAge(state.generated_at)})    ` +
      `providers: ${order.length}    windows: ${buckets.length}`,
  );
  lines.push('');
  lines.push(`PROVIDERS    ${providerNames(order)}`);
  lines.push(`CRITICAL     ${providerNames(s.critical.providers)}`);
  lines.push(`HIGH         ${providerNames(s.high.providers)}`);
  lines.push(`COOLDOWN     ${providerNames(s.exhausted.providers)}`);
  // Cooled-down plans that can still be used by paying: extra usage, credits,
  // or a booster wallet must be enabled *and* funded.
  lines.push(`PAID BACKUP  ${providerNames(s.backup.providers)}`);
  lines.push(`METERED      ${providerNames(s.metered.providers)}`);
  lines.push(`UNAVAILABLE  ${providerNames(s.unavailable.providers)}`);

  // ---- Quota windows -------------------------------------------------------
  lines.push('');
  lines.push('-- quota windows ' + '-'.repeat(WIDTH - 18));
  for (const provider of order) {
    const providerRows = buckets.filter((b) => b.provider === provider);
    if (providerRows.length === 0) continue;
    const accounts = [...new Set(providerRows.map((b) => b.account ?? ''))];

    for (const account of accounts) {
      const rows = orderBuckets(
        findCard(provider),
        providerRows.filter((b) => (b.account ?? '') === account),
      );
      const anyNext = rows.some((r) => isNextPick(r, top));
      const names = providerNames([provider]);
      const accountTag = account ? ` · ${account}` : '';
      lines.push('');
      lines.push(`${names.toUpperCase()}${accountTag}  (${provider})${anyNext ? '   * has next pick' : ''}`);
      const url = findCard(provider)?.url;
      if (url) lines.push(`  ${url}`);

      // Billing date: provider-reported (ChatGPT) or declared on the card.
      const renewal = resolveRenewal(rows, findCard(provider)?.billing);
      if (renewal) {
        const when = Date.parse(renewal.at) > Date.now() ? formatUntil(renewal.at) : 'past due';
        lines.push(
          `  ${renewal.auto_renew === false ? 'ends' : 'renews'} ${formatLocalDate(renewal.at)} (${when})` +
            `${renewal.cycle ? ` · ${renewal.cycle}` : ''}`,
        );
      } else if (rows.some(isPlanRow)) {
        // Never leave a plan card silently date-less.
        lines.push('  renewal date not set');
      }

      for (const b of rows) lines.push(rowFor(b, isNextPick(b, top), color));

      const credits = resetCreditsOf(rows);
      if (credits.length > 0) {
        lines.push(`  usage-limit resets: ${credits.length} available`);
        for (const c of credits) {
          lines.push(
            `    ${pad(c.title ?? 'Rate-limit reset', 30)} expires ${formatDate(c.expires_at)} (${formatUntil(c.expires_at)})`,
          );
        }
      }
    }
  }

  // ---- Usage ---------------------------------------------------------------
  lines.push('');
  lines.push('-- token usage per model (rolling 1h / 5h / 24h) ' + '-'.repeat(WIDTH - 48));
  for (const pm of state.provider_models ?? []) {
    if (s.hidden.has(pm.provider)) continue;
    lines.push(...usageSection(pm));
  }

  lines.push('');
  lines.push(rule);
  lines.push(
    `summary: ${buckets.length} windows · ${s.critical.count} critical · ` +
      `${s.high.count} high · ${s.exhausted.count} cooldown · ` +
      `${buckets.filter((b) => b.unavailable).length} unavailable · ${s.metered.count} metered`,
  );

  if (top) {
    const detail =
      isMetered(top)
        ? meteredValue(top)
        : `${fmtPct(freePct(top.capacity.used_pct))} free, resets in ${formatResetLabel(top.capacity)}`;
    lines.push(`next   : -> ${top.display_name ?? top.model_id} (${top.provider}) — ${statusLabel(top)}, ${detail}`);
  } else {
    lines.push('next   : no routable window — everything is exhausted or unavailable');
  }

  lines.push('');
  lines.push('(JSON: /api/quota-state   ·   text: /api/quota-state?format=text or /api/summary   ·   color: add &color=1)');

  return lines.join('\n') + '\n';
}

/** True when the client wants text instead of JSON. */
export function wantsText(req: {
  query: Record<string, unknown>;
  headers: Record<string, unknown>;
}): boolean {
  const fmt = String(req.query.format ?? '').toLowerCase();
  if (fmt === 'text' || fmt === 'txt' || fmt === 'plain') return true;
  if (fmt === 'json') return false;
  const accept = String(req.headers.accept ?? '');
  return accept.includes('text/plain') && !accept.includes('application/json');
}

export function wantsColor(req: { query: Record<string, unknown> }): boolean {
  const c = String(req.query.color ?? '').toLowerCase();
  return c === '1' || c === 'true' || c === 'yes';
}
