// =============================================================================
// Build the parity fixture data directories (rust/parity/fixtures/*).
// =============================================================================
// Run from the repo root:  npx tsx rust/parity/tools/build-fixtures.ts
// The script re-launches itself under the fake clock with PARITY_SEED=42 and
// the shipped cards only, so its output is identical on every run and machine.
// =============================================================================

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '../../..');
const out = path.join(repo, 'rust/parity/fixtures');
const PARITY_NOW_MS = 1_797_789_600_000; // 2026-12-20T18:00:00.000Z
const TOKEN = 'parity-token-0123456789abcdef\n';

if (!process.env.PARITY_CLOCK_FILE) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-fixtures-'));
  const clock = path.join(tmp, 'clock');
  fs.writeFileSync(clock, String(PARITY_NOW_MS));
  const seam = pathToFileURL(path.join(repo, 'rust/parity/seams/fake-clock.mjs')).href;
  const r = spawnSync(process.execPath, ['--import', seam, '--import', 'tsx', fileURLToPath(import.meta.url)], {
    cwd: repo,
    stdio: 'inherit',
    env: {
      PATH: process.env.PATH,
      HOME: tmp,
      USERPROFILE: tmp,
      TZ: 'UTC',
      PARITY_CLOCK_FILE: clock,
      PARITY_SEED: '42',
      CARD_DIRS: 'config/cards',
      QUOTA_ENV_FILE: path.join(tmp, 'none.env'),
    },
  });
  fs.rmSync(tmp, { recursive: true, force: true });
  process.exit(r.status ?? 1);
}

const { generateMockState } = await import('../../../src/scraper/mock-generator.js');
const { enrichBucket, sortByRoutingPriority } = await import('../../../src/scraper/calculator.js');
const { infoBucket, unavailableBucket } = await import('../../../src/scraper/providers/base.js');

const json = (v: unknown) => `${JSON.stringify(v, null, 2)}\n`;

function write(dir: string, files: Record<string, string>): void {
  const root = path.join(out, dir);
  fs.rmSync(root, { recursive: true, force: true });
  for (const [rel, content] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
    fs.writeFileSync(path.join(root, rel), content);
  }
}

// --- mock: one seeded mock tick ---------------------------------------------
const tmpState = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'parity-mock-')), 'state.json');
const mock = generateMockState(tmpState);
fs.rmSync(path.dirname(tmpState), { recursive: true, force: true });

// --- full: real-source snapshot with every row kind ---------------------------
const nowIso = new Date().toISOString();
const extra = [
  infoBucket({
    provider: 'gemini',
    model_id: 'gemini-cli-runtime',
    display_name: 'Gemini · CLI runtime',
    window_label: 'runtime',
    balance_count: 3,
    balance_unit_label: 'models loaded',
    notes: 'local daemon reachable',
  }),
  unavailableBucket({
    model_id: 'deepseek-balance-2',
    provider: 'deepseek',
    account: 'second key',
    display_name: 'DeepSeek · Metered balance',
    window_label: 'metered balance',
    tier_type: 'metered',
    reason: 'HTTP 401 from DeepSeek: key rejected',
  }),
  {
    model_id: 'kimi-credits',
    provider: 'moonshot',
    display_name: 'Moonshot · Monthly credits',
    window_label: 'Monthly',
    tier_type: 'periodic_fixed' as const,
    capacity: { used_pct: 37.5, reset_in_seconds: 0, reset_unknown: true, limit_label: 'Pro plan' },
    last_updated: nowIso,
  },
  {
    model_id: 'deepinfra-credits-b',
    provider: 'deepinfra',
    account: 'team',
    display_name: 'DeepInfra · Credits',
    window_label: 'credits',
    tier_type: 'metered' as const,
    capacity: { used_pct: 12.25, reset_in_seconds: 0, balance_usd: 87.75, spend_usd: 12.25, backup_enabled: true },
    last_updated: nowIso,
  },
  {
    model_id: 'cursor-monthly',
    provider: 'cursor',
    display_name: 'Cursor · Included usage',
    window_label: 'Monthly',
    tier_type: 'periodic_fixed' as const,
    capacity: {
      used_pct: 64,
      reset_in_seconds: 9 * 86_400 + 3_600,
      limit_window_hours: 720,
      resets_at: new Date(PARITY_NOW_MS + (9 * 86_400 + 3_600) * 1000).toISOString(),
      limit_label: 'Pro',
    },
    last_updated: nowIso,
    renewal: { at: '2027-01-01T00:00:00.000Z', cycle: 'monthly', auto_renew: true, plan: 'Pro', source: 'provider_api' as const },
    reset_credits: [{ id: 'rc-1', title: 'Banked reset', status: 'available', granted_at: '2026-12-01T00:00:00.000Z' }],
  },
  {
    model_id: 'chatgpt-monthly',
    provider: 'openai',
    display_name: 'ChatGPT Plus · Monthly',
    window_label: 'Monthly',
    tier_type: 'periodic_fixed' as const,
    capacity: { used_pct: 18.5, reset_in_seconds: 11 * 86_400 + 9 * 3_600, limit_window_hours: 720, limit_label: 'Plus plan' },
    last_updated: nowIso,
    // 03:00Z on Jan 1 is Dec 31 in Los Angeles: the text report's local date differs by zone.
    renewal: { at: '2027-01-01T03:00:00.000Z', cycle: 'monthly', auto_renew: true, plan: 'Plus', source: 'provider_api' as const },
  },
].map((b) => enrichBucket(b));

const full = {
  ...mock,
  source: 'real',
  buckets: sortByRoutingPriority([...mock.buckets, ...extra]),
};

const settings = {
  version: 1,
  refresh_seconds: 30,
  view_seconds: 3600,
  smart_quiet: true,
  cards: { anthropic: 10, openai: 120 },
  card_views: { gemini: 86400 },
  alerts: { enabled: true, used_pct_threshold: 80, notify_unavailable: true, toast: false, cards: { moonshot: 50 } },
  resets: { anthropic: PARITY_NOW_MS - 60_000 },
};

const shipped = (id: string) => JSON.parse(fs.readFileSync(path.join(repo, 'config/cards', `${id}.json`), 'utf8'));

write('empty', { 'api-token': TOKEN });
write('invalid-state', {
  'api-token': TOKEN,
  'state.json': json({ generated_at: 5, source: 'real', buckets: 'not-an-array' }),
});
write('extra-keys', {
  'api-token': TOKEN,
  'state.json': json({
    ...full,
    unknown_top: true,
    buckets: full.buckets.map((b, i) => (i === 0 ? { ...b, unknown_row: 1, capacity: { ...b.capacity, unknown_cap: 'x' } } : b)),
  }),
});
write('mock', { 'api-token': TOKEN, 'state.json': json(mock) });
write('full', { 'api-token': TOKEN, 'state.json': json(full) });
write('cards', {
  'api-token': TOKEN,
  'state.json': json(full),
  'cards/deepseek.json': json({
    ...shipped('deepseek'),
    label: 'DeepSeek (override)',
    order: 1,
    billing: { cycle: 'monthly', date: '2026-11-30', note: 'card statement' },
  }),
  'cards/openai.json': json({ ...shipped('openai'), shown: false }),
  'cards/my-local.json': json({
    id: 'my-local',
    label: 'My local box',
    windows: [{ id: 'my-local-runtime', label: 'runtime', kind: 'metered', tier: 'metered', display: 'count' }],
  }),
  'cards/broken-json.json': '{ "id": "broken-json", ',
  'cards/broken-spec.json': json({ id: 'Bad Id!', windows: 'nope' }),
});
write('settings', { 'api-token': TOKEN, 'state.json': json(full), 'settings.json': json(settings) });

console.log(`fixtures written to ${path.relative(repo, out)}`);
