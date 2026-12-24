// =============================================================================
// Token-rate pulse — pure bucket-grid builder
// =============================================================================
// 15-second buckets over the last 15 minutes, plus 1-hour / 8-hour / 24-hour
// views on coarser grids for the expanded graph.
//
// The local-log reading itself (which files, how they are tailed, provider
// attribution) lives in the shared incremental tracker in local-usage.ts —
// the same tracker feeds the 1h/5h/24h usage tables. This module only turns
// its events into the graph shape:
//   * events carry the three disjoint stacks the UI draws:
//       cached   = cache-read tokens (replayed context)
//       output   = generated tokens (incl. reasoning where reported)
//       uncached = fresh input tokens + cache writes
// =============================================================================

import type {
  Provider,
  UsagePulse,
  UsagePulseModel,
  UsagePulseProvider,
  UsagePulseView,
} from '../../types/quota.js';
import { PULSE_BUCKETS, PULSE_RANGES, pulseKeyOf } from '../../lib/pulse.js';
import type { PulseRangeSpec } from '../../lib/pulse.js';

/** One token record with its three disjoint stacks. */
export interface PulseEvent {
  ts: number;
  provider: Provider;
  account?: string;
  model: string;
  cached: number;
  output: number;
  uncached: number;
}

/**
 * Bucket one provider's events into a range's 60-bucket grid ending at `end`.
 * Only models with at least one token inside the window are emitted.
 */
function buildRangeModels(
  events: PulseEvent[],
  end: number,
  spec: PulseRangeSpec,
): UsagePulseModel[] {
  const start = end - spec.range_ms;
  type Series = { cached: number[]; output: number[]; uncached: number[]; total: number };
  const byModel = new Map<string, Series>();
  for (const e of events) {
    if (e.ts < start || e.ts >= end) continue;
    const idx = Math.floor((e.ts - start) / spec.bucket_ms);
    if (idx < 0 || idx >= spec.buckets) continue;
    let s = byModel.get(e.model);
    if (!s) {
      s = {
        cached: new Array(spec.buckets).fill(0),
        output: new Array(spec.buckets).fill(0),
        uncached: new Array(spec.buckets).fill(0),
        total: 0,
      };
      byModel.set(e.model, s);
    }
    s.cached[idx] += e.cached;
    s.output[idx] += e.output;
    s.uncached[idx] += e.uncached;
    s.total += e.cached + e.output + e.uncached;
  }
  return [...byModel.entries()]
    .filter(([, s]) => s.total > 0)
    .sort((a, b) => b[1].total - a[1].total)
    .map(([model, s]) => ({
      model,
      cached: s.cached,
      output: s.output,
      uncached: s.uncached,
    }));
}

/**
 * Bucket events into the rolling PULSE_BUCKETS × PULSE_BUCKET_MS window ending
 * at the bucket boundary that contains `now`. Only providers/models with at
 * least one token inside the window are emitted. The 1-hour / 8-hour / 24-hour
 * views are attached per provider as `views` when they contain tokens.
 */
export function buildUsagePulse(
  events: PulseEvent[],
  now: number,
  lastActivity: Record<string, number> = {},
): UsagePulse {
  const base = PULSE_RANGES[0];
  const bucket = base.bucket_ms;
  const end = (Math.floor(now / bucket) + 1) * bucket;

  // The provider list covers providers seen before (quiet right now still get
  // an entry so smart-quiet and the black idle sparkline work across >15-minute
  // gaps and daemon restarts) plus every provider with token events.
  const lastByKey = new Map<string, number>();
  const keys = new Set<string>();
  for (const [key, ts] of Object.entries(lastActivity)) {
    if (ts > 0) {
      lastByKey.set(key, ts);
      keys.add(key);
    }
  }
  for (const e of events) {
    if (e.cached + e.output + e.uncached <= 0) continue;
    const key = pulseKeyOf(e);
    keys.add(key);
    const prevLast = lastByKey.get(key) ?? 0;
    if (e.ts > prevLast) lastByKey.set(key, e.ts);
  }

  const providers: UsagePulseProvider[] = [...keys]
    .sort((a, b) => a.localeCompare(b))
    .map((key) => {
      const sep = key.indexOf('\u0000');
      const provider = (sep < 0 ? key : key.slice(0, sep)) as Provider;
      const account = sep < 0 ? undefined : key.slice(sep + 1) || undefined;
      const own = events.filter(
        (e) => pulseKeyOf(e) === key && e.cached + e.output + e.uncached > 0,
      );
      const models = buildRangeModels(own, end, base);
      const views: UsagePulseView[] = [];
      for (const spec of PULSE_RANGES.slice(1)) {
        const viewEnd = (Math.floor(now / spec.bucket_ms) + 1) * spec.bucket_ms;
        const viewModels = buildRangeModels(own, viewEnd, spec);
        if (viewModels.length > 0) {
          views.push({
            range_ms: spec.range_ms,
            bucket_ms: spec.bucket_ms,
            end_ms: viewEnd,
            models: viewModels,
          });
        }
      }
      return {
        provider,
        ...(account ? { account } : {}),
        end_ms: end,
        last_activity_ms: lastByKey.get(key) ?? end,
        models,
        ...(views.length > 0 ? { views } : {}),
      } satisfies UsagePulseProvider;
    });

  return { bucket_ms: bucket, buckets: PULSE_BUCKETS, providers };
}
