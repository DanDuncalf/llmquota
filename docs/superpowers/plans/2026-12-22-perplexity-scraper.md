# Perplexity Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the existing hidden Perplexity card `perplexity` (ships `shown: false`, keeps `url` `https://www.perplexity.ai/settings/account`) a real read-only consumer query-count scraper `src/scraper/providers/perplexity.ts` over ONE `GET https://www.perplexity.ai/rest/rate-limit/all` endpoint, reporting `remaining_pro`/`remaining_research`/`remaining_labs`/`remaining_agentic_research` as non-negative `infoBucket` `info_only` query-count rows (neutral `INFO` chip, `queries` unit, no percent bars, denominators or reset countdowns fabricated) with 4 declared optional `display: "note"` windows, lone undeclared `perplexity-usage` failure placeholder, fixed non-secret failure strings, Bearer-token precedence over cookie, **10** deterministic unit tests covering all 6 WP-08 matrix items plus secret-reflection and schema/render checks, `SCRAPERS['perplexity']` registration (18 → 19 keys with BOTH pre-existing length assertions updated), and truthful `.env.example` / `docs/setup.md` / `AGENTS.md` / card-notes updates in ONE commit across 7 files.

**Architecture:** One self-contained module `src/scraper/providers/perplexity.ts` exports pure `parsePerplexityRateLimits(payload: unknown): RawBucket[]` and never-throwing `scrapePerplexity(deps?: PerplexityScraperDeps): Promise<RawBucket[]>` (plus type-only `PerplexityScraperDeps` — exactly 2 runtime exports). The pure mapper validates the 4 mapped `remaining_*` fields via `strictNumber` with `n !== undefined && n >= 0` and emits `infoBucket` rows in fixed `[pro, research, labs, agentic]` order (or `[]` when all four are missing/invalid); wrapper maps `[]` to ONE undeclared `perplexity-usage` `unavailableBucket`. Wrapper uses raw `deps.fetch` + `res.text()` (never `httpJsonMeta`) so it sees `status`, `cf-mitigated` header and HTML challenge markers before `JSON.parse`, with `redirect: 'manual'`, `HTTP_TIMEOUT_MS` `AbortController` cleared in `finally` around both fetch and text read, and outer `try/catch`. Enrichment/gating stay downstream in `finalizeBuckets()`. Tests append to `test/unit.test.ts` reusing already-bound identifiers and inject both `fetch` and `env` (zero network calls, zero `.env` or browser-store reads).

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 (`CardSpecSchema`, `StateSchema`), global `fetch`/`Response`/`Headers`/`AbortSignal`/`RequestInit`, `node:fs` via already-bound `kiroFs`, `infoBucket`/`unavailableBucket`/`strictNumber`/`parseRetryAfter`/`HTTP_TIMEOUT_MS` from `src/scraper/providers/base.ts`, `enrichBucket`/`bucketStatus`/`PRIORITY`, `accountHasHeadroom`/`nextPickEligible`/`providerAvailability`/`usableBackup` from `src/lib/availability.ts`.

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

**WP-08 Perplexity consumer-specific global constraints (binding on Task 19):**

- **Exact card identity, 4 optional windows and `shown: false`:** Modify ONLY existing `config/cards/perplexity.json` — keep `id: "perplexity"`, `label: "Perplexity"`, `company: "Perplexity AI"`, `url: "https://www.perplexity.ai/settings/account"`, `website: "https://www.perplexity.ai"`, `palette: "blue"`, `order: 180`, `aliases: ["perplexity", "pplx", "sonar"]`, `"shown": false`, `usage: {}` and NO `billing` key. Replace `"windows": []` with EXACTLY 4 windows (all `"kind": "other"`, `"tier": "metered"`, `"optional": true`, `"display": "note"`): `perplexity-pro` (`label: "Pro Search"`), `perplexity-research` (`label: "Deep Research"`), `perplexity-labs` (`label: "Labs"`), `perplexity-agentic` (`label: "Agentic Research"`). NEVER declare a `perplexity-credits` window. Replace `notes` removing stale `"no usage API"` (new `notes` ≤ 500 chars). `cards:check` stays at **47** cards (no new card JSON file); `tier: "metered"` + `display: "note"` emits **zero** metered+percent `warn` lines. Register ONLY `'perplexity': scrapePerplexity` in `SCRAPERS` (never overwrite or remove any other key).
- **Exact endpoint and MVP forbidden routes:** The ONLY URL ever fetched is literal `'https://www.perplexity.ai/rest/rate-limit/all'` via `method: 'GET'` and `redirect: 'manual'` (1 HTTP attempt per call, never follow 3xx). NEVER call `/rest/billing/credits` (credit units unverified — no credits row/window), NEVER call `/api/user` (no `subscription_tier` plan label — omit `limit_label`), NEVER call `/rest/sse/perplexity_ask` or ANY SSE/chat/inference probe (burns real quota / creates threads), and never map `model_specific_limits`, `free_queries` or `sources.*` in MVP (their presence in fixtures must produce ZERO rows). Never fetch `location` or retry on 401/403/429.
- **Exact public interfaces and pure parser contract:** Runtime `Object.keys` of `src/scraper/providers/perplexity.ts` are EXACTLY `['parsePerplexityRateLimits', 'scrapePerplexity']` (plus type-only `export interface PerplexityScraperDeps { fetch?: typeof globalThis.fetch; env?: NodeJS.ProcessEnv; nowMs?: () => number }`; NO default export, NO exported constants). `parsePerplexityRateLimits(payload: unknown): RawBucket[]` is pure and never throws (outer `try/catch` → `[]`, plain non-array object only, never calls `Date.now()`, `resetSecondsFrom`, `enrichBucket`, `finalizeBuckets` or `JSON.stringify(payload)`, never emits `unavailableBucket` itself, never mutates `data/state.json`). It maps ONLY `remaining_pro` → `perplexity-pro`, `remaining_research` → `perplexity-research`, `remaining_labs` → `perplexity-labs`, `remaining_agentic_research` → `perplexity-agentic` in fixed order `[pro, research, labs, agentic]` via `strictNumber(raw)` requiring `n !== undefined && n >= 0` (finite numbers and non-blank numeric strings like `'600'` accepted; `''`, whitespace, `null`, booleans, `NaN`, `Infinity`, negative numbers rejected; explicit `0` preserved), each via `infoBucket({ provider: 'perplexity', model_id, display_name: 'Perplexity', window_label: <card label>, balance_count: n, balance_unit_label: 'queries' })` with NO `limit_label`/`notes`/`account`/`last_updated` args (helper stamps its own default `last_updated` — tests assert only `typeof row.last_updated === 'string'`). Returns `[]` ONLY when ALL FOUR mapped fields are missing/invalid — labs-only `remaining_labs: 25` emits its 1 row. Wrapper `scrapePerplexity(deps?: PerplexityScraperDeps): Promise<RawBucket[]>` is zero-arg assignable to `ProviderScraper`, NEVER calls `enrichBucket`/`finalizeBuckets`, NEVER throws, and substitutes ONE lone undeclared `perplexity-usage` `unavailableBucket` when parser returns `[]`.
- **Auth credential precedence and exact header sets:** `env = deps.env ?? process.env` (read inside outer `try`). Trimmed `PERPLEXITY_SESSION_TOKEN` non-blank WINS over cookie: headers are EXACTLY `{ Authorization: 'Bearer ' + tok, Accept: 'application/json', Origin: 'https://www.perplexity.ai', Referer: 'https://www.perplexity.ai/', 'X-App-ApiVersion': '2.18', 'X-App-ApiClient': 'default', 'User-Agent': ua }` — NO `Cookie` key even if cookie is set. Otherwise trimmed `PERPLEXITY_COOKIE` non-blank → same 6 non-auth headers with `Cookie: ck` instead of `Authorization` (NO `Authorization` key). `ua` = trimmed non-blank `env.PERPLEXITY_USER_AGENT` else exact default constant `'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36'`. Credentials are sent ONLY in those headers to the one hardcoded `www.perplexity.ai` URL — never in URLs, never logged, never read from browser cookie stores.
- **Raw `fetch` transport and timeout:** Use `deps.fetch ?? ((input, init) => globalThis.fetch(input, init))` (NEVER `httpJsonMeta`/`httpJson` — `httpJsonMeta` runs `JSON.parse` on 2xx HTML challenge bodies and throws a plain non-`HttpError` Error losing the HTML signal, and on non-2xx stores body text in `HttpError.body`). Set `AbortController` timer `setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS)` and `clearTimeout(timer)` in inner `finally` wrapping BOTH `await doFetch(PERPLEXITY_URL, { method: 'GET', headers, redirect: 'manual', signal: ctrl.signal })` AND `await res.text()`; outer `try/catch` catches every throw/abort/rejection and returns the fixed request-failed placeholder.
- **Exact response-handling order and fixed non-secret reason strings:** Placeholder is ALWAYS `unavailableBucket({ model_id: 'perplexity-usage', provider: 'perplexity', display_name: 'Perplexity', window_label: 'Query limits', tier_type: 'metered', reason })` (NO `info_only`, NO `limit_label`, undeclared `model_id` so `reconcileCardWindows` returns `delivered` unchanged at length 1). Check order: (1) `300 <= status < 400` → `` `Perplexity redirect not followed (HTTP ${status})` `` (numeric status only, never echo `location`); (2) `status === 403 || res.headers.get('cf-mitigated') === 'challenge'` → exact Cloudflare reason (no body read needed); (3) `status === 429` → 1 fetch call ONLY, exact `'Perplexity rate limited (HTTP 429)'` or `` `Perplexity rate limited (HTTP 429) — retry in ${sec}s` `` when `parseRetryAfter(res.headers.get('retry-after'), atMs)` is finite `> 0` (`atMs` computed ONCE per scrape from `(deps?.nowMs ?? (() => Date.now()))()`); (4) read `const text = await res.text()` and check `text.toLowerCase()` contains `'<html'` OR `'just a moment'` → exact Cloudflare reason (catches 200 AND 503 HTML challenges and reflected cookies are never echoed); (5) `status === 401` → exact 401 reason, else `!res.ok` → `` `Perplexity rate-limit request failed (HTTP ${status})` ``; (6) `JSON.parse(text)` in inner `try/catch` → invalid JSON reason, else `rows.length > 0 ? rows : [empty placeholder]`. Exact strings: missing credentials `set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools`; Cloudflare `Perplexity Cloudflare challenge — paste a fresh session cookie or retry later`; 401 `Perplexity session token or cookie rejected (HTTP 401) — re-paste PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE`; invalid JSON `Perplexity response was not valid JSON (shape changed)`; empty parser `Perplexity response reported no remaining query counts (all remaining_* fields missing)`; fetch/timeout/text/outer failure `Perplexity rate-limit request failed or timed out`. NEVER put cookie, token, body text, `location`, `err.message` or upstream `message` in any reason/`notes`, and NEVER `console.log`/`console.error`/`console.warn` in `perplexity.ts`.
- **`info_only` non-routing invariants and cross-layer rules:** `info_only` rows have `tier_type: 'metered'` only for storage shape and MUST flow through `enrichBucket` in tests (not inside scraper) to get `waste_risk: 'NONE'`, `routing_priority: PRIORITY.INFO_ONLY` (1000), `waste_score: 0` and `bucketStatus` `'info'` (`INFO` chip via `statusMeta`, `bucketStatusLabel` `'INFO'`). They are never percent bars (`WindowRow` and `text-render` check `info_only` first and render `${balance_count} ${balance_unit_label}`), never `nextPickEligible`, never `accountHasHeadroom` or `usableBackup`, never infer `used_pct` or denominators or reset countdowns from them, and report `providerAvailability(card, rows)` `'info'` when all non-unavailable rows are info-only.
- **Docs, scope and version rules for Task 19:** Update `.env.example` with BLANK `PERPLEXITY_SESSION_TOKEN=`, `PERPLEXITY_COOKIE=`, `PERPLEXITY_USER_AGENT=` placeholders, `docs/setup.md` (table row + `### Perplexity` section), and `AGENTS.md` (Perplexity quirk bullet between Trae and Claude 429 bullets) in the SAME single commit as `perplexity.ts`, card JSON, `collect.ts` and the two `Object.keys(SCRAPERS).length` 18→19 test updates. Do NOT edit `docs/cards.md` (deferred to controller's post-WP-09 dedicated `docs(cards)` sweep), `package.json`, `README.md`, `data/`, `.env`, `src/types/` or `src/ui/**` (no `ui:build` needed). Do NOT bump version.

---

## Plan Notes and Reconciliations

- **Task numbering and brief extraction (single cohesive task):** WP-08 ships in ONE task: the single `### Task 19:` heading below. **Task 20 is `UNUSED`** — WP-08 MVP explicitly excludes the credits endpoint (`/rest/billing/credits`) and extra plan-label/credits endpoints, so there is no second implementation task and intentionally NO Task 20 task-heading line in this plan. All `##` sections (`Global Constraints`, `Plan Notes and Reconciliations`, `File Structure`) sit BEFORE Task 19 and nothing non-task follows Task 19, so Superpowers `task-brief PLAN 19 OUT` exits 0 with a non-empty brief starting with the Task 19 heading and `task-brief PLAN 20 OUT` exits 3 (both verified by planner replay).

- **Verified HEAD and baseline numbers (branch `feat/quota-scrapers`, HEAD `d53e228`):**
  - `npm test` at HEAD passes **170** tests. Adding **10** `perplexity:` tests gives **180** total (`170 + 10 = 180`). Focused `--test-name-pattern="^perplexity:"` runs exactly **10** tests (`10` pass, `0` fail). The two in-place `SCRAPERS` count edits change existing assertions, not test count.
  - `src/scraper/collect.ts` `SCRAPERS` has **18** keys at HEAD (`anthropic`, `openai`, `gemini`, `moonshot`, `minimax`, `deepinfra`, `deepseek`, `qwen`, `openrouter`, `zai`, `github-copilot`, `cursor`, `windsurf`, `kiro`, `ollama-cloud`, `xai`, `gemini-app`, `trae`). Adding `'perplexity': scrapePerplexity` brings it to **19**; no other key is added, removed or overwritten.
  - `config/cards` has **47** JSON files at HEAD; updating existing `perplexity.json` keeps file count **47** and shipped `shown: true` count **6** (`gemini` omits `shown` so schema default `true` applies). Shipped `perplexity.json` currently has `windows: []` and `notes: "Pro plan search quotas; no usage API."`. After WP-08 its `cards:check` row is exact `  tmpl  perplexity     Perplexity          4w  shipped`. Clean archive output ends `cards: 47 (6 shown)` and `cards:check OK` (exit 0) with **zero** `warn` lines. On this machine's main checkout, gitignored user override `data/cards/github-copilot.json` sets `shown: true`, so local `cards:check` prints `cards: 47 (7 shown)` (assert `cards: 47` prefix, exact perplexity row and `cards:check OK`, not the parenthetical; never assert zero snapshot notes on main checkout where `data/state.json` exists — on a clean archive with no `data/state.json` there are zero `warn` lines). There is NO `data/cards/perplexity.json` user override in main checkout (verified — only `github-copilot.json` and `openrouter.json` exist), so the row always reads `shipped`.

- **Pre-existing `SCRAPERS` count assertions (BOTH updated 18 → 19 in Step 3, NEVER in Step 1):** Grep of `Object.keys(SCRAPERS)` / `SCRAPERS.length` in `test/unit.test.ts` at HEAD finds **EXACTLY TWO** occurrences of `Object.keys(SCRAPERS)` and ZERO `SCRAPERS.length` checks: line **6443** (inside WP-06 test `gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched`) and line **7138** (inside WP-07 Trae final test). Both read `  assert.equal(Object.keys(SCRAPERS).length, 18);`. Step 3 updates BOTH to `19` via two distinct context-block `Edit`s (Edits C and D) in the same step as the `collect.ts` registration, and new tests assert `SCRAPERS['perplexity'] === perplexityMod.scrapePerplexity` without adding a redundant third length assertion. Step 1 appends at EOF (after line 7151) so lines 6443 and 7138 do not shift. Skipping either 18→19 edit makes `npm test` fail on that test — planner caught and verified this requirement explicitly.

- **WP-08 MVP scope cuts vs spec §6 (`docs/scraper-plan.md:973-982, 1012-1027`):** Spec §6 describes two optional endpoints beyond `/rest/rate-limit/all`: `GET /api/user` (`subscription_tier` plan label, spec lines 973–977) and `GET /rest/billing/credits` (Computer/Max credit pool and optional `perplexity-credits` currency window, spec lines 978–981, 1012–1013, 1018–1027 — with unverified `balance_cents` units). Runbook WP-08 line 562 and user scope pins explicitly CUT both from MVP: `scrapePerplexity` fetches **ONLY** `https://www.perplexity.ai/rest/rate-limit/all`, never calls `/api/user` or `/rest/billing/credits` (never puts a non-rate-limit URL in code, not even as a constant string — module constants include only the one `PERPLEXITY_URL` and forbidden path strings appear ONLY in negative test assertions and docs/comments), declares **NO `perplexity-credits` window**, omits credits rows entirely, and omits plan `limit_label` completely. Spec's "Put plan string in limit_label" is therefore moot (and `WindowRow` renders `${balance_count} ${balance_unit_label}` on count rows anyway). `model_specific_limits`, `free_queries` and `sources.source_to_limit` from the spec fixture (lines 991–992) are NEVER mapped in MVP — pinned in WP-08 line 570 and user pin (only `remaining_labs` and `remaining_agentic_research` from that fixture's top-level fields map to windows). `/rest/sse/perplexity_ask` and any inference/chat probe are forbidden (spec line 1032, GC 11). `pplx-…` developer balance and console group balance (spec lines 1028–1031) are out of scope; card alias `'pplx'` is only an identity search alias.

- **All-four-empty rule overrides spec line 1009 narrower "neither pro nor research" wording:** Spec lines 1009–1011 say return `perplexity-usage` when neither `remaining_pro` nor `remaining_research` is a valid finite count. WP-08 contract line 570 and user pin explicitly pin: return `[]` ONLY when **all four** mapped `remaining_*` fields are absent/non-numeric/negative, so `{ remaining_labs: 25 }` (labs-only) or agentic-only emits its 1 valid info row, and `[]` → wrapper lone `perplexity-usage` placeholder occurs only when all four are invalid. Pinned in code (`parsePerplexityRateLimits` builds rows across all 4 descriptors and returns whatever array it built) and tested directly in matrix 2 (`remaining_labs: 3` → 1 row `perplexity-labs`) and matrix 4 (`remaining_pro: ''` + `remaining_research: 5` → ONLY research row).

- **Pure parser `[]` ownership vs spec §0.2 and ledger common rule (lines 343–345):**
  - Per WP-08 matrix 3 and Kiro/Ollama/Trae mapper convention, `parsePerplexityRateLimits` returns `[]` (NOT an `unavailableBucket`) when nothing valid is present, and `scrapePerplexity` maps `rows.length === 0` to ONE lone undeclared `perplexity-usage` `unavailableBucket`. This matches matrix 3 verbatim ("parsePerplexityRateLimits returns `[]`; full scraper result is lone `perplexity-usage` unavailable: true placeholder") and Global Constraint 6's explicit total-failure rule ("undeclared placeholder id specified per provider"). `reconcileCardWindows` (`src/scraper/cards.ts:75-94`) sees `b.unavailable && !declared.has(b.model_id)` and returns `delivered` unchanged (length 1, zero synthesized `perplexity-*` rows).
  - Ledger common rule line 343 suggests `nowMs: number` on pure parsers: WP-08 `Interfaces` pins exact signature `parsePerplexityRateLimits(payload: unknown): RawBucket[]` WITHOUT `nowMs` because `infoBucket` rows carry NO reset timestamp and no countdown (`infoBucket` sets `reset_in_seconds: 0` internally only for schema shape and omits `resets_at`; never put a real countdown or `reset_unknown` on it). `infoBucket` stamps `last_updated: args.last_updated ?? new Date().toISOString()` internally (`base.ts:491`); parser deliberately does NOT pass `last_updated` and never calls `Date.now()` itself, so tests NEVER assert exact `last_updated` strings — only `typeof row.last_updated === 'string'` and never assert wall-clock purity on `last_updated`. Wrapper `PerplexityScraperDeps.nowMs?: () => number` exists solely to make HTTP 429 `parseRetryAfter(raw, atMs)` HTTP-date math deterministic in tests (called once per scrape into `atMs` after the 0-call credential guard, never called by pure parser).
  - Ledger line 345 default transport `httpJsonMeta`/`fetchJson` and line 344 "log at most `(err as Error).message` after redacting" are superseded for Perplexity by WP-08's raw-text HTML/`cf-mitigated` detection requirement (same approved pattern as WP-06 Gemini App): wrapper injects `fetch?: typeof globalThis.fetch` and logs **nothing at all** (stricter GC 11 hygiene — never interpolate `err.message` anywhere).

- **GC 6 `optional: true` generic wording vs Perplexity WP-08 partial matrix (flagged for reviewer so not a false defect):** GC 6 says optional windows are omitted only on explicit plan-capability signals and parse failure on an expected window emits a declared-id `unavailableBucket`. Perplexity's four `remaining_*` keys are plan-dependent counters the endpoint simply omits for plans/modes the account does not have (spec line 1008: "plan-dependent fields omitted cleanly"). WP-08 contract line 566 declares all 4 `optional: true` and matrices 2–3 explicitly pin `{ remaining_pro: 42 }` → 1 `perplexity-pro` row with `reconcileCardWindows` omitting the other 3 (NOT synthesizing UNAVAILABLE rows), and all-four-invalid → undeclared `perplexity-usage` placeholder. For Perplexity, "present field fails numeric check while other valid count fields exist" is treated as plan-pool absence per WP-08's pinned matrix rather than emitting 3 UNAVAILABLE rows alongside valid counts. WP-08 contract/matrix wins here.

- **Count value and `strictNumber` rule (matrix 4):** `strictNumber(raw)` (`base.ts:184-189`) returns finite numbers verbatim and `Number(raw.trim())` for non-blank strings (so `'600'` → `600`, `'0'` → `0`; `''`, `'   '`, `null`, booleans, non-numeric strings, `NaN`, `Infinity` → `undefined`). Additionally require `n >= 0` so negative numbers like `-1` are treated as missing and can NEVER produce a negative `balance_count` (Zod `BucketSchema` enforces `balance_count: z.number().min(0).optional()` at `state-schema.ts:53` and `balance_unit_label` max 32 — `'queries'` is 7 chars). Pass `balance_count: n` verbatim (do NOT round or multiply — fixture integers `600, 10, 25, 0` and `'600'`→`600` asserted exact). Pin: numeric strings ARE accepted via `strictNumber` (WP-08 matrix 4 explicit allowance), `""` is rejected as missing, and `0` is preserved via `n === undefined` check (never truthiness).

- **`infoBucket` field pins and real `WindowRow` / text-render verification:**
  - `infoBucket` signature verified at `src/scraper/providers/base.ts:462-494` — accepts ONLY `provider`, `model_id`, `display_name`, `window_label`, optional `account`, `balance_count`, `balance_unit_label`, `limit_label`, `notes`, `last_updated` (NO `tier_type`, `used_pct` or `balance_usd` args — never pass them). Pinned args: `provider: 'perplexity'`, `model_id` = declared window id, `display_name: 'Perplexity'` (plain card brand; window label already on `window_label`), `window_label` = exact card label (`'Pro Search'`/`'Deep Research'`/`'Labs'`/`'Agentic Research'`), `balance_count: n`, `balance_unit_label: 'queries'`, and `limit_label`/`notes`/`account`/`last_updated` all omitted. Return shape (`base.ts:474-493`): `tier_type: 'metered'`, `info_only: true`, `capacity: { used_pct: 0, reset_in_seconds: 0, balance_count: n, balance_unit_label: 'queries' }` — `limit_label` key omitted by conditional spread, **NO `resets_at` key at all** (`'resets_at' in row.capacity === false`), NO `renewal`, NO `balance_usd`/`backup_enabled`, `account` undefined, `notes` undefined.
  - UI `WindowRow` (`src/ui/components/ProviderCard.tsx:500-524`) checks `isUnavailable` first, then `bucket.info_only` BEFORE `display === 'currency'`/`'note'`/percent: with `balance_count !== undefined` it renders `${bucket.capacity.balance_count} ${bucket.capacity.balance_unit_label ?? 'remaining'}` = `600 queries` (and `0 queries` for 0). Omitting `limit_label`/`notes` never affects that branch. `StatusChip` receives `bucketStatus(b)` which checks `info_only` before `tier_type === 'metered'` (`src/lib/status.ts:46-51`) → `'info'` → `statusMeta('info').label === 'INFO'` (`src/ui/lib/meta.ts:88-95`, neutral zinc chip). Because `info_only` is true, declared `display: "note"` is not even reached for body text (its role is schema/cards-check cleanliness and non-info fallback).
  - Text renderer `rowFor` (`src/server/text-render.ts:126-139`) also checks `b.info_only` before `isMetered(b)` and renders `statusLabel(b)` (`'INFO'`) + `${balance_count} ${balance_unit_label}` with NO `fmtPct` and NO `capacityBar` (`[###-------]`). `renderQuotaText` (`text-render.ts:199`) signature is `renderQuotaText(state: QuotaStateFile, opts?: { color?: boolean }): string` with `state = { schema_version: 1, generated_at, source: 'real', buckets }`. **Hidden-card caveat verified at `src/server/summary.ts:61`:** `summarizeState` excludes `shown: false` card ids (`perplexity` ships hidden), so matrix 1's `renderQuotaText` test projects enriched rows onto `provider: 'anthropic'` (shown card whose declared ids do not collide with `perplexity-*`, so `windowLabel` falls back to `b.window_label` = `'Pro Search'`/`'Agentic Research'`) — identical to Foundation's existing test at `test/unit.test.ts:1580-1600`. Test asserts `Pro Search` line contains `INFO` and `600 queries` and contains NEITHER `%` NOR `[`, and `Agentic Research` line contains `0 queries` and no `%` (all verified in replay).

- **Placeholder shape and `unavailable` precedence:** `unavailableBucket` (`base.ts:318-345`) always writes `notes: reason`, `unavailable_reason: reason`, `unavailable: true` and `capacity: { used_pct: 0, reset_in_seconds: 0, limit_label: undefined }` (note `limit_label` KEY exists with value `undefined` on `unavailableBucket` — tests assert `row.capacity.limit_label === undefined`, NOT `'limit_label' in capacity`). Pin placeholder args: `model_id: 'perplexity-usage'` (undeclared on card — never equal to any of the 4 declared window ids), `provider: 'perplexity'`, `display_name: 'Perplexity'`, `window_label: 'Query limits'`, `tier_type: 'metered'` (matches card window tier; `enrichBucket` marks cooled down and `bucketStatus` returns `'unavailable'` via `unavailable` check first). Never set `info_only: true` on placeholders.

- **Why raw `fetch` + `res.text()` instead of `httpJsonMeta`/`HttpError` (verified `base.ts:87-181`):** `HttpError` constructor is `readonly status: number, readonly url: string, readonly body: string, readonly retryAfterSeconds?: number` (`message` = `HTTP ${status} from ${url}`). `httpJsonMeta` reads text, throws `HttpError` on non-2xx, and on 2xx runs `JSON.parse(text)` — on a Cloudflare HTML challenge page served with HTTP 200 it catches `SyntaxError` and throws a **plain `Error`** (`invalid JSON response from ...`), losing `cf-mitigated` header and HTML signal so caller cannot distinguish Cloudflare challenge from upstream schema drift. Raw `fetch` (`deps.fetch` or default wrapper bound to `globalThis`) exposes `res.status`, `res.headers.get('cf-mitigated')` and raw body `text` before parsing — exact same transport pattern as `gemini-app.ts` (which uses raw text for the `)]}'` prefix). Cloudflare check order pinned in GC bullets above: 3xx first (numeric status redirect reason, never follow or read `location` into output), then 403/`cf-mitigated: challenge` (returns immediately without reading body — still inside timer `try/finally` so timer cleared), then 429 (1 call only, `parseRetryAfter` with explicit `atMs`), then read `text` and HTML markers (case-insensitive `'<html'` or `'just a moment'`) BEFORE non-2xx status branches so BOTH 200 HTML and 503 HTML challenges return exact Cloudflare reason, then 401/other non-2xx numeric status reasons, then inner `try/catch` `JSON.parse(text)` → invalid-JSON reason (never echoes `text` or `SyntaxError.message`).

- **Shared `test/unit.test.ts` bindings — verified at HEAD `d53e228` by grep and standalone `tsc` (never duplicate an import or declaration):**
  - **Already bound — REUSE, never re-import or redeclare:** `test` (`test/unit.test.ts:12`), `assert` (13, default `node:assert/strict`), `PRIORITY` (16), `enrichBucket` (19), `bucketStatus` (22 — all from `../src/scraper/calculator.js` which re-exports `PRIORITY` and `bucketStatus`), `usableBackup` (29), `accountHasHeadroom` (31), `nextPickEligible` (33), `providerAvailability` (34 — all from `../src/lib/availability.js`), `type NormalizedQuotaBucket, Provider` (74), `scraperBase` (1334 namespace `../src/scraper/providers/base.js` — used for `scraperBase.strictNumber` and `scraperBase.HTTP_TIMEOUT_MS`), `statusLib` (1462 namespace `../src/lib/status.js` — used for `statusLib.bucketStatusLabel`), `statusMeta` (1565), `renderQuotaText` (1567), `CardSpecSchema` (1651), `reconcileCardWindows` (1652), `finalizeBuckets` and `SCRAPERS` (1653), `type LoadedCard` (1654), `kiroFs` (3442 namespace `node:fs`) and `StateSchema` (3443).
  - **New top-level bindings added by Step 1 (all verified ABSENT in `test/unit.test.ts` at HEAD `d53e228`):** ONE import `import * as perplexityMod from '../src/scraper/providers/perplexity.js';`, type alias `PerplexityRawBucket` (`= import('../src/scraper/providers/base.js').RawBucket` inline type import — adds no runtime/top-level module import binding), ONE interface `PerplexityCallRecord`, and constants/helpers `perplexityAllUrls`, `perplexityTokenSecret`, `perplexityCookieSecret`, `perplexityDefaultUa`, `perplexityExpectedReasons`, `perplexityAtMs`, `perplexityTestCard`, `perplexitySpecFor`, `perplexityFetchSpy`, `perplexityAssertPlaceholder`, `perplexityAssertNoSecrets`, `perplexityFinalizeAndValidate` (all `perplexity`/`Perplexity` prefixed). All 10 test names start with `'perplexity: '` matching `--test-name-pattern="^perplexity:"`. Fake secrets `'eyJfake.perplexity-secret-abcdef.sig'` and `'__Secure-next-auth.session-token=perplexity-secret-abcdef.cookiepart'` contain NO banned secret-regex patterns and BOTH contain substring `'perplexity-secret-abcdef'` so one substring guard catches either credential leaking.
  - **Clean brand-new-module RED:** `perplexityTestCard()` reads `config/cards/perplexity.json` lazily via `kiroFs.readFileSync` ONLY inside `test(...)` bodies (never at module evaluation). Step 1 appends tests ONLY — `src/scraper/collect.ts`, `config/cards/perplexity.json` and `src/scraper/providers/perplexity.ts` are untouched until Step 3. Step 2 fails at ESM module resolution of `perplexity.js` with `Error [ERR_MODULE_NOT_FOUND]` before any test body or card read runs (valid brand-new-file RED per runbook §5 Stage A line 169).
  - **Typecheck scope and standalone test typecheck:** `tsconfig.json` `include` is `["src", "src/**/*.json"]`, so `npm run typecheck` (`tsc --noEmit`) checks new `src/scraper/providers/perplexity.ts` and modified `src/scraper/collect.ts` and exits 0. `test/unit.test.ts` is type-stripped by `tsx` and has **8 pre-existing standalone-`tsc` errors** at baseline lines **69, 71, 74, 1033, 1035, 1038, 1139, 2531** (verified at HEAD `d53e228`). Appending at EOF after line 7151 does not shift those line numbers; planner verified standalone strict `tsc` after Step 1+3 produces the EXACT same 8 errors and **0 errors originating in appended lines (lines ≥ 7153)** — including `reconcileCardWindows(card, enriched)` passing `NormalizedQuotaBucket[]` where `RawBucket[]` is expected (structurally compatible because `RawBucket = Omit<NormalizedQuotaBucket, 'waste_risk' | 'routing_priority' | 'waste_score'>`) and `const providerScraper: ProviderScraper = perplexityMod.scrapePerplexity`. Working tree files are LF on disk on this machine (`\n`, no `\r\n`); `core.autocrlf` is `true` in repo git config, so committed blobs are LF and `git -c core.autocrlf=false archive HEAD` extracts LF files. All `old_string` blocks below were sliced verbatim from on-disk LF files and verified `count === 1`.

- **`docs/cards.md` intentionally NOT touched in Task 19 (runbook §5.1 line 171 and WP-08 scope):** Runbook §5.1 allows `docs/cards.md` updates only in WP-04 and WP-06. At HEAD `d53e228` `docs/cards.md:109-152` already has 1-WP staleness from WP-07: it says `17 scraper-backed` / `30 hidden templates without a scraper` (`47 = 17 + 30`), lists `Trae (trae)` AND `Perplexity (perplexity)` in the coding no-scraper row (`4 + 9 + 6 + 8 + 3 = 30`), says `All 30 cards ... have no SCRAPERS entry`, and mentions Perplexity and Trae as remaining research at lines 150–152. True counts at HEAD `d53e228` are **18 scraper-backed** (incl. Trae) + **29** no-scraper templates; after Task 19 they become **19 scraper-backed + 28 no-scraper templates** (`47 = 19 + 28`, coding no-scraper row remaining `Gemini (google)`, `Mistral (mistral)` → group sum `2 + 9 + 6 + 8 + 3 = 28`, and if WP-09 later makes `llama-cpp` scraper-backed the controller's final sweep will compute exact final numbers — e.g. `47 = 20 + 27` — directly from `SCRAPERS`/registry at that time). **Do NOT edit `docs/cards.md` in Task 19.** The implementer MUST flag this interim `docs/cards.md` staleness explicitly in the Task 19 report; the controller's post-WP-09 dedicated `docs(cards)` sweep reconciles Trae, Perplexity and llama.cpp before final review.

- **Secret-scan pre-existing `sk-ant-sid` lines (verified at HEAD `d53e228`):** `grep -n sk-ant-sid docs/setup.md` matches ONLY pre-existing Claude example lines **48** (`CLAUDE_SESSION_KEY=sk-ant-sid01-...`) and **74** (`   CLAUDE_SESSION_KEY=sk-ant-sid…`). Neither is inside our Step 6 Edit blocks. NEVER edit them and NEVER run bare `grep sk-ant-sid docs/setup.md` as a pass/fail gate. Use added-lines-only `git diff HEAD -U0 -- <6 modified tracked files> | grep '^+' | grep -E ...` on `src/scraper/collect.ts`, `config/cards/perplexity.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md` (**6 modified tracked files**) plus full-file `grep -E` on the **1 new file** `src/scraper/providers/perplexity.ts` — both expected `exit=1` (zero matches). Total deliverables = **7 files** in ONE commit.

- **Live-auth verification is controller-only AFTER Task 19 review is clean (NEVER run by implementer or unit tests or planner):** Follow runbook §7 direct-call snippet (writes ZERO files, never touches `data/state.json`, never prints credentials) with `WP_MODULE="./src/scraper/providers/perplexity.ts"`, `WP_FN="scrapePerplexity"` and `WP_SECRET_VARS="PERPLEXITY_SESSION_TOKEN PERPLEXITY_COOKIE"`. Check `Boolean(process.env.PERPLEXITY_SESSION_TOKEN?.trim()) || Boolean(process.env.PERPLEXITY_COOKIE?.trim())` WITHOUT printing values (snippet imports `./src/env.js` first in controller's own context — never copy `.env` anywhere). If neither credential is present, run child with both unset to verify lone `perplexity-usage` UNAVAILABLE row with exact missing-credential reason and 0 network calls (`NO CREDENTIAL — unavailable path verified`). If set, a Cloudflare reason or 401 means Cloudflare challenged Node's TLS fingerprint or static session expired — report category/reason only and NEVER flip `perplexity` `shown` to `true`. Planner made **ZERO** network calls to `perplexity.ai` (or anywhere external) and NEVER read `.env` or browser cookie stores.

- **Planner block-extraction replay performed (offline, fresh temp dirs OUTSIDE repo under OS temp created via `git -c core.autocrlf=false archive HEAD` + `node_modules` junction — NO `.env` in temp dir, ZERO external network calls to `perplexity.ai` or any host).** Every test block, `perplexity.ts` module block, card JSON block, `Edit` `old_string`/`new_string` pair and command block was extracted programmatically **from the saved plan markdown** (asserting each label matched exactly once and every `old_string` occurred **exactly once** in pristine target files) and applied ONLY in the external temp dir:
  - Step 2 RED (only Step 1 applied; `collect.ts` and card JSON untouched): command block exited with inner `exit=1`, error `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<tmp>/src/scraper/providers/perplexity.js' imported from <tmp>/test/unit.test.ts`, summary `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` (no `ENOENT`, no SyntaxError).
  - Step 4 GREEN (Step 3 module + card JSON + `collect.ts` + BOTH `18`→`19` count Edits applied): focused `ℹ tests 10` / `ℹ pass 10` / `ℹ fail 0` (exit=0); full `npm test` `ℹ tests 180` / `ℹ pass 180` / `ℹ fail 0` (exit=0); `npm run typecheck` exit=0. Standalone strict `tsc` on modified `test/unit.test.ts` produced exactly the 8 pre-existing baseline errors at unchanged lines 69, 71, 74, 1033, 1035, 1038, 1139, 2531 and **0** errors in appended lines (≥7153).
  - Steps 5–7 all `Edit` anchors (`.env.example`, `docs/setup.md` ×2, `AGENTS.md`) matched pristine files byte-for-byte **exactly once** and remained valid after earlier edits; `docs/setup.md` pre-existing `sk-ant-sid` lines 48 and 74 left untouched.
  - Step 8 final gates after all doc edits: focused 10/10 pass (exit=0), full `npm test` 180/180 pass (exit=0), `typecheck` exit=0, `npm run cards:check` exit=0 printing `cards: 47 (6 shown)` in clean archive, exact row `  tmpl  perplexity     Perplexity          4w  shipped`, `cards:check OK`, **zero `warn` lines**, 47 card files, and `grep -n "Object.keys(SCRAPERS)" test/unit.test.ts` printing exactly 2 lines at `6443` and `7138` both `19`. `git status --short` before staging matched the plan's expected 7-line block byte-for-byte.
  - Secret scans (added lines of the 6 modified tracked files via `git diff HEAD -U0` + full-file scan of new `src/scraper/providers/perplexity.ts`) both printed `exit=1` with zero matched lines. Step 9 commit commands were exercised in a throwaway local git repo inside the temp dir only: staged exactly the 7 explicit files, created 1 commit with those 7 files and the pinned commit message, and left `git status --short` empty. Superpowers `task-brief` extraction for Task 19 exited 0 with a non-empty brief starting `### Task 19:` and containing no Task 20 content; Task 20 exited `3`. Global Constraints verified byte-identical to all 17 runbook §6 items plus the WP-08-specific block. All temp directories and `node_modules` junctions were removed afterward (junction unlinked via `cmd /c rmdir` before recursive delete; repo `node_modules` verified intact). Zero `git add`/`git commit` ran in the real repo and zero live requests hit `perplexity.ai`.

## File Structure

- Create `src/scraper/providers/perplexity.ts` — self-contained Perplexity module with dense quirk header, type-only `PerplexityScraperDeps`, pure `parsePerplexityRateLimits(payload)` (4 mapped `remaining_*` fields in fixed order via `strictNumber` + `n >= 0` → `infoBucket` query count rows, `[]` when all 4 invalid) and never-throwing `scrapePerplexity(deps?)` over raw `deps.fetch` + `res.text()` with fixed non-secret reasons, exact Cloudflare detection and lone undeclared `perplexity-usage` placeholder. Only 2 runtime exports; constants/helpers unexported.
- Modify `config/cards/perplexity.json` — keep all identity fields (`url` `https://www.perplexity.ai/settings/account`, `website`, `company`, `palette` `blue`, `order` `180`, `aliases`, `shown: false`, `usage: {}`, NO `billing`); declare the 4 optional `kind: "other"`, `tier: "metered"`, `display: "note"` windows and replace stale `"no usage API"` notes.
- Modify `src/scraper/collect.ts` — import `scrapePerplexity` from `./providers/perplexity.js` after `scrapeTrae` import and add `'perplexity': scrapePerplexity` after `'trae'` in `SCRAPERS` (18 → 19 keys; no other key touched).
- Modify `test/unit.test.ts` — Step 1 appends ONE `perplexityMod` namespace import, `PerplexityRawBucket`/`PerplexityCallRecord`/`perplexity*` helpers and **10** `test('perplexity: ...')` tests at EOF after unique 5-line anchor; Step 3 updates BOTH pre-existing `Object.keys(SCRAPERS).length` assertions from `18` to `19` (lines 6443 and 7138) via 2 distinct context `Edit`s. Reuses every shared helper via existing bindings; zero network calls; reads only shipped `config/cards/perplexity.json` lazily.
- Modify `.env.example` — insert blank `PERPLEXITY_SESSION_TOKEN=`, `PERPLEXITY_COOKIE=`, `PERPLEXITY_USER_AGENT=` block after `TRAE_GLOBAL_CLUSTER=` and before Qwen header.
- Modify `docs/setup.md` — add `perplexity` credential table row after `trae` row before `qwen` row, and `### Perplexity — remaining query counts` subsection (full title includes the card id in backticks) immediately before `### Qwen — no public quota endpoint`. Leave pre-existing `sk-ant-sid` lines 48 and 74 untouched.
- Modify `AGENTS.md` — insert Perplexity provider quirk bullet immediately between Trae bullet and Claude 429 bullet (full-line anchors). No `docs/cards.md` change (deferred controller sweep documented in Plan Notes).

---

### Task 19: Perplexity remaining-count info scraper, card windows, registration, and docs

**Files:**
- Create: `src/scraper/providers/perplexity.ts` (Step 3 — complete new module written in one `Write`)
- Modify: `src/scraper/collect.ts:29-31,55-57` (Step 3 — import `scrapePerplexity` and register `'perplexity': scrapePerplexity` only AFTER Step 2 RED is recorded)
- Modify: `config/cards/perplexity.json` (Step 3 — full `Write` replacement with 4 declared optional windows and updated `notes`, `shown: false`, unchanged `url`, NO `billing`, NO `perplexity-credits`)
- Modify: `test/unit.test.ts` (Step 1 — append ONE complete Perplexity block at EOF after line 7151 via `Edit` with unique 5-line anchor; Step 3 — update BOTH pre-existing `Object.keys(SCRAPERS).length` assertions `18` → `19` via 2 exact `Edit`s at lines 6443 and 7138)
- Modify: `.env.example:178-180` (Step 5 — Perplexity env block after `TRAE_GLOBAL_CLUSTER=` before Qwen header, full-line anchors)
- Modify: `docs/setup.md:32-33,438-440` (Step 6 — `perplexity` credential table row after `trae` row before `qwen` row, and Perplexity subsection immediately before `### Qwen` line, verbatim full-line anchors)
- Modify: `AGENTS.md:327-329` (Step 7 — Perplexity provider quirk bullet between Trae and Claude 429 bullets, verbatim full-line anchors)

**Interfaces:**
- Consumes (all verified directly in current repo at HEAD `d53e228`):
  - From `src/scraper/providers/base.ts` (imported by `src/scraper/providers/perplexity.ts`):
    - `infoBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_count?: number; balance_unit_label?: string; limit_label?: string; notes?: string; last_updated?: string }): RawBucket` (`base.ts:462-494` — returns `tier_type: 'metered'`, `info_only: true`, `capacity` with `used_pct: 0`, `reset_in_seconds: 0`, conditional `balance_count`/`balance_unit_label`/`limit_label` spreads; NO `resets_at` key, NO `renewal`; `last_updated` defaults to `new Date().toISOString()`).
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345` — sets `unavailable: true`, `unavailable_reason` and `notes` = `reason`).
    - `strictNumber(raw: unknown): number | undefined` (`base.ts:184-189`), `parseRetryAfter(raw: string | null, nowMs?: number): number | undefined` (`base.ts:137-144`), `HTTP_TIMEOUT_MS: number` (`base.ts:85` — default `15_000`, read from `process.env.SCRAPE_HTTP_TIMEOUT_MS` at module load), type `RawBucket` (`base.ts:12-15`), type `ProviderScraper = () => Promise<RawBucket[]>` (`base.ts:18`).
    - Do NOT import or call `httpJsonMeta`, `httpJson`, `HttpError`, `resetSecondsFrom`, `enrichBucket`, `finalizeBuckets`, `keyedAccounts` or `planWindowBucket` in `perplexity.ts` (`httpJsonMeta`/`HttpError` would hide HTML/`cf-mitigated` challenges behind a plain JSON parse Error or carry body slices we never echo). Global `fetch`/`Response`/`Headers`/`AbortController`/`RequestInit` come from DOM/ES2022 lib types — no external dependency added.
  - Used in tests via already-bound identifiers (NO new imports for these): `test`, `assert`, `PRIORITY`, `enrichBucket`, `bucketStatus`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`, `providerAvailability`, `scraperBase`, `statusLib`, `statusMeta`, `renderQuotaText`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `kiroFs`, `StateSchema`, types `LoadedCard`/`Provider`/`NormalizedQuotaBucket`.
  - Verified shared function signatures used in tests:
    - `enrichBucket(bucket: Omit<NormalizedQuotaBucket, 'waste_risk' | 'routing_priority' | 'waste_score'>): NormalizedQuotaBucket` (`src/scraper/calculator.ts:134-165`).
    - `accountHasHeadroom(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): boolean` (`src/lib/availability.ts:55-73`).
    - `nextPickEligible(specFor: (provider: Provider) => BucketSpec | undefined, buckets: NormalizedQuotaBucket[]): (b: NormalizedQuotaBucket) => boolean` (`availability.ts:141-152` — returns a predicate; call `nextPickEligible(specFor, enriched)(b)`).
    - `providerAvailability(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): ProviderAvailability` (`availability.ts:157-186` — returns `'info'` when `rows.length > 0` and all non-info rows absent and at least one row non-unavailable).
    - `usableBackup(b: NormalizedQuotaBucket): boolean` (`availability.ts:24-30`).
    - `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]` (`src/scraper/cards.ts:75-94`); `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined): NormalizedQuotaBucket[]` (`src/scraper/collect.ts:95-102`).
    - `StateSchema` (`src/types/state-schema.ts:140-149`), `CardSpecSchema` (`src/cards/spec.ts:158`), `renderQuotaText(state: QuotaStateFile, opts?: { color?: boolean }): string` (`src/server/text-render.ts:199`).
- Produces (exact public surface of new file `src/scraper/providers/perplexity.ts` — ONE type-only interface plus TWO runtime exports; NO default export and NO other runtime exports; `Object.keys(perplexityMod).sort()` asserted exact; registered as `'perplexity': scrapePerplexity` in `src/scraper/collect.ts` `SCRAPERS`):
  - `export interface PerplexityScraperDeps { fetch?: typeof globalThis.fetch; env?: NodeJS.ProcessEnv; nowMs?: () => number }` — type-only export. `fetch` defaults to `(input, init) => globalThis.fetch(input, init)` (bound to `globalThis` so raw `Response` text/headers/status are inspectable — NOT `httpJsonMeta`), `env` defaults to `process.env` (never reads `.env` file directly), `nowMs` defaults to `() => Date.now()` (wrapper only, called ONCE per invocation into `atMs` for 429 `parseRetryAfter`).
  - `export function parsePerplexityRateLimits(payload: unknown): RawBucket[]` — pure never-throwing mapper. For each descriptor in fixed order `[pro, research, labs, agentic]` reads `payload[field]`, requires `n = strictNumber(raw)` with `n !== undefined && n >= 0`, and pushes `infoBucket({ provider: 'perplexity', model_id, display_name: 'Perplexity', window_label: label, balance_count: n, balance_unit_label: 'queries' })`. Returns rows in that exact fixed order, or `[]` when input is not a plain non-array object or ALL FOUR fields are missing/invalid. Never calls `Date.now()`/`resetSecondsFrom`/`JSON.stringify`/`enrichBucket`, never emits `unavailableBucket`, never sets `resets_at`/`renewal`/`limit_label`/`notes`/`account`, never logs.
  - `export async function scrapePerplexity(deps?: PerplexityScraperDeps): Promise<RawBucket[]>` — zero-arg callable (`scrapePerplexity()` assignable to `ProviderScraper = () => Promise<RawBucket[]>`), never throws, returns raw un-enriched `RawBucket[]` (4, 1–3, or 1 placeholder row), calls ONLY `GET https://www.perplexity.ai/rest/rate-limit/all` once per invocation at most with `redirect: 'manual'`, never retries, never follows 3xx, never touches files/`data/state.json`/browser stores, never logs, and returns ONE lone undeclared `perplexity-usage` placeholder with exact fixed non-secret reason on every failure/empty path.

- [ ] **Step 1: Write the failing Perplexity tests (append complete block to `test/unit.test.ts`)**

Append at the END of `test/unit.test.ts` (currently **7151 lines** at HEAD `d53e228`, trailing newline after line 7151), immediately after the final 5 lines of the last Trae test. Use `Edit` with `old_string` = the exact 5-line anchor below (verified to occur **exactly once** in `test/unit.test.ts`) and `new_string` = that exact `old_string` + ONE blank line (`\n\n`) + the entire TypeScript block below. Only new top-level module import is `perplexityMod` (the `PerplexityRawBucket` type alias uses an inline type-only `import('...').RawBucket` query which adds no module import binding); every other identifier (`test`, `assert`, `PRIORITY`, `enrichBucket`, `bucketStatus`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`, `providerAvailability`, `scraperBase`, `statusLib`, `statusMeta`, `renderQuotaText`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `kiroFs`, `StateSchema`, types `LoadedCard`/`Provider`/`NormalizedQuotaBucket`) is already bound earlier in the file — do NOT re-import or redeclare any of them. Do NOT edit `src/scraper/collect.ts` or `config/cards/perplexity.json` and do NOT create `src/scraper/providers/perplexity.ts` in this step (keeps Step 2 RED a clean module-resolution failure, not `ENOENT` or an `SCRAPERS` count assertion failure).

Step 1 anchor (old_string):

```ts
  ]);

  assert.deepEqual(traeMod.parseTraeCnEntitlements(Symbol('x'), traeNowMs()), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(123, traeNowMs()), []);
});
```

For this Step 1 `Edit`, construct `new_string` = the exact `old_string` above + ONE blank line (`\n\n`) + the entire `Step 1 appended block (new code after blank line)` below (no other change to `test/unit.test.ts` in this step).

Step 1 appended block (new code after blank line):

```ts
// -----------------------------------------------------------------------------
// WP-08 Perplexity consumer (perplexity): remaining-only query infoBucket rows
// -----------------------------------------------------------------------------

import * as perplexityMod from '../src/scraper/providers/perplexity.js';

type PerplexityRawBucket = import('../src/scraper/providers/base.js').RawBucket;

interface PerplexityCallRecord {
  url: string;
  init?: RequestInit;
}

const perplexityAllUrls: string[] = [];
const perplexityTokenSecret = 'eyJfake.perplexity-secret-abcdef.sig';
const perplexityCookieSecret = '__Secure-next-auth.session-token=perplexity-secret-abcdef.cookiepart';
const perplexityDefaultUa =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

const perplexityExpectedReasons = {
  missingCred: 'set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools',
  cloudflare: 'Perplexity Cloudflare challenge — paste a fresh session cookie or retry later',
  requestFailed: 'Perplexity rate-limit request failed or timed out',
  unauthorized:
    'Perplexity session token or cookie rejected (HTTP 401) — re-paste PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE',
  invalidJson: 'Perplexity response was not valid JSON (shape changed)',
  emptyCounts:
    'Perplexity response reported no remaining query counts (all remaining_* fields missing)',
} as const;

const perplexityAtMs = Date.parse('2026-12-22T12:00:00.000Z');

function perplexityTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/perplexity.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/perplexity.json',
  };
}

function perplexitySpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'perplexity' ? card : undefined);
}

function perplexityFetchSpy(
  respond: (url: string, init?: RequestInit) => Response | Promise<Response>,
): { calls: PerplexityCallRecord[]; fetchFn: typeof globalThis.fetch } {
  const calls: PerplexityCallRecord[] = [];
  const fetchFn = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url =
      typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    calls.push({ url, init });
    perplexityAllUrls.push(url);
    return respond(url, init);
  }) as typeof globalThis.fetch;
  return { calls, fetchFn };
}

function perplexityAssertPlaceholder(
  rows: PerplexityRawBucket[],
  expectedReason: string,
): void {
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'perplexity-usage');
  assert.equal(row.provider, 'perplexity');
  assert.equal(row.display_name, 'Perplexity');
  assert.equal(row.window_label, 'Query limits');
  assert.equal(row.tier_type, 'metered');
  assert.equal(row.unavailable, true);
  assert.equal(row.unavailable_reason, expectedReason);
  assert.equal(row.notes, expectedReason);
  assert.equal(row.info_only, undefined);
  assert.equal(row.capacity.limit_label, undefined);
  assert.equal(row.capacity.balance_count, undefined);
  assert.equal(row.capacity.balance_usd, undefined);
  assert.equal(typeof row.last_updated, 'string');
  assert.equal('waste_risk' in row, false, 'wrapper must return raw unenriched buckets');
  assert.equal('routing_priority' in row, false);
  const enriched = enrichBucket(row);
  assert.equal(bucketStatus(enriched), 'unavailable');
}

function perplexityAssertNoSecrets(rows: PerplexityRawBucket[]): void {
  const serialized = JSON.stringify(rows);
  assert.ok(!serialized.includes('perplexity-secret-abcdef'), 'secret substring leaked in output');
  assert.ok(!serialized.includes(perplexityTokenSecret), 'token leaked in output');
  assert.ok(!serialized.includes(perplexityCookieSecret), 'cookie leaked in output');
}

function perplexityFinalizeAndValidate(
  card: LoadedCard,
  rawRows: PerplexityRawBucket[],
): NormalizedQuotaBucket[] {
  const fin = finalizeBuckets(rawRows, perplexitySpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date().toISOString(),
    source: 'real',
    buckets: fin,
  });
  assert.equal(
    parsed.success,
    true,
    parsed.success ? '' : JSON.stringify(parsed.error.issues),
  );
  return fin;
}

test('perplexity: card spec declares 4 optional note windows, keeps identity and exports exact surface', () => {
  const card = perplexityTestCard();
  assert.equal(card.id, 'perplexity');
  assert.equal(card.label, 'Perplexity');
  assert.equal(card.company, 'Perplexity AI');
  assert.equal(card.url, 'https://www.perplexity.ai/settings/account');
  assert.equal(card.website, 'https://www.perplexity.ai');
  assert.equal(card.palette, 'blue');
  assert.equal(card.order, 180);
  assert.deepEqual(card.aliases, ['perplexity', 'pplx', 'sonar']);
  assert.equal(card.shown, false);
  assert.equal(card.billing, undefined);
  assert.deepEqual(card.usage, {});
  assert.deepEqual(card.windows, [
    { id: 'perplexity-pro', label: 'Pro Search', kind: 'other', tier: 'metered', optional: true, display: 'note' },
    { id: 'perplexity-research', label: 'Deep Research', kind: 'other', tier: 'metered', optional: true, display: 'note' },
    { id: 'perplexity-labs', label: 'Labs', kind: 'other', tier: 'metered', optional: true, display: 'note' },
    { id: 'perplexity-agentic', label: 'Agentic Research', kind: 'other', tier: 'metered', optional: true, display: 'note' },
  ]);
  assert.ok(!card.windows.some((w) => w.id === 'perplexity-credits'));
  assert.ok(!(card.notes ?? '').includes('no usage API'));
  assert.ok(!(card.notes ?? '').includes('console-only'));
  assert.ok((card.notes ?? '').includes('/rest/rate-limit/all'));
  assert.ok((card.notes ?? '').length <= 500);

  const providerScraper: import('../src/scraper/providers/base.js').ProviderScraper =
    perplexityMod.scrapePerplexity;
  assert.equal(typeof providerScraper, 'function');
  assert.deepEqual(Object.keys(perplexityMod).sort(), [
    'parsePerplexityRateLimits',
    'scrapePerplexity',
  ]);
  assert.deepEqual(
    [
      scraperBase.strictNumber('') === undefined,
      scraperBase.strictNumber('600') === 600,
      scraperBase.strictNumber(null) === undefined,
      scraperBase.strictNumber(true) === undefined,
    ],
    [true, true, true, true],
  );
});

test('perplexity: full fixture maps 4 counts in fixed order as non-routing info_only rows (matrix 1)', () => {
  const card = perplexityTestCard();
  const payload = {
    remaining_agentic_research: 0,
    model_specific_limits: { 'gpt-5.2': { remaining: 50 } },
    remaining_labs: 25,
    free_queries: { available: true, remaining_detail: { kind: 'exact', remaining: 10 } },
    remaining_research: 10,
    remaining_pro: 600,
  };
  const rows = perplexityMod.parsePerplexityRateLimits(payload);
  assert.equal(rows.length, 4);
  assert.deepEqual(rows.map((r) => r.model_id), [
    'perplexity-pro',
    'perplexity-research',
    'perplexity-labs',
    'perplexity-agentic',
  ]);
  assert.deepEqual(rows.map((r) => r.capacity.balance_count), [600, 10, 25, 0]);
  assert.deepEqual(rows.map((r) => r.window_label), ['Pro Search', 'Deep Research', 'Labs', 'Agentic Research']);
  for (const row of rows) {
    assert.equal(row.provider, 'perplexity');
    assert.equal(row.display_name, 'Perplexity');
    assert.equal(row.tier_type, 'metered');
    assert.equal(row.info_only, true);
    assert.equal(row.unavailable, undefined);
    assert.equal(typeof row.capacity.balance_count, 'number');
    assert.equal(row.capacity.balance_unit_label, 'queries');
    assert.equal(row.capacity.limit_label, undefined);
    assert.equal('limit_label' in row.capacity, false);
    assert.equal('resets_at' in row.capacity, false, 'no reset timestamp fabricated');
    assert.equal(row.capacity.resets_at, undefined);
    assert.equal(row.capacity.reset_in_seconds, 0);
    assert.equal(row.renewal, undefined);
    assert.equal(row.capacity.balance_usd, undefined);
    assert.equal(row.capacity.backup_enabled, undefined);
    assert.equal(row.notes, undefined);
    assert.equal(row.account, undefined);
    assert.equal(typeof row.last_updated, 'string');
    assert.equal('waste_risk' in row, false);
  }

  const enriched = rows.map(enrichBucket);
  for (const e of enriched) {
    assert.equal(bucketStatus(e), 'info');
    assert.equal(statusLib.bucketStatusLabel(bucketStatus(e)), 'INFO');
    assert.equal(statusMeta(bucketStatus(e)).label, 'INFO');
    assert.equal(e.waste_risk, 'NONE');
    assert.equal(e.routing_priority, 1000);
    assert.equal(e.routing_priority, PRIORITY.INFO_ONLY);
    assert.equal(e.waste_score, 0);
    assert.equal(usableBackup(e), false);
    assert.equal(nextPickEligible(perplexitySpecFor(card), enriched)(e), false);
  }
  assert.equal(accountHasHeadroom(card, enriched), false);
  assert.equal(accountHasHeadroom(card, enriched), accountHasHeadroom(card, []));
  assert.equal(providerAvailability(card, enriched), 'info');
  assert.equal(providerAvailability(card, enriched.filter((r) => r.model_id === 'perplexity-pro')), 'info');

  const reconciled = reconcileCardWindows(card, enriched);
  assert.equal(reconciled.length, 4);
  assert.deepEqual(reconciled.map((r) => r.model_id), rows.map((r) => r.model_id));

  const fin = perplexityFinalizeAndValidate(card, rows);
  assert.equal(fin.length, 4);
  assert.equal(providerAvailability(card, fin), 'info');
  assert.equal(fin.every((b) => nextPickEligible(perplexitySpecFor(card), fin)(b) === false), true);

  // renderQuotaText filters hidden cards (perplexity shown:false) via summarizeState,
  // so project onto a shown provider id just like Foundation test line 1585.
  const text = renderQuotaText({
    schema_version: 1,
    generated_at: new Date(perplexityAtMs).toISOString(),
    source: 'real',
    buckets: fin.map((b) => ({ ...b, provider: 'anthropic' })),
  });
  const proLine = text.split('\n').find((l) => l.includes('Pro Search')) ?? '';
  assert.ok(proLine.length > 0, 'expected Pro Search line in text report');
  assert.ok(proLine.includes('INFO'), proLine);
  assert.ok(proLine.includes('600 queries'), proLine);
  assert.ok(!proLine.includes('%'), `info row rendered percent: ${proLine}`);
  assert.ok(!proLine.includes('['), `info row rendered bar: ${proLine}`);
  const agentLine = text.split('\n').find((l) => l.includes('Agentic Research')) ?? '';
  assert.ok(agentLine.includes('0 queries'), agentLine);
  assert.ok(!agentLine.includes('%'), agentLine);
});

test('perplexity: partial and labs-only fields emit only present rows and omit other optional windows (matrix 2)', () => {
  const card = perplexityTestCard();
  const proOnly = perplexityMod.parsePerplexityRateLimits({
    remaining_pro: 42,
    model_specific_limits: { 'gpt-5.2': { remaining: 999 } },
  });
  assert.equal(proOnly.length, 1);
  assert.equal(proOnly[0].model_id, 'perplexity-pro');
  assert.equal(proOnly[0].capacity.balance_count, 42);
  const reconciledPro = reconcileCardWindows(card, proOnly);
  assert.equal(reconciledPro.length, 1);
  assert.equal(reconciledPro.some((r) => r.unavailable), false);

  const labsOnly = perplexityMod.parsePerplexityRateLimits({ remaining_labs: 3 });
  assert.equal(labsOnly.length, 1);
  assert.equal(labsOnly[0].model_id, 'perplexity-labs');
  assert.equal(labsOnly[0].capacity.balance_count, 3);
  assert.equal(reconcileCardWindows(card, labsOnly).length, 1);

  const agenticOnly = perplexityMod.parsePerplexityRateLimits({ remaining_agentic_research: 7 });
  assert.equal(agenticOnly.length, 1);
  assert.equal(agenticOnly[0].model_id, 'perplexity-agentic');
  assert.equal(agenticOnly[0].capacity.balance_count, 7);
  assert.equal(reconcileCardWindows(card, agenticOnly).length, 1);
});

test('perplexity: parser strict count rules reject blank/null/negative/garbage and accept zero and numeric strings (matrices 3 and 4)', () => {
  const emptyInputs: unknown[] = [
    {},
    { remaining_pro: null, remaining_research: 'n/a' },
    { remaining_pro: '' },
    { remaining_pro: '   ' },
    { remaining_pro: true, remaining_research: false },
    { remaining_pro: NaN, remaining_research: Infinity },
    { remaining_pro: -1, remaining_labs: -0.5 },
    { model_specific_limits: { 'gpt-5.2': { remaining: 50 } }, free_queries: { remaining: 10 } },
    { sources: { source_to_limit: { web: 10 } } },
    null,
    undefined,
    [],
    'remaining_pro=600',
    123,
    Symbol('x'),
  ];
  for (const input of emptyInputs) {
    assert.deepEqual(perplexityMod.parsePerplexityRateLimits(input), [], String(input));
  }

  const mixed = perplexityMod.parsePerplexityRateLimits({
    remaining_pro: '',
    remaining_research: -1,
    remaining_labs: 'abc',
    remaining_agentic_research: 0,
  });
  assert.equal(mixed.length, 1);
  assert.equal(mixed[0].model_id, 'perplexity-agentic');
  assert.equal(mixed[0].capacity.balance_count, 0);

  const strings = perplexityMod.parsePerplexityRateLimits({
    remaining_pro: '600',
    remaining_research: '0',
  });
  assert.equal(strings.length, 2);
  assert.equal(strings[0].model_id, 'perplexity-pro');
  assert.equal(strings[0].capacity.balance_count, 600);
  assert.equal(typeof strings[0].capacity.balance_count, 'number');
  assert.equal(strings[1].model_id, 'perplexity-research');
  assert.equal(strings[1].capacity.balance_count, 0);

  const mixedValid = perplexityMod.parsePerplexityRateLimits({ remaining_pro: '', remaining_research: 5 });
  assert.equal(mixedValid.length, 1);
  assert.equal(mixedValid[0].model_id, 'perplexity-research');
  assert.equal(mixedValid[0].capacity.balance_count, 5);
});

test('perplexity: full scraper returns lone perplexity-usage placeholder on empty parser results or bad JSON (matrix 3)', async () => {
  const card = perplexityTestCard();
  const bodies = [
    JSON.stringify({}),
    JSON.stringify({ remaining_pro: null, remaining_research: 'n/a' }),
    JSON.stringify({ remaining_pro: '' }),
    JSON.stringify({ model_specific_limits: { 'gpt-5.2': { remaining: 50 } }, free_queries: { available: true } }),
    JSON.stringify(null),
    JSON.stringify([]),
  ];
  for (const body of bodies) {
    const spy = perplexityFetchSpy(() => new Response(body, { status: 200 }));
    const res = await perplexityMod.scrapePerplexity({
      fetch: spy.fetchFn,
      env: { PERPLEXITY_COOKIE: perplexityCookieSecret },
      nowMs: () => perplexityAtMs,
    });
    perplexityAssertPlaceholder(res, perplexityExpectedReasons.emptyCounts);
    perplexityAssertNoSecrets(res);
    assert.equal(spy.calls.length, 1);
    assert.equal(reconcileCardWindows(card, res).length, 1);
    assert.equal(reconcileCardWindows(card, res)[0].model_id, 'perplexity-usage');
    perplexityFinalizeAndValidate(card, res);
  }

  const badJsonSpy = perplexityFetchSpy(
    () => new Response(`{"broken": perplexity-secret-abcdef`, { status: 200 }),
  );
  const badJson = await perplexityMod.scrapePerplexity({
    fetch: badJsonSpy.fetchFn,
    env: { PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret },
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(badJson, perplexityExpectedReasons.invalidJson);
  perplexityAssertNoSecrets(badJson);
  assert.equal(badJsonSpy.calls.length, 1);
  assert.equal(reconcileCardWindows(card, badJson).length, 1);
});

test('perplexity: Cloudflare 403, cf-mitigated and reflected HTML challenge bodies map to exact safe reason (matrix 5)', async () => {
  const card = perplexityTestCard();
  const env = {
    PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret,
    PERPLEXITY_COOKIE: perplexityCookieSecret,
  };
  const cases: Array<() => Response> = [
    () =>
      new Response('<html><title>Just a moment...</title></html>', {
        status: 403,
        headers: { 'cf-mitigated': 'challenge' },
      }),
    () => new Response('Forbidden perplexity-secret-abcdef', { status: 403 }),
    () =>
      new Response(`<html><body>Just a moment... ${perplexityCookieSecret} ${perplexityTokenSecret}</body></html>`, {
        status: 200,
      }),
    () =>
      new Response(`<HTML><BODY>Just A Moment... perplexity-secret-abcdef</BODY></HTML>`, {
        status: 503,
      }),
    () =>
      new Response(`{"remaining_pro":600,"echo":"${perplexityCookieSecret}"}`, {
        status: 200,
        headers: { 'cf-mitigated': 'challenge' },
      }),
  ];
  for (const makeRes of cases) {
    const spy = perplexityFetchSpy(() => makeRes());
    const res = await perplexityMod.scrapePerplexity({
      fetch: spy.fetchFn,
      env,
      nowMs: () => perplexityAtMs,
    });
    perplexityAssertPlaceholder(res, perplexityExpectedReasons.cloudflare);
    assert.ok(res[0].unavailable_reason?.includes('Cloudflare'));
    assert.ok(res[0].unavailable_reason?.includes('challenge'));
    perplexityAssertNoSecrets(res);
    assert.equal(spy.calls.length, 1);
    assert.equal(reconcileCardWindows(card, res).length, 1);
    perplexityFinalizeAndValidate(card, res);
  }
});

test('perplexity: Bearer precedence, exact headers, UA override and raw GET contract (matrix 6)', async () => {
  const fullFixture = {
    remaining_pro: 600,
    remaining_research: 10,
    remaining_labs: 25,
    remaining_agentic_research: 0,
  };
  const spy = perplexityFetchSpy(() => new Response(JSON.stringify(fullFixture), { status: 200 }));

  const bothRows = await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: {
      PERPLEXITY_SESSION_TOKEN: `  ${perplexityTokenSecret}  `,
      PERPLEXITY_COOKIE: perplexityCookieSecret,
    },
    nowMs: () => perplexityAtMs,
  });
  assert.equal(bothRows.length, 4);
  assert.equal(bothRows.every((r) => !('waste_risk' in r) && !r.unavailable), true);
  assert.deepEqual(spy.calls[0].init?.headers, {
    Authorization: `Bearer ${perplexityTokenSecret}`,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': perplexityDefaultUa,
  });
  const bearerHeaders = spy.calls[0].init?.headers as Record<string, string>;
  assert.equal('Cookie' in bearerHeaders, false);
  assert.ok(bearerHeaders['User-Agent'].includes('Chrome/'));

  await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret },
    nowMs: () => perplexityAtMs,
  });
  assert.deepEqual(spy.calls[1].init?.headers, {
    Authorization: `Bearer ${perplexityTokenSecret}`,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': perplexityDefaultUa,
  });

  await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_COOKIE: `  ${perplexityCookieSecret}  ` },
    nowMs: () => perplexityAtMs,
  });
  const cookieHeaders = spy.calls[2].init?.headers as Record<string, string>;
  assert.deepEqual(cookieHeaders, {
    Cookie: perplexityCookieSecret,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': perplexityDefaultUa,
  });
  assert.equal('Authorization' in cookieHeaders, false);

  const customUa = 'CustomChromeUA/131.0 (paired with cf_clearance)';
  await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_COOKIE: perplexityCookieSecret, PERPLEXITY_USER_AGENT: `  ${customUa}  ` },
    nowMs: () => perplexityAtMs,
  });
  assert.deepEqual(spy.calls[3].init?.headers, {
    Cookie: perplexityCookieSecret,
    Accept: 'application/json',
    Origin: 'https://www.perplexity.ai',
    Referer: 'https://www.perplexity.ai/',
    'X-App-ApiVersion': '2.18',
    'X-App-ApiClient': 'default',
    'User-Agent': customUa,
  });

  assert.equal(spy.calls.length, 4);
  for (const call of spy.calls) {
    assert.equal(call.url, 'https://www.perplexity.ai/rest/rate-limit/all');
    assert.equal(call.init?.method, 'GET');
    assert.equal(call.init?.redirect, 'manual');
    assert.ok(call.init?.signal instanceof AbortSignal);
    assert.equal(call.init?.signal.aborted, false);
    assert.ok(scraperBase.HTTP_TIMEOUT_MS >= 10_000 && scraperBase.HTTP_TIMEOUT_MS <= 15_000);
  }
});

test('perplexity: missing credentials make zero HTTP calls and manual 3xx redirects are never followed (matrix 6)', async () => {
  const card = perplexityTestCard();
  for (const env of [{}, { PERPLEXITY_SESSION_TOKEN: '   ', PERPLEXITY_COOKIE: '' }]) {
    const spy = perplexityFetchSpy(() => new Response('{}', { status: 200 }));
    const res = await perplexityMod.scrapePerplexity({
      fetch: spy.fetchFn,
      env,
      nowMs: () => perplexityAtMs,
    });
    perplexityAssertPlaceholder(res, perplexityExpectedReasons.missingCred);
    assert.equal(spy.calls.length, 0);
    assert.equal(reconcileCardWindows(card, res).length, 1);
  }

  const spy = perplexityFetchSpy(
    () =>
      new Response('redirect perplexity-secret-abcdef', {
        status: 302,
        headers: { location: 'https://www.perplexity.ai/login?next=perplexity-secret-abcdef' },
      }),
  );
  const res = await perplexityMod.scrapePerplexity({
    fetch: spy.fetchFn,
    env: { PERPLEXITY_COOKIE: perplexityCookieSecret },
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(res, 'Perplexity redirect not followed (HTTP 302)');
  perplexityAssertNoSecrets(res);
  assert.ok(!JSON.stringify(res).includes('login'));
  assert.ok(!JSON.stringify(res).includes('perplexity.ai/login'));
  assert.equal(spy.calls.length, 1);
});

test('perplexity: 429 single-attempt Retry-After, 401, non-2xx, network and text failures never throw or leak (matrix 6)', async () => {
  const card = perplexityTestCard();
  const env = { PERPLEXITY_SESSION_TOKEN: perplexityTokenSecret, PERPLEXITY_COOKIE: perplexityCookieSecret };

  const retrySpy = perplexityFetchSpy(
    () => new Response('slow down perplexity-secret-abcdef', { status: 429, headers: { 'Retry-After': '30' } }),
  );
  const retryRes = await perplexityMod.scrapePerplexity({ fetch: retrySpy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(retryRes, 'Perplexity rate limited (HTTP 429) — retry in 30s');
  perplexityAssertNoSecrets(retryRes);
  assert.equal(retrySpy.calls.length, 1);
  assert.equal(reconcileCardWindows(card, retryRes).length, 1);

  const bare429Spy = perplexityFetchSpy(() => new Response('rate limit', { status: 429 }));
  const bare429 = await perplexityMod.scrapePerplexity({ fetch: bare429Spy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(bare429, 'Perplexity rate limited (HTTP 429)');
  assert.equal(bare429Spy.calls.length, 1);

  const zeroRetrySpy = perplexityFetchSpy(
    () => new Response('rate limit', { status: 429, headers: { 'Retry-After': '0' } }),
  );
  const zeroRetry = await perplexityMod.scrapePerplexity({ fetch: zeroRetrySpy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(zeroRetry, 'Perplexity rate limited (HTTP 429)');
  assert.equal(zeroRetrySpy.calls.length, 1);

  const httpDateSpy = perplexityFetchSpy(
    () =>
      new Response('rate limit', {
        status: 429,
        headers: { 'Retry-After': new Date(perplexityAtMs + 45_000).toUTCString() },
      }),
  );
  const httpDateRes = await perplexityMod.scrapePerplexity({
    fetch: httpDateSpy.fetchFn,
    env,
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(httpDateRes, 'Perplexity rate limited (HTTP 429) — retry in 45s');
  assert.equal(httpDateSpy.calls.length, 1);

  const auth401Spy = perplexityFetchSpy(
    () => new Response(`{"error":"bad token ${perplexityTokenSecret}"}`, { status: 401 }),
  );
  const auth401 = await perplexityMod.scrapePerplexity({ fetch: auth401Spy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(auth401, perplexityExpectedReasons.unauthorized);
  perplexityAssertNoSecrets(auth401);
  assert.equal(auth401Spy.calls.length, 1);

  const fail500Spy = perplexityFetchSpy(
    () => new Response('Internal Error perplexity-secret-abcdef', { status: 500 }),
  );
  const fail500 = await perplexityMod.scrapePerplexity({ fetch: fail500Spy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(fail500, 'Perplexity rate-limit request failed (HTTP 500)');
  perplexityAssertNoSecrets(fail500);
  assert.equal(fail500Spy.calls.length, 1);

  const throwSpy = perplexityFetchSpy(() => {
    throw new Error(`socket hang up ${perplexityTokenSecret}`);
  });
  const throwRes = await perplexityMod.scrapePerplexity({ fetch: throwSpy.fetchFn, env, nowMs: () => perplexityAtMs });
  perplexityAssertPlaceholder(throwRes, perplexityExpectedReasons.requestFailed);
  perplexityAssertNoSecrets(throwRes);
  assert.equal(throwSpy.calls.length, 1);

  const textFailSpy = perplexityFetchSpy(() => {
    const res = new Response('ok', { status: 200 });
    res.text = async () => {
      throw new Error(`body read failed ${perplexityCookieSecret}`);
    };
    return res;
  });
  const textFailRes = await perplexityMod.scrapePerplexity({
    fetch: textFailSpy.fetchFn,
    env,
    nowMs: () => perplexityAtMs,
  });
  perplexityAssertPlaceholder(textFailRes, perplexityExpectedReasons.requestFailed);
  perplexityAssertNoSecrets(textFailRes);
  assert.equal(textFailSpy.calls.length, 1);
});

test('perplexity: SCRAPERS registers only perplexity and all test transport URLs stay on rate-limit/all', () => {
  assert.equal(SCRAPERS['perplexity'], perplexityMod.scrapePerplexity);
  assert.equal(typeof SCRAPERS['perplexity'], 'function');
  assert.equal(typeof SCRAPERS['trae'], 'function');
  assert.equal(typeof SCRAPERS['gemini-app'], 'function');
  assert.equal(typeof SCRAPERS['gemini'], 'function');
  assert.equal('google' in SCRAPERS, false);
  assert.ok(perplexityAllUrls.length >= 20, 'expected transport spies to have recorded URLs');
  for (const url of perplexityAllUrls) {
    assert.equal(url, 'https://www.perplexity.ai/rest/rate-limit/all');
    assert.ok(!url.includes('/rest/sse/'));
    assert.ok(!url.includes('/rest/billing/'));
    assert.ok(!url.includes('/api/user'));
    assert.ok(!url.includes('perplexity-secret-abcdef'));
  }
});
```

- [ ] **Step 2: Run focused test to verify it fails (RED — brand-new module `ERR_MODULE_NOT_FOUND`)**

Run from repo root in Git Bash (only Step 1 applied; `src/scraper/providers/perplexity.ts` does NOT exist yet and `src/scraper/collect.ts` and `config/cards/perplexity.json` are still unmodified):

```bash
npx --no-install tsx --test --test-name-pattern="^perplexity:" test/unit.test.ts; echo "exit=$?"
```

Expected (verified by planner replay on HEAD `d53e228`): process exits `1` (final line `exit=1`), test file module evaluation fails while resolving the new namespace import with `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<abs-path>/src/scraper/providers/perplexity.js' imported from <abs-path>/test/unit.test.ts` (and code `'ERR_MODULE_NOT_FOUND'`), and node test summary prints `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` (0 tests pass; failure happens before any `test(...)` body or `perplexityTestCard()` card-file read runs). This `ERR_MODULE_NOT_FOUND` at module load IS the explicitly valid RED for a brand-new provider module per runbook §5 Stage A line 169. Do NOT proceed if the failure is a SyntaxError, duplicate identifier, or `ENOENT` on `config/cards/perplexity.json` — that would mean a test-block collision or premature card read rather than the missing new module.

- [ ] **Step 3: Implement `perplexity.ts`, card windows/notes, `SCRAPERS` registration and the two `SCRAPERS` count assertions**

Create `src/scraper/providers/perplexity.ts` with this exact complete content (only imports `base.ts` helpers/types; all failure strings fixed and non-secret; module-local constants/helpers unexported so runtime exports are exactly the 2 functions):

Step 3 module (complete Write content):

```ts
// =============================================================================
// Perplexity consumer (perplexity) — remaining query counts via infoBucket
// =============================================================================
// Endpoint: GET https://www.perplexity.ai/rest/rate-limit/all (undocumented consumer
// web endpoint). It reports ONLY remaining_* query counts — no total denominators
// and no authoritative reset timestamps (limits are rolling: Pro Search weekly
// average-use, Research monthly rolling). Never infer denominators from observed
// peak remaining or plan price tables. All rows use infoBucket() (info_only: true,
// neutral INFO chip, no percent bar, never next_pick / headroom / backup) and omit
// resets_at and renewal.
//
// MVP scope is ONE read-only GET — never /rest/billing/credits (credit units are
// unverified USD vs Computer credits), never /api/user (subscription_tier plan
// label unverified; omitted), and NEVER /rest/sse/perplexity_ask or any SSE/chat
// probe (creates threads and burns real query quota). model_specific_limits,
// free_queries and sources.* are intentionally ignored in MVP.
//
// Raw fetch + res.text() (NOT httpJsonMeta): Cloudflare Bot Management challenges
// arrive with a `cf-mitigated: challenge` header OR an HTML `<html>Just a moment…`
// body (sometimes on HTTP 200 or 503). httpJsonMeta runs JSON.parse on 2xx text
// first and throws a generic non-HttpError parse Error, losing the cf-mitigated /
// HTML signal (and its HttpError carries body text we must never echo). Raw
// Response lets us inspect status, cf-mitigated and HTML markers directly, then
// return fixed non-secret strings. Same raw-text reason as gemini-app.ts XSSI.
//
// Auth: trimmed PERPLEXITY_SESSION_TOKEN wins -> Authorization: Bearer <token>
// and NO Cookie header. Otherwise trimmed PERPLEXITY_COOKIE -> Cookie header and
// NO Authorization. Optional PERPLEXITY_USER_AGENT overrides the default Chrome
// UA (pair UA with cf_clearance copied from the same browser). Credentials go
// ONLY to https://www.perplexity.ai with redirect: 'manual' and an HTTP_TIMEOUT_MS
// AbortController cleared in finally around BOTH fetch and res.text(). Never
// read browser cookie stores, never log, never interpolate body / location /
// err.message / cookie / token into unavailable_reason or notes.
//
// Cloudflare / ToS / TLS caveat: plain Node fetch has an unmodified TLS fingerprint
// and is frequently challenged (~50-60% unattended reliability). Fail cleanly to
// the fixed UNAVAILABLE Cloudflare reason; never add browser-TLS impersonation
// deps or bypass solvers and never retry 401/403/429 within a call. Poll only on
// normal minutes SCRAPE_INTERVAL cadence. Card ships shown: false.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  infoBucket,
  parseRetryAfter,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

export interface PerplexityScraperDeps {
  fetch?: typeof globalThis.fetch;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

const PERPLEXITY_URL = 'https://www.perplexity.ai/rest/rate-limit/all';
const PERPLEXITY_DEFAULT_UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36';

const PERPLEXITY_CF_REASON =
  'Perplexity Cloudflare challenge — paste a fresh session cookie or retry later';
const PERPLEXITY_MISSING_CRED_REASON =
  'set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools';
const PERPLEXITY_REQUEST_FAILED_REASON = 'Perplexity rate-limit request failed or timed out';
const PERPLEXITY_401_REASON =
  'Perplexity session token or cookie rejected (HTTP 401) — re-paste PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE';
const PERPLEXITY_INVALID_JSON_REASON = 'Perplexity response was not valid JSON (shape changed)';
const PERPLEXITY_EMPTY_COUNTS_REASON =
  'Perplexity response reported no remaining query counts (all remaining_* fields missing)';

const PERPLEXITY_FIELDS = [
  { key: 'remaining_pro', model_id: 'perplexity-pro', label: 'Pro Search' },
  { key: 'remaining_research', model_id: 'perplexity-research', label: 'Deep Research' },
  { key: 'remaining_labs', model_id: 'perplexity-labs', label: 'Labs' },
  { key: 'remaining_agentic_research', model_id: 'perplexity-agentic', label: 'Agentic Research' },
] as const;

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function perplexityPlaceholder(reason: string): RawBucket {
  return unavailableBucket({
    model_id: 'perplexity-usage',
    provider: 'perplexity',
    display_name: 'Perplexity',
    window_label: 'Query limits',
    tier_type: 'metered',
    reason,
  });
}

export function parsePerplexityRateLimits(payload: unknown): RawBucket[] {
  try {
    if (!isPlainRecord(payload)) return [];
    const rows: RawBucket[] = [];
    for (const field of PERPLEXITY_FIELDS) {
      const n = strictNumber(payload[field.key]);
      if (n === undefined || n < 0) continue;
      rows.push(
        infoBucket({
          provider: 'perplexity',
          model_id: field.model_id,
          display_name: 'Perplexity',
          window_label: field.label,
          balance_count: n,
          balance_unit_label: 'queries',
        }),
      );
    }
    return rows;
  } catch {
    return [];
  }
}

export async function scrapePerplexity(deps?: PerplexityScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const tok =
      typeof env.PERPLEXITY_SESSION_TOKEN === 'string' ? env.PERPLEXITY_SESSION_TOKEN.trim() : '';
    const ck = typeof env.PERPLEXITY_COOKIE === 'string' ? env.PERPLEXITY_COOKIE.trim() : '';
    if (!tok && !ck) {
      return [perplexityPlaceholder(PERPLEXITY_MISSING_CRED_REASON)];
    }
    const atMs = (deps?.nowMs ?? (() => Date.now()))();
    const customUa =
      typeof env.PERPLEXITY_USER_AGENT === 'string' ? env.PERPLEXITY_USER_AGENT.trim() : '';
    const ua = customUa || PERPLEXITY_DEFAULT_UA;

    const headers: Record<string, string> = tok
      ? {
          Authorization: 'Bearer ' + tok,
          Accept: 'application/json',
          Origin: 'https://www.perplexity.ai',
          Referer: 'https://www.perplexity.ai/',
          'X-App-ApiVersion': '2.18',
          'X-App-ApiClient': 'default',
          'User-Agent': ua,
        }
      : {
          Cookie: ck,
          Accept: 'application/json',
          Origin: 'https://www.perplexity.ai',
          Referer: 'https://www.perplexity.ai/',
          'X-App-ApiVersion': '2.18',
          'X-App-ApiClient': 'default',
          'User-Agent': ua,
        };

    const doFetch: typeof globalThis.fetch =
      deps?.fetch ?? ((input, init) => globalThis.fetch(input, init));
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), HTTP_TIMEOUT_MS);
    try {
      const res = await doFetch(PERPLEXITY_URL, {
        method: 'GET',
        headers,
        redirect: 'manual',
        signal: ctrl.signal,
      });

      if (res.status >= 300 && res.status < 400) {
        return [perplexityPlaceholder(`Perplexity redirect not followed (HTTP ${res.status})`)];
      }
      if (res.status === 403 || res.headers.get('cf-mitigated') === 'challenge') {
        return [perplexityPlaceholder(PERPLEXITY_CF_REASON)];
      }
      if (res.status === 429) {
        const sec = parseRetryAfter(res.headers.get('retry-after'), atMs);
        return [
          perplexityPlaceholder(
            sec !== undefined && Number.isFinite(sec) && sec > 0
              ? `Perplexity rate limited (HTTP 429) — retry in ${sec}s`
              : 'Perplexity rate limited (HTTP 429)',
          ),
        ];
      }

      const text = await res.text();
      const lower = text.toLowerCase();
      if (lower.includes('<html') || lower.includes('just a moment')) {
        return [perplexityPlaceholder(PERPLEXITY_CF_REASON)];
      }
      if (res.status === 401) {
        return [perplexityPlaceholder(PERPLEXITY_401_REASON)];
      }
      if (!res.ok) {
        return [perplexityPlaceholder(`Perplexity rate-limit request failed (HTTP ${res.status})`)];
      }

      let parsed: unknown;
      try {
        parsed = JSON.parse(text);
      } catch {
        return [perplexityPlaceholder(PERPLEXITY_INVALID_JSON_REASON)];
      }
      const rows = parsePerplexityRateLimits(parsed);
      return rows.length > 0 ? rows : [perplexityPlaceholder(PERPLEXITY_EMPTY_COUNTS_REASON)];
    } finally {
      clearTimeout(timer);
    }
  } catch {
    return [perplexityPlaceholder(PERPLEXITY_REQUEST_FAILED_REASON)];
  }
}
```

Replace `config/cards/perplexity.json` completely (`Write`) with this exact JSON (keeps all identity fields and `url`, `shown: false`, NO `billing`, NO `perplexity-credits`, 4 optional note windows, truthful `notes` of length 406 ≤ 500 removing stale `"no usage API"`):

Step 3 card JSON (complete Write content):

```json
{
  "id": "perplexity",
  "label": "Perplexity",
  "company": "Perplexity AI",
  "url": "https://www.perplexity.ai/settings/account",
  "website": "https://www.perplexity.ai",
  "palette": "blue",
  "order": 180,
  "aliases": [
    "perplexity",
    "pplx",
    "sonar"
  ],
  "shown": false,
  "windows": [
    {
      "id": "perplexity-pro",
      "label": "Pro Search",
      "kind": "other",
      "tier": "metered",
      "optional": true,
      "display": "note"
    },
    {
      "id": "perplexity-research",
      "label": "Deep Research",
      "kind": "other",
      "tier": "metered",
      "optional": true,
      "display": "note"
    },
    {
      "id": "perplexity-labs",
      "label": "Labs",
      "kind": "other",
      "tier": "metered",
      "optional": true,
      "display": "note"
    },
    {
      "id": "perplexity-agentic",
      "label": "Agentic Research",
      "kind": "other",
      "tier": "metered",
      "optional": true,
      "display": "note"
    }
  ],
  "usage": {},
  "notes": "Hidden by default: remaining-only Perplexity query counts from /rest/rate-limit/all shown as INFO rows (no percent bars, denominators or reset countdowns inferred). Manual PERPLEXITY_SESSION_TOKEN (Bearer) or PERPLEXITY_COOKIE (+ optional PERPLEXITY_USER_AGENT); Cloudflare may challenge Node fetch. Credits (/rest/billing/credits), plan label (/api/user) and pplx developer balance excluded. No SSE probe."
}
```

In `src/scraper/collect.ts`, apply these TWO exact `Edit` replacements (do NOT touch any other `SCRAPERS` key). `collect.ts` is edited only now — after Step 2 RED was recorded.

Step 3 collect.ts Edit A old_string:

```ts
import { scrapeTrae } from './providers/trae.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
import type { LoadedCard } from '../cards/registry.js';
```

Step 3 collect.ts Edit A new_string:

```ts
import { scrapeTrae } from './providers/trae.js';
import { scrapePerplexity } from './providers/perplexity.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
import type { LoadedCard } from '../cards/registry.js';
```

Step 3 collect.ts Edit B old_string:

```ts
  'gemini-app': scrapeGeminiApp,
  'trae': scrapeTrae,
};
```

Step 3 collect.ts Edit B new_string:

```ts
  'gemini-app': scrapeGeminiApp,
  'trae': scrapeTrae,
  'perplexity': scrapePerplexity,
};
```

In `test/unit.test.ts`, update BOTH pre-existing `Object.keys(SCRAPERS).length` assertions from `18` to `19` in the SAME implementation step (they are the ONLY two `Object.keys(SCRAPERS)` occurrences in the file — verified by grep — and must stay at lines 6443 and 7138). Apply these TWO exact `Edit`s with distinct surrounding context blocks (do NOT use bare single-line `replace_all` without verifying there are only these 2, though here all 2 must change):

Step 3 unit count Edit C old_string:

```ts
test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.equal(Object.keys(SCRAPERS).length, 18);
```

Step 3 unit count Edit C new_string:

```ts
test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.equal(Object.keys(SCRAPERS).length, 19);
```

Step 3 unit count Edit D old_string:

```ts
  assert.equal(card.order, 190);
  assert.deepEqual(card.aliases, ['trae', 'trae ai']);
  assert.equal(card.shown, false);
  assert.deepEqual(card.windows, [
    {
      id: 'trae-usage',
      label: 'Plan allowance',
      kind: 'monthly',
      tier: 'periodic_fixed',
      optional: true,
      display: 'percent',
    },
  ]);
  assert.ok(!(card.notes ?? '').includes('console-only'));
  assert.ok((card.notes ?? '').length <= 500);

  assert.equal(Object.keys(SCRAPERS).length, 18);
```

Step 3 unit count Edit D new_string:

```ts
  assert.equal(card.order, 190);
  assert.deepEqual(card.aliases, ['trae', 'trae ai']);
  assert.equal(card.shown, false);
  assert.deepEqual(card.windows, [
    {
      id: 'trae-usage',
      label: 'Plan allowance',
      kind: 'monthly',
      tier: 'periodic_fixed',
      optional: true,
      display: 'percent',
    },
  ]);
  assert.ok(!(card.notes ?? '').includes('console-only'));
  assert.ok((card.notes ?? '').length <= 500);

  assert.equal(Object.keys(SCRAPERS).length, 19);
```

- [ ] **Step 4: Run focused and full tests plus typecheck to verify GREEN**

Run from repo root in Git Bash:

```bash
npx --no-install tsx --test --test-name-pattern="^perplexity:" test/unit.test.ts; echo "exit=$?"
npm test; echo "exit=$?"
npm run typecheck; echo "exit=$?"
```

Expected (verified by planner replay): all three commands exit `0` (three `exit=0` lines). Focused run summary: `ℹ tests 10`, `ℹ pass 10`, `ℹ fail 0` (all 10 test titles start with `perplexity: `). Full `npm test` summary: `ℹ tests 180`, `ℹ pass 180`, `ℹ fail 0` (`170` baseline + `10` new; proves BOTH pre-existing `SCRAPERS` length assertions now pass at `19`). `npm run typecheck` (`tsc --noEmit`) prints no errors and exits `0`.

If a test fails, fix the implementation (NOT the pinned contract numbers/strings, header sets, reason strings or counts) and re-run this step. Tests make ZERO real network calls (every `scrapePerplexity` call passes an explicit injected `fetch` spy and explicit `env`) and read ONLY shipped `config/cards/perplexity.json` via `kiroFs` inside `perplexityTestCard()` — never `data/cards`, `.env`, `data/state.json` or browser stores.

- [ ] **Step 5: Document the three env vars in `.env.example`**

In `.env.example` (LF line endings), use `Edit` with the exact full-line `old_string` and `new_string` below (old block verified to occur **exactly once** at lines 178–180). All three variables are written **blank** (`VAR=`) as required by GC 15/GC 17; comments explain manual DevTools JWT/Cookie copy, Bearer token precedence (no Cookie alongside), cookie names/chunks/`cf_clearance`, UA pairing and Cloudflare risk.

Step 5 .env.example Edit old_string:

```bash
TRAE_GLOBAL_CLUSTER=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

Step 5 .env.example Edit new_string:

```bash
TRAE_GLOBAL_CLUSTER=

# --- Perplexity consumer web (existing card `perplexity`, INFO query counts) ---
# Hidden card `perplexity` (`shown: false`) — NOT developer `pplx-…` API credits.
# Scrapes ONLY `GET https://www.perplexity.ai/rest/rate-limit/all` for remaining_*
# query counts (INFO rows via infoBucket: no percent bar, no denominator, no reset
# countdown). Never calls /rest/billing/credits, /api/user or SSE chat endpoints.
# PERPLEXITY_SESSION_TOKEN: session JWT (`eyJ…`) copied from www.perplexity.ai
# DevTools (Network Authorization header or session cookie value). Trimmed non-blank
# value WINS over cookie and is sent as `Authorization: Bearer` ONLY (no Cookie
# header alongside). Leave blank to use PERPLEXITY_COOKIE instead.
PERPLEXITY_SESSION_TOKEN=
# Full Cookie request header copied from signed-in www.perplexity.ai DevTools ->
# Network -> /rest/rate-limit/all request (include __Secure-next-auth.session-token
# or __Secure-authjs.session-token (or next-auth.session-token / authjs.session-token),
# any .0/.1 chunks in order, and cf_clearance if copied from the same browser). Sent
# as `Cookie` ONLY when PERPLEXITY_SESSION_TOKEN is blank. Never reads browser cookie stores.
PERPLEXITY_COOKIE=
# Optional User-Agent paired with a copied cf_clearance cookie (default: built-in
# Chrome/131 Windows UA when blank). Scrapes at minutes SCRAPE_INTERVAL cadence only;
# Cloudflare Bot Management may challenge plain Node TLS (~50-60% reliability) ->
# UNAVAILABLE Cloudflare reason, re-paste fresh session cookie/token. Never retried.
PERPLEXITY_USER_AGENT=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

- [ ] **Step 6: Document Perplexity in `docs/setup.md` (table row + subsection)**

In `docs/setup.md` apply TWO exact `Edit` replacements. Both `old_string` blocks use complete verbatim lines from `docs/setup.md` and were verified to occur **exactly once** at HEAD `d53e228` (and remain unique after Step 6 Edit 1 — they touch disjoint regions). Do NOT touch pre-existing `sk-ant-sid` example lines 48 and 74.

Step 6 Edit 1 old_string:

```markdown
| `trae` | Trae | Intl USD allowance (basic + bonus) or CN credits pool (hidden card, `shown: false`) | Intl: `TRAE_ACCESS_TOKEN` (IDE JWT); CN: `TRAE_COOKIE` (`.trae.cn` Cookie header from `api.trae.cn` DevTools); optional `TRAE_REGION`, `TRAE_GLOBAL_CLUSTER`, `TRAE_DEVICE_ID` | `api-sg-central.trae.ai` or `api-us-east.trae.ai` `/trae/api/v1/pay/user_current_entitlement_list` · `api.trae.cn/cloudide/api/v3/common/GetUserToken` + `api.trae.cn/trae/api/v2/pay/user_current_entitlement_list` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Step 6 Edit 1 new_string:

```markdown
| `trae` | Trae | Intl USD allowance (basic + bonus) or CN credits pool (hidden card, `shown: false`) | Intl: `TRAE_ACCESS_TOKEN` (IDE JWT); CN: `TRAE_COOKIE` (`.trae.cn` Cookie header from `api.trae.cn` DevTools); optional `TRAE_REGION`, `TRAE_GLOBAL_CLUSTER`, `TRAE_DEVICE_ID` | `api-sg-central.trae.ai` or `api-us-east.trae.ai` `/trae/api/v1/pay/user_current_entitlement_list` · `api.trae.cn/cloudide/api/v3/common/GetUserToken` + `api.trae.cn/trae/api/v2/pay/user_current_entitlement_list` |
| `perplexity` | Perplexity | Consumer web remaining query counts (Pro Search, Deep Research, Labs, Agentic Research) as `INFO` count rows — no denominators or reset countdowns (hidden card, `shown: false`) | `PERPLEXITY_SESSION_TOKEN` (session JWT, Bearer — wins over cookie) or `PERPLEXITY_COOKIE` (full Cookie header); optional `PERPLEXITY_USER_AGENT` | `www.perplexity.ai/rest/rate-limit/all` (GET only) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Step 6 Edit 2 old_string:

```markdown
put tokens in `data/cards/trae.json`.

### Qwen — no public quota endpoint
```

Step 6 Edit 2 new_string:

```markdown
put tokens in `data/cards/trae.json`.

### Perplexity — remaining query counts (`perplexity`)

The existing Perplexity card (`id: "perplexity"`, ships `shown: false`) reports
**remaining-only query counts** from ONE read-only consumer web endpoint:
`GET https://www.perplexity.ai/rest/rate-limit/all`. The response gives remaining
counts with **no total denominators and no authoritative reset timestamps**, so
every row is emitted through `infoBucket()` with `info_only: true`,
`balance_count` and `balance_unit_label: "queries"`:

- `remaining_pro` → `perplexity-pro` (`Pro Search`), `remaining_research` →
  `perplexity-research` (`Deep Research`), `remaining_labs` → `perplexity-labs`
  (`Labs`), `remaining_agentic_research` → `perplexity-agentic` (`Agentic Research`)
  — always emitted in that fixed order when present, all 4 declared
  `"optional": true` with `"kind": "other"`, `"tier": "metered"`, `"display": "note"`.
- Rows render a neutral **`INFO`** chip and text like `600 queries` (an explicit
  `0` remaining is preserved as `0 queries`) with **no percent bar**. Counts are
  never converted to `used_pct` bars, never infer denominators from peak remaining
  or plan price tables, and never carry `resets_at` or a countdown (limits are
  rolling — Pro Search weekly average-use, Research monthly rolling — not fixed
  UTC midnight). `enrichBucket` gives `waste_risk: 'NONE'`, `routing_priority` 1000
  (`PRIORITY.INFO_ONLY`); rows are excluded from `next_pick`, `accountHasHeadroom`
  and `usableBackup`. An info-only card reports provider availability `'info'`
  (never green `available` capacity, never `summary.unavailable` alerts).
- Partial delivery omits the other 3 optional windows cleanly via
  `reconcileCardWindows` (`remaining_labs` alone is enough for 1 row). Only when
  **all four** fields are missing or invalid (or on missing credentials, HTTP or
  JSON failure) does the scraper return ONE undeclared `perplexity-usage`
  `UNAVAILABLE` row so `reconcileCardWindows` never synthesizes duplicate rows.
- `model_specific_limits`, `free_queries` and `sources.*` are ignored in MVP.

**Manual credentials (never auto-reads browser cookie stores or `.env` directly):**

1. `PERPLEXITY_SESSION_TOKEN` (preferred): session JWT (`eyJ…`) copied from
   `www.perplexity.ai` DevTools. When trimmed non-blank it **wins over
   `PERPLEXITY_COOKIE`** and is sent ONLY as `Authorization: Bearer <token>` —
   **no `Cookie` header is sent alongside it** (avoids mixing two sessions).
2. `PERPLEXITY_COOKIE` (fallback when token blank): full `Cookie` request header
   copied from a signed-in `https://www.perplexity.ai/` DevTools → **Network** →
   `/rest/rate-limit/all` request. Include `__Secure-next-auth.session-token` or
   `__Secure-authjs.session-token` (or `next-auth.session-token` /
   `authjs.session-token`), any `.0`/`.1` chunks **in order**, and `cf_clearance`
   if copied from the same browser. Sent as `Cookie` with **no `Authorization`**.

Both are sent ONLY to `https://www.perplexity.ai` with `Accept: application/json`,
`Origin: https://www.perplexity.ai`, `Referer: https://www.perplexity.ai/`,
`X-App-ApiVersion: 2.18`, `X-App-ApiClient: default`, and `User-Agent` from trimmed
`PERPLEXITY_USER_AGENT` when non-blank else a built-in Chrome/131 Windows UA.
Set `PERPLEXITY_USER_AGENT` to the exact browser User-Agent when pasting a
`cf_clearance` cookie — Cloudflare binds `cf_clearance` to its UA. Requests use
`redirect: 'manual'` (3xx refused, never followed) and an `HTTP_TIMEOUT_MS`
`AbortController` timeout. When **neither** credential is set, the scraper makes
**0 HTTP calls** and returns `perplexity-usage` UNAVAILABLE with reason
`set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools`.

**MVP scope cuts (do not re-add without a separate verified plan):** never calls
`/rest/billing/credits` (`balance_cents` units are unverified USD vs Computer
credits — there is **no `perplexity-credits` window or row**), never calls
`/api/user` (`subscription_tier` unverified — plan `limit_label` omitted), and
**NEVER** calls `/rest/sse/perplexity_ask` or any SSE/chat probe (creates threads
and burns real query quota). Developer `pplx-…` API balances are **not** covered:
`pplx-` keys have no balance endpoint and console group balances need a separate
console web session (the card's `"pplx"` alias is only a name search alias).

**Cloudflare / TLS / ToS caveats:** Cloudflare Bot Management frequently
challenges plain Node `fetch` because of its TLS fingerprint (unattended
reliability roughly 50–60%). HTTP 403, header `cf-mitigated: challenge`, or a
case-insensitive HTML `<html` / `Just a moment` body (even on HTTP 200 or 503)
returns UNAVAILABLE with the exact reason `Perplexity Cloudflare challenge — paste
a fresh session cookie or retry later` — re-paste a fresh session cookie/token
(and matching `PERPLEXITY_USER_AGENT`). The scraper never uses a browser-TLS
impersonation dependency, never runs a Cloudflare bypass solver, never follows
redirects, and **never retries** 401/403/429 within a call (poll on normal minutes
`SCRAPE_INTERVAL` cadence). 401 tells you to re-paste the credential; 429 is one
attempt and appends `— retry in <sec>s` when `Retry-After` is a positive integer
or future HTTP-date (`parseRetryAfter`). `unavailable_reason`/`notes` and logs
never contain cookie/token values, `location` URLs, body text or `err.message`.
Card `url` stays `https://www.perplexity.ai/settings/account` (`website` stays
`https://www.perplexity.ai`); show the hidden card manually from the Cards view if
you want it on the dashboard.

### Qwen — no public quota endpoint
```

- [ ] **Step 7: Update `AGENTS.md` Perplexity provider quirk bullet (full-line anchors)**

In `AGENTS.md` under `### Provider quirks that must not regress`, insert the new Perplexity bullet immediately after the Trae bullet (ends at line 328) and immediately before the Claude 429 bullet (starts at line 329). Use `Edit` with the exact full-line `old_string` and `new_string` below (3 complete verbatim lines, verified to occur **exactly once** in `AGENTS.md`). Also do NOT touch the separate `usage_pulse` or `info_only` data-contract bullets above.

Step 7 AGENTS.md Edit old_string:

```markdown
  synthesizes a duplicate `trae-usage`; never interpolate `err.message`,
  `err.body` or cookie/JWT into reasons/`notes` and never log in `trae.ts`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

Step 7 AGENTS.md Edit new_string:

```markdown
  synthesizes a duplicate `trae-usage`; never interpolate `err.message`,
  `err.body` or cookie/JWT into reasons/`notes` and never log in `trae.ts`.
- **Perplexity consumer (`perplexity`) is remaining-only `infoBucket` query counts on one `GET /rest/rate-limit/all` — never percent bars, denominators or credits/SSE probes.**
  MVP calls ONLY `GET https://www.perplexity.ai/rest/rate-limit/all` (`provider`
  `'perplexity'`, hardcoded URL constant unexported) via raw `deps.fetch ?? ((input, init) => globalThis.fetch(input, init))`
  and `await res.text()` — NEVER `httpJsonMeta`/`httpJson` (`httpJsonMeta` runs
  `JSON.parse` on 2xx HTML challenge bodies and throws a generic non-`HttpError`
  Error, losing the `cf-mitigated`/HTML signal). Request `init` has `method: 'GET'`,
  `redirect: 'manual'` and `signal` from an `AbortController` with `HTTP_TIMEOUT_MS`
  timer cleared in inner `finally` wrapping BOTH `doFetch` and `res.text()`; outer
  `try/catch` returns lone placeholder and `scrapePerplexity` never throws.
  `env = deps.env ?? process.env`: trimmed `PERPLEXITY_SESSION_TOKEN` non-blank WINS
  → `Authorization: 'Bearer ' + tok` and NO `Cookie` header (even when cookie also
  set); else trimmed `PERPLEXITY_COOKIE` non-blank → `Cookie: ck` and NO
  `Authorization`; neither → 0 fetch calls and lone `perplexity-usage` placeholder
  with exact reason `'set PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE from www.perplexity.ai DevTools'`.
  Exact header keys on Bearer path: `Authorization`, `Accept: 'application/json'`,
  `Origin: 'https://www.perplexity.ai'`, `Referer: 'https://www.perplexity.ai/'`,
  `'X-App-ApiVersion': '2.18'`, `'X-App-ApiClient': 'default'`, `'User-Agent'`
  (Cookie path swaps `Cookie` for `Authorization` — same other 6 keys). `'User-Agent'`
  is trimmed non-blank `env.PERPLEXITY_USER_AGENT` else default Chrome/131 UA
  constant. `PERPLEXITY_USER_AGENT` pairs UA with copied `cf_clearance`; never
  read browser cookie stores, never log in `perplexity.ts`, never put cookie,
  token, body text, `location` or `err.message` in reasons/`notes`. NEVER call
  `/rest/billing/credits` (no `perplexity-credits` window or row — credit units
  unverified USD vs Computer credits), NEVER `/api/user` (no plan `limit_label`),
  NEVER `/rest/sse/perplexity_ask` or any SSE/chat probe (burns quota/threads), and
  never map `model_specific_limits`, `free_queries` or `sources.*` in MVP.
  `parsePerplexityRateLimits(payload: unknown): RawBucket[]` is a pure never-throwing
  mapper (try/catch → `[]`, plain non-array object only, never `Date.now()` or
  `JSON.stringify(payload)`): maps ONLY `remaining_pro` → `perplexity-pro` (`'Pro Search'`),
  `remaining_research` → `perplexity-research` (`'Deep Research'`), `remaining_labs` →
  `perplexity-labs` (`'Labs'`), `remaining_agentic_research` → `perplexity-agentic`
  (`'Agentic Research'`) in fixed declaration order `[pro, research, labs, agentic]`
  via `strictNumber(raw)` with `n !== undefined && n >= 0` (numeric strings like
  `'600'` accepted as `600`; `''`/`'   '`/`null`/booleans/`NaN`/`Infinity`/`'abc'`
  rejected as missing; negative `< 0` rejected so Zod `balance_count.min(0)` never
  fails; explicit `0` preserved). Each row is `infoBucket` with `provider: 'perplexity'`,
  `display_name: 'Perplexity'`, `window_label` = card label, `balance_count: n`,
  `balance_unit_label: 'queries'`, NO `limit_label`/`notes`/`account`/`last_updated`
  arg (`infoBucket` stamps its own default `last_updated` — tests assert only
  `typeof row.last_updated === 'string'`), giving `tier_type: 'metered'`, `info_only: true`,
  `used_pct: 0` internal placeholder (never rendered as bar — `WindowRow` checks
  `info_only` before `display` and renders `` `${balance_count} ${balance_unit_label}` ``,
  text-render `rowFor` likewise), NO `resets_at` key, NO `renewal`. Returns `[]`
  ONLY when ALL FOUR mapped fields are missing/invalid (labs-only `remaining_labs: 25`
  DOES emit 1 `perplexity-labs` row — overrides spec line 1009 "neither pro nor research"
  wording per WP-08); wrapper turns `[]` into ONE lone undeclared `perplexity-usage`
  placeholder (`unavailableBucket` with `display_name: 'Perplexity'`,
  `window_label: 'Query limits'`, `tier_type: 'metered'`, NO `info_only` — reason exact
  `'Perplexity response reported no remaining query counts (all remaining_* fields missing)'`)
  so `reconcileCardWindows` returns length 1. Parser NEVER emits `unavailableBucket`;
  wrapper NEVER calls `enrichBucket`/`finalizeBuckets`. Four card windows all
  `"optional": true`, `"kind": "other"`, `"tier": "metered"`, `"display": "note"`
  (`display: 'note'` avoids `cards:check` metered+percent warn); partial valid counts
  omit absent optional windows via `reconcileCardWindows`. `info_only` rows enrich to
  `waste_risk: 'NONE'`, `routing_priority: 1000` (`PRIORITY.INFO_ONLY`), `bucketStatus`
  `'info'` (`INFO` chip via `statusMeta`, `providerAvailability` `'info'`), false
  `nextPickEligible`/`usableBackup`, `accountHasHeadroom(card, rows) === false` and
  equal to `accountHasHeadroom(card, [])` — never infer denominators or convert to
  percent bars. `infoBucket` rolling windows have NO reset countdown (`resets_at` omitted).
  Response check order (never echo body/location/secrets): 3xx (`300..399`) →
  `` `Perplexity redirect not followed (HTTP ${res.status})` `` (numeric status only,
  never follows `location`); then `status === 403 || headers.get('cf-mitigated') === 'challenge'`
  → exact Cloudflare reason `'Perplexity Cloudflare challenge — paste a fresh session cookie or retry later'`;
  then `429` → 1 fetch attempt only, `'Perplexity rate limited (HTTP 429)'` or
  `` `Perplexity rate limited (HTTP 429) — retry in ${sec}s` `` when `parseRetryAfter(header, atMs)`
  finite `> 0` (`atMs` from wrapper `deps.nowMs ?? (() => Date.now())` called once);
  then read `text` → case-insensitive `'<html'` or `'just a moment'` substring → same
  Cloudflare reason (catches 200 AND 503 HTML challenge pages and reflected secrets
  are never echoed); then `401` → exact `'Perplexity session token or cookie rejected (HTTP 401) — re-paste PERPLEXITY_SESSION_TOKEN or PERPLEXITY_COOKIE'`,
  other non-2xx → `` `Perplexity rate-limit request failed (HTTP ${res.status})` ``;
  2xx non-HTML `JSON.parse` failure → `'Perplexity response was not valid JSON (shape changed)'`;
  fetch throw/abort/`res.text()` rejection/outer catch → `'Perplexity rate-limit request failed or timed out'`.
  Plain Node `fetch` TLS fingerprint is often Cloudflare-challenged (~50–60% unattended
  reliability): accept UNAVAILABLE at minutes `SCRAPE_INTERVAL`, never add TLS
  impersonation/bypass deps. Card `shown: false` stays, `url` stays
  `'https://www.perplexity.ai/settings/account'` (console link, never derive from
  `website`), no `billing` key, and `SCRAPERS` adds ONLY `'perplexity': scrapePerplexity`
  (update BOTH pre-existing `Object.keys(SCRAPERS).length` test assertions 18 → 19
  in the same commit; runtime exports of `perplexity.ts` are EXACTLY
  `parsePerplexityRateLimits` and `scrapePerplexity` plus type-only `PerplexityScraperDeps`).
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

- [ ] **Step 8: Run all task verification gates and check touched files**

Run every gate from repo root in Git Bash:

```bash
npx --no-install tsx --test --test-name-pattern="^perplexity:" test/unit.test.ts; echo "exit=$?"
npm test; echo "exit=$?"
npm run typecheck; echo "exit=$?"
npm run cards:check; echo "exit=$?"
ls config/cards/*.json | wc -l
grep -n "Object.keys(SCRAPERS)" test/unit.test.ts
git status --short
```

Expected results (clean execution worktree without gitignored `data/` overrides):
- Focused tests: `ℹ tests 10`, `ℹ pass 10`, `ℹ fail 0`, `exit=0`. Full `npm test`: `ℹ tests 180`, `ℹ pass 180`, `ℹ fail 0`, `exit=0`. `npm run typecheck`: no errors, `exit=0`.
- `npm run cards:check`: `exit=0`, output contains `cards: 47 (6 shown)` in a clean checkout (on this machine's main checkout with gitignored `data/cards/github-copilot.json` override it prints `cards: 47 (7 shown)` — accept either `cards: 47 (...)` and assert `cards: 47`), contains the EXACT line `  tmpl  perplexity     Perplexity          4w  shipped` (4 declared windows, `perplexity` remains hidden template), ends with `cards:check OK`, and prints **ZERO `warn` lines mentioning `perplexity`** (and ZERO `warn` lines at all in a clean archive without `data/state.json`, because `tier: "metered"` + `display: "note"` does not trigger the metered+percent warning). `ls config/cards/*.json | wc -l` prints `47` (no new card file added).
- `grep -n "Object.keys(SCRAPERS)" test/unit.test.ts` prints **exactly 2 lines**, at line numbers `6443` and `7138`, and BOTH are `assert.equal(Object.keys(SCRAPERS).length, 19);` — zero `18` left, zero extra `SCRAPERS.length` checks elsewhere.
- `git status --short` shows ONLY these **7 deliverable paths** — 6 unstaged-modified tracked files (` M `) followed by 1 untracked new file (`?? `), in this exact output order (verified in temp git replay):

```text
 M .env.example
 M AGENTS.md
 M config/cards/perplexity.json
 M docs/setup.md
 M src/scraper/collect.ts
 M test/unit.test.ts
?? src/scraper/providers/perplexity.ts
```

  (Gitignored `.superpowers/`, `data/` or `.env` files are not shown by default `git status --short` and must never be staged. Do NOT touch `docs/cards.md`, `package.json`, `README.md`, `dist-ui/` or `src/ui/**`. If any other non-ignored file was modified or created by a command, clean up ONLY your own accidental artifact — never touch others' files.)
- In the implementer task report, explicitly note (a) all 7 deliverables and commit SHA after Step 9, and (b) that `docs/cards.md` still lists `Trae (trae)` and `Perplexity (perplexity)` in its no-scraper table and `17`/`30` counts — intentionally left for the controller's post-WP-09 dedicated `docs(cards)` sweep (after Task 19 true counts are 19 scraper-backed / 28 no-scraper templates at 47 cards, before WP-09).

- [ ] **Step 9: Pre-commit secret scans, stage 7 explicit paths, and commit**

Run the added-lines-only secret scan on the **6 modified tracked files** (NEVER run raw `grep sk-ant-sid docs/setup.md`, which hits pre-existing untouched Claude example lines 48 and 74) and the full-file secret scan on the **1 new module file**: 

```bash
git diff HEAD -U0 -- src/scraper/collect.ts config/cards/perplexity.json test/unit.test.ts .env.example docs/setup.md AGENTS.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/perplexity.ts; echo "exit=$?"
```

Expected: BOTH commands print `exit=1` with NO matched lines above them (grep exit 1 = zero token-pattern matches). If either prints `exit=0` with a matched line, STOP and remove the accidental secret-shaped string from OUR added lines before staging — never touch pre-existing Claude lines.

Stage ONLY the 7 explicit deliverable paths, verify the staged set and commit (no push, no service restart, no `git add .`, no `git add -A`):

```bash
git add src/scraper/providers/perplexity.ts src/scraper/collect.ts config/cards/perplexity.json test/unit.test.ts .env.example docs/setup.md AGENTS.md
git diff --cached --name-only
git commit -m "feat(perplexity): add remaining-count info scraper and card windows"
git status --short
git log -1 --stat
```

Expected: `git diff --cached --name-only` before commit lists exactly these 7 paths (sorted):

```text
.env.example
AGENTS.md
config/cards/perplexity.json
docs/setup.md
src/scraper/collect.ts
src/scraper/providers/perplexity.ts
test/unit.test.ts
```

After commit: `git status --short` prints nothing (clean working tree apart from ignored files); `git log -1 --stat` shows 1 commit with 7 changed files (1 new `perplexity.ts`, 6 modified), zero `dist-ui/` or `docs/cards.md` files, and commit message `feat(perplexity): add remaining-count info scraper and card windows`. Do NOT push.
