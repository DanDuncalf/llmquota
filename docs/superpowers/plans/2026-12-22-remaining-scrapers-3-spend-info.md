# Remaining Scrapers — Plan 3: Month-To-Date Spend INFO Rows Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give `together`, `fireworks` and `huggingface` honest spend-only INFO rows (no balance exists to report) behind one tiny shared TTL memo.

**Architecture:** These three billing endpoints report spend that lags real usage, with no balance or limit, so each emits one `infoBucket` count (`INFO` chip, never routable capacity) and is memoized for 5 minutes (failures 1 minute, longer after a 429 `Retry-After`) by a ~35-line `ttl-cache.ts` created in task 1.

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
- **Requires Plans 1–2 complete.** Start from 24 `SCRAPERS` keys and 225 passing tests.
- Spend-only rows are `infoBucket` (`info_only: true`, `balance_count` = USD rounded to 2 dp with a unit label). They must satisfy `bucketStatus === 'info'`, `providerAvailability === 'info'`, `nextPickEligible === false`, `usableBackup === false` and `accountHasHeadroom(card, rows) === accountHasHeadroom(card, [])`.

---

## Plan Notes and File Structure

**Series order (run back to back, in this order):** Plan 1 (balances) → Plan 2 (plan windows) → Plan 3 (spend INFO rows) → Plan 4 (audit). Plan 3 starts from **24** keys / **225** tests and ends with **27** keys (`together`, `fireworks`, `huggingface`) and **246** tests.

**Cumulative counters for this plan** (tests = `npm test` total; keys = `Object.keys(SCRAPERS).length`):

| After task | Tests | `SCRAPERS` keys |
|---|---|---|
| 1 (ttl-cache) | 227 | 24 |
| 2 (together) | 233 | 25 |
| 3 (fireworks) | 240 | 26 |
| 4 (huggingface) | 246 | 27 |

**Files this plan touches:** `src/scraper/providers/{ttl-cache,together,fireworks,huggingface}.ts` (new), `src/scraper/collect.ts`, `config/cards/{together,fireworks,huggingface}.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`.

**Live checks the human must run after setting their own key** (never run by the planning or implementing agents):
- `together`: needs a *project* API key (an org key is a different route). After setting it, confirm the month-to-date total against the Billing page — note the endpoint reports through yesterday (UTC).
- `fireworks`: if your key sees one account it is auto-discovered; with several accounts set `FIREWORKS_ACCOUNT_SLUG` (`firectl whoami` shows it). Compare the 30-day total with app.fireworks.ai → Billing.
- `huggingface`: the `usage-v2` response is undocumented upstream (fields verified from CodexBar's plugin). Fine-grained tokens need Billing read. If the card shows the "shape changed" reason, run the request once by hand and compare `usage.inferenceProviders`.


---

### Task 1: Shared TTL memo for the spend scrapers (`ttl-cache.ts`)

**Files:**
- Create: `src/scraper/providers/ttl-cache.ts`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: `HttpError` from `base.ts`; test helper `rsHttpError` (Plan 1 task 1).
- Produces: `SPEND_CACHE_TTL_MS = 300_000`, `FAILURE_CACHE_TTL_MS = 60_000`, `interface TtlEntry<T>`, `type TtlCache<T> = Map<string, TtlEntry<T>>`, `hashKey(secret: string): string`, `failureTtlMs(err: unknown): number`, `memoTtl<T>(cache, key, nowMs, compute: () => Promise<{ value: T; ttlMs: number }>): Promise<T>`. Used by `together`, `fireworks` and `huggingface` — three billing endpoints that lag real usage by up to an hour and should not be hit every `SCRAPE_INTERVAL`.

- [ ] **Step 1: Write the failing tests**

Append to the end of `test/unit.test.ts`:

```typescript
// -----------------------------------------------------------------------------
// ttl-cache: shared memo for the month-to-date spend scrapers
// -----------------------------------------------------------------------------
import * as ttlCacheMod from '../src/scraper/providers/ttl-cache.js';

test('ttl-cache: memoTtl reuses a value until it expires, per key', async () => {
  const cache: ttlCacheMod.TtlCache<string> = new Map();
  let n = 0;
  const compute = (ttlMs: number) => async () => ({ value: `v${++n}`, ttlMs });
  assert.equal(await ttlCacheMod.memoTtl(cache, 'a', 1000, compute(500)), 'v1');
  assert.equal(await ttlCacheMod.memoTtl(cache, 'a', 1499, compute(500)), 'v1');
  assert.equal(await ttlCacheMod.memoTtl(cache, 'b', 1499, compute(500)), 'v2');
  assert.equal(await ttlCacheMod.memoTtl(cache, 'a', 1500, compute(500)), 'v3');
  assert.equal(n, 3);
});

test('ttl-cache: failureTtlMs honors a longer Retry-After and hashKey never echoes the secret', () => {
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(401)), 60_000);
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(429)), 60_000);
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(429, 30)), 60_000);
  assert.equal(ttlCacheMod.failureTtlMs(rsHttpError(429, 600)), 600_000);
  assert.equal(ttlCacheMod.failureTtlMs(new Error('boom')), 60_000);
  assert.equal(ttlCacheMod.SPEND_CACHE_TTL_MS, 300_000);
  const h = ttlCacheMod.hashKey('test-key-123');
  assert.match(h, /^[0-9a-f]{16}$/);
  assert.equal(h, ttlCacheMod.hashKey('test-key-123'));
  assert.notEqual(h, ttlCacheMod.hashKey('test-key-124'));
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^ttl-cache:" test/unit.test.ts
~~~~

Expected: FAIL — `Cannot find module … providers/ttl-cache.js`.

- [ ] **Step 3: Create `ttl-cache.ts`**

```typescript
// =============================================================================
// Tiny TTL memo for slow-moving billing endpoints
// =============================================================================
// Spend/billing reports (Together, Fireworks, Hugging Face) lag real usage by up
// to an hour and are not meant to be polled every SCRAPE_INTERVAL. `memoTtl`
// keeps the last computed value per key (a credential hash, never the secret
// itself) for `ttlMs`; callers pick a long TTL for success and a short one for
// failure. `nowMs` is injected so tests never sleep.
// =============================================================================

import { createHash } from 'node:crypto';
import { HttpError } from './base.js';

export const SPEND_CACHE_TTL_MS = 300_000;
export const FAILURE_CACHE_TTL_MS = 60_000;

export interface TtlEntry<T> {
  value: T;
  expiresAtMs: number;
}
export type TtlCache<T> = Map<string, TtlEntry<T>>;

/** Short non-reversible cache key for a credential. */
export function hashKey(secret: string): string {
  return createHash('sha256').update(secret).digest('hex').slice(0, 16);
}

/** Cache TTL after a failure: one minute, or the provider's Retry-After when longer. */
export function failureTtlMs(err: unknown): number {
  const wait = err instanceof HttpError && err.status === 429 ? err.retryAfterSeconds : undefined;
  return wait !== undefined && wait * 1000 > FAILURE_CACHE_TTL_MS ? wait * 1000 : FAILURE_CACHE_TTL_MS;
}

export async function memoTtl<T>(
  cache: TtlCache<T>,
  key: string,
  nowMs: number,
  compute: () => Promise<{ value: T; ttlMs: number }>,
): Promise<T> {
  const hit = cache.get(key);
  if (hit !== undefined && nowMs < hit.expiresAtMs) return hit.value;
  const { value, ttlMs } = await compute();
  cache.set(key, { value, expiresAtMs: nowMs + ttlMs });
  return value;
}
```

- [ ] **Step 4: Run the verification gates**

~~~~bash
npx tsx --test --test-name-pattern="^ttl-cache:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected: focused `ℹ pass 2`, `ℹ fail 0`; full `ℹ tests 227`, `ℹ pass 227`, `ℹ fail 0`; typecheck clean; `cards: 47 (<n> shown)`, no `warn`, `cards:check OK`. `SCRAPERS` is unchanged (24 keys).

- [ ] **Step 5: Commit**

~~~~bash
git add src/scraper/providers/ttl-cache.ts test/unit.test.ts
git commit -m "feat(scrapers): add tiny TTL memo for billing-spend scrapers"
~~~~

### Task 2: Together AI month-to-date spend (`together`)

**Files:**
- Create: `src/scraper/providers/together.ts`
- Modify: `config/cards/together.json` (full replacement, shown below)
- Modify: `src/scraper/collect.ts` (one import line + one `SCRAPERS` key)
- Modify: `.env.example`, `docs/setup.md`, `AGENTS.md`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: `infoBucket`, `HttpError`, `roundMoney`, `strictNumber`; `memoTtl`, `hashKey`, `failureTtlMs`, `SPEND_CACHE_TTL_MS`, `TtlCache` from `ttl-cache.ts` (Plan 3 task 1); `rs*` helpers.
- Produces: `export async function scrapeTogether(deps?: TogetherScraperDeps): Promise<RawBucket[]>`; `export interface TogetherScraperDeps { fetchJson?; env?; nowMs?; cache?: TtlCache<RawBucket[]> }`; declared optional window `together-spend`; `SCRAPERS['together']`.

- [ ] **Step 1: Write the failing tests**

Append this block to the very end of `test/unit.test.ts` (it reuses the top-level imports `test`, `assert`, `SCRAPERS`, `reconcileCardWindows`, `finalizeBuckets`, `StateSchema`, `bucketStatus`, `providerAvailability`, `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, `PRIORITY`, `scraperBase` and the `rs*` helpers from Plan 1 task 1; its own `import * as …Mod` line is hoisted by ESM):

```typescript
// -----------------------------------------------------------------------------
// together: month-to-date spend as an INFO row (no balance exposed)
// -----------------------------------------------------------------------------
import * as togetherMod from '../src/scraper/providers/together.js';

const togetherUrl = 'https://api.together.ai/v1/billing/usage?month=2025-12&granularity=day&limit=1000';
const togetherEnv = { TOGETHER_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

function togetherBody(extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    object: 'list',
    currency: 'USD',
    next_cursor: null,
    data: [
      {
        date: '2025-12-04',
        line_items: [
          { type: 'usage', cost: '1.25', applied_credit: { type: 'PREPAID' } },
          { type: 'usage', cost: '0.50' },
        ],
      },
      { date: '2025-12-05', line_items: [{ type: 'fixed', cost: '2.00' }] },
    ],
    ...extra,
  };
}

async function togetherRun(body: unknown, env: NodeJS.ProcessEnv = togetherEnv, cache?: ttlCacheMod.TtlCache<scraperBase.RawBucket[]>) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await togetherMod.scrapeTogether({ fetchJson, env, nowMs: () => rsNowMs, cache: cache ?? new Map() });
  return { calls, res };
}

test('together: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('together');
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
      id: 'together',
      label: 'Together AI',
      company: 'Together',
      url: 'https://api.together.xyz/settings/billing',
      website: 'https://www.together.ai',
      palette: 'rose',
      order: 210,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['together', 'togetherai', 'together ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'together-spend', label: 'Month-to-date spend', kind: 'other', tier: 'metered', display: 'note', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('TOGETHER_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(togetherMod), ['scrapeTogether']);
  const asScraper: scraperBase.ProviderScraper = togetherMod.scrapeTogether;
  assert.equal(SCRAPERS['together'], asScraper);
});

test('together: line-item costs sum into a non-routing INFO row with the exact request', async () => {
  const card = rsCard('together');
  const { calls, res } = await togetherRun(togetherBody());

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, togetherUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'together-spend');
  assert.equal(row.info_only, true);
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.capacity.balance_count, 3.75);
  assert.equal(row.capacity.balance_unit_label, 'USD spent this month');
  assert.equal(row.capacity.backup_enabled, undefined);
  assert.equal(row.capacity.balance_usd, undefined);
  assert.equal(row.capacity.spend_usd, undefined);
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(bucketStatus(fin[0]), 'info');
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  assert.equal(usableBackup(fin[0]), false);
  assert.equal(accountHasHeadroom(card, fin), accountHasHeadroom(card, []));

  const empty = await togetherRun({ ...togetherBody(), data: [] });
  assert.equal(empty.res[0].capacity.balance_count, 0);
});

test('together: unusable reports become UNAVAILABLE, never a guessed total', async () => {
  const card = rsCard('together');
  const cases: Array<[unknown, string]> = [
    [{ ...togetherBody(), currency: 'EUR' }, 'Together billing report was not in USD (shape changed)'],
    [{ ...togetherBody(), next_cursor: 'abc' }, 'Together billing usage was paginated unexpectedly (more than 1000 windows)'],
    [{ ...togetherBody(), data: 'nope' }, 'Together billing response had no data array (shape changed)'],
    [{ ...togetherBody(), data: [{ date: 'x' }] }, 'Together billing window had no line_items (shape changed)'],
    [{ ...togetherBody(), data: [{ line_items: [{ cost: 'abc' }] }] }, 'Together billing line item had an invalid cost (shape changed)'],
    [{ ...togetherBody(), data: [{ line_items: [{ cost: '' }] }] }, 'Together billing line item had an invalid cost (shape changed)'],
    [{ ...togetherBody(), data: [{ line_items: [{ cost: '-1' }] }] }, 'Together billing line item had an invalid cost (shape changed)'],
    [null, 'Together billing response had no data array (shape changed)'],
  ];
  for (const [body, reason] of cases) {
    const { res } = await togetherRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'together-spend');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_count, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('together: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('together');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Together key rejected (HTTP 401)'],
    [rsHttpError(403), 'Together key rejected (HTTP 403) — billing usage needs a project API key'],
    [rsHttpError(429, 4), 'Together rate limited (HTTP 429) — retry in 4s'],
    [rsHttpError(308), 'Together redirect not followed (HTTP 308)'],
    [rsHttpError(404), 'Together request failed (HTTP 404)'],
    [new Error('invalid JSON test-key-123'), 'Together request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await togetherMod.scrapeTogether({ fetchJson, env: togetherEnv, nowMs: () => rsNowMs, cache: new Map() });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'together-spend');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('together: results are memoized per key and month, failures for a shorter time', async () => {
  const cache: ttlCacheMod.TtlCache<scraperBase.RawBucket[]> = new Map();
  let now = rsNowMs;
  let fail = false;
  const { calls, fetchJson } = rsFetchJson(() => {
    if (fail) throw rsHttpError(500);
    return togetherBody();
  });
  const run = () => togetherMod.scrapeTogether({ fetchJson, env: togetherEnv, nowMs: () => now, cache });
  await run();
  now += 299_000;
  await run();
  assert.equal(calls.length, 1, 'inside the 5 minute TTL: no refetch');
  now += 2_000;
  fail = true;
  const failed = await run();
  assert.equal(calls.length, 2, 'after the TTL: one refetch');
  assert.equal(failed[0].unavailable, true);
  now += 59_000;
  await run();
  assert.equal(calls.length, 2, 'failures are cached for 60 seconds');
  now += 2_000;
  fail = false;
  const healed = await run();
  assert.equal(calls.length, 3);
  assert.equal(healed[0].info_only, true);
});

test('together: numbered keys suffix ids, and no key makes zero fetches', async () => {
  const env = {
    TOGETHER_API_KEY: 'test-key-1111',
    TOGETHER_API_KEY_LABEL: 'proj-a',
    TOGETHER_API_KEY_2: 'test-key-2222',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await togetherRun(togetherBody(), env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['together-spend', 'proj-a'],
      ['together-spend-2', 'key ····2222'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('together'), res);

  const none = await togetherRun(togetherBody(), {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res[0].model_id, 'together-spend');
  assert.equal(
    none.res[0].unavailable_reason,
    'set TOGETHER_API_KEY (a project API key from api.together.ai → Settings → API Keys)',
  );
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^together:" test/unit.test.ts
~~~~

Expected: FAIL — the file cannot load (`Cannot find module … providers/together.js` / `ERR_MODULE_NOT_FOUND`).

- [ ] **Step 3: Create the provider module**

Create `src/scraper/providers/together.ts` with exactly:

```typescript
// =============================================================================
// Together AI — month-to-date spend (INFO row, no balance)
// =============================================================================
//   GET https://api.together.ai/v1/billing/usage?month=YYYY-MM&granularity=day&limit=1000
//   Authorization: Bearer <TOGETHER_API_KEY>        (a PROJECT API key)
//   → { currency: "USD", next_cursor: null|string,
//       data: [{ line_items: [{ type: "usage"|"fixed", cost: "<decimal USD string>" }] }] }
//
// Official OpenAPI (docs.together.ai/reference/billing-usage). It reports spend
// through yesterday (UTC), not a balance or a limit, so the row is an `info_only`
// count — it must never look like routable capacity. Line-item `cost` already
// includes usage covered by credits (`applied_credit` only names the credit).
// One month fits one page at day granularity (<=31 windows, limit 1000); an
// unexpected `next_cursor` is reported instead of silently under-counting.
// Results are memoized (billing lags up to 1h). Reasons never echo err.message.
// =============================================================================

import {
  HttpError,
  accountModelSuffix,
  httpJsonMeta,
  infoBucket,
  keyAccountName,
  keyedAccounts,
  roundMoney,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';
import { SPEND_CACHE_TTL_MS, failureTtlMs, hashKey, memoTtl } from './ttl-cache.js';
import type { TtlCache } from './ttl-cache.js';

const USAGE_URL = 'https://api.together.ai/v1/billing/usage';
const MODEL_ID = 'together-spend';

export interface TogetherScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  cache?: TtlCache<RawBucket[]>;
}

const defaultCache: TtlCache<RawBucket[]> = new Map();

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'together',
    display_name: 'Together AI',
    window_label: 'Month-to-date spend',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

/** Sum every line-item cost, or a reason string when the report is not trustworthy. */
function sumCosts(data: unknown): number | string {
  const root = typeof data === 'object' && data !== null ? (data as Record<string, unknown>) : undefined;
  if (root === undefined || !Array.isArray(root.data)) return 'Together billing response had no data array (shape changed)';
  if (root.currency !== 'USD') return 'Together billing report was not in USD (shape changed)';
  if (root.next_cursor !== null && root.next_cursor !== undefined) return 'Together billing usage was paginated unexpectedly (more than 1000 windows)';
  let sum = 0;
  for (const win of root.data as unknown[]) {
    const items = (win as { line_items?: unknown } | null)?.line_items;
    if (!Array.isArray(items)) return 'Together billing window had no line_items (shape changed)';
    for (const item of items) {
      const cost = strictNumber((item as { cost?: unknown } | null)?.cost);
      if (cost === undefined || cost < 0) return 'Together billing line item had an invalid cost (shape changed)';
      sum += cost;
    }
  }
  return sum;
}

export async function scrapeTogether(deps: TogetherScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const cache = deps.cache ?? defaultCache;
  const accounts = keyedAccounts('TOGETHER_API_KEY', env);
  if (accounts.length === 0) return [fail('set TOGETHER_API_KEY (a project API key from api.together.ai → Settings → API Keys)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    const now = nowMs();
    const month = new Date(now).toISOString().slice(0, 7);
    out.push(
      ...(await memoTtl(cache, `${hashKey(acct.key)}:${suffix}:${month}`, now, async () => {
        try {
          const { data } = await fetchJson<unknown>(`${USAGE_URL}?month=${month}&granularity=day&limit=1000`, {
            method: 'GET',
            redirect: 'manual',
            headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
          });
          const sum = sumCosts(data);
          if (typeof sum === 'string') return { value: [fail(sum, suffix, account)], ttlMs: failureTtlMs(undefined) };
          return {
            ttlMs: SPEND_CACHE_TTL_MS,
            value: [
              infoBucket({
                provider: 'together',
                model_id: `${MODEL_ID}${suffix}`,
                display_name: 'Together AI',
                window_label: 'Month-to-date spend',
                ...(account !== undefined ? { account } : {}),
                balance_count: roundMoney(sum, 2),
                balance_unit_label: 'USD spent this month',
                notes: `Project billing through yesterday (UTC), credit-covered usage included; Together exposes no balance (${month})`,
              }),
            ],
          };
        } catch (err) {
          const reason =
            err instanceof HttpError && err.status === 403
              ? 'Together key rejected (HTTP 403) — billing usage needs a project API key'
              : describeHttpFailure('Together', err);
          return { value: [fail(reason, suffix, account)], ttlMs: failureTtlMs(err) };
        }
      })),
    );
  }
  return out;
}
```

- [ ] **Step 4: Replace the card JSON and register the scraper**

Replace the full contents of `config/cards/together.json` with:

```json
{
  "id": "together",
  "label": "Together AI",
  "company": "Together",
  "url": "https://api.together.xyz/settings/billing",
  "website": "https://www.together.ai",
  "palette": "rose",
  "order": 210,
  "aliases": [
    "together",
    "togetherai",
    "together ai"
  ],
  "shown": false,
  "windows": [
    {
      "id": "together-spend",
      "label": "Month-to-date spend",
      "kind": "other",
      "tier": "metered",
      "display": "note",
      "optional": true
    }
  ],
  "usage": {},
  "notes": "Month-to-date spend (INFO row, no balance) via TOGETHER_API_KEY, a project key (GET /v1/billing/usage, cached 5 min). Together exposes no credit balance API."
}
```

In `src/scraper/collect.ts`, make two single-line edits:

1. Import — replace the line
   `import { scrapeOpenCodeZen } from './providers/opencode-zen.js';`
   with those same two lines followed by
   `import { scrapeTogether } from './providers/together.js';`
2. Registry — replace the line
   `  'opencode-zen': scrapeOpenCodeZen,`
   with that line followed by
   `  'together': scrapeTogether,`
   (the new key goes immediately before the closing `};` of `SCRAPERS`).

- [ ] **Step 5: Docs, env example and AGENTS rule (same commit)**

In `.env.example`, insert this block immediately **before** the line that starts with `# --- Qwen (Alibaba ModelStudio Token Plan)`:

~~~~markdown
# --- Together AI (hidden card `together`) -----------------------------------
# Month-to-date SPEND as an INFO row via GET api.together.ai/v1/billing/usage.
# Needs a PROJECT API key; Together exposes no credit balance API. Cached 5 min.
# Multi-account: TOGETHER_API_KEY_2, TOGETHER_API_KEY_LABEL, ...
TOGETHER_API_KEY=

~~~~

In `docs/setup.md`, insert this single table row immediately **before** the row that starts with `| `qwen` | Qwen | *no public API*` (inside the "Tracked cards and their credentials" table):

~~~~markdown
| `together` | Together AI | Month-to-date USD spend as an `INFO` count (no balance API; hidden card, `shown: false`) | `TOGETHER_API_KEY` (a project API key) | `api.together.ai/v1/billing/usage` |
~~~~

In `docs/setup.md`, insert this section immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### Together AI — month-to-date spend (`together`)

`GET https://api.together.ai/v1/billing/usage?month=YYYY-MM&granularity=day&limit=1000`
(project API key) returns USD line items through yesterday (UTC). The card sums
every line-item `cost` into one **INFO** count — Together exposes no balance, so
the row never becomes routable capacity, a plan bar or a next pick. A non-USD report
or an unexpected `next_cursor` shows UNAVAILABLE instead of a partial total. The
result is cached for 5 minutes (failures for 1 minute, longer after a 429
`Retry-After`).

```bash
TOGETHER_API_KEY=
```

~~~~

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **Together (`together`) is spend-only INFO.** `GET api.together.ai/v1/billing/usage?month=YYYY-MM&granularity=day&limit=1000` (Bearer project key `TOGETHER_API_KEY[_n]`): sum every `line_items[].cost` (decimal USD STRING, `applied_credit` rows included) into `infoBucket` `together-spend` (`balance_count` USD, 2 dp). Non-USD, non-null `next_cursor`, missing `line_items` or a bad/negative cost → `unavailableBucket` on that declared id. Memoized via `ttl-cache.ts` (5 min ok / 60 s failure / longer `Retry-After`).
~~~~

- [ ] **Step 6: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^together:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 6` and `ℹ fail 0`
- full run: `ℹ tests 233`, `ℹ pass 233`, `ℹ fail 0` (197 baseline + 36 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`
- `Object.keys(SCRAPERS).length` is now **25** (checked by the later `scraperless audit` test once the series is finished; each task only asserts its own registration)

- [ ] **Step 7: Commit**

Stage exactly these paths (never `data/`, `.env` or any file not listed here):

~~~~bash
git add src/scraper/providers/together.ts config/cards/together.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(together): add month-to-date spend info scraper"
~~~~

### Task 3: Fireworks AI 30-day spend (`fireworks`)

**Files:**
- Create: `src/scraper/providers/fireworks.ts`
- Modify: `config/cards/fireworks.json` (full replacement, shown below)
- Modify: `src/scraper/collect.ts` (one import line + one `SCRAPERS` key)
- Modify: `.env.example`, `docs/setup.md`, `AGENTS.md`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: Same helpers as `together` plus `FIREWORKS_ACCOUNT_SLUG[_n]` read straight from the injected `env`.
- Produces: `export async function scrapeFireworks(deps?: FireworksScraperDeps): Promise<RawBucket[]>`; `export interface FireworksScraperDeps { fetchJson?; env?; nowMs?; cache? }`; declared optional window `fireworks-spend`; `SCRAPERS['fireworks']`.

- [ ] **Step 1: Write the failing tests**

Append this block to the very end of `test/unit.test.ts` (it reuses the top-level imports `test`, `assert`, `SCRAPERS`, `reconcileCardWindows`, `finalizeBuckets`, `StateSchema`, `bucketStatus`, `providerAvailability`, `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, `PRIORITY`, `scraperBase` and the `rs*` helpers from Plan 1 task 1; its own `import * as …Mod` line is hoisted by ESM):

```typescript
// -----------------------------------------------------------------------------
// fireworks: 30-day rated spend as an INFO row (no balance exposed)
// -----------------------------------------------------------------------------
import * as fireworksMod from '../src/scraper/providers/fireworks.js';

const fireworksEnv = { FIREWORKS_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;
const fireworksSummaryUrl =
  'https://api.fireworks.ai/v1/accounts/acme/billing/summary?startTime=2025-11-06T05%3A46%3A40.000Z&endTime=2025-12-06T05%3A46%3A40.000Z';

const fireworksSummary = {
  lineItems: [
    { totalCost: { currencyCode: 'USD', units: '0', nanos: 530_000_000 } },
    { totalCost: { currencyCode: 'USD', units: '2', nanos: 250_000_000 } },
    { totalCost: { currencyCode: 'EUR', units: '99', nanos: 0 } },
    { sku: 'unrated' },
  ],
};

function fireworksRespond(opts: { accounts?: unknown; summary?: unknown } = {}) {
  return (url: string): unknown => {
    if (url === 'https://api.fireworks.ai/v1/accounts') return opts.accounts ?? { accounts: [{ name: 'accounts/acme' }] };
    if (url.startsWith('https://api.fireworks.ai/v1/accounts/') && url.includes('/billing/summary?')) {
      return opts.summary ?? fireworksSummary;
    }
    throw new Error(`unexpected url ${url}`);
  };
}

async function fireworksRun(respond: (url: string) => unknown, env: NodeJS.ProcessEnv = fireworksEnv) {
  const { calls, fetchJson } = rsFetchJson(respond);
  const res = await fireworksMod.scrapeFireworks({ fetchJson, env, nowMs: () => rsNowMs, cache: new Map() });
  return { calls, res };
}

test('fireworks: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('fireworks');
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
      id: 'fireworks',
      label: 'Fireworks AI',
      company: 'Fireworks',
      url: 'https://fireworks.ai/account/billing',
      website: 'https://fireworks.ai',
      palette: 'violet',
      order: 240,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['fireworks', 'fireworks ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'fireworks-spend', label: '30-day spend', kind: 'other', tier: 'metered', display: 'note', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('FIREWORKS_API_KEY'));
  assert.ok((card.notes ?? '').includes('FIREWORKS_ACCOUNT_SLUG'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(fireworksMod), ['scrapeFireworks']);
  const asScraper: scraperBase.ProviderScraper = fireworksMod.scrapeFireworks;
  assert.equal(SCRAPERS['fireworks'], asScraper);
});

test('fireworks: discovery then billing summary sums USD units+nanos into a non-routing INFO row', async () => {
  const card = rsCard('fireworks');
  const { calls, res } = await fireworksRun(fireworksRespond());

  assert.deepEqual(calls.map((c) => c.url), ['https://api.fireworks.ai/v1/accounts', fireworksSummaryUrl]);
  for (const c of calls) {
    assert.equal(c.init?.method, 'GET');
    assert.equal(c.init?.redirect, 'manual');
    assert.deepEqual(rsHeaders(c.init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });
  }

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'fireworks-spend');
  assert.equal(row.info_only, true);
  assert.equal(row.capacity.balance_count, 2.78);
  assert.equal(row.capacity.balance_unit_label, 'USD spent, last 30 days');
  assert.equal(row.capacity.backup_enabled, undefined);
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(bucketStatus(fin[0]), 'info');
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  assert.equal(usableBackup(fin[0]), false);
  assert.equal(accountHasHeadroom(card, fin), accountHasHeadroom(card, []));
});

test('fireworks: FIREWORKS_ACCOUNT_SLUG skips discovery, empty summary is $0, multi-account asks for a slug', async () => {
  const withSlug = { ...fireworksEnv, FIREWORKS_ACCOUNT_SLUG: ' acme ' } as NodeJS.ProcessEnv;
  const { calls, res } = await fireworksRun(fireworksRespond({ summary: {} }), withSlug);
  assert.deepEqual(calls.map((c) => c.url), [fireworksSummaryUrl]);
  assert.equal(res[0].capacity.balance_count, 0);

  const several = await fireworksRun(fireworksRespond({ accounts: { accounts: [{ name: 'accounts/a' }, { accountId: 'b' }] } }));
  assert.equal(several.calls.length, 1, 'no billing call when the account is ambiguous');
  assert.equal(several.res[0].unavailable_reason, 'Fireworks key sees several accounts — set FIREWORKS_ACCOUNT_SLUG to the one to meter');

  const none = await fireworksRun(fireworksRespond({ accounts: {} }));
  assert.equal(none.res[0].unavailable_reason, 'Fireworks key sees no accounts — check the key or set FIREWORKS_ACCOUNT_SLUG');
});

test('fireworks: unusable summaries become UNAVAILABLE, never a guessed total', async () => {
  const card = rsCard('fireworks');
  const cases: Array<[unknown, string]> = [
    [{ lineItems: 'nope' }, 'Fireworks billing summary had no lineItems array (shape changed)'],
    [{ lineItems: [{ totalCost: { currencyCode: 'EUR', units: '1', nanos: 0 } }] }, 'Fireworks billing summary had no rated USD line items (shape changed)'],
    [{ lineItems: [{ totalCost: { currencyCode: 'USD', units: 'abc', nanos: 0 } }] }, 'Fireworks billing summary had no rated USD line items (shape changed)'],
    [{ lineItems: [{ totalCost: { currencyCode: 'USD', units: '', nanos: 5 } }] }, 'Fireworks billing summary had no rated USD line items (shape changed)'],
  ];
  for (const [summary, reason] of cases) {
    const { res } = await fireworksRun(fireworksRespond({ summary }));
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'fireworks-spend');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_count, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('fireworks: HTTP failures on either call stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('fireworks');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Fireworks key rejected (HTTP 401)'],
    [rsHttpError(403), 'Fireworks key rejected (HTTP 403)'],
    [rsHttpError(429, 5), 'Fireworks rate limited (HTTP 429) — retry in 5s'],
    [rsHttpError(302), 'Fireworks redirect not followed (HTTP 302)'],
    [rsHttpError(404), 'Fireworks request failed (HTTP 404)'],
    [new Error('invalid JSON test-key-123'), 'Fireworks request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    for (const failAt of ['https://api.fireworks.ai/v1/accounts', 'billing/summary']) {
      const { fetchJson } = rsFetchJson((url) => {
        if (url.includes(failAt) && (failAt !== 'https://api.fireworks.ai/v1/accounts' || url === failAt)) throw err;
        return fireworksRespond()(url);
      });
      const res = await fireworksMod.scrapeFireworks({ fetchJson, env: fireworksEnv, nowMs: () => rsNowMs, cache: new Map() });
      assert.equal(res.length, 1);
      assert.equal(res[0].model_id, 'fireworks-spend');
      assert.equal(res[0].unavailable_reason, reason);
      assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
      assert.deepEqual(reconcileCardWindows(card, res), res);
      rsFinalize(card, res);
    }
  }
});

test('fireworks: results are memoized for 5 minutes, per key and slug', async () => {
  const cache: ttlCacheMod.TtlCache<scraperBase.RawBucket[]> = new Map();
  let now = rsNowMs;
  const { calls, fetchJson } = rsFetchJson(fireworksRespond());
  const run = (env: NodeJS.ProcessEnv = fireworksEnv) => fireworksMod.scrapeFireworks({ fetchJson, env, nowMs: () => now, cache });
  await run();
  assert.equal(calls.length, 2);
  now += 299_000;
  await run();
  assert.equal(calls.length, 2, 'inside the TTL: no refetch');
  await run({ ...fireworksEnv, FIREWORKS_ACCOUNT_SLUG: 'acme' } as NodeJS.ProcessEnv);
  assert.equal(calls.length, 3, 'a slug override is a different cache entry');
  now += 2_000;
  await run();
  assert.equal(calls.length, 5, 'after the TTL both calls repeat');
});

test('fireworks: numbered keys read per-account slugs, and no key makes zero fetches', async () => {
  const env = {
    FIREWORKS_API_KEY: 'test-key-1111',
    FIREWORKS_ACCOUNT_SLUG: 'acme',
    FIREWORKS_API_KEY_2: 'test-key-2222',
    FIREWORKS_API_KEY_LABEL_2: 'other',
    FIREWORKS_ACCOUNT_SLUG_2: 'other-co',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await fireworksRun(fireworksRespond(), env);
  assert.deepEqual(
    calls.map((c) => c.url.split('/billing')[0]),
    ['https://api.fireworks.ai/v1/accounts/acme', 'https://api.fireworks.ai/v1/accounts/other-co'],
  );
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['fireworks-spend', 'key ····1111'],
      ['fireworks-spend-2', 'other'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('fireworks'), res);

  const none = await fireworksRun(fireworksRespond(), {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res[0].model_id, 'fireworks-spend');
  assert.equal(none.res[0].unavailable_reason, 'set FIREWORKS_API_KEY (app.fireworks.ai → API Keys)');
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^fireworks:" test/unit.test.ts
~~~~

Expected: FAIL — the file cannot load (`Cannot find module … providers/fireworks.js` / `ERR_MODULE_NOT_FOUND`).

- [ ] **Step 3: Create the provider module**

Create `src/scraper/providers/fireworks.ts` with exactly:

```typescript
// =============================================================================
// Fireworks AI — last-30-days spend (INFO row, no balance)
// =============================================================================
//   GET https://api.fireworks.ai/v1/accounts                       (slug discovery)
//   GET https://api.fireworks.ai/v1/accounts/{slug}/billing/summary?startTime=…&endTime=…
//   Authorization: Bearer <FIREWORKS_API_KEY>
//   → { lineItems: [{ totalCost: { currencyCode: "USD", units: "0", nanos: 530000000 } }] }
//
// Source-verified against CodexBar's fireworks plugin (the same two calls). The
// cost is Google-Money shaped: `units` (integer STRING) + `nanos / 1e9`, USD only.
// Fireworks exposes NO credit balance API, so the row is an `info_only` count —
// never routable capacity. A key that sees several accounts needs
// FIREWORKS_ACCOUNT_SLUG[_n] (we never guess which org to meter). With a slug set
// discovery is skipped. Results are memoized. Reasons never echo err.message.
// =============================================================================

import {
  accountModelSuffix,
  httpJsonMeta,
  infoBucket,
  keyAccountName,
  keyedAccounts,
  roundMoney,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';
import { SPEND_CACHE_TTL_MS, failureTtlMs, hashKey, memoTtl } from './ttl-cache.js';
import type { TtlCache } from './ttl-cache.js';

const API = 'https://api.fireworks.ai/v1/accounts';
const MODEL_ID = 'fireworks-spend';
const DAY_MS = 86_400_000;

export interface FireworksScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  cache?: TtlCache<RawBucket[]>;
}

const defaultCache: TtlCache<RawBucket[]> = new Map();

class Reason extends Error {}

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'fireworks',
    display_name: 'Fireworks AI',
    window_label: '30-day spend',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

/** Last path segment of an `accounts/<slug>` resource name, or undefined. */
function slugOf(entry: unknown): string | undefined {
  const rec = typeof entry === 'object' && entry !== null ? (entry as Record<string, unknown>) : {};
  for (const k of ['accountId', 'id', 'name']) {
    const v = rec[k];
    if (typeof v === 'string' && v.trim()) return v.trim().split('/').filter(Boolean).pop();
  }
  return undefined;
}

/** USD total of rated line items; throws Reason when nothing in the report is usable. */
function sumUsd(data: unknown): number {
  const items = (data as { lineItems?: unknown } | null)?.lineItems;
  if (items === undefined || items === null) return 0;
  if (!Array.isArray(items)) throw new Reason('Fireworks billing summary had no lineItems array (shape changed)');
  let sum = 0;
  let valid = 0;
  for (const item of items) {
    const cost = (item as { totalCost?: Record<string, unknown> } | null)?.totalCost;
    const units = strictNumber(cost?.units);
    const nanos = strictNumber(cost?.nanos);
    if (cost?.currencyCode !== 'USD' || units === undefined || nanos === undefined) continue;
    sum += units + nanos / 1e9;
    valid++;
  }
  if (items.length > 0 && valid === 0) throw new Reason('Fireworks billing summary had no rated USD line items (shape changed)');
  return sum;
}

async function fetchSpend(
  fetchJson: typeof httpJsonMeta,
  key: string,
  slugEnv: string | undefined,
  nowMs: number,
): Promise<number> {
  const init = {
    method: 'GET',
    redirect: 'manual',
    headers: { Authorization: `Bearer ${key}`, Accept: 'application/json' },
  } as const;
  let slug = slugEnv;
  if (slug === undefined) {
    const { data } = await fetchJson<{ accounts?: unknown }>(API, init);
    const list = Array.isArray(data?.accounts) ? data.accounts : [];
    const slugs = [...new Set(list.map(slugOf).filter((s): s is string => s !== undefined))];
    if (slugs.length === 0) throw new Reason('Fireworks key sees no accounts — check the key or set FIREWORKS_ACCOUNT_SLUG');
    if (slugs.length > 1) throw new Reason('Fireworks key sees several accounts — set FIREWORKS_ACCOUNT_SLUG to the one to meter');
    slug = slugs[0];
  }
  const range = `startTime=${encodeURIComponent(new Date(nowMs - 30 * DAY_MS).toISOString())}&endTime=${encodeURIComponent(new Date(nowMs).toISOString())}`;
  const { data } = await fetchJson<unknown>(`${API}/${encodeURIComponent(slug)}/billing/summary?${range}`, init);
  return sumUsd(data);
}

export async function scrapeFireworks(deps: FireworksScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const cache = deps.cache ?? defaultCache;
  const accounts = keyedAccounts('FIREWORKS_API_KEY', env);
  if (accounts.length === 0) return [fail('set FIREWORKS_API_KEY (app.fireworks.ai → API Keys)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    const slugEnv = env[acct.index === 1 ? 'FIREWORKS_ACCOUNT_SLUG' : `FIREWORKS_ACCOUNT_SLUG_${acct.index}`]?.trim() || undefined;
    const now = nowMs();
    out.push(
      ...(await memoTtl(cache, `${hashKey(acct.key)}:${suffix}:${slugEnv ?? ''}`, now, async () => {
        try {
          const usd = await fetchSpend(fetchJson, acct.key, slugEnv, now);
          return {
            ttlMs: SPEND_CACHE_TTL_MS,
            value: [
              infoBucket({
                provider: 'fireworks',
                model_id: `${MODEL_ID}${suffix}`,
                display_name: 'Fireworks AI',
                window_label: '30-day spend',
                ...(account !== undefined ? { account } : {}),
                balance_count: roundMoney(usd, 2),
                balance_unit_label: 'USD spent, last 30 days',
                notes: 'Rated billing summary; Fireworks exposes no credit balance API',
              }),
            ],
          };
        } catch (err) {
          const reason = err instanceof Reason ? err.message : describeHttpFailure('Fireworks', err);
          return { value: [fail(reason, suffix, account)], ttlMs: failureTtlMs(err) };
        }
      })),
    );
  }
  return out;
}
```

- [ ] **Step 4: Replace the card JSON and register the scraper**

Replace the full contents of `config/cards/fireworks.json` with:

```json
{
  "id": "fireworks",
  "label": "Fireworks AI",
  "company": "Fireworks",
  "url": "https://fireworks.ai/account/billing",
  "website": "https://fireworks.ai",
  "palette": "violet",
  "order": 240,
  "aliases": [
    "fireworks",
    "fireworks ai"
  ],
  "shown": false,
  "windows": [
    {
      "id": "fireworks-spend",
      "label": "30-day spend",
      "kind": "other",
      "tier": "metered",
      "display": "note",
      "optional": true
    }
  ],
  "usage": {},
  "notes": "Last-30-days spend (INFO row, no balance) via FIREWORKS_API_KEY; set FIREWORKS_ACCOUNT_SLUG if the key sees several accounts (GET /v1/accounts/{slug}/billing/summary, cached 5 min)."
}
```

In `src/scraper/collect.ts`, make two single-line edits:

1. Import — replace the line
   `import { scrapeTogether } from './providers/together.js';`
   with those same two lines followed by
   `import { scrapeFireworks } from './providers/fireworks.js';`
2. Registry — replace the line
   `  'together': scrapeTogether,`
   with that line followed by
   `  'fireworks': scrapeFireworks,`
   (the new key goes immediately before the closing `};` of `SCRAPERS`).

- [ ] **Step 5: Docs, env example and AGENTS rule (same commit)**

In `.env.example`, insert this block immediately **before** the line that starts with `# --- Qwen (Alibaba ModelStudio Token Plan)`:

~~~~markdown
# --- Fireworks AI (hidden card `fireworks`) ----------------------------------
# Last-30-days SPEND as an INFO row via GET api.fireworks.ai/v1/accounts[/{slug}/billing/summary].
# Fireworks exposes no credit balance API. Cached 5 min. If the key sees several
# accounts set FIREWORKS_ACCOUNT_SLUG (FIREWORKS_ACCOUNT_SLUG_2 for the second key).
# Multi-account: FIREWORKS_API_KEY_2, FIREWORKS_API_KEY_LABEL, ...
FIREWORKS_API_KEY=
FIREWORKS_ACCOUNT_SLUG=

~~~~

In `docs/setup.md`, insert this single table row immediately **before** the row that starts with `| `qwen` | Qwen | *no public API*` (inside the "Tracked cards and their credentials" table):

~~~~markdown
| `fireworks` | Fireworks AI | Last-30-days USD spend as an `INFO` count (no balance API; hidden card, `shown: false`) | `FIREWORKS_API_KEY`; `FIREWORKS_ACCOUNT_SLUG` only when the key sees several accounts | `api.fireworks.ai/v1/accounts` · `…/accounts/{slug}/billing/summary` |
~~~~

In `docs/setup.md`, insert this section immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### Fireworks AI — last-30-days spend (`fireworks`)

The card lists the key's accounts (`GET https://api.fireworks.ai/v1/accounts`),
then reads `GET /v1/accounts/{slug}/billing/summary?startTime=…&endTime=…` for the
last 30 days. Costs are Google-Money shaped (`units` string + `nanos / 1e9`); only
USD line items count. Fireworks has no balance API, so the result is one **INFO**
count that never becomes routable capacity. A key that sees several accounts shows
UNAVAILABLE until `FIREWORKS_ACCOUNT_SLUG` (or `_2`, … per key) names the one to
meter — the card never guesses an org. With a slug set, discovery is skipped.
Cached for 5 minutes.

```bash
FIREWORKS_API_KEY=
FIREWORKS_ACCOUNT_SLUG=
```

~~~~

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **Fireworks (`fireworks`) is spend-only INFO and never guesses the org.** `GET api.fireworks.ai/v1/accounts` (skipped when `FIREWORKS_ACCOUNT_SLUG[_n]` is set) must yield exactly ONE slug, then `GET /v1/accounts/{slug}/billing/summary?startTime=&endTime=` (30 days). Sum only USD `lineItems[].totalCost` = `units` (string) + `nanos / 1e9` into `infoBucket` `fireworks-spend`; none valid among non-empty items → unavailable on the declared id. 0 or several accounts without a slug → unavailable. Memoized 5 min via `ttl-cache.ts`.
~~~~

- [ ] **Step 6: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^fireworks:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 7` and `ℹ fail 0`
- full run: `ℹ tests 240`, `ℹ pass 240`, `ℹ fail 0` (197 baseline + 43 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`
- `Object.keys(SCRAPERS).length` is now **26** (checked by the later `scraperless audit` test once the series is finished; each task only asserts its own registration)

- [ ] **Step 7: Commit**

Stage exactly these paths (never `data/`, `.env` or any file not listed here):

~~~~bash
git add src/scraper/providers/fireworks.ts config/cards/fireworks.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(fireworks): add 30-day spend info scraper"
~~~~

### Task 4: Hugging Face month-to-date Inference spend (`huggingface`)

**Files:**
- Create: `src/scraper/providers/huggingface.ts`
- Modify: `config/cards/huggingface.json` (full replacement, shown below)
- Modify: `src/scraper/collect.ts` (one import line + one `SCRAPERS` key)
- Modify: `.env.example`, `docs/setup.md`, `AGENTS.md`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: Same helpers as `together`.
- Produces: `export async function scrapeHuggingFace(deps?: HuggingFaceScraperDeps): Promise<RawBucket[]>`; `export interface HuggingFaceScraperDeps { fetchJson?; env?; nowMs?; cache? }`; declared optional window `huggingface-spend`; `SCRAPERS['huggingface']`.

- [ ] **Step 1: Write the failing tests**

Append this block to the very end of `test/unit.test.ts` (it reuses the top-level imports `test`, `assert`, `SCRAPERS`, `reconcileCardWindows`, `finalizeBuckets`, `StateSchema`, `bucketStatus`, `providerAvailability`, `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, `PRIORITY`, `scraperBase` and the `rs*` helpers from Plan 1 task 1; its own `import * as …Mod` line is hoisted by ESM):

```typescript
// -----------------------------------------------------------------------------
// huggingface: month-to-date billable Inference Providers spend as an INFO row
// -----------------------------------------------------------------------------
import * as huggingFaceMod from '../src/scraper/providers/huggingface.js';

// 2025-12-01T00:00:00Z = 1764547200 ; rsNowMs / 1000 = 1765000000
const hfUrl = 'https://huggingface.co/api/settings/billing/usage-v2?startDate=1764547200&endDate=1765000000';
const hfEnv = { HF_TOKEN: 'test-key-123' } as NodeJS.ProcessEnv;

function hfBody(inference: unknown): unknown {
  return { usage: { inferenceProviders: inference } };
}
const hfHealthy = hfBody({
  usedNanoUsd: 3_500_000_000,
  includedNanoUsd: 2_000_000_000,
  limitNanoUsd: 10_000_000_000,
  numRequests: 42,
});

async function hfRun(body: unknown, env: NodeJS.ProcessEnv = hfEnv) {
  const { calls, fetchJson } = rsFetchJson(() => body);
  const res = await huggingFaceMod.scrapeHuggingFace({ fetchJson, env, nowMs: () => rsNowMs, cache: new Map() });
  return { calls, res };
}

test('huggingface: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('huggingface');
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
      id: 'huggingface',
      label: 'Hugging Face',
      company: 'Hugging Face',
      url: 'https://huggingface.co/settings/billing',
      website: 'https://huggingface.co',
      palette: 'emerald',
      order: 370,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['huggingface', 'hf', 'hugging face inference']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'huggingface-spend', label: 'Inference spend', kind: 'other', tier: 'metered', display: 'note', optional: true },
  ]);
  assert.ok((card.notes ?? '').includes('HF_TOKEN'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(huggingFaceMod), ['scrapeHuggingFace']);
  const asScraper: scraperBase.ProviderScraper = huggingFaceMod.scrapeHuggingFace;
  assert.equal(SCRAPERS['huggingface'], asScraper);
});

test('huggingface: billable is max(0, used - included) in nano-USD, as a non-routing INFO row', async () => {
  const card = rsCard('huggingface');
  const { calls, res } = await hfRun(hfHealthy);

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, hfUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'huggingface-spend');
  assert.equal(row.info_only, true);
  assert.equal(row.capacity.balance_count, 1.5);
  assert.equal(row.capacity.balance_unit_label, 'USD billable this month');
  assert.equal(row.capacity.backup_enabled, undefined);
  assert.equal(
    row.notes,
    'Inference Providers: $3.50 gross, $2.00 included, spending limit $10.00; prepaid wallet not readable with a token',
  );
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(bucketStatus(fin[0]), 'info');
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  assert.equal(usableBackup(fin[0]), false);
  assert.equal(accountHasHeadroom(card, fin), accountHasHeadroom(card, []));

  const covered = await hfRun(hfBody({ usedNanoUsd: 500_000_000, includedNanoUsd: 2_000_000_000 }));
  assert.equal(covered.res[0].capacity.balance_count, 0, 'usage inside the included amount bills $0');
  assert.ok(!(covered.res[0].notes ?? '').includes('spending limit'));
});

test('huggingface: missing or malformed amounts become UNAVAILABLE, never a $0 guess', async () => {
  const card = rsCard('huggingface');
  const bad: unknown[] = [
    hfBody({ usedNanoUsd: 'abc', includedNanoUsd: 0 }),
    hfBody({ usedNanoUsd: '', includedNanoUsd: 0 }),
    hfBody({ usedNanoUsd: -1, includedNanoUsd: 0 }),
    hfBody({ usedNanoUsd: 5 }),
    hfBody({ includedNanoUsd: 5 }),
    hfBody(null),
    { usage: {} },
    { usage: null },
    null,
    [],
  ];
  for (const body of bad) {
    const { res } = await hfRun(body);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'huggingface-spend');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, 'Hugging Face billing response missing inferenceProviders usage (shape changed)');
    assert.equal(res[0].capacity.balance_count, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('huggingface: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('huggingface');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Hugging Face key rejected (HTTP 401)'],
    [rsHttpError(403), 'Hugging Face token lacks billing access (HTTP 403) — use a classic read token or enable Billing read'],
    [rsHttpError(429, 8), 'Hugging Face rate limited (HTTP 429) — retry in 8s'],
    [rsHttpError(302), 'Hugging Face redirect not followed (HTTP 302)'],
    [rsHttpError(500), 'Hugging Face request failed (HTTP 500)'],
    [new Error('invalid JSON test-key-123'), 'Hugging Face request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await huggingFaceMod.scrapeHuggingFace({ fetchJson, env: hfEnv, nowMs: () => rsNowMs, cache: new Map() });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'huggingface-spend');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('huggingface: results are memoized per token and month, and the month rolls the key', async () => {
  const cache: ttlCacheMod.TtlCache<scraperBase.RawBucket[]> = new Map();
  let now = rsNowMs;
  const { calls, fetchJson } = rsFetchJson(() => hfHealthy);
  const run = () => huggingFaceMod.scrapeHuggingFace({ fetchJson, env: hfEnv, nowMs: () => now, cache });
  await run();
  now += 299_000;
  await run();
  assert.equal(calls.length, 1, 'inside the 5 minute TTL: no refetch');
  now += 2_000;
  await run();
  assert.equal(calls.length, 2, 'after the TTL: one refetch');
  now = Date.UTC(2026, 0, 1, 0, 0, 5);
  await run();
  assert.equal(calls.length, 3);
  assert.ok(calls[2].url.includes(`startDate=${Date.UTC(2026, 0, 1) / 1000}&`));
});

test('huggingface: numbered tokens suffix ids, and no token makes zero fetches', async () => {
  const env = {
    HF_TOKEN: 'test-key-1111',
    HF_TOKEN_LABEL: 'me',
    HF_TOKEN_2: 'test-key-2222',
  } as NodeJS.ProcessEnv;
  const { calls, res } = await hfRun(hfHealthy, env);
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account]),
    [
      ['huggingface-spend', 'me'],
      ['huggingface-spend-2', 'key ····2222'],
    ],
  );
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('huggingface'), res);

  const none = await hfRun(hfHealthy, {} as NodeJS.ProcessEnv);
  assert.equal(none.calls.length, 0);
  assert.equal(none.res[0].model_id, 'huggingface-spend');
  assert.equal(
    none.res[0].unavailable_reason,
    'set HF_TOKEN (huggingface.co/settings/tokens; a fine-grained token needs Billing read)',
  );
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^huggingface:" test/unit.test.ts
~~~~

Expected: FAIL — the file cannot load (`Cannot find module … providers/huggingface.js` / `ERR_MODULE_NOT_FOUND`).

- [ ] **Step 3: Create the provider module**

Create `src/scraper/providers/huggingface.ts` with exactly:

```typescript
// =============================================================================
// Hugging Face — month-to-date Inference Providers spend (INFO row, no balance)
// =============================================================================
//   GET https://huggingface.co/api/settings/billing/usage-v2?startDate=<unix>&endDate=<unix>
//   Authorization: Bearer <HF_TOKEN>      (classic read token, or fine-grained with Billing read)
//   → { usage: { inferenceProviders: { usedNanoUsd, includedNanoUsd, limitNanoUsd?, numRequests? } } }
//
// The path is in Hugging Face's OpenAPI spec but its response is undocumented;
// the field names are source-verified against CodexBar's huggingface plugin
// (which parses it defensively and was checked against live responses). Amounts
// are nano-USD: billable = max(0, used - included) / 1e9, exactly what the
// billing UI charges. The report cutoff is NOT a reset and the prepaid wallet is
// only visible to a browser session, so the row is an `info_only` spend count —
// never routable capacity. Results are memoized. Reasons never echo err.message.
// =============================================================================

import {
  HttpError,
  accountModelSuffix,
  httpJsonMeta,
  infoBucket,
  keyAccountName,
  keyedAccounts,
  roundMoney,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';
import { SPEND_CACHE_TTL_MS, failureTtlMs, hashKey, memoTtl } from './ttl-cache.js';
import type { TtlCache } from './ttl-cache.js';

const USAGE_URL = 'https://huggingface.co/api/settings/billing/usage-v2';
const MODEL_ID = 'huggingface-spend';
const SHAPE = 'Hugging Face billing response missing inferenceProviders usage (shape changed)';

export interface HuggingFaceScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  cache?: TtlCache<RawBucket[]>;
}

const defaultCache: TtlCache<RawBucket[]> = new Map();

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'huggingface',
    display_name: 'Hugging Face',
    window_label: 'Inference spend',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

const nanoUsd = (raw: unknown): number | undefined => {
  const n = strictNumber(raw);
  return n !== undefined && n >= 0 ? n / 1e9 : undefined;
};

export async function scrapeHuggingFace(deps: HuggingFaceScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const nowMs = deps.nowMs ?? Date.now;
  const cache = deps.cache ?? defaultCache;
  const accounts = keyedAccounts('HF_TOKEN', env);
  if (accounts.length === 0) return [fail('set HF_TOKEN (huggingface.co/settings/tokens; a fine-grained token needs Billing read)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    const now = nowMs();
    const d = new Date(now);
    const start = Math.floor(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1) / 1000);
    out.push(
      ...(await memoTtl(cache, `${hashKey(acct.key)}:${suffix}:${start}`, now, async () => {
        try {
          const { data } = await fetchJson<unknown>(`${USAGE_URL}?startDate=${start}&endDate=${Math.floor(now / 1000)}`, {
            method: 'GET',
            redirect: 'manual',
            headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
          });
          const inf = (data as { usage?: { inferenceProviders?: Record<string, unknown> } } | null)?.usage?.inferenceProviders;
          const gross = nanoUsd(inf?.usedNanoUsd);
          const included = nanoUsd(inf?.includedNanoUsd);
          if (inf === undefined || inf === null || gross === undefined || included === undefined) {
            return { value: [fail(SHAPE, suffix, account)], ttlMs: failureTtlMs(undefined) };
          }
          const limit = nanoUsd(inf.limitNanoUsd) ?? 0;
          return {
            ttlMs: SPEND_CACHE_TTL_MS,
            value: [
              infoBucket({
                provider: 'huggingface',
                model_id: `${MODEL_ID}${suffix}`,
                display_name: 'Hugging Face',
                window_label: 'Inference spend',
                ...(account !== undefined ? { account } : {}),
                balance_count: roundMoney(Math.max(0, gross - included), 2),
                balance_unit_label: 'USD billable this month',
                notes:
                  `Inference Providers: $${gross.toFixed(2)} gross, $${included.toFixed(2)} included` +
                  (limit > 0 ? `, spending limit $${limit.toFixed(2)}` : '') +
                  '; prepaid wallet not readable with a token',
              }),
            ],
          };
        } catch (err) {
          const reason =
            err instanceof HttpError && err.status === 403
              ? 'Hugging Face token lacks billing access (HTTP 403) — use a classic read token or enable Billing read'
              : describeHttpFailure('Hugging Face', err);
          return { value: [fail(reason, suffix, account)], ttlMs: failureTtlMs(err) };
        }
      })),
    );
  }
  return out;
}
```

- [ ] **Step 4: Replace the card JSON and register the scraper**

Replace the full contents of `config/cards/huggingface.json` with:

```json
{
  "id": "huggingface",
  "label": "Hugging Face",
  "company": "Hugging Face",
  "url": "https://huggingface.co/settings/billing",
  "website": "https://huggingface.co",
  "palette": "emerald",
  "order": 370,
  "aliases": [
    "huggingface",
    "hf",
    "hugging face inference"
  ],
  "shown": false,
  "windows": [
    {
      "id": "huggingface-spend",
      "label": "Inference spend",
      "kind": "other",
      "tier": "metered",
      "display": "note",
      "optional": true
    }
  ],
  "usage": {},
  "notes": "Month-to-date billable Inference Providers spend (INFO row, no balance) via HF_TOKEN; fine-grained tokens need Billing read (GET /api/settings/billing/usage-v2, cached 5 min)."
}
```

In `src/scraper/collect.ts`, make two single-line edits:

1. Import — replace the line
   `import { scrapeFireworks } from './providers/fireworks.js';`
   with those same two lines followed by
   `import { scrapeHuggingFace } from './providers/huggingface.js';`
2. Registry — replace the line
   `  'fireworks': scrapeFireworks,`
   with that line followed by
   `  'huggingface': scrapeHuggingFace,`
   (the new key goes immediately before the closing `};` of `SCRAPERS`).

- [ ] **Step 5: Docs, env example and AGENTS rule (same commit)**

In `.env.example`, insert this block immediately **before** the line that starts with `# --- Qwen (Alibaba ModelStudio Token Plan)`:

~~~~markdown
# --- Hugging Face (hidden card `huggingface`) --------------------------------
# Month-to-date billable Inference Providers SPEND as an INFO row via
# GET huggingface.co/api/settings/billing/usage-v2. Use a classic read token, or a
# fine-grained token with Billing read. The prepaid wallet is not readable with a
# token. Cached 5 min. Multi-account: HF_TOKEN_2, HF_TOKEN_LABEL, ...
HF_TOKEN=

~~~~

In `docs/setup.md`, insert this single table row immediately **before** the row that starts with `| `qwen` | Qwen | *no public API*` (inside the "Tracked cards and their credentials" table):

~~~~markdown
| `huggingface` | Hugging Face | Month-to-date billable Inference Providers USD as an `INFO` count (hidden card, `shown: false`) | `HF_TOKEN` (classic read, or fine-grained with Billing read) | `huggingface.co/api/settings/billing/usage-v2` |
~~~~

In `docs/setup.md`, insert this section immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### Hugging Face — month-to-date Inference spend (`huggingface`)

`GET https://huggingface.co/api/settings/billing/usage-v2?startDate=<unix>&endDate=<unix>`
returns `usage.inferenceProviders.{usedNanoUsd, includedNanoUsd, limitNanoUsd}`.
The card shows `max(0, used - included) / 1e9` USD as one **INFO** count — exactly
what the billing page charges — with gross, included and any spending limit in the
notes. The response is undocumented upstream (field names are source-verified against
CodexBar), so anything that stops matching shows UNAVAILABLE. A 403 means the token
lacks Billing read. The prepaid compute-credit wallet only appears to a browser
session and is not read. Cached for 5 minutes.

```bash
HF_TOKEN=
```

~~~~

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **Hugging Face (`huggingface`) is spend-only INFO from an undocumented response.** `GET huggingface.co/api/settings/billing/usage-v2?startDate=<unix month start>&endDate=<unix now>` (Bearer `HF_TOKEN[_n]`): `usage.inferenceProviders.usedNanoUsd/includedNanoUsd` (both required, finite, >= 0, nano-USD) → `infoBucket` `huggingface-spend` with `max(0, used - included) / 1e9`; missing/malformed → unavailable on the declared id. The cutoff date is not a reset; the prepaid wallet is browser-only and never read. 403 → Billing-read reason. Memoized 5 min via `ttl-cache.ts`.
~~~~

- [ ] **Step 6: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^huggingface:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 6` and `ℹ fail 0`
- full run: `ℹ tests 246`, `ℹ pass 246`, `ℹ fail 0` (197 baseline + 49 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`
- `Object.keys(SCRAPERS).length` is now **27** (checked by the later `scraperless audit` test once the series is finished; each task only asserts its own registration)

- [ ] **Step 7: Commit**

Stage exactly these paths (never `data/`, `.env` or any file not listed here):

~~~~bash
git add src/scraper/providers/huggingface.ts config/cards/huggingface.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(huggingface): add month-to-date inference spend info scraper"
~~~~
