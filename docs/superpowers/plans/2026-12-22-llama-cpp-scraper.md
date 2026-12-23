# llama.cpp Runtime Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the existing hidden llama.cpp card `llama-cpp` (ships `shown: false`, keeps `url` `http://127.0.0.1:9931/`) a real read-only local runtime scraper `src/scraper/providers/llama-cpp.ts` over `llama-server` `GET /health` → `GET /props` → conditional `GET /slots` and optional plain-text `GET /metrics` that reports ONE `infoBucket` `info_only` runtime-status row on single declared optional window `llama-cpp-runtime` (`display: "note"`, `tier: "metered"`, `kind: "other"`) with textual `notes` (`INFO` chip, no percent bar, never `next_pick`), unavailable `unavailableBucket` rows on that same declared id for unreachable/loading/401/403 failures, **12** deterministic unit tests covering all 5 WP-09 matrix items plus secret-leak and schema/render checks, `SCRAPERS['llama-cpp']` registration (19 → 20 keys with BOTH pre-existing length assertions updated), and truthful `.env.example` / `docs/setup.md` / `AGENTS.md` / card-notes updates in ONE commit across 7 files.

**Architecture:** One self-contained module `src/scraper/providers/llama-cpp.ts` exports pure never-throwing `parseLlamaPromMetrics(text: string): Record<string, number>` and `buildLlamaRuntimeInfo(input): RawBucket` plus never-throwing `scrapeLlamaCpp(deps?: LlamaCppScraperDeps): Promise<RawBucket[]>` (plus type-only `LlamaCppScraperDeps` — exactly 3 runtime exports). Wrapper uses raw `deps.fetch` + `res.text()` (NEVER `httpJsonMeta`, because `/metrics` is Prometheus plain text and `/health` 503/JSON bodies and `/props` JSON shape/status must be inspected without throwing) with `method: 'GET'`, `redirect: 'manual'`, per-request `HTTP_TIMEOUT_MS` `AbortController` timer cleared in inner `finally` around both `doFetch` and `res.text()`, and an outer `try/catch`. Enrichment and gating stay downstream in `finalizeBuckets()`. Tests append to `test/unit.test.ts` reusing already-bound identifiers and inject both `fetch` and `env` (zero network calls, never touch real `127.0.0.1:9931`/`8080`, zero `.env` or file writes).

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 (`CardSpecSchema`, `StateSchema`), global `fetch`/`Response`/`Headers`/`URL`/`AbortController`/`RequestInit`, `node:fs` via already-bound `kiroFs`, `infoBucket`/`unavailableBucket`/`strictNumber`/`HTTP_TIMEOUT_MS` from `src/scraper/providers/base.ts`, `enrichBucket`/`bucketStatus`/`PRIORITY`/`pickTopRecommendation`, `nextPickEligible`/`accountHasHeadroom`/`usableBackup`/`providerAvailability` from `src/lib/availability.ts`.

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

**WP-09 llama.cpp local runtime-specific global constraints (binding on Task 21):**

- **Exact card identity, ONE declared window and `shown: false`:** Modify ONLY existing `config/cards/llama-cpp.json` — keep `id: "llama-cpp"`, `label: "llama.cpp"`, `company: "ggml-org"`, `url: "http://127.0.0.1:9931/"` (NEVER change card `url` for `LLAMA_CPP_BASE_URL` overrides — `LLAMA_CPP_BASE_URL` controls fetch connection at runtime while card `url` console link stays `http://127.0.0.1:9931/` unless user overrides card), `website: "https://github.com/ggml-org/llama.cpp"`, `palette: "teal"`, `order: 445`, `aliases: ["llama.cpp","llama-server","llama cpp","llamacpp"]`, `"shown": false`, `"usage": {}` and NO `billing` key. Replace `"windows": []` with EXACTLY ONE window `{ "id": "llama-cpp-runtime", "label": "Runtime status", "kind": "other", "tier": "metered", "optional": true, "display": "note" }`. Update `notes` (≤ 500 chars) to keep default-port `9931` and runtime-load-vs-quota explanation while naming `LLAMA_CPP_BASE_URL` (runtime connection override; card `url` link unchanged unless user overrides card) and `LLAMA_CPP_API_KEY` (`LLAMA_API_KEY` fallback). `cards:check` stays at **47** cards and `tier: "metered"` + `display: "note"` emits **zero** metered+percent `warn` lines (`src/scripts/cards-check.ts:44-49` warns ONLY when `w.tier === 'metered' && w.display === 'percent'`). Register ONLY `'llama-cpp': scrapeLlamaCpp` in `SCRAPERS` — never touch `'ollama'`, `'ollama-cloud'` or any other key (local `ollama` template has NO `SCRAPERS` entry and must stay that way).
- **MVP scope and forbidden routes/params:** Probe ONLY `GET ${base}/health`, then on 2xx `GET ${base}/props`, then conditional sub-requests on that same `base` only: `GET ${base}/slots` ONLY when `props.endpoint_slots !== false` (`undefined !== false` so fetched by default) and `GET ${base}/metrics` ONLY when `props.endpoint_metrics === true` (`false` or `undefined` → NOT fetched). `/slots` URL is ALWAYS literal `` `${base}/slots` `` with **ZERO query string** — NEVER pass `fail_on_no_slot` (not even `fail_on_no_slot=0`: upstream handler checks non-empty query value and `=0` still triggers failure mode, spec line 1469). NEVER fetch `/models`, `/v1/models`, `/v1/health` or any `?model=` URL in MVP (router-mode `/models` check from spec line 1466 is outside WP-09 MVP scope, ledger line 591). NEVER call `POST /props` (`--props` gates POST only; our calls are ALWAYS `method: 'GET'`) and NEVER call `/v1/chat/completions`, `/completion` or ANY chat/inference/completion endpoint (GC 11/12 — burns tokens / mutates KV cache). Never compute token usage rollups or historical 1h/5h/24h deltas from `/metrics` counters (Task 22 is `UNUSED` for MVP). Never put a `?` query string on any request URL (`new URL(url).search === ''` for every call).
- **Exact public exports and pure functions:** Runtime `Object.keys(llamaCppMod).sort()` are EXACTLY `['buildLlamaRuntimeInfo', 'parseLlamaPromMetrics', 'scrapeLlamaCpp']` — plus type-only `export interface LlamaCppScraperDeps { fetch?: typeof globalThis.fetch; env?: NodeJS.ProcessEnv; nowMs?: () => number }` (`scrapeLlamaCpp` zero-arg assignable to `ProviderScraper = () => Promise<RawBucket[]>`; NO default export, NO exported constants). `parseLlamaPromMetrics(text: string): Record<string, number>` never throws (outer `try/catch` → `{}`, non-string → `{}`), splits on `/\r?\n/`, trims each line, skips empty and `#` lines, splits on `/\s+/` requiring `tokens.length >= 2` (optional 3rd Prometheus timestamp token ignored), keeps ONLY `name` starting with `'llamacpp:'` AND containing neither `'{'` nor `'}'` (labeled series like `llamacpp:spec_decode_num_accepted_tokens_per_pos_total{position="1"}` and non-`llamacpp:` names like `go_goroutines` ignored), parses value via `strictNumber(tokens[1])` with `value !== undefined && Number.isFinite(value)` (rejects `NaN`, `Infinity`, `+Inf`, `'12abc'`, `''`), stores into a plain `{}` object under exact metric name key (e.g. `'llamacpp:prompt_tokens_total'` — never combined with cached tokens). Never calls `Date.now()`, `enrichBucket` or `finalizeBuckets`. `buildLlamaRuntimeInfo(input: { props: unknown; slots?: unknown; metrics?: Record<string, number> }): RawBucket` never throws (guarded `isPlainRecord` + outer `try/catch`), never calls `Date.now()` or `enrichBucket`, returns ONE `infoBucket` via `{ provider: 'llama-cpp', model_id: 'llama-cpp-runtime', display_name: 'llama.cpp', window_label: 'Runtime status', notes }` with NO `balance_count`, NO `balance_unit_label`, NO `limit_label`, NO `last_updated` arg (helper stamps its own `last_updated`), giving `tier_type: 'metered'`, `info_only: true` and no `resets_at`/`renewal`. `notes` is the `' · '`-joined non-empty segments `['ready', \`model ${alias}\`, slotSegment, ctxSegment, sleepingSegment, deferredSegment]` with exact segment rules in `Interfaces`. **NEVER read or include** slot `prompt`/`generated`/`next_token` or `props.model_path`/`model_ftype` strings (slots contribute ONLY `Array.isArray` length and strict `is_processing === true` count; props contribute ONLY `model_alias`, `total_slots`, `default_generation_settings.n_ctx`, `is_sleeping` and endpoint booleans).
- **Raw `fetch` text transport and per-request timer scope:** Use `const doFetch: typeof globalThis.fetch = deps?.fetch ?? ((input, init) => globalThis.fetch(input, init))` and NEVER `httpJsonMeta`/`httpJson`/`HttpError` (`/metrics` body is Prometheus plain text so `JSON.parse` would always fail, and `/health` 503/`/props` error statuses must be inspected by `res.status` without throwing `HttpError` whose `.body`/`.url` strings we refuse to echo). ONE helper `fetchTextOnce(url, headers)` creates ONE `AbortController` and ONE `setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS)` timer per request and runs `await doFetch(url, { method: 'GET', headers, redirect: 'manual', signal: ctrl.signal })` AND `await res.text()` inside its `try` with `clearTimeout(timer)` in its inner `finally`, returning `{ ok: res.ok, status: res.status, text }`. Never log anything in `llama-cpp.ts`, never interpolate `err.message`, body `text`, `location` header or upstream `error.message` into reasons/`notes`.
- **Base URL validation, API key precedence and header sets:** Read `env = deps?.env ?? process.env` inside outer `try`. `rawBase` = trimmed `env.LLAMA_CPP_BASE_URL` when non-blank else `'http://127.0.0.1:9931'`; `base = rawBase.replace(/\/+$/, '')` (trailing slashes stripped so `'http://127.0.0.1:8080/'` → `'http://127.0.0.1:8080'`). Validate `new URL(base)` in `try/catch`: require `protocol === 'http:' || protocol === 'https:'`, empty `username` and `password` (userinfo rejected so embedded credentials can NEVER leak into the `unreachable at ${base}` reason!), and empty `search` and `hash` — on any failure return `[llamaCppUnavailable('LLAMA_CPP_BASE_URL must be a valid http(s) URL without embedded credentials')]` with **0 fetch calls**. `key` = trimmed non-blank `env.LLAMA_CPP_API_KEY` else trimmed non-blank `env.LLAMA_API_KEY` else `undefined` (`LLAMA_CPP_API_KEY` WINS when both set). Headers: on `/health` ONLY `{ Accept: 'application/json' }` (public upstream route — NO `Authorization` key even when `key` set); on `/props` and `/slots` `{ Accept: 'application/json', ...(key ? { Authorization: 'Bearer ' + key } : {}) }`; on `/metrics` `{ Accept: 'text/plain', ...(key ? { Authorization: 'Bearer ' + key } : {}) }` (`Authorization` key omitted entirely when no `key` — never `'Bearer undefined'`). Bearer is sent ONLY to `${base}` sub-endpoints `/props`, `/slots`, `/metrics`, never in URLs, and `redirect: 'manual'` guarantees it is never forwarded to a redirect target.
- **Exact flow, unavailable id and reason strings:** ALL failure rows are ONE `unavailableBucket({ model_id: 'llama-cpp-runtime', provider: 'llama-cpp', display_name: 'llama.cpp', window_label: 'Runtime status', tier_type: 'metered', reason })` on the **DECLARED** `llama-cpp-runtime` id (NO `info_only` on unavailable rows, `tier_type: 'metered'` matches declared window `tier: "metered"` and `unavailable` branch renders reason cleanly), so `reconcileCardWindows(card, res)` returns `res` unchanged at length 1. Wrapper never calls `enrichBucket` or `finalizeBuckets` and never throws (outer catch returns fixed fallback unavailable row). Exact reasons: invalid base URL `'LLAMA_CPP_BASE_URL must be a valid http(s) URL without embedded credentials'`; `/health` fetch/abort/`res.text()` throw or outer unexpected catch on health stage `` `llama-server unreachable at ${base}` `` (exact spec template — names sanitized `base` and `'unreachable'`); `/health` `503` exact `'llama-server loading model'` (stop after 1 call — do NOT fetch `/props`; 503 pre-routing middleware can precede 401 so NEVER an API-key reason even with wrong key set); `/health` other `!res.ok` `` `llama-server health check failed (HTTP ${res.status})` `` (2xx `/health` accepted on `res.ok` without requiring strict JSON `status === 'ok'` body shape); `/props` fetch/abort/`res.text()` throw `` `llama-server unreachable or timed out reading /props at ${base}` ``; `/props` 401 OR 403 exact `'invalid API key — set LLAMA_CPP_API_KEY'` (spec line 1489 verbatim — never contains key value or body text); `/props` 503 exact `'llama-server loading model'`; `/props` other non-2xx (incl. 3xx manual redirects), invalid JSON `JSON.parse` failure or parsed value not a plain non-array object → exact `'llama-server /props returned an unexpected response'`.
- **Sub-request tolerance and `requests_deferred` key:** `/slots` non-200 (incl. `501` disabled or 403/timeout/throw), invalid JSON or non-array JSON → leave `slots` undefined and still emit healthy `infoBucket` row (builder falls back to `props.total_slots` when finite `>= 0`, never fabricating busy `0`); HTTP 200 JSON array → pass array as `slots`. `/metrics` non-200 (incl. `501` when server lacks `--metrics`), timeout/throw or `res.text()` failure → leave `metrics` undefined and skip silently (never fail healthy row); HTTP 200 → `metrics = parseLlamaPromMetrics(metricsRes.text)` on plain `res.text()` (NO `JSON.parse` on Prometheus text). Pass `metrics` to `buildLlamaRuntimeInfo`; builder reads deferred count from canonical key `'llamacpp:requests_deferred'` in `metrics` via `strictNumber` requiring finite `>= 0` (`0` preserved; segment `` `requests_deferred ${n}` ``).
- **Docs, scope and version rules for Task 21:** Update `.env.example` with BLANK `LLAMA_CPP_BASE_URL=` and `LLAMA_CPP_API_KEY=` placeholders (`LLAMA_API_KEY` mentioned in comments ONLY — never a third blank var), `docs/setup.md` (`llama-cpp` table row + `### llama.cpp — local runtime status (\`llama-cpp\`)` subsection), and `AGENTS.md` (concise 19-line llama.cpp quirk bullet between Perplexity and Claude 429 bullets with NO test-process details like `SCRAPERS` counts) in the SAME single commit as `llama-cpp.ts`, `config/cards/llama-cpp.json`, `collect.ts` and the two `Object.keys(SCRAPERS).length` `19`→`20` test updates. Do NOT edit `docs/cards.md` (controller's dedicated post-WP-09 `docs(cards)` sweep reconciles Trae, Perplexity and llama.cpp), `package.json`, `README.md`, `data/`, `.env` or `src/ui/**` (no `ui:build` needed). Do NOT bump version.

---

## Plan Notes and Reconciliations

- **Task numbering and brief extraction (single cohesive task):** WP-09 ships in ONE task: the single Task 21 heading below (`###` + `Task 21: llama.cpp runtime info scraper, card window, registration, and docs`). **Task 22 is `UNUSED`** — WP-09 ledger line 586/591 and spec §9 lines 1506–1507 exclude metrics counter deltas / historical 1h/24h rollups from MVP, so there is no second implementation task and intentionally NO Task 22 task-heading line anywhere in this plan. All `##` sections (`Global Constraints`, `Plan Notes and Reconciliations`, `File Structure`) sit BEFORE the Task 21 heading and nothing non-task follows Task 21, so Superpowers `task-brief PLAN 21 OUT` exits 0 with a non-empty brief starting with the Task 21 heading and `task-brief PLAN 22 OUT` exits 3 (both verified by planner replay). (`task-brief` awk ignores fenced blocks and matches `^#+[ \t]+Task[ \t]+[0-9]+` outside fences — this plan has exactly one such heading, for Task 21.)

- **Verified HEAD and baseline numbers (branch `feat/quota-scrapers`, HEAD `8aacd1166f06066cde82db04999a363d97198689`):**
  - `npm test` at HEAD passes **180** tests. Adding **12** `llama-cpp:` tests gives **192** total (`180 + 12 = 192`). Focused `--test-name-pattern="^llama-cpp:"` runs exactly **12** tests (`12` pass, `0` fail).
  - `src/scraper/collect.ts` `SCRAPERS` has **19** keys at HEAD (adds `perplexity` after Trae's 18); adding `'llama-cpp': scrapeLlamaCpp` brings it to **20** keys; no other key is added, removed or overwritten (`'ollama'` stays absent from `SCRAPERS`, `'ollama-cloud'` stays untouched).
  - `config/cards` has **47** JSON files at HEAD; updating existing `llama-cpp.json` keeps file count **47** and shipped `shown: true` count **6**. After WP-09 its `cards:check` row is exact `` `  tmpl  llama-cpp      llama.cpp           1w  shipped` `` (spacing verified by running `cards:check` in replay — `id.padEnd(14)` + `' '` + `label.padEnd(18)` + `' '` + `windows.length` padStart(2) + `'w  shipped'` produces exactly **6** spaces between `llama-cpp` and `llama.cpp`, not 7 — row string here and in Step 8 is the exact computed/observed string). Clean `git archive HEAD` output ends `cards: 47 (6 shown)` and `cards:check OK` (exit 0) with **zero** `warn` lines and `note  no readable data/state.json — skipped the snapshot cross-check`. On this machine's main checkout, gitignored `data/cards/github-copilot.json` sets `shown: true`, so local `cards:check` prints `cards: 47 (7 shown)` and possibly a `note` snapshot line (assert `cards: 47` prefix, exact `llama-cpp` row and `cards:check OK`, not the parenthetical; zero `warn` lines asserted in clean archive without `data/state.json`). There is NO `data/cards/llama-cpp.json` user override in main checkout (verified — `data/cards/` contains only `github-copilot.json` and `openrouter.json`), so its row reads `shipped`.

- **Pre-existing `SCRAPERS` count assertions (BOTH updated 19 → 20 in Step 3, NEVER in Step 1):** Grep of `Object.keys(SCRAPERS)` / `SCRAPERS.length` in `test/unit.test.ts` at HEAD `8aacd11` finds **EXACTLY TWO** occurrences of `Object.keys(SCRAPERS)` and ZERO `SCRAPERS.length` checks: line **6443** (inside `gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched`) and line **7138** (inside WP-07 Trae final test). Both read `  assert.equal(Object.keys(SCRAPERS).length, 19);`. Step 3 updates BOTH to `20` via two distinct context-block `Edit`s (Edits C and D) in the same step as `collect.ts` registration. New tests assert `SCRAPERS['llama-cpp'] === llamaCppMod.scrapeLlamaCpp` and never use `Object.keys(SCRAPERS)` themselves, so `grep -n "Object.keys(SCRAPERS)" test/unit.test.ts` after Step 3 still prints exactly 2 lines (`6443` and `7138`) both with `20`. Step 1 appends at EOF (after line 7773) so lines 6443 and 7138 do not shift. Skipping either `19`→`20` edit makes full `npm test` fail on that existing test.

- **Global Constraint 6 undeclared-placeholder sentence vs WP-09 declared-id rule (explicit reconciliation):** GC 6's last sentence describes the general provider-level placeholder convention ("model_id is NOT a declared window id"), which applies to cards with multiple declared windows or `windows: []`. WP-09 contract line 603 explicitly pins ONE choice for `llama-cpp`: return `unavailableBucket` on **declared** `llama-cpp-runtime` (`display_name: 'llama.cpp'`, `window_label: 'Runtime status'`, `tier_type: 'metered'`, reason arg) for offline/loading/401 failures. Verified against real `src/scraper/cards.ts:75-94`: card has ONE declared window `llama-cpp-runtime` (`optional: true`), and `delivered` contains a bucket with `model_id: 'llama-cpp-runtime'` so (a) `explainedByPlaceholder` (`b.unavailable && !declared.has(b.model_id)`) is `false`, (b) `seen` contains `'llama-cpp-runtime'`, and (c) `missing` (`!w.optional && !seen.has(w.id)`) is `[]` — `reconcileCardWindows(card, res)` returns a length-1 array equal to `res` with NO synthesized duplicate row. Tests assert `reconcileCardWindows(card, res).length === 1` and `assert.deepEqual(reconcileCardWindows(card, res), res)` on healthy AND every unavailable path. Also `unavailable` rows have `info_only` omitted so `WindowRow` renders its `isUnavailable` branch (`ProviderCard.tsx:501-504` italic `unavailableReason(bucket)` = `unavailable_reason ?? notes`, `src/lib/status.ts:72-77`) and `rowFor` renders `UNAVAILABLE` (`src/server/text-render.ts:126-128`), never a raw note line. GC 6 overrides generic rule accordingly (same precedence rule as Perplexity WP-08 plan).

- **Spec ledger common rule `nowMs` parameter vs WP-09 exact `Interfaces` signatures:** Ledger common rule line 343 suggests explicit `nowMs: number` on pure parsers to compute `reset_in_seconds`/`resets_at` without `Date.now()`. WP-09 `Interfaces` pins exact signatures `parseLlamaPromMetrics(text: string): Record<string, number>` and `buildLlamaRuntimeInfo(input: { props: unknown; slots?: unknown; metrics?: Record<string, number> }): RawBucket` with NO `nowMs` parameter because llama.cpp runtime `infoBucket` rows have NO reset timestamp and NO real countdown (`infoBucket` sets `reset_in_seconds: 0` internally purely for state Zod shape and omits `resets_at` and `renewal`; `info_only` branch never renders a countdown). Pure helpers never call `Date.now()` themselves; `infoBucket` stamps `last_updated: args.last_updated ?? new Date().toISOString()` internally (`base.ts:491`), so tests NEVER assert an exact `last_updated` value — only `typeof row.last_updated === 'string'`. `LlamaCppScraperDeps.nowMs?: () => number` is included in the type-only interface per WP-09/Perplexity dep convention for future symmetry but wrapper needs no retry-after/window math and never calls it. Ledger line 345's `httpJsonMeta`/`fetchJson` default transport and line 344 "log at most `(err as Error).message` after redacting" are superseded by WP-09 raw-text requirement (Prometheus `/metrics` body is NOT JSON, and spec line 1470 explicitly says `httpJson()` throws — parse text directly); wrapper injects `fetch?: typeof globalThis.fetch` and logs **nothing at all** (stricter GC 11 hygiene).

- **`parseLlamaPromMetrics` exact filter rules (matrix 1):**
  - Only metric names starting with `'llamacpp:'` AND containing no `'{'`/`'}'` are kept — WP-09 Interfaces says "label-free `llamacpp:` series keyed by exact metric name". Restricting to the `'llamacpp:'` prefix also excludes Go runtime metrics (`go_goroutines`, `go_memstats_*`) and any future non-llamacpp lines, which is cleaner than returning arbitrary label-free series and produces the identical 4-key `deepEqual` on matrix 1 (whose only label-free lines are the 4 `llamacpp:` lines). Pinned in `Interfaces`, code and test (extra case includes `go_goroutines 5` and asserts `{}` for it).
  - Line handling: `text.split(/\r?\n/)` handles LF and CRLF; `line = rawLine.trim()`; skip `!line || line.startsWith('#')` (`# HELP`/`# TYPE` comments); `tokens = line.split(/\s+/)`; skip `tokens.length < 2` (`'badline'` has 1 token → skipped). Use `name = tokens[0]`, `value = strictNumber(tokens[1])`: an optional 3rd Prometheus timestamp token (`name value timestamp_ms`) is ignored cleanly rather than rejecting valid samples. `strictNumber` (`base.ts:184-189`) returns finite `Number(raw.trim())` or `undefined` — `'NaN'`, `'Infinity'`, `'+Inf'`, `'12abc'`, `''` all fail `Number.isFinite` inside `strictNumber` and return `undefined`, so `parseFloat` partial-parse traps are impossible. Guard `value !== undefined && Number.isFinite(value)` retained defensively. Labeled sample `llamacpp:spec_decode_num_accepted_tokens_per_pos_total{position="1"} 4` has `{` and `}` in `tokens[0]` → skipped by `name.includes('{') || name.includes('}')` check. Output uses plain `{}` literal (NOT `Object.create(null)`, which would fail `assert.deepEqual` prototype check); `'llamacpp:'` prefix makes `'__proto__'` key assignment impossible. Duplicate label-free samples for the same name overwrite with last finite value (standard last-scrape-wins). `prompt_tokens_total` (1500) and `prompt_tokens_cached_total` (800) are separate exact-name keys — NEVER summed (`prompt_tokens_total` upstream already excludes cached tokens per spec line 1470; test also asserts `!== 2300`).

- **`buildLlamaRuntimeInfo` exact `notes` composition and non-fabricated busy rule (matrices 2–3):**
  - Inputs guarded via `isPlainRecord` (`typeof v === 'object' && v !== null && !Array.isArray(v)`). `alias` = `typeof props.model_alias === 'string' && props.model_alias.trim() !== '' ? props.model_alias.trim() : 'model loaded'` (never `model_path` or `model_ftype`).
  - `slotSegment`: if `Array.isArray(input.slots)` → `busy = input.slots.filter(s => isPlainRecord(s) && s.is_processing === true).length` over `total = input.slots.length` → `` `${busy}/${total} slots busy` `` (strict `=== true`, so string `'true'` is NOT counted busy; empty array yields `'0/0 slots busy'`). If `slots` is `undefined`/not an array → `totalSlots = strictNumber(props.total_slots)` and when `totalSlots !== undefined && totalSlots >= 0` → `` `${totalSlots} total slots` ``, else omitted. **Never emit `0/N slots busy` when `slots` is unknown** — busy count is fabricated if slots weren't fetched or failed; fallback segment is `'4 total slots'`, NOT `'0/4 slots busy'`.
  - `ctxSegment`: `nCtx = strictNumber(isPlainRecord(props.default_generation_settings) ? props.default_generation_settings.n_ctx : undefined)` when `nCtx !== undefined && nCtx > 0` → `` `n_ctx ${nCtx}/slot` `` (per-slot context `n_ctx`, spec line 1467). `sleepingSegment`: `props.is_sleeping === true` → `'sleeping'`, else omitted. `deferredSegment`: when `isPlainRecord(input.metrics)` and `d = strictNumber(input.metrics['llamacpp:requests_deferred'])` has `d !== undefined && d >= 0` → `` `requests_deferred ${d}` ``, else omitted. Canonical metric key is **`'llamacpp:requests_deferred'`** (exact key emitted by `parseLlamaPromMetrics` — `buildLlamaRuntimeInfo` consumes that function's `Record<string, number>` output directly; bare `'requests_deferred'` key without prefix is NOT read — test uses exact `'llamacpp:requests_deferred'` key so code and tests agree).
  - Final `notes = ['ready', \`model ${alias}\`, slotSegment, ctxSegment, sleepingSegment, deferredSegment].filter(Boolean).join(' · ')`. Pinned exact strings asserted in tests: matrix 2 busy → `'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot'`; matrix 2 sleeping → `'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot · sleeping'`; matrix 3 disabled endpoints with `total_slots: 4`, `n_ctx: 8192` → `'ready · model qwen-local · 4 total slots · n_ctx 8192/slot'`; empty props → `'ready · model model loaded'`.
  - **`balance_count`/`balance_unit_label`/`limit_label` omitted (purely textual `notes` per spec line 1498–1499):** `WindowRow` verified at `src/ui/components/ProviderCard.tsx:500-524` — branch order is `isUnavailable` (`501`) FIRST → `bucket.info_only` (`505`) → `display === 'currency'` (`511`) → `display === 'note'` (`513`) → `PercentBody`. Inside `bucket.info_only` (`505-510`): `bucket.capacity.balance_count !== undefined ? \`${balance_count} ${unit ?? 'remaining'}\` : (bucket.notes ?? caption ?? '—')`. Because `infoBucket` only spreads `balance_count`/`balance_unit_label` when `!== undefined` (`base.ts:485-488`) and we pass neither, `balance_count` is `undefined` and `WindowRow` renders `bucket.notes` directly in `<p className="text-[11px] text-zinc-300">` — the full runtime summary string is visible cleanly with NO count/label collision and NO percent bar (even `display: "note"` is never reached, and `info_only` overrides it first). `StatusChip` gets `bucketStatus(b)` (`src/lib/status.ts:46-52` checks `b.unavailable` then `b.info_only` before `isCooldown`/`tier_type`) → `'info'` → neutral `INFO` chip. Text renderer `rowFor` verified at `src/server/text-render.ts:126-139` — checks `b.unavailable` first (`126`), then `b.info_only` (`134`) rendering `b.capacity.balance_count !== undefined ? ... : (b.notes ?? b.capacity.limit_label ?? 'informational')` with `statusLabel(b)` = `'INFO'` — so text report also renders `notes` cleanly with no `%` and no `[###...]` bar. (`renderQuotaText`/`summarizeState` exclude hidden cards by design at `src/server/summary.ts`, so unit tests verify the exact `info_only` branch inputs — `info_only === true`, `balance_count === undefined`, `notes` non-empty — rather than flipping `shown` on global registry state.)
  - `info_only` enriched invariants: `enrichBucket` (`src/scraper/calculator.ts:139-150`) returns `waste_risk: 'NONE'`, `routing_priority: PRIORITY.INFO_ONLY` (`1000`), `waste_score: 0`; `bucketStatus` `'info'`, `nextPickEligible` real predicate (`src/lib/availability.ts:141-152` — signature `nextPickEligible(specFor, buckets)` returns `(b) => boolean`, line 148 `if (b.info_only) return false`) false, `accountHasHeadroom` false, `usableBackup` false, `providerAvailability(card, [enriched])` `'info'`, and `pickTopRecommendation(finalized, nextPickEligible(...))` `undefined` (tested directly).

- **`infoBucket` / `unavailableBucket` / `StateSchema` exact verified shapes:**
  - `infoBucket` (`base.ts:462-494`) accepts ONLY `provider`, `model_id`, `display_name`, `window_label`, optional `account`, `balance_count`, `balance_unit_label`, `limit_label`, `notes`, `last_updated` (NO `tier_type` arg — helper hardcodes `tier_type: 'metered'` at line 480). `info_only: true`, `capacity: { used_pct: 0, reset_in_seconds: 0 }` for our args, NO `resets_at` key at all (`'resets_at' in row.capacity === false`), NO `renewal`, no `account`.
  - `unavailableBucket` (`base.ts:318-345`) takes `{ model_id, provider, display_name, window_label?, tier_type, reason, limit_label?, account? }` — reason argument name is **`reason`** (`reason:` property, NOT `unavailable_reason` in input; output sets both `unavailable_reason: args.reason`, `notes: args.reason` and `unavailable: true`). `capacity.limit_label` KEY exists with value `undefined` on `unavailableBucket` output (tests assert `row.capacity.limit_label === undefined`, never `'limit_label' in row.capacity` on unavailable rows).
  - `StateSchema` (`src/types/state-schema.ts:140-147`) is exported as a NAMED export `export { StateSchema }` at line 149 and is ALREADY bound in `test/unit.test.ts:3443` (`import { StateSchema } from '../src/types/state-schema.js'` — reused, NOT re-imported). Shape: `z.object({ schema_version: z.literal(1), generated_at: z.string(), source: z.enum(['mock', 'real']), buckets: z.array(BucketSchema), provider_models: ...optional(), usage_pulse: ...optional() })` — `provider_models`/`usage_pulse` optional so minimal state `{ schema_version: 1, generated_at: new Date(llamaCppNowMs).toISOString(), source: 'real' as const, buckets: finalizeBuckets(res, llamaCppSpecFor(card)) }` is complete. `safeParse` takes `unknown`, so `finalizeBuckets` (`NormalizedQuotaBucket[]`) and literal `source` are always type-compatible. `BucketSchema` (`state-schema.ts:35-67`) accepts `provider: z.string().min(1).max(64)` (`ProviderId` line 14 — `'llama-cpp'` valid without schema change), `tier_type: 'metered'`, `info_only: true`, `waste_risk: 'NONE'`, `routing_priority: 1000` and optional `notes`. Tests assert `parsed.success === true` (with `parsed.error.issues` JSON as message on failure) on BOTH healthy `info_only` and unavailable scraper results.

- **Secret / path hygiene beyond slot `prompt`:**
  - Slots contribute ONLY `.length` and `is_processing === true` count — never read `s.prompt`, `s.generated`, `s.next_token`, `s.id`, or slot `n_ctx` strings. Test fixtures deliberately include `prompt: "SECRET PROMPT DO NOT LOG"`, `prompt: "SECOND SECRET"`, `generated: "GENERATED SECRET"` and assert none appear in `notes`, `limit_label`, `JSON.stringify(row.capacity)` or `JSON.stringify(row)`. Also fixtures set `props.model_path: 'C:/private/secret-model.gguf'` and assert neither `'C:/private'` nor `'secret-model.gguf'` appears anywhere in serialized bucket (tests spec line 1500–1502 rule — prefer `model_alias`, never `model_path`).
  - `/health` fetch error reason `` `llama-server unreachable at ${base}` `` interpolates ONLY `base` — and base validation rejects `username`/`password` userinfo (plus query/hash) BEFORE any fetch, closing the classic leak where `LLAMA_CP_BASE_URL=http://user:secret@host` would echo `secret` in `unavailable at <base>`. Matrix test includes userinfo URL containing fake secret and asserts 0 fetches and secret absent from `JSON.stringify(res)`.
  - Upstream `error.message` JSON fields (`{"error":{"message":"Invalid API Key"}}` or `"Loading model"`), raw response body text and `location` header are NEVER echoed into `reason`/`notes` (all reasons are fixed literals or numeric HTTP status / sanitized `base` templates). Tests return 401 body containing fake key and assert key absent from `JSON.stringify(res)`. Never `console.log`/`console.error`/`console.warn` in `llama-cpp.ts`.

- **Shared `test/unit.test.ts` bindings — verified at HEAD `8aacd11` by grep (never duplicate an import or declaration):**
  - **Already bound — REUSE, never re-import or redeclare:** `test` (line 12), `assert` (13, default `node:assert/strict`), `PRIORITY` (16), `enrichBucket` (19), `bucketStatus` (22 — `../src/scraper/calculator.js` re-exports `bucketStatus`, verified in use at line 1480), `pickTopRecommendation` (24), `usableBackup` (29), `accountHasHeadroom` (31), `nextPickEligible` (33), `providerAvailability` (34 — `../src/lib/availability.js`), `type NormalizedQuotaBucket, Provider` (74), `scraperBase` (1334 namespace `../src/scraper/providers/base.js` — provides `scraperBase.HTTP_TIMEOUT_MS` if needed; not strictly required by assertions), `CardSpecSchema` (1651), `reconcileCardWindows` (1652), `finalizeBuckets` and `SCRAPERS` (1653), `type LoadedCard` (1654), `kiroFs` (3442 namespace `node:fs`) and `StateSchema` (3443). `llamaCppMod` / `llamaCpp*` / `LlamaCpp*` names: **ZERO** matches in `test/unit.test.ts` at HEAD (verified by grep).
  - **New top-level bindings added by Step 1 (all verified ABSENT at HEAD):** ONE module import `import * as llamaCppMod from '../src/scraper/providers/llama-cpp.js';`, type alias `LlamaCppRawBucket` (`= import('../src/scraper/providers/base.js').RawBucket` inline type import — adds no top-level module import binding), ONE interface `LlamaCppCallRecord`, and constants/helpers `llamaCppAllCalls`, `llamaCppNowMs`, `llamaCppKeyA`, `llamaCppKeyB`, `llamaCppPromFixture`, `llamaCppTestCard`, `llamaCppSpecFor`, `llamaCppHeader`, `llamaCppFetchSpy`, `llamaCppProps`, `llamaCppAssertInfoRow`, `llamaCppAssertUnavailable`, `llamaCppAssertStateSchema` (all `llamaCpp`/`LlamaCpp` prefixed). All 12 test titles start with `'llama-cpp: '` matching `--test-name-pattern="^llama-cpp:"`. Fake keys `'llama_cpp_key_AAA'`, `'llama_api_key_BBB'`, `'llama_wrong_key_CCC'` contain NONE of the banned secret-regex prefixes (`sk-ant-sid`, `sk-kimi-*`, `gho_`, `ghp_`, `github_pat_`).
  - **Lazy card read & clean brand-new-module RED:** `llamaCppTestCard()` parses `config/cards/llama-cpp.json` via `CardSpecSchema.parse` + `kiroFs.readFileSync(new URL('../config/cards/llama-cpp.json', import.meta.url), 'utf8')` inside a function body ONLY (also builds `LoadedCard` with `source: 'shipped'`, `source_path: 'config/cards/llama-cpp.json'` matching `perplexityTestCard` at `test/unit.test.ts` — `LoadedCard` extends `CardSpec` with `source`/`source_path` required, verified at `src/cards/registry.ts:38-42`). Path via `import.meta.url` `new URL` is used (identical to Kiro/Perplexity tests in `test/unit.test.ts`) rather than cwd-relative string so it works from any cwd — reads ONLY shipped `config/cards/llama-cpp.json`, never `data/cards` or `data/state.json`. Step 1 appends tests ONLY — `src/scraper/collect.ts`, `config/cards/llama-cpp.json` and `src/scraper/providers/llama-cpp.ts` are untouched until Step 3 (and `llamaCppTestCard` is only called inside `test(...)` bodies, never at module evaluation). Step 2 fails at ESM module resolution of `src/scraper/providers/llama-cpp.js` with `Error [ERR_MODULE_NOT_FOUND]` before any test body runs (`ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` — verified in replay), which is the valid brand-new-module RED explicitly required by runbook §5 Stage A line 169.
  - **Typecheck scope and standalone test typecheck:** `tsconfig.json` `include` is `["src", "src/**/*.json"]`, so `npm run typecheck` (`tsc --noEmit`) checks new `src/scraper/providers/llama-cpp.ts` and modified `src/scraper/collect.ts` and exits 0. `test/unit.test.ts` is type-stripped by `tsx` and has **8 pre-existing standalone-`tsc` errors** at HEAD `8aacd11` on lines **69, 71, 74, 1033, 1035, 1038, 1139, 2531** (verified directly with strict `tsc --noEmit`). Appending at EOF after line 7773 does not shift those line numbers; planner verified standalone strict `tsc` after Step 1+3 produces the EXACT same 8 pre-existing errors and **0 errors originating in appended lines (lines ≥ 7775)**. Working tree files are LF on disk (`\n`); `git -c core.autocrlf=false archive HEAD` extracts LF committed blobs. All `old_string` blocks below were sliced verbatim from on-disk LF files and verified `count === 1` (and replay-applied cleanly after earlier edits).

- **`docs/cards.md` intentionally NOT touched in Task 21 (runbook §5 line 171 and WP-09 scope):** Runbook §5 allows `docs/cards.md` updates only in WP-04 and WP-06. At HEAD `8aacd11` `docs/cards.md:109-152` already has 2-WP staleness from Trae and Perplexity: it says `17 scraper-backed` / `30 hidden templates without a scraper` (`47 = 17 + 30`), lists `Trae (trae)` and `Perplexity (perplexity)` in the coding no-scraper row (`4 + 9 + 6 + 8 + 3 = 30`) AND `llama.cpp (llama-cpp)` in the local runtimes row (`Ollama (ollama), llama.cpp (llama-cpp), LM Studio (lmstudio)` at line 125), claims at line 127 `All 30 cards in the table above ... declare "windows": [] and have no SCRAPERS entry`, and mentions llama.cpp roadmap at lines 150–152. After Task 21 true counts are **20 scraper-backed + 27 no-scraper templates** (`47 = 20 + 27`; coding no-scraper row remaining `Gemini (google)`, `Mistral (mistral)` → group sum `2 + 9 + 6 + 8 + 2 = 27`, with local runtimes remaining `Ollama (ollama)` and `LM Studio (lmstudio)`). **Do NOT edit `docs/cards.md` in Task 21.** The implementer MUST flag this interim `docs/cards.md` staleness explicitly in the Task 21 report; the controller's dedicated `docs(cards)` sweep right after WP-09 reconciles Trae, Perplexity and llama.cpp counts, table rows and prose before final review.

- **Secret-scan pre-existing `sk-ant-sid` lines (verified at HEAD `8aacd11`):** `grep -n sk-ant-sid docs/setup.md` matches ONLY pre-existing Claude example lines **49** (`CLAUDE_SESSION_KEY=sk-ant-sid01-...`) and **75** (`   CLAUDE_SESSION_KEY=sk-ant-sid…`). Neither is inside our Step 6 Edit blocks (Edit 1 anchors on lines 33–34 `perplexity`/`qwen` rows; Edit 2 anchors on lines 518–521 end of Perplexity section and `### Qwen` heading). NEVER edit them and NEVER run bare `grep sk-ant-sid docs/setup.md` as a pass/fail gate. Use added-lines-only `git diff HEAD -U0 -- <6 modified tracked files> | grep '^+' | grep -E ...` on `src/scraper/collect.ts`, `config/cards/llama-cpp.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md` (**6 modified tracked files**) plus full-file `grep -E` on the **1 new file** `src/scraper/providers/llama-cpp.ts` — both expected `exit=1` (zero matches). Total deliverables = **7 files** in ONE commit.

- **Live-auth / live-local-runtime verification is controller-only AFTER Task 21 review is clean (NEVER run by implementer unit tests or planner):** Follow runbook §7 direct-call snippet (writes ZERO files, never touches `data/state.json`, never prints credentials or raw slot/model notes) with `WP_MODULE="./src/scraper/providers/llama-cpp.ts"`, `WP_FN="scrapeLlamaCpp"` and `WP_SECRET_VARS="LLAMA_CPP_API_KEY LLAMA_API_KEY"` (controller's own context imports `./src/env.js` first so `.env` loads there — never copy `.env` into a worktree/temp dir, never restart Windows service, never flip `shown` to `true`). If no local `llama-server` is running on `LLAMA_CPP_BASE_URL`/default `9931`, expected live result is 1 row `model_id: 'llama-cpp-runtime'` with `unavailable: true` and reason `llama-server unreachable at <base>` (`NO CREDENTIAL/NO DAEMON — unavailable path verified`), recorded as category only in ledger (never raw `notes` if `model_alias` is private). Planner made **ZERO** network calls to `127.0.0.1`/`localhost` or any external host and NEVER read `.env` or probed a live `llama-server`.

- **Planner block-extraction replay performed (offline, fresh temp dirs OUTSIDE repo under OS temp via `git -c core.autocrlf=false archive HEAD` + `node_modules` junction — NO `.env` in temp dir, ZERO external or loopback network calls).** Every test block, `llama-cpp.ts` module block, card JSON block, `Edit` `old_string`/`new_string` pair and command block was extracted programmatically **from the saved plan markdown** (asserting each label matched exactly once and every `old_string` occurred **exactly once** in pristine target files) and applied ONLY in the external temp dir:
  - Step 2 RED (only Step 1 applied): command exited `exit=1` with `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<tmp>/src/scraper/providers/llama-cpp.js' imported from <tmp>/test/unit.test.ts`, summary `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1`.
  - Step 4 GREEN (Step 3 module + card + `collect.ts` + BOTH `19`→`20` Edits applied): focused `ℹ tests 12` / `ℹ pass 12` / `ℹ fail 0` (exit 0); full `npm test` `ℹ tests 192` / `ℹ pass 192` / `ℹ fail 0` (exit 0); `npm run typecheck` exit 0. Standalone strict `tsc` on modified `test/unit.test.ts` produced exactly the 8 pre-existing baseline errors at lines 69, 71, 74, 1033, 1035, 1038, 1139, 2531 and **0** errors in appended lines (≥7775).
  - Steps 5–7 all `Edit` anchors (`.env.example`, `docs/setup.md` ×2, `AGENTS.md`) matched byte-for-byte exactly once and applied cleanly in sequence; pre-existing `sk-ant-sid` lines 49 and 75 in `docs/setup.md` untouched.
  - Step 8 final gates after all doc edits: focused 12/12 pass, full `npm test` 192/192 pass, `typecheck` exit 0, `npm run cards:check` exit 0 printing `cards: 47 (6 shown)`, exact row `  tmpl  llama-cpp      llama.cpp           1w  shipped`, `cards:check OK` and **zero `warn` lines**; 47 card JSON files; `grep -n "Object.keys(SCRAPERS)" test/unit.test.ts` printed exactly 2 lines at `6443` and `7138` both `20`; `git status --short` before staging matched the 7-line block byte-for-byte. Global Constraints verified byte-identical to all 17 runbook §6 items.
  - Secret scans (added lines of the 6 modified tracked files via `git diff HEAD -U0` + full-file scan of new `src/scraper/providers/llama-cpp.ts`) both printed `exit=1` with zero matched lines. Step 9 commit commands were exercised in a throwaway local git repo inside the temp dir only: staged exactly the 7 explicit files, created 1 commit with those 7 files and the pinned message, and left `git status --short` empty. Superpowers `task-brief` extraction for Task 21 exited 0 with a non-empty brief starting `### Task 21: llama.cpp runtime info scraper, card window, registration, and docs` and containing 1 task heading; Task 22 exited `3`. All temp directories and `node_modules` junctions were removed afterward (junction deleted via PowerShell `DirectoryInfo.Delete()` on the reparse link only, never recursive into target; repo `node_modules` verified intact). Zero `git add`/`git commit` ran in the real repo and zero live requests hit `127.0.0.1`/`localhost` or any external host.

## File Structure

- Create `src/scraper/providers/llama-cpp.ts` — self-contained llama.cpp module with dense quirk header, type-only `LlamaCppScraperDeps`, pure `parseLlamaPromMetrics(text)` (label-free `llamacpp:` Prometheus lines → exact-name number map), pure `buildLlamaRuntimeInfo(input)` (one textual `infoBucket` runtime-status row, no prompt/`model_path` leakage, non-fabricated slot busy segment) and never-throwing `scrapeLlamaCpp(deps?)` over raw `deps.fetch` + `res.text()` (per-request `HTTP_TIMEOUT_MS` `AbortController` cleared in inner `finally` around fetch + text read, `redirect: 'manual'`, `method: 'GET'`, `/health` public without `Authorization`, Bearer `LLAMA_CPP_API_KEY` > `LLAMA_API_KEY` on `/props`/`/slots`/`/metrics` only, 501-tolerant `/slots` and `/metrics`, exact non-secret reasons on DECLARED `llama-cpp-runtime` id). Only 3 runtime exports; constants/helpers unexported.
- Modify `config/cards/llama-cpp.json` — keep all identity fields (`url` `http://127.0.0.1:9931/`, `website`, `company`, `palette` `teal`, `order` `445`, `aliases`, `shown: false`, `usage: {}`, NO `billing`); declare the single optional `kind: "other"`, `tier: "metered"`, `display: "note"` window `llama-cpp-runtime` (`Runtime status`) and update `notes` with `LLAMA_CPP_BASE_URL` and `LLAMA_CPP_API_KEY` (`LLAMA_API_KEY` fallback) while keeping `9931` default-port note.
- Modify `src/scraper/collect.ts` — import `scrapeLlamaCpp` from `./providers/llama-cpp.js` after `scrapePerplexity` import and add `'llama-cpp': scrapeLlamaCpp` after `'perplexity'` in `SCRAPERS` (19 → 20 keys; no other key touched).
- Modify `test/unit.test.ts` — Step 1 appends ONE `llamaCppMod` namespace import, `LlamaCppRawBucket`/`LlamaCppCallRecord`/`llamaCpp*` helpers and **12** `test('llama-cpp: ...')` tests at EOF after unique 5-line anchor (line 7773); Step 3 updates BOTH pre-existing `Object.keys(SCRAPERS).length` assertions from `19` to `20` (lines 6443 and 7138) via 2 distinct context `Edit`s. Reuses every shared helper via existing bindings; zero network calls; reads only shipped `config/cards/llama-cpp.json` lazily via `kiroFs`.
- Modify `.env.example` — insert blank `LLAMA_CPP_BASE_URL=` and `LLAMA_CPP_API_KEY=` block after `PERPLEXITY_USER_AGENT=` and before Qwen header.
- Modify `docs/setup.md` — add `llama-cpp` credential table row after `perplexity` row before `qwen` row, and `### llama.cpp — local runtime status (\`llama-cpp\`)` subsection immediately before `### Qwen — no public quota endpoint`. Leave pre-existing `sk-ant-sid` lines 49 and 75 untouched.
- Modify `AGENTS.md` — insert concise 19-line llama.cpp provider quirk bullet immediately between Perplexity bullet and Claude 429 bullet (full-line anchors, no test-process details). No `docs/cards.md` change (deferred controller sweep documented in Plan Notes).

---

### Task 21: llama.cpp runtime info scraper, card window, registration, and docs

**Files:**
- Create: `src/scraper/providers/llama-cpp.ts` (Step 3 — complete new module written in one `Write`)
- Modify: `src/scraper/collect.ts:30-31,58` (Step 3 — import `scrapeLlamaCpp` and register `'llama-cpp': scrapeLlamaCpp` ONLY AFTER Step 2 RED is recorded)
- Modify: `config/cards/llama-cpp.json` (Step 3 — full `Write` replacement with 1 declared optional window and updated `notes`, `shown: false`, unchanged `url`, NO `billing`)
- Modify: `test/unit.test.ts` (Step 1 — append ONE complete llama.cpp block at EOF after line 7773 via `Edit` with unique 5-line anchor; Step 3 — update BOTH pre-existing `Object.keys(SCRAPERS).length` assertions `19` → `20` via 2 exact `Edit`s at lines 6443 and 7138)
- Modify: `.env.example:200-202` (Step 5 — llama.cpp env block after `PERPLEXITY_USER_AGENT=` before Qwen header, full-line anchors)
- Modify: `docs/setup.md:33-34,518-521` (Step 6 — `llama-cpp` credential table row after `perplexity` row before `qwen` row, and llama.cpp subsection immediately before `### Qwen` line, verbatim full-line anchors)
- Modify: `AGENTS.md:407-409` (Step 7 — concise llama.cpp provider quirk bullet between Perplexity and Claude 429 bullets, verbatim full-line anchors)

**Interfaces:**
- Consumes (all verified directly in current repo at HEAD `8aacd11`):
  - From `src/scraper/providers/base.ts` (imported by `src/scraper/providers/llama-cpp.ts`):
    - `infoBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_count?: number; balance_unit_label?: string; limit_label?: string; notes?: string; last_updated?: string }): RawBucket` (`base.ts:462-494` — returns `tier_type: 'metered'`, `info_only: true`, `capacity: { used_pct: 0, reset_in_seconds: 0 }` plus conditional `balance_count`/`balance_unit_label`/`limit_label` spreads; NO `resets_at` key, NO `renewal`; `last_updated` defaults to `new Date().toISOString()`).
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345` — input reason arg is named `reason`; output sets `unavailable: true`, `unavailable_reason: reason` and `notes: reason`, `capacity.limit_label` key present with value `undefined`).
    - `strictNumber(raw: unknown): number | undefined` (`base.ts:184-189` — finite numbers verbatim, `Number(trimmed)` for non-blank strings, else `undefined`; `''`, whitespace, `NaN`, `Infinity`, `'+Inf'`, `'12abc'`, booleans, `null` → `undefined`), `HTTP_TIMEOUT_MS: number` (`base.ts:85` — default `15_000`, read from `process.env.SCRAPE_HTTP_TIMEOUT_MS` at module load), type `RawBucket` (`base.ts:12-15`), type `ProviderScraper = () => Promise<RawBucket[]>` (`base.ts:18`).
    - Do NOT import or call `httpJsonMeta`, `httpJson`, `HttpError`, `resetSecondsFrom`, `enrichBucket`, `finalizeBuckets` or `gateBlockedPlanWindows` in `llama-cpp.ts` (`/metrics` is Prometheus plain text so `httpJsonMeta`/`httpJson` `JSON.parse` fails; `HttpError` embeds body slice/url strings we never echo). Global `fetch`/`Response`/`URL`/`AbortController`/`RequestInit`/`setTimeout`/`clearTimeout` come from DOM/ES2022 lib types — no external dependency added.
  - Used in tests via already-bound identifiers (NO new imports for these): `test`, `assert`, `PRIORITY`, `enrichBucket`, `bucketStatus`, `pickTopRecommendation`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`, `providerAvailability`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `kiroFs`, `StateSchema`, types `LoadedCard`/`Provider`/`NormalizedQuotaBucket`.
  - Verified shared function signatures used in tests:
    - `enrichBucket(bucket: Omit<NormalizedQuotaBucket, 'waste_risk' | 'routing_priority' | 'waste_score'>): NormalizedQuotaBucket` (`src/scraper/calculator.ts:134-165` — also `RawBucket` compatible).
    - `bucketStatus(b: NormalizedQuotaBucket): BucketStatus` (`src/lib/status.ts:46-52`, re-exported by `calculator.ts` — `bucketStatus` already bound in `test/unit.test.ts:22`; returns `'unavailable'` on `b.unavailable`, `'info'` on `b.info_only`).
    - `nextPickEligible(specFor: (provider: Provider) => BucketSpec | undefined, buckets: NormalizedQuotaBucket[]): (b: NormalizedQuotaBucket) => boolean` (`src/lib/availability.ts:141-152` — returns a predicate; call `nextPickEligible(specFor, enriched)(row)`).
    - `accountHasHeadroom(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): boolean` (`availability.ts:55-73`); `usableBackup(b: NormalizedQuotaBucket): boolean` (`availability.ts:24-30`); `providerAvailability(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): ProviderAvailability` (`availability.ts:157-186` — `'info'` when all non-unavailable rows are `info_only`); `pickTopRecommendation(buckets: NormalizedQuotaBucket[], isEligible?: (b: NormalizedQuotaBucket) => boolean): NormalizedQuotaBucket | undefined` (`src/lib/status.ts:105-113`, re-exported by `calculator.ts`).
    - `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]` (`src/scraper/cards.ts:75-94`); `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined): NormalizedQuotaBucket[]` (`src/scraper/collect.ts:97-104`).
    - `StateSchema.safeParse(data: unknown)` (`src/types/state-schema.ts:140-149` — named export, already imported at `test/unit.test.ts:3443`); `CardSpecSchema` (`src/cards/spec.ts:158`); `LoadedCard` (`src/cards/registry.ts:39-42` — `CardSpec & { source: 'shipped' | 'user'; source_path: string }`).
- Produces (exact public surface of new file `src/scraper/providers/llama-cpp.ts` — ONE type-only interface plus THREE runtime exports; NO default export and NO other runtime exports; `Object.keys(llamaCppMod).sort()` asserted exact; registered as `'llama-cpp': scrapeLlamaCpp` in `src/scraper/collect.ts` `SCRAPERS`):
  - `export interface LlamaCppScraperDeps { fetch?: typeof globalThis.fetch; env?: NodeJS.ProcessEnv; nowMs?: () => number }` — type-only export. `fetch` defaults to `(input, init) => globalThis.fetch(input, init)` (bound to `globalThis`, returns raw `Response` so `status` and `res.text()` are inspectable without `httpJsonMeta`), `env` defaults to `process.env` (tests ALWAYS pass explicit `env` so no `.env`/host environment leakage into assertions). `nowMs` is unused by wrapper (no retry-after or window math; declared for deps-shape consistency).
  - `export function parseLlamaPromMetrics(text: string): Record<string, number>` — pure never-throwing parser. Non-string input or outer exception → `{}`. For each line of `text.split(/\r?\n/)`: `line = raw.trim()`, skip `!line || line.startsWith('#')`; `tokens = line.split(/\s+/)`, skip `tokens.length < 2`; `name = tokens[0]` must satisfy `name.startsWith('llamacpp:') && !name.includes('{') && !name.includes('}')`; `value = strictNumber(tokens[1])` must satisfy `value !== undefined && Number.isFinite(value)`; then `out[name] = value` (into plain `{}`). Never reads `tokens[2]` timestamp (ignored cleanly), never sums cached into uncached counters, never mutates input.
  - `export function buildLlamaRuntimeInfo(input: { props: unknown; slots?: unknown; metrics?: Record<string, number> }): RawBucket` — pure never-throwing mapper returning ONE `infoBucket({ provider: 'llama-cpp', model_id: 'llama-cpp-runtime', display_name: 'llama.cpp', window_label: 'Runtime status', notes })` (no `balance_count`/`balance_unit_label`/`limit_label`/`last_updated` args). `notes` = `['ready', 'model ' + alias, slotSegment, ctxSegment, sleepSegment, deferredSegment]` filtered of empty/undefined entries and joined with `' · '`:
    - `alias` = trimmed non-blank `props.model_alias` string else `'model loaded'` (never `model_path`).
    - `slotSegment` = `` `${busy}/${slots.length} slots busy` `` when `Array.isArray(slots)` with `busy` = count of elements `s` where `isPlainRecord(s) && s.is_processing === true`; else `` `${totalSlots} total slots` `` when `totalSlots = strictNumber(props.total_slots)` is finite `>= 0`; else segment omitted (never fabricate `0/N` busy).
    - `ctxSegment` = `` `n_ctx ${nCtx}/slot` `` when `nCtx = strictNumber(isPlainRecord(props.default_generation_settings) ? props.default_generation_settings.n_ctx : undefined)` is finite `> 0`; else omitted.
    - `sleepSegment` = `'sleeping'` when `props.is_sleeping === true`; else omitted.
    - `deferredSegment` = `` `requests_deferred ${d}` `` when `isPlainRecord(metrics)` and `d = strictNumber(metrics['llamacpp:requests_deferred'])` has `d !== undefined && d >= 0`; else omitted. Canonical metric key is `'llamacpp:requests_deferred'`.
  - `export async function scrapeLlamaCpp(deps?: LlamaCppScraperDeps): Promise<RawBucket[]>` — zero-arg callable (`scrapeLlamaCpp()` assignable to `ProviderScraper = () => Promise<RawBucket[]>`), never throws, returns raw un-enriched `RawBucket[]` (always length 1: ONE healthy `infoBucket` or ONE declared-id `unavailableBucket`), probes ONLY `GET ${base}/health` → `GET ${base}/props` → conditional `GET ${base}/slots` (`props.endpoint_slots !== false`) and `GET ${base}/metrics` (`props.endpoint_metrics === true`) with `method: 'GET'`, `redirect: 'manual'`, per-request `HTTP_TIMEOUT_MS` `AbortController` timer cleared in inner `finally` wrapping both `doFetch` and `res.text()`, exact headers/reasons/tolerances in WP-09 global constraints above, never touches files/`data/state.json`/browser stores, never logs, never calls `enrichBucket`/`finalizeBuckets`. Unavailable helper `llamaCppUnavailable(reason)` returns `unavailableBucket({ model_id: 'llama-cpp-runtime', provider: 'llama-cpp', display_name: 'llama.cpp', window_label: 'Runtime status', tier_type: 'metered', reason })` on the DECLARED id.

- [ ] **Step 1: Write the failing llama.cpp tests (append complete block to `test/unit.test.ts`)**

Append at the END of `test/unit.test.ts` (currently **7773 lines** at HEAD `8aacd11`, trailing newline after line 7773), immediately after the final 5 lines of the last Perplexity test. Use `Edit` with `old_string` = the exact 5-line anchor below (verified to occur **exactly once** in `test/unit.test.ts`) and `new_string` = that exact `old_string` + ONE blank line (`\n\n`) + the entire TypeScript block below. Only new top-level module import is `llamaCppMod` (the `LlamaCppRawBucket` type alias uses an inline type-only `import('...').RawBucket` query which adds no module import binding); every other identifier (`test`, `assert`, `PRIORITY`, `enrichBucket`, `bucketStatus`, `pickTopRecommendation`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`, `providerAvailability`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `kiroFs`, `StateSchema`, types `LoadedCard`/`Provider`/`NormalizedQuotaBucket`) is already bound earlier in the file — do NOT re-import or redeclare any of them. Do NOT edit `src/scraper/collect.ts` or `config/cards/llama-cpp.json` and do NOT create `src/scraper/providers/llama-cpp.ts` in this step (keeps Step 2 RED a clean module-resolution failure, not `ENOENT` or an `SCRAPERS` count assertion failure).

Step 1 anchor (old_string):

```ts
    assert.ok(!url.includes('/rest/billing/'));
    assert.ok(!url.includes('/api/user'));
    assert.ok(!url.includes('perplexity-secret-abcdef'));
  }
});
```

For this Step 1 `Edit`, construct `new_string` = the exact `old_string` above + ONE blank line (`\n\n`) + the entire `Step 1 appended block (new code after blank line)` below (no other change to `test/unit.test.ts` in this step).

Step 1 appended block (new code after blank line):

```ts
// -----------------------------------------------------------------------------
// WP-09 llama.cpp local runtime (llama-cpp): runtime status infoBucket rows
// -----------------------------------------------------------------------------

import * as llamaCppMod from '../src/scraper/providers/llama-cpp.js';

type LlamaCppRawBucket = import('../src/scraper/providers/base.js').RawBucket;

interface LlamaCppCallRecord {
  url: string;
  init?: RequestInit;
}

const llamaCppAllCalls: LlamaCppCallRecord[] = [];
const llamaCppNowMs = 1_765_000_000_000;
const llamaCppKeyA = 'llama_cpp_key_AAA';
const llamaCppKeyB = 'llama_api_key_BBB';
const llamaCppPromFixture = [
  '# HELP llamacpp:requests_processing Requests',
  '# TYPE llamacpp:requests_processing gauge',
  'llamacpp:requests_processing 2',
  'llamacpp:requests_deferred 3',
  'llamacpp:prompt_tokens_total 1500',
  'llamacpp:prompt_tokens_cached_total 800',
  'llamacpp:spec_decode_num_accepted_tokens_per_pos_total{position="1"} 4',
  'badline',
  '',
].join('\n');

function llamaCppTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/llama-cpp.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/llama-cpp.json',
  };
}

function llamaCppSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'llama-cpp' ? card : undefined);
}

function llamaCppHeader(init: RequestInit | undefined, name: string): string | undefined {
  const h = init?.headers;
  if (!h) return undefined;
  if (h instanceof Headers) return h.get(name) ?? undefined;
  if (Array.isArray(h)) {
    const found = h.find(([k]) => k.toLowerCase() === name.toLowerCase());
    return found ? String(found[1]) : undefined;
  }
  const rec = h as Record<string, string>;
  for (const k of Object.keys(rec)) {
    if (k.toLowerCase() === name.toLowerCase()) return rec[k];
  }
  return undefined;
}

function llamaCppFetchSpy(
  respond: (url: string, init?: RequestInit) => Response | Promise<Response>,
): { calls: LlamaCppCallRecord[]; fetchFn: typeof globalThis.fetch } {
  const calls: LlamaCppCallRecord[] = [];
  const fetchFn = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url =
      typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    calls.push({ url, init });
    llamaCppAllCalls.push({ url, init });
    return respond(url, init);
  }) as typeof globalThis.fetch;
  return { calls, fetchFn };
}

function llamaCppProps(overrides: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    model_alias: 'qwen-local',
    total_slots: 2,
    default_generation_settings: { n_ctx: 4096 },
    endpoint_slots: true,
    endpoint_metrics: false,
    is_sleeping: false,
    ...overrides,
  };
}

function llamaCppAssertInfoRow(row: LlamaCppRawBucket): void {
  assert.equal(row.model_id, 'llama-cpp-runtime');
  assert.equal(row.provider, 'llama-cpp');
  assert.equal(row.display_name, 'llama.cpp');
  assert.equal(row.window_label, 'Runtime status');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.info_only, true);
  assert.equal(row.unavailable, undefined);
  assert.equal(typeof row.notes, 'string');
  assert.ok((row.notes ?? '').length > 0);
  assert.equal(typeof row.last_updated, 'string');
  assert.equal(row.capacity.limit_label, undefined);
  assert.equal('resets_at' in row.capacity, false);
  assert.equal(row.renewal, undefined);
}

function llamaCppAssertUnavailable(res: LlamaCppRawBucket[], expectedReason?: string): void {
  assert.equal(res.length, 1);
  const row = res[0];
  assert.equal(row.model_id, 'llama-cpp-runtime');
  assert.equal(row.provider, 'llama-cpp');
  assert.equal(row.display_name, 'llama.cpp');
  assert.equal(row.window_label, 'Runtime status');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.unavailable, true);
  assert.equal(row.info_only, undefined);
  assert.equal(typeof row.unavailable_reason, 'string');
  assert.equal(row.notes, row.unavailable_reason);
  assert.equal(row.capacity.limit_label, undefined);
  if (expectedReason !== undefined) assert.equal(row.unavailable_reason, expectedReason);
}

function llamaCppAssertStateSchema(
  card: LoadedCard,
  res: LlamaCppRawBucket[],
): NormalizedQuotaBucket[] {
  const finalized = finalizeBuckets(res, llamaCppSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(llamaCppNowMs).toISOString(),
    source: 'real' as const,
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));
  return finalized;
}

test('llama-cpp: module surface, card window contract and SCRAPERS registration', () => {
  const card = llamaCppTestCard();
  assert.equal(card.id, 'llama-cpp');
  assert.equal(card.label, 'llama.cpp');
  assert.equal(card.company, 'ggml-org');
  assert.equal(card.url, 'http://127.0.0.1:9931/');
  assert.equal(card.website, 'https://github.com/ggml-org/llama.cpp');
  assert.equal(card.palette, 'teal');
  assert.equal(card.order, 445);
  assert.deepEqual(card.aliases, ['llama.cpp', 'llama-server', 'llama cpp', 'llamacpp']);
  assert.equal(card.shown, false);
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.usage, {});
  assert.deepEqual(card.windows, [
    { id: 'llama-cpp-runtime', label: 'Runtime status', kind: 'other', tier: 'metered', optional: true, display: 'note' },
  ]);
  assert.ok((card.notes ?? '').includes('LLAMA_CPP_BASE_URL'));
  assert.ok((card.notes ?? '').includes('LLAMA_CPP_API_KEY'));
  assert.ok((card.notes ?? '').includes('LLAMA_API_KEY'));
  assert.ok((card.notes ?? '').includes('9931'));
  assert.ok((card.notes ?? '').length <= 500);

  const providerScraper: import('../src/scraper/providers/base.js').ProviderScraper =
    llamaCppMod.scrapeLlamaCpp;
  assert.equal(typeof providerScraper, 'function');
  assert.deepEqual(Object.keys(llamaCppMod).sort(), [
    'buildLlamaRuntimeInfo',
    'parseLlamaPromMetrics',
    'scrapeLlamaCpp',
  ]);
  assert.equal(SCRAPERS['llama-cpp'], llamaCppMod.scrapeLlamaCpp);
  assert.equal(typeof SCRAPERS['perplexity'], 'function');
  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.equal('ollama' in SCRAPERS, false, 'local Ollama stays a scraperless template');
});

test('llama-cpp: parseLlamaPromMetrics matrix 1 exact 4 series and strict label-free rules', () => {
  const parsed = llamaCppMod.parseLlamaPromMetrics(llamaCppPromFixture);
  assert.deepEqual(parsed, {
    'llamacpp:requests_processing': 2,
    'llamacpp:requests_deferred': 3,
    'llamacpp:prompt_tokens_total': 1500,
    'llamacpp:prompt_tokens_cached_total': 800,
  });
  assert.notEqual(parsed['llamacpp:prompt_tokens_total'], 2300, 'cached tokens never summed in');

  const extra = llamaCppMod.parseLlamaPromMetrics(
    [
      '# HELP llamacpp:foo help',
      'go_goroutines 5',
      'llamacpp:requests_processing NaN',
      'llamacpp:requests_deferred +Inf',
      'llamacpp:prompt_tokens_total Infinity',
      'llamacpp:prompt_tokens_cached_total 12abc',
      'llamacpp:prompt_tokens_cached_total',
      'llamacpp:labeled{a="1"} 9',
      'llamacpp:ok_metric 7 1730000000000',
      '  llamacpp:crlf_metric  1.5  ',
    ].join('\r\n'),
  );
  assert.deepEqual(extra, { 'llamacpp:ok_metric': 7, 'llamacpp:crlf_metric': 1.5 });
  assert.deepEqual(llamaCppMod.parseLlamaPromMetrics(''), {});
  assert.deepEqual(llamaCppMod.parseLlamaPromMetrics(null as unknown as string), {});
  assert.deepEqual(llamaCppMod.parseLlamaPromMetrics(undefined as unknown as string), {});
});

test('llama-cpp: buildLlamaRuntimeInfo matrix 2 busy row, secret safety, info_only routing and schema', () => {
  const card = llamaCppTestCard();
  const props = {
    ...llamaCppProps(),
    model_path: 'C:/private/secret-model.gguf',
    model_ftype: 'Q4_K - Medium',
  };
  const slots = [
    { id: 0, is_processing: true, n_ctx: 4096, n_prompt_tokens: 100, prompt: 'SECRET PROMPT DO NOT LOG' },
    { id: 1, is_processing: false, n_ctx: 4096, generated: 'GENERATED SECRET', prompt: 'SECOND SECRET' },
  ];
  const row = llamaCppMod.buildLlamaRuntimeInfo({ props, slots });
  llamaCppAssertInfoRow(row);
  assert.equal(row.notes, 'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot');
  assert.equal('balance_count' in row.capacity, false);
  assert.equal(row.capacity.balance_count, undefined);
  assert.equal('balance_unit_label' in row.capacity, false);
  assert.equal('limit_label' in row.capacity, false);

  const blob = [row.notes, row.capacity.limit_label, JSON.stringify(row.capacity), JSON.stringify(row)].join('\n');
  for (const forbidden of ['SECRET PROMPT', 'SECOND SECRET', 'GENERATED SECRET', 'C:/private', 'secret-model.gguf', 'model_path']) {
    assert.ok(!blob.includes(forbidden), `leaked ${forbidden}`);
  }

  const enriched = enrichBucket(row);
  assert.equal(bucketStatus(enriched), 'info');
  assert.equal(enriched.waste_risk, 'NONE');
  assert.equal(enriched.routing_priority, PRIORITY.INFO_ONLY);
  assert.equal(enriched.waste_score, 0);
  const eligible = nextPickEligible(llamaCppSpecFor(card), [enriched]);
  assert.equal(eligible(enriched), false);
  assert.equal(pickTopRecommendation([enriched], eligible), undefined);
  assert.equal(accountHasHeadroom(card, [enriched]), false);
  assert.equal(usableBackup(enriched), false);
  assert.equal(providerAvailability(card, [enriched]), 'info');
  llamaCppAssertStateSchema(card, [row]);
});

test('llama-cpp: buildLlamaRuntimeInfo sleeping, strict slot booleans and model_alias fallback', () => {
  const sleeping = llamaCppMod.buildLlamaRuntimeInfo({
    props: llamaCppProps({ is_sleeping: true }),
    slots: [{ is_processing: true }, { is_processing: false }],
  });
  llamaCppAssertInfoRow(sleeping);
  assert.equal(sleeping.notes, 'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot · sleeping');

  const fallbackAlias = llamaCppMod.buildLlamaRuntimeInfo({
    props: llamaCppProps({ model_alias: '   ' }),
    slots: [
      { is_processing: 'true', prompt: 'SECRET PROMPT' },
      { is_processing: true },
    ],
  });
  assert.equal(fallbackAlias.notes, 'ready · model model loaded · 1/2 slots busy · n_ctx 4096/slot');
  assert.ok(!fallbackAlias.notes.includes('SECRET PROMPT'));

  const emptyProps = llamaCppMod.buildLlamaRuntimeInfo({ props: null });
  llamaCppAssertInfoRow(emptyProps);
  assert.equal(emptyProps.notes, 'ready · model model loaded');
  assert.doesNotThrow(() =>
    llamaCppMod.buildLlamaRuntimeInfo(Symbol('x') as unknown as { props: unknown }),
  );
});

test('llama-cpp: buildLlamaRuntimeInfo matrix 3 disabled endpoints use total_slots without fabricating busy', () => {
  const props = {
    model_alias: 'qwen-local',
    total_slots: 4,
    default_generation_settings: { n_ctx: 8192 },
    endpoint_slots: false,
    endpoint_metrics: false,
    is_sleeping: false,
  };
  const row = llamaCppMod.buildLlamaRuntimeInfo({ props, slots: undefined, metrics: undefined });
  llamaCppAssertInfoRow(row);
  assert.equal(row.notes, 'ready · model qwen-local · 4 total slots · n_ctx 8192/slot');
  assert.ok(row.notes.includes('4') && row.notes.includes('8192'));
  assert.ok(!row.notes.includes('slots busy'), 'busy count must not be fabricated when slots omitted');
  assert.ok(!row.notes.includes('0/4'));

  const sleepingRow = llamaCppMod.buildLlamaRuntimeInfo({ props: { ...props, is_sleeping: true } });
  assert.ok(/sleeping/i.test(sleepingRow.notes ?? ''));
  assert.equal(sleepingRow.notes, 'ready · model qwen-local · 4 total slots · n_ctx 8192/slot · sleeping');

  const deferred = llamaCppMod.buildLlamaRuntimeInfo({
    props,
    metrics: { 'llamacpp:requests_deferred': 3, requests_deferred: 99 },
  });
  assert.ok(deferred.notes?.endsWith(' · requests_deferred 3'));
  const zeroDeferred = llamaCppMod.buildLlamaRuntimeInfo({
    props,
    metrics: { 'llamacpp:requests_deferred': 0 },
  });
  assert.ok(zeroDeferred.notes?.endsWith(' · requests_deferred 0'));
  const negativeDeferred = llamaCppMod.buildLlamaRuntimeInfo({
    props,
    metrics: { 'llamacpp:requests_deferred': -1 },
  });
  assert.ok(!negativeDeferred.notes?.includes('requests_deferred'));
});

test('llama-cpp: scrapeLlamaCpp default port 9931, endpoint flag gating and no query params', async () => {
  const card = llamaCppTestCard();
  const routed1 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(llamaCppProps()), { status: 200 });
    if (path === '/slots') return new Response(JSON.stringify([{ is_processing: true }]), { status: 200 });
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res1 = await llamaCppMod.scrapeLlamaCpp({ fetch: routed1.fetchFn, env: {} });
  llamaCppAssertInfoRow(res1[0]);
  assert.equal(res1.length, 1);
  assert.deepEqual(routed1.calls.map((c) => c.url), [
    'http://127.0.0.1:9931/health',
    'http://127.0.0.1:9931/props',
    'http://127.0.0.1:9931/slots',
  ]);
  for (const c of routed1.calls) {
    assert.equal(c.init?.method, 'GET');
    assert.equal(c.init?.redirect, 'manual');
    assert.ok(c.init?.signal);
    assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
    assert.equal(new URL(c.url).search, '');
    assert.ok(!c.url.includes('fail_on_no_slot'));
  }
  llamaCppAssertStateSchema(card, res1);

  const spy2 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') {
      return new Response(JSON.stringify(llamaCppProps({ endpoint_slots: false, endpoint_metrics: true })), { status: 200 });
    }
    if (path === '/metrics') {
      return new Response('llamacpp:requests_deferred 4\n', { status: 200, headers: { 'content-type': 'text/plain' } });
    }
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res2 = await llamaCppMod.scrapeLlamaCpp({ fetch: spy2.fetchFn, env: {} });
  llamaCppAssertInfoRow(res2[0]);
  assert.deepEqual(spy2.calls.map((c) => c.url), [
    'http://127.0.0.1:9931/health',
    'http://127.0.0.1:9931/props',
    'http://127.0.0.1:9931/metrics',
  ]);
  assert.ok(res2[0].notes?.includes('requests_deferred 4'));

  const omittedFlags = llamaCppProps();
  delete omittedFlags.endpoint_slots;
  delete omittedFlags.endpoint_metrics;
  const spy3 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(omittedFlags), { status: 200 });
    if (path === '/slots') return new Response('[]', { status: 200 });
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res3 = await llamaCppMod.scrapeLlamaCpp({ fetch: spy3.fetchFn, env: {} });
  llamaCppAssertInfoRow(res3[0]);
  assert.deepEqual(spy3.calls.map((c) => new URL(c.url).pathname), ['/health', '/props', '/slots']);
});

test('llama-cpp: scrapeLlamaCpp LLAMA_CPP_BASE_URL override slash strip, 501 tolerance and plain-text metrics', async () => {
  const propsBoth = llamaCppProps({ endpoint_slots: true, endpoint_metrics: true });
  const both501 = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path === '/slots') return new Response('slots disabled', { status: 501 });
    if (path === '/metrics') return new Response('metrics disabled', { status: 501 });
    throw new Error(`unexpected fetch path ${path}`);
  });
  const res501 = await llamaCppMod.scrapeLlamaCpp({
    fetch: both501.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  assert.equal(res501.length, 1);
  llamaCppAssertInfoRow(res501[0]);
  assert.equal(res501[0].notes, 'ready · model qwen-local · 2 total slots · n_ctx 4096/slot');
  assert.deepEqual(both501.calls.map((c) => c.url), [
    'http://127.0.0.1:8080/health',
    'http://127.0.0.1:8080/props',
    'http://127.0.0.1:8080/slots',
    'http://127.0.0.1:8080/metrics',
  ]);
  for (const c of both501.calls) {
    assert.ok(!c.url.includes('fail_on_no_slot'));
    assert.equal(new URL(c.url).search, '');
    assert.equal(c.init?.method, 'GET');
    assert.equal(c.init?.redirect, 'manual');
  }

  const slots501PromOk = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path === '/slots') return new Response('no slots endpoint', { status: 501 });
    if (path === '/metrics') {
      return new Response('# TYPE llamacpp:requests_deferred gauge\nllamacpp:requests_deferred 3\n', {
        status: 200,
        headers: { 'content-type': 'text/plain' },
      });
    }
    throw new Error(`unexpected fetch path ${path}`);
  });
  const resPlain = await llamaCppMod.scrapeLlamaCpp({
    fetch: slots501PromOk.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  llamaCppAssertInfoRow(resPlain[0]);
  assert.equal(resPlain[0].notes, 'ready · model qwen-local · 2 total slots · n_ctx 4096/slot · requests_deferred 3');

  const flakySub = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path === '/slots') return new Response('{"not":"an array"}', { status: 200 });
    throw new Error('metrics socket reset');
  });
  const resFlaky = await llamaCppMod.scrapeLlamaCpp({
    fetch: flakySub.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  llamaCppAssertInfoRow(resFlaky[0]);
  assert.equal(resFlaky[0].notes, 'ready · model qwen-local · 2 total slots · n_ctx 4096/slot');

  const subPathCalls: string[] = [];
  const subPath = llamaCppFetchSpy((url) => {
    subPathCalls.push(url);
    const path = new URL(url).pathname;
    if (path.endsWith('/health')) return new Response('ok', { status: 200 });
    if (path.endsWith('/props')) return new Response(JSON.stringify(propsBoth), { status: 200 });
    if (path.endsWith('/slots')) return new Response('[]', { status: 200 });
    if (path.endsWith('/metrics')) return new Response('llamacpp:requests_deferred 1\n', { status: 200 });
    throw new Error(`unexpected subpath url ${url}`);
  });
  const resSub = await llamaCppMod.scrapeLlamaCpp({
    fetch: subPath.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/custom/llm/' },
  });
  llamaCppAssertInfoRow(resSub[0]);
  assert.deepEqual(subPathCalls, [
    'http://127.0.0.1:8080/custom/llm/health',
    'http://127.0.0.1:8080/custom/llm/props',
    'http://127.0.0.1:8080/custom/llm/slots',
    'http://127.0.0.1:8080/custom/llm/metrics',
  ]);
});

test('llama-cpp: scrapeLlamaCpp API key precedence, header scoping and zero key leakage', async () => {
  const propsAll = llamaCppProps({ endpoint_slots: true, endpoint_metrics: true });
  const respondAll = (url: string): Response => {
    const path = new URL(url).pathname;
    if (path.endsWith('/health')) return new Response('{"status":"ok"}', { status: 200 });
    if (path.endsWith('/props')) return new Response(JSON.stringify(propsAll), { status: 200 });
    if (path.endsWith('/slots')) return new Response('[{"is_processing":true}]', { status: 200 });
    if (path.endsWith('/metrics')) return new Response('llamacpp:requests_deferred 2\n', { status: 200 });
    throw new Error(`unexpected url ${url}`);
  };

  const bothSpy = llamaCppFetchSpy((url) => respondAll(url));
  const bothRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: bothSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA, LLAMA_API_KEY: llamaCppKeyB },
  });
  llamaCppAssertInfoRow(bothRes[0]);
  for (const c of bothSpy.calls) {
    const path = new URL(c.url).pathname;
    if (path === '/health') {
      assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
      assert.equal('Authorization' in ((c.init?.headers as Record<string, string>) ?? {}), false);
    } else {
      assert.equal(llamaCppHeader(c.init, 'Authorization'), 'Bearer ' + llamaCppKeyA);
      assert.ok(llamaCppHeader(c.init, 'Authorization')?.includes(llamaCppKeyB) === false);
    }
    assert.ok(!c.url.includes(llamaCppKeyA));
    assert.ok(!c.url.includes(llamaCppKeyB));
  }
  const bothOut = JSON.stringify(bothRes);
  assert.ok(!bothOut.includes(llamaCppKeyA) && !bothOut.includes(llamaCppKeyB));

  const fallbackSpy = llamaCppFetchSpy((url) => respondAll(url));
  const fallbackRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: fallbackSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: '   ', LLAMA_API_KEY: llamaCppKeyB },
  });
  llamaCppAssertInfoRow(fallbackRes[0]);
  for (const c of fallbackSpy.calls) {
    const path = new URL(c.url).pathname;
    if (path === '/health') assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
    else assert.equal(llamaCppHeader(c.init, 'Authorization'), 'Bearer ' + llamaCppKeyB);
    assert.ok(!c.url.includes(llamaCppKeyB));
  }

  const noKeySpy = llamaCppFetchSpy((url) => respondAll(url));
  const noKeyRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: noKeySpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: '', LLAMA_API_KEY: '   ' },
  });
  llamaCppAssertInfoRow(noKeyRes[0]);
  for (const c of noKeySpy.calls) {
    assert.equal(llamaCppHeader(c.init, 'Authorization'), undefined);
    assert.equal('Authorization' in ((c.init?.headers as Record<string, string>) ?? {}), false);
  }

  const echo401Spy = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    return new Response(`{"error":{"message":"Invalid API Key ${llamaCppKeyA}"}}`, { status: 401 });
  });
  const echo401 = await llamaCppMod.scrapeLlamaCpp({
    fetch: echo401Spy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
  });
  llamaCppAssertUnavailable(echo401, 'invalid API key — set LLAMA_CPP_API_KEY');
  assert.ok(!JSON.stringify(echo401).includes(llamaCppKeyA));
});

test('llama-cpp: scrapeLlamaCpp invalid or credential-bearing LLAMA_CPP_BASE_URL makes zero fetches', async () => {
  const card = llamaCppTestCard();
  const badBases = [
    'not a url',
    'ftp://127.0.0.1:9931',
    'javascript:alert(1)',
    'http://127.0.0.1:9931?x=1',
    'http://127.0.0.1:9931/#frag',
    `http://user:${llamaCppKeyA}@127.0.0.1:9931`,
  ];
  for (const bad of badBases) {
    const spy = llamaCppFetchSpy(() => new Response('ok', { status: 200 }));
    const res = await llamaCppMod.scrapeLlamaCpp({
      fetch: spy.fetchFn,
      env: { LLAMA_CPP_BASE_URL: bad, LLAMA_CPP_API_KEY: llamaCppKeyA },
    });
    llamaCppAssertUnavailable(res, 'LLAMA_CPP_BASE_URL must be a valid http(s) URL without embedded credentials');
    assert.equal(spy.calls.length, 0, `expected 0 fetches for ${bad}`);
    assert.ok(!JSON.stringify(res).includes(llamaCppKeyA));
    assert.deepEqual(reconcileCardWindows(card, res), res);
    assert.equal(reconcileCardWindows(card, res).length, 1);
    llamaCppAssertStateSchema(card, res);
  }

  const blankSpy = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('ok', { status: 200 });
    if (path === '/props') return new Response(JSON.stringify(llamaCppProps()), { status: 200 });
    if (path === '/slots') return new Response('[]', { status: 200 });
    throw new Error(`unexpected path ${path}`);
  });
  const blankRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: blankSpy.fetchFn,
    env: { LLAMA_CPP_BASE_URL: '   ' },
  });
  llamaCppAssertInfoRow(blankRes[0]);
  assert.equal(blankSpy.calls[0]?.url, 'http://127.0.0.1:9931/health');
});

test('llama-cpp: scrapeLlamaCpp health network failure and 503 loading map to exact unavailable reasons', async () => {
  const card = llamaCppTestCard();
  const netSpy = llamaCppFetchSpy(() => {
    throw new Error('connect ECONNREFUSED ' + llamaCppKeyA);
  });
  const netRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: netSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
  });
  llamaCppAssertUnavailable(netRes, 'llama-server unreachable at http://127.0.0.1:9931');
  assert.equal(netSpy.calls.length, 1);
  assert.equal(netSpy.calls[0]?.url, 'http://127.0.0.1:9931/health');
  const netReason = netRes[0].unavailable_reason ?? '';
  assert.ok(netReason.includes('unreachable') && netReason.includes('http://127.0.0.1:9931'));
  assert.ok(!netReason.includes('ECONNREFUSED'));
  assert.ok(!JSON.stringify(netRes).includes(llamaCppKeyA));
  assert.deepEqual(reconcileCardWindows(card, netRes), netRes);
  assert.equal(reconcileCardWindows(card, netRes).length, 1);
  const netFin = llamaCppAssertStateSchema(card, netRes);
  assert.equal(bucketStatus(netFin[0]), 'unavailable');
  assert.equal(nextPickEligible(llamaCppSpecFor(card), netFin)(netFin[0]), false);

  const net8080Spy = llamaCppFetchSpy(async () => {
    throw new Error('fetch failed');
  });
  const net8080 = await llamaCppMod.scrapeLlamaCpp({
    fetch: net8080Spy.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:8080/' },
  });
  llamaCppAssertUnavailable(net8080, 'llama-server unreachable at http://127.0.0.1:8080');
  assert.equal(net8080Spy.calls.length, 1);

  const textFailSpy = llamaCppFetchSpy(() => {
    const res = new Response('ok', { status: 200 });
    res.text = async () => {
      throw new Error('body stream failed ' + llamaCppKeyA);
    };
    return res;
  });
  const textFailRes = await llamaCppMod.scrapeLlamaCpp({
    fetch: textFailSpy.fetchFn,
    env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
  });
  llamaCppAssertUnavailable(textFailRes, 'llama-server unreachable at http://127.0.0.1:9931');
  assert.equal(textFailSpy.calls.length, 1);
  assert.ok(!JSON.stringify(textFailRes).includes(llamaCppKeyA));
  llamaCppAssertStateSchema(card, textFailRes);

  const load503Spy = llamaCppFetchSpy(() =>
    new Response('{"error":{"message":"Loading model","type":"unavailable_error","code":503}}', {
      status: 503,
      headers: { 'content-type': 'application/json' },
    }),
  );
  const load503 = await llamaCppMod.scrapeLlamaCpp({
    fetch: load503Spy.fetchFn,
    env: { LLAMA_CPP_API_KEY: 'llama_wrong_key_CCC' },
  });
  llamaCppAssertUnavailable(load503, 'llama-server loading model');
  assert.equal(load503Spy.calls.length, 1, 'must not fetch /props when /health is 503');
  const loadReason = load503[0].unavailable_reason ?? '';
  assert.ok(/loading/i.test(loadReason));
  assert.ok(!loadReason.includes('API key'));
  assert.ok(!JSON.stringify(load503).includes('llama_wrong_key_CCC'));
  assert.deepEqual(reconcileCardWindows(card, load503), load503);
  assert.equal(reconcileCardWindows(card, load503).length, 1);
  llamaCppAssertStateSchema(card, load503);
});

test('llama-cpp: scrapeLlamaCpp props 401/403, non-JSON, redirect and props network failures stay on declared id', async () => {
  const card = llamaCppTestCard();
  const runPropsCase = async (
    respondProps: (url: string) => Response | Promise<Response>,
  ): Promise<{ res: LlamaCppRawBucket[]; calls: LlamaCppCallRecord[] }> => {
    const spy = llamaCppFetchSpy((url) => {
      const path = new URL(url).pathname;
      if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
      if (path === '/props') return respondProps(url);
      throw new Error(`unexpected extra fetch after failed /props: ${url}`);
    });
    const res = await llamaCppMod.scrapeLlamaCpp({
      fetch: spy.fetchFn,
      env: { LLAMA_CPP_API_KEY: llamaCppKeyA },
    });
    return { res, calls: spy.calls };
  };

  const c401 = await runPropsCase(
    () => new Response(`{"error":{"message":"Invalid API Key ${llamaCppKeyA}"}}`, { status: 401 }),
  );
  llamaCppAssertUnavailable(c401.res, 'invalid API key — set LLAMA_CPP_API_KEY');
  assert.equal(c401.calls.length, 2, '401 on /props must not fetch /slots or /metrics');
  assert.equal(llamaCppHeader(c401.calls[1]?.init, 'Authorization'), 'Bearer ' + llamaCppKeyA);
  assert.ok(c401.res[0].unavailable_reason?.includes('API key'));
  assert.ok(c401.res[0].unavailable_reason?.includes('LLAMA_CPP_API_KEY'));
  assert.ok(!JSON.stringify(c401.res).includes(llamaCppKeyA));
  assert.deepEqual(reconcileCardWindows(card, c401.res), c401.res);
  assert.equal(reconcileCardWindows(card, c401.res).length, 1);
  llamaCppAssertStateSchema(card, c401.res);

  const c403 = await runPropsCase(() => new Response('Forbidden', { status: 403 }));
  llamaCppAssertUnavailable(c403.res, 'invalid API key — set LLAMA_CPP_API_KEY');
  assert.equal(c403.calls.length, 2);

  const cBadJson = await runPropsCase(() => new Response(`not json ${llamaCppKeyA}`, { status: 200 }));
  llamaCppAssertUnavailable(cBadJson.res, 'llama-server /props returned an unexpected response');
  assert.ok(!JSON.stringify(cBadJson.res).includes(llamaCppKeyA));
  llamaCppAssertStateSchema(card, cBadJson.res);

  const cArray = await runPropsCase(() => new Response('[1,2]', { status: 200 }));
  llamaCppAssertUnavailable(cArray.res, 'llama-server /props returned an unexpected response');
  const cNull = await runPropsCase(() => new Response('null', { status: 200 }));
  llamaCppAssertUnavailable(cNull.res, 'llama-server /props returned an unexpected response');

  const cRedirect = await runPropsCase(
    () => new Response('', { status: 302, headers: { location: 'http://127.0.0.1:8080/evil' } }),
  );
  llamaCppAssertUnavailable(cRedirect.res, 'llama-server /props returned an unexpected response');
  assert.equal(cRedirect.calls.length, 2);
  assert.ok(!JSON.stringify(cRedirect.res).includes('8080/evil'));

  const c503 = await runPropsCase(() => new Response('Loading model', { status: 503 }));
  llamaCppAssertUnavailable(c503.res, 'llama-server loading model');
  assert.equal(c503.calls.length, 2);

  const cThrow = await runPropsCase(() => {
    throw new Error(`props socket hang up ${llamaCppKeyA}`);
  });
  llamaCppAssertUnavailable(
    cThrow.res,
    'llama-server unreachable or timed out reading /props at http://127.0.0.1:9931',
  );
  assert.equal(cThrow.calls.length, 2);
  assert.ok(!JSON.stringify(cThrow.res).includes(llamaCppKeyA));
  llamaCppAssertStateSchema(card, cThrow.res);
});

test('llama-cpp: healthy and unavailable results pass StateSchema, single-row reconcile and transport allowlist', async () => {
  const card = llamaCppTestCard();
  const happySpy = llamaCppFetchSpy((url) => {
    const path = new URL(url).pathname;
    if (path === '/health') return new Response('{"status":"ok"}', { status: 200 });
    if (path === '/props') {
      return new Response(JSON.stringify(llamaCppProps({ endpoint_metrics: true })), { status: 200 });
    }
    if (path === '/slots') {
      return new Response(
        JSON.stringify([{ is_processing: true, prompt: 'SECRET PROMPT' }, { is_processing: false }]),
        { status: 200 },
      );
    }
    if (path === '/metrics') {
      return new Response(llamaCppPromFixture, { status: 200, headers: { 'content-type': 'text/plain' } });
    }
    throw new Error(`unexpected url ${url}`);
  });
  const happy = await llamaCppMod.scrapeLlamaCpp({
    fetch: happySpy.fetchFn,
    env: { LLAMA_CPP_BASE_URL: 'http://127.0.0.1:9931' },
  });
  assert.equal(happy.length, 1);
  llamaCppAssertInfoRow(happy[0]);
  assert.equal(happy[0].notes, 'ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot · requests_deferred 3');
  assert.deepEqual(reconcileCardWindows(card, happy), happy);
  assert.equal(reconcileCardWindows(card, happy).length, 1);
  const happyFin = llamaCppAssertStateSchema(card, happy);
  assert.equal(bucketStatus(happyFin[0]), 'info');
  assert.equal(providerAvailability(card, happyFin), 'info');
  assert.equal(nextPickEligible(llamaCppSpecFor(card), happyFin)(happyFin[0]), false);

  assert.ok(llamaCppAllCalls.length >= 50, `expected rich transport coverage, got ${llamaCppAllCalls.length}`);
  const allowedPaths = ['/health', '/props', '/slots', '/metrics'];
  for (const c of llamaCppAllCalls) {
    assert.equal(c.init?.method, 'GET', `non-GET ${c.url}`);
    assert.equal(c.init?.redirect, 'manual', `redirect not manual on ${c.url}`);
    assert.ok(c.init?.signal, `missing abort signal on ${c.url}`);
    assert.equal(new URL(c.url).search, '', `unexpected query string on ${c.url}`);
    let p = new URL(c.url).pathname;
    if (p.startsWith('/custom/llm/')) p = p.slice('/custom/llm'.length);
    assert.ok(allowedPaths.includes(p), `forbidden endpoint path ${p}`);
    assert.ok(!c.url.includes('fail_on_no_slot'));
    assert.ok(!c.url.includes('/models'));
    assert.ok(!c.url.includes('chat/completions'));
    assert.ok(!c.url.includes(llamaCppKeyA) && !c.url.includes(llamaCppKeyB));
    assert.ok(!c.url.includes('llama_wrong_key_CCC'));
  }
});
```

- [ ] **Step 2: Run focused tests to verify RED (brand-new module resolution failure)**

Run from repo root in Git Bash (no other file changed yet — `src/scraper/collect.ts`, `config/cards/llama-cpp.json` and `src/scraper/providers/` untouched):

```bash
npx --no-install tsx --test --test-name-pattern="^llama-cpp:" test/unit.test.ts; echo "exit=$?"
```

Expected RED (verified by planner replay): command prints `exit=1`, error line `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<...>/src/scraper/providers/llama-cpp.js' imported from <...>/test/unit.test.ts` and summary `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` (no `ENOENT` from card JSON and no `SyntaxError`). This module-load failure is the explicitly valid RED for Step 1 of a brand-new scraper file per runbook §5 Stage A line 169 (later tests never rely on module-not-found RED).

- [ ] **Step 3: Write minimal complete implementation, card window, SCRAPERS entry and both count updates**

Apply all FOUR file changes below TOGETHER in Step 3 (module + card JSON + `collect.ts` registration + BOTH `test/unit.test.ts` `Object.keys(SCRAPERS).length` `19`→`20` Edits). Never edit `Object.keys(SCRAPERS).length` alone and never run full `npm test` between `collect.ts` edit and the two count edits.

1. Write the complete new file `src/scraper/providers/llama-cpp.ts` (one `Write`):

Step 3 module file (`src/scraper/providers/llama-cpp.ts`):

```ts
// =============================================================================
// llama.cpp local runtime (llama-cpp) — runtime load via infoBucket, never quota
// =============================================================================
// Endpoints (verified in upstream commit a1798caa4710c4e0a59bdad63f2e8aae69e1b65f):
//   GET /health   public even with --api-key (200 ready, 503 loading pre-auth)
//   GET /props    GET always enabled (--props gates POST only); Bearer if key set
//   GET /slots    only when props.endpoint_slots !== false; 501 when --no-slots
//   GET /metrics  only when props.endpoint_metrics === true; needs --metrics
// llama-server has NO subscription quota, billing cycle or rate-limit window:
// slot occupancy, n_ctx and is_sleeping are runtime load reported through ONE
// infoBucket() (info_only: true, neutral INFO chip, tier_type 'metered' only for
// storage shape, NO percent bar, never next_pick / headroom / backup / alerts).
//
// Raw fetch + res.text() (NOT httpJsonMeta/httpJson): /metrics returns Prometheus
// PLAIN TEXT (httpJson's JSON.parse always throws on it), /health 503 is a JSON
// loading payload that can precede 401 in upstream middleware, and /props errors
// must be classified by numeric res.status without throwing HttpError (whose
// body/url strings we never echo). Each request uses its own AbortController
// HTTP_TIMEOUT_MS timer cleared in inner finally around BOTH doFetch and
// res.text(), method 'GET' and redirect: 'manual' (Bearer never forwarded on 3xx).
//
// /slots query rule: URL is literal `${base}/slots` with ZERO query params. NEVER
// pass fail_on_no_slot — upstream checks non-empty query value, so even
// fail_on_no_slot=0 triggers failure mode (spec line 1469). 501 (or non-array /
// non-200 / throw) on /slots falls back to props.total_slots without failing the
// healthy row; 501 /metrics skips metrics silently (no fabricated usage bars and
// NO 1h/5h/24h rollups from process-lifetime counter deltas in MVP).
//
// Debug/privacy rule: /slots responses can contain prompt/generated strings when
// LLAMA_SERVER_SLOTS_DEBUG is set, and /props carries model_path. Read ONLY slot
// array length + strict is_processing === true booleans, and ONLY model_alias,
// total_slots, default_generation_settings.n_ctx and is_sleeping from props.
// Never read model_path, prompt or generated into notes. Key precedence: trimmed
// non-blank LLAMA_CPP_API_KEY > trimmed non-blank LLAMA_API_KEY, sent ONLY as
// Authorization: Bearer on /props, /slots and /metrics (NEVER /health and NEVER
// in URL query strings). Never log, never echo err.message/body/location, never
// call /models, POST /props or inference/chat endpoints. Card ships shown: false
// and card url link stays http://127.0.0.1:9931/ unless user overrides card.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  infoBucket,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export interface LlamaCppScraperDeps {
  fetch?: typeof globalThis.fetch;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

interface LlamaTextResponse {
  ok: boolean;
  status: number;
  text: string;
}

const LLAMA_CPP_DEFAULT_BASE = 'http://127.0.0.1:9931';
const LLAMA_CPP_LOADING_REASON = 'llama-server loading model';
const LLAMA_CPP_KEY_REASON = 'invalid API key — set LLAMA_CPP_API_KEY';
const LLAMA_CPP_BAD_BASE_REASON =
  'LLAMA_CPP_BASE_URL must be a valid http(s) URL without embedded credentials';
const LLAMA_CPP_PROPS_BAD_REASON = 'llama-server /props returned an unexpected response';

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function llamaCppUnavailable(reason: string): RawBucket {
  return unavailableBucket({
    model_id: 'llama-cpp-runtime',
    provider: 'llama-cpp',
    display_name: 'llama.cpp',
    window_label: 'Runtime status',
    tier_type: 'metered',
    reason,
  });
}

export function parseLlamaPromMetrics(text: string): Record<string, number> {
  try {
    if (typeof text !== 'string') return {};
    const out: Record<string, number> = {};
    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.trim();
      if (!line || line.startsWith('#')) continue;
      const tokens = line.split(/\s+/);
      if (tokens.length < 2) continue;
      const name = tokens[0];
      if (!name.startsWith('llamacpp:') || name.includes('{') || name.includes('}')) continue;
      const value = strictNumber(tokens[1]);
      if (value === undefined || !Number.isFinite(value)) continue;
      out[name] = value;
    }
    return out;
  } catch {
    return {};
  }
}

export function buildLlamaRuntimeInfo(input: {
  props: unknown;
  slots?: unknown;
  metrics?: Record<string, number>;
}): RawBucket {
  try {
    const props = isPlainRecord(input.props) ? input.props : {};
    const aliasRaw = typeof props.model_alias === 'string' ? props.model_alias.trim() : '';
    const alias = aliasRaw || 'model loaded';

    let slotSegment: string | undefined;
    const slotsInput = input.slots;
    if (Array.isArray(slotsInput)) {
      const busy = slotsInput.filter(
        (s) => isPlainRecord(s) && s.is_processing === true,
      ).length;
      slotSegment = `${busy}/${slotsInput.length} slots busy`;
    } else {
      const totalSlots = strictNumber(props.total_slots);
      if (totalSlots !== undefined && totalSlots >= 0) {
        slotSegment = `${totalSlots} total slots`;
      }
    }

    const gen = isPlainRecord(props.default_generation_settings)
      ? props.default_generation_settings
      : {};
    const nCtx = strictNumber(gen.n_ctx);
    const ctxSegment = nCtx !== undefined && nCtx > 0 ? `n_ctx ${nCtx}/slot` : undefined;
    const sleepSegment = props.is_sleeping === true ? 'sleeping' : undefined;

    let deferredSegment: string | undefined;
    const metricsInput = input.metrics;
    if (isPlainRecord(metricsInput)) {
      const deferred = strictNumber(metricsInput['llamacpp:requests_deferred']);
      if (deferred !== undefined && deferred >= 0) {
        deferredSegment = `requests_deferred ${deferred}`;
      }
    }

    const notes = [
      'ready',
      `model ${alias}`,
      slotSegment,
      ctxSegment,
      sleepSegment,
      deferredSegment,
    ]
      .filter((s): s is string => Boolean(s))
      .join(' · ');

    return infoBucket({
      provider: 'llama-cpp',
      model_id: 'llama-cpp-runtime',
      display_name: 'llama.cpp',
      window_label: 'Runtime status',
      notes,
    });
  } catch {
    return infoBucket({
      provider: 'llama-cpp',
      model_id: 'llama-cpp-runtime',
      display_name: 'llama.cpp',
      window_label: 'Runtime status',
      notes: 'ready · model model loaded',
    });
  }
}

export async function scrapeLlamaCpp(deps?: LlamaCppScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const envBase =
      typeof env.LLAMA_CPP_BASE_URL === 'string' ? env.LLAMA_CPP_BASE_URL.trim() : '';
    const base = (envBase || LLAMA_CPP_DEFAULT_BASE).replace(/\/+$/, '');
    let parsedBase: URL;
    try {
      parsedBase = new URL(base);
    } catch {
      return [llamaCppUnavailable(LLAMA_CPP_BAD_BASE_REASON)];
    }
    if (
      (parsedBase.protocol !== 'http:' && parsedBase.protocol !== 'https:') ||
      Boolean(parsedBase.username) ||
      Boolean(parsedBase.password) ||
      Boolean(parsedBase.search) ||
      Boolean(parsedBase.hash)
    ) {
      return [llamaCppUnavailable(LLAMA_CPP_BAD_BASE_REASON)];
    }

    const keyPrimary =
      typeof env.LLAMA_CPP_API_KEY === 'string' ? env.LLAMA_CPP_API_KEY.trim() : '';
    const keyFallback =
      typeof env.LLAMA_API_KEY === 'string' ? env.LLAMA_API_KEY.trim() : '';
    const key = keyPrimary || keyFallback || undefined;

    const headersFor = (path: string): Record<string, string> => {
      if (path === '/health') return { Accept: 'application/json' };
      return {
        Accept: path === '/metrics' ? 'text/plain' : 'application/json',
        ...(key ? { Authorization: 'Bearer ' + key } : {}),
      };
    };

    const doFetch: typeof globalThis.fetch =
      deps?.fetch ?? ((input, init) => globalThis.fetch(input, init));

    const fetchTextOnce = async (
      url: string,
      headers: Record<string, string>,
    ): Promise<LlamaTextResponse> => {
      const ctrl = new AbortController();
      const timer = setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS);
      try {
        const res = await doFetch(url, {
          method: 'GET',
          headers,
          redirect: 'manual',
          signal: ctrl.signal,
        });
        const text = await res.text();
        return { ok: res.ok, status: res.status, text };
      } finally {
        clearTimeout(timer);
      }
    };

    let health: LlamaTextResponse;
    try {
      health = await fetchTextOnce(`${base}/health`, headersFor('/health'));
    } catch {
      return [llamaCppUnavailable(`llama-server unreachable at ${base}`)];
    }
    if (health.status === 503) {
      return [llamaCppUnavailable(LLAMA_CPP_LOADING_REASON)];
    }
    if (!health.ok) {
      return [llamaCppUnavailable(`llama-server health check failed (HTTP ${health.status})`)];
    }

    let propsRes: LlamaTextResponse;
    try {
      propsRes = await fetchTextOnce(`${base}/props`, headersFor('/props'));
    } catch {
      return [
        llamaCppUnavailable(`llama-server unreachable or timed out reading /props at ${base}`),
      ];
    }
    if (propsRes.status === 401 || propsRes.status === 403) {
      return [llamaCppUnavailable(LLAMA_CPP_KEY_REASON)];
    }
    if (propsRes.status === 503) {
      return [llamaCppUnavailable(LLAMA_CPP_LOADING_REASON)];
    }
    if (!propsRes.ok) {
      return [llamaCppUnavailable(LLAMA_CPP_PROPS_BAD_REASON)];
    }

    let propsParsed: unknown;
    try {
      propsParsed = JSON.parse(propsRes.text);
    } catch {
      return [llamaCppUnavailable(LLAMA_CPP_PROPS_BAD_REASON)];
    }
    if (!isPlainRecord(propsParsed)) {
      return [llamaCppUnavailable(LLAMA_CPP_PROPS_BAD_REASON)];
    }

    const input: { props: unknown; slots?: unknown; metrics?: Record<string, number> } = {
      props: propsParsed,
    };
    if (propsParsed.endpoint_slots !== false) {
      try {
        const slotsRes = await fetchTextOnce(`${base}/slots`, headersFor('/slots'));
        if (slotsRes.status === 200) {
          try {
            const parsedSlots: unknown = JSON.parse(slotsRes.text);
            if (Array.isArray(parsedSlots)) input.slots = parsedSlots;
          } catch {}
        }
      } catch {}
    }

    if (propsParsed.endpoint_metrics === true) {
      try {
        const metricsRes = await fetchTextOnce(`${base}/metrics`, headersFor('/metrics'));
        if (metricsRes.status === 200) {
          input.metrics = parseLlamaPromMetrics(metricsRes.text);
        }
      } catch {}
    }

    return [buildLlamaRuntimeInfo(input)];
  } catch {
    return [llamaCppUnavailable('llama-server runtime check failed unexpectedly')];
  }
}
```

2. Full `Write` replacement of `config/cards/llama-cpp.json` (exact 19 original keys + 1 window; `shown: false`, `url` `http://127.0.0.1:9931/`, NO `billing`):

Step 3 card JSON (`config/cards/llama-cpp.json`):

```json
{
  "id": "llama-cpp",
  "label": "llama.cpp",
  "company": "ggml-org",
  "url": "http://127.0.0.1:9931/",
  "website": "https://github.com/ggml-org/llama.cpp",
  "palette": "teal",
  "order": 445,
  "aliases": [
    "llama.cpp",
    "llama-server",
    "llama cpp",
    "llamacpp"
  ],
  "shown": false,
  "windows": [
    {
      "id": "llama-cpp-runtime",
      "label": "Runtime status",
      "kind": "other",
      "tier": "metered",
      "optional": true,
      "display": "note"
    }
  ],
  "usage": {},
  "notes": "Local llama-server runtime — no subscription quota or billing windows; slot/context pressure is runtime load reported as one INFO status note, never quota capacity. Default port is 9931 on current builds; LLAMA_CPP_BASE_URL overrides connection URL at runtime (card url link stays 9931 unless overridden in user card). LLAMA_CPP_API_KEY (LLAMA_API_KEY fallback) matches llama-server --api-key."
}
```

3. Two exact `Edit`s on `src/scraper/collect.ts` (import + `SCRAPERS` entry only — leave all other entries and local `ollama` absence untouched):

Step 3 Edit A1 collect.ts import old_string:

```ts
import { scrapePerplexity } from './providers/perplexity.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
```

Step 3 Edit A1 collect.ts import new_string:

```ts
import { scrapePerplexity } from './providers/perplexity.js';
import { scrapeLlamaCpp } from './providers/llama-cpp.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
```

Step 3 Edit A2 collect.ts SCRAPERS old_string:

```ts
  'perplexity': scrapePerplexity,
};
```

Step 3 Edit A2 collect.ts SCRAPERS new_string:

```ts
  'perplexity': scrapePerplexity,
  'llama-cpp': scrapeLlamaCpp,
};
```

4. Two exact context `Edit`s on `test/unit.test.ts` updating BOTH pre-existing `Object.keys(SCRAPERS).length` assertions from `19` to `20` (line 6443 in gemini-app test and line 7138 in Trae test — both unique context blocks verified in `test/unit.test.ts`; Step 1 only appended after line 7773 so neither context changed):

Step 3 Edit C test SCRAPERS count line 6443 old_string:

```ts
test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.equal(Object.keys(SCRAPERS).length, 19);
```

Step 3 Edit C test SCRAPERS count line 6443 new_string:

```ts
test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.equal(Object.keys(SCRAPERS).length, 20);
```

Step 3 Edit D test SCRAPERS count line 7138 old_string:

```ts
  assert.equal(Object.keys(SCRAPERS).length, 19);
  assert.equal(SCRAPERS['trae'], traeMod.scrapeTrae);
```

Step 3 Edit D test SCRAPERS count line 7138 new_string:

```ts
  assert.equal(Object.keys(SCRAPERS).length, 20);
  assert.equal(SCRAPERS['trae'], traeMod.scrapeTrae);
```

- [ ] **Step 4: Run focused and full tests plus typecheck to verify GREEN**

Run from repo root in Git Bash:

```bash
npx --no-install tsx --test --test-name-pattern="^llama-cpp:" test/unit.test.ts; echo "exit=$?"
npm test; echo "exit=$?"
npm run typecheck; echo "exit=$?"
```

Expected (verified by planner replay): all three commands exit `0` (three `exit=0` lines). Focused run summary: `ℹ tests 12`, `ℹ pass 12`, `ℹ fail 0` (all 12 test titles start with `llama-cpp: `). Full `npm test` summary: `ℹ tests 192`, `ℹ pass 192`, `ℹ fail 0` (`180` baseline + `12` new; proves BOTH pre-existing `SCRAPERS` length assertions now pass at `20`). `npm run typecheck` (`tsc --noEmit`) prints no errors and exits `0`.

If a test fails, fix the implementation (NOT the pinned contract numbers/strings, header sets, reason strings or counts) and re-run this step. Tests make ZERO real network calls (every `scrapeLlamaCpp` call passes an explicit injected `fetch` spy and explicit `env`) and read ONLY shipped `config/cards/llama-cpp.json` via `kiroFs` inside `llamaCppTestCard()` — never hit real `http://127.0.0.1:9931` or `:8080` (all fetch calls are intercepted before any network stack), never read `.env`, `data/state.json` or browser stores.

- [ ] **Step 5: Document `LLAMA_CPP_BASE_URL` and `LLAMA_CPP_API_KEY` in `.env.example`**

In `.env.example` (LF line endings), use `Edit` with the exact full-line `old_string` and `new_string` below (old block verified to occur **exactly once** at lines 200–202). Both variables are written **blank** (`VAR=`) as required by GC 15/GC 17 (blank `LLAMA_CPP_BASE_URL=` means default `http://127.0.0.1:9931`; blank `LLAMA_CPP_API_KEY=` means no key sent unless `LLAMA_API_KEY` fallback is set). Mention `LLAMA_API_KEY` in comments ONLY — do NOT add a third `LLAMA_API_KEY=` placeholder line.

Step 5 .env.example Edit old_string:

```bash
PERPLEXITY_USER_AGENT=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

Step 5 .env.example Edit new_string:

```bash
PERPLEXITY_USER_AGENT=

# --- llama.cpp local runtime (existing hidden card `llama-cpp`, INFO status row) ---
# Runtime load (model alias, busy/total slots, n_ctx, sleeping, deferred count) as ONE
# info_only INFO note row — llama-server has NO subscription quota or billing cycle.
# Never calls inference/chat, /models or POST /props, never computes metrics rollups.
# LLAMA_CPP_BASE_URL: base URL of llama-server (default when blank/omitted:
# http://127.0.0.1:9931 — current builds default to port 9931, though many Docker or
# older examples pass --port 8080; for those set e.g.
# LLAMA_CPP_BASE_URL=http://127.0.0.1:8080). Trailing slashes stripped; must be a
# clean http(s) URL with NO embedded user:pass credentials and NO query/hash (else
# UNAVAILABLE with 0 fetches). Overrides fetch connection URL at runtime ONLY —
# card url link stays http://127.0.0.1:9931/ unless you override the card itself.
LLAMA_CPP_BASE_URL=
# Matches llama-server --api-key (upstream env LLAMA_API_KEY). Trimmed non-blank
# LLAMA_CPP_API_KEY WINS; when blank, scraper falls back to env LLAMA_API_KEY
# (upstream's own env name — set it in OS/.env only if you want that fallback).
# Sent ONLY as `Authorization: Bearer` on /props, /slots and /metrics — NEVER on
# public /health and NEVER in URL query strings. Leave blank when server has no
# --api-key. Key never appears in unavailable reasons or notes.
LLAMA_CPP_API_KEY=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

- [ ] **Step 6: Document llama.cpp in `docs/setup.md` (table row + subsection)**

In `docs/setup.md` apply TWO exact `Edit` replacements. Both `old_string` blocks use complete verbatim lines from `docs/setup.md` and were verified to occur **exactly once** at HEAD `8aacd11` (and remain unique after Step 6 Edit 1 — they touch disjoint regions). Do NOT touch pre-existing `sk-ant-sid` example lines 49 and 75.

Step 6 Edit 1 old_string:

```markdown
| `perplexity` | Perplexity | Consumer web remaining query counts (Pro Search, Deep Research, Labs, Agentic Research) as `INFO` count rows — no denominators or reset countdowns (hidden card, `shown: false`) | `PERPLEXITY_SESSION_TOKEN` (session JWT, Bearer — wins over cookie) or `PERPLEXITY_COOKIE` (full Cookie header); optional `PERPLEXITY_USER_AGENT` | `www.perplexity.ai/rest/rate-limit/all` (GET only) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Step 6 Edit 1 new_string:

```markdown
| `perplexity` | Perplexity | Consumer web remaining query counts (Pro Search, Deep Research, Labs, Agentic Research) as `INFO` count rows — no denominators or reset countdowns (hidden card, `shown: false`) | `PERPLEXITY_SESSION_TOKEN` (session JWT, Bearer — wins over cookie) or `PERPLEXITY_COOKIE` (full Cookie header); optional `PERPLEXITY_USER_AGENT` | `www.perplexity.ai/rest/rate-limit/all` (GET only) |
| `llama-cpp` | llama.cpp | Local `llama-server` runtime status (model alias, busy/total slots, per-slot `n_ctx`, sleeping flag, deferred requests) as ONE `INFO` note row — no quota bars (hidden card, `shown: false`) | `LLAMA_CPP_API_KEY` (matches `llama-server --api-key`, Bearer on `/props`/`/slots`/`/metrics` only) with `LLAMA_API_KEY` fallback; optional `LLAMA_CPP_BASE_URL` connection override (default `http://127.0.0.1:9931`) | local `<LLAMA_CPP_BASE_URL>` `/health` · `/props` · `/slots` · `/metrics` (GET only) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Step 6 Edit 2 old_string:

```markdown
you want it on the dashboard.

### Qwen — no public quota endpoint
```

Step 6 Edit 2 new_string:

```markdown
you want it on the dashboard.

### llama.cpp — local runtime status (`llama-cpp`)

The existing llama.cpp card (`id: "llama-cpp"`, `label: "llama.cpp"`, ships
`shown: false`, `url` `http://127.0.0.1:9931/`) is **local runtime status, not
subscription quota**: `llama-server` has no billing cycle, credit wallet or native
rate-limit window, and slot/KV occupancy is runtime pressure. The scraper emits
**one** `infoBucket()` row with `info_only: true` and `tier_type: "metered"` (storage
tier only — declared window `llama-cpp-runtime`, `"label": "Runtime status"`,
`"kind": "other"`, `"tier": "metered"`, `"optional": true`, `"display": "note"`):

- It carries **no `balance_count`** and **no percent bar**: all status is textual in
  `notes` — e.g. `ready · model qwen-local · 1/2 slots busy · n_ctx 4096/slot` plus
  `· sleeping` when `is_sleeping === true` and `· requests_deferred 3` when metrics
  are fetched and report `llamacpp:requests_deferred >= 0`. When `/slots` was not
  fetched or failed, the slot segment falls back to `<N> total slots` from
  `props.total_slots` and **never fabricates `0/N slots busy`**.
- UI `WindowRow` checks `isUnavailable` first and `info_only` before `display`, so
  with no `balance_count` it renders `notes` directly under a neutral **`INFO`**
  chip; text renderer `rowFor` does the same with `INFO` status. After downstream
  `enrichBucket` the row has `waste_risk: 'NONE'`, `routing_priority` 1000
  (`PRIORITY.INFO_ONLY`) and never wins `next_pick` (`nextPickEligible` false),
  never counts in `accountHasHeadroom`, never counts as paid backup or metered
  capacity, and never fires threshold alerts. `providerAvailability` reports
  `'info'` on a healthy runtime row.

**Start `llama-server` and flags:**

- Default port on current llama.cpp builds is **`9931`** (`common/common.h`
  `port = 9931`), **not** `8080` — many Docker compose or older examples pass
  `--port 8080`. Point LLMQuota at the port with `LLAMA_CPP_BASE_URL` (for example
  `LLAMA_CPP_BASE_URL=http://127.0.0.1:8080` when started with `--port 8080`).
- `--api-key <key>` (or upstream `LLAMA_API_KEY` env when launching `llama-server`)
  protects `/props`, `/slots` and `/metrics`; **`/health` is public even with
  `--api-key`** and its 503 loading response comes from pre-routing middleware
  before auth.
- **`--metrics` is optional:** without it `props.endpoint_metrics` is `false` (or
  `GET /metrics` returns `501`), so `/metrics` is not fetched / its `501` is skipped
  silently and the runtime row is still healthy without `requests_deferred`.
- **`--no-slots` is optional:** without `/slots` enabled, `props.endpoint_slots`
  is `false` (so `/slots` is not requested) or `/slots` returns `501` (treated as
  slots unavailable for that scrape, not a server failure). `--props` gates
  **POST** `/props` only — this scraper always sends **`GET`** `/props`.

**Connection URL and API key env (`.env`):**

- `LLAMA_CPP_BASE_URL` (blank default `http://127.0.0.1:9931`): overrides the fetch
  base URL at runtime; trailing slashes are stripped (`http://127.0.0.1:8080/` →
  `http://127.0.0.1:8080`). Must be a clean `http:` or `https:` URL with **no
  embedded `user:pass` credentials** and **no query or hash** — invalid values
  return UNAVAILABLE with reason `LLAMA_CPP_BASE_URL must be a valid http(s) URL
  without embedded credentials` and **0 HTTP calls** (userinfo rejection also
  prevents passwords leaking into the `unreachable at <base>` reason). It
  **controls connection only**: the card header chip / footer console link (`url`)
  stays `http://127.0.0.1:9931/` unless you override the card itself (Cards view /
  user card override). Requests use `redirect: 'manual'` so Bearer headers are
  never forwarded to a redirect target.
- `LLAMA_CPP_API_KEY` (blank by default): paste the key matching `llama-server
  --api-key`. Trimmed non-blank `LLAMA_CPP_API_KEY` **wins**; when blank it falls
  back to trimmed non-blank `LLAMA_API_KEY` (upstream `llama-server` env name). When
  a key is set it is sent ONLY as `Authorization: Bearer <key>` on `/props`,
  `/slots` and `/metrics` — **never** on `/health` and **never** in URL query
  strings. When neither is set `Authorization` is omitted entirely.

**Probe flow, tolerances and failure reasons:**

1. `GET <base>/health` (headers `Accept: application/json` only, 1 attempt, per-request
   `HTTP_TIMEOUT_MS` `AbortController` timer cleared in `finally` around fetch and
   body read): fetch throw/timeout/body-read failure → UNAVAILABLE reason
   `llama-server unreachable at <base>` (1 fetch call, `/props` not attempted);
   HTTP `503` → UNAVAILABLE reason `llama-server loading model` (1 fetch call —
   NOT an API-key error even when a wrong key is configured); other non-2xx →
   `llama-server health check failed (HTTP <status>)`. Any 2xx health response is
   accepted as ready.
2. `GET <base>/props`: 401 or 403 → UNAVAILABLE reason `invalid API key — set
   LLAMA_CPP_API_KEY` (exact upstream auth guidance string; never contains the
   submitted key or body text); 503 → `llama-server loading model`; other non-2xx
   (including 3xx manual redirects), non-JSON body or non-object JSON →
   `llama-server /props returned an unexpected response`. No `/slots` or `/metrics`
   call is made when `/props` fails.
3. `GET <base>/slots` **only when `props.endpoint_slots !== false`** (`undefined`
   counts as enabled, matching upstream default) — URL is literally
   `<base>/slots` with **no query string at all**. NEVER passes `fail_on_no_slot`:
   upstream checks non-empty query value, so even `fail_on_no_slot=0` triggers
   failure mode. HTTP `501`, other non-200, invalid/non-array JSON or network
   failure → `slots` treated as unknown for this scrape (healthy row still
   returned using `props.total_slots`).
4. `GET <base>/metrics` **only when `props.endpoint_metrics === true`** (omitted or
   `false` → never requested) — fetched as plain text via `res.text()` (NEVER
   `httpJsonMeta`/`JSON.parse` because Prometheus format is `llamacpp:...` text,
   not JSON). Only HTTP 200 plain text is parsed: `parseLlamaPromMetrics` keeps
   label-free `llamacpp:` series (ignores `#` comments, `{...}` labeled lines and
   non-finite values), and `requests_deferred` is read from
   `'llamacpp:requests_deferred'`. HTTP `501` or fetch failure skips metrics
   silently while keeping the healthy runtime row.

All failure rows are `unavailableBucket` on the **declared** `llama-cpp-runtime`
window id (`tier_type: "metered"`, `window_label: "Runtime status"`), so
`reconcileCardWindows` returns the single row unchanged (length 1, never a
duplicate UNAVAILABLE row) and the UI renders `unavailable_reason` cleanly in its
`isUnavailable` branch. Failure strings never include response bodies, `location`
headers or `err.message`, and the module never logs credentials or errors.

**MVP scope cuts and safety:** never fetches `/models` or `/v1/models` (so
router-mode child-model `status.value` is out of MVP — non-router mode is the
supported target; in router mode `/health` 200 with an unloaded child is not
probed further), never calls `POST /props`, and **NEVER calls `/v1/chat/completions`
or any inference/chat endpoint** (burns tokens / mutates KV cache). Slot
`prompt`/`generated` strings (present only with `LLAMA_SERVER_SLOTS_DEBUG`) and
`props.model_path`/`model_ftype` paths are **never read or persisted** — `notes`
uses only `model_alias` (fallback `'model loaded'`), slot busy/total numbers,
`n_ctx`, `is_sleeping` and `requests_deferred`. Cumulative `/metrics` counters and
between-scrape throughput gauges are never converted into 1h/5h/24h historical
rollups or `used_pct` bars. Show the hidden card from the Cards view (or user card
override `"shown": true`) when running a local `llama-server`.

### Qwen — no public quota endpoint
```

- [ ] **Step 7: Update `AGENTS.md` llama.cpp provider quirk bullet (full-line anchors, concise, no test-process details)**

In `AGENTS.md` under `### Provider quirks that must not regress`, insert the new concise 19-line llama.cpp bullet immediately after the Perplexity bullet (ends at line 408) and immediately before the Claude 429 bullet (starts at line 409). Use `Edit` with the exact full-line `old_string` and `new_string` below (2 complete verbatim lines, verified to occur **exactly once** in `AGENTS.md`). Do NOT touch the Perplexity bullet body, Ollama bullet above or `info_only` data-contract bullet. Bullet contains only durable behavior/endpoint invariants — no `SCRAPERS` counts or test-process numbers.

Step 7 AGENTS.md Edit old_string:

```markdown
  `parsePerplexityRateLimits` and `scrapePerplexity` plus type-only `PerplexityScraperDeps`).
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

Step 7 AGENTS.md Edit new_string:

```markdown
  `parsePerplexityRateLimits` and `scrapePerplexity` plus type-only `PerplexityScraperDeps`).
- **llama.cpp (`llama-cpp`) reports local runtime load as ONE `infoBucket` `info_only` row on declared `llama-cpp-runtime` — never quota or inference.**
  Default base `http://127.0.0.1:9931` (`9931` not `8080` on current builds); trimmed `LLAMA_CPP_BASE_URL`
  overrides fetch base only (strip trailing `/`; `http(s)` only, NO userinfo/query/hash else 0-fetch
  unavailable; card `shown: false` and `url` `http://127.0.0.1:9931/` unchanged). Raw `deps.fetch` +
  `res.text()`, NEVER `httpJsonMeta` (`/metrics` is Prometheus text); `GET` + `redirect: 'manual'` with
  per-request `HTTP_TIMEOUT_MS` `AbortController` cleared in `finally` around BOTH fetch and text read.
  Key = non-blank trimmed `LLAMA_CPP_API_KEY` else `LLAMA_API_KEY` as Bearer ONLY on `/props`/`/slots`/
  `/metrics` (never `/health` or URL). Probe `/health` → `/props` → `/slots` (`props.endpoint_slots !== false`)
  and `/metrics` ONLY when `props.endpoint_metrics === true`; `/slots` URL literal `${base}/slots` with
  ZERO query params (`fail_on_no_slot` never passed — even `=0` fails upstream). NEVER `/models`/`/v1/models`,
  POST `/props` or chat/inference calls. `501`/failure on `/slots` or `/metrics` tolerated (slots fall back
  to finite `props.total_slots`, never fabricate `0/N` busy; metrics skipped silently). Unavailable rows
  use `unavailableBucket` (`tier_type: 'metered'`, no `info_only`) on DECLARED `llama-cpp-runtime` so
  `reconcileCardWindows` keeps 1 row: `/health` fetch fail → `` `llama-server unreachable at ${base}` ``;
  `/health` (1 call only) or `/props` 503 → `'llama-server loading model'`; `/props` 401/403 →
  `'invalid API key — set LLAMA_CPP_API_KEY'`. Pure textual `notes` (`ready`, `model <alias>`, slot segment,
  `n_ctx <n>/slot`, `sleeping`, `requests_deferred <n>` from metrics key `'llamacpp:requests_deferred'`)
  renders on `info_only` branch with `INFO` chip, never `next_pick`, never reads `prompt`/`generated`/
  `model_path` or computes metrics rollups; never logs or echoes body/`err.message`/key.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

- [ ] **Step 8: Run all task verification gates and check touched files**

Run every gate from repo root in Git Bash:

```bash
npx --no-install tsx --test --test-name-pattern="^llama-cpp:" test/unit.test.ts; echo "exit=$?"
npm test; echo "exit=$?"
npm run typecheck; echo "exit=$?"
npm run cards:check; echo "exit=$?"
ls config/cards/*.json | wc -l
grep -n "Object.keys(SCRAPERS)" test/unit.test.ts
git status --short
```

Expected results (clean execution worktree without gitignored `data/` overrides):
- Focused tests: `ℹ tests 12`, `ℹ pass 12`, `ℹ fail 0`, `exit=0`. Full `npm test`: `ℹ tests 192`, `ℹ pass 192`, `ℹ fail 0`, `exit=0`. `npm run typecheck`: no errors, `exit=0`.
- `npm run cards:check`: `exit=0`, output contains `cards: 47 (6 shown)` in a clean checkout (on this machine's main checkout with gitignored `data/cards/github-copilot.json` override it prints `cards: 47 (7 shown)` — accept `cards: 47 (...)` prefix), contains the EXACT line `  tmpl  llama-cpp      llama.cpp           1w  shipped` (1 declared window, `llama-cpp` remains hidden template, source `shipped`), ends with `cards:check OK`, and prints **ZERO `warn` lines** in a clean archive without `data/state.json` (`tier: "metered"` + `display: "note"` does NOT trigger `cards-check.ts`'s `metered` + `percent` warning, and hidden card is not cross-checked against `state.json`). `ls config/cards/*.json | wc -l` prints `47` (no new card file added).
- `grep -n "Object.keys(SCRAPERS)" test/unit.test.ts` prints **exactly 2 lines**, at line numbers `6443` and `7138`, and BOTH are `assert.equal(Object.keys(SCRAPERS).length, 20);` — zero `19` left, zero extra `Object.keys(SCRAPERS)` checks in appended tests.
- `git status --short` shows ONLY these **7 deliverable paths** — 6 unstaged-modified tracked files (` M `) followed by 1 untracked new file (`?? `), in this exact output order (verified in temp git replay):

```text
 M .env.example
 M AGENTS.md
 M config/cards/llama-cpp.json
 M docs/setup.md
 M src/scraper/collect.ts
 M test/unit.test.ts
?? src/scraper/providers/llama-cpp.ts
```

  (Gitignored `.superpowers/`, `data/` or `.env` files are not shown by default `git status --short` and must never be staged. Do NOT touch `docs/cards.md`, `package.json`, `README.md`, `dist-ui/` or `src/ui/**` — no `ui:build` needed. If any other non-ignored file was modified or created by a command, clean up ONLY your own accidental artifact — never touch others' files.)
- In the implementer task report, explicitly note (a) all 7 deliverables and commit SHA after Step 9, and (b) that `docs/cards.md` still lists `llama.cpp (llama-cpp)` in its local-runtimes no-scraper row (and `Trae`/`Perplexity` in its coding no-scraper row) with stale `17`/`30` counts and `"windows": []` claim — intentionally left for the controller's dedicated `docs(cards)` sweep right after WP-09 (after Task 21 true counts are 20 scraper-backed / 27 no-scraper templates at 47 cards).

- [ ] **Step 9: Pre-commit secret scans, stage 7 explicit paths, and commit**

Run the added-lines-only secret scan on the **6 modified tracked files** (NEVER run raw `grep sk-ant-sid docs/setup.md`, which hits pre-existing untouched Claude example lines 49 and 75) and the full-file secret scan on the **1 new module file**:

```bash
git diff HEAD -U0 -- src/scraper/collect.ts config/cards/llama-cpp.json test/unit.test.ts .env.example docs/setup.md AGENTS.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/llama-cpp.ts; echo "exit=$?"
```

Expected: BOTH commands print `exit=1` with NO matched lines above them (grep exit 1 = zero token-pattern matches). If either prints `exit=0` with a matched line, STOP and remove the accidental secret-shaped string from OUR added lines before staging — never touch pre-existing Claude lines.

Stage ONLY the 7 explicit deliverable paths, verify the staged set and commit (no push, no service restart, no `git add .`, no `git add -A`):

```bash
git add src/scraper/providers/llama-cpp.ts src/scraper/collect.ts config/cards/llama-cpp.json test/unit.test.ts .env.example docs/setup.md AGENTS.md
git diff --cached --name-only
git commit -m "feat(llama-cpp): add local runtime info scraper and card window"
git status --short
git log -1 --stat
```

Expected: `git diff --cached --name-only` before commit lists exactly these 7 paths (sorted):

```text
.env.example
AGENTS.md
config/cards/llama-cpp.json
docs/setup.md
src/scraper/collect.ts
src/scraper/providers/llama-cpp.ts
test/unit.test.ts
```

After commit: `git status --short` prints nothing (clean working tree apart from ignored files); `git log -1 --stat` shows 1 commit with 7 changed files (1 new `llama-cpp.ts`, 6 modified), zero `dist-ui/` or `docs/cards.md` files, and commit message `feat(llama-cpp): add local runtime info scraper and card window`. Do NOT push.
