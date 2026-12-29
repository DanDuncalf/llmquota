// =============================================================================
// API client — typed fetch wrapper for the local Express server
// =============================================================================

import type {
  ActiveAlert,
  DashboardSummary,
  NormalizedQuotaBucket,
  PulseSettingsView,
  QuotaStateFile,
} from '../../types/quota.js';
// Type-only import: the card schema module pulls in zod, which must not ship in
// the browser bundle. Runtime validation happens server-side.
import type { CardSpec } from '../../cards/spec.js';
import { KEY_HEADER, currentKey } from './access.js';
import { getSessionToken } from './session.js';

/** A card spec as served by the API (spec + where it was loaded from). */
export interface LoadedCard extends CardSpec {
  source: 'shipped' | 'user';
  source_path: string;
  /** How its scraper gets the numbers ("API key", "Claude Code sign-in"); null for a template. */
  data_method?: string | null;
}

export interface CardLoadError {
  file: string;
  message: string;
}

export interface QuotaStateResponse {
  state: QuotaStateFile;
  summary: DashboardSummary;
  /** Cards travel with the data so the UI needs no rebuild to render a new one. */
  cards?: LoadedCard[];
  card_errors?: CardLoadError[];
  /** Global/per-card refresh settings + computed effective cadence. */
  pulse_settings?: PulseSettingsView;
  /** Currently active alerts (threshold crossings + unavailable providers). */
  alerts?: ActiveAlert[];
}

export interface PulseSettingsPatch {
  refresh_seconds?: number;
  view_seconds?: number;
  smart_quiet?: boolean;
  cards?: Record<string, number | null>;
  card_views?: Record<string, number | null>;
  account_aliases?: Record<string, Record<string, string | null>>;
  logs?: { enabled?: boolean; keep?: number; hours?: number };
  alerts?: {
    enabled?: boolean;
    used_pct_threshold?: number;
    notify_unavailable?: boolean;
    toast?: boolean;
    cards?: Record<string, number | null>;
  };
}

export class ApiError extends Error {
  status: number;
  details: string[];
  /** The server's error code (`key_invalid`, `read_only`, ...), when it sent one. */
  code?: string;
  constructor(status: number, message: string, details: string[] = [], code?: string) {
    super(message);
    this.status = status;
    this.details = details;
    this.code = code;
    this.name = 'ApiError';
  }
}

/** Pull `{ errors: string[] }` out of a failed response, falling back to HTTP. */
async function failure(r: Response): Promise<ApiError> {
  let message = `HTTP ${r.status}`;
  let details: string[] = [];
  let code: string | undefined;
  try {
    const body: unknown = await r.json();
    const b = body as { message?: string; errors?: unknown; error?: string };
    if (typeof b?.error === 'string') code = b.error;
    if (Array.isArray(b?.errors)) details = b.errors.filter((e): e is string => typeof e === 'string');
    if (typeof b?.message === 'string') message = b.message;
    else if (details.length > 0) message = details.join('; ');
    else if (typeof b?.error === 'string') message = b.error;
  } catch {
    /* not JSON */
  }
  return new ApiError(r.status, message, details, code);
}

/**
 * fetch() with the write token attached. Reads don't require it, but sending
 * it on every request is harmless and keeps one code path. GETs keep working
 * even if the session bootstrap fails (e.g. an older server): only mutations
 * then 401, surfaced as an ApiError.
 */
async function apiFetch(path: string, init: RequestInit = {}): Promise<Response> {
  const headers = new Headers(init.headers);
  // Another device's key, from the link it was opened with.
  const key = currentKey();
  if (key) headers.set(KEY_HEADER, key);
  try {
    headers.set('Authorization', `Bearer ${await getSessionToken()}`);
  } catch {
    /* no session yet — reads still work without a token */
  }
  const res = await fetch(path, { ...init, headers });
  noteServerVersion(res.headers.get(VERSION_HEADER));
  return res;
}

/** Every llmquotad response names its version (`0.14.3`). */
const VERSION_HEADER = 'x-llmquota-version';
let serverVersion: string | null = null;
const versionListeners = new Set<() => void>();

function noteServerVersion(v: string | null): void {
  if (v === null || v === serverVersion) return;
  serverVersion = v;
  for (const l of versionListeners) l();
}

/** The version the server last reported, or null before it says. */
export function getServerVersion(): string | null {
  return serverVersion;
}

/** Called when the server's version first arrives or changes. */
export function subscribeServerVersion(listener: () => void): () => void {
  versionListeners.add(listener);
  return () => versionListeners.delete(listener);
}

/**
 * The server's version label ("v0.14.4") when it differs from this page's
 * (`app`, as APP_VERSION_LABEL gives it); null when they match or it's unknown.
 */
export function serverVersionMismatch(app: string, server: string | null): string | null {
  const s = server?.trim();
  if (!s) return null;
  const label = s.startsWith('v') ? s : `v${s}`;
  return label === app ? null : label;
}

export async function fetchQuotaState(provider?: string): Promise<QuotaStateResponse> {
  const q = provider ? `?provider=${encodeURIComponent(provider)}` : '';
  const r = await apiFetch(`/api/quota-state${q}`, { headers: { Accept: 'application/json' } });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as QuotaStateResponse;
}

export async function fetchPulseSettings(): Promise<PulseSettingsView> {
  const r = await apiFetch('/api/settings', { headers: { Accept: 'application/json' } });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as PulseSettingsView;
}

export async function updatePulseSettings(
  patch: PulseSettingsPatch,
): Promise<PulseSettingsView> {
  const r = await apiFetch('/api/settings', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify(patch),
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as PulseSettingsView;
}

/** Create or update one card. Server validates and returns it. */
export async function saveCard(id: string, spec: unknown): Promise<{ ok: true; card: LoadedCard }> {
  const r = await apiFetch(`/api/cards/${encodeURIComponent(id)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify(spec),
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as { ok: true; card: LoadedCard };
}

export async function deleteCard(id: string): Promise<{ ok: true; file?: string }> {
  const r = await apiFetch(`/api/cards/${encodeURIComponent(id)}`, {
    method: 'DELETE',
    headers: { Accept: 'application/json' },
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as { ok: true; file?: string };
}

/**
 * A card's logo, fetched by the server (`GET /api/cards/:id/logo`) so this
 * page never calls a provider's site or a favicon service itself. Resolves
 * to an object URL, or null when the server has none. One request per card.
 */
const logoCache = new Map<string, Promise<string | null>>();
export function fetchCardLogo(id: string): Promise<string | null> {
  let p = logoCache.get(id);
  if (!p) {
    p = apiFetch(`/api/cards/${encodeURIComponent(id)}/logo`)
      .then(async (r) => (r.ok ? URL.createObjectURL(await r.blob()) : null))
      .catch(() => null);
    logoCache.set(id, p);
  }
  return p;
}

/** Re-scrape one card on the server and merge its buckets into state.json. */
export async function refreshCard(
  id: string,
): Promise<{ ok: true; buckets: number; cached?: boolean; message?: string }> {
  const r = await apiFetch(`/api/cards/${encodeURIComponent(id)}/refresh`, {
    method: 'POST',
    headers: { Accept: 'application/json' },
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as { ok: true; buckets: number; cached?: boolean; message?: string };
}

/** This server's remote access: the full view on its own machine, only the role elsewhere. */
export interface AccessKeyView {
  key: string;
  created_at: string;
  env: boolean;
  links: string[];
}
export type AccessView =
  | { ok: true; local: false; role: 'read' | 'admin' }
  | {
      ok: true;
      local: true;
      lan: boolean;
      tls: boolean;
      /** The certificate's fingerprint while HTTPS is on. */
      fp: string | null;
      port: number;
      addresses: string[];
      read: AccessKeyView;
      admin: AccessKeyView;
      /** Set when the server rolled off the port it wanted (another program held it). */
      port_wanted?: number;
      /** The user has seen the rolled port and kept it. */
      port_confirmed?: boolean;
      /** With `claim`: this page is the one to show the port dialog. */
      port_prompt?: boolean;
      /** After a port change: the port the server is restarting on. */
      restarting?: number;
    };

/** `claim`: ask to be the one client that shows the port dialog. */
export async function fetchAccess(claim = false): Promise<AccessView> {
  const r = await apiFetch(claim ? '/api/access?claim=1' : '/api/access', { headers: { Accept: 'application/json' } });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as AccessView;
}

/** Turn LAN connections on or off (this computer only). */
export async function setLan(on: boolean): Promise<AccessView> {
  const r = await apiFetch('/api/access', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ lan: on }),
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as AccessView;
}

/** HTTPS for other devices (this computer only): the links change, the keys don't. */
export async function setTls(on: boolean): Promise<AccessView> {
  const r = await apiFetch('/api/access', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ tls: on }),
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as AccessView;
}

/** Keep the port the server serves on, or move it to another (it restarts). */
export async function setPort(port: number): Promise<AccessView> {
  const r = await apiFetch('/api/access', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ port }),
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as AccessView;
}

/** Make a new key (this computer only): devices with the old link stop working. */
export async function resetAccessKey(role: 'read' | 'admin'): Promise<AccessView> {
  const r = await apiFetch('/api/access/reset', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify({ key: role }),
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as AccessView;
}

export interface HealthStatus {
  ok: boolean;
  shutting_down?: boolean;
  state_present: boolean;
  state_generated_at: string | null;
  bucket_count: number;
  card_count?: number;
  card_errors?: CardLoadError[];
  orphan_providers?: string[];
  cards_without_data?: string[];
}

export function isShutdownNotice(h: unknown): boolean {
  return typeof h === 'object' && h !== null && (h as { shutting_down?: unknown }).shutting_down === true;
}

export interface DetectedProvider {
  id: string;
  confidence: 'high' | 'medium';
  reason: string;
  has_scraper: boolean;
  shown: boolean;
}

export interface DiscoverResponse {
  ok: true;
  needs_onboarding: boolean;
  detected: DetectedProvider[];
}

export async function fetchDiscover(): Promise<DiscoverResponse> {
  const r = await apiFetch('/api/discover', { headers: { Accept: 'application/json' } });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as DiscoverResponse;
}

export async function selectCards(
  shown: string[] | null,
  dismissOnly = false,
): Promise<{ ok: true; shown?: string[]; changed: number }> {
  const body = dismissOnly ? { dismiss_only: true } : { shown: shown ?? [] };
  const r = await apiFetch('/api/cards/select', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
    body: JSON.stringify(body),
  });
  if (!r.ok) throw await failure(r);
  return (await r.json()) as { ok: true; shown?: string[]; changed: number };
}

export async function fetchHealth(): Promise<HealthStatus> {
  const r = await apiFetch('/api/health');
  if (!r.ok) throw await failure(r);
  return (await r.json()) as HealthStatus;
}

export type {
  DashboardSummary,
  NormalizedQuotaBucket,
  PulseSettingsView,
  QuotaStateFile,
};
