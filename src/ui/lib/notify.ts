// =============================================================================
// System notifications for alert arrivals (Web Notification API)
// =============================================================================
// The dashboard tab turns alert arrivals into OS-level notifications: on
// Windows the browser routes them to the Action Center, so they read as system
// notifications. The daemon stays out of it — fresh alerts go to the service
// log server-side; the toast is the open tab's job, edge-detected here from
// the alerts[] array every poll already returns (see diffAlertArrivals).
//
// Permission is requested once, from the user gesture that enables the
// "System notification" toggle — never unprompted on page load. Everything is
// best-effort: no notification path may throw into the render loop.
// =============================================================================

import type { ActiveAlert } from '../../types/quota.js';

export const ALERTS_SEEN_KEY = 'quota-dashboard.alerts-seen.v1';

/** The fired set persisted across reloads; null = first observation (arm silently). */
export function loadSeenAlertIds(): Set<string> | null {
  try {
    const raw = localStorage.getItem(ALERTS_SEEN_KEY);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    if (Array.isArray(parsed)) return new Set(parsed.filter((x): x is string => typeof x === 'string'));
  } catch {
    /* ignore */
  }
  return null;
}

export function saveSeenAlertIds(ids: ReadonlySet<string>): void {
  try {
    localStorage.setItem(ALERTS_SEEN_KEY, JSON.stringify([...ids]));
  } catch {
    /* private mode / quota — arrivals just re-notify after the next reload */
  }
}

export function notificationsSupported(): boolean {
  return typeof window !== 'undefined' && 'Notification' in window;
}

/** Ask for permission when still undecided; true when notifications may show. */
export async function ensureNotifyPermission(): Promise<boolean> {
  if (!notificationsSupported()) return false;
  if (Notification.permission === 'granted') return true;
  if (Notification.permission === 'denied') return false;
  try {
    return (await Notification.requestPermission()) === 'granted';
  } catch {
    return false;
  }
}

/**
 * Show one system notification per fresh alert. Only fires when permission is
 * already granted — prompting is the toggle's job. `tag` replaces a previous
 * notification for the same alert id instead of stacking duplicates.
 */
export function notifyAlertArrivals(alerts: readonly ActiveAlert[], title = 'LLMQuota alert'): void {
  if (!notificationsSupported() || Notification.permission !== 'granted') return;
  for (const alert of alerts) {
    try {
      new Notification(title, {
        body: alert.message,
        tag: alert.id,
        icon: '/favicon.svg',
      });
    } catch {
      /* some contexts (e.g. iframes) refuse the constructor — best-effort */
    }
  }
}
