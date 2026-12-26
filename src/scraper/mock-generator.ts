// =============================================================================
// Mock state generator — mirrors the REAL bucket set with drifting values
// =============================================================================
// Used only when running with --mock / USE_REAL_SCRAPERS=0. It produces the
// same provider/window shape as real mode (Claude 5h+weekly, ChatGPT 5h+weekly,
// Kimi 5h+weekly+monthly, MiniMax 5h+weekly, DeepSeek balance, DeepInfra monthly spend)
// so the UI can be exercised without credentials or network access.
//
// On every tick it:
//   1. Reads the previous state.json to preserve identities.
//   2. Drifts used_pct upward; decrements timers; resets windows at expiry.
//   3. Moves metered balances down and metered spend up.
// =============================================================================

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { enrichBucket, SECONDS_PER_HOUR } from './calculator.js';
import { gateBlockedPlanWindows } from '../lib/availability.js';
import { secondsUntilSundayUtc } from '../lib/time.js';
import type {
  ModelUsage,
  NormalizedQuotaBucket,
  Provider,
  ProviderModels,
  QuotaStateFile,
  TierType,
  TokenTally,
  UsagePulse,
  UsagePulseModel,
  UsagePulseProvider,
  UsagePulseView,
} from '../types/quota.js';
import { loadRegistry } from '../cards/registry.js';
import { synthesizeUnavailable } from './cards.js';
import { writeJsonAtomicWithRetry } from '../atomic-write.js';
import { PULSE_RANGES } from '../lib/pulse.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const STATE_PATH = path.resolve(__dirname, '../../data/state.json');

// Parity seam (test-only): with PARITY_SEED set, the drift uses a seeded
// mulberry32 stream so the Rust port can reproduce mock output byte for byte.
// Unset, it is Math.random exactly as before.
function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random: () => number = process.env.PARITY_SEED
  ? mulberry32(Number(process.env.PARITY_SEED))
  : Math.random;

interface BucketTemplate {
  model_id: string;
  provider: Provider;
  account?: string;
  display_name: string;
  window_label: string;
  tier_type: TierType;
  limit_window_hours: number;
  limit_label: string;
  reset_floor: number;
  reset_ceiling: number;
  drift_per_tick: number;
  /** For metered buckets: does the number go down (prepaid), credits, or up (spend)? */
  metered_mode?: 'balance' | 'credits' | 'spend' | 'both';
  metered_start?: number;
}

const TEMPLATES: BucketTemplate[] = [
  // --- Claude (Pro) ---
  { model_id: 'claude-5h', provider: 'anthropic', display_name: 'Claude · 5-hour session', window_label: '5h session', tier_type: 'rolling_window', limit_window_hours: 5, limit_label: 'Pro plan', reset_floor: 5, reset_ceiling: 25, drift_per_tick: 0.8 },
  { model_id: 'claude-weekly', provider: 'anthropic', display_name: 'Claude · Weekly (all models)', window_label: 'Weekly', tier_type: 'periodic_fixed', limit_window_hours: 168, limit_label: 'Pro plan', reset_floor: 10, reset_ceiling: 30, drift_per_tick: 0.06 },
  { model_id: 'claude-backup', provider: 'anthropic', display_name: 'Claude · Usage credits (backup)', window_label: 'backup balance', tier_type: 'metered', limit_window_hours: 0, limit_label: '$25.00 monthly cap', reset_floor: 0, reset_ceiling: 0, drift_per_tick: 0, metered_mode: 'balance', metered_start: 12.5 },
  // --- ChatGPT (Plus) ---
  { model_id: 'chatgpt-5h', provider: 'openai', display_name: 'ChatGPT Plus · 5-hour session', window_label: '5h session', tier_type: 'rolling_window', limit_window_hours: 5, limit_label: 'Plus plan', reset_floor: 1, reset_ceiling: 20, drift_per_tick: 0.9 },
  { model_id: 'chatgpt-weekly', provider: 'openai', display_name: 'ChatGPT Plus · Weekly', window_label: 'Weekly', tier_type: 'periodic_fixed', limit_window_hours: 168, limit_label: 'Plus plan', reset_floor: 5, reset_ceiling: 25, drift_per_tick: 0.07 },
  { model_id: 'chatgpt-backup', provider: 'openai', display_name: 'ChatGPT · Credits (backup)', window_label: 'backup balance', tier_type: 'metered', limit_window_hours: 0, limit_label: 'extra usage credits', reset_floor: 0, reset_ceiling: 0, drift_per_tick: 0, metered_mode: 'credits', metered_start: 250 },
  // --- Gemini (two Google accounts) ---
  { model_id: 'gemini-a-pro', provider: 'gemini', account: 'you@example.com', display_name: 'Gemini · Gemini 2.5 Pro', window_label: 'Gemini 2.5 Pro', tier_type: 'rolling_window', limit_window_hours: 24, limit_label: 'Gemini Code Assist · mock', reset_floor: 20, reset_ceiling: 55, drift_per_tick: 0.4 },
  { model_id: 'gemini-a-flash', provider: 'gemini', account: 'you@example.com', display_name: 'Gemini · Gemini 2.5 Flash', window_label: 'Gemini 2.5 Flash', tier_type: 'rolling_window', limit_window_hours: 24, limit_label: 'Gemini Code Assist · mock', reset_floor: 10, reset_ceiling: 40, drift_per_tick: 0.3 },
  { model_id: 'gemini-b-pro', provider: 'gemini', account: 'second@example.com', display_name: 'Gemini · Gemini 2.5 Pro', window_label: 'Gemini 2.5 Pro', tier_type: 'rolling_window', limit_window_hours: 24, limit_label: 'Gemini Code Assist · mock', reset_floor: 25, reset_ceiling: 60, drift_per_tick: 0.35 },
  { model_id: 'gemini-b-flash', provider: 'gemini', account: 'second@example.com', display_name: 'Gemini · Gemini 2.5 Flash', window_label: 'Gemini 2.5 Flash', tier_type: 'rolling_window', limit_window_hours: 24, limit_label: 'Gemini Code Assist · mock', reset_floor: 15, reset_ceiling: 45, drift_per_tick: 0.25 },
  // --- Moonshot (Code Plan) ---
  { model_id: 'kimi-5h', provider: 'moonshot', display_name: 'Moonshot · 5-hour session', window_label: '5h session', tier_type: 'rolling_window', limit_window_hours: 5, limit_label: 'Code Plan', reset_floor: 5, reset_ceiling: 30, drift_per_tick: 0.7 },
  { model_id: 'kimi-weekly', provider: 'moonshot', display_name: 'Moonshot · Weekly', window_label: 'Weekly', tier_type: 'periodic_fixed', limit_window_hours: 168, limit_label: 'Code Plan', reset_floor: 8, reset_ceiling: 25, drift_per_tick: 0.05 },
  { model_id: 'kimi-monthly', provider: 'moonshot', display_name: 'Moonshot · Monthly', window_label: 'Monthly', tier_type: 'periodic_fixed', limit_window_hours: 720, limit_label: 'Code Plan', reset_floor: 5, reset_ceiling: 20, drift_per_tick: 0.01 },
  { model_id: 'kimi-backup', provider: 'moonshot', display_name: 'Moonshot · Booster wallet (backup)', window_label: 'backup balance', tier_type: 'metered', limit_window_hours: 0, limit_label: '$10.00 reserved · $5.13 used 2026-10', reset_floor: 0, reset_ceiling: 0, drift_per_tick: 0, metered_mode: 'balance', metered_start: 4.87 },
  // --- MiniMax (plan) ---
  { model_id: 'minimax-5h', provider: 'minimax', display_name: 'MiniMax · 5-hour session', window_label: '5h session', tier_type: 'rolling_window', limit_window_hours: 5, limit_label: 'coding plan', reset_floor: 5, reset_ceiling: 30, drift_per_tick: 0.6 },
  { model_id: 'minimax-weekly', provider: 'minimax', display_name: 'MiniMax · Weekly', window_label: 'Weekly', tier_type: 'periodic_fixed', limit_window_hours: 168, limit_label: 'coding plan', reset_floor: 10, reset_ceiling: 30, drift_per_tick: 0.04 },
  // --- Qwen (Alibaba ModelStudio Token Plan) ---
  { model_id: 'qwen-5h', provider: 'qwen', display_name: 'Qwen · ModelStudio Token Plan', window_label: 'token plan', tier_type: 'rolling_window', limit_window_hours: 5, limit_label: 'ModelStudio Token Plan', reset_floor: 4, reset_ceiling: 28, drift_per_tick: 0.55 },
  // --- Metered ---
  { model_id: 'deepseek-balance', provider: 'deepseek', display_name: 'DeepSeek · Metered balance', window_label: 'metered balance', tier_type: 'metered', limit_window_hours: 0, limit_label: 'Pay-as-you-go · prepaid', reset_floor: 0, reset_ceiling: 0, drift_per_tick: 0, metered_mode: 'balance', metered_start: 20.8 },
  { model_id: 'deepinfra-spend', provider: 'deepinfra', display_name: 'DeepInfra · Metered (month to date)', window_label: 'balance & spend', tier_type: 'metered', limit_window_hours: 0, limit_label: 'Pay-as-you-go · month to date', reset_floor: 0, reset_ceiling: 0, drift_per_tick: 0, metered_mode: 'both', metered_start: 15.5 },
];

// -----------------------------------------------------------------------------
// Persistence
// -----------------------------------------------------------------------------
// The mock generator persists the state it just produced so the next tick can
// drift from it. It must write to the *same* path the caller is writing to:
// `--out=PATH` / `SCRAPE_OUT` exists precisely so an out-of-band mock run can
// never clobber the daemon's real data/state.json.
function readState(pathname: string = STATE_PATH): QuotaStateFile | null {
  try {
    if (!fs.existsSync(pathname)) return null;
    return JSON.parse(fs.readFileSync(pathname, 'utf8')) as QuotaStateFile;
  } catch {
    return null;
  }
}

function writeState(state: QuotaStateFile, pathname: string = STATE_PATH): void {
  fs.mkdirSync(path.dirname(pathname), { recursive: true });
  writeJsonAtomicWithRetry(pathname, state);
}

// -----------------------------------------------------------------------------
// Drift math
// -----------------------------------------------------------------------------
function secondsUntilMonthUtc(now = new Date()): number {
  const next = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1, 1));
  return Math.max(0, Math.floor((next.getTime() - now.getTime()) / 1000));
}

function nextWindowSeconds(t: BucketTemplate): number {
  if (t.tier_type === 'periodic_fixed') {
    return t.limit_window_hours > 168 ? secondsUntilMonthUtc() : secondsUntilSundayUtc();
  }
  return t.limit_window_hours * SECONDS_PER_HOUR;
}

const clampPct = (n: number) => Math.max(0, Math.min(100, n));

/**
 * Card scenarios for the one-shot demo. `cooldown` exhausts the plan with no
 * spendable metered fallback; `backup` exhausts the plan but keeps a funded,
 * enabled metered fallback; everything else is `active`. Two cooldowns and one
 * paid backup make the summary panels representative.
 */
type CardScenario = 'cooldown' | 'backup' | 'active';
const SCENARIO: Partial<Record<Provider, CardScenario>> = {
  anthropic: 'cooldown',
  moonshot: 'cooldown',
  openai: 'backup',
};
function scenarioFor(provider: Provider): CardScenario {
  return SCENARIO[provider] ?? 'active';
}

/**
 * Per-card cumulative usage (the weekly level), cached so every window of a
 * card agrees. Rolling windows derive from this so a 5h session can never be
 * MORE used than the weekly window it feeds into (20% of a 5h session with a
 * 0% weekly is nonsense). Cleared at the start of each one-shot generation.
 */
const freshCardLevel = new Map<string, number>();
function cardLevel(t: BucketTemplate): number {
  const key = `${t.provider}\u0000${t.account ?? ''}`;
  let level = freshCardLevel.get(key);
  if (level === undefined) {
    const s = scenarioFor(t.provider);
    level = s === 'cooldown' || s === 'backup' ? 97 + random() * 3 : 20 + random() * 60;
    freshCardLevel.set(key, level);
  }
  return level;
}

/**
 * A fresh window's representative starting point. Weekly rows take the card's
 * cumulative level and reset at the real Sunday boundary; rolling rows sit at
 * or below that level and track how much of their own cycle has elapsed.
 */
function freshWindow(t: BucketTemplate): { used_pct: number; reset_in_seconds: number } {
  if (t.tier_type === 'periodic_fixed') {
    return { used_pct: cardLevel(t), reset_in_seconds: nextWindowSeconds(t) };
  }
  if (t.tier_type === 'rolling_window') {
    const level = cardLevel(t);
    const s = scenarioFor(t.provider);
    const windowSec = t.limit_window_hours * SECONDS_PER_HOUR;
    const elapsed = s === 'cooldown' || s === 'backup' ? 0.7 + random() * 0.28 : random();
    const remaining = Math.round(windowSec * (1 - elapsed));
    const used_pct =
      s === 'cooldown' || s === 'backup'
        ? clampPct(level * (0.85 + random() * 0.14))
        : clampPct(Math.min(level, elapsed * 100 + (random() * 30 - 15)));
    return { used_pct, reset_in_seconds: remaining };
  }
  return { used_pct: 0, reset_in_seconds: 0 };
}

interface BucketState {
  used_pct: number;
  reset_in_seconds: number;
  balance_usd?: number;
  balance_credits?: number;
  spend_usd?: number;
}

function tickBucket(t: BucketTemplate, prev: BucketState | undefined): BucketState {
  if (!prev) {
    const fresh =
      t.tier_type === 'metered'
        ? { used_pct: 0, reset_in_seconds: 0 }
        : freshWindow(t);
    return {
      used_pct: fresh.used_pct,
      reset_in_seconds: fresh.reset_in_seconds,
      balance_usd: t.metered_mode === 'balance' || t.metered_mode === 'both' ? (t.metered_start ?? 20) : undefined,
      balance_credits: t.metered_mode === 'credits' ? (t.metered_start ?? 0) : undefined,
      spend_usd: t.metered_mode === 'spend' ? (t.metered_start ?? 0) : t.metered_mode === 'both' ? 0.05 : undefined,
    };
  }

  if (t.tier_type === 'metered') {
    if (t.metered_mode === 'both') {
      const cost = 0.0008 + random() * 0.0015;
      return {
        used_pct: 0,
        reset_in_seconds: 0,
        balance_usd: Math.max(0, (prev.balance_usd ?? 15.5) - cost),
        spend_usd: Math.round(((prev.spend_usd ?? 0.05) + cost) * 1000) / 1000,
      };
    }
    if (t.metered_mode === 'credits') {
      const cost = 0.05 + random() * 0.2;
      return {
        used_pct: 0,
        reset_in_seconds: 0,
        balance_credits: Math.max(0, Math.round(((prev.balance_credits ?? 250) - cost) * 100) / 100),
      };
    }
    if (t.metered_mode === 'spend') {
      return {
        used_pct: 0,
        reset_in_seconds: 0,
        spend_usd: Math.round(((prev.spend_usd ?? 0) + 0.004 + random() * 0.01) * 1000) / 1000,
      };
    }
    const cost = 0.0008 + random() * 0.0015;
    return { used_pct: 0, reset_in_seconds: 0, balance_usd: Math.max(0, (prev.balance_usd ?? 0) - cost) };
  }

  let used = clampPct(prev.used_pct + t.drift_per_tick * (0.7 + random() * 0.6));
  let reset = prev.reset_in_seconds - 60;
  if (reset <= 0) {
    used = t.reset_floor + random() * (t.reset_ceiling - t.reset_floor);
    reset = nextWindowSeconds(t);
  }
  if (used >= 99.5) used = 99.9;
  return { used_pct: used, reset_in_seconds: Math.max(0, reset) };
}

// -----------------------------------------------------------------------------
// Public entrypoint
// -----------------------------------------------------------------------------
export function generateMockState(pathname: string = STATE_PATH): QuotaStateFile {
  freshCardLevel.clear();
  const prev = readState(pathname);
  const prevById = new Map<string, NormalizedQuotaBucket>();
  for (const b of prev?.buckets ?? []) prevById.set(b.model_id, b);

  const now = new Date();
  const nowIso = now.toISOString();

  // Hidden cards are templates, not part of the mock fleet.
  const registry = loadRegistry();
  const shownProviders = new Set(
    registry.cards.filter((card) => card.shown).map((card) => card.id),
  );
  const buckets: NormalizedQuotaBucket[] = TEMPLATES.filter((t) =>
    shownProviders.has(t.provider),
  ).map((t) => {
    const pb = prevById.get(t.model_id);
    const prevState: BucketState | undefined = pb
      ? {
          used_pct: pb.capacity.used_pct,
          reset_in_seconds: pb.capacity.reset_in_seconds,
          balance_usd: pb.capacity.balance_usd,
          balance_credits: pb.capacity.balance_credits,
          spend_usd: pb.capacity.spend_usd,
        }
      : undefined;

    const next = tickBucket(t, prevState);
    const resetInSeconds = Math.round(next.reset_in_seconds);

    return enrichBucket({
      model_id: t.model_id,
      provider: t.provider,
      account: t.account,
      display_name: t.display_name,
      window_label: t.window_label,
      tier_type: t.tier_type,
      capacity: {
        used_pct: Math.round(next.used_pct * 10) / 10,
        reset_in_seconds: resetInSeconds,
        limit_window_hours: t.limit_window_hours,
        resets_at: new Date(now.getTime() + resetInSeconds * 1000).toISOString(),
        balance_usd:
          next.balance_usd !== undefined ? Math.round(next.balance_usd * 10000) / 10000 : undefined,
        balance_credits:
          next.balance_credits !== undefined
            ? Math.round(next.balance_credits * 100) / 100
            : undefined,
        spend_usd:
          next.spend_usd !== undefined ? Math.round(next.spend_usd * 10000) / 10000 : undefined,
        spend_period_label: t.metered_mode === 'spend' ? `${now.getUTCFullYear()}.${String(now.getUTCMonth() + 1).padStart(2, '0')}` : undefined,
        limit_label: t.limit_label,
        backup_enabled:
          t.tier_type === 'metered' ? scenarioFor(t.provider) !== 'cooldown' : undefined,
      },
      last_updated: nowIso,
      notes: 'Mock generator',
      reset_credits:
        t.model_id === 'chatgpt-5h'
          ? [3, 10, 18].map((days, i) => ({
              id: `mock-reset-${i}`,
              title: 'Full reset (Weekly + 5 hr)',
              description: 'Mock banked rate-limit reset.',
              status: 'available',
              granted_at: new Date(now.getTime() - (30 - days) * 86_400_000).toISOString(),
              expires_at: new Date(now.getTime() + days * 86_400_000).toISOString(),
            }))
          : undefined,
    });
  });

  // Cards with no mock template still render: emit an UNAVAILABLE row per
  // declared window so adding a card works in --mock mode too.
  const templated = new Set(buckets.map((b) => b.provider));
  for (const card of registry.cards) {
    if (!card.shown || templated.has(card.id)) continue;
    for (const raw of synthesizeUnavailable(card, 'mock mode - no mock template for this card')) {
      buckets.push(enrichBucket(raw));
    }
  }

  // Same account-level 10% gate as the real pipeline, so mock mode exercises
  // the cooled-down-window rendering too.
  const gated = gateBlockedPlanWindows(buckets, (provider) =>
    registry.cards.find((c) => c.id === provider),
  );

  const state: QuotaStateFile = {
    schema_version: 1,
    generated_at: nowIso,
    source: 'mock',
    buckets: gated,
    provider_models: generateMockProviderModels(),
    usage_pulse: generateMockPulse(now.getTime()),
  };
  writeState(state, pathname);
  return state;
}

// -----------------------------------------------------------------------------
// Mock token pulse
// -----------------------------------------------------------------------------
// Synthetic 15s/60-bucket series plus 1h/8h/24h views so --mock exercises the
// card sparkline, the expanded graph ranges and the pulse settings UI without
// any local agent transcripts. Each provider has its own burst pattern and
// peak per range so the cards do not look cloned, and the shapes follow the
// mock quota scenarios: cooled-down cards burned hard earlier and are quiet
// now, the backup card is still active, metered cards stay light. Shapes are
// deterministic (no Math.random) so a screenshot from the demo data repeats.
interface MockPulseRange {
  /** Burst centres as a fraction of the window (0 = oldest, 1 = now). */
  bursts: number[];
  /** Peak tokens/s at a burst centre. */
  peak: number;
  /** Burst half-width as a fraction of the window. */
  width: number;
}

interface MockPulseProfile {
  provider: Provider;
  models: Array<{ id: string; share: number }>;
  /** One entry per PULSE_RANGES item, in order: 15m, 1h, 8h, 24h. */
  ranges: MockPulseRange[];
}

const PULSE_PROFILES: MockPulseProfile[] = [
  {
    provider: 'anthropic', // cooldown: big push earlier, idle now
    models: [
      { id: 'claude-opus-5', share: 0.68 },
      { id: 'claude-sonnet-5', share: 0.32 },
    ],
    ranges: [
      { bursts: [0.14], peak: 120, width: 0.1 },
      { bursts: [0.12, 0.34, 0.56], peak: 110, width: 0.07 },
      { bursts: [0.2, 0.45, 0.66, 0.82], peak: 180, width: 0.05 },
      { bursts: [0.15, 0.3, 0.5, 0.68, 0.82], peak: 220, width: 0.035 },
    ],
  },
  {
    provider: 'openai', // backup: plan almost spent, still working
    models: [{ id: 'gpt-6-astra', share: 1 }],
    ranges: [
      { bursts: [0.5, 0.82], peak: 95, width: 0.08 },
      { bursts: [0.3, 0.55, 0.86], peak: 100, width: 0.055 },
      { bursts: [0.15, 0.35, 0.55, 0.74, 0.9], peak: 140, width: 0.045 },
      { bursts: [0.1, 0.3, 0.45, 0.62, 0.78, 0.9], peak: 190, width: 0.03 },
    ],
  },
  {
    provider: 'moonshot', // cooldown: spent the cap early, quiet since
    models: [{ id: 'k3', share: 1 }],
    ranges: [
      { bursts: [0.05], peak: 70, width: 0.06 },
      { bursts: [0.08, 0.22], peak: 75, width: 0.05 },
      { bursts: [0.1, 0.22, 0.35], peak: 130, width: 0.04 },
      { bursts: [0.12, 0.25, 0.38, 0.55], peak: 170, width: 0.03 },
    ],
  },
  {
    provider: 'gemini', // active: steady scattered work
    models: [
      { id: 'gemini-2.5-pro', share: 0.6 },
      { id: 'gemini-2.5-flash', share: 0.4 },
    ],
    ranges: [
      { bursts: [0.32, 0.62], peak: 48, width: 0.085 },
      { bursts: [0.2, 0.5, 0.78], peak: 42, width: 0.07 },
      { bursts: [0.24, 0.46, 0.62, 0.84], peak: 55, width: 0.05 },
      { bursts: [0.18, 0.36, 0.52, 0.7, 0.88], peak: 80, width: 0.035 },
    ],
  },
  {
    provider: 'deepseek', // metered: light, occasional use
    models: [{ id: 'deepseek-v4-pro', share: 1 }],
    ranges: [
      { bursts: [0.72], peak: 15, width: 0.06 },
      { bursts: [0.42, 0.74], peak: 12, width: 0.055 },
      { bursts: [0.3, 0.64], peak: 14, width: 0.045 },
      { bursts: [0.15, 0.4, 0.6, 0.82], peak: 20, width: 0.03 },
    ],
  },
  {
    provider: 'deepinfra', // metered: idle now, small background use
    models: [
      { id: 'moonshotai/Kimi-K3', share: 0.7 },
      { id: 'deepseek-ai/DeepSeek-V4', share: 0.3 },
    ],
    ranges: [
      { bursts: [], peak: 0, width: 0.05 },
      { bursts: [0.3], peak: 10, width: 0.05 },
      { bursts: [0.3, 0.72], peak: 16, width: 0.045 },
      { bursts: [0.2, 0.55, 0.8], peak: 30, width: 0.03 },
    ],
  },
];

function mockPulseModels(
  profile: MockPulseProfile,
  range: MockPulseRange,
  buckets: number,
  bucketMs: number,
  seed: number,
): UsagePulseModel[] {
  const bucketSec = bucketMs / 1000;
  return profile.models.map((m, mi) => {
    const cached: number[] = [];
    const output: number[] = [];
    const uncached: number[] = [];
    for (let i = 0; i < buckets; i++) {
      const t = buckets > 1 ? (i + 0.5) / buckets : 0.5;
      let act = 0;
      for (const c of range.bursts) {
        act += Math.exp(-Math.pow((t - c) / range.width, 2));
      }
      // Deterministic bucket-level variation so bars are not a smooth bell.
      const jitter = 0.55 + 0.45 * Math.abs(Math.sin(seed * 3.1 + i * 2.3 + mi * 1.7));
      const rate = act * jitter * range.peak * m.share; // tokens/s
      cached.push(Math.round(rate * bucketSec * 0.82));
      uncached.push(Math.round(rate * bucketSec * 0.1));
      output.push(Math.round(rate * bucketSec * 0.08));
    }
    return { model: m.id, cached, output, uncached };
  });
}

function generateMockPulse(nowMs: number): UsagePulse {
  const base = PULSE_RANGES[0];
  const end = (Math.floor(nowMs / base.bucket_ms) + 1) * base.bucket_ms;
  const providers: UsagePulseProvider[] = PULSE_PROFILES.map((profile, idx) => {
    const bursts = profile.ranges[0].bursts;
    const lastBurst = bursts[bursts.length - 1];
    const lastActivityMs =
      lastBurst === undefined
        ? nowMs - 3 * 3600_000
        : nowMs - Math.round((1 - lastBurst) * base.range_ms);
    const views: UsagePulseView[] = PULSE_RANGES.slice(1).map((spec, ri) => {
      const viewEnd = (Math.floor(nowMs / spec.bucket_ms) + 1) * spec.bucket_ms;
      return {
        range_ms: spec.range_ms,
        bucket_ms: spec.bucket_ms,
        end_ms: viewEnd,
        models: mockPulseModels(profile, profile.ranges[ri + 1], spec.buckets, spec.bucket_ms, idx + 1),
      };
    });
    return {
      provider: profile.provider,
      end_ms: end,
      last_activity_ms: lastActivityMs,
      models: mockPulseModels(profile, profile.ranges[0], base.buckets, base.bucket_ms, idx + 1),
      views,
    };
  });
  return { bucket_ms: base.bucket_ms, buckets: base.buckets, providers };
}

// -----------------------------------------------------------------------------
// Mock provider catalogs + usage (so the UI is exercised without real logs)
// -----------------------------------------------------------------------------
function tally(base: number): TokenTally {
  const jitter = (r: number) => Math.round(base * r * (0.6 + random() * 0.8));
  const input = jitter(0.35);
  const output = jitter(0.05);
  const cacheRead = jitter(0.55);
  const cacheWrite = jitter(0.05);
  return {
    input,
    output,
    cache_read: cacheRead,
    cache_write: cacheWrite,
    total: input + output + cacheRead + cacheWrite,
    requests: 3 + Math.floor(random() * 40),
  };
}

function mockUsage(model: string, scale: number, inCatalog: boolean): ModelUsage {
  return {
    model,
    windows: { h1: tally(scale), h5: tally(scale * 3), h24: tally(scale * 9) },
    last_seen: new Date().toISOString(),
    in_catalog: inCatalog,
  };
}

interface MockModelSpec {
  provider: Provider;
  catalog: string[];
  usage: Array<[string, number]>;
  catalog_source: ProviderModels['catalog_source'];
  usage_source: string;
  monthly?: ProviderModels['monthly'];
}

const MOCK_MODELS: MockModelSpec[] = [
  {
    provider: 'anthropic',
    catalog: ['claude-opus-5', 'claude-sonnet-5', 'claude-haiku-4-6', 'claude-fable-5'],
    usage: [['claude-opus-5', 480_000], ['claude-sonnet-5', 260_000]],
    catalog_source: 'observed',
    usage_source: 'local CLI logs',
  },
  {
    provider: 'openai',
    catalog: ['gpt-6-astra', 'gpt-5.3-codex', 'gpt-5.6-luna'],
    usage: [['gpt-6-astra', 180_000]],
    catalog_source: 'observed',
    usage_source: 'local CLI logs',
  },
  {
    provider: 'moonshot',
    catalog: ['k3', 'k3-256k', 'kimi-for-coding', 'kimi-for-coding-highspeed'],
    usage: [['k3', 320_000], ['kimi-for-coding', 90_000]],
    catalog_source: 'provider_api',
    usage_source: 'local CLI logs',
  },
  {
    provider: 'minimax',
    catalog: ['MiniMax-M3', 'MiniMax-M2.7', 'MiniMax-M2.7-highspeed', 'MiniMax-M2.5'],
    usage: [['MiniMax-M2.7', 40_000]],
    catalog_source: 'provider_api',
    usage_source: 'local CLI logs',
  },
  {
    provider: 'deepinfra',
    catalog: [
      'moonshotai/Kimi-K3',
      'deepseek-ai/DeepSeek-V4',
      'meta-llama/Llama-3.3-70B-Instruct',
    ],
    usage: [],
    catalog_source: 'provider_api',
    usage_source: 'DeepInfra billing API (monthly)',
    monthly: {
      period: 'MOCK',
      total_tokens: 24_000_000,
      models: [
        { model: 'moonshotai/Kimi-K3', tokens: 18_000_000, cost_usd: 4.24 },
        { model: 'deepseek-ai/DeepSeek-V4', tokens: 6_000_000, cost_usd: 1.11 },
      ],
    },
  },
  {
    provider: 'deepseek',
    catalog: ['deepseek-flash', 'deepseek-v4-pro'],
    usage: [['deepseek-v4-pro', 30_000]],
    catalog_source: 'provider_api',
    usage_source: 'local CLI logs',
  },
  {
    provider: 'qwen',
    catalog: [
      'qwen3.6-plus',
      'qwen3.7-max',
      'qwen3.6-flash',
      'deepseek-v4-pro',
      'kimi-k2.5',
      'glm-5.1',
      'MiniMax-M2.5',
    ],
    usage: [['qwen3.6-plus', 700_000], ['MiniMax-M2.7', 120_000], ['deepseek-v4-pro', 60_000]],
    catalog_source: 'local_config',
    usage_source: 'local CLI logs',
  },
];

export function generateMockProviderModels(): ProviderModels[] {
  const byProvider = new Map(MOCK_MODELS.map((m) => [m.provider, m]));

  // Iterate the cards, not a hardcoded list: a card added as JSON gets a mock
  // usage table too (empty, but labelled) without touching this file. Hidden
  // templates are skipped — they are not part of the mock fleet.
  return loadRegistry()
    .cards.filter((card) => card.shown)
    .map((card) => {
      const provider = card.id;
      const spec = byProvider.get(provider);
      const catalog = spec?.catalog ?? [];
      const usage = (spec?.usage ?? []).map(([model, scale]) =>
        mockUsage(model, scale, catalog.includes(model)),
      );
      return {
        provider,
        catalog,
        catalog_source: spec?.catalog_source ?? 'unavailable',
        usage,
        usage_source: spec?.usage_source ?? 'none',
        monthly: spec?.monthly,
        note: spec ? 'Mock generator' : 'no catalog and no local usage in the last 24h',
      } satisfies ProviderModels;
    });
}

/** Convenience: write a fresh random state (no drift from previous). */
export function resetMockState(): QuotaStateFile {
  if (fs.existsSync(STATE_PATH)) fs.unlinkSync(STATE_PATH);
  return generateMockState();
}
