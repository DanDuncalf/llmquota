# Remaining Scrapers — Plan 1: Prepaid Balance Providers Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Land the shared scraper foundation (injectable `keyedAccounts`, secret-free failure reasons, shared test helpers) and give the `novita` and `hyperbolic` cards real prepaid-balance scrapers.

**Architecture:** Each provider is one small module under `src/scraper/providers/` that calls ONE documented/source-verified read-only balance endpoint through `httpJsonMeta`, emits one `meteredBucket` per numbered-env key (`keyedAccounts`) with `backup_enabled: true` only when funded, and emits `unavailableBucket` on the declared window id for an empty wallet or any failure. Registration is one import + one `SCRAPERS` key; the card JSON gains exactly one declared metered window.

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
- This plan must be executed first: tasks 2–3 and every later plan use the `rs*` helpers and `describeHttpFailure` created in task 1.
- Currency rules: Novita amounts are 1/10000 USD integer strings (`10000` = $1.00); Hyperbolic `credits` are reported verbatim as `balance_credits` and never converted to USD (unit only community-attested).

---

## Plan Notes and File Structure

**Series order (run back to back, in this order):** Plan 1 (balances) → Plan 2 (plan windows) → Plan 3 (spend INFO rows) → Plan 4 (audit). Plan 1 ends with **22** `SCRAPERS` keys (20 + `novita` + `hyperbolic`) and **211** tests.

**Cumulative counters for this plan** (tests = `npm test` total; keys = `Object.keys(SCRAPERS).length`):

| After task | Tests | `SCRAPERS` keys |
|---|---|---|
| 1 (foundation) | 199 | 20 |
| 2 (novita) | 205 | 21 |
| 3 (hyperbolic) | 211 | 22 |

**Files this plan touches:** `src/scraper/providers/{failure-reason,novita,hyperbolic}.ts` (new), `src/scraper/providers/base.ts`, `src/scraper/collect.ts`, `config/cards/{novita,hyperbolic}.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`.

**Not done here on purpose:** `docs/cards.md` (its "20 scraper-backed + 27 templates" counts are rewritten once, in Plan 4, instead of seven brittle sequential edits — it is knowingly stale until then).

**Live checks the human must run after setting their own key** (never run by the planning or implementing agents):
- `novita`: set `NOVITA_API_KEY`, show the card, and compare the balance with novita.ai → Billing (expect `availableBalance / 10000` USD; the notes split cash vs credit limit).
- `hyperbolic`: set `HYPERBOLIC_API_KEY`, show the card, and compare the credits number with app.hyperbolic.xyz once — the unit is only community-attested, which is why it is shown verbatim and not as dollars.


---

### Task 1: Foundation — injectable `keyedAccounts`, `describeHttpFailure`, shared test helpers, relaxed count assertions

**Files:**
- Create: `src/scraper/providers/failure-reason.ts`
- Modify: `src/scraper/providers/base.ts` (`keyedAccounts` signature, 3 single-line edits)
- Modify: `test/unit.test.ts` (two count assertions + appended helpers/tests)
- Modify: `AGENTS.md` (one rule bullet)

**Interfaces:**
- Consumes: `HttpError` from `base.ts`; top-level test imports `test`, `assert`, `kiroFs` (`node:fs`), `CardSpecSchema`, `StateSchema`, `finalizeBuckets`, `LoadedCard`, `Provider`, `NormalizedQuotaBucket`, `scraperBase`.
- Produces: `keyedAccounts(baseVar: string, env: NodeJS.ProcessEnv = process.env): KeyAccount[]` (backward compatible); `describeHttpFailure(name: string, err: unknown): string`; test helpers `rsNowMs`, `rsCard(id)`, `rsSpecFor(card)`, `rsFetchJson(respond)` → `{ calls, fetchJson }`, `rsHeaders(init)`, `rsHttpError(status, retryAfterSeconds?)`, `rsFinalize(card, res)`, `rsText(res)`.

- [ ] **Step 1: Write the failing tests and helpers**

Append to the end of `test/unit.test.ts`:

```typescript

// -----------------------------------------------------------------------------
// remaining-scrapers: shared test helpers (every name is prefixed `rs`)
// -----------------------------------------------------------------------------
import { describeHttpFailure } from '../src/scraper/providers/failure-reason.js';

type RsRaw = import('../src/scraper/providers/base.js').RawBucket;

/** 2025-12-06T05:46:40.000Z — the fixed clock every remaining-scrapers test uses. */
const rsNowMs = 1_765_000_000_000;

function rsCard(id: string): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL(`../config/cards/${id}.json`, import.meta.url), 'utf8'),
  ) as unknown;
  return { ...CardSpecSchema.parse(raw), source: 'shipped', source_path: `config/cards/${id}.json` };
}

function rsSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === card.id ? card : undefined);
}

interface RsCall {
  url: string;
  init?: RequestInit;
}

/** Stand-in for `httpJsonMeta`: `respond` returns the JSON body or throws (use rsHttpError). */
function rsFetchJson(respond: (url: string, init?: RequestInit) => unknown): {
  calls: RsCall[];
  fetchJson: typeof scraperBase.httpJsonMeta;
} {
  const calls: RsCall[] = [];
  const fetchJson = (async (url: string, init?: RequestInit) => {
    calls.push({ url, init });
    return { data: respond(url, init), status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { calls, fetchJson };
}

function rsHeaders(init: RequestInit | undefined): Record<string, string> {
  return (init?.headers ?? {}) as Record<string, string>;
}

/** An `HttpError` whose body deliberately contains a secret-looking string. */
function rsHttpError(status: number, retryAfterSeconds?: number): Error {
  return new scraperBase.HttpError(status, 'https://upstream.test/x', 'BODY-LEAK-test-key-123', retryAfterSeconds);
}

/** finalizeBuckets + StateSchema round-trip, as the daemon does after reconcile. */
function rsFinalize(card: LoadedCard, res: RsRaw[]): NormalizedQuotaBucket[] {
  const finalized = finalizeBuckets(res, rsSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(rsNowMs).toISOString(),
    source: 'real' as const,
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));
  return finalized;
}

/** Every reason/notes string on a result, for secret-leak assertions. */
function rsText(res: RsRaw[]): string {
  return res.map((b) => `${b.unavailable_reason ?? ''}|${b.notes ?? ''}|${b.capacity.limit_label ?? ''}`).join('\n');
}

test('remaining-scrapers: keyedAccounts reads an injected env and ignores process.env', () => {
  const env = {
    RS_KEY: ' key-a ',
    RS_KEY_LABEL: 'work',
    RS_KEY_2: 'key-b',
    RS_KEY_4: 'after-gap',
  } as NodeJS.ProcessEnv;
  assert.deepEqual(scraperBase.keyedAccounts('RS_KEY', env), [
    { key: 'key-a', index: 1, label: 'work' },
    { key: 'key-b', index: 2, label: undefined },
  ]);
  assert.deepEqual(scraperBase.keyedAccounts('RS_KEY', {} as NodeJS.ProcessEnv), []);
});

test('remaining-scrapers: describeHttpFailure maps statuses to secret-free reasons', () => {
  assert.equal(describeHttpFailure('Acme', rsHttpError(401)), 'Acme key rejected (HTTP 401)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(403)), 'Acme key rejected (HTTP 403)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(429)), 'Acme rate limited (HTTP 429)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(429, 7)), 'Acme rate limited (HTTP 429) — retry in 7s');
  assert.equal(describeHttpFailure('Acme', rsHttpError(302)), 'Acme redirect not followed (HTTP 302)');
  assert.equal(describeHttpFailure('Acme', rsHttpError(503)), 'Acme request failed (HTTP 503)');
  assert.equal(
    describeHttpFailure('Acme', new Error('invalid JSON response from https://x.test/p (HTTP 200)')),
    'Acme request failed, timed out or returned invalid JSON',
  );
  for (const status of [401, 429, 500]) {
    assert.ok(!describeHttpFailure('Acme', rsHttpError(status)).includes('BODY-LEAK'));
  }
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^remaining-scrapers:" test/unit.test.ts
~~~~

Expected: FAIL — `Cannot find module … providers/failure-reason.js`.

- [ ] **Step 3: Create `failure-reason.ts`**

```typescript
// =============================================================================
// Secret-free failure reasons for key-based scrapers
// =============================================================================
// Maps whatever `httpJsonMeta` threw to a short `unavailable_reason`. Only the
// provider name and HTTP status are interpolated: `err.message` and the
// upstream body can echo the credential back, so they never reach a reason.
// =============================================================================

import { HttpError } from './base.js';

export function describeHttpFailure(name: string, err: unknown): string {
  if (!(err instanceof HttpError)) {
    return `${name} request failed, timed out or returned invalid JSON`;
  }
  const { status } = err;
  if (status >= 300 && status < 400) return `${name} redirect not followed (HTTP ${status})`;
  if (status === 401 || status === 403) return `${name} key rejected (HTTP ${status})`;
  if (status === 429) {
    const wait = err.retryAfterSeconds;
    return wait !== undefined && wait > 0
      ? `${name} rate limited (HTTP 429) — retry in ${wait}s`
      : `${name} rate limited (HTTP 429)`;
  }
  return `${name} request failed (HTTP ${status})`;
}
```

- [ ] **Step 4: Make `keyedAccounts` accept an injected env**

In `src/scraper/providers/base.ts` make these three single-line replacements:

1. `export function keyedAccounts(baseVar: string): KeyAccount[] {` → `export function keyedAccounts(baseVar: string, env: NodeJS.ProcessEnv = process.env): KeyAccount[] {`
2. `    const raw = process.env[varName];` → `    const raw = env[varName];`
3. `    const labelRaw = process.env[i === 1 ? \`${baseVar}_LABEL\` : \`${baseVar}_LABEL_${i}\`];` → `    const labelRaw = env[i === 1 ? \`${baseVar}_LABEL\` : \`${baseVar}_LABEL_${i}\`];`

Existing callers (`keyedAccounts('DEEPSEEK_API_KEY')` …) are unchanged and still read `process.env`.

- [ ] **Step 5: Relax the two hard-coded registry counts**

`test/unit.test.ts` has exactly two identical lines (in the `gemini-app` and `trae` registration tests, near lines 6443 and 7138):
`assert.equal(Object.keys(SCRAPERS).length, 20);`
Replace **both** (use "replace all") with:
`assert.ok(Object.keys(SCRAPERS).length >= 20);`

Those tests already pin the keys they care about (`'google' in SCRAPERS === false`, `SCRAPERS['ollama'] === undefined`, each card's own registration), so an exact total would only break every later scraper in this series. The exact total (27) is pinned once, at the end, by the `scraperless audit` test in Plan 4.

- [ ] **Step 6: Record the shared rule in AGENTS.md**

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **New key-based scrapers take injected deps and never leak a reason.** They export `scrapeXxx(deps?: { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number })`, read keys with `keyedAccounts(BASE, env)` and map every thrown value through `describeHttpFailure(name, err)` (`src/scraper/providers/failure-reason.ts`: provider name + HTTP status only — never `err.message` or the upstream body, both can echo the key). A prepaid wallet at or below zero is `unavailableBucket` on the declared id, not a `$0` metered row: a meter-only account's non-unavailable metered row is next-pick eligible regardless of `backup_enabled`. Endpoints that report only spend (no balance or limit) are `infoBucket` counts, never routable capacity. The 20 cards that stay scraperless on purpose are listed in [`docs/setup.md#cards-without-a-quota-api`](docs/setup.md#cards-without-a-quota-api).
~~~~

(The anchor `docs/setup.md#cards-without-a-quota-api` is created by Plan 4; until then it is a forward link.)

- [ ] **Step 7: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^remaining-scrapers:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 2` and `ℹ fail 0`
- full run: `ℹ tests 199`, `ℹ pass 199`, `ℹ fail 0` (197 baseline + 2 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`

- [ ] **Step 8: Commit**

~~~~bash
git add src/scraper/providers/failure-reason.ts src/scraper/providers/base.ts test/unit.test.ts AGENTS.md
git commit -m "test(scrapers): add injectable keyedAccounts env, describeHttpFailure and shared rs* test helpers"
~~~~

### Task 2: Novita AI prepaid balance (`novita`)

**Files:**
- Create: `src/scraper/providers/novita.ts`
- Modify: `config/cards/novita.json` (full replacement, shown below)
- Modify: `src/scraper/collect.ts` (one import line + one `SCRAPERS` key)
- Modify: `.env.example`, `docs/setup.md`, `AGENTS.md`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: `httpJsonMeta`, `keyedAccounts(baseVar, env)`, `keyAccountName`, `accountModelSuffix`, `meteredBucket`, `unavailableBucket`, `roundMoney`, `strictNumber` from `base.ts`; `describeHttpFailure` from `failure-reason.ts`; test helpers `rsCard`, `rsFetchJson`, `rsHeaders`, `rsHttpError`, `rsFinalize`, `rsSpecFor`, `rsText` from Plan 1 task 1.
- Produces: `export async function scrapeNovita(deps?: NovitaScraperDeps): Promise<RawBucket[]>` (zero-arg assignable to `ProviderScraper`); `export interface NovitaScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv }`; declared window `novita-balance`; `SCRAPERS['novita']`.

- [ ] **Step 1: Write the failing tests**

Append this block to the very end of `test/unit.test.ts` (it reuses the top-level imports `test`, `assert`, `SCRAPERS`, `reconcileCardWindows`, `finalizeBuckets`, `StateSchema`, `bucketStatus`, `providerAvailability`, `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, `PRIORITY`, `scraperBase` and the `rs*` helpers from Plan 1 task 1; its own `import * as …Mod` line is hoisted by ESM):

```typescript
// -----------------------------------------------------------------------------
// novita: prepaid balance in 1/10000 USD
// -----------------------------------------------------------------------------
import * as novitaMod from '../src/scraper/providers/novita.js';

const novitaUrl = 'https://api.novita.ai/openapi/v1/billing/balance/detail';
const novitaEnv = { NOVITA_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;
const novitaBody = {
  availableBalance: '1000000',
  cashBalance: '800000',
  creditLimit: '200000',
  pendingCharges: '0',
  outstandingInvoices: '0',
};

test('novita: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('novita');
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
      id: 'novita',
      label: 'Novita AI',
      company: 'Novita',
      url: 'https://novita.ai/billing',
      website: 'https://novita.ai',
      palette: 'teal',
      order: 250,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['novita', 'novita ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'novita-balance', label: 'Balance', kind: 'metered', tier: 'metered', display: 'currency' },
  ]);
  assert.ok((card.notes ?? '').includes('NOVITA_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(novitaMod), ['scrapeNovita']);
  const asScraper: scraperBase.ProviderScraper = novitaMod.scrapeNovita;
  assert.equal(SCRAPERS['novita'], asScraper);
});

test('novita: healthy 1/10000 USD balance is a funded backup row with scoped headers', async () => {
  const card = rsCard('novita');
  const { calls, fetchJson } = rsFetchJson(() => novitaBody);
  const res = await novitaMod.scrapeNovita({ fetchJson, env: novitaEnv });

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, novitaUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'novita-balance');
  assert.equal(row.provider, 'novita');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.account, undefined);
  assert.equal(row.capacity.balance_usd, 100);
  assert.equal(row.capacity.backup_enabled, true);
  assert.equal(row.capacity.limit_label, 'Prepaid credits');
  assert.equal(row.notes, '$100.00 available ($80.00 cash + $20.00 credit limit)');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(usableBackup(fin[0]), true);
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), true);
});

test('novita: zero, negative and malformed balances never become fake money', async () => {
  const card = rsCard('novita');
  const cases: Array<[unknown, string]> = [
    [{ ...novitaBody, availableBalance: '0' }, 'Novita balance is $0.00 — top up to use it as backup'],
    [{ ...novitaBody, availableBalance: '-5000' }, 'Novita balance is $-0.50 — top up to use it as backup'],
    [{ ...novitaBody, availableBalance: 'abc' }, 'Novita response had no valid availableBalance (shape changed)'],
    [{ ...novitaBody, availableBalance: '' }, 'Novita response had no valid availableBalance (shape changed)'],
    [{ ...novitaBody, availableBalance: null }, 'Novita response had no valid availableBalance (shape changed)'],
    [{ cashBalance: '800000' }, 'Novita response had no valid availableBalance (shape changed)'],
    [null, 'Novita response had no valid availableBalance (shape changed)'],
  ];
  for (const [body, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => body);
    const res = await novitaMod.scrapeNovita({ fetchJson, env: novitaEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'novita-balance');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_usd, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    const fin = rsFinalize(card, res);
    assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  }
});

test('novita: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('novita');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Novita key rejected (HTTP 401)'],
    [rsHttpError(403), 'Novita key rejected (HTTP 403)'],
    [rsHttpError(429, 7), 'Novita rate limited (HTTP 429) — retry in 7s'],
    [rsHttpError(302), 'Novita redirect not followed (HTTP 302)'],
    [rsHttpError(503), 'Novita request failed (HTTP 503)'],
    [new Error('invalid JSON response test-key-123'), 'Novita request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await novitaMod.scrapeNovita({ fetchJson, env: novitaEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'novita-balance');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('novita: numbered keys stamp account names and suffix model ids independently', async () => {
  const env = {
    NOVITA_API_KEY: 'test-key-1111',
    NOVITA_API_KEY_LABEL: 'work',
    NOVITA_API_KEY_2: 'test-key-2222',
  } as NodeJS.ProcessEnv;
  const { calls, fetchJson } = rsFetchJson((_url, init) =>
    rsHeaders(init).Authorization === 'Bearer test-key-2222' ? { availableBalance: '0' } : novitaBody,
  );
  const res = await novitaMod.scrapeNovita({ fetchJson, env });
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account, b.unavailable === true]),
    [
      ['novita-balance', 'work', false],
      ['novita-balance-2', 'key ····2222', true],
    ],
  );
  assert.equal(res[0].capacity.balance_usd, 100);
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('novita'), res);
});

test('novita: no key makes zero fetches and one placeholder on the declared id', async () => {
  const card = rsCard('novita');
  for (const env of [{}, { NOVITA_API_KEY: '   ' }] as NodeJS.ProcessEnv[]) {
    const { calls, fetchJson } = rsFetchJson(() => novitaBody);
    const res = await novitaMod.scrapeNovita({ fetchJson, env });
    assert.equal(calls.length, 0);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'novita-balance');
    assert.equal(res[0].unavailable_reason, 'set NOVITA_API_KEY (novita.ai console → API Keys)');
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^novita:" test/unit.test.ts
~~~~

Expected: FAIL — the file cannot load (`Cannot find module … providers/novita.js` / `ERR_MODULE_NOT_FOUND`).

- [ ] **Step 3: Create the provider module**

Create `src/scraper/providers/novita.ts` with exactly:

```typescript
// =============================================================================
// Novita AI — prepaid credit balance
// =============================================================================
//   GET https://api.novita.ai/openapi/v1/billing/balance/detail
//   Authorization: Bearer <NOVITA_API_KEY>
//   → { availableBalance, cashBalance, creditLimit, pendingCharges, outstandingInvoices }
//
// Every amount is an integer STRING in 1/10000 USD (Novita docs: "10000 = $1.00").
// `availableBalance` is what a request can spend (cash top-ups plus the credit
// limit), so it is the balance row. A zero or negative balance is emitted as an
// UNAVAILABLE row, not a $0 metered row: a meter-only account's non-unavailable
// metered row is next-pick eligible, and an empty wallet must not win that.
// Reasons never interpolate err.message or the upstream body.
// =============================================================================

import {
  accountModelSuffix,
  httpJsonMeta,
  keyAccountName,
  keyedAccounts,
  meteredBucket,
  roundMoney,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';

const BALANCE_URL = 'https://api.novita.ai/openapi/v1/billing/balance/detail';
const MODEL_ID = 'novita-balance';

export interface NovitaScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
}

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'novita',
    display_name: 'Novita AI',
    window_label: 'Balance',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

/** 1/10000 USD string -> USD, or undefined when absent or not a finite number. */
function usd(raw: unknown): number | undefined {
  const n = strictNumber(raw);
  return n === undefined ? undefined : roundMoney(n / 10_000);
}

export async function scrapeNovita(deps: NovitaScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const accounts = keyedAccounts('NOVITA_API_KEY', env);
  if (accounts.length === 0) return [fail('set NOVITA_API_KEY (novita.ai console → API Keys)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      const { data } = await fetchJson<Record<string, unknown>>(BALANCE_URL, {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
      });
      const available = usd(data?.availableBalance);
      if (available === undefined) {
        out.push(fail('Novita response had no valid availableBalance (shape changed)', suffix, account));
      } else if (available <= 0) {
        out.push(fail(`Novita balance is $${available.toFixed(2)} — top up to use it as backup`, suffix, account));
      } else {
        const cash = usd(data.cashBalance);
        const credit = usd(data.creditLimit);
        out.push(
          meteredBucket({
            provider: 'novita',
            model_id: `${MODEL_ID}${suffix}`,
            display_name: 'Novita AI',
            window_label: 'Balance',
            ...(account !== undefined ? { account } : {}),
            balance_usd: available,
            backup_enabled: true,
            limit_label: 'Prepaid credits',
            notes:
              cash !== undefined && credit !== undefined
                ? `$${available.toFixed(2)} available ($${cash.toFixed(2)} cash + $${credit.toFixed(2)} credit limit)`
                : `$${available.toFixed(2)} available`,
          }),
        );
      }
    } catch (err) {
      out.push(fail(describeHttpFailure('Novita', err), suffix, account));
    }
  }
  return out;
}
```

- [ ] **Step 4: Replace the card JSON and register the scraper**

Replace the full contents of `config/cards/novita.json` with:

```json
{
  "id": "novita",
  "label": "Novita AI",
  "company": "Novita",
  "url": "https://novita.ai/billing",
  "website": "https://novita.ai",
  "palette": "teal",
  "order": 250,
  "aliases": [
    "novita",
    "novita ai"
  ],
  "shown": false,
  "windows": [
    {
      "id": "novita-balance",
      "label": "Balance",
      "kind": "metered",
      "tier": "metered",
      "display": "currency"
    }
  ],
  "usage": {},
  "notes": "Prepaid credit balance via NOVITA_API_KEY (GET /openapi/v1/billing/balance/detail, 1/10000 USD). Empty wallet shows UNAVAILABLE."
}
```

In `src/scraper/collect.ts`, make two single-line edits:

1. Import — replace the line
   `import { scrapeLlamaCpp } from './providers/llama-cpp.js';`
   with those same two lines followed by
   `import { scrapeNovita } from './providers/novita.js';`
2. Registry — replace the line
   `  'llama-cpp': scrapeLlamaCpp,`
   with that line followed by
   `  'novita': scrapeNovita,`
   (the new key goes immediately before the closing `};` of `SCRAPERS`).

- [ ] **Step 5: Docs, env example and AGENTS rule (same commit)**

In `.env.example`, insert this block immediately **before** the line that starts with `# --- Qwen (Alibaba ModelStudio Token Plan)`:

~~~~markdown
# --- Novita AI (hidden card `novita`) ---------------------------------------
# Prepaid balance via GET api.novita.ai/openapi/v1/billing/balance/detail
# (integer strings in 1/10000 USD). Empty wallet shows UNAVAILABLE.
# Multi-account: NOVITA_API_KEY_2, NOVITA_API_KEY_LABEL, NOVITA_API_KEY_LABEL_2, ...
NOVITA_API_KEY=

~~~~

In `docs/setup.md`, insert this single table row immediately **before** the row that starts with `| `qwen` | Qwen | *no public API*` (inside the "Tracked cards and their credentials" table):

~~~~markdown
| `novita` | Novita AI | Prepaid credit balance as a funded backup row (hidden card, `shown: false`) | `NOVITA_API_KEY` (novita.ai console → API Keys) | `api.novita.ai/openapi/v1/billing/balance/detail` |
~~~~

In `docs/setup.md`, insert this section immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### Novita AI — prepaid balance (`novita`)

One metered row from `GET https://api.novita.ai/openapi/v1/billing/balance/detail`
(`Authorization: Bearer`). Every amount is an integer string in **1/10000 USD**
(`10000` = $1.00). `availableBalance` (cash top-ups plus the credit limit) is what
a request can spend, so it becomes `balance_usd` with `backup_enabled: true`. A
zero or negative balance shows UNAVAILABLE instead of a `$0` row so an empty wallet
never wins next pick. The card ships `shown: false`; show it in the Cards view.

```bash
NOVITA_API_KEY=
```

~~~~

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **Novita (`novita`) balance is 1/10000 USD.** `GET api.novita.ai/openapi/v1/billing/balance/detail` (Bearer `NOVITA_API_KEY[_n]`) returns integer STRINGS; `availableBalance / 10000` → `balance_usd` with `backup_enabled: true`, notes split cash vs credit limit. Zero, negative or non-numeric → `unavailableBucket` on declared `novita-balance[-n]`.
~~~~

- [ ] **Step 6: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^novita:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 6` and `ℹ fail 0`
- full run: `ℹ tests 205`, `ℹ pass 205`, `ℹ fail 0` (197 baseline + 8 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`
- `Object.keys(SCRAPERS).length` is now **21** (checked by the later `scraperless audit` test once the series is finished; each task only asserts its own registration)

- [ ] **Step 7: Commit**

Stage exactly these paths (never `data/`, `.env` or any file not listed here):

~~~~bash
git add src/scraper/providers/novita.ts config/cards/novita.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(novita): add prepaid balance scraper"
~~~~

### Task 3: Hyperbolic prepaid credits (`hyperbolic`)

**Files:**
- Create: `src/scraper/providers/hyperbolic.ts`
- Modify: `config/cards/hyperbolic.json` (full replacement, shown below)
- Modify: `src/scraper/collect.ts` (one import line + one `SCRAPERS` key)
- Modify: `.env.example`, `docs/setup.md`, `AGENTS.md`
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: Same `base.ts` / `failure-reason.ts` helpers as the `novita` task and the same `rs*` test helpers; `SCRAPERS` already holds `novita`.
- Produces: `export async function scrapeHyperbolic(deps?: HyperbolicScraperDeps): Promise<RawBucket[]>`; `export interface HyperbolicScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv }`; declared window `hyperbolic-balance`; `SCRAPERS['hyperbolic']`.

- [ ] **Step 1: Write the failing tests**

Append this block to the very end of `test/unit.test.ts` (it reuses the top-level imports `test`, `assert`, `SCRAPERS`, `reconcileCardWindows`, `finalizeBuckets`, `StateSchema`, `bucketStatus`, `providerAvailability`, `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, `PRIORITY`, `scraperBase` and the `rs*` helpers from Plan 1 task 1; its own `import * as …Mod` line is hoisted by ESM):

```typescript
// -----------------------------------------------------------------------------
// hyperbolic: prepaid credits, reported verbatim (never converted to USD)
// -----------------------------------------------------------------------------
import * as hyperbolicMod from '../src/scraper/providers/hyperbolic.js';

const hyperbolicUrl = 'https://api.hyperbolic.xyz/billing/get_current_balance';
const hyperbolicEnv = { HYPERBOLIC_API_KEY: 'test-key-123' } as NodeJS.ProcessEnv;

test('hyperbolic: card contract, module surface and SCRAPERS registration', () => {
  const card = rsCard('hyperbolic');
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
      id: 'hyperbolic',
      label: 'Hyperbolic',
      company: 'Hyperbolic',
      url: 'https://app.hyperbolic.xyz/settings',
      website: 'https://hyperbolic.xyz',
      palette: 'fuchsia',
      order: 270,
      shown: false,
    },
  );
  assert.deepEqual(card.aliases, ['hyperbolic', 'hyperbolic ai']);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.windows, [
    { id: 'hyperbolic-balance', label: 'Credits', kind: 'metered', tier: 'metered', display: 'currency' },
  ]);
  assert.ok((card.notes ?? '').includes('HYPERBOLIC_API_KEY'));
  assert.ok((card.notes ?? '').length <= 500);
  assert.deepEqual(Object.keys(hyperbolicMod), ['scrapeHyperbolic']);
  const asScraper: scraperBase.ProviderScraper = hyperbolicMod.scrapeHyperbolic;
  assert.equal(SCRAPERS['hyperbolic'], asScraper);
});

test('hyperbolic: credits are reported verbatim as a funded backup row', async () => {
  const card = rsCard('hyperbolic');
  const { calls, fetchJson } = rsFetchJson(() => ({ credits: 1000 }));
  const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env: hyperbolicEnv });

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, hyperbolicUrl);
  assert.equal(calls[0].init?.method, 'GET');
  assert.equal(calls[0].init?.redirect, 'manual');
  assert.deepEqual(rsHeaders(calls[0].init), { Authorization: 'Bearer test-key-123', Accept: 'application/json' });

  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'hyperbolic-balance');
  assert.equal(row.provider, 'hyperbolic');
  assert.equal(row.capacity.balance_credits, 1000);
  assert.equal(row.capacity.balance_usd, undefined);
  assert.equal(row.capacity.backup_enabled, true);
  assert.equal(row.notes, '1000 credits (units as reported by Hyperbolic, not converted to USD)');
  assert.deepEqual(reconcileCardWindows(card, res), res);

  const fin = rsFinalize(card, res);
  assert.equal(usableBackup(fin[0]), true);
  assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), true);
});

test('hyperbolic: zero, negative and malformed credits never become fake money', async () => {
  const card = rsCard('hyperbolic');
  const shape = 'Hyperbolic response had no valid credits field (shape changed)';
  const cases: Array<[unknown, string]> = [
    [{ credits: 0 }, 'Hyperbolic balance is 0 credits — top up to use it as backup'],
    [{ credits: -12.5 }, 'Hyperbolic balance is -12.5 credits — top up to use it as backup'],
    [{ credits: 'abc' }, shape],
    [{ credits: '' }, shape],
    [{ credits: null }, shape],
    [{ balance: 5 }, shape],
    [null, shape],
  ];
  for (const [body, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => body);
    const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env: hyperbolicEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'hyperbolic-balance');
    assert.equal(res[0].unavailable, true);
    assert.equal(res[0].unavailable_reason, reason);
    assert.equal(res[0].capacity.balance_credits, undefined);
    assert.deepEqual(reconcileCardWindows(card, res), res);
    const fin = rsFinalize(card, res);
    assert.equal(nextPickEligible(rsSpecFor(card), fin)(fin[0]), false);
  }
});

test('hyperbolic: HTTP failures stay on the declared id with secret-free reasons', async () => {
  const card = rsCard('hyperbolic');
  const cases: Array<[Error, string]> = [
    [rsHttpError(401), 'Hyperbolic key rejected (HTTP 401)'],
    [rsHttpError(403), 'Hyperbolic key rejected (HTTP 403)'],
    [rsHttpError(429), 'Hyperbolic rate limited (HTTP 429)'],
    [rsHttpError(307), 'Hyperbolic redirect not followed (HTTP 307)'],
    [rsHttpError(500), 'Hyperbolic request failed (HTTP 500)'],
    [new Error('socket hang up test-key-123'), 'Hyperbolic request failed, timed out or returned invalid JSON'],
  ];
  for (const [err, reason] of cases) {
    const { fetchJson } = rsFetchJson(() => {
      throw err;
    });
    const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env: hyperbolicEnv });
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'hyperbolic-balance');
    assert.equal(res[0].unavailable_reason, reason);
    assert.ok(!rsText(res).includes('test-key-123') && !rsText(res).includes('BODY-LEAK'));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});

test('hyperbolic: numbered keys stamp account names and suffix model ids independently', async () => {
  const env = {
    HYPERBOLIC_API_KEY: 'test-key-1111',
    HYPERBOLIC_API_KEY_2: 'test-key-2222',
    HYPERBOLIC_API_KEY_LABEL_2: 'lab',
  } as NodeJS.ProcessEnv;
  const { calls, fetchJson } = rsFetchJson((_url, init) => {
    if (rsHeaders(init).Authorization === 'Bearer test-key-1111') throw rsHttpError(401);
    return { credits: 250 };
  });
  const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env });
  assert.equal(calls.length, 2);
  assert.deepEqual(
    res.map((b) => [b.model_id, b.account, b.unavailable === true]),
    [
      ['hyperbolic-balance', 'key ····1111', true],
      ['hyperbolic-balance-2', 'lab', false],
    ],
  );
  assert.equal(res[1].capacity.balance_credits, 250);
  assert.ok(!rsText(res).includes('test-key-'));
  rsFinalize(rsCard('hyperbolic'), res);
});

test('hyperbolic: no key makes zero fetches and one placeholder on the declared id', async () => {
  const card = rsCard('hyperbolic');
  for (const env of [{}, { HYPERBOLIC_API_KEY: '' }] as NodeJS.ProcessEnv[]) {
    const { calls, fetchJson } = rsFetchJson(() => ({ credits: 1 }));
    const res = await hyperbolicMod.scrapeHyperbolic({ fetchJson, env });
    assert.equal(calls.length, 0);
    assert.equal(res.length, 1);
    assert.equal(res[0].model_id, 'hyperbolic-balance');
    assert.equal(res[0].unavailable_reason, 'set HYPERBOLIC_API_KEY (app.hyperbolic.xyz → Settings → API Key)');
    assert.deepEqual(reconcileCardWindows(card, res), res);
    rsFinalize(card, res);
  }
});
```

- [ ] **Step 2: Run the focused tests and verify they fail**

~~~~bash
npx tsx --test --test-name-pattern="^hyperbolic:" test/unit.test.ts
~~~~

Expected: FAIL — the file cannot load (`Cannot find module … providers/hyperbolic.js` / `ERR_MODULE_NOT_FOUND`).

- [ ] **Step 3: Create the provider module**

Create `src/scraper/providers/hyperbolic.ts` with exactly:

```typescript
// =============================================================================
// Hyperbolic — prepaid credit balance
// =============================================================================
//   GET https://api.hyperbolic.xyz/billing/get_current_balance
//   Authorization: Bearer <HYPERBOLIC_API_KEY>
//   → { credits: <number> }
//
// The endpoint is what Hyperbolic's own dashboard and the Eliza/AgentKit plugins
// call, but it is not in a published API reference and the unit of `credits` is
// only community-attested (one open-source adapter treats 1000 credits as $10).
// So the number is reported verbatim as `balance_credits` — never converted to
// USD, same rule as ChatGPT's credits. A zero balance is an UNAVAILABLE row so an
// empty wallet cannot win next_pick on a meter-only account.
// =============================================================================

import {
  accountModelSuffix,
  httpJsonMeta,
  keyAccountName,
  keyedAccounts,
  meteredBucket,
  roundMoney,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import { describeHttpFailure } from './failure-reason.js';

const BALANCE_URL = 'https://api.hyperbolic.xyz/billing/get_current_balance';
const MODEL_ID = 'hyperbolic-balance';

export interface HyperbolicScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
}

function fail(reason: string, suffix = '', account?: string): RawBucket {
  return unavailableBucket({
    model_id: `${MODEL_ID}${suffix}`,
    provider: 'hyperbolic',
    display_name: 'Hyperbolic',
    window_label: 'Credits',
    tier_type: 'metered',
    reason,
    ...(account !== undefined ? { account } : {}),
  });
}

export async function scrapeHyperbolic(deps: HyperbolicScraperDeps = {}): Promise<RawBucket[]> {
  const env = deps.env ?? process.env;
  const fetchJson = deps.fetchJson ?? httpJsonMeta;
  const accounts = keyedAccounts('HYPERBOLIC_API_KEY', env);
  if (accounts.length === 0) return [fail('set HYPERBOLIC_API_KEY (app.hyperbolic.xyz → Settings → API Key)')];

  const out: RawBucket[] = [];
  for (const acct of accounts) {
    const account = keyAccountName(acct, accounts.length);
    const suffix = accountModelSuffix(acct, accounts.length);
    try {
      const { data } = await fetchJson<Record<string, unknown>>(BALANCE_URL, {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${acct.key}`, Accept: 'application/json' },
      });
      const credits = strictNumber(data?.credits);
      if (credits === undefined) {
        out.push(fail('Hyperbolic response had no valid credits field (shape changed)', suffix, account));
      } else if (credits <= 0) {
        out.push(fail(`Hyperbolic balance is ${roundMoney(credits, 2)} credits — top up to use it as backup`, suffix, account));
      } else {
        out.push(
          meteredBucket({
            provider: 'hyperbolic',
            model_id: `${MODEL_ID}${suffix}`,
            display_name: 'Hyperbolic',
            window_label: 'Credits',
            ...(account !== undefined ? { account } : {}),
            balance_credits: credits,
            backup_enabled: true,
            limit_label: 'Prepaid credits',
            notes: `${roundMoney(credits, 2)} credits (units as reported by Hyperbolic, not converted to USD)`,
          }),
        );
      }
    } catch (err) {
      out.push(fail(describeHttpFailure('Hyperbolic', err), suffix, account));
    }
  }
  return out;
}
```

- [ ] **Step 4: Replace the card JSON and register the scraper**

Replace the full contents of `config/cards/hyperbolic.json` with:

```json
{
  "id": "hyperbolic",
  "label": "Hyperbolic",
  "company": "Hyperbolic",
  "url": "https://app.hyperbolic.xyz/settings",
  "website": "https://hyperbolic.xyz",
  "palette": "fuchsia",
  "order": 270,
  "aliases": [
    "hyperbolic",
    "hyperbolic ai"
  ],
  "shown": false,
  "windows": [
    {
      "id": "hyperbolic-balance",
      "label": "Credits",
      "kind": "metered",
      "tier": "metered",
      "display": "currency"
    }
  ],
  "usage": {},
  "notes": "Prepaid credits via HYPERBOLIC_API_KEY (GET /billing/get_current_balance). Shown in Hyperbolic's own credit units, never converted to USD. Empty wallet shows UNAVAILABLE."
}
```

In `src/scraper/collect.ts`, make two single-line edits:

1. Import — replace the line
   `import { scrapeNovita } from './providers/novita.js';`
   with those same two lines followed by
   `import { scrapeHyperbolic } from './providers/hyperbolic.js';`
2. Registry — replace the line
   `  'novita': scrapeNovita,`
   with that line followed by
   `  'hyperbolic': scrapeHyperbolic,`
   (the new key goes immediately before the closing `};` of `SCRAPERS`).

- [ ] **Step 5: Docs, env example and AGENTS rule (same commit)**

In `.env.example`, insert this block immediately **before** the line that starts with `# --- Qwen (Alibaba ModelStudio Token Plan)`:

~~~~markdown
# --- Hyperbolic (hidden card `hyperbolic`) -----------------------------------
# Prepaid credits via GET api.hyperbolic.xyz/billing/get_current_balance. Shown in
# Hyperbolic's own credit units (never converted to USD). Empty wallet = UNAVAILABLE.
# Multi-account: HYPERBOLIC_API_KEY_2, HYPERBOLIC_API_KEY_LABEL, ...
HYPERBOLIC_API_KEY=

~~~~

In `docs/setup.md`, insert this single table row immediately **before** the row that starts with `| `qwen` | Qwen | *no public API*` (inside the "Tracked cards and their credentials" table):

~~~~markdown
| `hyperbolic` | Hyperbolic | Prepaid credits in Hyperbolic's own units, funded backup row (hidden card, `shown: false`) | `HYPERBOLIC_API_KEY` (app.hyperbolic.xyz → Settings) | `api.hyperbolic.xyz/billing/get_current_balance` |
~~~~

In `docs/setup.md`, insert this section immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### Hyperbolic — prepaid credits (`hyperbolic`)

One metered row from `GET https://api.hyperbolic.xyz/billing/get_current_balance`
(`{ "credits": <number> }`). The endpoint is what Hyperbolic's dashboard and the
Eliza/AgentKit plugins call, but it is not in a published API reference and the
unit of `credits` is only community-attested, so the number is shown verbatim as
credits (`balance_credits`, like ChatGPT's) and never converted to USD. Zero shows
UNAVAILABLE. After setting your key, compare the card with the Hyperbolic dashboard
once to confirm the number matches.

```bash
HYPERBOLIC_API_KEY=
```

~~~~

In `AGENTS.md`, insert this bullet immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **Hyperbolic (`hyperbolic`) credits are never converted to USD.** `GET api.hyperbolic.xyz/billing/get_current_balance` (Bearer `HYPERBOLIC_API_KEY[_n]`) returns `{ credits }` in an unverified unit; emit `balance_credits` verbatim with `backup_enabled: true`. Zero/negative/non-numeric → `unavailableBucket` on declared `hyperbolic-balance[-n]`.
~~~~

- [ ] **Step 6: Run the verification gates**

Run each command; all must pass:

~~~~bash
npx tsx --test --test-name-pattern="^hyperbolic:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected:
- focused run: `ℹ pass 6` and `ℹ fail 0`
- full run: `ℹ tests 211`, `ℹ pass 211`, `ℹ fail 0` (197 baseline + 14 cumulative new tests across this series so far)
- typecheck: no output after the `tsc --noEmit` banner
- cards:check: `cards: 47 (<n> shown)`, no `warn` line, `cards:check OK`
- `Object.keys(SCRAPERS).length` is now **22** (checked by the later `scraperless audit` test once the series is finished; each task only asserts its own registration)

- [ ] **Step 7: Commit**

Stage exactly these paths (never `data/`, `.env` or any file not listed here):

~~~~bash
git add src/scraper/providers/hyperbolic.ts config/cards/hyperbolic.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(hyperbolic): add prepaid credits scraper"
~~~~
