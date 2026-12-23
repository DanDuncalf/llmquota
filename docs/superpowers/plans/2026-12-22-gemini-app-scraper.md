# Gemini App Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the consumer Gemini web app card `gemini-app` (`shown: false`) and its stateless cookie-based scraper over `UsagePageQuery` GraphQL GET on `https://gemini.google.com[/u/N]/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery`, reporting the 5-hour and weekly compute pools (0–1 `percentageUsed` fraction × 100) with exact non-secret failure reasons, 13 deterministic unit tests covering all six WP-06 matrix items plus secret-reflection hardening, registration as `SCRAPERS['gemini-app']` only, and truthful `.env.example` / `docs/setup.md` / `AGENTS.md` / `docs/cards.md` docs in one commit.

**Architecture:** One self-contained module `src/scraper/providers/gemini-app.ts` exports two pure functions (`parseGeminiUsageGraphql(text, nowMs)` and `buildGeminiUsageUrl(accountIndex)`) and a never-throwing async wrapper `scrapeGeminiApp(deps?: GeminiAppScraperDeps)` over raw `fetch` text (`deps.fetch ?? ((input, init) => globalThis.fetch(input, init))`), never `httpJsonMeta` (which runs `JSON.parse` on the anti-XSSI `)]}'` body). The parser strips `)]}'`, parses a single object or multi-chunk `@defer` array, searches plan `getUsageInfo` paths across all viewers (`if_can_see_usage_limits.rpcs.getUsageInfo` first pass, then `viewer.rpcs.getUsageInfo` second pass, never `if_extra_usage_enabled`), and returns 1–2 raw `RawBucket` rows — always non-empty, with lone undeclared `gemini-app-usage` `unavailableBucket` on auth/shape/pool failure and exact declared-window `unavailableBucket` rows when a present pool's fraction or reset fails to parse. The wrapper requires trimmed `GEMINI_WEB_COOKIE` (0 fetch calls when blank), maps `GEMINI_WEB_ACCOUNT_INDEX` to `/u/N` URL and `Referer` (`${base}/usage`), stamps `account` ONLY from `GEMINI_WEB_LABEL`, sends `Cookie`/`Referer`/`Accept` with `redirect: 'manual'` and an `HTTP_TIMEOUT_MS` `AbortController`, and maps manual 3xx/401/403/429/other non-2xx to fixed strings without ever echoing cookie, location URL, body text, or error messages. Enrichment/gating stay downstream in `finalizeBuckets()`. Tests append to `test/unit.test.ts` reusing already-bound helpers and injecting both `fetch` and `env` (zero network calls, zero `.env` or browser-store reads).

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 (`CardSpecSchema`, `StateSchema`), global `fetch`/`Response`/`URL`/`URLSearchParams`/`AbortController`, `node:fs` via already-bound `kiroFs`, shared helpers from `src/scraper/providers/base.ts`, shared headroom helpers from `src/lib/availability.ts`.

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

**WP-06 Gemini App consumer-specific global constraints (binding on Task 15):**

- **Exact card identity and three-Google separation:** New shipped file `config/cards/gemini-app.json` has `id: "gemini-app"`, `label: "Gemini App"`, `company: "Google"`, `url: "https://gemini.google.com/usage"`, `website: "https://www.google.com"`, `palette: "sky"`, `order: 40`, `aliases: ["gemini app", "gemini web", "gemini advanced", "gemini.google.com"]`, `"shown": false`, `windows` = exactly `gemini-app-5h` (`label: "5h session"`, `kind: "five_hour"`, `tier: "rolling_window"`, `hours: 5`, `optional: true`, `display: "percent"`) and `gemini-app-weekly` (`label: "Weekly"`, `kind: "weekly"`, `tier: "periodic_fixed"`, `hours: 168`, `optional: true`, `display: "percent"`), `usage: {}`, exact spec `notes` and NO `billing` key. Never modify `config/cards/gemini.json` (Antigravity, `id: "gemini"`), `config/cards/google.json` (AI Studio, `id: "google"`) or `config/cards/moonshot.json`. Register ONLY `'gemini-app': scrapeGeminiApp` in `SCRAPERS` — never overwrite `'gemini'`, never add `'google'` or touch `'ollama'`.
- **Exact endpoint, query params and headers:** Single read-only GET to `buildGeminiUsageUrl(accountIndex)` built with `URLSearchParams` on base `https://gemini.google.com` (index 0, bare path) or `https://gemini.google.com/u/${accountIndex}` (index > 0) + `/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery`, `query_signature` = `'2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg='`, `variables` = JSON `{ g1Request: { entrypoints: ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER'] }, workspaceRequest: { recommendationsForSurfaceRequests: [] }, includeUsageLimits: true }`. Headers ONLY `{ Cookie: cookie, Referer: `${base}/usage`, Accept: '*/*' }` (`init` also has `method: 'GET'`, `redirect: 'manual'`, `signal` from `AbortController` with `HTTP_TIMEOUT_MS` timer cleared in `finally`). Cookie is sent ONLY in `Cookie` header to `gemini.google.com` — never in query params, never to `google.com` login hosts, never in any output string or console log. Never auto-follow a 3xx redirect (fetch count stays 1 on every failure path, no retries).
- **Env credential and account identity rules:** Env `deps.env ?? process.env`. Trimmed `GEMINI_WEB_COOKIE` blank/missing → return lone `gemini-app-usage` unavailable row with exact reason `'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools'` and ZERO fetch calls. Never read browser cookie DBs, DPAPI/App-Bound stores, `Local Storage`, `.env` directly (wrapper reads `process.env` only via default `deps.env`) or any local credential cache. `GEMINI_WEB_ACCOUNT_INDEX` parsed ONLY from string matching `/^\d+$/` after trim with `Number.isSafeInteger` (else `0` — default 0 bare origin path, never `/u/0`, never `NaN`); never iterate `/u/1..3` and never auto-switch slot on 401/403/redirect or GraphQL code 7/16. `account` on buckets is stamped ONLY from trimmed non-blank `GEMINI_WEB_LABEL` (on every returned row when set; omitted key entirely when unset) — NEVER stamp `'u/N'` or slot number into `account`. Pure parser never sets `account`.
- **Raw text fetch and XSSI/chunk parser scope (MVP exclusions):** Use `deps.fetch ?? ((input, init) => globalThis.fetch(input, init))` and `await res.text()` — NEVER `httpJsonMeta` or `httpJson` on the GraphQL response (they `JSON.parse` raw text before stripping `)]}'`). Strip `)]}'` prefix via `trimStart()` then `slice(4).trim()`, `JSON.parse` inside `try/catch`, accept top-level plain object as single chunk or array as multi-chunk list. Pure parser NEVER calls `Date.now()` or `resetSecondsFrom` (`reset_in_seconds` from passed `nowMs` only), never calls `enrichBucket`/`finalizeBuckets`, never throws on ANY input, and ALWAYS returns a non-empty array of 1–2 rows with unique `model_id`s and NO `renewal`. NO `batchexecute`, NO `jSf9Qc` fallback, NO `SAPISIDHASH`, NO `RotateCookies`, NO cookie-rotation persistence (`Set-Cookie` ignored; stateless static cookie — user re-pastes on expiry), NO inference/chat probing.
- **Plan pool selection, fraction math and failure matrix:** Read `getUsageInfo` ONLY from plan paths across collected `data.viewer` plain objects in chunk order: first pass `viewer.if_can_see_usage_limits.rpcs.getUsageInfo`, second pass `viewer.rpcs.getUsageInfo` — NEVER read `if_extra_usage_enabled` (AI-credit/overage pools). Map ONLY `GXU_FIVE_HOURLY` → `gemini-app-5h` (`window_label: '5h session'`, `tier_type: 'rolling_window'`, `limit_window_hours: 5`) and `GXU_WEEKLY` → `gemini-app-weekly` (`window_label: 'Weekly'`, `tier_type: 'periodic_fixed'`, `limit_window_hours: 168`); first pool of each target `poolType` wins, output fixed order `[5h, weekly]`, ignore all other `poolType`s and `remainingCredits`. `used_pct = roundPct(pctFrac * 100)` where `pctFrac = strictNumber(pool.percentageUsed)` must be finite in `0..1` (genuine `0` preserved; `null`/`undefined`/blank/NaN/out-of-range → unavailable row on THAT exact declared `model_id`, never measured `0%`). Reset from string `pool.gxu.windowRefreshesAt` via finite `Date.parse` → `resets_at = new Date(endMs).toISOString()`, `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))` (invalid/missing reset → unavailable row on THAT declared `model_id`, never invent `now + 5h`; never attach `renewal` from `windowRefreshesAt`). `subscriptionTier === 'TIER1'` sets `limit_label: 'Pro'` on plan rows; any other tier value omits `limit_label`. When neither target pool produces a row, return ONE lone undeclared `gemini-app-usage` placeholder so `reconcileCardWindows` passes it through unchanged.
- **Exact failure reason strings (never include cookie, body text, `location`, `err.message` or `errors[].message`):** Missing cookie → `'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools'`; viewer `status.rejectionReason === 'UNAUTHENTICATED'` → `'Gemini App session expired or unauthenticated — refresh GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools'`; GraphQL chunk `errors` item with `strictNumber(extensions.status.code)` `7` or `16` AND plan `getUsageInfo` absent/null/non-object → `'Gemini App returned UNAUTHENTICATED/PERMISSION_DENIED — check GEMINI_WEB_COOKIE or GEMINI_WEB_ACCOUNT_INDEX slot'`; invalid JSON / non-array-non-object top level / no viewers / missing plan `getUsageInfo` without auth code / non-finite `nowMs` → `'Gemini App response is not valid usage JSON or expected shape changed'`; `usageInfo` found but no target pool rows → `'Gemini App response had no 5h or weekly usage pools (shape changed)'`; pool percent invalid → `'Gemini App pool percentage missing or invalid in response'`; pool reset invalid → `'Gemini App pool reset time missing or invalid in response'`; placeholder rows use `model_id: 'gemini-app-usage'`, `provider: 'gemini-app'`, `display_name: 'Gemini App'`, `window_label: 'Usage'`, `tier_type: 'periodic_fixed'`. Wrapper 3xx `location` resolved via `new URL(loc, 'https://gemini.google.com')` (lowercased `hostname`/`pathname`): `hostname === 'accounts.google.com' || pathname.includes('servicelogin')` → `'Gemini App session expired (redirect to Google login) — refresh GEMINI_WEB_COOKIE'`; else `hostname.includes('google.') && pathname.startsWith('/sorry')` → `'Google verification challenge required — open gemini.google.com/usage in a browser'`; else `` `Gemini App redirect not followed (HTTP ${res.status})` `` (numeric status only). HTTP 429 → `'Gemini App rate limited (HTTP 429) — retry in ${sec}s'` when `parseRetryAfter(res.headers.get('retry-after'), atMs)` is finite `> 0`, else `'Gemini App rate limited (HTTP 429)'`. HTTP 401/403 → `` `Gemini App cookie rejected (HTTP ${res.status}) — refresh GEMINI_WEB_COOKIE` ``. Other non-2xx → `` `Gemini App request failed (HTTP ${res.status})` ``. `fetch` throw/abort/timeout or `res.text()` rejection or outer catch → `'Gemini App request failed or timed out'`.

---

## Plan Notes and Reconciliations

- **Task numbering and brief extraction:** WP-06 ships cohesively in ONE task: `### Task 15: Gemini App consumer scraper, new card, registration, and docs` ONLY. **Task 16 is `UNUSED`** — WP-06 contract and spec §2 explicitly exclude `batchexecute` `jSf9Qc` from MVP, so there is no second implementation task and NO `### Task 16` heading. All `##` sections (`Global Constraints`, `Plan Notes and Reconciliations`, `File Structure`) sit before Task 15; nothing non-task follows Task 15, so `task-brief PLAN 15` extracts cleanly (planner verified exit 0 and non-empty output) and `task-brief PLAN 16` exits 3.
- **Verified HEAD, baseline counts and `cards:check` numbers (HEAD `6de53ab`, branch `feat/quota-scrapers`):**
  - `npm test` at HEAD passes **146** tests. Adding **13** `gemini-app:` tests gives **159** total (`146 + 13 = 159`).
  - `src/scraper/collect.ts` `SCRAPERS` has **16** keys at HEAD (`anthropic`, `openai`, `gemini`, `moonshot`, `minimax`, `deepinfra`, `deepseek`, `qwen`, `openrouter`, `zai`, `github-copilot`, `cursor`, `windsurf`, `kiro`, `ollama-cloud`, `xai`); adding `'gemini-app'` brings it to **17**. `SCRAPERS` has NO `'google'` key and NO `'ollama'` key (both are scraperless templates); `SCRAPERS.gemini` is `scrapeGemini` (Antigravity / Code Assist OAuth). Note WP-04 and WP-05 added 15→16 scraper keys (`ollama-cloud` then `xai`); `docs/cards.md` prose was last updated by WP-04 to `15`/`31` (1-WP staleness from WP-05 per runbook 5.1 not touching `docs/cards.md`).
  - `config/cards` has **46** JSON files at HEAD; adding `config/cards/gemini-app.json` brings it to **47**. Verifying shipped files via `CardSpecSchema.parse`: **6 ship shown** (`anthropic`, `deepinfra`, `deepseek`, `gemini` — whose raw JSON omits `shown` so schema default `true` applies — `moonshot`, `openai`). After WP-06: **47 shipped cards = 17 scraper-backed + 30 hidden templates without a scraper (`47 = 17 + 30`)**, 6 shown unchanged, and all 30 no-scraper cards verified to have `shown: false` and `windows: []`.
  - Expected `npm run cards:check` output after WP-06 in a clean checkout (no user overrides): `cards: 47 (6 shown)` and exact row `  tmpl  gemini-app     Gemini App          2w  shipped`, ending `cards:check OK` (exit 0). On this machine's main checkout, gitignored user override `data/cards/github-copilot.json` sets `shown: true`, so local `cards:check` prints `cards: 47 (7 shown)` instead — assert the `cards: 47` prefix (not the parenthetical), the exact `gemini-app` `tmpl` row and `cards:check OK`.
- **Pre-existing collisions kept per spec/contract pins (recorded for final review triage — never edit other card files here):**
  - **`order: 40` tie with `moonshot`:** `config/cards/moonshot.json` has `order: 40` and `config/cards/gemini.json` has `order: 30`. WP-06 contract and spec §2 explicitly pin `order: 40` for `gemini-app` — KEEP `order: 40`. Verified `src/scripts/cards-check.ts` never fails on duplicate `order` (it checks only load errors and duplicate window ids); `CardSpecObjectSchema` comment says `order` ties fall back to label (`Gemini App` sorts before `Kimi` among ties). Do NOT edit `moonshot.json`.
  - **`'gemini app'` alias already on `google.json`:** `config/cards/google.json` (AI Studio card) already lists alias `"gemini app"` (alongside `"google ai"`). Spec §2 JSON and WP-06 pin exact aliases `["gemini app", "gemini web", "gemini advanced", "gemini.google.com"]` — KEEP those exact 4 aliases. Do NOT add `'google'`, `'google ai'` or `'google gemini'` (all three are in `gemini.json` aliases, and `'google ai'` is also in `google.json`). Do NOT edit `google.json` to remove its pre-existing `'gemini app'` — changing another card's join-key aliases is out of WP-06 scope. Verified `src/agent/providers.ts` `aliasMatches` is a loose multi-match predicate with no uniqueness error, and `cards:check` only fails on card load/duplicate window ids. Flag this pre-existing `'gemini app'` overlap to the controller for final review triage.
- **`docs/cards.md` table vs WP-06 ledger shorthand (contract line 510):** Ledger WP-06 prose says "local/coding group table add `Gemini App (gemini-app)`", but `docs/cards.md` lines 118–131 define that table as the **no-scraper hidden templates** and state every row has no `SCRAPERS` entry. Putting a scraper-backed card with 2 declared windows into that table would make both the table and the `All 30 cards ... have no SCRAPERS entry` sentence false, and break the 30-row group sum. Pin ONE consistent design: list `Gemini App (`gemini-app`)` in the **17 scraper-backed prose list**, REMOVE `Grok (`xai`)` from the coding table row (WP-05 added its scraper), leaving exactly 4 coding no-scraper entries (`Gemini (`google`)`, `Mistral (`mistral`)`, `Perplexity (`perplexity`)`, `Trae (`trae`)`) and groups `4 + 9 + 6 + 8 + 3 = 30`. Keep `Ollama Cloud` out of the table (it appears only in the scraper-backed list and the note explaining `ollama` vs `ollama-cloud`), replace `All 31 cards` with `All 30 cards` (and `31` prose counts with `30`), update counts to `47 = 17 + 30`, and replace the two-Google paragraph with the three-Google paragraph plus current remaining roadmap items (Perplexity, Trae and llama.cpp/local runtimes — Grok, Cursor, Windsurf, Kiro and Ollama Cloud now have scrapers).
- **Spec §2 vs WP-06 matrix shorthand reconciliations (one design in `Interfaces`, code and tests):**
  - **Explicit `display: "percent"`:** Spec §2 JSON omits `display` on the two windows (schema default is `'percent'` at `src/cards/spec.ts:70`). Pin explicit `"display": "percent"` in `config/cards/gemini-app.json` — identical parsed result, matches `toFileJson` canonical output and is asserted in tests.
  - **Pure parser always non-empty (1–2 rows):** Unlike Grok/Cursor parsers that return `[]` for wrapper mapping, `parseGeminiUsageGraphql` itself returns the undeclared `gemini-app-usage` `unavailableBucket` row for every auth/top-level/no-viewer/no-plan-`getUsageInfo`/empty-pool/non-finite-`nowMs`/exception failure. Wrapper returns parser rows as-is (plus `account` label stamp when set), never appends a second placeholder. Result `length` is always 1 (placeholder) or 1–2 (unique declared ids only). `reconcileCardWindows` (`src/scraper/cards.ts:75-94`) detects the undeclared `unavailable` row and returns `delivered` unchanged (element reference preserved), so `gemini-app-5h`/`gemini-app-weekly` are never synthesized on top.
  - **`optional: true` windows + partial malformed pools:** Both card windows are `optional: true` — an entirely absent pool type (e.g. workspace/free shape with only weekly pool) produces no row for that type and `reconcileCardWindows` does NOT synthesize it (`cards.ts:89` filters `!w.optional`). A PRESENT target pool whose `percentageUsed` or `windowRefreshesAt` is invalid DOES produce an `unavailableBucket` on that exact declared `model_id` (spec §0.2 rule 2: parse failure on expected window is never hidden by `optional`). When `rows.length === 0` (no target pool rows at all), return the lone `gemini-app-usage` placeholder (`NO_POOLS_REASON` when `getUsageInfo` was a plain object, `SHAPE_REASON` when `getUsageInfo` was absent/null/non-object and no code 7/16 error — with code 7/16 and missing `getUsageInfo` use `AUTH_CODE_REASON`).
  - **Viewer and `getUsageInfo` selection across chunks:** Collect every plain `chunk.data.viewer` object across ALL chunks in array order (never parse only chunk 0). Two-pass search: pass 1 scans all viewers in chunk order for plain non-array `viewer.if_can_see_usage_limits.rpcs.getUsageInfo`; only if none found, pass 2 scans all viewers in chunk order for plain non-array `viewer.rpcs.getUsageInfo`. So a plan `if_can_see_usage_limits` object in chunk 1 beats a generic `viewer.rpcs` object in chunk 0 (tested: 0.24 wins over 0.55), while chunk-1 `viewer.rpcs` fallback still works when chunk 0 has no plan object. `if_extra_usage_enabled` is NEVER read (not even to check existence) — fixture with ONLY `if_extra_usage_enabled` pools at `0.99` returns lone `gemini-app-usage` placeholder and never a `0.99`/`99` row.
  - **Auth error precedence and GraphQL `errors` codes:** Non-JSON, non-finite `nowMs` or zero viewers → `SHAPE_REASON` first. Among viewers, any `viewer.status.rejectionReason === 'UNAUTHENTICATED'` → `AUTH_EXPIRED_REASON` before pool parsing (explicit session rejection). Then plan `getUsageInfo` lookup: if not a plain object, GraphQL `errors` on ANY chunk containing an item with `strictNumber(item.extensions.status.code)` equal to `7` or `16` (numeric string `'7'`/`'16'` accepted by `strictNumber`, matching base helper convention) → `AUTH_CODE_REASON` (names `GEMINI_WEB_ACCOUNT_INDEX`, advises checking cookie or slot, never switches slot); without code 7/16 → `SHAPE_REASON`. If a valid plan `getUsageInfo` object IS present alongside code 7/16 `errors` (partial GraphQL response), parse its pools normally (spec line 429–430 scopes 7/16 slot/cookie hint to "with null `getUsageInfo`"). NEVER include `errors[].message`, `extensions.status.message` or any input substring in reasons.
  - **`subscriptionTier` mapping:** Only verified `'TIER1'` maps to `'Pro'`, set as `limit_label` on each emitted valid plan row (not `notes`). Any other `subscriptionTier` value (unverified enum strings like `'TIER0'`, `'TIER2_UNVERIFIED'`, non-strings or missing) omits `limit_label` and `notes` so unverified tier names and raw enum strings are never displayed and the literal substring `'Pro'` never appears in non-TIER1 plan output (spec lines 444–446 allow `'Pro'` only for verified mapping).
  - **Pool dedupe, order, fraction and `remainingCredits`:** Iterate `Array.isArray(usageInfo.pools) ? usageInfo.pools : []`; skip non-object items and any `poolType` other than `GXU_FIVE_HOURLY`/`GXU_WEEKLY`; first pool per `poolType` in array order wins (duplicate `GXU_FIVE_HOURLY` ignored, even if first is valid and second malformed). Emit in fixed target order `[5h, weekly]` regardless of input array order so `rows[0]` is always 5h when 5h is present. `pctFrac = strictNumber(pool.percentageUsed)` accepts finite numbers and non-blank numeric strings per `base.ts:184-189` (pinned reuse of shared helper) and rejects `null` (`strictNumber(null)` is `undefined`), `''`, NaN and infinities; additionally require `0 <= pctFrac <= 1`. Compute `used_pct = roundPct(pctFrac * 100)` (`0.24` → `24`, `0.4` → `40`, `0` → `0` preserved via `pctFrac !== undefined`/`pctFrac < 0` checks, never truthiness of fraction). `remainingCredits` is NEVER read. Plan rows pass `last_updated: new Date(nowMs).toISOString()` to `planWindowBucket` so parser output is deterministic from `nowMs` (`unavailableBucket` stamps its own `last_updated` internally in `base.ts:340`, which is fine — pure tests never assert wall-clock `last_updated` on unavailable rows).
  - **`windowRefreshesAt` string-ISO rule:** Read `asRec(pool.gxu)?.windowRefreshesAt`; require `typeof raw === 'string'` and `Number.isFinite(Date.parse(raw))` (epoch number strings like `'1766408400'` rejected by `Date.parse` or invalid — non-string epoch numbers explicitly rejected to avoid seconds-vs-ms ambiguity). Invalid/missing/null reset emits `POOL_RESET_REASON` `unavailableBucket` on that exact window's declared `model_id`, never fabricates `nowMs + 5h` or `nowMs + 7d`. Valid reset uses `new Date(endMs).toISOString()` and `Math.max(0, Math.round((endMs - nowMs) / 1000))` (never `resetSecondsFrom` — `base.ts:42` calls `Date.now()` internally). `iso5`/`isoW` built via `new Date(nowMs + ...).toISOString()` round-trip exact so matrix 1 asserts `resets_at === iso5`/`isoW` and `reset_in_seconds` `3600`/`86400`. Past resets keep `resets_at` and clamp `reset_in_seconds` to `0`. Never attach `renewal` (spec line 463: no verified Google One AI Pro/Ultra next-charge endpoint).
  - **`buildGeminiUsageUrl` and `Referer`:** Module constants (including `query_signature` value) stay unexported so runtime exports are exactly the 3 functions in `Interfaces`. Builder pins `const idx = Number.isInteger(accountIndex) && accountIndex >= 0 ? accountIndex : 0;` (handles `-1`, `1.5`, `NaN`, `Infinity` → 0, never throws). `URLSearchParams` form-encodes `/` as `%2F` and `=` as `%3D` so decoded `searchParams.get('query_signature')` equals exact signature with `/` and `=`. Path for `idx = 0` is `https://gemini.google.com/_/BardChatUi/...` (bare origin, NO `/u/0`); for `idx > 0` is `https://gemini.google.com/u/${idx}/_/BardChatUi/...`. Wrapper uses exact spec line 403/413 formula `base = \`https://gemini.google.com${accountIndex > 0 ? `/u/${accountIndex}` : ''}\`` and `Referer: \`${base}/usage\`` → index 0 `Referer` `'https://gemini.google.com/usage'`, index 2 `Referer` `'https://gemini.google.com/u/2/usage'` (reconciles any loose "base `/usage`" wording with spec's exact template). Env `GEMINI_WEB_ACCOUNT_INDEX` stricter parse `/^\d+$/` + `Number.isSafeInteger` (else `0`) keeps huge digit strings from becoming exponent notation (`'999999999999999999999999'` → `0`, never `/u/1e+24` path).
  - **Wrapper `nowMs`, cookie trim, `fetch` binding and timeout:** `const atMs = (deps?.nowMs ?? (() => Date.now()))();` is called ONCE per invocation (stored in `atMs`, reused for `parseRetryAfter(header, atMs)` and `parseGeminiUsageGraphql(text, atMs)`; never called again inside). `GEMINI_WEB_COOKIE` is `.trim()`med (so accidental surrounding spaces in `.env` never corrupt header matching). Default fetch is `(input, init) => globalThis.fetch(input, init)` so global `fetch` is always called with `globalThis` receiver (never unbound reference). `AbortController` timer `setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS)` (default 15s in `base.ts:85`, inside 10–15s GC band) is always cleared in inner `finally`. `res.text()` rejection is caught by outer `try/catch` and returns fixed `'Gemini App request failed or timed out'` (never `err.message`).
  - **Manual redirect `location` classification:** `redirect: 'manual'` is sent explicitly. For `res.status` in `300..399`, read `res.headers.get('location') ?? ''`, resolve with `new URL(loc, 'https://gemini.google.com')` inside `try/catch` (handles relative `/ServiceLogin` and `./ServiceLogin` against Gemini origin; unparseable `loc` leaves `targetHost`/`targetPath` `''` and falls into generic redirect reason), lowercase `hostname` and `pathname`. Order: login (`accounts.google.com` host OR `servicelogin` substring in path) first, then `/sorry` (`hostname.includes('google.') && pathname.startsWith('/sorry')`), else `` `Gemini App redirect not followed (HTTP ${res.status})` ``. `loc` itself is NEVER placed in reason/`notes` (query strings can carry tokens or reflected cookie). Status `0`/opaque responses that aren't in `300..399` fall through `!res.ok` to `` `Gemini App request failed (HTTP ${res.status})` ``.
  - **429 `Retry-After` via `parseRetryAfter`:** Reuse Foundation `parseRetryAfter(raw: string | null, nowMs: number)` (`base.ts:137-144` — handles integer seconds and HTTP-date, returns seconds or `undefined`) with explicit `atMs` (so HTTP-date test `atMs + 45s` is deterministic = 45s). Only finite `> 0` seconds produce the `— retry in ${sec}s` suffix; `0`, missing, negative or garbage header produce bare `'Gemini App rate limited (HTTP 429)'`. Never retry within the call (daemon's `SCRAPE_INTERVAL` minutes cadence spaces polls; minutes-cadence only per spec line 479 ToS note).
  - **Placeholder `unavailable` vs `used_pct: 0` and `StateSchema`:** `unavailableBucket` sets `capacity.used_pct: 0` with `unavailable: true` and `unavailable_reason`/`notes` = reason (`base.ts:335-343`) — never a measured plan row; `enrichBucket`/`finalizeBuckets` mark it cooled down and `bucketStatus` returns `'unavailable'`. `RawBucket` omits `waste_risk`/`routing_priority`/`waste_score`, so `StateSchema.safeParse` is run on `finalizeBuckets(rows, geminiAppSpecFor(card))` output (`StateSchema` requires `waste_risk` and `routing_priority` in `BucketSchema`). `accountHasHeadroom(spec, rows)` takes card spec as 1st arg and enriched `NormalizedQuotaBucket[]` as 2nd arg (`availability.ts:55-73`); `nextPickEligible(specFor, rows)` takes `(provider) => BucketSpec | undefined` callback (`availability.ts:141-152`). Stacking check: `five_hour` and `weekly` are distinct kinds, so `24%`/`40%` used gives `accountHasHeadroom(card, fin) === true`, while 5h `24%` with weekly `100%` fails the 10%-free-in-every-kind gate and `gateBlockedPlanWindows` (via `finalizeBuckets`) stamps both plan rows `routing_priority === 999` and `nextPickEligible` false for both. Note on matrix 2 partial unavailable 5h + valid weekly: `accountHasHeadroom` filters out `unavailable` rows (`availability.ts:59`), so tests assert unavailable status via `bucketStatus(enrichBucket(row))` and exact row flags rather than asserting headroom false on a filtered-out row.
- **Shared `test/unit.test.ts` bindings — verified at HEAD `6de53ab` (grep + runtime check):**
  - **Already bound — REUSE, never re-import or redeclare:** `test` (line 12), `assert` (13), `enrichBucket` (19), `bucketStatus` (22), `accountHasHeadroom` (31), `nextPickEligible` (33), type `NormalizedQuotaBucket` and `Provider` (74 — note line 1038 also re-imports `NormalizedQuotaBucket` as pre-existing baseline; leave alone), `scraperBase` (1334), `CardSpecSchema` (1651), `reconcileCardWindows` (1652), `finalizeBuckets` and `SCRAPERS` (1653), type `LoadedCard` (1654), `kiroFs` (`import * as kiroFs from 'node:fs';` line 3442) and `StateSchema` (3443). `BucketSpec` is bound at line 44 (`geminiAppSpecFor` uses explicit `(provider: Provider) => LoadedCard | undefined` return type matching `finalizeBuckets` parameter). We reuse `kiroFs` for reading card JSON — NO new `node:fs` import.
  - **New top-level bindings added by Step 1 (all verified ABSENT at HEAD `6de53ab`):** ONE import `import * as geminiAppMod from '../src/scraper/providers/gemini-app.js';` plus `interface GeminiAppCallRecord` and helpers/constants `geminiAppReasons`, `geminiAppNowMs`, `geminiAppInfo`, `geminiAppPlanViewer`, `geminiAppBody`, `geminiAppTestCard`, `geminiAppSpecFor`, `geminiAppFetchStub`, `geminiAppOkResponse`, `geminiAppAssertPlaceholder`, `geminiAppAssertStateSchema` (all `geminiApp`/`GeminiApp` prefixed). All 13 test names start with `'gemini-app: '`.
  - **Clean brand-new-module RED:** `geminiAppTestCard()` calls `kiroFs.readFileSync` inside its function body (called only inside `test(...)` bodies), never at module evaluation. Step 1 appends tests ONLY and does NOT edit `src/scraper/collect.ts` yet (its `'gemini-app'` entry and `gemini-app.js` import are deferred to Step 3 together with the module and card JSON). So `collect.ts` still loads cleanly at Step 2 and module evaluation of `test/unit.test.ts` fails solely on resolving `../src/scraper/providers/gemini-app.js` with `ERR_MODULE_NOT_FOUND` (valid brand-new-file RED per ledger §5 Stage A line 169).
  - **Typecheck scope and standalone test typecheck:** `tsconfig.json` `include` is `["src", "src/**/*.json"]`, so `npm run typecheck` (`tsc --noEmit`) checks `src/scraper/providers/gemini-app.ts` and `src/scraper/collect.ts`. `test/unit.test.ts` is type-stripped by `tsx` and has 8 pre-existing standalone-`tsc` errors at baseline lines 69, 71, 74, 1033, 1035, 1038, 1139, 2531 (verified by planner). Appending at EOF does not shift those line numbers; planner additionally ran strict standalone `tsc` on the appended file and confirmed the exact same 8 errors and **0 errors originating in lines > 5487**. In tests, type-only `import('../src/scraper/providers/base.js').RawBucket` expressions and `ProviderScraper` assignment add zero top-level import bindings.
- **`base.ts` helper signatures verified directly against source:**
  - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345`) — `reason` is required; sets `notes` and `unavailable_reason` to `reason`, `unavailable: true`, `capacity: { used_pct: 0, reset_in_seconds: 0, limit_label }`. No `resets_at` or `limit_window_hours` arg (not needed on unavailable rows).
  - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:419-455`) — accepts `'rolling_window'` and `'periodic_fixed'` in `tier_type` (`TierType` also includes `'metered'`); sets `used_pct` verbatim (pass `roundPct(...)`); **NO `renewal` arg and never pass or attach `renewal`**. Conditional spread `...(limitLabel !== undefined ? { limit_label: limitLabel } : {})` keeps `'limit_label' in capacity` false on non-`TIER1` rows.
  - `strictNumber`, `roundPct` (`Math.round(clamp(n,0,100)*10)/10` — rounds `pctFrac * 100` to 0.1), `parseRetryAfter` and `HTTP_TIMEOUT_MS` imported from `./base.js`; `httpJsonMeta`/`HttpError` are NOT imported by `gemini-app.ts` (raw `fetch` path never throws `HttpError`). `xai.ts` and other module-local constants (`GEMINI_APP_PROVIDER` etc.) are NOT exported; runtime exports are exactly `parseGeminiUsageGraphql`, `buildGeminiUsageUrl`, `scrapeGeminiApp` (plus type-only `GeminiAppScraperDeps` interface) — test 12 asserts `Object.keys(geminiAppMod).sort()` equals exactly those 3 names.
- **Live verification (controller-only AFTER Task 15 review is clean — NEVER run by implementer or unit tests):** Follow ledger §7 direct-call snippet (writes zero files, never touches `data/state.json`) with `WP_MODULE="./src/scraper/providers/gemini-app.ts"`, `WP_FN="scrapeGeminiApp"`, `WP_SECRET_VARS="GEMINI_WEB_COOKIE"` (note `src/env.js` imported by snippet loads `.env` in controller's own context — never paste or print cookie). Check `Boolean(process.env.GEMINI_WEB_COOKIE?.trim())` without printing it. If unset, run with child `GEMINI_WEB_COOKIE` unset to verify clean `unavailable` row with exact reason `set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools` and 0 network calls (`NO CREDENTIAL — unavailable path verified`). If set, a 401/403 or login redirect or GraphQL 7/16 code indicates static cookie expiry or wrong `GEMINI_WEB_ACCOUNT_INDEX` — report category/reason only, never paste cookie or `Set-Cookie` values, and never flip `gemini-app` `shown` to `true` automatically. Never hit `gemini.google.com` during planning, unit tests or replay.
- **Secret-scan pre-existing `sk-ant-sid` lines (verified at HEAD `6de53ab`):** `grep -n "sk-ant-sid" docs/setup.md` matches ONLY pre-existing Claude lines **46** (`CLAUDE_SESSION_KEY=sk-ant-sid01-...`) and **72** (`CLAUDE_SESSION_KEY=sk-ant-sid…`). NEVER edit those lines and NEVER run bare `grep sk-ant-sid docs/setup.md` as a pass/fail gate. Use added-lines-only `git diff HEAD -U0 ... | grep '^+'` on the 6 modified tracked files and full-file grep on the 2 new files; both expected `exit=1`. All fake cookies in tests (`'cookie-value-123'`, `'gemini-cookie-secret-abcdef'`) and fixture strings contain no listed secret patterns (planner verified all added lines and both new files match zero patterns).
- **Replay verification performed by planner (offline, fresh temp dir OUTSIDE repo under `%TEMP%` created via `git -c core.autocrlf=false archive HEAD` so LF bytes are pristine, junctioned `node_modules`, NO `.env` and NO network):** All test code, `gemini-app.ts` code, card JSON and `Edit` `old_string`/`new_string` blocks were extracted directly from this plan file and applied programmatically with `count(old_string) === 1` assertions (all 7 doc/code `Edit` pairs and the Step 1 anchor matched pristine files **exactly once** — including `docs/cards.md` old block byte-for-byte).
  - Step 2 RED (`npx --no-install tsx --test --test-name-pattern="^gemini-app:" test/unit.test.ts`, with `collect.ts` still untouched): exit `1`, `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<tmp>/src/scraper/providers/gemini-app.js' imported from <tmp>/test/unit.test.ts`, summary `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1`.
  - Step 4 GREEN: focused `ℹ tests 13`, `ℹ pass 13`, `ℹ fail 0` (exit 0); `npm test` `ℹ tests 159`, `ℹ pass 159`, `ℹ fail 0` (exit 0); `npm run typecheck` exit 0. Standalone strict `tsc` on modified `test/unit.test.ts` produced exactly the 8 pre-existing baseline errors at unchanged lines 69, 71, 74, 1033, 1035, 1038, 1139, 2531 and **0** errors in appended lines (`>5487`).
  - Step 8/9 final gates (after all doc edits): focused 13/13 pass, `npm test` 159/159 pass, `npm run typecheck` exit 0, `npm run cards:check` exit 0 printing `cards: 47 (6 shown)` in clean temp dir, exact line `  tmpl  gemini-app     Gemini App          2w  shipped` and `cards:check OK`. Cross-check script confirmed the 30 ids in the `docs/cards.md` no-scraper table equal the exact 30 `config/cards` ids without a `SCRAPERS` entry (`scraperKeys: 17`).
  - Secret regex scan on added lines of the 6 modified tracked files (via `git diff --no-index -U0` `+` lines vs HEAD blobs) plus full-file scan of the 2 new files found **0 matches**. `task-brief PLAN 15 <tmp-brief>` exited 0 with non-empty brief starting `### Task 15:` and `task-brief PLAN 16 <tmp-brief>` exited `3`. Temp directory and `node_modules` junction were removed cleanly (junction unlinked before recursive delete; repo `node_modules` verified intact) and the external runner script was deleted. Zero commits or `git add` were run in the real repo; repo `git status --short` showed only this untracked plan file.

## File Structure

- Create `config/cards/gemini-app.json` — new hidden consumer Gemini App card (`id: "gemini-app"`, `label: "Gemini App"`, `shown: false`, palette `sky`, order `40`, exact 4 aliases, 2 optional percent windows `gemini-app-5h`/`gemini-app-weekly`, spec `notes`, `usage: {}`, no `billing`).
- Create `src/scraper/providers/gemini-app.ts` — pure `parseGeminiUsageGraphql(text, nowMs)` and `buildGeminiUsageUrl(accountIndex)` plus `GeminiAppScraperDeps` and never-throwing `scrapeGeminiApp(deps?)` wrapper over raw `fetch` text with fixed non-secret reasons and undeclared `gemini-app-usage` placeholder.
- Modify `src/scraper/collect.ts` — add `scrapeGeminiApp` import after `scrapeXai` import and `'gemini-app': scrapeGeminiApp` entry after `'xai'` in `SCRAPERS` (existing `'gemini'` Antigravity entry untouched).
- Modify `test/unit.test.ts` — append ONE fresh namespace import (`geminiAppMod`), `geminiApp*`/`GeminiApp*` helpers, and 13 `test('gemini-app: ...')` tests covering all 6 WP-06 matrix items, reconciliation, `finalizeBuckets`/`StateSchema`/headroom gating, secret-reflection hygiene, card spec and `SCRAPERS` registration.
- Modify `.env.example` — blank `GEMINI_WEB_COOKIE=`, `GEMINI_WEB_ACCOUNT_INDEX=`, `GEMINI_WEB_LABEL=` after Grok block before Qwen with DevTools copy, cookie contents/`OSID`, rotation/DBSC, slot index and label instructions.
- Modify `docs/setup.md` — `gemini-app` row in credential table after `xai` row and `### Gemini App (consumer web) — manual cookie from gemini.google.com/usage` subsection after Antigravity section before `### Qwen` distinguishing all three Google cards.
- Modify `AGENTS.md` — Gemini App quirk bullet inserted between Grok bullet and Claude 429 bullet (full-line anchors, `usage_pulse` Antigravity `gemini` attribution rule left untouched).
- Modify `docs/cards.md` — Starter library counts `47 = 17 + 30`, 17 scraper-backed prose list including Grok and Gemini App, 4+9+6+8+3 = 30 no-scraper table (Grok removed, Gemini App not added), `All 30 cards` wording, three-Google paragraph and current roadmap sentence.

---

### Task 15: Gemini App consumer scraper, new card, registration, and docs

**Files:**
- Create: `config/cards/gemini-app.json` (Step 3 — complete new card JSON; `"shown": false`, no `billing`)
- Create: `src/scraper/providers/gemini-app.ts` (Step 3 — complete module written in one `Write`)
- Modify: `src/scraper/collect.ts:27,52` (Step 3 — import `scrapeGeminiApp` from `./providers/gemini-app.js` after `scrapeXai` import, and `'gemini-app': scrapeGeminiApp` after `'xai'` in `SCRAPERS`; never touch `'gemini'`)
- Test: `test/unit.test.ts` (Step 1 — append complete block at EOF after line 5487; `collect.ts` NOT modified in Step 1)
- Modify: `.env.example:130-133` (Step 5 — Gemini App env block after `GROK_HOME=` and before Qwen header, full-line anchors)
- Modify: `docs/setup.md:30-31,227` (Step 6 — `gemini-app` credential table row after `xai` row before `qwen` row, and Gemini App subsection inserted immediately before `### Qwen — no public quota endpoint` line, verbatim full-line anchors)
- Modify: `AGENTS.md:229-233` (Step 7 — Gemini App quirk bullet after Grok bullet and before Claude 429 bullet, full-line anchors)
- Modify: `docs/cards.md:109-146` (Step 8 — Starter library block replaced with exact new counts, 30-template table and three-Google paragraph; full old/new blocks given byte-exact)

**Interfaces:**
- Consumes (all verified in current repo at HEAD `6de53ab`):
  - From `src/scraper/providers/base.ts` (imported by `gemini-app.ts`):
    - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:419-455` — `tier_type` accepts `'rolling_window'` and `'periodic_fixed'`; NO `renewal` arg).
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345` — sets `unavailable: true`, `unavailable_reason` and `notes` = `reason`, `used_pct: 0` placeholder).
    - `roundPct(n: number): number` (`base.ts:31-33`), `strictNumber(raw: unknown): number | undefined` (`base.ts:184-189`), `parseRetryAfter(raw: string | null, nowMs?: number): number | undefined` (`base.ts:137-144`), `HTTP_TIMEOUT_MS: number` (`base.ts:85`). Type `RawBucket` (`base.ts:12-15`). Do NOT import or call `httpJsonMeta`, `httpJson`, `resetSecondsFrom`, `enrichBucket`, `keyedAccounts` or `failBuckets` in `gemini-app.ts`.
  - Used in tests via already-bound identifiers (no re-import): `test`, `assert`, `enrichBucket`, `bucketStatus`, `accountHasHeadroom(spec, rows)`, `nextPickEligible(specFor, rows)`, `CardSpecSchema`, `reconcileCardWindows(card, delivered)`, `finalizeBuckets(raw, specFor)`, `SCRAPERS`, type `LoadedCard`, type `Provider`, type `NormalizedQuotaBucket`, `kiroFs`, `StateSchema`.
  - `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined): NormalizedQuotaBucket[]` (`src/scraper/collect.ts:91-98`); `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]` (`src/scraper/cards.ts:75-94`); `accountHasHeadroom(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): boolean` and `nextPickEligible(specFor: (provider: Provider) => BucketSpec | undefined, buckets: NormalizedQuotaBucket[]): (b: NormalizedQuotaBucket) => boolean` (`src/lib/availability.ts:55-73,141-152`); `StateSchema` (`src/types/state-schema.ts:140-149`); `CardSpecSchema` (`src/cards/spec.ts:158`, defaults `shown: true` when raw JSON omits it and `display: 'percent'` on windows).
- Produces (exact public surface of new file `src/scraper/providers/gemini-app.ts` — type-only interface plus 3 runtime exports; NO default export and NO other runtime exports; `'gemini-app': scrapeGeminiApp` registered in `SCRAPERS`):
  - `export interface GeminiAppScraperDeps { fetch?: typeof globalThis.fetch; env?: NodeJS.ProcessEnv; nowMs?: () => number }` — `fetch` defaults to `(input, init) => globalThis.fetch(input, init)` (bound to `globalThis`), `env` defaults to `process.env`, `nowMs` defaults to `() => Date.now()` (wrapper only).
  - `export function parseGeminiUsageGraphql(text: string, nowMs: number): RawBucket[]` — pure parser for full raw GraphQL body (with or without `)]}'` prefix; top-level array of chunks or single plain object). ALWAYS returns a non-empty array of 1 or 2 `RawBucket` rows with unique `model_id`s, `provider: 'gemini-app'`, `display_name: 'Gemini App'`, no `account`, no `renewal`, no enrichment fields, and never throws. Returns lone undeclared `gemini-app-usage` `unavailableBucket` (`tier_type: 'periodic_fixed'`, `window_label: 'Usage'`) on auth/top-level/shape/empty-pool failure per pinned reason strings, and per-window declared `model_id` unavailable rows for present-but-malformed pool fractions/resets.
  - `export function buildGeminiUsageUrl(accountIndex: number): string` — pure `URLSearchParams` GET URL builder. `idx = Number.isInteger(accountIndex) && accountIndex >= 0 ? accountIndex : 0`: `idx === 0` → path `/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery` on `https://gemini.google.com`; `idx > 0` → path `/u/${idx}/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery`. Exact `query_signature` and `variables` per spec §2.
  - `export async function scrapeGeminiApp(deps?: GeminiAppScraperDeps): Promise<RawBucket[]>` — zero-arg callable (`scrapeGeminiApp()` assignable to `ProviderScraper = () => Promise<RawBucket[]>`), never throws, never mutates `data/state.json`, never writes files or cookies, registered ONLY as `'gemini-app': scrapeGeminiApp` in `src/scraper/collect.ts`.

- [ ] **Step 1: Write the failing Gemini App tests (append complete block to `test/unit.test.ts`)**

Append at the END of `test/unit.test.ts` (currently **5487 lines** at HEAD `6de53ab`), immediately after the final 5 lines of `test('grok: pure parser envelope, period selection, duration bands, past reset clamp and registration', ...)`. Use `Edit` with `old_string` = the exact 5-line anchor below (verified to occur **exactly once** in `test/unit.test.ts`) and `new_string` = that exact `old_string` + one blank line + the entire TypeScript block below. Only new top-level import is `geminiAppMod`; every other identifier (`test`, `assert`, `enrichBucket`, `bucketStatus`, `accountHasHeadroom`, `nextPickEligible`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `kiroFs`, `StateSchema`, types `LoadedCard`/`Provider`/`NormalizedQuotaBucket`) is already bound earlier in the file — do NOT re-import or redeclare any of them. Do NOT edit `src/scraper/collect.ts`, create card JSON or create `gemini-app.ts` in this step (keeps Step 2 RED a clean module-resolution failure, not `ENOENT` on card JSON).

Anchor (`old_string`):
```ts
  const viaRegistry = await grokMod.scrapeXai({ fetchJson: mock.fetchJson, env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-reg' }, nowMs: () => nowMs });
  assert.equal(viaRegistry.length, 1);
  assert.equal(viaRegistry[0].provider, 'xai');
  assert.equal('waste_risk' in viaRegistry[0], false, 'wrapper returns raw buckets without enrichBucket');
  assert.equal(viaRegistry[0].account, undefined);
});
```

Block to append after one blank line:
```ts
// -----------------------------------------------------------------------------
// WP-06 Gemini App consumer (gemini-app): GraphQL usage pools, URL and transport
// -----------------------------------------------------------------------------

import * as geminiAppMod from '../src/scraper/providers/gemini-app.js';

interface GeminiAppCallRecord {
  url: string;
  init?: RequestInit;
}

const geminiAppReasons = {
  missingCookie: 'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools',
  shape: 'Gemini App response is not valid usage JSON or expected shape changed',
  noPools: 'Gemini App response had no 5h or weekly usage pools (shape changed)',
  authExpired:
    'Gemini App session expired or unauthenticated — refresh GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools',
  authCode:
    'Gemini App returned UNAUTHENTICATED/PERMISSION_DENIED — check GEMINI_WEB_COOKIE or GEMINI_WEB_ACCOUNT_INDEX slot',
  poolPct: 'Gemini App pool percentage missing or invalid in response',
  poolReset: 'Gemini App pool reset time missing or invalid in response',
  requestFailed: 'Gemini App request failed or timed out',
  redirectLogin: 'Gemini App session expired (redirect to Google login) — refresh GEMINI_WEB_COOKIE',
  redirectChallenge: 'Google verification challenge required — open gemini.google.com/usage in a browser',
} as const;

function geminiAppNowMs(): number {
  return Date.parse('2026-12-22T12:00:00.000Z');
}

function geminiAppInfo(
  fivePct: unknown,
  weekPct: unknown,
  fiveReset?: unknown,
  weekReset?: unknown,
): Record<string, unknown> {
  const nowMs = geminiAppNowMs();
  return {
    subscriptionTier: 'TIER1',
    pools: [
      {
        poolType: 'GXU_FIVE_HOURLY',
        percentageUsed: fivePct,
        remainingCredits: 37,
        gxu: {
          windowRefreshesAt: fiveReset === undefined ? new Date(nowMs + 3_600_000).toISOString() : fiveReset,
        },
      },
      {
        poolType: 'GXU_WEEKLY',
        percentageUsed: weekPct,
        remainingCredits: 999,
        gxu: {
          windowRefreshesAt: weekReset === undefined ? new Date(nowMs + 86_400_000).toISOString() : weekReset,
        },
      },
    ],
  };
}

function geminiAppPlanViewer(info: unknown, extraInfo?: unknown): Record<string, unknown> {
  return {
    if_can_see_usage_limits:
      info === undefined ? {} : { rpcs: { getUsageInfo: info } },
    ...(extraInfo !== undefined
      ? { if_extra_usage_enabled: { rpcs: { getUsageInfo: extraInfo } } }
      : {}),
  };
}

function geminiAppBody(chunks: unknown, xssi = true): string {
  return (xssi ? ")]}'\n\n" : '') + JSON.stringify(chunks);
}

function geminiAppTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/gemini-app.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/gemini-app.json',
  };
}

function geminiAppSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'gemini-app' ? card : undefined);
}

function geminiAppFetchStub(
  respond: (url: string, init?: RequestInit) => Response | Promise<Response>,
): { fetch: typeof globalThis.fetch; calls: GeminiAppCallRecord[] } {
  const calls: GeminiAppCallRecord[] = [];
  const fetchImpl = (async (input: unknown, init?: RequestInit) => {
    const url =
      typeof input === 'string'
        ? input
        : input instanceof URL
          ? input.href
          : (input as Request).url;
    calls.push({ url, init });
    return respond(url, init);
  }) as typeof globalThis.fetch;
  return { fetch: fetchImpl, calls };
}

function geminiAppOkResponse(): Response {
  const body = geminiAppBody([
    { data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4)) } },
  ]);
  return new Response(body, {
    status: 200,
    headers: { 'content-type': 'application/json; charset=UTF-8' },
  });
}

function geminiAppAssertPlaceholder(
  rows: Array<import('../src/scraper/providers/base.js').RawBucket>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  const b = rows[0];
  assert.equal(b.model_id, 'gemini-app-usage');
  assert.equal(b.provider, 'gemini-app');
  assert.equal(b.display_name, 'Gemini App');
  assert.equal(b.window_label, 'Usage');
  assert.equal(b.tier_type, 'periodic_fixed');
  assert.equal(b.unavailable, true);
  assert.ok(!['gemini-app-5h', 'gemini-app-weekly'].includes(b.model_id));
  if (expectedReason !== undefined) {
    assert.equal(b.unavailable_reason, expectedReason);
  } else {
    assert.ok((b.unavailable_reason ?? '').length > 0);
  }
}

function geminiAppAssertStateSchema(buckets: NormalizedQuotaBucket[], nowMs: number): void {
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets,
  });
  assert.equal(parsed.success, true, parsed.success ? '' : JSON.stringify(parsed.error.issues));
}

test('gemini-app: matrix 1 multi-chunk @defer XSSI maps fractions, resets, Pro tier, StateSchema and headroom', () => {
  const nowMs = geminiAppNowMs();
  const iso5 = new Date(nowMs + 3_600_000).toISOString();
  const isoW = new Date(nowMs + 86_400_000).toISOString();
  const info = geminiAppInfo(0.24, 0.4, iso5, isoW);
  const text =
    ")]}'\n\n" +
    JSON.stringify([
      { data: { viewer: { if_can_see_usage_limits: { rpcs: {} }, name: 'deferred-first-chunk' } } },
      { data: { viewer: { if_can_see_usage_limits: { rpcs: { getUsageInfo: info } } } } },
    ]);

  const rows = geminiAppMod.parseGeminiUsageGraphql(text, nowMs);
  assert.equal(rows.length, 2);
  const [r5, rw] = rows;
  assert.equal(r5.model_id, 'gemini-app-5h');
  assert.equal(r5.provider, 'gemini-app');
  assert.equal(r5.display_name, 'Gemini App');
  assert.equal(r5.window_label, '5h session');
  assert.equal(r5.tier_type, 'rolling_window');
  assert.equal(r5.capacity.used_pct, 24);
  assert.equal(r5.capacity.limit_window_hours, 5);
  assert.equal(r5.capacity.resets_at, iso5);
  assert.equal(r5.capacity.reset_in_seconds, 3600);
  assert.equal(r5.capacity.limit_label, 'Pro');
  assert.equal(r5.unavailable, undefined);

  assert.equal(rw.model_id, 'gemini-app-weekly');
  assert.equal(rw.window_label, 'Weekly');
  assert.equal(rw.tier_type, 'periodic_fixed');
  assert.equal(rw.capacity.used_pct, 40);
  assert.equal(rw.capacity.limit_window_hours, 168);
  assert.equal(rw.capacity.resets_at, isoW);
  assert.equal(rw.capacity.reset_in_seconds, 86400);
  assert.equal(rw.capacity.limit_label, 'Pro');

  for (const b of rows) {
    assert.equal(b.account, undefined);
    assert.equal('account' in b, false);
    assert.equal('renewal' in b, false);
    assert.equal('waste_risk' in b, false);
    assert.equal('routing_priority' in b, false);
    assert.equal('waste_score' in b, false);
  }

  const card = geminiAppTestCard();
  const rec = reconcileCardWindows(card, rows);
  assert.equal(rec.length, 2);
  assert.deepEqual(rec, rows);
  assert.equal(rec[0] === rows[0], true);
  assert.equal(rec[1] === rows[1], true);
  const fin = finalizeBuckets(rec, geminiAppSpecFor(card));
  geminiAppAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);
  const eligible = nextPickEligible(geminiAppSpecFor(card), fin);
  assert.ok(fin.every((b) => eligible(b)));

  const otherTier = geminiAppInfo(0.24, 0.4, iso5, isoW);
  otherTier.subscriptionTier = 'TIER2_UNVERIFIED';
  const otherRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(otherTier) } }]),
    nowMs,
  );
  assert.equal(otherRows.length, 2);
  for (const b of otherRows) assert.equal(b.capacity.limit_label, undefined);
  assert.equal(JSON.stringify(otherRows).includes('Pro'), false);

  const missingTier = geminiAppInfo(0.24, 0.4, iso5, isoW);
  delete missingTier.subscriptionTier;
  assert.equal(
    geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: missingTier } } } }]),
      nowMs,
    )[0].capacity.limit_label,
    undefined,
  );

  const pastReset = geminiAppInfo(0.24, 0.4, new Date(nowMs - 60_000).toISOString(), isoW);
  const pastRow = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(pastReset) } }]),
    nowMs,
  )[0];
  assert.equal(pastRow.capacity.reset_in_seconds, 0);
  assert.equal(pastRow.capacity.resets_at, new Date(nowMs - 60_000).toISOString());
});

test('gemini-app: matrix 2 genuine zero, null and out-of-range percent emit exact declared rows without fabricated 0%', () => {
  const nowMs = geminiAppNowMs();
  const card = geminiAppTestCard();

  const zeroRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(0, 0.4)) } }]),
    nowMs,
  );
  assert.equal(zeroRows.length, 2);
  assert.equal(zeroRows[0].model_id, 'gemini-app-5h');
  assert.equal(zeroRows[0].unavailable, undefined);
  assert.equal(zeroRows[0].capacity.used_pct, 0);
  assert.equal(zeroRows[1].capacity.used_pct, 40);

  const nullRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(null, 0.4)) } }]),
    nowMs,
  );
  assert.equal(nullRows.length, 2);
  assert.equal(nullRows[0].model_id, 'gemini-app-5h');
  assert.equal(nullRows[0].unavailable, true);
  assert.equal(nullRows[0].unavailable_reason, geminiAppReasons.poolPct);
  assert.equal(nullRows[0].notes, geminiAppReasons.poolPct);
  assert.equal(bucketStatus(enrichBucket(nullRows[0])), 'unavailable');
  assert.equal(nullRows[1].model_id, 'gemini-app-weekly');
  assert.equal(nullRows[1].unavailable, undefined);
  assert.equal(nullRows[1].capacity.used_pct, 40);
  assert.deepEqual(reconcileCardWindows(card, nullRows), nullRows);
  geminiAppAssertStateSchema(finalizeBuckets(nullRows, geminiAppSpecFor(card)), nowMs);

  for (const bad of [null, undefined, '', 'bad', -0.01, 1.01, Number.NaN, Number.POSITIVE_INFINITY, {}, []]) {
    const r = geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(bad, 0.4)) } }]),
      nowMs,
    );
    assert.equal(r.length, 2, `bad fraction ${String(bad)} still returns sibling weekly`);
    assert.equal(r[0].model_id, 'gemini-app-5h');
    assert.equal(r[0].unavailable, true);
    assert.equal(r[0].unavailable_reason, geminiAppReasons.poolPct);
    assert.equal(r[1].model_id, 'gemini-app-weekly');
    assert.equal(r[1].unavailable, undefined);
    assert.equal(r[1].capacity.used_pct, 40);
  }

  const stringFrac = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo('0.25', 0.5)) } }]),
    nowMs,
  );
  assert.equal(stringFrac[0].capacity.used_pct, 25);
  assert.equal(stringFrac[1].capacity.used_pct, 50);

  const drainedWeekly = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 1)) } }]),
    nowMs,
  );
  assert.equal(drainedWeekly.every((b) => b.unavailable !== true), true);
  const finFull = finalizeBuckets(drainedWeekly, geminiAppSpecFor(card));
  geminiAppAssertStateSchema(finFull, nowMs);
  assert.equal(accountHasHeadroom(card, finFull), false);
  assert.ok(finFull.every((b) => b.routing_priority === 999));
  const eligibleFull = nextPickEligible(geminiAppSpecFor(card), finFull);
  assert.ok(finFull.every((b) => !eligibleFull(b)));
});

test('gemini-app: matrix 3 ignores if_extra_usage_enabled, uses plan paths in priority order and viewer.rpcs fallback', () => {
  const nowMs = geminiAppNowMs();
  const extraInfo = geminiAppInfo(0.99, 0.99);

  const planFirst = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      {
        data: {
          viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4), extraInfo),
        },
      },
    ]),
    nowMs,
  );
  assert.equal(planFirst.length, 2);
  assert.deepEqual(planFirst.map((b) => b.capacity.used_pct), [24, 40]);
  assert.equal(planFirst.some((b) => b.capacity.used_pct === 99), false);

  const fallbackViewer: Record<string, unknown> = {
    if_can_see_usage_limits: { rpcs: { getUsageInfo: null } },
    rpcs: { getUsageInfo: geminiAppInfo(0.24, 0.4) },
    if_extra_usage_enabled: { rpcs: { getUsageInfo: extraInfo } },
  };
  const fallbackRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: fallbackViewer } }]),
    nowMs,
  );
  assert.equal(fallbackRows.length, 2);
  assert.deepEqual(fallbackRows.map((b) => b.capacity.used_pct), [24, 40]);

  const extraOnly = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { data: { viewer: { if_extra_usage_enabled: { rpcs: { getUsageInfo: extraInfo } } } } },
    ]),
    nowMs,
  );
  geminiAppAssertPlaceholder(extraOnly, geminiAppReasons.shape);
  assert.equal(extraOnly.some((b) => b.capacity.used_pct === 99), false);

  const crossPriority = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { data: { viewer: { rpcs: { getUsageInfo: geminiAppInfo(0.55, 0.55) } } } },
      { data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4), extraInfo) } },
    ]),
    nowMs,
  );
  assert.deepEqual(crossPriority.map((b) => b.capacity.used_pct), [24, 40]);

  const crossFallback = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { data: { viewer: { if_can_see_usage_limits: {} } } },
      { data: { viewer: { rpcs: { getUsageInfo: geminiAppInfo(0.24, 0.4) } } } },
    ]),
    nowMs,
  );
  assert.deepEqual(crossFallback.map((b) => b.capacity.used_pct), [24, 40]);

  const arrayUsageInfo = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: [geminiAppInfo(0.24, 0.4)] } } } }]),
    nowMs,
  );
  geminiAppAssertPlaceholder(arrayUsageInfo, geminiAppReasons.shape);
});

test('gemini-app: matrix 4 unauthenticated viewer and GraphQL 7/16 errors emit lone placeholder with slot hint and no leak', () => {
  const nowMs = geminiAppNowMs();
  const card = geminiAppTestCard();
  const cookie = 'gemini-cookie-secret-abcdef';

  const rejectedViewer = geminiAppPlanViewer(geminiAppInfo(0.24, 0.4));
  rejectedViewer.status = { rejectionReason: 'UNAUTHENTICATED' };
  const rejected = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: rejectedViewer } }]),
    nowMs,
  );
  geminiAppAssertPlaceholder(rejected, geminiAppReasons.authExpired);
  assert.equal(bucketStatus(enrichBucket(rejected[0])), 'unavailable');
  const recRejected = reconcileCardWindows(card, rejected);
  assert.equal(recRejected.length, 1);
  assert.equal(recRejected[0] === rejected[0], true);

  const code16Body = geminiAppBody([
    {
      data: { viewer: { rpcs: { getUsageInfo: null } } },
      errors: [
        {
          message: `reflected message containing ${cookie}`,
          extensions: { status: { code: 16, message: cookie } },
        },
      ],
    },
  ]);
  const code16 = geminiAppMod.parseGeminiUsageGraphql(code16Body, nowMs);
  geminiAppAssertPlaceholder(code16, geminiAppReasons.authCode);
  assert.ok(code16[0].unavailable_reason!.includes('GEMINI_WEB_ACCOUNT_INDEX'));
  assert.ok(code16[0].unavailable_reason!.includes('UNAUTHENTICATED'));
  assert.equal(JSON.stringify(code16).includes(cookie), false);
  const rec16 = reconcileCardWindows(card, code16);
  assert.equal(rec16.length, 1);
  assert.equal(rec16[0] === code16[0], true);

  const code7LaterChunk = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      { errors: [{ extensions: { status: { code: '7' } } }] },
      { data: { viewer: {} } },
    ]),
    nowMs,
  );
  geminiAppAssertPlaceholder(code7LaterChunk, geminiAppReasons.authCode);

  const code7WithValidPools = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      {
        data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4)) },
        errors: [{ extensions: { status: { code: 7 } } }],
      },
    ]),
    nowMs,
  );
  assert.deepEqual(code7WithValidPools.map((b) => b.capacity.used_pct), [24, 40]);

  const nonAuthErrorNoPools = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([
      {
        data: { viewer: {} },
        errors: [{ message: cookie, extensions: { status: { code: 13 } } }],
      },
    ]),
    nowMs,
  );
  geminiAppAssertPlaceholder(nonAuthErrorNoPools, geminiAppReasons.shape);
  assert.equal(JSON.stringify(nonAuthErrorNoPools).includes(cookie), false);
});

test('gemini-app: parser never throws on bad XSSI, HTML, primitives, missing viewer/pools and non-finite nowMs', () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'gemini-cookie-secret-abcdef';
  const weirdTexts = [
    '',
    '   \n\t',
    ")]}'",
    `)]}'\n\n{broken-json-${cookie}`,
    `<html><body>ServiceLogin ${cookie}</body></html>`,
    'null',
    '{}',
    '[]',
    '42',
    'true',
    '"just a string"',
    '[null, 1, "x", [], {}]',
    JSON.stringify({ data: { viewer: null } }),
    JSON.stringify({ data: null }),
    JSON.stringify({ data: { viewer: {} } }),
    JSON.stringify([{ data: { viewer: {} } }, null, 'chunk-string']),
  ];
  for (const text of weirdTexts) {
    const rows = geminiAppMod.parseGeminiUsageGraphql(text, nowMs);
    geminiAppAssertPlaceholder(rows);
    assert.equal(JSON.stringify(rows).includes(cookie), false, `input ${text.slice(0, 24)} not echoed`);
    const rec = reconcileCardWindows(geminiAppTestCard(), rows);
    assert.equal(rec.length, 1);
    assert.equal(rec[0] === rows[0], true);
  }

  assert.equal(geminiAppMod.parseGeminiUsageGraphql(`)]}'\n\n{bad-${cookie}`, nowMs)[0].unavailable_reason, geminiAppReasons.shape);
  assert.equal(geminiAppMod.parseGeminiUsageGraphql('<html>ServiceLogin</html>', nowMs)[0].unavailable_reason, geminiAppReasons.shape);

  for (const pools of [[], 'not-an-array', null, [{ poolType: 'GXU_OTHER', percentageUsed: 0.5 }], [null, 7, 'pool']]) {
    const info = { pools, subscriptionTier: 'TIER1' };
    const rows = geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: info } } } }]),
      nowMs,
    );
    geminiAppAssertPlaceholder(rows, geminiAppReasons.noPools);
  }
  const infoNoPools = { subscriptionTier: 'TIER1' };
  geminiAppAssertPlaceholder(
    geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: { rpcs: { getUsageInfo: infoNoPools } } } }]),
      nowMs,
    ),
    geminiAppReasons.noPools,
  );

  for (const badNow of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
    geminiAppAssertPlaceholder(
      geminiAppMod.parseGeminiUsageGraphql(
        geminiAppBody([{ data: { viewer: geminiAppPlanViewer(geminiAppInfo(0.24, 0.4)) } }]),
        badNow,
      ),
      geminiAppReasons.shape,
    );
  }
});

test('gemini-app: pool reset validation, first-pool dedupe, unknown poolType and remainingCredits ignored', () => {
  const nowMs = geminiAppNowMs();

  for (const badReset of [null, 'not-a-date', '', 1766408400, { epoch: 1766408400 }]) {
    const info = geminiAppInfo(0.24, 0.4, badReset);
    const rows = geminiAppMod.parseGeminiUsageGraphql(
      geminiAppBody([{ data: { viewer: geminiAppPlanViewer(info) } }]),
      nowMs,
    );
    assert.equal(rows.length, 2);
    assert.equal(rows[0].model_id, 'gemini-app-5h');
    assert.equal(rows[0].unavailable, true);
    assert.equal(rows[0].unavailable_reason, geminiAppReasons.poolReset);
    assert.equal(rows[1].model_id, 'gemini-app-weekly');
    assert.equal(rows[1].unavailable, undefined);
    assert.equal(rows[1].capacity.used_pct, 40);
  }

  const noGxu = geminiAppInfo(0.24, 0.4);
  (noGxu.pools as Array<Record<string, unknown>>)[0].gxu = undefined;
  const noGxuRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(noGxu) } }]),
    nowMs,
  );
  assert.equal(noGxuRows[0].unavailable, true);
  assert.equal(noGxuRows[0].unavailable_reason, geminiAppReasons.poolReset);

  const badWeeklyReset = geminiAppInfo(0.24, 0.4, undefined, '2026-99-99T99:99');
  const bwRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(badWeeklyReset) } }]),
    nowMs,
  );
  assert.equal(bwRows.length, 2);
  assert.equal(bwRows[0].model_id, 'gemini-app-5h');
  assert.equal(bwRows[0].capacity.used_pct, 24);
  assert.equal(bwRows[1].model_id, 'gemini-app-weekly');
  assert.equal(bwRows[1].unavailable, true);
  assert.equal(bwRows[1].unavailable_reason, geminiAppReasons.poolReset);

  const dupInfo = geminiAppInfo(0.24, 0.4);
  const pools = dupInfo.pools as Array<Record<string, unknown>>;
  const fiveFirst = pools[0];
  const weeklyFirst = pools[1];
  dupInfo.pools = [
    weeklyFirst,
    { poolType: 'GXU_MONTHLY', percentageUsed: 0.99, gxu: { windowRefreshesAt: new Date(nowMs + 999_000).toISOString() } },
    fiveFirst,
    { ...fiveFirst, percentageUsed: 0.88 },
    { ...weeklyFirst, percentageUsed: 0.77 },
  ];
  const dedupRows = geminiAppMod.parseGeminiUsageGraphql(
    geminiAppBody([{ data: { viewer: geminiAppPlanViewer(dupInfo) } }]),
    nowMs,
  );
  assert.equal(dedupRows.length, 2);
  assert.deepEqual(dedupRows.map((b) => b.model_id), ['gemini-app-5h', 'gemini-app-weekly']);
  assert.deepEqual(dedupRows.map((b) => b.capacity.used_pct), [24, 40]);
});

test('gemini-app: matrix 5 buildGeminiUsageUrl URLSearchParams encoding, exact variables and slot paths', () => {
  const expectedVars = {
    g1Request: { entrypoints: ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER'] },
    workspaceRequest: { recommendationsForSurfaceRequests: [] },
    includeUsageLimits: true,
  };
  const sig = '2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg=';

  const url0 = geminiAppMod.buildGeminiUsageUrl(0);
  const u0 = new URL(url0);
  assert.equal(u0.origin, 'https://gemini.google.com');
  assert.equal(u0.pathname, '/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery');
  assert.equal(u0.searchParams.get('query_signature'), sig);
  const varsRaw = u0.searchParams.get('variables');
  assert.ok(varsRaw !== null);
  assert.deepEqual(JSON.parse(varsRaw!), expectedVars);
  const parsedVars = JSON.parse(varsRaw!);
  assert.equal(parsedVars.includeUsageLimits, true);
  assert.deepEqual(parsedVars.g1Request.entrypoints, ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER']);
  assert.deepEqual(parsedVars.workspaceRequest.recommendationsForSurfaceRequests, []);
  assert.deepEqual([...u0.searchParams.keys()].sort(), ['query_signature', 'variables']);
  assert.equal(url0.includes('/u/'), false);
  assert.equal(url0.includes('query_signature=2/5l'), false, 'slash is percent-encoded in raw query string');

  const url2 = geminiAppMod.buildGeminiUsageUrl(2);
  const u2 = new URL(url2);
  assert.equal(u2.pathname, '/u/2/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery');
  assert.equal(u2.searchParams.get('query_signature'), sig);
  assert.deepEqual(JSON.parse(u2.searchParams.get('variables')!), expectedVars);

  for (const badIdx of [-1, -7, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
    assert.equal(geminiAppMod.buildGeminiUsageUrl(badIdx), url0);
  }
  assert.equal(new URL(geminiAppMod.buildGeminiUsageUrl(3)).pathname, '/u/3/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery');
});

test('gemini-app: matrix 6 wrapper request contract, Referer, slot env fallback, label-only account and missing cookie', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'cookie-value-123';

  const stub0 = geminiAppFetchStub(() => geminiAppOkResponse());
  let nowCalls = 0;
  const rows0 = await geminiAppMod.scrapeGeminiApp({
    fetch: stub0.fetch,
    env: { GEMINI_WEB_COOKIE: `  ${cookie}  ` },
    nowMs: () => {
      nowCalls += 1;
      return nowMs;
    },
  });
  assert.equal(nowCalls, 1, 'nowMs called exactly once per invocation');
  assert.equal(rows0.length, 2);
  assert.deepEqual(rows0.map((b) => b.capacity.used_pct), [24, 40]);
  assert.equal('waste_risk' in rows0[0], false);
  for (const b of rows0) {
    assert.equal(b.account, undefined);
    assert.equal('account' in b, false);
  }
  assert.equal(stub0.calls.length, 1);
  const call0 = stub0.calls[0];
  assert.equal(call0.url, geminiAppMod.buildGeminiUsageUrl(0));
  assert.equal(call0.url.includes(cookie), false);
  assert.equal(call0.url.includes(encodeURIComponent(cookie)), false);
  assert.equal(call0.init?.method, 'GET');
  assert.equal(call0.init?.redirect, 'manual');
  assert.ok(call0.init?.signal instanceof AbortSignal);
  assert.deepEqual(call0.init?.headers, {
    Cookie: cookie,
    Referer: 'https://gemini.google.com/usage',
    Accept: '*/*',
  });

  const stub2 = geminiAppFetchStub(() => geminiAppOkResponse());
  const rows2 = await geminiAppMod.scrapeGeminiApp({
    fetch: stub2.fetch,
    env: {
      GEMINI_WEB_COOKIE: cookie,
      GEMINI_WEB_ACCOUNT_INDEX: '2',
      GEMINI_WEB_LABEL: '  work-gemini  ',
    },
    nowMs: () => nowMs,
  });
  assert.equal(stub2.calls.length, 1);
  assert.equal(stub2.calls[0].url, geminiAppMod.buildGeminiUsageUrl(2));
  assert.deepEqual(stub2.calls[0].init?.headers, {
    Cookie: cookie,
    Referer: 'https://gemini.google.com/u/2/usage',
    Accept: '*/*',
  });
  for (const b of rows2) {
    assert.equal(b.account, 'work-gemini');
    assert.equal(b.account!.includes('u/2'), false);
  }

  const stubSlotOnly = geminiAppFetchStub(() => geminiAppOkResponse());
  const slotOnlyRows = await geminiAppMod.scrapeGeminiApp({
    fetch: stubSlotOnly.fetch,
    env: { GEMINI_WEB_COOKIE: cookie, GEMINI_WEB_ACCOUNT_INDEX: '3' },
    nowMs: () => nowMs,
  });
  assert.equal(slotOnlyRows[0].account, undefined);
  assert.equal(JSON.stringify(slotOnlyRows).includes('u/3'), false);
  assert.equal(
    (stubSlotOnly.calls[0].init?.headers as Record<string, string>).Referer,
    'https://gemini.google.com/u/3/usage',
  );

  for (const badIdx of ['abc', '-2', '1.5', '', '   ', '999999999999999999999999', '+2']) {
    const stub = geminiAppFetchStub(() => geminiAppOkResponse());
    await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie, GEMINI_WEB_ACCOUNT_INDEX: badIdx },
      nowMs: () => nowMs,
    });
    assert.equal(stub.calls.length, 1);
    assert.equal(stub.calls[0].url, geminiAppMod.buildGeminiUsageUrl(0), `index ${badIdx} defaults to 0`);
    assert.equal(
      (stub.calls[0].init?.headers as Record<string, string>).Referer,
      'https://gemini.google.com/usage',
    );
  }

  for (const env of [{}, { GEMINI_WEB_COOKIE: '   ' }]) {
    const stub = geminiAppFetchStub(() => {
      throw new Error('fetch must not be called without cookie');
    });
    const rows = await geminiAppMod.scrapeGeminiApp({ fetch: stub.fetch, env, nowMs: () => nowMs });
    geminiAppAssertPlaceholder(rows, 'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools');
    assert.equal(stub.calls.length, 0);
  }

  const labelFailStub = geminiAppFetchStub(
    () => new Response(`forbidden ${cookie}`, { status: 403 }),
  );
  const labelFailRows = await geminiAppMod.scrapeGeminiApp({
    fetch: labelFailStub.fetch,
    env: { GEMINI_WEB_COOKIE: cookie, GEMINI_WEB_LABEL: 'labeled-session' },
    nowMs: () => nowMs,
  });
  assert.equal(labelFailRows[0].account, 'labeled-session');
  assert.equal(JSON.stringify(labelFailRows).includes(cookie), false);

  const providerFn: import('../src/scraper/providers/base.js').ProviderScraper = geminiAppMod.scrapeGeminiApp;
  assert.equal(typeof providerFn, 'function');
});

test('gemini-app: matrix 6 manual 3xx redirect classification by host/path once without following or echoing location', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'cookie-value-123';
  const cases: Array<{ status: number; location: string; reason: string }> = [
    {
      status: 302,
      location: `https://accounts.google.com/o/oauth2/v2/auth?continue=${encodeURIComponent(cookie)}`,
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 302,
      location: 'https://accounts.google.com/ServiceLogin?service=mail',
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 303,
      location: 'https://gemini.google.com/ServiceLogin?next=/app',
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 302,
      location: './ServiceLogin?from=relative',
      reason: geminiAppReasons.redirectLogin,
    },
    {
      status: 302,
      location: `https://www.google.com/sorry/index?continue=${encodeURIComponent(cookie)}`,
      reason: geminiAppReasons.redirectChallenge,
    },
    {
      status: 307,
      location: `https://gemini.google.com/u/2/usage?token=${cookie}`,
      reason: 'Gemini App redirect not followed (HTTP 307)',
    },
    {
      status: 308,
      location: '',
      reason: 'Gemini App redirect not followed (HTTP 308)',
    },
  ];

  for (const c of cases) {
    const stub = geminiAppFetchStub(
      () => new Response(null, { status: c.status, headers: { location: c.location } }),
    );
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, c.reason);
    assert.equal(stub.calls.length, 1, 'redirect Location is never fetched');
    assert.equal(stub.calls[0].init?.redirect, 'manual');
    assert.equal(JSON.stringify(rows).includes(cookie), false);
    if (c.location !== '') {
      assert.equal((rows[0].unavailable_reason ?? '').includes(c.location), false);
    }
  }
});

test('gemini-app: matrix 6 HTTP 401/403/429/other status, network/abort/text failures exact reasons and secrecy', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'gemini-cookie-secret-abcdef';
  const httpDate = new Date(nowMs + 45_000).toUTCString();
  const cases: Array<{ status: number; headers?: Record<string, string>; reason: string }> = [
    {
      status: 401,
      reason: 'Gemini App cookie rejected (HTTP 401) — refresh GEMINI_WEB_COOKIE',
    },
    {
      status: 403,
      reason: 'Gemini App cookie rejected (HTTP 403) — refresh GEMINI_WEB_COOKIE',
    },
    {
      status: 429,
      headers: { 'retry-after': '30' },
      reason: 'Gemini App rate limited (HTTP 429) — retry in 30s',
    },
    {
      status: 429,
      reason: 'Gemini App rate limited (HTTP 429)',
    },
    {
      status: 429,
      headers: { 'retry-after': '0' },
      reason: 'Gemini App rate limited (HTTP 429)',
    },
    {
      status: 429,
      headers: { 'retry-after': httpDate },
      reason: 'Gemini App rate limited (HTTP 429) — retry in 45s',
    },
    { status: 500, reason: 'Gemini App request failed (HTTP 500)' },
    { status: 503, reason: 'Gemini App request failed (HTTP 503)' },
  ];

  for (const c of cases) {
    const stub = geminiAppFetchStub(
      () => new Response(`upstream body containing cookie ${cookie}`, { status: c.status, headers: c.headers }),
    );
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, c.reason);
    assert.equal(stub.calls.length, 1, 'never retries HTTP failure');
    assert.equal(JSON.stringify(rows).includes(cookie), false);
  }

  for (const err of [
    new Error(`connect ECONNRESET while sending ${cookie}`),
    Object.assign(new Error(`aborted request ${cookie}`), { name: 'AbortError' }),
  ]) {
    const stub = geminiAppFetchStub(() => {
      throw err;
    });
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, geminiAppReasons.requestFailed);
    assert.equal(stub.calls.length, 1);
    assert.equal(JSON.stringify(rows).includes(cookie), false);
  }

  const textFailStub = geminiAppFetchStub(
    () =>
      ({
        status: 200,
        ok: true,
        headers: new Headers(),
        text: async () => {
          throw new Error(`body stream failed with ${cookie}`);
        },
      }) as unknown as Response,
  );
  const textFailRows = await geminiAppMod.scrapeGeminiApp({
    fetch: textFailStub.fetch,
    env: { GEMINI_WEB_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  geminiAppAssertPlaceholder(textFailRows, geminiAppReasons.requestFailed);
  assert.equal(JSON.stringify(textFailRows).includes(cookie), false);
});

test('gemini-app: matrix 6 invalid HTML and non-JSON bodies yield schema reason and never echo cookie', async () => {
  const nowMs = geminiAppNowMs();
  const cookie = 'gemini-cookie-secret-abcdef';
  const card = geminiAppTestCard();
  const bodies = [
    `<html><head><title>ServiceLogin</title></head><body>${cookie} Just a moment...</body></html>`,
    `{"partial": broken ${cookie}`,
    `not-json-at-all ${cookie}`,
    JSON.stringify(cookie),
    'null',
    '42',
    '[]',
    JSON.stringify({ data: null }),
  ];

  for (const body of bodies) {
    const stub = geminiAppFetchStub(
      () => new Response(body, { status: 200, headers: { 'content-type': 'text/html' } }),
    );
    const rows = await geminiAppMod.scrapeGeminiApp({
      fetch: stub.fetch,
      env: { GEMINI_WEB_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    geminiAppAssertPlaceholder(rows, geminiAppReasons.shape);
    assert.ok(/JSON|shape/.test(rows[0].unavailable_reason ?? ''));
    assert.equal(JSON.stringify(rows).includes(cookie), false, 'body echo of cookie never surfaces');
    assert.equal(stub.calls.length, 1);
    assert.equal(reconcileCardWindows(card, rows).length, 1);
  }
});

test('gemini-app: card JSON identity, hidden windows, three Google cards distinct and exact module exports', () => {
  const card = geminiAppTestCard();
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/gemini-app.json', import.meta.url), 'utf8'),
  ) as Record<string, unknown>;

  assert.equal(card.id, 'gemini-app');
  assert.equal(card.label, 'Gemini App');
  assert.equal(card.company, 'Google');
  assert.equal(card.url, 'https://gemini.google.com/usage');
  assert.equal(card.website, 'https://www.google.com');
  assert.equal(card.palette, 'sky');
  assert.equal(card.order, 40);
  assert.deepEqual(card.aliases, [
    'gemini app',
    'gemini web',
    'gemini advanced',
    'gemini.google.com',
  ]);
  assert.equal(card.shown, false);
  assert.equal(raw.shown, false);
  assert.equal(card.billing, undefined);
  assert.equal('billing' in raw, false);
  assert.deepEqual(card.usage, {});
  assert.equal(
    card.notes,
    'Consumer Gemini web app 5-hour and weekly compute pools (gemini.google.com/usage). Needs GEMINI_WEB_COOKIE copied from DevTools; separate from Antigravity and AI Studio.',
  );
  assert.deepEqual(card.windows, [
    {
      id: 'gemini-app-5h',
      label: '5h session',
      kind: 'five_hour',
      tier: 'rolling_window',
      hours: 5,
      optional: true,
      display: 'percent',
    },
    {
      id: 'gemini-app-weekly',
      label: 'Weekly',
      kind: 'weekly',
      tier: 'periodic_fixed',
      hours: 168,
      optional: true,
      display: 'percent',
    },
  ]);
  assert.equal(raw.windows instanceof Array, true);
  for (const w of card.windows) assert.equal(w.display, 'percent');

  for (const a of ['google', 'google ai', 'google gemini']) {
    assert.equal(card.aliases.includes(a), false, `alias ${a} not stolen`);
  }

  const geminiCard = CardSpecSchema.parse(
    JSON.parse(kiroFs.readFileSync(new URL('../config/cards/gemini.json', import.meta.url), 'utf8')),
  );
  const googleCard = CardSpecSchema.parse(
    JSON.parse(kiroFs.readFileSync(new URL('../config/cards/google.json', import.meta.url), 'utf8')),
  );
  assert.equal(geminiCard.id, 'gemini');
  assert.equal(geminiCard.label, 'Antigravity');
  assert.equal(geminiCard.shown, true);
  assert.equal(googleCard.id, 'google');
  assert.equal(googleCard.label, 'Gemini');
  assert.equal(googleCard.shown, false);
  assert.notEqual(card.id, geminiCard.id);
  assert.notEqual(card.id, googleCard.id);
  assert.equal(card.source, 'shipped');

  assert.deepEqual(Object.keys(geminiAppMod).sort(), [
    'buildGeminiUsageUrl',
    'parseGeminiUsageGraphql',
    'scrapeGeminiApp',
  ]);
});

test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.equal(Object.keys(SCRAPERS).length, 17);
  assert.equal(SCRAPERS['gemini-app'], geminiAppMod.scrapeGeminiApp);
  assert.equal(typeof SCRAPERS['gemini-app'], 'function');
  assert.equal(typeof SCRAPERS['gemini'], 'function');
  assert.notEqual(SCRAPERS['gemini'], SCRAPERS['gemini-app']);
  assert.equal('google' in SCRAPERS, false);
  assert.equal(SCRAPERS['ollama'], undefined);
  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.notEqual(SCRAPERS['ollama-cloud'], SCRAPERS['gemini-app']);
});
```

- [ ] **Step 2: Run focused test to verify it fails (RED — brand-new module `ERR_MODULE_NOT_FOUND`)**

Run from repo root (only Step 1 applied; `src/scraper/providers/gemini-app.ts` and `config/cards/gemini-app.json` do NOT exist yet, and `src/scraper/collect.ts` is still unmodified):

```bash
npx tsx --test --test-name-pattern="^gemini-app:" test/unit.test.ts; echo "exit=$?"
```

Expected (verified by planner replay on HEAD `6de53ab`): process exits `1` (`exit=1`), test file module evaluation fails while resolving the new namespace import with `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<abs-path>/src/scraper/providers/gemini-app.js' imported from <abs-path>/test/unit.test.ts`, and node test summary prints `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` (0 tests pass; failure happens before any `test(...)` body or `geminiAppTestCard()` card-file read runs). This `ERR_MODULE_NOT_FOUND` at module load IS the explicitly valid RED for a brand-new provider module per runbook §5 Stage A line 169. Do NOT proceed if the failure is a SyntaxError, duplicate identifier, or `ENOENT` on `config/cards/gemini-app.json` — that would mean a test-block import/collision error rather than the missing new module.

- [ ] **Step 3: Implement `gemini-app.ts`, new card JSON and `SCRAPERS` registration**

Create `src/scraper/providers/gemini-app.ts` with this exact complete content (only imports `base.ts` helpers/types; all failure strings fixed and non-secret; module-local constants unexported):

```ts
import {
  HTTP_TIMEOUT_MS,
  parseRetryAfter,
  planWindowBucket,
  roundPct,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

const GEMINI_APP_PROVIDER = 'gemini-app';
const GEMINI_APP_DISPLAY = 'Gemini App';
const GEMINI_APP_PLACEHOLDER_ID = 'gemini-app-usage';
const GEMINI_USAGE_QUERY_SIGNATURE = '2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg=';
const GEMINI_USAGE_PATH = '/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery';

const GEMINI_APP_MISSING_COOKIE_REASON = 'set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools';
const GEMINI_APP_SHAPE_REASON =
  'Gemini App response is not valid usage JSON or expected shape changed';
const GEMINI_APP_NO_POOLS_REASON =
  'Gemini App response had no 5h or weekly usage pools (shape changed)';
const GEMINI_APP_AUTH_EXPIRED_REASON =
  'Gemini App session expired or unauthenticated — refresh GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools';
const GEMINI_APP_AUTH_CODE_REASON =
  'Gemini App returned UNAUTHENTICATED/PERMISSION_DENIED — check GEMINI_WEB_COOKIE or GEMINI_WEB_ACCOUNT_INDEX slot';
const GEMINI_APP_POOL_PCT_REASON = 'Gemini App pool percentage missing or invalid in response';
const GEMINI_APP_POOL_RESET_REASON = 'Gemini App pool reset time missing or invalid in response';
const GEMINI_APP_REQUEST_FAILED_REASON = 'Gemini App request failed or timed out';
const GEMINI_APP_REDIRECT_LOGIN_REASON =
  'Gemini App session expired (redirect to Google login) — refresh GEMINI_WEB_COOKIE';
const GEMINI_APP_REDIRECT_CHALLENGE_REASON =
  'Google verification challenge required — open gemini.google.com/usage in a browser';

export interface GeminiAppScraperDeps {
  fetch?: typeof globalThis.fetch;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

type GeminiRecord = Record<string, unknown>;

interface GeminiWindowTarget {
  model_id: string;
  poolType: string;
  window_label: string;
  tier_type: 'rolling_window' | 'periodic_fixed';
  limit_window_hours: number;
}

const GEMINI_TARGETS: readonly GeminiWindowTarget[] = [
  {
    model_id: 'gemini-app-5h',
    poolType: 'GXU_FIVE_HOURLY',
    window_label: '5h session',
    tier_type: 'rolling_window',
    limit_window_hours: 5,
  },
  {
    model_id: 'gemini-app-weekly',
    poolType: 'GXU_WEEKLY',
    window_label: 'Weekly',
    tier_type: 'periodic_fixed',
    limit_window_hours: 168,
  },
];

function asGeminiRecord(value: unknown): GeminiRecord | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as GeminiRecord)
    : undefined;
}

function geminiAppUnavailable(args: {
  reason: string;
  model_id?: string;
  window_label?: string;
  tier_type?: 'rolling_window' | 'periodic_fixed';
}): RawBucket[] {
  return [
    unavailableBucket({
      model_id: args.model_id ?? GEMINI_APP_PLACEHOLDER_ID,
      provider: GEMINI_APP_PROVIDER,
      display_name: GEMINI_APP_DISPLAY,
      window_label: args.window_label ?? 'Usage',
      tier_type: args.tier_type ?? 'periodic_fixed',
      reason: args.reason,
    }),
  ];
}

function geminiAppPlaceholder(reason: string): RawBucket[] {
  return geminiAppUnavailable({ reason });
}

function findGeminiPlanUsageInfo(viewers: GeminiRecord[]): GeminiRecord | undefined {
  for (const viewer of viewers) {
    const canSee = asGeminiRecord(viewer.if_can_see_usage_limits);
    const info = asGeminiRecord(asGeminiRecord(canSee?.rpcs)?.getUsageInfo);
    if (info) return info;
  }
  for (const viewer of viewers) {
    const info = asGeminiRecord(asGeminiRecord(viewer.rpcs)?.getUsageInfo);
    if (info) return info;
  }
  return undefined;
}

function hasGeminiAuthCodeError(chunks: unknown[]): boolean {
  for (const chunk of chunks) {
    const errors = asGeminiRecord(chunk)?.errors;
    if (!Array.isArray(errors)) continue;
    for (const item of errors) {
      const status = asGeminiRecord(asGeminiRecord(asGeminiRecord(item)?.extensions)?.status);
      const code = strictNumber(status?.code);
      if (code === 7 || code === 16) return true;
    }
  }
  return false;
}

function parseGeminiAccountIndex(raw: unknown): number {
  if (typeof raw !== 'string') return 0;
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) return 0;
  const n = Number(trimmed);
  return Number.isSafeInteger(n) ? n : 0;
}

export function buildGeminiUsageUrl(accountIndex: number): string {
  const idx = Number.isInteger(accountIndex) && accountIndex >= 0 ? accountIndex : 0;
  const base = `https://gemini.google.com${idx > 0 ? `/u/${idx}` : ''}`;
  const qs = new URLSearchParams({
    query_signature: GEMINI_USAGE_QUERY_SIGNATURE,
    variables: JSON.stringify({
      g1Request: { entrypoints: ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER'] },
      workspaceRequest: { recommendationsForSurfaceRequests: [] },
      includeUsageLimits: true,
    }),
  });
  return `${base}${GEMINI_USAGE_PATH}?${qs.toString()}`;
}

export function parseGeminiUsageGraphql(text: string, nowMs: number): RawBucket[] {
  try {
    if (typeof text !== 'string' || !Number.isFinite(nowMs)) {
      return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);
    }
    const trimmed = text.trimStart();
    const body = trimmed.startsWith(")]}'") ? trimmed.slice(4).trim() : trimmed;
    const parsed: unknown = JSON.parse(body);
    const chunks: unknown[] = Array.isArray(parsed)
      ? parsed
      : asGeminiRecord(parsed)
        ? [parsed]
        : [];
    if (chunks.length === 0) return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);

    const viewers: GeminiRecord[] = [];
    for (const chunk of chunks) {
      const data = asGeminiRecord(asGeminiRecord(chunk)?.data);
      const viewer = asGeminiRecord(data?.viewer);
      if (viewer) viewers.push(viewer);
    }
    if (viewers.length === 0) return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);

    for (const viewer of viewers) {
      if (asGeminiRecord(viewer.status)?.rejectionReason === 'UNAUTHENTICATED') {
        return geminiAppPlaceholder(GEMINI_APP_AUTH_EXPIRED_REASON);
      }
    }

    const usageInfo = findGeminiPlanUsageInfo(viewers);
    if (!usageInfo) {
      return geminiAppPlaceholder(
        hasGeminiAuthCodeError(chunks)
          ? GEMINI_APP_AUTH_CODE_REASON
          : GEMINI_APP_SHAPE_REASON,
      );
    }

    const pools = Array.isArray(usageInfo.pools) ? usageInfo.pools : [];
    const firstPoolByType = new Map<string, GeminiRecord>();
    for (const rawPool of pools) {
      const pool = asGeminiRecord(rawPool);
      if (!pool) continue;
      if (
        pool.poolType === GEMINI_TARGETS[0].poolType ||
        pool.poolType === GEMINI_TARGETS[1].poolType
      ) {
        const poolType = pool.poolType as string;
        if (!firstPoolByType.has(poolType)) firstPoolByType.set(poolType, pool);
      }
    }

    const limitLabel = usageInfo.subscriptionTier === 'TIER1' ? 'Pro' : undefined;
    const lastUpdated = new Date(nowMs).toISOString();
    const rows: RawBucket[] = [];
    for (const target of GEMINI_TARGETS) {
      const pool = firstPoolByType.get(target.poolType);
      if (!pool) continue;
      const pctFrac = strictNumber(pool.percentageUsed);
      if (pctFrac === undefined || pctFrac < 0 || pctFrac > 1) {
        rows.push(
          ...geminiAppUnavailable({
            reason: GEMINI_APP_POOL_PCT_REASON,
            model_id: target.model_id,
            window_label: target.window_label,
            tier_type: target.tier_type,
          }),
        );
        continue;
      }
      const endRaw = asGeminiRecord(pool.gxu)?.windowRefreshesAt;
      const endMs = typeof endRaw === 'string' ? Date.parse(endRaw) : Number.NaN;
      if (!Number.isFinite(endMs)) {
        rows.push(
          ...geminiAppUnavailable({
            reason: GEMINI_APP_POOL_RESET_REASON,
            model_id: target.model_id,
            window_label: target.window_label,
            tier_type: target.tier_type,
          }),
        );
        continue;
      }
      rows.push(
        planWindowBucket({
          provider: GEMINI_APP_PROVIDER,
          model_id: target.model_id,
          display_name: GEMINI_APP_DISPLAY,
          window_label: target.window_label,
          tier_type: target.tier_type,
          used_pct: roundPct(pctFrac * 100),
          reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
          resets_at: new Date(endMs).toISOString(),
          limit_window_hours: target.limit_window_hours,
          ...(limitLabel !== undefined ? { limit_label: limitLabel } : {}),
          last_updated: lastUpdated,
        }),
      );
    }

    if (rows.length === 0) return geminiAppPlaceholder(GEMINI_APP_NO_POOLS_REASON);
    return rows;
  } catch {
    return geminiAppPlaceholder(GEMINI_APP_SHAPE_REASON);
  }
}

export async function scrapeGeminiApp(deps?: GeminiAppScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const labelRaw = typeof env.GEMINI_WEB_LABEL === 'string' ? env.GEMINI_WEB_LABEL.trim() : '';
    const label = labelRaw ? labelRaw : undefined;
    const withAccount = (rows: RawBucket[]): RawBucket[] =>
      label !== undefined ? rows.map((b) => ({ ...b, account: label })) : rows;

    const nowFn = deps?.nowMs ?? (() => Date.now());
    const atMs = nowFn();

    const cookie = typeof env.GEMINI_WEB_COOKIE === 'string' ? env.GEMINI_WEB_COOKIE.trim() : '';
    if (!cookie) return withAccount(geminiAppPlaceholder(GEMINI_APP_MISSING_COOKIE_REASON));

    const accountIndex = parseGeminiAccountIndex(env.GEMINI_WEB_ACCOUNT_INDEX);
    const url = buildGeminiUsageUrl(accountIndex);
    const base = `https://gemini.google.com${accountIndex > 0 ? `/u/${accountIndex}` : ''}`;
    const doFetch: typeof globalThis.fetch =
      deps?.fetch ?? ((input, init) => globalThis.fetch(input, init));

    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS);
    try {
      const res = await doFetch(url, {
        method: 'GET',
        redirect: 'manual',
        headers: { Cookie: cookie, Referer: `${base}/usage`, Accept: '*/*' },
        signal: ctrl.signal,
      });

      if (res.status >= 300 && res.status < 400) {
        const loc = res.headers.get('location') ?? '';
        let targetHost = '';
        let targetPath = '';
        try {
          const u = new URL(loc, 'https://gemini.google.com');
          targetHost = u.hostname.toLowerCase();
          targetPath = u.pathname.toLowerCase();
        } catch {
          targetHost = '';
          targetPath = '';
        }
        if (targetHost === 'accounts.google.com' || targetPath.includes('servicelogin')) {
          return withAccount(geminiAppPlaceholder(GEMINI_APP_REDIRECT_LOGIN_REASON));
        }
        if (targetHost.includes('google.') && targetPath.startsWith('/sorry')) {
          return withAccount(geminiAppPlaceholder(GEMINI_APP_REDIRECT_CHALLENGE_REASON));
        }
        return withAccount(
          geminiAppPlaceholder(`Gemini App redirect not followed (HTTP ${res.status})`),
        );
      }

      if (res.status === 429) {
        const retry = parseRetryAfter(res.headers.get('retry-after'), atMs);
        const reason =
          retry !== undefined && Number.isFinite(retry) && retry > 0
            ? `Gemini App rate limited (HTTP 429) — retry in ${retry}s`
            : 'Gemini App rate limited (HTTP 429)';
        return withAccount(geminiAppPlaceholder(reason));
      }

      if (res.status === 401 || res.status === 403) {
        return withAccount(
          geminiAppPlaceholder(
            `Gemini App cookie rejected (HTTP ${res.status}) — refresh GEMINI_WEB_COOKIE`,
          ),
        );
      }

      if (!res.ok) {
        return withAccount(
          geminiAppPlaceholder(`Gemini App request failed (HTTP ${res.status})`),
        );
      }

      const text = await res.text();
      return withAccount(parseGeminiUsageGraphql(text, atMs));
    } finally {
      clearTimeout(timer);
    }
  } catch {
    return geminiAppPlaceholder(GEMINI_APP_REQUEST_FAILED_REASON);
  }
}
```

Create `config/cards/gemini-app.json` with this exact content (`notes` verbatim from spec §2 line 380, `shown: false`, no `billing`):

```json
{
  "id": "gemini-app",
  "label": "Gemini App",
  "company": "Google",
  "url": "https://gemini.google.com/usage",
  "website": "https://www.google.com",
  "palette": "sky",
  "order": 40,
  "aliases": ["gemini app", "gemini web", "gemini advanced", "gemini.google.com"],
  "shown": false,
  "windows": [
    { "id": "gemini-app-5h", "label": "5h session", "kind": "five_hour", "tier": "rolling_window", "hours": 5, "optional": true, "display": "percent" },
    { "id": "gemini-app-weekly", "label": "Weekly", "kind": "weekly", "tier": "periodic_fixed", "hours": 168, "optional": true, "display": "percent" }
  ],
  "usage": {},
  "notes": "Consumer Gemini web app 5-hour and weekly compute pools (gemini.google.com/usage). Needs GEMINI_WEB_COOKIE copied from DevTools; separate from Antigravity and AI Studio."
}
```

In `src/scraper/collect.ts`, apply these TWO exact `Edit` replacements (do NOT touch `'gemini': scrapeGemini` or any other existing key). Note `collect.ts` is edited only now — after Step 2 RED was recorded.

Edit A `old_string`:
```ts
import { scrapeOllamaCloud } from './providers/ollama-cloud.js';
import { scrapeXai } from './providers/xai.js';
```

Edit A `new_string`:
```ts
import { scrapeOllamaCloud } from './providers/ollama-cloud.js';
import { scrapeXai } from './providers/xai.js';
import { scrapeGeminiApp } from './providers/gemini-app.js';
```

Edit B `old_string`:
```ts
  'ollama-cloud': scrapeOllamaCloud,
  'xai': scrapeXai,
};
```

Edit B `new_string`:
```ts
  'ollama-cloud': scrapeOllamaCloud,
  'xai': scrapeXai,
  'gemini-app': scrapeGeminiApp,
};
```

- [ ] **Step 4: Run focused and full tests plus typecheck to verify GREEN**

Run from repo root:

```bash
npx tsx --test --test-name-pattern="^gemini-app:" test/unit.test.ts
npm test
npm run typecheck
```

Expected (all three exit `0`):
- Focused run: `ℹ tests 13`, `ℹ pass 13`, `ℹ fail 0`.
- `npm test`: `ℹ tests 159`, `ℹ pass 159`, `ℹ fail 0` (`146` baseline + `13` new).
- `npm run typecheck`: no errors printed.

If a test fails, fix the implementation (not the pinned contract numbers/strings) and re-run this step. Tests make ZERO real network calls and read ONLY shipped `config/cards/*.json` files via `kiroFs` (`geminiAppTestCard()` plus `gemini.json`/`google.json` in test 12) — never `data/cards`, `.env`, browser stores or `~/.grok`/`~/.gemini` directories.

- [ ] **Step 5: Document the three env vars in `.env.example`**

In `.env.example` (LF line endings), use `Edit` with the exact full-line `old_string` and `new_string` below (old block verified to occur **exactly once** at lines 129–133). All three variables are written **blank** (`VAR=`) as required by GC 15/GC 17; comments explain manual DevTools cookie copy, `OSID`/`__Secure-1PSIDTS`, cookie rotation/DBSC caveats and slot-index rules.

`old_string`:
```text
# Optional path override for auth.json, or optional Grok home directory override:
GROK_AUTH_PATH=
GROK_HOME=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

`new_string`:
```text
# Optional path override for auth.json, or optional Grok home directory override:
GROK_AUTH_PATH=
GROK_HOME=

# --- Gemini App consumer web (5h session + weekly compute pools) -------------
# Hidden card `gemini-app` — SEPARATE from `gemini` (Antigravity / Code Assist
# OAuth) and `google` (AI Studio / Gemini API). Copy the FULL `Cookie` request
# header from browser DevTools -> Network on https://gemini.google.com/usage
# (must include SID, HSID, SSID, APISID, SAPISID, __Secure-1PSID, usually
# __Secure-1PSIDTS, and OSID — missing OSID has been observed causing a
# redirect to ServiceLogin). NEVER auto-reads browser cookie stores. Cookies
# are stateless here: __Secure-1PSIDTS rotates (~30 min), Set-Cookie responses
# are NOT saved, and Chrome DBSC can make exported cookies non-renewable — on
# expiry UNAVAILABLE, re-paste a fresh cookie. Scrapes at minutes cadence only.
GEMINI_WEB_COOKIE=
# Optional browser profile slot N >= 0 for /u/N URL + Referer prefix (default 0
# = bare https://gemini.google.com). /u/N is profile-local, never auto-iterated
# and never used as `account` identity. Integer digits only; invalid -> 0.
GEMINI_WEB_ACCOUNT_INDEX=
# Optional safe display label stamped as `account` on rows when set.
GEMINI_WEB_LABEL=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

- [ ] **Step 6: Document Gemini App in `docs/setup.md` (table row + subsection)**

In `docs/setup.md` apply TWO exact `Edit` replacements. Both `old_string` blocks use complete verbatim lines from `docs/setup.md` and were verified to occur **exactly once** at HEAD `6de53ab` (and remain unique after Step 6 Edit 1 — they touch disjoint regions). Do NOT touch pre-existing `sk-ant-sid` example lines 46 and 72.

Edit 1 — add `gemini-app` to the `## Tracked cards and their credentials` table between `xai` (line 30) and `qwen` (line 31). Complete lines 30–31:

`old_string`:
```text
| `xai` | Grok | Consumer weekly or legacy monthly credit pool + optional prepaid wallet (hidden card) | `GROK_OAUTH_TOKEN` or read-only `~/.grok/auth.json` (`grok login`; `GROK_AUTH_PATH` override) | `cli-chat-proxy.grok.com/v1/billing?format=credits` · `cli-chat-proxy.grok.com/v1/settings` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

`new_string`:
```text
| `xai` | Grok | Consumer weekly or legacy monthly credit pool + optional prepaid wallet (hidden card) | `GROK_OAUTH_TOKEN` or read-only `~/.grok/auth.json` (`grok login`; `GROK_AUTH_PATH` override) | `cli-chat-proxy.grok.com/v1/billing?format=credits` · `cli-chat-proxy.grok.com/v1/settings` |
| `gemini-app` | Gemini App | Consumer Gemini web 5-hour session + weekly compute pools (hidden card) | `GEMINI_WEB_COOKIE` (full Cookie header from `https://gemini.google.com/usage` DevTools); optional `GEMINI_WEB_ACCOUNT_INDEX`, `GEMINI_WEB_LABEL` | `gemini.google.com[/u/N]/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Edit 2 — insert the Gemini App subsection between the end of `### Antigravity (Gemini) — one card per Google account` and `### Qwen — no public quota endpoint` using the unique full heading line `### Qwen — no public quota endpoint` (original line 227) as `old_string`. In `new_string` keep that heading line verbatim at the end (the two preceding blank lines are already in `docs/setup.md` after the existing Antigravity code block and must not be duplicated).

`old_string`:
```text
### Qwen — no public quota endpoint
```

`new_string`:
```text
### Gemini App (consumer web) — manual cookie from gemini.google.com/usage

Card `gemini-app` (label **Gemini App**, ships hidden with `shown: false`) tracks
the **consumer Gemini web app** compute limits shown at
`https://gemini.google.com/usage` (Google's compute-based limits refresh every
5 hours until the weekly cap). There are **three separate Google cards** and
they never share quota data or credentials:

- `gemini` (label *Antigravity*): Antigravity / Google Code Assist OAuth pools
  (`~/.gemini-profiles/<slug>` from `npm run gemini-login`). On **2026-06-18**
  Google stopped serving individual Google AI Pro/Ultra Gemini CLI / Code
  Assist OAuth (`retrieveUserQuota` 403 `SUBSCRIPTION_REQUIRED`,
  `loadCodeAssist` `UNSUPPORTED_CLIENT`), so that route cannot supply consumer
  web limits.
- `google` (label *Gemini*): AI Studio / Gemini API card (separate hidden
  template, no `SCRAPERS` entry today).
- `gemini-app` (label *Gemini App*): consumer web `UsagePageQuery` GraphQL GET on
  `gemini.google.com` (or `/u/N` slot prefix) via `GEMINI_WEB_COOKIE` only. It
  registers ONLY `SCRAPERS['gemini-app']` — never overwrite `gemini` or `google`.

**Copying the cookie from DevTools:** sign in to `https://gemini.google.com/usage`
in your browser, open DevTools → **Network**, reload the page, click any request
to `gemini.google.com`, and copy the full value of the `Cookie` **request**
header. Paste it into `.env` (all three variables are blank in `.env.example`):

- `GEMINI_WEB_COOKIE` — full Cookie header value. It must include `SID`,
  `HSID`, `SSID`, `APISID`, `SAPISID`, `__Secure-1PSID`, usually
  `__Secure-1PSIDTS`, and `OSID` — a missing `OSID` has been observed causing
  `/app` to redirect to `ServiceLogin`. Never store it in URLs or commit `.env`.
  The scraper NEVER reads browser cookie databases, DPAPI/App-Bound stores or
  browser profiles on disk.
- `GEMINI_WEB_ACCOUNT_INDEX` — optional non-negative integer `N >= 0` for the
  browser's `/u/N` account slot (default `0` = bare
  `https://gemini.google.com/...` path with no `/u/0`; `N > 0` prefixes both
  request path and `Referer: https://gemini.google.com/u/N/usage`). Non-integer,
  negative or non-digit values fall back to `0`. `/u/N` is local to your
  browser profile and is NOT a stable account identity: the scraper never
  iterates `/u/1..3` automatically and never switches slots on failure.
- `GEMINI_WEB_LABEL` — optional safe display name (for example `work` or
  `personal`). When non-blank after trim it is stamped as `account` on every
  returned row; when blank `account` is omitted entirely (never `u/2`).

**What renders on the card:** two `optional: true` windows — `gemini-app-5h`
(`5h session`, `rolling_window`, 5h) and `gemini-app-weekly` (`Weekly`,
`periodic_fixed`, 168h) — read from `viewer.if_can_see_usage_limits.rpcs.getUsageInfo`
(falling back to `viewer.rpcs.getUsageInfo` across all `data.viewer` chunks).
Pools under `if_extra_usage_enabled` are AI-credit/overage pools and are NEVER
read. `percentageUsed` is a **0–1 used fraction** (`0.24` → `24%` used, `0` is
kept as real `0%`); `remainingCredits` is ignored. `subscriptionTier` `"TIER1"`
shows `Pro` in the row's `limit_label`; unverified tier strings are omitted.
A pool missing a valid fraction or reset timestamp shows UNAVAILABLE on that
window's own row; if neither pool is present the card shows ONE UNAVAILABLE
`gemini-app-usage` placeholder. Never derives `renewal` from
`windowRefreshesAt` (no verified Google One AI Pro/Ultra next-charge endpoint) —
set `billing` in the Cards view manually if you want a renewal date. Because 5h
and weekly are distinct cap kinds they stack in `accountHasHeadroom`.

**Expiry, cookie rotation and failure reasons (stateless MVP):**
`__Secure-1PSIDTS` rotates roughly every ~30 minutes and responses may carry
`Set-Cookie` updates (`SIDCC`, `__Secure-1PSIDCC`), which this stateless version
intentionally ignores and never persists. Chrome DBSC (Device Bound Session
Credentials) can also make exported cookies non-renewable outside the browser.
When a cookie expires or is rejected, re-copy a fresh `Cookie` header from
DevTools into `.env` (and restart the service or use card Refresh). No
`SAPISIDHASH`, no `batchexecute` `jSf9Qc` fallback, no `RotateCookies` and no
cookie write-back exist in MVP. Transport uses `redirect: 'manual'` and a 15s
timeout (`HTTP_TIMEOUT_MS`) with one attempt per scrape: redirect to
`accounts.google.com`/`ServiceLogin` → session-expired reason; `google.com/sorry`
→ Google verification challenge required (open `gemini.google.com/usage` in a
browser); HTTP 401/403 → refresh `GEMINI_WEB_COOKIE`; HTTP 429 → rate limited
(reason includes `Retry-After` seconds when positive); non-JSON/HTML or missing
viewer/pools → response shape / JSON reason. Cookie values, response bodies and
redirect URLs are never echoed into reasons. Cookies are sent only to
`gemini.google.com` in the `Cookie` header. Google Terms restrict automated
access that violates machine-readable instructions or bypasses protections —
use your own account at normal minutes cadence (`SCRAPE_INTERVAL`, default 60s,
never tight loops), and flip `shown: true` in the Cards view only if you want the
card on the dashboard.

### Qwen — no public quota endpoint
```

- [ ] **Step 7: Update `AGENTS.md` Gemini App provider quirk bullet (full-line anchors)**

In `AGENTS.md` under `### Provider quirks that must not regress`, insert the new bullet immediately before the Claude 429 bullet (between Grok bullet and Claude 429 bullet, lines 229–233). Do NOT touch the later `usage_pulse` Antigravity token-attribution bullet (around line 302, which forces Antigravity local transcript tokens to provider `'gemini'` — that is local log accounting, unrelated to the `gemini-app` quota card identity).

`old_string`:
```text
  set GROK_OAUTH_TOKEN`. Never log or interpolate bearer, `err.message` or `err.body`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
  behavior in `claude.ts` (see
  [`docs/setup.md#claude--needs-one-manual-step`](docs/setup.md#claude--needs-one-manual-step)).
  Do not go back to "one failed fetch = UNAVAILABLE".
```

`new_string`:
```text
  set GROK_OAUTH_TOKEN`. Never log or interpolate bearer, `err.message` or `err.body`.
- **Consumer Gemini App (`gemini-app`) uses manual `GEMINI_WEB_COOKIE` on `gemini.google.com` GraphQL GET — three distinct Google ids.**
  Keep `gemini` (Antigravity / Code Assist OAuth via `scrapeGemini`), `google`
  (AI Studio / Gemini API hidden template) and `gemini-app` (consumer Gemini web
  pools) separate: register ONLY `'gemini-app': scrapeGeminiApp`, never overwrite
  `SCRAPERS.gemini` or add a `'google'` scraper key, and never edit
  `gemini.json`/`google.json`. `gemini-app` aliases stay exactly
  `gemini app`/`gemini web`/`gemini advanced`/`gemini.google.com` (never
  `'google'`, `'google ai'` or `'google gemini'`). `GEMINI_WEB_COOKIE` is the full
  Cookie header pasted by the user from DevTools on `gemini.google.com/usage`
  (needs `OSID` etc.) — NEVER read browser cookie stores. MVP is stateless: no
  `Set-Cookie` persistence or `RotateCookies`, no self-refresh, no `SAPISIDHASH`,
  no `batchexecute` `jSf9Qc` fallback; user re-pastes cookie on expiry/DBSC.
  `GEMINI_WEB_ACCOUNT_INDEX` (`/^\d+$/` safe integer else 0) prefixes `/u/N` on
  BOTH URL and `Referer` (`${base}/usage`); never auto-iterate slots or switch on
  error. Stamp `account` ONLY from `GEMINI_WEB_LABEL` (in wrapper on all rows;
  omit key when blank) — never `u/N` slot strings. Fetch raw text via `deps.fetch`
  (`httpJsonMeta` fails `JSON.parse` on `)]}'` prefix), `redirect: 'manual'`,
  `AbortController` `HTTP_TIMEOUT_MS` timer, headers `Cookie`/`Referer`/`Accept`
  only to `gemini.google.com`, `Cookie` never in query URL. Strip `)]}'` and parse
  multi-chunk `@defer` array or single object across ALL `data.viewer` chunks:
  pick plan `getUsageInfo` from `if_can_see_usage_limits.rpcs.getUsageInfo` first
  pass then `viewer.rpcs.getUsageInfo` second pass — NEVER `if_extra_usage_enabled`.
  `percentageUsed` is 0–1 USED fraction (`roundPct(pct * 100)`, preserve `0`,
  invalid/null → `unavailableBucket` on that exact declared `model_id`); reset
  from string `gxu.windowRefreshesAt` via `Date.parse` (`resets_at` ISO and
  `reset_in_seconds` from `nowMs`, invalid reset → declared unavailable row,
  never invent reset; never `renewal`). Dedupe first pool per `GXU_FIVE_HOURLY` /
  `GXU_WEEKLY`, ignore `remainingCredits`, map `subscriptionTier` `'TIER1'` only to
  `limit_label: 'Pro'` (omit other tiers). Total/auth/shape/no-pool failure returns
  ONE lone undeclared `gemini-app-usage` unavailable row (undeclared placeholder
  makes `reconcileCardWindows` pass it through without synthesized rows). Manual
  3xx to `accounts.google.com`/`ServiceLogin` → session-expired reason, `/sorry` →
  verification challenge reason, 429 → rate limited (`parseRetryAfter`), 401/403 →
  refresh cookie; NEVER echo cookie, `location` URL, body text, `err.message` or
  GraphQL `errors[].message` into `unavailable_reason`/`notes`. Pure parser uses
  `nowMs` only, never throws and returns 1–2 non-empty rows.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
  behavior in `claude.ts` (see
  [`docs/setup.md#claude--needs-one-manual-step`](docs/setup.md#claude--needs-one-manual-step)).
  Do not go back to "one failed fetch = UNAVAILABLE".
```

- [ ] **Step 8: Update `docs/cards.md` Starter library counts, no-scraper table and three-Google paragraph**

In `docs/cards.md`, replace the ENTIRE contiguous block from `A fresh checkout ships **46 cards**:` through the end of the Gemini research paragraph (original lines 109–146, ending right before the blank line before `## Managing cards in the UI`) using this single exact `Edit`. `old_string` below matches `docs/cards.md` **byte-for-byte exactly once** at HEAD `6de53ab` (LF endings, 38 lines).

`old_string`:
```text
A fresh checkout ships **46 cards**: **15 scraper-backed** ones (Claude
(`anthropic`), ChatGPT (`openai`), Antigravity (`gemini`), Kimi (`moonshot`),
DeepInfra (`deepinfra`), DeepSeek (`deepseek`), MiniMax (`minimax`), Qwen
(`qwen`), OpenRouter (`openrouter`), Z.ai (`zai`), GitHub Copilot
(`github-copilot`), Cursor (`cursor`), Windsurf (`windsurf`), Kiro (`kiro`), and
Ollama Cloud (`ollama-cloud`) — 6 ship shown by default: Claude, ChatGPT,
Antigravity, Kimi, DeepInfra and DeepSeek) plus **31 hidden templates without a
scraper** that you can show as your fleet grows (**46 = 15 + 31**):

| group | cards |
|---|---|
| coding plans / agent IDEs | Grok (`xai`), Gemini (`google`), Mistral (`mistral`), Perplexity (`perplexity`), Trae (`trae`) |
| inference APIs / gateways | Groq (`groq`), Together AI (`together`), Cerebras (`cerebras`), Fireworks AI (`fireworks`), Novita AI (`novita`), SiliconFlow (`siliconflow`), Hyperbolic (`hyperbolic`), Nebius AI Studio (`nebius`), Lambda (`lambda`) |
| cloud platforms | Azure OpenAI (`azure-openai`), Vertex AI (`vertex`), AWS Bedrock (`bedrock`), Doubao (`volcengine`), Hunyuan (`hunyuan`), ERNIE (`baidu`) |
| other hosted APIs | Cohere (`cohere`), Hugging Face (`huggingface`), Replicate (`replicate`), SambaNova (`sambanova`), Chutes (`chutes`), OpenCode Zen (`opencode-zen`), Requesty (`requesty`), Vercel AI Gateway (`vercel-ai`) |
| local runtimes | Ollama (`ollama`), llama.cpp (`llama-cpp`), LM Studio (`lmstudio`) |

All 31 cards in the table above ship with `shown: false` and have no `SCRAPERS`
entry. No-scraper templates declare `"windows": []` (several hidden
scraper-backed cards such as Cursor, Kiro, MiniMax and Windsurf declare windows
while still shipping `shown: false`). Ollama Cloud (`ollama-cloud`) is a separate
scraper-backed cloud credits card with four declared windows; local Ollama
(`ollama`) remains in the local runtimes row above with no scraper.

`shown: false` means **not available**: templates are excluded from the
dashboard grid, the "Available" panel, `summary.providers`,
`summary.total_providers`, the text renderer and the agent's provider list.
Show one in the Cards view (or `PUT /api/cards/<id>` with `"shown": true`)
and it appears on the next scrape tick — as UNAVAILABLE until a scraper reports
measurements for it. Hidden cards still appear in `GET /api/cards` and the Cards
view so they can be shown.

Gemini is represented twice on purpose: `gemini` (label *Antigravity*) tracks
Google Code Assist OAuth accounts, while `google` is the AI Studio / Gemini API
card. Show whichever you actually use. Research for consumer web/IDE quotas
(Gemini App, Grok, Cursor, Windsurf, Kiro, Perplexity, Trae, Ollama Cloud and
local runtimes) and the implementation roadmap for llama.cpp live in
[`scraper-plan.md`](scraper-plan.md).
```

`new_string`:
```text
A fresh checkout ships **47 cards**: **17 scraper-backed** ones (Claude
(`anthropic`), ChatGPT (`openai`), Antigravity (`gemini`), Kimi (`moonshot`),
DeepInfra (`deepinfra`), DeepSeek (`deepseek`), MiniMax (`minimax`), Qwen
(`qwen`), OpenRouter (`openrouter`), Z.ai (`zai`), GitHub Copilot
(`github-copilot`), Cursor (`cursor`), Windsurf (`windsurf`), Kiro (`kiro`),
Ollama Cloud (`ollama-cloud`), Grok (`xai`), and Gemini App (`gemini-app`) — 6
ship shown by default: Claude, ChatGPT, Antigravity, Kimi, DeepInfra and DeepSeek)
plus **30 hidden templates without a scraper** that you can show as your fleet
grows (**47 = 17 + 30**):

| group | cards |
|---|---|
| coding plans / agent IDEs | Gemini (`google`), Mistral (`mistral`), Perplexity (`perplexity`), Trae (`trae`) |
| inference APIs / gateways | Groq (`groq`), Together AI (`together`), Cerebras (`cerebras`), Fireworks AI (`fireworks`), Novita AI (`novita`), SiliconFlow (`siliconflow`), Hyperbolic (`hyperbolic`), Nebius AI Studio (`nebius`), Lambda (`lambda`) |
| cloud platforms | Azure OpenAI (`azure-openai`), Vertex AI (`vertex`), AWS Bedrock (`bedrock`), Doubao (`volcengine`), Hunyuan (`hunyuan`), ERNIE (`baidu`) |
| other hosted APIs | Cohere (`cohere`), Hugging Face (`huggingface`), Replicate (`replicate`), SambaNova (`sambanova`), Chutes (`chutes`), OpenCode Zen (`opencode-zen`), Requesty (`requesty`), Vercel AI Gateway (`vercel-ai`) |
| local runtimes | Ollama (`ollama`), llama.cpp (`llama-cpp`), LM Studio (`lmstudio`) |

All 30 cards in the table above ship with `shown: false`, declare `"windows": []`
and have no `SCRAPERS` entry (group counts `4 + 9 + 6 + 8 + 3 = 30`). Several
hidden scraper-backed cards such as Cursor, Kiro, MiniMax, Windsurf, Grok (`xai`)
and Gemini App (`gemini-app`) declare windows while still shipping
`shown: false`. Ollama Cloud (`ollama-cloud`) is a separate scraper-backed cloud
credits card with four declared windows; local Ollama (`ollama`) remains in the
local runtimes row above with no scraper.

`shown: false` means **not available**: templates are excluded from the
dashboard grid, the "Available" panel, `summary.providers`,
`summary.total_providers`, the text renderer and the agent's provider list.
Show one in the Cards view (or `PUT /api/cards/<id>` with `"shown": true`)
and it appears on the next scrape tick — as UNAVAILABLE until a scraper reports
measurements for it. Hidden cards still appear in `GET /api/cards` and the Cards
view so they can be shown.

Three Google cards are separate on purpose: `gemini` (label *Antigravity*)
tracks Google Code Assist / Antigravity OAuth pools, `google` (label *Gemini*)
is the AI Studio / Gemini API card, and `gemini-app` (label *Gemini App*) tracks
consumer Gemini web app 5-hour and weekly compute pools from
`gemini.google.com/usage` via `GEMINI_WEB_COOKIE`. Each has its own card id;
`gemini-app` registers only `SCRAPERS['gemini-app']` and never overwrites
`SCRAPERS.gemini` or the scraperless `google` template. Show whichever you
actually use. Remaining research for consumer web/IDE quotas (Perplexity, Trae
and other surfaces) and the implementation roadmap for llama.cpp and local
runtimes live in [`scraper-plan.md`](scraper-plan.md).
```

- [ ] **Step 9: Run all task verification gates and check touched files**

Run every gate from repo root:

```bash
npx tsx --test --test-name-pattern="^gemini-app:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
git status --short
```

Expected:
- Focused run: exit `0`, `ℹ tests 13`, `ℹ pass 13`, `ℹ fail 0`.
- `npm test`: exit `0`, `ℹ tests 159`, `ℹ pass 159`, `ℹ fail 0`.
- `npm run typecheck`: exit `0`, no errors.
- `npm run cards:check`: exit `0`, output contains `cards: 47` (`cards: 47 (6 shown)` in a clean checkout without user overrides, or `cards: 47 (7 shown)` on this machine's main checkout due to gitignored `data/cards/github-copilot.json` override `shown: true` — do not fail on the parenthetical), contains exact row `  tmpl  gemini-app     Gemini App          2w  shipped` (`tmpl` because hidden, `2w`, `shipped`), has NO `warn` or `FAIL` line for `gemini-app` or `xai`, and ends with `cards:check OK`. (`gemini-app` windows are `percent` display with `five_hour`/`weekly` tiers so no metered-percent warning is emitted.)
- `git status --short` shows ONLY these 8 deliverable paths — 6 unstaged-modified tracked files (` M `) and 2 untracked new files (`?? `), with no `data/state.json`, `package.json`, `README.md`, `dist-ui/` or other card files modified: ` M .env.example`, ` M AGENTS.md`, ` M docs/cards.md`, ` M docs/setup.md`, ` M src/scraper/collect.ts`, ` M test/unit.test.ts`, `?? config/cards/gemini-app.json`, `?? src/scraper/providers/gemini-app.ts`. (Gitignored `.superpowers/` ledger files are not shown by default.) If any other non-ignored file was modified or created by a command, clean up ONLY your own accidental artifact (never touch others' files).

- [ ] **Step 10: Pre-commit secret scans, stage 8 explicit paths, and commit**

Run the added-lines-only secret scan on the **6 modified tracked files** (NEVER run raw `grep sk-ant-sid docs/setup.md`, which hits pre-existing Claude example lines 46 and 72 — untouched) and the full-file secret scan on BOTH **new files**:

```bash
git diff HEAD -U0 -- src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md docs/cards.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
grep -nE "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/gemini-app.ts config/cards/gemini-app.json; echo "exit=$?"
```

Expected: both commands print `exit=1` (grep found zero token-pattern matches — clean). If either finds a match, fix your added line (never introduce fake secrets matching those prefixes) and re-run both scans until `exit=1`.

Stage ONLY the exact 8 deliverable paths and commit ONE commit (never `git add .` or bare `git add -A`, do NOT push, do NOT restart the Windows service, do NOT edit `package.json`/`README.md` version or version history):

```bash
git add src/scraper/providers/gemini-app.ts config/cards/gemini-app.json src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md docs/cards.md
git commit -m "feat(scraper): add Gemini App consumer usage scraper for gemini-app card"
git status --short
git log -1 --stat --oneline
```

Expected: `git status --short` prints nothing (clean working tree); `git log -1 --stat --oneline` shows ONE commit touching exactly these 8 files (`src/scraper/providers/gemini-app.ts`, `config/cards/gemini-app.json`, `src/scraper/collect.ts`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`, `docs/cards.md`). Record the commit SHA and verification results (focused 13/13, full 159/159, typecheck exit 0, `cards:check` `cards: 47` + `gemini-app` row) in the task report — never include raw cookies or account identifiers.
