// =============================================================================
// Alert notifier — edge-fired notifications from the daemon tick
// =============================================================================
// The ACTIVE alert set is derived (src/lib/alerts.ts); this module owns the
// stateful part: which alerts have already notified. Fired ids persist in
// data/alerts.json. Notifications fire ONLY on state changes — the first
// observation arms the current set silently (a card that was already
// unavailable never notifies just because the daemon started), and after that
// an alert notifies once per arrival and re-arms only after it clears.
// Standing alerts are still visible: the CLI/API `alerts[]` always carries
// the full active set, and the dashboard tab toasts arrivals when the
// setting is on.
//
// The daemon's only notification channel is the service log. The on-screen
// toast is the dashboard tab's job — it edge-detects arrivals client-side and
// shows them through the Web Notification API (system notifications, no
// PowerShell modules); see src/ui/lib/notify.ts.
// =============================================================================

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { computeActiveAlerts, planAlertNotifications } from '../lib/alerts.js';
import { findCard, loadRegistry } from '../cards/registry.js';
import { summarizeState } from '../server/summary.js';
import { loadPulseSettingsFile } from '../settings/pulseSettings.js';
import type { ActiveAlert, QuotaStateFile } from '../types/quota.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ALERTS_PATH = path.resolve(__dirname, '../../data/alerts.json');

function loadFiredIds(): Set<string> {
  try {
    if (!fs.existsSync(ALERTS_PATH)) return new Set();
    const raw = JSON.parse(fs.readFileSync(ALERTS_PATH, 'utf8')) as { fired?: unknown };
    if (Array.isArray(raw.fired)) return new Set(raw.fired.filter((x): x is string => typeof x === 'string'));
  } catch {
    /* unreadable state = notify once for the current set */
  }
  return new Set();
}

function saveFiredIds(ids: string[]): void {
  try {
    fs.mkdirSync(path.dirname(ALERTS_PATH), { recursive: true });
    const tmp = `${ALERTS_PATH}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify({ fired: ids }, null, 2), 'utf8');
    fs.renameSync(tmp, ALERTS_PATH);
  } catch (err) {
    console.error('[alerts] failed to persist fired ids:', err);
  }
}

/**
 * Compute the active alert set for a freshly-written snapshot and notify for
 * state-changing alerts only. Called once per daemon tick; a no-op for mock
 * data (dev/screenshot snapshots must not notify).
 *
 * First observation (no data/alerts.json): the current active set is armed
 * WITHOUT notifications — pre-existing conditions are not changes.
 */
export function processAlerts(state: QuotaStateFile): ActiveAlert[] {
  if (state.source !== 'real') return [];
  const fileSettings = loadPulseSettingsFile().alerts;
  const settings = fileSettings.enabled ? fileSettings : { ...fileSettings, enabled: true };

  const summary = summarizeState(state);
  const active = computeActiveAlerts({
    buckets: state.buckets,
    settings,
    unavailableProviders: new Set(summary.unavailable.providers),
    isShown: (p) => loadRegistry().cards.find((c) => c.id === p)?.shown === true,
    specFor: (p) => findCard(p),
  });

  const hasFiredState = fs.existsSync(ALERTS_PATH);
  const fired = loadFiredIds();
  const { notify, nextFired } = planAlertNotifications({
    active,
    fired,
    hasFiredState,
    enabled: fileSettings.enabled,
  });

  for (const alert of notify) {
    console.log(`[alerts] ${alert.message}`);
  }
  saveFiredIds(nextFired);
  return active;
}
