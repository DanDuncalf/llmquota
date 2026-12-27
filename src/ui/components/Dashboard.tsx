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
import type { ReactNode } from 'react';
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
import { CompactList } from './CompactList.js';
import { ALERT_CUSTOM, CustomMenuRow, REFRESH_CUSTOM, VIEW_CUSTOM } from './CardOptions.js';
import type { CardAliasInfo } from './CardOptions.js';
import type { CompactRowData } from './CompactList.js';
import { CardList } from './CardList.js';
import { APP_TITLE, APP_VENDOR, APP_VERSION_LABEL } from '../../version.js';
import type {
  AlertSettings,
  NormalizedQuotaBucket,
  Provider,
  QuotaStateFile,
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
import { hiddenProviderIds, windowHours } from '../../lib/windows.js';
import { ALERT_THRESHOLD_OPTIONS, diffAlertArrivals } from '../../lib/alerts.js';
import {
  ensureNotifyPermission,
  loadSeenAlertIds,
  notifyAlertArrivals,
  saveSeenAlertIds,
} from '../lib/notify.js';
import { accountKey } from '../../lib/availability.js';
import { isFullyUnavailable } from '../../lib/recommend.js';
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
import { specFor, specMap } from '../lib/specs.js';
import type { CardLike } from '../lib/specs.js';
import {
  cardKey,
  loadCardOrder,
  loadDashboardLayout,
  loadHideUnavailable,
  loadOnTop,
  loadSortMode,
  moveKey,
  saveCardOrder,
  saveDashboardLayout,
  onTopNow,
  saveHideUnavailable,
  saveOnTop,
  saveSortMode,
} from '../lib/cardOrder.js';
import type { DashboardLayout, OnTopPref, SortMode } from '../lib/cardOrder.js';
import { THEME_OPTIONS, useTheme } from '../lib/theme.js';
import type { ThemePref } from '../lib/theme.js';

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
  const [layout, setLayout] = useState<DashboardLayout>(loadDashboardLayout);
  const [hideUnavailable, setHideUnavailable] = useState<boolean>(loadHideUnavailable);
  const [onTop, setOnTop] = useState<OnTopPref>(loadOnTop);
  const [theme, setTheme] = useTheme();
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

  const handleAliasChange = useCallback(
    (provider: string, account: string | undefined, alias: string | null) =>
      withMenuBusy(provider, () =>
        updatePulseSettings({ account_aliases: { [provider]: { [account ?? '']: alias } } }),
      ),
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
  // Cards with no usable window sit at the bottom (or leave, if asked); a
  // card still waiting for its first scrape keeps its place.
  const ordered = useMemo(() => {
    const sorted = sortGroups(grouped, sortMode, customOrder, specs);
    const dead = (g: ProviderGroup) => !g.pending && isFullyUnavailable(g.buckets);
    const live = sorted.filter((g) => !dead(g));
    return hideUnavailable ? live : [...live, ...sorted.filter(dead)];
  }, [grouped, sortMode, customOrder, specs, hideUnavailable]);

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

  const toggleLayout = useCallback(() => {
    setLayout((l) => {
      const next: DashboardLayout = l === 'list' ? 'cards' : 'list';
      saveDashboardLayout(next);
      return next;
    });
  }, []);

  const handleHideUnavailable = useCallback((hide: boolean) => {
    setHideUnavailable(hide);
    saveHideUnavailable(hide);
  }, []);

  const handleOnTop = useCallback((pref: OnTopPref) => {
    setOnTop(pref);
    saveOnTop(pref);
  }, []);

  // The desktop viewer (llmquota-app) keeps its window above others per the
  // Always on top setting; a browser tab has no such bridge and ignores it.
  useEffect(() => {
    viewerIpc()?.postMessage(`on_top:${onTopNow(onTop, layout) ? 1 : 0}`);
  }, [onTop, layout]);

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

  const aliasOf = (provider: string, account?: string): string =>
    pulseSettings?.settings.account_aliases?.[provider]?.[account ?? ''] ?? '';
  const aliasInfoFor = (provider: string, label: string, account?: string): CardAliasInfo => ({
    value: aliasOf(provider, account),
    placeholder: account ?? label,
    onChange: (alias) => void handleAliasChange(provider, account, alias),
  });

  if (state.loading && !state.data) {
    return <LoadingScreen />;
  }

  const cardMenuFor = (provider: string) => ({
    busy: menuBusy === provider,
    onRefresh: () => void handleCardRefresh(provider),
    onHide: () => void handleCardHide(provider),
    onEdit: () => handleCardEdit(provider),
    // Shipped card JSON is a repo default: no delete, only Hide.
    ...(cards.find((c) => c.id === provider)?.source === 'user'
      ? { onDelete: () => void handleCardDelete(provider) }
      : {}),
  });

  const cardFor = (group: ProviderGroup, drag?: boolean) => {
    const { provider, account, buckets, pending } = group;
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
        alias={aliasInfoFor(provider, specFor(specs, provider).label, account)}
        topRecommendation={topRecommendation}
        pending={pending}
        compact
        menu={cardMenuFor(provider)}
        drag={
          drag
            ? {
                dragging: dragKey === key,
                isOver: overKey === key && dragKey !== key,
                onDragStart: () => handleDragStart(key),
                onDragOver: () => handleDragOver(key),
                onDrop: () => handleDrop(key),
                onDragEnd: handleDragEnd,
              }
            : undefined
        }
      />
    );
  };

  const listRows: CompactRowData[] = ordered.map((group) => ({
    key: cardKey(group.provider, group.account),
    spec: specFor(specs, group.provider),
    account: group.account,
    alias: aliasOf(group.provider, group.account) || undefined,
    buckets: group.buckets,
    models: modelsByProvider.get(accountKey(group)),
    pulse: pulseByKey.get(pulseKeyOf(group)),
    refresh: refreshInfoFor(group.provider),
    view: viewInfoFor(group.provider),
    card: cardFor(group),
  }));

  const width =
    view === 'cards'
      ? 'max-w-[1500px] mx-auto px-6 py-4'
      : layout === 'list'
        ? 'max-w-[440px] mx-auto px-2 py-2'
        : 'max-w-none px-3 py-3';

  return (
    <div className={`min-h-screen ${width}`}>
      <Header
        view={view}
        onView={setView}
        layout={layout}
        onToggleLayout={toggleLayout}
        cardCount={cards.length}
        error={state.error}
        updatedAt={state.data?.state.generated_at}
        settings={
          <SettingsMenu
            sortMode={sortMode}
            onSortChange={handleSortChange}
            hasCustomOrder={customOrder.length > 0}
            theme={theme}
            onThemeChange={setTheme}
            hideUnavailable={hideUnavailable}
            onHideUnavailableChange={handleHideUnavailable}
            onTop={viewerIpc() ? onTop : undefined}
            onOnTopChange={handleOnTop}
            onReload={() => void handleFullRefresh()}
            lastFetch={state.lastFetch}
            generatedAt={state.data?.state.generated_at}
            source={state.data?.state.source}
            refreshSeconds={defaultRefreshSeconds}
            viewSeconds={defaultViewSeconds}
            smartQuiet={pulseSettings?.settings.smart_quiet ?? true}
            alerts={pulseSettings?.settings.alerts ?? DEFAULT_ALERTS}
            busy={globalBusy}
            onRefreshChange={(seconds) => void handleGlobalSettings({ refresh_seconds: seconds })}
            onViewChange={(seconds) => void handleGlobalSettings({ view_seconds: seconds })}
            onSmartQuietChange={() =>
              void handleGlobalSettings({ smart_quiet: !(pulseSettings?.settings.smart_quiet ?? true) })
            }
            onAlertsChange={(patch) => void handleGlobalSettings({ alerts: patch })}
          />
        }
      />

      {state.error && (
        <div className="mt-2 card !p-3 border-red-500/40 bg-red-500/10">
          <h2 className="text-sm font-semibold text-red-300">Couldn't reach /api/quota-state</h2>
          <p className="mt-1 text-xs text-red-200/80">{state.error}</p>
          <p className="mt-1 text-xs text-zinc-400">Is the llmquota daemon running?</p>
        </div>
      )}

      {notice && (
        <div className="mt-2 card !p-3 border-amber-500/40 bg-amber-500/10 flex items-center justify-between gap-3">
          <p className="text-xs text-amber-100">{notice}</p>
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
        state.data &&
        (ordered.length === 0 ? (
          <EmptyState />
        ) : layout === 'list' ? (
          <CompactList rows={listRows} topRecommendation={topRecommendation} />
        ) : (
          <div
            className="mt-3 animate-fade-in grid gap-3"
            style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(210px, 1fr))' }}
          >
            {ordered.map((group) => cardFor(group, true))}
          </div>
        ))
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
const ON_TOP_OPTIONS: Array<{ value: OnTopPref; label: string; title: string }> = [
  { value: 'list', label: 'In the small list', title: 'Keep the window above others while it shows the compact list' },
  { value: 'always', label: 'Always', title: 'Keep the window above others in every view' },
  { value: 'off', label: 'Off', title: 'A normal window' },
];

/** The desktop viewer's message bridge (wry's window.ipc), absent in a browser. */
function viewerIpc(): { postMessage: (msg: string) => void } | undefined {
  const ipc = (window as unknown as { ipc?: { postMessage?: unknown } }).ipc;
  return ipc && typeof ipc.postMessage === 'function' ? (ipc as { postMessage: (m: string) => void }) : undefined;
}

function SettingsMenu({
  sortMode,
  onSortChange,
  hasCustomOrder,
  theme,
  onThemeChange,
  hideUnavailable,
  onHideUnavailableChange,
  onTop,
  onOnTopChange,
  onReload,
  lastFetch,
  generatedAt,
  source,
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
  sortMode: SortMode;
  onSortChange: (mode: SortMode) => void;
  hasCustomOrder: boolean;
  theme: ThemePref;
  onThemeChange: (theme: ThemePref) => void;
  hideUnavailable: boolean;
  onHideUnavailableChange: (hide: boolean) => void;
  /** Absent outside the desktop viewer, where it cannot work. */
  onTop?: OnTopPref;
  onOnTopChange: (pref: OnTopPref) => void;
  onReload: () => void;
  lastFetch: Date | null;
  generatedAt: string | undefined;
  source: string | undefined;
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
  const sectionCls = 'px-3 py-1 text-[10px] uppercase tracking-wider text-zinc-500';

  return (
    <HamburgerMenu
      busy={busy}
      label="Settings"
      title="Settings: order, theme, refresh, graph view and alerts"
      icon={<GearIcon />}
      width={224}
      buttonClassName={TOOL_BTN}
    >
      {(close) => {
        const run = (fn: () => void) => () => {
          close();
          fn();
        };
        const sortOptions: [SortMode, string][] = [
          ['alpha', 'A→Z'],
          ['availability', 'Most available'],
          ['underutilized', 'Most underutilized'],
          ['expiring', 'Use it or lose it'],
          ...(hasCustomOrder ? ([['custom', 'Custom order']] as [SortMode, string][]) : []),
        ];
        return (
          <>
            <div className={sectionCls}>Order</div>
            {sortOptions.map(([mode, label]) => {
              const active = sortMode === mode;
              return (
                <button
                  key={mode}
                  role="menuitemradio"
                  aria-checked={active}
                  title={SORT_TITLE[mode]}
                  className={optionCls(active)}
                  onClick={run(() => onSortChange(mode))}
                >
                  <span>{label}</span>
                  {active && <span aria-hidden>✓</span>}
                </button>
              );
            })}
            <button
              role="menuitemcheckbox"
              aria-checked={hideUnavailable}
              className={optionCls(hideUnavailable)}
              title="Leave out cards with no usable window at all (otherwise they sit at the bottom, greyed out)"
              onClick={run(() => onHideUnavailableChange(!hideUnavailable))}
            >
              <span>Hide unavailable cards</span>
              {hideUnavailable && <span aria-hidden>✓</span>}
            </button>
            <div className="my-1 border-t border-surface-700/60" />
            <div className={sectionCls}>Theme</div>
            {THEME_OPTIONS.map(({ value, label }) => {
              const active = theme === value;
              return (
                <button
                  key={value}
                  role="menuitemradio"
                  aria-checked={active}
                  className={optionCls(active)}
                  onClick={run(() => onThemeChange(value))}
                >
                  <span>{label}</span>
                  {active && <span aria-hidden>✓</span>}
                </button>
              );
            })}
            {onTop && (
              <>
                <div className="my-1 border-t border-surface-700/60" />
                <div className={sectionCls}>Always on top</div>
                {ON_TOP_OPTIONS.map(({ value, label, title }) => {
                  const active = onTop === value;
                  return (
                    <button
                      key={value}
                      role="menuitemradio"
                      aria-checked={active}
                      className={optionCls(active)}
                      title={title}
                      onClick={run(() => onOnTopChange(value))}
                    >
                      <span>{label}</span>
                      {active && <span aria-hidden>✓</span>}
                    </button>
                  );
                })}
              </>
            )}
            <div className="my-1 border-t border-surface-700/60" />
            <div className={sectionCls}>Global refresh</div>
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
            <CustomMenuRow
              className={optionCls}
              busy={busy}
              value={refreshSeconds}
              presets={PULSE_REFRESH_OPTIONS}
              format={formatPulseRefresh}
              custom={REFRESH_CUSTOM}
              onChange={onRefreshChange}
            />
            <div className="my-1 border-t border-surface-700/60" />
            <div className={sectionCls}>Global graph view</div>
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
            <CustomMenuRow
              className={optionCls}
              busy={busy}
              value={viewSeconds}
              presets={PULSE_VIEW_OPTIONS}
              format={formatPulseView}
              custom={VIEW_CUSTOM}
              onChange={onViewChange}
            />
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
            <CustomMenuRow
              className={optionCls}
              busy={busy}
              value={alerts.used_pct_threshold}
              presets={ALERT_THRESHOLD_OPTIONS}
              format={(p) => `${p}%`}
              custom={ALERT_CUSTOM}
              onChange={(pct) => onAlertsChange({ used_pct_threshold: pct })}
            />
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
            <div className="my-1 border-t border-surface-700/60" />
            <button
              role="menuitem"
              className={itemCls}
              title="Reload displayed data — use a card's menu → Refresh to re-poll a provider"
              onClick={run(onReload)}
            >
              Reload data
            </button>
            <div className="px-3 pt-1 pb-0.5 text-[10px] leading-relaxed text-zinc-500">
              <div>
                {APP_TITLE} {APP_VERSION_LABEL} ·{' '}
                {source === 'mock' ? 'mock data' : 'live data'}
              </div>
              <div>
                fetched {timeSince(lastFetch)}
                {generatedAt && <> · state {timeSince(new Date(generatedAt))}</>}
              </div>
            </div>
          </>
        );
      }}
    </HamburgerMenu>
  );
}


const TOOL_BTN =
  'flex h-7 items-center gap-1.5 rounded-md border border-surface-700 bg-surface-800 px-2 text-xs text-zinc-300 transition-colors hover:bg-surface-700 hover:text-zinc-100 disabled:opacity-50 focus:outline-none focus-visible:ring-1 focus-visible:ring-accent-500/60';

/**
 * The one-line toolbar: logo and name, then (on the dashboard) the list/cards
 * switch, Settings, and Cards — or Dashboard while the card registry is open.
 */
function Header({
  view,
  onView,
  layout,
  onToggleLayout,
  cardCount,
  error,
  settings,
  updatedAt,
}: {
  view: 'dashboard' | 'cards';
  onView: (v: 'dashboard' | 'cards') => void;
  layout: DashboardLayout;
  onToggleLayout: () => void;
  cardCount: number;
  error: string | null;
  settings: ReactNode;
  /** When the scraper last wrote state.json: the one update time on screen. */
  updatedAt?: string;
}) {
  const updated = updatedAt ? new Date(updatedAt) : null;
  return (
    <header className="flex items-center gap-2">
      <a
        href="https://threadbull.com"
        target="_blank"
        rel="noopener noreferrer"
        title={`${APP_TITLE} by ${APP_VENDOR} — threadbull.com`}
        aria-label="Open threadbull.com"
        className="-ml-1 flex min-w-0 items-center gap-1.5 rounded-md px-1 py-0.5 text-zinc-100 transition-colors hover:bg-surface-800 focus:outline-none focus-visible:ring-1 focus-visible:ring-accent-500/60"
      >
        <LogoMark />
        <span className="truncate text-sm font-semibold tracking-tight">{APP_TITLE}</span>
      </a>
      {updated && !Number.isNaN(updated.getTime()) && (
        <span
          className="truncate text-[10px] text-zinc-500"
          title={`Data last written ${updated.toLocaleString()}`}
        >
          updated {timeSince(updated)}
        </span>
      )}
      <span className="flex-1" />
      {view === 'dashboard' && (
        <button
          type="button"
          onClick={onToggleLayout}
          aria-pressed={layout === 'cards'}
          title={layout === 'list' ? 'Show the full cards' : 'Back to the compact list'}
          aria-label={layout === 'list' ? 'Show the full cards' : 'Show the compact list'}
          className={TOOL_BTN}
        >
          {layout === 'list' ? <ExpandIcon /> : <CollapseIcon />}
        </button>
      )}
      {settings}
      {view === 'dashboard' ? (
        <button
          type="button"
          onClick={() => onView('cards')}
          title={`Card registry (${cardCount}) — add, edit, hide or delete card specs`}
          className={TOOL_BTN}
        >
          <CardsIcon />
          <span>Cards</span>
        </button>
      ) : (
        <button
          type="button"
          onClick={() => onView('dashboard')}
          title="Back to the dashboard"
          className={TOOL_BTN}
        >
          <ListIcon />
          <span>Dashboard</span>
        </button>
      )}
      <span className="sr-only" aria-live="polite">
        {error ? `Error: ${error}` : 'State updated'}
      </span>
    </header>
  );
}

/** The llmquota wave mark (also the favicon). */
function LogoMark() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true" className="shrink-0 text-accent-400">
      <path d="M3 7c5 0 6 10 11 10 3 0 4-3 7-3" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
      <path d="M3 12h18" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" opacity=".55" />
    </svg>
  );
}

function Icon({ children }: { children: ReactNode }) {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {children}
    </svg>
  );
}

function GearIcon() {
  return (
    <Icon>
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
    </Icon>
  );
}

function CardsIcon() {
  return (
    <Icon>
      <rect x="3" y="3" width="7" height="7" rx="1.5" />
      <rect x="14" y="3" width="7" height="7" rx="1.5" />
      <rect x="3" y="14" width="7" height="7" rx="1.5" />
      <rect x="14" y="14" width="7" height="7" rx="1.5" />
    </Icon>
  );
}

function ListIcon() {
  return (
    <Icon>
      <path d="M8 6h13M8 12h13M8 18h13" />
      <path d="M3 6h.01M3 12h.01M3 18h.01" />
    </Icon>
  );
}

function ExpandIcon() {
  return (
    <Icon>
      <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
    </Icon>
  );
}

function CollapseIcon() {
  return (
    <Icon>
      <path d="M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7" />
    </Icon>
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
