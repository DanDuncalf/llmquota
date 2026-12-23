# Cursor Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement and register the Cursor (`cursor`) quota scraper for legacy monthly pools, unified weekly pools, Enterprise/pooled `usage-summary` fallback, and positive prepaid credits using a User API key exchange (or explicit cookie fallback), with full unit coverage and truthful card/env/docs updates.

**Architecture:** One pure-producer provider module `src/scraper/providers/cursor.ts` exposing pure payload mappers (`parseCursorPeriodUsage`, `parseCursorUsageSummary`) and a thin async transport wrapper (`scrapeCursor`) over `httpJsonMeta` that caches exchanged JWTs and quota snapshots in injectable in-memory caches and returns `unavailableBucket` on failure without ever throwing. Registered under key `'cursor'` in `SCRAPERS` (`src/scraper/collect.ts`) with four optional declared windows on `config/cards/cursor.json` (still `shown: false`); enrichment and account gating stay in `finalizeBuckets()` downstream. All tests live in `test/unit.test.ts` using a `cursorMod` namespace import, `cursor*`-prefixed helpers, and in-memory fixtures with zero network I/O.

**Tech Stack:** TypeScript (ESM, Node 24, `node:crypto` `createHash`), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 card schema, shared helpers from `src/scraper/providers/base.ts`.

## Global Constraints

1. data/state.json is the daemon's file. Out-of-band/manual scrapes by agents or tests must NEVER overwrite it; use --once --out=<other path> / SCRAPE_OUT or call the exported scraper function directly. data/ and .env are gitignored and must never be committed.
2. Never fabricate quota numbers. Missing credential, no active plan, failed request, HTTP 401/403/429, timeout, or unparseable/unknown fields → unavailableBucket({ reason }) (never a measured 0% plan row, never infer plan limit from observed peak remaining or plan tier price tables).
3. Provider scrapers are pure data producers: return Promise<RawBucket[]> and catch every error inside so the scraper never throws out of the daemon tick. Do NOT call enrichBucket() or gateBlockedPlanWindows() inside the scraper — finalizeBuckets() in src/scraper/collect.ts does that.
4. Reuse shared helpers from src/scraper/providers/base.ts (planWindowBucket, meteredBucket, unavailableBucket/failBuckets, infoBucket from Foundation Task 1, roundPct, roundMoney, strictNumber/timestampMsFrom/httpJsonMeta from Foundation Task 1 where applicable). Do not re-implement status, availability, recommendation, or summary logic locally in scrapers or src/agent/.
5. src/types/quota.ts stays free of runtime imports and never imports src/cards/. Adding fields is optional-only and backward compatible with StateSchema in src/types/state-schema.ts.
6. Account windows stack by kind via accountHasHeadroom (MIN_FREE_PCT = 10 in every declared cap kind for at least one account); same kind = alternative pools; optional: true windows are omitted ONLY on explicit plan-capability signals (hide_daily_quota, allowance_usd === 0, plan-lacks-cap), never because of a parse error — parse failure on an expected window emits unavailableBucket with that exact window's model_id. Total/provider failure returns one provider-level unavailableBucket whose model_id is NOT a declared window id (undeclared placeholder id specified per provider), letting reconcileCardWindows suppress duplicate synthesized rows.
7. Tier types are only 'rolling_window' | 'periodic_fixed' | 'metered'; window display only 'percent' | 'currency' | 'note'. Label plan windows by duration (limit_window_hours) where labels denote length; never label weekly by array position because primary_window can vary.
8. Backup/paid overflow: set capacity.backup_enabled: true on metered rows ONLY when provider toggle/wallet is enabled AND funded (positive balance_usd/balance_credits). usableBackup() only counts positive balance_usd/balance_credits, so postpaid spend/cap rows (spend_usd only, e.g. Kiro overage charges or Cursor on-demand cap) leave backup_enabled unset — never mark them backup capacity.
9. info_only rows (Foundation) are non-routing informational status/count rows: only via infoBucket(), never percent bars, never next_pick/backup/alerts. reset_unknown rows use capacity.reset_unknown: true with reset_in_seconds: 0 placeholder and never compute resets_at from bonus pack expiries.
10. Multi-account API-key providers use numbered env convention via keyedAccounts(baseVar)/keyAccountName/accountModelSuffix from base.ts where the WP specifies it; OAuth/cookie single-session providers follow their WP's exact env credential rules and stamp account only from verified identity or explicit env label (never guess identity from /u/N browser slot index). A single unlabeled account keeps prior rendering conventions.
11. Secret hygiene: NEVER read browser cookie databases, DPAPI/App-Bound stores, Cursor state.vscdb, or gh credential files; NEVER print or log env tokens, cookies, OAuth bearers, or auth headers to console or into unavailable_reason/notes; redact known secret substrings from error strings; never pass secrets in URLs or process argv (if curl ever needed, cookie/header via curl -K - stdin like claude.ts); never call provider write endpoints (SetHardLimit, ExchangeToken refresh rotation, Set*, Create*, Revoke*, SSE chat/ask endpoints). Never self-refresh or write back another tool's rotating refresh-token store (Grok ~/.grok/auth.json, Kiro tokens, Trae OAuth).
12. Transport safety: default 10–15s timeout, redirect: 'manual' (reject cross-origin 3xx rather than following credentials), host allowlists per provider (send OAuth/bearer tokens only to specified provider hosts; never send OLLAMA_API_KEY to OLLAMA_HOST local proxy or arbitrary hosts). Honor 429 Retry-After (respect backoff; do not tight-loop retry on 401/403/429). Cache Ollama /api/balance >=60s (10 req/min shared user limit) and Cursor quota reads >=120s. Never probe quota by making inference/chat requests (burns user quota or creates threads).
13. Credential source precedence: explicit env credential first; OAuth-file fallbacks ONLY where the WP specifies an official CLI credential file read-only (Grok ~/.grok/auth.json) — never write to credential files. Never fall back from an explicit env credential to a different local account/org's cache (account mixing fabricates quota).
14. Hidden template rule: all new/updated provider cards in these tasks ship with "shown": false. Card ids and existing aliases of other cards are join keys — never steal aliases already owned by another card (e.g. do not put 'google' on gemini-app, or 'ollama' on ollama-cloud). Card URLs use http(s) only.
15. Tests: project unit suite is `npm test` (`tsx --test test/unit.test.ts`) and pure unit tests in test/unit.test.ts must make zero external network calls (inject transport or stub globalThis.fetch and restore in finally). Append tests with fresh top-level names/namespaces — never duplicate an existing import binding in test/unit.test.ts. Fixtures use fake tokens (e.g. 'cookie-value-123', 'test-jwt'), fake emails (user@example.com), and no real account emails/keys. Before each commit, grep changed files for token patterns (sk-ant-sid, ghp_, gho_, github_pat_, real sk-kimi-*) — zero matches.
16. Verification gates per task: focused unit tests GREEN + `npm test` full suite pass + `npm run typecheck` pass + `npm run cards:check` pass (for any task touching card JSON or scrapers; run it on every task as cheap insurance). Any task changing src/ui/** MUST run `npm run ui:build` and stage rebuilt dist-ui/ in the same commit via `git add -A dist-ui` (and commit only explicit paths otherwise, never `git add .` or bare `git add -A`). UI palette classes belong only in src/ui/lib/meta.ts.
17. Docs stay truthful: update .env.example with blank placeholders and manual credential instructions, docs/setup.md provider section, config/cards/<id>.json notes (remove stale 'console-only' notes once scraper works), and AGENTS.md provider quirk bullets that change (especially Cursor console-only bullet and Windsurf credit-only note) in the SAME task commit as the code. Do not bump package.json version or edit README Version history during subagent tasks (orchestrator/human handles release versioning at the end).

**WP-01 Cursor-specific global constraints (binding on Task 5):**

- **Allowed hosts and exact URLs only:**
  - Exchange: `https://api2.cursor.sh/auth/exchange_user_api_key`
  - DashboardService RPCs (base `https://api2.cursor.sh/aiserver.v1.DashboardService`): `GetCurrentPeriodUsage`, `GetPlanInfo`, `GetComplatCreditBalance` (exact spelling `GetComplatCreditBalance`). No other `api2.cursor.sh` paths.
  - Cookie/derived-cookie summary: `GET https://cursor.com/api/usage-summary` only. Never call `api.cursor.com` (Team Admin API), `https://cursor.com/api/usage` (legacy request-count endpoint), or `https://cursor.com/api/auth/stripe` in this MVP.
- **Headers per request type (exact):**
  - Exchange (`POST`): headers object is exactly `{ Authorization: 'Bearer ' + apiKey, 'Content-Type': 'application/json' }` and body `'{}'`. NEVER include `Connect-Protocol-Version`, `x-cursor-team-id`, or any `x-cursor-client-*` header on exchange.
  - DashboardService RPCs (`POST`): headers `{ Authorization: 'Bearer ' + accessToken, 'Content-Type': 'application/json', 'Connect-Protocol-Version': '1' }` plus `'x-cursor-team-id': teamId` ONLY when `env.CURSOR_TEAM_ID` is non-blank after trim. Body `'{}'`. NEVER send the raw `crsr_` API key as bearer on an RPC; NEVER send `x-cursor-client-*`.
  - `usage-summary` (`GET`): headers `{ Cookie: cookieHeader, Accept: 'application/json' }` where `cookieHeader` is `WorkosCursorSessionToken=<urlencoded>` — NEVER `Authorization: Bearer` and never a bare cookie string without the `WorkosCursorSessionToken=` name.
- **Credential precedence (no account mixing):**
  1. `env.CURSOR_API_KEY` trimmed non-blank → API-key exchange path ONLY. On exchange failure, RPC failure after the single 401 retry, or missing period percent + missing `usage-summary` allowance, return lone `cursor-usage` `unavailableBucket`. NEVER use `env.CURSOR_COOKIE` on this path and NEVER fall back from a set-but-failing `CURSOR_API_KEY` to `CURSOR_COOKIE`. The `usage-summary` percent-missing fallback on this path uses ONLY the derived cookie built from that same account's exchanged JWT (`sub` last non-empty `|` segment + `::` + JWT).
  2. `CURSOR_API_KEY` absent/blank and `env.CURSOR_COOKIE` trimmed non-blank → cookie path ONLY: normalize `CURSOR_COOKIE` (accept bare value, `WorkosCursorSessionToken=…`, or full `;`-separated Cookie header; decode once safely then `encodeURIComponent` to avoid double-encoding) and call `https://cursor.com/api/usage-summary` once. Never call `api2.cursor.sh` on the cookie-only path.
  3. Neither set → lone `cursor-usage` `unavailableBucket` telling the user to set `CURSOR_API_KEY` or `CURSOR_COOKIE`, with ZERO transport calls.
- **In-memory cache pins:** JWT cache keyed by `sha256(apiKey)` hex, storing `{ accessToken, expMs }` with `expMs = expSec * 1000` from JWT `exp` (fallback `nowMs + 3_600_000` when `exp` unparseable); cached JWT reused only when `!force && expMs - nowMs >= 300_000` (5-minute safety margin before `exp`, spec §3). On a DashboardService RPC `HttpError` 401: force ONE re-exchange and retry that RPC ONCE (max 2 RPC calls per `callAuthedRpc`, max 1 forced re-exchange). Ignore `refreshToken` forever — never call `/oauth/token`. Quota cache TTL is `CURSOR_QUOTA_CACHE_TTL_MS = 120_000` (exact 120s) keyed by hashed credential identity + team id; only non-empty successful bucket sets are cached (placeholders/failures are not cached). `scrapeCursor(deps)` uses `deps.caches ?? defaultCaches`; tests ALWAYS pass an explicit `caches` bag (fresh `createCursorCaches()` or one deliberately shared across calls inside one test), so parallel/independent tests never leak cache and zero-arg `scrapeCursor()` (daemon) shares module-level `defaultCaches` across ticks.
- **Transport hygiene:** every `fetchJson`/`httpJsonMeta` call passes `redirect: 'manual'` in `init` and `HTTP_TIMEOUT_MS` as 3rd argument. Use `httpJsonMeta` (never `httpJson`, which retries 5xx). Never sleep/retry on 429: `HttpError.retryAfterSeconds` is surfaced in the unavailable reason and the call returns immediately. Never call `SetHardLimit`, `Set*`, `Create*`, `Revoke*`, `ExchangeToken`, SSE/chat/ask/inference endpoints, or read `state.vscdb` / browser cookie stores / credential files.
- **Secret redaction:** `CURSOR_API_KEY`, `CURSOR_COOKIE` (and normalized cookie header), exchanged JWT `accessToken`, and derived `Cookie` header value are tracked in an in-memory `secretValues: string[]` and replaced with `<redacted>` in any non-`HttpError` message, followed by generic pattern scrubs for `Bearer …`, `sessionKey=…`, and `Cookie: …` header strings. For `HttpError`, build fixed non-secret templates from `status` and `retryAfterSeconds` only — never interpolate `err.message`, `err.body`, or URLs containing user data. Never `console.log`/`console.error` caught errors or headers in `cursor.ts`.
- **Pure parser rules:** never call `Date.now()` or `resetSecondsFrom` inside `parseCursorPeriodUsage`, `parseCursorUsageSummary`, or their pure row helpers. Compute `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))` and `resets_at = new Date(endMs).toISOString()` from explicit `nowMs`, `last_updated: new Date(nowMs).toISOString()`, `used_pct` pre-rounded with `roundPct` (0–100 percent units — never multiply `autoPercentUsed`/`apiPercentUsed`/`totalPercentUsed` by 100). When a plan percent exists but its reset timestamp is missing, emit `reset_unknown: true` and omit `resets_at` rather than inventing one.
- **Single-account convention:** WP-01 specifies single `CURSOR_API_KEY`/`CURSOR_COOKIE` session (not `keyedAccounts`); stamp `provider: 'cursor'`, omit `account`, never stamp email/userId into `account`. Total-failure placeholder `model_id` is always `'cursor-usage'` (undeclared). Card `id` stays `'cursor'`, `shown: false`, palette `'emerald'`, aliases unchanged, and all 4 declared windows carry `optional: true`.

## Plan Notes and Reconciliations

- **Task numbers:** all of WP-01 ships cohesively in **Task 5**. **Task 6 is `UNUSED`** — do not dispatch or create a `### Task 6:` heading for it (legacy/Enterprise handling is small enough that splitting it would leave a broken intermediate card, which fails the task right-sizing rule).
- **`kind` schema verification (no conflict):** `src/cards/vocab.ts` exports `WINDOW_KINDS = ['five_hour', 'weekly', 'daily', 'monthly', 'metered', 'other']`, `WINDOW_TIERS = ['rolling_window', 'periodic_fixed', 'metered']`, `WINDOW_DISPLAYS = ['percent', 'currency', 'note']`. `src/cards/spec.ts` `CardWindowSchema` validates `kind: z.enum(WINDOW_KINDS)`, `tier`, `hours: z.number().positive().max(24 * 400).optional()`, `optional`, `display`. WP-01's `kind: "monthly"` / `"weekly"` / `"metered"`, `tier`, `display`, and `hours: 168` all validate unchanged — no `kind` substitution is needed and `npm run cards:check` passes.
- **Enterprise cents `roundPct` formula resolution (spec prose wins over WP parenthetical):** `roundPct` in `src/scraper/providers/base.ts` is `Math.round(clamp(n, 0, 100) * 10) / 10` — it takes an already-0–100 percentage and rounds to 0.1. Therefore `roundPct(71)` is `71`, NOT `0.7`. Spec §3 Enterprise cents mapping is `used_pct = used / limit * 100` on cent amounts: `used: 71, limit: 10000` → `71 / 10000 * 100 = 0.71` → `roundPct((71 / 10000) * 100) = roundPct(0.71) = 0.7`. WP-01 matrix item 5's shorthand "`roundPct(71)` = `0.7`" is a typo for `roundPct(71 / 10000 * 100)`. Implementation uses `roundPct((usedCents / limitCents) * 100)` and test #5 asserts `0.7` while asserting `roundPct(71) === 71` to lock the helper behavior.
- **Renewal attachment design (pinned):** `parseCursorPeriodUsage` attaches `opts.renewal` onto **only the first emitted plan bucket** (`rows[0]`), never to later buckets or credits. The scraper wrapper builds `opts.renewal` from monthly `billingCycleEnd` as `{ at: new Date(billingCycleEndMs).toISOString(), cycle: 'monthly', ...(planName ? { plan: planName } : {}), source: 'provider_api' }` (only when `billingCycleEndMs` is parseable). On unified weekly rows, `resets_at`/`reset_in_seconds` stay on weekly `includedUsageResetsAt` while `renewal.at` is monthly `billingCycleEnd` (spec §3). `parseCursorUsageSummary(summary, nowMs)` has no `renewal` argument in its pinned signature, so it attaches `renewal` `{ at: ISO(billingCycleEnd), cycle: 'monthly', source: 'provider_api' }` directly onto its single emitted `cursor-models-monthly` row when `billingCycleEnd` parses.
- **`usage-summary` branch pin (matrix item 5):** spec §3 defines `individualUsage.overall` or `teamUsage.pooled` with `used`/`limit` in **cents** for Enterprise pooled contracts; it does not define `individualUsage.plan` percent fields. Pinned branch: try `individualUsage.overall` when `enabled !== false` with finite `used` and `limit > 0`, else `teamUsage.pooled` under the same rule; emit one `cursor-models-monthly` row with `used_pct = roundPct((used / limit) * 100)` and `capacity.limit_label = '$' + (used/100).toFixed(2) + ' of $' + (limit/100).toFixed(2)` (for `71`/`10000` that is `'$0.71 of $100.00'`). `usage` / `maxRequestUsage` legacy fields are ignored (return `[]`, never `0%`). `reset_unknown`/`resets_at` follow the same rule as legacy rows.
- **Spec optional features scoped out of MVP (deliberate, per YAGNI):**
  - `GetSandUsageStatus` is NOT fetched: spec marks it optional for an extra non-shared pool and only offers its `nextResetTimestampUtc` as a weekly-reset fallback when `isUnified === true`. If `planInfo.includedUsageResetsAt` is absent on a unified row, the parser emits `reset_unknown: true` and no `resets_at` — it never copies monthly `billingCycleEnd` into weekly `resets_at`.
  - Legacy `GetCreditGrantsBalance` + Stripe `customerBalance` are not fetched in MVP; `cursor-credits` comes from `GetComplatCreditBalance` `usdRemainingCents` (positive only → `balance_usd = roundMoney(cents / 100)`, `backup_enabled: true`; zero/absent/failed → omitted). Cookie-only path emits no `cursor-credits` row in MVP.
  - Because `parseCursorCredits` is not used as an exported parser, it is **not exported** (matrix allows omitting it when not exported; credit behavior is tested end-to-end through `scrapeCursor` in matrix item 6).
  - Postpaid on-demand (`GetHardLimit` / `individualUsage.onDemand`) rows are omitted in MVP rather than emitting an undeclared `model_id` or a `spend_usd` row that could be mistaken for backup capacity (Global Constraints 8 & 14). `planUsage.totalSpend`/`limit` cents are never converted into Other Models pool dollars (`planUsage.limit` is not the Other Models pool size, spec §3).
  - `GetPlanInfo` and `GetComplatCreditBalance` are best-effort after `GetCurrentPeriodUsage` succeeds (failures caught → `undefined`, never failing valid plan rows and never triggering extra 401 re-exchanges).
- **Test card spec and pipeline helpers (verified against current code):**
  - Tests load `config/cards/cursor.json` directly via `node:fs` + `CardSpecSchema.parse` and spread `{ source: 'shipped', source_path: 'config/cards/cursor.json' }` to satisfy `LoadedCard` — avoiding `findCard('cursor')`'s `data/cards` user-override shadowing and `registry.ts`'s `.env` side effect. This object is a real typed `LoadedCard` accepted by `accountHasHeadroom(spec, rows)`, `reconcileCardWindows(card, delivered)`, and `finalizeBuckets(raw, specFor)`.
  - `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]` (`src/scraper/cards.ts:75`) skips missing `optional: true` windows and returns `delivered` unchanged when an unavailable bucket has an undeclared `model_id` (`cursor-usage`).
  - `accountHasHeadroom(spec, rows)` and `nextPickEligible(specFor, buckets)` (`src/lib/availability.ts:55,141`) take `(spec, rows)` and `(specForFn, buckets)` returning a predicate respectively. Tests run raw parser/scraper output through `finalizeBuckets(raw, specFor)` from `src/scraper/collect.ts`, which is literally `sortByRoutingPriority(gateBlockedPlanWindows(raw.map(enrichBucket), specFor))`, so priority `999` assertions exercise the real shared pipeline (never called inside `cursor.ts`).
  - `enrichBucket`, `accountHasHeadroom`, `nextPickEligible`, `gateBlockedPlanWindows`, `usableBackup`, `PRIORITY`, `test`, `assert`, and `scraperBase` are ALREADY imported at top level (or earlier appended blocks) of `test/unit.test.ts` and are NOT re-imported by this plan. Fresh bindings added at the start of our appended block: `cursorFs`, `cursorMod`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `LoadedCard` (type), `QuotaRenewal` (type) — all verified absent from `test/unit.test.ts` (1644 lines at planning time). `cursorTestCard`/`cursorMakeJwt`/`cursorMakeFetch` are fresh helper names; `test/unit.test.ts` has zero existing `cursor` references.
  - `SCRAPERS` in `src/scraper/collect.ts` is `Record<string, ProviderScraper>`; registering `'cursor': scrapeCursor` works because `scrapeCursor(deps?: CursorScraperDeps)` has only optional parameters and is therefore assignable to `ProviderScraper = () => Promise<RawBucket[]>`.
  - `parseCursorPeriodUsage` signature uses the WP-pinned `opts?: { unified: boolean; weeklyResetMs?: number; planName?: string; renewal?: QuotaRenewal }` (`opts` itself optional, `opts.unified` required whenever `opts` is passed).
- **Files intentionally NOT touched:** `package.json` version and `README.md` Version history (constraint 17); `README.md` provider text (line 169 still truthfully lists Cursor among hidden shipped templates because `shown: false` is kept); `docs/cards.md` count/table (runbook §5.1 assigns `docs/cards.md` updates to WP-04/WP-06 only); `docs/scraper-plan.md` (no live test proved a spec error); `dist-ui/` (no `src/ui/**` changes); `data/` and `.env` (never touched).
- **Live verification (controller runs after review, never by unit tests):** ledger section 7 snippet with `WP_MODULE="./src/scraper/providers/cursor.ts" WP_FN="scrapeCursor" WP_SECRET_VARS="CURSOR_API_KEY CURSOR_COOKIE"`; `scrapeCursor()` writes zero files and never touches `data/state.json`.

## File Structure

- Create `src/scraper/providers/cursor.ts` — pure parsers, in-memory JWT/quota caches, User-key exchange + DashboardService RPC transport, cookie `usage-summary` path, redacted error reasons.
- Modify `src/scraper/collect.ts` — import `scrapeCursor` and add `'cursor': scrapeCursor` to `SCRAPERS`.
- Modify `config/cards/cursor.json` — set `url` to `https://cursor.com/dashboard/api`, declare the 4 `optional: true` windows, replace console-only `notes`; keep `id`, `label`, `company`, `website`, `palette`, `order`, `aliases`, `shown: false`, `usage`.
- Modify `test/unit.test.ts` — append `cursor*` helpers and 14 `cursor:`-named tests (all selected by `--test-name-pattern="^cursor"`).
- Modify `.env.example` — blank `CURSOR_API_KEY=`, `CURSOR_COOKIE=`, `CURSOR_TEAM_ID=` with User-vs-Admin key and precedence comments.
- Modify `docs/setup.md` — `cursor` row in the credential table + `### Cursor — User API key (or session cookie)` subsection after GitHub Copilot.
- Modify `AGENTS.md` — replace only the Cursor console-only clause at the end of the GitHub Copilot bullet with its own accurate Cursor quirk bullet; leave the GitHub Copilot rule intact.

---

### Task 5: Cursor scraper, card windows, registration, and credential docs

**Files:**
- Create: `src/scraper/providers/cursor.ts`
- Modify: `src/scraper/collect.ts` (`import` block and `SCRAPERS` map)
- Modify: `config/cards/cursor.json`
- Test: `test/unit.test.ts` (append at end of file — Steps 1 and 5)
- Modify: `.env.example` (provider section after GitHub Copilot)
- Modify: `docs/setup.md` (credential table and provider sections)
- Modify: `AGENTS.md` (Provider quirks section, GitHub Copilot bullet)

**Interfaces:**
- Consumes (all verified in current repo):
  - From `src/scraper/providers/base.ts`:
    - `httpJsonMeta<T>(url: string, init?: RequestInit, timeoutMs?: number): Promise<HttpJsonResult<T>>` (`typeof httpJsonMeta` used as `fetchJson` dep type)
    - `class HttpError extends Error { constructor(readonly status: number, readonly url: string, readonly body: string, readonly retryAfterSeconds?: number) }`
    - `HTTP_TIMEOUT_MS: number` (default `15000`), `strictNumber(raw: unknown): number | undefined`, `timestampMsFrom(raw: unknown): number | undefined` (epoch sec, epoch ms, ISO → ms), `roundPct(n: number): number` (clamp 0–100 to 0.1), `roundMoney(n: number, digits?: number): number` (default 4 decimals), `decodeJwt(token: string): Record<string, unknown> | null`, `jwtExpSeconds(token: string): number | undefined`
    - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket`
    - `meteredBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_usd?: number; balance_credits?: number; spend_usd?: number; spend_period_label?: string; backup_enabled?: boolean; limit_label?: string; last_updated?: string; notes?: string }): RawBucket`
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket`
    - Types `RawBucket`, `ProviderScraper = () => Promise<RawBucket[]>`
  - From `src/types/quota.ts`: `interface QuotaRenewal { at: string; cycle?: string; auto_renew?: boolean; plan?: string; source?: 'provider_api' | 'derived'; note?: string }` (type-only import).
  - From `src/cards/spec.ts`: `CardSpecSchema` (parses card JSON into `CardSpec`).
  - From `src/scraper/cards.ts` (tests only): `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]`.
  - From `src/scraper/collect.ts` (tests only): `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined): NormalizedQuotaBucket[]` and `SCRAPERS: Record<string, ProviderScraper>`.
  - From `src/lib/availability.ts` (already imported in `test/unit.test.ts`): `accountHasHeadroom(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): boolean` and `nextPickEligible(specFor: (provider: Provider) => BucketSpec | undefined, buckets: NormalizedQuotaBucket[]): (b: NormalizedQuotaBucket) => boolean`.
- Produces (exact exports of `src/scraper/providers/cursor.ts`):
  - `export const CURSOR_QUOTA_CACHE_TTL_MS: 120_000` (inferred literal/number constant value `120000`).
  - `export interface CursorTokenCacheEntry { accessToken: string; expMs: number }`
  - `export interface CursorQuotaCacheEntry { atMs: number; buckets: RawBucket[] }`
  - `export interface CursorCaches { tokens: Map<string, CursorTokenCacheEntry>; quota: Map<string, CursorQuotaCacheEntry> }`
  - `export function createCursorCaches(): CursorCaches`
  - `export function parseCursorPeriodUsage(payload: unknown, nowMs: number, opts?: { unified: boolean; weeklyResetMs?: number; planName?: string; renewal?: QuotaRenewal }): RawBucket[]` — pure mapper for `GetCurrentPeriodUsage` (`opts` omitted means legacy non-unified). `unified: false` emits `cursor-models-monthly` only when `planUsage.autoPercentUsed` is finite and `cursor-api-monthly` only when `planUsage.apiPercentUsed` is finite (both `kind` monthly via card spec, `tier_type: 'periodic_fixed'`, `window_label` `'Cursor Models'`/`'Other Models'`, `limit_window_hours = (endMs - startMs)/3_600_000` when both parse and `endMs > startMs`), returns `[]` when neither percent is finite. `unified: true` emits ONLY `cursor-unified-weekly` (`used_pct` from `totalPercentUsed` else `autoPercentUsed` rounded via `roundPct`, `limit_window_hours: 168`, reset from `opts.weeklyResetMs` or `reset_unknown: true` when absent; returns `[]` when neither percent finite). Attaches `opts.renewal` to `rows[0]` only.
  - `export function parseCursorUsageSummary(summary: unknown, nowMs: number): RawBucket[]` — pure mapper for cookie `usage-summary`. Returns `[cursor-models-monthly]` from `individualUsage.overall` (`enabled !== false`) else `teamUsage.pooled` with `used_pct = roundPct((usedCents / limitCents) * 100)` (`limitCents > 0`), ISO `billingCycleStart`/`billingCycleEnd` via `timestampMsFrom`, `limit_label` `'$X.XX of $Y.YY'`, and `renewal` from `billingCycleEnd` when present; returns `[]` when no valid allowance (never `0%` from legacy `maxRequestUsage`).
  - `export interface CursorScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number; caches?: CursorCaches }`
  - `export async function scrapeCursor(deps?: CursorScraperDeps): Promise<RawBucket[]>` — never throws, never logs secrets, never calls `enrichBucket`/`gateBlockedPlanWindows`; returns non-empty rows or `[unavailableBucket({ model_id: 'cursor-usage', provider: 'cursor', display_name: 'Cursor', window_label: 'Usage', tier_type: 'periodic_fixed', reason })]`. Assignable to `ProviderScraper` for `'cursor': scrapeCursor` in `SCRAPERS`.
  - Does NOT export `parseCursorCredits`, `parseCursor` anything else, or any `Cursor*` error class.

- [ ] **Step 1: Write the failing pure-parser and card-window tests**

Append this exact block at the end of `test/unit.test.ts` (all imports/helpers in this block are fresh; `test`, `assert`, `enrichBucket`, `usableBackup` from the top-level imports and `scraperBase`, `accountHasHeadroom`, `nextPickEligible` from earlier appended/top-level blocks are already bound in `test/unit.test.ts` — do NOT re-import them):

```ts
// -----------------------------------------------------------------------------
// WP-01 Cursor: pure parsers, plan pools, exchange/cookie transport, caches
// -----------------------------------------------------------------------------
import * as cursorFs from 'node:fs';
import * as cursorMod from '../src/scraper/providers/cursor.js';
import { CardSpecSchema } from '../src/cards/spec.js';
import { reconcileCardWindows } from '../src/scraper/cards.js';
import { finalizeBuckets, SCRAPERS } from '../src/scraper/collect.js';
import type { LoadedCard } from '../src/cards/registry.js';
import type { QuotaRenewal } from '../src/types/quota.js';

interface CursorCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function cursorTestCard(): LoadedCard {
  const raw = JSON.parse(
    cursorFs.readFileSync(new URL('../config/cards/cursor.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/cursor.json',
  };
}

function cursorMakeJwt(expSec: number, sub = 'user_1|abc'): string {
  const header = Buffer.from(JSON.stringify({ alg: 'none', typ: 'JWT' })).toString('base64url');
  const body = Buffer.from(JSON.stringify({ exp: expSec, sub })).toString('base64url');
  return `${header}.${body}.sig`;
}

function cursorMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: CursorCallRecord[] } {
  const calls: CursorCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

test('cursor: card spec declares four optional windows and ships hidden', () => {
  const card = cursorTestCard();
  assert.equal(card.id, 'cursor');
  assert.equal(card.shown, false);
  assert.equal(card.palette, 'emerald');
  assert.equal(card.url, 'https://cursor.com/dashboard/api');
  assert.deepEqual(card.aliases, ['cursor', 'cursor pro', 'anysphere']);
  assert.doesNotMatch(card.notes ?? '', /console-only/i);
  assert.deepEqual(
    card.windows.map((w) => ({
      id: w.id,
      label: w.label,
      kind: w.kind,
      tier: w.tier,
      hours: w.hours,
      optional: w.optional,
      display: w.display,
    })),
    [
      { id: 'cursor-models-monthly', label: 'Cursor Models', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'cursor-api-monthly', label: 'Other Models', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'cursor-unified-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, optional: true, display: 'percent' },
      { id: 'cursor-credits', label: 'Prepaid credits', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );
});

test('cursor: legacy two pools map percent units, reset, renewal, and headroom', () => {
  const nowMs = 1771000000000;
  const card = cursorTestCard();
  const specFor = (p: string) => (p === 'cursor' ? card : undefined);
  const renewal: QuotaRenewal = {
    at: new Date(1771077734000).toISOString(),
    cycle: 'monthly',
    source: 'provider_api',
  };
  const period = {
    billingCycleStart: '1768399334000',
    billingCycleEnd: '1771077734000',
    planUsage: { autoPercentUsed: 12.5, apiPercentUsed: 37.5, totalPercentUsed: 25 },
  };
  const rows = cursorMod.parseCursorPeriodUsage(period, nowMs, { unified: false, renewal });
  assert.equal(rows.length, 2);
  assert.deepEqual(rows.map((r) => r.model_id), ['cursor-models-monthly', 'cursor-api-monthly']);
  assert.equal(rows[0].provider, 'cursor');
  assert.equal(rows[0].account, undefined);
  assert.equal(rows[0].capacity.used_pct, 12.5);
  assert.notEqual(rows[0].capacity.used_pct, 1250);
  assert.notEqual(rows[0].capacity.used_pct, 0.125);
  assert.equal(rows[1].capacity.used_pct, 37.5);
  assert.notEqual(rows[1].capacity.used_pct, 1250);
  assert.notEqual(rows[1].capacity.used_pct, 0.125);
  for (const row of rows) {
    assert.equal(row.tier_type, 'periodic_fixed');
    assert.equal(row.capacity.limit_window_hours, 744);
    assert.equal(Date.parse(row.capacity.resets_at ?? ''), 1771077734000);
    assert.equal(row.capacity.resets_at, new Date(1771077734000).toISOString());
    assert.equal(row.capacity.reset_in_seconds, Math.round((1771077734000 - nowMs) / 1000));
    assert.equal(row.capacity.reset_in_seconds, 77734);
    assert.equal(row.capacity.reset_unknown, undefined);
    assert.equal(row.unavailable, undefined);
  }
  assert.deepEqual(rows[0].renewal, renewal);
  assert.equal(rows[1].renewal, undefined);
  assert.equal(rows.some((r) => r.capacity.used_pct === 25), false, 'totalPercentUsed must not be a 3rd legacy bar');
  const enriched = finalizeBuckets(rows, specFor);
  assert.equal(accountHasHeadroom(card, enriched), true);

  const withoutOpts = cursorMod.parseCursorPeriodUsage(period, nowMs);
  assert.equal(withoutOpts.length, 2);
  assert.equal(withoutOpts[0].renewal, undefined);
});

test('cursor: same-kind monthly pools give headroom when one is exhausted and gate to 999', () => {
  const nowMs = 1771000000000;
  const card = cursorTestCard();
  const specFor = (p: string) => (p === 'cursor' ? card : undefined);

  for (const [autoPct, apiPct] of [[100, 40], [40, 100]] as const) {
    const raw = cursorMod.parseCursorPeriodUsage(
      {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: autoPct, apiPercentUsed: apiPct },
      },
      nowMs,
      { unified: false },
    );
    const gated = finalizeBuckets(raw, specFor);
    const autoRow = gated.find((b) => b.model_id === 'cursor-models-monthly')!;
    const apiRow = gated.find((b) => b.model_id === 'cursor-api-monthly')!;
    const exhausted = autoPct === 100 ? autoRow : apiRow;
    const usable = autoPct === 100 ? apiRow : autoRow;
    assert.equal(exhausted.routing_priority, 999);
    assert.equal(exhausted.waste_risk, 'NONE');
    assert.notEqual(usable.routing_priority, 999);
    assert.equal(accountHasHeadroom(card, gated), true, 'one pool per monthly kind suffices');
    const eligible = nextPickEligible(specFor, gated);
    assert.equal(eligible(usable), true);
    assert.equal(eligible(exhausted), false);
  }

  const bothFull = finalizeBuckets(
    cursorMod.parseCursorPeriodUsage(
      {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: 100, apiPercentUsed: 100 },
      },
      nowMs,
      { unified: false },
    ),
    specFor,
  );
  assert.equal(accountHasHeadroom(card, bothFull), false);
  assert.ok(bothFull.every((b) => b.routing_priority === 999));
});

test('cursor: missing period percentages return [] from pure parser', () => {
  const nowMs = 1771000000000;
  assert.deepEqual(
    cursorMod.parseCursorPeriodUsage(
      {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { limit: 40000 },
      },
      nowMs,
      { unified: false },
    ),
    [],
  );
  assert.deepEqual(cursorMod.parseCursorPeriodUsage({}, nowMs, { unified: false }), []);
  assert.deepEqual(cursorMod.parseCursorPeriodUsage(null, nowMs, { unified: false }), []);
  assert.deepEqual(
    cursorMod.parseCursorPeriodUsage({ planUsage: { limit: 40000 } }, nowMs, { unified: true }),
    [],
  );
  assert.deepEqual(
    cursorMod.parseCursorPeriodUsage(
      { planUsage: { autoPercentUsed: '' } },
      nowMs,
      { unified: false },
    ),
    [],
  );
});

test('cursor: unified weekly pool uses totalPercentUsed, weekly reset, and monthly renewal', () => {
  const nowMs = 1771000000000;
  const weeklyResetMs = 1771500000000;
  const renewal: QuotaRenewal = {
    at: new Date(1771077734000).toISOString(),
    cycle: 'monthly',
    plan: 'Pro+',
    source: 'provider_api',
  };
  const rows = cursorMod.parseCursorPeriodUsage(
    {
      billingCycleStart: '1768399334000',
      billingCycleEnd: '1771077734000',
      planUsage: { totalPercentUsed: 25, autoPercentUsed: 30, apiPercentUsed: 50 },
    },
    nowMs,
    { unified: true, weeklyResetMs, planName: 'Pro+', renewal },
  );
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'cursor-unified-weekly');
  assert.equal(row.window_label, 'Weekly');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 25);
  assert.equal(row.capacity.limit_window_hours, 168);
  assert.equal(row.capacity.resets_at, new Date(weeklyResetMs).toISOString());
  assert.equal(Date.parse(row.capacity.resets_at ?? ''), weeklyResetMs);
  assert.equal(row.capacity.reset_in_seconds, 500000);
  assert.equal(row.renewal?.at, new Date(1771077734000).toISOString());
  assert.equal(row.renewal?.cycle, 'monthly');
  assert.equal(row.renewal?.plan, 'Pro+');
  assert.equal(row.renewal?.source, 'provider_api');

  const fallbackAuto = cursorMod.parseCursorPeriodUsage(
    { billingCycleEnd: '1771077734000', planUsage: { autoPercentUsed: 30 } },
    nowMs,
    { unified: true },
  );
  assert.equal(fallbackAuto.length, 1);
  assert.equal(fallbackAuto[0].capacity.used_pct, 30);
  assert.equal(fallbackAuto[0].capacity.reset_unknown, true);
  assert.equal(fallbackAuto[0].capacity.resets_at, undefined);
  assert.equal(fallbackAuto[0].renewal, undefined);
});

test('cursor: usage-summary Enterprise cents map 71/10000 to 0.7 and never fabricate legacy 0%', () => {
  const sNow = Date.parse('2026-02-10T00:00:00.000Z');
  assert.equal(scraperBase.roundPct(71), 71);
  assert.equal(scraperBase.roundPct((71 / 10000) * 100), 0.7);

  const rows = cursorMod.parseCursorUsageSummary(
    {
      billingCycleStart: '2026-02-01T00:00:00.000Z',
      billingCycleEnd: '2026-03-03T00:00:00.000Z',
      individualUsage: { overall: { enabled: true, used: 71, limit: 10000, remaining: 9929 } },
    },
    sNow,
  );
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'cursor-models-monthly');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 0.7);
  assert.equal(row.capacity.limit_window_hours, 720);
  assert.equal(row.capacity.resets_at, '2026-03-03T00:00:00.000Z');
  assert.equal(
    row.capacity.reset_in_seconds,
    Math.max(0, Math.round((Date.parse('2026-03-03T00:00:00.000Z') - sNow) / 1000)),
  );
  assert.equal(row.capacity.limit_label, '$0.71 of $100.00');
  assert.equal(row.renewal?.at, '2026-03-03T00:00:00.000Z');
  assert.equal(row.renewal?.cycle, 'monthly');
  assert.equal(row.renewal?.source, 'provider_api');

  const pooled = cursorMod.parseCursorUsageSummary(
    {
      individualUsage: { overall: { enabled: false, used: 9999, limit: 10000 } },
      teamUsage: { pooled: { used: 2500, limit: 10000 } },
    },
    sNow,
  );
  assert.equal(pooled.length, 1);
  assert.equal(pooled[0].capacity.used_pct, 25);

  assert.deepEqual(cursorMod.parseCursorUsageSummary({ maxRequestUsage: null }, sNow), []);
  assert.deepEqual(
    cursorMod.parseCursorUsageSummary(
      { billingCycleEnd: '2026-03-03T00:00:00.000Z', maxRequestUsage: null },
      sNow,
    ),
    [],
  );
  assert.deepEqual(
    cursorMod.parseCursorUsageSummary(
      { individualUsage: { overall: { enabled: true, used: 71 } } },
      sNow,
    ),
    [],
  );
  assert.deepEqual(
    cursorMod.parseCursorUsageSummary(
      { individualUsage: { overall: { enabled: true, used: 0, limit: 0 } } },
      sNow,
    ),
    [],
  );
  assert.deepEqual(cursorMod.parseCursorUsageSummary(null, sNow), []);
});
```

- [ ] **Step 2: Run focused tests and confirm RED**

Run from repo root:

```bash
npx tsx --test --test-name-pattern="^cursor" test/unit.test.ts
```

Expected RED: exit code non-zero with module-load failure `Error [ERR_MODULE_NOT_FOUND]: Cannot find module` naming `src/scraper/providers/cursor.js` (resolved path ends with `src\scraper\providers\cursor.js` on Windows). Because `cursorMod` is a top-level import of a brand-new module that does not exist yet, the test file fails at ESM module load before any `test(...)` body runs — this is the explicitly permitted brand-new-module Step 1 RED (do NOT treat later-step module-load failures as acceptable RED; later steps use `cursorMod.<fn>` namespace calls for per-test `TypeError`).

- [ ] **Step 3: Implement the pure parsers and update `config/cards/cursor.json`**

Create `src/scraper/providers/cursor.ts` with this exact initial content (pure parsers and cache types/factory only — `scrapeCursor` is intentionally added in Step 7 so Step 5 tests RED with per-test `TypeError`):

```ts
// =============================================================================
// Cursor — quota scraper (phase 1: User API key exchange + cookie fallback)
// =============================================================================
// User API key (`crsr_…` from cursor.com/dashboard/api, NOT a Team Admin key) is
// exchanged in memory for a ~1h JWT on api2.cursor.sh. Pure parsers map legacy
// two-pool monthly usage and unified weekly usage; `usage-summary` covers
// Enterprise/pooled cents allowances when period percent fields are absent.
// `resetSecondsFrom` is never used in pure parsers — callers pass `nowMs`.
// =============================================================================

import { createHash } from 'node:crypto';
import type { QuotaRenewal } from '../../types/quota.js';
import {
  HTTP_TIMEOUT_MS,
  HttpError,
  decodeJwt,
  httpJsonMeta,
  jwtExpSeconds,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export const CURSOR_QUOTA_CACHE_TTL_MS = 120_000;
const CURSOR_JWT_MIN_REMAINING_MS = 300_000;

const CURSOR_EXCHANGE_URL = 'https://api2.cursor.sh/auth/exchange_user_api_key';
const CURSOR_RPC_BASE = 'https://api2.cursor.sh/aiserver.v1.DashboardService';
const CURSOR_USAGE_SUMMARY_URL = 'https://cursor.com/api/usage-summary';
const UNIFIED_MEMBERSHIP_TYPES = new Set(['plus', 'premium', 'super', 'unified_ultra']);

export interface CursorTokenCacheEntry {
  accessToken: string;
  expMs: number;
}

export interface CursorQuotaCacheEntry {
  atMs: number;
  buckets: RawBucket[];
}

export interface CursorCaches {
  tokens: Map<string, CursorTokenCacheEntry>;
  quota: Map<string, CursorQuotaCacheEntry>;
}

export function createCursorCaches(): CursorCaches {
  return { tokens: new Map(), quota: new Map() };
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function cursorPlanRow(args: {
  model_id: string;
  window_label: string;
  used_pct: number;
  reset_end_ms?: number;
  limit_window_hours?: number;
  limit_label?: string;
  notes?: string;
  nowMs: number;
}): RawBucket {
  return planWindowBucket({
    provider: 'cursor',
    model_id: args.model_id,
    display_name: `Cursor · ${args.window_label}`,
    window_label: args.window_label,
    tier_type: 'periodic_fixed',
    used_pct: roundPct(args.used_pct),
    reset_in_seconds:
      args.reset_end_ms !== undefined
        ? Math.max(0, Math.round((args.reset_end_ms - args.nowMs) / 1000))
        : 0,
    resets_at: args.reset_end_ms !== undefined ? new Date(args.reset_end_ms).toISOString() : undefined,
    reset_unknown: args.reset_end_ms === undefined ? true : undefined,
    limit_window_hours: args.limit_window_hours,
    limit_label: args.limit_label,
    last_updated: new Date(args.nowMs).toISOString(),
    notes: args.notes,
  });
}

export function parseCursorPeriodUsage(
  payload: unknown,
  nowMs: number,
  opts?: {
    unified: boolean;
    weeklyResetMs?: number;
    planName?: string;
    renewal?: QuotaRenewal;
  },
): RawBucket[] {
  const root = asRecord(payload);
  if (!root) return [];
  const planUsage = asRecord(root.planUsage);
  const startMs = timestampMsFrom(root.billingCycleStart);
  const endMs = timestampMsFrom(root.billingCycleEnd);
  const limitWindowHours =
    startMs !== undefined && endMs !== undefined && endMs > startMs
      ? (endMs - startMs) / 3_600_000
      : undefined;
  const notes = opts?.planName !== undefined ? `Plan: ${opts.planName}` : undefined;
  const rows: RawBucket[] = [];

  if (opts?.unified === true) {
    const total = planUsage ? strictNumber(planUsage.totalPercentUsed) : undefined;
    const auto = planUsage ? strictNumber(planUsage.autoPercentUsed) : undefined;
    const pct = total ?? auto;
    if (pct !== undefined) {
      const weeklyEndMs =
        opts.weeklyResetMs !== undefined &&
        Number.isFinite(opts.weeklyResetMs) &&
        opts.weeklyResetMs > 0
          ? opts.weeklyResetMs
          : undefined;
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-unified-weekly',
          window_label: 'Weekly',
          used_pct: pct,
          reset_end_ms: weeklyEndMs,
          limit_window_hours: 168,
          notes,
          nowMs,
        }),
      );
    }
  } else if (planUsage) {
    const auto = strictNumber(planUsage.autoPercentUsed);
    const api = strictNumber(planUsage.apiPercentUsed);
    if (auto !== undefined) {
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-models-monthly',
          window_label: 'Cursor Models',
          used_pct: auto,
          reset_end_ms: endMs,
          limit_window_hours: limitWindowHours,
          notes,
          nowMs,
        }),
      );
    }
    if (api !== undefined) {
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-api-monthly',
          window_label: 'Other Models',
          used_pct: api,
          reset_end_ms: endMs,
          limit_window_hours: limitWindowHours,
          notes,
          nowMs,
        }),
      );
    }
  }

  if (rows.length > 0 && opts?.renewal) {
    rows[0] = { ...rows[0], renewal: opts.renewal };
  }
  return rows;
}

export function parseCursorUsageSummary(summary: unknown, nowMs: number): RawBucket[] {
  const root = asRecord(summary);
  if (!root) return [];
  const individual = asRecord(root.individualUsage);
  const team = asRecord(root.teamUsage);
  const candidates: Array<{ raw?: Record<string, unknown>; label: string }> = [
    { raw: individual ? asRecord(individual.overall) : undefined, label: 'overall' },
    { raw: team ? asRecord(team.pooled) : undefined, label: 'pooled' },
  ];
  for (const candidate of candidates) {
    const pool = candidate.raw;
    if (!pool || pool.enabled === false) continue;
    const usedCents = strictNumber(pool.used);
    const limitCents = strictNumber(pool.limit);
    if (usedCents === undefined || limitCents === undefined || limitCents <= 0) continue;

    const startMs = timestampMsFrom(root.billingCycleStart);
    const endMs = timestampMsFrom(root.billingCycleEnd);
    const limitWindowHours =
      startMs !== undefined && endMs !== undefined && endMs > startMs
        ? (endMs - startMs) / 3_600_000
        : undefined;
    const row = cursorPlanRow({
      model_id: 'cursor-models-monthly',
      window_label: 'Cursor Models',
      used_pct: (usedCents / limitCents) * 100,
      reset_end_ms: endMs,
      limit_window_hours: limitWindowHours,
      limit_label: `$${(usedCents / 100).toFixed(2)} of $${(limitCents / 100).toFixed(2)}`,
      notes: `Enterprise ${candidate.label} allowance`,
      nowMs,
    });
    if (endMs !== undefined) {
      row.renewal = { at: new Date(endMs).toISOString(), cycle: 'monthly', source: 'provider_api' };
    }
    return [row];
  }
  return [];
}
```

Now overwrite `config/cards/cursor.json` completely with:

```json
{
  "id": "cursor",
  "label": "Cursor",
  "company": "Anysphere",
  "url": "https://cursor.com/dashboard/api",
  "website": "https://cursor.com",
  "palette": "emerald",
  "order": 150,
  "aliases": [
    "cursor",
    "cursor pro",
    "anysphere"
  ],
  "shown": false,
  "windows": [
    {
      "id": "cursor-models-monthly",
      "label": "Cursor Models",
      "kind": "monthly",
      "tier": "periodic_fixed",
      "optional": true,
      "display": "percent"
    },
    {
      "id": "cursor-api-monthly",
      "label": "Other Models",
      "kind": "monthly",
      "tier": "periodic_fixed",
      "optional": true,
      "display": "percent"
    },
    {
      "id": "cursor-unified-weekly",
      "label": "Weekly",
      "kind": "weekly",
      "tier": "periodic_fixed",
      "hours": 168,
      "optional": true,
      "display": "percent"
    },
    {
      "id": "cursor-credits",
      "label": "Prepaid credits",
      "kind": "metered",
      "tier": "metered",
      "optional": true,
      "display": "currency"
    }
  ],
  "usage": {},
  "notes": "Legacy Cursor Models + Other Models monthly pools or unified Weekly pool via CURSOR_API_KEY (User key) or CURSOR_COOKIE; Enterprise pooled usage-summary fallback and optional prepaid credits."
}
```

- [ ] **Step 4: Run pure-parser GREEN and all verification gates**

Run from repo root (in Git Bash):

```bash
npx tsx --test --test-name-pattern="^cursor" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
```

Expected results:
- Focused run exits 0 with `ℹ tests 6`, `ℹ pass 6`, `ℹ fail 0` (all 6 `cursor:` tests pass).
- `npm test` exits 0 with `ℹ fail 0` (full unit suite passes; no network calls).
- `npm run typecheck` exits 0 with no `tsc` errors. (Note: `tsconfig.json` `include` is `["src", "src/**/*.json"]`, so `tsc` checks `src/scraper/providers/cursor.ts`; Step 3 file intentionally has unused imports until Step 7, which is allowed because `noUnusedLocals` is `false`.)
- `npm run cards:check` exits 0, prints `cursor` as `tmpl` with `4w` and `cards:check OK`, and does NOT print any `warn` for `cursor`.

- [ ] **Step 5: Write the failing transport, credits, cache, and reconciliation tests**

Append this exact block at the end of `test/unit.test.ts` (after the Step 1 block — reuses its helpers and only namespace-calls `cursorMod.scrapeCursor` inside test bodies so missing export fails per test, never at module load):

```ts
test('cursor: full scraper with missing period and summary fields yields lone cursor-usage placeholder', async () => {
  const nowMs = 1771000000000;
  const apiKey = 'crsr_fake_missing_pct_123';
  const jwt = cursorMakeJwt(Math.floor(nowMs / 1000) + 3600);
  const { fetchJson, calls } = cursorMakeFetch((url) => {
    if (url === 'https://api2.cursor.sh/auth/exchange_user_api_key') {
      return { accessToken: jwt, refreshToken: 'refresh-should-be-ignored' };
    }
    if (url === 'https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage') {
      return {
        billingCycleEnd: '1771077734000',
        planUsage: { limit: 40000 },
      };
    }
    if (url === 'https://api2.cursor.sh/aiserver.v1.DashboardService/GetPlanInfo') {
      return { planInfo: { isMerged: false } };
    }
    if (url === 'https://api2.cursor.sh/aiserver.v1.DashboardService/GetComplatCreditBalance') {
      return {};
    }
    if (url === 'https://cursor.com/api/usage-summary') {
      return {};
    }
    throw new Error(`unexpected url ${url}`);
  });
  const result = await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(result.length, 1);
  assert.equal(result[0].model_id, 'cursor-usage');
  assert.equal(result[0].provider, 'cursor');
  assert.equal(result[0].unavailable, true);
  assert.equal(result[0].tier_type, 'periodic_fixed');
  assert.ok(typeof result[0].unavailable_reason === 'string' && result[0].unavailable_reason.length > 0);

  const serialized = JSON.stringify(result);
  assert.ok(!serialized.includes(apiKey), 'unavailable output leaked API key');
  assert.ok(!serialized.includes(jwt), 'unavailable output leaked JWT');

  const summaryCalls = calls.filter((c) => c.url === 'https://cursor.com/api/usage-summary');
  assert.equal(summaryCalls.length, 1, 'wrapper must attempt usage-summary fallback');
  const summaryInit = summaryCalls[0].init ?? {};
  assert.equal(summaryInit.method, 'GET');
  assert.equal(summaryInit.redirect, 'manual');
  const summaryHeaders = (summaryInit.headers ?? {}) as Record<string, string>;
  assert.deepEqual(Object.keys(summaryHeaders).sort(), ['Accept', 'Cookie']);
  assert.ok(summaryHeaders['Cookie'].startsWith('WorkosCursorSessionToken='));
  assert.equal(
    decodeURIComponent(summaryHeaders['Cookie'].slice('WorkosCursorSessionToken='.length)),
    `abc::${jwt}`,
  );

  const reconciled = reconcileCardWindows(cursorTestCard(), result);
  assert.deepEqual(reconciled, result);
  assert.equal(reconciled.length, 1);
});

test('cursor: prepaid credits from complat emit funded metered row and omit zero credits', async () => {
  const nowMs = 1771000000000;
  const periodFixture = {
    billingCycleStart: '1768399334000',
    billingCycleEnd: '1771077734000',
    planUsage: { autoPercentUsed: 12.5, apiPercentUsed: 37.5 },
  };

  for (const scenario of [
    { label: 'positive', data: { usdRemainingCents: 2500 }, expectedUsd: 25 as number | undefined },
    { label: 'zero', data: { usdRemainingCents: 0 }, expectedUsd: undefined },
    { label: 'absent', data: {}, expectedUsd: undefined },
  ]) {
    const { fetchJson } = cursorMakeFetch((url) => {
      if (url.endsWith('/auth/exchange_user_api_key')) {
        return { accessToken: cursorMakeJwt(Math.floor(nowMs / 1000) + 3600) };
      }
      if (url.endsWith('GetCurrentPeriodUsage')) return periodFixture;
      if (url.endsWith('GetPlanInfo')) return {};
      if (url.endsWith('GetComplatCreditBalance')) return scenario.data;
      throw new Error(`unexpected url ${url}`);
    });
    const rows = await cursorMod.scrapeCursor({
      fetchJson,
      env: { CURSOR_API_KEY: 'crsr_fake_credits_key' },
      nowMs: () => nowMs,
      caches: cursorMod.createCursorCaches(),
    });
    assert.ok(rows.every((r) => !r.unavailable), `${scenario.label} dropped plan rows`);
    const creditRows = rows.filter((r) => r.model_id === 'cursor-credits');
    if (scenario.expectedUsd !== undefined) {
      assert.equal(creditRows.length, 1);
      const credit = creditRows[0];
      assert.equal(credit.tier_type, 'metered');
      assert.equal(credit.capacity.balance_usd, 25);
      assert.equal(credit.capacity.balance_usd, scenario.expectedUsd);
      assert.equal(credit.capacity.backup_enabled, true);
      assert.equal(credit.capacity.reset_in_seconds, 0);
      assert.equal(credit.capacity.resets_at, undefined);
      assert.equal(credit.renewal, undefined);
      assert.equal(usableBackup(enrichBucket(credit)), true);
    } else {
      assert.equal(creditRows.length, 0, `${scenario.label} must omit $0 optional credits row`);
      assert.equal(rows.length, 2);
    }
  }

  const failing = cursorMakeFetch((url) => {
    if (url.endsWith('/auth/exchange_user_api_key')) {
      return { accessToken: cursorMakeJwt(Math.floor(nowMs / 1000) + 3600) };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) return periodFixture;
    if (url.endsWith('GetComplatCreditBalance')) {
      throw new scraperBase.HttpError(500, url, 'server error');
    }
    return {};
  });
  const rows = await cursorMod.scrapeCursor({
    fetchJson: failing.fetchJson,
    env: { CURSOR_API_KEY: 'crsr_fake_credits_key' },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(rows.length, 2, 'complat failure is best-effort and never drops plan rows');
});

test('cursor: exchange JWT cache, quota cache, auth headers, and team id', async () => {
  const t0 = 1768400000000;
  const apiKey = 'crsr_fake_key_123';
  const jwt1 = cursorMakeJwt(Math.floor(t0 / 1000) + 3600);
  let now = t0;
  let exchangeCalls = 0;
  const respond = (url: string) => {
    if (url === 'https://api2.cursor.sh/auth/exchange_user_api_key') {
      exchangeCalls += 1;
      return { accessToken: jwt1, refreshToken: 'rt-never-used' };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) {
      return {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: 12.5, apiPercentUsed: 37.5 },
      };
    }
    if (url.endsWith('GetPlanInfo')) return { planInfo: { planName: 'Pro+', isMerged: false } };
    if (url.endsWith('GetComplatCreditBalance')) return {};
    throw new Error(`unexpected url ${url}`);
  };
  const { fetchJson, calls } = cursorMakeFetch(respond);
  const caches = cursorMod.createCursorCaches();
  assert.equal(cursorMod.CURSOR_QUOTA_CACHE_TTL_MS, 120_000);

  const first = await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(first.length, 2);
  assert.equal(exchangeCalls, 1);
  assert.equal(calls.length, 4, '1 exchange + 3 RPCs (period, plan info, credits)');

  const exchangeCall = calls[0];
  const exHeaders = (exchangeCall.init?.headers ?? {}) as Record<string, string>;
  assert.equal(exchangeCall.url, 'https://api2.cursor.sh/auth/exchange_user_api_key');
  assert.equal(exchangeCall.init?.method, 'POST');
  assert.equal(exchangeCall.init?.body, '{}');
  assert.equal(exchangeCall.init?.redirect, 'manual');
  assert.equal(exchangeCall.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.deepEqual(Object.keys(exHeaders).sort(), ['Authorization', 'Content-Type']);
  assert.equal(exHeaders['Authorization'], `Bearer ${apiKey}`);
  assert.equal(exHeaders['Content-Type'], 'application/json');

  for (const rpc of calls.slice(1)) {
    const h = (rpc.init?.headers ?? {}) as Record<string, string>;
    assert.equal(rpc.init?.method, 'POST');
    assert.equal(rpc.init?.body, '{}');
    assert.equal(rpc.init?.redirect, 'manual');
    assert.equal(h['Authorization'], `Bearer ${jwt1}`);
    assert.equal(h['Content-Type'], 'application/json');
    assert.equal(h['Connect-Protocol-Version'], '1');
    assert.equal(h['x-cursor-team-id'], undefined);
    assert.ok(!h['Authorization'].includes(apiKey), 'raw crsr_ key sent on RPC');
    assert.ok(!Object.keys(h).some((k) => k.toLowerCase().startsWith('x-cursor-client-')));
  }

  await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(calls.length, 4, 'immediate repeat within 120s quota cache issues zero fetches');

  now = t0 + 121_000;
  const afterQuotaTtl = await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(afterQuotaTtl.length, 2);
  assert.equal(exchangeCalls, 1, 'JWT still fresh after 121s — no re-exchange');
  assert.equal(calls.length, 7, 'quota cache expiry re-fetches the 3 RPCs only');

  now = t0 + 3_301_000; // 299s before JWT exp -> inside the 5-minute refresh margin
  await cursorMod.scrapeCursor({
    fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => now,
    caches,
  });
  assert.equal(exchangeCalls, 2, 're-exchanges when exp - now < 5 min');

  const teamMock = cursorMakeFetch(respond);
  await cursorMod.scrapeCursor({
    fetchJson: teamMock.fetchJson,
    env: { CURSOR_API_KEY: apiKey, CURSOR_TEAM_ID: 'team-42' },
    nowMs: () => t0,
    caches: cursorMod.createCursorCaches(),
  });
  const teamEx = teamMock.calls.find((c) => c.url.endsWith('exchange_user_api_key'))!;
  const teamExHeaders = (teamEx.init?.headers ?? {}) as Record<string, string>;
  assert.equal(teamExHeaders['x-cursor-team-id'], undefined);
  assert.deepEqual(Object.keys(teamExHeaders).sort(), ['Authorization', 'Content-Type']);
  for (const rpc of teamMock.calls.filter((c) => c.url.includes('DashboardService'))) {
    const h = (rpc.init?.headers ?? {}) as Record<string, string>;
    assert.equal(h['x-cursor-team-id'], 'team-42');
  }
});

test('cursor: re-exchanges once on RPC 401, retries once, and never sends raw API key as bearer', async () => {
  const nowMs = 1768400000000;
  const apiKey = 'crsr_fake_401_key';
  const jwt1 = cursorMakeJwt(Math.floor(nowMs / 1000) + 3600);
  const jwt2 = cursorMakeJwt(Math.floor(nowMs / 1000) + 7200);

  let exOnce = 0;
  let periodOnce = 0;
  const onceBearers: Array<string | undefined> = [];
  const onceMock = cursorMakeFetch((url, init) => {
    if (url.endsWith('/auth/exchange_user_api_key')) {
      exOnce += 1;
      return { accessToken: exOnce === 1 ? jwt1 : jwt2 };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) {
      periodOnce += 1;
      const h = (init?.headers ?? {}) as Record<string, string>;
      onceBearers.push(h['Authorization']);
      if (periodOnce === 1) throw new scraperBase.HttpError(401, url, 'unauthorized');
      return {
        billingCycleStart: '1768399334000',
        billingCycleEnd: '1771077734000',
        planUsage: { autoPercentUsed: 5, apiPercentUsed: 6 },
      };
    }
    return {};
  });
  const onceResult = await cursorMod.scrapeCursor({
    fetchJson: onceMock.fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(onceResult.length, 2);
  assert.ok(onceResult.every((r) => !r.unavailable));
  assert.equal(exOnce, 2);
  assert.equal(periodOnce, 2);
  assert.deepEqual(onceBearers, [`Bearer ${jwt1}`, `Bearer ${jwt2}`]);
  assert.ok(!JSON.stringify(onceResult).includes(apiKey));

  let exAlways = 0;
  let periodAlways = 0;
  const alwaysMock = cursorMakeFetch((url) => {
    if (url.endsWith('/auth/exchange_user_api_key')) {
      exAlways += 1;
      return { accessToken: exAlways === 1 ? jwt1 : jwt2 };
    }
    if (url.endsWith('GetCurrentPeriodUsage')) {
      periodAlways += 1;
      throw new scraperBase.HttpError(401, url, 'unauthorized');
    }
    return {};
  });
  const alwaysResult = await cursorMod.scrapeCursor({
    fetchJson: alwaysMock.fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => nowMs,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(alwaysResult.length, 1);
  assert.equal(alwaysResult[0].model_id, 'cursor-usage');
  assert.equal(alwaysResult[0].unavailable, true);
  assert.equal(exAlways, 2, 'initial exchange + one forced re-exchange, never a loop');
  assert.equal(periodAlways, 2, 'initial RPC + one retry, never a loop');
  assert.ok(!JSON.stringify(alwaysResult).includes(apiKey));
  assert.ok(!JSON.stringify(alwaysResult).includes(jwt1));
  assert.ok(!JSON.stringify(alwaysResult).includes(jwt2));
});

test('cursor: explicit CURSOR_API_KEY failure never falls back to CURSOR_COOKIE and redacts secrets', async () => {
  const apiKey = 'crsr_fail_key_999';
  const cookie = 'cookie-secret-abc123';
  const failing = cursorMakeFetch(() => {
    throw new Error(
      `reject ${apiKey} ${cookie} sessionKey=sess-secret-777 Bearer bearer-secret-xyz Cookie: sid=topsecret`,
    );
  });
  const result = await cursorMod.scrapeCursor({
    fetchJson: failing.fetchJson,
    env: { CURSOR_API_KEY: apiKey, CURSOR_COOKIE: cookie },
    nowMs: () => 1768400000000,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(result.length, 1);
  assert.equal(result[0].model_id, 'cursor-usage');
  assert.equal(result[0].unavailable, true);
  assert.equal(failing.calls.length, 1, 'only exchange attempted — never cookie or RPC calls');
  assert.equal(failing.calls[0].url, 'https://api2.cursor.sh/auth/exchange_user_api_key');
  const reason = result[0].unavailable_reason ?? '';
  assert.ok(!reason.includes(apiKey), 'API key leaked into unavailable_reason');
  assert.ok(!reason.includes(cookie), 'cookie leaked into unavailable_reason');
  assert.ok(!reason.includes('sess-secret-777'), 'sessionKey value leaked');
  assert.ok(!reason.includes('bearer-secret-xyz'), 'generic Bearer token leaked');
  assert.ok(!reason.includes('topsecret'), 'Cookie header value leaked');
  assert.ok(reason.includes('<redacted>'), 'secret substring was not redacted');
  const serialized = JSON.stringify(result);
  assert.ok(!serialized.includes(apiKey));
  assert.ok(!serialized.includes(cookie));
  assert.ok(!serialized.includes('sess-secret-777'));
  assert.ok(!serialized.includes('bearer-secret-xyz'));
  assert.ok(!serialized.includes('topsecret'));

  const forbidden = cursorMakeFetch((url) => {
    throw new scraperBase.HttpError(403, url, `forbidden body ${apiKey}`);
  });
  const res403 = await cursorMod.scrapeCursor({
    fetchJson: forbidden.fetchJson,
    env: { CURSOR_API_KEY: apiKey },
    nowMs: () => 1768400000000,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(res403[0].unavailable, true);
  assert.ok(res403[0].unavailable_reason?.includes('403'));
  assert.ok(!JSON.stringify(res403).includes(apiKey), '403 HttpError body leaked key');
});

test('cursor: CURSOR_COOKIE path when CURSOR_API_KEY absent calls usage-summary with cookie header only', async () => {
  const summaryFixture = {
    billingCycleEnd: '2026-03-03T00:00:00.000Z',
    individualUsage: { overall: { enabled: true, used: 71, limit: 10000, remaining: 9929 } },
  };
  const rawCookies = [
    'user::tok123',
    'WorkosCursorSessionToken=user%3A%3Atok123',
    'foo=1; WorkosCursorSessionToken=user%3A%3Atok123; bar=2',
  ];
  for (const rawCookie of rawCookies) {
    const { fetchJson, calls } = cursorMakeFetch((url) => {
      if (url === 'https://cursor.com/api/usage-summary') return summaryFixture;
      throw new Error(`cookie path must not call ${url}`);
    });
    const result = await cursorMod.scrapeCursor({
      fetchJson,
      env: { CURSOR_COOKIE: rawCookie },
      nowMs: () => Date.parse('2026-02-10T00:00:00.000Z'),
      caches: cursorMod.createCursorCaches(),
    });
    assert.equal(calls.length, 1, 'cookie path makes exactly one usage-summary GET');
    assert.equal(calls[0].url, 'https://cursor.com/api/usage-summary');
    assert.equal(calls[0].init?.method, 'GET');
    assert.equal(calls[0].init?.redirect, 'manual');
    const headers = (calls[0].init?.headers ?? {}) as Record<string, string>;
    assert.deepEqual(Object.keys(headers).sort(), ['Accept', 'Cookie']);
    assert.equal(headers['Cookie'], 'WorkosCursorSessionToken=user%3A%3Atok123');
    assert.equal(headers['Authorization'], undefined);
    assert.equal(result.length, 1);
    assert.equal(result[0].model_id, 'cursor-models-monthly');
    assert.equal(result[0].capacity.used_pct, 0.7);
  }

  const noCred = cursorMakeFetch(() => {
    throw new Error('no fetch allowed without credentials');
  });
  const emptyResult = await cursorMod.scrapeCursor({
    fetchJson: noCred.fetchJson,
    env: {},
    nowMs: () => 1768400000000,
    caches: cursorMod.createCursorCaches(),
  });
  assert.equal(emptyResult.length, 1);
  assert.equal(emptyResult[0].model_id, 'cursor-usage');
  assert.equal(emptyResult[0].unavailable, true);
  assert.equal(noCred.calls.length, 0, 'missing credentials must not call transport');
});

test('cursor: 429 Retry-After and 3xx manual redirect surface unavailable without retry loops or secret leaks', async () => {
  const originalFetch = globalThis.fetch;
  const apiKey = 'crsr_secret_rate_429';
  try {
    let fetches429 = 0;
    const inits429: RequestInit[] = [];
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      fetches429 += 1;
      if (init) inits429.push(init);
      return new Response('{"message":"slow down"}', {
        status: 429,
        headers: { 'Content-Type': 'application/json', 'Retry-After': '30' },
      });
    }) as typeof fetch;

    const res429 = await cursorMod.scrapeCursor({
      env: { CURSOR_API_KEY: apiKey },
      nowMs: () => 1768400000000,
      caches: cursorMod.createCursorCaches(),
    });
    assert.equal(fetches429, 1, '429 must not be retried in a loop');
    assert.equal(res429.length, 1);
    assert.equal(res429[0].model_id, 'cursor-usage');
    assert.equal(res429[0].unavailable, true);
    assert.ok(res429[0].unavailable_reason?.includes('429'));
    assert.ok(res429[0].unavailable_reason?.includes('30'));
    assert.ok(!JSON.stringify(res429).includes(apiKey), 'key leaked on 429');
    assert.equal(inits429[0].redirect, 'manual');

    let fetches302 = 0;
    const urls302: string[] = [];
    globalThis.fetch = (async (url: unknown, init?: RequestInit) => {
      fetches302 += 1;
      urls302.push(String(url));
      assert.equal(init?.redirect, 'manual');
      return new Response('', {
        status: 302,
        headers: { location: 'https://evil.example.com/steal' },
      });
    }) as typeof fetch;

    const res302 = await cursorMod.scrapeCursor({
      env: { CURSOR_API_KEY: apiKey },
      nowMs: () => 1768400000000,
      caches: cursorMod.createCursorCaches(),
    });
    assert.equal(fetches302, 1, '302 must not follow Location');
    assert.deepEqual(urls302, ['https://api2.cursor.sh/auth/exchange_user_api_key']);
    assert.equal(res302.length, 1);
    assert.equal(res302[0].model_id, 'cursor-usage');
    assert.equal(res302[0].unavailable, true);
    assert.match(res302[0].unavailable_reason ?? '', /302|redirect/i);
    assert.ok(!JSON.stringify(res302).includes(apiKey), 'key leaked on 302');
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('cursor: reconcileCardWindows skips optional absences and keeps lone placeholder plus SCRAPERS registration', () => {
  const card = cursorTestCard();
  const partial = cursorMod.parseCursorPeriodUsage(
    {
      billingCycleStart: '1768399334000',
      billingCycleEnd: '1771077734000',
      planUsage: { apiPercentUsed: 40 },
    },
    1771000000000,
    { unified: false },
  );
  assert.equal(partial.length, 1);
  assert.equal(partial[0].model_id, 'cursor-api-monthly');
  const reconciledPartial = reconcileCardWindows(card, partial);
  assert.deepEqual(reconciledPartial, partial);
  assert.equal(reconciledPartial.length, 1);

  const placeholder = [
    scraperBase.unavailableBucket({
      model_id: 'cursor-usage',
      provider: 'cursor',
      display_name: 'Cursor',
      window_label: 'Usage',
      tier_type: 'periodic_fixed',
      reason: 'test placeholder',
    }),
  ];
  const reconciledPlaceholder = reconcileCardWindows(card, placeholder);
  assert.deepEqual(reconciledPlaceholder, placeholder);
  assert.equal(reconciledPlaceholder.length, 1);

  assert.equal(typeof SCRAPERS['cursor'], 'function');
  assert.equal(SCRAPERS['cursor'], cursorMod.scrapeCursor);
});
```

- [ ] **Step 6: Run focused tests and confirm RED**

Run:

```bash
npx tsx --test --test-name-pattern="^cursor" test/unit.test.ts
```

Expected RED: exit code non-zero with `ℹ tests 14`, `ℹ pass 6`, `ℹ fail 8`:
- Tests 1–6 (Step 1 pure parsers + card spec) PASS (`6` passing) — Step 3 module exists and loads cleanly.
- 7 of the 8 Step 5 tests FAIL inside the test body with `TypeError: cursorMod.scrapeCursor is not a function` (the 7 async tests: missing-fields placeholder, credits, cache/headers, 401 re-exchange, no-cookie-fallback, cookie path, 429/redirect hygiene). Because tests call `cursorMod.scrapeCursor` via namespace import rather than a named import of a missing export, this is a per-test `TypeError`, NOT a file-level ESM `SyntaxError`.
- The `reconcileCardWindows … plus SCRAPERS registration` test FAILS on `AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:` with actual `'undefined'` vs expected `'function'` on `assert.equal(typeof SCRAPERS['cursor'], 'function')` (pure reconciliation assertions above it already pass; `SCRAPERS['cursor']` is not registered yet).

- [ ] **Step 7: Implement `scrapeCursor` + caches and register `'cursor'` in `SCRAPERS`**

Replace the entire contents of `src/scraper/providers/cursor.ts` with the following complete file (pure parsers from Step 3 unchanged plus full transport/cache wrapper):

```ts
// =============================================================================
// Cursor — quota scraper (phase 1: User API key exchange + cookie fallback)
// =============================================================================
// User API key (`crsr_…` from cursor.com/dashboard/api, NOT a Team Admin key) is
// exchanged in memory for a ~1h JWT on api2.cursor.sh. Pure parsers map legacy
// two-pool monthly usage and unified weekly usage; `usage-summary` covers
// Enterprise/pooled cents allowances when period percent fields are absent.
// `resetSecondsFrom` is never used in pure parsers — callers pass `nowMs`.
// Secrets (API key, cookie, JWT, derived cookie header) are never logged or
// placed into `unavailable_reason`/`notes`.
// =============================================================================

import { createHash } from 'node:crypto';
import type { QuotaRenewal } from '../../types/quota.js';
import {
  HTTP_TIMEOUT_MS,
  HttpError,
  decodeJwt,
  httpJsonMeta,
  jwtExpSeconds,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export const CURSOR_QUOTA_CACHE_TTL_MS = 120_000;
const CURSOR_JWT_MIN_REMAINING_MS = 300_000;

const CURSOR_EXCHANGE_URL = 'https://api2.cursor.sh/auth/exchange_user_api_key';
const CURSOR_RPC_BASE = 'https://api2.cursor.sh/aiserver.v1.DashboardService';
const CURSOR_USAGE_SUMMARY_URL = 'https://cursor.com/api/usage-summary';
const UNIFIED_MEMBERSHIP_TYPES = new Set(['plus', 'premium', 'super', 'unified_ultra']);

export interface CursorTokenCacheEntry {
  accessToken: string;
  expMs: number;
}

export interface CursorQuotaCacheEntry {
  atMs: number;
  buckets: RawBucket[];
}

export interface CursorCaches {
  tokens: Map<string, CursorTokenCacheEntry>;
  quota: Map<string, CursorQuotaCacheEntry>;
}

export function createCursorCaches(): CursorCaches {
  return { tokens: new Map(), quota: new Map() };
}

// Module-level singleton for zero-arg daemon calls. Tests inject `deps.caches`.
const defaultCaches = createCursorCaches();

export interface CursorScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  caches?: CursorCaches;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function sha256Hex(value: string): string {
  return createHash('sha256').update(value).digest('hex');
}

function cursorPlanRow(args: {
  model_id: string;
  window_label: string;
  used_pct: number;
  reset_end_ms?: number;
  limit_window_hours?: number;
  limit_label?: string;
  notes?: string;
  nowMs: number;
}): RawBucket {
  return planWindowBucket({
    provider: 'cursor',
    model_id: args.model_id,
    display_name: `Cursor · ${args.window_label}`,
    window_label: args.window_label,
    tier_type: 'periodic_fixed',
    used_pct: roundPct(args.used_pct),
    reset_in_seconds:
      args.reset_end_ms !== undefined
        ? Math.max(0, Math.round((args.reset_end_ms - args.nowMs) / 1000))
        : 0,
    resets_at: args.reset_end_ms !== undefined ? new Date(args.reset_end_ms).toISOString() : undefined,
    reset_unknown: args.reset_end_ms === undefined ? true : undefined,
    limit_window_hours: args.limit_window_hours,
    limit_label: args.limit_label,
    last_updated: new Date(args.nowMs).toISOString(),
    notes: args.notes,
  });
}

export function parseCursorPeriodUsage(
  payload: unknown,
  nowMs: number,
  opts?: {
    unified: boolean;
    weeklyResetMs?: number;
    planName?: string;
    renewal?: QuotaRenewal;
  },
): RawBucket[] {
  const root = asRecord(payload);
  if (!root) return [];
  const planUsage = asRecord(root.planUsage);
  const startMs = timestampMsFrom(root.billingCycleStart);
  const endMs = timestampMsFrom(root.billingCycleEnd);
  const limitWindowHours =
    startMs !== undefined && endMs !== undefined && endMs > startMs
      ? (endMs - startMs) / 3_600_000
      : undefined;
  const notes = opts?.planName !== undefined ? `Plan: ${opts.planName}` : undefined;
  const rows: RawBucket[] = [];

  if (opts?.unified === true) {
    const total = planUsage ? strictNumber(planUsage.totalPercentUsed) : undefined;
    const auto = planUsage ? strictNumber(planUsage.autoPercentUsed) : undefined;
    const pct = total ?? auto;
    if (pct !== undefined) {
      const weeklyEndMs =
        opts.weeklyResetMs !== undefined &&
        Number.isFinite(opts.weeklyResetMs) &&
        opts.weeklyResetMs > 0
          ? opts.weeklyResetMs
          : undefined;
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-unified-weekly',
          window_label: 'Weekly',
          used_pct: pct,
          reset_end_ms: weeklyEndMs,
          limit_window_hours: 168,
          notes,
          nowMs,
        }),
      );
    }
  } else if (planUsage) {
    const auto = strictNumber(planUsage.autoPercentUsed);
    const api = strictNumber(planUsage.apiPercentUsed);
    if (auto !== undefined) {
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-models-monthly',
          window_label: 'Cursor Models',
          used_pct: auto,
          reset_end_ms: endMs,
          limit_window_hours: limitWindowHours,
          notes,
          nowMs,
        }),
      );
    }
    if (api !== undefined) {
      rows.push(
        cursorPlanRow({
          model_id: 'cursor-api-monthly',
          window_label: 'Other Models',
          used_pct: api,
          reset_end_ms: endMs,
          limit_window_hours: limitWindowHours,
          notes,
          nowMs,
        }),
      );
    }
  }

  if (rows.length > 0 && opts?.renewal) {
    rows[0] = { ...rows[0], renewal: opts.renewal };
  }
  return rows;
}

export function parseCursorUsageSummary(summary: unknown, nowMs: number): RawBucket[] {
  const root = asRecord(summary);
  if (!root) return [];
  const individual = asRecord(root.individualUsage);
  const team = asRecord(root.teamUsage);
  const candidates: Array<{ raw?: Record<string, unknown>; label: string }> = [
    { raw: individual ? asRecord(individual.overall) : undefined, label: 'overall' },
    { raw: team ? asRecord(team.pooled) : undefined, label: 'pooled' },
  ];
  for (const candidate of candidates) {
    const pool = candidate.raw;
    if (!pool || pool.enabled === false) continue;
    const usedCents = strictNumber(pool.used);
    const limitCents = strictNumber(pool.limit);
    if (usedCents === undefined || limitCents === undefined || limitCents <= 0) continue;

    const startMs = timestampMsFrom(root.billingCycleStart);
    const endMs = timestampMsFrom(root.billingCycleEnd);
    const limitWindowHours =
      startMs !== undefined && endMs !== undefined && endMs > startMs
        ? (endMs - startMs) / 3_600_000
        : undefined;
    const row = cursorPlanRow({
      model_id: 'cursor-models-monthly',
      window_label: 'Cursor Models',
      used_pct: (usedCents / limitCents) * 100,
      reset_end_ms: endMs,
      limit_window_hours: limitWindowHours,
      limit_label: `$${(usedCents / 100).toFixed(2)} of $${(limitCents / 100).toFixed(2)}`,
      notes: `Enterprise ${candidate.label} allowance`,
      nowMs,
    });
    if (endMs !== undefined) {
      row.renewal = { at: new Date(endMs).toISOString(), cycle: 'monthly', source: 'provider_api' };
    }
    return [row];
  }
  return [];
}

function cursorCreditBalanceUsd(complat: unknown): number | undefined {
  const root = asRecord(complat);
  const cents = root ? strictNumber(root.usdRemainingCents) : undefined;
  if (cents === undefined || cents <= 0) return undefined;
  return roundMoney(cents / 100);
}

/** Normalize a pasted WorkosCursorSessionToken cookie (bare, named, or full header). */
function cursorSessionCookieHeader(raw: string): string | undefined {
  let value = raw.trim();
  if (!value) return undefined;
  if (value.includes('=')) {
    const pair = value
      .split(';')
      .map((s) => s.trim())
      .find((s) => s.startsWith('WorkosCursorSessionToken='));
    if (!pair) return undefined;
    value = pair.slice('WorkosCursorSessionToken='.length).trim();
  } else if (value.includes(';')) {
    return undefined;
  }
  if (!value) return undefined;
  let decoded = value;
  try {
    decoded = decodeURIComponent(value);
  } catch {
    decoded = value;
  }
  return `WorkosCursorSessionToken=${encodeURIComponent(decoded)}`;
}

/** Same-account cookie derived from the exchanged JWT's sub `<team|user>` segment. */
function cursorDerivedCookieHeader(accessToken: string): string | undefined {
  const claims = decodeJwt(accessToken);
  const sub = claims && typeof claims.sub === 'string' ? claims.sub : '';
  const parts = sub
    .split('|')
    .map((s) => s.trim())
    .filter((s) => s.length > 0);
  const userId = parts.length > 0 ? parts[parts.length - 1] : undefined;
  if (!userId) return undefined;
  return `WorkosCursorSessionToken=${encodeURIComponent(`${userId}::${accessToken}`)}`;
}

function cursorErrorReason(err: unknown, secrets: string[]): string {
  if (err instanceof HttpError) {
    if (err.status === 429) {
      return err.retryAfterSeconds !== undefined
        ? `Cursor rate limited the request (HTTP 429) — retry after ${err.retryAfterSeconds}s`
        : 'Cursor rate limited the request (HTTP 429)';
    }
    if (err.status === 401 || err.status === 403) {
      return (
        `Cursor authentication failed (HTTP ${err.status}) — ` +
        'use a User API key (crsr_…, not an Admin key) in CURSOR_API_KEY or refresh CURSOR_COOKIE'
      );
    }
    if (err.status >= 300 && err.status < 400) {
      return `Cursor returned an unexpected redirect (HTTP ${err.status}) — refused to follow`;
    }
    return `Cursor request failed (HTTP ${err.status})`;
  }
  const raw = err instanceof Error ? err.message : String(err);
  let safe = raw;
  for (const secret of [...secrets].sort((a, b) => b.length - a.length)) {
    if (secret) safe = safe.split(secret).join('<redacted>');
  }
  safe = safe
    .replace(/Bearer\s+[A-Za-z0-9._~+/=-]+/gi, 'Bearer <redacted>')
    .replace(/sessionKey=[^\s;&]+/gi, 'sessionKey=<redacted>')
    .replace(/Cookie:[^\r\n]*/gi, 'Cookie: <redacted>');
  return `Cursor scrape failed: ${safe.slice(0, 180)}`;
}

export async function scrapeCursor(deps?: CursorScraperDeps): Promise<RawBucket[]> {
  const placeholder = (reason: string): RawBucket[] => [
    unavailableBucket({
      model_id: 'cursor-usage',
      provider: 'cursor',
      display_name: 'Cursor',
      window_label: 'Usage',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
  const secretValues: string[] = [];

  try {
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const env = deps?.env ?? process.env;
    const nowMsFn = deps?.nowMs ?? (() => Date.now());
    const caches = deps?.caches ?? defaultCaches;

    const apiKey = env.CURSOR_API_KEY?.trim() || undefined;
    const cookieRaw = env.CURSOR_COOKIE?.trim() || undefined;
    const teamId = env.CURSOR_TEAM_ID?.trim() || undefined;

    if (!apiKey && !cookieRaw) {
      return placeholder(
        'Set CURSOR_API_KEY (User API key crsr_… from https://cursor.com/dashboard/api) or CURSOR_COOKIE in .env',
      );
    }

    const identityHash = apiKey ? sha256Hex(apiKey) : sha256Hex(cookieRaw ?? '');
    const cacheKey = `${apiKey ? 'key' : 'cookie'}:${identityHash}:${teamId ?? ''}`;
    const cached = caches.quota.get(cacheKey);
    const cacheNow = nowMsFn();
    if (cached && cacheNow - cached.atMs >= 0 && cacheNow - cached.atMs < CURSOR_QUOTA_CACHE_TTL_MS) {
      return cached.buckets.map((b) => ({ ...b }));
    }

    if (apiKey) secretValues.push(apiKey);
    if (cookieRaw) {
      secretValues.push(cookieRaw);
      const normalized = cursorSessionCookieHeader(cookieRaw);
      if (normalized) secretValues.push(normalized);
    }

    const fetchSummary = async (cookieHeader: string): Promise<unknown> => {
      const res = await fetchJson(
        CURSOR_USAGE_SUMMARY_URL,
        {
          method: 'GET',
          redirect: 'manual',
          headers: { Cookie: cookieHeader, Accept: 'application/json' },
        },
        HTTP_TIMEOUT_MS,
      );
      return res.data;
    };

    if (apiKey) {
      const keyHash = sha256Hex(apiKey);
      const getAccessToken = async (force: boolean): Promise<string> => {
        const hit = caches.tokens.get(keyHash);
        const now = nowMsFn();
        if (!force && hit && hit.expMs - now >= CURSOR_JWT_MIN_REMAINING_MS) {
          return hit.accessToken;
        }
        const res = await fetchJson(
          CURSOR_EXCHANGE_URL,
          {
            method: 'POST',
            redirect: 'manual',
            headers: {
              Authorization: `Bearer ${apiKey}`,
              'Content-Type': 'application/json',
            },
            body: '{}',
          },
          HTTP_TIMEOUT_MS,
        );
        const body = asRecord(res.data);
        const token = body && typeof body.accessToken === 'string' ? body.accessToken : '';
        if (!token) throw new Error('Cursor token exchange returned no accessToken');
        secretValues.push(token);
        const expSec = jwtExpSeconds(token);
        const expMs = expSec !== undefined ? expSec * 1000 : nowMsFn() + 3_600_000;
        caches.tokens.set(keyHash, { accessToken: token, expMs });
        return token;
      };

      const postRpc = async (path: string, bearer: string): Promise<unknown> => {
        const res = await fetchJson(
          `${CURSOR_RPC_BASE}/${path}`,
          {
            method: 'POST',
            redirect: 'manual',
            headers: {
              Authorization: `Bearer ${bearer}`,
              'Content-Type': 'application/json',
              'Connect-Protocol-Version': '1',
              ...(teamId ? { 'x-cursor-team-id': teamId } : {}),
            },
            body: '{}',
          },
          HTTP_TIMEOUT_MS,
        );
        return res.data;
      };

      const callAuthedRpc = async (
        path: string,
      ): Promise<{ data: unknown; bearer: string }> => {
        const firstBearer = await getAccessToken(false);
        try {
          return { data: await postRpc(path, firstBearer), bearer: firstBearer };
        } catch (err) {
          if (err instanceof HttpError && err.status === 401) {
            const retryBearer = await getAccessToken(true);
            return { data: await postRpc(path, retryBearer), bearer: retryBearer };
          }
          throw err;
        }
      };

      const periodResult = await callAuthedRpc('GetCurrentPeriodUsage');
      const bearer = periodResult.bearer;
      const periodRoot = asRecord(periodResult.data);

      const planData = await postRpc('GetPlanInfo', bearer).catch(() => undefined);
      const complatData = await postRpc('GetComplatCreditBalance', bearer).catch(() => undefined);

      const planRoot = asRecord(planData);
      const planInfo = planRoot ? asRecord(planRoot.planInfo) : undefined;
      const planName =
        planInfo && typeof planInfo.planName === 'string' && planInfo.planName.trim()
          ? planInfo.planName.trim()
          : undefined;
      const membership =
        planInfo && typeof planInfo.membershipType === 'string'
          ? planInfo.membershipType
          : planRoot && typeof planRoot.membershipType === 'string'
            ? planRoot.membershipType
            : undefined;
      const periodField = planInfo?.includedUsagePeriod;
      const unified =
        planInfo?.isMerged === true ||
        periodField === 'INCLUDED_USAGE_PERIOD_WEEKLY' ||
        periodField === 2 ||
        (membership !== undefined &&
          (UNIFIED_MEMBERSHIP_TYPES.has(membership) || membership.startsWith('unified_')));

      const weeklyResetMs = planInfo ? timestampMsFrom(planInfo.includedUsageResetsAt) : undefined;
      const billingEndMs = periodRoot ? timestampMsFrom(periodRoot.billingCycleEnd) : undefined;
      const renewal: QuotaRenewal | undefined =
        billingEndMs !== undefined
          ? {
              at: new Date(billingEndMs).toISOString(),
              cycle: 'monthly',
              ...(planName ? { plan: planName } : {}),
              source: 'provider_api',
            }
          : undefined;

      let rows = parseCursorPeriodUsage(periodResult.data, nowMsFn(), {
        unified,
        ...(weeklyResetMs !== undefined ? { weeklyResetMs } : {}),
        ...(planName !== undefined ? { planName } : {}),
        ...(renewal !== undefined ? { renewal } : {}),
      });

      // Enterprise / TOKEN_BASED_CONTRACT lacks planUsage percent fields: fall back
      // to usage-summary using a cookie derived from THIS account's JWT only.
      if (rows.length === 0) {
        const derivedCookie = cursorDerivedCookieHeader(bearer);
        if (derivedCookie) {
          secretValues.push(derivedCookie);
          try {
            rows = parseCursorUsageSummary(await fetchSummary(derivedCookie), nowMsFn());
          } catch {
            rows = [];
          }
        }
      }

      if (rows.length === 0) {
        return placeholder(
          'Cursor reported no plan usage percent fields and no usage-summary allowance — check plan support or credentials',
        );
      }

      const creditsUsd = cursorCreditBalanceUsd(complatData);
      if (creditsUsd !== undefined) {
        rows.push(
          meteredBucket({
            provider: 'cursor',
            model_id: 'cursor-credits',
            display_name: 'Cursor · Prepaid credits',
            window_label: 'Prepaid credits',
            balance_usd: creditsUsd,
            backup_enabled: true,
            limit_label: `$${creditsUsd.toFixed(2)} remaining`,
            last_updated: new Date(nowMsFn()).toISOString(),
            notes: 'Cursor prepaid credit balance',
          }),
        );
      }

      caches.quota.set(cacheKey, { atMs: nowMsFn(), buckets: rows });
      return rows;
    }

    const cookieHeader = cursorSessionCookieHeader(cookieRaw ?? '');
    if (!cookieHeader) {
      return placeholder(
        'CURSOR_COOKIE is invalid — paste the WorkosCursorSessionToken cookie value or full Cookie header',
      );
    }
    const rows = parseCursorUsageSummary(await fetchSummary(cookieHeader), nowMsFn());
    if (rows.length === 0) {
      return placeholder('Cursor usage-summary returned no overall or pooled allowance for this cookie session');
    }
    caches.quota.set(cacheKey, { atMs: nowMsFn(), buckets: rows });
    return rows;
  } catch (err) {
    return placeholder(cursorErrorReason(err, secretValues));
  }
}
```

Now modify `src/scraper/collect.ts` with this exact single contiguous replacement.

Old string (lines 22–43 currently):
```ts
import { scrapeCopilot } from './providers/copilot.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
import type { LoadedCard } from '../cards/registry.js';
import type { NormalizedQuotaBucket, Provider } from '../types/quota.js';

// -----------------------------------------------------------------------------
// Scraper registry — keyed by card id. A card without an entry here still gets
// a card; it just has no measurements (JSON-only cards).
// -----------------------------------------------------------------------------
export const SCRAPERS: Record<string, ProviderScraper> = {
  anthropic: scrapeClaude,
  openai: scrapeChatGPT,
  gemini: scrapeGemini,
  moonshot: scrapeKimi,
  minimax: scrapeMiniMax,
  deepinfra: scrapeDeepInfra,
  deepseek: scrapeDeepSeek,
  qwen: scrapeQwen,
  openrouter: scrapeOpenRouter,
  zai: scrapeZai,
  'github-copilot': scrapeCopilot,
};
```

New string:
```ts
import { scrapeCopilot } from './providers/copilot.js';
import { scrapeCursor } from './providers/cursor.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
import type { LoadedCard } from '../cards/registry.js';
import type { NormalizedQuotaBucket, Provider } from '../types/quota.js';

// -----------------------------------------------------------------------------
// Scraper registry — keyed by card id. A card without an entry here still gets
// a card; it just has no measurements (JSON-only cards).
// -----------------------------------------------------------------------------
export const SCRAPERS: Record<string, ProviderScraper> = {
  anthropic: scrapeClaude,
  openai: scrapeChatGPT,
  gemini: scrapeGemini,
  moonshot: scrapeKimi,
  minimax: scrapeMiniMax,
  deepinfra: scrapeDeepInfra,
  deepseek: scrapeDeepSeek,
  qwen: scrapeQwen,
  openrouter: scrapeOpenRouter,
  zai: scrapeZai,
  'github-copilot': scrapeCopilot,
  'cursor': scrapeCursor,
};
```

- [ ] **Step 8: Run focused GREEN and full verification gates**

Run from repo root:

```bash
npx tsx --test --test-name-pattern="^cursor" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
```

Expected results:
- Focused run exits 0 with `ℹ tests 14`, `ℹ pass 14`, `ℹ fail 0` (all 14 `cursor:` tests pass, including reconciliation, cache, 401 retry-once, 429 `Retry-After`, 302 manual redirect, and redaction assertions).
- `npm test` exits 0 with `ℹ fail 0` (entire unit suite passes; `globalThis.fetch` is restored in `finally` in test 13).
- `npm run typecheck` exits 0 with no `tsc` errors (`scrapeCursor` optional-params signature is accepted in `SCRAPERS: Record<string, ProviderScraper>`).
- `npm run cards:check` exits 0 and prints `cards:check OK` with no `cursor` warnings or failures.

- [ ] **Step 9: Update `.env.example`, `docs/setup.md`, `AGENTS.md`, run all gates, and commit**

Make these three exact edits (do not touch `.env` or anything under `data/`):

**1. `.env.example`** — insert the Cursor block between the GitHub Copilot block and the Qwen block.

Old string:
```text
# --- GitHub Copilot (monthly premium requests) -------------------------------
# No key needed: the scraper shells out to `gh api /copilot_internal/user`,
# using the GitHub CLI's own login (gh auth login). GH_PATH overrides the CLI
# location; without gh the card shows UNAVAILABLE.

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

New string:
```text
# --- GitHub Copilot (monthly premium requests) -------------------------------
# No key needed: the scraper shells out to `gh api /copilot_internal/user`,
# using the GitHub CLI's own login (gh auth login). GH_PATH overrides the CLI
# location; without gh the card shows UNAVAILABLE.

# --- Cursor (legacy monthly pools or unified weekly pool) -------------------
# Create a USER API key (`crsr_…`) at https://cursor.com/dashboard/api (Dashboard
# -> API Keys). Must be a User key, NOT a Team Admin key (`admin:*` scope), which
# the exchange endpoint rejects. Treated as a full-strength secret — never commit
# a filled value. Exchanged in memory for a ~1h JWT; never reads state.vscdb.
CURSOR_API_KEY=
# Optional manual session cookie fallback (bare value, WorkosCursorSessionToken=…,
# or full Cookie header from cursor.com/dashboard). Used ONLY when CURSOR_API_KEY
# is unset/blank — a failing CURSOR_API_KEY never falls back to CURSOR_COOKIE.
CURSOR_COOKIE=
# Optional team id sent as x-cursor-team-id on DashboardService RPCs only.
CURSOR_TEAM_ID=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

**2. `docs/setup.md`** — two exact edits:

Edit 2a (credential table row). Old string:
```markdown
| `github-copilot` | GitHub Copilot | Monthly premium requests | none — shells out to `gh` (its own login) | `gh api /copilot_internal/user` (internal endpoint) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

New string:
```markdown
| `github-copilot` | GitHub Copilot | Monthly premium requests | none — shells out to `gh` (its own login) | `gh api /copilot_internal/user` (internal endpoint) |
| `cursor` | Cursor | Legacy Cursor Models / Other Models monthly pools or unified Weekly pool; Enterprise `usage-summary` fallback + prepaid credits | `CURSOR_API_KEY` (`crsr_…` User key, not Admin) or `CURSOR_COOKIE` (only when key unset) | `api2.cursor.sh/auth/exchange_user_api_key` · `api2.cursor.sh/aiserver.v1.DashboardService/*` · `cursor.com/api/usage-summary` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Edit 2b (provider subsection after GitHub Copilot). Old string:
```markdown
The card shows the monthly premium-request allowance (percentage left, reset
date, plan name). No `gh`, or no Copilot seat on the account → UNAVAILABLE
with the reason.

## Running under WSL2 (or plain Linux)
```

New string:
```markdown
The card shows the monthly premium-request allowance (percentage left, reset
date, plan name). No `gh`, or no Copilot seat on the account → UNAVAILABLE
with the reason.

### Cursor — User API key (or session cookie)

Cursor's card ships hidden (`shown: false`) and scrapes read-only dashboard RPCs —
it never reads Cursor IDE `state.vscdb` or browser cookie stores and never calls
`SetHardLimit` or inference endpoints.

1. Open <https://cursor.com/dashboard/api> (Dashboard → API Keys) and create a
   **User API key** (`crsr_…`). A Team Admin key (`admin:*` scope) is rejected by
   the token exchange and is not supported.
2. Paste it into `.env` (gitignored; never commit `.env`):
   `CURSOR_API_KEY=crsr_your_key_here`
3. Optional `CURSOR_TEAM_ID` sets `x-cursor-team-id` on the DashboardService RPCs
   (and is never sent to the exchange endpoint).
4. Optional `CURSOR_COOKIE` accepts a pasted `WorkosCursorSessionToken` value from
   `cursor.com/dashboard` (bare value, `WorkosCursorSessionToken=…`, or full Cookie
   header). It is used **only when `CURSOR_API_KEY` is unset/blank**: a set-but-failing
   `CURSOR_API_KEY` returns UNAVAILABLE rather than mixing accounts via cookie.

How it works: `CURSOR_API_KEY` is exchanged in memory at
`POST api2.cursor.sh/auth/exchange_user_api_key` for a ~1h JWT (cached per SHA-256
of the key and refreshed when under 5 minutes remain, or once after an RPC 401; the
returned refresh token is ignored and never rotated). Quota reads are cached for
120s in memory and honor `Retry-After` on HTTP 429. Legacy plans emit two
alternative `monthly` pools (`cursor-models-monthly` and `cursor-api-monthly`, both
already in 0–100 percent units); merged/unified plans (`isMerged`, weekly
`includedUsagePeriod`, or `unified*` membership) emit `cursor-unified-weekly`
(168h weekly reset, monthly billing date on renewal). When period percent fields
are absent (Enterprise/token-based plans), it tries `cursor.com/api/usage-summary`
with a same-account cookie derived from the exchanged JWT (or `CURSOR_COOKIE` on
the cookie path) and maps `overall`/`pooled` cents to used %. Positive prepaid
credit balances (`GetComplatCreditBalance` `usdRemainingCents`) add a funded
`cursor-credits` metered row and are omitted at $0.

After saving `.env`, restart the dashboard service (or refresh the card in the UI)
and enable the hidden Cursor card in the Cards view if you want it on the dashboard.
Missing credentials or failed requests render UNAVAILABLE with a non-secret reason.

## Running under WSL2 (or plain Linux)
```

**3. `AGENTS.md`** — replace ONLY the Cursor console-only clause at the end of the GitHub Copilot bullet (leaving the GitHub Copilot rule word-for-word intact) with a standalone Cursor quirk bullet immediately below it.

Old string (exact current lines 123–128):
```markdown
- **GitHub Copilot quota comes from `gh`, never from tokens.** The scraper
  shells out to `gh api /copilot_internal/user` (internal endpoint) with the
  CLI's own login; never read gh's credential files. No public Copilot API
  exists. Cursor has no usable route either (login token in its live SQLite
  state; usage endpoints disagree between clients) — its card stays
  console-only on purpose.
```

New string:
```markdown
- **GitHub Copilot quota comes from `gh`, never from tokens.** The scraper
  shells out to `gh api /copilot_internal/user` (internal endpoint) with the
  CLI's own login; never read gh's credential files. No public Copilot API
  exists.
- **Cursor quota uses `CURSOR_API_KEY` exchange on `api2.cursor.sh`, never SQLite.**
  A User API key (`crsr_…`, never a Team Admin `admin:*` key) is exchanged in
  memory for a ~1h JWT (cached by `sha256` of the key, reused until fewer than
  5 minutes remain before `exp`; refreshed once on an RPC 401 with one RPC retry; `refreshToken` ignored,
  never sent to `/oauth/token`) and cached quota reads for >=120s. Exchange sends
  only `Authorization` + `Content-Type` (no `x-cursor-*` headers); RPCs send JWT
  bearer + `Connect-Protocol-Version: 1` (+ `x-cursor-team-id` only when
  `CURSOR_TEAM_ID` is set), never the raw `crsr_` key. Legacy `autoPercentUsed` /
  `apiPercentUsed` are 0–100 percent units for the two alternative same-kind
  (`monthly`) pools `cursor-models-monthly` and `cursor-api-monthly` — never
  multiply by 100, emit `totalPercentUsed` as a third legacy bar, or convert
  `planUsage.limit` into Other Models dollars. Unified plans (`isMerged === true`
  or `INCLUDED_USAGE_PERIOD_WEEKLY`/numeric `2` or `plus`/`premium`/`super`/
  `unified_ultra`/`unified_*` `membershipType`) emit ONLY `cursor-unified-weekly`
  (`totalPercentUsed` fallback `autoPercentUsed`; weekly `includedUsageResetsAt`
  on `resets_at`, monthly `billingCycleEnd` on `renewal.at`). Missing percent
  fields fall back to `usage-summary` (`individualUsage.overall` then
  `teamUsage.pooled` cents → `roundPct((used / limit) * 100)` on
  `cursor-models-monthly`, never 0% from `maxRequestUsage`) via a cookie derived
  from THAT JWT (`sub` last `|` segment + `::` + JWT) on the key path, or explicit
  `CURSOR_COOKIE` ONLY when `CURSOR_API_KEY` is unset. A set-but-failing
  `CURSOR_API_KEY` never falls back to `CURSOR_COOKIE` (no account mixing). All
  four declared windows are `optional: true`; total failure returns the lone
  undeclared `cursor-usage` placeholder. `cursor-credits` sets `backup_enabled:
  true` only for positive `usdRemainingCents` (`roundMoney(cents / 100)`) and is
  omitted at $0. Never read `state.vscdb`/browser cookies, call `SetHardLimit` or
  inference endpoints, or leak key/JWT/cookie into reasons or notes.
```

Before committing, record in your SDD task report file (`task-5-report.md` path supplied by the controller) the following implementation facts and scope decisions:
- Deliberate MVP omissions per spec §3 optional items: `GetSandUsageStatus` (neither extra pool nor weekly-reset fallback), legacy `GetCreditGrantsBalance` + Stripe `/api/auth/stripe` wallet (so cookie-only path also has no `cursor-credits` row), and postpaid on-demand (`GetHardLimit` / `individualUsage.onDemand`) rows are omitted; `parseCursorCredits` is not exported. `cursor-credits` uses `GetComplatCreditBalance` positive `usdRemainingCents` only on the API-key path.
- Degraded fallback when best-effort `GetPlanInfo` fails or returns no unified signals: `unified` resolves `false`, so the parser emits legacy monthly rows only from finite `autoPercentUsed`/`apiPercentUsed`; if neither percent is finite it returns `[]` and the wrapper tries same-JWT-derived-cookie `usage-summary` (when percent missing), returning the lone `cursor-usage` placeholder if that also yields no rows (never guessing unified from `totalPercentUsed` alone and never mixing `CURSOR_COOKIE` into a key-path failure).
- RED/GREEN commands and outputs from Steps 2, 4, 6, 8, and 9.

Now run all verification gates and the pre-commit secret scans from repo root.

Secret-scan scoping note: `docs/setup.md` (and `test/unit.test.ts`) contain PRE-EXISTING documented `sk-ant-sid` example strings on lines untouched by this task — NEVER delete or edit those pre-existing lines. Instead scan (a) ONLY added lines of this task's diff across the 6 tracked modified files, and (b) the entire brand-new file `src/scraper/providers/cursor.ts` (which `git diff` omits while untracked). Run the commands below in an interactive Git Bash shell (do NOT run them under `set -e` / `set -o pipefail` as a script without `|| true` handling, because exit 1 from a clean grep is expected). Each pipeline's exit code is the last command's (`grep -E`), which exits 1 when zero added lines match:

```bash
npx tsx --test --test-name-pattern="^cursor" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
git diff -U0 -- src/scraper/collect.ts config/cards/cursor.json test/unit.test.ts .env.example docs/setup.md AGENTS.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"
echo "added-lines grep exit=$?"
grep -nE "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/cursor.ts
echo "cursor.ts grep exit=$?"
```

Expected results:
- Focused `cursor` run: exit 0, `ℹ tests 14`, `ℹ pass 14`, `ℹ fail 0`.
- `npm test`: exit 0, `ℹ fail 0`.
- `npm run typecheck`: exit 0, zero errors.
- `npm run cards:check`: exit 0, `cards:check OK` (45 cards still shipped — `cursor` was already an existing card and remains `shown: false` / `tmpl`).
- Added-lines grep prints **no matching lines** and `added-lines grep exit=1`; `cursor.ts` grep prints **no matching lines** and `cursor.ts grep exit=1` (exit 1 from the last `grep` = zero matches = clean; this holds with or without `pipefail` because `git diff`/`grep '^+'` produce normal output/exit 0). If either prints a matching line from YOUR changes (`exit=0`), STOP and replace that secret with a fake fixture string before committing — never edit pre-existing untouched doc lines to make a full-file grep pass.
- Also confirm `.env` and `data/` are untouched: `git status --short` lists ONLY `src/scraper/providers/cursor.ts`, `src/scraper/collect.ts`, `config/cards/cursor.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md` (untracked `.superpowers/` is gitignored).

Stage and commit explicit paths ONLY (never `git add .` and never bare `git add -A`):

```bash
git add src/scraper/providers/cursor.ts src/scraper/collect.ts config/cards/cursor.json test/unit.test.ts .env.example docs/setup.md AGENTS.md
git diff --cached --name-only
git commit -m "feat(scraper): add Cursor quota scraper and card windows"
git status --short
```

Expected results:
- `git diff --cached --name-only` prints exactly these 7 paths (sorted order):
  `.env.example`, `AGENTS.md`, `config/cards/cursor.json`, `docs/setup.md`, `src/scraper/collect.ts`, `src/scraper/providers/cursor.ts`, `test/unit.test.ts`.
  Confirm no `data/`, `.env`, `package.json`, `README.md`, or `dist-ui/` files are staged.
- `git commit` creates 1 commit (`feat(scraper): add Cursor quota scraper and card windows`).
- Post-commit `git status --short` outputs nothing.
