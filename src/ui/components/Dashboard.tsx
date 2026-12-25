// =============================================================================
// Dashboard — top-level layout
// =============================================================================
// Loads /api/quota-state once, then polls each visible card with
// /api/quota-state?provider=<id> on that card's own effective refresh cadence
// (card override -> global default -> smart-quiet 5m). Responses carry the
// measurements (buckets), card specifications and refresh schedule, so a card
// added on disk appears here on the next full fetch without a rebuild.
//
// Two views:
//   dashboard — one card per provider/account, drag to reorder
//   cards     — the card registry: add / edit / delete card specifications
// =============================================================================

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  deleteCard,
  fetchHealth,
  fetchQuotaState,
  refreshCard,
  saveCard,
  updatePulseSettings,
  ApiError,
} from '../lib/api.js';
import type { PulseSettingsPatch, QuotaStateResponse } from '../lib/api.js';
import { ProviderCard } from './ProviderCard.js';
import type { CardAlertInfo, CardRefreshInfo, CardViewInfo } from './ProviderCard.js';
import { HamburgerMenu } from './HamburgerMenu.js';
import { ProviderChip } from './ProviderChip.js';
import { CardList } from './CardList.js';
import { APP_TITLE, APP_VENDOR, APP_VERSION_LABEL } from '../../version.js';
import type {
  AlertSettings,
  NormalizedQuotaBucket,
  Provider,
  QuotaStateFile,
  StatusGroup,
} from '../../types/quota.js';
import {
  formatPulseRefresh,
  formatPulseView,
  pulseKeyOf,
  PULSE_REFRESH_DEFAULT,
  PULSE_REFRESH_OPTIONS,
  PULSE_VIEW_DEFAULT,
  PULSE_VIEW_OPTIONS,
} from '../../lib/pulse.js';
import { LABEL_CLS, statusMeta } from '../lib/meta.js';
import { hiddenProviderIds, windowHours } from '../../lib/windows.js';
import { ALERT_THRESHOLD_OPTIONS, diffAlertArrivals } from '../../lib/alerts.js';
import {
  ensureNotifyPermission,
  loadSeenAlertIds,
  notifyAlertArrivals,
  saveSeenAlertIds,
} from '../lib/notify.js';
import { accountKey } from '../../lib/availability.js';
import { resetSeconds } from '../../lib/time.js';
import {
  compareAvailability,
  compareExpiring,
  compareUtilization,
  elapsedPctOf,
  rankAvailability,
  rankExpiring,
  rankUtilization,
} from '../../lib/utilization.js';
import type { UtilizationWindow } from '../../lib/utilization.js';
import { freePct, fmtPct } from '../../lib/format.js';
import { specFor, specMap } from '../lib/specs.js';
import type { CardLike } from '../lib/specs.js';
import {
  cardKey,
  loadCardDensity,
  loadCardOrder,
  loadSortMode,
  moveKey,
  saveCardDensity,
  saveCardOrder,
  saveSortMode,
} from '../lib/cardOrder.js';
import type { CardDensity, SortMode } from '../lib/cardOrder.js';

const PULSE_SCHEDULER_MS = 1000;

/**
 * Merge a per-card `?provider=` slice into the full state the UI already has.
 * Only that provider's buckets/models/pulse are replaced; summary/cards/settings
 * come from the slice (computed server-side over the full snapshot).
 */
function mergeProviderSlice(
  prev: QuotaStateResponse,
  slice: QuotaStateResponse,
  provider: string,
): QuotaStateResponse {
  const prevState = prev.state;
  const nextBuckets = [
    ...prevState.buckets.filter((b) => b.provider !== provider),
    ...slice.state.buckets,
  ];
  const prevModels = prevState.provider_models ?? [];
  const nextModels = [
    ...prevModels.filter((m) => m.provider !== provider),
    ...(slice.state.provider_models ?? []),
  ];
  const prevPulse = prevState.usage_pulse;
  const slicePulse = slice.state.usage_pulse;
  let nextPulse: QuotaStateFile['usage_pulse'];
  if (prevPulse || slicePulse) {
    const incoming = slicePulse?.providers ?? [];
    const others = (prevPulse?.providers ?? []).filter((p) => p.provider !== provider);
    nextPulse = {
      bucket_ms: slicePulse?.bucket_ms ?? prevPulse?.bucket_ms ?? 15_000,
      buckets: slicePulse?.buckets ?? prevPulse?.buckets ?? 60,
      providers: [...others, ...incoming].sort((a, b) =>
        a.provider.localeCompare(b.provider),
      ),
    };
  }
  return {
    ...prev,
    ...slice,
    state: {
      ...slice.state,
      buckets: nextBuckets,
      provider_models: nextModels.length > 0 ? nextModels : undefined,
      usage_pulse: nextPulse,
    },
    cards: slice.cards ?? prev.cards,
    card_errors: slice.card_errors ?? prev.card_errors,
    pulse_settings: slice.pulse_settings ?? prev.pulse_settings,
  };
}

const SORT_TITLE: Record<SortMode, string> = {
  alpha: 'A→Z — alphabetical by provider label',
  availability:
    'Most available — highest remaining % on the plan\'s highest-level window, then metered balance, then unavailable',
  underutilized:
    'Most underutilized — lowest burn vs. elapsed window time, then metered/exhausted, then unavailable',
  expiring:
    'Use it or lose it — least window time left with ≥10% free still to use first (highest % of window clock elapsed), then metered, then low-headroom/unknown-reset, then unavailable',
  custom: 'Your drag-and-drop order',
};

/** Fallback alert settings before the first /api/settings response arrives. */
const DEFAULT_ALERTS: AlertSettings = {
  enabled: true,
  used_pct_threshold: 90,
  notify_unavailable: true,
  toast: true,
  cards: {},
};

interface State {
  data: QuotaStateResponse | null;
  loading: boolean;
  error: string | null;
  lastFetch: Date | null;
  health: { bucket_count: number; state_generated_at: string | null } | null;
}

function timeSince(d: Date | null): string {
  if (!d) return '—';
  const sec = Math.floor((Date.now() - d.getTime()) / 1000);
  if (sec < 60) return `${sec}s ago`;
  const min = Math.floor(sec / 60);
  if (min < 60) return `${min}m ago`;
  return `${Math.floor(min / 60)}h ago`;
}

export function Dashboard() {
  const [view, setView] = useState<'dashboard' | 'cards'>('dashboard');
  const [sortMode, setSortMode] = useState<SortMode>(() => {
    const saved = loadSortMode();
    // "custom" without a stored order has nothing to say — fall back to A→Z.
    return saved === 'custom' && loadCardOrder().length === 0 ? 'alpha' : saved;
  });
  const [customOrder, setCustomOrder] = useState<string[]>(loadCardOrder);
  const [density, setDensity] = useState<CardDensity>(loadCardDensity);
  const [dragKey, setDragKey] = useState<string | null>(null);
  const [overKey, setOverKey] = useState<string | null>(null);
  // Card hamburger menu: which provider a busy action is running for, and a
  // request to open the Cards view with a given card in the editor (the nonce
  // re-triggers the editor even for the same card twice in a row).
  const [menuBusy, setMenuBusy] = useState<string | null>(null);
  const [globalBusy, setGlobalBusy] = useState(false);
  const [editRequest, setEditRequest] = useState<{ id: string; n: number } | null>(null);
  // The source card is tracked in a ref as well as state: a drop can arrive in
  // the same task as dragstart, before React has re-rendered with the new key.
  const dragKeyRef = useRef<string | null>(null);
  // Per-card polling: each visible provider is fetched on its own effective
  // cadence (card override -> global default -> smart-quiet 5m).
  const stateRef = useRef<State | null>(null);
  const providersRef = useRef<string[]>([]);
  const lastPolledRef = useRef(new Map<string, number>());
  const inflightRef = useRef(new Set<string>());
  // Alert fired-set for system notifications (localStorage): the first
  // observation arms silently, then only new alert ids notify. Kept in a ref
  // so the effect below can compare against the previous poll's set.
  const seenAlertsRef = useRef<Set<string> | null>(loadSeenAlertIds());

  const [state, setState] = useState<State>({
    data: null,
    loading: true,
    error: null,
    lastFetch: null,
    health: null,
  });
  stateRef.current = state;

  // Non-error feedback from card actions (e.g. a manual refresh that had to
  // serve cached data because the provider is in rate-limit backoff). Kept out
  // of `state` so `load()` replacing `state` doesn't erase it mid-refresh.
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    if (!notice) return;
    const id = window.setTimeout(() => setNotice(null), 15_000);
    return () => window.clearTimeout(id);
  }, [notice]);

  const load = useCallback(async () => {
    try {
      const [data, health] = await Promise.all([
        fetchQuotaState(),
        fetchHealth().catch(() => null),
      ]);
      setState({
        data,
        loading: false,
        error: null,
        lastFetch: new Date(),
        health: health
          ? {
              bucket_count: health.bucket_count,
              state_generated_at: health.state_generated_at,
            }
          : null,
      });
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : String(err);
      setState((s) => ({ ...s, loading: false, error: msg }));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  // System notifications for alert arrivals. Every poll response (full or
  // per-card slice) carries the derived alerts[] array; diffing it against the
  // persisted fired set notifies only for genuinely new arrivals, mirroring
  // the daemon's edge-detection rule. Requires this tab to be open and the
  // "System notification" setting on; permission is asked when the setting is
  // enabled (a user gesture), never from here.
  useEffect(() => {
    const active = state.data?.alerts;
    if (!active) return;
    const { fresh, seen } = diffAlertArrivals(active, seenAlertsRef.current);
    seenAlertsRef.current = seen;
    saveSeenAlertIds(seen);
    if (fresh.length === 0) return;
    const settings = state.data?.pulse_settings?.settings.alerts;
    if (settings && (!settings.enabled || !settings.toast)) return;
    notifyAlertArrivals(fresh);
  }, [state.data?.alerts, state.data?.pulse_settings]);

  // Re-render every second so "last fetched Xs ago" stays current.
  const [, setTick] = useState(0);
  useEffect(() => {
    const id = window.setInterval(() => setTick((n) => n + 1), 1000);
    return () => window.clearInterval(id);
  }, []);

  const cards = state.data?.cards ?? [];
  const specs = useMemo(() => specMap(cards), [cards]);
  const cardErrors = state.data?.card_errors ?? [];

  // --- card hamburger actions ------------------------------------------------
  const withMenuBusy = useCallback(
    async <T,>(provider: string, action: () => Promise<T>): Promise<T | undefined> => {
      setMenuBusy(provider);
      try {
        const result = await action();
        await load();
        // The menu action already returned fresh data; restart this card's
        // polling clock instead of immediately polling it again.
        lastPolledRef.current.set(provider, Date.now());
        return result;
      } catch (err) {
        const msg = err instanceof ApiError ? err.message : String(err);
        setState((s) => ({ ...s, error: msg }));
        return undefined;
      } finally {
        setMenuBusy(null);
      }
    },
    [load],
  );

  const handleCardRefresh = useCallback(
    async (provider: string) => {
      const res = await withMenuBusy(provider, () => refreshCard(provider));
      if (res?.message) setNotice(res.message);
      else if (res) setNotice(null);
    },
    [withMenuBusy],
  );

  const handleCardRateChange = useCallback(
    (provider: string, seconds: number | null) =>
      withMenuBusy(provider, () => updatePulseSettings({ cards: { [provider]: seconds } })),
    [withMenuBusy],
  );

  const handleCardViewChange = useCallback(
    (provider: string, seconds: number | null) =>
      withMenuBusy(provider, () => updatePulseSettings({ card_views: { [provider]: seconds } })),
    [withMenuBusy],
  );

  const handleCardAlertChange = useCallback(
    (provider: string, pct: number | null) =>
      withMenuBusy(provider, () => updatePulseSettings({ alerts: { cards: { [provider]: pct } } })),
    [withMenuBusy],
  );

  // The header's global menu (refresh rate / graph view / smart quiet).
  const handleGlobalSettings = useCallback(async (patch: PulseSettingsPatch) => {
    setGlobalBusy(true);
    try {
      const view = await updatePulseSettings(patch);
      setState((s) =>
        s.data ? { ...s, data: { ...s.data, pulse_settings: view }, error: null } : s,
      );
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : String(err);
      setState((s) => ({ ...s, error: msg }));
    } finally {
      setGlobalBusy(false);
    }
  }, []);

  const handleCardHide = useCallback(
    (provider: string) => {
      const card = cards.find((c) => c.id === provider);
      if (!card) return;
      return withMenuBusy(provider, () => saveCard(provider, { ...card, shown: false }));
    },
    [cards, withMenuBusy],
  );

  const handleCardDelete = useCallback(
    (provider: string) => {
      const card = cards.find((c) => c.id === provider);
      if (!card) return;
      const ok = window.confirm(
        `Delete card "${card.label}"?\n\nThis removes ${card.source_path}.\n` +
          'Its buckets will keep rendering generically until the next scrape removes them.',
      );
      if (!ok) return;
      return withMenuBusy(provider, () => deleteCard(provider));
    },
    [cards, withMenuBusy],
  );

  const handleCardEdit = useCallback((provider: string) => {
    setEditRequest((r) => ({ id: provider, n: (r?.n ?? 0) + 1 }));
    setView('cards');
  }, []);

  const bucketsByProvider = useMemo(() => {
    const map = new Map<string, NormalizedQuotaBucket[]>();
    for (const b of state.data?.state.buckets ?? []) {
      const list = map.get(b.provider);
      if (list) list.push(b);
      else map.set(b.provider, [b]);
    }
    return map;
  }, [state.data]);

  // Group flat buckets into one card per provider + account (Gemini can have
  // several Google accounts, each its own card). Cards with no measurements yet
  // are included too, so a newly added card shows up immediately.
  const grouped = useMemo<ProviderGroup[]>(() => {
    const buckets = state.data?.state.buckets ?? [];
    const groups = new Map<string, ProviderGroup>();
    // A hidden card is not available capacity — ignore its buckets until the
    // next scrape drops them from the snapshot.
    const hidden = hiddenProviderIds(cards);
    for (const b of buckets) {
      if (hidden.has(b.provider)) continue;
      const key = accountKey(b);
      const existing = groups.get(key);
      if (existing) existing.buckets.push(b);
      else groups.set(key, { provider: b.provider, account: b.account, buckets: [b] });
    }
    for (const card of cards) {
      const hasGroup = [...groups.values()].some((g) => g.provider === card.id);
      // Hidden cards are templates: they live in the Cards view, and only
      // reach the dashboard once something actually reports buckets for them.
      if (!hasGroup && card.shown) {
        groups.set(accountKey({ provider: card.id }), { provider: card.id, buckets: [], pending: true });
      }
    }
    return [...groups.values()].sort((a, b) => {
      const oa = specFor(specs, a.provider).order;
      const ob = specFor(specs, b.provider).order;
      return (
        oa - ob ||
        labelOfProvider(specs, a.provider).localeCompare(labelOfProvider(specs, b.provider)) ||
        (a.account ?? '').localeCompare(b.account ?? '')
      );
    });
  }, [state.data, cards, specs]);

  // Apply the selected ordering to the grouped cards.
  const ordered = useMemo(
    () => sortGroups(grouped, sortMode, customOrder, specs),
    [grouped, sortMode, customOrder, specs],
  );

  const visibleProviders = useMemo(
    () => [...new Set(ordered.map((g) => g.provider))],
    [ordered],
  );
  useEffect(() => {
    providersRef.current = visibleProviders;
  }, [visibleProviders]);

  const pollCard = useCallback(async (provider: string) => {
    inflightRef.current.add(provider);
    try {
      const slice = await fetchQuotaState(provider);
      setState((prev) =>
        prev.data
          ? {
              ...prev,
              data: mergeProviderSlice(prev.data, slice, provider),
              lastFetch: new Date(),
              error: null,
              loading: false,
            }
          : prev,
      );
    } catch (err) {
      const msg = err instanceof ApiError ? err.message : String(err);
      setState((prev) => ({ ...prev, error: msg }));
    } finally {
      lastPolledRef.current.set(provider, Date.now());
      inflightRef.current.delete(provider);
    }
  }, []);

  const schedulerTick = useCallback(() => {
    const data = stateRef.current?.data;
    if (!data) return;
    const now = Date.now();
    const view = data.pulse_settings;
    const defaultSec = view?.settings.refresh_seconds ?? PULSE_REFRESH_DEFAULT;
    for (const provider of providersRef.current) {
      if (inflightRef.current.has(provider)) continue;
      const last = lastPolledRef.current.get(provider);
      if (last === undefined) {
        lastPolledRef.current.set(provider, now);
        continue;
      }
      const eff = view?.schedule[provider]?.effective_seconds ?? defaultSec;
      if (now - last >= eff * 1000) void pollCard(provider);
    }
  }, [pollCard]);

  useEffect(() => {
    const id = window.setInterval(schedulerTick, PULSE_SCHEDULER_MS);
    return () => window.clearInterval(id);
  }, [schedulerTick]);

  const handleFullRefresh = useCallback(async () => {
    await load();
    const now = Date.now();
    for (const p of providersRef.current) lastPolledRef.current.set(p, now);
  }, [load]);

  /** Persist an order and make it the active one. */
  const commitOrder = useCallback((keys: string[]) => {
    setCustomOrder(keys);
    saveCardOrder(keys);
    setSortMode('custom');
    saveSortMode('custom');
  }, []);

  // --- drag & drop ---------------------------------------------------------
  // Only the key is custom state; positions are recomputed from what's on
  // screen, so a reorder is always "insert where I dropped it" regardless of
  // which sort mode the drag started in.
  const handleDragStart = useCallback((key: string) => {
    dragKeyRef.current = key;
    setDragKey(key);
  }, []);

  const handleDragEnd = useCallback(() => {
    dragKeyRef.current = null;
    setDragKey(null);
    setOverKey(null);
  }, []);

  const handleDragOver = useCallback(
    (key: string) => setOverKey((prev) => (prev === key ? prev : key)),
    [],
  );

  const handleDrop = useCallback(
    (targetKey: string) => {
      const sourceKey = dragKeyRef.current;
      dragKeyRef.current = null;
      setDragKey(null);
      setOverKey(null);
      if (!sourceKey || sourceKey === targetKey) return;

      const keys = ordered.map((g) => cardKey(g.provider, g.account));
      const next = moveKey(keys, sourceKey, targetKey);
      if (next) commitOrder(next);
    },
    [ordered, commitOrder],
  );

  const toggleDensity = useCallback(() => {
    setDensity((d) => {
      const next: CardDensity = d === 'compact' ? 'comfortable' : 'compact';
      saveCardDensity(next);
      return next;
    });
  }, []);

  const handleSortChange = useCallback((mode: SortMode) => {
    setSortMode(mode);
    saveSortMode(mode);
  }, []);

  const modelsByProvider = useMemo(() => {
    const map = new Map<string, import('../../types/quota.js').ProviderModels>();
    for (const pm of state.data?.state.provider_models ?? []) {
      map.set(accountKey(pm), pm);
    }
    return map;
  }, [state.data]);

  const pulseByKey = useMemo(() => {
    const map = new Map<string, import('../../types/quota.js').UsagePulseProvider>();
    for (const p of state.data?.state.usage_pulse?.providers ?? []) map.set(pulseKeyOf(p), p);
    return map;
  }, [state.data]);

  const topRecommendation = state.data?.summary.top_recommendation;
  const pulseSettings = state.data?.pulse_settings;
  const defaultRefreshSeconds =
    pulseSettings?.settings.refresh_seconds ?? PULSE_REFRESH_DEFAULT;
  const defaultViewSeconds = pulseSettings?.settings.view_seconds ?? PULSE_VIEW_DEFAULT;
  const refreshInfoFor = (provider: string): CardRefreshInfo => {
    const sched = pulseSettings?.schedule[provider];
    const overrideSeconds = pulseSettings?.settings.cards?.[provider] ?? null;
    const configuredSeconds =
      sched?.configured_seconds ?? overrideSeconds ?? defaultRefreshSeconds;
    return {
      globalSeconds: defaultRefreshSeconds,
      overrideSeconds,
      configuredSeconds,
      effectiveSeconds: sched?.effective_seconds ?? configuredSeconds,
      quiet: Boolean(sched?.quiet),
      onChange: (seconds) => handleCardRateChange(provider, seconds),
    };
  };
  const viewInfoFor = (provider: string): CardViewInfo => {
    const overrideSeconds = pulseSettings?.settings.card_views?.[provider] ?? null;
    return {
      globalSeconds: defaultViewSeconds,
      overrideSeconds,
      effectiveSeconds: overrideSeconds ?? defaultViewSeconds,
      onChange: (seconds) => handleCardViewChange(provider, seconds),
    };
  };
  const alertInfoFor = (provider: string): CardAlertInfo => {
    const override = pulseSettings?.settings.alerts?.cards?.[provider] ?? null;
    return {
      globalThreshold: pulseSettings?.settings.alerts?.used_pct_threshold ?? 90,
      overrideThreshold: typeof override === 'number' ? override : null,
      onChange: (pct) => handleCardAlertChange(provider, pct),
    };
  };

  if (state.loading && !state.data) {
    return <LoadingScreen />;
  }

  return (
    <div
      className={`min-h-screen px-6 py-8 ${density === 'compact' ? 'max-w-none' : 'max-w-[1500px] mx-auto'}`}
    >
      <Header
        source={state.data?.state.source}
        generatedAt={state.data?.state.generated_at}
        lastFetch={state.lastFetch}
        summary={state.data?.summary}
        specs={specs}
        error={state.error}
        onRefresh={handleFullRefresh}
        defaultRefreshSeconds={defaultRefreshSeconds}
        defaultViewSeconds={defaultViewSeconds}
        smartQuiet={pulseSettings?.settings.smart_quiet ?? true}
        alerts={pulseSettings?.settings.alerts ?? DEFAULT_ALERTS}
        globalBusy={globalBusy}
        onGlobalRefreshChange={(seconds) => void handleGlobalSettings({ refresh_seconds: seconds })}
        onGlobalViewChange={(seconds) => void handleGlobalSettings({ view_seconds: seconds })}
        onSmartQuietToggle={() =>
          void handleGlobalSettings({ smart_quiet: !(pulseSettings?.settings.smart_quiet ?? true) })
        }
        onAlertsChange={(patch) => void handleGlobalSettings({ alerts: patch })}
        loading={state.loading}
        sortMode={sortMode}
        onSortChange={handleSortChange}
        hasCustomOrder={customOrder.length > 0}
        density={density}
        onToggleDensity={toggleDensity}
        view={view}
        onView={setView}
        cardCount={cards.length}
      />

      {state.error && (
        <div className="mt-6 card border-red-500/40 bg-red-500/10">
          <h2 className="text-red-300 font-semibold">Couldn't reach /api/quota-state</h2>
          <p className="text-sm text-red-200/80 mt-1">{state.error}</p>
          <p className="text-sm text-zinc-400 mt-2">
            Is the scraper daemon running? Try <code className="font-mono">npm run dev</code>.
          </p>
        </div>
      )}

      {notice && (
        <div className="mt-6 card border-amber-500/40 bg-amber-500/10 flex items-center justify-between gap-3">
          <p className="text-sm text-amber-100">{notice}</p>
          <button
            type="button"
            onClick={() => setNotice(null)}
            aria-label="Dismiss notice"
            className="shrink-0 text-xs text-amber-300 hover:text-amber-100 transition-colors"
          >
            Dismiss
          </button>
        </div>
      )}


      {view === 'cards' ? (
        <CardList
          cards={cards}
          errors={cardErrors}
          bucketsByProvider={bucketsByProvider}
          editRequest={editRequest}
          onChanged={handleFullRefresh}
        />
      ) : (
        state.data && (
          <>
            {ordered.length === 0 ? (
              <EmptyState />
            ) : (
              <div
                className={`mt-6 animate-fade-in grid ${
                  density === 'compact'
                    ? 'gap-3'
                    : 'grid-cols-1 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4 gap-4'
                }`}
                style={
                  density === 'compact'
                    ? { gridTemplateColumns: 'repeat(auto-fill, minmax(210px, 1fr))' }
                    : undefined
                }
              >
                {ordered.map(({ provider, account, buckets, pending }) => {
                  const key = cardKey(provider, account);
                  return (
                    <ProviderCard
                      key={key}
                      spec={specFor(specs, provider)}
                      account={account}
                      buckets={buckets}
                      models={modelsByProvider.get(accountKey({ provider, account }))}
                      pulse={pulseByKey.get(pulseKeyOf({ provider, account }))}
                      refresh={refreshInfoFor(provider)}
                      view={viewInfoFor(provider)}
                      alerts={alertInfoFor(provider)}
                      topRecommendation={topRecommendation}
                      pending={pending}
                      compact={density === 'compact'}
                      menu={{
                        busy: menuBusy === provider,
                        onRefresh: () => void handleCardRefresh(provider),
                        onHide: () => void handleCardHide(provider),
                        onEdit: () => handleCardEdit(provider),
                        // Shipped card JSON is a repo default: no delete, only Hide.
                        ...(cards.find((c) => c.id === provider)?.source === 'user'
                          ? { onDelete: () => void handleCardDelete(provider) }
                          : {}),
                      }}
                      drag={{
                        dragging: dragKey === key,
                        isOver: overKey === key && dragKey !== key,
                        onDragStart: () => handleDragStart(key),
                        onDragOver: () => handleDragOver(key),
                        onDrop: () => handleDrop(key),
                        onDragEnd: handleDragEnd,
                      }}
                    />
                  );
                })}
              </div>
            )}

            <Legend defaultRefreshSeconds={defaultRefreshSeconds} />
          </>
        )
      )}
    </div>
  );
}

// -----------------------------------------------------------------------------
// Ordering
// -----------------------------------------------------------------------------

interface ProviderGroup {
  provider: Provider;
  account?: string;
  buckets: NormalizedQuotaBucket[];
  /** Card exists but the scraper has not reported it yet. */
  pending?: boolean;
}

function labelOfProvider(specs: Map<string, CardLike>, provider: Provider): string {
  return specFor(specs, provider).label;
}

function groupLabel(specs: Map<string, CardLike>, group: ProviderGroup): string {
  // Match what the card header actually shows, and keep two Gemini accounts
  // distinguishable.
  const label = labelOfProvider(specs, group.provider);
  return group.account ? `${label} · ${group.account}` : label;
}

function byLabel(specs: Map<string, CardLike>, a: ProviderGroup, b: ProviderGroup): number {
  return (
    groupLabel(specs, a).localeCompare(groupLabel(specs, b)) ||
    a.provider.localeCompare(b.provider)
  );
}

function utilizationWindowsForGroup(
  specs: Map<string, CardLike>,
  group: ProviderGroup,
): UtilizationWindow[] {
  const spec = specFor(specs, group.provider);
  return group.buckets.map((b) => {
    const hours = windowHours(spec, b);
    return {
      hours: hours ?? null,
      metered: b.tier_type === 'metered',
      unavailable: Boolean(b.unavailable),
      usedPct: b.capacity.used_pct ?? null,
      elapsedPct: b.capacity.reset_unknown ? null : elapsedPctOf(hours, resetSeconds(b.capacity)),
      balanceUsd: b.capacity.balance_usd ?? null,
      routingPriority: b.routing_priority,
      resetInSeconds: b.capacity.reset_unknown ? null : resetSeconds(b.capacity),
      resetUnknown: b.capacity.reset_unknown === true,
      infoOnly: b.info_only === true,
    };
  });
}

function sortGroups(
  groups: ProviderGroup[],
  mode: SortMode,
  customOrder: string[],
  specs: Map<string, CardLike>,
): ProviderGroup[] {
  const list = [...groups];

  if (mode === 'custom') {
    const rank = new Map(customOrder.map((key, i) => [key, i]));
    return list.sort((a, b) => {
      const ra = rank.get(cardKey(a.provider, a.account));
      const rb = rank.get(cardKey(b.provider, b.account));
      if (ra !== undefined && rb !== undefined) return ra - rb;
      if (ra !== undefined) return -1;
      if (rb !== undefined) return 1;
      // Cards added since the order was saved land after it, alphabetically.
      return byLabel(specs, a, b);
    });
  }

  if (mode === 'alpha') return list.sort((a, b) => byLabel(specs, a, b));

  const windows = new Map(
    list.map((g) => [cardKey(g.provider, g.account), utilizationWindowsForGroup(specs, g)]),
  );

  if (mode === 'underutilized') {
    const ranks = new Map(
      list.map((g) => [
        cardKey(g.provider, g.account),
        rankUtilization(windows.get(cardKey(g.provider, g.account))!),
      ]),
    );
    return list.sort((a, b) => {
      const ra = ranks.get(cardKey(a.provider, a.account))!;
      const rb = ranks.get(cardKey(b.provider, b.account))!;
      return compareUtilization(ra, rb) || byLabel(specs, a, b);
    });
  }

  if (mode === 'expiring') {
    const ranks = new Map(
      list.map((g) => [
        cardKey(g.provider, g.account),
        rankExpiring(windows.get(cardKey(g.provider, g.account))!),
      ]),
    );
    return list.sort((a, b) => {
      const ra = ranks.get(cardKey(a.provider, a.account))!;
      const rb = ranks.get(cardKey(b.provider, b.account))!;
      return compareExpiring(ra, rb) || byLabel(specs, a, b);
    });
  }

  // availability: most free plan capacity first, then metered balance, then unavailable.
  const ranks = new Map(
    list.map((g) => [
      cardKey(g.provider, g.account),
      rankAvailability(windows.get(cardKey(g.provider, g.account))!),
    ]),
  );
  return list.sort((a, b) => {
    const ra = ranks.get(cardKey(a.provider, a.account))!;
    const rb = ranks.get(cardKey(b.provider, b.account))!;
    return compareAvailability(ra, rb) || byLabel(specs, a, b);
  });
}

// -----------------------------------------------------------------------------
// Sub-components
// -----------------------------------------------------------------------------
/** Header ☰ menu: the global refresh rate, graph range and smart-quiet toggle.
 *  Same radio-section interface as the card menus, minus the per-card bits. */
function GlobalMenu({
  refreshSeconds,
  viewSeconds,
  smartQuiet,
  alerts,
  busy,
  onRefreshChange,
  onViewChange,
  onSmartQuietChange,
  onAlertsChange,
}: {
  refreshSeconds: number;
  viewSeconds: number;
  smartQuiet: boolean;
  alerts: AlertSettings;
  busy: boolean;
  onRefreshChange: (seconds: number) => void;
  onViewChange: (seconds: number) => void;
  onSmartQuietChange: (enabled: boolean) => void;
  onAlertsChange: (patch: PulseSettingsPatch['alerts']) => void;
}) {
  const itemCls =
    'block w-full text-left px-3 py-1 text-[11px] text-zinc-300 hover:bg-surface-700 hover:text-zinc-100 transition-colors disabled:opacity-40';
  const optionCls = (active: boolean) =>
    `${itemCls} flex items-center justify-between gap-3 ${active ? 'text-emerald-300' : ''}`;
  const refreshCustom = !(PULSE_REFRESH_OPTIONS as readonly number[]).includes(refreshSeconds)
    ? refreshSeconds
    : null;
  const viewCustom = !(PULSE_VIEW_OPTIONS as readonly number[]).includes(viewSeconds)
    ? viewSeconds
    : null;
  const thresholdCustom = !(
    ALERT_THRESHOLD_OPTIONS as readonly number[]
  ).includes(alerts.used_pct_threshold)
    ? alerts.used_pct_threshold
    : null;
  const sectionCls = 'px-3 py-1 text-[10px] uppercase tracking-wider text-zinc-500';

  return (
    <HamburgerMenu
      busy={busy}
      label="Global settings"
      title="Global refresh rate, graph view and smart quiet"
      buttonClassName="p-1.5 rounded-md border border-surface-700 bg-surface-800 text-zinc-300 hover:bg-surface-700 hover:text-zinc-100 disabled:opacity-50 transition-colors text-sm leading-none"
    >
      {(close) => {
        const run = (fn: () => void) => () => {
          close();
          fn();
        };
        return (
          <>
            <div className={sectionCls}>Global refresh</div>
            {refreshCustom != null && (
              <button
                role="menuitemradio"
                aria-checked
                className={optionCls(true)}
                disabled={busy}
                title="Refresh rate set in data/settings.json"
                onClick={run(() => onRefreshChange(refreshCustom))}
              >
                <span>{formatPulseRefresh(refreshCustom)} (settings.json)</span>
                <span aria-hidden>✓</span>
              </button>
            )}
            {PULSE_REFRESH_OPTIONS.map((seconds) => {
              const active = refreshSeconds === seconds;
              return (
                <button
                  key={seconds}
                  role="menuitemradio"
                  aria-checked={active}
                  className={optionCls(active)}
                  disabled={busy}
                  onClick={run(() => onRefreshChange(seconds))}
                >
                  <span>{formatPulseRefresh(seconds)}</span>
                  {active && <span aria-hidden>✓</span>}
                </button>
              );
            })}
            <div className="my-1 border-t border-surface-700/60" />
            <div className={sectionCls}>Global graph view</div>
            {viewCustom != null && (
              <button
                role="menuitemradio"
                aria-checked
                className={optionCls(true)}
                disabled={busy}
                title="Graph view set in data/settings.json"
                onClick={run(() => onViewChange(viewCustom))}
              >
                <span>{formatPulseView(viewCustom)} (settings.json)</span>
                <span aria-hidden>✓</span>
              </button>
            )}
            {PULSE_VIEW_OPTIONS.map((seconds) => {
              const active = viewSeconds === seconds;
              return (
                <button
                  key={seconds}
                  role="menuitemradio"
                  aria-checked={active}
                  className={optionCls(active)}
                  disabled={busy}
                  onClick={run(() => onViewChange(seconds))}
                >
                  <span>{formatPulseView(seconds)}</span>
                  {active && <span aria-hidden>✓</span>}
                </button>
              );
            })}
            <div className="my-1 border-t border-surface-700/60" />
            <button
              role="menuitemcheckbox"
              aria-checked={smartQuiet}
              className={optionCls(smartQuiet)}
              disabled={busy}
              title="Slow a card to 5-minute checks after 5 minutes without token movement, until movement or a manual Refresh."
              onClick={run(() => onSmartQuietChange(!smartQuiet))}
            >
              <span>Smart quiet (5 min when idle)</span>
              {smartQuiet && <span aria-hidden>✓</span>}
            </button>
            <div className="my-1 border-t border-surface-700/60" />
            <button
              role="menuitemcheckbox"
              aria-checked={alerts.enabled}
              className={optionCls(alerts.enabled)}
              disabled={busy}
              title="Compute alerts at all. Off silences notifications; the active set still rides in /api/quota-state and the CLI JSON."
              onClick={run(() => onAlertsChange({ enabled: !alerts.enabled }))}
            >
              <span>Alerts enabled</span>
              {alerts.enabled && <span aria-hidden>✓</span>}
            </button>
            <div className={sectionCls}>Alert at used %</div>
            {thresholdCustom != null && (
              <button
                role="menuitemradio"
                aria-checked
                className={optionCls(true)}
                disabled={busy}
                title="Alert threshold set in data/settings.json"
                onClick={run(() => onAlertsChange({ used_pct_threshold: thresholdCustom }))}
              >
                <span>{thresholdCustom}% (settings.json)</span>
                <span aria-hidden>✓</span>
              </button>
            )}
            {ALERT_THRESHOLD_OPTIONS.map((pct) => {
              const active = alerts.used_pct_threshold === pct;
              return (
                <button
                  key={pct}
                  role="menuitemradio"
                  aria-checked={active}
                  className={optionCls(active)}
                  disabled={busy}
                  onClick={run(() => onAlertsChange({ used_pct_threshold: pct }))}
                >
                  <span>{pct}%</span>
                  {active && <span aria-hidden>✓</span>}
                </button>
              );
            })}
            <button
              role="menuitemcheckbox"
              aria-checked={alerts.notify_unavailable}
              className={optionCls(alerts.notify_unavailable)}
              disabled={busy}
              title="Alert when a shown provider has no usable window at all."
              onClick={run(() => onAlertsChange({ notify_unavailable: !alerts.notify_unavailable }))}
            >
              <span>Alert when provider unavailable</span>
              {alerts.notify_unavailable && <span aria-hidden>✓</span>}
            </button>
            <button
              role="menuitemcheckbox"
              aria-checked={alerts.toast}
              className={optionCls(alerts.toast)}
              disabled={busy}
              title="System notification for new alerts, shown by this dashboard tab through the Web Notification API (Windows routes it to the Action Center). Needs the tab open; the browser asks for permission once."
              onClick={run(() => {
                if (!alerts.toast) void ensureNotifyPermission();
                onAlertsChange({ toast: !alerts.toast });
              })}
            >
              <span>System notification</span>
              {alerts.toast && <span aria-hidden>✓</span>}
            </button>
          </>
        );
      }}
    </HamburgerMenu>
  );
}

function Header({
  source,
  generatedAt,
  lastFetch,
  summary,
  specs,
  error,
  onRefresh,
  defaultRefreshSeconds,
  defaultViewSeconds,
  smartQuiet,
  alerts,
  globalBusy,
  onGlobalRefreshChange,
  onGlobalViewChange,
  onSmartQuietToggle,
  onAlertsChange,
  loading,
  sortMode,
  onSortChange,
  hasCustomOrder,
  density,
  onToggleDensity,
  view,
  onView,
  cardCount,
}: {
  source: string | undefined;
  generatedAt: string | undefined;
  lastFetch: Date | null;
  summary: QuotaStateResponse['summary'] | undefined;
  specs: Map<string, CardLike>;
  error: string | null;
  onRefresh: () => void;
  defaultRefreshSeconds: number;
  defaultViewSeconds: number;
  smartQuiet: boolean;
  alerts: AlertSettings;
  globalBusy: boolean;
  onGlobalRefreshChange: (seconds: number) => void;
  onGlobalViewChange: (seconds: number) => void;
  onSmartQuietToggle: () => void;
  onAlertsChange: (patch: PulseSettingsPatch['alerts']) => void;
  loading: boolean;
  sortMode: SortMode;
  onSortChange: (mode: SortMode) => void;
  hasCustomOrder: boolean;
  density: CardDensity;
  onToggleDensity: () => void;
  view: 'dashboard' | 'cards';
  onView: (v: 'dashboard' | 'cards') => void;
  cardCount: number;
}) {
  const availableProviders = summary?.available.providers ?? [];
  const backupProviders = summary?.backup?.providers ?? [];

  return (
    <header className="flex flex-wrap items-start justify-between gap-4">
      <div>
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-xl font-semibold tracking-tight">
            <a
              href="https://threadbull.com"
              target="_blank"
              rel="noopener noreferrer"
              title="Threadbull — threadbull.com"
              aria-label="Open threadbull.com"
              className="-ml-1.5 flex items-center gap-2 rounded-lg px-1.5 py-1 text-zinc-100 transition-colors hover:bg-surface-800 hover:text-white focus:outline-none focus:ring-2 focus:ring-accent-500/60"
            >
              <svg
                width="28"
                height="28"
                viewBox="0 0 24 24"
                fill="none"
                aria-hidden="true"
                className="self-center text-accent-400"
              >
                <path
                  d="M3 7c5 0 6 10 11 10 3 0 4-3 7-3"
                  stroke="currentColor"
                  strokeWidth="2.2"
                  strokeLinecap="round"
                />
                <path
                  d="M3 12h18"
                  stroke="currentColor"
                  strokeWidth="2.2"
                  strokeLinecap="round"
                  opacity=".55"
                />
              </svg>
              <span className="flex flex-col">
                <span className="text-xl font-semibold leading-tight tracking-tight">
                  {APP_TITLE}
                </span>
                <span className="text-xs font-medium text-zinc-400">
                  by {APP_VENDOR}
                </span>
              </span>
            </a>
          </h1>
          <span
            title="Dashboard version"
            className="rounded border border-surface-600 px-1.5 py-0.5 font-mono text-[10px] tracking-wider text-zinc-400"
          >
            {APP_VERSION_LABEL}
          </span>
          {source && (
            <span
              title={
                source === 'mock'
                  ? 'Mock data — no provider was scraped for this snapshot'
                  : 'Live data scraped from the provider APIs'
              }
              className={`chip ${
                source === 'mock'
                  ? 'bg-zinc-700/40 text-zinc-300 border border-zinc-600/50'
                  : 'bg-emerald-500/15 text-emerald-300 border border-emerald-500/40'
              }`}
            >
              {source === 'mock' ? '🧪 mock data' : '🟢 live'}
            </span>
          )}
        </div>
        <p className="text-sm text-zinc-400 mt-1">
          One card per subscription · cards are JSON specifications · drag a card to set your own
          order
        </p>
      </div>

      <div className="flex flex-col items-end gap-1">
        <div className="flex flex-col items-end gap-1">
          <div className="flex rounded-md border border-surface-700 overflow-hidden">
            <button
              onClick={() => onView('dashboard')}
              aria-pressed={view === 'dashboard'}
              title="Dashboard — every card and its quota windows"
              className={`px-3 py-1.5 text-xs transition-colors ${
                view === 'dashboard'
                  ? 'bg-surface-700 text-zinc-100'
                  : 'bg-surface-800 text-zinc-400 hover:bg-surface-700'
              }`}
            >
              Dashboard
            </button>
            <button
              onClick={() => onView('cards')}
              aria-pressed={view === 'cards'}
              title={`Card registry (${cardCount}) — add, edit, hide or delete card specs`}
              className={`px-3 py-1.5 text-xs border-l border-surface-700 transition-colors ${
                view === 'cards'
                  ? 'bg-surface-700 text-zinc-100'
                  : 'bg-surface-800 text-zinc-400 hover:bg-surface-700'
              }`}
            >
              Cards ({cardCount})
            </button>
          </div>
          {view === 'dashboard' ? (
            <div className="flex items-center gap-1.5">
              <button
                onClick={onRefresh}
                disabled={loading}
                title={
                  loading
                    ? 'Reloading…'
                    : "Reload displayed data — use a card's menu → Refresh to re-poll a provider"
                }
                aria-label="Reload displayed data"
                className="p-1.5 rounded-md border border-surface-700 bg-surface-800 text-zinc-300 hover:bg-surface-700 hover:text-zinc-100 disabled:opacity-50 transition-colors"
              >
                <RefreshIcon spinning={loading} />
              </button>
              <label
                className="relative inline-flex items-center"
                title={SORT_TITLE[sortMode]}
              >
                <span className="sr-only">Card order</span>
                <select
                  value={sortMode}
                  onChange={(e) => onSortChange(e.target.value as SortMode)}
                  aria-label={`Card order: ${SORT_TITLE[sortMode]}`}
                  className="appearance-none cursor-pointer rounded-md border border-surface-700 bg-surface-800 py-1.5 pl-2.5 pr-7 text-xs text-zinc-200 transition-colors hover:bg-surface-700 focus:outline-none focus:ring-1 focus:ring-accent-500/60"
                >
                  <option value="alpha">A→Z</option>
                  <option value="availability">⚡ Most available</option>
                  <option value="underutilized">📉 Most underutilized</option>
                  <option value="expiring">⏳ Use it or lose it</option>
                  {hasCustomOrder && <option value="custom">✋ Custom order</option>}
                </select>
                <span
                  aria-hidden
                  className="pointer-events-none absolute right-2 text-[10px] text-zinc-500"
                >
                  ▾
                </span>
              </label>
              <button
                onClick={onToggleDensity}
                aria-pressed={density === 'compact'}
                title={
                  density === 'compact'
                    ? 'Comfortable cards — larger cards, 4 per row'
                    : 'Compact cards — narrow cards, more per row'
                }
                aria-label={density === 'compact' ? 'Switch to comfortable cards' : 'Switch to compact cards'}
                className={`p-1.5 rounded-md border transition-colors ${
                  density === 'compact'
                    ? 'border-sky-400/50 bg-sky-400/10 text-sky-200 hover:bg-sky-400/20'
                    : 'border-surface-700 bg-surface-800 text-zinc-300 hover:bg-surface-700'
                }`}
              >
                <DensityIcon compact={density === 'compact'} />
              </button>
              <GlobalMenu
                refreshSeconds={defaultRefreshSeconds}
                viewSeconds={defaultViewSeconds}
                smartQuiet={smartQuiet}
                alerts={alerts}
                busy={globalBusy}
                onRefreshChange={onGlobalRefreshChange}
                onViewChange={onGlobalViewChange}
                onSmartQuietChange={onSmartQuietToggle}
                onAlertsChange={onAlertsChange}
              />
            </div>
          ) : null}
        </div>
        <div
          className="text-xs text-zinc-500 text-right"
          title={`Each card auto-refreshes on its own schedule (global default ${defaultRefreshSeconds}s; override per card in its ☰ menu, or change the global defaults in the ☰ next to it)`}
        >
          <div>
            fetched: <span className="text-zinc-300 font-mono">{timeSince(lastFetch)}</span>
          </div>
          {generatedAt && (
            <div>
              state:{' '}
              <span className="text-zinc-400 font-mono">{timeSince(new Date(generatedAt))}</span>
            </div>
          )}
        </div>
      </div>

      {summary && view === 'dashboard' && (
        <div className="w-full mt-4 overflow-x-auto">
          <div
            className="grid grid-cols-4 2xl:grid-cols-7 gap-2"
            style={{ minWidth: '600px' }}
          >
          <StatusStat
            label="Available"
            count={availableProviders.length}
            providers={availableProviders}
            specs={specs}
            accent="text-zinc-100"
          />
          <StatusStat
            label="Paid backup"
            count={backupProviders.length}
            providers={backupProviders}
            specs={specs}
            accent="text-sky-300"
          />
          <StatusStat label="Critical" group={summary.critical} specs={specs} accent="text-amber-300" />
          <StatusStat label="High" group={summary.high} specs={specs} accent="text-orange-300" />
          <StatusStat label="Cooldown" group={summary.exhausted} specs={specs} accent="text-red-300" />
          <StatusStat
            label="Unavailable"
            group={summary.unavailable}
            specs={specs}
            accent="text-zinc-400"
          />
          <StatusStat label="Metered" group={summary.metered} specs={specs} accent="text-blue-300" />
          </div>
        </div>
      )}

      {summary?.top_recommendation && view === 'dashboard' && (
        <div
          className="w-full card !p-3 flex flex-wrap items-baseline gap-x-3 gap-y-1 mt-2"
          title="The model the router would pick right now (lowest priority with at least 10% headroom in every cap)"
        >
          <span className={LABEL_CLS}>Next pick</span>
          <span className="text-sm font-medium text-emerald-300">
            ★ {summary.top_recommendation.display_name ?? summary.top_recommendation.model_id}
          </span>
          <span className="text-[11px] text-zinc-500">
            {labelOfProvider(specs, summary.top_recommendation.provider)}
            {summary.top_recommendation.tier_type !== 'metered' &&
              ` · ${fmtPct(freePct(summary.top_recommendation.capacity.used_pct))} free`}
          </span>
        </div>
      )}

      <span className="sr-only" aria-live="polite">
        {error ? `Error: ${error}` : 'State updated'}
      </span>
    </header>
  );
}

/**
 * A status panel: the count, plus the NAMES of the providers behind it.
 * `providers` can be given directly (e.g. the available-providers panel) or via `group`.
 */
function StatusStat({
  label,
  count,
  providers,
  group,
  specs,
  accent,
}: {
  label: string;
  count?: number;
  providers?: Provider[];
  group?: StatusGroup;
  specs: Map<string, CardLike>;
  accent: string;
}) {
  const n = count ?? group?.count ?? 0;
  const list = providers ?? group?.providers ?? [];

  return (
    <div
      className="card !p-3 flex flex-col min-w-0"
      title={`${label}: ${n} provider${n === 1 ? '' : 's'}`}
    >
      <div className="flex items-baseline justify-between gap-2">
        <span className={LABEL_CLS}>{label}</span>
        <span className={`stat-num text-lg ${accent}`}>{n}</span>
      </div>
      <div className="mt-1.5 flex flex-wrap gap-1">
        {list.length > 0 ? (
          list.map((p) => {
            const spec = specFor(specs, p);
            return <ProviderChip key={p} spec={spec} className="!px-1.5 !py-0 text-[10px]" />;
          })
        ) : (
          <span className="text-[11px] text-zinc-600">none</span>
        )}
      </div>
    </div>
  );
}

/** Status words shown in the legend, with their accent tone. The emoji / label
 *  / description come from `statusMeta` so they can't drift from the card chips. */
const LEGEND: {
  status: 'CRITICAL' | 'MODERATE' | 'cooldown' | 'metered' | 'unavailable';
  tone: string;
}[] = [
  { status: 'CRITICAL', tone: 'text-amber-300' },
  { status: 'MODERATE', tone: 'text-emerald-300' },
  { status: 'cooldown', tone: 'text-red-300' },
  { status: 'metered', tone: 'text-blue-300' },
  { status: 'unavailable', tone: 'text-zinc-400' },
];

function Legend({ defaultRefreshSeconds }: { defaultRefreshSeconds: number }) {
  return (
    <footer className="mt-10 pt-6 border-t border-surface-700/60">
      <h2 className="text-xs uppercase tracking-wider text-zinc-500 mb-3">Status legend</h2>
      <ul className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-3">
        {LEGEND.map(({ status, tone }) => {
          const meta = statusMeta(status);
          return (
            <li key={status} className="card !p-3 flex items-start gap-3" title={meta.description}>
              <span className="text-lg leading-none mt-0.5" aria-hidden>
                {meta.emoji}
              </span>
              <div>
                <div className={`text-sm font-medium ${tone}`}>{meta.label}</div>
                <div className="text-xs text-zinc-500 mt-0.5">{meta.description}</div>
              </div>
            </li>
          );
        })}
      </ul>
      <p className="text-[11px] text-zinc-600 mt-6">
        Per-card auto-refresh (default {defaultRefreshSeconds}s) · routed to lowest routing_priority ·
        token usage read from local CLI logs (Claude Code, Codex, Kimi Code, Qwen)
      </p>
    </footer>
  );
}

function RefreshIcon({ spinning }: { spinning: boolean }) {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className={spinning ? 'animate-spin' : undefined}
    >
      {/* Arc stops short of the arrowhead on both ends so the round caps keep a gap. */}
      <path d="M19.1 17.5A9 9 0 1 1 12.3 3" />
      <path d="M21 3v6h-6" />
    </svg>
  );
}

/** Card-density icon: two large tiles (comfortable) or a tight grid (compact). */
function DensityIcon({ compact }: { compact: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      {compact ? (
        <>
          <rect x="3" y="3" width="5" height="5" rx="1" />
          <rect x="9.5" y="3" width="5" height="5" rx="1" />
          <rect x="16" y="3" width="5" height="5" rx="1" />
          <rect x="3" y="9.5" width="5" height="5" rx="1" />
          <rect x="9.5" y="9.5" width="5" height="5" rx="1" />
          <rect x="16" y="9.5" width="5" height="5" rx="1" />
          <rect x="3" y="16" width="5" height="5" rx="1" />
          <rect x="9.5" y="16" width="5" height="5" rx="1" />
          <rect x="16" y="16" width="5" height="5" rx="1" />
        </>
      ) : (
        <>
          <rect x="3" y="3" width="8" height="8" rx="1.5" />
          <rect x="13" y="3" width="8" height="8" rx="1.5" />
          <rect x="3" y="13" width="8" height="8" rx="1.5" />
          <rect x="13" y="13" width="8" height="8" rx="1.5" />
        </>
      )}
    </svg>
  );
}

function LoadingScreen() {
  return (
    <div className="min-h-screen flex items-center justify-center">
      <div className="text-center">
        <div className="inline-block w-8 h-8 border-2 border-surface-700 border-t-accent-500 rounded-full animate-spin" />
        <p className="text-sm text-zinc-500 mt-3">Loading quota state…</p>
      </div>
    </div>
  );
}

function EmptyState() {
  return (
    <div className="mt-6 card text-center py-16">
      <p className="text-zinc-300 font-medium">No buckets in state.</p>
      <p className="text-sm text-zinc-500 mt-1">
        Wait for the next scraper tick or run <code className="font-mono">npm run reset-state</code>.
      </p>
    </div>
  );
}
