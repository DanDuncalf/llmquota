# Grok Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement and register the consumer Grok billing scraper on card `xai` reading read-only Grok CLI OAuth credentials (`GROK_OAUTH_TOKEN` or `~/.grok/auth.json`) and reporting the shared weekly/legacy pool plus positive prepaid wallet from `GET https://cli-chat-proxy.grok.com/v1/billing?format=credits` with best-effort plan label, backed by three optional declared windows, 10 deterministic unit tests covering the full WP-05 matrix with injected transport/fs only, and truthful `.env.example` / `docs/setup.md` / `AGENTS.md` docs in one commit.

**Architecture:** One self-contained provider module `src/scraper/providers/xai.ts` exporting two pure functions (`extractGrokOauthToken(authJson, nowMs)` and `parseGrokBilling(payload, nowMs, opts?)`, neither of which touches wall-clock time or throws) and a thin never-throwing async wrapper `scrapeXai(deps?)` over `httpJsonMeta` (or injected `fetchJson`) and `fs.readFileSync` (or injected `readFile`). The wrapper resolves credentials by strict precedence (`GROK_OAUTH_TOKEN` → `GROK_AUTH_PATH` → `<GROK_HOME>/auth.json` → `<os.homedir()>/.grok/auth.json`), sends the bearer only to `cli-chat-proxy.grok.com` with `x-xai-token-auth: xai-grok-cli` and `redirect: 'manual'`, fetches `/v1/settings` best-effort only after billing HTTP success, and returns raw `RawBucket[]` — or a lone undeclared `xai-billing` `unavailableBucket` when the parser returns `[]` or any failure occurs. Enrichment and account gating stay downstream in `finalizeBuckets()`. Tests append to `test/unit.test.ts` with fresh namespace `grokMod`, `grok*`/`Grok*` helpers, in-memory fixtures and injected `fetchJson`/`readFile` only (zero network calls and zero real `~/.grok` or `.env` reads).

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 (`CardSpecSchema`, `StateSchema`), `node:fs`/`node:os`/`node:path` default imports (`esModuleInterop: true`), shared helpers from `src/scraper/providers/base.ts`, shared headroom/backup helpers from `src/lib/availability.ts`.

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

**WP-05 Grok consumer-specific global constraints (binding on Task 13):**

- **Exact endpoints, headers, timeout, host isolation, and no retries:** Billing calls ONLY `GET https://cli-chat-proxy.grok.com/v1/billing?format=credits` (`GROK_BILLING_URL`, `?format=credits` included). Only after billing HTTP success, best-effort label calls ONLY `GET https://cli-chat-proxy.grok.com/v1/settings` (`GROK_SETTINGS_URL`). Both pass `init` = `{ method: 'GET', redirect: 'manual', headers: { Authorization: 'Bearer ' + token, 'x-xai-token-auth': 'xai-grok-cli', Accept: 'application/json' } }` and 3rd arg `HTTP_TIMEOUT_MS` to `deps.fetchJson ?? httpJsonMeta` (never `httpJson`, which auto-retries 5xx). Bearer token is sent ONLY to host `cli-chat-proxy.grok.com` — NEVER to `api.x.ai` or any other host, never in URLs or `console.*`, and never to `grok.com` cookie endpoints. No inference/chat calls, no `/rest/rate-limits`, no gRPC-web fallback, no `/rest/subscriptions`. Never retry inside a call (401/403/429/5xx make exactly 1 HTTP call and never call `/v1/settings`).
- **Credential precedence and read-only `auth.json` (never refresh/write):** Read `env = deps?.env ?? process.env`. Trimmed `env.GROK_OAUTH_TOKEN` non-blank wins — use it as the opaque bearer and NEVER call `readFile` (and never fall back to `auth.json` when that token fails). Otherwise auth path is: trimmed `GROK_AUTH_PATH` non-blank → that exact path; else trimmed `GROK_HOME` non-blank → `path.join(grokHome, 'auth.json')`; else `path.join(os.homedir(), '.grok', 'auth.json')`. Call `deps.readFile ?? ((p: string) => fs.readFileSync(p, 'utf8'))` at most once, inside `try/catch`, and `JSON.parse` inside `try/catch`. Never write `auth.json`, never read `refresh_token` into any request, never self-refresh, never call token endpoints, never shell out to `grok usage`/`grok agent`. No `keyedAccounts` loop and never stamp `account` (single-account consumer login).
- **`auth.json` token selection rules:** `extractGrokOauthToken` considers ONLY top-level keys starting with `'https://auth.x.ai::'` in `Object.keys` insertion order (first match wins; never lexicographically re-sorted, never `'xai::api_key'` or other scopes). Entry must be a plain non-null non-array object with `entry.auth_mode === 'oidc'`, `entry.key` a string non-blank after `.trim()` (return trimmed `entry.key`), and NOT a Team principal (`entry.principal_type === 'Team'` OR `entry.metadata` plain object with `metadata.principal_type === 'Team'` both skipped). When `entry.expires_at !== undefined` (present, including explicit `null`), `timestampMsFrom(entry.expires_at)` must be finite and `> nowMs` (unparseable present expiry skips entry — never fall back to `create_time`). When `entry.expires_at === undefined` (absent), fallback requires `timestampMsFrom(entry.create_time)` finite and `createdMs + 30 * 24 * 3600 * 1000 > nowMs`. Non-finite `nowMs` returns `undefined`.
- **Pure parser contract and `parseGrokBilling` decision order:** `parseGrokBilling` expects envelope `{ config: { ... } }` where top-level `config` is a plain non-null non-array object (missing/null/array `config` → `[]`). Pure parser NEVER calls `Date.now()` or `resetSecondsFrom`, NEVER emits `unavailableBucket` or `xai-billing`, NEVER calls `enrichBucket`/`finalizeBuckets`, and NEVER throws (body wrapped in `try/catch` returning `[]`; `!Number.isFinite(nowMs)` → `[]`; never `JSON.stringify(payload)` into output). `resets_at` is always `new Date(endMs).toISOString()` and `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))`, with `last_updated: new Date(nowMs).toISOString()` and NO `renewal` and NO `reset_unknown`. Decision order: (1) `cfg.isUnifiedBillingUser === false` (explicit legacy) takes the legacy branch exclusively (never emits a unified row even if `creditUsagePercent` is present): requires `monthlyLimit` and `used` plain objects with `strictNumber(val)` giving `limit > 0` and `used >= 0` and `billingPeriodStart`/`billingPeriodEnd` strings with finite `Date.parse` and `endMs > startMs` → `used_pct = roundPct((used / limit) * 100)` (cents ratio, `roundPct` clamps 0–100 for Zod), legacy duration `160 <= hours <= 176` → `xai-weekly` (`window_label: 'Weekly'`) else `xai-monthly` (`window_label: 'Monthly'`). (2) Otherwise (`isUnifiedBillingUser === true` or flag absent/other) requires valid `currentPeriod` (`start`/`end` strings with finite `Date.parse`, `endMs > startMs`) and chosen window via `type === 'USAGE_PERIOD_TYPE_WEEKLY'` → weekly, `type === 'USAGE_PERIOD_TYPE_MONTHLY'` → monthly, else duration band `160..176` hours → weekly or `672..768` hours (28–32d) → monthly, else no plan row; `limit_window_hours = Math.round(hours * 10) / 10` where `hours = (endMs - startMs) / 3_600_000` (never mixed with `billingPeriodEnd`). In unified branch `creditUsagePercent` used directly via `strictNumber` (`roundPct` → `32.5` stays `32.5`, never `100 - x`): when `cfg.creditUsagePercent === undefined` (proto3 omitted) `used_pct = 0` is allowed ONLY if `isUnifiedBillingUser === true`; present percent must satisfy `0 <= n <= 100` (out-of-range or non-numeric present percent rejected, no clamping of garbage). `onDemandUsed` and `onDemandCap` are NEVER read. All plan rows use `planWindowBucket` with `provider: 'xai'`, `display_name: 'Grok'`, `tier_type: 'periodic_fixed'`, NO `account`, NO `renewal`.
- **`productUsage`, `planLabel`, and `prepaidBalance` rules:** `productUsage` shares NEVER create extra buckets (at most 1 plan row per parser call). Include `notes` on the plan row ONLY when there is at least one valid item (plain object, string `product`, `strictNumber(usagePercent)` finite `>= 0`) AND `creditUsagePercent` resolved to a finite `validPct` in `0..100` AND `Math.abs(sum - validPct) <= 1` (sum of unrounded valid `n` values). Item label is `product.trim().replace(/[^A-Za-z0-9 _.-]/g, '').slice(0, 40).trim()` (skip if empty after sanitize); each part is `${label} ${roundPct(n)}%`, joined by `' · '` and suffixed `' of pool'` (exact `'GrokChat 20% · GrokBuild 12.5% of pool'` on matrix 4). `planLabel` (from `opts?.planLabel`) is `opts.planLabel.trim().slice(0, 40).trim()` when string and non-blank → `limit_label` on plan row (omitted when blank/absent). `prepaidBalance` wallet row: when `cfg.prepaidBalance` is a plain non-null non-array object, `cents = prepaidBalance.val === undefined ? 0 : strictNumber(prepaidBalance.val)` (so `{}` is proto3 `$0.00` = 0, omitted); emit `meteredBucket` `xai-prepaid` ONLY when `cents` finite `> 0` and `roundMoney(cents / 100) > 0`, with `provider: 'xai'`, `display_name: 'Grok'`, `window_label: 'Prepaid wallet'`, `balance_usd: roundMoney(cents / 100)`, `last_updated: new Date(nowMs).toISOString()`, `notes: 'Prepaid wallet balance; spendability as paid overflow unverified'`, and `backup_enabled` **OMITTED / UNSET** (never pass `backup_enabled` to `meteredBucket`; never set true — wallet spendability unverified; `usableBackup` must be false). Never pass `resets_at`, `balance_credits`, or `renewal` on wallet. Return rows as `[planRow?, walletRow?]` (wallet appended after plan row); when only positive wallet is valid, return `[walletRow]` alone. Pure parser returns `[]` only when `rows.length === 0`.
- **Wrapper result and exact failure strings:** `scrapeXai` wraps its whole body in outer `try/catch` and NEVER throws. `parseGrokBilling` result with `parsed.length > 0` is returned as-is (raw `RawBucket[]`, no `enrichBucket`/`finalizeBuckets` inside). `parsed.length === 0` returns lone `unavailableBucket` placeholder (`model_id: 'xai-billing'` undeclared, `provider: 'xai'`, `display_name: 'Grok'`, `window_label: 'Billing'`, `tier_type: 'periodic_fixed'`, `unavailable: true`). Pinned exact `unavailable_reason` strings: missing/blank file token, `readFile` throw, JSON parse error, or `extractGrokOauthToken` undefined → `'No Grok OAuth token found — run grok login or set GROK_OAUTH_TOKEN'` (with 0 HTTP calls); parser `[]` → `'Grok billing response had no usable pool or wallet data'`; billing HTTP 401 → `'Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN'` (exact spec line 334); 403 → `'Grok OAuth token forbidden (HTTP 403) — check plan access or run grok login'`; 429 with finite `retryAfterSeconds > 0` → `` `Grok billing rate limit (HTTP 429) — retry in ${retry}s` `` (e.g. `30` → `'Grok billing rate limit (HTTP 429) — retry in 30s'`), otherwise `'Grok billing rate limit (HTTP 429)'`; any other `HttpError` (incl. 302 manual redirect, 5xx) → `` `Grok billing request failed (HTTP ${err.status})` ``; non-`HttpError` → `'Grok billing request failed or timed out'`; outer unexpected catch → `'Grok billing scrape failed unexpectedly'`. NEVER interpolate `err.message`, `err.body`, `err.url`, `String(err)` or `JSON.stringify(payload)` into `unavailable_reason`/`notes`, and never `console.log`/`console.error`/`console.warn` in `xai.ts`.
- **`/v1/settings` label path and fetch order:** Read `subscription_tier_display` ONLY at top-level `settingsRes.data.subscription_tier_display` when plain string non-blank after trim (nested `{ settings: { ... } }`, numbers, and whitespace-only strings ignored). Settings fetch happens inside its own inner `try/catch` AFTER billing HTTP success and BEFORE `parseGrokBilling` (so `planLabel` is available when building the plan row); any settings error or unusable body leaves `planLabel` undefined and billing rows intact. Consequence: billing HTTP 2xx with no usable pool/wallet attempts settings (2 HTTP calls total) then emits `xai-billing` placeholder; billing HTTP error makes 1 HTTP call and skips settings; missing token makes 0 HTTP calls.
- **Card JSON, registration, hidden template, and version/UI freeze:** `config/cards/xai.json` keeps `id: "xai"`, `label: "Grok"`, `company: "xAI"`, `website: "https://x.ai"`, `palette: "rose"`, `order: 100`, `aliases: ["xai","x.ai","grok","grok-code"]`, `shown: false`, `usage: {}`, and sets `url: "https://grok.com/?_s=usage"` (http(s) URL), 3 optional windows (`xai-weekly`, `xai-monthly`, `xai-prepaid` exact objects below), updated `notes` (no `"no public quota API"` claim, distinguishes consumer pool + wallet from developer `api.x.ai` credits), and NO `billing` key. Register ONLY `'xai': scrapeXai` in `SCRAPERS` (`src/scraper/collect.ts` — card id is `'xai'`, filename `src/scraper/providers/xai.ts`; do NOT touch any other `SCRAPERS` key). Never flip `shown` to `true` and never edit `data/` (including `data/state.json` or `data/cards/`). Do NOT touch `docs/cards.md` (WP-05 is not WP-04/WP-06), `package.json`, `package-lock.json`, `README.md`, `src/ui/**`, or `dist-ui/**` — do NOT run `npm run ui:build`. Stage ONLY the 7 explicit deliverable paths in the task commit; never `git add .` or bare `git add -A`.

## Plan Notes and Reconciliations

- **Task numbering and brief extraction:** WP-05 ships cohesively in **one self-contained task**, `### Task 13: Grok consumer billing scraper, card windows, registration, and docs` ONLY. **Task 14 is `UNUSED`** — `extractGrokOauthToken`, `parseGrokBilling`, and `scrapeXai` are one small cohesive module and splitting wallet/auth-store helpers into a second task would fragment a single file without an independent reviewer gate (allowed by runbook line 470 "and 14 unused unless planner splits wallet/auth store handling" — we do not split). There is NO Task 14 heading and nothing non-task after Task 13. All `##` sections (`Global Constraints`, `Plan Notes and Reconciliations`, `File Structure`) sit BEFORE Task 13, so `task-brief PLAN 13` extracts Task 13 to EOF cleanly (planner verified exit 0, non-empty brief, and `task-brief PLAN 14` exits 3).
- **Verified HEAD and baseline counts (reconciles prompt's `eee0e36` reference):** Actual repo HEAD at planning time is `be0a35d59094e1fb1738bde13815dcbd1dbb35ec` (short `be0a35d`) on branch `feat/quota-scrapers` — WP-04 Ollama Cloud (and Cursor/Windsurf/Kiro) are ALREADY merged here:
  - `src/scraper/collect.ts` `SCRAPERS` (`collect.ts:35-51`) has **15** keys ending at `'ollama-cloud': scrapeOllamaCloud` and does NOT contain `'xai'`; adding `'xai': scrapeXai` brings it to **16**. `import { scrapeXai } from './providers/xai.js';` goes right after `import { scrapeOllamaCloud } from './providers/ollama-cloud.js';` (line 26), matching existing import pattern (`collect.ts` imports providers directly, not via `providers/index.ts`).
  - `test/unit.test.ts` is **4779 lines** and `npm test` passes **136 tests** (`136` baseline + `10` new Grok tests = **146** total after Task 13). WP-04 Ollama tests occupy lines 4141–4779.
  - `npm run cards:check` passes at HEAD: `cards: 46` total (existing card `xai` currently `0w  shipped`). After updating `config/cards/xai.json` with 3 windows and `shown: false`, total stays **`cards: 46`** (WP-05 adds NO card file) and `xai` line becomes `  tmpl  xai            Grok                3w  shipped`. The parenthetical shown count is **6** in a clean git-only checkout (`cards: 46 (6 shown)`) and **7** on the main machine checkout because local gitignored `data/cards` override enables a card — assert `cards: 46` substring, the `xai` `3w` line, `cards:check OK`, and exit code 0, never hardcode the shown parenthetical. Local `data/cards/` on this machine contains only `github-copilot.json` and `openrouter.json` (no `xai` override).
- **Shared `test/unit.test.ts` bindings — verified programmatically via TypeScript AST at HEAD `be0a35d`:**
  - **Already bound — REUSE, never re-import or redeclare:** `test` (line 12), `assert` (line 13), `enrichBucket` (line 19), `usableBackup` (line 29), `accountHasHeadroom` (line 31), `nextPickEligible` (line 33), type `BucketSpec` (line 44), type `NormalizedQuotaBucket` and `Provider` (line 74), `scraperBase` (line 1334 — provides `scraperBase.httpJsonMeta`, `scraperBase.HttpError`, `scraperBase.HTTP_TIMEOUT_MS`), `CardSpecSchema` (line 1651), `reconcileCardWindows` (line 1652), `finalizeBuckets` and `SCRAPERS` (line 1653), type `LoadedCard` (line 1654), and WP-03 Kiro's `kiroFs` (`import * as kiroFs from 'node:fs';` line 3442) and `StateSchema` (line 3443). We reuse **`kiroFs`** for reading `config/cards/xai.json` — NO additional `node:fs` or `node:path` import is added to `test/unit.test.ts` (path tests use regexes `[\\/]` and exact literal paths so Windows `/` vs `\` never break assertions).
  - **New top-level bindings added by Step 1 (all verified ABSENT at HEAD `be0a35d`):** ONE import `import * as grokMod from '../src/scraper/providers/xai.js';` (verified `grokMod` absent), plus `interface GrokCallRecord` and helpers `grokNowMs`, `grokWeeklyPayload`, `grokConfigOf`, `grokTestCard`, `grokSpecFor`, `grokMakeFetch`, `grokAssertPlaceholder`, `grokAssertStateSchema` (all `grok`/`Grok` prefixed; generic `makeBucket`/`mkBucket` never used). All 10 test names start with `'grok: '` so focused run uses `--test-name-pattern="^grok:"`.
  - **Clean brand-new-module RED:** `grokTestCard()` calls `kiroFs.readFileSync` **inside the function body**, which is called only inside `test(...)` bodies — never at top-level module evaluation. And Step 1 has NOT yet modified `src/scraper/collect.ts`, so `collect.ts` loads without importing `xai.js`. Module evaluation of `test/unit.test.ts` therefore fails solely on resolving `../src/scraper/providers/xai.js` with `ERR_MODULE_NOT_FOUND` (never `ENOENT` from reading card JSON).
  - **Typecheck scope note:** `tsconfig.json` `include` is `["src", "src/**/*.json"]`, so `npm run typecheck` (`tsc --noEmit`) checks `src/scraper/providers/xai.ts` and `src/scraper/collect.ts`. `test/unit.test.ts` is executed by `tsx` (type-stripping); running `tsc` directly on the whole file shows pre-existing baseline errors at lines 69–2531 (duplicate identifiers from earlier WPs). Planner additionally ran strict `tsc` on `test/unit.test.ts` and verified **0 errors originate in our appended block** (lines ≥4780). In tests we therefore use `'waste_risk' in row` rather than `row.waste_risk` because TS `RawBucket` (`Omit<..., 'waste_risk' | 'routing_priority' | 'waste_score'>`) omits those keys statically even though absence at runtime is what we assert.
- **`expires_at` absent fallback (choice A) and Team/trim pins (spec lines 240–246 + matrix 6):**
  - We choose **(A)** official spec fallback: when `expires_at` is ABSENT (`=== undefined`), `create_time` is required and parsed via `timestampMsFrom` (ISO string or epoch seconds/ms), valid iff `createdMs + 30 * 24 * 3600 * 1000 > nowMs` (strictly unexpired — exactly `nowMs + 30d` is expired). When `expires_at` is present (`!== undefined`), `create_time` is NEVER consulted if `expires_at` is expired or unparseable (`'not-a-date'`, `null` → skipped). Tested both branches (`29 days ago` ISO `create_time` accepted, `30 days ago` epoch-seconds `create_time` rejected, missing both rejected).
  - Team check inspects BOTH `entry.principal_type === 'Team'` (top-level — explicitly pinned and tested per WP-05 "never picks Team principal entries") AND `entry.metadata` plain object with `metadata.principal_type === 'Team'` (nested `metadata` wording from spec line 246 "metadata is present in the entry"). Other fields checked are only `auth_mode === 'oidc'`, `key` (trimmed non-blank, trimmed token returned — `'  chosen-oidc-token  '` → `'chosen-oidc-token'`), `expires_at`, `create_time`, `principal_type`, `metadata.principal_type`. `refresh_token` is never read or returned (fixture with `refresh_token` alongside `key` and entry with `refresh_token` only both verified). Multiple matching scopes return the first key in `Object.keys` insertion order (test inserts `z-first-inserted` before `a-second-inserted` to prove insertion order, not lexicographic sort).
- **`auth.json` path precedence and `GrokScraperDeps` pin:**
  - Exact interface `export interface GrokScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number; readFile?: (path: string) => string }`. `readFile` is simplest one-arg string reader with default `(p: string): string => fs.readFileSync(p, 'utf8')`. Parameter is optional `deps?: GrokScraperDeps`, so `scrapeXai` is assignable to `ProviderScraper = () => Promise<RawBucket[]>` without cast — proven at compile time by `'xai': scrapeXai` in `SCRAPERS: Record<string, ProviderScraper>` and at test runtime via `const providerFn: import('../src/scraper/providers/base.js').ProviderScraper = grokMod.scrapeXai;` (type-only import expression — adds no top-level import).
  - Precedence: trimmed `GROK_OAUTH_TOKEN` non-blank → used directly (`readFile` spy count `=== 0` asserted). Else `GROK_AUTH_PATH` trimmed → exact string used verbatim (`'custom-dir/custom-auth.json'` even when `GROK_HOME` also set — exact equality asserted). Else `GROK_HOME` trimmed → `path.join(grokHome, 'auth.json')` (test asserts `/^grok-home-test[\\/]auth\.json$/` on captured path). Else `path.join(os.homedir(), '.grok', 'auth.json')` (test with `env: {}` captures stub `readFile` arg and asserts `/[\\/]\.grok[\\/]auth\.json$/` — never touches real disk because stub returns in-memory JSON). Every test call to `scrapeXai` passes an explicit `readFile` (stub or throwing spy) and every HTTP-only test passes `env` containing `GROK_OAUTH_TOKEN` — tests make ZERO real filesystem reads of `~/.grok` or `.env` and ZERO external network calls (transport always injected `fetchJson`, never global `fetch` stub).
- **`parseGrokBilling` envelope, legacy vs unified decision order, and spec line 275 reconciliation:**
  - Envelope pinned to **`{ config: { ... } }`** (spec line 272 "`config.creditUsagePercent`" and ledger WP-05 `Interfaces` "`config` envelope expected from `/v1/billing?format=credits`"; official `billing.rs`/CodexBar credits endpoint returns `{ config: ... }`). A bare config object without top-level `config` (e.g. `{ creditUsagePercent: 10 }`), `config: null`, or `config: []` returns `[]` from pure parser → wrapper emits lone `xai-billing` placeholder with reason `'Grok billing response had no usable pool or wallet data'`. Recorded here in `Interfaces` and used identically in every fixture (`payload.config`).
  - Decision order pins **explicit legacy `isUnifiedBillingUser === false` first and exclusively**: legacy branch ignores `creditUsagePercent` even when `99` is present (tested: fixture with `creditUsagePercent: 99` + legacy 5000/20000 cents emits `xai-monthly` `25`, NOT `99` and NOT `xai-weekly`), never reads `currentPeriod`, and returns no plan row (→ `[]` if no positive wallet) when legacy amounts or `billingPeriodStart`/`billingPeriodEnd` are missing/invalid. Matrix 3 wording "not `xai-weekly` unless duration actually weekly" is pinned as legacy period `hours >= 160 && hours <= 176` → `xai-weekly`, otherwise `xai-monthly` (tested with 30d = `720h` → `xai-monthly` only and 7d = `168h` → `xai-weekly`). Spec line 292 "Do not emit legacy monthly bars for unified users" verified: `isUnifiedBillingUser: true` with `monthlyLimit`/`used` present still emits unified `32.5` row.
  - **Spec line 275 "or legacy ratio corroborates" narrowed per WP-05 matrix 2 pin:** matrix 2 explicitly requires omitted `creditUsagePercent` with `isUnifiedBillingUser === false` and legacy fields absent → unavailable/empty (never fake `0%`). For the remaining case `isUnifiedBillingUser` flag ABSENT + omitted `creditUsagePercent` + valid `currentPeriod`, spec line 275 mentions legacy-ratio corroboration but WP-05 pins pure `creditUsagePercent`/unified mapper behavior; we pin **strict `isUnifiedBillingUser === true` requirement for proto3 omitted zero** (flag absent + omitted percent → `[]` → wrapper `xai-billing` placeholder). Simpler and deterministic; never infers a `0%` bar without explicit unified capability proof. Flag-absent WITH explicit `creditUsagePercent` (e.g. `32.5`) IS accepted in unified branch (spec line 272–274 requires valid `currentPeriod` + percent). Present `creditUsagePercent` must be finite in `0..100` via `strictNumber` (`null`, `'garbage'`, `-1`, `100.5` all rejected → no plan row; exact `0` and `100` accepted). `used_pct = roundPct(pct)` (`32.5` stays `32.5`, never `67.5`).
  - **Unified window selection thresholds (one deterministic predicate):** `type === 'USAGE_PERIOD_TYPE_WEEKLY'` → `weekly`; `type === 'USAGE_PERIOD_TYPE_MONTHLY'` → `monthly`; otherwise (type missing or unrecognized) duration `hours >= 160 && hours <= 176` → `weekly`, `hours >= 672 && hours <= 768` (28–32 days — spec line 282 says "~28–31d", we pin exact 28–32d band 672–768h for tolerance on month-length variance and test exact 30d = 720h) → `monthly`; else `undefined` (no plan row — 24h daily period emits NO plan bar and wrapper emits `xai-billing` placeholder). Explicit `type` wins when recognized even if measured duration differs (test `type: 'USAGE_PERIOD_TYPE_WEEKLY'` with 720h period → `xai-weekly` with measured `limit_window_hours: 720`); `window_label` is `'Weekly'` or `'Monthly'` matching emitted window id (never array position), and `limit_window_hours` is always measured `Math.round(hours * 10) / 10` (`168` and `720` exact integers on matrix fixtures).
- **`productUsage` notes format and ±1 rule (matrix 4):** Shares are percent OF THE SAME pool (spec lines 293–295) — never separate quota windows. Parser returns 1 plan row (`rows.length === 1` for plan-only) asserted. Notes string format pinned exact: parts `` `${label} ${roundPct(n)}%` `` joined with `' · '` plus `' of pool'` → `'GrokChat 20% · GrokBuild 12.5% of pool'` for matrix 4. Sum uses raw numeric `n` values; condition `Math.abs(sum - validPct) <= 1` tested at boundary `33.4` vs `32.5` (diff 0.9 → included, `'GrokChat 33.4% of pool'`) and mismatches `33.6`/`31.4` (diff 1.1) and `0` (diff 32.5 → omitted, `notes === undefined`). Omitted `creditUsagePercent` (proto3 `0` path with `isUnifiedBillingUser: true`) gets no product notes: `validPct` is computed from `strictNumber(cfg.creditUsagePercent)` (`undefined` when `creditUsagePercent === undefined`), so `grokProductNotes` receives `undefined` and returns `undefined` (asserted in test: omitted percent with `productUsage` sum 0.5 gives `used_pct: 0` and `notes: undefined` — never fabricates product note for an omitted-percent bar). Sanitizer strips characters outside `[A-Za-z0-9 _.-]` after trim and slices 40 chars (`'  Grok! Chat\n '` → `'Grok Chat'`, 120-char `'X...'` → exactly 40 `'X'`s). Circular reference test (`config.self = config`, `payload.self = payload`) proves never-throw and no `JSON.stringify(payload)` (output `JSON.stringify` has no circular ref because only sanitized strings/numbers are copied).
- **`prepaidBalance` `{}` proto3 zero, `backup_enabled` unset, wallet-only return, and `usableBackup`:**
  - `prepaidBalance: { val: 1500 }` → `balance_usd = roundMoney(1500 / 100) = 15` and appended AFTER plan row (`rows.length === 2`, `rows[1].model_id === 'xai-prepaid'`). `meteredBucket` is called WITHOUT `backup_enabled` key, so `row.capacity.backup_enabled === undefined` and `'backup_enabled' in row.capacity === false`. `meteredBucket` never writes `resets_at` (asserted `'resets_at' in wallet.capacity === false`); `balance_credits` and `renewal` also absent. Exact `notes` is `'Prepaid wallet balance; spendability as paid overflow unverified'`. Fractional cents `{ val: 123.45 }` → `roundMoney(1.2345)` = `1.2345` (default 4 digits — verified exact).
  - `{ val: 0 }`, `{}` (`val` undefined → proto3 `0` cents per spec lines 297–298), `{ val: -50 }`, `{ val: 'bad' }` (`strictNumber` undefined on present invalid `val`), `null`, array `[{ val: 1500 }]`, and absent `prepaidBalance` all omit `xai-prepaid`. Distinction between `{}` (known `$0.00` wallet → omit row) and absent/null (unknown wallet → omit row) produces the same MVP output (no `$0` non-unavailable metered row), satisfying GC 8 and matrix 5.
  - **Wallet-only rule pinned:** `parseGrokBilling` returns whatever valid rows exist — so `{ config: { prepaidBalance: { val: 2500 } } }` with no valid plan returns `[xai-prepaid]` (`balance_usd === 25`, length 1), and `scrapeXai` returns it as-is whenever `parsed.length > 0` (does NOT wrap or append an unavailable placeholder). Lone `xai-billing` placeholder is emitted ONLY when `parsed.length === 0`. `reconcileCardWindows` adds nothing to either result because all 3 declared windows are `optional: true` (verified `reconcileCardWindows` returns length 1).
  - `usableBackup(b: NormalizedQuotaBucket)` (`src/lib/availability.ts:24-30`) takes ONE enriched bucket and requires `capacity.backup_enabled === true` — tested `usableBackup(finWallet) === false` and `usableBackup(finOnly[0]) === false` after `finalizeBuckets`. Note `nextPickEligible` returns `!b.unavailable` for metered rows (`src/lib/availability.ts:149`) — we do NOT assert `nextPickEligible` false on wallet rows; backup ineligibility is verified through `usableBackup` (and `providerAvailability` `'backup'` path).
- **`planLabel` placement, `/v1/settings` response path, and billing-first fetch order:**
  - `/v1/settings` shape pinned as **top-level** `subscription_tier_display` (`settingsRes.data.subscription_tier_display` — spec line 266 returns `subscription_tier_display` at top level, e.g. `"SuperGrok"`, `"SuperGrok Heavy"`; CodexBar `GrokCLISettingsFetcher.swift` decodes top-level field). Fixture `{ subscription_tier_display: 'SuperGrok' }` yields `limit_label === 'SuperGrok'`; nested `{ settings: { subscription_tier_display: 'NestedIgnored' } }`, `{ subscription_tier_display: 42 }`, `{}`, and `'   '` all yield `limit_label === undefined`.
  - `planLabel` goes on plan row **`limit_label`** (not `notes`), leaving `notes` exclusively for `productUsage` shares. Direct parser test `parseGrokBilling(payload, nowMs, { planLabel: '  SuperGrok Heavy  ' })` asserts `limit_label === 'SuperGrok Heavy'`.
  - Wrapper fetches billing FIRST, and only on billing HTTP success fetches settings inside inner `try/catch` (with identical headers, `method: 'GET'`, `redirect: 'manual'`, `HTTP_TIMEOUT_MS`), then calls `parseGrokBilling(billingPayload, nowFn(), planLabel ? { planLabel } : {})`. Test asserts call URLs in order `['.../v1/billing?format=credits', '.../v1/settings']` and that settings `HttpError(500, url, 'settings body <token>')` or thrown error still returns the valid billing row (`used_pct === 32.5`) with 2 calls and no token leak. On HTTP 200 billing with empty parser output (`parsed.length === 0`), settings was attempted (2 calls) before placeholder return — tests assert `2` explicitly; on billing HTTP failure tests assert exactly `1` call and zero `/v1/settings` calls.
- **Placeholder shape, `reconcileCardWindows`, `finalizeBuckets`, and `StateSchema` verified against real source:**
  - `unavailableBucket` (`base.ts:318-345`) is called with `{ model_id: 'xai-billing', provider: 'xai', display_name: 'Grok', window_label: 'Billing', tier_type: 'periodic_fixed', reason }`. It sets `unavailable: true`, `unavailable_reason: reason`, `notes: reason`, `capacity: { used_pct: 0, reset_in_seconds: 0, limit_label: undefined }`, and its own `last_updated` (`new Date().toISOString()` inside `base.ts` — fine for wrapper-only placeholder; pure parsers never call `unavailableBucket`). `'xai-billing'` is NOT any of the 3 declared window ids (`xai-weekly`, `xai-monthly`, `xai-prepaid`).
  - `reconcileCardWindows(card, delivered)` (`src/scraper/cards.ts:75-94`): `declared` is the 3 ids; line 81–84 returns `delivered` **by exact array reference** when any row is `unavailable` with undeclared `model_id` — tests assert `rec.length === 1`, `rec[0].model_id === 'xai-billing'`, and `rec[0] === res[0]` (element reference preserved; we do not rely on outer array reference for non-placeholder paths). Line 89 `missing` filters `!w.optional` — all 3 card windows have `optional: true`, so weekly-only, legacy-monthly-only, and wallet-only deliveries reconcile to length 1 with absent `xai-monthly`/`xai-prepaid` hidden (never synthesized UNAVAILABLE). Test 10 also asserts 1-day unrecognized period parser `[]` reconciled alone without placeholder would yield 0 non-synthesized rows — placeholder behavior is asserted via wrapper tests.
  - `finalizeBuckets(raw, specFor)` (`src/scraper/collect.ts:89-96`) runs `enrichBucket` → `gateBlockedPlanWindows` → `sortByRoutingPriority`. Tests run `StateSchema.safeParse({ schema_version: 1, generated_at: new Date(nowMs).toISOString(), source: 'real', buckets: fin })` (`StateSchema` `src/types/state-schema.ts:140-149`, `BucketSchema` lines 35–67 with `used_pct` min 0 max 100 and `tier_type` enum) on unified weekly, legacy monthly, `used_pct: 100` (cooled down to `routing_priority === 999` by account gate because 0% free < 10% `MIN_FREE_PCT` → `accountHasHeadroom` false), plan+wallet, and wallet-only rows — all assert `success === true`.
  - `accountHasHeadroom(spec, rows)` (`src/lib/availability.ts:55-73`) takes `spec: BucketSpec | undefined` (`LoadedCard` structurally satisfies `{ windows: ... }` — Kiro test line 3622 and Ollama test line 4269 already call `accountHasHeadroom(card, finalized)`); `nextPickEligible(specFor, buckets)` (`availability.ts:141-152`) takes `specFor: (provider: Provider) => BucketSpec | undefined` and returns predicate `(b) => boolean`. Tests call `accountHasHeadroom(card, fin)` and `nextPickEligible(grokSpecFor(card), fin)(fin[0])` with those exact signatures.
- **Card JSON `url`, `usage`, `notes`, `windows`, `billing` and palette checks:**
  - `url` pinned to **`"https://grok.com/?_s=usage"`** (spec line 310 explicitly offers `https://grok.com/?_s=usage` or `https://grok.com`): valid http(s) per `httpUrl` refinement (`src/cards/spec.ts:81-91` checks `new URL(u).protocol` in `http:`/`https:` — query string fine) and opens Grok's usage view directly for plan/expired-token troubleshooting. `website` stays `"https://x.ai"` (company homepage — `AGENTS.md` two-URL rule: console on `grok.com`, company site `x.ai`, never derive one from the other). `palette: "rose"` already in `PALETTE_NAMES` (`src/cards/vocab.ts:21`); `kind` values `'weekly'`, `'monthly'`, `'metered'` in `WINDOW_KINDS` (`vocab.ts:28-35`); `display` values `'percent'`, `'currency'` in `WINDOW_DISPLAYS` (`vocab.ts:41`); `CardWindowSchema` `hours` positive ≤9600 (`168` valid; omitted on monthly/prepaid); `CardSpecSchema.notes` max 500 — our new notes string is **211 chars** (verified). `"usage": {}` is written explicitly in JSON (schema defaults it to `{}` too; raw file also satisfies `card.usage` deep-equal `{}` after parse). No `billing` key on disk and `card.billing === undefined` asserted (GC: billing dates declared by user or verified provider — never inferred from `currentPeriod.end` or unverified `/rest/subscriptions`, spec lines 315–319).
  - Exact 3 window objects (all `optional: true`):
    - `xai-weekly`: `id`, `label: "Weekly"`, `kind: "weekly"`, `tier: "periodic_fixed"`, `hours: 168`, `optional: true`, `display: "percent"`.
    - `xai-monthly`: `id`, `label: "Monthly"`, `kind: "monthly"`, `tier: "periodic_fixed"`, `optional: true`, `display: "percent"` (no `hours` — monthly lengths vary 672–768h).
    - `xai-prepaid`: `id`, `label: "Prepaid wallet"`, `kind: "metered"`, `tier: "metered"`, `optional: true`, `display: "currency"`.
- **Transport safety and secret hygiene verified against `base.ts`:**
  - `httpJsonMeta<T>(url, init?, timeoutMs?)` (`base.ts:152-181`) is single-attempt (never auto-retries 401/403/429/5xx), defaults `redirect: 'manual'` and we pass `redirect: 'manual'` explicitly, passes `signal` with `HTTP_TIMEOUT_MS` (`base.ts:85` = `Number(process.env.SCRAPE_HTTP_TIMEOUT_MS ?? 15_000)`, 15s default in 10–15s band) to `fetch`, and throws `HttpError(status, url, text.slice(0, 400), parseRetryAfter(res.headers.get('retry-after')))` on non-2xx. Note `HttpError.message` is `` `HTTP ${status} from ${url}` `` (`base.ts:94`) and `err.body` holds up to 400 chars of response body — wrapper reads ONLY `err.status` and `err.retryAfterSeconds` via `err instanceof HttpError` and fixed templates, NEVER `.message`/`.body`/`String(err)`/`err.stack`. Tests construct `HttpError` with fake token inside BOTH `url` query and `body` to prove zero leak into `JSON.stringify(result)`. `HttpError` non-`instanceof` across realms isn't an issue inside single Node process (`HttpError` class imported from same `base.ts`). Non-`HttpError` invalid JSON from `httpJsonMeta` throws `Error('invalid JSON response from ... (HTTP 200)')` → mapped to `'Grok billing request failed or timed out'` (non-secret).
  - `retryAfterSeconds` rule pinned `> 0` finite (e.g. `30` → `'Grok billing rate limit (HTTP 429) — retry in 30s'`); absent, `0`, negative or non-finite → `'Grok billing rate limit (HTTP 429)'`. Wrapper honors backoff by NOT retrying within the call and never caches fake data (daemon `SCRAPE_INTERVAL` minutes between ticks — no tight-loop polling; spec lines 335–337).
  - `planWindowBucket` (`base.ts:419-455`) exact args used: `provider`, `model_id`, `display_name`, `window_label`, `tier_type`, `used_pct`, `reset_in_seconds`, `resets_at`, `limit_window_hours`, `last_updated`, optional `limit_label`, optional `notes` — it sets `capacity.used_pct` verbatim (`base.ts:443`), includes `resets_at` (`line 448`), and accepts **NO `renewal` arg** (never passed, and `'renewal' in row === false` asserted). `meteredBucket` (`base.ts:375-412`) exact args used: `provider`, `model_id`, `display_name`, `window_label`, `balance_usd`, `last_updated`, `notes` — no `backup_enabled`, `resets_at`, `balance_credits` passed. `unavailableBucket` exact args listed above. `roundPct` (`base.ts:31-33`) rounds to 0.1 and clamps 0–100; `roundMoney` (`base.ts:214-217`) default 4 decimals; `strictNumber` (`base.ts:184-189`) rejects `""`/blank strings (so `val: ""` → undefined, not 0); `timestampMsFrom` (`base.ts:192-205`) accepts epoch seconds `1e9..1e11`, epoch ms `1e12..1e13`, and ISO strings within years 2001–2100.
  - Pure parsers determinism: neither calls `Date.now()` or `resetSecondsFrom`; `new Date(nowMs).toISOString()` and `Math.max(0, Math.round((endMs - nowMs)/1000))` derive strictly from passed `nowMs`. Both guard `!Number.isFinite(nowMs)` and wrap bodies in `try/catch`, so `null`, arrays, primitives, non-finite `nowMs`, or self-referential circular objects return `undefined`/`[]` without throwing.
  - `xai.ts` imports ONLY `fs` (`node:fs`), `os` (`node:os`), `path` (`node:path`), the listed `base.ts` helpers (`HTTP_TIMEOUT_MS`, `HttpError`, `httpJsonMeta`, `meteredBucket`, `planWindowBucket`, `roundMoney`, `roundPct`, `strictNumber`, `timestampMsFrom`, `unavailableBucket`), and type `RawBucket` — never `enrichBucket`, `resetSecondsFrom`, `keyedAccounts`, or `src/cards/` runtime code. Constants `GROK_BILLING_URL` etc. are module-local (not exported) so public runtime exports are exactly `extractGrokOauthToken`, `parseGrokBilling`, `scrapeXai` (plus type-only `GrokScraperDeps`) — tests assert literal URL strings rather than comparing a constant to itself.
- **`docs/cards.md` and other intentionally untouched files:** Runbook §5 Stage A line 171 explicitly restricts `docs/cards.md` updates to WP-04 and WP-06 only, and WP-05 contract keeps 7 commit files. `docs/cards.md` currently lists `Grok (xai)` in its no-scraper template table (lines 120, 144); that stale listing is **intentionally NOT edited in WP-05** per scope rule (orchestrator can sweep it after WP-05 or in a later doc pass). `config/cards/xai.json` `notes` IS updated now (mandatory GC 17). `data/`, `.env`, `package.json`/`README.md` version, `src/types/*`, `src/scraper/usage/*`, `src/ui/**` and `dist-ui/` are all untouched (`usage: {}` stays empty — no token-log card wiring specified for WP-05).
- **Secret-scan pre-existing `sk-ant-sid` lines (verified at HEAD `be0a35d`):** `grep -n "sk-ant-sid" docs/setup.md` matches ONLY pre-existing Claude session-key lines **45** (`CLAUDE_SESSION_KEY=sk-ant-sid01-...`) and **71** (`CLAUDE_SESSION_KEY=sk-ant-sid…`). NEVER edit, move, or delete those lines and NEVER run raw `grep sk-ant-sid docs/setup.md` as a pass/fail gate. Use the added-lines-only `git diff HEAD -U0` `grep '^+'` filter on the 6 modified tracked files, plus full-file grep on the new `src/scraper/providers/xai.ts` — both expected `exit=1` (no matches). All fake fixture tokens (`'oidc-token'`, `'xai-developer-key'`, `'fake-grok-oauth-token-123'`, `'file-oidc-bearer'`, etc.) contain no `gho_`/`ghp_`/`sk-ant-sid`/`sk-kimi-`/`github_pat_` substrings (planner verified all added blocks match zero regexes). Note `git diff HEAD` covers staged + unstaged changes vs pre-commit HEAD, so run it BEFORE `git commit`.
- **Replay verification performed by planner (offline, temp dir OUTSIDE repo, junctioned `node_modules`, repo HEAD `be0a35d` sources):** Replayed by extracting the exact code and Old/New blocks **from this plan file** into an isolated temp directory with a `node_modules` junction (no `.env` copied, no network access):
  - Step 2 RED: `npx tsx --test --test-name-pattern="^grok:" test/unit.test.ts` failed at module load with `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '.../src/scraper/providers/xai.js' imported from .../test/unit.test.ts`, summary `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1`, process exit code `1` (valid brand-new-module RED per ledger §5 Stage A line 169 — stated explicitly in Step 2).
  - Step 5 GREEN: focused `npx tsx --test --test-name-pattern="^grok:" test/unit.test.ts` → `ℹ tests 10`, `ℹ pass 10`, `ℹ fail 0` (exit 0); full `npm test` → `ℹ tests 146`, `ℹ pass 146`, `ℹ fail 0` (exit 0, `146 = 136 baseline + 10 new`); `npm run typecheck` → exit 0.
  - `npm run cards:check` → exit 0, `cards: 46 (6 shown)` in clean shipped-only temp dir (`cards: 46` substring asserted), `  tmpl  xai            Grok                3w  shipped`, `cards:check OK`.
  - Steps 6–7 Old/New blocks each matched pristine repo files **exactly once**; both Step 9 secret scans produced `exit=1` (clean). `task-brief` on this plan for task 13 exited 0 with non-empty output and for task 14 exited 3 (`UNUSED`). Temp dirs and junctions were removed afterward; repo `git status --short` shows ONLY this untracked plan markdown and zero commits were made.
- **Live verification (controller-only AFTER Task 13 review is clean — NEVER run by implementer or unit tests):** Follow ledger §7's direct-call snippet (writes zero files, never touches `data/state.json`) with `WP_MODULE="./src/scraper/providers/xai.ts"`, `WP_FN="scrapeXai"`, `WP_SECRET_VARS="GROK_OAUTH_TOKEN"`. Check `Boolean(process.env.GROK_OAUTH_TOKEN)` or `fs.existsSync` of `%USERPROFILE%\.grok\auth.json` without printing contents or reading real tokens into logs. Note `~/.grok/auth.json` is confirmed ABSENT on this machine by controller, so unless `GROK_OAUTH_TOKEN` is present expect `NO CREDENTIAL — unavailable path verified` (or set `GROK_AUTH_PATH` to a non-existent path in child env to verify the exact `'No Grok OAuth token found — run grok login or set GROK_OAUTH_TOKEN'` reason without touching real disk). Never paste raw `unavailable` notes containing account info into ledger and never flip `xai` `shown` to `true`.

## File Structure

- Create `src/scraper/providers/xai.ts` — pure `extractGrokOauthToken(authJson, nowMs)`, pure `parseGrokBilling(payload, nowMs, opts?)`, `GrokScraperDeps`, and never-throwing `scrapeXai(deps?)` wrapper over `httpJsonMeta` with fixed non-secret reasons and undeclared `xai-billing` placeholder.
- Modify `config/cards/xai.json` — existing hidden `xai` card: `url` `https://grok.com/?_s=usage`, 3 `optional: true` declared windows (`xai-weekly`, `xai-monthly`, `xai-prepaid`), `"usage": {}`, updated consumer-pool notes (no stale `"no public quota API"`), no `billing`, identity fields preserved.
- Modify `src/scraper/collect.ts` — add `scrapeXai` import after `scrapeOllamaCloud` and `'xai': scrapeXai` entry in `SCRAPERS` after `'ollama-cloud'`.
- Modify `test/unit.test.ts` — append ONE fresh namespace import (`grokMod`), `grok*`/`Grok*` helpers, and 10 `test('grok: ...')` tests covering WP-05 matrix items 1–7 plus reconciliation, `StateSchema`, `usableBackup`, and registration.
- Modify `.env.example` — blank `GROK_OAUTH_TOKEN=`, `GROK_AUTH_PATH=`, `GROK_HOME=` after Ollama block with read-only OAuth, path precedence, developer-key distinction, and AUP comments.
- Modify `docs/setup.md` — `xai` row in credential table after `ollama-cloud` and `### Grok consumer — Grok CLI OAuth billing pool` subsection after Ollama Cloud before `## Running under WSL2`.
- Modify `AGENTS.md` — concise Grok consumer quirk bullet inserted between Ollama Cloud bullet and Claude 429 bullet (full-line anchors).

---

### Task 13: Grok consumer billing scraper, card windows, registration, and docs

**Files:**
- Create: `src/scraper/providers/xai.ts` (Step 3 — complete module written in one `Write`)
- Modify: `config/cards/xai.json` (Step 4 — complete replacement JSON; keep `shown: false`, no `billing`)
- Modify: `src/scraper/collect.ts:26,50` (Step 4 — one import line after `scrapeOllamaCloud` import, one `'xai': scrapeXai` entry after `'ollama-cloud'` in `SCRAPERS`)
- Test: `test/unit.test.ts` (Step 1 — append complete block at EOF after line 4779)
- Modify: `.env.example:118` (Step 6 — Grok section after `# OLLAMA_HOST=http://127.0.0.1:11434` and before Qwen header)
- Modify: `docs/setup.md:29,457-459` (Step 6 — `xai` credential table row after `ollama-cloud` row, and Grok subsection after Ollama Cloud section before `## Running under WSL2`)
- Modify: `AGENTS.md:204-206` (Step 7 — Grok quirk bullet after Ollama Cloud bullet and before Claude 429 bullet, full-line anchors)

**Interfaces:**
- Consumes (all verified in current repo at HEAD `be0a35d`):
  - From `src/scraper/providers/base.ts` (imported by `xai.ts`):
    - `httpJsonMeta<T>(url: string, init?: RequestInit, timeoutMs?: number): Promise<HttpJsonResult<T>>` where `HttpJsonResult<T>` is `{ data: T; status: number; headers: Headers }` (`base.ts:130-134, 152-181`) — `typeof httpJsonMeta` is the `fetchJson` dep type; wrapper reads only `res.data`.
    - `class HttpError extends Error { constructor(readonly status: number, readonly url: string, readonly body: string, readonly retryAfterSeconds?: number) }` (`base.ts:87-97`) — read ONLY `.status` and `.retryAfterSeconds`, never `.body`, `.message`, `.url` or `String(err)`.
    - `HTTP_TIMEOUT_MS: number` (`base.ts:85` — `Number(process.env.SCRAPE_HTTP_TIMEOUT_MS ?? 15_000)`), `strictNumber(raw: unknown): number | undefined` (`base.ts:184-189` — finite numbers and non-blank numeric strings only), `timestampMsFrom(raw: unknown): number | undefined` (`base.ts:192-205` — epoch seconds/ms or ISO string within years 2001–2100), `roundPct(n: number): number` (`base.ts:31-33` — clamps 0–100 and rounds to 0.1), `roundMoney(n: number, digits = 4): number` (`base.ts:214-217`).
    - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:419-455` — verified arg is `limit_window_hours`; NO `renewal` arg; sets `used_pct` verbatim without clamping so caller passes `roundPct`).
    - `meteredBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_usd?: number; balance_credits?: number; spend_usd?: number; spend_period_label?: string; backup_enabled?: boolean; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:375-412` — sets `tier_type: 'metered'`, `used_pct: 0`, `reset_in_seconds: 0` itself and omits `resets_at`; we never pass `backup_enabled`).
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345` — stamps `last_updated` itself, sets `notes: reason`, `unavailable: true`, `unavailable_reason: reason`).
    - Types `RawBucket` (`Omit<NormalizedQuotaBucket, 'waste_risk' | 'routing_priority' | 'waste_score'>`, `base.ts:12-15`) and `ProviderScraper = () => Promise<RawBucket[]>` (`base.ts:18`). Do NOT import `resetSecondsFrom`, `keyedAccounts`, `enrichBucket` or `httpJson` into `xai.ts`.
  - From `src/lib/availability.ts` / `src/scraper/collect.ts` / `src/scraper/cards.ts` / `src/cards/spec.ts` / `src/types/state-schema.ts` (used in tests via already-bound names):
    - `usableBackup(b: NormalizedQuotaBucket): boolean` (single bucket, `availability.ts:24-30`), `accountHasHeadroom(spec: BucketSpec | undefined, rows: NormalizedQuotaBucket[]): boolean` (`availability.ts:55-73`), `nextPickEligible(specFor: (provider: Provider) => BucketSpec | undefined, buckets: NormalizedQuotaBucket[]): (b: NormalizedQuotaBucket) => boolean` (`availability.ts:141-152`).
    - `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]` (`cards.ts:75-94`), `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined): NormalizedQuotaBucket[]` (`collect.ts:89-96`), `SCRAPERS: Record<string, ProviderScraper>` (`collect.ts:35-51`), `CardSpecSchema` (`src/cards/spec.ts:158`), `StateSchema` (`src/types/state-schema.ts:140`), type `LoadedCard` (`src/cards/registry.ts:39`).
  - Test-only already-bound identifiers reused WITHOUT re-import: `test` (12), `assert` (13), `usableBackup` (29), `accountHasHeadroom` (31), `nextPickEligible` (33), types `NormalizedQuotaBucket`/`Provider` (74), `scraperBase` (1334), `CardSpecSchema` (1651), `reconcileCardWindows` (1652), `finalizeBuckets`/`SCRAPERS` (1653), type `LoadedCard` (1654), `kiroFs` (3442), `StateSchema` (3443).
- Produces (exact runtime/type exports of new file `src/scraper/providers/xai.ts` — no default export, no other runtime exports):
  - `export interface GrokScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number; readFile?: (path: string) => string }` — `readFile` defaults to `(p: string): string => fs.readFileSync(p, 'utf8')`, `nowMs` defaults to `() => Date.now()` (wrapper only), `fetchJson` defaults to `httpJsonMeta`, `env` defaults to `process.env`.
  - `export function extractGrokOauthToken(authJson: unknown, nowMs: number): string | undefined` — pure selector from parsed `auth.json` map: first `Object.keys` insertion-order scope key starting with `'https://auth.x.ai::'` whose entry is a plain object with `auth_mode === 'oidc'`, non-blank trimmed `key`, not Team principal (`principal_type` on entry or `metadata`), and strictly unexpired (`expires_at` when present via `timestampMsFrom > nowMs`; else `create_time` via `timestampMsFrom` with `createMs + 30*24*3600*1000 > nowMs`). Returns trimmed `entry.key`; returns `undefined` on any miss or invalid input; never throws.
  - `export function parseGrokBilling(payload: unknown, nowMs: number, opts?: { planLabel?: string }): RawBucket[]` — pure mapper for `{ config: { ... } }` envelope. Returns 0, 1 or 2 raw `RawBucket` rows (`[planRow?, walletRow?]` where plan is `xai-weekly` or `xai-monthly` and wallet is positive `xai-prepaid`); returns `[]` when no valid plan row and no positive wallet row (never returns `xai-billing` placeholder itself). Never calls `Date.now()`, never throws, attaches no `renewal`.
  - `export async function scrapeXai(deps?: GrokScraperDeps): Promise<RawBucket[]>` — callable zero-arg as `scrapeXai()` for daemon (assignable to `ProviderScraper`), never throws, registered as `'xai': scrapeXai` in `SCRAPERS` in `src/scraper/collect.ts`. Returns raw `parseGrokBilling` rows when `parsed.length > 0`, otherwise a 1-element array containing the undeclared `xai-billing` unavailable placeholder.

- [ ] **Step 1: Write the failing Grok consumer tests (append complete block to `test/unit.test.ts`)**

Append the exact block below to the END of `test/unit.test.ts`, immediately after the final `});` of `test('ollama-cloud: matrix 8 /api/me omitted — every call is GET on a URL ending /api/balance only', ...)` (file is 4779 lines at HEAD `be0a35d`; the final 3 lines `    assert.equal(entry.url.includes('/api/usage'), false);\n  }\n});` occur **exactly once** in the file — use them as the Edit `old_string` and `old_string` + `\n` + block below as `new_string`, giving exactly one blank line separation). Only new top-level import is `grokMod` (verified absent); `test`, `assert`, `kiroFs`, `scraperBase`, `StateSchema`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`, and types `Provider`, `LoadedCard`, `NormalizedQuotaBucket` are already bound earlier in the file — **do NOT re-import or redeclare any of them**.

```ts
// -----------------------------------------------------------------------------
// WP-05 Grok consumer (xai): billing pool, legacy cents, prepaid wallet, OIDC
// -----------------------------------------------------------------------------
import * as grokMod from '../src/scraper/providers/xai.js';

interface GrokCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function grokNowMs(): number {
  return Date.parse('2026-12-22T00:00:00.000Z') - 3600_000;
}

function grokWeeklyPayload(): Record<string, unknown> {
  return {
    config: {
      creditUsagePercent: 32.5,
      isUnifiedBillingUser: true,
      currentPeriod: {
        type: 'USAGE_PERIOD_TYPE_WEEKLY',
        start: '2026-12-15T00:00:00.000Z',
        end: '2026-12-22T00:00:00.000Z',
      },
    },
  };
}

function grokConfigOf(payload: Record<string, unknown>): Record<string, unknown> {
  return payload.config as Record<string, unknown>;
}

function grokTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/xai.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/xai.json',
  };
}

function grokSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'xai' ? card : undefined);
}

function grokMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: GrokCallRecord[] } {
  const calls: GrokCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function grokAssertPlaceholder(
  rows: ReturnType<typeof grokMod.parseGrokBilling>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  const b = rows[0];
  assert.equal(b.model_id, 'xai-billing');
  assert.equal(b.provider, 'xai');
  assert.equal(b.display_name, 'Grok');
  assert.equal(b.window_label, 'Billing');
  assert.equal(b.tier_type, 'periodic_fixed');
  assert.equal(b.unavailable, true);
  assert.equal(b.account, undefined);
  assert.ok(!['xai-weekly', 'xai-monthly', 'xai-prepaid'].includes(b.model_id));
  if (expectedReason !== undefined) {
    assert.equal(b.unavailable_reason, expectedReason);
  } else {
    assert.ok((b.unavailable_reason ?? '').length > 0);
  }
}

function grokAssertStateSchema(buckets: NormalizedQuotaBucket[], nowMs: number): void {
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets,
  });
  assert.equal(parsed.success, true, parsed.success ? '' : JSON.stringify(parsed.error.issues));
}

test('grok: matrix 1 unified weekly maps used percent, duration, reset, card spec and hidden monthly', () => {
  const nowMs = grokNowMs();
  const payload = grokWeeklyPayload();
  grokConfigOf(payload).onDemandUsed = { val: 95 };
  grokConfigOf(payload).onDemandCap = { val: 100 };
  const rows = grokMod.parseGrokBilling(payload, nowMs);
  assert.equal(rows.length, 1);
  const w = rows[0];
  assert.equal(w.model_id, 'xai-weekly');
  assert.equal(w.provider, 'xai');
  assert.equal(w.display_name, 'Grok');
  assert.equal(w.window_label, 'Weekly');
  assert.equal(w.tier_type, 'periodic_fixed');
  assert.equal(w.capacity.used_pct, 32.5);
  assert.equal(w.capacity.used_pct === 100 - 32.5, false);
  assert.equal(w.capacity.limit_window_hours, 168);
  assert.equal(w.capacity.resets_at, '2026-12-22T00:00:00.000Z');
  assert.equal(w.capacity.reset_in_seconds, 3600);
  assert.equal(w.last_updated, new Date(nowMs).toISOString());
  assert.equal(w.renewal, undefined);
  assert.equal('renewal' in w, false);
  assert.equal(w.notes, undefined);
  assert.equal(w.capacity.limit_label, undefined);
  assert.equal(w.account, undefined);
  assert.equal('waste_risk' in w, false);
  assert.equal('routing_priority' in w, false);

  const card = grokTestCard();
  assert.equal(card.id, 'xai');
  assert.equal(card.label, 'Grok');
  assert.equal(card.company, 'xAI');
  assert.equal(card.url, 'https://grok.com/?_s=usage');
  assert.equal(card.website, 'https://x.ai');
  assert.equal(card.palette, 'rose');
  assert.equal(card.order, 100);
  assert.deepEqual(card.aliases, ['xai', 'x.ai', 'grok', 'grok-code']);
  assert.equal(card.shown, false);
  assert.deepEqual(card.usage, {});
  assert.equal(card.billing, undefined);
  assert.equal(card.notes?.includes('no public quota API'), false);
  assert.deepEqual(card.windows.map((win) => win.id), ['xai-weekly', 'xai-monthly', 'xai-prepaid']);
  assert.ok(card.windows.every((win) => win.optional === true));
  assert.equal(card.windows[0].hours, 168);
  assert.equal(card.windows[1].hours, undefined);
  assert.equal(card.windows[2].kind, 'metered');
  assert.equal(card.windows[2].display, 'currency');

  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 1, 'optional xai-monthly and xai-prepaid stay hidden');
  assert.equal(reconciled[0].model_id, 'xai-weekly');
  const fin = finalizeBuckets(reconciled, grokSpecFor(card));
  grokAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);
  assert.equal(nextPickEligible(grokSpecFor(card), fin)(fin[0]), true);
});

test('grok: matrix 2 proto3 omitted zero percent only for unified with valid period', async () => {
  const nowMs = grokNowMs();
  const zeroUnified = grokWeeklyPayload();
  delete grokConfigOf(zeroUnified).creditUsagePercent;
  const zeroRows = grokMod.parseGrokBilling(zeroUnified, nowMs);
  assert.equal(zeroRows.length, 1);
  assert.equal(zeroRows[0].model_id, 'xai-weekly');
  assert.equal(zeroRows[0].capacity.used_pct, 0);
  assert.equal(zeroRows[0].capacity.resets_at, '2026-12-22T00:00:00.000Z');
  assert.equal(zeroRows[0].capacity.reset_in_seconds, 3600);

  const noPeriodZero = grokWeeklyPayload();
  delete grokConfigOf(noPeriodZero).creditUsagePercent;
  delete grokConfigOf(noPeriodZero).currentPeriod;
  assert.deepEqual(grokMod.parseGrokBilling(noPeriodZero, nowMs), []);

  const legacyFalseOmitted = grokWeeklyPayload();
  grokConfigOf(legacyFalseOmitted).isUnifiedBillingUser = false;
  delete grokConfigOf(legacyFalseOmitted).creditUsagePercent;
  assert.deepEqual(grokMod.parseGrokBilling(legacyFalseOmitted, nowMs), []);

  const flagAbsentOmitted = grokWeeklyPayload();
  delete grokConfigOf(flagAbsentOmitted).isUnifiedBillingUser;
  delete grokConfigOf(flagAbsentOmitted).creditUsagePercent;
  assert.deepEqual(grokMod.parseGrokBilling(flagAbsentOmitted, nowMs), []);

  for (const badPct of [-1, 100.5, 'garbage', null]) {
    const p = grokWeeklyPayload();
    grokConfigOf(p).creditUsagePercent = badPct;
    assert.deepEqual(grokMod.parseGrokBilling(p, nowMs), [], `bad percent ${String(badPct)} rejected`);
  }

  const exact100 = grokWeeklyPayload();
  grokConfigOf(exact100).creditUsagePercent = 100;
  const p100 = grokMod.parseGrokBilling(exact100, nowMs);
  assert.equal(p100[0].capacity.used_pct, 100);
  const card = grokTestCard();
  const fin100 = finalizeBuckets(p100, grokSpecFor(card));
  assert.equal(accountHasHeadroom(card, fin100), false);
  assert.equal(fin100[0].routing_priority, 999);
  grokAssertStateSchema(fin100, nowMs);

  const noDataReason = 'Grok billing response had no usable pool or wallet data';
  for (const emptyPayload of [legacyFalseOmitted, noPeriodZero, { creditUsagePercent: 10 }, null]) {
    const billingMock = grokMakeFetch(() => emptyPayload);
    const res = await grokMod.scrapeXai({
      fetchJson: billingMock.fetchJson,
      env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-m2' },
      nowMs: () => nowMs,
      readFile: () => {
        throw new Error('readFile must not run with env token');
      },
    });
    grokAssertPlaceholder(res, noDataReason);
    assert.equal(billingMock.calls.length, 2, 'HTTP 200 billing attempts best-effort settings before empty parser placeholder');
    const rec = reconcileCardWindows(card, res);
    assert.equal(rec.length, 1);
    assert.equal(rec[0].model_id, 'xai-billing');
    assert.equal(rec[0], res[0]);
  }
});

test('grok: matrix 3 legacy monthly cents fallback, duration rule and explicit legacy precedence', async () => {
  const nowMs = Date.parse('2026-12-11T00:00:00.000Z');
  const legacy = {
    config: {
      isUnifiedBillingUser: false,
      creditUsagePercent: 99,
      monthlyLimit: { val: 20000 },
      used: { val: 5000 },
      billingPeriodStart: '2026-12-01T00:00:00.000Z',
      billingPeriodEnd: '2026-12-31T00:00:00.000Z',
    },
  };
  const rows = grokMod.parseGrokBilling(legacy, nowMs);
  assert.equal(rows.length, 1);
  const m = rows[0];
  assert.equal(m.model_id, 'xai-monthly');
  assert.equal(m.window_label, 'Monthly');
  assert.equal(m.tier_type, 'periodic_fixed');
  assert.equal(m.capacity.used_pct, 25);
  assert.equal(m.capacity.limit_window_hours, 720);
  assert.equal(m.capacity.resets_at, '2026-12-31T00:00:00.000Z');
  assert.equal(m.capacity.reset_in_seconds, 1_728_000);
  assert.equal(m.renewal, undefined);

  const card = grokTestCard();
  assert.equal(reconcileCardWindows(card, rows).length, 1);
  const fin = finalizeBuckets(reconcileCardWindows(card, rows), grokSpecFor(card));
  grokAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);

  const legacyWeekly = {
    config: {
      isUnifiedBillingUser: false,
      monthlyLimit: { val: '8000' },
      used: { val: '2000' },
      billingPeriodStart: '2026-12-08T00:00:00.000Z',
      billingPeriodEnd: '2026-12-15T00:00:00.000Z',
    },
  };
  const wRows = grokMod.parseGrokBilling(legacyWeekly, nowMs);
  assert.equal(wRows.length, 1);
  assert.equal(wRows[0].model_id, 'xai-weekly');
  assert.equal(wRows[0].window_label, 'Weekly');
  assert.equal(wRows[0].capacity.used_pct, 25);
  assert.equal(wRows[0].capacity.limit_window_hours, 168);

  const unifiedIgnoresLegacy = grokWeeklyPayload();
  grokConfigOf(unifiedIgnoresLegacy).monthlyLimit = { val: 20000 };
  grokConfigOf(unifiedIgnoresLegacy).used = { val: 5000 };
  const uRows = grokMod.parseGrokBilling(unifiedIgnoresLegacy, nowMs);
  assert.equal(uRows.length, 1);
  assert.equal(uRows[0].model_id, 'xai-weekly');
  assert.equal(uRows[0].capacity.used_pct, 32.5);

  const badLegacies: unknown[] = [
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 0 }, used: { val: 0 }, billingPeriodStart: '2026-12-01T00:00:00.000Z', billingPeriodEnd: '2026-12-31T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, used: { val: -1 }, billingPeriodStart: '2026-12-01T00:00:00.000Z', billingPeriodEnd: '2026-12-31T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, billingPeriodStart: '2026-12-01T00:00:00.000Z', billingPeriodEnd: '2026-12-31T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, used: { val: 100 }, billingPeriodStart: '2026-12-31T00:00:00.000Z', billingPeriodEnd: '2026-12-01T00:00:00.000Z' } },
    { config: { isUnifiedBillingUser: false, monthlyLimit: { val: 20000 }, used: { val: 100 } } },
  ];
  for (const bad of badLegacies) {
    assert.deepEqual(grokMod.parseGrokBilling(bad, nowMs), []);
    const mock = grokMakeFetch(() => bad);
    const res = await grokMod.scrapeXai({ fetchJson: mock.fetchJson, env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-m3' }, nowMs: () => nowMs });
    grokAssertPlaceholder(res, 'Grok billing response had no usable pool or wallet data');
    assert.equal(mock.calls.length, 2);
  }
});

test('grok: matrix 4 productUsage notes rule, tolerance, sanitization and circular safety', () => {
  const nowMs = grokNowMs();
  const base = grokWeeklyPayload();
  grokConfigOf(base).productUsage = [
    { product: 'GrokChat', usagePercent: 20 },
    { product: 'GrokBuild', usagePercent: 12.5 },
  ];
  const rows = grokMod.parseGrokBilling(base, nowMs);
  assert.equal(rows.length, 1, 'product shares never emit extra buckets');
  assert.equal(rows[0].model_id, 'xai-weekly');
  assert.equal(rows[0].notes, 'GrokChat 20% · GrokBuild 12.5% of pool');
  const card = grokTestCard();
  grokAssertStateSchema(finalizeBuckets(rows, grokSpecFor(card)), nowMs);

  const near = grokWeeklyPayload();
  grokConfigOf(near).productUsage = [{ product: 'GrokChat', usagePercent: 33.4 }];
  assert.equal(grokMod.parseGrokBilling(near, nowMs)[0].notes, 'GrokChat 33.4% of pool');

  for (const badSum of [33.6, 31.4, 0]) {
    const p = grokWeeklyPayload();
    grokConfigOf(p).productUsage = [{ product: 'GrokChat', usagePercent: badSum }];
    const r = grokMod.parseGrokBilling(p, nowMs);
    assert.equal(r.length, 1);
    assert.equal(r[0].notes, undefined, `sum ${badSum} outside ±1 pt omitted`);
  }

  const omittedPct = grokWeeklyPayload();
  delete grokConfigOf(omittedPct).creditUsagePercent;
  grokConfigOf(omittedPct).productUsage = [{ product: 'GrokChat', usagePercent: 0.5 }];
  const omittedRows = grokMod.parseGrokBilling(omittedPct, nowMs);
  assert.equal(omittedRows[0].capacity.used_pct, 0);
  assert.equal(omittedRows[0].notes, undefined, 'omitted proto percent is not an explicit pct for notes');

  const messy = grokWeeklyPayload();
  grokConfigOf(messy).productUsage = [
    { product: '  Grok! Chat\n ', usagePercent: '20' },
    { product: 'GrokBuild', usagePercent: 12.5 },
    null,
    { product: 'BadShare', usagePercent: 'oops' },
    'not-an-object',
  ];
  assert.equal(grokMod.parseGrokBilling(messy, nowMs)[0].notes, 'Grok Chat 20% · GrokBuild 12.5% of pool');

  const longName = 'X'.repeat(120);
  const longProd = grokWeeklyPayload();
  grokConfigOf(longProd).productUsage = [{ product: longName, usagePercent: 32.5 }];
  const longNotes = grokMod.parseGrokBilling(longProd, nowMs)[0].notes ?? '';
  assert.equal(longNotes, `${'X'.repeat(40)} 32.5% of pool`);

  const circular = grokWeeklyPayload();
  const cycCfg = grokConfigOf(circular);
  cycCfg.productUsage = [{ product: 'GrokChat', usagePercent: 32.5 }];
  cycCfg.self = cycCfg;
  circular.self = circular;
  const circRows = grokMod.parseGrokBilling(circular, nowMs);
  assert.equal(circRows.length, 1);
  assert.equal(circRows[0].notes, 'GrokChat 32.5% of pool');
  assert.equal(JSON.stringify(circRows).includes('self'), false);
});

test('grok: matrix 5 prepaid wallet positive-only, {} proto zero, backup_enabled unset and non-backup', async () => {
  const nowMs = grokNowMs();
  const withWallet = grokWeeklyPayload();
  grokConfigOf(withWallet).prepaidBalance = { val: 1500 };
  const rows = grokMod.parseGrokBilling(withWallet, nowMs);
  assert.equal(rows.length, 2);
  assert.equal(rows[0].model_id, 'xai-weekly');
  const w = rows[1];
  assert.equal(w.model_id, 'xai-prepaid');
  assert.equal(w.provider, 'xai');
  assert.equal(w.display_name, 'Grok');
  assert.equal(w.window_label, 'Prepaid wallet');
  assert.equal(w.tier_type, 'metered');
  assert.equal(w.capacity.balance_usd, 15);
  assert.equal(w.capacity.backup_enabled, undefined);
  assert.equal('backup_enabled' in w.capacity, false);
  assert.equal('resets_at' in w.capacity, false);
  assert.equal('balance_credits' in w.capacity, false);
  assert.equal(w.renewal, undefined);
  assert.equal(w.unavailable, undefined);
  assert.equal(w.notes, 'Prepaid wallet balance; spendability as paid overflow unverified');

  const card = grokTestCard();
  const fin = finalizeBuckets(reconcileCardWindows(card, rows), grokSpecFor(card));
  assert.equal(fin.length, 2);
  const finWallet = fin.find((b) => b.model_id === 'xai-prepaid');
  assert.ok(finWallet);
  assert.equal(usableBackup(finWallet), false);
  grokAssertStateSchema(fin, nowMs);

  for (const absentBal of [{ val: 0 }, {}, { val: -50 }, { val: 'bad' }, null, [{ val: 1500 }]]) {
    const p = grokWeeklyPayload();
    grokConfigOf(p).prepaidBalance = absentBal;
    const r = grokMod.parseGrokBilling(p, nowMs);
    assert.equal(r.length, 1, `${JSON.stringify(absentBal)} wallet omitted`);
    assert.equal(r[0].model_id, 'xai-weekly');
  }

  const walletOnly = { config: { prepaidBalance: { val: 2500 } } };
  const wOnlyRows = grokMod.parseGrokBilling(walletOnly, nowMs);
  assert.equal(wOnlyRows.length, 1);
  assert.equal(wOnlyRows[0].model_id, 'xai-prepaid');
  assert.equal(wOnlyRows[0].capacity.balance_usd, 25);
  assert.equal(reconcileCardWindows(card, wOnlyRows).length, 1);
  const finOnly = finalizeBuckets(wOnlyRows, grokSpecFor(card));
  assert.equal(usableBackup(finOnly[0]), false);
  grokAssertStateSchema(finOnly, nowMs);

  const frac = { config: { prepaidBalance: { val: 123.45 } } };
  assert.equal(grokMod.parseGrokBilling(frac, nowMs)[0].capacity.balance_usd, 1.2345);

  const mock = grokMakeFetch((url) => {
    if (url === 'https://cli-chat-proxy.grok.com/v1/billing?format=credits') return walletOnly;
    throw new scraperBase.HttpError(500, url, 'settings down');
  });
  const scraped = await grokMod.scrapeXai({
    fetchJson: mock.fetchJson,
    env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-wallet' },
    nowMs: () => nowMs,
  });
  assert.equal(scraped.length, 1);
  assert.equal(scraped[0].model_id, 'xai-prepaid');
  assert.equal(scraped[0].capacity.balance_usd, 25);
});

test('grok: matrix 6 extractGrokOauthToken selects non-expired auth.x.ai OIDC entry, never dev key or Team', () => {
  const nowMs = grokNowMs();
  const futureIso = new Date(nowMs + 3600_000).toISOString();
  const fixture = {
    'xai::api_key': { key: 'xai-developer-key', auth_mode: 'oidc', expires_at: futureIso },
    'xai-development-key': { key: 'xai-dev-2' },
    api_key: { key: 'bare-api-key' },
    'https://other.example.com::client': { key: 'other-scope', auth_mode: 'oidc', expires_at: futureIso },
    'https://auth.x.ai::client': { key: 'oidc-token', auth_mode: 'oidc', expires_at: futureIso, refresh_token: 'rt-never-return' },
  };
  assert.equal(grokMod.extractGrokOauthToken(fixture, nowMs), 'oidc-token');

  const expired = {
    'https://auth.x.ai::expired': { key: 'expired-token', auth_mode: 'oidc', expires_at: new Date(nowMs - 1000).toISOString() },
    'https://auth.x.ai::exact-now': { key: 'exact-now-token', auth_mode: 'oidc', expires_at: nowMs },
  };
  assert.equal(grokMod.extractGrokOauthToken(expired, nowMs), undefined);

  const teamAndFallbacks = {
    'https://auth.x.ai::team': { key: 'team-tok', auth_mode: 'oidc', expires_at: futureIso, principal_type: 'Team' },
    'https://auth.x.ai::team-meta': { key: 'team-meta-tok', auth_mode: 'oidc', expires_at: futureIso, metadata: { principal_type: 'Team' } },
    'https://auth.x.ai::wrong-mode': { key: 'api-mode-tok', auth_mode: 'api_key', expires_at: futureIso },
    'https://auth.x.ai::bad-exp': { key: 'bad-exp-tok', auth_mode: 'oidc', expires_at: 'not-a-date', create_time: new Date(nowMs - 1000).toISOString() },
    'https://auth.x.ai::rt-only': { refresh_token: 'rt-only-secret', auth_mode: 'oidc', expires_at: futureIso },
    'https://auth.x.ai::ok': { key: '  chosen-oidc-token  ', auth_mode: 'oidc', expires_at: Math.floor(nowMs / 1000) + 3600 },
  };
  assert.equal(grokMod.extractGrokOauthToken(teamAndFallbacks, nowMs), 'chosen-oidc-token');

  const fallbackOk = {
    'https://auth.x.ai::created': {
      key: 'create-time-token',
      auth_mode: 'oidc',
      create_time: new Date(nowMs - 29 * 24 * 3600 * 1000).toISOString(),
    },
  };
  assert.equal(grokMod.extractGrokOauthToken(fallbackOk, nowMs), 'create-time-token');
  const fallbackTooOld = {
    'https://auth.x.ai::created': {
      key: 'too-old-token',
      auth_mode: 'oidc',
      create_time: Math.floor((nowMs - 30 * 24 * 3600 * 1000) / 1000),
    },
  };
  assert.equal(grokMod.extractGrokOauthToken(fallbackTooOld, nowMs), undefined);
  assert.equal(
    grokMod.extractGrokOauthToken({ 'https://auth.x.ai::no-time': { key: 'k', auth_mode: 'oidc' } }, nowMs),
    undefined,
  );

  const insertionOrder = {
    'https://auth.x.ai::z-first-inserted': { key: 'first-tok', auth_mode: 'oidc', expires_at: futureIso },
    'https://auth.x.ai::a-second-inserted': { key: 'second-tok', auth_mode: 'oidc', expires_at: futureIso },
  };
  assert.equal(grokMod.extractGrokOauthToken(insertionOrder, nowMs), 'first-tok');

  for (const bad of [null, [], 'str', 42, undefined, {}, { 'https://auth.x.ai::blank': { key: '   ', auth_mode: 'oidc', expires_at: futureIso } }]) {
    assert.equal(grokMod.extractGrokOauthToken(bad, nowMs), undefined);
  }
});

test('grok: matrix 6 credential precedence, auth.json path resolution and file failure secrecy', async () => {
  const nowMs = grokNowMs();
  const authFileJson = JSON.stringify({
    'https://auth.x.ai::client': {
      key: 'file-oidc-bearer',
      auth_mode: 'oidc',
      expires_at: new Date(nowMs + 3600_000).toISOString(),
    },
  });

  const envMock = grokMakeFetch(() => grokWeeklyPayload());
  let envReads = 0;
  const envRows = await grokMod.scrapeXai({
    fetchJson: envMock.fetchJson,
    env: { GROK_OAUTH_TOKEN: '  env-grok-oauth-bearer  ', GROK_AUTH_PATH: 'should/not/be/read.json' },
    nowMs: () => nowMs,
    readFile: () => {
      envReads += 1;
      return authFileJson;
    },
  });
  assert.equal(envReads, 0, 'env GROK_OAUTH_TOKEN must never read auth.json');
  assert.equal(envRows[0].model_id, 'xai-weekly');
  assert.equal((envMock.calls[0].init?.headers as Record<string, string>).Authorization, 'Bearer env-grok-oauth-bearer');

  const explicitPaths: string[] = [];
  const explicitRows = await grokMod.scrapeXai({
    fetchJson: grokMakeFetch(() => grokWeeklyPayload()).fetchJson,
    env: { GROK_AUTH_PATH: 'custom-dir/custom-auth.json', GROK_HOME: 'home-dir' },
    nowMs: () => nowMs,
    readFile: (p) => {
      explicitPaths.push(p);
      return authFileJson;
    },
  });
  assert.deepEqual(explicitPaths, ['custom-dir/custom-auth.json']);
  assert.equal(explicitRows[0].model_id, 'xai-weekly');

  const homePaths: string[] = [];
  await grokMod.scrapeXai({
    fetchJson: grokMakeFetch(() => grokWeeklyPayload()).fetchJson,
    env: { GROK_HOME: 'grok-home-test' },
    nowMs: () => nowMs,
    readFile: (p) => {
      homePaths.push(p);
      return authFileJson;
    },
  });
  assert.equal(homePaths.length, 1);
  assert.match(homePaths[0], /^grok-home-test[\\/]auth\.json$/);

  const defaultPaths: string[] = [];
  await grokMod.scrapeXai({
    fetchJson: grokMakeFetch(() => grokWeeklyPayload()).fetchJson,
    env: {},
    nowMs: () => nowMs,
    readFile: (p) => {
      defaultPaths.push(p);
      return authFileJson;
    },
  });
  assert.equal(defaultPaths.length, 1);
  assert.match(defaultPaths[0], /[\\/]\.grok[\\/]auth\.json$/);

  const missingReason = 'No Grok OAuth token found — run grok login or set GROK_OAUTH_TOKEN';
  const readPaths: string[] = [];
  for (const reader of [
    () => { throw new Error('ENOENT: fake-grok-oauth-leak-probe'); },
    () => '{broken-json',
    () => JSON.stringify({ 'xai::api_key': { key: 'xai-developer-key' } }),
  ]) {
    const mock = grokMakeFetch(() => grokWeeklyPayload());
    const res = await grokMod.scrapeXai({
      fetchJson: mock.fetchJson,
      env: { GROK_AUTH_PATH: 'missing-auth.json' },
      nowMs: () => nowMs,
      readFile: (p) => {
        readPaths.push(p);
        return reader();
      },
    });
    grokAssertPlaceholder(res, missingReason);
    assert.equal(mock.calls.length, 0, 'zero HTTP calls when no token resolved');
    assert.equal(JSON.stringify(res).includes('fake-grok-oauth-leak-probe'), false);
    assert.equal(JSON.stringify(res).includes('xai-developer-key'), false);
  }
  assert.equal(readPaths.length, 3);

  const providerFn: import('../src/scraper/providers/base.js').ProviderScraper = grokMod.scrapeXai;
  assert.equal(typeof providerFn, 'function');
});

test('grok: matrix 7 transport URL, headers, timeout, manual redirect and best-effort /v1/settings label', async () => {
  const nowMs = grokNowMs();
  const token = 'fake-grok-oauth-token-123';
  const mock = grokMakeFetch((url) => {
    if (url === 'https://cli-chat-proxy.grok.com/v1/billing?format=credits') return grokWeeklyPayload();
    if (url === 'https://cli-chat-proxy.grok.com/v1/settings') return { subscription_tier_display: 'SuperGrok' };
    throw new Error(`unexpected URL ${url}`);
  });
  const rows = await grokMod.scrapeXai({ fetchJson: mock.fetchJson, env: { GROK_OAUTH_TOKEN: token }, nowMs: () => nowMs });
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'xai-weekly');
  assert.equal(rows[0].capacity.limit_label, 'SuperGrok');
  assert.equal(rows[0].capacity.used_pct, 32.5);
  assert.equal('waste_risk' in rows[0], false);
  assert.equal(mock.calls.length, 2);

  assert.equal(mock.calls[0].url, 'https://cli-chat-proxy.grok.com/v1/billing?format=credits');
  assert.equal(mock.calls[1].url, 'https://cli-chat-proxy.grok.com/v1/settings');
  for (const call of mock.calls) {
    assert.equal(call.url.startsWith('https://cli-chat-proxy.grok.com/'), true);
    assert.equal(call.url.includes('api.x.ai'), false);
    assert.equal(call.url.includes(token), false);
    assert.equal(call.init?.method, 'GET');
    assert.equal(call.init?.redirect, 'manual');
    assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    assert.ok(call.timeoutMs && call.timeoutMs >= 10_000);
    assert.deepEqual(call.init?.headers, {
      Authorization: `Bearer ${token}`,
      'x-xai-token-auth': 'xai-grok-cli',
      Accept: 'application/json',
    });
  }

  const directLabel = grokMod.parseGrokBilling(grokWeeklyPayload(), nowMs, { planLabel: '  SuperGrok Heavy  ' });
  assert.equal(directLabel[0].capacity.limit_label, 'SuperGrok Heavy');

  for (const settingsOutcome of [
    'throw',
    'empty-object',
    'non-string',
    'nested-only',
    'blank-string',
  ] as const) {
    const settingsMock = grokMakeFetch((url) => {
      if (url.endsWith('/v1/billing?format=credits')) return grokWeeklyPayload();
      if (settingsOutcome === 'throw') throw new scraperBase.HttpError(500, url, `settings body ${token}`);
      if (settingsOutcome === 'empty-object') return {};
      if (settingsOutcome === 'non-string') return { subscription_tier_display: 42 };
      if (settingsOutcome === 'nested-only') return { settings: { subscription_tier_display: 'NestedIgnored' } };
      return { subscription_tier_display: '   ' };
    });
    const res = await grokMod.scrapeXai({ fetchJson: settingsMock.fetchJson, env: { GROK_OAUTH_TOKEN: token }, nowMs: () => nowMs });
    assert.equal(res.length, 1, `billing rows survive settings ${settingsOutcome}`);
    assert.equal(res[0].model_id, 'xai-weekly');
    assert.equal(res[0].capacity.used_pct, 32.5);
    assert.equal(res[0].capacity.limit_label, undefined);
    assert.equal(settingsMock.calls.length, 2);
    assert.equal(JSON.stringify(res).includes(token), false);
  }
});

test('grok: matrix 7 HTTP error mapping exact reasons, Retry-After, no retry/settings call, no token leak', async () => {
  const nowMs = grokNowMs();
  const token = 'fake-grok-oauth-secret-leak-check';
  const url = 'https://cli-chat-proxy.grok.com/v1/billing?format=credits';
  const cases: Array<{ err: unknown; reason: string }> = [
    { err: new scraperBase.HttpError(401, `${url}&token=${token}`, `unauthorized ${token}`), reason: 'Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN' },
    { err: new scraperBase.HttpError(403, url, `forbidden ${token}`), reason: 'Grok OAuth token forbidden (HTTP 403) — check plan access or run grok login' },
    { err: new scraperBase.HttpError(429, url, `limited ${token}`, 30), reason: 'Grok billing rate limit (HTTP 429) — retry in 30s' },
    { err: new scraperBase.HttpError(429, url, `limited ${token}`), reason: 'Grok billing rate limit (HTTP 429)' },
    { err: new scraperBase.HttpError(429, url, 'limited', 0), reason: 'Grok billing rate limit (HTTP 429)' },
    { err: new scraperBase.HttpError(302, url, `redirect ${token}`), reason: 'Grok billing request failed (HTTP 302)' },
    { err: new scraperBase.HttpError(503, url, `down ${token}`), reason: 'Grok billing request failed (HTTP 503)' },
    { err: new Error(`network timeout with bearer ${token}`), reason: 'Grok billing request failed or timed out' },
  ];
  for (const c of cases) {
    const mock = grokMakeFetch(() => {
      throw c.err;
    });
    const res = await grokMod.scrapeXai({
      fetchJson: mock.fetchJson,
      env: { GROK_OAUTH_TOKEN: token },
      nowMs: () => nowMs,
      readFile: () => {
        throw new Error('readFile must not run');
      },
    });
    grokAssertPlaceholder(res, c.reason);
    assert.equal(mock.calls.length, 1, 'billing failure makes exactly 1 HTTP call (no settings, no retry)');
    assert.equal(JSON.stringify(res).includes(token), false);
    assert.equal(JSON.stringify(res).includes(String(c.err)), false);
  }
});

test('grok: pure parser envelope, period selection, duration bands, past reset clamp and registration', async () => {
  const nowMs = grokNowMs();
  for (const bad of [null, [], 'str', 42, { creditUsagePercent: 10 }, { config: null }, { config: [] }]) {
    assert.deepEqual(grokMod.parseGrokBilling(bad, nowMs), []);
    assert.deepEqual(grokMod.parseGrokBilling(bad, Number.NaN), []);
  }
  assert.deepEqual(grokMod.parseGrokBilling(grokWeeklyPayload(), Number.NaN), []);

  const noTypeWeekly = grokWeeklyPayload();
  delete (grokConfigOf(noTypeWeekly).currentPeriod as Record<string, unknown>).type;
  assert.equal(grokMod.parseGrokBilling(noTypeWeekly, nowMs)[0].model_id, 'xai-weekly');

  const noTypeMonthly = grokWeeklyPayload();
  grokConfigOf(noTypeMonthly).currentPeriod = {
    start: '2026-12-01T00:00:00.000Z',
    end: '2026-12-31T00:00:00.000Z',
  };
  const mRows = grokMod.parseGrokBilling(noTypeMonthly, nowMs);
  assert.equal(mRows[0].model_id, 'xai-monthly');
  assert.equal(mRows[0].window_label, 'Monthly');
  assert.equal(mRows[0].capacity.limit_window_hours, 720);

  const explicitWeeklyLongPeriod = grokWeeklyPayload();
  grokConfigOf(explicitWeeklyLongPeriod).currentPeriod = {
    type: 'USAGE_PERIOD_TYPE_WEEKLY',
    start: '2026-12-01T00:00:00.000Z',
    end: '2026-12-31T00:00:00.000Z',
  };
  assert.equal(grokMod.parseGrokBilling(explicitWeeklyLongPeriod, nowMs)[0].model_id, 'xai-weekly');
  assert.equal(grokMod.parseGrokBilling(explicitWeeklyLongPeriod, nowMs)[0].capacity.limit_window_hours, 720);

  const oneDayPeriod = grokWeeklyPayload();
  grokConfigOf(oneDayPeriod).currentPeriod = {
    type: 'USAGE_PERIOD_TYPE_DAILY',
    start: '2026-12-21T00:00:00.000Z',
    end: '2026-12-22T00:00:00.000Z',
  };
  assert.deepEqual(grokMod.parseGrokBilling(oneDayPeriod, nowMs), []);
  assert.equal(reconcileCardWindows(grokTestCard(), grokMod.parseGrokBilling(oneDayPeriod, nowMs)).length, 0);

  const pastEnd = grokWeeklyPayload();
  const pastRows = grokMod.parseGrokBilling(pastEnd, Date.parse('2026-12-22T00:05:00.000Z'));
  assert.equal(pastRows[0].capacity.reset_in_seconds, 0);
  assert.equal(pastRows[0].capacity.resets_at, '2026-12-22T00:00:00.000Z');

  assert.equal(SCRAPERS.xai, grokMod.scrapeXai);
  assert.equal(typeof SCRAPERS['xai'], 'function');
  const mock = grokMakeFetch((url) => {
    if (url.endsWith('/v1/billing?format=credits')) return grokWeeklyPayload();
    return { subscription_tier_display: 'SuperGrok' };
  });
  const viaRegistry = await grokMod.scrapeXai({ fetchJson: mock.fetchJson, env: { GROK_OAUTH_TOKEN: 'fake-grok-oauth-reg' }, nowMs: () => nowMs });
  assert.equal(viaRegistry.length, 1);
  assert.equal(viaRegistry[0].provider, 'xai');
  assert.equal('waste_risk' in viaRegistry[0], false, 'wrapper returns raw buckets without enrichBucket');
  assert.equal(viaRegistry[0].account, undefined);
});
```

- [ ] **Step 2: Run focused tests to confirm RED (brand-new module `ERR_MODULE_NOT_FOUND`)**

Run from repo root (do NOT write or stage `src/scraper/providers/xai.ts`, `config/cards/xai.json` windows, or `collect.ts` yet — `xai.ts` must NOT exist on disk for this step):

```bash
npx tsx --test --test-name-pattern="^grok:" test/unit.test.ts
```

Expected: **FAIL at module load** with exit code `1`, error line matching `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '.../src/scraper/providers/xai.js' imported from .../test/unit.test.ts`, and summary `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` (no individual Grok test body runs). This module-load failure is the **valid brand-new-module RED ONLY for Step 1–2 of a brand-new file** per runbook §5 Stage A line 169 — explicitly stated here. It is NOT an `ENOENT` from `config/cards/xai.json` (card JSON read lives inside `grokTestCard()` body, which only runs inside `test()` bodies) and NOT caused by `collect.ts` (not yet edited). If you instead see an assertion failure or `ReferenceError` at module scope (e.g. `grokMod is not defined` or a duplicate identifier), fix the test block placement/import bindings before proceeding — later tests all run against the existing module via namespace `grokMod`.

- [ ] **Step 3: Write the complete `src/scraper/providers/xai.ts` module**

Create `src/scraper/providers/xai.ts` in ONE `Write` call with this complete, exact code (all three exports + `GrokScraperDeps` interface, no stub exports):

```ts
// =============================================================================
// Grok consumer (xai) — subscription pool + prepaid wallet via Grok CLI OAuth
// =============================================================================
// Card `xai` is CONSUMER Grok (SuperGrok / X Premium+ shared pool), NOT developer
// api.x.ai prepaid credits. Reads `GET cli-chat-proxy.grok.com/v1/billing?format=credits`
// with a Grok CLI OIDC bearer from `GROK_OAUTH_TOKEN` or a READ-ONLY `auth.json`.
// Grok CLI refresh tokens are lock-guarded and single-use: never refresh, never
// write auth.json. `creditUsagePercent` is percent USED (never `100 -`). Legacy
// cents apply only when `isUnifiedBillingUser === false`. `xai-prepaid` leaves
// `backup_enabled` unset until wallet spendability is verified on live accounts.
// =============================================================================

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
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

const GROK_BILLING_URL = 'https://cli-chat-proxy.grok.com/v1/billing?format=credits';
const GROK_SETTINGS_URL = 'https://cli-chat-proxy.grok.com/v1/settings';
const GROK_SCOPE_PREFIX = 'https://auth.x.ai::';
const GROK_FALLBACK_TTL_MS = 30 * 24 * 3600 * 1000;
const GROK_WEEKLY_MIN_H = 160;
const GROK_WEEKLY_MAX_H = 176;
const GROK_MONTHLY_MIN_H = 28 * 24;
const GROK_MONTHLY_MAX_H = 32 * 24;

const GROK_MISSING_TOKEN_REASON =
  'No Grok OAuth token found — run grok login or set GROK_OAUTH_TOKEN';
const GROK_EXPIRED_REASON =
  'Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN';
const GROK_FORBIDDEN_REASON =
  'Grok OAuth token forbidden (HTTP 403) — check plan access or run grok login';
const GROK_NO_DATA_REASON =
  'Grok billing response had no usable pool or wallet data';
const GROK_UNEXPECTED_REASON = 'Grok billing scrape failed unexpectedly';
const GROK_WALLET_NOTES =
  'Prepaid wallet balance; spendability as paid overflow unverified';

export interface GrokScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
  readFile?: (path: string) => string;
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function grokPlaceholder(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'xai-billing',
      provider: 'xai',
      display_name: 'Grok',
      window_label: 'Billing',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

function grokBillingErrorReason(err: unknown): string {
  if (err instanceof HttpError) {
    if (err.status === 401) return GROK_EXPIRED_REASON;
    if (err.status === 403) return GROK_FORBIDDEN_REASON;
    if (err.status === 429) {
      const retry = err.retryAfterSeconds;
      return typeof retry === 'number' && Number.isFinite(retry) && retry > 0
        ? `Grok billing rate limit (HTTP 429) — retry in ${retry}s`
        : 'Grok billing rate limit (HTTP 429)';
    }
    return `Grok billing request failed (HTTP ${err.status})`;
  }
  return 'Grok billing request failed or timed out';
}

export function extractGrokOauthToken(
  authJson: unknown,
  nowMs: number,
): string | undefined {
  try {
    if (!isRecord(authJson) || !Number.isFinite(nowMs)) return undefined;
    for (const scopeKey of Object.keys(authJson)) {
      if (!scopeKey.startsWith(GROK_SCOPE_PREFIX)) continue;
      const entry = authJson[scopeKey];
      if (!isRecord(entry) || entry.auth_mode !== 'oidc') continue;
      if (entry.principal_type === 'Team') continue;
      if (isRecord(entry.metadata) && entry.metadata.principal_type === 'Team') continue;
      if (typeof entry.key !== 'string') continue;
      const token = entry.key.trim();
      if (!token) continue;

      if (entry.expires_at !== undefined) {
        const expMs = timestampMsFrom(entry.expires_at);
        if (expMs === undefined || expMs <= nowMs) continue;
      } else {
        const createdMs = timestampMsFrom(entry.create_time);
        if (createdMs === undefined || createdMs + GROK_FALLBACK_TTL_MS <= nowMs) continue;
      }
      return token;
    }
    return undefined;
  } catch {
    return undefined;
  }
}

interface GrokPeriod {
  startMs: number;
  endMs: number;
  hours: number;
}

function parsePeriodPair(startRaw: unknown, endRaw: unknown): GrokPeriod | undefined {
  if (typeof startRaw !== 'string' || typeof endRaw !== 'string') return undefined;
  const startMs = Date.parse(startRaw);
  const endMs = Date.parse(endRaw);
  if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || endMs <= startMs) {
    return undefined;
  }
  return { startMs, endMs, hours: (endMs - startMs) / 3_600_000 };
}

function unifiedWindowFor(typeRaw: unknown, hours: number): 'weekly' | 'monthly' | undefined {
  if (typeRaw === 'USAGE_PERIOD_TYPE_WEEKLY') return 'weekly';
  if (typeRaw === 'USAGE_PERIOD_TYPE_MONTHLY') return 'monthly';
  if (hours >= GROK_WEEKLY_MIN_H && hours <= GROK_WEEKLY_MAX_H) return 'weekly';
  if (hours >= GROK_MONTHLY_MIN_H && hours <= GROK_MONTHLY_MAX_H) return 'monthly';
  return undefined;
}

function grokProductNotes(productUsage: unknown, pct: number | undefined): string | undefined {
  if (pct === undefined || !Array.isArray(productUsage)) return undefined;
  const parts: string[] = [];
  let sum = 0;
  for (const item of productUsage) {
    if (!isRecord(item) || typeof item.product !== 'string') continue;
    const n = strictNumber(item.usagePercent);
    if (n === undefined || n < 0) continue;
    const label = item.product.trim().replace(/[^A-Za-z0-9 _.-]/g, '').slice(0, 40).trim();
    if (!label) continue;
    parts.push(`${label} ${roundPct(n)}%`);
    sum += n;
  }
  if (parts.length === 0 || Math.abs(sum - pct) > 1) return undefined;
  return `${parts.join(' · ')} of pool`;
}

function grokWalletRow(cfg: Record<string, unknown>, nowMs: number): RawBucket | undefined {
  if (!isRecord(cfg.prepaidBalance)) return undefined;
  const rawVal = cfg.prepaidBalance.val;
  const cents = rawVal === undefined ? 0 : strictNumber(rawVal);
  if (cents === undefined || cents <= 0) return undefined;
  const balanceUsd = roundMoney(cents / 100);
  if (balanceUsd <= 0) return undefined;
  return meteredBucket({
    provider: 'xai',
    model_id: 'xai-prepaid',
    display_name: 'Grok',
    window_label: 'Prepaid wallet',
    balance_usd: balanceUsd,
    last_updated: new Date(nowMs).toISOString(),
    notes: GROK_WALLET_NOTES,
  });
}

function grokPlanRow(args: {
  window: 'weekly' | 'monthly';
  usedPct: number;
  period: GrokPeriod;
  nowMs: number;
  planLabel: string;
  notes?: string;
}): RawBucket {
  const isWeekly = args.window === 'weekly';
  return planWindowBucket({
    provider: 'xai',
    model_id: isWeekly ? 'xai-weekly' : 'xai-monthly',
    display_name: 'Grok',
    window_label: isWeekly ? 'Weekly' : 'Monthly',
    tier_type: 'periodic_fixed',
    used_pct: args.usedPct,
    reset_in_seconds: Math.max(0, Math.round((args.period.endMs - args.nowMs) / 1000)),
    resets_at: new Date(args.period.endMs).toISOString(),
    limit_window_hours: Math.round(args.period.hours * 10) / 10,
    last_updated: new Date(args.nowMs).toISOString(),
    ...(args.planLabel ? { limit_label: args.planLabel } : {}),
    ...(args.notes !== undefined ? { notes: args.notes } : {}),
  });
}

export function parseGrokBilling(
  payload: unknown,
  nowMs: number,
  opts?: { planLabel?: string },
): RawBucket[] {
  try {
    if (!Number.isFinite(nowMs) || !isRecord(payload) || !isRecord(payload.config)) return [];
    const cfg = payload.config;
    const planLabel =
      typeof opts?.planLabel === 'string'
        ? opts.planLabel.trim().slice(0, 40).trim()
        : '';
    const rawPct = strictNumber(cfg.creditUsagePercent);
    const validPct = rawPct !== undefined && rawPct >= 0 && rawPct <= 100 ? rawPct : undefined;
    const productNotes = grokProductNotes(cfg.productUsage, validPct);

    let planRow: RawBucket | undefined;
    if (cfg.isUnifiedBillingUser === false) {
      const limitCents = isRecord(cfg.monthlyLimit) ? strictNumber(cfg.monthlyLimit.val) : undefined;
      const usedCents = isRecord(cfg.used) ? strictNumber(cfg.used.val) : undefined;
      const period = parsePeriodPair(cfg.billingPeriodStart, cfg.billingPeriodEnd);
      if (
        limitCents !== undefined &&
        limitCents > 0 &&
        usedCents !== undefined &&
        usedCents >= 0 &&
        period
      ) {
        const windowKind =
          period.hours >= GROK_WEEKLY_MIN_H && period.hours <= GROK_WEEKLY_MAX_H
            ? 'weekly'
            : 'monthly';
        planRow = grokPlanRow({
          window: windowKind,
          usedPct: roundPct((usedCents / limitCents) * 100),
          period,
          nowMs,
          planLabel,
          ...(productNotes !== undefined ? { notes: productNotes } : {}),
        });
      }
    } else {
      const periodObj = isRecord(cfg.currentPeriod) ? cfg.currentPeriod : undefined;
      const period = periodObj ? parsePeriodPair(periodObj.start, periodObj.end) : undefined;
      const windowKind =
        period && periodObj ? unifiedWindowFor(periodObj.type, period.hours) : undefined;
      const usedPct =
        cfg.creditUsagePercent === undefined
          ? cfg.isUnifiedBillingUser === true
            ? 0
            : undefined
          : validPct !== undefined
            ? roundPct(validPct)
            : undefined;
      if (period && windowKind && usedPct !== undefined) {
        planRow = grokPlanRow({
          window: windowKind,
          usedPct,
          period,
          nowMs,
          planLabel,
          ...(productNotes !== undefined ? { notes: productNotes } : {}),
        });
      }
    }

    const rows: RawBucket[] = [];
    if (planRow) rows.push(planRow);
    const walletRow = grokWalletRow(cfg, nowMs);
    if (walletRow) rows.push(walletRow);
    return rows;
  } catch {
    return [];
  }
}

export async function scrapeXai(deps?: GrokScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const nowFn = deps?.nowMs ?? (() => Date.now());
    const readFile = deps?.readFile ?? ((p: string): string => fs.readFileSync(p, 'utf8'));

    let token = (env.GROK_OAUTH_TOKEN ?? '').trim();
    if (!token) {
      const explicitPath = (env.GROK_AUTH_PATH ?? '').trim();
      const grokHome = (env.GROK_HOME ?? '').trim();
      const authPath = explicitPath
        ? explicitPath
        : grokHome
          ? path.join(grokHome, 'auth.json')
          : path.join(os.homedir(), '.grok', 'auth.json');

      let authText: string;
      try {
        authText = readFile(authPath);
      } catch {
        return grokPlaceholder(GROK_MISSING_TOKEN_REASON);
      }
      let authJson: unknown;
      try {
        authJson = JSON.parse(authText) as unknown;
      } catch {
        return grokPlaceholder(GROK_MISSING_TOKEN_REASON);
      }
      const extracted = extractGrokOauthToken(authJson, nowFn());
      if (!extracted) return grokPlaceholder(GROK_MISSING_TOKEN_REASON);
      token = extracted;
    }

    const headers = {
      Authorization: `Bearer ${token}`,
      'x-xai-token-auth': 'xai-grok-cli',
      Accept: 'application/json',
    };

    let billingPayload: unknown;
    try {
      const res = await fetchJson(
        GROK_BILLING_URL,
        { method: 'GET', redirect: 'manual', headers },
        HTTP_TIMEOUT_MS,
      );
      billingPayload = res.data;
    } catch (err) {
      return grokPlaceholder(grokBillingErrorReason(err));
    }

    let planLabel: string | undefined;
    try {
      const settingsRes = await fetchJson(
        GROK_SETTINGS_URL,
        { method: 'GET', redirect: 'manual', headers },
        HTTP_TIMEOUT_MS,
      );
      if (isRecord(settingsRes.data) && typeof settingsRes.data.subscription_tier_display === 'string') {
        const trimmed = settingsRes.data.subscription_tier_display.trim();
        if (trimmed) planLabel = trimmed;
      }
    } catch {
      planLabel = undefined;
    }

    const parsed = parseGrokBilling(billingPayload, nowFn(), planLabel ? { planLabel } : {});
    return parsed.length > 0 ? parsed : grokPlaceholder(GROK_NO_DATA_REASON);
  } catch {
    return grokPlaceholder(GROK_UNEXPECTED_REASON);
  }
}
```

- [ ] **Step 4: Update `config/cards/xai.json` and register `'xai': scrapeXai` in `src/scraper/collect.ts`**

1. Replace the entire contents of `config/cards/xai.json` in one `Write` with this exact JSON (preserves `id`, `label`, `company`, `website`, `palette`, `order`, `aliases`, `shown: false`, sets `usage: {}` explicitly, no `billing` key):

```json
{
  "id": "xai",
  "label": "Grok",
  "company": "xAI",
  "url": "https://grok.com/?_s=usage",
  "website": "https://x.ai",
  "palette": "rose",
  "order": 100,
  "aliases": [
    "xai",
    "x.ai",
    "grok",
    "grok-code"
  ],
  "shown": false,
  "windows": [
    {
      "id": "xai-weekly",
      "label": "Weekly",
      "kind": "weekly",
      "tier": "periodic_fixed",
      "hours": 168,
      "optional": true,
      "display": "percent"
    },
    {
      "id": "xai-monthly",
      "label": "Monthly",
      "kind": "monthly",
      "tier": "periodic_fixed",
      "optional": true,
      "display": "percent"
    },
    {
      "id": "xai-prepaid",
      "label": "Prepaid wallet",
      "kind": "metered",
      "tier": "metered",
      "optional": true,
      "display": "currency"
    }
  ],
  "usage": {},
  "notes": "Consumer Grok subscription credit pool (weekly or legacy monthly) plus optional prepaid wallet via cli-chat-proxy.grok.com/v1/billing using Grok CLI OAuth. Distinct from developer api.x.ai credits. Ships hidden."
}
```

2. In `src/scraper/collect.ts`, apply two exact `Edit` replacements (each `old_string` verified unique in file):

Edit A — `old_string`:
```text
import { scrapeOllamaCloud } from './providers/ollama-cloud.js';
```
Edit A — `new_string`:
```text
import { scrapeOllamaCloud } from './providers/ollama-cloud.js';
import { scrapeXai } from './providers/xai.js';
```

Edit B — `old_string`:
```text
  'ollama-cloud': scrapeOllamaCloud,
};
```
Edit B — `new_string`:
```text
  'ollama-cloud': scrapeOllamaCloud,
  'xai': scrapeXai,
};
```

- [ ] **Step 5: Run focused tests GREEN, full `npm test`, and `npm run typecheck`**

Run all three commands from repo root:

```bash
npx tsx --test --test-name-pattern="^grok:" test/unit.test.ts
npm test
npm run typecheck
```

Expected:
- Focused command exits `0` with `ℹ tests 10`, `ℹ pass 10`, `ℹ fail 0` (all 10 `'grok: ...'` tests pass).
- Full `npm test` exits `0` with `ℹ tests 146`, `ℹ pass 146`, `ℹ fail 0` (`146 = 136` baseline tests at HEAD `be0a35d` + `10` new Grok tests; zero regressions).
- `npm run typecheck` exits `0` (`tsc --noEmit` no errors — verifies `xai.ts` types, `planWindowBucket`/`meteredBucket` arg shapes, and `scrapeXai` assignability to `ProviderScraper` via `SCRAPERS`).

If any assertion fails, fix `src/scraper/providers/xai.ts` (never weaken test expectations to wrong units — `32.5` used %, `25` legacy cents %, `15` wallet USD, exact reason strings) and re-run all three commands until clean.

- [ ] **Step 6: Update `.env.example` and `docs/setup.md` (exact unique anchor blocks)**

Apply the following three exact `Edit` replacements. Each Old block below is byte-exact (LF) and matches **exactly once** in its file at HEAD `be0a35d`. Do NOT read or edit `.env`, and do NOT touch pre-existing `sk-ant-sid` lines in `docs/setup.md`.

1. **`.env.example`** — `old_string`:
```text
# OLLAMA_HOST=http://127.0.0.1:11434

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```
`.env.example` — `new_string`:
```text
# OLLAMA_HOST=http://127.0.0.1:11434

# --- Grok consumer (SuperGrok / X Premium+ subscription pool) -----------------
# Consumer Grok CLI OAuth only — NOT a developer api.x.ai key (xai-...). Leave blank
# to read-only load ~/.grok/auth.json (default %USERPROFILE%\.grok\auth.json on
# Windows) written by official Grok CLI (`grok login`). Picks a non-expired OIDC
# entry under "https://auth.x.ai::", never "xai::api_key"; never refreshes or writes
# tokens. Env GROK_OAUTH_TOKEN wins over the file and is never written to disk.
# xAI Acceptable Use Policy restricts automated/bot access — normal minutes
# polling (SCRAPE_INTERVAL) on your own account only. Card `xai` ships hidden.
GROK_OAUTH_TOKEN=
# Optional path override for auth.json, or optional Grok home directory override:
GROK_AUTH_PATH=
GROK_HOME=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

2. **`docs/setup.md` credential table row** — `old_string`:
```text
| `ollama-cloud` | Ollama Cloud | Monthly USD included credits (or legacy session/weekly pools) + purchased credits wallet | `OLLAMA_API_KEY` (from `https://ollama.com/settings/keys`) or none — local daemon proxy via `OLLAMA_HOST` without `Authorization` | `ollama.com/api/balance` (Bearer on key path only) · local `<OLLAMA_HOST>/api/balance` (no auth header) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```
`docs/setup.md` credential table row — `new_string`:
```text
| `ollama-cloud` | Ollama Cloud | Monthly USD included credits (or legacy session/weekly pools) + purchased credits wallet | `OLLAMA_API_KEY` (from `https://ollama.com/settings/keys`) or none — local daemon proxy via `OLLAMA_HOST` without `Authorization` | `ollama.com/api/balance` (Bearer on key path only) · local `<OLLAMA_HOST>/api/balance` (no auth header) |
| `xai` | Grok | Consumer weekly or legacy monthly credit pool + optional prepaid wallet (hidden card) | `GROK_OAUTH_TOKEN` or read-only `~/.grok/auth.json` (`grok login`; `GROK_AUTH_PATH` override) | `cli-chat-proxy.grok.com/v1/billing?format=credits` · `cli-chat-proxy.grok.com/v1/settings` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

3. **`docs/setup.md` Grok subsection** — `old_string`:
```text
card in the Cards view.

## Running under WSL2 (or plain Linux)
```
`docs/setup.md` Grok subsection — `new_string`:
```text
card in the Cards view.

### Grok consumer — Grok CLI OAuth billing pool

Grok's card `xai` ships hidden (`shown: false`) and reads the **consumer** Grok
subscription pool (SuperGrok / X Premium+ shared weekly pool, or legacy monthly
cents pool when `isUnifiedBillingUser === false`) from xAI's own Grok Build CLI
billing endpoint `https://cli-chat-proxy.grok.com/v1/billing?format=credits`. This
is **not** the developer `api.x.ai` platform: developer API keys (`xai-...`) and
developer prepaid credits do NOT buy consumer Grok subscription quota, and the
scraper never sends the consumer OAuth token to `api.x.ai` or any host other than
`cli-chat-proxy.grok.com`.

**1. Install and log in with the official Grok CLI:** run `npm i -g @xai-official/grok`
(or xAI's installer) and then `grok login`. Leave the `GROK_*` variables blank in
`.env` for normal CLI-file use (optional inline example if overriding manually:
`GROK_OAUTH_TOKEN=your_grok_oauth_token_here` — never commit a filled value).

`grok login` writes `~/.grok/auth.json` (`%USERPROFILE%\.grok\auth.json` on Windows,
or `$GROK_HOME/auth.json` when `GROK_HOME` is set). The scraper reads that file
**strictly read-only**: it picks a non-expired `auth_mode: "oidc"` entry under
`"https://auth.x.ai::"` (ignoring `"xai::api_key"` developer entries and Team
principals; falling back to `create_time + 30 days` only when `expires_at` is
absent). It never uses `refresh_token`, never self-refreshes and never writes
`auth.json` — Grok CLI refresh tokens are single-use and lock-guarded, so on
expiry run `grok login` again (or set `GROK_OAUTH_TOKEN`). The scraper never
shells out to `grok usage` or `grok agent` (neither is a verified quota source).

**2. Optional environment overrides** (all blank in `.env.example`):

- `GROK_OAUTH_TOKEN` — explicit OAuth bearer pasted by you. Non-blank wins over
  every file path (the file is not read at all), and a failure on this token never
  falls back to `auth.json` (no account mixing).
- `GROK_AUTH_PATH` — exact path to an `auth.json` file, overriding the default.
- `GROK_HOME` — directory containing `auth.json`, used only when `GROK_AUTH_PATH`
  is blank (default home is `os.homedir()` + `.grok`).

**What renders on the card** (all 3 windows `optional: true`, so omitted siblings
stay hidden rather than UNAVAILABLE):

- `xai-weekly` (`Weekly`) or `xai-monthly` (`Monthly`): `creditUsagePercent` is
  percent **used** directly (`32.5` → `32.5%`, never `67.5%`). Proto3-omitted
  `creditUsagePercent` is treated as `0` **only** for `isUnifiedBillingUser: true`
  with a valid `currentPeriod`. Legacy `isUnifiedBillingUser: false` uses
  `monthlyLimit.val`/`used.val` USD cents over `billingPeriodStart`/`billingPeriodEnd`
  (period 160–176h → `xai-weekly`, otherwise `xai-monthly`). Never attaches
  `renewal` from period end — set `billing` in the Cards view only if you know
  your own charge date.
- Product shares (`productUsage`) go into `notes` only when their sum is within
  **±1 percentage point** of an explicit `creditUsagePercent` — never extra bars.
- `xai-prepaid` (`Prepaid wallet`): positive `prepaidBalance.val` cents divided by
  100 (`roundMoney`); `{ val: 0 }` or `{}` (proto3 `$0`) is omitted. `backup_enabled`
  stays **unset** until wallet spendability as paid overflow is verified on a live
  account, so `usableBackup` never counts it. A positive wallet row alone renders
  on its own; with neither a valid plan row nor positive wallet balance the card
  shows one UNAVAILABLE `xai-billing` placeholder.

Plan label comes from a best-effort `GET https://cli-chat-proxy.grok.com/v1/settings`
(top-level `subscription_tier_display` string, e.g. `"SuperGrok"`) fetched only after
billing succeeds — if it fails or is non-string, billing rows still render.
Requests send `Authorization: Bearer`, `x-xai-token-auth: xai-grok-cli` and
`Accept: application/json` with `redirect: 'manual'` and no auto-retry; HTTP 401
returns reason `Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN`
without echoing token or response body. Consumer `/rest/rate-limits` and cookie
gRPC-web fallbacks are intentionally not called.

**xAI Acceptable Use Policy:** xAI's AUP restricts automated/bot access and
bypassing rate protections. Use this only on your own account, keep normal
`SCRAPE_INTERVAL` polling (minutes, never tight loops), and restart the dashboard
service (or use card Refresh in the Cards view) after enabling the hidden `xai`
card in the Cards view.

## Running under WSL2 (or plain Linux)
```

- [ ] **Step 7: Update `AGENTS.md` Grok provider quirk bullet (full-line anchors)**

In `AGENTS.md` under `### Provider quirks that must not regress`, insert the new Grok consumer bullet between the Ollama Cloud bullet and the Claude 429 bullet using this exact **full-line** `Edit` replacement (neighbor anchor lines are complete untruncated lines copied verbatim from `AGENTS.md:204-206` — no partial line tails):

`old_string`:
```text
  shared per user); `/api/me` and `/api/usage` not called in MVP. Request or
  empty-balance failure returns lone undeclared `ollama-balance`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

`new_string`:
```text
  shared per user); `/api/me` and `/api/usage` not called in MVP. Request or
  empty-balance failure returns lone undeclared `ollama-balance`.
- **Grok consumer (`xai`) uses read-only Grok CLI OAuth on `cli-chat-proxy.grok.com`, never developer `api.x.ai`.**
  Trimmed `GROK_OAUTH_TOKEN` wins over read-only `GROK_AUTH_PATH` →
  `<GROK_HOME>/auth.json` → `~/.grok/auth.json` (`%USERPROFILE%\.grok\auth.json`);
  pick non-expired `https://auth.x.ai::` `auth_mode: 'oidc'` `key` (trimmed; skip
  `xai::api_key` and `principal_type: 'Team'` on entry or `metadata`; when
  `expires_at` absent, `create_time + 30 days` must be strictly future).
  Never read/return `refresh_token`, never self-refresh or write `auth.json`
  (single-use rotating CLI tokens), never shell out to `grok usage`/`grok agent`.
  Send bearer ONLY to `GET https://cli-chat-proxy.grok.com/v1/billing?format=credits`
  (best-effort `/v1/settings` top-level `subscription_tier_display` → `limit_label`
  after billing HTTP success, never failing quota) with `Authorization: Bearer` +
  `x-xai-token-auth: xai-grok-cli`, `redirect: 'manual'`, `HTTP_TIMEOUT_MS`, no retry.
  `creditUsagePercent` is USED % directly (`32.5` stays `32.5`); omitted proto3
  percent is `0` ONLY for `isUnifiedBillingUser === true` with valid
  `currentPeriod` (160–176h → `xai-weekly`, 672–768h → `xai-monthly`, or explicit
  period `type`). Legacy `monthlyLimit.val`/`used.val` cents apply ONLY when
  `isUnifiedBillingUser === false` over `billingPeriodStart`/`billingPeriodEnd`
  (160–176h weekly else monthly). `productUsage` shares go in `notes` only when
  sum is within ±1 pt of explicit `creditUsagePercent`. Positive `prepaidBalance.val`
  cents → `xai-prepaid` `balance_usd` with `backup_enabled` UNSET (`{}` = proto3
  `$0` omitted; `usableBackup` false). Never attach `renewal` from period end or
  call `/rest/subscriptions`. Total/empty failure returns lone undeclared
  `xai-billing`; 401 reason is exact `Grok OAuth token expired — run grok login or
  set GROK_OAUTH_TOKEN`. Never log or interpolate bearer, `err.message` or `err.body`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

- [ ] **Step 8: Run all task verification gates**

Run every gate from repo root:

```bash
npx tsx --test --test-name-pattern="^grok:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
git status --short
```

Expected:
- Focused run: exit `0`, `ℹ tests 10`, `ℹ pass 10`, `ℹ fail 0`.
- `npm test`: exit `0`, `ℹ tests 146`, `ℹ pass 146`, `ℹ fail 0`.
- `npm run typecheck`: exit `0`.
- `npm run cards:check`: exit `0`, output contains `cards: 46` (total card count unchanged at 46 because `xai` already existed; parenthetical shown count is `6` in a clean checkout or may be higher with local gitignored `data/cards` overrides — only `cards: 46` prefix is asserted), contains the line `  tmpl  xai            Grok                3w  shipped` (`3w`, `tmpl` — `xai` still hidden), and ends with `cards:check OK`. Zero warnings for `xai` (`display: "currency"` on metered `xai-prepaid` avoids `metered tier but display "percent"` warning).
- `git status --short` shows ONLY these 7 paths and nothing else (6 unstaged-modified tracked files prefixed ` M ` plus 1 untracked file prefixed `?? `; `data/state.json` untouched and never written by tests): ` M .env.example`, ` M AGENTS.md`, ` M config/cards/xai.json`, ` M docs/setup.md`, ` M src/scraper/collect.ts`, ` M test/unit.test.ts`, `?? src/scraper/providers/xai.ts`. If any other file was modified or created by a command, remove/revert only your own accidental artifact before committing (do not touch other people's files).

- [ ] **Step 9: Pre-commit secret scans, stage 7 explicit paths, and commit**

Run the added-lines-only secret scan on the 6 modified tracked files (NEVER run raw `grep sk-ant-sid docs/setup.md`, which would hit pre-existing Claude doc lines 45 and 71) and the full-file scan on new `src/scraper/providers/xai.ts`:

```bash
git diff HEAD -U0 -- src/scraper/collect.ts config/cards/xai.json test/unit.test.ts .env.example docs/setup.md AGENTS.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
grep -nE "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/xai.ts; echo "exit=$?"
```

Expected: both print `exit=1` (grep found zero matches — clean). If either finds a match, fix the offending added line (never fake secrets or real tokens) and re-run both scans until `exit=1`.

Stage ONLY the exact 7 deliverable paths and commit (never `git add .` or bare `git add -A`, do NOT push, do NOT restart the Windows service):

```bash
git add src/scraper/providers/xai.ts src/scraper/collect.ts config/cards/xai.json test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(scraper): add Grok consumer billing scraper for xai card"
git status --short
git log -1 --stat --oneline
```

Expected: `git status --short` prints nothing (clean tree); `git log -1 --stat` shows ONE commit touching exactly the 7 paths (`src/scraper/providers/xai.ts`, `src/scraper/collect.ts`, `config/cards/xai.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`). Report commit SHA and verification outputs in the task report (no raw tokens or account identifiers).
