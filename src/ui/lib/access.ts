// =============================================================================
// Remote access: the key a link carries, and what the page does with it
// =============================================================================
// A link looks like http://192.168.0.99:8787/#key=<26 chars>[&fp=..][&name=..].
// The key sits after `#`, which browsers never send. On load the page moves it
// into localStorage and out of the address bar, then sends it in the
// X-LLMQuota-Key header on every API call. A page opened on the server's own
// machine needs no key. parseLink mirrors rust/core/src/link.rs and runs the
// same table (rust/vectors/links.json) in test/unit.test.ts.
// =============================================================================

export const KEY_HEADER = 'X-LLMQuota-Key';
export const KEY_STORAGE = 'llmquota.access-key.v1';
export const KEY_LEN = 26;
export const FP_LEN = 52;
export const DEFAULT_PORT = 8787;
const CROCKFORD = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';

export const ADMIN_WARNING =
  'Anyone with the admin link can change refresh rates, alert settings, card aliases, card links and which cards ' +
  'show on this server, for every device that uses it. Faster refresh rates make more requests to your providers ' +
  'and can run into their rate limits. Share it only with devices you control.';

function digit(c: string): number {
  let u = c.toUpperCase();
  if (u === 'O') u = '0';
  else if (u === 'I' || u === 'L') u = '1';
  return CROCKFORD.indexOf(u);
}

/** The digits of a pasted key with spaces and hyphens dropped. */
export function keyChars(s: string): string[] {
  return [...s].filter((c) => !/\s/.test(c) && c !== '-');
}

/** A pasted key in canonical form, or null unless it is exactly 128 bits. */
export function normalizeKey(s: string): string | null {
  const chars = keyChars(s);
  if (chars.length !== KEY_LEN) return null;
  let out = '';
  for (let i = 0; i < chars.length; i++) {
    const v = digit(chars[i]);
    if (v < 0 || (i === 0 && v > 7)) return null;
    out += CROCKFORD[v];
  }
  return out;
}

export type LinkErrorCode = 'no_scheme' | 'not_a_link' | 'no_key' | 'short_key' | 'bad_key' | 'no_fingerprint';

export const LINK_ERROR_MESSAGES: Record<LinkErrorCode, string> = {
  no_scheme: 'Paste the whole link, starting with http:// or https://',
  not_a_link: "That isn't an llmquota link",
  no_key: 'The key is missing',
  short_key: 'The key looks cut off (needs 26 characters)',
  bad_key: "The key has characters a key can't have",
  no_fingerprint: 'This https link is missing its certificate fingerprint',
};

export interface Link {
  https: boolean;
  host: string; // as in a URL: an IPv6 address keeps its brackets
  port: number;
  key: string;
  fp?: string;
  name?: string;
}

export type LinkResult = { ok: true; link: Link } | { ok: false; error: LinkErrorCode };

function validHostname(h: string): boolean {
  return (
    h.length > 0 &&
    h.length <= 253 &&
    h.split('.').every((l) => l.length > 0 && l.length <= 63 && !l.startsWith('-') && !l.endsWith('-') && /^[a-z0-9-]+$/i.test(l))
  );
}

function isIpv4(h: string): boolean {
  const parts = h.split('.');
  return parts.length === 4 && parts.every((p) => /^(0|[1-9]\d{0,2})$/.test(p) && Number(p) <= 255);
}

function isIpv6(h: string): boolean {
  if (!/^[0-9a-f:.]+$/i.test(h) || !h.includes(':')) return false;
  try {
    return new URL(`http://[${h}]/`).hostname.length > 2;
  } catch {
    return false;
  }
}

function pctDecode(s: string): string {
  const bytes: number[] = [];
  const enc = new TextEncoder();
  for (let i = 0; i < s.length; ) {
    const hex = s.slice(i + 1, i + 3);
    if (s[i] === '%' && /^[0-9a-f]{2}$/i.test(hex)) {
      bytes.push(parseInt(hex, 16));
      i += 3;
    } else if (s[i] === '+') {
      bytes.push(32);
      i += 1;
    } else {
      const cp = s.codePointAt(i)!;
      const ch = String.fromCodePoint(cp);
      bytes.push(...enc.encode(ch));
      i += ch.length;
    }
  }
  return new TextDecoder().decode(new Uint8Array(bytes));
}

function pctEncode(s: string): string {
  return [...new TextEncoder().encode(s)]
    .map((b) => {
      const c = String.fromCharCode(b);
      return /[A-Za-z0-9\-._~]/.test(c) ? c : `%${b.toString(16).toUpperCase().padStart(2, '0')}`;
    })
    .join('');
}

function authority(a: string): { host: string; port: number } | null {
  let host: string;
  let rest: string;
  if (a.startsWith('[')) {
    const close = a.indexOf(']');
    if (close < 0) return null;
    const inner = a.slice(1, close);
    if (!isIpv6(inner)) return null;
    host = `[${inner.toLowerCase()}]`;
    rest = a.slice(close + 1);
  } else {
    const i = a.lastIndexOf(':');
    const h = (i >= 0 ? a.slice(0, i) : a).toLowerCase();
    rest = i >= 0 ? a.slice(i) : '';
    if (!isIpv4(h) && (!validHostname(h) || /^[0-9.]+$/.test(h))) return null;
    host = h;
  }
  let port = DEFAULT_PORT;
  if (rest !== '') {
    if (!rest.startsWith(':')) return null;
    const digits = rest.slice(1);
    if (!/^\d+$/.test(digits)) return null;
    const n = Number(digits);
    if (!(n > 0 && n <= 65535)) return null;
    port = n;
  }
  return { host, port };
}

export function parseLink(raw: string): LinkResult {
  const s = raw.trim().replace(/^["'<>]+|["'<>]+$/g, '').trim();
  const lower = s.toLowerCase();
  let https: boolean;
  let rest: string;
  if (lower.startsWith('https://')) [https, rest] = [true, s.slice(8)];
  else if (lower.startsWith('http://')) [https, rest] = [false, s.slice(7)];
  else return { ok: false, error: s.includes('://') ? 'not_a_link' : 'no_scheme' };
  const hash = rest.indexOf('#');
  const before = hash >= 0 ? rest.slice(0, hash) : rest;
  const frag = hash >= 0 ? rest.slice(hash + 1) : '';
  const slash = before.indexOf('/');
  const auth = slash >= 0 ? before.slice(0, slash) : before;
  const path = slash >= 0 ? before.slice(slash) : '';
  if (auth.includes('@') || before.includes('?') || !(path === '' || path === '/')) return { ok: false, error: 'not_a_link' };
  const hp = authority(auth);
  if (!hp) return { ok: false, error: 'not_a_link' };
  let key: string | undefined;
  let fp: string | undefined;
  let name: string | undefined;
  for (const pair of frag.split('&').filter((p) => p !== '')) {
    const eq = pair.indexOf('=');
    const k = eq >= 0 ? pair.slice(0, eq) : pair;
    const v = eq >= 0 ? pair.slice(eq + 1) : '';
    if (k === 'key') key = pctDecode(v);
    else if (k === 'fp') fp = v.toUpperCase();
    else if (k === 'name') name = pctDecode(v).trim() ? pctDecode(v) : undefined;
  }
  if (key === undefined || !key.trim()) return { ok: false, error: 'no_key' };
  if (keyChars(key).length < KEY_LEN) return { ok: false, error: 'short_key' };
  const canon = normalizeKey(key);
  if (!canon) return { ok: false, error: 'bad_key' };
  if (fp !== undefined && !(fp.length === FP_LEN && [...fp].every((c) => CROCKFORD.includes(c)))) {
    return { ok: false, error: 'not_a_link' };
  }
  if (https && fp === undefined) return { ok: false, error: 'no_fingerprint' };
  const link: Link = { https, host: hp.host, port: hp.port, key: canon };
  if (https && fp) link.fp = fp;
  if (name !== undefined) link.name = name;
  return { ok: true, link };
}

export function linkBaseUrl(l: Link): string {
  return `${l.https ? 'https' : 'http'}://${l.host}:${l.port}`;
}

/** The link as generated: always fully qualified, port always written. */
export function formatLink(l: Link): string {
  let s = `${linkBaseUrl(l)}/#key=${l.key}`;
  if (l.https && l.fp) s += `&fp=${l.fp}`;
  if (l.name !== undefined) s += `&name=${pctEncode(l.name)}`;
  return s;
}

/**
 * The key in a page address's fragment (`#key=...&name=...`), and the fragment
 * left once it is taken out. Null when the fragment carries no key.
 */
export function takeKeyFromHash(hash: string): { key: string | null; rest: string } | null {
  const frag = hash.startsWith('#') ? hash.slice(1) : hash;
  const pairs = frag.split('&').filter((p) => p !== '');
  const keyPair = pairs.find((p) => p.startsWith('key='));
  if (!keyPair) return null;
  const key = normalizeKey(pctDecode(keyPair.slice(4)));
  const rest = pairs.filter((p) => !/^(key|fp|name)=/.test(p)).join('&');
  return { key, rest };
}

/** True when the page was opened on the server's own machine. */
export function isLoopbackHost(hostname: string): boolean {
  const h = hostname.toLowerCase();
  return h === 'localhost' || h === '127.0.0.1' || h === '[::1]' || h === '::1';
}

/** What the page says when the server refuses it (the error code of a 401, 403 or 429). */
export function keyProblemMessage(code: string): string {
  switch (code) {
    case 'key_required':
      return 'This page needs a link with a key. Open the link the server gave you, or paste it below.';
    case 'key_invalid':
      return "This server didn't accept the key. It may have been reset: paste the new link below.";
    case 'lan_off':
      return 'This server has LAN connections turned off.';
    case 'too_many_attempts':
      return 'Too many wrong keys from this device. Try again later.';
    default:
      return `This server refused this page (${code}).`;
  }
}

/** Codes that mean the key, not the request, was refused. */
export const KEY_PROBLEMS = new Set(['key_required', 'key_invalid', 'lan_off', 'too_many_attempts']);

// --- the stored key ---------------------------------------------------------

export function loadKey(): string | null {
  try {
    return localStorage.getItem(KEY_STORAGE);
  } catch {
    return null;
  }
}

export function saveKey(key: string | null): void {
  try {
    if (key) localStorage.setItem(KEY_STORAGE, key);
    else localStorage.removeItem(KEY_STORAGE);
  } catch {
    /* private mode: the key lasts only while the page is open */
  }
}

let memoryKey: string | null = null;

/**
 * On load: move a key from the address bar into storage and clear it from the
 * address bar and this history entry. Returns the key to use, if any.
 */
export function pickUpKey(): string | null {
  if (typeof window === 'undefined') return null;
  const taken = takeKeyFromHash(window.location.hash);
  if (taken) {
    if (taken.key) {
      saveKey(taken.key);
      memoryKey = taken.key;
    }
    const url = window.location.pathname + window.location.search + (taken.rest ? `#${taken.rest}` : '');
    window.history.replaceState(window.history.state, '', url);
  }
  return memoryKey ?? loadKey();
}

export function currentKey(): string | null {
  return memoryKey ?? loadKey();
}

/** Use a newly pasted key for this page. */
export function setKey(key: string): void {
  memoryKey = key;
  saveKey(key);
}
