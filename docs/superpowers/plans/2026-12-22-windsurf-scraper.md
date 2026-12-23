# Windsurf Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement and register the Windsurf / Devin Desktop (`windsurf`) quota scraper with Route A daily/weekly used-percent windows and positive overage USD, 404-only org path fallback, best-effort Route B legacy monthly credits and `planEnd` renewal, full unit coverage, and truthful card/env/docs updates.

**Architecture:** One pure-producer provider module `src/scraper/providers/windsurf.ts` exposing pure mappers (`parseWindsurfQuotaUsage`, `parseWindsurfLegacyCredits`, `windsurfOrgPath`, `windsurfOverageFromMicros`) and a thin async transport wrapper (`scrapeWindsurf`) over `httpJsonMeta` (or injected `fetchJson`). Route A (`https://app.devin.ai`) is the sole daily/weekly source; Route B (`https://server.codeium.com`) runs best-effort only after Route A succeeds, for legacy `BILLING_STRATEGY_CREDITS` credits, `planEnd` renewal, and micros overage fallback when Route A omits both overage fields. Registered under key `'windsurf'` in `SCRAPERS` (`src/scraper/collect.ts`) with four optional declared windows on `config/cards/windsurf.json` (still `shown: false`); enrichment and account gating stay in `finalizeBuckets()` downstream. All tests append to `test/unit.test.ts` using a `windsurfMod` namespace import, `windsurf*`-prefixed helpers, and in-memory fixtures with zero external network calls.

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 card schema, shared helpers from `src/scraper/providers/base.ts`, shared headroom helpers from `src/lib/availability.ts`.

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

**WP-02 Windsurf-specific global constraints (binding on Task 7):**

- **Allowed hosts and exact endpoints only:**
  - Route A: `GET https://app.devin.ai/api/<orgSegment>/billing/quota/usage` where `https://app.devin.ai` is hardcoded. Path segment `<orgSegment>` comes only from `windsurfOrgPath(env.DEVIN_ORG_ID)` (`pathSegment` then `altPathSegment` on 404 only).
  - Route B: `POST https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus` where `https://server.codeium.com` is hardcoded and `https:` only. MVP does NOT implement a custom enterprise host env knob (spec §4's custom-host allowance is not opted into).
  - Never call legacy `windsurf.com/_backend` protobuf endpoints, `api.windsurf.com`, or any inference/chat/write RPC (`Set*`, `Create*`, `Revoke*`, `ExchangeToken`, chat/ask/SSE endpoints). Never probe quota with model requests.
- **Exact headers, body, and transport options:**
  - Route A `GET`: `init` is `{ method: 'GET', redirect: 'manual', headers: { Authorization: 'Bearer ' + apiKey, Accept: 'application/json', ...('x-cog-org-id' when orgHeaderId defined) } }` and 3rd argument to `fetchJson`/`httpJsonMeta` is `HTTP_TIMEOUT_MS`. Use `httpJsonMeta` (never `httpJson`, which auto-retries). Never sleep or retry on 401/403/429.
  - Route B `POST`: headers object is exactly `{ 'Content-Type': 'application/json', 'Connect-Protocol-Version': '1', Accept: 'application/json' }` — NO `Authorization` header and NO `x-cog-org-id`. `init` has `method: 'POST'`, `redirect: 'manual'`, those exact headers, and `body: JSON.stringify({ metadata: { apiKey, ideName: 'devin', ideVersion: '1.108.2', extensionName: 'devin', extensionVersion: '1.108.2', locale: 'en' } })`; 3rd argument `HTTP_TIMEOUT_MS`.
- **Credential source and single-account scope:** read only `env.WINDSURF_API_KEY` and `env.DEVIN_ORG_ID` from `deps.env ?? process.env` (trimmed). Single account in MVP: do NOT call `keyedAccounts` or read `WINDSURF_API_KEY_2`. Scraper NEVER reads `credentials.toml`, `%APPDATA%\devin\config.json`, localStorage, browser cookie stores, or SQLite — user manually copies `windsurf_api_key` into `.env`. Stamp `provider: 'windsurf'` on every row and omit `account` (`undefined`).
- **Units and source precedence:**
  - Route A `daily_percentage`/`weekly_percentage` are ALREADY USED percent (0–100): pass through `roundPct` after bounds validation (never `100 - x`, never multiply by 100). Route B `planStatus.dailyQuotaRemainingPercent`/`weeklyQuotaRemainingPercent` are REMAINING percent and are NEVER mapped to buckets in MVP.
  - Route A is the sole daily/weekly source in MVP. `hide_daily_quota === true` omits optional `windsurf-daily`; `hide_weekly_quota === true` omits optional `windsurf-weekly`. Omission is allowed ONLY for those capability flags or non-quota/no-allocation plan — never for a parse error on an expected window.
  - Route A overage `overage_balance` is USD dollars (`10` = $10); only when `overage_balance` is not a finite number fall back to `overage_balance_cents / 100`. Emit `windsurf-overage` only for positive rounded balance with `backup_enabled: true` and no `resets_at`/monthly reset. Non-positive or missing balance omits the optional row (never emit a `$0` non-unavailable metered row).
  - Route B overage `planStatus.overageBalanceMicros` converts as `roundMoney(Number(micros) / 1_000_000)` (4 decimals) and is used ONLY as a fallback when Route A succeeded and omitted BOTH `overage_balance` and `overage_balance_cents` keys — never alongside a Route A `windsurf-overage` row and never overriding explicit Route A `$0`.
- **Placeholder and error discipline:**
  - Provider-level/total failure or nothing-valid non-quota plan returns exactly ONE `unavailableBucket` with undeclared `model_id: 'windsurf-quota'`, `tier_type: 'periodic_fixed'`, `unavailable: true`.
  - An expected-but-malformed or past-reset daily/weekly window emits `unavailableBucket` with its exact declared `model_id` (`windsurf-daily` or `windsurf-weekly`), NOT the undeclared placeholder and NOT silent omission.
  - Pure mappers never call `Date.now()` or `resetSecondsFrom`: compute `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))` and `resets_at = new Date(endMs).toISOString()` from explicit `nowMs`, and `last_updated: new Date(nowMs).toISOString()` on `planWindowBucket`/`meteredBucket` rows (`unavailableBucket` itself stamps its own `last_updated` in `base.ts`).
  - Never call `enrichBucket()`, `gateBlockedPlanWindows()`, or `finalizeBuckets()` inside `windsurf.ts`; `scrapeWindsurf` returns raw buckets and must catch every error so it never throws out of the tick. No in-memory quota caching is added for WP-02 (runbook constraint 12 mandates none for Windsurf, and caching could mask fresh 401 auth failures).
- **Secret redaction and `HttpError` handling:** NEVER interpolate `err.message`, `err.body`, `err.url`, or raw `String(err)` into `unavailable_reason`, `notes`, or any bucket field, and NEVER `console.log`/`console.error` caught errors in `windsurf.ts`. Build `HttpError` reasons from fixed templates using only `err.status` and numeric `err.retryAfterSeconds`. Non-`HttpError` errors always return fixed `'Windsurf quota request failed or timed out'`. Omit Route B `planName` from `renewal.plan` whenever it contains the API key substring. `JSON.stringify(result)` must never contain `WINDSURF_API_KEY` or any error body fragment.
- **Card and docs invariants:** `config/cards/windsurf.json` keeps `"id": "windsurf"`, `"company": "Codeium"`, `"website": "https://codeium.com"`, `"palette": "fuchsia"`, `"order": 160`, `"aliases": ["windsurf", "codeium", "cascade"]`, `"shown": false`, and all 4 windows have `"optional": true`. `url` is pinned to `"https://app.devin.ai/"`. All 17 runbook Global Constraints apply, including `package.json`/`README.md` version-freeze and no `docs/cards.md` edit.

## Plan Notes and Reconciliations

- **Task numbers:** all of WP-02 ships cohesively in **one self-contained `Task 7`**. Splitting `parseWindsurfLegacyCredits` into a second task would leave the intermediate card unable to attach legacy monthly rows/renewal while its combined-parser tests are split across briefs. `Task 8` is `UNUSED`: there is intentionally NO second task heading for it. Keeping one task also guarantees `task-brief` extracts every appended code block (`src/scraper/providers/windsurf.ts` is built by appending four exact, ordered chunks inside this one brief).
- **Global Constraint 4 vs spec 1 MiB Route B body cap (residual explicitly recorded):** inspected `src/scraper/providers/base.ts:152-181`. `httpJsonMeta` does single-attempt fetch with `redirect: 'manual'`, `AbortController` timeout, `Retry-After` parsing, and non-echoing JSON parse errors, but it buffers `await res.text()` with NO byte-size cap and returns parsed JSON (not raw bytes) to callers. Therefore no caller-side wrapper around `httpJsonMeta` can cap bytes actually read from the socket. Per Global Constraint 4 ("Reuse shared helpers … `httpJsonMeta`") and the WP-02 brief's preference against forking a second HTTP client, this plan REUSES `httpJsonMeta` (and `typeof httpJsonMeta` for `deps.fetchJson`) and records the unenforced 1 MiB streaming read cap as a known residual. Risk is bounded because Route B URL is hardcoded to `https://server.codeium.com` over TLS (no user-controlled or response-derived host), expected responses are ~167 KB of model metadata, Route B failure is best-effort, and `HttpError.body` (sliced to 400 chars by `httpJsonMeta`) is NEVER interpolated into `unavailable_reason`/`notes`. If maintainers later require a hard 1 MiB cap, that belongs in a separately reviewed `base.ts` `httpJsonMeta` extension (e.g. `maxBytes` option streaming via `res.body` reader), not a parallel Windsurf-only fetch client.
- **Org path normalization + `x-cog-org-id` + 404-only alternate (spec lines 679–697 + matrix 6):**
  - Exported pure helper `windsurfOrgPath(orgInput: string): WindsurfOrgPath` trims input and returns `{ pathSegment, orgHeaderId?, altPathSegment? }` (keys omitted via conditional spread when undefined, which tests assert with `deepEqual` and `'orgHeaderId' in slug === false`):
    - `'org_abc'` (or `'org-xyz'`) → `pathSegment: 'organizations/org_abc'`, `orgHeaderId: 'org_abc'`, `altPathSegment: 'org/org_abc'`. Primary URL `https://app.devin.ai/api/organizations/org_abc/billing/quota/usage`, header `x-cog-org-id: org_abc`.
    - `'team-slug'` (bare slug) → `pathSegment: 'org/team-slug'`, NO `orgHeaderId` key, `altPathSegment: 'organizations/team-slug'`. URL `https://app.devin.ai/api/org/team-slug/billing/quota/usage`, header `x-cog-org-id` OMITTED on both primary and alternate (slug is not a verified internal `org_` id, and matrix 6 does not require header for slug).
    - `'org/existing'` → verbatim `pathSegment: 'org/existing'`, NO `orgHeaderId` (spec line 681 assigns inner header id when `organizations/<id>`, not `org/<slug>`), NO `altPathSegment` (explicit path prefix is unambiguous).
    - `'organizations/existing'` → verbatim `pathSegment: 'organizations/existing'`, `orgHeaderId: 'existing'` (inner segment after `organizations/`, non-blank), NO `altPathSegment` (explicit prefix).
  - Alternate URL is `https://app.devin.ai/api/${altPathSegment}/billing/quota/usage`. The wrapper sends the SAME `routeAHeaders` object on the alternate attempt: for `org_abc` alternate (`/api/org/org_abc/billing/quota/usage`) it still sends `x-cog-org-id: org_abc` because `org_abc` is a known internal org id (tests assert this exact header on both calls); for slug alternates `x-cog-org-id` stays omitted.
  - **404-only fallback exact rule:** primary Route A call throwing `HttpError` with `status === 404` AND `org.altPathSegment !== undefined` AND `altPathSegment !== pathSegment` triggers AT MOST ONE alternate call. If alternate also fails, return lone `windsurf-quota` placeholder immediately (no loop, no Route B call). A 404 when BOTH paths return 404 makes **2 requests total** (both Route A; zero Route B). Any other error on primary (`401`, `403`, `429`, `3xx` redirect, `5xx`, network/timeout, invalid JSON) makes **1 request total** — no alternate AND no Route B call — and returns lone `windsurf-quota` placeholder immediately. Never falls back to a different org or to a local cache.
  - **Host pin for matrix 6's "Host is always `https://app.devin.ai`":** that statement applies to **Route A org path normalization/fallback**, whose URLs always have host `app.devin.ai`. Route B is a different protocol host pinned by spec lines 746–785: `https://server.codeium.com`. Tests assert `new URL(routeA.url).host === 'app.devin.ai'` and Route B URL `=== 'https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus'` separately.
  - Missing `DEVIN_ORG_ID` (blank after trim) with a set `WINDSURF_API_KEY` returns lone `windsurf-quota` placeholder with exact reason `'set DEVIN_ORG_ID for Windsurf quota'` and **zero fetches**. Missing/blank `WINDSURF_API_KEY` returns lone `windsurf-quota` placeholder with reason `'set WINDSURF_API_KEY from devin auth login CLI credentials'` and **zero fetches** (checked before `DEVIN_ORG_ID`).
- **Percentage and reset validation reconciliation (`roundPct` semantics + past resets):**
  - Verified `base.ts:31-33`: `roundPct(n)` is `Math.round(clamp(n, 0, 100) * 10) / 10` — it takes an ALREADY 0–100 percentage. Route A values are already used %, so pass `roundPct(Math.min(100, n))` directly (2 → `2`, 1 → `1`; never multiply by 100 and never compute `100 - 2`).
  - `strictNumber` accepts numbers or non-blank numeric strings (`"12.34"` → `12.34`, `""` → undefined). Valid percentage range pinned to finite `n >= 0 && n <= 100.0001` (spec line 726's "validate finite 0–100+ (clamp only tiny float overshoot `100.000…`, reject negative/NaN)"): tiny overshoot like `100.00001` clamps via `roundPct` to `100`; `-5` or `101` is invalid → `unavailableBucket` on that window id. Never emit `0%` on parse failure.
  - Reset timestamps via `timestampMsFrom` (accepts epoch s `1e9..1e11`, epoch ms `1e12..1e13`, numeric strings of those, or ISO strings) PLUS a timezone guard for non-numeric strings: string must end with `Z` or `±HH:MM`/`±HHMM` (`WINDOW_RESET_TZ_PATTERN`) so naive `'2026-09-14T00:00:00'` never depends on local machine timezone (spec line 727). Additionally require `endMs > nowMs` strictly (past OR exact-`nowMs` reset rejected). Rejected/missing reset emits `unavailableBucket` on that window's `model_id` with reason `'Windsurf <daily|weekly> reset timestamp missing, invalid, or in the past'` — never `reset_unknown: true` and never a bare `reset_in_seconds: 0` row (which `classifyRisk` treats as "resets now"). This pins spec line 728–729 "Drop or mark unavailable a window whose reset is already in the past" to **mark unavailable** (safe with `optional: true` reconciliation and Global Constraint 6). `resets_at` is canonical UTC ISO `new Date(endMs).toISOString()` (`'2026-09-14T00:00:00-08:00'` → `'2026-09-14T08:00:00.000Z'`), so `reset_in_seconds` assertions stay exact (`28800` for daily, `547200` for weekly on matrix 1's `nowMs = 1789344000000`).
- **Quota-plan predicate reconciliation (spec prose line 723 vs table lines 719–723):** spec table requires `is_quota_plan === true` and `has_quota_allocation !== false` for plan rows, while prose line 723 says "`is_quota_plan === false` or `has_quota_allocation === false` → no included plan windows". Pinned: `isQuotaPlan = root.is_quota_plan === true && root.has_quota_allocation !== false`. Missing `is_quota_plan` on an otherwise unknown object does NOT fabricate plan bars (Global Constraint 2). Non-quota plans never emit `windsurf-daily` or `windsurf-weekly` even if `daily_percentage` is present.
- **Matrix 3 vs matrix 4 exact non-conflict rule:**
  - `parseWindsurfQuotaUsage` NEVER emits the undeclared `windsurf-quota` placeholder itself. It returns `RawBucket[]` of `[daily? | dailyUnavailable?, weekly? | weeklyUnavailable?, overage?]`.
  - Matrix 3: quota plan with `daily_percentage: 'nope'`, `hide_daily_quota: false`, valid weekly → pure parser returns declared unavailable `windsurf-daily` PLUS valid `windsurf-weekly` (and overage row if positive, so 3 rows when `overage_balance: 10` — test asserts 3 with overage and 2 without). Because returned array is non-empty, wrapper returns those rows as-is; `reconcileCardWindows` sees `model_id`s in `seen` and (since all 4 declared windows are optional) synthesizes nothing extra.
  - Matrix 4: non-quota plan (`is_quota_plan: false, has_quota_allocation: false, overage_balance: 0`) → pure parser returns `[]` (zero plan rows, no overage). Wrapper rule: after combining Route A rows + legacy rows + micros fallback, if `combined.length === 0` return lone `windsurf-quota` `unavailable: true` placeholder (reason `'Windsurf plan has no active quota allocation or positive overage balance'`, matching `/quota allocation/`, or `'invalid Windsurf quota response'` when Route A payload was not an object record). When non-quota plan has positive overage (`12.5` or `7.5`), pure parser returns `[windsurf-overage]` and wrapper emits **ONLY that overage row** — no explanation row, no fake plan bars, per matrix 4's explicit pin.
  - Edge consistency: quota plan where expected daily is malformed (`windsurf-daily` unavailable) while weekly is hidden (`hide_weekly_quota: true`) and no positive overage exists → parser returns `[dailyUnavailable]` (`length === 1`), wrapper returns that single `windsurf-daily` unavailable row (NOT replaced by generic `windsurf-quota` placeholder, and `reconcileCardWindows` returns it unchanged). Explicitly asserted at BOTH pure-parser level (Step 1) and `scrapeWindsurf` level (Step 13). Only an EMPTY `combined` array produces the undeclared placeholder on a 2xx Route A response.
- **Overage micros helper and duplicate `windsurf-overage` avoidance (matrix 1, 5, 7):**
  - Exported extra pure helper `windsurfOverageFromMicros(payload: unknown, nowMs: number): RawBucket | undefined` (WP-02 allows an exact extra pure helper when declared in `Interfaces`): reads `planStatus.overageBalanceMicros` via `strictNumber`, requires `micros > 0`, computes `roundMoney(micros / 1_000_000)` using default 4 decimals (`'1829587876'` → `1829.587876` → `roundMoney` = **`1829.5879`**, asserted exactly with `=== 1829.5879` and `=== scraperBase.roundMoney(Number('1829587876') / 1_000_000)`). Returns the same `meteredBucket` shape as Route A overage (`window_label: 'On-demand credits'`, `notes: 'Rolls over; spent after included quota'`, `tier_type: 'metered'`, `backup_enabled: true`, `reset_in_seconds: 0`, NO `resets_at` or monthly reset) or `undefined` when non-positive/unparseable or rounded to `0`.
  - `parseWindsurfLegacyCredits` emits ONLY `windsurf-monthly-credits` (never `windsurf-overage`, never daily/weekly). In `scrapeWindsurf`, overage comes from `parseWindsurfQuotaUsage` first; `windsurfOverageFromMicros` is appended ONLY when Route A succeeded, `routeARoot` is a record lacking BOTH own/inherited keys `'overage_balance' in routeARoot === false` and `'overage_balance_cents' in routeARoot === false`, and `combined` has no `windsurf-overage`. Explicit Route A `overage_balance: 0` therefore suppresses Route B micros fallback (tested). `model_id` uniqueness of `windsurf-overage` is guaranteed structurally (`combined.some(...)` guard).
  - Route A `overage_balance` numeric (including `0`) takes precedence over `overage_balance_cents` (`strictNumber(0)` is `0`, so `overage_balance: 0` + `overage_balance_cents: 2500` emits NO overage row — tested). `overage_balance_cents: 2500` alone → `balance_usd === 25`. Positive balances pass through `roundMoney` and set `backup_enabled: true` (verified `usableBackup(enrichBucket(overage))` semantics: positive `balance_usd` + `backup_enabled: true` + non-plan `tier_type` metered passes `usableBackup`).
- **Route B `planInfo` / credit fields / `limit_label` pins (matrix 7):**
  - `windsurfRouteBParts` resolves `planInfo` as top-level `payload.planInfo` first (`asRecord(root.planInfo)` non-undefined wins), fallback `payload.planStatus.planInfo` (`asRecord(planStatus.planInfo)`). Top-level non-CREDITS `planInfo` therefore suppresses a nested CREDITS `planInfo` (tested `topLevelWins` → `[]`).
  - Credit locations pinned: `billingStrategy` and `monthlyPromptCredits` and optional `planName` read from resolved `planInfo`; `usedPromptCredits` and optional `planEnd` read from `planStatus`; `planEnd` fallback is `planStatus.planEnd ?? planInfo.planEnd` (RFC3339/ISO or epoch via `timestampMsFrom`).
  - `parseWindsurfLegacyCredits` requires `planInfo.billingStrategy === 'BILLING_STRATEGY_CREDITS'`, finite `monthlyPromptCredits > 0`, finite `usedPromptCredits >= 0`, and valid future `planEndMs > nowMs`; otherwise returns `[]` (never fabricates 0%, negative %, or a monthly reset). Emits one `windsurf-monthly-credits` row with `tier_type: 'periodic_fixed'`, `used_pct = roundPct((used / monthly) * 100)` (`250`/`1000` → `25`, NOT `0.25` or `2500`), `resets_at = new Date(planEndMs).toISOString()` (`'2026-10-01T00:00:00.000Z'`), `reset_in_seconds = 1468800` from `nowMs = 1789344000000`, `limit_window_hours` omitted (card window declares no fixed `hours` for legacy monthly credits). Missing/negative `availablePromptCredits` (`-1`) is ignored entirely.
  - **`limit_label` pin:** OMIT `limit_label` (`undefined`) on `windsurf-monthly-credits` and leave `notes` undefined on it. This avoids spec §4's known factor-100 raw-credit discrepancy (`/100` vs raw) and never renders `-1` from `availablePromptCredits` as a credit count or bar. Test asserts `row.capacity.limit_label === undefined` and `row.notes === undefined` alongside `used_pct === 25`.
- **`renewal` placement exact pin (one row maximum, never a reset timestamp masquerading as renewal):**
  - `parseWindsurfQuotaUsage(payload, nowMs, renewal?)` attaches `renewal` to ONLY the first emitted non-unavailable **plan** row (`findIndex(r => r.tier_type !== 'metered' && !r.unavailable)`), never to an unavailable row and never to `windsurf-overage` (overage row is appended AFTER the renewal loop). Direct parser test passes explicit `renewal` and asserts `rows[0].renewal` deep-equals it and all other rows have `renewal === undefined`; malformed daily + valid weekly case attaches it to `windsurf-weekly` (first non-unavailable plan row).
  - In `scrapeWindsurf` (Route A already succeeded):
    - When `parseWindsurfLegacyCredits` emits its monthly row (`legacyRows.length > 0`), that row already carries `renewal` `{ at: planEndIso, cycle: 'monthly', ...(planName ? { plan: planName } : {}), source: 'provider_api' }` (spec line 797). Wrapper passes `undefined` for Route A's `renewal` argument so **exactly 1 row total** has `renewal` — `windsurf-monthly-credits` — and daily/weekly rows have `renewal === undefined` and their own `resets_at`. Only legacy monthly row intentionally has `resets_at === renewal.at === planEnd`; that comes from `planEnd`, never from daily/weekly reset.
    - When `legacyRows.length === 0` (e.g. `BILLING_STRATEGY_QUOTA`) and Route B `planEnd` parses to `endMs > nowMs`, wrapper builds the same `{ at: ISO(planEnd), cycle: 'monthly', ...(safePlanName ? { plan: safePlanName } : {}), source: 'provider_api' }` (spec's pinned `planEnd` → `cycle: 'monthly'` mapping) and passes it to `parseWindsurfQuotaUsage`, which puts it on the first valid plan row while keeping that row's daily/weekly `resets_at` untouched (tested: `daily.renewal.at === '2026-10-01T00:00:00.000Z'`, `daily.capacity.resets_at === '2026-09-14T08:00:00.000Z'`, weekly `renewal` undefined). When `planEnd` is absent/past, no `renewal` is attached anywhere — daily/weekly `*_reset_at` are NEVER reused as `renewal.at`.
    - **Legacy `planName` secret sanitization pin (wrapper-level, pure signature unchanged):** pure `parseWindsurfLegacyCredits(payload, nowMs)` has no secret parameter per WP-02 contract and keeps its exact signature; inside `scrapeWindsurf` the wrapper immediately maps `legacyRows` and strips `renewal.plan` whenever `row.renewal?.plan?.includes(apiKey)` (preserving `at`, `cycle`, `source` via `{ ...row, renewal: safeRenewal }`), matching the QUOTA path's omission of `plan` rather than redaction text. `windsurfSafePlanName` omits `plan` if `planName` is blank or contains `apiKey` on the non-legacy `windsurfPlanEndRenewal` path. Tested in Step 13 with fake key inside `planName` for BOTH `BILLING_STRATEGY_QUOTA` and `BILLING_STRATEGY_CREDITS` (asserts `renewal.plan === undefined`, legacy `used_pct === 25`, `renewal.at` still `planEnd`, exactly 1 `renewal` row, and `!JSON.stringify(result).includes(fakeKey)`).
- **Route B combination sequence and no masking of Route A 401/403 (spec lines 748–751, 804):**
  1. Validate env (`WINDSURF_API_KEY`, `DEVIN_ORG_ID`) with zero fetches on missing values.
  2. Fetch Route A (with at most one 404 alternate). If Route A ultimately fails for ANY reason — including 401/403/429/302/timeout/invalid JSON — immediately return lone `windsurf-quota` placeholder and DO NOT fetch Route B at all. Thus Route A 401 test records `mock.calls.length === 1` (neither alternate path nor `server.codeium.com` touched), even when a stubbed Route B would have returned rich legacy credits. 401/403 reason is exact spec string `'run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)'` (tells user to re-run `devin auth login` and update `.env`); 429 reason includes `'429'` and `retryAfterSeconds` when present (`'… — retry after 45s'`); 3xx reason includes status and `'redirect'`.
  3. Only after Route A 2xx succeeds, fetch Route B once (`httpJsonMeta` default; no retries on 401/429). Route B call is wrapped in its own `try/catch {}` (empty catch, no logging) → on Route B failure `routeBPayload = undefined` and valid Route A daily/weekly/overage rows still return unchanged with no `renewal` (tested with Route B 500).
  4. Combine `[...routeARows, ...legacyRows]`, apply micros overage fallback rule if eligible, and map empty `combined` to lone `windsurf-quota` placeholder. Never attach `renewal` from daily/weekly resets. Tests also verify Route B `dailyQuotaRemainingPercent: 99`/`weeklyQuotaRemainingPercent: 33` produce ZERO extra plan rows and do not alter Route A `used_pct` `2`/`1`.
- **`httpJsonMeta` transport safety verified against source:** `base.ts:160` spreads `{ redirect: 'manual', ...init, signal: ctrl.signal }`, so explicit `redirect: 'manual'` in `init` and internal default agree; `AbortController` timer uses the passed `timeoutMs` (`HTTP_TIMEOUT_MS` default `15_000` unless `SCRAPE_HTTP_TIMEOUT_MS` overrides — test asserts `init.redirect === 'manual'`, `timeoutMs === scraperBase.HTTP_TIMEOUT_MS`, and `HTTP_TIMEOUT_MS` within `10_000..15_000` on default env). Tests using default transport stub `globalThis.fetch` and restore in `finally` verify real `httpJsonMeta` behavior for `302` (1 fetch, no Location follow, `/302|redirect/` reason), `429` (`Retry-After: 30` → reason includes `429` and `30`, 1 fetch), and invalid JSON 200 body containing the API key (1 fetch, non-echoing generic reason, key absent from serialized output). No `console.log`/`console.error` calls exist in `windsurf.ts`.
- **Single-account and no-cache pins:** `scrapeWindsurf` uses `env.WINDSURF_API_KEY` + `env.DEVIN_ORG_ID` directly (no `keyedAccounts` loop — spec §4 lines 674–675 explicitly conditions multi-account on per-account org pairing that WP-02 env vars do not express). `account` is omitted on all rows. No response or token cache is implemented (runbook constraint 12 names mandatory TTLs only for Ollama and Cursor; skipping cache avoids serving stale quota after credential revocation and keeps test call counts deterministic). `ProviderScraper` is `() => Promise<RawBucket[]>` (`base.ts:18`); `scrapeWindsurf(deps?: WindsurfScraperDeps)` has only an optional parameter so it is assignable to `ProviderScraper` and `SCRAPERS['windsurf']` (`Record<string, ProviderScraper>`) without casts — verified by `tsc` and `SCRAPERS['windsurf'] === windsurfMod.scrapeWindsurf` identity test.
- **Card identity pins (`company`, `url`, `website`, notes, `shown`):**
  - `company` stays `"Codeium"` (WP-02 allows keeping it; existing card metadata and brand palette stay consistent, avoiding unnecessary identity churn).
  - `url` pinned to `"https://app.devin.ai/"` (console URL per AGENTS two-URL rule). Rationale: current quotas are Devin Desktop quotas served by `app.devin.ai/api/...`, and spec §4 Credentials (line 673) tells users to find their org slug/id in the `app.devin.ai` browser URL — so the console chip should open that console. `https://windsurf.com/profile` is not live-verified for new Devin quotas in this offline planning pass, and bare `https://windsurf.com/` is a product landing page rather than the quota console. `website` stays `"https://codeium.com"` and `palette` stays `"fuchsia"`, aliases unchanged, `"shown": false` preserved. Offline plan note flags visual quota-page confirmation to the post-review live checkpoint without blocking implementation.
  - `notes` replaced with `"Devin daily + weekly quotas (Route A), legacy monthly prompt credits (Route B), and rolling on-demand overage USD."` — removes both stale claims ("Credit-based plans; no public usage API."). `windows` declares the exact 4 WP-02 windows, all `"optional": true`; `hours` is `24` for `windsurf-daily`, `168` for `windsurf-weekly`, and omitted on `windsurf-monthly-credits` and `windsurf-overage` per the WP-02 declared-window table (verified against `CardWindowSchema` `hours: z.number().positive().max(24 * 400).optional()` and `WINDOW_KINDS` containing `'daily'`, `'weekly'`, `'monthly'`, `'metered'`).
- **Shared test bindings (verified against `test/unit.test.ts`, 2436 lines after WP-01 Task 5):**
  - ALREADY imported at top level or Task 5's appended block and **reused, never re-imported**: `test` (line 12), `assert` (line 13), `enrichBucket` (line 19), `accountHasHeadroom` (line 31), `nextPickEligible` (line 33), `usableBackup` (line 29), `scraperBase` (line 1334, `import * as scraperBase from '../src/scraper/providers/base.js'`), `CardSpecSchema` (line 1651), `reconcileCardWindows` (line 1652), `finalizeBuckets` and `SCRAPERS` (line 1653), type `LoadedCard` (line 1654), type `QuotaRenewal` (line 1655), type `Provider` (line 74). `HttpError`, `HTTP_TIMEOUT_MS`, `roundMoney`, `httpJsonMeta` are accessed via `scraperBase.HttpError`, `scraperBase.HTTP_TIMEOUT_MS`, etc., or inside module imports.
  - New import bindings added by this plan (both verified ABSENT from `test/unit.test.ts` by repo-wide grep, along with every `windsurf` reference — count of existing `windsurf` matches in `test/unit.test.ts` is **0**): `import * as windsurfMod from '../src/scraper/providers/windsurf.js';` (in Step 1 block) and `import * as windsurfFs from 'node:fs';` (in Step 13 block). No re-import of `CardSpecSchema`, `finalizeBuckets`, `reconcileCardWindows`, `SCRAPERS`, `LoadedCard`, or `QuotaRenewal`.
  - Unique helper names introduced: `windsurfNowMs`, `windsurfProPayload`, `windsurfKindSpec` (const), `windsurfOrgPath` (only as `windsurfMod.windsurfOrgPath` property access, never a local binding), `windsurfLegacyRouteB`, `WindsurfCallRecord` (interface), `windsurfTestCard`, `windsurfMakeFetch`, `windsurfRouteBEndpoint` (const). `windsurfTestCard()` loads `config/cards/windsurf.json` directly with `windsurfFs.readFileSync` + `CardSpecSchema.parse` and `{ source: 'shipped', source_path: 'config/cards/windsurf.json' }` so `data/cards` overrides can never shadow it and `registry.ts`'s `.env` side effect is avoided for card loading. Verified `data/cards/` currently contains ONLY `github-copilot.json` and `openrouter.json` — NO `windsurf.json` override exists.
  - `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]` (`src/scraper/cards.ts:75-94`) returns `delivered` unchanged when an unavailable bucket's `model_id` is undeclared (`windsurf-quota`), and skips missing `optional: true` windows (Max `hide_daily_quota` row omitted → 1 weekly row, nothing synthesized). All 15 `test('windsurf: ...')` tests were executed and passed on the real pipeline in an isolated external copy.
- **`docs/setup.md` line-number correction:** prompt/runbook notes cite pre-existing `sk-ant-sid` lines `41` and `67`, which was their position BEFORE Task 5 inserted the `cursor` table row. Verified by read-only `grep -n "sk-ant-sid" docs/setup.md` on current branch: those exact two example lines now sit at **lines 42 and 68** (`CLAUDE_SESSION_KEY=sk-ant-sid01-...` and `CLAUDE_SESSION_KEY=sk-ant-sid…`). Never edit either line; the `git diff HEAD -U0 ... | grep '^+'` scan filters them out automatically regardless of line number.
- **Live verification (controller-only after task review is clean; never run by unit tests):** run ledger §7's generic direct-call snippet with `WP_MODULE="./src/scraper/providers/windsurf.ts"`, `WP_FN="scrapeWindsurf"`, `WP_SECRET_VARS="WINDSURF_API_KEY"` — it imports `./src/env.js`, calls `scrapeWindsurf()` directly (writes zero files, never touches `data/state.json`), and runs the serialized-output secret-leak guard on `WINDSURF_API_KEY`. If `WINDSURF_API_KEY` or `DEVIN_ORG_ID` is unset in controller env (check `Boolean(process.env.X)` without printing values), run the no-credential check in a child process with those vars unset and record `NO CREDENTIAL — unavailable path verified` in `.superpowers/sdd/progress.md`; missing credentials never block closing the task and never justify setting `shown: true`. Never paste account emails or raw notes into the ledger.
- **`AGENTS.md` and `docs/setup.md` anchors (verified in current working tree):**
  - `AGENTS.md` currently has **NO** Windsurf bullet (controller grep confirmed). The GitHub Copilot bullet ends at line 126 and the Cursor bullet runs lines 127–153; insert the NEW Windsurf provider-quirk bullet immediately after the Cursor bullet's last line `  inference endpoints, or leak key/JWT/cookie into reasons or notes.` and before the FULL line `- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff` (line 154 — full line included in both anchor and replacement blocks so line-oriented edits never truncate the Claude bullet). Leave the Cursor and GitHub Copilot bullets intact. (Global Constraint 17's parenthetical "Windsurf credit-only note" is satisfied by replacing `config/cards/windsurf.json` credit-only `notes` and adding this `AGENTS.md` rule; there is no pre-existing Windsurf `AGENTS.md` line to edit.)
  - `.env.example` inserts blank `WINDSURF_API_KEY=` and `DEVIN_ORG_ID=` with comments right after `CURSOR_TEAM_ID=` and before `# --- Qwen (Alibaba ModelStudio Token Plan) ...` (lines 90–92).
  - `docs/setup.md` adds one `windsurf` row after the `cursor` row and before the `qwen` row in the section 1 table, and adds `### Windsurf / Devin Desktop — CLI token and org id` after the Cursor subsection's last line `Missing credentials or failed requests render UNAVAILABLE with a non-secret reason.` and before `## Running under WSL2 (or plain Linux)` (lines 331–333). Never modify the pre-existing `sk-ant-sid` examples at `docs/setup.md:42` and `docs/setup.md:68`.
- **Files intentionally NOT touched:** `docs/cards.md` (runbook §5.1 assigns table/count updates to WP-04/WP-06 only), `package.json` and `package-lock.json` version (Global Constraint 17), `README.md` and README Version history (Windsurf remains a hidden `shown: false` template so README hidden-template text stays truthful), `docs/scraper-plan.md` (spec is input; discrepancies reconciled here without editing spec), `src/types/quota.ts` (uses existing `QuotaRenewal` and `RawBucket`), `src/ui/**` and `dist-ui/` (no UI changes, so `ui:build` not needed), `data/` (including `data/state.json` and `data/cards/`) and `.env` (never read, printed, or edited). Card `shown: false` stays false even though `SCRAPERS` gains `'windsurf'`.

## File Structure

- Create `src/scraper/providers/windsurf.ts` — pure Route A/Route B mappers, pure org path normalizer, micros overage helper, `scrapeWindsurf` transport wrapper over `httpJsonMeta` with 404-only org fallback and fixed non-secret error templates.
- Modify `src/scraper/collect.ts` — import `scrapeWindsurf` and add `'windsurf': scrapeWindsurf` to `SCRAPERS`.
- Modify `config/cards/windsurf.json` — set `url` to `https://app.devin.ai/`, declare the 4 `optional: true` windows, replace stale credit-only `notes`; keep `id`, `label`, `company`, `website`, `palette`, `order`, `aliases`, `shown: false`, `usage`.
- Modify `test/unit.test.ts` — append `windsurfMod`/`windsurfFs` imports, `windsurf*` helpers, and 15 `test('windsurf: ...')` tests (all selected by `--test-name-pattern="^windsurf"`).
- Modify `.env.example` — blank `WINDSURF_API_KEY=` and `DEVIN_ORG_ID=` with manual `devin auth login` copy instructions.
- Modify `docs/setup.md` — `windsurf` credential-table row + `### Windsurf / Devin Desktop — CLI token and org id` subsection after Cursor.
- Modify `AGENTS.md` — add Windsurf provider-quirk bullet after the Cursor bullet.

---

### Task 7: Windsurf scraper, card windows, registration, and credential docs

**Files:**
- Create: `src/scraper/providers/windsurf.ts`
- Modify: `src/scraper/collect.ts` (import block line 23 and `SCRAPERS` map lines 44–45)
- Modify: `config/cards/windsurf.json` (full replacement of 18-line template)
- Modify: `test/unit.test.ts` (append after line 2436, end of file)
- Modify: `.env.example` (after `CURSOR_TEAM_ID=` line 90, before Qwen block line 92)
- Modify: `docs/setup.md` (credential table row after line 26; subsection after line 331 before line 333)
- Modify: `AGENTS.md` (new bullet after Cursor bullet ending line 153, before Claude 429 bullet line 154)

**Interfaces:**
- Consumes (existing signatures verified against current source — reuse, do not edit):
  - `httpJsonMeta<T>(url: string, init: RequestInit = {}, timeoutMs: number = HTTP_TIMEOUT_MS): Promise<HttpJsonResult<T>>` where `HttpJsonResult<T>` is `{ data: T; status: number; headers: Headers }`; `HTTP_TIMEOUT_MS: number` (`base.ts:85,130-181`).
  - `HttpError` class: `constructor(readonly status: number, readonly url: string, readonly body: string, readonly retryAfterSeconds?: number)` — read `.status` and `.retryAfterSeconds` only; never interpolate `.message` or `.body` (`base.ts:87-97`).
  - `strictNumber(raw: unknown): number | undefined`, `timestampMsFrom(raw: unknown): number | undefined`, `roundPct(n: number): number` (clamps 0–100 and rounds to 0.1), `roundMoney(n: number, digits = 4): number` (`base.ts:31,184,192,214`).
  - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:419-455`).
  - `meteredBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_usd?: number; balance_credits?: number; spend_usd?: number; spend_period_label?: string; backup_enabled?: boolean; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:375-412`).
  - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345`).
  - Types: `RawBucket` and `ProviderScraper = () => Promise<RawBucket[]>` from `base.ts`; `QuotaRenewal` (`{ at: string; cycle?: string; auto_renew?: boolean; plan?: string; source?: 'provider_api' | 'derived'; note?: string }`) from `src/types/quota.ts`.
  - Test-only pipeline functions: `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]` (`src/scraper/cards.ts:75`), `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined): NormalizedQuotaBucket[]` (`src/scraper/collect.ts:83`), `accountHasHeadroom(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): boolean` and `nextPickEligible(specFor: (provider: Provider) => BucketSpec | undefined, buckets: NormalizedQuotaBucket[]): (b: NormalizedQuotaBucket) => boolean` (`src/lib/availability.ts:55,141`).
- Produces (exported from `src/scraper/providers/windsurf.ts` and `'windsurf'` key in `SCRAPERS`):
  - `parseWindsurfQuotaUsage(payload: unknown, nowMs: number, renewal?: QuotaRenewal): RawBucket[]` — pure Route A mapper: plan rows (`windsurf-daily` 24h, `windsurf-weekly` 168h) + positive `windsurf-overage` metered row; non-quota plan returns positive overage row or `[]`; expected malformed/past-reset window emits declared `unavailableBucket`; optional `renewal` goes on first non-unavailable plan row only.
  - `parseWindsurfLegacyCredits(payload: unknown, nowMs: number): RawBucket[]` — pure Route B mapper for `BILLING_STRATEGY_CREDITS` monthly `windsurf-monthly-credits` row only (with `renewal` on that one row and `resets_at` from `planEnd`); returns `[]` for non-CREDITS strategy or invalid/missing credits/future `planEnd`; never daily/weekly and never overage rows.
  - `windsurfOrgPath(orgInput: string): WindsurfOrgPath` with `export interface WindsurfOrgPath { pathSegment: string; orgHeaderId?: string; altPathSegment?: string }`.
  - `windsurfOverageFromMicros(payload: unknown, nowMs: number): RawBucket | undefined` — pure Route B micros overage row helper (`roundMoney(micros / 1_000_000)`, positive only), used by wrapper fallback and matrix 7 assertions.
  - `scrapeWindsurf(deps?: WindsurfScraperDeps): Promise<RawBucket[]>` with `export interface WindsurfScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number }` — zero-arg `() => Promise<RawBucket[]>` compatible with `ProviderScraper`, registered as `SCRAPERS['windsurf']`.

**Brief-contained binding rules for Task 7 (summary of Global Constraints for brief-only readers — full verbatim 17 rules are in the plan's Global Constraints and passed separately to reviewers):**
- Allowed URLs ONLY: Route A `GET https://app.devin.ai/api/<orgSegment>/billing/quota/usage` (host always `https://app.devin.ai`); Route B `POST https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus` (host `https://server.codeium.com`, https only). Never call any other host, legacy protobuf `_backend` routes, or inference/write endpoints.
- Route A headers: `Authorization: Bearer <key>`, `Accept: application/json`, plus `x-cog-org-id` ONLY when `orgHeaderId` defined. Route B headers: exactly `Content-Type: application/json`, `Connect-Protocol-Version: 1`, `Accept: application/json` (NO `Authorization`); token ONLY in body `metadata.apiKey`. Every call passes `redirect: 'manual'` in `init` and `HTTP_TIMEOUT_MS` as 3rd arg to `httpJsonMeta`/injected `fetchJson`. Never retry/sleep on 401/403/429.
- Env: only trimmed `deps.env.WINDSURF_API_KEY` and `env.DEVIN_ORG_ID` (no `keyedAccounts`, no credential files/localStorage/SQLite reads, stamp `provider: 'windsurf'` and omit `account`). Missing key or org makes ZERO fetches and returns lone undeclared `windsurf-quota` `unavailableBucket`.
- Route A `daily_percentage`/`weekly_percentage` are USED % (never `100 - x`, never ×100). Route B remaining percents never emit daily/weekly rows. Omit optional row ONLY on `hide_daily_quota`/`hide_weekly_quota` true or non-quota/no-allocation plan — never on parse error. Total failure or empty non-quota result returns lone `windsurf-quota` placeholder. Never call `enrichBucket`/`gateBlockedPlanWindows`/`finalizeBuckets` in `windsurf.ts`.
- Secret redaction: never interpolate `err.message`/`err.body`/`String(err)` or log errors in `windsurf.ts`; use only fixed templates from `HttpError.status` and numeric `retryAfterSeconds` (non-`HttpError` → fixed timeout/generic message). Pure parsers use explicit `nowMs`, never `Date.now()` or `resetSecondsFrom`.
- `renewal.plan` secret rule (both strategies): `windsurfSafePlanName` omits `plan` when `planName` contains `apiKey` on the QUOTA/non-legacy path; for legacy `BILLING_STRATEGY_CREDITS` the wrapper strips `renewal.plan` from `parseWindsurfLegacyCredits` rows whenever it contains `apiKey` (pure `parseWindsurfLegacyCredits` signature unchanged).
- Route B 1 MiB body-read residual: `httpJsonMeta` buffers `res.text()` without a streaming 1 MiB byte cap; risk is bounded by hardcoded `https://server.codeium.com` TLS host (~167 KB model metadata) and fixed reasons that never echo `HttpError.body` — reuse `httpJsonMeta` per Global Constraint 4 and do NOT fork a second HTTP client.
- Test imports: `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `LoadedCard`, `QuotaRenewal`, `scraperBase`, `test`, `assert`, `accountHasHeadroom`, `nextPickEligible` already exist in `test/unit.test.ts` — do NOT re-import them. Only new test imports are `windsurfMod` (Step 1) and `windsurfFs` (Step 13). No new test file is created. Keep `config/cards/windsurf.json` `"shown": false` with unchanged palette/company/website/aliases.

- [ ] **Step 1: Write the failing Route A pure parser tests**

Append the following block verbatim to the END of `test/unit.test.ts` (after line 2436). It imports only fresh `windsurfMod` and reuses existing `test`, `assert`, `finalizeBuckets`, `accountHasHeadroom`, `nextPickEligible`, `QuotaRenewal`, and `scraperBase`-free assertions.

```typescript
// -----------------------------------------------------------------------------
// WP-02 Windsurf: pure parsers, org paths, transport hygiene, card registration
// -----------------------------------------------------------------------------
import * as windsurfMod from '../src/scraper/providers/windsurf.js';

function windsurfNowMs(): number {
  return Date.parse('2026-09-14T00:00:00.000Z');
}

function windsurfProPayload(): Record<string, unknown> {
  return {
    daily_percentage: 2,
    weekly_percentage: 1,
    daily_reset_at: '2026-09-14T00:00:00-08:00',
    weekly_reset_at: '2026-09-20T00:00:00-08:00',
    hide_daily_quota: false,
    has_quota_allocation: true,
    is_quota_plan: true,
    overage_balance: 10,
  };
}

const windsurfKindSpec = {
  windows: [
    { id: 'windsurf-daily', label: 'Daily', kind: 'daily', hours: 24 },
    { id: 'windsurf-weekly', label: 'Weekly', kind: 'weekly', hours: 168 },
    { id: 'windsurf-monthly-credits', label: 'Monthly credits', kind: 'monthly' },
    { id: 'windsurf-overage', label: 'On-demand credits', kind: 'metered' },
  ],
};

test('windsurf: Pro Route A maps used percentages, offset resets, overage, and stacked headroom', () => {
  const nowMs = windsurfNowMs();
  const renewal: QuotaRenewal = {
    at: '2026-10-01T00:00:00.000Z',
    cycle: 'monthly',
    source: 'provider_api',
  };
  const rows = windsurfMod.parseWindsurfQuotaUsage(windsurfProPayload(), nowMs, renewal);
  assert.equal(rows.length, 3);
  assert.deepEqual(rows.map((r) => r.model_id), [
    'windsurf-daily',
    'windsurf-weekly',
    'windsurf-overage',
  ]);

  const daily = rows[0];
  const weekly = rows[1];
  const overage = rows[2];
  assert.equal(daily.provider, 'windsurf');
  assert.equal(daily.account, undefined);
  assert.equal(daily.tier_type, 'periodic_fixed');
  assert.equal(daily.capacity.used_pct, 2);
  assert.notEqual(daily.capacity.used_pct, 98);
  assert.equal(daily.capacity.limit_window_hours, 24);
  assert.equal(daily.capacity.resets_at, '2026-09-14T08:00:00.000Z');
  assert.equal(daily.capacity.reset_in_seconds, 28800);
  assert.equal(daily.unavailable, undefined);

  assert.equal(weekly.tier_type, 'periodic_fixed');
  assert.equal(weekly.capacity.used_pct, 1);
  assert.notEqual(weekly.capacity.used_pct, 99);
  assert.equal(weekly.capacity.limit_window_hours, 168);
  assert.equal(weekly.capacity.resets_at, '2026-09-20T08:00:00.000Z');
  assert.equal(weekly.capacity.reset_in_seconds, 547200);

  assert.equal(overage.tier_type, 'metered');
  assert.equal(overage.window_label, 'On-demand credits');
  assert.equal(overage.capacity.balance_usd, 10);
  assert.equal(overage.capacity.backup_enabled, true);
  assert.equal(overage.capacity.reset_in_seconds, 0);
  assert.equal(overage.capacity.resets_at, undefined);
  assert.equal(overage.notes, 'Rolls over; spent after included quota');

  assert.deepEqual(daily.renewal, renewal);
  assert.equal(weekly.renewal, undefined);
  assert.equal(overage.renewal, undefined);
  assert.equal(rows.filter((r) => r.renewal !== undefined).length, 1);

  const enriched = finalizeBuckets(rows, () => undefined);
  assert.equal(accountHasHeadroom(windsurfKindSpec, enriched), true);
  const eligible = nextPickEligible(() => windsurfKindSpec, enriched);
  assert.equal(eligible(enriched.find((b) => b.model_id === 'windsurf-daily')!), true);
  assert.equal(eligible(enriched.find((b) => b.model_id === 'windsurf-weekly')!), true);

  const noRenewal = windsurfMod.parseWindsurfQuotaUsage(windsurfProPayload(), nowMs);
  assert.ok(noRenewal.every((r) => r.renewal === undefined));
});

test('windsurf: distinct daily and weekly kinds stack and gate exhausted account to 999', () => {
  const fixture = { ...windsurfProPayload(), daily_percentage: 95 };
  const rows = windsurfMod.parseWindsurfQuotaUsage(fixture, windsurfNowMs());
  const specFor = () => windsurfKindSpec;
  const gated = finalizeBuckets(rows, specFor);
  assert.equal(accountHasHeadroom(windsurfKindSpec, gated), false);
  const daily = gated.find((b) => b.model_id === 'windsurf-daily')!;
  const weekly = gated.find((b) => b.model_id === 'windsurf-weekly')!;
  const overage = gated.find((b) => b.model_id === 'windsurf-overage')!;
  assert.equal(daily.routing_priority, 999);
  assert.equal(daily.waste_risk, 'NONE');
  assert.equal(weekly.routing_priority, 999);
  assert.equal(weekly.waste_risk, 'NONE');
  const eligible = nextPickEligible(specFor, gated);
  assert.equal(eligible(daily), false);
  assert.equal(eligible(weekly), false);
  assert.equal(eligible(overage), true);
  assert.equal(overage.routing_priority, 99);
});

test('windsurf: Max hide_daily_quota and hide_weekly_quota omit optional windows', () => {
  const nowMs = windsurfNowMs();
  const maxRows = windsurfMod.parseWindsurfQuotaUsage(
    {
      ...windsurfProPayload(),
      hide_daily_quota: true,
      overage_balance: undefined,
    },
    nowMs,
  );
  assert.deepEqual(maxRows.map((r) => r.model_id), ['windsurf-weekly']);
  assert.equal(maxRows.filter((r) => r.model_id === 'windsurf-daily').length, 0);

  const weeklyHidden = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), hide_weekly_quota: true, overage_balance: undefined },
    nowMs,
  );
  assert.deepEqual(weeklyHidden.map((r) => r.model_id), ['windsurf-daily']);
});

test('windsurf: malformed or past-reset expected windows emit declared unavailable rows plus valid weekly', () => {
  const nowMs = windsurfNowMs();
  const renewal: QuotaRenewal = {
    at: '2026-10-01T00:00:00.000Z',
    cycle: 'monthly',
    source: 'provider_api',
  };
  const rows = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_percentage: 'nope' },
    nowMs,
    renewal,
  );
  assert.equal(rows.length, 3);
  assert.equal(rows[0].model_id, 'windsurf-daily');
  assert.equal(rows[0].unavailable, true);
  assert.equal(typeof rows[0].unavailable_reason, 'string');
  assert.ok(rows[0].unavailable_reason!.length > 0);
  assert.equal(rows[0].renewal, undefined);
  assert.equal(rows[1].model_id, 'windsurf-weekly');
  assert.equal(rows[1].unavailable, undefined);
  assert.equal(rows[1].capacity.used_pct, 1);
  assert.deepEqual(rows[1].renewal, renewal);

  const weeklyHiddenMalformed = windsurfMod.parseWindsurfQuotaUsage(
    {
      ...windsurfProPayload(),
      hide_weekly_quota: true,
      daily_percentage: 'nope',
      overage_balance: 0,
    },
    nowMs,
  );
  assert.equal(weeklyHiddenMalformed.length, 1);
  assert.equal(weeklyHiddenMalformed[0].model_id, 'windsurf-daily');
  assert.equal(weeklyHiddenMalformed[0].unavailable, true);

  for (const badReset of [
    '2026-09-13T23:00:00Z',
    '2026-09-14T00:00:00',
    'not-a-date',
    undefined,
  ]) {
    const bad = windsurfMod.parseWindsurfQuotaUsage(
      { ...windsurfProPayload(), daily_reset_at: badReset, overage_balance: undefined },
      nowMs,
    );
    assert.equal(bad.length, 2);
    assert.equal(bad[0].model_id, 'windsurf-daily');
    assert.equal(bad[0].unavailable, true);
    assert.equal(bad[1].model_id, 'windsurf-weekly');
    assert.equal(bad[1].unavailable, undefined);
  }

  for (const badPct of [-5, 101, '', 'NaN', undefined]) {
    const bad = windsurfMod.parseWindsurfQuotaUsage(
      { ...windsurfProPayload(), daily_percentage: badPct, overage_balance: undefined },
      nowMs,
    );
    assert.equal(bad[0].model_id, 'windsurf-daily');
    assert.equal(bad[0].unavailable, true);
  }

  const tinyOvershoot = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_percentage: 100.00001, overage_balance: undefined },
    nowMs,
  );
  assert.equal(tinyOvershoot[0].unavailable, undefined);
  assert.equal(tinyOvershoot[0].capacity.used_pct, 100);

  const epochSecRows = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_reset_at: (nowMs + 3_600_000) / 1000 },
    nowMs,
  );
  assert.equal(epochSecRows[0].capacity.reset_in_seconds, 3600);
  assert.equal(epochSecRows[0].capacity.resets_at, new Date(nowMs + 3_600_000).toISOString());
});

test('windsurf: non-quota plan and overage dollars/cents precedence rules', () => {
  const nowMs = windsurfNowMs();
  assert.deepEqual(
    windsurfMod.parseWindsurfQuotaUsage(
      {
        ...windsurfProPayload(),
        is_quota_plan: false,
        has_quota_allocation: false,
        overage_balance: 0,
      },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(windsurfMod.parseWindsurfQuotaUsage(null, nowMs), []);

  const nonQuotaOverage = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), is_quota_plan: false, overage_balance: 12.5 },
    nowMs,
  );
  assert.equal(nonQuotaOverage.length, 1);
  assert.equal(nonQuotaOverage[0].model_id, 'windsurf-overage');
  assert.equal(nonQuotaOverage[0].capacity.balance_usd, 12.5);

  const centsFallback = windsurfMod.parseWindsurfQuotaUsage(
    (() => {
      const p = windsurfProPayload();
      delete p.overage_balance;
      return { ...p, overage_balance_cents: 2500 };
    })(),
    nowMs,
  );
  assert.equal(centsFallback.length, 3);
  const centsOverage = centsFallback.find((r) => r.model_id === 'windsurf-overage')!;
  assert.equal(centsOverage.capacity.balance_usd, 25);
  assert.equal(centsOverage.capacity.backup_enabled, true);
  assert.equal(centsOverage.capacity.resets_at, undefined);

  const zeroOverride = windsurfProPayload();
  zeroOverride.overage_balance = 0;
  zeroOverride.overage_balance_cents = 2500;
  const zeroRows = windsurfMod.parseWindsurfQuotaUsage(zeroOverride, nowMs);
  assert.equal(zeroRows.filter((r) => r.model_id === 'windsurf-overage').length, 0);
  assert.equal(zeroRows.length, 2);
});
```

- [ ] **Step 2: Run tests to verify RED (brand-new module load failure)**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf" test/unit.test.ts
```
Expected: exit code 1. Because `src/scraper/providers/windsurf.ts` is a brand-new module that does not exist yet, `import * as windsurfMod from '../src/scraper/providers/windsurf.js'` fails at module load with `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '.../src/scraper/providers/windsurf.js' imported from .../test/unit.test.ts` (`code: 'ERR_MODULE_NOT_FOUND'`). This module-load `ERR_MODULE_NOT_FOUND` is a valid RED **only here in Step 2 for the brand-new module Step 1 test**; every later step's RED fails inside individual test bodies.

- [ ] **Step 3: Create `src/scraper/providers/windsurf.ts` with Route A pure parser**

Create the brand-new file `src/scraper/providers/windsurf.ts` with this complete content (it includes the shared base imports/constants/helpers and `parseWindsurfQuotaUsage` used by all four later chunks):

```typescript
// =============================================================================
// Windsurf / Devin Desktop — quota scraper (Route A daily/weekly + overage)
// =============================================================================
// Route A (app.devin.ai JSON) is the sole daily/weekly source in MVP: its
// daily_percentage/weekly_percentage fields are already USED percent (never
// 100 - x). Route B (server.codeium.com Connect JSON) supplies planEnd renewal,
// legacy BILLING_STRATEGY_CREDITS monthly credits, and a micros overage fallback
// only when Route A omits both overage fields. Pure mappers never call Date.now()
// for reset math — callers pass nowMs. Secrets are never written to reasons/notes.
// =============================================================================

import type { QuotaRenewal } from '../../types/quota.js';
import {
  HTTP_TIMEOUT_MS,
  HttpError,
  httpJsonMeta,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

const ROUTE_A_HOST = 'https://app.devin.ai';
const ROUTE_B_URL =
  'https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus';
const WINDOW_RESET_TZ_PATTERN = /([zZ]|[+-]\d{2}:?\d{2})$/;
const MAX_PCT_OVERSHOOT = 100.0001;

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function windsurfResetMs(raw: unknown, nowMs: number): number | undefined {
  if (
    typeof raw === 'string' &&
    strictNumber(raw) === undefined &&
    !WINDOW_RESET_TZ_PATTERN.test(raw.trim())
  ) {
    return undefined;
  }
  const ms = timestampMsFrom(raw);
  return ms !== undefined && ms > nowMs ? ms : undefined;
}

function windsurfUsedPct(raw: unknown): number | undefined {
  const n = strictNumber(raw);
  if (n === undefined || n < 0 || n > MAX_PCT_OVERSHOOT) return undefined;
  return roundPct(Math.min(100, n));
}

function windsurfOverageUsdFromRouteA(root: Record<string, unknown>): number | undefined {
  const dollars = strictNumber(root.overage_balance);
  const cents = dollars === undefined ? strictNumber(root.overage_balance_cents) : undefined;
  const balance =
    dollars !== undefined ? dollars : cents !== undefined ? cents / 100 : undefined;
  if (balance === undefined || balance <= 0) return undefined;
  const rounded = roundMoney(balance);
  return rounded > 0 ? rounded : undefined;
}

function windsurfMeteredOverageRow(balanceUsd: number, nowMs: number): RawBucket {
  return meteredBucket({
    provider: 'windsurf',
    model_id: 'windsurf-overage',
    display_name: 'Windsurf · On-demand credits',
    window_label: 'On-demand credits',
    balance_usd: balanceUsd,
    backup_enabled: balanceUsd > 0,
    last_updated: new Date(nowMs).toISOString(),
    notes: 'Rolls over; spent after included quota',
  });
}

function windsurfWindowUnavailable(
  modelId: string,
  windowLabel: string,
  reason: string,
): RawBucket {
  return unavailableBucket({
    model_id: modelId,
    provider: 'windsurf',
    display_name: `Windsurf · ${windowLabel}`,
    window_label: windowLabel,
    tier_type: 'periodic_fixed',
    reason,
  });
}

function windsurfQuotaPlaceholder(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'windsurf-quota',
      provider: 'windsurf',
      display_name: 'Windsurf',
      window_label: 'Windsurf quota',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

export function parseWindsurfQuotaUsage(
  payload: unknown,
  nowMs: number,
  renewal?: QuotaRenewal,
): RawBucket[] {
  const root = asRecord(payload);
  if (!root) return [];
  const rows: RawBucket[] = [];
  const isQuotaPlan = root.is_quota_plan === true && root.has_quota_allocation !== false;

  if (isQuotaPlan) {
    const windows = [
      {
        modelId: 'windsurf-daily',
        label: 'Daily',
        hours: 24,
        hidden: root.hide_daily_quota === true,
        pct: windsurfUsedPct(root.daily_percentage),
        endMs: windsurfResetMs(root.daily_reset_at, nowMs),
      },
      {
        modelId: 'windsurf-weekly',
        label: 'Weekly',
        hours: 168,
        hidden: root.hide_weekly_quota === true,
        pct: windsurfUsedPct(root.weekly_percentage),
        endMs: windsurfResetMs(root.weekly_reset_at, nowMs),
      },
    ];
    for (const w of windows) {
      if (w.hidden) continue;
      if (w.pct === undefined) {
        rows.push(
          windsurfWindowUnavailable(
            w.modelId,
            w.label,
            `Windsurf ${w.label.toLowerCase()} percentage missing or invalid`,
          ),
        );
      } else if (w.endMs === undefined) {
        rows.push(
          windsurfWindowUnavailable(
            w.modelId,
            w.label,
            `Windsurf ${w.label.toLowerCase()} reset timestamp missing, invalid, or in the past`,
          ),
        );
      } else {
        rows.push(
          planWindowBucket({
            provider: 'windsurf',
            model_id: w.modelId,
            display_name: `Windsurf · ${w.label}`,
            window_label: w.label,
            tier_type: 'periodic_fixed',
            used_pct: w.pct,
            reset_in_seconds: Math.max(0, Math.round((w.endMs - nowMs) / 1000)),
            resets_at: new Date(w.endMs).toISOString(),
            limit_window_hours: w.hours,
            last_updated: new Date(nowMs).toISOString(),
          }),
        );
      }
    }

    if (renewal) {
      const firstPlanIdx = rows.findIndex((r) => r.tier_type !== 'metered' && !r.unavailable);
      if (firstPlanIdx >= 0) {
        rows[firstPlanIdx] = { ...rows[firstPlanIdx], renewal };
      }
    }
  }

  const overageUsd = windsurfOverageUsdFromRouteA(root);
  if (overageUsd !== undefined) {
    rows.push(windsurfMeteredOverageRow(overageUsd, nowMs));
  }
  return rows;
}
```

- [ ] **Step 4: Run focused tests and typecheck to verify GREEN**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf" test/unit.test.ts
npm run typecheck
```
Expected: both exit 0. Focused output reports `tests 5`, `pass 5`, `fail 0` (all five `windsurf:` Route A pure tests pass). `tsc --noEmit` reports no errors (`HTTP_TIMEOUT_MS`, `HttpError`, `httpJsonMeta` imports are used by later chunks; `noUnusedLocals` is false in `tsconfig.json`).

- [ ] **Step 5: Write the failing `windsurfOrgPath` pure helper test**

Append the following block verbatim to the END of `test/unit.test.ts` (after the Step 1 block):

```typescript
test('windsurf: windsurfOrgPath normalizes org ids, slugs, verbatim prefixes, and alternates', () => {
  assert.deepEqual(windsurfMod.windsurfOrgPath('org_abc'), {
    pathSegment: 'organizations/org_abc',
    orgHeaderId: 'org_abc',
    altPathSegment: 'org/org_abc',
  });
  assert.deepEqual(windsurfMod.windsurfOrgPath('  org_abc  '), {
    pathSegment: 'organizations/org_abc',
    orgHeaderId: 'org_abc',
    altPathSegment: 'org/org_abc',
  });
  assert.deepEqual(windsurfMod.windsurfOrgPath('org-xyz'), {
    pathSegment: 'organizations/org-xyz',
    orgHeaderId: 'org-xyz',
    altPathSegment: 'org/org-xyz',
  });
  const slug = windsurfMod.windsurfOrgPath('team-slug');
  assert.deepEqual(slug, {
    pathSegment: 'org/team-slug',
    altPathSegment: 'organizations/team-slug',
  });
  assert.equal('orgHeaderId' in slug, false);
  assert.deepEqual(windsurfMod.windsurfOrgPath('org/existing'), {
    pathSegment: 'org/existing',
  });
  assert.deepEqual(windsurfMod.windsurfOrgPath('organizations/existing'), {
    pathSegment: 'organizations/existing',
    orgHeaderId: 'existing',
  });
});
```

- [ ] **Step 6: Run test to verify RED inside test body (namespace TypeError)**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf: windsurfOrgPath" test/unit.test.ts
```
Expected: exit code 1, the single selected test FAILS inside its test callback with `TypeError: windsurfMod.windsurfOrgPath is not a function` (1 failed, 0 module-load errors). The module loads cleanly because it now exists; only the missing namespace export is undefined.

- [ ] **Step 7: Append `WindsurfOrgPath` interface and `windsurfOrgPath` implementation**

Append the following complete block to the END of `src/scraper/providers/windsurf.ts` (after `parseWindsurfQuotaUsage`, separated from the previous `}` by one blank line):

```typescript
export interface WindsurfOrgPath {
  pathSegment: string;
  orgHeaderId?: string;
  altPathSegment?: string;
}

export function windsurfOrgPath(orgInput: string): WindsurfOrgPath {
  const input = orgInput.trim();
  if (input.startsWith('organizations/')) {
    const inner = input.slice('organizations/'.length);
    return {
      pathSegment: input,
      ...(inner ? { orgHeaderId: inner } : {}),
    };
  }
  if (input.startsWith('org/')) {
    return { pathSegment: input };
  }
  if (input.startsWith('org_') || input.startsWith('org-')) {
    return {
      pathSegment: `organizations/${input}`,
      orgHeaderId: input,
      altPathSegment: `org/${input}`,
    };
  }
  return {
    pathSegment: `org/${input}`,
    altPathSegment: `organizations/${input}`,
  };
}
```

- [ ] **Step 8: Run focused tests to verify GREEN**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf" test/unit.test.ts
```
Expected: exit code 0, `tests 6`, `pass 6`, `fail 0`.

- [ ] **Step 9: Write the failing Route B legacy credits and micros overage tests**

Append the following block verbatim to the END of `test/unit.test.ts` (reuses `scraperBase` and `test`/`assert`; helper `windsurfLegacyRouteB` is fresh and also reused by Step 13's tests):

```typescript
function windsurfLegacyRouteB(): Record<string, unknown> {
  return {
    planStatus: {
      usedPromptCredits: 250,
      availablePromptCredits: -1,
      planEnd: '2026-10-01T00:00:00.000Z',
      dailyQuotaRemainingPercent: 88,
      weeklyQuotaRemainingPercent: 77,
      overageBalanceMicros: '1829587876',
    },
    planInfo: {
      billingStrategy: 'BILLING_STRATEGY_CREDITS',
      planName: 'Legacy Enterprise',
      monthlyPromptCredits: 1000,
    },
  };
}

test('windsurf: legacy BILLING_STRATEGY_CREDITS maps monthly ratio, planEnd renewal, and micros overage', () => {
  const nowMs = windsurfNowMs();
  const rows = windsurfMod.parseWindsurfLegacyCredits(windsurfLegacyRouteB(), nowMs);
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'windsurf-monthly-credits');
  assert.equal(row.provider, 'windsurf');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 25);
  assert.equal(row.capacity.resets_at, '2026-10-01T00:00:00.000Z');
  assert.equal(row.capacity.reset_in_seconds, 1468800);
  assert.equal(row.capacity.limit_window_hours, undefined);
  assert.equal(row.capacity.limit_label, undefined);
  assert.equal(row.notes, undefined);
  assert.notEqual(row.capacity.resets_at, '2026-09-14T08:00:00.000Z');
  assert.notEqual(row.capacity.resets_at, '2026-09-20T08:00:00.000Z');
  assert.deepEqual(row.renewal, {
    at: '2026-10-01T00:00:00.000Z',
    cycle: 'monthly',
    plan: 'Legacy Enterprise',
    source: 'provider_api',
  });
  assert.equal(rows.filter((r) => r.renewal !== undefined).length, 1);
  assert.ok(!rows.some((r) => r.model_id === 'windsurf-daily' || r.model_id === 'windsurf-weekly'));

  const overage = windsurfMod.windsurfOverageFromMicros(windsurfLegacyRouteB(), nowMs);
  assert.ok(overage !== undefined);
  assert.equal(overage.model_id, 'windsurf-overage');
  assert.equal(overage.tier_type, 'metered');
  assert.equal(overage.capacity.balance_usd, 1829.5879);
  assert.equal(
    overage.capacity.balance_usd,
    scraperBase.roundMoney(Number('1829587876') / 1_000_000),
  );
  assert.equal(overage.capacity.backup_enabled, true);
  assert.equal(overage.capacity.resets_at, undefined);
  assert.equal(overage.renewal, undefined);
  assert.equal(windsurfMod.windsurfOverageFromMicros({ planStatus: { overageBalanceMicros: '0' } }, nowMs), undefined);
  assert.equal(windsurfMod.windsurfOverageFromMicros({ planStatus: { overageBalanceMicros: '-5' } }, nowMs), undefined);
  assert.equal(windsurfMod.windsurfOverageFromMicros({ planStatus: { overageBalanceMicros: 'bad' } }, nowMs), undefined);

  const base = windsurfLegacyRouteB();
  const baseStatus = base.planStatus as Record<string, unknown>;
  const baseInfo = base.planInfo as Record<string, unknown>;
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planStatus: { ...baseStatus, usedPromptCredits: -1 } },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planInfo: { ...baseInfo, monthlyPromptCredits: 0 } },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planInfo: { ...baseInfo, billingStrategy: 'BILLING_STRATEGY_QUOTA' } },
      nowMs,
    ),
    [],
  );
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits(
      { ...base, planStatus: { ...baseStatus, planEnd: '2026-09-13T00:00:00.000Z' } },
      nowMs,
    ),
    [],
  );
  const missingEndStatus = { ...baseStatus };
  delete missingEndStatus.planEnd;
  assert.deepEqual(
    windsurfMod.parseWindsurfLegacyCredits({ ...base, planStatus: missingEndStatus }, nowMs),
    [],
  );

  const nested = windsurfMod.parseWindsurfLegacyCredits(
    {
      planStatus: {
        usedPromptCredits: 250,
        planEnd: '2026-10-01T00:00:00.000Z',
        planInfo: {
          billingStrategy: 'BILLING_STRATEGY_CREDITS',
          monthlyPromptCredits: 1000,
          planName: 'Nested Plan',
        },
      },
    },
    nowMs,
  );
  assert.equal(nested.length, 1);
  assert.equal(nested[0].capacity.used_pct, 25);
  assert.equal(nested[0].renewal?.plan, 'Nested Plan');

  const topLevelWins = windsurfMod.parseWindsurfLegacyCredits(
    {
      planInfo: { billingStrategy: 'BILLING_STRATEGY_QUOTA' },
      planStatus: {
        usedPromptCredits: 250,
        planEnd: '2026-10-01T00:00:00.000Z',
        planInfo: { billingStrategy: 'BILLING_STRATEGY_CREDITS', monthlyPromptCredits: 1000 },
      },
    },
    nowMs,
  );
  assert.deepEqual(topLevelWins, []);
});
```

- [ ] **Step 10: Run test to verify RED inside test body (namespace TypeError)**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf: legacy" test/unit.test.ts
```
Expected: exit code 1, the selected `windsurf: legacy BILLING_STRATEGY_CREDITS ...` test fails inside its test body at the first call with `TypeError: windsurfMod.parseWindsurfLegacyCredits is not a function` (module loads normally, no ESM SyntaxError).

- [ ] **Step 11: Append Route B legacy credits and micros overage pure mappers**

Append the following complete block to the END of `src/scraper/providers/windsurf.ts` (after `windsurfOrgPath`, preceded by one blank line; reuses `asRecord`, `windsurfMeteredOverageRow`, `strictNumber`, `timestampMsFrom`, `roundPct`, `planWindowBucket`, and type `QuotaRenewal` already in the file):

```typescript
function windsurfRouteBParts(payload: unknown): {
  planStatus?: Record<string, unknown>;
  planInfo?: Record<string, unknown>;
} {
  const root = asRecord(payload);
  const planStatus = root ? asRecord(root.planStatus) : undefined;
  const planInfo = root
    ? asRecord(root.planInfo) ?? (planStatus ? asRecord(planStatus.planInfo) : undefined)
    : undefined;
  return { planStatus, planInfo };
}

function windsurfSafePlanName(
  planInfo: Record<string, unknown> | undefined,
  secret?: string,
): string | undefined {
  const raw = planInfo && typeof planInfo.planName === 'string' ? planInfo.planName.trim() : '';
  if (!raw) return undefined;
  if (secret && raw.includes(secret)) return undefined;
  return raw;
}

function windsurfPlanEndRenewal(
  payload: unknown,
  nowMs: number,
  secret?: string,
): QuotaRenewal | undefined {
  const { planStatus, planInfo } = windsurfRouteBParts(payload);
  const endMs = timestampMsFrom(planStatus?.planEnd ?? planInfo?.planEnd);
  if (endMs === undefined || endMs <= nowMs) return undefined;
  const planName = windsurfSafePlanName(planInfo, secret);
  return {
    at: new Date(endMs).toISOString(),
    cycle: 'monthly',
    ...(planName !== undefined ? { plan: planName } : {}),
    source: 'provider_api',
  };
}

export function parseWindsurfLegacyCredits(payload: unknown, nowMs: number): RawBucket[] {
  const { planStatus, planInfo } = windsurfRouteBParts(payload);
  if (!planInfo || !planStatus || planInfo.billingStrategy !== 'BILLING_STRATEGY_CREDITS') {
    return [];
  }
  const monthly = strictNumber(planInfo.monthlyPromptCredits);
  const used = strictNumber(planStatus.usedPromptCredits);
  if (monthly === undefined || monthly <= 0 || used === undefined || used < 0) return [];
  const renewal = windsurfPlanEndRenewal(payload, nowMs);
  if (!renewal) return [];
  const endMs = Date.parse(renewal.at);
  const row = planWindowBucket({
    provider: 'windsurf',
    model_id: 'windsurf-monthly-credits',
    display_name: 'Windsurf · Monthly credits',
    window_label: 'Monthly credits',
    tier_type: 'periodic_fixed',
    used_pct: roundPct((used / monthly) * 100),
    reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
    resets_at: new Date(endMs).toISOString(),
    last_updated: new Date(nowMs).toISOString(),
  });
  return [{ ...row, renewal }];
}

export function windsurfOverageFromMicros(
  payload: unknown,
  nowMs: number,
): RawBucket | undefined {
  const { planStatus } = windsurfRouteBParts(payload);
  const micros = strictNumber(planStatus?.overageBalanceMicros);
  if (micros === undefined || micros <= 0) return undefined;
  const usd = roundMoney(micros / 1_000_000);
  return usd > 0 ? windsurfMeteredOverageRow(usd, nowMs) : undefined;
}
```

- [ ] **Step 12: Run focused tests and typecheck to verify GREEN**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf" test/unit.test.ts
npm run typecheck
```
Expected: both exit 0. Focused output reports `tests 7`, `pass 7`, `fail 0`; typecheck passes with zero errors.

- [ ] **Step 13: Write the failing scraper transport, card, registration, and hygiene tests**

Append the following block verbatim to the END of `test/unit.test.ts` (adds fresh `import * as windsurfFs from 'node:fs';` and reuses existing `CardSpecSchema`, `LoadedCard`, `SCRAPERS`, `reconcileCardWindows`, `scraperBase`, `test`, `assert`; it also calls existing `windsurfLegacyRouteB` and `windsurfProPayload` from Steps 9 and 1):

```typescript
import * as windsurfFs from 'node:fs';

interface WindsurfCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function windsurfTestCard(): LoadedCard {
  const raw = JSON.parse(
    windsurfFs.readFileSync(new URL('../config/cards/windsurf.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/windsurf.json',
  };
}

function windsurfMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: WindsurfCallRecord[] } {
  const calls: WindsurfCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

const windsurfRouteBEndpoint =
  'https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus';

test('windsurf: card spec declares four optional windows, ships hidden, and registers SCRAPERS', () => {
  const card = windsurfTestCard();
  assert.equal(card.id, 'windsurf');
  assert.equal(card.company, 'Codeium');
  assert.equal(card.shown, false);
  assert.equal(card.palette, 'fuchsia');
  assert.equal(card.url, 'https://app.devin.ai/');
  assert.equal(card.website, 'https://codeium.com');
  assert.deepEqual(card.aliases, ['windsurf', 'codeium', 'cascade']);
  assert.doesNotMatch(card.notes ?? '', /no public usage API/i);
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
      { id: 'windsurf-daily', label: 'Daily', kind: 'daily', tier: 'periodic_fixed', hours: 24, optional: true, display: 'percent' },
      { id: 'windsurf-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, optional: true, display: 'percent' },
      { id: 'windsurf-monthly-credits', label: 'Monthly credits', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'windsurf-overage', label: 'On-demand credits', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );

  assert.equal(typeof SCRAPERS['windsurf'], 'function');
  assert.equal(SCRAPERS['windsurf'], windsurfMod.scrapeWindsurf);

  const maxRows = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), hide_daily_quota: true, overage_balance: undefined },
    windsurfNowMs(),
  );
  assert.deepEqual(reconcileCardWindows(card, maxRows), maxRows);
  assert.equal(reconcileCardWindows(card, maxRows).length, 1);

  const malformed = windsurfMod.parseWindsurfQuotaUsage(
    { ...windsurfProPayload(), daily_percentage: 'nope', overage_balance: undefined },
    windsurfNowMs(),
  );
  assert.deepEqual(reconcileCardWindows(card, malformed), malformed);
  assert.equal(reconcileCardWindows(card, malformed).length, 2);
});

test('windsurf: scraper missing env fails cleanly with undeclared placeholder and zero fetches', async () => {
  const noKey = windsurfMakeFetch(() => {
    throw new Error('transport must not be called');
  });
  const r1 = await windsurfMod.scrapeWindsurf({ fetchJson: noKey.fetchJson, env: {} });
  assert.equal(noKey.calls.length, 0);
  assert.equal(r1.length, 1);
  assert.equal(r1[0].model_id, 'windsurf-quota');
  assert.equal(r1[0].unavailable, true);
  assert.ok(r1[0].unavailable_reason?.includes('WINDSURF_API_KEY'));

  const fakeKey = 'devin-session-token$fake-missing-org-key';
  const noOrg = windsurfMakeFetch(() => {
    throw new Error('transport must not be called');
  });
  const r2 = await windsurfMod.scrapeWindsurf({
    fetchJson: noOrg.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: '   ' },
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(noOrg.calls.length, 0);
  assert.equal(r2.length, 1);
  assert.equal(r2[0].model_id, 'windsurf-quota');
  assert.equal(r2[0].unavailable, true);
  assert.equal(r2[0].unavailable_reason, 'set DEVIN_ORG_ID for Windsurf quota');
  assert.ok(!JSON.stringify(r2).includes(fakeKey));
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), r2), r2);
});

test('windsurf: scraper org URLs, x-cog-org-id headers, Route A sole daily/weekly, and Route B request shape', async () => {
  const fakeKey = 'devin-session-token$fake-url-header-key';
  const nowMs = windsurfNowMs();
  const cases = [
    {
      org: 'org_abc',
      url: 'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage',
      headerId: 'org_abc' as string | undefined,
    },
    {
      org: 'team-slug',
      url: 'https://app.devin.ai/api/org/team-slug/billing/quota/usage',
      headerId: undefined,
    },
    {
      org: 'org/existing',
      url: 'https://app.devin.ai/api/org/existing/billing/quota/usage',
      headerId: undefined,
    },
    {
      org: 'organizations/existing',
      url: 'https://app.devin.ai/api/organizations/existing/billing/quota/usage',
      headerId: 'existing',
    },
  ];

  for (const tc of cases) {
    const mock = windsurfMakeFetch((url) => {
      if (url.startsWith('https://app.devin.ai/')) {
        return { ...windsurfProPayload(), overage_balance: 0 };
      }
      if (url === windsurfRouteBEndpoint) {
        return {
          planStatus: { dailyQuotaRemainingPercent: 99, weeklyQuotaRemainingPercent: 33 },
          planInfo: {
            billingStrategy: 'BILLING_STRATEGY_QUOTA',
            planName: 'Pro',
            planEnd: '2026-10-01T00:00:00.000Z',
          },
        };
      }
      throw new Error(`unexpected url ${url}`);
    });
    const rows = await windsurfMod.scrapeWindsurf({
      fetchJson: mock.fetchJson,
      env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: tc.org },
      nowMs: () => nowMs,
    });
    assert.equal(mock.calls.length, 2);
    const routeA = mock.calls[0];
    assert.equal(routeA.url, tc.url);
    assert.ok(new URL(routeA.url).host === 'app.devin.ai');
    assert.equal(routeA.init?.method, 'GET');
    assert.equal(routeA.init?.redirect, 'manual');
    assert.equal(routeA.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    const headersA = (routeA.init?.headers ?? {}) as Record<string, string>;
    assert.equal(headersA.Authorization, `Bearer ${fakeKey}`);
    assert.equal(headersA.Accept, 'application/json');
    if (tc.headerId !== undefined) {
      assert.equal(headersA['x-cog-org-id'], tc.headerId);
      assert.deepEqual(Object.keys(headersA).sort(), ['Accept', 'Authorization', 'x-cog-org-id']);
    } else {
      assert.equal('x-cog-org-id' in headersA, false);
      assert.deepEqual(Object.keys(headersA).sort(), ['Accept', 'Authorization']);
    }

    const routeB = mock.calls[1];
    assert.equal(routeB.url, windsurfRouteBEndpoint);
    assert.equal(routeB.init?.method, 'POST');
    assert.equal(routeB.init?.redirect, 'manual');
    assert.equal(routeB.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    const headersB = (routeB.init?.headers ?? {}) as Record<string, string>;
    assert.deepEqual(Object.keys(headersB).sort(), [
      'Accept',
      'Connect-Protocol-Version',
      'Content-Type',
    ]);
    assert.equal(headersB['Content-Type'], 'application/json');
    assert.equal(headersB['Connect-Protocol-Version'], '1');
    assert.equal(headersB.Accept, 'application/json');
    assert.equal('Authorization' in headersB, false);
    assert.deepEqual(JSON.parse(String(routeB.init?.body)), {
      metadata: {
        apiKey: fakeKey,
        ideName: 'devin',
        ideVersion: '1.108.2',
        extensionName: 'devin',
        extensionVersion: '1.108.2',
        locale: 'en',
      },
    });

    assert.equal(rows.length, 2, 'Route B remaining percents must not add daily/weekly rows');
    const daily = rows.find((r) => r.model_id === 'windsurf-daily')!;
    const weekly = rows.find((r) => r.model_id === 'windsurf-weekly')!;
    assert.equal(daily.capacity.used_pct, 2);
    assert.equal(weekly.capacity.used_pct, 1);
    assert.notEqual(weekly.capacity.used_pct, 67);
    assert.equal(rows.filter((r) => r.renewal !== undefined).length, 1);
    assert.deepEqual(daily.renewal, {
      at: '2026-10-01T00:00:00.000Z',
      cycle: 'monthly',
      plan: 'Pro',
      source: 'provider_api',
    });
    assert.equal(daily.capacity.resets_at, '2026-09-14T08:00:00.000Z');
    assert.equal(weekly.renewal, undefined);
    assert.ok(!JSON.stringify(rows).includes(fakeKey));
  }
});

test('windsurf: 404 makes at most one alternate org attempt while 401/403/429 make one request and skip Route B', async () => {
  const fakeKey = 'devin-session-token$fake-fallback-key';
  const nowMs = windsurfNowMs();
  const env = { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'org_abc' };

  for (const status of [401, 403, 429]) {
    const mock = windsurfMakeFetch((url) => {
      if (url === windsurfRouteBEndpoint) {
        throw new Error('Route B must never be called after Route A failure');
      }
      throw new scraperBase.HttpError(status, url, `body reflects ${fakeKey}`, status === 429 ? 45 : undefined);
    });
    const result = await windsurfMod.scrapeWindsurf({
      fetchJson: mock.fetchJson,
      env,
      nowMs: () => nowMs,
    });
    assert.equal(mock.calls.length, 1, `HTTP ${status} must not retry or fall back`);
    assert.equal(mock.calls[0].url, 'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage');
    assert.equal(result.length, 1);
    assert.equal(result[0].model_id, 'windsurf-quota');
    assert.equal(result[0].unavailable, true);
    if (status === 401 || status === 403) {
      assert.equal(
        result[0].unavailable_reason,
        'run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)',
      );
    } else {
      assert.ok(result[0].unavailable_reason?.includes('429'));
      assert.ok(result[0].unavailable_reason?.includes('45'));
    }
    assert.ok(!JSON.stringify(result).includes(fakeKey));
    assert.ok(!result[0].unavailable_reason?.includes('body reflects'));
  }

  const always404 = windsurfMakeFetch((url) => {
    throw new scraperBase.HttpError(404, url, `not found ${fakeKey}`);
  });
  const r404 = await windsurfMod.scrapeWindsurf({
    fetchJson: always404.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(always404.calls.length, 2);
  assert.deepEqual(always404.calls.map((c) => c.url), [
    'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage',
    'https://app.devin.ai/api/org/org_abc/billing/quota/usage',
  ]);
  for (const c of always404.calls) {
    const h = (c.init?.headers ?? {}) as Record<string, string>;
    assert.equal(h['x-cog-org-id'], 'org_abc');
  }
  assert.equal(r404.length, 1);
  assert.equal(r404[0].model_id, 'windsurf-quota');
  assert.equal(r404[0].unavailable, true);
  assert.ok(!JSON.stringify(r404).includes(fakeKey));
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), r404), r404);

  const alt200 = windsurfMakeFetch((url) => {
    if (url === 'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage') {
      throw new scraperBase.HttpError(404, url, 'missing');
    }
    if (url === 'https://app.devin.ai/api/org/org_abc/billing/quota/usage') {
      return windsurfProPayload();
    }
    return {};
  });
  const rAlt = await windsurfMod.scrapeWindsurf({
    fetchJson: alt200.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.deepEqual(alt200.calls.map((c) => c.url), [
    'https://app.devin.ai/api/organizations/org_abc/billing/quota/usage',
    'https://app.devin.ai/api/org/org_abc/billing/quota/usage',
    windsurfRouteBEndpoint,
  ]);
  assert.ok(rAlt.some((r) => r.model_id === 'windsurf-weekly' && !r.unavailable));

  const slug404 = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    if (url.endsWith('/api/org/team-slug/billing/quota/usage')) {
      throw new scraperBase.HttpError(404, url, 'missing');
    }
    if (url.endsWith('/api/organizations/team-slug/billing/quota/usage')) {
      return windsurfProPayload();
    }
    throw new Error(`unexpected url ${url}`);
  });
  const rSlug = await windsurfMod.scrapeWindsurf({
    fetchJson: slug404.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'team-slug' },
    nowMs: () => nowMs,
  });
  const routeACalls = slug404.calls.filter((c) => c.url.startsWith('https://app.devin.ai/'));
  assert.deepEqual(routeACalls.map((c) => c.url), [
    'https://app.devin.ai/api/org/team-slug/billing/quota/usage',
    'https://app.devin.ai/api/organizations/team-slug/billing/quota/usage',
  ]);
  for (const c of routeACalls) {
    const h = (c.init?.headers ?? {}) as Record<string, string>;
    assert.equal('x-cog-org-id' in h, false);
  }
  assert.ok(rSlug.some((r) => r.model_id === 'windsurf-daily' && !r.unavailable));

  const explicitOrg = windsurfMakeFetch((url) => {
    throw new scraperBase.HttpError(404, url, 'missing');
  });
  await windsurfMod.scrapeWindsurf({
    fetchJson: explicitOrg.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'org/existing' },
    nowMs: () => nowMs,
  });
  assert.equal(explicitOrg.calls.length, 1, 'explicit org/ prefix has no alternate path');
});

test('windsurf: scraper non-quota plan vs hidden-weekly malformed daily placeholder rules', async () => {
  const env = { WINDSURF_API_KEY: 'devin-session-token$fake-nonquota', DEVIN_ORG_ID: 'team-slug' };
  const noOverage = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    return { ...windsurfProPayload(), is_quota_plan: false, has_quota_allocation: false, overage_balance: 0 };
  });
  const rEmpty = await windsurfMod.scrapeWindsurf({
    fetchJson: noOverage.fetchJson,
    env,
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(noOverage.calls.length, 2);
  assert.equal(rEmpty.length, 1);
  assert.equal(rEmpty[0].model_id, 'windsurf-quota');
  assert.equal(rEmpty[0].unavailable, true);
  assert.match(rEmpty[0].unavailable_reason ?? '', /quota allocation/);
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), rEmpty), rEmpty);

  const withOverage = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    return { ...windsurfProPayload(), is_quota_plan: false, has_quota_allocation: false, overage_balance: 7.5 };
  });
  const rOverage = await windsurfMod.scrapeWindsurf({
    fetchJson: withOverage.fetchJson,
    env,
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(rOverage.length, 1);
  assert.equal(rOverage[0].model_id, 'windsurf-overage');
  assert.equal(rOverage[0].unavailable, undefined);
  assert.equal(rOverage[0].capacity.balance_usd, 7.5);
  assert.equal(rOverage[0].capacity.backup_enabled, true);

  const malformedHiddenWeekly = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return {};
    return { ...windsurfProPayload(), hide_weekly_quota: true, daily_percentage: 'nope', overage_balance: 0 };
  });
  const rMalformedDailyOnly = await windsurfMod.scrapeWindsurf({
    fetchJson: malformedHiddenWeekly.fetchJson,
    env,
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(rMalformedDailyOnly.length, 1);
  assert.equal(rMalformedDailyOnly[0].model_id, 'windsurf-daily');
  assert.equal(rMalformedDailyOnly[0].unavailable, true);
  assert.notEqual(rMalformedDailyOnly[0].model_id, 'windsurf-quota');
  assert.deepEqual(reconcileCardWindows(windsurfTestCard(), rMalformedDailyOnly), rMalformedDailyOnly);
});

test('windsurf: Route B legacy credits, micros fallback, and renewal combine without duplicate overage', async () => {
  const env = { WINDSURF_API_KEY: 'devin-session-token$fake-combine', DEVIN_ORG_ID: 'org_abc' };
  const nowMs = windsurfNowMs();

  const both = windsurfMakeFetch((url) => (url === windsurfRouteBEndpoint ? windsurfLegacyRouteB() : windsurfProPayload()));
  const rowsBoth = await windsurfMod.scrapeWindsurf({ fetchJson: both.fetchJson, env, nowMs: () => nowMs });
  assert.deepEqual(rowsBoth.map((r) => r.model_id), [
    'windsurf-daily',
    'windsurf-weekly',
    'windsurf-overage',
    'windsurf-monthly-credits',
  ]);
  assert.equal(rowsBoth.filter((r) => r.model_id === 'windsurf-overage').length, 1);
  assert.equal(
    rowsBoth.find((r) => r.model_id === 'windsurf-overage')!.capacity.balance_usd,
    10,
  );
  assert.equal(rowsBoth.filter((r) => r.renewal !== undefined).length, 1);
  const monthly = rowsBoth.find((r) => r.model_id === 'windsurf-monthly-credits')!;
  assert.equal(monthly.renewal?.at, '2026-10-01T00:00:00.000Z');
  assert.equal(monthly.capacity.used_pct, 25);
  assert.equal(monthly.capacity.resets_at, '2026-10-01T00:00:00.000Z');
  assert.equal(rowsBoth[0].renewal, undefined);
  assert.equal(rowsBoth[1].renewal, undefined);

  const microsMock = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return windsurfLegacyRouteB();
    const p = windsurfProPayload();
    delete p.overage_balance;
    return p;
  });
  const rowsMicros = await windsurfMod.scrapeWindsurf({
    fetchJson: microsMock.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(rowsMicros.filter((r) => r.model_id === 'windsurf-overage').length, 1);
  assert.equal(
    rowsMicros.find((r) => r.model_id === 'windsurf-overage')!.capacity.balance_usd,
    1829.5879,
  );

  const zeroA = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return windsurfLegacyRouteB();
    return { ...windsurfProPayload(), overage_balance: 0 };
  });
  const rowsZeroA = await windsurfMod.scrapeWindsurf({
    fetchJson: zeroA.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(rowsZeroA.filter((r) => r.model_id === 'windsurf-overage').length, 0);

  const bFails = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) {
      throw new scraperBase.HttpError(500, url, `route b body ${env.WINDSURF_API_KEY}`);
    }
    return windsurfProPayload();
  });
  const rowsBFail = await windsurfMod.scrapeWindsurf({
    fetchJson: bFails.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.equal(rowsBFail.length, 3);
  assert.ok(rowsBFail.every((r) => !r.unavailable));
  assert.ok(rowsBFail.every((r) => r.renewal === undefined));
});

test('windsurf: Route A 401 is never masked by Route B success or legacy credits', async () => {
  const fakeKey = 'devin-session-token$fake-auth-401-key';
  const mock = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) return windsurfLegacyRouteB();
    throw new scraperBase.HttpError(401, url, `unauthorized ${fakeKey}`);
  });
  const rows = await windsurfMod.scrapeWindsurf({
    fetchJson: mock.fetchJson,
    env: { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'org_abc' },
    nowMs: () => windsurfNowMs(),
  });
  assert.equal(mock.calls.length, 1, 'Route A 401 stops before alternate org path and before Route B');
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'windsurf-quota');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].unavailable_reason, 'run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)');
  assert.ok(!JSON.stringify(rows).includes(fakeKey));
});

test('windsurf: transport hygiene rejects redirects without loops and never leaks keys or error bodies', async () => {
  const fakeKey = 'devin-session-token$fake-transport-hygiene-key';
  const nowMs = windsurfNowMs();
  const env = { WINDSURF_API_KEY: fakeKey, DEVIN_ORG_ID: 'team-slug' };

  const netFail = windsurfMakeFetch(() => {
    throw new Error(`socket failed carrying secret ${fakeKey}`);
  });
  const rNet = await windsurfMod.scrapeWindsurf({ fetchJson: netFail.fetchJson, env, nowMs: () => nowMs });
  assert.equal(netFail.calls.length, 1);
  assert.equal(rNet[0].unavailable_reason, 'Windsurf quota request failed or timed out');
  assert.ok(!JSON.stringify(rNet).includes(fakeKey));

  const planLeak = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) {
      return {
        planInfo: {
          billingStrategy: 'BILLING_STRATEGY_QUOTA',
          planName: `Plan ${fakeKey}`,
          planEnd: '2026-10-01T00:00:00.000Z',
        },
      };
    }
    return windsurfProPayload();
  });
  const rPlan = await windsurfMod.scrapeWindsurf({ fetchJson: planLeak.fetchJson, env, nowMs: () => nowMs });
  assert.ok(!JSON.stringify(rPlan).includes(fakeKey));
  assert.equal(rPlan.filter((r) => r.renewal !== undefined).length, 1);
  assert.equal(rPlan.find((r) => r.renewal !== undefined)?.renewal?.plan, undefined);

  const planLeakLegacy = windsurfMakeFetch((url) => {
    if (url === windsurfRouteBEndpoint) {
      return {
        planInfo: {
          billingStrategy: 'BILLING_STRATEGY_CREDITS',
          planName: `Legacy ${fakeKey}`,
          monthlyPromptCredits: 1000,
        },
        planStatus: {
          usedPromptCredits: 250,
          planEnd: '2026-10-01T00:00:00.000Z',
        },
      };
    }
    return windsurfProPayload();
  });
  const rPlanLegacy = await windsurfMod.scrapeWindsurf({
    fetchJson: planLeakLegacy.fetchJson,
    env,
    nowMs: () => nowMs,
  });
  assert.ok(!JSON.stringify(rPlanLegacy).includes(fakeKey));
  const legacyMonthly = rPlanLegacy.find((r) => r.model_id === 'windsurf-monthly-credits')!;
  assert.equal(legacyMonthly.capacity.used_pct, 25);
  assert.equal(legacyMonthly.renewal?.at, '2026-10-01T00:00:00.000Z');
  assert.equal(legacyMonthly.renewal?.plan, undefined);
  assert.equal(rPlanLegacy.filter((r) => r.renewal !== undefined).length, 1);

  assert.ok(scraperBase.HTTP_TIMEOUT_MS >= 10_000 && scraperBase.HTTP_TIMEOUT_MS <= 15_000);
  const originalFetch = globalThis.fetch;
  try {
    let fetches302 = 0;
    const inits302: RequestInit[] = [];
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      fetches302 += 1;
      if (init) inits302.push(init);
      return new Response(`redirect body ${fakeKey}`, {
        status: 302,
        headers: { location: 'https://evil.example.com/steal' },
      });
    }) as typeof fetch;
    const r302 = await windsurfMod.scrapeWindsurf({ env, nowMs: () => nowMs });
    assert.equal(fetches302, 1);
    assert.equal(r302.length, 1);
    assert.equal(r302[0].model_id, 'windsurf-quota');
    assert.equal(r302[0].unavailable, true);
    assert.match(r302[0].unavailable_reason ?? '', /302|redirect/);
    assert.ok(!JSON.stringify(r302).includes(fakeKey));
    assert.equal(inits302[0].redirect, 'manual');
    assert.ok(inits302[0].signal instanceof AbortSignal);

    let fetches429 = 0;
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      fetches429 += 1;
      assert.equal(init?.redirect, 'manual');
      return new Response(`slow down ${fakeKey}`, {
        status: 429,
        headers: { 'Retry-After': '30' },
      });
    }) as typeof fetch;
    const r429 = await windsurfMod.scrapeWindsurf({ env, nowMs: () => nowMs });
    assert.equal(fetches429, 1);
    assert.equal(r429[0].unavailable, true);
    assert.ok(r429[0].unavailable_reason?.includes('429'));
    assert.ok(r429[0].unavailable_reason?.includes('30'));
    assert.ok(!JSON.stringify(r429).includes(fakeKey));

    let fetchesBadJson = 0;
    globalThis.fetch = (async () => {
      fetchesBadJson += 1;
      return new Response(`not json ${fakeKey}`, {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      });
    }) as typeof fetch;
    const rJson = await windsurfMod.scrapeWindsurf({ env, nowMs: () => nowMs });
    assert.equal(fetchesBadJson, 1);
    assert.equal(rJson[0].unavailable, true);
    assert.ok(!JSON.stringify(rJson).includes(fakeKey));
    assert.ok(!rJson[0].unavailable_reason?.includes('not json'));
  } finally {
    globalThis.fetch = originalFetch;
  }
});
```

- [ ] **Step 14: Run tests to verify RED inside test bodies (namespace TypeError + card assertions)**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf" test/unit.test.ts
```
Expected: exit code 1 with `tests 15`, `pass 7`, `fail 8` (all 8 newly added tests fail inside individual test bodies; module loads cleanly, NO `SyntaxError` and NO `ERR_MODULE_NOT_FOUND`):
- The 7 tests calling `windsurfMod.scrapeWindsurf(...)` fail with `TypeError: windsurfMod.scrapeWindsurf is not a function`.
- The card/registration test `windsurf: card spec declares four optional windows...` fails with a real `AssertionError` on `card.url` (`actual: 'https://windsurf.com/'`, `expected: 'https://app.devin.ai/'`) before reaching `SCRAPERS`.

- [ ] **Step 15: Implement `scrapeWindsurf`, register `'windsurf'` in `SCRAPERS`, and update card JSON**

**15a. Append `scrapeWindsurf` to `src/scraper/providers/windsurf.ts`.**

Append the following complete block to the END of `src/scraper/providers/windsurf.ts` (after `windsurfOverageFromMicros`, preceded by one blank line):

```typescript
export interface WindsurfScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function windsurfRouteBInit(apiKey: string): RequestInit {
  return {
    method: 'POST',
    redirect: 'manual',
    headers: {
      'Content-Type': 'application/json',
      'Connect-Protocol-Version': '1',
      Accept: 'application/json',
    },
    body: JSON.stringify({
      metadata: {
        apiKey,
        ideName: 'devin',
        ideVersion: '1.108.2',
        extensionName: 'devin',
        extensionVersion: '1.108.2',
        locale: 'en',
      },
    }),
  };
}

function windsurfErrorReason(err: unknown): string {
  if (err instanceof HttpError) {
    if (err.status === 401 || err.status === 403) {
      return 'run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)';
    }
    if (err.status === 429) {
      return err.retryAfterSeconds !== undefined
        ? `Windsurf quota rate limited (HTTP 429) — retry after ${err.retryAfterSeconds}s`
        : 'Windsurf quota rate limited (HTTP 429)';
    }
    if (err.status >= 300 && err.status < 400) {
      return `Windsurf quota returned an unexpected redirect (HTTP ${err.status}) — refused to follow`;
    }
    return `Windsurf quota request failed (HTTP ${err.status})`;
  }
  return 'Windsurf quota request failed or timed out';
}

export async function scrapeWindsurf(deps?: WindsurfScraperDeps): Promise<RawBucket[]> {
  try {
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const env = deps?.env ?? process.env;
    const nowMs = (deps?.nowMs ?? (() => Date.now()))();
    const apiKey = env.WINDSURF_API_KEY?.trim() ?? '';
    const orgInput = env.DEVIN_ORG_ID?.trim() ?? '';

    if (!apiKey) {
      return windsurfQuotaPlaceholder('set WINDSURF_API_KEY from devin auth login CLI credentials');
    }
    if (!orgInput) {
      return windsurfQuotaPlaceholder('set DEVIN_ORG_ID for Windsurf quota');
    }

    const org = windsurfOrgPath(orgInput);
    const routeAUrl = (pathSegment: string): string =>
      `${ROUTE_A_HOST}/api/${pathSegment}/billing/quota/usage`;
    const routeAHeaders: Record<string, string> = {
      Authorization: `Bearer ${apiKey}`,
      Accept: 'application/json',
      ...(org.orgHeaderId !== undefined ? { 'x-cog-org-id': org.orgHeaderId } : {}),
    };
    const getRouteA = async (pathSegment: string): Promise<unknown> =>
      (
        await fetchJson(
          routeAUrl(pathSegment),
          { method: 'GET', redirect: 'manual', headers: routeAHeaders },
          HTTP_TIMEOUT_MS,
        )
      ).data;

    let routeAPayload: unknown;
    try {
      routeAPayload = await getRouteA(org.pathSegment);
    } catch (err) {
      if (
        err instanceof HttpError &&
        err.status === 404 &&
        org.altPathSegment !== undefined &&
        org.altPathSegment !== org.pathSegment
      ) {
        try {
          routeAPayload = await getRouteA(org.altPathSegment);
        } catch (altErr) {
          return windsurfQuotaPlaceholder(windsurfErrorReason(altErr));
        }
      } else {
        return windsurfQuotaPlaceholder(windsurfErrorReason(err));
      }
    }

    let routeBPayload: unknown;
    try {
      routeBPayload = (await fetchJson(ROUTE_B_URL, windsurfRouteBInit(apiKey), HTTP_TIMEOUT_MS)).data;
    } catch {
      routeBPayload = undefined;
    }

    const legacyRows = parseWindsurfLegacyCredits(routeBPayload, nowMs).map((row) => {
      if (!row.renewal?.plan?.includes(apiKey)) return row;
      const { plan: _redactedPlan, ...safeRenewal } = row.renewal;
      return { ...row, renewal: safeRenewal };
    });
    const renewal =
      legacyRows.length === 0 ? windsurfPlanEndRenewal(routeBPayload, nowMs, apiKey) : undefined;
    const routeARows = parseWindsurfQuotaUsage(
      routeAPayload,
      nowMs,
      legacyRows.length > 0 ? undefined : renewal,
    );
    const combined = [...routeARows, ...legacyRows];

    const routeARoot = asRecord(routeAPayload);
    if (
      routeARoot &&
      !('overage_balance' in routeARoot) &&
      !('overage_balance_cents' in routeARoot) &&
      !combined.some((r) => r.model_id === 'windsurf-overage')
    ) {
      const microsRow = windsurfOverageFromMicros(routeBPayload, nowMs);
      if (microsRow) combined.push(microsRow);
    }

    if (combined.length === 0) {
      if (!routeARoot) {
        return windsurfQuotaPlaceholder('invalid Windsurf quota response');
      }
      return windsurfQuotaPlaceholder(
        'Windsurf plan has no active quota allocation or positive overage balance',
      );
    }
    return combined;
  } catch (err) {
    return windsurfQuotaPlaceholder(windsurfErrorReason(err));
  }
}
```

**15b. Apply two exact edits in `src/scraper/collect.ts`.**

In the import block, replace this exact line:

```ts
import { scrapeCursor } from './providers/cursor.js';
```

with these two lines:

```ts
import { scrapeCursor } from './providers/cursor.js';
import { scrapeWindsurf } from './providers/windsurf.js';
```

Inside `SCRAPERS`, replace these exact two lines:

```ts
  'cursor': scrapeCursor,
};
```

with these three lines:

```ts
  'cursor': scrapeCursor,
  'windsurf': scrapeWindsurf,
};
```

**15c. Overwrite `config/cards/windsurf.json`.**

Write this complete JSON (keeps `"shown": false`, palette, company, website, and aliases unchanged):

```json
{
  "id": "windsurf",
  "label": "Windsurf",
  "company": "Codeium",
  "url": "https://app.devin.ai/",
  "website": "https://codeium.com",
  "palette": "fuchsia",
  "order": 160,
  "aliases": [
    "windsurf",
    "codeium",
    "cascade"
  ],
  "shown": false,
  "windows": [
    {
      "id": "windsurf-daily",
      "label": "Daily",
      "kind": "daily",
      "tier": "periodic_fixed",
      "hours": 24,
      "optional": true,
      "display": "percent"
    },
    {
      "id": "windsurf-weekly",
      "label": "Weekly",
      "kind": "weekly",
      "tier": "periodic_fixed",
      "hours": 168,
      "optional": true,
      "display": "percent"
    },
    {
      "id": "windsurf-monthly-credits",
      "label": "Monthly credits",
      "kind": "monthly",
      "tier": "periodic_fixed",
      "optional": true,
      "display": "percent"
    },
    {
      "id": "windsurf-overage",
      "label": "On-demand credits",
      "kind": "metered",
      "tier": "metered",
      "optional": true,
      "display": "currency"
    }
  ],
  "usage": {},
  "notes": "Devin daily + weekly quotas (Route A), legacy monthly prompt credits (Route B), and rolling on-demand overage USD."
}
```

- [ ] **Step 16: Run focused GREEN plus full test, typecheck, and cards:check gates**

Run:
```bash
npx tsx --test --test-name-pattern="^windsurf" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
```
Expected: ALL four commands exit 0.
- Focused run: `tests 15`, `pass 15`, `fail 0` (all 15 `windsurf:` tests pass).
- Full `npm test`: `fail 0` (114 passing tests on this branch baseline: 99 pre-existing + 15 new Windsurf tests). None of the new tests make external network calls (injected `fetchJson` or stubbed `globalThis.fetch` restored in `finally`).
- `npm run typecheck`: `tsc --noEmit` passes (confirms `scrapeWindsurf` assignable to `ProviderScraper` in `SCRAPERS`).
- `npm run cards:check`: ends with `cards:check OK`, `windsurf` listed as `tmpl` with `4w` and `0` load errors.

- [ ] **Step 17: Update `.env.example`, `docs/setup.md`, and `AGENTS.md` in the same task**

**17a. Edit `.env.example`.**

Find this exact anchor block (lines 90–92):

```text
CURSOR_TEAM_ID=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

Replace it with this exact block (both assignments stay blank — NEVER put a real token in `.env.example`):

```text
CURSOR_TEAM_ID=

# --- Windsurf / Devin Desktop (daily + weekly quotas, legacy credits, overage) -
# Run official `devin auth login` once, then open the Devin CLI credentials.toml
# yourself and paste its `windsurf_api_key` value below (scraper never reads
# credentials.toml, localStorage, browser cookies, or SQLite). Leave blank unless
# enabling the hidden card. DEVIN_ORG_ID is the org slug or org_... / org-... id
# from the app.devin.ai browser URL.
WINDSURF_API_KEY=
DEVIN_ORG_ID=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

**17b. Edit `docs/setup.md` (two insertions).**

Do NOT touch any other line, and NEVER edit the pre-existing `sk-ant-sid` example lines at `docs/setup.md:42` and `docs/setup.md:68`.

First, in the `## Tracked cards and their credentials` table, find this exact existing line (line 27):

```text
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Replace that single line with this new `windsurf` row immediately followed by the unchanged `qwen` row (inserts `windsurf` after `cursor`):

```text
| `windsurf` | Windsurf (Devin Desktop) | Devin daily + weekly quotas (Route A) + positive overage USD; legacy monthly credits + `planEnd` renewal (Route B) | `WINDSURF_API_KEY` (`windsurf_api_key` from `devin auth login`) + `DEVIN_ORG_ID` | `app.devin.ai/api/{org}/billing/quota/usage` · `server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Second, find this exact anchor at the end of the Cursor subsection (lines 331–333):

````text
Missing credentials or failed requests render UNAVAILABLE with a non-secret reason.

## Running under WSL2 (or plain Linux)
````

Replace it with this exact block:

````text
Missing credentials or failed requests render UNAVAILABLE with a non-secret reason.

### Windsurf / Devin Desktop — CLI token and org id

Windsurf's card ships hidden (`shown: false`) and models current Devin plans:
Pro has daily + weekly caps, Max has weekly only (`hide_daily_quota: true`), and
legacy Enterprise plans can report `BILLING_STRATEGY_CREDITS` monthly credits.
The scraper never reads browser localStorage, cookie databases, SQLite, or Devin
CLI `credentials.toml` itself.

1. Run the official Devin CLI login once: `devin auth login`.
2. Open the Devin CLI `credentials.toml` file in a text editor, copy the value of
   `windsurf_api_key` (`devin-session-token$…`), and set both variables in
   `.env` (gitignored; never commit `.env`): `WINDSURF_API_KEY=<pasted value>`
   and `DEVIN_ORG_ID=<org slug or org_... / org-... id>` from the
   <https://app.devin.ai/> browser URL.

Bare `org_…`/`org-…` ids use `/api/organizations/<id>/billing/quota/usage` with
`x-cog-org-id`; bare slugs use `/api/org/<slug>/billing/quota/usage`. Only an HTTP
404 tries the alternate bare-id/slug path once — 401/403/429 never fall back or
retry, and never switch to another org.

Route A `GET https://app.devin.ai/api/<org>/billing/quota/usage` is the sole
daily/weekly source in MVP; its `daily_percentage`/`weekly_percentage` are
already **used** percent (2 means 2% used, not 98% remaining).
`hide_daily_quota`/`hide_weekly_quota` omit that optional row, malformed or
past-reset expected windows render UNAVAILABLE on that window id, and
`overage_balance` (USD dollars; `overage_balance_cents / 100` fallback) emits
`windsurf-overage` only when positive with `backup_enabled: true` and no monthly
reset. After Route A succeeds, Route B
`POST https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus`
sends the token in body `metadata.apiKey` (no `Authorization` header) best-effort
for legacy monthly credits (`usedPromptCredits / monthlyPromptCredits * 100`) and
`planEnd` monthly `renewal` — Route B remaining-percent fields never emit
daily/weekly bars, and a Route A 401/403 never falls back to Route B: the card
returns UNAVAILABLE advising `run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)`. CLI tokens persist until logout or revocation.

Restart the dashboard service (or refresh the card in the UI) and enable the
hidden Windsurf card in the Cards view if you want it on the dashboard.

## Running under WSL2 (or plain Linux)
````

**17c. Edit `AGENTS.md`.**

Find this exact anchor (end of Cursor bullet into start of Claude 429 bullet, lines 153–154):

```text
  inference endpoints, or leak key/JWT/cookie into reasons or notes.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

Replace it with this exact block (adds the new Windsurf quirk bullet between Cursor and Claude; leaves both neighbors intact):

```text
  inference endpoints, or leak key/JWT/cookie into reasons or notes.
- **Windsurf quotas come from Route A (`app.devin.ai`), with used-percent units.**
  `WINDSURF_API_KEY` (user pastes `windsurf_api_key` from `devin auth login` CLI
  `credentials.toml` into `.env` — scraper never reads `credentials.toml`) and
  `DEVIN_ORG_ID` are single-account env only (no `keyedAccounts`, never mix orgs
  on fallback). Route A `daily_percentage`/`weekly_percentage` are already USED %
  (never `100 - x`; Route B `*QuotaRemainingPercent` are remaining and never emit
  MVP daily/weekly rows). Route A is the sole daily/weekly source in MVP;
  `hide_daily_quota`/`hide_weekly_quota` omit that optional row, while malformed
  or past-reset expected windows emit `unavailableBucket` on that exact
  `windsurf-daily`/`windsurf-weekly` id. Bare `org_`/`org-` ids map to
  `organizations/<id>` + `x-cog-org-id`, bare slugs to `org/<slug>`; only HTTP 404
  tries `altPathSegment` once (never on 401/403/429, never a different org).
  `overage_balance` is USD dollars (`overage_balance_cents / 100` fallback),
  emitted as `windsurf-overage` only when positive with `backup_enabled: true`,
  `notes: "Rolls over; spent after included quota"`, and no monthly reset. Route B
  (`server.codeium.com` Connect JSON, token in body `metadata.apiKey` and no
  `Authorization` header) is best-effort after Route A succeeds for legacy
  `BILLING_STRATEGY_CREDITS` monthly credits and `planEnd` renewal — never mask a
  Route A 401/403 with Route B data. Total failure returns lone undeclared
  `windsurf-quota`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

- [ ] **Step 18: Run final verification gates, pre-commit secret scans, stage explicit paths, and commit**

1. Re-run all four verification gates (Global Constraint 16 — docs are in this task):

```bash
npx tsx --test --test-name-pattern="^windsurf" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
```
Expected: all four exit 0 (`fail 0`, `tsc --noEmit` clean, `cards:check OK`). Do NOT run `npm run ui:build` (no `src/ui/**` files changed).

2. Run the pre-commit secret scans on the exact diff against `HEAD` and on the new module BEFORE staging (`git diff HEAD` includes staged+unstaged changes vs `HEAD`; the first command filters to `+` added lines, so pre-existing `docs/setup.md:42,68` context lines are NOT scanned and never need editing). Expected: zero matched lines printed and `exit=1` from each grep pipeline.

```bash
git diff HEAD -U0 -- src/scraper/collect.ts config/cards/windsurf.json test/unit.test.ts .env.example docs/setup.md AGENTS.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
```
Expected output: `exit=1` only (zero grep match lines above it).

```bash
grep -nE "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/windsurf.ts; echo "exit=$?"
```
Expected output: `exit=1` only.

If either scan prints a matching line or exits with `exit=0`, STOP and remove the secret from that new file before continuing (never weaken the regex, never edit `docs/setup.md:42,68`, never commit a real credential).

3. Stage ONLY the seven explicit deliverable paths (never `git add .` or `git add -A`), verify staged list, and commit once:

```bash
git add src/scraper/providers/windsurf.ts src/scraper/collect.ts config/cards/windsurf.json test/unit.test.ts .env.example docs/setup.md AGENTS.md
git diff --cached --stat
git commit -m "feat(scraper): add Windsurf daily/weekly and legacy credit quotas"
```
Expected: `git diff --cached --stat` lists ONLY those 7 files (`src/scraper/providers/windsurf.ts`, `src/scraper/collect.ts`, `config/cards/windsurf.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`); `git commit` succeeds with exit 0. Do NOT push, do NOT restart the Windows service, do NOT touch `.env` or `data/`.
