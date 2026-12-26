// =============================================================================
// Normalization + query
// =============================================================================
// Turns the dashboard's quota-state shape into the compact JSON an agent can
// reason about:
//
//   dollars_left      prepaid balance in USD (DeepSeek), null when unknown
//   five_hour         used/remaining % + reset for the 5-hour session window
//   weekly            used/remaining % + reset for the weekly window
//   windows           every other window the provider reports
//   models            per-model token usage over 1h / 5h / 24h
//
// Input types are deliberately loose (Partial) so a slightly older state.json
// still answers rather than throwing.
// =============================================================================

import type { NormalizedQuotaBucket, Provider, QuotaRenewal, TierType, WasteRiskLevel, ActiveAlert, QuotaStateFile } from '../types/quota.js';
import { findCard } from '../cards/registry.js';
import { resolveRenewal } from '../cards/renewal.js';
import { computeActiveAlerts } from '../lib/alerts.js';
import { summarizeState } from '../server/summary.js';
import { loadPulseSettingsFile } from '../settings/pulseSettings.js';
import { formatDuration, formatResetLabel, resetSeconds } from '../lib/time.js';
import {
  compareAvailability,
  compareExpiring,
  compareUtilization,
  elapsedPctOf,
  rankAvailability,
  rankExpiring,
  rankUtilization,
} from '../lib/utilization.js';
import type { AvailabilityRank, ExpiringRank, UtilizationRank, UtilizationWindow } from '../lib/utilization.js';
import { freePct } from '../lib/format.js';
import { MIN_FREE_PCT, nextPickEligible, providerAvailability } from '../lib/availability.js';
import {
  classifyWindow,
  isMetered,
  isPlanRow,
  orderBuckets,
  visibleRows,
  windowHours,
  windowLabel,
} from '../lib/windows.js';
import type { WindowKind } from '../lib/windows.js';
import { PRIORITY, pickTopRecommendation } from '../lib/status.js';
import { providers as providerList, providerMeta, aliasMatches } from './providers.js';
import type { ProviderMeta } from './providers.js';
import { stateAgeSeconds } from './source.js';

// -----------------------------------------------------------------------------
// Input shape (subset of QuotaStateFile, all optional-ish)
// -----------------------------------------------------------------------------

export interface AgentBucket {
  model_id?: string;
  provider?: string;
  account?: string;
  display_name?: string;
  window_label?: string;
  tier_type?: TierType;
  capacity?: {
    used_pct?: number;
    reset_in_seconds?: number;
    limit_window_hours?: number;
    resets_at?: string;
    reset_unknown?: boolean;
    balance_usd?: number;
    balance_credits?: number;
    spend_usd?: number;
    spend_period_label?: string;
    limit_label?: string;
    balance_count?: number;
    balance_unit_label?: string;
  };
  waste_risk?: WasteRiskLevel;
  routing_priority?: number;
  last_updated?: string;
  notes?: string;
  renewal?: QuotaRenewal;
  unavailable?: boolean;
  unavailable_reason?: string;
  info_only?: boolean;
}

export interface AgentTokenTally {
  total?: number;
  requests?: number;
}

export interface AgentModelUsage {
  model: string;
  display_name?: string;
  windows?: { h1?: AgentTokenTally; h5?: AgentTokenTally; h24?: AgentTokenTally };
  last_seen?: string;
  in_catalog?: boolean;
}

export interface AgentProviderModels {
  provider: string;
  account?: string;
  catalog?: string[];
  usage?: AgentModelUsage[];
}

export interface AgentState {
  schema_version?: number;
  generated_at?: string;
  source?: 'real' | 'mock';
  buckets?: AgentBucket[];
  provider_models?: AgentProviderModels[];
}

// -----------------------------------------------------------------------------
// Output shape
// -----------------------------------------------------------------------------

export type { WindowKind };

/** Provider ordering in list/query payloads. */
export type AgentSort = 'default' | 'available' | 'underutilized' | 'expiring';

export interface NormalizedWindow {
  id: string;
  label: string;
  kind: WindowKind;
  tier_type?: TierType;
  used_pct: number | null;
  remaining_pct: number | null;
  limit_window_hours: number | null;
  limit_label: string | null;
  resets_at: string | null;
  reset_in_seconds: number | null;
  reset_in: string;
  dollars_left: number | null;
  credits_left: number | null;
  dollars_spent: number | null;
  spend_period: string | null;
  risk: WasteRiskLevel;
  routing_priority: number;
  available: boolean;
  unavailable_reason: string | null;
  info_only?: boolean;
  remaining_count?: number | null;
  count_unit?: string | null;
  notes: string | null;
  updated_at: string | null;
}

export interface NormalizedModel {
  model: string;
  display_name: string | null;
  last_seen: string | null;
  in_catalog: boolean | null;
  tokens: {
    h1: { total: number; requests: number } | null;
    h5: { total: number; requests: number } | null;
    h24: { total: number; requests: number } | null;
  };
}

export type ProviderStatus =
  | 'available'
  | 'backup'
  | 'cooldown'
  | 'metered'
  | 'info'
  | 'unavailable';

export interface NormalizedProvider {
  provider: string;
  harness?: string;
  account?: string;
  company: string;
  display_name: string;
  status: ProviderStatus;
  dollars_left: number | null;
  credits_left: number | null;
  dollars_spent: number | null;
  spend_period: string | null;
  /** Next charge date (provider API or card-declared), ISO; null when unknown. */
  renews_at: string | null;
  renewal_cycle: string | null;
  /** false = cancelled, active until `renews_at`. */
  auto_renew: boolean | null;
  five_hour: NormalizedWindow | null;
  weekly: NormalizedWindow | null;
  windows: NormalizedWindow[];
  unavailable_reason: string | null;
  risk: WasteRiskLevel;
  models: NormalizedModel[];
  catalog?: string[];
  catalog_size: number;
}

export interface RecommendedNext {
  provider: string;
  harness?: string;
  account?: string;
  display_name: string;
  window: string;
  tier_type?: TierType;
  used_pct: number | null;
  remaining_pct: number | null;
  resets_at: string | null;
  reset_in: string;
  risk: WasteRiskLevel;
}

export interface PayloadMeta {
  generated_at: string | null;
  age_seconds: number | null;
  age: string;
  stale: boolean;
  /** 'api' | 'file' — filled in by the caller once the source is known. */
  source?: string;
  refreshed?: boolean;
}

export interface QueryPayload {
  ok: true;
  query: string | null;
  matched_by: 'model' | 'account' | 'provider' | null;
  data: PayloadMeta;
  providers: Array<NormalizedProvider & { matched_models?: string[] }>;
  recommended_next: RecommendedNext | null;
  /** Active threshold/unavailable alerts, same derivation as the dashboard. */
  alerts: ActiveAlert[];
  warnings: string[];
}

export interface ListPayload {
  ok: true;
  data: PayloadMeta;
  providers: Array<Omit<NormalizedProvider, 'models'> & {
    models: Array<{ model: string; h24_total: number; h24_requests: number }>;
  }>;
  recommended_next: RecommendedNext | null;
  /** Active threshold/unavailable alerts, same derivation as the dashboard. */
  alerts: ActiveAlert[];
  warnings: string[];
}

// -----------------------------------------------------------------------------
// Helpers
// -----------------------------------------------------------------------------

function round(n: number | undefined | null, digits = 1): number | null {
  if (n == null || !Number.isFinite(n)) return null;
  const f = 10 ** digits;
  return Math.round(n * f) / f;
}

/** Which of the two headline windows is this bucket? See lib/windows. */
function normalizeWindow(bucket: AgentBucket): NormalizedWindow {
  const cap = bucket.capacity ?? {};
  const unavailable = bucket.unavailable === true;
  const used = unavailable || bucket.info_only ? null : round(cap.used_pct, 1);
  // `resets_at` is an absolute instant, so prefer it over the snapshot's
  // reset_in_seconds (which is stale by the snapshot's age).
  const resetIn = cap.reset_unknown || bucket.info_only ? null : resetSeconds(cap);
  return {
    id: bucket.model_id ?? '',
    label: windowLabel(findCard(bucket.provider ?? ''), bucket) || (bucket.model_id ?? ''),
    kind: classifyWindow(findCard(bucket.provider ?? ''), bucket),
    tier_type: bucket.tier_type,
    used_pct: used,
    remaining_pct: used == null ? null : round(freePct(used), 1),
    limit_window_hours: cap.limit_window_hours ?? null,
    limit_label: cap.limit_label ?? null,
    resets_at: cap.resets_at ?? null,
    reset_in_seconds: resetIn,
    reset_in: bucket.info_only ? '' : formatResetLabel(cap),
    dollars_left: cap.balance_usd == null ? null : round(cap.balance_usd, 2),
    credits_left: cap.balance_credits == null ? null : round(cap.balance_credits, 2),
    dollars_spent: cap.spend_usd == null ? null : round(cap.spend_usd, 2),
    spend_period: cap.spend_period_label ?? null,
    risk: bucket.waste_risk ?? 'NONE',
    routing_priority: bucket.routing_priority ?? PRIORITY.EXHAUSTED,
    available: !unavailable,
    unavailable_reason: bucket.unavailable_reason ?? null,
    notes: bucket.notes ?? null,
    ...(bucket.info_only
      ? {
          info_only: true,
          remaining_count: cap.balance_count ?? null,
          count_unit: cap.balance_unit_label ?? null,
        }
      : {}),
    updated_at: bucket.last_updated ?? null,
  };
}

function compactTally(
  tally: AgentTokenTally | undefined,
): { total: number; requests: number } | null {
  if (!tally) return null;
  return { total: tally.total ?? 0, requests: tally.requests ?? 0 };
}

function normalizeModels(models: AgentProviderModels | undefined): NormalizedModel[] {
  return (models?.usage ?? []).map((m) => ({
    model: m.model,
    display_name: m.display_name ?? null,
    last_seen: m.last_seen ?? null,
    in_catalog: m.in_catalog ?? null,
    tokens: {
      h1: compactTally(m.windows?.h1),
      h5: compactTally(m.windows?.h5),
      h24: compactTally(m.windows?.h24),
    },
  }));
}

/**
 * First value across the provider's metered rows that passes `isValue`
 * (default: non-null). Replaces the old per-field
 * `metered.map(selector).find(predicate)` chains without materializing an
 * intermediate array.
 */
function firstMeteredValue<T>(
  metered: NormalizedWindow[],
  selector: (w: NormalizedWindow) => T,
  isValue: (v: T) => boolean = (v) => v != null,
): T | null {
  for (const w of metered) {
    const v = selector(w);
    if (isValue(v)) return v;
  }
  return null;
}

/** One normalized provider entry (per provider, or per account for Gemini). */
function normalizeOne(
  meta: ProviderMeta,
  own: AgentBucket[],
  models: AgentProviderModels | undefined,
  account: string | null,
): NormalizedProvider | null {
  const card = findCard(meta.id);
  // Hidden cards are templates, not capacity — never expose them to agents.
  if (card?.shown === false) return null;
  // Hide the same rows the dashboard card hides (a 0%-used 5h session behind a
  // spent weekly cap) so CLI output matches what the web UI shows.
  const spec = findCard(meta.id);
  const visible = orderBuckets(spec, visibleRows(own, () => spec, own));
  const windows = visible.map(normalizeWindow);
  const fiveHour = windows.find((w) => w.kind === 'five_hour') ?? null;
  const weekly = windows.find((w) => w.kind === 'weekly') ?? null;
  const metered = windows.filter((w) => w.kind === 'metered');

  const dollarsLeft = firstMeteredValue(metered, (w) => w.dollars_left);
  const creditsLeft = firstMeteredValue(metered, (w) => w.credits_left);
  const dollarsSpent = firstMeteredValue(metered, (w) => w.dollars_spent);
  const spendPeriod = firstMeteredValue(metered, (w) => w.spend_period, Boolean);
  const renewal = resolveRenewal(own, meta.billing);

  // Same availability vocabulary as the dashboard panels, computed with the
  // shared 10%-in-every-cap-kind rule — never re-derived here.
  const availability = providerAvailability(
    card,
    own as unknown as NormalizedQuotaBucket[],
  );
  const hasPlanRows = own.some((b) => isPlanRow(b));
  const status: ProviderStatus =
    availability === 'unavailable'
      ? 'unavailable'
      : availability === 'info'
        ? 'info'
        : availability === 'cooldown'
          ? 'cooldown'
          : availability === 'backup'
            ? 'backup'
            : hasPlanRows
              ? 'available'
              : 'metered';
  // Every non-metered row is a plan cap, including dynamic pools (Gemini) and
  // daily/monthly windows; their risk is already stored on the bucket.
  const planWindows = windows.filter((w) => isPlanRow(w));

  return {
    provider: meta.id,
    ...(meta.harness ? { harness: meta.harness } : {}),
    ...(account ? { account } : {}),
    company: meta.company,
    display_name: account ? `${meta.label} — ${account}` : meta.label,
    status,
    // Headline numbers an agent asks for:
    dollars_left: dollarsLeft,
    credits_left: creditsLeft,
    dollars_spent: dollarsSpent,
    spend_period: spendPeriod,
    renews_at: renewal?.at ?? null,
    renewal_cycle: renewal?.cycle ?? null,
    auto_renew: renewal?.auto_renew ?? null,
    five_hour: fiveHour,
    weekly,
    // Every window except the headline 5h/weekly — metered and `other` rows live here:
    windows: windows.filter((w) => w !== fiveHour && w !== weekly),
    // Provider-level reason only when nothing is available. A partial miss (e.g.
    // Claude's disabled backup row) belongs to that window, not the provider.
    unavailable_reason: availability !== 'unavailable'
      ? null
      : (own.find((b) => b.unavailable_reason)?.unavailable_reason ?? null),
    // Expiring-capacity hint from the dashboard calculator.
    risk: planWindows.length
      ? planWindows.reduce(
          (worst, w) => (w.routing_priority < worst.routing_priority ? w : worst),
          planWindows[0],
        ).risk
      : 'NONE',
    models: normalizeModels(models),
    // Prefer the plan-scoped model catalog from state (per-account for Gemini);
    // fall back to the harness's static `agent.serves` list when no catalog was reported.
    ...(() => {
      const catalog = models?.catalog?.length
        ? models.catalog
        : meta.harness && meta.catalog
          ? meta.catalog
          : undefined;
      return {
        ...(catalog ? { catalog } : {}),
        catalog_size: catalog?.length ?? 0,
      };
    })(),
  };
}

/**
 * Build the compact view for every provider present in the state. Providers
 * with several accounts (Gemini via the Agy harness) become one entry per
 * account, each carrying an `account` field.
 */
function utilizationWindowsFor(provider: string, buckets: AgentBucket[]): UtilizationWindow[] {
  const spec = findCard(provider);
  return buckets.map((b) => {
    const cap = b.capacity ?? {};
    const hours = windowHours(spec, b);
    return {
      hours: hours ?? null,
      metered: isMetered(b),
      unavailable: b.unavailable === true,
      usedPct: cap.used_pct ?? null,
      elapsedPct: cap.reset_unknown ? null : elapsedPctOf(hours, resetSeconds(cap)),
      balanceUsd: cap.balance_usd ?? null,
      routingPriority: b.routing_priority,
      resetInSeconds: cap.reset_unknown ? null : resetSeconds(cap),
      resetUnknown: cap.reset_unknown === true,
      infoOnly: b.info_only === true,
    };
  });
}

type SortRank = UtilizationRank | AvailabilityRank | ExpiringRank;

function rankFor(sort: AgentSort, provider: string, buckets: AgentBucket[]): SortRank | null {
  if (sort === 'default') return null;
  const windows = utilizationWindowsFor(provider, buckets);
  if (sort === 'available') return rankAvailability(windows);
  if (sort === 'expiring') return rankExpiring(windows);
  return rankUtilization(windows);
}

export function normalizeProviders(
  state: AgentState,
  sort: AgentSort = 'default',
): NormalizedProvider[] {
  const buckets = Array.isArray(state?.buckets) ? state.buckets : [];
  const providerModels = Array.isArray(state?.provider_models) ? state.provider_models : [];
  const entries: Array<{ provider: NormalizedProvider; rank: SortRank | null }> = [];

  for (const meta of providerList()) {
    const ownAll = buckets.filter((b) => b.provider === meta.id);
    const models = providerModels.find((p) => p.provider === meta.id);
    const accounts = [...new Set(ownAll.map((b) => b.account ?? null))];

    if (accounts.length === 0) {
      if (models) {
        const normalized = normalizeOne(meta, [], models, null);
        if (normalized) {
          entries.push({ provider: normalized, rank: rankFor(sort, meta.id, []) });
        }
      }
      continue;
    }

    for (const account of accounts) {
      const own = ownAll.filter((b) => (b.account ?? null) === account);
      const acctModels =
        providerModels.find((p) => p.provider === meta.id && (p.account ?? null) === account) ??
        providerModels.find((p) => p.provider === meta.id && !p.account);
      const normalized = normalizeOne(meta, own, acctModels, account);
      if (normalized) entries.push({ provider: normalized, rank: rankFor(sort, meta.id, own) });
    }
  }

  if (sort !== 'default') {
    entries.sort(
      (a, b) =>
        // Same tie-break as the dashboard: label (with account), then provider id.
        (sort === 'available'
          ? compareAvailability(a.rank as AvailabilityRank, b.rank as AvailabilityRank)
          : sort === 'expiring'
            ? compareExpiring(a.rank as ExpiringRank, b.rank as ExpiringRank)
            : compareUtilization(a.rank as UtilizationRank, b.rank as UtilizationRank)) ||
        a.provider.display_name.localeCompare(b.provider.display_name) ||
        a.provider.provider.localeCompare(b.provider.provider),
    );
  }
  return entries.map((e) => e.provider);
}

/** Every model name a provider answers to: observed usage, then catalogs. */
function modelNamesFor(provider: NormalizedProvider, state: AgentState): Set<string> {
  const names = new Set<string>();
  for (const m of provider.models) {
    names.add(m.model);
    if (m.display_name) names.add(m.display_name);
  }
  for (const m of provider.catalog ?? []) names.add(m);
  const pms = state.provider_models ?? [];
  const pm =
    pms.find((p) => p.provider === provider.provider && (p.account ?? undefined) === provider.account) ??
    pms.find((p) => p.provider === provider.provider && !p.account);
  for (const m of pm?.catalog ?? []) names.add(m);
  return names;
}

/** Match "you", "you@example.com", etc. against a provider account. */
function accountMatchesQuery(account: string | undefined, q: string): boolean {
  if (!account || q.length < 4) return false;
  const email = account.toLowerCase();
  const local = email.split('@')[0];
  return email === q || local === q || email.includes(q) || local.includes(q);
}

/** Match a provider by any of its aliases. */
export function matchByProvider(query: string): string[] {
  const q = query.toLowerCase().trim();
  return providerList()
    .filter((p) => p.aliases.some((a) => aliasMatches(q, a)))
    .map((p) => p.id);
}

function matchingModelNames(
  provider: NormalizedProvider,
  query: string,
  state: AgentState,
): string[] {
  const q = query.toLowerCase().trim();
  return [...modelNamesFor(provider, state)].filter((m) => m.toLowerCase().includes(q));
}

/** Internal map key for one provider entry (accounts of one provider match separately). */
function providerEntryKey(p: { provider: string; account?: string }): string {
  return `${p.provider}\u0000${p.account ?? ''}`;
}

/** Exact model id/display-name match (observed usage + catalogs), keyed per provider account. */
function exactModelMatches(
  providers: NormalizedProvider[],
  state: AgentState,
  query: string,
): Map<string, string[]> {
  const q = query.toLowerCase().trim();
  const out = new Map<string, string[]>();

  for (const p of providers) {
    for (const name of modelNamesFor(p, state)) {
      if (name.toLowerCase() === q) {
        out.set(providerEntryKey(p), [name]);
        break;
      }
    }
  }

  return out;
}

/** Age past which the snapshot counts as stale for callers. */
const STALE_WARN_SECONDS = 900;

/** Warning line when the snapshot is older than STALE_WARN_SECONDS. */
function staleWarning(age: number, withRefreshHint = false): string | null {
  if (!(age > STALE_WARN_SECONDS)) return null;
  return (
    `snapshot is ${formatDuration(age)} old` +
    (withRefreshHint
      ? ' — dashboard scraper may not be running; pass refresh:true for a fresh scrape'
      : '')
  );
}

/** Common payload metadata (generated_at + age/staleness). Caller adds `source`. */
function buildMeta(state: AgentState): PayloadMeta {
  const age = stateAgeSeconds(state);
  return {
    generated_at: state?.generated_at ?? null,
    age_seconds: Number.isFinite(age) ? age : null,
    age: Number.isFinite(age) ? formatDuration(age) : 'unknown',
    stale: age > 300,
  };
}

/** Query by company name, model name, or account email/local-part. */
export function queryState(
  state: AgentState,
  query: string,
  opts: { includeModels?: boolean; sort?: AgentSort } = {},
): QueryPayload {
  const includeModels = opts.includeModels !== false;
  const all = normalizeProviders(state, opts.sort);
  const q = String(query ?? '').trim();
  const age = stateAgeSeconds(state);

  let matchedBy: QueryPayload['matched_by'] = null;
  let matches: NormalizedProvider[] = [];
  const modelMatches = new Map<string, string[]>();

  // Exact model id wins, so "gemini-3.8-flash-high" resolves as a model even
  // though the provider alias "gemini" is also a substring.
  if (q) {
    const exact = exactModelMatches(all, state, q);
    if (exact.size > 0) {
      matchedBy = 'model';
      matches = all.filter((p) => exact.has(providerEntryKey(p)));
      for (const [entryKey, names] of exact) modelMatches.set(entryKey, names);
    }
  }

  if (matches.length === 0 && q) {
    const accountMatches = all.filter((p) => accountMatchesQuery(p.account, q));
    if (accountMatches.length > 0) {
      matchedBy = 'account';
      matches = accountMatches;
    }
  }

  if (matches.length === 0 && q) {
    const providerIds = matchByProvider(q);
    if (providerIds.length > 0) {
      matchedBy = 'provider';
      matches = all.filter((p) => providerIds.includes(p.provider));
    }
  }

  // Model-name route: usage first (models with recent traffic), then catalogs.
  if (matches.length === 0 && q) {
    for (const p of all) {
      const names = matchingModelNames(p, q, state);
      if (names.length > 0) modelMatches.set(providerEntryKey(p), names);
    }
    if (modelMatches.size > 0) {
      matchedBy = 'model';
      matches = all.filter((p) => modelMatches.has(providerEntryKey(p)));
    }
  }

  const providers = matches.map((p) => {
    const matchedNames = modelMatches.get(providerEntryKey(p));
    return {
      ...p,
      models: includeModels ? p.models : [],
      ...(matchedNames ? { matched_models: matchedNames } : {}),
    };
  });

  const warnings: string[] = [];
  if (!q) {
    warnings.push('no query supplied — use a company ("claude") or model ("kimi-for-coding") name');
  }
  if (q && providers.length === 0) {
    const suggestions: string[] = [];
    for (const p of all) suggestions.push(p.display_name);
    for (const p of all) {
      for (const m of p.models.slice(0, 2)) suggestions.push(m.model);
    }
    warnings.push(`no provider or model matched "${q}"`);
    warnings.push(`try one of: ${suggestions.join(', ')}`);
  }
  const stale = staleWarning(age, true);
  if (stale) warnings.push(stale);

  return {
    ok: true,
    query: q || null,
    matched_by: matchedBy,
    data: {
      ...buildMeta(state),
      source: state?.source ?? 'real',
    },
    providers,
    recommended_next: recommendedNext(state),
    alerts: activeAlerts(state),
    warnings,
  };
}

/**
 * The active alert set, derived exactly like the dashboard's: shared
 * computeActiveAlerts over the visible snapshot, with the daemon's alert
 * settings and the summary's unavailable group.
 */
export function activeAlerts(state: AgentState): ActiveAlert[] {
  const buckets = (Array.isArray(state?.buckets) ? state.buckets : []) as NormalizedQuotaBucket[];
  const settings = loadPulseSettingsFile().alerts;
  const summary = summarizeState({ ...state, buckets } as QuotaStateFile);
  return computeActiveAlerts({
    buckets,
    settings,
    unavailableProviders: new Set(summary.unavailable.providers),
    isShown: (p) => findCard(p)?.shown !== false,
    specFor: (p) => findCard(p),
  });
}

/**
 * The exact pick the dashboard makes: shared pickTopRecommendation +
 * nextPickEligible over the visible snapshot (hidden cards and suppressed
 * rows removed). Never re-rank here.
 */
export function recommendedNext(state: AgentState): RecommendedNext | null {
  const all = Array.isArray(state?.buckets) ? state.buckets : [];
  const visible = visibleRows(
    all.filter((b) => findCard(b.provider ?? '')?.shown !== false),
    (provider) => findCard(provider),
    all,
  );

  const rows = visible as unknown as NormalizedQuotaBucket[];
  const top = pickTopRecommendation(
    rows,
    nextPickEligible((provider) => findCard(provider), rows),
  );
  if (!top) return null;

  const meta = providerMeta(top.provider ?? '');
  const account = top.account ?? null;
  const metered = isMetered(top);
  return {
    provider: top.provider ?? meta.id,
    ...(meta.harness ? { harness: meta.harness } : {}),
    ...(account ? { account } : {}),
    display_name: account ? `${meta.label} — ${account}` : meta.label,
    window: top.window_label ?? top.display_name ?? '',
    tier_type: top.tier_type,
    used_pct: metered ? null : round(top.capacity.used_pct, 1),
    remaining_pct: metered ? null : round(freePct(top.capacity.used_pct), 1),
    resets_at: metered ? null : (top.capacity.resets_at ?? null),
    reset_in: metered ? '' : formatResetLabel(top.capacity),
    risk: top.waste_risk ?? 'NONE',
  };
}

/**
 * Full snapshot of every provider — the "what have I got?" view. Hidden cards
 * (`shown: false`) are templates, not capacity, so they are not listed.
 */
export function listState(
  state: AgentState,
  opts: { sort?: AgentSort } = {},
): ListPayload {
  const providers = normalizeProviders(state, opts.sort).map((p) => ({
    ...p,
    models: p.models.map((m) => ({
      model: m.model,
      h24_total: m.tokens?.h24?.total ?? 0,
      h24_requests: m.tokens?.h24?.requests ?? 0,
    })),
  }));
  const age = stateAgeSeconds(state);
  return {
    ok: true,
    data: buildMeta(state),
    providers,
    recommended_next: recommendedNext(state),
    alerts: activeAlerts(state),
    warnings: age > STALE_WARN_SECONDS ? [`snapshot is ${formatDuration(age)} old`] : [],
  };
}
