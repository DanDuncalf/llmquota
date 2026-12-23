// =============================================================================
// Alert engine — pure derivation of the active alert set
// =============================================================================
// Alerts are DERIVED, never stored in the quota state: the active set is a
// pure function of the current buckets + alert settings, so the dashboard,
// the daemon and the agent layer all see identical alerts. NOTIFICATION
// firing is stateful in two places, each an edge detection against a
// persisted fired set: the daemon's service-log line (data/alerts.json, see
// planAlertNotifications) and the dashboard tab's system notifications
// (Web Notification API, localStorage, see diffAlertArrivals). In both an
// alert notifies once on arrival, and re-arms only after it clears.
//
// Two kinds:
//   threshold   — a plan window's used_pct reached its threshold (per-card
//                 override ?? global). Metered rows and suppressed hidden 5h
//                 rows never alert; neither do hidden cards.
//   unavailable — a shown provider has no usable window at all (the summary's
//                 `unavailable` group semantics, supplied by the caller).
// =============================================================================

import { isSuppressedWindow } from './windows.js';
import type {
  ActiveAlert,
  AlertSettings,
  NormalizedQuotaBucket,
  Provider,
} from '../types/quota.js';
import type { BucketSpec } from './windows.js';

/** Effective threshold for one card: per-card override (null = inherit) ?? global. */
export function resolveAlertThreshold(settings: AlertSettings, cardId: string): number {
  const override = settings.cards[cardId];
  return typeof override === 'number' ? override : settings.used_pct_threshold;
}

export function computeActiveAlerts(args: {
  buckets: readonly NormalizedQuotaBucket[];
  settings: AlertSettings;
  /** Providers with no usable window at all (summary `unavailable` group). */
  unavailableProviders: ReadonlySet<Provider>;
  /** Hidden cards never alert. */
  isShown: (provider: Provider) => boolean;
  /** Declared windows per provider, for the suppressed-row rule. */
  specFor: (provider: Provider) => BucketSpec | undefined;
}): ActiveAlert[] {
  const { buckets, settings, unavailableProviders, isShown, specFor } = args;
  if (!settings.enabled) return [];

  const alerts: ActiveAlert[] = [];
  const rows = [...buckets];

  for (const b of buckets) {
    if (b.unavailable) continue;
    if (b.info_only) continue;
    if (b.tier_type === 'metered') continue;
    if (!isShown(b.provider)) continue;
    if (isSuppressedWindow(specFor(b.provider), b, rows)) continue;
    const threshold = resolveAlertThreshold(settings, b.provider);
    const used = b.capacity?.used_pct ?? 0;
    if (used < threshold) continue;
    alerts.push({
      id: `threshold:${b.model_id}`,
      kind: 'threshold',
      provider: b.provider,
      ...(b.account !== undefined ? { account: b.account } : {}),
      model_id: b.model_id,
      ...(b.window_label !== undefined ? { window_label: b.window_label } : {}),
      used_pct: used,
      threshold,
      message:
        `${b.display_name} at ${used}%` +
        (b.window_label ? ` (${b.window_label})` : '') +
        ` — threshold ${threshold}%` +
        (b.account ? ` [${b.account}]` : ''),
    });
  }

  if (settings.notify_unavailable) {
    for (const provider of unavailableProviders) {
      if (!isShown(provider)) continue;
      alerts.push({
        id: `unavailable:${provider}`,
        kind: 'unavailable',
        provider,
        message: `${provider} is unavailable — no usable window`,
      });
    }
  }

  return alerts;
}

/** Suggested alert thresholds for the global and card menus (custom values allowed). */
export const ALERT_THRESHOLD_OPTIONS = [50, 75, 80, 90, 95, 99] as const;

/**
 * Edge detection for notification firing. `fired` holds the ids alerted while
 * still active last tick; an alert re-arms (fires again) only after it has
 * been absent from the active set. Returns the newly-arrived alerts and the
 * fired-set to persist (currently-active ids only).
 */
export function diffAlertEdges(
  active: readonly ActiveAlert[],
  fired: ReadonlySet<string>,
): { fresh: ActiveAlert[]; nextFired: string[] } {
  const activeIds = new Set(active.map((a) => a.id));
  const fresh = active.filter((a) => !fired.has(a.id));
  return { fresh, nextFired: [...activeIds] };
}

/**
 * Notification plan for one tick. The rule the dashboard promises: an alert
 * notifies ONLY on a state change —
 *
 *   - First observation (no persisted fired set, e.g. fresh install or the
 *     file was deleted): arm the current set SILENTLY. Pre-existing
 *     conditions (a card that was already unavailable, a window already over
 *     threshold) are not changes and must not toast; the CLI/API surface
 *     them as active.
 *   - After that, newly-arrived alerts notify once and re-arm only after
 *     clearing.
 *   - While alerts are disabled, transitions arm silently (no replay on
 *     re-enable).
 *
 * `nextFired` is always the currently-active ids: what to persist so the next
 * tick can tell arrivals from standing alerts.
 */
export function planAlertNotifications(args: {
  active: readonly ActiveAlert[];
  fired: ReadonlySet<string>;
  /** False when no fired-set file exists yet — first observation. */
  hasFiredState: boolean;
  enabled: boolean;
}): { notify: ActiveAlert[]; nextFired: string[] } {
  const nextFired = args.active.map((a) => a.id);
  if (!args.hasFiredState || !args.enabled) {
    return { notify: [], nextFired };
  }
  const notify = args.active.filter((a) => !args.fired.has(a.id));
  return { notify, nextFired };
}

/**
 * Client-side fired-set diff for the dashboard tab's system notifications
 * (Web Notification API). Same contract as `planAlertNotifications`, but the
 * "fired set" lives in the browser's localStorage instead of data/alerts.json:
 *
 *   - `seen === null` (nothing stored yet) is the first observation — arm the
 *     current set silently so standing alerts don't all notify on first load.
 *   - `seen` is replaced by the currently-active ids on every call, so an
 *     alert that clears and later re-fires counts as a fresh arrival again.
 */
export function diffAlertArrivals<T extends { id: string }>(
  active: readonly T[],
  seen: ReadonlySet<string> | null,
): { fresh: T[]; seen: Set<string> } {
  const nextSeen = new Set(active.map((a) => a.id));
  if (seen === null) return { fresh: [], seen: nextSeen };
  return { fresh: active.filter((a) => !seen.has(a.id)), seen: nextSeen };
}
