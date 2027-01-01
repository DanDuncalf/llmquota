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

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import type { ReactNode } from 'react';
import {
  deleteCard,
  fetchDiscover,
  fetchHealth,
  fetchAccess,
  setPort,
  fetchQuotaState,
  resetAccessKey,
  setLan,
  setTls,
  refreshCard,
  saveCard,
  updatePulseSettings,
  ApiError,
  getServerVersion,
  serverVersionMismatch,
  subscribeServerVersion,
} from '../lib/api.js';
import type { AccessView, DetectedProvider, DiscoverResponse, PulseSettingsPatch, QuotaStateResponse } from '../lib/api.js';
import {
  ADMIN_WARNING,
  KEY_PROBLEMS,
  formatLink,
  isLoopbackHost,
  keyProblemMessage,
  LINK_ERROR_MESSAGES,
  linkBaseUrl,
  parseLink,
  setKey,
} from '../lib/access.js';
import { ProviderCard } from './ProviderCard.js';
import type { CardAlertInfo, CardRefreshInfo, CardViewInfo } from './ProviderCard.js';
import { HamburgerMenu } from './HamburgerMenu.js';
import { CompactList } from './CompactList.js';
import {
  ALERT_CUSTOM,
  CheckField,
  ChoiceField,
  formatLogHours,
  formatLogKeep,
  LOG_HOURS_CUSTOM,
  LOG_HOURS_OPTIONS,
  LOG_KEEP_CUSTOM,
  LOG_KEEP_OPTIONS,
  OK_BTN,
  REFRESH_CUSTOM,
  VIEW_CUSTOM,
} from './CardOptions.js';
import type { CardAliasInfo } from './CardOptions.js';
import type { CompactRowData } from './CompactList.js';
import { CardList } from './CardList.js';
import { ProviderPicker } from './ProviderPicker.js';
import { APP_TITLE, APP_VENDOR, APP_VERSION_LABEL } from '../../version.js';
import type {
  AlertSettings,
  LogSettings,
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
  loadCardStyle,
  loadDashboardLayout,
  loadGraphViews,
  loadHideUnavailable,
  loadSortMode,
  loadSortReversed,
  moveKey,
  saveCardOrder,
  saveCardStyle,
  saveDashboardLayout,
  saveGraphViews,
  saveHideUnavailable,
  saveSortMode,
  saveSortReversed,
  setGraphView,
} from '../lib/cardOrder.js';
import type { CardStyle, DashboardLayout, GraphViews, SortMode } from '../lib/cardOrder.js';
import { DIAL_CARD_MIN_W } from '../lib/dial.js';
import { useTheme } from '../lib/theme.js';
import { hoverMotion, leaveMotion, logoPaths, toSvgPath } from '../lib/logo.js';
import type { LogoMotion } from '../lib/logo.js';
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
  alpha: 'Name — alphabetical by provider label (▼ A→Z, ▲ Z→A)',
  availability:
    "Availability — remaining % on the plan's highest-level window, then metered balance, then unavailable",
  underutilized:
    'Utilization — burn vs. elapsed window time (▼ least used first, ▲ most used first)',
  expiring:
    'Expiring — window time left with ≥10% free (▼ soonest first, ▲ latest first)',
  custom: 'Custom — your drag-and-drop order (▼ saved order, ▲ reversed)',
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

/** The page was opened on the server's own machine: no key, every control. */
const IS_LOCAL = typeof window === 'undefined' || isLoopbackHost(window.location.hostname);
const READ_ONLY_HINT = "This link can only read. Use the server's admin link to change settings.";
/** Under a read-only link, why the server's settings are greyed out. */
const READ_ONLY_NOTE = "Read-only link: these are the server's and can't change here. Open its admin link to change them.";

/** The refusal code when the server turned this page's key away. */
function keyProblemOf(err: unknown): string | null {
  return err instanceof ApiError && err.code && KEY_PROBLEMS.has(err.code) ? err.code : null;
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
  const [sortReversed, setSortReversed] = useState<boolean>(loadSortReversed);
  const [customOrder, setCustomOrder] = useState<string[]>(loadCardOrder);
  // The web page has no small list (the desktop clients do): it always shows
  // the full cards. The list's code stays, behind COMPACT_VIEW.
  const [layout, setLayout] = useState<DashboardLayout>(() => (COMPACT_VIEW ? loadDashboardLayout() : 'cards'));
  const [hideUnavailable, setHideUnavailable] = useState<boolean>(loadHideUnavailable);
  const [cardStyle, setCardStyle] = useState<CardStyle>(loadCardStyle);
  // The graph ranges are this page's (kept in this browser), not the server's.
  const [graphViews, setGraphViews] = useState<GraphViews | null>(loadGraphViews);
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

  // Remote access: what this page may do, and a refusal of its key.
  const [access, setAccess] = useState<AccessView | null>(null);
  const [keyProblem, setKeyProblem] = useState<string | null>(null);
  const keyProblemRef = useRef<string | null>(null);
  keyProblemRef.current = keyProblem;
  const role = IS_LOCAL ? 'owner' : access && !access.local ? access.role : null;
  const canWrite = role === 'owner' || role === 'admin';
  const canManage = role === 'owner';
  const canWriteRef = useRef(canWrite);
  canWriteRef.current = canWrite;
  // Provider discovery (local owner only) and first-run picker modal.
  const [discover, setDiscover] = useState<DiscoverResponse | null>(null);
  const [pickerMode, setPickerMode] = useState<'onboarding' | 'manual' | null>(null);
  const [discovering, setDiscovering] = useState(false);
  const discoveredOnceRef = useRef(false);
  const detectedMap = useMemo<Map<string, DetectedProvider>>(
    () => new Map((discover?.detected ?? []).map((d) => [d.id, d])),
    [discover],
  );
  const runDiscover = useCallback(async (openIfNeeded: boolean) => {
    setDiscovering(true);
    try {
      const res = await fetchDiscover();
      setDiscover(res);
      if (openIfNeeded && res.needs_onboarding) setPickerMode('onboarding');
    } catch {
      /* discovery is best-effort */
    } finally {
      setDiscovering(false);
    }
  }, []);
  useEffect(() => {
    if (!access?.local || discoveredOnceRef.current) return;
    discoveredOnceRef.current = true;
    void runDiscover(true);
  }, [access, runDiscover]);

  // Remote access opens as a dialog from Settings; the tray's Remote Access…
  // opens this page at #remote-access.
  const [remoteOpen, setRemoteOpen] = useState(false);
  // The port dialog: the server rolled off a port another program holds. The
  // tray opens this page at #port; otherwise the first client to ask shows it.
  const [portOpen, setPortOpen] = useState(false);
  useEffect(() => {
    const hash = window.location.hash;
    if (hash !== '#remote-access' && hash !== '#port') return;
    window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search);
    if (hash === '#remote-access') setRemoteOpen(true);
    else setPortOpen(true);
  }, []);
  useEffect(() => {
    fetchAccess(IS_LOCAL)
      .then((a) => {
        setAccess(a);
        if (a.local && a.port_prompt) setPortOpen(true);
      })
      .catch((err: unknown) => {
        const code = keyProblemOf(err);
        if (code) setKeyProblem(code);
      });
  }, []);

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
    const id = window.setTimeout(() => setNotice(null), 5_000);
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
      const code = keyProblemOf(err);
      if (code) setKeyProblem(code);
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
    notifyAlertArrivals(fresh, IS_LOCAL ? undefined : `LLMQuota \u00b7 ${window.location.host}`);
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
      if (!canWriteRef.current) {
        setNotice(READ_ONLY_HINT);
        return undefined;
      }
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
      else if (res) setNotice(`Refreshed ${specs.get(provider)?.label ?? provider}`);
    },
    [withMenuBusy, specs],
  );

  const handleCardRateChange = useCallback(
    (provider: string, seconds: number | null) =>
      withMenuBusy(provider, () => updatePulseSettings({ cards: { [provider]: seconds } })),
    [withMenuBusy],
  );

  const serverPulse = state.data?.pulse_settings?.settings;
  const changeGraphView = useCallback(
    (card: string | null, seconds: number | null) => {
      setGraphViews((current) => {
        const next = setGraphView(
          current,
          { view_seconds: serverPulse?.view_seconds ?? PULSE_VIEW_DEFAULT, card_views: serverPulse?.card_views },
          card,
          seconds,
        );
        saveGraphViews(next);
        return next;
      });
    },
    [serverPulse],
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
    if (!canWriteRef.current) {
      setNotice(READ_ONLY_HINT);
      return;
    }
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
    if (sortReversed) sorted.reverse();
    const dead = (g: ProviderGroup) => !g.pending && isFullyUnavailable(g.buckets);
    const live = sorted.filter((g) => !dead(g));
    return hideUnavailable ? live : [...live, ...sorted.filter(dead)];
  }, [grouped, sortMode, sortReversed, customOrder, specs, hideUnavailable]);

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
      const code = keyProblemOf(err);
      if (code) setKeyProblem(code);
      const msg = err instanceof ApiError ? err.message : String(err);
      setState((prev) => ({ ...prev, error: msg }));
    } finally {
      lastPolledRef.current.set(provider, Date.now());
      inflightRef.current.delete(provider);
    }
  }, []);

  const schedulerTick = useCallback(() => {
    const data = stateRef.current?.data;
    // A refused key stops polling: each try would count as another wrong key.
    if (!data || keyProblemRef.current) return;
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
    setSortReversed(false);
    saveSortReversed(false);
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

  const handleCardStyle = useCallback((style: CardStyle) => {
    setCardStyle(style);
    saveCardStyle(style);
  }, []);

  const handleHideUnavailable = useCallback((hide: boolean) => {
    setHideUnavailable(hide);
    saveHideUnavailable(hide);
  }, []);

  const handleSortChange = useCallback((mode: SortMode) => {
    setSortMode(mode);
    saveSortMode(mode);
  }, []);

  const handleToggleSortReversed = useCallback(() => {
    setSortReversed((prev) => {
      const next = !prev;
      saveSortReversed(next);
      return next;
    });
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
  const defaultViewSeconds = graphViews?.view_seconds ?? pulseSettings?.settings.view_seconds ?? PULSE_VIEW_DEFAULT;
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
    const overrideSeconds = graphViews
      ? (graphViews.cards[provider] ?? null)
      : (pulseSettings?.settings.card_views?.[provider] ?? null);
    return {
      globalSeconds: defaultViewSeconds,
      overrideSeconds,
      effectiveSeconds: overrideSeconds ?? defaultViewSeconds,
      onChange: (seconds) => changeGraphView(provider, seconds),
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

  /** The alert threshold (% used) marked on a card's dials; null while alerts are off. */
  const alertMarkFor = (provider: string): number | null => {
    const a = pulseSettings?.settings.alerts;
    if (a && !a.enabled) return null;
    const override = a?.cards?.[provider];
    return typeof override === 'number' ? override : (a?.used_pct_threshold ?? 90);
  };

  const aliasOf = (provider: string, account?: string): string =>
    pulseSettings?.settings.account_aliases?.[provider]?.[account ?? ''] ?? '';
  const aliasInfoFor = (provider: string, label: string, account?: string): CardAliasInfo => ({
    value: aliasOf(provider, account),
    placeholder: account ?? label,
    onChange: (alias) => void handleAliasChange(provider, account, alias),
  });

  if (keyProblem && !IS_LOCAL) {
    return <KeyPanel code={keyProblem} />;
  }

  if (state.loading && !state.data) {
    return <LoadingScreen />;
  }

  const cardMenuFor = (provider: string) => ({
    busy: menuBusy === provider,
    locked: !canWrite,
    onRefresh: () => void handleCardRefresh(provider),
    onHide: () => void handleCardHide(provider),
    onEdit: () => handleCardEdit(provider),
    // Shipped card JSON is a repo default: no delete, only Hide. Adding and
    // deleting cards happens only on the server's own machine.
    ...(canManage && cards.find((c) => c.id === provider)?.source === 'user'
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
        dials={cardStyle === 'dials'}
        alertMark={alertMarkFor(provider)}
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
        sortControl={
          view === 'dashboard' ? (
            <SortControl
              sortMode={sortMode}
              sortReversed={sortReversed}
              hasCustomOrder={customOrder.length > 0}
              onSortChange={handleSortChange}
              onToggleReversed={handleToggleSortReversed}
            />
          ) : null
        }
        settings={
          <SettingsMenu
            theme={theme}
            onThemeChange={setTheme}
            hideUnavailable={hideUnavailable}
            onHideUnavailableChange={handleHideUnavailable}
            cardStyle={cardStyle}
            onCardStyleChange={handleCardStyle}
            onReload={() => void handleFullRefresh()}
            lastFetch={state.lastFetch}
            generatedAt={state.data?.state.generated_at}
            source={state.data?.state.source}
            refreshSeconds={defaultRefreshSeconds}
            viewSeconds={defaultViewSeconds}
            smartQuiet={pulseSettings?.settings.smart_quiet ?? true}
            alerts={pulseSettings?.settings.alerts ?? DEFAULT_ALERTS}
            logs={pulseSettings?.settings.logs}
            busy={globalBusy}
            locked={!canWrite}
            role={role}
            onOpenRemoteAccess={access && access.local ? () => setRemoteOpen(true) : undefined}
            onRefreshChange={(seconds) => void handleGlobalSettings({ refresh_seconds: seconds })}
            onViewChange={(seconds) => changeGraphView(null, seconds)}
            onSmartQuietChange={() =>
              void handleGlobalSettings({ smart_quiet: !(pulseSettings?.settings.smart_quiet ?? true) })
            }
            onAlertsChange={(patch) => void handleGlobalSettings({ alerts: patch })}
            onLogsChange={(patch) => void handleGlobalSettings({ logs: patch })}
          />
        }
      />

      {portOpen && access && access.local && access.port_wanted !== undefined && (
        <PortDialog access={access} onClose={() => setPortOpen(false)} />
      )}

      {/* Status at the bottom of the window: notes fade, errors stay until dismissed. */}
      {(state.error || notice) && (
        <div className="pointer-events-none fixed inset-x-0 bottom-0 z-40 flex flex-col items-center gap-1.5 px-3 pb-3">
          {state.error && (
            <div className="pointer-events-auto card !p-2.5 w-full max-w-xl border-red-500/40 bg-red-500/10 flex items-start justify-between gap-3">
              <div className="min-w-0">
                <p className="text-xs font-semibold text-red-300">Couldn't reach the llmquota server</p>
                <p className="mt-0.5 text-xs text-red-200/80 break-words">{state.error}</p>
              </div>
              <button
                type="button"
                onClick={() => setState((s) => ({ ...s, error: null }))}
                aria-label="Dismiss error"
                className="shrink-0 text-xs text-red-300 hover:text-red-100 transition-colors"
              >
                Dismiss
              </button>
            </div>
          )}
          {notice && (
            <div className="pointer-events-auto card !p-2.5 w-full max-w-xl border-amber-500/40 bg-amber-500/10 flex items-center justify-between gap-3">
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
        </div>
      )}

      {remoteOpen && access && access.local && (
        <Dialog title="Remote access" onClose={() => setRemoteOpen(false)}>
          <RemoteAccessSection access={access} onChange={setAccess} />
        </Dialog>
      )}

      {pickerMode && (
        <ProviderPicker
          cards={cards}
          detected={discover?.detected ?? []}
          mode={pickerMode}
          scanning={discovering}
          onRescan={() => void runDiscover(false)}
          onClose={() => setPickerMode(null)}
          onApplied={async (msg) => {
            setPickerMode(null);
            setNotice(msg);
            await handleFullRefresh();
            void runDiscover(false);
          }}
        />
      )}

      {view === 'cards' ? (
        <CardList
          cards={cards}
          errors={cardErrors}
          bucketsByProvider={bucketsByProvider}
          editRequest={editRequest}
          onChanged={handleFullRefresh}
          detected={access?.local ? detectedMap : undefined}
          onOpenPicker={
            access?.local
              ? () => {
                  setPickerMode('manual');
                  void runDiscover(false);
                }
              : undefined
          }
          canWrite={canWrite}
          canManage={canManage}
        />
      ) : (
        state.data &&
        (ordered.length === 0 ? (
          <EmptyState />
        ) : layout === 'list' ? (
          <CompactList
            rows={listRows}
            topRecommendation={topRecommendation}
            onMove={(src, target) => {
              const keys = ordered.map((g) => cardKey(g.provider, g.account));
              const next = moveKey(keys, src, target);
              if (next) commitOrder(next);
            }}
          />
        ) : (
          <div
            className="mt-3 animate-fade-in grid gap-3"
            style={{ gridTemplateColumns: `repeat(auto-fill, minmax(${cardStyle === 'dials' ? DIAL_CARD_MIN_W : 210}px, 1fr))` }}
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
// The web page has no small list, so Always on top is simply on or off.
/** Whether the web page offers the small list (the desktop clients do). */
const COMPACT_VIEW = false;

const THEME_CHOICES: { value: ThemePref; label: string; icon: ReactNode }[] = [
  { value: 'system', label: "System: follow the computer's light or dark setting", icon: <MonitorIcon /> },
  { value: 'light', label: 'Light', icon: <SunIcon /> },
  { value: 'dark', label: 'Dark', icon: <MoonIcon /> },
];

function SortControl({
  sortMode,
  sortReversed,
  hasCustomOrder,
  onSortChange,
  onToggleReversed,
}: {
  sortMode: SortMode;
  sortReversed: boolean;
  hasCustomOrder: boolean;
  onSortChange: (mode: SortMode) => void;
  onToggleReversed: () => void;
}) {
  const sortOptions: { value: SortMode; label: string }[] = [
    { value: 'alpha', label: 'Name' },
    { value: 'availability', label: 'Availability' },
    { value: 'underutilized', label: 'Utilization' },
    { value: 'expiring', label: 'Expiring' },
    ...(hasCustomOrder ? [{ value: 'custom' as SortMode, label: 'Custom' }] : []),
  ];
  const label = sortOptions.find((o) => o.value === sortMode)?.label ?? 'Name';

  return (
    <div className="flex items-center gap-1">
      <HamburgerMenu
        label={`Sort order: ${label}`}
        title={`${SORT_TITLE[sortMode]}${sortReversed ? ' (reversed)' : ''}`}
        width={196}
        buttonClassName={TOOL_BTN}
        icon={
          <>
            <span className="truncate">{label}</span>
            <span aria-hidden="true" className="text-[9px] text-zinc-500">▾</span>
          </>
        }
      >
        {(close) => (
          <div className="py-1" role="menu" aria-label="Sort order">
            {sortOptions.map((opt) => {
              const active = opt.value === sortMode;
              return (
                <button
                  key={opt.value}
                  type="button"
                  role="menuitemradio"
                  aria-checked={active}
                  title={SORT_TITLE[opt.value]}
                  onClick={() => {
                    onSortChange(opt.value);
                    close();
                  }}
                  className={`flex w-full items-center justify-between gap-2 px-3 py-1.5 text-left text-xs transition-colors hover:bg-surface-700 ${
                    active ? 'text-emerald-300' : 'text-zinc-200'
                  }`}
                >
                  <span>{opt.label}</span>
                  {active && <span className="text-[10px]">✓</span>}
                </button>
              );
            })}
          </div>
        )}
      </HamburgerMenu>
      <button
        type="button"
        onClick={onToggleReversed}
        aria-pressed={sortReversed}
        aria-label={sortReversed ? 'Order reversed — click for normal order' : 'Reverse sort order'}
        title={sortReversed ? 'Order: reversed — click for normal order' : 'Order: normal — click to reverse'}
        className="flex h-7 w-7 items-center justify-center rounded-md border border-surface-700 bg-surface-800 text-zinc-200 transition-colors hover:bg-surface-700 hover:text-zinc-100 focus:outline-none focus-visible:ring-1 focus-visible:ring-accent-500/60"
      >
        <SortDirectionIcon reversed={sortReversed} />
      </button>
    </div>
  );
}

const CARD_STYLE_CHOICES: { value: CardStyle; label: string; title: string }[] = [
  { value: 'bars', label: 'Bars', title: 'Each window as a bar with % used, on the full cards' },
  { value: 'dials', label: 'Dials', title: 'Each window as a dial with % used, on the full cards' },
];

function SettingsMenu({
  theme,
  onThemeChange,
  hideUnavailable,
  onHideUnavailableChange,
  cardStyle,
  onCardStyleChange,
  onReload,
  lastFetch,
  generatedAt,
  source,
  refreshSeconds,
  viewSeconds,
  smartQuiet,
  alerts,
  logs,
  busy,
  locked,
  role,
  onOpenRemoteAccess,
  onRefreshChange,
  onViewChange,
  onSmartQuietChange,
  onAlertsChange,
  onLogsChange,
}: {
  theme: ThemePref;
  onThemeChange: (theme: ThemePref) => void;
  hideUnavailable: boolean;
  onHideUnavailableChange: (hide: boolean) => void;
  /** The full cards: each window as a bar or a dial. */
  cardStyle: CardStyle;
  onCardStyleChange: (style: CardStyle) => void;
  /** Absent outside the desktop viewer, where it cannot work. */
  onReload: () => void;
  lastFetch: Date | null;
  generatedAt: string | undefined;
  source: string | undefined;
  refreshSeconds: number;
  viewSeconds: number;
  smartQuiet: boolean;
  alerts: AlertSettings;
  /** The server's log settings; absent from older servers (no Logs group then). */
  logs: LogSettings | undefined;
  busy: boolean;
  /** A read-only link: the server's settings show but can't change. */
  locked: boolean;
  role: 'owner' | 'admin' | 'read' | null;
  /** Opens the Remote access dialog; absent unless the page runs on the server's machine. */
  onOpenRemoteAccess?: () => void;
  onRefreshChange: (seconds: number) => void;
  onViewChange: (seconds: number) => void;
  onSmartQuietChange: (enabled: boolean) => void;
  onAlertsChange: (patch: PulseSettingsPatch['alerts']) => void;
  onLogsChange: (patch: PulseSettingsPatch['logs']) => void;
}) {
  return (
    <HamburgerMenu
      busy={busy}
      label="Settings"
      title="Settings: theme, refresh, graph view and alerts"
      icon={<SlidersIcon />}
      width={248}
      buttonClassName={TOOL_BTN}
    >
      {(close) => {
        const fieldBusy = busy || locked;
        // Picks apply at once and keep the pane open, like the card's ☰.
        return (
          <div className="space-y-2.5 px-3 py-2">
            {role === 'admin' && (
              <p className="text-[10px] leading-snug text-amber-400">Opened with the admin link. {ADMIN_WARNING}</p>
            )}
            {/* Reload on top; the lists, most used first; every checkbox together; dialogs last. */}
            <button
              type="button"
              className={SMALL_BTN}
              title="Reload displayed data — use a card's menu → Refresh to re-poll a provider"
              onClick={() => {
                close();
                onReload();
              }}
            >
              ↻ Reload data
            </button>
            {/* This page's own settings first (kept in this browser, any link may
                change them), then the server's (shared by every device; greyed
                out under a read-only link). */}
            <Group label="This device" />
            <div className="flex items-center gap-1.5">
              <span className="mr-1 text-zinc-400" title="Theme" aria-label="Theme">
                <ThemeIcon />
              </span>
              {THEME_CHOICES.map(({ value, label, icon }) => {
                const active = theme === value;
                return (
                  <button
                    key={value}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    aria-label={label}
                    title={label}
                    onClick={() => onThemeChange(value)}
                    className={`flex h-[26px] w-[34px] items-center justify-center rounded-[5px] border transition-colors ${
                      active
                        ? 'border-emerald-400/60 bg-emerald-500/15 text-emerald-300'
                        : 'border-surface-600 bg-surface-900 text-zinc-400 hover:bg-surface-700 hover:text-zinc-100'
                    }`}
                  >
                    {icon}
                  </button>
                );
              })}
            </div>
            <div className="flex items-center gap-2" role="radiogroup" aria-label="Card style">
              <span className="w-[84px] shrink-0 text-[12px] text-zinc-300">Card style</span>
              {CARD_STYLE_CHOICES.map(({ value, label, title }) => {
                const active = cardStyle === value;
                return (
                  <button
                    key={value}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    title={title}
                    onClick={() => onCardStyleChange(value)}
                    className={`h-[24px] w-[52px] rounded-[5px] border text-[12px] transition-colors ${
                      active
                        ? 'border-emerald-400/60 bg-emerald-500/15 text-emerald-300'
                        : 'border-surface-600 bg-surface-900 text-zinc-400 hover:bg-surface-700 hover:text-zinc-100'
                    }`}
                  >
                    {label}
                  </button>
                );
              })}
            </div>
            <ChoiceField
              label="Graph view"
              busy={busy}
              override={viewSeconds}
              presets={PULSE_VIEW_OPTIONS}
              format={formatPulseView}
              custom={VIEW_CUSTOM}
              onChange={(v) => v !== null && onViewChange(v)}
            />
            <CheckField
              label="Hide unavailable cards"
              checked={hideUnavailable}
              title="Leave out cards with no usable window at all (otherwise they sit at the bottom, greyed out)"
              onChange={onHideUnavailableChange}
            />
            <Group label="Server" />
            <p className={`text-[10px] leading-snug ${locked ? 'text-amber-200' : 'text-zinc-500'}`}>
              {locked ? READ_ONLY_NOTE : 'Shared by every device that uses this server.'}
            </p>
            <ChoiceField
              label="Refresh rate"
              busy={fieldBusy}
              override={refreshSeconds}
              presets={PULSE_REFRESH_OPTIONS}
              format={formatPulseRefresh}
              custom={REFRESH_CUSTOM}
              onChange={(v) => v !== null && onRefreshChange(v)}
            />
            <ChoiceField
              label="Alert at"
              busy={fieldBusy}
              override={alerts.used_pct_threshold}
              presets={ALERT_THRESHOLD_OPTIONS}
              format={(p) => `${p}%`}
              custom={ALERT_CUSTOM}
              onChange={(v) => v !== null && onAlertsChange({ used_pct_threshold: v })}
            />
            <div className="space-y-1.5">
              <CheckField
                label="Smart quiet (5 min when idle)"
                checked={smartQuiet}
                busy={fieldBusy}
                title="Slow a card to 5-minute checks after 5 minutes without token movement, until movement or a manual Refresh."
                onChange={onSmartQuietChange}
              />
              <CheckField
                label="Alerts enabled"
                checked={alerts.enabled}
                busy={fieldBusy}
                title="Compute alerts at all. Off silences notifications; the active set still rides in /api/quota-state and the CLI JSON."
                onChange={(v) => onAlertsChange({ enabled: v })}
              />
              <CheckField
                label="Alert when provider unavailable"
                checked={alerts.notify_unavailable}
                busy={fieldBusy}
                title="Alert when a shown provider has no usable window at all."
                onChange={(v) => onAlertsChange({ notify_unavailable: v })}
              />
              <CheckField
                label="System notification"
                checked={alerts.toast}
                busy={fieldBusy}
                title="System notification for new alerts, shown by this dashboard tab through the Web Notification API (Windows routes it to the Action Center). Needs the tab open; the browser asks for permission once."
                onChange={(v) => {
                  if (v) void ensureNotifyPermission();
                  onAlertsChange({ toast: v });
                }}
              />
            </div>
            {logs && (
              <>
                <p className="pt-1 text-[10px] font-semibold uppercase tracking-wider text-zinc-400">Server logs</p>
                <CheckField
                  label="Keep a log"
                  checked={logs.enabled}
                  busy={fieldBusy}
                  title="Write what the server does to dated log files in its data folder."
                  onChange={(v) => onLogsChange({ enabled: v })}
                />
                <ChoiceField
                  label="Keep"
                  busy={fieldBusy || !logs.enabled}
                  override={logs.keep}
                  presets={LOG_KEEP_OPTIONS}
                  format={formatLogKeep}
                  custom={LOG_KEEP_CUSTOM}
                  onChange={(v) => v !== null && onLogsChange({ keep: v })}
                />
                <ChoiceField
                  label="Each log"
                  busy={fieldBusy || !logs.enabled}
                  override={logs.hours}
                  presets={LOG_HOURS_OPTIONS}
                  format={formatLogHours}
                  custom={LOG_HOURS_CUSTOM}
                  onChange={(v) => v !== null && onLogsChange({ hours: v })}
                />
              </>
            )}
            {onOpenRemoteAccess && (
              <>
                <Group />
                <div className="flex flex-wrap gap-1.5">
                    <button
                      type="button"
                      className={SMALL_BTN}
                      title="Let other devices use this computer: LAN, HTTPS, links and keys"
                      onClick={() => {
                        close();
                        onOpenRemoteAccess();
                      }}
                    >
                      Remote access…
                    </button>
                </div>
              </>
            )}
            <div className="text-[10px] leading-relaxed text-zinc-500">
              <div>
                {APP_TITLE} {APP_VERSION_LABEL} · {source === 'mock' ? 'mock data' : 'live data'}
              </div>
              <div>
                fetched {timeSince(lastFetch)}
                {generatedAt && <> · state {timeSince(new Date(generatedAt))}</>}
              </div>
            </div>
            <div className="flex">
              <button type="button" className={OK_BTN} title="Close (changes are saved as you make them)" onClick={close}>
                OK
              </button>
            </div>
          </div>
        );
      }}
    </HamburgerMenu>
  );
}


/** REMOTE ACCESS (this computer only): the LAN switch, both links, both resets. */
function RemoteAccessSection({
  access,
  onChange,
}: {
  access: Extract<AccessView, { local: true }>;
  onChange: (view: AccessView) => void;
}) {
  const [show, setShow] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const run = async (action: () => Promise<AccessView>) => {
    setBusy(true);
    setMessage(null);
    try {
      onChange(await action());
    } catch (err) {
      setMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };
  const copy = (text: string) => {
    void navigator.clipboard
      ?.writeText(text)
      .then(() => setMessage('Copied the link.'))
      .catch(() => setMessage("Couldn't copy: show the link and copy it from here."));
  };
  const reset = (role: 'read' | 'admin') => {
    const [self, other] = role === 'read' ? ['read-only', 'admin'] : ['admin', 'read-only'];
    const ok = window.confirm(
      `Reset the ${self} key?\n\nEvery device using the ${self} link will be disconnected until you give it the new one. ` +
        `Devices using the ${other} link, and this computer, keep working. This can't be undone.`,
    );
    if (ok) void run(() => resetAccessKey(role));
  };
  const rows: { role: 'read' | 'admin'; label: string; what: string }[] = [
    { role: 'read', label: 'Read-only link', what: 'Sees quotas, changes nothing.' },
    { role: 'admin', label: 'Admin link', what: 'Can also change settings.' },
  ];
  const caption = 'text-[10px] font-semibold uppercase tracking-wider text-zinc-500';
  return (
    <div className="space-y-3">
      <section className="space-y-1.5">
        <p className={caption}>Connections</p>
        <CheckField
          label="Allow LAN connections"
          checked={access.lan}
          busy={busy}
          title="Let other devices on your network use this computer's links"
          onChange={(v) => void run(() => setLan(v))}
        />
        <CheckField
          label="Use HTTPS"
          checked={access.tls}
          busy={busy}
          title="Encrypt other devices' connections. This computer stays on plain HTTP; the links change, the keys don't"
          onChange={(v) => {
            const ok = window.confirm(
              `Turn ${v ? 'on' : 'off'} HTTPS?\n\nEvery other device will need the new links, which start with ` +
                `${v ? 'https://' : 'http://'}. The keys don't change.`,
            );
            if (ok) void run(() => setTls(v));
          }}
        />
        {!access.lan && <p className="text-[11px] text-zinc-500">Other devices can't connect until LAN connections are on.</p>}
      </section>
      {rows.map(({ role, label, what }) => {
        const link = access[role].links[0];
        const masked = link ? `${link.split('/#')[0]}/#key=••••••` : 'No network address found';
        return (
          <section key={role} className="space-y-1.5">
            <div>
              <p className={caption}>{label}</p>
              <p className="text-[11px] text-zinc-400">{what}</p>
            </div>
            <div
              className={`rounded border border-surface-600 bg-surface-900 px-2 py-1.5 font-mono text-[11px] ${
                link ? 'text-zinc-300' : 'text-zinc-500'
              } ${show && link ? 'break-all' : 'truncate'}`}
            >
              {show && link ? link : masked}
            </div>
            <div className="flex flex-wrap gap-1.5">
              {link && (
                <>
                  <button
                    type="button"
                    className={SMALL_BTN}
                    title="Copy the link to paste into another device"
                    onClick={() => copy(link)}
                  >
                    Copy link
                  </button>
                  <button
                    type="button"
                    className={SMALL_BTN}
                    title="Show or hide the full links, keys included"
                    onClick={() => setShow((v) => !v)}
                  >
                    {show ? 'Hide links' : 'Show links'}
                  </button>
                </>
              )}
              <button
                type="button"
                disabled={busy || access[role].env}
                className={`${SMALL_BTN} text-red-300 disabled:opacity-40`}
                title={
                  access[role].env
                    ? "Set by the environment on this computer, so it can't be reset here"
                    : 'Make a new key: devices using the old link are disconnected'
                }
                onClick={() => reset(role)}
              >
                Reset key…
              </button>
            </div>
            {role === 'admin' && <p className="text-[11px] leading-snug text-amber-400">{ADMIN_WARNING}</p>}
          </section>
        );
      })}
      {message && <p className="text-[11px] text-zinc-400">{message}</p>}
    </div>
  );
}

/** A group in Settings: a thin rule (not above the first), then its heading. */
function Group({ label, first }: { label?: string; first?: boolean }) {
  return (
    <div className={first ? '' : 'border-t border-surface-700 pt-2.5'}>
      {label && <p className="text-[10px] font-semibold uppercase tracking-wider text-zinc-400">{label}</p>}
    </div>
  );
}

/** A dialog over the page: Escape or Done closes it. */
function Dialog({
  title,
  onClose,
  children,
  doneLabel = 'OK',
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  doneLabel?: string;
}) {
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [onClose]);
  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/50 px-3 pt-16"
      onPointerDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div role="dialog" aria-label={title} className="card w-full max-w-sm space-y-3">
        <h2 className="text-sm font-semibold text-zinc-100">{title}</h2>
        {children}
        <div className="flex">
          <button type="button" className={OK_BTN} onClick={onClose}>
            {doneLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

/**
 * The server serves on another port than it wanted because another program
 * held it. OK keeps that port (it stays the same on every start, so links
 * keep working); a different number moves the server there and this page
 * follows it.
 */
function PortDialog({ access, onClose }: { access: Extract<AccessView, { local: true }>; onClose: () => void }) {
  const [text, setText] = useState(String(access.port));
  const [error, setError] = useState<string | null>(null);
  const [moving, setMoving] = useState<number | null>(null);
  const n = Number(text.trim());
  const valid = Number.isInteger(n) && n >= 1024 && n <= 65535;
  const ok = () => {
    if (moving !== null) return;
    if (!valid) {
      setError('Enter a whole number from 1024 to 65535.');
      return;
    }
    setPort(n)
      .then((a) => {
        if (!a.local || a.restarting === undefined) {
          onClose();
          return;
        }
        // Follow the server to its new port once it answers there.
        const port = a.restarting;
        setMoving(port);
        const target = `${window.location.protocol}//${window.location.hostname}:${port}/`;
        const started = Date.now();
        const poll = () => {
          fetch(`${target}api/health`, { mode: 'no-cors' })
            .then(() => window.location.assign(target))
            .catch(() => {
              if (Date.now() - started < 30_000) window.setTimeout(poll, 500);
              else setError(`The server did not come back on port ${port}. Is it still running?`);
            });
        };
        window.setTimeout(poll, 800);
      })
      .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)));
  };
  return (
    <Dialog title="Port in use" onClose={ok} doneLabel="OK">
      <p className="text-[12px] leading-snug text-zinc-300">
        Another program is using port {access.port_wanted}, so llmquota is using port {access.port}. It will keep this port
        from now on, so links you share keep working. You can change it here.
      </p>
      <label className="flex items-center gap-2 text-[12px] text-zinc-400">
        Port
        <input
          type="number"
          min={1024}
          max={65535}
          step={1}
          autoFocus
          className={`w-24 rounded border bg-surface-900 px-2 py-1 text-[12px] text-zinc-100 outline-none focus:border-accent-500 ${
            text && !valid ? 'border-red-500' : 'border-surface-600'
          }`}
          value={text}
          disabled={moving !== null}
          onChange={(e) => {
            setText(e.target.value);
            setError(null);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') ok();
          }}
        />
      </label>
      {moving !== null && <p className="text-[11px] text-zinc-400">Restarting on port {moving}…</p>}
      {error && <p className="text-[11px] text-red-400">{error}</p>}
    </Dialog>
  );
}

const SMALL_BTN =
  'rounded border border-surface-600 px-1.5 py-0.5 text-[11px] text-zinc-300 transition-colors hover:bg-surface-700 hover:text-zinc-100';

/** The whole page when the server turns this page's key away. */
function KeyPanel({ code }: { code: string }) {
  const [pasted, setPasted] = useState('');
  const parsed = pasted.trim() ? parseLink(pasted) : null;
  const open = () => {
    if (!parsed?.ok) return;
    const link = parsed.link;
    if (linkBaseUrl(link) === `${window.location.protocol}//${window.location.hostname}:${window.location.port || (window.location.protocol === 'https:' ? 443 : 80)}`) {
      setKey(link.key);
      window.location.reload();
    } else {
      // Another server: open its own page with the link.
      window.location.assign(formatLink(link));
    }
  };
  return (
    <div className="min-h-screen flex items-center justify-center px-4">
      <div className="card max-w-md w-full space-y-3 border-red-500/40 bg-red-500/10">
        <h1 className="text-sm font-semibold text-red-300">{keyProblemMessage(code)}</h1>
        {code !== 'lan_off' && code !== 'too_many_attempts' && (
          <>
            <textarea
              value={pasted}
              onChange={(e) => setPasted(e.target.value)}
              placeholder="http://192.168.0.99:8787/#key=..."
              aria-label="The server's link"
              rows={2}
              className="w-full bg-surface-900 border border-surface-700 rounded-md px-2 py-1.5 font-mono text-xs text-zinc-200 placeholder:text-zinc-600 focus:outline-none focus:ring-1 focus:ring-accent-500"
            />
            {parsed && !parsed.ok && <p className="text-xs text-red-300">{LINK_ERROR_MESSAGES[parsed.error]}</p>}
            <button
              type="button"
              disabled={!parsed?.ok}
              onClick={open}
              className="px-3 py-1.5 text-xs rounded-md bg-accent-500 hover:bg-accent-600 text-surface-950 transition-colors disabled:opacity-40"
            >
              Open
            </button>
          </>
        )}
        {code === 'lan_off' && (
          <p className="text-xs text-zinc-400">Turn on Allow LAN connections in Settings on the computer that runs llmquota.</p>
        )}
      </div>
    </div>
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
  sortControl,
  settings,
  updatedAt,
}: {
  view: 'dashboard' | 'cards';
  onView: (v: 'dashboard' | 'cards') => void;
  layout: DashboardLayout;
  onToggleLayout: () => void;
  cardCount: number;
  error: string | null;
  sortControl?: ReactNode;
  settings: ReactNode;
  /** When the scraper last wrote state.json: the one update time on screen. */
  updatedAt?: string;
}) {
  const updated = updatedAt ? new Date(updatedAt) : null;
  const [logoHovered, setLogoHovered] = useState(false);
  // This page's version, and the server's when it differs.
  const serverVersion = useSyncExternalStore(subscribeServerVersion, getServerVersion);
  const mismatch = serverVersionMismatch(APP_VERSION_LABEL, serverVersion);
  return (
    <header className="flex items-center gap-2">
      <a
        onMouseEnter={() => setLogoHovered(true)}
        onMouseLeave={() => setLogoHovered(false)}
        href="https://threadbull.com"
        target="_blank"
        rel="noopener noreferrer"
        title={`${APP_TITLE} by ${APP_VENDOR} — threadbull.com`}
        aria-label="Open threadbull.com"
        className="-ml-1 flex min-w-0 items-center gap-1.5 rounded-md px-1 py-0.5 text-zinc-100 transition-colors hover:bg-surface-800 focus:outline-none focus-visible:ring-1 focus-visible:ring-accent-500/60"
      >
        <LogoMark hovered={logoHovered} />
        <span className="truncate text-sm font-semibold tracking-tight">{APP_TITLE}</span>
      </a>
      <span className="shrink-0 text-[10px] text-zinc-500" title={`This page's version: ${APP_VERSION_LABEL}`}>
        {APP_VERSION_LABEL}
      </span>
      {mismatch && (
        <span
          className="truncate text-[10px] text-amber-300"
          title={`The versions don't match: this page is ${APP_VERSION_LABEL} and the server is ${mismatch}. Update the older one, or reload this page.`}
        >
          server version {mismatch} ⚠
        </span>
      )}
      {!mismatch && updated && !Number.isNaN(updated.getTime()) && (
        <span
          className="truncate text-[10px] text-zinc-500"
          title={`Data last written ${updated.toLocaleString()}`}
        >
          updated {timeSince(updated)}
        </span>
      )}
      <span className="flex-1" />
      {COMPACT_VIEW && view === 'dashboard' && (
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
      {sortControl}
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

/** The llmquota wave mark (also the favicon); animates while `hovered`. */
function LogoMark({ hovered }: { hovered: boolean }) {
  const [motion, setMotion] = useState<LogoMotion>({ loop: 0, wave: 0, animating: false });
  const waveRef = useRef(0);
  useEffect(() => {
    const start = performance.now();
    const waveAtLeave = waveRef.current;
    let frame = 0;
    const tick = (now: number) => {
      const m = hovered ? hoverMotion(now - start) : leaveMotion(now - start, waveAtLeave);
      waveRef.current = m.wave;
      setMotion(m);
      if (m.animating) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [hovered]);
  const { curve, line } = logoPaths(motion.loop, motion.wave);
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true" className="shrink-0 text-accent-400">
      <path d={toSvgPath(curve)} stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
      <path d={toSvgPath(line)} stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" opacity=".55" />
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

/** Settings: slider tracks, each broken by its knob (a cog reads as a brightness sun). */
function SlidersIcon() {
  return (
    <Icon>
      <path d="M3 5h11M18 5h3M3 12h4M11 12h10M3 19h7M14 19h7" />
      <path d="M16 2.5v5M9 9.5v5M12 16.5v5" strokeWidth="2.6" />
    </Icon>
  );
}

/** Theme: a circle, its right half filled. */
function ThemeIcon() {
  return (
    <Icon>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="currentColor" />
    </Icon>
  );
}

function MonitorIcon() {
  return (
    <Icon>
      <rect x="2.5" y="3.5" width="19" height="13" rx="1.5" />
      <path d="M12 16.5v4M7.5 20.5h9" />
    </Icon>
  );
}

function SunIcon() {
  return (
    <Icon>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M4.9 19.1l1.8-1.8M17.3 6.7l1.8-1.8" />
    </Icon>
  );
}

function MoonIcon() {
  return (
    <Icon>
      <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a7 7 0 1 0 10.5 10.5z" />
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

function SortDirectionIcon({ reversed }: { reversed: boolean }) {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 4.5 16.5 10h-9z"
        fill={reversed ? 'currentColor' : 'none'}
        stroke="currentColor"
        strokeWidth={reversed ? 1.4 : 1.5}
        strokeLinejoin="round"
        opacity={reversed ? 1 : 0.38}
      />
      <path
        d="M12 19.5 16.5 14h-9z"
        fill={reversed ? 'none' : 'currentColor'}
        stroke="currentColor"
        strokeWidth={reversed ? 1.5 : 1.4}
        strokeLinejoin="round"
        opacity={reversed ? 0.38 : 1}
      />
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
