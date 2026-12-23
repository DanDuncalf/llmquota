# Ollama Cloud Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement and register the Ollama Cloud (`ollama-cloud`) balance scraper reading documented `GET /api/balance` via `OLLAMA_API_KEY` (direct cloud) or an unsigned-header local daemon proxy (`OLLAMA_HOST` fallback), reporting modern monthly USD credit usage, legacy session/weekly pools, and positive purchased credits with a ≥60s cache and 429 `Retry-After` backoff, backed by a new hidden card and full unit coverage and truthful docs.

**Architecture:** One pure-producer provider module `src/scraper/providers/ollama-cloud.ts` exporting a pure mapper `parseOllamaBalance(payload, nowMs)` and a thin async wrapper `scrapeOllamaCloud(deps?)` over `httpJsonMeta` (or injected `fetchJson`). The wrapper calls `https://ollama.com/api/balance` with Bearer auth ONLY when trimmed `OLLAMA_API_KEY` is set, and otherwise calls `<normalized OLLAMA_HOST>/api/balance` (default `http://127.0.0.1:11434`) with NO `Authorization` header. It caches non-empty successful rows per hashed credential identity for 60s in an injectable `OllamaCaches` bag (module-level `defaultCaches` for zero-arg daemon calls), caches 429 backoff rows until `Retry-After` expiry, and returns a lone undeclared `ollama-balance` `unavailableBucket` on empty/provider failures (never throws). Registered as `'ollama-cloud': scrapeOllamaCloud` in `SCRAPERS` with four optional windows on new hidden card `config/cards/ollama-cloud.json`; local `ollama` card and local `ollama` registry key stay untouched. Enrichment and gating remain downstream in `finalizeBuckets()`. Tests append to `test/unit.test.ts` with namespace `ollamaCloudMod`, `ollamaCloud*` helpers, fake clocks and injected transport only (zero external network or localhost daemon calls).

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 card/state schemas (`CardSpecSchema`, `StateSchema`), `node:crypto` `sha256` cache keys, shared helpers from `src/scraper/providers/base.ts`, shared headroom/backup helpers from `src/lib/availability.ts`.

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

**WP-04 Ollama Cloud-specific global constraints (binding on Task 11):**

- **Exact endpoints, headers, and credential-host isolation:** Direct cloud path calls ONLY `GET https://ollama.com/api/balance` (exported constant `OLLAMA_CLOUD_BALANCE_URL`, no query params, no local proxy call before or after) and ONLY when `(env.OLLAMA_API_KEY ?? '').trim()` is non-empty. Pass `init` with `method: 'GET'` and `redirect: 'manual'` and `headers` object literal having exactly two keys: `Authorization` set to `'Bearer ' + apiKey` (using the trimmed key) and `Accept` set to `'application/json'` and `HTTP_TIMEOUT_MS` as the 3rd argument to `deps.fetchJson ?? httpJsonMeta`. NEVER send `Authorization` or `OLLAMA_API_KEY` to `OLLAMA_HOST` or any local/arbitrary host, and NEVER fall back to local proxy after a direct cloud request fails (an explicit `OLLAMA_API_KEY` failure never mixes accounts — GC 13).
- **Local proxy fallback ONLY when `OLLAMA_API_KEY` absent/blank:** call `GET <normalized OLLAMA_HOST>/api/balance` with `init` = `{ method: 'GET', redirect: 'manual', headers: { Accept: 'application/json' } }` — there must be NO `Authorization` key (case-insensitively) in `headers`. Default `OLLAMA_HOST` when unset/blank is exactly `'http://127.0.0.1:11434'` (exported constant `DEFAULT_OLLAMA_HOST`). Normalize via pure `normalizeOllamaHost(env.OLLAMA_HOST)`; invalid URL, non-`http(s):` scheme, or embedded userinfo returns `undefined` → scraper returns a lone `ollama-balance` placeholder with 0 network fetches. Local HTTP 404 → lone `ollama-balance` unavailable reason containing exact substring `set OLLAMA_API_KEY or upgrade/sign in to local Ollama` (never loops, never retries 404 within the call, never falls back to cloud without key, not cached as success). Local network/timeout failure → lone `ollama-balance` unavailable reason mentioning local Ollama proxy and `OLLAMA_API_KEY` (no secret).
- **ONLY `/api/balance` fetched — `/api/me` OMITTED and `/api/usage` NEVER called in MVP:** OMIT optional `POST /api/me` plan-label enrichment entirely (allowed by WP-04 matrix 8's `(if included)` scope) and NEVER call `/api/usage`. Every fetched URL must end with `/api/balance` and use method `GET` (asserted across direct, local, error, and cache paths by matrix 8's transport test). No `src/scraper/usage/build.ts`, `catalogs.ts`, or card `usage` selector wiring (Task 12 `UNUSED`).
- **Single-account MVP, exact provider/window/placeholder ids:** read `deps.env ?? process.env` variable `OLLAMA_API_KEY` directly (trimmed) — NO `keyedAccounts` loop and ignore `OLLAMA_API_KEY_2` so declared window ids never collide. Omit `account` on every row (`account === undefined`); stamp `provider: 'ollama-cloud'`. Declared window ids are ONLY `ollama-monthly`, `ollama-session`, `ollama-weekly`, `ollama-purchased` (all four `"optional": true` in card JSON). Provider-level total/empty failure returns exactly ONE `unavailableBucket` with undeclared `model_id: 'ollama-balance'`, `display_name: 'Ollama Cloud'`, `window_label: 'Balance'`, `tier_type: 'periodic_fixed'` (never a declared window id on the provider placeholder, never an `info_only` row).
- **Pure parser determinism and units:** `parseOllamaBalance(payload: unknown, nowMs: number): RawBucket[]` never calls `Date.now()` or `resetSecondsFrom` and never throws. Compute `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))` and `resets_at = new Date(endMs).toISOString()` from explicit `nowMs`, with `last_updated: new Date(nowMs).toISOString()` on `planWindowBucket`/`meteredBucket` rows. Parse timestamps via `timestampMsFrom` (ISO strings accepted; epoch seconds/ms in 2001–2100 accepted). Modern `allowance_usd` and `balance_usd` are USD dollars with `balance_usd` **remaining**; legacy `remaining_percent` is **0–100 remaining** (invert to used); `purchased.balance_usd` is USD dollars (`roundMoney` default 4 decimals).
- **Monthly and purchased field discipline:** `ollama-monthly` sets `tier_type: 'periodic_fixed'`, `window_label: 'Monthly credits'`, and `limit_label` built via `'$' + bal.toFixed(2) + ' of $' + allowance.toFixed(2) + ' left'` (equivalent to the JS template string with a dollar sign before each interpolated number, yielding `'$72.50 of $100.00 left'` on matrix 1), NO `capacity.balance_usd`, NO `limit_window_hours`, and NO `hours` on the card window. NEVER attach `renewal` on ANY Ollama bucket (spec §8B line 1362 forbids deriving `renewal` from credit reset `period.until`). `ollama-session` has `window_label: 'Session'`, `limit_window_hours: 5`; `ollama-weekly` has `window_label: 'Weekly'`, `limit_window_hours: 168`. `ollama-purchased` is emitted ONLY when `purchased.balance_usd` is finite `> 0` via `meteredBucket` with `balance_usd: roundMoney(purchasedBal)`, `backup_enabled: true`, `notes: 'Drawn after included credits; unexpired credits only'`, and NO `resets_at`/`balance_credits`/`spend_usd`; `$0` (and negative/missing) purchased is omitted. Never call `enrichBucket()`, `gateBlockedPlanWindows()`, or `finalizeBuckets()` inside `ollama-cloud.ts`.
- **≥60s cache and 429 backoff via injectable `OllamaCaches`:** cache TTL constant `OLLAMA_BALANCE_CACHE_TTL_MS = 60_000` (exact 60s). Cache entries live in `caches.balances: Map<string, OllamaCacheEntry>` keyed by credential identity `key:<sha256 hex of trimmed OLLAMA_API_KEY>` (direct) or `local:<normalizedBase>` (local proxy). Cache ONLY parser results with `parsed.length > 0` that contain at least one non-`unavailable` row (never cache placeholder-only or all-unavailable results). Success cache hit rule is `atMs - fetchedAtMs < OLLAMA_BALANCE_CACHE_TTL_MS` (at exact `+60_000` ms it refreshes). On HTTP 429 with finite numeric `retryAfterSeconds` = `r` where `r > 0`: emit unavailable reason exactly `Ollama Cloud rate limit (HTTP 429) — retry in ${r}s` and store a backoff entry in `caches.balances` with `backoffUntilMs = atMs + r * 1000`; on 429 without a positive finite `retryAfterSeconds`: reason `'Ollama Cloud rate limit (HTTP 429)'` and default backoff `60_000` ms. While `atMs < backoffUntilMs`, return the cached failure row with ZERO additional network fetches. Store and return shallow copies of buckets and `capacity` (`copyBuckets`) so caller mutations never corrupt cached data. `scrapeOllamaCloud` uses `deps.caches ?? defaultCaches` where `defaultCaches = createOllamaCaches()` is module-level so zero-arg daemon calls share it. Tests NEVER sleep in real time — they inject a mutable `nowMs: () => clock` and fresh `createOllamaCaches()` (except the deliberate `defaultCaches` sharing check).
- **Error secrecy and never-throw contract:** use `httpJsonMeta` (never `httpJson`, which auto-retries 5xx) or injected `fetchJson`; never retry inside a call on 401/403/404/429/5xx. Wrap `scrapeOllamaCloud` body in outer `try/catch` plus inner fetch `try/catch` so it NEVER throws. Build `unavailable_reason`/`notes` ONLY from fixed templates and numeric `err.status` / finite positive `err.retryAfterSeconds` — NEVER interpolate `err.message`, `err.body`, `err.url`, `String(err)`, stack text, or `JSON.stringify(payload)`, and never `console.log`/`console.error` in `ollama-cloud.ts`. Pinned exact non-429 reasons matching the reference code verbatim — direct path: 401 → `'Ollama Cloud key rejected (HTTP 401)'`, 403 → `'Ollama Cloud account forbidden or suspended (HTTP 403)'`, 404 → `'Ollama Cloud balance endpoint not found (HTTP 404)'`, any other `HttpError` status → `Ollama Cloud balance request failed (HTTP ${err.status})`, non-`HttpError` (timeout/network/invalid JSON) → `'Ollama Cloud balance request failed or timed out'`; local path: 401 → `'Local Ollama proxy authentication failed (HTTP 401) — set OLLAMA_API_KEY'`, 403 → `'Local Ollama proxy access forbidden (HTTP 403) — set OLLAMA_API_KEY'`, 404 → `'Local Ollama proxy has no /api/balance route — set OLLAMA_API_KEY or upgrade/sign in to local Ollama'`, any other `HttpError` status → `Local Ollama proxy balance request failed (HTTP ${err.status})`, non-`HttpError` → `'Local Ollama proxy balance request failed or timed out — check OLLAMA_HOST or set OLLAMA_API_KEY'`, invalid `OLLAMA_HOST` → `'OLLAMA_HOST must be a valid http(s) URL without embedded credentials'`, outer catch-all → `'Ollama Cloud balance scrape failed unexpectedly'`. `JSON.stringify(result)` must never contain the API key value.
- **Card, registration, local-card and docs invariants:** `config/cards/ollama-cloud.json` pins `id: "ollama-cloud"`, `label: "Ollama Cloud"`, `company: "Ollama"`, `url: "https://ollama.com/settings"`, `website: "https://ollama.com"`, `palette: "amber"` (verified in `PALETTE_NAMES`), `order: 442`, `aliases: ["ollama cloud", "ollama turbo", "ollama pro cloud"]` (no plain `"ollama"`, no alias collisions), `shown: false`, `usage: {}`, `notes` verbatim from spec §8B, and NO `billing` key. Register ONLY `'ollama-cloud': scrapeOllamaCloud` in `SCRAPERS` — NEVER add `'ollama'` to `SCRAPERS` and NEVER edit `config/cards/ollama.json`. All 17 runbook Global Constraints apply (including version freeze on `package.json`/`README.md` and explicit-path staging only). All 8 deliverable files ship in ONE commit; no `src/ui/**` changes so do NOT run `ui:build`.

## Plan Notes and Reconciliations

- **Task numbering and brief extraction:** WP-04 ships cohesively in **one self-contained task**, `### Task 11: Ollama Cloud balance scraper, new card, registration, and docs` ONLY. **Task 12 is `UNUSED`** — usage rollups from `/api/usage` are explicitly excluded from MVP, so there is NO `### Task 12` heading and no usage-catalog/table wiring. All `##` sections (`Global Constraints`, `Plan Notes and Reconciliations`, `File Structure`) sit BEFORE `### Task 11:` and nothing non-task follows Task 11, so `task-brief PLAN 11` extracts Task 11 to EOF cleanly.
- **`/api/me` omission and matrix 8 coverage:** ledger WP-04 line 443 allows best-effort `POST /api/me` label enrichment only as optional and matrix 8 marks `/api/me` `(if included)`. We **OMIT `/api/me` in MVP**: fewer endpoints, zero extra failure surface, and zero chance of mislabeling a legacy plan from an unverified Go-source-only endpoint. Matrix 8 is therefore satisfied by asserting that **no `/api/me` (or `/api/usage`) request is ever made**: test 12 logs URLs across direct success, local proxy success, and HTTP 405 transport failure and asserts all 3 calls have `init.method === 'GET'` and `url.endsWith('/api/balance')` and never contain `/api/me` or `/api/usage`. Because `fetchJson` is injected, even a hypothetical 405 from `/api/balance` is handled by the normal error path — never retried.
- **`resets_at` ISO string normalization (`.000Z`):** WP-04 matrix 1 wrote `"2026-10-15T09:30:00Z"` and spec legacy fixture wrote `"2026-10-01T07:00:00Z"`, while the binding Common parser rule (ledger line 343) pins `resets_at = new Date(endMs).toISOString()`, which always emits milliseconds: `'2026-10-15T09:30:00.000Z'`, `'2026-10-01T07:00:00.000Z'`, and `'2026-10-05T00:00:00.000Z'`. Epoch instants are identical; tests assert the exact `.000Z` strings returned by `toISOString()` (and never compare raw `period.until` strings). `reset_in_seconds` uses `nowMs` explicitly: matrix 1 `nowMs = Date.parse("2026-10-15T09:30:00Z") - 7200_000` gives exactly `7200`; matrix 2 session test uses `nowMs = Date.parse('2026-10-01T05:00:00Z')` so `resets_at` 2 hours later gives `reset_in_seconds === 7200` and explicitly `assert.notEqual(..., 5 * 3600)` (proving reset comes from response `resets_at`, never `now + 5h`).
- **Monthly fields — `balance_usd`, `limit_window_hours`, `renewal` choices (all pinned and tested):**
  - Spec line 1339 says "Attach `balance_usd` on bucket if helpful, but row display stays `percent`". We **omit** `balance_usd` from `ollama-monthly` capacity so remaining included dollars live only in `limit_label` (`'$72.50 of $100.00 left'`) and cannot confuse percent-bar currency rendering; tests assert `'balance_usd' in monthly.capacity === false`.
  - Spec line 1336 says compute `limit_window_hours` from `period.from`→`period.until` "if needed". We **omit** `limit_window_hours` on `ollama-monthly` (and `hours` on the card window), matching the Kiro monthly card/bucket convention (`kiro-monthly` omits both): monthly credit periods follow subscription start day and vary in length. `classifyWindow` (`src/lib/windows.ts:85-90` — declared card kind branch first) returns declared card `kind: 'monthly'` before any hours/label heuristic, and `window_label` is `'Monthly credits'` (duration/lifecycle label, never array position). Legacy `ollama-session` and `ollama-weekly` DO set `limit_window_hours: 5` and `168` respectively (verified `planWindowBucket` accepts `limit_window_hours?: number` at `src/scraper/providers/base.ts:430`, and `planWindowBucket` always includes `resets_at` and sets `used_pct` verbatim at lines 443/448 without clamping — so `roundPct` is used on every `used_pct`).
  - `renewal` is NEVER attached on any Ollama row (spec lines 1361–1363: `period.until` is credit reset, not subscription charge date; card has no `billing` block — tests assert `card.billing === undefined` and `row.renewal === undefined`).
- **Legacy malformed pool rule vs parser `[]` contract and Global Constraint 6 (explicit pin):**
  - WP-04 `Interfaces` says `parseOllamaBalance` "returns `[]` when no valid included/purchased data so wrapper emits placeholder" and matrix 5 pins invalid modern math (`balance_usd: 130` beyond tolerance `1e-6` or missing/invalid `period.until`) → pure parser omits monthly and returns `[]` when nothing else valid → wrapper emits lone `ollama-balance` placeholder. We follow matrix 5 verbatim for modern monthly math: invalid modern monthly emits no `ollama-monthly` row and is **not** turned into a declared monthly unavailable row by the parser. If positive `purchased` also exists alongside invalid modern math, parser returns `['ollama-purchased']` (1 row) — asserted explicitly in test 4.
  - For **present legacy pools**, GC 6 applies directly: a non-null `inc.session` (or `inc.weekly`) value is an explicit legacy capability signal from the provider, so a malformed pool (`remaining_percent` missing, non-numeric, `< 0`, or `> 100`, or missing/invalid `resets_at`, or non-object value) emits ONE `unavailableBucket` with **that exact declared `model_id`** (`'ollama-session'` or `'ollama-weekly'`) and fixed reason `'Ollama session pool missing valid remaining_percent or resets_at'` / `'Ollama weekly pool missing valid remaining_percent or resets_at'` — never silently omitted as optional and never fabricated as 0%. A valid sibling pool (`ollama-weekly`) and positive purchased row still render normally alongside it, and `reconcileCardWindows` synthesizes nothing because all 4 windows are `optional: true`.
  - Consequently the exact wrapper rule is: `parsed = parseOllamaBalance(res.data, atMs)`; if **`parsed.length === 0`**, inspect `res.data` (plain non-null non-array object) and `included` (plain non-null non-array object): when `strictNumber(included.allowance_usd)` is finite and `> 0`, return `[ollamaPlaceholder('Ollama balance reported an invalid included balance or reset period')]`; otherwise return `[ollamaPlaceholder('Ollama balance reported no included allowance or funded credits')]` (both lone undeclared `ollama-balance`); otherwise return `parsed` as-is. `parseOllamaBalance` never emits the undeclared `ollama-balance` placeholder itself. `allowance_usd === 0` is an explicit pay-as-you-go capability signal and omits `ollama-monthly` without an unavailable row (allowed by GC 6). Exact matrix 3 `{ included: { allowance_usd: 0, balance_usd: 0 }, purchased: { balance_usd: 0 } }` therefore returns `[]` from the parser and lone `ollama-balance` with exact reason `'Ollama balance reported no included allowance or funded credits'` from `scrapeOllamaCloud`, while matrix 5 empty cases with positive `allowance_usd` (`overBal`, `noUntil`) return lone `ollama-balance` with exact reason `'Ollama balance reported an invalid included balance or reset period'` (all placeholders never cached — test asserts 2 calls on 2 scrapes with the same cache bag).
- **`reconcileCardWindows`, `finalizeBuckets`, and `usableBackup` verified against real source:**
  - `reconcileCardWindows(card, delivered)` (`src/scraper/cards.ts:75-94`): line 81–84 checks `delivered.some((b) => b.unavailable && !declared.has(b.model_id))` and returns `delivered` **by the exact same array reference** before computing missing non-optional windows; line 89 computes `missing` from `!w.optional` only. With all 4 `ollama-cloud` windows `optional: true`, a lone `ollama-balance` placeholder returns unchanged by reference (`assert.equal(reconciled, rows)`, length 1, no `ollama-monthly` synthesized) AND partial delivery `[ollama-monthly]` returns length 1 with no synthesized UNAVAILABLE rows. Tests assert both.
  - `finalizeBuckets(raw, specFor)` (`src/scraper/collect.ts:87-94`) runs `raw.map(enrichBucket)` → `gateBlockedPlanWindows` → `sortByRoutingPriority`. `enrichBucket` (`src/scraper/calculator.ts`) explicitly returns a new object and never mutates its input. Even so, our scraper stores `copyBuckets(parsed)` in cache and returns `copyBuckets(cached.buckets)` on cache hits (shallow copy of bucket and `capacity`), and test 9 deliberately mutates a returned row's `used_pct` and verifies the next cache hit still returns `27.5`.
  - `usableBackup(b: NormalizedQuotaBucket): boolean` (`src/lib/availability.ts:24-30`) takes **ONE bucket** (not an array): returns `false` for plan/unavailable/`info_only` rows and requires `capacity.backup_enabled === true` plus positive `balance_usd`/`balance_credits`. Tests call `usableBackup(finPurchased)` on an enriched positive `ollama-purchased` row (`true`) and `finalized.some((b) => usableBackup(b))` (`false` when `$0` purchased is omitted and only `ollama-monthly` exists).
  - `accountHasHeadroom(spec, rows)` (`src/lib/availability.ts:55-73`) groups non-unavailable `isPlanRow` rows by `classifyWindow` kind and requires ≥10% free in EVERY present cap kind (`monthly` for modern; `five_hour` AND `weekly` for legacy). Modern `used_pct = 27.5` (72.5% free) gives `accountHasHeadroom === true` and `nextPickEligible(...)(finMonthly) === true`. Legacy session 25% used / weekly 60% used gives `true`; setting `weekly.remaining_percent: 0` (`used_pct = 100`) fails the `weekly` kind so `accountHasHeadroom === false` and `finalizeBuckets` gates `ollama-session` to `routing_priority === 999` via `gateBlockedPlanWindows` (asserted in test 2).
  - `nextPickEligible` on a metered row returns `!b.unavailable` by shared design (`src/lib/availability.ts:149`), which is exactly why `$0` `ollama-purchased` rows must be omitted rather than emitted as non-unavailable $0 metered rows (spec lines 1354–1357).
- **Card palette, order, aliases, and window schema verified against real source and all 45 shipped JSON files:**
  - `'amber'` IS in `PALETTE_NAMES` (`src/cards/vocab.ts:12-24`, line 22) and local `ollama` also uses `"amber"` (different card id — no conflict; palette classes are looked up from `src/ui/lib/meta.ts` via card palette name, no UI change).
  - Programmatic scan of all `config/cards/*.json` at HEAD `368429f` (45 files): **no duplicate `order` values exist anywhere**, `ollama` has `order: 440`, and `order: 442` (and `441`) are unused → `order: 442` is collision-free. Local `ollama` aliases are `["ollama", "local models"]`; NO shipped card has alias `"ollama cloud"`, `"ollama turbo"`, or `"ollama pro cloud"` → all 3 new aliases are collision-free and do not include plain `"ollama"` (GC 14).
  - `WINDOW_KINDS` (`src/cards/vocab.ts:28-35`) contains `'five_hour'`, `'weekly'`, `'monthly'`, `'metered'` — all 4 declared `kind` values validate unchanged. `CardWindowSchema` (`src/cards/spec.ts:52-73`) has `display` defaulting to `'percent'`, `optional` optional boolean, `hours` positive ≤9600 optional; we pin `"display": "percent"` explicitly on the three percent windows (and `"currency"` on `ollama-purchased`) for clarity and assert the parsed defaults (`hours: undefined` on monthly/purchased). `CardSpecSchema.notes` max 500 easily fits the 139-character spec notes string.
  - `SCRAPERS` (`src/scraper/collect.ts:34-49`) currently has 14 keys including `'cursor'`, `'windsurf'`, `'kiro'` and NO `'ollama'` key. We add `'ollama-cloud': scrapeOllamaCloud` after `'kiro': scrapeKiro,` and leave `SCRAPERS['ollama'] === undefined` and `config/cards/ollama.json` byte-for-byte unchanged (both asserted in test 6).
- **Single-account signature and `ProviderScraper` assignability:** export `interface OllamaScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number; caches?: OllamaCaches }` and `export async function scrapeOllamaCloud(deps?: OllamaScraperDeps): Promise<RawBucket[]>`. Because `deps` is optional, `scrapeOllamaCloud` is assignable to `ProviderScraper = () => Promise<RawBucket[]>` (`base.ts:18`) without cast and supports `scrapeOllamaCloud()` zero-arg calls sharing module-level `defaultCaches` — exact compatibility with WP-04's `scrapeOllamaCloud(): Promise<RawBucket[]>` and single-account MVP decision (runbook line 456: single-account `OLLAMA_API_KEY` direct read, NOT `keyedAccounts`, because suffixing declared `model_id`s would break card window matching). `nowMs` defaults to `() => Date.now()` in the wrapper only and is read ONCE per scrape into `atMs`, which is also passed to `parseOllamaBalance(res.data, atMs)` and used for cache/backoff timestamps.
- **`normalizeOllamaHost` exact pinned rule:** `normalizeOllamaHost(host?: string): string | undefined` trims input; empty/unset/`undefined` returns `'http://127.0.0.1:11434'` (the default base, so callers never get an unconfigured `undefined`); non-empty input is validated via `new URL(trimmed)` requiring protocol `'http:'` or `'https:'` and empty `u.username`/`u.password` (embedded credentials rejected for secret hygiene), returning `trimmed.replace(/\/+$/, '')` (trailing slashes stripped, path prefix such as `/base` preserved); invalid URLs, non-http(s) schemes (e.g. `ftp:`), or URLs with userinfo return `undefined`. Spec §8A mentions upstream bare-host `envconfig` rewriting; WP-04 pins strict `new URL` http(s) validation instead, so bare hosts without scheme are invalid `OLLAMA_HOST` values (fail closed to UNAVAILABLE with 0 fetches, never guess schemes or ports).
- **`docs/cards.md` counts and table reconciliation (supersedes stale runbook line 451 numbers with verified HEAD `368429f` truth):**
  - Runbook WP-04 line 451 instructed writing `46 = 12 scraper-backed + 34 hidden templates without a scraper` (and "hidden-template count 34 → 35"). Those numbers are **stale/wrong** for current HEAD `368429f`:
    - Baseline `docs/cards.md` says `45 = 11 scraper-backed + 34 without a scraper` and its table wrongly lists `Z.ai (GLM)`, `GitHub Copilot`, `Cursor`, `Windsurf`, `Kiro`, and `OpenRouter` as lacking scrapers — all six already have `SCRAPERS` entries (Cursor/Windsurf/Kiro were added in Tasks 5/7/9 after the baseline doc text was written, and OpenRouter/Z.ai/Copilot already had scrapers too — 6 stale table rows in total, 3 of which moved the true count from 11→14 while the other 3 were pure table errors).
    - Controller-verified programmatic count at HEAD `368429f` using `CardSpecSchema.parse` on all `config/cards/*.json` and `SCRAPERS` from `src/scraper/collect.ts` (re-verified independently by this plan's author with the same script): **45 shipped files = 14 scraper-backed + 31 without a scraper** (`14 + 31 = 45`), all **31** no-scraper cards have `shown: false` AND `windows: []`, and **6** cards ship shown (`anthropic, deepinfra, deepseek, gemini, moonshot, openai`). The 14 scraper-backed ids are `anthropic, cursor, deepinfra, deepseek, gemini, github-copilot, kiro, minimax, moonshot, openai, openrouter, qwen, windsurf, zai`.
  - After WP-04 adds `ollama-cloud` (a new card **with** a `SCRAPERS` entry and 4 declared windows, `shown: false`), the exact truth is:
    - **46 shipped cards = 15 scraper-backed + 31 hidden templates without a scraper** (`15 + 31 = 46`).
    - Scraper-backed rises 14 → 15 (Cursor, Windsurf, Kiro, and Ollama Cloud are all scraper-backed); **no-scraper templates stay 31** (NOT 34 or 35).
    - **6 ship shown by default** — unchanged (new card ships `"shown": false`).
  - The Step 5 single contiguous replacement of `docs/cards.md` Starter library lines 109–139:
    - States `**46 cards**`, `**15 scraper-backed**`, `**31 hidden templates without a scraper**`, and explicit formula `**46 = 15 + 31**`, and names all 15 scraper-backed cards in prose with their ids (Claude, ChatGPT, Antigravity, Kimi, DeepInfra, DeepSeek, MiniMax, Qwen, OpenRouter, Z.ai, GitHub Copilot, Cursor, Windsurf, Kiro, Ollama Cloud), noting which 6 ship shown.
    - Builds the "without a scraper" table with **ONLY the exact 31 actual no-scraper cards**: group counts `5 + 9 + 6 + 8 + 3 = 31`, verified by script to be 31 unique ids with **zero** overlap with the 15 scraper-backed ids (`xai, google, mistral, perplexity, trae` [5]; `groq, together, cerebras, fireworks, novita, siliconflow, hyperbolic, nebius, lambda` [9]; `azure-openai, vertex, bedrock, volcengine, hunyuan, baidu` [6]; `cohere, huggingface, replicate, sambanova, chutes, opencode-zen, requesty, vercel-ai` [8]; `ollama, llama-cpp, lmstudio` [3]). Local `Ollama (ollama)`, `llama.cpp`, and `LM Studio` stay in local runtimes (`llama.cpp` gets its scraper in WP-09 later, not in WP-04). `Ollama Cloud` is NEVER placed in that table and is explicitly described in prose right below it as the separate scraper-backed card.
    - Fixes the stale sentence claiming templates declare `"windows": []` by scoping `"windows": []` to **no-scraper templates** (true for all 31 today, verified) and noting that hidden scraper-backed cards such as Cursor, Kiro, MiniMax and Windsurf do declare windows (verified: `cursor` 4, `kiro` 2, `minimax` 2, `windsurf` 4 windows while `shown: false`).
    - Leaves the `shown: false` and Gemini/research paragraphs unchanged in meaning (the research paragraph legitimately points to `scraper-plan.md` for research on quotas including Ollama Cloud — kept verbatim so the diff stays minimal and truthful).
- **Commit path count (8 explicit paths, NOT 9):** prompt listed 8 paths and asked to verify count — exact deliverable count is **8**: 2 new files (`config/cards/ollama-cloud.json`, `src/scraper/providers/ollama-cloud.ts`) + 6 modified tracked files (`src/scraper/collect.ts`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`, `docs/cards.md`). Stage all 8 by exact name in one `git add` command; never `git add .` or bare `git add -A`.
- **Shared `test/unit.test.ts` bindings at HEAD `368429f` (file has 4138 lines, ZERO case-insensitive `ollama` matches — verified `grep -niE "ollama" test/unit.test.ts` exit 1):**
  - **Already bound — REUSE, never re-import or redeclare:** `test` (line 12), `assert` (line 13), `enrichBucket` (line 19), `usableBackup` (line 29), `accountHasHeadroom` (line 31), `nextPickEligible` (line 33), type `Provider` (line 74), `scraperBase` (line 1334 — supplies `scraperBase.HttpError`, `typeof scraperBase.httpJsonMeta`, `scraperBase.HTTP_TIMEOUT_MS`), `CardSpecSchema` (line 1651), `reconcileCardWindows` (line 1652), `finalizeBuckets` and `SCRAPERS` (line 1653), type `LoadedCard` (line 1654), and Kiro's imports **`kiroFs`** (`import * as kiroFs from 'node:fs';` line 3442 — reused as our `node:fs` binding so NO additional `node:fs` namespace import is added) and **`StateSchema`** (line 3443, `import { StateSchema } from '../src/types/state-schema.js';` — already bound, reused for `StateSchema.safeParse`).
  - **New top-level bindings added by Step 1 (all verified ABSENT from `test/unit.test.ts`):** ONE new import `import * as ollamaCloudMod from '../src/scraper/providers/ollama-cloud.js';` plus `interface OllamaCloudCallRecord` and helper functions `ollamaCloudNowMs`, `ollamaCloudModernPayload`, `ollamaCloudLegacyPayload`, `ollamaCloudTestCard`, `ollamaCloudSpecFor`, `ollamaCloudMakeFetch`, `ollamaCloudAssertPlaceholder` (all prefixed `OllamaCloud`/`ollamaCloud`).
  - **Lazy card JSON read for clean RED:** `ollamaCloudTestCard()` reads `config/cards/ollama-cloud.json` via `kiroFs.readFileSync` **inside the function body**, which is called only inside `test(...)` bodies — never as a top-level `const`. Therefore in Step 2 (when neither `ollama-cloud.ts` nor `ollama-cloud.json` exists yet) module evaluation of `test/unit.test.ts` reaches only the single new top-level import and fails cleanly with `ERR_MODULE_NOT_FOUND` for `ollama-cloud.js`, never an `ENOENT` fs error.
  - `tsconfig.json` `include` is `["src", "src/**/*.json"]`, so `npm run typecheck` (`tsc --noEmit`) typechecks `ollama-cloud.ts` and `collect.ts`; `tsx --test test/unit.test.ts` executes the appended test code. All code uses strict-safe narrowing (`assert.ok` before property access on `find` results, `Record<string, unknown>` casts on fixture internals) and zero `any` casts.
- **TDD RED/GREEN structure and verification replay (performed offline by planner in a temp dir OUTSIDE the repo):** `src/scraper/providers/ollama-cloud.ts` and `config/cards/ollama-cloud.json` are brand-new files at execution time. Step 1 appends ALL 12 `test('ollama-cloud: ...')` tests up front in one block via namespace `ollamaCloudMod`. Step 2 runs focused `--test-name-pattern="^ollama-cloud"` and fails at **module load with `ERR_MODULE_NOT_FOUND`** (`Error [ERR_MODULE_NOT_FOUND]: Cannot find module '.../src/scraper/providers/ollama-cloud.js' imported from .../test/unit.test.ts`, summary `ℹ pass 0`, `ℹ fail 1`, exit code 1) — the valid brand-new-module RED explicitly allowed by ledger §5 Stage A line 169. Step 3 writes the complete `ollama-cloud.ts`, complete `config/cards/ollama-cloud.json`, and updates `src/scraper/collect.ts` in full (no stub exports or partial scaffolds); full GREEN requires all of Step 3 because test 6 asserts `SCRAPERS['ollama-cloud'] === ollamaCloudMod.scrapeOllamaCloud` and parses the card JSON. Step 4 verifies focused GREEN. Step 5 applies docs/env anchors (unique exact old strings verified at HEAD `368429f` — each matches exactly once in its file). Step 6 runs all 4 gates. Step 7 runs secret scans and commits the 8 explicit paths. All tests inject `fetchJson` or pass `caches`/fixtures — **zero external network calls and zero requests to `http://127.0.0.1:11434`** (all local-path URLs are intercepted by the injected fake `fetchJson` spy and never sent over a socket). Planner replay results in isolated temp dir with junctioned `node_modules` and repo HEAD `368429f` sources: Step 2 RED reproduced `ERR_MODULE_NOT_FOUND` (`pass 0`, `fail 1`); Step 4 focused GREEN reproduced `ℹ tests 12 / ℹ pass 12 / ℹ fail 0`; Step 6 `npm test` `ℹ tests 136 / ℹ pass 136 / ℹ fail 0` (`136 = 124 pre-existing + 12 new`), `npm run typecheck` exit 0, `npm run cards:check` exit 0 with `cards: 46 (6 shown)`, `tmpl  ollama-cloud   Ollama Cloud        4w  shipped`, zero warnings for `ollama`/`ollama-cloud`, and `cards:check OK`. Temp dir and junction were cleaned up afterward and no repo files other than this plan were created or modified.
- **Secret-scan pre-existing `sk-ant-sid` lines (HEAD `368429f`):** `docs/setup.md` contains `sk-ant-sid` ONLY on pre-existing Claude session-key documentation lines **44** (`CLAUDE_SESSION_KEY=sk-ant-sid01-...`) and **70** (`CLAUDE_SESSION_KEY=sk-ant-sid…`) — NEVER edit, move, or delete those lines and NEVER run raw `grep sk-ant-sid docs/setup.md` as a pass/fail gate. Use the added-lines-only `git diff HEAD -U0` `grep '^+'` filter on the 6 modified tracked files (the untracked new card JSON is covered by the separate full-file grep on both new files). Placeholder text `OLLAMA_API_KEY=your_ollama_key_here` in `docs/setup.md` matches none of the secret regexes.
- **Files intentionally NOT touched:** `config/cards/ollama.json` (local card identity/windows/notes unchanged), `data/` (including `data/state.json` and `data/cards/` — `data/cards` on this machine contains ONLY `github-copilot.json` and `openrouter.json`, neither overriding `ollama-cloud`, so registry count is 46 unique cards), `.env` (never read or edited), `package.json` / `package-lock.json` / `README.md` version history (GC 17), `docs/scraper-plan.md` (reconciliations recorded here), `src/types/*` (existing `RawBucket`/`capacity` fields suffice), `src/scraper/usage/build.ts` / `catalogs.ts` (Task 12 UNUSED), `src/ui/**` and `dist-ui/` (zero UI changes → do NOT run `npm run ui:build`).
- **Live verification (controller-only after Task 11 review is clean; NEVER run by implementer unit tests or plan author):** run ledger §7's direct-call snippet with `WP_MODULE="./src/scraper/providers/ollama-cloud.ts"`, `WP_FN="scrapeOllamaCloud"`, `WP_SECRET_VARS="OLLAMA_API_KEY"`. It imports `./src/env.js`, calls `scrapeOllamaCloud()` directly (writes zero files, never touches `data/state.json`), and checks its secret-leak guard on `OLLAMA_API_KEY`. Check `Boolean(process.env.OLLAMA_API_KEY)` without printing the value; if absent, run the child process with `OLLAMA_API_KEY` unset only if the controller chooses to probe local proxy reachability (otherwise record no-credential path via unit-tested result) and record `VERIFIED` or `UNAVAILABLE (reason category)` / `NO CREDENTIAL — unavailable path verified` in `.superpowers/sdd/progress.md`. Never flip `shown` to `true` during live verification.

## File Structure

- Create `src/scraper/providers/ollama-cloud.ts` — pure `parseOllamaBalance(payload, nowMs)`, `normalizeOllamaHost(host?)`, cache constants/types/factory (`OLLAMA_BALANCE_CACHE_TTL_MS`, `OllamaCacheEntry`, `OllamaCaches`, `createOllamaCaches`), `OllamaScraperDeps`, and `scrapeOllamaCloud(deps?)` wrapper over `httpJsonMeta` with fixed non-secret reasons and undeclared `ollama-balance` placeholder.
- Create `config/cards/ollama-cloud.json` — new hidden card `ollama-cloud` (`shown: false`, `palette: "amber"`, `order: 442`, non-colliding aliases, 4 `optional: true` declared windows, `usage: {}`, spec notes, no `billing`).
- Modify `src/scraper/collect.ts` — import `scrapeOllamaCloud` and add `'ollama-cloud': scrapeOllamaCloud` to `SCRAPERS` (local `'ollama'` stays absent).
- Modify `test/unit.test.ts` — append one fresh namespace import (`ollamaCloudMod`), `ollamaCloud*` helpers, and 12 `test('ollama-cloud: ...')` tests covering WP-04 matrix items 1–8 plus reconciliation, malformed legacy pool, and cache details.
- Modify `.env.example` — blank `OLLAMA_API_KEY=` and commented default `# OLLAMA_HOST=http://127.0.0.1:11434` after `KIRO_API_KEY=` with explicit credential-isolation comments.
- Modify `docs/setup.md` — `ollama-cloud` row in the credential table after `kiro` and a `### Ollama Cloud — /api/balance credits and local proxy fallback` section after Kiro, distinct from local `ollama`.
- Modify `AGENTS.md` — concise Ollama Cloud quirk bullet between the Kiro bullet and the Claude 429 bullet.
- Modify `docs/cards.md` — Starter library counts/table brought to verified truth: 46 cards = 15 scraper-backed + 31 hidden templates without a scraper, 6 ship shown.

---

### Task 11: Ollama Cloud balance scraper, new card, registration, and docs

**Files:**
- Create: `src/scraper/providers/ollama-cloud.ts`
- Create: `config/cards/ollama-cloud.json`
- Modify: `src/scraper/collect.ts` (import line after Kiro import; `'ollama-cloud': scrapeOllamaCloud` entry after `'kiro'` in `SCRAPERS`)
- Test: `test/unit.test.ts` (append complete block at end of file — Step 1)
- Modify: `.env.example` (Ollama Cloud section after `KIRO_API_KEY=`)
- Modify: `docs/setup.md` (credential table row after `kiro`; provider subsection after Kiro subsection before `## Running under WSL2 (or plain Linux)`)
- Modify: `AGENTS.md` (Provider quirks bullet after Kiro bullet and before Claude 429 bullet)
- Modify: `docs/cards.md` (Starter library lines 109–139 contiguous block replacement)

**Interfaces:**
- Consumes (all verified in current repo at HEAD `368429f`):
  - From `src/scraper/providers/base.ts`:
    - `httpJsonMeta<T>(url: string, init?: RequestInit, timeoutMs?: number): Promise<HttpJsonResult<T>>` where `HttpJsonResult<T>` is `{ data: T; status: number; headers: Headers }` (`typeof httpJsonMeta` used as `fetchJson` dep type; wrapper reads only `res.data`)
    - `class HttpError extends Error { constructor(readonly status: number, readonly url: string, readonly body: string, readonly retryAfterSeconds?: number) }` (`base.ts:87-97`) — read ONLY `.status` and `.retryAfterSeconds`, never `.body` or `.message`. `httpJsonMeta` already parses the `Retry-After` header into `HttpError.retryAfterSeconds` via `parseRetryAfter` (`base.ts:137-144, 167`), so `headers` on the result is never needed.
    - `HTTP_TIMEOUT_MS: number` (`15000` default, `base.ts:85`), `strictNumber(raw: unknown): number | undefined` (`base.ts:184` — finite numbers and non-blank numeric strings only, `""` never coerces to 0), `timestampMsFrom(raw: unknown): number | undefined` (`base.ts:192-205` — epoch seconds 1e9–1e11, epoch ms 1e12–1e13, or ISO string in UTC years 2001–2100), `roundPct(n: number): number` (`base.ts:31-33` — clamps 0–100 and rounds to 0.1), `roundMoney(n: number, digits = 4): number` (`base.ts:214`)
    - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:419-455` — verified arg name is `limit_window_hours`; NO `renewal` arg)
    - `meteredBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_usd?: number; balance_credits?: number; spend_usd?: number; spend_period_label?: string; backup_enabled?: boolean; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:375-412` — sets `tier_type: 'metered'` and `used_pct: 0`/`reset_in_seconds: 0` itself; never pass `resets_at`)
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345` — stamps `last_updated` itself, sets `unavailable: true` and `unavailable_reason: reason`)
    - Types `RawBucket` and `ProviderScraper = () => Promise<RawBucket[]>` (`base.ts:12-18`). Do NOT import `keyedAccounts`, `resetSecondsFrom`, or `enrichBucket` into `ollama-cloud.ts`.
  - From `src/lib/availability.ts` / `src/scraper/collect.ts` / `src/scraper/cards.ts` / `src/cards/spec.ts` / `src/types/state-schema.ts` (used in tests via already-bound names):
    - `usableBackup(b: NormalizedQuotaBucket): boolean` (single bucket), `accountHasHeadroom(spec, rows): boolean`, `nextPickEligible(specFor, buckets): (b) => boolean`
    - `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]`, `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined)`, `SCRAPERS: Record<string, ProviderScraper>`, `CardSpecSchema`, `StateSchema`, type `LoadedCard`
  - Test-only already-bound identifiers reused WITHOUT re-import: `test`, `assert`, type `Provider`, `scraperBase`, `kiroFs` (`node:fs` namespace), `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, type `LoadedCard`, `StateSchema`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`.
- Produces (exact runtime/type exports of new file `src/scraper/providers/ollama-cloud.ts` — no default export, no other exports):
  - `export const OLLAMA_BALANCE_CACHE_TTL_MS: number` (value `60_000`)
  - `export const OLLAMA_CLOUD_BALANCE_URL = 'https://ollama.com/api/balance'`
  - `export const DEFAULT_OLLAMA_HOST = 'http://127.0.0.1:11434'`
  - `export interface OllamaCacheEntry { fetchedAtMs: number; buckets: RawBucket[]; backoffUntilMs?: number }`
  - `export interface OllamaCaches { balances: Map<string, OllamaCacheEntry> }`
  - `export function createOllamaCaches(): OllamaCaches`
  - `export interface OllamaScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number; caches?: OllamaCaches }`
  - `export function normalizeOllamaHost(host?: string): string | undefined` — pure normalizer: unset/blank returns `'http://127.0.0.1:11434'`; else validates `http:`/`https:` scheme via `new URL` with no userinfo and strips trailing slashes; returns `undefined` on invalid URL, non-http(s) scheme, or embedded credentials.
  - `export function parseOllamaBalance(payload: unknown, nowMs: number): RawBucket[]` — pure, deterministic mapper returning valid modern/legacy plan rows, declared unavailable rows for malformed present legacy pools, and positive purchased metered row; returns `[]` when `rows.length === 0` (wrapper then emits lone `ollama-balance` placeholder).
  - `export async function scrapeOllamaCloud(deps?: OllamaScraperDeps): Promise<RawBucket[]>` — never throws, never logs secrets, registered as `'ollama-cloud': scrapeOllamaCloud` in `SCRAPERS`; callable as `scrapeOllamaCloud()` for daemon (shares module-level `defaultCaches`).


- [ ] **Step 1: Write the failing Ollama Cloud tests (append complete block to `test/unit.test.ts`)**

Append this exact block at the end of `test/unit.test.ts` (immediately after the final `});` of the last Kiro test at EOF — `test/unit.test.ts` is 4138 lines at HEAD `368429f`). Every import and top-level name below is fresh and verified absent from the file. `test`, `assert`, type `Provider`, `scraperBase`, `kiroFs`, `StateSchema`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, type `LoadedCard`, `usableBackup`, `accountHasHeadroom`, and `nextPickEligible` are already bound earlier in the file — **do NOT re-import or redeclare any of them**:

```ts
// -----------------------------------------------------------------------------
// WP-04 Ollama Cloud: monthly USD credits, legacy pools, purchased wallet
// -----------------------------------------------------------------------------
import * as ollamaCloudMod from '../src/scraper/providers/ollama-cloud.js';

interface OllamaCloudCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function ollamaCloudNowMs(): number {
  return Date.parse('2026-10-15T09:30:00Z') - 7200_000;
}

function ollamaCloudModernPayload(): Record<string, unknown> {
  return {
    included: {
      balance_usd: 72.5,
      allowance_usd: 100,
      period: { from: '2026-09-15T09:30:00Z', until: '2026-10-15T09:30:00Z' },
    },
    purchased: { balance_usd: 25 },
  };
}

function ollamaCloudLegacyPayload(): Record<string, unknown> {
  return {
    included: {
      session: { remaining_percent: 75, resets_at: '2026-10-01T07:00:00Z' },
      weekly: { remaining_percent: 40, resets_at: '2026-10-05T00:00:00Z' },
    },
    purchased: { balance_usd: 25 },
  };
}

function ollamaCloudTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/ollama-cloud.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/ollama-cloud.json',
  };
}

function ollamaCloudSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'ollama-cloud' ? card : undefined);
}

function ollamaCloudMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: OllamaCloudCallRecord[] } {
  const calls: OllamaCloudCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function ollamaCloudAssertPlaceholder(
  rows: ReturnType<typeof ollamaCloudMod.parseOllamaBalance>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'ollama-balance');
  assert.equal(rows[0].provider, 'ollama-cloud');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].tier_type, 'periodic_fixed');
  assert.equal(rows[0].account, undefined);
  assert.ok(!['ollama-monthly', 'ollama-session', 'ollama-weekly', 'ollama-purchased'].includes(rows[0].model_id));
  if (expectedReason !== undefined) {
    assert.equal(rows[0].unavailable_reason, expectedReason);
  } else {
    assert.ok((rows[0].unavailable_reason ?? '').length > 0);
  }
}

test('ollama-cloud: matrix 1 modern credit plan math, labels, schema, headroom and backup', () => {
  const nowMs = ollamaCloudNowMs();
  const rows = ollamaCloudMod.parseOllamaBalance(ollamaCloudModernPayload(), nowMs);
  assert.equal(rows.length, 2);
  const monthly = rows.find((b) => b.model_id === 'ollama-monthly');
  const purchased = rows.find((b) => b.model_id === 'ollama-purchased');
  assert.ok(monthly);
  assert.ok(purchased);

  assert.equal(monthly.provider, 'ollama-cloud');
  assert.equal(monthly.account, undefined);
  assert.equal(monthly.tier_type, 'periodic_fixed');
  assert.equal(monthly.window_label, 'Monthly credits');
  assert.equal(monthly.capacity.used_pct, 27.5);
  assert.equal(monthly.capacity.resets_at, '2026-10-15T09:30:00.000Z');
  assert.equal(monthly.capacity.reset_in_seconds, 7200);
  assert.equal(monthly.capacity.limit_label, '$72.50 of $100.00 left');
  assert.equal(monthly.capacity.limit_label?.includes('$72.50'), true);
  assert.equal(monthly.capacity.limit_label?.includes('$100.00'), true);
  assert.equal('balance_usd' in monthly.capacity, false);
  assert.equal(monthly.capacity.limit_window_hours, undefined);
  assert.equal(monthly.renewal, undefined);
  assert.equal(monthly.last_updated, new Date(nowMs).toISOString());

  assert.equal(purchased.tier_type, 'metered');
  assert.equal(purchased.capacity.balance_usd, 25);
  assert.equal(purchased.capacity.backup_enabled, true);
  assert.equal(purchased.notes, 'Drawn after included credits; unexpired credits only');
  assert.equal('resets_at' in purchased.capacity, false);
  assert.equal(purchased.renewal, undefined);

  const card = ollamaCloudTestCard();
  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 2);
  const finalized = finalizeBuckets(reconciled, ollamaCloudSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));

  const finMonthly = finalized.find((b) => b.model_id === 'ollama-monthly');
  const finPurchased = finalized.find((b) => b.model_id === 'ollama-purchased');
  assert.ok(finMonthly);
  assert.ok(finPurchased);
  assert.equal(usableBackup(finPurchased), true);
  assert.equal(accountHasHeadroom(card, finalized), true);
  assert.equal(nextPickEligible(ollamaCloudSpecFor(card), finalized)(finMonthly), true);
});

test('ollama-cloud: matrix 2 legacy session and weekly invert remaining percent and preserve resets_at', () => {
  const nowMs = Date.parse('2026-10-01T05:00:00Z');
  const rows = ollamaCloudMod.parseOllamaBalance(ollamaCloudLegacyPayload(), nowMs);
  assert.equal(rows.length, 3);
  const session = rows.find((b) => b.model_id === 'ollama-session');
  const weekly = rows.find((b) => b.model_id === 'ollama-weekly');
  assert.ok(session);
  assert.ok(weekly);

  assert.equal(session.capacity.used_pct, 25);
  assert.equal(session.window_label, 'Session');
  assert.equal(session.capacity.resets_at, '2026-10-01T07:00:00.000Z');
  assert.equal(session.capacity.reset_in_seconds, 7200);
  assert.notEqual(session.capacity.reset_in_seconds, 5 * 3600);
  assert.equal(session.capacity.limit_window_hours, 5);
  assert.equal(session.renewal, undefined);

  assert.equal(weekly.capacity.used_pct, 60);
  assert.equal(weekly.window_label, 'Weekly');
  assert.equal(weekly.capacity.resets_at, '2026-10-05T00:00:00.000Z');
  assert.equal(weekly.capacity.reset_in_seconds, Math.round((Date.parse('2026-10-05T00:00:00Z') - nowMs) / 1000));
  assert.equal(weekly.capacity.limit_window_hours, 168);

  const card = ollamaCloudTestCard();
  const finalized = finalizeBuckets(reconcileCardWindows(card, rows), ollamaCloudSpecFor(card));
  assert.equal(accountHasHeadroom(card, finalized), true);

  const spentWeekly = ollamaCloudLegacyPayload();
  ((spentWeekly.included as Record<string, unknown>).weekly as Record<string, unknown>).remaining_percent = 0;
  const spentRows = finalizeBuckets(
    ollamaCloudMod.parseOllamaBalance(spentWeekly, nowMs),
    ollamaCloudSpecFor(card),
  );
  const spentWeeklyRow = spentRows.find((b) => b.model_id === 'ollama-weekly');
  assert.ok(spentWeeklyRow);
  assert.equal(spentWeeklyRow.capacity.used_pct, 100);
  assert.equal(accountHasHeadroom(card, spentRows), false);
  const spentSessionRow = spentRows.find((b) => b.model_id === 'ollama-session');
  assert.ok(spentSessionRow);
  assert.equal(spentSessionRow.routing_priority, 999);
});

test('ollama-cloud: malformed present legacy pool emits declared unavailable row without hiding valid sibling', () => {
  const nowMs = Date.parse('2026-10-01T05:00:00Z');
  const payload = ollamaCloudLegacyPayload();
  const inc = payload.included as Record<string, unknown>;
  (inc.session as Record<string, unknown>).remaining_percent = 105;
  delete (payload as Record<string, unknown>).purchased;
  const rows = ollamaCloudMod.parseOllamaBalance(payload, nowMs);
  assert.deepEqual(rows.map((b) => b.model_id).sort(), ['ollama-session', 'ollama-weekly']);
  const sessionRows = rows.filter((b) => b.model_id === 'ollama-session');
  assert.equal(sessionRows[0].unavailable, true);
  assert.ok((sessionRows[0].unavailable_reason ?? '').length > 0);
  const weeklyRow = rows.find((b) => b.model_id === 'ollama-weekly');
  assert.ok(weeklyRow);
  assert.equal(weeklyRow.capacity.used_pct, 60);

  const badSessionType = ollamaCloudLegacyPayload();
  (badSessionType.included as Record<string, unknown>).session = 'corrupt';
  delete (badSessionType as Record<string, unknown>).purchased;
  const r2 = ollamaCloudMod.parseOllamaBalance(badSessionType, nowMs);
  assert.deepEqual(r2.map((b) => b.model_id).sort(), ['ollama-session', 'ollama-weekly']);
  const card = ollamaCloudTestCard();
  const reconciled = reconcileCardWindows(card, r2);
  assert.equal(reconciled.length, 2);
  assert.equal(reconciled.some((b) => b.model_id === 'ollama-monthly'), false);
});

test('ollama-cloud: matrix 3 zero allowance and matrix 5 invalid modern math yield lone ollama-balance placeholder', async () => {
  const nowMs = ollamaCloudNowMs();
  const payg = { included: { allowance_usd: 0, balance_usd: 0 }, purchased: { balance_usd: 0 } };
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(payg, nowMs), []);

  const overBalWithWallet = ollamaCloudModernPayload();
  (overBalWithWallet.included as Record<string, unknown>).balance_usd = 130;
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(overBalWithWallet, nowMs).map((b) => b.model_id), ['ollama-purchased']);

  const overBal = ollamaCloudModernPayload();
  (overBal.included as Record<string, unknown>).balance_usd = 130;
  overBal.purchased = { balance_usd: 0 };
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(overBal, nowMs), []);

  const noUntil = ollamaCloudModernPayload();
  delete ((noUntil.included as Record<string, unknown>).period as Record<string, unknown>).until;
  delete noUntil.purchased;
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(noUntil, nowMs), []);
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(null, nowMs), []);
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance('bad', nowMs), []);

  const noAllowanceReason = 'Ollama balance reported no included allowance or funded credits';
  const invalidIncludedReason = 'Ollama balance reported an invalid included balance or reset period';
  const card = ollamaCloudTestCard();
  for (const [payload, reason] of [
    [payg, noAllowanceReason],
    [overBal, invalidIncludedReason],
    [noUntil, invalidIncludedReason],
  ] as const) {
    const mock = ollamaCloudMakeFetch(() => payload);
    const res = await ollamaCloudMod.scrapeOllamaCloud({
      fetchJson: mock.fetchJson,
      env: { OLLAMA_API_KEY: 'ollama_test_fake_key_payg' },
      nowMs: () => nowMs,
      caches: ollamaCloudMod.createOllamaCaches(),
    });
    ollamaCloudAssertPlaceholder(res, reason);
    assert.equal(mock.calls.length, 1);
    assert.equal(reconcileCardWindows(card, res), res);
    assert.equal(res[0].unavailable_reason?.includes('ollama_test_fake_key_payg'), false);
  }

  const emptyMock = ollamaCloudMakeFetch(() => payg);
  const emptyCaches = ollamaCloudMod.createOllamaCaches();
  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: emptyMock.fetchJson, env: { OLLAMA_API_KEY: 'k_empty' }, nowMs: () => nowMs, caches: emptyCaches });
  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: emptyMock.fetchJson, env: { OLLAMA_API_KEY: 'k_empty' }, nowMs: () => nowMs, caches: emptyCaches });
  assert.equal(emptyMock.calls.length, 2, 'empty placeholder responses are never cached');

  const zeroAllowanceFundedWallet = {
    included: { allowance_usd: 0, balance_usd: 0 },
    purchased: { balance_usd: 15 },
  };
  const walletRows = ollamaCloudMod.parseOllamaBalance(zeroAllowanceFundedWallet, nowMs);
  assert.equal(walletRows.length, 1);
  assert.equal(walletRows[0].model_id, 'ollama-purchased');
  assert.equal(walletRows[0].capacity.balance_usd, 15);
});

test('ollama-cloud: matrix 4 zero or negative purchased omitted and never a usable backup', () => {
  const nowMs = ollamaCloudNowMs();
  for (const value of [0, -3, 'bad']) {
    const payload = ollamaCloudModernPayload();
    (payload.purchased as Record<string, unknown>).balance_usd = value;
    const rows = ollamaCloudMod.parseOllamaBalance(payload, nowMs);
    assert.deepEqual(rows.map((b) => b.model_id), ['ollama-monthly']);
    assert.equal(rows.some((b) => !b.unavailable && b.tier_type === 'metered' && b.capacity.balance_usd === 0), false);
    const card = ollamaCloudTestCard();
    const finalized = finalizeBuckets(rows, ollamaCloudSpecFor(card));
    assert.equal(finalized.some((b) => usableBackup(b)), false);
  }

  const noPurchased = ollamaCloudModernPayload();
  delete noPurchased.purchased;
  assert.deepEqual(ollamaCloudMod.parseOllamaBalance(noPurchased, nowMs).map((b) => b.model_id), ['ollama-monthly']);

  const precise = ollamaCloudModernPayload();
  (precise.purchased as Record<string, unknown>).balance_usd = 25.123456;
  const preciseRow = ollamaCloudMod.parseOllamaBalance(precise, nowMs).find((b) => b.model_id === 'ollama-purchased');
  assert.ok(preciseRow);
  assert.equal(preciseRow.capacity.balance_usd, 25.1235);
});

test('ollama-cloud: card JSON identity, windows, SCRAPERS entry, local ollama untouched and partial reconcile', () => {
  const card = ollamaCloudTestCard();
  assert.equal(card.id, 'ollama-cloud');
  assert.equal(card.label, 'Ollama Cloud');
  assert.equal(card.company, 'Ollama');
  assert.equal(card.url, 'https://ollama.com/settings');
  assert.equal(card.website, 'https://ollama.com');
  assert.equal(card.palette, 'amber');
  assert.equal(card.order, 442);
  assert.deepEqual(card.aliases, ['ollama cloud', 'ollama turbo', 'ollama pro cloud']);
  assert.equal(card.shown, false);
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.usage, {});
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
      { id: 'ollama-monthly', label: 'Monthly credits', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: true, display: 'percent' },
      { id: 'ollama-session', label: 'Session', kind: 'five_hour', tier: 'periodic_fixed', hours: 5, optional: true, display: 'percent' },
      { id: 'ollama-weekly', label: 'Weekly', kind: 'weekly', tier: 'periodic_fixed', hours: 168, optional: true, display: 'percent' },
      { id: 'ollama-purchased', label: 'Purchased credits', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );

  const localOllama = CardSpecSchema.parse(
    JSON.parse(kiroFs.readFileSync(new URL('../config/cards/ollama.json', import.meta.url), 'utf8')),
  );
  assert.equal(localOllama.id, 'ollama');
  assert.deepEqual(localOllama.aliases, ['ollama', 'local models']);
  assert.deepEqual(localOllama.windows, []);
  assert.equal(localOllama.shown, false);

  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.equal(SCRAPERS['ollama-cloud'], ollamaCloudMod.scrapeOllamaCloud);
  assert.equal(SCRAPERS['ollama'], undefined);

  const monthlyOnly = ollamaCloudMod.parseOllamaBalance(ollamaCloudModernPayload(), ollamaCloudNowMs()).filter(
    (b) => b.model_id === 'ollama-monthly',
  );
  const reconciledPartial = reconcileCardWindows(card, monthlyOnly);
  assert.equal(reconciledPartial.length, 1);
  assert.equal(reconciledPartial[0].model_id, 'ollama-monthly');
});

test('ollama-cloud: matrix 6 direct key path sends Bearer only to ollama.com /api/balance with manual redirect', async () => {
  const fakeKey = 'ollama_test_fake_key_direct';
  const mock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  const rows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: `  ${fakeKey}  `, OLLAMA_HOST: 'http://127.0.0.1:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(rows.length, 2);
  assert.equal(mock.calls.length, 1);
  const call = mock.calls[0];
  assert.equal(call.url, 'https://ollama.com/api/balance');
  assert.equal(call.url.endsWith('/api/balance'), true);
  assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.equal(call.init?.method, 'GET');
  assert.equal(call.init?.redirect, 'manual');
  assert.deepEqual(call.init?.headers, {
    Authorization: `Bearer ${fakeKey}`,
    Accept: 'application/json',
  });
  assert.equal(JSON.stringify(rows).includes(fakeKey), false);
  for (const r of rows) assert.equal(r.account, undefined);
});

test('ollama-cloud: matrix 6 normalizeOllamaHost and local fallback send no Authorization and handle 404 cleanly', async () => {
  assert.equal(ollamaCloudMod.normalizeOllamaHost(undefined), 'http://127.0.0.1:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('   '), 'http://127.0.0.1:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('http://localhost:11434/'), 'http://localhost:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('http://127.0.0.1:11434/base/'), 'http://127.0.0.1:11434/base');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('https://ollama.example.internal:11434///'), 'https://ollama.example.internal:11434');
  assert.equal(ollamaCloudMod.normalizeOllamaHost('ftp://localhost:11434'), undefined);
  assert.equal(ollamaCloudMod.normalizeOllamaHost('not a url'), undefined);
  assert.equal(ollamaCloudMod.normalizeOllamaHost('http://user:pw@localhost:11434'), undefined);

  const assertNoAuth = (init?: RequestInit): void => {
    const headers = (init?.headers ?? {}) as Record<string, string>;
    assert.deepEqual(headers, { Accept: 'application/json' });
    assert.equal(Object.keys(headers).some((k) => k.toLowerCase() === 'authorization'), false);
  };

  const localMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  const localRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: localMock.fetchJson,
    env: { OLLAMA_HOST: 'http://127.0.0.1:11434/' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(localRows.length, 2);
  assert.equal(localMock.calls.length, 1);
  assert.equal(localMock.calls[0].url, 'http://127.0.0.1:11434/api/balance');
  assertNoAuth(localMock.calls[0].init);

  const blankKeyMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: blankKeyMock.fetchJson,
    env: { OLLAMA_API_KEY: '   ' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(blankKeyMock.calls.length, 1);
  assert.equal(blankKeyMock.calls[0].url, 'http://127.0.0.1:11434/api/balance');
  assertNoAuth(blankKeyMock.calls[0].init);

  const badHostMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  const badHostRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: badHostMock.fetchJson,
    env: { OLLAMA_HOST: 'ftp://localhost:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  assert.equal(badHostMock.calls.length, 0);
  ollamaCloudAssertPlaceholder(badHostRows);

  const notFoundMock = ollamaCloudMakeFetch(() => {
    throw new scraperBase.HttpError(404, 'http://127.0.0.1:11434/api/balance', '404 page not found');
  });
  const nfRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: notFoundMock.fetchJson,
    env: { OLLAMA_HOST: 'http://127.0.0.1:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  ollamaCloudAssertPlaceholder(nfRows);
  assert.equal(notFoundMock.calls.length, 1);
  assert.ok((nfRows[0].unavailable_reason ?? '').includes('set OLLAMA_API_KEY or upgrade/sign in to local Ollama'));
  assertNoAuth(notFoundMock.calls[0].init);

  const netErrMock = ollamaCloudMakeFetch(() => {
    throw new Error('connect ECONNREFUSED 127.0.0.1:11434');
  });
  const netRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: netErrMock.fetchJson,
    env: { OLLAMA_HOST: 'http://127.0.0.1:11434' },
    nowMs: () => ollamaCloudNowMs(),
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  ollamaCloudAssertPlaceholder(netRows);
  assert.equal(netErrMock.calls.length, 1);
  assert.ok((netRows[0].unavailable_reason ?? '').includes('OLLAMA_API_KEY'));
  assert.ok((netRows[0].unavailable_reason ?? '').toLowerCase().includes('local ollama proxy'));
});

test('ollama-cloud: matrix 6 >=60s cache TTL with fake clock refreshes at exact +60s and isolates credentials', async () => {
  let clock = ollamaCloudNowMs();
  let payload = ollamaCloudModernPayload();
  const mock = ollamaCloudMakeFetch(() => payload);
  const caches = ollamaCloudMod.createOllamaCaches();
  assert.equal(ollamaCloudMod.OLLAMA_BALANCE_CACHE_TTL_MS, 60_000);

  const r1 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 1);

  clock += 30_000;
  const r2 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 1);
  assert.deepEqual(r2.map((b) => [b.model_id, b.capacity.used_pct, b.capacity.balance_usd]), r1.map((b) => [b.model_id, b.capacity.used_pct, b.capacity.balance_usd]));

  r2[0].capacity.used_pct = 99;
  const r2b = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(r2b[0].capacity.used_pct, 27.5, 'caller mutation must not corrupt cached buckets');

  clock += 30_000;
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 2, 'exact +60s boundary refreshes (< TTL)');

  clock += 61_000;
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_a' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 3);

  payload = ollamaCloudLegacyPayload();
  const otherKeyRows = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: mock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_cache_key_b' },
    nowMs: () => clock,
    caches,
  });
  assert.equal(mock.calls.length, 4, 'different key never shares cached balance');
  assert.equal(otherKeyRows.some((b) => b.model_id === 'ollama-session'), true);

  const sharedDefaultMock = ollamaCloudMakeFetch(() => ollamaCloudModernPayload());
  let defaultClock = ollamaCloudNowMs();
  const d1 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: sharedDefaultMock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_default_cache_unique_key_7f3a' },
    nowMs: () => defaultClock,
  });
  defaultClock += 5_000;
  const d2 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: sharedDefaultMock.fetchJson,
    env: { OLLAMA_API_KEY: 'ollama_default_cache_unique_key_7f3a' },
    nowMs: () => defaultClock,
  });
  assert.equal(d1.length, 2);
  assert.equal(d2.length, 2);
  assert.equal(sharedDefaultMock.calls.length, 1, 'omitted caches uses module-level defaultCaches');
});

test('ollama-cloud: matrix 7 429 with Retry-After 30 caches backoff without network for 30s', async () => {
  let clock = 1_800_000_000_000;
  let rateLimited = true;
  const mock = ollamaCloudMakeFetch(() => {
    if (rateLimited) {
      throw new scraperBase.HttpError(429, 'https://ollama.com/api/balance', 'rate limited secret body', 30);
    }
    return ollamaCloudModernPayload();
  });
  const caches = ollamaCloudMod.createOllamaCaches();
  const env = { OLLAMA_API_KEY: 'ollama_429_secret_key' };

  const r1 = await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: mock.fetchJson, env, nowMs: () => clock, caches });
  ollamaCloudAssertPlaceholder(r1, 'Ollama Cloud rate limit (HTTP 429) — retry in 30s');
  assert.ok(r1[0].unavailable_reason?.includes('rate limit'));
  assert.ok(r1[0].unavailable_reason?.includes('30'));
  assert.equal(mock.calls.length, 1);

  clock += 10_000;
  const r2 = await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: mock.fetchJson, env, nowMs: () => clock, caches });
  ollamaCloudAssertPlaceholder(r2, 'Ollama Cloud rate limit (HTTP 429) — retry in 30s');
  assert.equal(mock.calls.length, 1, 'second call inside Retry-After must not hit network');

  rateLimited = false;
  clock += 21_000;
  const r3 = await ollamaCloudMod.scrapeOllamaCloud({ fetchJson: mock.fetchJson, env, nowMs: () => clock, caches });
  assert.equal(mock.calls.length, 2, 'after Retry-After window expires, next call fetches again');
  assert.equal(r3[0].model_id, 'ollama-monthly');
  assert.equal(JSON.stringify([r1, r2, r3]).includes('ollama_429_secret_key'), false);
});

test('ollama-cloud: matrix 7 plain 429 default backoff, 401/503/redirect/network failures never leak key or throw', async () => {
  const fakeKey = 'ollama_secret_key_999';
  let clock = 1_800_000_000_000;

  const plain429Mock = ollamaCloudMakeFetch(() => {
    throw new scraperBase.HttpError(429, 'https://ollama.com/api/balance', fakeKey);
  });
  const caches429 = ollamaCloudMod.createOllamaCaches();
  const q1 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: plain429Mock.fetchJson,
    env: { OLLAMA_API_KEY: fakeKey },
    nowMs: () => clock,
    caches: caches429,
  });
  ollamaCloudAssertPlaceholder(q1, 'Ollama Cloud rate limit (HTTP 429)');
  clock += 30_000;
  const q2 = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: plain429Mock.fetchJson,
    env: { OLLAMA_API_KEY: fakeKey },
    nowMs: () => clock,
    caches: caches429,
  });
  ollamaCloudAssertPlaceholder(q2, 'Ollama Cloud rate limit (HTTP 429)');
  assert.equal(plain429Mock.calls.length, 1, 'plain 429 uses default 60s backoff');

  const cases: Array<{ status: number; expected: string }> = [
    { status: 401, expected: 'Ollama Cloud key rejected (HTTP 401)' },
    { status: 403, expected: 'Ollama Cloud account forbidden or suspended (HTTP 403)' },
    { status: 503, expected: 'Ollama Cloud balance request failed (HTTP 503)' },
    { status: 302, expected: 'Ollama Cloud balance request failed (HTTP 302)' },
  ];
  for (const c of cases) {
    const mock = ollamaCloudMakeFetch(() => {
      throw new scraperBase.HttpError(c.status, 'https://ollama.com/api/balance', `reflected ${fakeKey}`);
    });
    const res = await ollamaCloudMod.scrapeOllamaCloud({
      fetchJson: mock.fetchJson,
      env: { OLLAMA_API_KEY: fakeKey },
      nowMs: () => clock,
      caches: ollamaCloudMod.createOllamaCaches(),
    });
    ollamaCloudAssertPlaceholder(res, c.expected);
    assert.equal(mock.calls.length, 1, `HTTP ${c.status} must never auto-retry`);
    assert.equal(JSON.stringify(res).includes(fakeKey), false);
  }

  const netMock = ollamaCloudMakeFetch(() => {
    throw new Error(`network down with ${fakeKey}`);
  });
  const netRes = await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: netMock.fetchJson,
    env: { OLLAMA_API_KEY: fakeKey },
    nowMs: () => clock,
    caches: ollamaCloudMod.createOllamaCaches(),
  });
  ollamaCloudAssertPlaceholder(netRes, 'Ollama Cloud balance request failed or timed out');
  assert.equal(netMock.calls.length, 1);
  assert.equal(JSON.stringify(netRes).includes(fakeKey), false);
});

test('ollama-cloud: matrix 8 /api/me omitted — every call is GET on a URL ending /api/balance only', async () => {
  const log: OllamaCloudCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    log.push({ url, init, timeoutMs });
    if (url.includes('ollama.com')) return { data: ollamaCloudModernPayload(), status: 200, headers: new Headers() };
    return { data: ollamaCloudLegacyPayload(), status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  const caches = ollamaCloudMod.createOllamaCaches();

  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson, env: { OLLAMA_API_KEY: 'ollama_m8_key' }, nowMs: () => 1000, caches });
  await ollamaCloudMod.scrapeOllamaCloud({ fetchJson, env: { OLLAMA_HOST: 'http://localhost:11434' }, nowMs: () => 1000, caches });

  const failingFetch = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    log.push({ url, init, timeoutMs });
    throw new scraperBase.HttpError(405, url, 'method not allowed');
  }) as typeof scraperBase.httpJsonMeta;
  await ollamaCloudMod.scrapeOllamaCloud({
    fetchJson: failingFetch,
    env: { OLLAMA_API_KEY: 'ollama_m8_key_2' },
    nowMs: () => 1000,
    caches,
  });

  assert.equal(log.length, 3);
  for (const entry of log) {
    assert.equal(entry.url.endsWith('/api/balance'), true, `unexpected URL ${entry.url}`);
    assert.equal(entry.init?.method, 'GET');
    assert.notEqual(entry.init?.method, 'POST');
    assert.equal(entry.url.includes('/api/me'), false);
    assert.equal(entry.url.includes('/api/usage'), false);
  }
});
```

- [ ] **Step 2: Run focused test to verify it fails (RED — brand-new module load failure)**

Run from repo root (Git Bash):

```bash
npx tsx --test --test-name-pattern="^ollama-cloud" test/unit.test.ts
```

Expected: **exit code 1** at test-module load with `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '.../src/scraper/providers/ollama-cloud.js' imported from .../test/unit.test.ts` and summary `ℹ pass 0`, `ℹ fail 1`. This is the **brand-new-module Step 1–2 `ERR_MODULE_NOT_FOUND` RED explicitly allowed by ledger §5 Stage A line 169**: `src/scraper/providers/ollama-cloud.ts` does not exist yet. Because `ollamaCloudTestCard()` reads `config/cards/ollama-cloud.json` lazily inside test bodies (not top-level), the failure is `ERR_MODULE_NOT_FOUND` on the missing module and NOT an `ENOENT` reading the card JSON. (Also valid if an editor/tsx wrapper reports the missing module path without the `.js` extension; record the exact observed reason.)

- [ ] **Step 3: Write the complete Ollama Cloud provider module, card JSON, and `SCRAPERS` registration**

1. Create new file `src/scraper/providers/ollama-cloud.ts` with this complete content (single `Write`):

```ts
// =============================================================================
// Ollama Cloud — monthly USD credit allowance, legacy pools, purchased credits
// =============================================================================
// Reads documented `GET https://ollama.com/api/balance` with `OLLAMA_API_KEY`
// (Bearer sent ONLY to `ollama.com`). When the key is unset/blank, falls back to
// the local signed-in daemon proxy `<OLLAMA_HOST>/api/balance` WITHOUT any
// Authorization header (the daemon signs upstream with its ed25519 machine key).
// `/api/balance` is limited to 10 req/min per user shared across keys/devices, so
// non-empty successful results are cached >=60s and HTTP 429 Retry-After sets a
// cached backoff window. Pure parser never calls Date.now()/resetSecondsFrom —
// callers pass `nowMs`. Secrets and upstream error bodies are never placed in
// `unavailable_reason`/`notes` and never logged.
// =============================================================================

import { createHash } from 'node:crypto';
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

export const OLLAMA_BALANCE_CACHE_TTL_MS = 60_000;
export const OLLAMA_CLOUD_BALANCE_URL = 'https://ollama.com/api/balance';
export const DEFAULT_OLLAMA_HOST = 'http://127.0.0.1:11434';

const DEFAULT_429_BACKOFF_MS = 60_000;
const ALLOWANCE_TOLERANCE_USD = 1e-6;

export interface OllamaCacheEntry {
  fetchedAtMs: number;
  buckets: RawBucket[];
  backoffUntilMs?: number;
}

export interface OllamaCaches {
  balances: Map<string, OllamaCacheEntry>;
}

export function createOllamaCaches(): OllamaCaches {
  return { balances: new Map() };
}

// Module-level singleton for zero-arg daemon calls (`scrapeOllamaCloud()`).
// Tests inject `deps.caches` (fresh `createOllamaCaches()`) unless deliberately
// exercising the shared default bag.
const defaultCaches = createOllamaCaches();

export interface OllamaScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  caches?: OllamaCaches;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

/** Validate `http:`/`https:` base URL, strip trailing slashes; blank -> default. */
export function normalizeOllamaHost(host?: string): string | undefined {
  const trimmed = (host ?? '').trim();
  if (!trimmed) return DEFAULT_OLLAMA_HOST;
  try {
    const u = new URL(trimmed);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return undefined;
    if (u.username || u.password) return undefined;
    return trimmed.replace(/\/+$/, '');
  } catch {
    return undefined;
  }
}

function ollamaPlaceholder(reason: string): RawBucket {
  return unavailableBucket({
    model_id: 'ollama-balance',
    provider: 'ollama-cloud',
    display_name: 'Ollama Cloud',
    window_label: 'Balance',
    tier_type: 'periodic_fixed',
    reason,
  });
}

/**
 * Pure mapper for `/api/balance` modern credit, legacy session/weekly and
 * purchased wallet shapes. Returns only parsed rows (never the provider-level
 * `ollama-balance` placeholder); returns `[]` when no valid included pool or
 * positive purchased wallet exists so the wrapper emits the placeholder.
 */
export function parseOllamaBalance(payload: unknown, nowMs: number): RawBucket[] {
  const root = asRecord(payload);
  if (!root) return [];
  const inc = asRecord(root.included);
  const rows: RawBucket[] = [];
  const lastUpdated = new Date(nowMs).toISOString();

  if (inc) {
    const allowance = strictNumber(inc.allowance_usd);
    // allowance_usd === 0 is an explicit pay-as-you-go capability signal: omit.
    if (allowance !== undefined && allowance > 0) {
      const bal = strictNumber(inc.balance_usd);
      const endMs = timestampMsFrom(asRecord(inc.period)?.until);
      if (
        bal !== undefined &&
        bal >= 0 &&
        bal <= allowance + ALLOWANCE_TOLERANCE_USD &&
        endMs !== undefined
      ) {
        rows.push(
          planWindowBucket({
            provider: 'ollama-cloud',
            model_id: 'ollama-monthly',
            display_name: 'Ollama Cloud',
            window_label: 'Monthly credits',
            tier_type: 'periodic_fixed',
            used_pct: roundPct((100 * (allowance - bal)) / allowance),
            reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
            resets_at: new Date(endMs).toISOString(),
            limit_label: `$${bal.toFixed(2)} of $${allowance.toFixed(2)} left`,
            last_updated: lastUpdated,
          }),
        );
      }
    }

    const legacyPools = [
      { key: 'session', model_id: 'ollama-session', window_label: 'Session', hours: 5 },
      { key: 'weekly', model_id: 'ollama-weekly', window_label: 'Weekly', hours: 168 },
    ] as const;
    for (const lp of legacyPools) {
      const poolRaw = inc[lp.key];
      if (poolRaw === undefined || poolRaw === null) continue;
      const pool = asRecord(poolRaw);
      const remaining = pool ? strictNumber(pool.remaining_percent) : undefined;
      const resetMs = pool ? timestampMsFrom(pool.resets_at) : undefined;
      // Global Constraint 6: an expected-but-malformed legacy pool is never
      // silently omitted as optional — emit its declared window unavailable row.
      if (remaining === undefined || remaining < 0 || remaining > 100 || resetMs === undefined) {
        rows.push(
          unavailableBucket({
            model_id: lp.model_id,
            provider: 'ollama-cloud',
            display_name: 'Ollama Cloud',
            window_label: lp.window_label,
            tier_type: 'periodic_fixed',
            reason: `Ollama ${lp.window_label.toLowerCase()} pool missing valid remaining_percent or resets_at`,
          }),
        );
        continue;
      }
      rows.push(
        planWindowBucket({
          provider: 'ollama-cloud',
          model_id: lp.model_id,
          display_name: 'Ollama Cloud',
          window_label: lp.window_label,
          tier_type: 'periodic_fixed',
          used_pct: roundPct(100 - remaining),
          reset_in_seconds: Math.max(0, Math.round((resetMs - nowMs) / 1000)),
          resets_at: new Date(resetMs).toISOString(),
          limit_window_hours: lp.hours,
          last_updated: lastUpdated,
        }),
      );
    }
  }

  const purchasedBal = strictNumber(asRecord(root.purchased)?.balance_usd);
  if (purchasedBal !== undefined && purchasedBal > 0) {
    rows.push(
      meteredBucket({
        provider: 'ollama-cloud',
        model_id: 'ollama-purchased',
        display_name: 'Ollama Cloud · Purchased',
        window_label: 'Purchased credits',
        balance_usd: roundMoney(purchasedBal),
        backup_enabled: true,
        last_updated: lastUpdated,
        notes: 'Drawn after included credits; unexpired credits only',
      }),
    );
  }

  return rows;
}

function failureReason(err: unknown, mode: 'direct' | 'local'): string {
  if (err instanceof HttpError) {
    if (err.status === 401) {
      return mode === 'direct'
        ? 'Ollama Cloud key rejected (HTTP 401)'
        : 'Local Ollama proxy authentication failed (HTTP 401) — set OLLAMA_API_KEY';
    }
    if (err.status === 403) {
      return mode === 'direct'
        ? 'Ollama Cloud account forbidden or suspended (HTTP 403)'
        : 'Local Ollama proxy access forbidden (HTTP 403) — set OLLAMA_API_KEY';
    }
    if (err.status === 404) {
      return mode === 'local'
        ? 'Local Ollama proxy has no /api/balance route — set OLLAMA_API_KEY or upgrade/sign in to local Ollama'
        : 'Ollama Cloud balance endpoint not found (HTTP 404)';
    }
    if (err.status === 429) {
      const r = err.retryAfterSeconds;
      return typeof r === 'number' && Number.isFinite(r) && r > 0
        ? `Ollama Cloud rate limit (HTTP 429) — retry in ${r}s`
        : 'Ollama Cloud rate limit (HTTP 429)';
    }
    return mode === 'direct'
      ? `Ollama Cloud balance request failed (HTTP ${err.status})`
      : `Local Ollama proxy balance request failed (HTTP ${err.status})`;
  }
  return mode === 'direct'
    ? 'Ollama Cloud balance request failed or timed out'
    : 'Local Ollama proxy balance request failed or timed out — check OLLAMA_HOST or set OLLAMA_API_KEY';
}

function copyBuckets(rows: RawBucket[]): RawBucket[] {
  return rows.map((b) => ({ ...b, capacity: { ...b.capacity } }));
}

export async function scrapeOllamaCloud(deps?: OllamaScraperDeps): Promise<RawBucket[]> {
  try {
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const env = deps?.env ?? process.env;
    const nowMs = deps?.nowMs ?? (() => Date.now());
    const caches = deps?.caches ?? defaultCaches;
    const apiKey = (env.OLLAMA_API_KEY ?? '').trim();
    const mode: 'direct' | 'local' = apiKey ? 'direct' : 'local';

    let url: string;
    let init: RequestInit;
    let cacheKey: string;
    if (mode === 'direct') {
      url = OLLAMA_CLOUD_BALANCE_URL;
      init = {
        method: 'GET',
        redirect: 'manual',
        headers: { Authorization: `Bearer ${apiKey}`, Accept: 'application/json' },
      };
      cacheKey = `key:${createHash('sha256').update(apiKey).digest('hex')}`;
    } else {
      const base = normalizeOllamaHost(env.OLLAMA_HOST);
      if (!base) {
        return [ollamaPlaceholder('OLLAMA_HOST must be a valid http(s) URL without embedded credentials')];
      }
      url = `${base}/api/balance`;
      init = {
        method: 'GET',
        redirect: 'manual',
        headers: { Accept: 'application/json' },
      };
      cacheKey = `local:${base}`;
    }

    const atMs = nowMs();
    const cached = caches.balances.get(cacheKey);
    if (cached) {
      if (cached.backoffUntilMs !== undefined && atMs < cached.backoffUntilMs) {
        return copyBuckets(cached.buckets);
      }
      if (
        cached.backoffUntilMs === undefined &&
        atMs - cached.fetchedAtMs < OLLAMA_BALANCE_CACHE_TTL_MS
      ) {
        return copyBuckets(cached.buckets);
      }
    }

    try {
      const res = await fetchJson(url, init, HTTP_TIMEOUT_MS);
      const parsed = parseOllamaBalance(res.data, atMs);
      if (parsed.length === 0) {
        const root = asRecord(res.data);
        const inc = root ? asRecord(root.included) : undefined;
        const allowance = inc ? strictNumber(inc.allowance_usd) : undefined;
        if (allowance !== undefined && allowance > 0) {
          return [ollamaPlaceholder('Ollama balance reported an invalid included balance or reset period')];
        }
        return [ollamaPlaceholder('Ollama balance reported no included allowance or funded credits')];
      }
      if (parsed.some((b) => !b.unavailable)) {
        caches.balances.set(cacheKey, { fetchedAtMs: atMs, buckets: copyBuckets(parsed) });
      }
      return parsed;
    } catch (err) {
      const row = ollamaPlaceholder(failureReason(err, mode));
      if (err instanceof HttpError && err.status === 429) {
        const r = err.retryAfterSeconds;
        const backoffMs =
          typeof r === 'number' && Number.isFinite(r) && r > 0
            ? r * 1000
            : DEFAULT_429_BACKOFF_MS;
        caches.balances.set(cacheKey, {
          fetchedAtMs: atMs,
          buckets: [row],
          backoffUntilMs: atMs + backoffMs,
        });
      }
      return [row];
    }
  } catch {
    return [ollamaPlaceholder('Ollama Cloud balance scrape failed unexpectedly')];
  }
}
```

2. Create new file `config/cards/ollama-cloud.json` with this complete content:

```json
{
  "id": "ollama-cloud",
  "label": "Ollama Cloud",
  "company": "Ollama",
  "url": "https://ollama.com/settings",
  "website": "https://ollama.com",
  "palette": "amber",
  "order": 442,
  "aliases": ["ollama cloud", "ollama turbo", "ollama pro cloud"],
  "shown": false,
  "windows": [
    { "id": "ollama-monthly", "label": "Monthly credits", "kind": "monthly", "tier": "periodic_fixed", "display": "percent", "optional": true },
    { "id": "ollama-session", "label": "Session", "kind": "five_hour", "tier": "periodic_fixed", "hours": 5, "display": "percent", "optional": true },
    { "id": "ollama-weekly", "label": "Weekly", "kind": "weekly", "tier": "periodic_fixed", "hours": 168, "display": "percent", "optional": true },
    { "id": "ollama-purchased", "label": "Purchased credits", "kind": "metered", "tier": "metered", "display": "currency", "optional": true }
  ],
  "usage": {},
  "notes": "Ollama Cloud monthly USD credit allowance (or legacy session/weekly pools) via documented GET /api/balance. Poll at most once per minute (10 req/min shared limit)."
}
```

3. Modify `src/scraper/collect.ts` — apply these TWO exact unique replacements (do NOT touch any other import or `SCRAPERS` key, and NEVER add an `'ollama'` entry):

Replacement 3a (import block) — old text (2 lines, exact):

```ts
import { scrapeKiro } from './providers/kiro.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
```

new text (3 lines, exact):

```ts
import { scrapeKiro } from './providers/kiro.js';
import { scrapeOllamaCloud } from './providers/ollama-cloud.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
```

Replacement 3b (`SCRAPERS` tail) — old text (2 lines, exact):

```ts
  'kiro': scrapeKiro,
};
```

new text (3 lines, exact):

```ts
  'kiro': scrapeKiro,
  'ollama-cloud': scrapeOllamaCloud,
};
```

- [ ] **Step 4: Run focused tests to verify GREEN**

Run from repo root (Git Bash):

```bash
npx tsx --test --test-name-pattern="^ollama-cloud" test/unit.test.ts
```

Expected: exit code `0`, summary `ℹ tests 12`, `ℹ pass 12`, `ℹ fail 0` (all 12 `ollama-cloud: ...` tests pass, including all WP-04 matrix items 1–8, reconciliation, malformed legacy pool, and cache boundary/secret-isolation checks).

- [ ] **Step 5: Update `.env.example`, `docs/setup.md`, `AGENTS.md`, and `docs/cards.md` with exact anchors**

Apply each replacement below **once** (each `old` block was verified to occur **exactly once** in its target file at HEAD `368429f`; do NOT use `replace_all` and do NOT alter surrounding lines).

1. **`.env.example`** — replace this exact unique 3-line block (after `KIRO_API_KEY=`, before Qwen section):

Old block:

```text
KIRO_API_KEY=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

New block:

```text
KIRO_API_KEY=

# --- Ollama Cloud (monthly USD credits or legacy session/weekly pools) ------
# Optional API key from https://ollama.com/settings/keys (cloud path only). When
# set, only https://ollama.com/api/balance is called with Authorization: Bearer.
# When blank, the scraper falls back to the local signed-in daemon proxy at
# OLLAMA_HOST (default http://127.0.0.1:11434) WITHOUT any Authorization header —
# OLLAMA_API_KEY is NEVER sent to OLLAMA_HOST. Local daemon must support
# /api/balance (`ollama signin`); older daemons return 404. Cached >=60s.
# Single account env only (OLLAMA_API_KEY, no _2 loop). Leave blank unless
# enabling the hidden ollama-cloud card. Local `ollama` card is unaffected.
OLLAMA_API_KEY=
# OLLAMA_HOST=http://127.0.0.1:11434

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

2. **`docs/setup.md` table row** — replace this exact unique 2-line block (in `## Tracked cards and their credentials` table):

Old block:

```text
| `kiro` | Kiro | Monthly credits (plan-only excluding overage) + postpaid overage spend | `KIRO_API_KEY` (`ksk_…` from `https://app.kiro.dev` → API Keys; paid plans only) | `q.us-east-1.amazonaws.com/` (`AmazonCodeWhispererService.GetUsageLimits`) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

New block:

```text
| `kiro` | Kiro | Monthly credits (plan-only excluding overage) + postpaid overage spend | `KIRO_API_KEY` (`ksk_…` from `https://app.kiro.dev` → API Keys; paid plans only) | `q.us-east-1.amazonaws.com/` (`AmazonCodeWhispererService.GetUsageLimits`) |
| `ollama-cloud` | Ollama Cloud | Monthly USD included credits (or legacy session/weekly pools) + purchased credits wallet | `OLLAMA_API_KEY` (from `https://ollama.com/settings/keys`) or none — local daemon proxy via `OLLAMA_HOST` without `Authorization` | `ollama.com/api/balance` (Bearer on key path only) · local `<OLLAMA_HOST>/api/balance` (no auth header) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

3. **`docs/setup.md` provider subsection** — replace this exact unique 4-line block at the end of the Kiro section (immediately before `## Running under WSL2`):

Old block:

```text
Restart the dashboard service (or refresh the card in the UI) and enable the
hidden Kiro card in the Cards view if you want it on the dashboard.

## Running under WSL2 (or plain Linux)
```

New block:

```text
Restart the dashboard service (or refresh the card in the UI) and enable the
hidden Kiro card in the Cards view if you want it on the dashboard.

### Ollama Cloud — /api/balance credits and local proxy fallback

Ollama Cloud has its own card, `ollama-cloud` (ships hidden, `shown: false`). It
is separate from the local Ollama runtime card `ollama` (`config/cards/ollama.json`),
which this scraper never touches and which still has no scraper of its own.

**Option 1 — `OLLAMA_API_KEY` (direct cloud, recommended):** create an API key at
<https://ollama.com/settings/keys> and add it to `.env` (gitignored):

`OLLAMA_API_KEY=your_ollama_key_here`

Only `GET https://ollama.com/api/balance` is called, with `Authorization: Bearer`
sent **only** to `ollama.com` (`redirect: 'manual'`). Single account env only (no
`OLLAMA_API_KEY_2` loop). The key is never forwarded to `OLLAMA_HOST` or any local
proxy.

**Option 2 — local signed-in daemon proxy (when `OLLAMA_API_KEY` is unset/blank):**
the scraper calls `GET <OLLAMA_HOST>/api/balance` with **no `Authorization` header**
(`OLLAMA_HOST` defaults to `http://127.0.0.1:11434` and must be an `http:` or
`https:` URL without embedded userinfo). The local daemon strips caller auth and
signs upstream `ollama.com` with its own machine key (`ollama signin`). Daemons
without `/api/balance` return 404 → one UNAVAILABLE `ollama-balance` row whose
reason says `set OLLAMA_API_KEY or upgrade/sign in to local Ollama` (never retried
in a loop).

Mapping (`balance_usd` inside `included` is **remaining** included USD):

- Modern `included.allowance_usd > 0` with finite `balance_usd` in `0..allowance_usd`
  and valid `period.until` → `ollama-monthly` `used_pct = roundPct(100 * (allowance_usd - balance_usd) / allowance_usd)`
  with `limit_label` `$72.50 of $100.00 left`, `resets_at` from `period.until` (a
  credit reset, not a billing charge date — no `renewal` attached and no fixed
  `hours`), and remaining dollars in `limit_label` only (not `capacity.balance_usd`).
  `allowance_usd === 0` is a pay-as-you-go signal and omits the optional monthly row.
- Legacy `included.session` / `included.weekly` `remaining_percent` (0–100 **remaining**)
  → `ollama-session` (`used_pct = 100 - remaining_percent`, `limit_window_hours: 5`,
  label `Session`) and `ollama-weekly` (`limit_window_hours: 168`, label `Weekly`),
  with `resets_at` taken from each pool's own `resets_at`, never `now + 5h`.
- Positive `purchased.balance_usd` → `ollama-purchased` metered USD row with
  `backup_enabled: true` and notes `Drawn after included credits; unexpired credits only`.
  `$0` (or negative/missing) purchased balance omits the optional row so an empty
  wallet is never treated as usable backup. When neither a valid included pool nor
  positive purchased balance exists, the card shows one UNAVAILABLE `ollama-balance`
  placeholder with a non-secret reason.

Rate limit is **10 requests/min per user, shared across all API keys and devices**.
Successful non-empty responses are cached **≥60s** and HTTP 429 `Retry-After` sets
a cached backoff window (`Retry-After: 30` → reason `Ollama Cloud rate limit (HTTP 429) — retry in 30s`).
MVP reads only `/api/balance`: it never calls `/api/me` or `/api/usage` (historical
usage rollups and model catalog/usage tables are deferred). To use it, restart the
dashboard service (or refresh the card in the UI) and show the hidden `ollama-cloud`
card in the Cards view.

## Running under WSL2 (or plain Linux)
```

4. **`AGENTS.md` provider-quirk bullet** — replace this exact unique 2-line anchor (full untruncated lines: end of Kiro bullet + first full line of Claude 429 bullet, inserting the Ollama Cloud bullet between them):

Old block:

```text
  `reconcileCardWindows` never synthesizes duplicate `kiro-monthly` rows.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

New block:

```text
  `reconcileCardWindows` never synthesizes duplicate `kiro-monthly` rows.
- **Ollama Cloud `balance_usd` is remaining included USD; legacy pools are remaining percent.**
  `ollama-cloud` is a separate hidden card from local `ollama` (which stays an
  untouched local runtime template with no scraper). Single-account `OLLAMA_API_KEY`
  only (no `keyedAccounts`, no `account`): direct `GET https://ollama.com/api/balance`
  with `Bearer` ONLY to `ollama.com`; when key blank/absent, local `<OLLAMA_HOST>/api/balance`
  (default `http://127.0.0.1:11434`) with NO `Authorization` header — NEVER send
  `OLLAMA_API_KEY` to `OLLAMA_HOST`. Modern `used_pct` is `(allowance - balance) /
  allowance` (`allowance_usd === 0` omits monthly; `resets_at` from `period.until` via
  `.toISOString()`, never `renewal` or fixed `hours`); legacy `remaining_percent`
  (0–100) inverts to `100 - remaining_percent` (malformed present legacy pool emits
  its declared `ollama-session`/`ollama-weekly` unavailable row). Purchased
  `balance_usd` > 0 emits `ollama-purchased` metered row with `backup_enabled: true`;
  omit at $0. Cache `/api/balance` ≥60s and honor 429 `Retry-After` backoff (10 req/min
  shared per user); `/api/me` and `/api/usage` not called in MVP. Request or
  empty-balance failure returns lone undeclared `ollama-balance`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

5. **`docs/cards.md` Starter library block** — replace the exact contiguous 31-line block (current lines **109–139**, from `A fresh checkout ships **45 cards**...` through the Gemini/research paragraph ending `[`scraper-plan.md`](scraper-plan.md).`):

Old block (exact, 31 lines):

```markdown
A fresh checkout ships **45 cards**: **11 scraper-backed** ones (Claude,
ChatGPT, Antigravity, Kimi, DeepInfra, DeepSeek — plus MiniMax, Qwen, OpenRouter,
Z.ai and GitHub Copilot, which ship hidden — 6 ship shown by default) plus
**34 hidden templates without a scraper** that you can show as your fleet grows:

| group | cards |
|---|---|
| coding plans / agent IDEs | Grok (`xai`), Gemini / AI Studio (`google`), Mistral, Z.ai (GLM), GitHub Copilot, Cursor, Windsurf, Kiro, Perplexity, Trae |
| inference APIs / gateways | Groq, Together AI, OpenRouter, Cerebras, Fireworks, Novita, SiliconFlow, Hyperbolic, Nebius, Lambda |
| cloud platforms | Azure OpenAI, Vertex AI, AWS Bedrock, Doubao (Volcengine), Hunyuan, ERNIE |
| other hosted APIs | Cohere, Hugging Face, Replicate, SambaNova, Chutes, OpenCode Zen, Requesty, Vercel AI Gateway |
| local runtimes | Ollama, llama.cpp, LM Studio |

Templates carry identity, palette, console link, sort order and agent aliases,
and declare no windows (`"windows": []`), so a scraper you add later can
report whatever rows the provider actually has.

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

New block (exact, writes verified truth **46 = 15 scraper-backed + 31 hidden templates without a scraper**, table contains ONLY the exact 31 no-scraper cards, 5+9+6+8+3 = 31):

```markdown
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

- [ ] **Step 6: Run all four verification gates**

Run from repo root (Git Bash):

```bash
npx tsx --test --test-name-pattern="^ollama-cloud" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
```

Expected: all four commands exit `0`.
- Focused run: summary `ℹ tests 12`, `ℹ pass 12`, `ℹ fail 0`.
- `npm test` (`tsx --test test/unit.test.ts`): summary `ℹ tests 136`, `ℹ pass 136`, `ℹ fail 0` (124 pre-existing tests + 12 new Ollama Cloud tests; `fail 0` is the pass criterion).
- `npm run typecheck` (`tsc --noEmit`): clean exit 0, no TS errors (`ollama-cloud.ts` and `collect.ts` typecheck; `scrapeOllamaCloud` assignable to `ProviderScraper`).
- `npm run cards:check`: exits `0`, prints `cards: 46 (6 shown)` and `tmpl  ollama-cloud   Ollama Cloud        4w  shipped`, ends with `cards:check OK`, and prints NO `FAIL` lines and NO `warn` lines for `ollama-cloud` or `ollama`. (User overrides in `data/cards/` on this machine are only `github-copilot.json` and `openrouter.json`, so registry total is 46 unique cards.)

Do NOT run `npm run ui:build` (zero `src/ui/**` files changed → `dist-ui/` must stay untouched). Confirm working tree cleanliness scope with `git status --short`: it shows ONLY the 6 modified tracked deliverable files (`M` on `src/scraper/collect.ts`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`, `docs/cards.md`) plus untracked `config/cards/ollama-cloud.json` and `src/scraper/providers/ollama-cloud.ts` (and untracked plan markdown if the controller has not committed it yet). Never touch `data/` or `.env`.

- [ ] **Step 7: Pre-commit secret scans, stage explicit 8 paths, and commit**

1. Run both pre-commit secret scans **before** `git add`. Never run raw `grep` on `docs/setup.md` (pre-existing `sk-ant-sid` documentation examples on lines 44 and 70 at HEAD `368429f` would always match); the `git diff HEAD -U0` added-line filter scans only added `+` lines on modified tracked files.

```bash
git diff HEAD -U0 -- src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md docs/cards.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
```

Expected output: exactly `exit=1` (zero matched lines printed above it; `exit` is the last `grep`'s status, where `1` means zero matches).

```bash
grep -nE "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/ollama-cloud.ts config/cards/ollama-cloud.json; echo "exit=$?"
```

Expected output: exactly `exit=1` (scans BOTH new files, since untracked files do not appear in `git diff HEAD` until staged).

If either scan prints a matching line or reports `exit=0`, STOP and remove the secret from that added code/text (never weaken the regex, never edit pre-existing `docs/setup.md` `sk-ant-sid` lines, never commit a real credential). If you re-edit after scanning, re-run Step 6 and both scans.

2. Stage ONLY the **8** explicit deliverable paths below (never `git add .` or bare `git add -A`; do NOT stage plan files, `package.json`, `package-lock.json`, `README.md`, `dist-ui/`, `data/`, or `.env`), verify staged file count and list, and commit once:

```bash
git add config/cards/ollama-cloud.json src/scraper/providers/ollama-cloud.ts src/scraper/collect.ts test/unit.test.ts .env.example docs/setup.md AGENTS.md docs/cards.md
git diff --cached --stat
git diff --cached --name-only | wc -l
git commit -m "feat(scraper): add Ollama Cloud balance scraper and card"
```

Expected: `git diff --cached --name-only | wc -l` prints `8`, and `git diff --cached --stat` lists **ONLY** these 8 files:
- `config/cards/ollama-cloud.json` (new)
- `src/scraper/providers/ollama-cloud.ts` (new)
- `src/scraper/collect.ts`
- `test/unit.test.ts`
- `.env.example`
- `docs/setup.md`
- `AGENTS.md`
- `docs/cards.md`

`git commit` exits `0` with a single commit on the current branch (`feat/quota-scrapers` or its assigned execution worktree branch — do NOT switch branches yourself). Do NOT push, do NOT restart the Windows service, do NOT amend earlier commits, and do NOT touch `.env` or `data/`. Report RED/GREEN/full-suite/typecheck/cards:check commands and outputs, secret-scan results, commit SHA, and the controller-only live-verification instruction (`WP_MODULE="./src/scraper/providers/ollama-cloud.ts" WP_FN="scrapeOllamaCloud" WP_SECRET_VARS="OLLAMA_API_KEY"`) for the controller's post-review checkpoint.
