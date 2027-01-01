// =============================================================================
// Card order + sort-mode persistence (browser-side, localStorage)
// =============================================================================
// Dragging a card stores the resulting key order under CARD_ORDER_KEY and
// switches the dashboard to the "custom" sort mode. Keys are
// `${provider}:${account ?? ''}` — the same shape used as the React key — so
// multi-account providers (two Gemini logins) stay independently draggable.
// Cards that aren't in the stored order (a newly added provider) fall back to
// alphabetical order after the known ones, then get captured on the next drag.
// =============================================================================

export const CARD_ORDER_KEY = 'quota-dashboard.card-order.v1';
export const SORT_MODE_KEY = 'quota-dashboard.card-sort.v1';
export const SORT_REVERSED_KEY = 'quota-dashboard.card-sort-reversed.v1';
export const CARD_DENSITY_KEY = 'quota-dashboard.card-density.v1';

/**
 * Card ordering.
 *   alpha         — A→Z by provider label
 *   availability  — available with the most weekly capacity left first, then
 *                   metered accounts by highest balance, then unavailable
 *   underutilized — lowest burn relative to elapsed window time first (see
 *                   src/lib/utilization.ts), then metered/exhausted, then unavailable
 *   expiring      — use-it-or-lose-it: window clock nearly out with >=10% free left
 *                   first (see src/lib/utilization.ts), then metered, low-headroom/
 *                   unknown-reset, unavailable
 *   custom        — the drag-and-drop order the user arranged
 */
export type SortMode = 'alpha' | 'availability' | 'underutilized' | 'expiring' | 'custom';

export function cardKey(provider: string, account?: string): string {
  return `${provider}:${account ?? ''}`;
}

/**
 * Move `sourceKey` to `targetKey`'s position, shifting the rest along.
 * Returns null when either key isn't present (stale drag / unknown card), so
 * callers can leave the stored order untouched.
 */
export function moveKey(order: string[], sourceKey: string, targetKey: string): string[] | null {
  const from = order.indexOf(sourceKey);
  const to = order.indexOf(targetKey);
  if (from === -1 || to === -1 || from === to) return null;
  const next = [...order];
  next.splice(from, 1);
  next.splice(to, 0, sourceKey);
  return next;
}

export function loadCardOrder(): string[] {
  try {
    const raw = localStorage.getItem(CARD_ORDER_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((k): k is string => typeof k === 'string') : [];
  } catch {
    return [];
  }
}

export function saveCardOrder(order: string[]): void {
  try {
    localStorage.setItem(CARD_ORDER_KEY, JSON.stringify(order));
  } catch {
    /* private mode / quota — the order just won't survive a reload */
  }
}

export function loadSortMode(fallback: SortMode = 'alpha'): SortMode {
  try {
    const raw = localStorage.getItem(SORT_MODE_KEY);
    if (raw === 'alpha' || raw === 'availability' || raw === 'underutilized' || raw === 'expiring' || raw === 'custom') return raw;
  } catch {
    /* ignore */
  }
  return fallback;
}

export function saveSortMode(mode: SortMode): void {
  try {
    localStorage.setItem(SORT_MODE_KEY, mode);
  } catch {
    /* ignore */
  }
}

export const loadSortReversed = (): boolean =>
  loadChoice(SORT_REVERSED_KEY, ['on', 'off'] as const, 'off') === 'on';

export const saveSortReversed = (reversed: boolean): void =>
  saveChoice(SORT_REVERSED_KEY, reversed ? 'on' : 'off');

/**
 * Card density.
 *   comfortable — the roomy 4-up grid
 *   compact     — narrower cards packed tighter so the dashboard fills wide screens
 */
export type CardDensity = 'comfortable' | 'compact';

export function loadCardDensity(fallback: CardDensity = 'comfortable'): CardDensity {
  try {
    const raw = localStorage.getItem(CARD_DENSITY_KEY);
    if (raw === 'comfortable' || raw === 'compact') return raw;
  } catch {
    /* ignore */
  }
  return fallback;
}

export function saveCardDensity(density: CardDensity): void {
  try {
    localStorage.setItem(CARD_DENSITY_KEY, density);
  } catch {
    /* ignore */
  }
}

function loadChoice<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    if (raw && (allowed as readonly string[]).includes(raw)) return raw as T;
  } catch {
    /* ignore */
  }
  return fallback;
}

function saveChoice(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* ignore */
  }
}

/**
 * Dashboard layout.
 *   list  — the compact list: one row per card, full card on hover (default)
 *   cards — the grid of narrow cards
 */
export type DashboardLayout = 'list' | 'cards';
export const DASHBOARD_LAYOUT_KEY = 'quota-dashboard.layout.v1';
const LAYOUTS = ['list', 'cards'] as const;
export const loadDashboardLayout = (): DashboardLayout =>
  loadChoice(DASHBOARD_LAYOUT_KEY, LAYOUTS, 'list');
export const saveDashboardLayout = (layout: DashboardLayout): void =>
  saveChoice(DASHBOARD_LAYOUT_KEY, layout);

/** The full cards' style: each window as a bar (default) or a dial. */
export type CardStyle = 'bars' | 'dials';
export const CARD_STYLE_KEY = 'quota-dashboard.card-style.v1';
export const loadCardStyle = (): CardStyle => loadChoice(CARD_STYLE_KEY, ['bars', 'dials'] as const, 'bars');
export const saveCardStyle = (style: CardStyle): void => saveChoice(CARD_STYLE_KEY, style);

/**
 * The graph ranges are how this page looks, so they are kept in this
 * browser, not on the server. Until the first change here (null) the server's
 * old values show; the first change copies them in (see setGraphView).
 */
export interface GraphViews {
  view_seconds: number;
  cards: Record<string, number>;
}
export const GRAPH_VIEWS_KEY = 'quota-dashboard.graph-views.v1';
export function loadGraphViews(): GraphViews | null {
  try {
    const raw = localStorage.getItem(GRAPH_VIEWS_KEY);
    if (!raw) return null;
    const v = JSON.parse(raw) as Partial<GraphViews>;
    if (typeof v.view_seconds !== 'number' || v.view_seconds <= 0) return null;
    const cards: Record<string, number> = {};
    for (const [k, n] of Object.entries(v.cards ?? {})) if (typeof n === 'number' && n > 0) cards[k] = n;
    return { view_seconds: v.view_seconds, cards };
  } catch {
    return null;
  }
}
export const saveGraphViews = (views: GraphViews): void => saveChoice(GRAPH_VIEWS_KEY, JSON.stringify(views));

/**
 * Set a graph range here: one card's (null = back to this page's default) or,
 * with no card, the default. `current` is this page's (null until the first
 * change); `server` gives the values to start from the first time.
 */
export function setGraphView(
  current: GraphViews | null,
  server: { view_seconds: number; card_views?: Record<string, number | null> },
  card: string | null,
  seconds: number | null,
): GraphViews {
  const base: GraphViews = current ?? {
    view_seconds: server.view_seconds,
    cards: Object.fromEntries(
      Object.entries(server.card_views ?? {}).filter((e): e is [string, number] => typeof e[1] === 'number'),
    ),
  };
  const next: GraphViews = { view_seconds: base.view_seconds, cards: { ...base.cards } };
  if (card === null) {
    if (seconds !== null) next.view_seconds = seconds;
  } else if (seconds === null) {
    delete next.cards[card];
  } else {
    next.cards[card] = seconds;
  }
  return next;
}

/** Hide cards whose every window is unavailable (they sink to the bottom otherwise). */
export const HIDE_UNAVAILABLE_KEY = 'quota-dashboard.hide-unavailable.v1';
export const loadHideUnavailable = (): boolean =>
  loadChoice(HIDE_UNAVAILABLE_KEY, ['on', 'off'] as const, 'off') === 'on';
export const saveHideUnavailable = (hide: boolean): void =>
  saveChoice(HIDE_UNAVAILABLE_KEY, hide ? 'on' : 'off');

/** Always on top (desktop viewer only): in the small list (default), always or off. */
export type OnTopPref = 'list' | 'always' | 'off';
export const ON_TOP_KEY = 'quota-dashboard.on-top.v1';
export const loadOnTop = (): OnTopPref => loadChoice(ON_TOP_KEY, ['list', 'always', 'off'] as const, 'list');
export const saveOnTop = (pref: OnTopPref): void => saveChoice(ON_TOP_KEY, pref);
/** Whether the window should float above others right now. */
export const onTopNow = (pref: OnTopPref, layout: DashboardLayout): boolean =>
  pref === 'always' || (pref === 'list' && layout === 'list');
