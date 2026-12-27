// =============================================================================
// Pulse refresh settings — persisted in data/settings.json
// =============================================================================
// Shared by the API server (settings UI, per-card hamburger, effective polling
// schedule, card-refresh reset) and the scraper daemon (per-card pulse publish
// cadence). Plain file under data/ per the project's storage rules; never the
// Windows registry.
//
// Stored shape (seconds internally):
//   {
//     "version": 1,
//     "refresh_seconds": 20,          // global default (10..300)
//     "view_seconds": 900,            // global graph range (300..86400)
//     "smart_quiet": true,            // slow quiet cards to 5 minutes
//     "cards": { "anthropic": 30 },   // per-card refresh overrides; absent = default
//     "card_views": { "openai": 3600 },// per-card graph-range overrides (300..86400)
//     "account_aliases": { "gemini": { "you@example.com": "Work" } }, // account names
//     "alerts": {                     // alert thresholds (see AlertSettings)
//       "enabled": true,
//       "used_pct_threshold": 90,     // fire when a plan window hits this used-%
//       "notify_unavailable": true,   // fire when a shown provider has no usable window
//       "toast": true,                // system notification for new alerts
//                                      // (Web Notification API, dashboard tab)
//       "cards": { "anthropic": 75 }  // per-card threshold overrides; absent = global
//     },
//     "resets": { "anthropic": 179… } // internal: last manual card refresh
//   }
// =============================================================================

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  isValidPulseRefresh,
  isValidPulseView,
  PULSE_QUIET_AFTER_MS,
  PULSE_QUIET_REFRESH_SECONDS,
  PULSE_REFRESH_DEFAULT,
  PULSE_VIEW_DEFAULT,
} from '../lib/pulse.js';
import type {
  AlertSettings,
  PulseCardSchedule,
  PulseSettings,
  PulseSettingsView,
  QuotaStateFile,
} from '../types/quota.js';

export const ALERT_THRESHOLD_MIN = 1;
export const ALERT_THRESHOLD_MAX = 100;
export const ALERT_THRESHOLD_DEFAULT = 90;
/** Longest account alias, in UTF-16 units (what Zod's .max counts). */
export const ALIAS_MAX = 40;

/** A key that would reach Object.prototype through `obj[key] ??= {}`. */
function unsafeKey(k: string): boolean {
  return k === '__proto__';
}

/** Trimmed alias with control characters removed; "" means none. */
export function cleanAlias(v: unknown): string {
  if (typeof v !== 'string') return '';
  // eslint-disable-next-line no-control-regex
  return v.replace(/[\u0000-\u001f\u007f]/g, '').trim().slice(0, ALIAS_MAX);
}

function isValidThreshold(v: unknown): v is number {
  return (
    typeof v === 'number' &&
    Number.isInteger(v) &&
    v >= ALERT_THRESHOLD_MIN &&
    v <= ALERT_THRESHOLD_MAX
  );
}

export function defaultAlertSettings(): AlertSettings {
  return {
    enabled: true,
    used_pct_threshold: ALERT_THRESHOLD_DEFAULT,
    notify_unavailable: true,
    toast: true,
    cards: {},
  };
}

/** Read + sanitize the alerts sub-object from an unknown settings payload. */
export function sanitizeAlertSettings(raw: unknown): AlertSettings {
  const base = defaultAlertSettings();
  if (!raw || typeof raw !== 'object') return base;
  const j = raw as Record<string, unknown>;
  if (typeof j.enabled === 'boolean') base.enabled = j.enabled;
  if (isValidThreshold(j.used_pct_threshold)) base.used_pct_threshold = j.used_pct_threshold;
  if (typeof j.notify_unavailable === 'boolean') base.notify_unavailable = j.notify_unavailable;
  if (typeof j.toast === 'boolean') base.toast = j.toast;
  if (j.cards && typeof j.cards === 'object') {
    for (const [id, v] of Object.entries(j.cards as Record<string, unknown>)) {
      if (v === null) base.cards[id] = null;
      else if (isValidThreshold(v)) base.cards[id] = v;
    }
  }
  return base;
}

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const SETTINGS_PATH = path.resolve(__dirname, '../../data/settings.json');

export interface PulseSettingsFile extends PulseSettings {
  version: 1;
  /** Internal timestamps: a manual card Refresh resets the quiet period. */
  resets: Record<string, number>;
}

export interface PulseSettingsPatch {
  refresh_seconds?: number;
  view_seconds?: number;
  smart_quiet?: boolean;
  /**
   * Per-card refresh overrides: a number sets the rate, null/undefined clears
   * it back to the global default. Only keys present in the object are touched.
   */
  cards?: Record<string, number | null | undefined>;
  /** Per-card graph-range overrides (`card_views`); same null-clears semantics. */
  card_views?: Record<string, number | null | undefined>;
  /** Account aliases: card id -> account -> alias; null or "" clears one. */
  account_aliases?: Record<string, Record<string, string | null | undefined>>;
  /** Alert settings patch; same "only present keys touched, null clears" semantics. */
  alerts?: {
    enabled?: boolean;
    used_pct_threshold?: number;
    notify_unavailable?: boolean;
    toast?: boolean;
    cards?: Record<string, number | null | undefined>;
  };
}

export function defaultPulseSettings(): PulseSettingsFile {
  return {
    version: 1,
    refresh_seconds: PULSE_REFRESH_DEFAULT,
    view_seconds: PULSE_VIEW_DEFAULT,
    smart_quiet: true,
    cards: {},
    card_views: {},
    alerts: defaultAlertSettings(),
    account_aliases: {},
    resets: {},
  };
}

/** Read + sanitize settings.json; a missing/corrupt file yields defaults. */
export function loadPulseSettingsFile(): PulseSettingsFile {
  const base = defaultPulseSettings();
  let raw: unknown;
  try {
    if (!fs.existsSync(SETTINGS_PATH)) return base;
    raw = JSON.parse(fs.readFileSync(SETTINGS_PATH, 'utf8'));
  } catch (err) {
    console.error('[settings] failed to read pulse settings, using defaults:', err);
    return base;
  }
  if (!raw || typeof raw !== 'object') return base;
  const j = raw as Record<string, unknown>;
  if (isValidPulseRefresh(j.refresh_seconds)) base.refresh_seconds = j.refresh_seconds;
  if (isValidPulseView(j.view_seconds)) base.view_seconds = j.view_seconds;
  if (typeof j.smart_quiet === 'boolean') base.smart_quiet = j.smart_quiet;
  const cards = j.cards;
  if (cards && typeof cards === 'object') {
    for (const [id, v] of Object.entries(cards as Record<string, unknown>)) {
      if (isValidPulseRefresh(v)) base.cards[id] = v;
    }
  }
  const cardViews = j.card_views;
  if (cardViews && typeof cardViews === 'object') {
    for (const [id, v] of Object.entries(cardViews as Record<string, unknown>)) {
      if (isValidPulseView(v)) base.card_views[id] = v;
    }
  }
  base.alerts = sanitizeAlertSettings(j.alerts);
  const aliasRaw = j.account_aliases;
  if (aliasRaw && typeof aliasRaw === 'object' && !Array.isArray(aliasRaw)) {
    for (const [id, accounts] of Object.entries(aliasRaw as Record<string, unknown>)) {
      if (unsafeKey(id) || !accounts || typeof accounts !== 'object' || Array.isArray(accounts)) continue;
      for (const [account, v] of Object.entries(accounts as Record<string, unknown>)) {
        if (unsafeKey(account)) continue;
        const alias = cleanAlias(v);
        if (alias) (base.account_aliases[id] ??= {})[account] = alias;
      }
    }
  }
  const resets = j.resets;
  if (resets && typeof resets === 'object') {
    for (const [id, v] of Object.entries(resets as Record<string, unknown>)) {
      if (typeof v === 'number' && Number.isFinite(v)) base.resets[id] = v;
    }
  }
  return base;
}

export function savePulseSettingsFile(settings: PulseSettingsFile): void {
  fs.mkdirSync(path.dirname(SETTINGS_PATH), { recursive: true });
  const tmp = `${SETTINGS_PATH}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(settings, null, 2), 'utf8');
  fs.renameSync(tmp, SETTINGS_PATH);
}

/** Strip the internal reset timestamps before handing settings to the UI. */
export function publicPulseSettings(settings: PulseSettingsFile): PulseSettings {
  return {
    refresh_seconds: settings.refresh_seconds,
    view_seconds: settings.view_seconds,
    smart_quiet: settings.smart_quiet,
    cards: { ...settings.cards },
    card_views: { ...settings.card_views },
    alerts: {
      ...settings.alerts,
      cards: { ...settings.alerts.cards },
    },
    account_aliases: Object.fromEntries(Object.entries(settings.account_aliases).map(([id, a]) => [id, { ...a }])),
  };
}

export function resolveConfiguredRefresh(settings: PulseSettings, cardId: string): number {
  const override = settings.cards[cardId];
  return typeof override === 'number' && isValidPulseRefresh(override)
    ? override
    : settings.refresh_seconds;
}

/**
 * Effective cadence right now:
 *   * configured = card override ?? global default
 *   * smart-quiet applies only to pulse-eligible cards (cards with local token
 *     activity tracked) that have had no token event for >=5 minutes, unless
 *     the card was manually refreshed within the last 5 minutes.
 */
export function computeCardSchedule(
  settings: PulseSettings,
  cardId: string,
  opts: {
    eligible: boolean;
    lastActivityMs?: number;
    now: number;
    resets?: Record<string, number>;
  },
): PulseCardSchedule {
  const configured = resolveConfiguredRefresh(settings, cardId);
  // Missing activity data means "unknown" — keep the normal rate rather than
  // treating an old/partial entry as immediately quiet.
  const lastActivity = opts.lastActivityMs ?? opts.now;
  const lastReset = opts.resets?.[cardId] ?? 0;
  const quiet =
    settings.smart_quiet &&
    opts.eligible &&
    opts.now - lastActivity >= PULSE_QUIET_AFTER_MS &&
    opts.now - lastReset >= PULSE_QUIET_AFTER_MS;
  return {
    configured_seconds: configured,
    effective_seconds: quiet ? PULSE_QUIET_REFRESH_SECONDS : configured,
    quiet,
  };
}

/** Per-card schedule for every requested card id, from the current state. */
export function buildPulseSchedule(
  settings: PulseSettingsFile,
  state: QuotaStateFile | null,
  cardIds: string[],
  now = Date.now(),
): Record<string, PulseCardSchedule> {
  const byProvider = new Map<string, NonNullable<QuotaStateFile['usage_pulse']>['providers'][number]>();
  for (const p of state?.usage_pulse?.providers ?? []) {
    const prev = byProvider.get(p.provider);
    if (!prev || (p.last_activity_ms ?? 0) >= (prev.last_activity_ms ?? 0)) byProvider.set(p.provider, p);
  }
  const out: Record<string, PulseCardSchedule> = {};
  for (const id of cardIds) {
    const pulse = byProvider.get(id);
    out[id] = computeCardSchedule(settings, id, {
      eligible: Boolean(pulse),
      lastActivityMs: pulse?.last_activity_ms,
      now,
      resets: settings.resets,
    });
  }
  return out;
}

export function buildPulseSettingsView(
  settings: PulseSettingsFile,
  state: QuotaStateFile | null,
  cardIds: string[],
  now = Date.now(),
): PulseSettingsView {
  return {
    settings: publicPulseSettings(settings),
    schedule: buildPulseSchedule(settings, state, cardIds, now),
  };
}

/** Merge a validated patch into a copy of the settings file. */
export function applyPulseSettingsPatch(
  settings: PulseSettingsFile,
  patch: PulseSettingsPatch,
): PulseSettingsFile {
  const next: PulseSettingsFile = {
    ...settings,
    cards: { ...settings.cards },
    card_views: { ...settings.card_views },
    alerts: { ...settings.alerts, cards: { ...settings.alerts.cards } },
    account_aliases: Object.fromEntries(Object.entries(settings.account_aliases).map(([id, a]) => [id, { ...a }])),
    resets: { ...settings.resets },
  };
  if (typeof patch.refresh_seconds === 'number') next.refresh_seconds = patch.refresh_seconds;
  if (typeof patch.view_seconds === 'number') next.view_seconds = patch.view_seconds;
  if (typeof patch.smart_quiet === 'boolean') next.smart_quiet = patch.smart_quiet;
  if (patch.alerts) {
    const a = patch.alerts;
    if (typeof a.enabled === 'boolean') next.alerts.enabled = a.enabled;
    if (typeof a.used_pct_threshold === 'number') next.alerts.used_pct_threshold = a.used_pct_threshold;
    if (typeof a.notify_unavailable === 'boolean') next.alerts.notify_unavailable = a.notify_unavailable;
    if (typeof a.toast === 'boolean') next.alerts.toast = a.toast;
    if (a.cards) {
      for (const [id, value] of Object.entries(a.cards)) {
        if (value === null || value === undefined) delete next.alerts.cards[id];
        else next.alerts.cards[id] = value;
      }
    }
  }
  if (patch.cards) {
    for (const [id, value] of Object.entries(patch.cards)) {
      if (value === null || value === undefined) delete next.cards[id];
      else next.cards[id] = value;
    }
  }
  if (patch.card_views) {
    for (const [id, value] of Object.entries(patch.card_views)) {
      if (value === null || value === undefined) delete next.card_views[id];
      else next.card_views[id] = value;
    }
  }
  if (patch.account_aliases) {
    for (const [id, accounts] of Object.entries(patch.account_aliases)) {
      if (unsafeKey(id)) continue;
      for (const [account, value] of Object.entries(accounts)) {
        if (unsafeKey(account)) continue;
        const alias = cleanAlias(value);
        if (alias) (next.account_aliases[id] ??= {})[account] = alias;
        else if (next.account_aliases[id]) {
          delete next.account_aliases[id][account];
          if (Object.keys(next.account_aliases[id]).length === 0) delete next.account_aliases[id];
        }
      }
    }
  }
  return next;
}

/** A manual card Refresh puts the card back on its configured cadence. */
export function recordCardRefresh(cardId: string, now = Date.now()): void {
  const settings = loadPulseSettingsFile();
  settings.resets[cardId] = now;
  savePulseSettingsFile(settings);
}

export { SETTINGS_PATH };
