// Records shared test vectors for buildUsagePulse (spec M0c): fixed event
// sets in, the TypeScript result out. Run from the repo root:
//   npx tsx rust/parity/tools/pulse-vectors.mts > rust/parity/vectors/pulse.json
import { buildUsagePulse } from '../../../src/scraper/usage/pulse.ts';

const NOW = 1_797_789_600_000 + 7_250; // mid-bucket on purpose
const ev = (dtSec: number, provider: string, model: string, c: number, o: number, u: number, account?: string) => ({
  ts: NOW - dtSec * 1000,
  provider,
  ...(account ? { account } : {}),
  model,
  cached: c,
  output: o,
  uncached: u,
});

const cases = [
  { name: 'empty', events: [], last: {} },
  { name: 'idle-seed-only', events: [], last: { anthropic: NOW - 600_000, 'gemini\u0000a@x.com': NOW - 30_000, moonshot: 0 } },
  {
    name: 'mixed',
    events: [
      ev(5, 'anthropic', 'claude-opus-5', 1000, 50, 20),
      ev(14, 'anthropic', 'claude-opus-5', 10, 5, 0),
      ev(15, 'anthropic', 'claude-sonnet-5', 4000, 10, 300),
      ev(899, 'anthropic', 'claude-opus-5', 1, 1, 1),
      ev(900, 'anthropic', 'claude-opus-5', 7, 7, 7),
      ev(3000, 'openai', 'gpt-6-astra', 900, 90, 9),
      ev(20000, 'openai', 'gpt-6-astra', 1.5, 2.25, 0.125),
      ev(86000, 'openai', 'codex', 3, 3, 3),
      ev(90000, 'openai', 'codex', 3, 3, 3),
      ev(60, 'gemini', 'gemini-2.5-pro', 50, 5, 5, 'b@x.com'),
      ev(61, 'gemini', 'gemini-2.5-flash', 500, 5, 5, 'a@x.com'),
      ev(30, 'deepseek', 'deepseek-v4-pro', 0, 0, 0),
      ev(-20, 'qwen', 'qwen3-coder', 5, 5, 5),
      ev(-5, 'qwen', 'qwen3-coder', 6, 6, 6),
    ],
    last: { anthropic: NOW - 2_000, Zeta: NOW - 5 },
  },
];

const out = cases.map((c) => ({ ...c, now: NOW, result: buildUsagePulse(c.events as never, NOW, c.last) }));
process.stdout.write(JSON.stringify(out, null, 2) + '\n');
