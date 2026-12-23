# Quota Scraper Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the shared HTTP-metadata, non-routing informational-row, and unknown-reset primitives that the new consumer/IDE/Ollama/llama.cpp scrapers require without misclassifying them as quota capacity.

**Architecture:** Extend the existing bucket contract with optional fields (`info_only`, `capacity.balance_count`, `capacity.balance_unit_label`, `capacity.reset_unknown`) that default to absent so every existing card and stored snapshot stays unchanged. Enforce routing/alert/summary exclusions in shared pure modules (`src/lib/`, `src/scraper/calculator.ts`), and render them through the existing `BucketStatus` chip/text pipeline plus explicit row-body branches.

**Tech Stack:** TypeScript (ESM, Node 24), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3, Express, React 18 + Tailwind, Vite 6.

**Spec reference (endpoint formulas, not needed to run these 4 tasks):** `docs/scraper-plan.md` Phase 0 sections 0.1–0.5. The controller also tracks cross-subsystem work in `docs/superpowers/plans/2026-12-22-quota-scrapers-ledger.md`.

## Global Constraints

- **Never fabricate quota numbers:** when a credential is missing, plan inactive, or fetch fails, emit `unavailableBucket({ reason })`; never turn an unknown percentage or reset into a measured `0%` plan row.
- **Provider scrapers are pure data producers:** return `RawBucket[]`; enrichment and `gateBlockedPlanWindows()` run in `finalizeBuckets()` (`src/scraper/collect.ts`) — do not call them inside provider scrapers. Reuse the shared helpers added here.
- **`src/types/quota.ts` stays free of runtime imports** and must not import `src/cards/` (browser gets types only).
- **Shared rules live in `src/lib/`, not per-layer copies:** risk thresholds only in `src/scraper/calculator.ts`; priority constants and bucket status vocabulary only in `src/lib/status.ts`; availability/`next_pick`/`accountHasHeadroom` only in `src/lib/availability.ts`; summary row predicates only in `src/lib/summary.ts`; derived alerts only through `computeActiveAlerts()` in `src/lib/alerts.ts` (no alert path may throw).
- **Agent JSON stability:** additive optional fields only; do not rename existing fields or change values for existing providers (`info_only` and count fields are conditionally spread only on `info_only` rows; `status: 'info'` is emitted only for informational-only cards).
- **Hidden cards (`shown: false`) stay excluded** from scraper collection and summary panels. No card is flipped to `shown: true` in these tasks.
- **UI palette classes stay in `src/ui/lib/meta.ts`** (Tailwind scans `.ts`/`.tsx`, not JSON). Keep the neutral info chip classes literal strings in `statusMeta`.
- **Prebuilt UI is committed:** `dist-ui/` is tracked. Any task touching `src/ui/**` must run `npm run ui:build` and stage the rebuilt `dist-ui/` in the same commit (`git add -A dist-ui`).
- **No new npm dependencies.** Node 24 built-ins (`fetch`, `Response`, `Headers`, `AbortController`) and existing packages only.
- **Secret hygiene:** never log or persist cookies/bearer tokens in error messages, `unavailable_reason`, or `notes`. JSON parse errors on upstream bodies must not echo body snippets (Node's `SyntaxError` message can include body characters).
- **Git commit hygiene:** stage explicit paths only (never `git add .` or `git add -A` on the repo root). Do not commit `data/` or `.env`. Work on the feature branch/worktree assigned by the controller, never directly on `master` without explicit human consent.
- **Verification commands (from repo root on Windows Git Bash / PowerShell):**
  - Full unit suite: `npm test` (`tsx --test test/unit.test.ts`; zero external network calls in unit tests — stub `globalThis.fetch` in tests and restore in `finally`).
  - Focused test run: `npx tsx --test --test-name-pattern="<regex>" test/unit.test.ts` (verified working on Node v24.19.0 + tsx).
  - Typecheck: `npm run typecheck` (`tsc --noEmit`). UI build: `npm run ui:build` (`tsc -b && vite build`).
- **TDD rule:** write and run the failing test first (RED), confirm it fails for the stated missing-behavior reason, then write minimal code, run GREEN and full suite, then commit. Record RED and GREEN commands and output summaries in the task report file.

---

## File Structure

- `src/types/quota.ts` — shared bucket TypeScript types (`info_only`, `balance_count`, `balance_unit_label`, `reset_unknown`); no runtime imports.
- `src/types/state-schema.ts` — Zod validation of `data/state.json` buckets (`info_only` and new capacity fields optional).
- `src/scraper/providers/base.ts` — shared scraper primitives: `HttpError` with optional `retryAfterSeconds`, single-attempt `httpJsonMeta`, pure `parseRetryAfter` / `strictNumber` / `timestampMsFrom`, `infoBucket` builder, `planWindowBucket` `reset_unknown` pass-through.
- `src/lib/status.ts` — `PRIORITY.INFO_ONLY`, `PRIORITY.UNKNOWN_RESET`, `BucketStatus` `'info'`, `bucketStatus`, `bucketStatusLabel`.
- `src/lib/windows.ts` — `isPlanRow` excludes `info_only`.
- `src/lib/availability.ts` — `ProviderAvailability` `'info'`, `nextPickEligible`, `usableBackup`, `providerAvailability`, `gateBlockedPlanWindows` exclusions.
- `src/scraper/calculator.ts` — `enrichBucket` `info_only` branch and `classifyRisk` `resetUnknown` branch.
- `src/lib/summary.ts` — summary row predicates ignore `info_only` so `QuotaSummary` group counts stay clean without shape changes.
- `src/lib/alerts.ts` — threshold alert loop skips `info_only`.
- `src/agent/normalize.ts`, `src/agent/cli.ts` — additive agent JSON fields and `'info'` status mapping; CLI text renders counts/notes rather than percent bars.
- `src/ui/lib/meta.ts` — `statusMeta('info')` chip palette and label.
- `src/ui/lib/specs.ts` — `describeWindow` informational hover text.
- `src/ui/components/ProviderCard.tsx` — `WindowRow` info body and card row branch preventing `MeteredLine` for `info_only`; `PercentBody` unknown-reset label.
- `src/server/text-render.ts` — `STATUS_COLOR` and `rowFor` info/unknown-reset rendering.
- `src/lib/time.ts` — pure `formatResetLabel` shared by text renderer and agent normalizer.
- `test/unit.test.ts` — all new unit tests appended at end of file (uses fresh namespace aliases `scraperBase` / `statusLib` to avoid colliding with existing module-scope names).
- `dist-ui/` — rebuilt production bundle committed with each task that modifies `src/ui/**`.
- `AGENTS.md`, `docs/agent.md` — short invariant notes documenting `info_only` and `reset_unknown` semantics.

---

### Task 1: Strict parse, `Retry-After`, `httpJsonMeta`, and bucket builder primitives

**Files:**
- Modify: `src/types/quota.ts:103-173` (`capacity` fields + `info_only` on `NormalizedQuotaBucket`)
- Modify: `src/types/state-schema.ts:42-62` (`BucketSchema` capacity and top-level optional fields)
- Modify: `src/scraper/providers/base.ts:87-96` (`HttpError` 4th arg) and `src/scraper/providers/base.ts` after `httpJson` (lines 127+) plus `planWindowBucket` (lines 341-374)
- Test: `test/unit.test.ts` (append at end of file)

**Interfaces:**
- Consumes: existing `RawBucket`, `HttpError`, `HTTP_TIMEOUT_MS`, `planWindowBucket` in `src/scraper/providers/base.ts`.
- Produces (every later task and provider plan uses these exact names/signatures):
  - `NormalizedQuotaBucket.info_only?: boolean`
  - `NormalizedQuotaBucket.capacity.balance_count?: number` (>= 0)
  - `NormalizedQuotaBucket.capacity.balance_unit_label?: string` (<= 32 chars)
  - `NormalizedQuotaBucket.capacity.reset_unknown?: boolean`
  - `HttpError` 4th optional constructor parameter `readonly retryAfterSeconds?: number`
  - `parseRetryAfter(raw: string | null, nowMs?: number): number | undefined`
  - `httpJsonMeta<T>(url: string, init?: RequestInit, timeoutMs?: number): Promise<HttpJsonResult<T>>` where `HttpJsonResult<T> = { data: T; status: number; headers: Headers }` — single attempt, defaults `redirect: 'manual'`, throws `HttpError` with `retryAfterSeconds` on non-2xx, throws `Error("invalid JSON response from <origin+pathname> (HTTP <status>)")` without body text on bad JSON.
  - `strictNumber(raw: unknown): number | undefined` — accepts finite numbers and non-blank numeric strings; rejects `""`, whitespace, `null`, booleans, NaN/Infinity.
  - `timestampMsFrom(raw: unknown): number | undefined` — accepts epoch seconds in `[1e9, 1e11)` or epoch ms in `[1e12, 1e13)`, or ISO date strings, returning epoch ms with UTC year in `2001..2100`; otherwise `undefined`.
  - `infoBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_count?: number; balance_unit_label?: string; limit_label?: string; notes?: string; last_updated?: string }): RawBucket` — sets `tier_type: 'metered'`, `info_only: true`, `capacity.used_pct = 0`, `capacity.reset_in_seconds = 0`.
  - `planWindowBucket` accepts optional `reset_unknown?: boolean` and sets `capacity.reset_unknown = true` only when truthy.

- [ ] **Step 1: Write the failing test**

Append this block to `test/unit.test.ts` (namespace import avoids duplicate named bindings with existing imports at the top of the file):

```ts
// -----------------------------------------------------------------------------
// Scraper foundation: strict parsers, Retry-After, httpJsonMeta, info/reset buckets
// -----------------------------------------------------------------------------
import * as scraperBase from '../src/scraper/providers/base.js';

test('strictNumber: finite numbers and non-blank numeric strings only', () => {
  assert.equal(scraperBase.strictNumber(0), 0);
  assert.equal(scraperBase.strictNumber('46.4'), 46.4);
  assert.equal(scraperBase.strictNumber(' 0 '), 0);
  assert.equal(scraperBase.strictNumber(''), undefined);
  assert.equal(scraperBase.strictNumber('   '), undefined);
  assert.equal(scraperBase.strictNumber(null), undefined);
  assert.equal(scraperBase.strictNumber(true), undefined);
  assert.equal(scraperBase.strictNumber('abc'), undefined);
  assert.equal(scraperBase.strictNumber(Number.NaN), undefined);
  assert.equal(scraperBase.strictNumber(Infinity), undefined);
});

test('timestampMsFrom: epoch seconds, epoch ms, ISO, and implausible values', () => {
  assert.equal(scraperBase.timestampMsFrom('1788220800'), 1788220800000);
  assert.equal(scraperBase.timestampMsFrom(1788220800000), 1788220800000);
  assert.equal(
    scraperBase.timestampMsFrom('2026-09-01T00:00:00.000Z'),
    Date.parse('2026-09-01T00:00:00.000Z'),
  );
  assert.equal(scraperBase.timestampMsFrom(0), undefined);
  assert.equal(scraperBase.timestampMsFrom('0'), undefined);
  assert.equal(scraperBase.timestampMsFrom('not-a-date'), undefined);
  assert.equal(scraperBase.timestampMsFrom(null), undefined);
});

test('parseRetryAfter: integer seconds and HTTP dates relative to nowMs', () => {
  const nowMs = Date.UTC(2026, 0, 1, 0, 0, 0);
  assert.equal(scraperBase.parseRetryAfter('17', nowMs), 17);
  assert.equal(scraperBase.parseRetryAfter(' 0 ', nowMs), 0);
  assert.equal(
    scraperBase.parseRetryAfter(new Date(nowMs + 5000).toUTCString(), nowMs),
    5,
  );
  assert.equal(scraperBase.parseRetryAfter('garbage', nowMs), undefined);
  assert.equal(scraperBase.parseRetryAfter(null, nowMs), undefined);
});

test('httpJsonMeta: single attempt, manual redirect default, Retry-After on HttpError, no body echo on bad JSON', async () => {
  const originalFetch = globalThis.fetch;
  try {
    let calls = 0;
    let seenRedirect: RequestInit['redirect'];
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      calls += 1;
      seenRedirect = init?.redirect;
      return new Response('{"ok":true}', {
        status: 200,
        headers: { 'Content-Type': 'application/json', 'X-Test': 'yes' },
      });
    }) as typeof fetch;
    const ok = await scraperBase.httpJsonMeta<{ ok: boolean }>('https://example.invalid/v1/billing');
    assert.deepEqual(ok.data, { ok: true });
    assert.equal(ok.status, 200);
    assert.equal(ok.headers.get('x-test'), 'yes');
    assert.equal(seenRedirect, 'manual');
    assert.equal(calls, 1);

    globalThis.fetch = (async () => {
      calls += 1;
      return new Response('{"error":"slow down"}', {
        status: 429,
        headers: { 'Retry-After': '17' },
      });
    }) as typeof fetch;
    await assert.rejects(
      scraperBase.httpJsonMeta('https://example.invalid/v1/billing'),
      (err: unknown) => {
        assert.ok(err instanceof scraperBase.HttpError);
        assert.equal(err.status, 429);
        assert.equal(err.retryAfterSeconds, 17);
        return true;
      },
    );
    assert.equal(calls, 2, '429 must not be auto-retried by httpJsonMeta');

    globalThis.fetch = (async () =>
      new Response('not-json-secret-xyz', { status: 200 })) as typeof fetch;
    await assert.rejects(
      scraperBase.httpJsonMeta('https://example.invalid/v1/billing'),
      (err: unknown) => {
        assert.ok(err instanceof Error);
        assert.ok(!err.message.includes('secret-xyz'), 'parse error leaked body text');
        assert.match(err.message, /invalid JSON response/);
        return true;
      },
    );
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('infoBucket and planWindowBucket build schema-shaped buckets with optional flags', () => {
  const info = scraperBase.infoBucket({
    provider: 'perplexity',
    model_id: 'perplexity-pro',
    display_name: 'Perplexity · Pro Search',
    window_label: 'Pro Search',
    balance_count: 600,
    balance_unit_label: 'queries',
    notes: 'rolling count',
  });
  assert.equal(info.info_only, true);
  assert.equal(info.tier_type, 'metered');
  assert.equal(info.capacity.used_pct, 0);
  assert.equal(info.capacity.reset_in_seconds, 0);
  assert.equal(info.capacity.balance_count, 600);
  assert.equal(info.capacity.balance_unit_label, 'queries');

  const w = scraperBase.planWindowBucket({
    provider: 'trae',
    model_id: 'trae-usage',
    display_name: 'Trae · Plan credits',
    window_label: 'Plan credits',
    tier_type: 'periodic_fixed',
    used_pct: 20,
    reset_in_seconds: 0,
    reset_unknown: true,
  });
  assert.equal(w.capacity.reset_unknown, true);
  assert.equal(w.info_only, undefined);
});
```

- [ ] **Step 2: Run test to verify it fails**

Run:
`npx tsx --test --test-name-pattern="strictNumber|timestampMsFrom|parseRetryAfter|httpJsonMeta|infoBucket and planWindowBucket" test/unit.test.ts`

Expected: FAIL — all 5 new tests fail inside the test body with `TypeError: scraperBase.<name> is not a function` (the exports do not exist yet); `infoBucket`/`planWindowBucket` assertion fails because `info_only` / `reset_unknown` are not returned. This is an expected RED failure, not a test syntax error. Do not run `tsc` at RED because missing exports also make `tsc` fail as expected.

- [ ] **Step 3: Write minimal implementation**

3a. In `src/types/quota.ts`, add inside `NormalizedQuotaBucket.capacity` after `backup_enabled?: boolean;`:

```ts
    /** Informational count (e.g. remaining queries); used on info_only rows. */
    balance_count?: number;
    /** Unit label for balance_count, e.g. "queries". */
    balance_unit_label?: string;
    /** Reset time is unknown: reset_in_seconds holds placeholder 0 and must not drive risk or countdowns. */
    reset_unknown?: boolean;
```

and add a top-level field on `NormalizedQuotaBucket` right after `unavailable_reason?: string;` (before the closing brace):

```ts
  /** Informational status row — never a quota bar, never routable, never paid backup. */
  info_only?: boolean;
```

3b. In `src/types/state-schema.ts`, add inside `BucketSchema`'s `capacity` object after `backup_enabled: z.boolean().optional(),`:

```ts
    balance_count: z.number().min(0).optional(),
    balance_unit_label: z.string().max(32).optional(),
    reset_unknown: z.boolean().optional(),
```

and add on `BucketSchema` right after `unavailable: z.boolean().optional(),`:

```ts
  info_only: z.boolean().optional(),
```

3c. In `src/scraper/providers/base.ts`, replace `HttpError` with:

```ts
export class HttpError extends Error {
  constructor(
    readonly status: number,
    readonly url: string,
    readonly body: string,
    readonly retryAfterSeconds?: number,
  ) {
    super(`HTTP ${status} from ${url}`);
    this.name = 'HttpError';
  }
}
```

3d. In `src/scraper/providers/base.ts`, immediately after `httpJson` (before `export interface MinorMoney`), insert:

```ts
export interface HttpJsonResult<T> {
  data: T;
  status: number;
  headers: Headers;
}

/** Parse a Retry-After header value (integer seconds or HTTP date) into seconds from now. */
export function parseRetryAfter(raw: string | null, nowMs: number = Date.now()): number | undefined {
  if (raw === null) return undefined;
  const trimmed = raw.trim();
  if (/^\d+$/.test(trimmed)) return Number.parseInt(trimmed, 10);
  const at = Date.parse(trimmed);
  if (!Number.isFinite(at)) return undefined;
  return Math.max(0, Math.ceil((at - nowMs) / 1000));
}

/**
 * Single-attempt JSON fetch for new scrapers: does not auto-retry 429s, defaults
 * to manual redirects so credentials are never forwarded to another origin,
 * exposes response headers (Retry-After), and never echoes body text in parse
 * errors (upstream bodies can contain reflected tokens).
 */
export async function httpJsonMeta<T>(
  url: string,
  init: RequestInit = {},
  timeoutMs: number = HTTP_TIMEOUT_MS,
): Promise<HttpJsonResult<T>> {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(url, { redirect: 'manual', ...init, signal: ctrl.signal });
    const text = await res.text();
    if (!res.ok) {
      throw new HttpError(
        res.status,
        url,
        text.slice(0, 400),
        parseRetryAfter(res.headers.get('retry-after')),
      );
    }
    let data: T;
    try {
      data = (text ? JSON.parse(text) : {}) as T;
    } catch {
      const u = new URL(url);
      throw new Error(`invalid JSON response from ${u.origin}${u.pathname} (HTTP ${res.status})`);
    }
    return { data, status: res.status, headers: res.headers };
  } finally {
    clearTimeout(timer);
  }
}

/** Strict finite number from number or non-blank string (never "" -> 0). */
export function strictNumber(raw: unknown): number | undefined {
  if (typeof raw === 'number') return Number.isFinite(raw) ? raw : undefined;
  if (typeof raw !== 'string' || raw.trim() === '') return undefined;
  const n = Number(raw.trim());
  return Number.isFinite(n) ? n : undefined;
}

/** Normalize epoch seconds, epoch ms, or ISO string to epoch ms within 2001..2100. */
export function timestampMsFrom(raw: unknown): number | undefined {
  const inRange = (ms: number): boolean => {
    const y = new Date(ms).getUTCFullYear();
    return y >= 2001 && y <= 2100;
  };
  const n = strictNumber(raw);
  if (n !== undefined) {
    const ms = n >= 1e9 && n < 1e11 ? n * 1000 : n >= 1e12 && n < 1e13 ? n : undefined;
    return ms !== undefined && inRange(ms) ? ms : undefined;
  }
  if (typeof raw !== 'string') return undefined;
  const ms = Date.parse(raw);
  return Number.isFinite(ms) && inRange(ms) ? ms : undefined;
}
```

3e. In `src/scraper/providers/base.ts`, in `planWindowBucket` args add `reset_unknown?: boolean;` right after `resets_at?: string;`, and in its returned `capacity` object add `...(args.reset_unknown ? { reset_unknown: true } : {}),` immediately after `resets_at: args.resets_at,`. Then add `infoBucket` right after `planWindowBucket`:

```ts
/**
 * Informational bucket (runtime status or remaining-only count). Stored with
 * metered tier so capacity shapes pass state Zod, but `info_only` overrides
 * status, routing, summary and alert rules everywhere via shared predicates.
 */
export function infoBucket(args: {
  provider: Provider;
  model_id: string;
  display_name: string;
  window_label: string;
  account?: string;
  balance_count?: number;
  balance_unit_label?: string;
  limit_label?: string;
  notes?: string;
  last_updated?: string;
}): RawBucket {
  return {
    model_id: args.model_id,
    provider: args.provider,
    ...(args.account !== undefined ? { account: args.account } : {}),
    display_name: args.display_name,
    window_label: args.window_label,
    tier_type: 'metered',
    info_only: true,
    capacity: {
      used_pct: 0,
      reset_in_seconds: 0,
      ...(args.balance_count !== undefined ? { balance_count: args.balance_count } : {}),
      ...(args.balance_unit_label !== undefined
        ? { balance_unit_label: args.balance_unit_label }
        : {}),
      ...(args.limit_label !== undefined ? { limit_label: args.limit_label } : {}),
    },
    last_updated: args.last_updated ?? new Date().toISOString(),
    ...(args.notes !== undefined ? { notes: args.notes } : {}),
  };
}
```

- [ ] **Step 4: Run tests and typecheck to verify GREEN**

Run:
1. `npx tsx --test --test-name-pattern="strictNumber|timestampMsFrom|parseRetryAfter|httpJsonMeta|infoBucket and planWindowBucket" test/unit.test.ts`
   Expected: PASS — 5 tests passing, 0 failing.
2. `npm run typecheck`
   Expected: PASS (exit 0, no output errors).
3. `npm test`
   Expected: PASS — all pre-existing 72 tests plus the 5 new tests pass (77 total), no warnings.

- [ ] **Step 5: Commit**

```bash
git add src/types/quota.ts src/types/state-schema.ts src/scraper/providers/base.ts test/unit.test.ts
git commit -m "feat(scraper): add httpJsonMeta, Retry-After and strict bucket parse helpers"
```

---

### Task 2: `info_only` routing, status, summary, alert, and agent core semantics

**Files:**
- Modify: `src/lib/status.ts:12-65` (`PRIORITY`, `BucketStatus`, `bucketStatus`, `STATUS_LABEL`)
- Modify: `src/lib/windows.ts:43-46` (`isPlanRow`)
- Modify: `src/lib/availability.ts:24-30, 55-73` (note `accountHasHeadroom` needs no edit once `isPlanRow` excludes `info_only`), `128-131`, `141-180`
- Modify: `src/scraper/calculator.ts:127-148` (`enrichBucket` `info_only` branch after `unavailable` check)
- Modify: `src/lib/summary.ts:11-19` (`isCriticalRow`, `isHighRow`, `isUsableMeteredRow`)
- Modify: `src/lib/alerts.ts:52-56` (threshold loop skip `info_only`)
- Modify: `src/agent/normalize.ts:52-77` (`AgentBucket`), `115-136` (`NormalizedWindow`), `151-156` (`ProviderStatus`), `243-272` (`normalizeWindow`), `340-355` (`status` mapping in `normalizeOne`)
- Modify: `src/agent/cli.ts:96-98` (`pctLine` info branch)
- Modify: `src/ui/lib/meta.ts:80-88` (`statusMeta` `case 'info'` — required now so `BucketStatus` switch stays exhaustive for `tsc`)
- Modify: `src/server/text-render.ts:47-56` (`STATUS_COLOR` `info` entry — required now so `Record<BucketStatus, string>` stays exhaustive for `tsc`)
- Test: `test/unit.test.ts` (append after Task 1's block)
- Build output: `dist-ui/` (rebuilt because `src/ui/lib/meta.ts` changed, committed in this task)

**Interfaces:**
- Consumes: Task 1's `infoBucket`, `planWindowBucket` (`scraperBase` namespace import already at module scope in `test/unit.test.ts`), and existing test-file top-level imports `enrichBucket`, `PRIORITY`, `usableBackup`, `accountHasHeadroom`, `gateBlockedPlanWindows`, `nextPickEligible`, `providerAvailability`, `isPlanRow`, `computeActiveAlerts` (already imported in `test/unit.test.ts` — do not re-import them under the same names).
- Produces:
  - `PRIORITY.INFO_ONLY === 1000`; `BucketStatus` includes `'info'`; `bucketStatus(b)` returns `'info'` for non-unavailable `info_only` buckets; `bucketStatusLabel('info') === 'INFO'`.
  - `isPlanRow(b)` is `false` for `info_only` buckets; `nextPickEligible` and `usableBackup` return `false` for `info_only`; `enrichBucket` stamps `info_only` rows `{ waste_risk: 'NONE', routing_priority: PRIORITY.INFO_ONLY, waste_score: 0 }`; `gateBlockedPlanWindows` leaves `info_only` rows unstamped.
  - `ProviderAvailability` and agent `ProviderStatus` both include `'info'`; `providerAvailability` returns `'info'` when non-unavailable rows exist and all are `info_only`.
  - Agent `NormalizedWindow` conditionally adds `{ info_only: true, remaining_count: number | null, count_unit: string | null }` only on `info_only` rows and reports `used_pct: null`, `remaining_pct: null` on them.

- [ ] **Step 1: Write the failing test**

Append this block to `test/unit.test.ts` (uses existing imports from Tasks/file top and `scraperBase` from Task 1; no duplicate imports):

```ts
// -----------------------------------------------------------------------------
// info_only routing, status, summary predicates, and alert exclusions
// -----------------------------------------------------------------------------
import * as statusLib from '../src/lib/status.js';
import { isUsableMeteredRow, isHighRow, isCriticalRow } from '../src/lib/summary.js';

function makeInfoRow() {
  return enrichBucket(
    scraperBase.infoBucket({
      provider: 'perplexity',
      model_id: 'perplexity-pro',
      display_name: 'Perplexity · Pro Search',
      window_label: 'Pro Search',
      balance_count: 600,
      balance_unit_label: 'queries',
    }),
  );
}

test('info_only: bucket status is info and info rows are never plan rows', () => {
  const info = makeInfoRow();
  assert.equal(bucketStatus(info), 'info');
  assert.equal(statusLib.bucketStatusLabel('info'), 'INFO');
  assert.equal(isPlanRow(info), false);
  assert.equal(info.routing_priority, PRIORITY.INFO_ONLY);
  assert.equal(info.waste_risk, 'NONE');
});

test('info_only: never next pick, never backup, never summary metered/critical/high', () => {
  const info = makeInfoRow();
  assert.equal(nextPickEligible(() => undefined, [info])(info), false);
  assert.equal(pickTopRecommendation([info], () => true), undefined);
  assert.equal(pickTopRecommendation([info]), undefined);
  const cashInfo = { ...info, capacity: { ...info.capacity, balance_usd: 50, backup_enabled: true } };
  assert.equal(usableBackup(cashInfo), false);
  const hotInfo = { ...info, capacity: { ...info.capacity, used_pct: 100 } };
  assert.equal(isUsableMeteredRow(hotInfo), false);
  assert.equal(isCriticalRow({ ...hotInfo, waste_risk: 'CRITICAL' }), false);
  assert.equal(isHighRow({ ...hotInfo, waste_risk: 'HIGH' }), false);
});

test('info_only: providerAvailability is info when only info rows exist, ignores info in plan math', () => {
  const info = makeInfoRow();
  assert.equal(providerAvailability(undefined, [info]), 'info');
  assert.equal(providerAvailability(undefined, [{ ...info, unavailable: true }]), 'unavailable');

  const weekSpec = { windows: [{ id: 'x-weekly', kind: 'weekly' }] };
  const weekFull = enrichBucket(
    scraperBase.planWindowBucket({
      provider: 'x',
      model_id: 'x-weekly',
      display_name: 'X · Weekly',
      window_label: 'Weekly',
      tier_type: 'periodic_fixed',
      used_pct: 100,
      reset_in_seconds: 86400 * 6,
      limit_window_hours: 168,
    }),
  );
  assert.equal(accountHasHeadroom(weekSpec, [weekFull, info]), false);
  const gated = gateBlockedPlanWindows([weekFull, info], () => weekSpec);
  const keptInfo = gated.find((b) => b.model_id === 'perplexity-pro');
  assert.ok(keptInfo);
  assert.equal(keptInfo.routing_priority, PRIORITY.INFO_ONLY, 'gate must not cooldown info rows');

  const weekWithRoom = enrichBucket(
    scraperBase.planWindowBucket({
      provider: 'x',
      model_id: 'x-weekly',
      display_name: 'X · Weekly',
      window_label: 'Weekly',
      tier_type: 'periodic_fixed',
      used_pct: 50,
      reset_in_seconds: 86400 * 3,
      limit_window_hours: 168,
    }),
  );
  assert.equal(accountHasHeadroom(weekSpec, [weekWithRoom, info]), true);
});

test('info_only: never fires threshold alerts even above threshold (both metered storage and plan tier types)', () => {
  const info = makeInfoRow();
  const settings = {
    enabled: true,
    used_pct_threshold: 90,
    notify_unavailable: true,
    toast: true,
    cards: {},
  };
  const alertArgs = {
    settings,
    unavailableProviders: new Set<string>(),
    isShown: () => true,
    specFor: () => undefined,
  };
  const over = { ...info, capacity: { ...info.capacity, used_pct: 100 } };
  assert.deepEqual(computeActiveAlerts({ buckets: [over], ...alertArgs }), []);
  // Exercise the info_only guard directly with a non-metered tier too (at RED
  // the metered tier guard alone skips `over`, so only this variant fails).
  const planTierOver = { ...over, tier_type: 'periodic_fixed' as const };
  assert.deepEqual(computeActiveAlerts({ buckets: [planTierOver], ...alertArgs }), []);
});
```

- [ ] **Step 2: Run test to verify it fails**

Run:
`npx tsx --test --test-name-pattern="info_only:" test/unit.test.ts`

Expected: FAIL — 4 new tests fail with assertion errors (`bucketStatus(info)` is `'metered'` instead of `'info'`, `nextPickEligible` returns `true` for the `tier_type: 'metered'` row instead of `false`, `providerAvailability` returns `'available'` instead of `'info'`, etc.), not import errors. Do not modify `test/unit.test.ts` to match old behavior.

- [ ] **Step 3: Write minimal implementation**

3a. In `src/lib/status.ts`:
- Add `INFO_ONLY: 1000,` to `PRIORITY` after `EXHAUSTED: 999,`.
- Replace `BucketStatus` and `bucketStatus` and `STATUS_LABEL` with:

```ts
/** Single status vocabulary shared by the text report and the UI chip. */
export type BucketStatus = 'unavailable' | 'cooldown' | 'metered' | 'info' | WasteRiskLevel;
```

```ts
/** Map a bucket to its single status word (precedence: unavailable → info → cooldown → metered → risk). */
export function bucketStatus(b: NormalizedQuotaBucket): BucketStatus {
  if (b.unavailable) return 'unavailable';
  if (b.info_only) return 'info';
  if (isCooldown(b)) return 'cooldown';
  if (b.tier_type === 'metered') return 'metered';
  return b.waste_risk;
}
```

Add `info: 'INFO',` to `STATUS_LABEL` immediately after `metered: 'METERED',`.

3b. In `src/lib/windows.ts`, replace `isPlanRow`:

```ts
/** True for a plan-cap row (rolling/periodic, not metered or informational). */
export function isPlanRow(b: { tier_type?: string; info_only?: boolean }): boolean {
  return !b.info_only && b.tier_type !== 'metered';
}
```

3c. In `src/lib/availability.ts`:
- Change `ProviderAvailability` to:

```ts
export type ProviderAvailability = 'available' | 'backup' | 'cooldown' | 'unavailable' | 'info';
```

- In `usableBackup`, replace its first guard line with:
  `if (b.info_only || b.unavailable || isPlanRow(b)) return false;`
- In `gateBlockedPlanWindows`, replace the map callback's guard line with:
  `if (b.unavailable || b.info_only || isMetered(b) || !blocked.has(accountKey(b))) return b;`
- In `nextPickEligible`, replace its inner return callback body with:

```ts
  return (b) => {
    if (b.info_only) return false;
    if (isMetered(b)) return !b.unavailable;
    return hasRoutingHeadroom(b) && headroom.get(accountKey(b)) === true;
  };
```

- Replace `providerAvailability` in full:

```ts
/** Provider-level routing status over all of its buckets, across accounts. */
export function providerAvailability(
  spec: BucketSpec | undefined,
  rows: NormalizedQuotaBucket[],
): ProviderAvailability {
  if (rows.length === 0) return 'unavailable';

  const nonInfo = rows.filter((b) => !b.info_only);
  if (nonInfo.length === 0) {
    return rows.some((b) => !b.unavailable) ? 'info' : 'unavailable';
  }

  const planRows = nonInfo.filter(isPlanRow);
  if (planRows.length === 0) {
    // Meter-only providers (DeepInfra, DeepSeek) are usable while a row reports.
    return nonInfo.some((b) => !b.unavailable) ? 'available' : 'unavailable';
  }

  const byAccount = new Map<string, NormalizedQuotaBucket[]>();
  for (const b of planRows) {
    if (b.unavailable) continue;
    const key = b.account ?? '';
    const list = byAccount.get(key);
    if (list) list.push(b);
    else byAccount.set(key, [b]);
  }

  if ([...byAccount.values()].some((own) => accountHasHeadroom(spec, own))) return 'available';
  if (rows.some(usableBackup)) return 'backup';
  return nonInfo.some((b) => !b.unavailable) ? 'cooldown' : 'unavailable';
}
```

(`accountHasHeadroom` already filters via `isPlanRow`, so `info_only` rows are excluded from its headroom map automatically — do not duplicate that filter.)

3d. In `src/scraper/calculator.ts` `enrichBucket`, immediately after the `if (bucket.unavailable) { return markCooledDown(bucket); }` block and before `classifyRisk(...)`, insert:

```ts
  if (bucket.info_only) {
    return {
      ...bucket,
      waste_risk: 'NONE',
      routing_priority: PRIORITY.INFO_ONLY,
      waste_score: 0,
    };
  }
```

3e. In `src/lib/summary.ts`, replace the three predicates with:

```ts
export const isCriticalRow = (b: NormalizedQuotaBucket): boolean =>
  !b.unavailable && !b.info_only && b.waste_risk === 'CRITICAL';

export const isHighRow = (b: NormalizedQuotaBucket): boolean =>
  !b.unavailable && !b.info_only && b.waste_risk === 'HIGH';

/** A metered row that actually reported something (not unavailable or informational). */
export const isUsableMeteredRow = (b: NormalizedQuotaBucket): boolean =>
  !b.unavailable && !b.info_only && isMetered(b);
```

3f. In `src/lib/alerts.ts` threshold loop, add `if (b.info_only) continue;` immediately after `if (b.unavailable) continue;`.

3g. In `src/agent/normalize.ts`:
- In `AgentBucket`, add `info_only?: boolean;` after `unavailable_reason?: string;`, and add `balance_count?: number;` and `balance_unit_label?: string;` to `AgentBucket.capacity` after `limit_label?: string;`.
- In `NormalizedWindow`, add after `unavailable_reason: string | null;`:

```ts
  info_only?: boolean;
  remaining_count?: number | null;
  count_unit?: string | null;
```

- In `ProviderStatus`, add `| 'info'` after `| 'metered'`.
- In `normalizeWindow`, change the `const used = ...` line to:
  `const used = unavailable || bucket.info_only ? null : round(cap.used_pct, 1);`
  and add inside the returned object right after `notes: bucket.notes ?? null,`:

```ts
    ...(bucket.info_only
      ? {
          info_only: true,
          remaining_count: cap.balance_count ?? null,
          count_unit: cap.balance_unit_label ?? null,
        }
      : {}),
```

- In `normalizeOne`, replace the `const status: ProviderStatus = ...` ternary with:

```ts
  const status: ProviderStatus =
    availability === 'unavailable'
      ? 'unavailable'
      : availability === 'info'
        ? 'info'
        : availability === 'cooldown'
          ? 'cooldown'
          : availability === 'backup'
            ? 'backup'
            : hasPlanRows
              ? 'available'
              : 'metered';
```

3h. In `src/agent/cli.ts` `pctLine`, insert immediately after `const padded = label.padEnd(14);`:

```ts
  if (w.info_only) {
    if (!w.available) return `  ${padded}  UNAVAILABLE — ${unavailableReason(w, 'unknown')}`;
    if (w.remaining_count != null) {
      return `  ${padded}  ${w.remaining_count} ${w.count_unit ?? 'remaining'}`;
    }
    return `  ${padded}  ${w.notes ?? w.limit_label ?? 'informational'}`;
  }
```

3i. Exhaustive status maps broken by adding `'info'` to `BucketStatus` — update BOTH in this task so `tsc --noEmit` passes and `dist-ui/` is rebuilt in the same commit:
- In `src/ui/lib/meta.ts` `statusMeta` switch, add immediately after `case 'metered':` block (before `case 'CRITICAL':`):

```ts
    case 'info':
      return {
        emoji: 'ℹ️',
        label: 'INFO',
        chip: 'bg-zinc-500/15 text-zinc-300 border border-zinc-500/40',
        accent: 'before:bg-zinc-500',
        description: 'Informational status — not quota capacity',
      };
```

- In `src/server/text-render.ts` `STATUS_COLOR: Record<BucketStatus, string>`, add `info: '\x1b[36m',` immediately after `metered: '\x1b[1;34m',`.

- [ ] **Step 4: Run tests, typecheck, and rebuild UI to verify GREEN**

Run:
1. `npx tsx --test --test-name-pattern="info_only" test/unit.test.ts`
   Expected: PASS — all 4 `info_only` tests passing.
2. `npm run typecheck`
   Expected: PASS (exit 0 — `statusMeta` switch and `STATUS_COLOR` Record both exhaustive).
3. `npm test`
   Expected: PASS — all 77 prior tests plus 4 new tests pass (81 total), pristine output (no warnings).
4. `npm run ui:build`
   Expected: PASS — `src/ui/lib/meta.ts` changed so `dist-ui/` is rebuilt in this task.

- [ ] **Step 5: Commit**

Run `git status --short` first to confirm only intended files changed, then stage explicitly including `dist-ui`:

```bash
git add src/lib/status.ts src/lib/windows.ts src/lib/availability.ts src/scraper/calculator.ts src/lib/summary.ts src/lib/alerts.ts src/agent/normalize.ts src/agent/cli.ts src/ui/lib/meta.ts src/server/text-render.ts test/unit.test.ts
git add -A dist-ui
git commit -m "feat(quota): add info_only non-routing semantics across core and agent layers"
```

---

### Task 3: Render `info_only` rows in UI chip/body and text report, and rebuild `dist-ui/`

**Files:**
- Verify unchanged (already added in Task 2): `src/ui/lib/meta.ts` `statusMeta` `case 'info'` and `src/server/text-render.ts` `STATUS_COLOR` `info`
- Modify: `src/ui/lib/specs.ts:76-77` (`describeWindow` info branch)
- Modify: `src/ui/components/ProviderCard.tsx:495-511` (`WindowRow` body branch) and `src/ui/components/ProviderCard.tsx:1077, 1218-1221` (`MeteredLine` routing exclusion)
- Modify: `src/server/text-render.ts:129-134` (`rowFor` info branch — insert only the `b.info_only` block; `STATUS_COLOR` already has `info` from Task 2)
- Modify: `AGENTS.md` (one bullet under `### Data contract` documenting `info_only` semantics)
- Modify: `docs/agent.md:27-29` (include `'info'` in documented `status` vocabulary and note `info_only` window fields)
- Test: `test/unit.test.ts` (append after Task 2's block)
- Build output: `dist-ui/` (rebuilt, committed in this task)

**Interfaces:**
- Consumes: `BucketStatus` `'info'` from Task 2 (`statusMeta` switch input), `NormalizedQuotaBucket.capacity.balance_count` / `balance_unit_label` from Task 1, and existing test-file imports `enrichBucket` and `scraperBase` from Task 1.
- Produces:
  - `statusMeta('info')` returns `{ emoji: 'ℹ️', label: 'INFO', chip: 'bg-zinc-500/15 text-zinc-300 border border-zinc-500/40', accent: 'before:bg-zinc-500', description: 'Informational status — not quota capacity' }`.
  - `describeWindow(spec, infoRow)` returns `'Informational status — not quota capacity and not used for routing.'`.
  - `renderQuotaText` renders `info_only` rows with status label `INFO` and `<count> <unit>` (e.g. `600 queries`) without a percent bar.

- [ ] **Step 1: Write the failing test**

Append this block to `test/unit.test.ts` (`statusMeta`, `describeWindow`, `fallbackSpec`, `renderQuotaText` do not appear as top-level imports elsewhere in this file — verified by search):

```ts
// -----------------------------------------------------------------------------
// info_only rendering: status chip meta, hover text, and plain-text report
// -----------------------------------------------------------------------------
import { statusMeta } from '../src/ui/lib/meta.js';
import { describeWindow, fallbackSpec } from '../src/ui/lib/specs.js';
import { renderQuotaText } from '../src/server/text-render.js';

test('info_only UI meta and describeWindow label informational rows neutrally', () => {
  const m = statusMeta('info');
  assert.equal(m.label, 'INFO');
  assert.match(m.chip, /zinc-500/);
  const info = makeInfoRow();
  assert.equal(
    describeWindow(fallbackSpec('perplexity'), info),
    'Informational status — not quota capacity and not used for routing.',
  );
});

test('info_only text report renders INFO and count label without percent bar', () => {
  // 'perplexity' is a hidden template (shown:false) and filtered out of summaries;
  // use the shipped shown 'anthropic' card so the row is in visibleBuckets.
  const info = {
    ...makeInfoRow(),
    provider: 'anthropic',
    model_id: 'info-test-row',
    display_name: 'Anthropic · Info Probe',
    window_label: 'Info Probe',
  };
  const text = renderQuotaText({
    schema_version: 1,
    generated_at: new Date().toISOString(),
    source: 'mock',
    buckets: [info],
  });
  const rowLine = text.split('\n').find((l) => l.includes('Info Probe')) ?? '';
  assert.ok(rowLine.length > 0, 'expected an info row line in text report');
  assert.match(rowLine, /INFO/);
  assert.ok(rowLine.includes('600 queries'), `expected count label in: ${rowLine}`);
  assert.ok(!rowLine.includes('%'), `info row rendered a percentage: ${rowLine}`);
});
```

- [ ] **Step 2: Run test to verify it fails**

Run:
`npx tsx --test --test-name-pattern="info_only UI meta|info_only text report" test/unit.test.ts`

Expected: FAIL — the first test passes `statusMeta('info')` (already added in Task 2) and fails on the `describeWindow` assertion (pre-fix string is `'Pay-as-you-go balance used only after the plan\'s included quota is spent. It drains with usage and does not refill on a timer.'` because `info` has `tier_type: 'metered'`, vs the informational hover string); the second test fails on the row assertion because `rowFor` currently falls through to `isMetered`/`meteredValue` (no `INFO` label + `600 queries` text row). Both tests fail by assertion, not import error.

- [ ] **Step 3: Write minimal implementation**

3a. Verify `src/ui/lib/meta.ts` already contains the exact `case 'info'` object added in Task 2 Step 3i (do not insert a second `case 'info'` — duplicate switch case labels compile but are dead code and fail review). Reference object (must match verbatim):

```ts
    case 'info':
      return {
        emoji: 'ℹ️',
        label: 'INFO',
        chip: 'bg-zinc-500/15 text-zinc-300 border border-zinc-500/40',
        accent: 'before:bg-zinc-500',
        description: 'Informational status — not quota capacity',
      };
```

3b. In `src/ui/lib/specs.ts` `describeWindow`, add as the first line of the function body:

```ts
  if (bucket.info_only) return 'Informational status — not quota capacity and not used for routing.';
```

3c. In `src/ui/components/ProviderCard.tsx` `WindowRow`, replace the inner `<div className="mt-2">` conditional chain with:

```tsx
      <div className="mt-2">
        {isUnavailable ? (
          <p className="text-[11px] text-zinc-500 italic">
            {unavailableReason(bucket)}
          </p>
        ) : bucket.info_only ? (
          <p className="text-[11px] text-zinc-300">
            {bucket.capacity.balance_count !== undefined
              ? `${bucket.capacity.balance_count} ${bucket.capacity.balance_unit_label ?? 'remaining'}`
              : (bucket.notes ?? caption ?? '—')}
          </p>
        ) : display === 'currency' ? (
          <CurrencyBody bucket={bucket} caption={caption} compact={compact} />
        ) : display === 'note' ? (
          <p className="text-[11px] text-zinc-400">{bucket.notes ?? caption ?? '—'}</p>
        ) : (
          <PercentBody
            bucket={bucket}
            caption={caption}
            compact={compact}
            windowHours={windowHours(spec, bucket)}
            detail={detail}
          />
        )}
      </div>
```

In the same file, replace `const hasNonCurrencyRows = ...` with:

```tsx
  const hasNonCurrencyRows = orderedBuckets.some((b) => b.info_only || displayOf(spec, b) !== 'currency');
```

and in `visibleBuckets.map((b) => ...)` replace the outer ternary condition `hasNonCurrencyRows && displayOf(spec, b) === 'currency' ? (` with:

```tsx
            !b.info_only && hasNonCurrencyRows && displayOf(spec, b) === 'currency' ? (
```

3d. Verify `src/server/text-render.ts` `STATUS_COLOR` already has `info: '\x1b[36m',` from Task 2 Step 3i (do not add it twice — duplicate object keys fail typecheck). In `rowFor`, insert immediately after `const painted = color ? ...` and before `if (isMetered(b))` (do not redeclare `status`, `statusCell` or `painted` — they are already declared just above):

```ts
  if (b.info_only) {
    const value = b.capacity.balance_count !== undefined
      ? `${b.capacity.balance_count} ${b.capacity.balance_unit_label ?? 'remaining'}`
      : (b.notes ?? b.capacity.limit_label ?? 'informational');
    return `  ${label}  ${painted}  ${value}${nextTag}`;
  }
```

Note: our test assertion checks `rowLine.includes('600 queries')`; `value` above produces `600 queries` (no trailing word), which matches the assertion.

3e. In `docs/agent.md`, replace the `status` paragraph sentences (`status` uses the dashboard's vocabulary: … `or \`unavailable\`.`) with:

```markdown
`status` uses the dashboard's vocabulary: `available`, `backup` (plan spent but
a funded, enabled paid backup exists), `cooldown`, `metered` (meter-only card),
`info` (informational `info_only` status/count rows only — never quota or
routing picks), or `unavailable`. On `info_only` window entries `used_pct` and
`remaining_pct` are `null` and the object additionally carries `info_only: true`,
`remaining_count` and `count_unit`. Rows the card hides — a 0%-used 5h session
behind a fully spent weekly cap — are omitted from `five_hour`/`windows` here
too, so CLI output matches the web UI.
```

3f. In `AGENTS.md`, add this bullet at the end of `### Data contract` (before `### Agent layer`):

```markdown
- **Informational (`info_only`) buckets are not quota capacity.** Scrapers use
  `infoBucket()` for remaining-only counts or local runtime status. `info_only`
  rows carry `BucketStatus` `'info'` (`INFO` chip), never render a percent bar,
  are excluded from `isPlanRow`/`nextPickEligible`/`usableBackup`/summary status
  groups/threshold alerts, and never win `gateBlockedPlanWindows()` cooldowns.
  Only `providerAvailability` reports `'info'` when a card has only non-unavailable
  info rows.
```

- [ ] **Step 4: Run tests, typecheck, and rebuild UI**

Run:
1. `npx tsx --test --test-name-pattern="info_only" test/unit.test.ts`
   Expected: PASS — all 6 `info_only` tests (4 from Task 2 + 2 from Task 3) pass.
2. `npm test && npm run typecheck`
   Expected: PASS — full unit suite green (83 tests) and `tsc --noEmit` clean.
3. `npm run ui:build`
   Expected: PASS — `vite build` writes a new `dist-ui/index.html` and hashed assets under `dist-ui/assets/`; old hashed asset files are removed by Vite (`emptyOutDir` defaults true inside root).

- [ ] **Step 5: Commit (including rebuilt `dist-ui/`)**

```bash
git add src/ui/lib/specs.ts src/ui/components/ProviderCard.tsx src/server/text-render.ts AGENTS.md docs/agent.md test/unit.test.ts
git add -A dist-ui
git commit -m "feat(ui): render info_only informational buckets across card and text report"
```

---

### Task 4: Explicit `reset_unknown` handling in risk, UI countdown, text report, and agent JSON

**Files:**
- Modify: `src/lib/status.ts:12-20` (`PRIORITY.UNKNOWN_RESET = 50`)
- Modify: `src/scraper/calculator.ts:85-115` (`classifyRisk` 4th param) and `src/scraper/calculator.ts:136-140` (`enrichBucket` call passes `reset_unknown`)
- Modify: `src/lib/time.ts:39-45` (add `formatResetLabel`)
- Modify: `src/ui/components/ProviderCard.tsx:424-428, 440-447` (`PercentBody` elapsed bar and reset label)
- Modify: `src/ui/components/Dashboard.tsx:735` (`utilizationWindowsForGroup` `elapsedPct` null when `reset_unknown`)
- Modify: `src/server/text-render.ts:32` (import `formatResetLabel`, drop unused `resetSeconds`), `137-140` (`rowFor` uses `formatResetLabel`), `286` (`next` summary line uses `formatResetLabel`)
- Modify: `src/agent/normalize.ts:59-70` (`AgentBucket.capacity` adds `reset_unknown?: boolean`), `413` (`utilizationWindowsFor` `elapsedPct` null when `reset_unknown`), `243-262` (`normalizeWindow` reset handling), `691-702` (`recommendedNext` `reset_in` uses `formatResetLabel` and drops now-unused `resetIn` local), and extend existing `../lib/time.js` import with `formatResetLabel`
- Modify: `AGENTS.md` (extend the informational-bucket bullet with `reset_unknown` rule)
- Test: `test/unit.test.ts` (append after Task 3's block)
- Build output: `dist-ui/` (rebuilt, committed in this task)

**Interfaces:**
- Consumes: Task 1's `capacity.reset_unknown` on `NormalizedQuotaBucket` and `planWindowBucket`; Task 3's rebuilt `ProviderCard.tsx` (modify `PercentBody`, which Task 3 did not edit — clean non-overlapping hunks).
- Produces:
  - `PRIORITY.UNKNOWN_RESET === 50` (ranks below `LOW: 20` and above `METERED_FALLBACK: 99`).
  - `classifyRisk(used_pct: number, reset_in_seconds: number, tier_type: TierType, resetUnknown = false): RiskComputation` — existing 3-argument calls unchanged; when `resetUnknown` is true on a non-exhausted non-metered row, returns `{ waste_risk: 'NONE', routing_priority: 50, waste_score: 0 }`.
  - `formatResetLabel(cap: { resets_at?: string; reset_in_seconds?: number; reset_unknown?: boolean }): string` in `src/lib/time.ts` — returns `'unknown'` when `cap.reset_unknown` is true, else `formatDuration(resetSeconds(cap))`.
  - `enrichBucket` passes `bucket.capacity.reset_unknown === true` to `classifyRisk`.
  - UI `PercentBody` omits `elapsed_pct` when `reset_unknown` and renders the text `reset unknown` instead of `CountdownTimer`.
  - Agent `NormalizedWindow` reports `reset_in_seconds: null` and `reset_in: 'unknown'` when `capacity.reset_unknown` is true (`info_only` rows report `reset_in_seconds: null` and `reset_in: ''`, never consumed by `pctLine` info branch).

- [ ] **Step 1: Write the failing test**

Append this block to `test/unit.test.ts` (`timeLib` is a fresh namespace alias; `classifyRisk`, `enrichBucket`, `PRIORITY` already imported at top of file):

```ts
// -----------------------------------------------------------------------------
// capacity.reset_unknown: classifier neutrality and shared reset label
// -----------------------------------------------------------------------------
import * as timeLib from '../src/lib/time.js';

test('reset_unknown: classifyRisk and enrichBucket never score CRITICAL from zero reset seconds', () => {
  const unknown = classifyRisk(20, 0, 'periodic_fixed', true);
  assert.deepEqual(unknown, { waste_risk: 'NONE', routing_priority: 50, waste_score: 0 });
  const known = classifyRisk(20, 0, 'periodic_fixed');
  assert.equal(known.waste_risk, 'CRITICAL', '3-arg behavior must stay unchanged');

  const row = enrichBucket(
    scraperBase.planWindowBucket({
      provider: 'trae',
      model_id: 'trae-usage',
      display_name: 'Trae · Plan credits',
      window_label: 'Plan credits',
      tier_type: 'periodic_fixed',
      used_pct: 20,
      reset_in_seconds: 0,
      reset_unknown: true,
    }),
  );
  assert.equal(row.waste_risk, 'NONE');
  assert.equal(row.routing_priority, PRIORITY.UNKNOWN_RESET);
  assert.equal(row.routing_priority, 50);
  assert.equal(accountHasHeadroom(undefined, [row]), true);
  assert.equal(nextPickEligible(() => undefined, [row])(row), true);
});

test('formatResetLabel: unknown flag wins over placeholder zero seconds and resets_at', () => {
  assert.equal(timeLib.formatResetLabel({ reset_in_seconds: 0, reset_unknown: true }), 'unknown');
  assert.equal(
    timeLib.formatResetLabel({
      resets_at: new Date(Date.now() + 3600_000).toISOString(),
      reset_in_seconds: 0,
      reset_unknown: true,
    }),
    'unknown',
  );
  assert.equal(timeLib.formatResetLabel({ reset_in_seconds: 3600 }), '1h 0m');
});
```

- [ ] **Step 2: Run test to verify it fails**

Run:
`npx tsx --test --test-name-pattern="reset_unknown:|formatResetLabel:" test/unit.test.ts`

Expected: FAIL — both tests fail (first: `classifyRisk(20, 0, 'periodic_fixed', true)` returns `CRITICAL`/priority `1` because the 4th parameter is ignored; second: `timeLib.formatResetLabel is not a function`).

- [ ] **Step 3: Write minimal implementation**

3a. In `src/lib/status.ts` `PRIORITY`, add `UNKNOWN_RESET: 50,` after `LOW: 20,` and before `METERED_FALLBACK: 99,`.

3b. In `src/scraper/calculator.ts`, replace `classifyRisk` signature and insert the `resetUnknown` branch after the metered rule (`if (tier_type === 'metered') ...`) and before `// Rules 3-4`:

```ts
export function classifyRisk(
  used_pct: number,
  reset_in_seconds: number,
  tier_type: TierType,
  resetUnknown = false,
): RiskComputation {
```

```ts
  // Rule 2b: unknown reset — never classify expiry from placeholder 0 seconds.
  if (resetUnknown) {
    return { waste_risk: 'NONE', routing_priority: PRIORITY.UNKNOWN_RESET, waste_score: 0 };
  }
```

and in `enrichBucket` replace the `classifyRisk(...)` call arguments with:

```ts
  const { waste_risk, routing_priority, waste_score } = classifyRisk(
    bucket.capacity.used_pct,
    bucket.capacity.reset_in_seconds,
    bucket.tier_type,
    bucket.capacity.reset_unknown === true,
  );
```

Also update the doc comment above `classifyRisk` (lines 69-77) by inserting `1b. reset_unknown flag (plan rows) → NONE, priority 50, waste_score 0` between rule 1 and rule 2 so comments match behavior.

3c. In `src/lib/time.ts`, append at end of file:

```ts
/** Human label for time until reset: explicit "unknown" when reset timing is not reported. */
export function formatResetLabel(capacity: {
  resets_at?: string;
  reset_in_seconds?: number;
  reset_unknown?: boolean;
}): string {
  if (capacity.reset_unknown) return 'unknown';
  return formatDuration(resetSeconds(capacity));
}
```

3d. In `src/ui/components/ProviderCard.tsx` `PercentBody`:
- Replace `elapsedPct` computation with:

```tsx
  const elapsedPct =
    windowSeconds > 0 && !bucket.capacity.reset_unknown
      ? ((windowSeconds - bucket.capacity.reset_in_seconds) / windowSeconds) * 100
      : undefined;
```

- Replace the `<span className="text-zinc-500"> ... resets ... </span>` block with:

```tsx
        <span className="text-zinc-500">
          {bucket.capacity.reset_unknown ? (
            'reset unknown'
          ) : (
            <>
              resets{' '}
              <CountdownTimer
                reset_in_seconds={bucket.capacity.reset_in_seconds}
                resets_at={bucket.capacity.resets_at}
                className="text-zinc-300"
              />
            </>
          )}
        </span>
```

3e. In `src/server/text-render.ts`:
- Replace the import line `import { formatDuration, resetSeconds } from '../lib/time.js';` with `import { formatDuration, formatResetLabel } from '../lib/time.js';` (`formatDuration` is still used by `formatAge` and other lines; `resetSeconds` is no longer used once both call sites below use `formatResetLabel` — grep confirms no other `resetSeconds(` call in this file).
- Replace line 139 `const reset = ...` with:

```ts
  const reset = pad(formatResetLabel(b.capacity), ROW.reset, 'right');
```

(`'unknown'` is 7 characters, fitting `ROW.reset = 9` without truncation.)
- In `renderQuotaText`'s `next` detail line (~286), replace the whole line `const detail = ...` expression's reset portion by replacing that ternary statement with:

```ts
    const detail =
      isMetered(top)
        ? meteredValue(top)
        : `${fmtPct(freePct(top.capacity.used_pct))} free, resets in ${formatResetLabel(top.capacity)}`;
```

3f. In `src/agent/normalize.ts`:
- Add `reset_unknown?: boolean;` to `AgentBucket.capacity` after `resets_at?: string;`.
- Replace the top import line `import { formatDuration, resetSeconds } from '../lib/time.js';` with `import { formatDuration, formatResetLabel, resetSeconds } from '../lib/time.js';` (`formatDuration` stays used in warning/meta text and `resetSeconds` stays used in `normalizeWindow` and `utilizationWindowsFor`).
- In `normalizeWindow`, replace the `const resetIn = resetSeconds(cap);` line with:

```ts
  const resetIn = cap.reset_unknown || bucket.info_only ? null : resetSeconds(cap);
```

and replace `reset_in_seconds: resetIn,` and `reset_in: formatDuration(resetIn),` lines in its return object with:

```ts
    reset_in_seconds: resetIn,
    reset_in: bucket.info_only ? '' : formatResetLabel(cap),
```

- In `utilizationWindowsFor` (~line 413), replace the `elapsedPct` line with:

```ts
      elapsedPct: cap.reset_unknown ? null : elapsedPctOf(hours, resetSeconds(cap)),
```

(`UtilizationWindow.elapsedPct` accepts `number | null` and `windowScore` falls back to raw free % `100 - used` when null, avoiding a fake 100%-elapsed score from placeholder 0 seconds.)

- In `recommendedNext` (~lines 691-702), delete the `const resetIn = resetSeconds(top.capacity);` line (it becomes unused once `reset_in` changes) and change `reset_in` to:

```ts
    reset_in: metered ? '' : formatResetLabel(top.capacity),
```

3g. In `src/ui/components/Dashboard.tsx` `utilizationWindowsForGroup` (~line 735), replace the `elapsedPct` line with:

```tsx
      elapsedPct: b.capacity.reset_unknown ? null : elapsedPctOf(hours, resetSeconds(b.capacity)),
```

(`resetSeconds` remains used in this ternary's false branch, so leave its import on line 57 unchanged.)

- [ ] **Step 4: Run tests, typecheck, and rebuild UI**

Run:
1. `npx tsx --test --test-name-pattern="reset_unknown:|formatResetLabel:" test/unit.test.ts`
   Expected: PASS — 2 tests passing.
2. `npm test && npm run typecheck && npm run cards:check`
   Expected: PASS — all 85 unit tests pass, `tsc --noEmit` clean, `cards:check` exits 0.
3. `npm run ui:build`
   Expected: PASS — production bundle rebuilt in `dist-ui/`.

- [ ] **Step 5: Update `AGENTS.md` and commit**

Append these lines to the `info_only` bullet added in `AGENTS.md` under `### Data contract` (or add immediately below it as its own bullet):

```markdown
- **Unknown reset times use `capacity.reset_unknown: true`, never bare zero
  seconds.** `reset_in_seconds: 0` on a plan row means "resets now" to
  `classifyRisk`. When a provider reports real used % but no trustworthy reset
  timestamp (e.g. Trae CN aggregate credits), set `reset_unknown: true` so risk
  is `NONE` at `PRIORITY.UNKNOWN_RESET` (`50`) and UI/text/CLI show `unknown`
  rather than counting down from 0.
```

Then commit explicitly:

```bash
git add src/lib/status.ts src/scraper/calculator.ts src/lib/time.ts src/ui/components/ProviderCard.tsx src/ui/components/Dashboard.tsx src/server/text-render.ts src/agent/normalize.ts AGENTS.md test/unit.test.ts
git add -A dist-ui
git commit -m "feat(quota): handle capacity.reset_unknown without fake reset countdowns"
```

---

## Plan Self-Review Notes (author verification)

- **Spec coverage:** Phase 0.1 (`httpJsonMeta`, `Retry-After`, strict numbers/timestamps) → Task 1; Phase 0.2 (`optional` window + undeclared placeholder rule) is an orchestrator/scraper-level contract carried in the ledger and each provider's Global Constraints (no shared code change required — `reconcileCardWindows()` already implements the semantics); Phase 0.3 (`info_only` + counts) → Tasks 1–3; Phase 0.4 (`reset_unknown`) → Task 4; Phase 0.5 (`usableBackup` postpaid rule) is a Global Constraint (no code change — do not set `backup_enabled` on `spend_usd` rows).
- **Placeholder scan:** every code-changing step above contains concrete TypeScript/TSX blocks and exact test commands. No deferred stubs.
- **Type consistency:** `infoBucket` / `planWindowBucket` / `httpJsonMeta` / `strictNumber` / `timestampMsFrom` / `parseRetryAfter` / `formatResetLabel` names match across Tasks 1–4 and `docs/scraper-plan.md`. Tests avoid duplicate top-level binding names (`scraperBase`, `statusLib`, `timeLib` fresh; core helpers reused from existing top-of-file imports). Task 2 Step 3i adds `statusMeta` `case 'info'` and `STATUS_COLOR` `info` in the same task with a mandatory `ui:build` + `dist-ui` stage so every task's `tsc --noEmit` passes; Task 3 verifies both without duplicating them. Task 4 sweeps all four `reset_in`/`elapsedPct` consumers (`rowFor`, `renderQuotaText` next line, `normalizeWindow`/`recommendedNext` in `normalize.ts`, and `utilizationWindowsFor`/`utilizationWindowsForGroup` in agent and dashboard).
