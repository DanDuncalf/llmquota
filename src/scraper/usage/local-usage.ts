// =============================================================================
// Local token-usage scanner — the single reader for agent CLI transcripts
// =============================================================================
// Provider APIs mostly do NOT expose per-model token counts — the CLI agents
// on this machine write them to disk. ONE incremental tracker reads those
// append-only logs and feeds BOTH consumers:
//
//   * the 1h / 5h / 24h usage tables   (usageEvents() + rollup())
//   * the header token-rate pulse      (snapshot() → buildUsagePulse() in pulse.ts)
//
// Sources (all optional — a missing dir is simply skipped):
//
//   Claude Code  ~/.claude/projects/**/*.jsonl
//                message.model + message.usage.{input_tokens, output_tokens,
//                cache_read_input_tokens, cache_creation_input_tokens}
//
//   Codex CLI    ~/.codex/sessions/**/*.jsonl
//                event_msg / token_count → info.last_token_usage
//                {input_tokens, output_tokens, reasoning_output_tokens,
//                 cached_input_tokens, cache_write_input_tokens}
//                (model comes from the surrounding turn_context events)
//
//   Kimi Code    ~/.kimi/sessions/**/wire.jsonl   (current CLI)
//                message.type="StatusUpdate" → payload.token_usage
//                {input_other, output, input_cache_read, input_cache_creation}
//                (model comes from ~/.kimi/logs/kimi.log, see resolveKimiModel)
//                ~/.kimi-code/sessions/**/wire.jsonl  (legacy CLI, still active)
//                {type:"usage.record", model, usage:{inputOther, output,
//                 inputCacheRead, inputCacheCreation}, time: epoch-ms}
//
//   Qwen CLI     ~/.qwen/projects/**/chats/*.jsonl
//                {type:"assistant", model, usageMetadata:{promptTokenCount,
//                 candidatesTokenCount, thoughtsTokenCount,
//                 cachedContentTokenCount}}
//
//   Antigravity  ~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/
//                transcript.jsonl   (PLANNER_RESPONSE records carry usage)
//
// Design notes:
//   * INCREMENTAL READS ARE THE CONTRACT. Each transcript is read once per byte
//     range: poll() stats tracked files and reads ONLY bytes appended since the
//     stored offset. A file rewritten from the top is re-read once (its old
//     events are dropped). New files are found by a directory walk (pruned for
//     the huge Kimi tree), so a quiet tick reads no file bytes at all. Never
//     add a full-file rescan to the tick path: the Kimi session tree (~37k
//     files) takes seconds to walk, and the quota tick and pulse scheduler
//     share this one tracker. The only full read is the baseline walk on the
//     first poll of a process (daemon start / `--once`); after that only new
//     bytes are consumed.
//   * Events are kept for the longer of USAGE_LOOKBACK_HOURS (26h, the usage
//     table window is 24h) and the pulse retention (24h + one bucket), so both
//     consumers are derived from the same in-memory store.
//   * Token counts are stored as four disjoint buckets — fresh input, output,
//     cache read, cache write — so the usage tables keep cache writes separate
//     while the pulse stacks them as cached / output / uncached (= input +
//     cacheWrite).
//   * Records are attributed to a provider by model NAME first (so a MiniMax
//     model used through the Qwen CLI lands under MiniMax), falling back to the
//     source's own provider.
// =============================================================================

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { modelKey, type Provider, type TokenTally, type UsagePulse } from '../../types/quota.js';
import { buildUsagePulse, type PulseEvent } from './pulse.js';
import { PULSE_BUCKET_MS, PULSE_RETENTION_MS, pulseKeyOf } from '../../lib/pulse.js';

const HOME = os.homedir();

const LOOKBACK_HOURS = Number(process.env.USAGE_LOOKBACK_HOURS ?? 26);
const MAX_READ_BYTES = Number(process.env.USAGE_MAX_FILE_BYTES ?? 16 * 1024 * 1024);
/** New files only appear in recently-created/modified session directories. */
const DISCOVERY_PRUNE_MS = 6 * 60 * 60 * 1000;
const KIMI_LOG_PATH = path.join(HOME, '.kimi', 'logs', 'kimi.log');

export interface UsageEvent {
  ts: number; // epoch ms
  model: string;
  provider: Provider;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  /** Google account for Antigravity events when resolved from CLI logs. */
  account?: string;
}

// -----------------------------------------------------------------------------
// Provider attribution
// -----------------------------------------------------------------------------
export function attributeProvider(model: string, hint: Provider): Provider {
  const m = model.toLowerCase();
  if (m.startsWith('claude')) return 'anthropic';
  if (/^(gpt|o[1-4]|codex)/.test(m) || m.includes('codex')) return 'openai';
  if (m.startsWith('kimi') || m.includes('moonshot')) return 'moonshot';
  if (m.startsWith('minimax') || m.startsWith('abab') || /^m2[.\-]/.test(m)) return 'minimax';
  if (m.startsWith('deepseek')) return 'deepseek';
  if (m.startsWith('qwen')) return 'qwen';
  // DeepInfra model ids are "org/model" — checked last so family prefixes win.
  if (m.includes('/')) {
    const tail = modelKey(m);
    if (tail.startsWith('kimi') || tail.includes('moonshot')) return 'moonshot';
    if (tail.startsWith('qwen')) return 'qwen';
    if (tail.startsWith('deepseek')) return 'deepseek';
    if (tail.startsWith('minimax')) return 'minimax';
    return 'deepinfra';
  }
  return hint;
}

// -----------------------------------------------------------------------------
// Per-source record parsers
// -----------------------------------------------------------------------------
// Each parser returns the four disjoint token kinds (fresh input, output,
// cache read, cache write) plus the record's own model id when the format has
// one. The tracker fills the model from the surrounding context otherwise.
export interface RawTokenRecord {
  ts: number;
  /** Fresh (uncached) input tokens — disjoint from cacheRead. */
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  /** Model id carried on the record itself, when the format has one. */
  model?: string;
  /** Claude API message id — repeated with identical usage on each content-block line. */
  id?: string;
}

const num = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? v : 0);
const str = (v: unknown): string | undefined => (typeof v === 'string' && v ? v : undefined);
const obj = (v: unknown): Record<string, unknown> | undefined =>
  v && typeof v === 'object' ? (v as Record<string, unknown>) : undefined;

/** Claude Code transcripts. */
const AGY_LOG_LINE_RE = /^[IWEF](\d{2})(\d{2})\s+(\d{2}):(\d{2}):(\d{2})\.(\d+)/;
const AGY_LOG_AUTH_RE = /applyAuthResult: email=([^,\s]+)/;
const AGY_LOG_CONV_RE =
  /(?:Created conversation|Streaming conversation|Starting conversation update stream for)\s+([0-9a-f-]{36})\b/i;

/**
 * Antigravity transcripts do not record which Google account ran them, but the
 * per-process CLI logs (`antigravity-cli/log/cli-YYYYMMDD_HHMMSS.log`) record both
 * the authenticated email and the conversation UUIDs that process streamed.
 * Keeps each conversation's earliest timestamp; merges into `into`.
 */
export function collectAgyConversationAccounts(
  text: string,
  year: number,
  into: Map<string, { email: string; ts: number }>,
): Map<string, { email: string; ts: number }> {
  let email: string | null = null;
  for (const line of text.split('\n')) {
    const m = AGY_LOG_LINE_RE.exec(line);
    if (!m) continue;
    const frac = m[6].padEnd(3, '0').slice(0, 3);
    const ts = new Date(year, Number(m[1]) - 1, Number(m[2]), Number(m[3]), Number(m[4]), Number(m[5]), Number(frac)).getTime();
    if (!Number.isFinite(ts)) continue;
    const auth = AGY_LOG_AUTH_RE.exec(line);
    if (auth) {
      email = auth[1].toLowerCase();
      continue;
    }
    if (!email) continue;
    const cm = AGY_LOG_CONV_RE.exec(line);
    if (!cm) continue;
    const id = cm[1].toLowerCase();
    const prev = into.get(id);
    if (!prev || ts < prev.ts) into.set(id, { email, ts });
  }
  return into;
}

export function parseClaudeRecord(o: Record<string, unknown>): RawTokenRecord | null {
  if (o.type !== 'assistant') return null;
  const msg = obj(o.message);
  const usage = obj(msg?.usage);
  if (!msg || !usage) return null;
  const ts = Date.parse(str(o.timestamp) ?? '');
  if (Number.isNaN(ts)) return null;
  return {
    ts,
    // Claude reports non-cached input separately from cache reads/creation.
    input: num(usage.input_tokens),
    output: num(usage.output_tokens),
    cacheRead: num(usage.cache_read_input_tokens),
    cacheWrite: num(usage.cache_creation_input_tokens),
    id: str(msg.id),
  };
}

/** Codex rollout files: token_count events carry per-turn deltas. */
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
  // Codex's input_tokens INCLUDES cached_input_tokens (total_token_usage
  // confirms it), so subtract to keep the kinds disjoint.
  return {
    ts,
    input: Math.max(0, num(last.input_tokens) - cached),
    output: num(last.output_tokens) + num(last.reasoning_output_tokens),
    cacheRead: cached,
    cacheWrite: num(last.cache_write_input_tokens),
  };
}

/** Kimi Code wire.jsonl — both the current StatusUpdate and legacy usage.record. */
function parseKimiRecord(o: Record<string, unknown>): RawTokenRecord | null {
  // Legacy ~/.kimi-code format.
  if (o.type === 'usage.record') {
    const usage = obj(o.usage);
    const ts = num(o.time);
    if (!usage || !ts) return null;
    const model = str(o.model);
    return {
      ts,
      input: num(usage.inputOther),
      output: num(usage.output),
      cacheRead: num(usage.inputCacheRead),
      cacheWrite: num(usage.inputCacheCreation),
      ...(model ? { model } : {}),
    };
  }
  // Current ~/.kimi format.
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
    input: num(usage.input_other),
    output: num(usage.output),
    cacheRead: num(usage.input_cache_read),
    cacheWrite: num(usage.input_cache_creation),
  };
}

/** Qwen CLI chat transcripts. */
function parseQwenRecord(o: Record<string, unknown>): RawTokenRecord | null {
  if (o.type !== 'assistant') return null;
  const um = obj(o.usageMetadata);
  if (!um) return null;
  const ts = Date.parse(str(o.timestamp) ?? '');
  if (Number.isNaN(ts)) return null;
  const cached = num(um.cachedContentTokenCount);
  // promptTokenCount INCLUDES the cached part.
  return {
    ts,
    input: Math.max(0, num(um.promptTokenCount) - cached),
    output: num(um.candidatesTokenCount) + num(um.thoughtsTokenCount),
    cacheRead: cached,
    cacheWrite: 0,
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
  // The CLI reports fresh input separately from cache reads, so the kinds stay
  // disjoint without subtraction.
  return { ts, input, output, cacheRead: cached, cacheWrite: 0 };
}

// -----------------------------------------------------------------------------
// Source definitions
// -----------------------------------------------------------------------------
type SourceName = 'claude' | 'codex' | 'kimi' | 'qwen' | 'agy';

interface Source {
  name: SourceName;
  /** Human-readable label, joined into the usage-source string in build.ts. */
  label: string;
  /** Fallback provider when the model name does not identify one. */
  hint: Provider;
  /** Directories scanned for this source (order matters only for diagnostics). */
  roots: string[];
  matchName: (name: string) => boolean;
  parse: (o: Record<string, unknown>) => RawTokenRecord | null;
  /**
   * Prune directory subtrees by mtime during discovery. Only safe when a new
   * file updates a recently-touched directory (Kimi). Codex nests
   * `sessions/YYYY/MM/DD/` and creating today's file does not touch the old
   * YYYY/MM parents, so that tree is walked in full (it is tiny).
   */
  pruneDirs?: boolean;
  /**
   * Custom file discovery for transcript trees that are too broad to walk
   * every second (Antigravity's brain/ has thousands of per-step files; only
   * the conversation-level transcript.jsonl files matter).
   */
  listFiles?: (root: string) => string[];
  /**
   * Force the provider instead of model-name attribution. Antigravity serves
   * Gemini/Claude/GPT models out of the linked Google account's pools, so all
   * of its traffic belongs to the `gemini` card even for `claude-*` /
   * `gpt-*` model ids.
   */
  providerOverride?: Provider;
  /** Last-resort model id when neither the record nor its context names one. */
  fallbackModel?: string;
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

const SOURCES: Source[] = [
  {
    name: 'claude',
    label: 'Claude Code',
    hint: 'anthropic',
    roots: [path.join(HOME, '.claude', 'projects')],
    matchName: (n) => n.endsWith('.jsonl'),
    parse: parseClaudeRecord,
  },
  {
    name: 'codex',
    label: 'Codex',
    hint: 'openai',
    roots: [path.join(HOME, '.codex', 'sessions')],
    matchName: (n) => n.endsWith('.jsonl'),
    parse: parseCodexRecord,
    fallbackModel: 'codex',
  },
  {
    name: 'kimi',
    label: 'Kimi Code',
    hint: 'moonshot',
    // The current CLI writes ~/.kimi/sessions (StatusUpdate format); the
    // legacy ~/.kimi-code tree is still active on this machine (usage.record).
    roots: [path.join(HOME, '.kimi', 'sessions'), path.join(HOME, '.kimi-code', 'sessions')],
    matchName: (n) => n === 'wire.jsonl',
    parse: parseKimiRecord,
    pruneDirs: true,
  },
  {
    name: 'qwen',
    label: 'Qwen',
    hint: 'qwen',
    roots: [path.join(HOME, '.qwen', 'projects')],
    matchName: (n) => n.endsWith('.jsonl'),
    parse: parseQwenRecord,
  },
  {
    name: 'agy',
    label: 'Antigravity',
    hint: 'gemini',
    roots: [path.join(HOME, '.gemini')],
    matchName: (n) => n === 'transcript.jsonl',
    parse: parseAgyRecord,
    listFiles: listAgyTranscripts,
    providerOverride: 'gemini',
    fallbackModel: 'gemini',
  },
];

/** Comma-joined human labels of every log source, for the usage-source string. */
export const LOG_SOURCE_LABEL = SOURCES.map((s) => s.label).join(', ');

// -----------------------------------------------------------------------------
// Incremental tracker — the one reader both consumers share
// -----------------------------------------------------------------------------
interface TrackedEvent extends UsageEvent {
  /** Owning transcript; used to drop duplicates if a file is truncated. */
  file: string;
  /** Claude message.id for cross-line dedupe (absent for other sources). */
  msgId?: string;
  /** Google account for Antigravity transcripts when resolved from CLI logs. */
  account?: string;
}

interface ParseState {
  /** Last model seen in this file — Codex puts the model on other records. */
  model: string;
}

interface KimiModelInfo {
  model: string;
  hint: Provider;
}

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

export class UsageTracker {
  /** Byte offset of the next unread line for every tracked transcript. */
  private offsets = new Map<string, number>();
  private fileSources = new Map<string, Source>();
  private fileState = new Map<string, ParseState>();
  private events: TrackedEvent[] = [];
  private seenMsgIds = new Set<string>();
  private initialized = false;
  private sourcesScanned = new Set<string>();
  private sourcesMissing = new Set<string>();
  private sourceLatest: Record<string, number> = {};
  private sourceFiles: Record<string, number> = {};
  private kimiModels = new Map<string, KimiModelInfo>();
  private kimiLogLines: Array<{ t: number; hint: Provider; model: string }> | null = null;
  private kimiLogMtime = -1;
  /** Latest token event per pulse key (provider or provider+account); survives quiet periods. */
  private lastSeen = new Map<string, number>();
  private agyConvAccounts: Map<string, string> | null = null;
  private agyConvAccountsAt = 0;

  constructor(seed?: Array<{ provider: string; account?: string; last_activity_ms?: number }>) {
    for (const p of seed ?? []) {
      if (p.last_activity_ms && p.last_activity_ms > 0) {
        this.lastSeen.set(pulseKeyOf(p), p.last_activity_ms);
      }
    }
  }

  /**
   * Ingest whatever was appended since the last poll. Entirely synchronous, so
   * the quota tick and the pulse scheduler can call it without racing each
   * other. The first call walks the source trees once (offsets + baseline
   * parse); every later call only reads new bytes from tracked files and
   * discovers new files in recently-touched directories.
   */
  poll(): void {
    const now = Date.now();
    const cutoff = now - Math.max(LOOKBACK_HOURS * 3600 * 1000, PULSE_RETENTION_MS);
    if (!this.initialized) {
      this.init(now, cutoff);
      this.initialized = true;
      return;
    }

    for (const source of SOURCES) {
      for (const root of source.roots) this.discover(source, root, now - DISCOVERY_PRUNE_MS);
    }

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
        this.filterEvents((e) => e.file !== file);
        this.sourceFiles[source.name] = Math.max(0, (this.sourceFiles[source.name] ?? 1) - 1);
        continue;
      }
      const latest = this.sourceLatest[source.name] ?? 0;
      if (st.mtimeMs > latest) this.sourceLatest[source.name] = st.mtimeMs;
      if (st.size === prev) continue;

      if (st.size < prev) {
        // Truncated/rewritten (unusual for append-only logs): re-read from the
        // top and drop the old events so the window does not double count.
        this.filterEvents((e) => e.file !== file);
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

    this.filterEvents((e) => e.ts >= cutoff);
  }

  private filterEvents(keep: (e: TrackedEvent) => boolean): void {
    const next = this.events.filter(keep);
    if (next.length === this.events.length) return;
    this.events = next;
    this.seenMsgIds = new Set(next.map((e) => e.msgId).filter((id): id is string => Boolean(id)));
  }

  /** Header token-pulse snapshot over the retained events. */
  snapshot(now = Date.now()): UsagePulse {
    const events: PulseEvent[] = this.events.map((e) => ({
      ts: e.ts,
      provider: e.provider,
      ...(e.account ? { account: e.account } : {}),
      model: e.model,
      cached: e.cacheRead,
      output: e.output,
      uncached: e.input + e.cacheWrite,
    }));
    return buildUsagePulse(events, now, Object.fromEntries(this.lastSeen));
  }

  /** Retained events inside the 24h usage-table window. */
  usageEvents(now = Date.now()): UsageEvent[] {
    const cutoff = now - 24 * 3600 * 1000;
    return this.events
      .filter((e) => e.ts >= cutoff)
      .map(({ ts, provider, model, input, output, cacheRead, cacheWrite, account }) => ({
        ts,
        provider,
        model,
        input,
        output,
        cacheRead,
        cacheWrite,
        ...(account ? { account } : {}),
      }));
  }

  /** Usage-table input: rolling-window events plus per-source diagnostics. */
  localUsage(now = Date.now()): LocalUsageResult {
    return {
      events: this.usageEvents(now),
      sourcesScanned: [...this.sourcesScanned],
      sourcesMissing: [...this.sourcesMissing],
      sourceLatest: { ...this.sourceLatest },
      sourceFiles: { ...this.sourceFiles },
    };
  }

  /** Full walk once: remember offsets; parse only files active in the window. */
  private init(now: number, cutoff: number): void {
    for (const source of SOURCES) {
      let scanned = false;
      let latest = this.sourceLatest[source.name] ?? 0;
      let total = this.sourceFiles[source.name] ?? 0;
      for (const root of source.roots) {
        if (!fs.existsSync(root)) continue;
        scanned = true;
        const files: string[] = source.listFiles ? source.listFiles(root) : [];
        if (!source.listFiles) this.walkAll(source, root, files);
        for (const file of files) {
          let st: fs.Stats;
          try {
            st = fs.statSync(file);
          } catch {
            continue;
          }
          total += 1;
          if (st.mtimeMs > latest) latest = st.mtimeMs;
          if (this.offsets.has(file)) continue;
          this.fileSources.set(file, source);
          if (st.size > 0 && st.mtimeMs >= cutoff) {
            const start = Math.max(0, st.size - MAX_READ_BYTES);
            this.readAppend(file, source, start, st.size, start > 0, cutoff, now);
          } else {
            this.offsets.set(file, st.size);
          }
        }
      }
      this.sourceLatest[source.name] = latest;
      this.sourceFiles[source.name] = total;
      if (scanned) this.sourcesScanned.add(source.name);
      else this.sourcesMissing.add(source.name);
    }
  }

  private walkAll(source: Source, dir: string, out: string[]): void {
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
   * Discover files that appeared since the last poll. The empty-check turns a
   * source whose root appears while the daemon runs from missing to scanned.
   */
  private discover(source: Source, root: string, dirCutoff: number): void {
    if (source.listFiles) {
      if (!fs.existsSync(root)) return;
      this.markScanned(source);
      for (const file of source.listFiles(root)) this.trackNewFile(file, source);
      return;
    }
    const stack = [root];
    let sawRoot = false;
    while (stack.length > 0) {
      const dir = stack.pop() as string;
      if (source.pruneDirs && dir !== root) {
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
      sawRoot = true;
      for (const e of entries) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) {
          stack.push(p);
        } else if (e.isFile() && source.matchName(e.name) && !this.offsets.has(p)) {
          this.trackNewFile(p, source);
        }
      }
    }
    if (sawRoot) this.markScanned(source);
  }

  private markScanned(source: Source): void {
    if (!this.sourcesMissing.has(source.name)) return;
    this.sourcesMissing.delete(source.name);
    this.sourcesScanned.add(source.name);
  }

  /** Start tracking a file the walk just found; bytes are read on the next step. */
  private trackNewFile(file: string, source: Source): void {
    if (this.offsets.has(file)) return;
    let st: fs.Stats;
    try {
      st = fs.statSync(file);
    } catch {
      return;
    }
    this.offsets.set(file, 0);
    this.fileSources.set(file, source);
    const latest = this.sourceLatest[source.name] ?? 0;
    if (st.mtimeMs > latest) this.sourceLatest[source.name] = st.mtimeMs;
    this.sourceFiles[source.name] = (this.sourceFiles[source.name] ?? 0) + 1;
  }

  /**
   * Read bytes [start, end) of `file` and ingest complete lines. Updates the
   * stored offset to just past the last complete line (a torn trailing line is
   * picked up next tick once the writer finishes it).
   */
  private readAppend(
    file: string,
    source: Source,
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
    source: Source,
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

    const raw = source.parse(o);
    if (!raw) return;
    if (raw.ts < cutoff || raw.ts > now + PULSE_BUCKET_MS) return;
    if (raw.input + raw.output + raw.cacheRead + raw.cacheWrite <= 0) return;

    let model = raw.model ?? '';
    let hint = source.hint;
    if (source.name === 'kimi' && !model) {
      // Kimi's current wire format omits the model id; resolve it from kimi.log.
      const info = this.resolveKimiModel(file);
      model = info.model;
      hint = info.hint;
    }
    if (!model) model = state.model || source.fallbackModel || '';
    if (!model || model === '<synthetic>' || model === 'synthetic') return;

    // Claude writes one JSONL line per content block with the same message.id and
    // full usage repeated on each; count the API response once.
    const msgId = source.name === 'claude' ? raw.id : undefined;
    if (msgId && this.seenMsgIds.has(msgId)) return;
    if (msgId) this.seenMsgIds.add(msgId);

    const provider = source.providerOverride ?? attributeProvider(model, hint);
    const account = source.name === 'agy' ? this.agyAccountFor(file) : undefined;
    const seenKey = pulseKeyOf({ provider, ...(account ? { account } : {}) });
    const prevSeen = this.lastSeen.get(seenKey) ?? 0;
    if (raw.ts > prevSeen) this.lastSeen.set(seenKey, raw.ts);
    this.events.push({
      ts: raw.ts,
      provider,
      ...(account ? { account } : {}),
      model,
      input: raw.input,
      output: raw.output,
      cacheRead: raw.cacheRead,
      cacheWrite: raw.cacheWrite,
      file,
      ...(msgId ? { msgId } : {}),
    });
  }

  /** Resolve an Antigravity transcript's Google account from its conversation UUID. */
  private agyAccountFor(file: string): string | undefined {
    const m = /(?:^|[/\\])brain[/\\]([^/\\]+)[/\\]\.system_generated/.exec(file);
    if (!m) return undefined;
    if (!this.agyConvAccounts || Date.now() - this.agyConvAccountsAt > 60_000) {
      const byConv = new Map<string, { email: string; ts: number }>();
      const dir = path.join(HOME, '.gemini', 'antigravity-cli', 'log');
      try {
        for (const f of fs.readdirSync(dir)) {
          const fm = /^cli-(\d{4})\d{4}_\d{6}\.log$/.exec(f);
          if (!fm) continue;
          try {
            collectAgyConversationAccounts(fs.readFileSync(path.join(dir, f), 'utf8'), Number(fm[1]), byConv);
          } catch {
            /* skip unreadable log */
          }
        }
      } catch {
        /* no log dir */
      }
      const map = new Map<string, string>();
      for (const [id, v] of byConv) map.set(id, v.email);
      this.agyConvAccounts = map;
      this.agyConvAccountsAt = Date.now();
    }
    return this.agyConvAccounts.get(m[1].toLowerCase());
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

// -----------------------------------------------------------------------------
// Public result shape (consumed by build.ts)
// -----------------------------------------------------------------------------
export interface LocalUsageResult {
  events: UsageEvent[];
  sourcesScanned: string[];
  sourcesMissing: string[];
  /** Newest file mtime per source name (ms) — shows staleness even with no recent traffic. */
  sourceLatest: Record<string, number>;
  /** Total matching files per source — informational. */
  sourceFiles: Record<string, number>;
}

// -----------------------------------------------------------------------------
// Aggregation
// -----------------------------------------------------------------------------
export function emptyTally(): TokenTally {
  return { input: 0, output: 0, cache_read: 0, cache_write: 0, total: 0, requests: 0 };
}

function addTo(t: TokenTally, e: UsageEvent): void {
  t.input += e.input;
  t.output += e.output;
  t.cache_read += e.cacheRead;
  t.cache_write += e.cacheWrite;
  t.total += e.input + e.output + e.cacheRead + e.cacheWrite;
  t.requests += 1;
}

export interface ModelRollup {
  provider: Provider;
  model: string;
  h1: TokenTally;
  h5: TokenTally;
  h24: TokenTally;
  lastSeen: number;
}

/** Roll events up per provider+model into 1h / 5h / 24h windows. */
export function rollup(events: UsageEvent[], now = Date.now()): ModelRollup[] {
  const H1 = now - 1 * 3600 * 1000;
  const H5 = now - 5 * 3600 * 1000;
  const H24 = now - 24 * 3600 * 1000;

  const map = new Map<string, ModelRollup>();
  for (const e of events) {
    if (e.ts < H24) continue;
    const key = `${e.provider}/${e.model}`;
    let r = map.get(key);
    if (!r) {
      r = {
        provider: e.provider,
        model: e.model,
        h1: emptyTally(),
        h5: emptyTally(),
        h24: emptyTally(),
        lastSeen: 0,
      };
      map.set(key, r);
    }
    addTo(r.h24, e);
    if (e.ts >= H5) addTo(r.h5, e);
    if (e.ts >= H1) addTo(r.h1, e);
    if (e.ts > r.lastSeen) r.lastSeen = e.ts;
  }

  return [...map.values()].sort((a, b) => b.h24.total - a.h24.total);
}
