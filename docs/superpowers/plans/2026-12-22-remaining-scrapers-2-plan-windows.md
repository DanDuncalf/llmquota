# Remaining Scrapers — Plan 2: Gateways With Plan Windows Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give `vercel-ai` (team credits + Token Pass 5h window) and `opencode-zen` (OpenCode Go 5h/weekly/monthly windows) real read-only scrapers.

**Architecture:** Both modules map a documented/source-verified JSON response to real `used_pct` and real reset timestamps with `planWindowBucket`, keep their windows `optional: true` (or a single declared balance row) so a plan without that cap shows nothing, and fall back to one clean UNAVAILABLE row on failure. `vercel-ai` additionally emits a funded-backup balance row.

**Tech Stack:** TypeScript run directly by `tsx`, Node `node:test` + `node:assert/strict`, Zod card/state schemas already in the repo; no new dependencies.

## Global Constraints

- Repo root `E:\llama\llmquota`, branch `master`. Baseline before Plan 1: `npm test` = 197 pass / 0 fail; `npm run typecheck` and `npm run cards:check` pass with `cards: 47`; `config/cards/` has 47 card JSON files; `SCRAPERS` in `src/scraper/collect.ts` has 20 keys.
- Shipped card count stays **47**: every card in this series already exists. Only `config/cards/<id>.json` of the card being implemented is edited, and it keeps `id`, `label`, `company`, `url`, `website`, `palette`, `order`, `aliases`, `"shown": false` and `"usage": {}`; no `billing` block is invented.
- **Never fabricate quota numbers** (AGENTS.md). A provider with no credential, an empty wallet, or a failing/odd response emits `unavailableBucket` with a secret-free reason; a scraper is a pure data producer that returns `RawBucket[]` and never calls `enrichBucket`, `finalizeBuckets` or `gateBlockedPlanWindows`, and never throws.
- Reasons and `notes` never interpolate `err.message`, response bodies, `location` headers or credentials. Credentials go only to the provider's own hardcoded https host (no override env), via `Authorization: Bearer`, with `redirect: 'manual'`.
- Tests use dependency injection only (`fetchJson`, `env`, `nowMs`, `cache`): zero network, zero `.env`, zero `process.env` mutation. Fixture keys are the clearly fake `test-key-123` family.
- **Line endings:** the working tree is CRLF (`core.autocrlf=true`). Every edit below uses a *single-line* anchor so it matches regardless of line endings; inserted multi-line text may be LF (git normalizes). Append test blocks with `cat >> test/unit.test.ts <<'EOF'` (quoted heredoc) or an editor — never overwrite the file.
- Stage with explicit paths only (`git add <path> …`) — never `git add .` or `-A`. Never stage `data/`, `.env` or anything not listed in the task's commit step.
- No version bump, no README Version-history row, no `src/ui/**` change and no `dist-ui` rebuild (existing `percent` / `currency` / `note` rows and the `INFO` chip already render every row this series emits).
- Focused test command (verified against the installed tsx/Node): `npx tsx --test --test-name-pattern="<regex>" test/unit.test.ts`. Before a task's provider module exists the whole file fails to load (`ERR_MODULE_NOT_FOUND`), which counts as the expected failing state.
- **Requires Plan 1 complete** (`failure-reason.ts`, `keyedAccounts(base, env)`, the `rs*` helpers and the relaxed count assertions). Start from 22 `SCRAPERS` keys and 211 passing tests.
- Plan-window rules: `used_pct` is USED percent (0–100); resets come from provider timestamps via `nowMs`; windows are labelled by their documented duration; `reset_unknown: true` only for a Token Pass window that is idle (no `resets_at` yet).

---

## Plan Notes and File Structure

**Series order (run back to back, in this order):** Plan 1 (balances) → Plan 2 (plan windows) → Plan 3 (spend INFO rows) → Plan 4 (audit). Plan 2 starts from **22** keys / **211** tests and ends with **24** keys (`vercel-ai`, `opencode-zen`) and **225** tests.

**Cumulative counters for this plan** (tests = `npm test` total; keys = `Object.keys(SCRAPERS).length`):

| After task | Tests | `SCRAPERS` keys |
|---|---|---|
| 1 (vercel-ai) | 219 | 23 |
| 2 (opencode-zen) | 225 | 24 |

**Files this plan touches:** `src/scraper/providers/{vercel-ai,opencode-zen}.ts` (new), `src/scraper/collect.ts`, `config/cards/{vercel-ai,opencode-zen}.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`. (`opencode-zen` keeps its id and aliases; its Zen pay-as-you-go balance needs console cookies and is not read.)

**Live checks the human must run after setting their own key** (never run by the planning or implementing agents):
- `vercel-ai`: set `AI_GATEWAY_API_KEY` to a *team* key; the sample response in Vercel's REST reference is illustrative, so confirm `balance`, `total_used` and (if the team has a Token Pass) `token_pass.window` against the dashboard once.
- `opencode-zen`: set `OPENCODE_API_KEY` for an account with an OpenCode Go subscription. The endpoint is source-verified against two independent clients but not against a live credentialed call here; if it answers 4xx the card shows the HTTP status (oh-my-pi additionally sends an `x-opencode-session` install id — add it only if OpenCode starts rejecting the plain request).


---

### Task 1: Vercel AI Gateway credits + Token Pass window (`vercel-ai`)

**Files:**
- Create: `src/scraper/providers/vercel-ai.ts`
- Modify: `config/cards/vercel-ai.json` (full replacement, shown below)
- Modify: `src/scraper/collect.ts` (one import line + one `SCRAPERS` key)
- Modify: `.env.example`, `docs/setup.md`, `AGENTS.md`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: `planWindowBucket`, `timestampMsFrom`, `roundPct` in addition to the balance helpers; `rs*` test helpers; Plan 1 must be complete (`SCRAPERS` holds `novita` and `hyperbolic`).
- Produces: `export async function scrapeVercelAi(deps?: VercelAiScraperDeps): Promise<RawBucket[]>`; `export interface VercelAiScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number }`; declared windows `vercel-ai-5h` (optional) and `vercel-ai-balance`; `SCRAPERS['vercel-ai']`.

- [ ] **Step 1: Write the failing tests**

Append this block to the very end of `test/unit.test.ts` (it reuses the top-level imports `test`, `assert`, `SCRAPERS`, `reconcileCardWindows`, `finalizeBuckets`, `StateSchema`, `bucketStatus`, `providerAvailability`, `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, `PRIORITY`, `scraperBase` and the `rs*` helpers from Plan 1 task 1; its own `import * as …Mod` line is hoisted by ESM):

```typescript
// -----------------------------------------------------------------------------
// vercel-ai: team credits (funded backup) + Token Pass 5h plan window
// -----------------------------------------------------------------------------
import * as vercelAiMod from '../src/scraper/providers/vercel-ai.js';

const vercelUrl = 'https://ai-gateway.vercel.sh/v1/credits';
const vercelEnv = { AI_GATEWAY_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

function vercelBody(pass: unknown, balance: unknown = '95.50'): Record<string, unknown> {
  return { balance, total_used: '4.50', token_pass: pass };
}

const vercelPass = {
  remaining: '12.34',
  resets_at: '2025-12-31T00:00:00.000Z',
  window: {
    limit: '4.00',
    used: '1.25',
    started_at: '2025-12-06T00:46:40.000Z',
    resets_at: '2025-12-06T10:46:40.000Z',
  },
};

async function vercelRun(body: unknown, env: NodeJS.ProcessEnv = vercelEnv) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await vercelAiMod.scrapeVercelAi({ fetchJson, env, nowMs: () => rsNowMs });
  return { calls, res };
}

test('vercel-ai: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('vercel-ai');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'vercel-ai',
      label: 'Vercel AI Gateway',
      company: 'Vercel',
      url: 'https://vercel.com/dashboard/ai-gateway',
      website: 'https://vercel.com',
      palette: 'rose',
      order: 430,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['vercel', 'ai gateway', 'vercel ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'vercel-ai-5h', label: 'Token Pass 5h', kind: 'five_hour', tier: 'periodic_fixed', hours: 5, display: 'percent', optional: true },
    { id: 'vercel-ai-balance', label: 'AI Gateway credits', kind: 'metered', tier: 'metered', display: 'currency' },
  ]);
  assert.ok((card.notes ?? '').includes('AI_GATEWAY_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(vercelAiMod), ['scrapeVercelAi']);
  const asScraper: scraperBase.ProviderScraper = vercelAiMod.scrapeVercelAi;
  assert.equal(SCRAPERS['vercel-ai'], asScraper);
});

test('vercel-ai: credits plus a Token Pass window give a funded backup and a real plan row', async () => {
  const card = rsCard('vercel-ai');
  const { calls, res } = await vercelRun(vercelBody(vercelPass));

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, vercelUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.deepEqual(res.map((b) => b.model_id), ['vercel-ai-balance', 'vercel-ai-5h']);
  const [bal, win] = res;
  assert.equal(bal.capacity.balance_usd, 95.5);
  assert.equal(bal.capacity.backup_enabled, true);
  assert.equal(bal.notes, '$95.50 credits left · $4.50 used to date');
  // free = min(4 - 1.25, 12.34) = 2.75 of 4 -> 31.25% used (rounds to 31.3)
  assert.equal(win.tier_type, 'periodic_fixed');
  assert.equal(win.capacity.used_pct, 31.3);
  assert.equal(win.capacity.limit_window_hours, 5);
  assert.equal(win.capacity.resets_at, '2025-12-06T10:46:40.000Z');
  assert.equal(win.capacity.reset_in_seconds, 18000);
  assert.equal(win.capacity.limit_label, '$1.25 of $4.00 this window');
  assert.equal(win.notes, 'Token Pass $12.34 left this month');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  const spec = rsSpecFor(card);
  assert.equal(accountHasHeadroom(card, fin), true);
  assert.equal(usableBackup(fin.find((b) => b.model_id === 'vercel-ai-balance')!), true);
  assert.equal(nextPickEligible(spec, fin)(fin.find((b) => b.model_id === 'vercel-ai-5h')!), true);
});

test('vercel-ai: monthly pass credit caps the window headroom and owns the reset', async () => {
  const pass = { ...vercelPass, remaining: '1.00', window: { ...vercelPass.window, used: '0' } };
  const { res } = await vercelRun(vercelBody(pass));
  const win = res.find((b) => b.model_id === 'vercel-ai-5h')!;
  // free = min(4, 1) = 1 of 4 -> 75% used, and the monthly reset applies
  assert.equal(win.capacity.used_pct, 75);
  assert.equal(win.capacity.resets_at, '2025-12-31T00:00:00.000Z');
  assert.equal(win.capacity.reset_in_seconds, Math.round((Date.parse('2025-12-31T00:00:00.000Z') - rsNowMs) / 1000));

  const spent = await vercelRun(vercelBody({ ...pass, remaining: '0' }));
  assert.equal(spent.res.find((b) => b.model_id === 'vercel-ai-5h')!.capacity.used_pct, 100);
});

test('vercel-ai: idle window is reset_unknown, and no pass or no window emits only credits', async () => {
  const card = rsCard('vercel-ai');
  const idle = { ...vercelPass, window: { limit: '4.00', used: '0', started_at: null, resets_at: null } };
  const { res } = await vercelRun(vercelBody(idle));
  const win = res.find((b) => b.model_id === 'vercel-ai-5h')!;
  assert.equal(win.capacity.used_pct, 0);
  assert.equal(win.capacity.reset_unknown, true);
  assert.equal(win.capacity.reset_in_seconds, 0);
  assert.equal(win.capacity.resets_at, undefined);
  const fin = rsFinalize(card, res);
  const finWin = fin.find((b) => b.model_id === 'vercel-ai-5h')!;
  assert.equal(finWin.waste_risk, 'NONE');
  assert.equal(finWin.routing_priority, PRIORITY.UNKNOWN_RESET);

  for (const pass of [null, undefined, { remaining: '5.00', resets_at: '2025-12-31T00:00:00.000Z', window: null }]) {
    const r = await vercelRun(vercelBody(pass));
    assert.deepEqual(r.res.map((b) => b.model_id), ['vercel-ai-balance']);
    assert.deepEqual(reconcileCardWindows(card, r.res), r.res);
  }
});

test('vercel-ai: zero credits and malformed fields never become fake money or fake percentages', async () => {
  const card = rsCard('vercel-ai');
  const shape = 'Vercel AI Gateway response had no valid balance (shape changed)';
  for (const body of [vercelBody(null, 'abc'), vercelBody(null, ''), vercelBody(null, null), null, { total_used: '1' }]) {
    const { res } = await vercelRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'vercel-ai-balance');
    assert.equal(res[0].unavailable_reason, shape);
    assert.deepEqual(reconcileCardWindows(card, res), res);
  }

  // $0 credits: the wallet row is UNAVAILABLE but the healthy pass window still reports.
  const zero = await vercelRun(vercelBody(vercelPass, '0'));
  assert.deepEqual(zero.res.map((b) => [b.model_id, b.unavailable === true]), [
    ['vercel-ai-balance', true],
    ['vercel-ai-5h', false],
  ]);
  assert.equal(zero.res[0].unavailable_reason, 'Vercel AI Gateway credits balance is $0.00 — add credits to use it as backup');
  assert.equal(usableBackup(rsFinalize(card, zero.res)[0]), false);

  // Bad limit/used: unavailable on the exact window id, credits unaffected.
  const winBad = (w: Record<string, unknown>) => vercelBody({ ...vercelPass, window: { ...vercelPass.window, ...w } });
  for (const w of [{ limit: '0' }, { limit: 'abc' }, { used: '-1' }, { used: '' }, { limit: null }]) {
    const { res } = await vercelRun(winBad(w));
    assert.deepEqual(res.map((b) => [b.model_id, b.unavailable === true]), [
      ['vercel-ai-balance', false],
      ['vercel-ai-5h', true],
    ]);
    assert.equal(res[1].unavailable_reason, 'Vercel Token Pass window had invalid limit/used (shape changed)');
    assert.equal(res[1].capacity.used_pct, 0);
    rsFinalize(card, res);
  }
});

test('vercel-ai: HTTP failures collapse to one declared-id row with secret-free reasons', async () => {
  const card = rsCard('vercel-ai');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Vercel AI Gateway key rejected (HTTP 401)'],
    [rsHttpError(403), 'Vercel AI Gateway key rejected (HTTP 403)'],
    [rsHttpError(429, 9), 'Vercel AI Gateway rate limited (HTTP 429) — retry in 9s'],
    [rsHttpError(301), 'Vercel AI Gateway redirect not followed (HTTP 301)'],
    [rsHttpError(502), 'Vercel AI Gateway request failed (HTTP 502)'],
    [new Error('invalid JSON test-key-123'), 'Vercel AI Gateway request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await vercelAiMod.scrapeVercelAi({ fetchJson, env: vercelEnv, nowMs: () => rsNowMs });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'vercel-ai-balance');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('vercel-ai: numbered keys suffix both row ids per account', async () => {
  const env = {
    AI_GATEWAY_API_KEY: 'test-key-1111',
    AI_GATEWAY_API_KEY_LABEL: 'team-a',
    AI_GATEWAY_API_KEY_2: 'test-key-2222',
    AI_GATEWAY_API_KEY_LABEL_2: 'team-b',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await vercelRun(vercelBody(vercelPass), env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['vercel-ai-balance', 'team-a'],
      ['vercel-ai-5h', 'team-a'],
      ['vercel-ai-balance-2', 'team-b'],
      ['vercel-ai-5h-2', 'team-b'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('vercel-ai'), res);
});

test('vercel-ai: no key makes zero fetches and one placeholder on the declared id', async () => {
  const card = rsCard('vercel-ai');
  const { calls, res } = await vercelRun(vercelBody(vercelPass), {} as NodeJS.ProcessEnv);
  assert.equal(calls.length, 0);
  assert.equal(res.length, 1);
  assert.equal(res[0].model_id, 'vercel-ai-balance');
  assert.equal(res[0].unavailable_reason, 'set AI_GATEWAY_API_KEY (Vercel dashboard → AI Gateway → API Keys)');
  assert.deepEqual(reconcileCardWindows(card, res), res);
  rsFinalize(card, res);
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^vercel-ai:" test/unit.test.ts
~~~~

Expected: FAIL — the file cannot load (`Cannot find module … providers/vercel-ai.js` / `ERR_MODULE_NOT_FOUND`).

- [ ] **Step 3: Create the provider module**

Create `src/scraper/providers/vercel-ai.ts` with exactly:

```typescript
// =============================================================================
// Vercel AI Gateway — team credits + optional Token Pass 5-hour window
// =============================================================================
//   GET https://ai-gateway.vercel.sh/v1/credits
//   Authorization: Bearer <AI_GATEWAY_API_KEY>
//   → { balance: "95.50", total_used: "4.50",
//       token_pass: null | { remaining: "12.34", resets_at: ISO,
//         window: null | { limit: "4.00", used: "1.25", started_at: ISO|null, resets_at: ISO|null } } }
//
// Every amount is a decimal USD string (Vercel REST reference). `balance` is the
// team's prepaid AI Gateway Credits and excludes Token Pass credit; once the
// pass (or its 5h window) is spent, requests draw on that balance — so the
// balance is the funded backup and the window is the plan row.
//
// The window's free headroom is min(limit - used, pass.remaining): with $1 left
// for the month, at most 25% of a $4 window is really available (monthly reset
// then applies). An idle window has no reset time yet -> reset_unknown. A zero
// balance is an UNAVAILABLE row so an empty wallet cannot win next_pick.
// Reasons never interpolate err.message or the upstream body.
// =============================================================================

import {
  accountModelSuffix,
  httpJsonMeta,
  keyAccountName,
  keyedAccounts,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';

const CREDITS_URL = 'https://ai-gateway.vercel.sh/v1/credits';
const BALANCE_ID = 'vercel-ai-balance';
const PASS_ID = 'vercel-ai-5h';
const NAME = 'Vercel AI Gateway';

export interface VercelAiScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function rec(v: unknown): Record<string, unknown> | undefined {
  return typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined;
}

function fail(id: string, label: string, reason: string, suffix: string, account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${id}${suffix}`,
    provider: 'vercel-ai',
    display_name: NAME,
    window_label: label,
    tier_type: id === PASS_ID ? 'periodic_fixed' : 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

function buildRows(root: Record<string, unknown> | undefined, nowMs: number, suffix: string, account?: string): RawBucket[] {
  const balance = strictNumber(root?.balance);
  if (root === undefined || balance === undefined) {
    return [fail(BALANCE_ID, 'AI Gateway credits', `${NAME} response had no valid balance (shape changed)`, suffix, account)];
  }
  const rows: RawBucket[] = [];
  if (balance <= 0) {
    rows.push(fail(BALANCE_ID, 'AI Gateway credits', `${NAME} credits balance is $${balance.toFixed(2)} — add credits to use it as backup`, suffix, account));
  } else {
    const used = strictNumber(root.total_used);
    rows.push(
      meteredBucket({
        provider: 'vercel-ai',
        model_id: `${BALANCE_ID}${suffix}`,
        display_name: NAME,
        window_label: 'AI Gateway credits',
        ...(account !== undefined ? { account } : {}),
        balance_usd: roundMoney(balance),
        backup_enabled: true,
        limit_label: 'Prepaid credits',
        notes: `$${balance.toFixed(2)} credits left` + (used !== undefined ? ` · $${used.toFixed(2)} used to date` : ''),
      }),
    );
  }

  const pass = rec(root.token_pass);
  const win = rec(pass?.window);
  if (pass === undefined || win === undefined) return rows;
  const limit = strictNumber(win.limit);
  const used = strictNumber(win.used);
  if (limit === undefined || limit <= 0 || used === undefined || used < 0) {
    rows.push(fail(PASS_ID, 'Token Pass 5h', 'Vercel Token Pass window had invalid limit/used (shape changed)', suffix, account));
    return rows;
  }
  const remainingRaw = strictNumber(pass.remaining);
  const remaining = remainingRaw !== undefined && remainingRaw >= 0 ? remainingRaw : undefined;
  const windowFree = Math.max(0, limit - used);
  const monthlyBinds = remaining !== undefined && remaining < windowFree;
  const free = remaining !== undefined ? Math.min(windowFree, remaining) : windowFree;
  const resetMs = timestampMsFrom(monthlyBinds ? pass.resets_at : win.resets_at);
  rows.push(
    planWindowBucket({
      provider: 'vercel-ai',
      model_id: `${PASS_ID}${suffix}`,
      display_name: NAME,
      window_label: 'Token Pass 5h',
      tier_type: 'periodic_fixed',
      ...(account !== undefined ? { account } : {}),
      used_pct: roundPct((1 - free / limit) * 100),
      limit_window_hours: 5,
      ...(resetMs !== undefined
        ? {
            reset_in_seconds: Math.max(0, Math.round((resetMs - nowMs) / 1000)),
            resets_at: new Date(resetMs).toISOString(),
          }
        : { reset_in_seconds: 0, reset_unknown: true }),
      limit_label: `$${used.toFixed(2)} of $${limit.toFixed(2)} this window`,
      ...(remaining !== undefined ? { notes: `Token Pass $${remaining.toFixed(2)} left this month` } : {}),
    }),
  );
  return rows;
}

export async function scrapeVercelAi(deps: VercelAiScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const accounts = keyedAccounts('AI_GATEWAY_API_KEY', env);
  if (accounts.length === 0) {
    return [fail(BALANCE_ID, 'AI Gateway credits', 'set AI_GATEWAY_API_KEY (Vercel dashboard → AI Gateway → API Keys)', '')];
  }

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      const { data } = await fetchJson<unknown>(CREDITS_URL, {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
      });
      out.push(...buildRows(rec(data), nowMs(), suffix, account));
    } catch (err) {
      out.push(fail(BALANCE_ID, 'AI Gateway credits', describeHttpFailure(NAME, err), suffix, account));
    }
  }
  return out;
}
```

- [ ] **Step 4: Replace the card JSON and register the scraper**

Replace the full contents of `config/cards/vercel-ai.json` with:

```json
{
  "id": "vercel-ai",
  "label": "Vercel AI Gateway",
  "company": "Vercel",
  "url": "https://vercel.com/dashboard/ai-gateway",
  "website": "https://vercel.com",
  "palette": "rose",
  "order": 430,
  "aliases": [
    "vercel",
    "ai gateway",
    "vercel ai"
  ],
  "shown": false,
  "windows": [
    {
      "id": "vercel-ai-5h",
      "label": "Token Pass 5h",
      "kind": "five_hour",
      "tier": "periodic_fixed",
      "hours": 5,
      "display": "percent",
      "optional": true
    },
    {
      "id": "vercel-ai-balance",
      "label": "AI Gateway credits",
      "kind": "metered",
      "tier": "metered",
      "display": "currency"
    }
  ],
  "usage": {},
  "notes": "Team AI Gateway credits (funded backup) and the Token Pass 5-hour window via AI_GATEWAY_API_KEY (GET /v1/credits). No pass = no 5h row. Empty credits show UNAVAILABLE."
}
```

In `src/scraper/collect.ts`, make two single-line edits:

1. Import — replace the line
   `import { scrapeHyperbolic } from './providers/hyperbolic.js';`
   with those same two lines followed by
   `import { scrapeVercelAi } from './providers/vercel-ai.js';`
2. Registry — replace the line
   `  'hyperbolic': scrapeHyperbolic,`
   with that line followed by
   `  'vercel-ai': scrapeVercelAi,`
   (the new key goes immediately before the closing `};` of `SCRAPERS`).

- [ ] **Step 5: Docs, env example and AGENTS rule (same commit)**

In `.env.example`, insert this block immediately **before** the line that starts with `# --- Qwen (Alibaba ModelStudio Token Plan)`:

~~~~markdown
# --- Vercel AI Gateway (hidden card `vercel-ai`) -----------------------------
# Team credits (funded backup) + optional Token Pass 5-hour window via
# GET ai-gateway.vercel.sh/v1/credits. Use a team AI Gateway key.
# Multi-account (one key per team): AI_GATEWAY_API_KEY_2, AI_GATEWAY_API_KEY_LABEL, ...
AI_GATEWAY_API_KEY=

~~~~

In `docs/setup.md`, insert this single table row immediately **before** the row that starts with `| `qwen` | Qwen | *no public API*` (inside the "Tracked cards and their credentials" table):

~~~~markdown
| `vercel-ai` | Vercel AI Gateway | Team credits (funded backup) + Token Pass 5-hour window when the team has one (hidden card, `shown: false`) | `AI_GATEWAY_API_KEY` (a team AI Gateway key) | `ai-gateway.vercel.sh/v1/credits` |
~~~~

In `docs/setup.md`, insert this section immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### Vercel AI Gateway — team credits and Token Pass (`vercel-ai`)

`GET https://ai-gateway.vercel.sh/v1/credits` returns decimal USD strings:
`balance` (prepaid AI Gateway Credits, excluding Token Pass credit) becomes the
funded-backup metered row, and an active Token Pass `window` (fixed 5 hours,
$5/month pass) becomes the `Token Pass 5h` plan row. The window's free headroom is
`min(limit - used, pass.remaining)` — with $1 left for the month at most 25% of a
$4 window is really available, and the monthly reset then applies. An idle window
has no reset time yet, so it reports `reset unknown`. Once the pass is spent,
requests draw on the credits balance. Zero credits show UNAVAILABLE. A team without
a pass simply has no 5h row.

```bash
AI_GATEWAY_API_KEY=
```

~~~~

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **Vercel AI Gateway (`vercel-ai`) window headroom is capped by the pass.** `GET ai-gateway.vercel.sh/v1/credits` (Bearer `AI_GATEWAY_API_KEY[_n]`) returns decimal USD STRINGS. `balance` → funded-backup `vercel-ai-balance` (`backup_enabled: true`; `<= 0` → declared-id unavailable). `token_pass.window` → optional `vercel-ai-5h` (`periodic_fixed`, 5h): `used_pct = 1 - min(limit - used, remaining) / limit`, reset = `window.resets_at` (or `token_pass.resets_at` when the monthly remainder binds); idle window (no `resets_at`) → `reset_unknown: true`. Bad limit/used → unavailable on `vercel-ai-5h`.
~~~~

- [ ] **Step 6: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^vercel-ai:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 8` and `ℹ fail 0`
- full run: `ℹ tests 219`, `ℹ pass 219`, `ℹ fail 0` (197 baseline + 22 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`
- `Object.keys(SCRAPERS).length` is now **23** (checked by the later `scraperless audit` test once the series is finished; each task only asserts its own registration)

- [ ] **Step 7: Commit**

Stage exactly these paths (never `data/`, `.env` or any file not listed here):

~~~~bash
git add src/scraper/providers/vercel-ai.ts config/cards/vercel-ai.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(vercel-ai): add credits and Token Pass window scraper"
~~~~

### Task 2: OpenCode Go plan windows on the Zen card (`opencode-zen`)

**Files:**
- Create: `src/scraper/providers/opencode-zen.ts`
- Modify: `config/cards/opencode-zen.json` (full replacement, shown below)
- Modify: `src/scraper/collect.ts` (one import line + one `SCRAPERS` key)
- Modify: `.env.example`, `docs/setup.md`, `AGENTS.md`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: `HttpError`, `planWindowBucket`, `timestampMsFrom`, `strictNumber` from `base.ts`; `describeHttpFailure`; `rs*` test helpers.
- Produces: `export async function scrapeOpenCodeZen(deps?: OpenCodeZenScraperDeps): Promise<RawBucket[]>`; `export interface OpenCodeZenScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number }`; declared optional windows `opencode-zen-5h|weekly|monthly`; undeclared placeholder `opencode-go-usage[-n]`; `SCRAPERS['opencode-zen']`.

- [ ] **Step 1: Write the failing tests**

Append this block to the very end of `test/unit.test.ts` (it reuses the top-level imports `test`, `assert`, `SCRAPERS`, `reconcileCardWindows`, `finalizeBuckets`, `StateSchema`, `bucketStatus`, `providerAvailability`, `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, `PRIORITY`, `scraperBase` and the `rs*` helpers from Plan 1 task 1; its own `import * as …Mod` line is hoisted by ESM):

```typescript
// -----------------------------------------------------------------------------
// opencode-zen: OpenCode Go 5h / weekly / monthly USED-percent windows
// -----------------------------------------------------------------------------
import * as openCodeZenMod from '../src/scraper/providers/opencode-zen.js';

const openCodeUrl = 'https://opencode.ai/zen/go/v1/usage';
const openCodeEnv = { OPENCODE_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

function openCodeBody(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    usage: {
      rolling: { status: 'ok', percent: 12, resetsAt: '2025-12-06T09:46:40.000Z' },
      weekly: { status: 'ok', percent: 40, resetsAt: '2025-12-10T05:46:40.000Z' },
      monthly: { status: 'ok', percent: 7, resetsAt: '2026-01-02T05:46:40.000Z' },
      ...overrides,
    },
  };
}

async function openCodeRun(body: unknown, env: NodeJS.ProcessEnv = openCodeEnv) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await openCodeZenMod.scrapeOpenCodeZen({ fetchJson, env, nowMs: () => rsNowMs });
  return { calls, res };
}

test('opencode-zen: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('opencode-zen');
  assert.deepEqual(
    {
      id: card.id,
      label: card.label,
      company: card.company,
      url: card.url,
      website: card.website,
      palette: card.palette,
      order: card.order,
      shown: card.shown,
    },
    {
      id: 'opencode-zen',
      label: 'OpenCode Zen',
      company: 'OpenCode',
      url: 'https://opencode.ai/',
      website: 'https://opencode.ai',
      palette: 'orange',
      order: 410,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['opencode', 'opencode zen', 'zen']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'opencode-zen-5h', label: '5 hour', kind: 'five_hour', tier: 'rolling_window', hours: 5, display: 'percent', optional: true },
    { id: 'opencode-zen-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, display: 'percent', optional: true },
    { id: 'opencode-zen-monthly', label: 'Monthly', kind: 'monthly', tier: 'periodic_fixed', display: 'percent', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('OPENCODE_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(openCodeZenMod), ['scrapeOpenCodeZen']);
  const asScraper: scraperBase.ProviderScraper = openCodeZenMod.scrapeOpenCodeZen;
  assert.equal(SCRAPERS['opencode-zen'], asScraper);
});

test('opencode-zen: healthy windows carry USED percent, server resets and fixed hours', async () => {
  const card = rsCard('opencode-zen');
  const { calls, res } = await openCodeRun(openCodeBody());

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, openCodeUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), {
    Authorization: 'Bearer test-key-123',
    Accept: 'application/json',
    'User-Agent': 'llmquota',
  });

  assert.deepEqual(
    res.map((b) => [b.model_id, b.tier_type, b.capacity.used_pct, b.capacity.reset_in_seconds, b.capacity.limit_window_hours]),
    [
      ['opencode-zen-5h', 'rolling_window', 12, 14400, 5],
      ['opencode-zen-weekly', 'periodic_fixed', 40, 345600, 168],
      ['opencode-zen-monthly', 'periodic_fixed', 7, 2_332_800, undefined],
    ],
  );
  assert.equal(res[0].capacity.resets_at, '2025-12-06T09:46:40.000Z');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(accountHasHeadroom(card, fin), true);
  assert.ok(fin.every((b) => nextPickEligible(rsSpecFor(card), fin)(b)));
  assert.equal(providerAvailability(card, fin), 'available');
});

test('opencode-zen: rate-limited status forces 100% and a drained 5h gates the account', async () => {
  const card = rsCard('opencode-zen');
  const body = openCodeBody({ rolling: { status: 'rate-limited', percent: 63, resetsAt: '2025-12-06T09:46:40.000Z' } });
  const { res } = await openCodeRun(body);
  assert.equal(res[0].capacity.used_pct, 100);
  assert.equal(res[0].notes, 'OpenCode reports this window as rate-limited');
  const fin = rsFinalize(card, res);
  assert.equal(accountHasHeadroom(card, fin), false);
  assert.ok(fin.every((b) => b.routing_priority === PRIORITY.EXHAUSTED));
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[1]), false);
});

test('opencode-zen: a malformed window is UNAVAILABLE on its own id and never a fake bar', async () => {
  const card = rsCard('opencode-zen');
  const bad: unknown[] = [
    { status: 'ok', percent: 'abc', resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: '', resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: 101, resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: -1, resetsAt: '2025-12-10T05:46:40.000Z' },
    { status: 'ok', percent: 40, resetsAt: 'not-a-date' },
    { status: 'ok', percent: 40 },
    { status: 'paused', percent: 40, resetsAt: '2025-12-10T05:46:40.000Z' },
    null,
  ];
  for (const weekly of bad) {
    const { res } = await openCodeRun(openCodeBody({ weekly }));
    assert.deepEqual(res.map((b) => [b.model_id, b.unavailable === true]), [
      ['opencode-zen-5h', false],
      ['opencode-zen-weekly', true],
      ['opencode-zen-monthly', false],
    ]);
    assert.equal(res[1].unavailable_reason, 'OpenCode Weekly window missing or malformed (shape changed)');
    assert.equal(res[1].capacity.used_pct, 0);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('opencode-zen: request failures and a missing usage object give ONE undeclared placeholder', async () => {
  const card = rsCard('opencode-zen');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'OpenCode key rejected (HTTP 401)'],
    [rsHttpError(403), 'OpenCode key rejected (HTTP 403) — usage windows need an OpenCode Go subscription'],
    [rsHttpError(429, 3), 'OpenCode rate limited (HTTP 429) — retry in 3s'],
    [rsHttpError(302), 'OpenCode redirect not followed (HTTP 302)'],
    [rsHttpError(500), 'OpenCode request failed (HTTP 500)'],
    [new Error('invalid JSON test-key-123'), 'OpenCode request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await openCodeZenMod.scrapeOpenCodeZen({ fetchJson, env: openCodeEnv, nowMs: () => rsNowMs });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'opencode-go-usage');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res, 'placeholder must suppress synthesized rows');
    rsFinalize(card, res);
  }
  for (const body of [{}, { usage: null }, { usage: [] }, null]) {
    const { res } = await openCodeRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'opencode-go-usage');
    assert.equal(res[0].unavailable_reason, 'OpenCode response had no usage object (shape changed)');
  }
});

test('opencode-zen: numbered keys suffix every id and no key makes zero fetches', async () => {
  const env = {
    OPENCODE_API_KEY: 'test-key-1111',
    OPENCODE_API_KEY_2: 'test-key-2222',
    OPENCODE_API_KEY_LABEL_2: 'team',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await openCodeRun(openCodeBody(), env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['opencode-zen-5h', 'key ····1111'],
      ['opencode-zen-weekly', 'key ····1111'],
      ['opencode-zen-monthly', 'key ····1111'],
      ['opencode-zen-5h-2', 'team'],
      ['opencode-zen-weekly-2', 'team'],
      ['opencode-zen-monthly-2', 'team'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('opencode-zen'), res);

  const none = await openCodeRun(openCodeBody(), {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res.length, 1);
  assert.equal(none.res[0].model_id, 'opencode-go-usage');
  assert.equal(
    none.res[0].unavailable_reason,
    'set OPENCODE_API_KEY (opencode.ai → Zen → API Keys; needs an OpenCode Go subscription)',
  );
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^opencode-zen:" test/unit.test.ts
~~~~

Expected: FAIL — the file cannot load (`Cannot find module … providers/opencode-zen.js` / `ERR_MODULE_NOT_FOUND`).

- [ ] **Step 3: Create the provider module**

Create `src/scraper/providers/opencode-zen.ts` with exactly:

```typescript
// =============================================================================
// OpenCode Zen card — OpenCode Go subscription windows (5h / weekly / monthly)
// =============================================================================
//   GET https://opencode.ai/zen/go/v1/usage
//   Authorization: Bearer <OPENCODE_API_KEY>
//   → { usage: { rolling|weekly|monthly: { status: "ok"|"rate-limited",
//                                          percent: 0..100 (USED, floored int),
//                                          resetsAt: ISO } } }
//
// Source-verified against two independent clients (oh-my-pi's opencode-go usage
// provider and CodexBar's OpenCodeGoUsageFetcher); the account endpoint lives on
// /zen/go even though inference does not. `percent` is already USED percent and
// `resetsAt` is computed server-side (the monthly window anchors on the
// subscription anniversary, so it declares no fixed hours). A key without a Go
// subscription gets 403. Pay-as-you-go Zen balance has no key-authenticated
// endpoint (console session only), so it is deliberately not read.
//
// Any request-level failure returns ONE undeclared placeholder
// (`opencode-go-usage`) so reconcileCardWindows adds no duplicate rows; a
// malformed single window is UNAVAILABLE on that window's own declared id.
// =============================================================================

import {
  HttpError,
  accountModelSuffix,
  httpJsonMeta,
  keyAccountName,
  keyedAccounts,
  planWindowBucket,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';

const USAGE_URL = 'https://opencode.ai/zen/go/v1/usage';
const NAME = 'OpenCode';

const WINDOWS = [
  { key: 'rolling', id: 'opencode-zen-5h', label: '5 hour', tier: 'rolling_window', hours: 5 },
  { key: 'weekly', id: 'opencode-zen-weekly', label: 'Weekly', tier: 'periodic_fixed', hours: 168 },
  { key: 'monthly', id: 'opencode-zen-monthly', label: 'Monthly', tier: 'periodic_fixed', hours: undefined },
] as const;

export interface OpenCodeZenScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function rec(v: unknown): Record<string, unknown> | undefined {
  return typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined;
}

function placeholder(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `opencode-go-usage${suffix}`,
    provider: 'opencode-zen',
    display_name: 'OpenCode Go',
    window_label: 'Go plan usage',
    tier_type: 'rolling_window',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

function parseWindows(data: unknown, nowMs: number, suffix: string, account?: string): RawBucket[] {
  const usage = rec(rec(data)?.usage);
  if (usage === undefined) return [placeholder('OpenCode response had no usage object (shape changed)', suffix, account)];
  return WINDOWS.map((w) => {
    const raw = rec(usage[w.key]);
    const percent = strictNumber(raw?.percent);
    const resetMs = timestampMsFrom(raw?.resetsAt);
    const status = raw?.status;
    if (percent === undefined || percent < 0 || percent > 100 || resetMs === undefined || (status !== 'ok' && status !== 'rate-limited')) {
      return unavailableBucket({
        model_id: `${w.id}${suffix}`,
        provider: 'opencode-zen',
        display_name: 'OpenCode Go',
        window_label: w.label,
        tier_type: w.tier,
        reason: `OpenCode ${w.label} window missing or malformed (shape changed)`,
        ...(account !== undefined ? { account } : {}),
      });
    }
    return planWindowBucket({
      provider: 'opencode-zen',
      model_id: `${w.id}${suffix}`,
      display_name: 'OpenCode Go',
      window_label: w.label,
      tier_type: w.tier,
      ...(account !== undefined ? { account } : {}),
      used_pct: status === 'rate-limited' ? 100 : percent,
      reset_in_seconds: Math.max(0, Math.round((resetMs - nowMs) / 1000)),
      resets_at: new Date(resetMs).toISOString(),
      ...(w.hours !== undefined ? { limit_window_hours: w.hours } : {}),
      ...(status === 'rate-limited' ? { notes: 'OpenCode reports this window as rate-limited' } : {}),
    });
  });
}

export async function scrapeOpenCodeZen(deps: OpenCodeZenScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const accounts = keyedAccounts('OPENCODE_API_KEY', env);
  if (accounts.length === 0) return [placeholder('set OPENCODE_API_KEY (opencode.ai → Zen → API Keys; needs an OpenCode Go subscription)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      const { data } = await fetchJson<unknown>(USAGE_URL, {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json', 'User-Agent': 'llmquota' },
      });
      out.push(...parseWindows(data, nowMs(), suffix, account));
    } catch (err) {
      const reason =
        err instanceof HttpError && err.status === 403
          ? `${NAME} key rejected (HTTP 403) — usage windows need an OpenCode Go subscription`
          : describeHttpFailure(NAME, err);
      out.push(placeholder(reason, suffix, account));
    }
  }
  return out;
}
```

- [ ] **Step 4: Replace the card JSON and register the scraper**

Replace the full contents of `config/cards/opencode-zen.json` with:

```json
{
  "id": "opencode-zen",
  "label": "OpenCode Zen",
  "company": "OpenCode",
  "url": "https://opencode.ai/",
  "website": "https://opencode.ai",
  "palette": "orange",
  "order": 410,
  "aliases": [
    "opencode",
    "opencode zen",
    "zen"
  ],
  "shown": false,
  "windows": [
    {
      "id": "opencode-zen-5h",
      "label": "5 hour",
      "kind": "five_hour",
      "tier": "rolling_window",
      "hours": 5,
      "display": "percent",
      "optional": true
    },
    {
      "id": "opencode-zen-weekly",
      "label": "Weekly",
      "kind": "weekly",
      "tier": "periodic_fixed",
      "hours": 168,
      "display": "percent",
      "optional": true
    },
    {
      "id": "opencode-zen-monthly",
      "label": "Monthly",
      "kind": "monthly",
      "tier": "periodic_fixed",
      "display": "percent",
      "optional": true
    }
  ],
  "usage": {},
  "notes": "OpenCode Go subscription windows (5h/weekly/monthly) via OPENCODE_API_KEY (GET opencode.ai/zen/go/v1/usage). Pay-as-you-go Zen balance needs a console session and is not read."
}
```

In `src/scraper/collect.ts`, make two single-line edits:

1. Import — replace the line
   `import { scrapeVercelAi } from './providers/vercel-ai.js';`
   with those same two lines followed by
   `import { scrapeOpenCodeZen } from './providers/opencode-zen.js';`
2. Registry — replace the line
   `  'vercel-ai': scrapeVercelAi,`
   with that line followed by
   `  'opencode-zen': scrapeOpenCodeZen,`
   (the new key goes immediately before the closing `};` of `SCRAPERS`).

- [ ] **Step 5: Docs, env example and AGENTS rule (same commit)**

In `.env.example`, insert this block immediately **before** the line that starts with `# --- Qwen (Alibaba ModelStudio Token Plan)`:

~~~~markdown
# --- OpenCode Zen card (hidden card `opencode-zen`) --------------------------
# OpenCode GO subscription windows (5h / weekly / monthly USED %) via
# GET opencode.ai/zen/go/v1/usage. Needs a Go subscription (403 otherwise).
# Pay-as-you-go Zen balance needs a console session and is NOT read.
# Multi-account: OPENCODE_API_KEY_2, OPENCODE_API_KEY_LABEL, ...
OPENCODE_API_KEY=

~~~~

In `docs/setup.md`, insert this single table row immediately **before** the row that starts with `| `qwen` | Qwen | *no public API*` (inside the "Tracked cards and their credentials" table):

~~~~markdown
| `opencode-zen` | OpenCode Zen | OpenCode Go subscription 5h + weekly + monthly percent windows (hidden card, `shown: false`) | `OPENCODE_API_KEY` (opencode.ai → Zen → API Keys; Go plan required) | `opencode.ai/zen/go/v1/usage` |
~~~~

In `docs/setup.md`, insert this section immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### OpenCode — Go subscription windows (`opencode-zen`)

`GET https://opencode.ai/zen/go/v1/usage` with the OpenCode API key returns
`usage.rolling`, `usage.weekly` and `usage.monthly`, each `{ status, percent,
resetsAt }` — `percent` is already **used** percent and `resetsAt` is computed
server-side (the monthly window anchors on the subscription anniversary). They
become the 5 hour, Weekly and Monthly plan rows; a `rate-limited` status forces
100%. A key without an OpenCode Go subscription gets 403 and the card shows one
UNAVAILABLE row. The pay-as-you-go Zen balance has no key-authenticated endpoint
(console session only) and is deliberately not read. The endpoint is source-verified
against two independent clients; if OpenCode starts requiring extra headers the card
will show an HTTP-status reason.

```bash
OPENCODE_API_KEY=
```

~~~~

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **OpenCode (`opencode-zen`) reads Go-plan windows, not the Zen wallet.** `GET opencode.ai/zen/go/v1/usage` (Bearer `OPENCODE_API_KEY[_n]`) → `usage.{rolling,weekly,monthly}` each `{ status: ok|rate-limited, percent (USED 0–100), resetsAt ISO }`. Windows `opencode-zen-{5h,weekly,monthly}` are all optional; request-level failure → ONE undeclared `opencode-go-usage[-n]` placeholder, a malformed single window → unavailable on its own declared id; `rate-limited` → 100. Monthly declares no `hours`. Zen pay-as-you-go balance needs console cookies — never read.
~~~~

- [ ] **Step 6: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^opencode-zen:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 6` and `ℹ fail 0`
- full run: `ℹ tests 225`, `ℹ pass 225`, `ℹ fail 0` (197 baseline + 28 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`
- `Object.keys(SCRAPERS).length` is now **24** (checked by the later `scraperless audit` test once the series is finished; each task only asserts its own registration)

- [ ] **Step 7: Commit**

Stage exactly these paths (never `data/`, `.env` or any file not listed here):

~~~~bash
git add src/scraper/providers/opencode-zen.ts config/cards/opencode-zen.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(opencode-zen): add OpenCode Go plan-window scraper"
~~~~
