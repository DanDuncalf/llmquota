// =============================================================================
// Token-rate pulse collector — 15-second buckets over the last 15 minutes,
// plus 1-hour / 8-hour / 24-hour views on coarser grids
// =============================================================================
// Provider APIs do not expose live per-model token rates, so the header
// sparkline is built from the append-only transcripts the local agent harnesses
// already write (Claude Code, Codex, Kimi Code, Qwen). We must NOT rescan those
// trees every 15s: the Kimi tree alone has 37k files and takes ~6s to walk.
//
// Strategy:
//   * init() walks each source once, remembers every matching file's byte
//     offset, and parses only files modified inside the 15-minute window.
//   * poll() stats the tracked files and reads only appended bytes; a pruned
//     directory walk (dir mtime) discovers brand-new session files.
//   * Events carry the three disjoint stacks the UI draws:
//       cached   = cache-read tokens (replayed context)
//       output   = generated tokens (incl. reasoning where reported)
//       uncached = fresh input tokens + cache writes
//
// Kimi Code's current CLI writes the new format under ~/.kimi/sessions (not the
// legacy ~/.kimi-code layout). Its wire.jsonl has no model field, so the model
// is resolved from the "Using LLM model" line in ~/.kimi/logs/kimi.log next to
// the session directory's birth time.
// =============================================================================

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { attributeProvider } from './local-usage.js';
import type {
  Provider,
  UsagePulse,
  UsagePulseModel,
  UsagePulseProvider,
  UsagePulseView,
} from '../../types/quota.js';
import {
  PULSE_BUCKET_MS,
  PULSE_BUCKETS,
  PULSE_RANGES,
  PULSE_RETENTION_MS,
} from '../../lib/pulse.js';
import type { PulseRangeSpec } from '../../lib/pulse.js';

const HOME = os.homedir();
const MAX_READ_BYTES = 16 * 1024 * 1024;
/** New files only appear in recently-created/modified session directories. */
const DISCOVERY_PRUNE_MS = 6 * 60 * 60 * 1000;
const KIMI_LOG_PATH = path.join(HOME, '.kimi', 'logs', 'kimi.log');

type SourceName = 'claude' | 'codex' | 'kimi' | 'qwen' | 'agy';

interface PulseSourceDef {
  name: SourceName;
  /** Fallback provider when the model name does not identify one. */
  hint: Provider;
  root: string;
  matchName: (name: string) => boolean;
  /**
   * Prune directory subtrees by mtime during discovery. Only safe when a new
   * file updates its *immediate* parent (Kimi: sessions/<wd>/<session>/wire.jsonl).
   * Codex nests `sessions/YYYY/MM/DD/` and creating today's file does not touch
   * the old YYYY/MM parents, so that tree is walked in full (it is tiny).
   */
  pruneDirs?: boolean;
  /**
   * Custom file discovery for transcript trees that are too broad to walk
   * every second (Antigravity's brain/ has thousands of per-step files; only
   * the conversation-level transcript.jsonl files matter).
   */
  listFiles?: (root: string) => string[];
  /**
   * Force the pulse provider instead of model-name attribution. Antigravity
   * serves Gemini/Claude/GPT models out of the linked Google account's pools,
   * so all of its traffic belongs to the `gemini` card even for `claude-*` /
   * `gpt-*` model ids.
   */
  providerOverride?: Provider;
}

/** Antigravity CLI + desktop keep one transcript per conversation under brain/. */
const AGY_BRAIN_APPS = ['antigravity-cli', 'antigravity', 'antigravity-ide'];

function listAgyTranscripts(root: string): string[] {
  const out: string[] = [];
  for (const app of AGY_BRAIN_APPS) {
    const brain = path.join(root, app, 'brain');
    let entries: fs.Dirent[];
    try {
      entries = fs.readdirSync(brain, { withFileTypes: true });
    } catch {
      continue;
    }
    for (const e of entries) {
      if (!e.isDirectory()) continue;
      const file = path.join(brain, e.name, '.system_generated', 'logs', 'transcript.jsonl');
      if (fs.existsSync(file)) out.push(file);
    }
  }
  return out;
}

const SOURCES: PulseSourceDef[] = [
  {
    name: 'claude',
    hint: 'anthropic',
    root: path.join(HOME, '.claude', 'projects'),
    matchName: (n) => n.endsWith('.jsonl'),
  },
  {
    name: 'codex',
    hint: 'openai',
    root: path.join(HOME, '.codex', 'sessions'),
    matchName: (n) => n.endsWith('.jsonl'),
  },
  {
    name: 'kimi',
    hint: 'moonshot',
    root: path.join(HOME, '.kimi', 'sessions'),
    matchName: (n) => n === 'wire.jsonl',
    pruneDirs: true,
  },
  {
    name: 'qwen',
    hint: 'qwen',
    root: path.join(HOME, '.qwen', 'projects'),
    matchName: (n) => n.endsWith('.jsonl'),
  },
  {
    name: 'agy',
    hint: 'gemini',
    root: path.join(HOME, '.gemini'),
    matchName: (n) => n === 'transcript.jsonl',
    listFiles: listAgyTranscripts,
    providerOverride: 'gemini',
  },
];

/** One token record with its three disjoint stacks. */
export interface PulseEvent {
  ts: number;
  provider: Provider;
  model: string;
  cached: number;
  output: number;
  uncached: number;
}

interface InternalPulseEvent extends PulseEvent {
  /** Owning transcript; used to drop duplicates if a file is truncated. */
  file: string;
}

interface ParseState {
  /** Last model seen in this file — Codex puts the model on other records. */
  model: string;
}

const num = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? v : 0);
const str = (v: unknown): string | undefined => (typeof v === 'string' && v ? v : undefined);
const obj = (v: unknown): Record<string, unknown> | undefined =>
  v && typeof v === 'object' ? (v as Record<string, unknown>) : undefined;

function readRange(file: string, start: number, end: number): Buffer {
  const length = Math.max(0, end - start);
  const buf = Buffer.alloc(length);
  if (length === 0) return buf;
  const fd = fs.openSync(file, 'r');
  try {
    let offset = 0;
    while (offset < length) {
      const n = fs.readSync(fd, buf, offset, length - offset, start + offset);
      if (n <= 0) break;
      offset += n;
    }
    return offset === length ? buf : buf.subarray(0, offset);
  } finally {
    fs.closeSync(fd);
  }
}

export interface RawTokenRecord {
  ts: number;
  cached: number;
  output: number;
  uncached: number;
}

function parseClaudeRecord(o: Record<string, unknown>): RawTokenRecord | null {
  if (o.type !== 'assistant') return null;
  const msg = obj(o.message);
  const usage = obj(msg?.usage);
  if (!msg || !usage) return null;
  const ts = Date.parse(str(o.timestamp) ?? '');
  if (Number.isNaN(ts)) return null;
  return {
    ts,
    cached: num(usage.cache_read_input_tokens),
    output: num(usage.output_tokens),
    // Claude reports non-cached input separately from cache reads/creation.
    uncached: num(usage.input_tokens) + num(usage.cache_creation_input_tokens),
  };
}

function parseCodexRecord(o: Record<string, unknown>): RawTokenRecord | null {
  if (o.type !== 'event_msg') return null;
  const payload = obj(o.payload);
  if (!payload || payload.type !== 'token_count') return null;
  const info = obj(payload.info);
  const last = obj(info?.last_token_usage);
  if (!last) return null;
  const ts = Date.parse(str(o.timestamp) ?? '');
  if (Number.isNaN(ts)) return null;
  const cached = num(last.cached_input_tokens);
  const input = num(last.input_tokens);
  return {
    ts,
    cached,
    output: num(last.output_tokens) + num(last.reasoning_output_tokens),
    // Codex's input_tokens INCLUDES cached_input_tokens (total_token_usage
    // confirms it), so subtract to keep the stacks disjoint.
    uncached: Math.max(0, input - cached) + num(last.cache_write_input_tokens),
  };
}

function parseKimiRecord(o: Record<string, unknown>): RawTokenRecord | null {
  const msg = obj(o.message);
  if (!msg || msg.type !== 'StatusUpdate') return null;
  const payload = obj(msg.payload);
  const usage = obj(payload?.token_usage);
  if (!usage) return null;
  const rawTs =
    typeof o.timestamp === 'number' ? o.timestamp : Date.parse(str(o.timestamp) ?? '');
  if (!Number.isFinite(rawTs)) return null;
  // New Kimi wire timestamps are epoch seconds with a fractional part.
  const ts = rawTs < 1e11 ? rawTs * 1000 : rawTs;
  return {
    ts,
    cached: num(usage.input_cache_read),
    output: num(usage.output),
    uncached: num(usage.input_other) + num(usage.input_cache_creation),
  };
}

function parseQwenRecord(o: Record<string, unknown>): RawTokenRecord | null {
  if (o.type !== 'assistant') return null;
  const um = obj(o.usageMetadata);
  if (!um) return null;
  const ts = Date.parse(str(o.timestamp) ?? '');
  if (Number.isNaN(ts)) return null;
  const cached = num(um.cachedContentTokenCount);
  return {
    ts,
    cached,
    output: num(um.candidatesTokenCount) + num(um.thoughtsTokenCount),
    uncached: Math.max(0, num(um.promptTokenCount) - cached),
  };
}

/** Antigravity conversation transcript (PLANNER_RESPONSE records carry usage). */
export function parseAgyRecord(o: Record<string, unknown>): RawTokenRecord | null {
  if (o.type !== 'PLANNER_RESPONSE') return null;
  const ts = Date.parse(str(o.created_at) ?? '');
  if (Number.isNaN(ts)) return null;
  const input = num(o.input_tokens);
  const cached = num(o.cache_read_tokens);
  const output = num(o.output_tokens);
  if (input + cached + output <= 0) return null;
  // The CLI reports fresh input separately from cache reads, so the three
  // stacks stay disjoint without subtraction.
  return { ts, cached, output, uncached: input };
}

// -----------------------------------------------------------------------------
// Snapshot — pure helper (unit-testable)
// -----------------------------------------------------------------------------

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
  const lastByProvider = new Map<string, number>();
  const providerIds = new Set<string>();
  for (const [provider, ts] of Object.entries(lastActivity)) {
    if (ts > 0) {
      lastByProvider.set(provider, ts);
      providerIds.add(provider);
    }
  }
  for (const e of events) {
    if (e.cached + e.output + e.uncached <= 0) continue;
    providerIds.add(e.provider);
    const prevLast = lastByProvider.get(e.provider) ?? 0;
    if (e.ts > prevLast) lastByProvider.set(e.provider, e.ts);
  }

  const providers: UsagePulseProvider[] = [...providerIds]
    .sort((a, b) => a.localeCompare(b))
    .map((provider) => {
      const own = events.filter(
        (e) => e.provider === provider && e.cached + e.output + e.uncached > 0,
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
        end_ms: end,
        last_activity_ms: lastByProvider.get(provider) ?? end,
        models,
        ...(views.length > 0 ? { views } : {}),
      } satisfies UsagePulseProvider;
    });

  return { bucket_ms: bucket, buckets: PULSE_BUCKETS, providers };
}

// -----------------------------------------------------------------------------
// Incremental tracker
// -----------------------------------------------------------------------------

interface KimiModelInfo {
  model: string;
  hint: Provider;
}

export class PulseTracker {
  /** Byte offset of the next unread line for every tracked transcript. */
  private offsets = new Map<string, number>();
  private fileSources = new Map<string, PulseSourceDef>();
  private fileState = new Map<string, ParseState>();
  private events: InternalPulseEvent[] = [];
  private initialized = false;
  private kimiModels = new Map<string, KimiModelInfo>();
  private kimiLogLines: Array<{ t: number; hint: Provider; model: string }> | null = null;
  private kimiLogMtime = -1;
  /** Latest token event per provider; survives long quiet periods in memory. */
  private lastSeen = new Map<string, number>();

  constructor(seed?: Array<{ provider: string; last_activity_ms?: number }>) {
    for (const p of seed ?? []) {
      if (p.last_activity_ms && p.last_activity_ms > 0) this.lastSeen.set(p.provider, p.last_activity_ms);
    }
  }

  async poll(): Promise<void> {
    const now = Date.now();
    const cutoff = now - PULSE_RETENTION_MS;
    if (!this.initialized) {
      this.init(now, cutoff);
      this.initialized = true;
      return;
    }

    for (const source of SOURCES) this.discover(source, now - DISCOVERY_PRUNE_MS);

    for (const [file, prev] of [...this.offsets]) {
      const source = this.fileSources.get(file);
      if (!source) continue;
      let st: fs.Stats;
      try {
        st = fs.statSync(file);
      } catch {
        this.offsets.delete(file);
        this.fileSources.delete(file);
        this.fileState.delete(file);
        this.events = this.events.filter((e) => e.file !== file);
        continue;
      }
      if (st.size === prev) continue;

      if (st.size < prev) {
        // Truncated/rewritten (unusual for append-only logs): re-read from the
        // top and drop the old events so the window does not double count.
        this.events = this.events.filter((e) => e.file !== file);
        this.readAppend(file, source, 0, st.size, false, cutoff, now);
        continue;
      }

      let start = prev;
      if (st.size - start > MAX_READ_BYTES) {
        // Huge jump — parse the tail and accept skipping the middle.
        start = st.size - MAX_READ_BYTES;
      }
      this.readAppend(file, source, start, st.size, start > prev, cutoff, now);
    }

    this.events = this.events.filter((e) => e.ts >= cutoff);
  }

  snapshot(now = Date.now()): UsagePulse {
    return buildUsagePulse(this.events, now, Object.fromEntries(this.lastSeen));
  }

  /** Full walk once: remember offsets; parse only files active in the window. */
  private init(now: number, cutoff: number): void {
    for (const source of SOURCES) {
      if (!fs.existsSync(source.root)) continue;
      const files: string[] = source.listFiles
        ? source.listFiles(source.root)
        : [];
      if (!source.listFiles) this.walkAll(source, source.root, files);
      for (const file of files) {
        let st: fs.Stats;
        try {
          st = fs.statSync(file);
        } catch {
          continue;
        }
        this.fileSources.set(file, source);
        if (st.size > 0 && st.mtimeMs >= cutoff) {
          const start = Math.max(0, st.size - MAX_READ_BYTES);
          this.readAppend(file, source, start, st.size, start > 0, cutoff, now);
        } else {
          this.offsets.set(file, st.size);
        }
      }
    }
  }

  private walkAll(source: PulseSourceDef, dir: string, out: string[]): void {
    let entries: fs.Dirent[];
    try {
      entries = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const e of entries) {
      const p = path.join(dir, e.name);
      if (e.isDirectory()) this.walkAll(source, p, out);
      else if (e.isFile() && source.matchName(e.name)) out.push(p);
    }
  }

  /**
   * New session files only show up in directories created/modified recently
   * (a new file updates its parent dir's mtime), so prune old subtrees for the
   * huge Kimi tree. Small trees (Codex/Claude/Qwen) are walked in full so nested
   * date directories (Codex `YYYY/MM/DD`) cannot hide new sessions.
   */
  private discover(source: PulseSourceDef, dirCutoff: number): void {
    if (source.listFiles) {
      for (const file of source.listFiles(source.root)) {
        if (this.offsets.has(file)) continue;
        this.offsets.set(file, 0);
        this.fileSources.set(file, source);
      }
      return;
    }
    const stack = [source.root];
    while (stack.length > 0) {
      const dir = stack.pop() as string;
      if (source.pruneDirs && dir !== source.root) {
        let st: fs.Stats;
        try {
          st = fs.statSync(dir);
        } catch {
          continue;
        }
        if (st.mtimeMs < dirCutoff) continue;
      }
      let entries: fs.Dirent[];
      try {
        entries = fs.readdirSync(dir, { withFileTypes: true });
      } catch {
        continue;
      }
      for (const e of entries) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) {
          stack.push(p);
        } else if (e.isFile() && source.matchName(e.name) && !this.offsets.has(p)) {
          this.offsets.set(p, 0);
          this.fileSources.set(p, source);
        }
      }
    }
  }

  /**
   * Read bytes [start, end) of `file` and ingest complete lines. Updates the
   * stored offset to just past the last complete line (a torn trailing line is
   * picked up next tick once the writer finishes it).
   */
  private readAppend(
    file: string,
    source: PulseSourceDef,
    start: number,
    end: number,
    skipPartialFirstLine: boolean,
    cutoff: number,
    now: number,
  ): void {
    let buf: Buffer;
    try {
      buf = readRange(file, start, end);
    } catch {
      return;
    }
    if (buf.length === 0) {
      this.offsets.set(file, start);
      return;
    }

    let from = 0;
    if (skipPartialFirstLine) {
      const nl = buf.indexOf(0x0a);
      if (nl < 0) {
        this.offsets.set(file, start);
        return;
      }
      from = nl + 1;
    }
    const lastNl = buf.lastIndexOf(0x0a);
    if (lastNl < from) {
      this.offsets.set(file, start);
      return;
    }

    const text = buf.toString('utf8', from, lastNl + 1);
    const lines = text.split('\n');
    if (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();

    const state = this.fileState.get(file) ?? { model: '' };
    for (const line of lines) {
      if (!line) continue;
      let o: Record<string, unknown>;
      try {
        o = JSON.parse(line) as Record<string, unknown>;
      } catch {
        continue;
      }
      this.ingestLine(file, source, o, state, cutoff, now);
    }
    this.fileState.set(file, state);
    this.offsets.set(file, start + lastNl + 1);
  }

  private ingestLine(
    file: string,
    source: PulseSourceDef,
    o: Record<string, unknown>,
    state: ParseState,
    cutoff: number,
    now: number,
  ): void {
    // Track the model context for sources whose token records omit it.
    const maybeModel =
      str(o.model) ??
      str(obj(o.payload)?.model) ??
      str(obj(obj(o.payload)?.info)?.model) ??
      str(obj(o.message)?.model);
    if (maybeModel) state.model = maybeModel;

    let raw: RawTokenRecord | null = null;
    let model = '';
    let hint = source.hint;

    switch (source.name) {
      case 'claude': {
        raw = parseClaudeRecord(o);
        if (raw) model = str(obj(o.message)?.model) ?? state.model;
        break;
      }
      case 'codex': {
        raw = parseCodexRecord(o);
        if (raw) model = state.model || source.name;
        break;
      }
      case 'kimi': {
        raw = parseKimiRecord(o);
        if (raw) {
          const info = this.resolveKimiModel(file);
          model = info.model;
          hint = info.hint;
        }
        break;
      }
      case 'qwen': {
        raw = parseQwenRecord(o);
        if (raw) model = str(o.model) ?? state.model;
        break;
      }
      case 'agy': {
        raw = parseAgyRecord(o);
        if (raw) model = str(o.model) ?? (state.model || 'gemini');
        break;
      }
    }
    if (!raw) return;
    if (raw.ts < cutoff || raw.ts > now + PULSE_BUCKET_MS) return;
    if (raw.cached + raw.output + raw.uncached <= 0) return;
    if (!model || model === '<synthetic>' || model === 'synthetic') return;

    const provider = source.providerOverride ?? attributeProvider(model, hint);
    const prevSeen = this.lastSeen.get(provider) ?? 0;
    if (raw.ts > prevSeen) this.lastSeen.set(provider, raw.ts);
    this.events.push({
      ts: raw.ts,
      provider,
      model,
      cached: raw.cached,
      output: raw.output,
      uncached: raw.uncached,
      file,
    });
  }

  /**
   * Kimi wire.jsonl omits the model id. The CLI logs
   * "Using LLM model: provider='…' model='…'" at startup; match it to the
   * session directory's birth time (within a small tolerance).
   */
  private resolveKimiModel(file: string): KimiModelInfo {
    // Subagent sessions live under <session>/subagents/<id>/wire.jsonl and have
    // no startup line of their own; resolve them against the parent session
    // directory so they inherit its model instead of falling back to Kimi.
    let dir = path.dirname(file);
    if (path.basename(path.dirname(dir)) === 'subagents') {
      dir = path.dirname(path.dirname(dir));
    }
    const cached = this.kimiModels.get(dir);
    if (cached) return cached;

    let birth = 0;
    try {
      birth = fs.statSync(dir).birthtimeMs || fs.statSync(file).birthtimeMs;
    } catch {
      /* fall through to fallback */
    }

    let best: { dt: number; info: KimiModelInfo } | null = null;
    if (birth > 0) {
      for (const line of this.loadKimiLog()) {
        const dt = Math.abs(line.t - birth);
        if (dt > 5 * 60 * 1000) continue;
        if (!best || dt < best.dt) {
          best = { dt, info: { model: line.model, hint: line.hint } };
        }
      }
    }

    const info = best?.info ?? { model: 'kimi', hint: 'moonshot' };
    // Only cache a real log match; a fallback may be resolved once the log
    // file finishes flushing the startup line.
    if (best) this.kimiModels.set(dir, info);
    return info;
  }

  private loadKimiLog(): Array<{ t: number; hint: Provider; model: string }> {
    let mtime = -1;
    try {
      mtime = fs.statSync(KIMI_LOG_PATH).mtimeMs;
    } catch {
      this.kimiLogLines = [];
      return this.kimiLogLines;
    }
    if (this.kimiLogLines && mtime === this.kimiLogMtime) return this.kimiLogLines;

    const out: Array<{ t: number; hint: Provider; model: string }> = [];
    try {
      const st = fs.statSync(KIMI_LOG_PATH);
      const start = Math.max(0, st.size - 2 * 1024 * 1024);
      let text = readRange(KIMI_LOG_PATH, start, st.size).toString('utf8');
      if (start > 0) {
        const nl = text.indexOf('\n');
        if (nl >= 0) text = text.slice(nl + 1);
      }
      const re =
        /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2}):(\d{2})\.(\d{3}).*Using LLM model: provider='([^']+)' model='([^']+)'/;
      for (const line of text.split('\n')) {
        const m = re.exec(line);
        if (!m) continue;
        const t = new Date(
          Number(m[1]),
          Number(m[2]) - 1,
          Number(m[3]),
          Number(m[4]),
          Number(m[5]),
          Number(m[6]),
          Number(m[7]),
        ).getTime();
        if (Number.isFinite(t)) out.push({ t, hint: m[8], model: m[9] });
      }
      out.sort((a, b) => a.t - b.t);
    } catch {
      /* keep empty */
    }
    this.kimiLogLines = out;
    this.kimiLogMtime = mtime;
    return out;
  }
}
