// =============================================================================
// llama.cpp local runtime (llama-cpp) — runtime load via infoBucket, never quota
// =============================================================================
// Endpoints (verified in upstream commit a1798caa4710c4e0a59bdad63f2e8aae69e1b65f):
//   GET /health   public even with --api-key (200 ready, 503 loading pre-auth)
//   GET /props    GET always enabled (--props gates POST only); Bearer if key set
//   GET /slots    only when props.endpoint_slots !== false; 501 when --no-slots
//   GET /metrics  only when props.endpoint_metrics === true; needs --metrics
// llama-server has NO subscription quota, billing cycle or rate-limit window:
// slot occupancy, n_ctx and is_sleeping are runtime load reported through ONE
// infoBucket() (info_only: true, neutral INFO chip, tier_type 'metered' only for
// storage shape, NO percent bar, never next_pick / headroom / backup / alerts).
//
// Raw fetch + res.text() (NOT httpJsonMeta/httpJson): /metrics returns Prometheus
// PLAIN TEXT (httpJson's JSON.parse always throws on it), /health 503 is a JSON
// loading payload that can precede 401 in upstream middleware, and /props errors
// must be classified by numeric res.status without throwing HttpError (whose
// body/url strings we never echo). Each request uses its own AbortController
// HTTP_TIMEOUT_MS timer cleared in inner finally around BOTH doFetch and
// res.text(), method 'GET' and redirect: 'manual' (Bearer never forwarded on 3xx).
//
// /slots query rule: URL is literal `${base}/slots` with ZERO query params. NEVER
// pass fail_on_no_slot — upstream checks non-empty query value, so even
// fail_on_no_slot=0 triggers failure mode (spec line 1469). 501 (or non-array /
// non-200 / throw) on /slots falls back to props.total_slots without failing the
// healthy row; 501 /metrics skips metrics silently (no fabricated usage bars and
// NO 1h/5h/24h rollups from process-lifetime counter deltas in MVP).
//
// Debug/privacy rule: /slots responses can contain prompt/generated strings when
// LLAMA_SERVER_SLOTS_DEBUG is set, and /props carries model_path. Read ONLY slot
// array length + strict is_processing === true booleans, and ONLY model_alias,
// total_slots, default_generation_settings.n_ctx and is_sleeping from props.
// Never read model_path, prompt or generated into notes. Key precedence: trimmed
// non-blank LLAMA_CPP_API_KEY > trimmed non-blank LLAMA_API_KEY, sent ONLY as
// Authorization: Bearer on /props, /slots and /metrics (NEVER /health and NEVER
// in URL query strings). Never log, never echo err.message/body/location, never
// call /models, POST /props or inference/chat endpoints. Card ships shown: false
// and card url link stays http://127.0.0.1:9931/ unless user overrides card.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  infoBucket,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export interface LlamaCppScraperDeps {
  fetch?: typeof globalThis.fetch;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

interface LlamaTextResponse {
  ok: boolean;
  status: number;
  text: string;
}

const LLAMA_CPP_DEFAULT_BASE = 'http://127.0.0.1:9931';
const LLAMA_CPP_LOADING_REASON = 'llama-server loading model';
const LLAMA_CPP_KEY_REASON = 'invalid API key — set LLAMA_CPP_API_KEY';
const LLAMA_CPP_BAD_BASE_REASON =
  'LLAMA_CPP_BASE_URL must be a valid http(s) URL without embedded credentials';
const LLAMA_CPP_PROPS_BAD_REASON = 'llama-server /props returned an unexpected response';

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function llamaCppUnavailable(reason: string): RawBucket {
  return unavailableBucket({
    model_id: 'llama-cpp-runtime',
    provider: 'llama-cpp',
    display_name: 'llama.cpp',
    window_label: 'Runtime status',
    tier_type: 'metered',
    reason,
  });
}

export function parseLlamaPromMetrics(text: string): Record<string, number> {
  try {
    if (typeof text !== 'string') return {};
    const out: Record<string, number> = {};
    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.trim();
      if (!line || line.startsWith('#')) continue;
      const tokens = line.split(/\s+/);
      if (tokens.length < 2) continue;
      const name = tokens[0];
      if (!name.startsWith('llamacpp:') || name.includes('{') || name.includes('}')) continue;
      const value = strictNumber(tokens[1]);
      if (value === undefined || !Number.isFinite(value)) continue;
      out[name] = value;
    }
    return out;
  } catch {
    return {};
  }
}

export function buildLlamaRuntimeInfo(input: {
  props: unknown;
  slots?: unknown;
  metrics?: Record<string, number>;
}): RawBucket {
  try {
    const props = isPlainRecord(input.props) ? input.props : {};
    const aliasRaw = typeof props.model_alias === 'string' ? props.model_alias.trim() : '';
    const alias = aliasRaw || 'model loaded';

    let slotSegment: string | undefined;
    const slotsInput = input.slots;
    if (Array.isArray(slotsInput)) {
      const busy = slotsInput.filter(
        (s) => isPlainRecord(s) && s.is_processing === true,
      ).length;
      slotSegment = `${busy}/${slotsInput.length} slots busy`;
    } else {
      const totalSlots = strictNumber(props.total_slots);
      if (totalSlots !== undefined && totalSlots >= 0) {
        slotSegment = `${totalSlots} total slots`;
      }
    }

    const gen = isPlainRecord(props.default_generation_settings)
      ? props.default_generation_settings
      : {};
    const nCtx = strictNumber(gen.n_ctx);
    const ctxSegment = nCtx !== undefined && nCtx > 0 ? `n_ctx ${nCtx}/slot` : undefined;
    const sleepSegment = props.is_sleeping === true ? 'sleeping' : undefined;

    let deferredSegment: string | undefined;
    const metricsInput = input.metrics;
    if (isPlainRecord(metricsInput)) {
      const deferred = strictNumber(metricsInput['llamacpp:requests_deferred']);
      if (deferred !== undefined && deferred >= 0) {
        deferredSegment = `requests_deferred ${deferred}`;
      }
    }

    const notes = [
      'ready',
      `model ${alias}`,
      slotSegment,
      ctxSegment,
      sleepSegment,
      deferredSegment,
    ]
      .filter((s): s is string => Boolean(s))
      .join(' · ');

    return infoBucket({
      provider: 'llama-cpp',
      model_id: 'llama-cpp-runtime',
      display_name: 'llama.cpp',
      window_label: 'Runtime status',
      notes,
    });
  } catch {
    return infoBucket({
      provider: 'llama-cpp',
      model_id: 'llama-cpp-runtime',
      display_name: 'llama.cpp',
      window_label: 'Runtime status',
      notes: 'ready · model model loaded',
    });
  }
}

export async function scrapeLlamaCpp(deps?: LlamaCppScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const envBase =
      typeof env.LLAMA_CPP_BASE_URL === 'string' ? env.LLAMA_CPP_BASE_URL.trim() : '';
    const base = (envBase || LLAMA_CPP_DEFAULT_BASE).replace(/\/+$/, '');
    let parsedBase: URL;
    try {
      parsedBase = new URL(base);
    } catch {
      return [llamaCppUnavailable(LLAMA_CPP_BAD_BASE_REASON)];
    }
    if (
      (parsedBase.protocol !== 'http:' && parsedBase.protocol !== 'https:') ||
      Boolean(parsedBase.username) ||
      Boolean(parsedBase.password) ||
      Boolean(parsedBase.search) ||
      Boolean(parsedBase.hash)
    ) {
      return [llamaCppUnavailable(LLAMA_CPP_BAD_BASE_REASON)];
    }

    const keyPrimary =
      typeof env.LLAMA_CPP_API_KEY === 'string' ? env.LLAMA_CPP_API_KEY.trim() : '';
    const keyFallback =
      typeof env.LLAMA_API_KEY === 'string' ? env.LLAMA_API_KEY.trim() : '';
    const key = keyPrimary || keyFallback || undefined;

    const headersFor = (path: string): Record<string, string> => {
      if (path === '/health') return { Accept: 'application/json' };
      return {
        Accept: path === '/metrics' ? 'text/plain' : 'application/json',
        ...(key ? { Authorization: 'Bearer ' + key } : {}),
      };
    };

    const doFetch: typeof globalThis.fetch =
      deps?.fetch ?? ((input, init) => globalThis.fetch(input, init));

    const fetchTextOnce = async (
      url: string,
      headers: Record<string, string>,
    ): Promise<LlamaTextResponse> => {
      const ctrl = new AbortController();
      const timer = setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS);
      try {
        const res = await doFetch(url, {
          method: 'GET',
          headers,
          redirect: 'manual',
          signal: ctrl.signal,
        });
        const text = await res.text();
        return { ok: res.ok, status: res.status, text };
      } finally {
        clearTimeout(timer);
      }
    };

    let health: LlamaTextResponse;
    try {
      health = await fetchTextOnce(`${base}/health`, headersFor('/health'));
    } catch {
      return [llamaCppUnavailable(`llama-server unreachable at ${base}`)];
    }
    if (health.status === 503) {
      return [llamaCppUnavailable(LLAMA_CPP_LOADING_REASON)];
    }
    if (!health.ok) {
      return [llamaCppUnavailable(`llama-server health check failed (HTTP ${health.status})`)];
    }

    let propsRes: LlamaTextResponse;
    try {
      propsRes = await fetchTextOnce(`${base}/props`, headersFor('/props'));
    } catch {
      return [
        llamaCppUnavailable(`llama-server unreachable or timed out reading /props at ${base}`),
      ];
    }
    if (propsRes.status === 401 || propsRes.status === 403) {
      return [llamaCppUnavailable(LLAMA_CPP_KEY_REASON)];
    }
    if (propsRes.status === 503) {
      return [llamaCppUnavailable(LLAMA_CPP_LOADING_REASON)];
    }
    if (!propsRes.ok) {
      return [llamaCppUnavailable(LLAMA_CPP_PROPS_BAD_REASON)];
    }

    let propsParsed: unknown;
    try {
      propsParsed = JSON.parse(propsRes.text);
    } catch {
      return [llamaCppUnavailable(LLAMA_CPP_PROPS_BAD_REASON)];
    }
    if (!isPlainRecord(propsParsed)) {
      return [llamaCppUnavailable(LLAMA_CPP_PROPS_BAD_REASON)];
    }

    const input: { props: unknown; slots?: unknown; metrics?: Record<string, number> } = {
      props: propsParsed,
    };
    if (propsParsed.endpoint_slots !== false) {
      try {
        const slotsRes = await fetchTextOnce(`${base}/slots`, headersFor('/slots'));
        if (slotsRes.status === 200) {
          try {
            const parsedSlots: unknown = JSON.parse(slotsRes.text);
            if (Array.isArray(parsedSlots)) input.slots = parsedSlots;
          } catch {}
        }
      } catch {}
    }

    if (propsParsed.endpoint_metrics === true) {
      try {
        const metricsRes = await fetchTextOnce(`${base}/metrics`, headersFor('/metrics'));
        if (metricsRes.status === 200) {
          input.metrics = parseLlamaPromMetrics(metricsRes.text);
        }
      } catch {}
    }

    return [buildLlamaRuntimeInfo(input)];
  } catch {
    return [llamaCppUnavailable('llama-server runtime check failed unexpectedly')];
  }
}
