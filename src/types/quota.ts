// =============================================================================
// Core Type Definitions — LLMQuota
// =============================================================================
// Shared between the scraper daemon, the API server, and the React dashboard.
// Keep this file free of runtime imports so it can be consumed from anywhere.
//
// Two related views of the world:
//   * Buckets  — one per quota WINDOW (5h session, weekly cap, metered balance).
//                The UI groups these by provider → one card per subscription.
//   * ProviderModels — per provider: the full model catalog + per-model token
//                usage over rolling 1h / 5h / 24h windows (from local CLI logs
//                and, where available, provider usage APIs).
// =============================================================================

/**
 * Provider id — the join key between a card spec and its buckets.
 *
 * Deliberately `string`, not a closed union: cards are loaded from JSON at
 * runtime (src/cards/), so the set of providers is data, not a compile-time
 * fact. The registry validates ids when cards are loaded, and the API rejects
 * buckets whose provider has no card (they still render generically).
 */
export type Provider = string;

export type TierType =
  | 'rolling_window'   // 3h / 5h / etc — refills on a rolling basis
  | 'periodic_fixed'   // Weekly / monthly — refills at a fixed calendar boundary
  | 'metered';         // Pay-as-you-go balance / spend

export type WasteRiskLevel =
  | 'CRITICAL'  // ⚡ Lots of expiring capacity — use immediately
  | 'HIGH'      // Significant expiring capacity — prefer over MODERATE
  | 'MODERATE'  // Some capacity available, normal use
  | 'LOW'       // Mostly full / low priority
  | 'NONE';     // Exhausted, metered, or unavailable

/**
 * A banked usage-limit reset credit (ChatGPT / Codex). Each credit lets you
 * reset the rate-limit windows once and expires if unused.
 */
export interface UsageResetCredit {
  id: string;
  /** Short product label, e.g. "Full reset (Weekly + 5 hr)". */
  title?: string;
  /** Longer explanation, shown as a tooltip. */
  description?: string;
  /** Provider state, e.g. "available" / "redeemed". Only available ones ship. */
  status?: string;
  reset_type?: string;
  /** ISO timestamp when the credit was granted. */
  granted_at?: string;
  /** ISO timestamp when the credit expires unused. */
  expires_at?: string;
}

/**
 * Billing metadata a scraper could read from the provider's subscription API.
 * The date is exact (provider-reported) — do not guess a cadence without it.
 */
export interface QuotaRenewal {
  /** ISO timestamp of the next charge (or the end of access when cancelled). */
  at: string;
  /** Provider-stated cadence, e.g. "monthly" / "annual". */
  cycle?: string;
  /** false when cancelled but still usable until `at`. */
  auto_renew?: boolean;
  /** Provider plan id, e.g. "chatgptprolite". */
  plan?: string;
  /** Where the date came from. */
  source?: 'provider_api' | 'derived';
  /** Extra context for the tooltip, e.g. a scheduled plan change. */
  note?: string;
}

/**
 * NormalizedQuotaBucket is the single canonical shape that flows from the
 * scraper → state.json → API → React UI. Every provider scraper must produce
 * one of these per tracked quota window.
 */
export interface NormalizedQuotaBucket {
  /** Stable identifier, e.g. "claude-5h" or "kimi-weekly". */
  model_id: string;

  /** Provider brand — used to group cards, plus icon / color. */
  provider: Provider;

  /**
   * Optional account identity for providers that can hold several logins
   * (Gemini). Cards are grouped by provider + account, so two accounts of the
   * same provider render as two separate cards.
   */
  account?: string;

  /** Long display label, e.g. "Claude · 5-hour session". */
  display_name: string;

  /** Short label for the row inside a provider card, e.g. "5h session". */
  window_label?: string;

  /** Tier classification — drives calculator logic. */
  tier_type: TierType;

  capacity: {
    /** 0.0 – 100.0 percentage of the quota window consumed. */
    used_pct: number;
    /** Seconds until the quota resets / refills / refills-window advances. */
    reset_in_seconds: number;
    /** Window size in hours (for rolling_window and periodic_fixed). */
    limit_window_hours?: number;
    /** Absolute reset timestamp (ISO 8601). Useful for debugging / tooltip. */
    resets_at?: string;
    /** USD balance — only populated for prepaid metered tiers (e.g. DeepSeek, Kimi, Claude). */
    balance_usd?: number;
    /** Credit-unit balance (e.g. ChatGPT Codex credits, which are reported in credits rather than USD). */
    balance_credits?: number;
    /** USD spent in the current period — for postpaid metered tiers (DeepInfra, Claude extra usage). */
    spend_usd?: number;
    /** Label for the spend period, e.g. "2026.10". */
    spend_period_label?: string;
    /** Soft / hard limit label, e.g. "160 msgs / 3h". */
    limit_label?: string;
    /**
     * Metered backup is spendable right now (Claude extra usage on, ChatGPT
     * credits, Kimi booster wallet). Scrapers set this; absent means the
     * dashboard must not treat the row as paid overflow capacity.
     */
    backup_enabled?: boolean;
    /** Informational count (e.g. remaining queries); used on info_only rows. */
    balance_count?: number;
    /** Unit label for balance_count, e.g. "queries". */
    balance_unit_label?: string;
    /** Reset time is unknown: reset_in_seconds holds placeholder 0 and must not drive risk or countdowns. */
    reset_unknown?: boolean;
  };

  /** Computed by calculator.ts — see Waste Risk rules. */
  waste_risk: WasteRiskLevel;

  /** Raw waste score, higher = more expiring capacity. Exposed for sorting. */
  waste_score: number;

  /**
   * Routing priority — lower number = use sooner.
   *   1   = CRITICAL (use right now)
   *   5   = HIGH
   *   10  = MODERATE
   *   20  = LOW
   *   99  = NONE (metered — paid fallback)
   *   999 = NONE (exhausted / unavailable — do not route)
   */
  routing_priority: number;

  /** ISO timestamp of last scrape for this bucket. */
  last_updated: string;

  /** Free-form status note shown as a chip / tooltip. */
  notes?: string;

  /**
   * Banked usage-limit reset credits for the account (ChatGPT). Account-level
   * data, so a provider attaches it to one bucket only; consumers dedupe by id.
   */
  reset_credits?: UsageResetCredit[];

  /**
   * Subscription renewal, when the provider's billing API reports one.
   * Account-level: attach to one bucket; consumers resolve across the card.
   */
  renewal?: QuotaRenewal;

  /**
   * True when this window could not be read (missing credential, no active
   * plan, provider error). The UI renders these muted rather than pretending
   * the quota is 0 %.
   */
  unavailable?: boolean;

  /** Human-readable explanation for `unavailable`, e.g. "no active plan". */
  unavailable_reason?: string;

  /** Informational status row — never a quota bar, never routable, never paid backup. */
  info_only?: boolean;
}

// -----------------------------------------------------------------------------
// Token usage (per model, rolling windows)
// -----------------------------------------------------------------------------

/** Token counts for one model over one time window. */
export interface TokenTally {
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
  /** input + output + cache_read + cache_write. */
  total: number;
  /** Number of API/turn records contributing. */
  requests: number;
}

/** Per-model usage across the three rolling windows the dashboard shows. */
export interface ModelUsage {
  /** Raw model id as reported by the source, e.g. "claude-opus-4-8". */
  model: string;
  /** Friendlier name when the provider catalog gives one. */
  display_name?: string;
  windows: {
    h1: TokenTally;
    h5: TokenTally;
    h24: TokenTally;
  };
  /** ISO timestamp of the most recent record for this model. */
  last_seen?: string;
  /** True when this model appears in the provider's advertised catalog. */
  in_catalog?: boolean;
}

/** Per-provider model catalog + usage rollup. */
export interface ProviderModels {
  provider: Provider;
  /** Account identity when the provider has multiple logins (Gemini). */
  account?: string;
  /** Every model id the provider offers (may be large, e.g. DeepInfra = 177). */
  catalog: string[];
  /** Human-readable names keyed by catalog id, where the provider supplies them. */
  catalog_labels?: Record<string, string>;
  /** Where the catalog came from. */
  catalog_source: 'provider_api' | 'local_config' | 'observed' | 'mixed' | 'unavailable';
  /** Models with activity inside the widest window (24h), most-used first. */
  usage: ModelUsage[];
  /** Where the usage numbers came from, e.g. local CLI logs. */
  usage_source: string;
  /**
   * Newest local-log file mtime for this provider's CLI (ISO). Lets the UI show
   * "last used 2026-10-04" when there is no traffic inside the 24h window.
   */
  last_activity?: string;
  /**
   * Providers whose billing API only reports monthly aggregates (DeepInfra)
   * — surfaced separately instead of faking a 24h window.
   */
  monthly?: {
    period: string;
    total_tokens: number;
    models: Array<{ model: string; tokens: number; cost_usd: number }>;
  };
  /** Any caveat worth surfacing, e.g. no local usage logs found. */
  note?: string;
}

/**
 * Token-rate pulse: per-model token counts over the last 15 minutes, scraped
 * from local agent logs. Three disjoint stacks:
 *   cached   — cache-read (replayed context) tokens
 *   output   — generated tokens (including reasoning where reported)
 *   uncached — fresh input tokens + cache writes
 * Powers the header sparkline on each provider card.
 */
export interface UsagePulseModel {
  model: string;
  /** Tokens per bucket, oldest → newest (length = the owning grid's buckets). */
  cached: number[];
  output: number[];
  uncached: number[];
}

/**
 * One longer-range graph view (1 h / 8 h / 24 h): the same per-model series
 * summed onto that range's coarser bucket grid.
 */
export interface UsagePulseView {
  /** Window length in ms; matches a PULSE_RANGES entry. */
  range_ms: number;
  bucket_ms: number;
  /** Exclusive end (epoch ms, aligned to this range's bucket grid). */
  end_ms: number;
  models: UsagePulseModel[];
}

export interface UsagePulseProvider {
  provider: Provider;
  /** Present when the series is scoped to one account of a multi-account card (e.g. Antigravity). */
  account?: string;
  /**
   * Exclusive end (epoch ms, aligned to the 15s bucket grid) of the newest
   * bucket for THIS card's last refresh. Per-card refresh rates mean cards can
   * be at different points on the grid, so this lives on the card entry.
   */
  end_ms: number;
  /** Last token event seen for this provider (survives quiet periods). */
  last_activity_ms?: number;
  /** 15-minute base series (the header sparkline). */
  models: UsagePulseModel[];
  /** Longer-window views; a range is present only when it has tokens. */
  views?: UsagePulseView[];
}

export interface UsagePulse {
  bucket_ms: number;
  buckets: number;
  providers: UsagePulseProvider[];
}

/**
 * Token-pulse refresh settings (persisted in data/settings.json). Seconds are
 * stored internally; the UI offers PULSE_REFRESH_OPTIONS.
 */
export interface PulseSettings {
  /** Global default refresh rate for cards without an override. */
  refresh_seconds: number;
  /** Global default graph range in seconds (300..86400; presets 15 min / 1 h / 8 h / 24 h). */
  view_seconds: number;
  /** Slow quiet cards (>=5 min without token activity) to a 5-minute cadence. */
  smart_quiet: boolean;
  /** Per-card refresh overrides keyed by card/provider id; absent or null = default. */
  cards: Record<string, number | null>;
  /** Per-card graph-range overrides keyed by card/provider id; absent or null = default. */
  card_views: Record<string, number | null>;
  /** Alert thresholds: global used-% alert, unavailable alert, per-card overrides. */
  alerts: AlertSettings;
  /**
   * Display names for accounts, keyed by card id then account ("" for a card
   * with no account), e.g. { "gemini": { "you@example.com": "Work" } }. The
   * account stays the key; the alias only changes what the clients show.
   */
  account_aliases: Record<string, Record<string, string>>;
  /** The server's log files (absent from older servers). */
  logs?: LogSettings;
}

/** The server's log files: on or off, how many to keep, hours per file. */
export interface LogSettings {
  enabled: boolean;
  /** Files kept, 1 to 100; the oldest go when a new file starts. */
  keep: number;
  /** Hours per file, 1 to 720. */
  hours: number;
}

/**
 * Alert configuration. Threshold alerts fire when a plan window's used_pct
 * reaches the configured value (per-card override ?? global); the unavailable
 * alert fires when a shown provider has no usable window at all. The daemon
 * edge-fires service-log notifications; the dashboard tab surfaces new
 * arrivals as system notifications when `toast` is on.
 */
export interface AlertSettings {
  /** Master switch for computing/firing alerts. */
  enabled: boolean;
  /** Fire when a plan window reaches this used-% (1..100). */
  used_pct_threshold: number;
  /** Fire when a shown provider lands in the unavailable summary group. */
  notify_unavailable: boolean;
  /** System notification (Web Notification API) for new alerts; needs the dashboard tab open. */
  toast: boolean;
  /** Per-card used-% overrides; absent or null = inherit the global value. */
  cards: Record<string, number | null>;
}

/** One active alert derived from the current snapshot. */
export interface ActiveAlert {
  /** Stable signature for edge detection ("threshold:<model_id>" / "unavailable:<provider>"). */
  id: string;
  kind: 'threshold' | 'unavailable';
  provider: string;
  account?: string;
  /** Threshold alerts name the window; unavailable alerts name the provider. */
  model_id?: string;
  window_label?: string;
  used_pct?: number;
  threshold?: number;
  /** Human-readable one-liner for toasts/agents. */
  message: string;
}

/** Computed refresh schedule for one card at the current instant. */
export interface PulseCardSchedule {
  /** The card override, or the global default when there is none. */
  configured_seconds: number;
  /** What the dashboard/scraper should actually use right now. */
  effective_seconds: number;
  /** True while smart-quiet has slowed this card to 5 minutes. */
  quiet: boolean;
}

export interface PulseSettingsView {
  settings: PulseSettings;
  schedule: Record<string, PulseCardSchedule>;
}

/**
 * The full state file written by the scraper daemon and read by the API server.
 * Versioned so we can migrate the on-disk format cleanly in the future.
 */
export interface QuotaStateFile {
  schema_version: 1;
  generated_at: string;
  source: 'mock' | 'real';
  buckets: NormalizedQuotaBucket[];
  /** Optional so older/partial states still validate. */
  provider_models?: ProviderModels[];
  /** Optional local token-rate series for the card header sparkline. */
  usage_pulse?: UsagePulse;
}

/** A count plus the providers that contributed to it. */
export interface StatusGroup {
  count: number;
  providers: Provider[];
}

/** Optional metadata the dashboard uses to render the header. */
export interface DashboardSummary {
  total_buckets: number;
  total_providers: number;
  /** All providers present in the state, in display order. */
  providers: Provider[];
  /**
   * Providers with usable capacity right now: at least one window per cap kind
   * has headroom (so an exhausted 5h cap blocks the account even when the
   * weekly cap still has room), or a metered-only provider with a usable row.
   */
  available: StatusGroup;
  /**
   * Providers that are still in cooldown but can be used by paying through a
   * backup balance (extra usage, credits, booster wallet). A subset of
   * `available`, surfaced separately so the cost is visible.
   */
  backup?: StatusGroup;
  critical: StatusGroup;
  high: StatusGroup;
  exhausted: StatusGroup;
  unavailable: StatusGroup;
  metered: StatusGroup;
  metered_fallback: boolean;
  /** The single bucket with the lowest routing_priority (i.e. what to use next). */
  top_recommendation?: NormalizedQuotaBucket;
}

/**
 * Normalized key for comparing model ids across sources.
 * Kimi Code logs say "kimi-code/k3" while the catalog says "k3" — compare on the
 * last path segment so catalog membership works either way.
 */
export function modelKey(model: string): string {
  const lower = model.toLowerCase();
  return lower.split('/').pop() ?? lower;
}

/** Provider-supplied label for a model id, resolving prefixed ids by modelKey. */
export function catalogLabelFor(
  labels: Record<string, string> | undefined,
  id: string,
): string {
  if (!labels) return id;
  if (labels[id] !== undefined) return labels[id];
  const key = modelKey(id);
  for (const [k, v] of Object.entries(labels)) if (modelKey(k) === key) return v;
  return id;
}

// Provider labels, console URLs and display order live in the card JSON files
// under config/cards/ — see src/cards/spec.ts. This module stays free of
// runtime imports so every layer can consume it.
