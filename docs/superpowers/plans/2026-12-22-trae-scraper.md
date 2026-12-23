# Trae Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the existing hidden Trae card `trae` (ships `shown: false`) a real read-only entitlements scraper `src/scraper/providers/trae.ts` supporting both International USD basic+bonus allowances (`TRAE_ACCESS_TOKEN`) and CN credits (`TRAE_COOKIE` cookie exchange on `api.trae.cn`), with one declared optional window `trae-usage`, undeclared `trae-entitlements` failure placeholder, enterprise-JWT local guard, `reset_unknown: true` on CN credit rows, 11 deterministic unit tests covering all 7 WP-07 matrix items plus card/schema/secret hygiene, `SCRAPERS['trae']` registration, and truthful `.env.example`, `docs/setup.md` and `AGENTS.md` updates in ONE commit.

**Architecture:** One new self-contained module `src/scraper/providers/trae.ts` exports three pure functions (`parseTraeIntlEntitlements(payload, nowMs)`, `parseTraeCnEntitlements(payload, nowMs)`, `isTraeEnterpriseJwt(jwt)`) and a never-throwing async wrapper `scrapeTrae(deps?: TraeScraperDeps)` over `httpJsonMeta` (or injected `deps.fetchJson`) with `redirect: 'manual'`, `HTTP_TIMEOUT_MS` and single-attempt calls. Pure parsers never call `Date.now()` or `resetSecondsFrom` and never throw; they return `[row]` (one combined `trae-usage` plan row, or one `infoBucket` for an active CN `limit === -1` pack) or `[]` when nothing valid is present. The wrapper dispatches strictly on trimmed lowercase `TRAE_REGION === 'cn'` (CN cookie exchange: `GetUserToken` in memory then v2 `user_current_entitlement_list` with `require_usage: true`) versus default `'intl'` (Cloud-IDE headers on SG/US allowlisted `trae.ai` host), substitutes ONE undeclared `trae-entitlements` `unavailableBucket` placeholder when parser rows are `[]` or any failure occurs, and maps `HttpError`/business codes to fixed non-secret strings. Enrichment, headroom gating and reconciliation stay downstream (`finalizeBuckets`/`reconcileCardWindows`); tests call them explicitly.

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 (`CardSpecSchema`, `StateSchema`), global `Buffer`/`Headers`/`RequestInit`, `node:fs` via already-bound `kiroFs`, helpers from `src/scraper/providers/base.ts`, `enrichBucket`/`PRIORITY`/`bucketStatus` from `src/scraper/calculator.ts` (already bound in `test/unit.test.ts`), shared rules from `src/lib/availability.ts`.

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

**WP-07 Trae Intl & CN-specific global constraints (binding on Task 17):**

- **Exact module exports and pure parser contract:** Runtime exports of `src/scraper/providers/trae.ts` are EXACTLY `parseTraeIntlEntitlements`, `parseTraeCnEntitlements`, `isTraeEnterpriseJwt` and `scrapeTrae` (sorted `Object.keys` assertion in tests; type-only `export interface TraeScraperDeps` adds no runtime key; NO default export and NO exported constants). Pure parsers take `(payload: unknown, nowMs: number)` and NEVER call `Date.now()`, `resetSecondsFrom`, `enrichBucket`, `gateBlockedPlanWindows` or `finalizeBuckets` and NEVER write files, mutate `data/state.json` or log. Every pure parser body is wrapped in `try/catch` returning `[]` on unexpected error or non-finite `nowMs` and NEVER calls `JSON.stringify(payload)`. `isTraeEnterpriseJwt(jwt: string): boolean` never throws and NEVER trusts signature for anything beyond local client-side skip (enterprise hosts 404; personal endpoints return the personal free pack).
- **Region and cluster env pins (exact names only):** `region = (env.TRAE_REGION ?? '').trim().toLowerCase() === 'cn' ? 'cn' : 'intl'` (`intl` default; unknown strings like `'us'` go to Intl). `TRAE_GLOBAL_CLUSTER` trimmed lowercase `'us'` selects `https://api-us-east.trae.ai`; ANY other value (including unset, `'sg'`, `'SG'` or unknown) selects default `https://api-sg-central.trae.ai` for Intl. `TRAE_GLOBAL_CLUSTER` is completely ignored on CN. NEVER introduce `TRAE_API_REGION`, `TRAE_REGION_API`, `TRAE_TRAE_US` or `TRAE_API_HOST` env names and NEVER fall back or retry across regions/hosts.
- **Intl route (`TRAE_REGION=intl`):** Trimmed `TRAE_ACCESS_TOKEN` blank/missing returns lone undeclared `trae-entitlements` unavailable placeholder with EXACT reason `'set TRAE_ACCESS_TOKEN (IDE JWT from Trae intl) for TRAE_REGION=intl'` and 0 HTTP calls. `isTraeEnterpriseJwt(token)` true BEFORE any fetch returns lone `trae-entitlements` unavailable with EXACT reason `'Trae enterprise seat quota is not exposed by consumer endpoints'` and 0 HTTP calls. Single `POST <base>/trae/api/v1/pay/user_current_entitlement_list` via `fetchJson ?? httpJsonMeta` with `method: 'POST'`, `redirect: 'manual'`, `body: '{}'`, 3rd arg `HTTP_TIMEOUT_MS` and headers EXACTLY `{ 'Content-Type': 'application/json', Accept: 'application/json', Authorization: 'Cloud-IDE-JWT ' + token, 'X-Cloudide-Token': token, 'x-ide-token': token, 'x-app-id': '6eefa01c-1036-4c7e-9ca5-d891f63bfcd8', 'x-app-version': '3.5.51', 'x-ide-version': '3.5.51' }` plus `'x-device-id': trimmedDeviceId` ONLY when trimmed `TRAE_DEVICE_ID` is non-blank (`'x-device-id'` key ABSENT when blank/unset). Literal scheme `'Cloud-IDE-JWT '` (never `Bearer`). `trae.ai` tokens are NEVER sent to `trae.cn`.
- **CN MVP cookie route (`TRAE_REGION=cn`):** Supports `TRAE_COOKIE` exchange ONLY. Trimmed `TRAE_COOKIE` blank/missing returns lone `trae-entitlements` unavailable placeholder with EXACT reason `'set TRAE_COOKIE from a signed-in api.trae.cn request for TRAE_REGION=cn'` and 0 HTTP calls EVEN IF `TRAE_ACCESS_TOKEN` is set (CN JWT `ide_user_ent_usage` fallback from spec lines 1183–1192 is excluded from MVP and NEVER called). Hosts are ALWAYS `https://api.trae.cn` (never use `TRAE_GLOBAL_CLUSTER`, never touch `trae.ai`). Call 1: `POST https://api.trae.cn/cloudide/api/v3/common/GetUserToken` with `method: 'POST'`, `redirect: 'manual'`, headers ONLY `{ Cookie: cookie, 'Content-Type': 'application/json', Origin: 'https://www.trae.cn', Referer: 'https://www.trae.cn/' }`, `body: '{}'`, 3rd arg `HTTP_TIMEOUT_MS`. Call 1 exchanges the cookie for `Result.Token` in memory (no cookie rotation, `Set-Cookie` ignored, JWT never written to disk, logged, placed in URL or put into `notes`/`unavailable_reason`). Call 2: `POST https://api.trae.cn/trae/api/v2/pay/user_current_entitlement_list` with `method: 'POST'`, `redirect: 'manual'`, headers `{ Authorization: 'Cloud-IDE-JWT ' + jwt, Cookie: cookie, 'Content-Type': 'application/json', Origin: 'https://www.trae.cn', Referer: 'https://www.trae.cn/' }`, body `JSON.stringify({ require_usage: true, full_data: true })` (`require_usage` boolean `true` MANDATORY on v2 — without it `usage` amounts can be omitted and look like 0 used), 3rd arg `HTTP_TIMEOUT_MS`. On success transport calls total EXACTLY 2; NO URL ever contains `ExchangeToken` (rotates/spends refresh token and signs out IDE) or `ide_user_ent_usage`.
- **Business `code` handling and fixed non-secret failure reasons:** Extract `code = strictNumber(asRecord(data)?.code)`; treat as business error ONLY when `code !== undefined && code !== 0` (so omitted `code`, `null`, `''` or `0`/`'0'` passes on Call 1 success fixture `{ Result: { Token: 'fake-cn-jwt' } }` which has NO `code`). On Call 1: fail after **1 HTTP call** if `code` is non-zero OR `Result.Token` trimmed is blank — reason is `'Trae entitlement request rejected (code 4014) — check token or TRAE_DEVICE_ID'` for `code === 4014`, `` `Trae entitlement rate/quota limited (code ${code}) — back off and retry later` `` for `code === 4008 || code === 4011`, and `'Trae CN session expired — re-paste TRAE_COOKIE'` for all other non-zero codes (including `1001`) or missing/blank Token. On CN exchanged JWT, if `isTraeEnterpriseJwt(jwt)` is true stop before Call 2 (1 call total) with enterprise reason. On Call 2 (and Intl HTTP 200): non-zero business `code` fails with 4014 device reason, 4008/4011 rate reason, `1001` → region session reason (`TRAE_CN_SESSION_REASON` on CN, `'Trae intl token expired — re-paste TRAE_ACCESS_TOKEN'` on Intl), else `` `Trae entitlement request rejected (code ${code})` `` (numeric `code` only — NEVER include body `message` or error text). HTTP `HttpError` mapping on lone `trae-entitlements` placeholder: 401/403 → `` `Trae credential rejected or expired (HTTP ${err.status}) — refresh TRAE_COOKIE` `` on CN or `...refresh TRAE_ACCESS_TOKEN` on Intl; 429 → `'Trae entitlement rate limited (HTTP 429) — retry after ${sec}s'` when `err.retryAfterSeconds` is finite `> 0` else `'Trae entitlement rate limited (HTTP 429)'` (no retry — call count stays 1 on Intl failure, 1 on Call 1 HTTP failure, 2 on Call 2 HTTP failure); other `HttpError` → `` `Trae entitlement request failed (HTTP ${err.status})` ``; non-`HttpError` (network/abort/timeout/invalid JSON) → `'Trae entitlement request failed or timed out'`. NEVER interpolate `err.message`, `err.body`, `err.url`, `String(err)` or `JSON.stringify` of payloads into reasons/`notes`; NEVER `console.log`/`console.error`/`console.warn` in `trae.ts`. Whole `scrapeTrae` body wrapped in outer `try/catch` returning `[traePlaceholder(reason)]` (never throws).
- **Placeholder and declared window pin:** Declared card window in `config/cards/trae.json` is EXACTLY `{ "id": "trae-usage", "label": "Plan allowance", "kind": "monthly", "tier": "periodic_fixed", "optional": true, "display": "percent" }` (no `hours` key, NO `billing` key on card). Total-failure/empty placeholder is UNDECLARED `model_id: 'trae-entitlements'` with `provider: 'trae'`, `display_name: 'Trae'`, `window_label: 'Plan allowance'`, `tier_type: 'periodic_fixed'`, `unavailable: true` so `reconcileCardWindows` returns it alone unchanged without synthesizing `trae-usage`. Pure parsers return `[]` (never emit the placeholder themselves); `scrapeTrae` converts `rows.length === 0` to lone `trae-entitlements` placeholder with exact reason `'Trae intl entitlement response had no active quota pack (shape or limit changed)'` (Intl) or `'Trae CN entitlement response had no usable credit quota or active pack data'` (CN).
- **Pure Intl and CN field/mapping rules:** Intl picks the FIRST valid active pack in `user_entitlement_pack_list` (top-level array else `data.user_entitlement_pack_list` array else `[]`): `entitlement_base_info.quota` plain object, `basic_usage_limit` `strictNumber` finite `>= 0`, `bonus_usage_limit` `undefined`/`null` → `0` else `strictNumber` finite `>= 0` (non-numeric non-null bonus skips pack), `total > 0` finite, `endMs = timestampMsFrom(base.end_time)` finite and `> nowMs`, usage `basic_usage_amount`/`bonus_usage_amount` omitted/`null` → `0` else finite `>= 0`; `used_pct = roundPct((used / total) * 100)`, `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))`, `resets_at = new Date(endMs).toISOString()`, `reset_unknown` NOT passed, `limit_window_hours = (endMs - startMs) / 3_600_000` only when `startMs` finite and `endMs > startMs` (else omitted), exact `limit_label` `` `$${used.toFixed(2)} of $${total.toFixed(2)} used (basic $${basicUsed}/$${basicLimit}, bonus $${bonusUsed}/$${bonusLimit})` `` (`.slice(0, 120)` guard — fixture is `'$6.00 of $25.00 used (basic $5/$20, bonus $1/$5)'`), `last_updated: new Date(nowMs).toISOString()`, and `renewal` attached via spread on the ONE row (`QuotaRenewal`: `{ at: resetsAt, cycle: 'monthly', ...(planName !== undefined ? { plan: planName } : {}), source: 'provider_api' }` where `planName` is trimmed non-blank `pack.display_desc` else `base.display_desc` — NEVER `package_name` — else omitted). CN aggregate used ONLY when `is_credits_billing === true` AND `usage_summary` plain object with `total = strictNumber(total_amount)` finite `> 0` and `used = strictNumber(consumed_amount)` finite `>= 0` → ONE `planWindowBucket` `trae-usage` (`used_pct = roundPct((used / total) * 100)`, `reset_in_seconds: 0`, `reset_unknown: true`, NO `resets_at` passed, NO `renewal`, `limit_label` = exact template `` `${used} / ${total} credits` ``, `notes` = trimmed non-blank `display_desc` of packs with strict `group_type === 0` and (`status === undefined || status === 1`) joined `' · '`, omitted when empty). CN pack-sum fallback (when aggregate not used or invalid/`total_amount <= 0`): filter packs with plain object and `status === undefined || status === 1`, `limit = strictNumber(quota?.credits_limit ?? extraQuota?.credits_limit)` from `entitlement_base_info.quota.credits_limit` or `product_extra.subscription_extra.quota.credits_limit`, active non-expired `endMs = timestampMsFrom(base?.end_time) ?? timestampMsFrom(pack.expire_time) ?? timestampMsFrom(base?.expire_time)` finite `> nowMs`. On active `limit === -1` return immediately `[infoBucket({ provider: 'trae', model_id: 'trae-usage', display_name: 'Trae', window_label: 'Plan allowance', limit_label: 'Unlimited', notes: 'Unlimited credits per active plan pack (no fixed quota denominator)', last_updated: new Date(nowMs).toISOString() })]` (NO `balance_count`/`balance_unit_label` args → `balance_unit_label === undefined`, `info_only: true`, `tier_type: 'metered'`). Otherwise skip `limit <= 0` (0 feature packs and `< -1` negatives), require `credits_amount` via `optionalTraeAmount` (`undefined`/`null` → `0` ONLY for `limit > 0`, else `strictNumber` finite `>= 0` — invalid pack skipped, `'abc'` never summed), sum finite `total`/`used` across valid positive-limit packs; if `total > 0` emit ONE `traeCnRow` with `limit_label` `` `${used} / ${total} USD` `` when root `is_dollar_usage_billing === true` else `` `${used} / ${total} credits` `` and same `reset_unknown: true` / no `resets_at` / no `renewal` fields (`notes` omitted on pack-sum row); else `[]`.
- **Secret and credential hygiene (WP-07 specifics):** Never read IDE `storage.json` or AES blobs (`iCubeAuthInfo://icube.cloudide`), browser cookie stores, DPAPI/App-Bound stores, Local Storage `Cloud-IDE-Token` or `.env` from disk in `trae.ts` or tests (tests pass `env` objects and in-memory fixtures to `scrapeTrae` — ZERO external network calls). Cookie and exchanged JWT are held only in local variables; `httpJsonMeta` single attempt never `httpJson` (no `SCRAPE_HTTP_RETRIES` retry storm on 429/401). Never decode JWT with `decodeJwt` for enterprise guard — write the strict local check in `isTraeEnterpriseJwt` (see `Interfaces`/`Plan Notes`).

---

## Plan Notes and Reconciliations

- **Task numbering and brief extraction (one cohesive task):** WP-07 ships in ONE task only: the single Task 17 heading below. Task 18 is `UNUSED` — both pure parsers, `isTraeEnterpriseJwt` and `scrapeTrae` live in one module and one cohesive `scrapeTrae` wrapper, so a second task would rewrite Task 17's `scrapeTrae` for no reviewer value. There is intentionally NO Task 18 task-heading line anywhere in this plan. All `##` sections (`Global Constraints`, `Plan Notes and Reconciliations`, `File Structure`) sit BEFORE Task 17 and nothing non-task follows Task 17, so `task-brief PLAN_FILE 17 OUTFILE` exits `0` with non-empty brief starting with the Task 17 heading and `task-brief PLAN_FILE 18 OUTFILE` exits `3` (planner verified both with the Superpowers `task-brief` script). Task 17 depends on Foundation Tasks **1 and 4** — both are already complete at HEAD `6236199` (`infoBucket` in `base.ts:462-494`, `reset_unknown` in `planWindowBucket` and `classifyRisk` rule 2b returning `PRIORITY.UNKNOWN_RESET`).
- **Verified HEAD and baseline numbers (branch `feat/quota-scrapers`, HEAD `6236199760fee808c026b0ed9b68ac1e8ed5fe8d`):**
  - `npm test` at HEAD passes **159** tests. Adding **11** `trae:` tests gives **170** total (`159 + 11 = 170`). Focused `--test-name-pattern="^trae:"` runs exactly **11** tests (`11` pass, `0` fail).
  - `src/scraper/collect.ts` `SCRAPERS` has **17** keys at HEAD (`anthropic`, `openai`, `gemini`, `moonshot`, `minimax`, `deepinfra`, `deepseek`, `qwen`, `openrouter`, `zai`, `github-copilot`, `cursor`, `windsurf`, `kiro`, `ollama-cloud`, `xai`, `gemini-app`). Adding `'trae': scrapeTrae` brings it to **18**; other keys (especially `'gemini'` and `'gemini-app'`) are untouched and NO new card JSON file is added (`config/cards` stays **47** files, **6** shipped `shown` unchanged).
  - `config/cards/trae.json` currently has `"windows": []`, `"shown": false`, `"url": "https://www.trae.ai/"`, `"notes": "Agent IDE; plan limits are console-only."`. Updating `windows` to the 1 declared window and rewriting `notes` (new `notes` length **397** ≤ Zod `max(500)` in `CardSpecObjectSchema`) changes its `cards:check` row from `0w` to `1w` — exact line `  tmpl  trae           Trae                1w  shipped` (`id.padEnd(14)` + `' '` + `label.padEnd(18)` + `' '` + `String(1).padStart(2)` + `'w  shipped'` in `src/scripts/cards-check.ts:50-53`). In a clean checkout with no gitignored overrides `npm run cards:check` prints `cards: 47 (6 shown)` and `cards:check OK` (exit `0`). On this machine's main checkout, gitignored `data/cards/github-copilot.json` user override sets `shown: true` so local `cards:check` prints `cards: 47 (7 shown)` — assert the `cards: 47` substring, exact `trae` row and `cards:check OK`, not the parenthetical. `data/cards/` has only `github-copilot.json` and `openrouter.json` (NO `trae` user override, verified).
- **Pre-existing `SCRAPERS` count assertion in `test/unit.test.ts` (must update in Step 3, not Step 1):** The existing WP-06 test `gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched` at line 6443 contains `assert.equal(Object.keys(SCRAPERS).length, 17);` — the ONLY `Object.keys(SCRAPERS).length` assertion in the file (verified by grep). With `'trae'` registered it would fail `18 !== 17` (caught in planner prototype `npm test`). Step 3 updates ONLY that line to `18` together with `src/scraper/collect.ts` registration, while the rest of that Gemini test (`SCRAPERS['gemini-app']` identity, `'google'`/`'ollama'` absence) stays intact. Step 1 does NOT touch it so Step 2 RED is a pure module-load `ERR_MODULE_NOT_FOUND` rather than a test-body assertion failure.
- **Spec §7 vs WP-07 contract reconciliations (ONE design pinned across `Interfaces`, code and tests):**
  - **Card window label and `kind`:** Spec line 1115 suggests label `"Monthly Dollar Usage"` and lines 1164–1166 offer `kind: "other"` / label `"Plan credits"` when monthly cycle is unconfirmed. WP-07 contract (ledger line 542) pins exact declared window `{ "id": "trae-usage", "label": "Plan allowance", "kind": "monthly", "tier": "periodic_fixed", "optional": true, "display": "percent" }`. KEEP the WP-07 object: one generic label works for both USD and CN credits because `windowLabel()` (`src/lib/windows.ts:57-67`) resolves declared card window `label` before bucket `window_label` in UI/agent views, and exact amounts/units live in `capacity.limit_label` (`$...` for Intl USD, `... credits` or `... USD` for CN). Bucket `window_label` is also pinned `'Plan allowance'` (including placeholders and `infoBucket` row). `kind: "monthly"` classifies the row in the `monthly` cap kind for `accountHasHeadroom`; `reset_unknown: true` prevents CN's unknown reset from acting like a countdown.
  - **Matrix 2 `[]` → `trae-entitlements` placeholder vs spec line 1210–1212:** Spec lines 1206–1209 and WP-07 matrix 2 require total failure (and matrix 2 explicitly `total limit === 0` or missing `quota` → parser `[]` → wrapper `trae-entitlements` placeholder) on undeclared `trae-entitlements`. Spec line 1210–1212 adds a narrower sentence ("If the combined denominator is malformed on an otherwise healthy entitlement response, emit `unavailableBucket` with `model_id: \"trae-usage\""`). PIN ONE RULE: pure parsers return `[]` whenever NO valid combined pack/aggregate/pack-sum row can be built (missing quota, `total <= 0`, malformed limits/amounts, expired pack, no packs), and `scrapeTrae` maps `rows.length === 0` to ONE lone undeclared `trae-entitlements` `unavailableBucket`. This satisfies spec lines 1206–1209 and Global Constraint 6's explicit total/provider failure clause ("Total/provider failure returns one provider-level unavailableBucket whose model_id is NOT a declared window id") — never fabricates a 0% row and never divides by 0. `reconcileCardWindows` (`src/scraper/cards.ts:75-94`) sees `explainedByPlaceholder` (`b.unavailable && !declared.has(b.model_id)`) and returns `delivered` unchanged, so NO declared `trae-usage` row is synthesized. Even without a placeholder, `trae-usage` is `optional: true` (`missing` filter skips optional windows at `cards.ts:89`).
  - **CN MVP scope cuts (`ide_user_ent_usage` JWT fallback and `ExchangeToken`):** Spec lines 1183–1192 explicitly label the CN `TRAE_ACCESS_TOKEN` `ide_user_ent_usage` fallback *optional*. MVP excludes it completely: on CN, only `TRAE_COOKIE` is used; `TRAE_ACCESS_TOKEN` set on CN is ignored and never triggers `ide_user_ent_usage` or any cross-region call. Also excluded: `ExchangeToken` refresh (spends/rotates refresh token, signs IDE out), AES `storage.json` decode, device-proof signing, `batchexecute`/non-allowlisted hosts, `TRAE_API_REGION` (spec line 1083 mention is superseded by WP-07's single `TRAE_GLOBAL_CLUSTER` env name).
  - **Business `code` details (omitted vs non-zero vs non-numeric):** `strictNumber` accepts finite numbers and non-blank numeric strings (`'0'` → `0`, `null` → `undefined`, `''` → `undefined`). Only finite `code !== 0` is a business error. This is required because WP-07 matrix 6's Call 1 success fixture `{ Result: { Token: 'fake-cn-jwt' } }` omits `code` and MUST proceed to Call 2 (and test also covers `code: 0` on Call 1 → proceeds). On Call 1, ANY non-zero `code` stops after 1 call (`4014` device reason, `4008`/`4011` rate reason, all others including `1001` and `9999` → `'Trae CN session expired — re-paste TRAE_COOKIE'`); missing/blank `Result.Token` ALSO stops after 1 call with session reason even if `code` is absent. On Call 2 and Intl HTTP 200, non-zero `code` maps `4014` device, `4008`/`4011` rate, `1001` to that region's session-expired reason, and any other code to `` `Trae entitlement request rejected (code ${code})` `` (only numeric interpolation). `message` from response bodies is NEVER read into strings.
  - **`isTraeEnterpriseJwt` pure strict decoder (why not `decodeJwt`):** `base.ts:243-253` `decodeJwt` takes `token.split('.')[1]` without requiring 3 segments and casts `JSON.parse` to `Record<string, unknown>` even when parsed value is `null`/number/array. `isTraeEnterpriseJwt` instead validates inside `try/catch`: `typeof jwt === 'string'`, `parts.length === 3` with all 3 segments non-empty, `parts[1]` matches `/^[A-Za-z0-9_-]+$/`, parsed root is a plain non-array object AND `data` is a plain non-array object; returns `Boolean(data.tob_tenant_id)` (truthy) OR (`typeof data.tenant_id === 'string' && data.tenant_id.startsWith('tob')`). Non-string runtime inputs (`null`, `123` passed via `as unknown as string`) return `false` without throwing. Guard placement pinned: Intl `TRAE_ACCESS_TOKEN` checked before any HTTP call (0 calls — matrix 5 exact); CN exchanged JWT checked in memory after Call 1 before Call 2 (enterprise CN JWT → 1 call total, tested; `'fake-cn-jwt'` has 0 dots so returns `false` and normal matrix 6 makes 2 calls).
  - **First-valid-pack selection on Intl:** `parseTraeIntlEntitlements` returns immediately on the FIRST valid active pack in list order (length 1, never sums multiple packs into a multi-pack row and never skips past a broken first pack to return multiple rows — a broken/invalid pack is skipped and scanning continues to the next candidate pack; first VALID candidate wins). Pinning one combined primary pack avoids ambiguous multi-pack reset/renewal mixing and keeps `accountHasHeadroom` kind math unambiguous (spec lines 1122–1128 note consumption order between basic and bonus is unverified, so basic+bonus are summed within the chosen pack and their split kept in `limit_label`).
  - **Active pack and CN aggregate/pack-sum precedence rules:** Active pack checks require normalized end timestamp (`timestampMsFrom` handles epoch seconds `[1e9,1e11)` and ms `[1e12,1e13)` and numeric strings/ISO — verified `timestampMsFrom(1788592000) === timestampMsFrom('1788592000000') === 1788592000000`) strictly `> nowMs`. Intl also requires `basicLimit >= 0` and `bonusLimit >= 0` and `total > 0` finite; omitted `usage` object yields `{}` so omitted amounts are `0` only because `total > 0`. CN checks aggregate FIRST: ONLY `root.is_credits_billing === true` with valid `usage_summary` (`total_amount` finite `> 0`, `consumed_amount` finite `>= 0`) produces aggregate credits row (`limit_label` literal `` `${used} / ${total} credits` `` → `'500 / 2000 credits'`, `notes` labels joined `' · '` from strict `group_type === 0` and `status` undefined or `1` packs). Missing/false `is_credits_billing` OR `total_amount <= 0` OR invalid summary fields ALL fall through to pack-sum (tested both missing flag and `total_amount: 0` with a decoy `usage_summary`). Pack-sum `-1` unlimited short-circuit: checked BEFORE `limit <= 0` skip and after active/non-expired check, so any active non-expired `limit === -1` pack returns the `infoBucket` row immediately (even if positive packs came earlier in the array — unlimited is an explicit plan-capability status, not additive credits); expired `limit === -1` packs are skipped by `endMs <= nowMs`. CN `is_dollar_usage_billing` rule: applied on the pack-sum fallback row only via root `payload.is_dollar_usage_billing === true` → `` `${used} / ${total} USD` `` (no `'credits'` word and no `$` symbol, matching the pinned `` `${used} / ${total} USD` `` format); aggregate path is already gated on `is_credits_billing === true` so it always labels `credits`. This avoids per-pack mixed currency labels.
  - **`planWindowBucket` `resets_at` key detail and `renewal` spread:** `planWindowBucket` (`base.ts:419-455`) always writes `resets_at: args.resets_at` inside `capacity` (line 448) and conditionally adds `reset_unknown: true` only when `args.reset_unknown` is truthy (line 449). So CN rows have `row.capacity.resets_at === undefined` (the key exists with value `undefined` — tests assert `.resets_at === undefined` and NOT `'resets_at' in row.capacity === false`) and Intl rows have `reset_unknown === undefined`. `planWindowBucket` has NO `renewal` parameter (`base.ts:419-434`), so Intl attaches `renewal` via object spread `{ ...planWindowBucket({ ... }), renewal }` with `const renewal: QuotaRenewal` (imported type-only from `../../types/quota.js`). `renewal.at === row.capacity.resets_at` and `renewal` is NEVER attached on CN rows (no verified CN billing renewal endpoint — `row.renewal === undefined`). `planWindowBucket`/`infoBucket` never call `enrichBucket`; `trae.ts` never imports `enrichBucket`/`gateBlockedPlanWindows`/`finalizeBuckets`. Tests call `enrichBucket` directly on the CN aggregate row (`routing_priority === PRIORITY.UNKNOWN_RESET` = `50`, `waste_risk === 'NONE'`, `waste_score === 0` — NOT `CRITICAL` which `reset_in_seconds: 0` without the flag would produce via `calculator.ts:81,106-108`) and call `finalizeBuckets` + `StateSchema.safeParse` for full pipeline/schema verification.
  - **CN `info_only` row on a `percent` declared window:** The unlimited `infoBucket` uses `model_id: 'trae-usage'` so `reconcileCardWindows` sees it in `seen` and returns length 1. Its `tier_type` is `'metered'` with `info_only: true` (`infoBucket` fixed shape). Foundation Task 2/3 made `enrichBucket` return `PRIORITY.INFO_ONLY` (`waste_risk: 'NONE'`), `bucketStatus` check `info_only` before `metered` (`'info'` status → `INFO` chip), UI `WindowRow` check `info_only` before `displayOf` (no percent bar), and `nextPickEligible` return `false` (`src/lib/availability.ts:148`); `accountHasHeadroom` filters `isPlanRow` (excludes `info_only`) and returns `false` for an info-only row set (`availability.ts:59-60`). Tests assert all of these directly.
- **Shared `test/unit.test.ts` bindings — verified at HEAD `6236199` (never duplicate an import or declaration):**
  - **Already bound — REUSE, never re-import or redeclare:** `test` (`test/unit.test.ts:12`), `assert` (13), `PRIORITY` (16), `enrichBucket` (19), `bucketStatus` (22 — all four imported from `../src/scraper/calculator.js` which re-exports `PRIORITY` and `bucketStatus` from `status.ts`), `accountHasHeadroom` (31), `nextPickEligible` (33), type `NormalizedQuotaBucket` and `Provider` (74), `scraperBase` (`import * as scraperBase from '../src/scraper/providers/base.js';` line 1334 — used in tests for `httpJsonMeta` type, `HttpError` and `HTTP_TIMEOUT_MS` without adding any `base.js` import), `CardSpecSchema` (1651), `reconcileCardWindows` (1652), `finalizeBuckets` and `SCRAPERS` (1653), type `LoadedCard` (1654), `kiroFs` (`import * as kiroFs from 'node:fs';` line 3442) and `StateSchema` (3443). Types `Provider` and `NormalizedQuotaBucket` and `LoadedCard` are used in helper return/param types only (type-stripped by `tsx`).
  - **New top-level bindings added by Step 1 (all verified ABSENT in `test/unit.test.ts` at HEAD `6236199` by substring scan):** ONE namespace import `import * as traeMod from '../src/scraper/providers/trae.js';`, ONE interface `TraeCallRecord`, and `traeExpectedReasons`, `traeNowMs`, `traeMakeJwt`, `traeIntlFixture`, `traeCnPack`, `traeTestCard`, `traeSpecFor`, `traeMakeFetch`, `traeAssertPlaceholder`, `traeAssertStateSchema` (all `trae`/`Trae` prefixed). All 11 test names start with `'trae: '` matching `--test-name-pattern="^trae:"`.
  - **Clean brand-new-module RED:** `traeTestCard()` reads `config/cards/trae.json` lazily via `kiroFs.readFileSync` ONLY inside `test(...)` execution (never at module top level). Step 1 appends tests ONLY: `src/scraper/collect.ts`, `config/cards/trae.json` and `src/scraper/providers/trae.ts` are NOT touched until Step 3. Therefore Step 2 fails during ESM module resolution of the namespace import with `ERR_MODULE_NOT_FOUND` before any test body or card read runs.
  - **Typecheck and line endings:** `tsconfig.json` `include` covers `src` (`npm run typecheck` = `tsc --noEmit` checks new `trae.ts` and modified `collect.ts` — planner verified exit `0` and also verified standalone strict `tsc` on the appended test block produced ZERO new errors beyond pre-existing baseline ones). Working tree files (`test/unit.test.ts`, `src/scraper/collect.ts`, `config/cards/trae.json`, `.env.example`, `docs/setup.md`, `AGENTS.md`) are LF on disk on this machine (`fs.readFileSync(..., 'utf8')` contains `\n` with no `\r\n`); `core.autocrlf` is `true` in repo git config, so committed markdown blobs are LF and `git -c core.autocrlf=false archive HEAD` extracts LF files. This plan file is written LF and every `old_string` code fence below was verified byte-exact (`count === 1`) against LF on-disk files read via `fs.readFileSync(..., 'utf8')`. Edit matches file text read on disk, so the `old_string` blocks below (no surrounding `+`/fence characters) match directly.
- **Planner block-extraction replay results (fresh temp dir OUTSIDE repo, `git -c core.autocrlf=false archive HEAD`, `node_modules` junction, NO `.env`, offline — all code and Edit anchors extracted programmatically from THIS saved plan file and applied only after asserting `count(old_string) === 1` on `fs.readFileSync(..., 'utf8')` LF on-disk text):**
  - Step 2 RED (Step 1 applied only, `collect.ts` unmodified and `trae.ts` absent): exit `1` (`exit=1`), `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<tmp>/src/scraper/providers/trae.js' imported from <tmp>/test/unit.test.ts`, summary `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` (no `ENOENT`, no SyntaxError).
  - Step 4 and final Step 8 gates after Steps 3–7: focused `ℹ tests 11` / `ℹ pass 11` / `ℹ fail 0` (exit 0); `npm test` `ℹ tests 170` / `ℹ pass 170` / `ℹ fail 0` (exit 0); `npm run typecheck` exit 0; `npm run cards:check` exit 0 printing `cards: 47 (6 shown)` (clean archive without user overrides), exact row `  tmpl  trae           Trae                1w  shipped` and `cards:check OK`, no `trae` warn/FAIL line.
  - Secret scans and brief extraction: added-lines scan on all 6 modified tracked files found 0 token-pattern matches and full-file grep on `src/scraper/providers/trae.ts` printed `exit=1`. Superpowers `task-brief PLAN 17 <tmp-out>` exited 0 producing a non-empty brief starting with the Task 17 heading and containing no Task 18 content; `task-brief PLAN 18 <tmp-out>` exited `3`. All temp directories and the `node_modules` junction were removed afterward (repo `node_modules` verified intact, zero commits/staging in real repo).
- **`docs/cards.md` intentionally deferred to controller sweep (runbook §5.1 line 171 and WP-07 scope):** Runbook §5.1 permits `docs/cards.md` updates only in WP-04 and WP-06 (and the WP-07 user/contract scope forbids editing it in Task 17). At HEAD `docs/cards.md:109-152` says `17 scraper-backed` / `30 hidden templates without a scraper` (`47 = 17 + 30`), `All 30 cards ... have no SCRAPERS entry`, coding table row `coding plans / agent IDEs` still lists `Trae (trae)`, and the closing paragraph lists `Trae` under remaining research. Once Task 17 adds `SCRAPERS['trae']`, those statements become 1-WP stale (true scraper-backed count becomes **18**, no-scraper templates **29**, `47 = 18 + 29`). **Do NOT edit `docs/cards.md` in Task 17.** Instead the implementer MUST flag this interim staleness explicitly in the Task 17 report, and the controller MUST do a final `docs/cards.md` reconciliation for Trae (and Perplexity `perplexity` and llama.cpp `llama-cpp` when WP-08/WP-09 land — compute exact final scraper-backed/no-scraper counts from `SCRAPERS`/registry at that time, e.g. `47 = 20 + 27` only if all three of Trae/Perplexity/llama.cpp become scraper-backed on existing cards with zero new card files, and remove whichever of `Trae (trae)`/`Perplexity (perplexity)`/`llama.cpp (llama-cpp)` now have scrapers from the no-scraper group table while fixing group sums and the `All N cards` sentence) BEFORE declaring the whole branch finished. Keeping `docs/cards.md` out of Task 17's `git add` is mandatory.
- **Live-auth verification is controller-only AFTER Task 17 review is clean (never run by implementer or tests):** Follow runbook §7 direct-call snippet (writes ZERO files, never touches `data/state.json`, never prints credentials) with `WP_MODULE="./src/scraper/providers/trae.ts"`, `WP_FN="scrapeTrae"` and `WP_SECRET_VARS` matching the configured region (`TRAE_ACCESS_TOKEN` for Intl or `TRAE_COOKIE` for CN, with `TRAE_REGION` set accordingly). Check `Boolean` of the required env credential without printing it; if absent run child with that credential unset and verify clean lone `trae-entitlements` `unavailable` row with the pinned missing-credential reason and 0 HTTP calls (`NO CREDENTIAL — unavailable path verified`). Never claim live quota verified when unavailable and never flip `trae` `shown` to `true` in shipped JSON. Planner made ZERO live calls to `trae.ai` or `trae.cn` and never read `.env` or IDE local storage.
- **Secret-scan pre-existing `sk-ant-sid` lines:** `docs/setup.md` already contains Claude example lines `CLAUDE_SESSION_KEY=sk-ant-sid01-...` and `CLAUDE_SESSION_KEY=sk-ant-sid…` in HEAD (outside our edited blocks — our Step 6 Edits leave those lines untouched). NEVER edit them and NEVER run bare `grep sk-ant-sid docs/setup.md` as a pass/fail gate. Use added-lines-only `git diff HEAD -U0` on the **6 modified tracked files** (`src/scraper/collect.ts`, `config/cards/trae.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md`) and full-file grep on the **1 new file** (`src/scraper/providers/trae.ts`); both expected `exit=1` (planner verified 0 matches on all 7 deliverables). Fake fixture tokens (`'fake-cn-jwt'`, `'fake-intl-jwt'`, base64url JWTs of `{ sub: 'u1' }`/`{ data: { tob_tenant_id: 'tob_123' } }` and `'session_fake=cn-cookie-secret-123'`) contain none of the banned patterns.

## File Structure

- Create `src/scraper/providers/trae.ts` — self-contained Trae module: dense provider-quirk header comment block, `TraeScraperDeps`, pure `parseTraeIntlEntitlements`, pure `parseTraeCnEntitlements`, pure `isTraeEnterpriseJwt`, never-throwing `scrapeTrae(deps?)` over single-attempt `httpJsonMeta` with fixed non-secret reasons and lone undeclared `trae-entitlements` placeholders. Module-local constants/helpers stay unexported.
- Modify `config/cards/trae.json` — keep all identity fields unchanged (`id` `trae`, `label` `Trae`, `company` `ByteDance`, `url` `https://www.trae.ai/`, `website` `https://www.bytedance.com`, `palette` `orange`, `order` `190`, `aliases` `["trae", "trae ai"]`, `shown` `false`, `usage` `{}`, NO `billing`); replace `windows: []` with the one `trae-usage` window and replace console-only `notes` with accurate region/credential/reset/enterprise/CN-URL-override notes.
- Modify `src/scraper/collect.ts` — import `scrapeTrae` from `./providers/trae.js` after `scrapeGeminiApp` import and add `'trae': scrapeTrae` after `'gemini-app'` in `SCRAPERS` (17 → 18 keys; no other key touched).
- Modify `test/unit.test.ts` — Step 1 appends ONE `traeMod` namespace import, `TraeCallRecord`/`trae*` helpers and 11 `test('trae: ...')` tests at EOF after the last 5 lines of the Gemini App registry test; Step 3 updates the existing `Object.keys(SCRAPERS).length` expected count from `17` to `18` in that Gemini App test. Reuses all existing imports; zero network calls; reads only shipped `config/cards/trae.json` lazily.
- Modify `.env.example` — insert Trae block (5 blank variables `TRAE_REGION=`, `TRAE_ACCESS_TOKEN=`, `TRAE_DEVICE_ID=`, `TRAE_COOKIE=`, `TRAE_GLOBAL_CLUSTER=` with exact semantics comments) after `GEMINI_WEB_LABEL=` and before the Qwen header.
- Modify `docs/setup.md` — add `trae` credential table row after `gemini-app` row before `qwen` row, and add full `### Trae — Intl USD allowance or CN credits (`trae`)` section immediately before `### Qwen — no public quota endpoint`.
- Modify `AGENTS.md` — add Trae provider quirk bullet after the Gemini App bullet and immediately before the Claude 429 bullet (`reset_unknown` data-contract bullet above is NOT touched). No `docs/cards.md` change (deferred controller sweep documented above).

---

### Task 17: Trae Intl & CN entitlements scraper, card window, registration, and docs

**Files:**
- Create: `src/scraper/providers/trae.ts` (Step 3 — complete new module written in one `Write`)
- Modify: `src/scraper/collect.ts:28-29,54` (Step 3 — import `scrapeTrae` and register `'trae': scrapeTrae` only AFTER Step 2 RED is recorded)
- Modify: `config/cards/trae.json` (Step 3 — full `Write` replacement with 1 declared window and updated `notes`, `shown: false`, no `billing`)
- Test: `test/unit.test.ts` (Step 1 — append ONE complete Trae block at EOF via `Edit` after unique 5-line anchor; Step 3 — update pre-existing `SCRAPERS` count assertion `17` → `18` via `Edit`)
- Modify: `.env.example:149-151` (Step 5 — Trae env block after `GEMINI_WEB_LABEL=` before Qwen header, full-line anchors)
- Modify: `docs/setup.md:31-32,307-309` (Step 6 — `trae` credential table row after `gemini-app` row, and Trae subsection before `### Qwen` line, verbatim full-line anchors)
- Modify: `AGENTS.md:264-266` (Step 7 — Trae provider quirk bullet between Gemini App and Claude 429 bullets, verbatim full-line anchors)

**Interfaces:**
- Consumes (all verified directly in current repo at HEAD `6236199`):
  - From `src/scraper/providers/base.ts` (imported by `src/scraper/providers/trae.ts`):
    - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (`base.ts:419-455` — `used_pct` written verbatim so pass `roundPct(...)`; writes `resets_at: args.resets_at`; sets `reset_unknown: true` only when truthy; NO `renewal` arg).
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket` (`base.ts:318-345` — sets `unavailable: true`, `unavailable_reason` and `notes` = `reason`, `used_pct: 0` placeholder and its own `last_updated`).
    - `infoBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_count?: number; balance_unit_label?: string; limit_label?: string; notes?: string; last_updated?: string }): RawBucket` (`base.ts:462-494` — sets `tier_type: 'metered'`, `info_only: true`, `used_pct: 0`, `reset_in_seconds: 0`).
    - `httpJsonMeta<T = unknown>(url: string, init: RequestInit = {}, timeoutMs: number = HTTP_TIMEOUT_MS): Promise<HttpJsonResult<T>>` (`base.ts:152-181` where `HttpJsonResult<T> = { data: T; status: number; headers: Headers }` at `base.ts:130-134` — single attempt, `redirect: 'manual'` default, throws `HttpError` on non-2xx, never echoes body text in JSON parse error).
    - `HttpError` (`base.ts:87-97` — `readonly status: number`, `readonly retryAfterSeconds?: number`; NEVER read/interpolate `.message`, `.body` or `.url` into outputs), `HTTP_TIMEOUT_MS: number` (`base.ts:85`, default `15_000`), `roundPct(n: number): number` (`base.ts:31-33` — clamps 0..100 and rounds to 0.1), `strictNumber(raw: unknown): number | undefined` (`base.ts:184-189` — rejects `null`, `''`, whitespace strings, NaN/Infinity), `timestampMsFrom(raw: unknown): number | undefined` (`base.ts:192-205` — epoch sec/ms and ISO → epoch ms within years 2001..2100), type `RawBucket` (`base.ts:12-15`), type `ProviderScraper = () => Promise<RawBucket[]>` (`base.ts:18`). Do NOT import or call `httpJson`, `resetSecondsFrom`, `decodeJwt`, `keyedAccounts`, `enrichBucket` or `finalizeBuckets` in `trae.ts`.
  - From `../../types/quota.js` (type-only import in `trae.ts`): `QuotaRenewal` (`src/types/quota.ts:60-73` — `{ at: string; cycle?: string; auto_renew?: boolean; plan?: string; source?: 'provider_api' | 'derived'; note?: string }`).
  - Used in tests via already-bound identifiers (NO new imports for these): `test`, `assert`, `PRIORITY` (`PRIORITY.UNKNOWN_RESET === 50`), `enrichBucket(row)`, `bucketStatus(enrichedRow)` (`'info'` for `info_only`), `accountHasHeadroom(card, fin)`, `nextPickEligible(specFor, fin)(row)`, `scraperBase.httpJsonMeta` (type), `scraperBase.HttpError`, `scraperBase.HTTP_TIMEOUT_MS`, `CardSpecSchema`, `reconcileCardWindows(card, delivered)`, `finalizeBuckets(raw, specFor)` (`src/scraper/collect.ts:93-100`), `SCRAPERS`, `kiroFs`, `StateSchema`, types `LoadedCard`/`Provider`/`NormalizedQuotaBucket`.
- Produces (exact public surface of new file `src/scraper/providers/trae.ts` — one type-only interface plus 4 runtime exports; NO default export and NO other runtime exports; registered as `'trae': scrapeTrae` in `src/scraper/collect.ts` `SCRAPERS`):
  - `export interface TraeScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number }` — `fetchJson` defaults to `httpJsonMeta` (single attempt; never `httpJson`), `env` defaults to `process.env` (never reads `.env` file directly), `nowMs` defaults to `() => Date.now()` (wrapper only; called ONCE per `scrapeTrae` invocation into `atMs`).
  - `export function parseTraeIntlEntitlements(payload: unknown, nowMs: number): RawBucket[]` — pure Intl USD mapper over `user_entitlement_pack_list` (top-level array else `data.user_entitlement_pack_list` array else `[]`): returns `[row]` containing ONE combined `trae-usage` `periodic_fixed` plan row for the first valid active pack (`used_pct` from `roundPct((used/total)*100)` of basic+bonus USD, `resets_at` ISO from `end_time`, `reset_in_seconds` from `nowMs`, `reset_unknown` unset, `limit_window_hours` from start/end when valid, exact `$` basic/bonus split `limit_label` ≤120 chars, `last_updated` from `nowMs`, `renewal` monthly `provider_api` spread on row with `plan` from `display_desc` only when non-blank), or `[]` when no valid active pack so wrapper emits lone `trae-entitlements` placeholder. Never throws, never calls `Date.now()`.
  - `export function parseTraeCnEntitlements(payload: unknown, nowMs: number): RawBucket[]` — pure CN mapper: aggregate `usage_summary` (`is_credits_billing === true`, finite `total_amount > 0` and `consumed_amount >= 0`) preferred with active `group_type === 0` plan `display_desc` `notes`; else active non-expired pack-sum fallback (`status` undefined or `1`, positive finite `credits_limit`, `credits_amount` default `0` only when omitted/null, `limit_label` `<used> / <total> credits` or `<used> / <total> USD` when root `is_dollar_usage_billing === true`); returns `[row]` one `trae-usage` `periodic_fixed` row with `reset_unknown: true`, `reset_in_seconds: 0`, `resets_at` undefined and NO `renewal` — or ONE `infoBucket` unlimited `info_only` row when an active non-expired pack has `credits_limit === -1` — or `[]` when nothing valid. Never throws, never calls `Date.now()`.
  - `export function isTraeEnterpriseJwt(jwt: string): boolean` — pure local base64url JWT payload check: true iff 3 non-empty dot-separated segments with base64url payload chars decoding via `JSON.parse` to a plain object with plain-object `data` and truthy `data.tob_tenant_id` OR `data.tenant_id` string starting with `'tob'`. Never verifies signature (local skip only, never logs JWT) and NEVER throws — returns `false` for non-string input, empty token, <2 dots / extra segments / empty segment, invalid base64url charset, invalid JSON, array/`null`/primitive payload, missing/non-plain-object `data`, or non-matching claims.
  - `export async function scrapeTrae(deps?: TraeScraperDeps): Promise<RawBucket[]>` — zero-arg callable (`scrapeTrae()` is assignable to `ProviderScraper = () => Promise<RawBucket[]>`), dispatches on trimmed lowercase `TRAE_REGION` (`'cn'` → CN `TRAE_COOKIE` cookie exchange MVP only; anything else → `'intl'` `TRAE_ACCESS_TOKEN` route), never crosses regions or hosts, never calls `ExchangeToken` or `ide_user_ent_usage`, never throws (outer `try/catch`), returns raw un-enriched buckets (or ONE undeclared `trae-entitlements` `unavailableBucket` placeholder on missing credential/enterprise guard/HTTP or business error/empty parser result), and never touches `data/state.json`.

- [ ] **Step 1: Write the failing Trae tests (append complete block to `test/unit.test.ts`)**

Append at the END of `test/unit.test.ts` (currently **6452 lines** at HEAD `6236199`), immediately after the final 5 lines of `test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', ...)`. Use `Edit` with `old_string` = the exact 5-line anchor below (verified to occur **exactly once** in `test/unit.test.ts`) and `new_string` = that exact `old_string` + one blank line + the entire TypeScript block below. Only new top-level import is `traeMod`; every other identifier (`test`, `assert`, `PRIORITY`, `enrichBucket`, `bucketStatus`, `accountHasHeadroom`, `nextPickEligible`, `scraperBase`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, `LoadedCard`, `Provider`, `NormalizedQuotaBucket`, `kiroFs`, `StateSchema`) is already bound earlier in the file — do NOT re-import or redeclare any of them. Do NOT edit `src/scraper/collect.ts`, `config/cards/trae.json` or create `src/scraper/providers/trae.ts` in this step (keeps Step 2 RED a clean module-resolution failure, not an assertion or `ENOENT` failure).

Anchor (`old_string`):
```ts
  assert.equal('google' in SCRAPERS, false);
  assert.equal(SCRAPERS['ollama'], undefined);
  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.notEqual(SCRAPERS['ollama-cloud'], SCRAPERS['gemini-app']);
});
```

Block to append after one blank line:
```ts
// -----------------------------------------------------------------------------
// WP-07 Trae Intl & CN (trae): entitlements parsers, cookie/JWT transport, guard
// -----------------------------------------------------------------------------

import * as traeMod from '../src/scraper/providers/trae.js';

interface TraeCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

const traeExpectedReasons = {
  missingIntlToken: 'set TRAE_ACCESS_TOKEN (IDE JWT from Trae intl) for TRAE_REGION=intl',
  missingCnCookie: 'set TRAE_COOKIE from a signed-in api.trae.cn request for TRAE_REGION=cn',
  enterprise: 'Trae enterprise seat quota is not exposed by consumer endpoints',
  cnSession: 'Trae CN session expired — re-paste TRAE_COOKIE',
  device4014: 'Trae entitlement request rejected (code 4014) — check token or TRAE_DEVICE_ID',
  rate4008: 'Trae entitlement rate/quota limited (code 4008) — back off and retry later',
  rate4011: 'Trae entitlement rate/quota limited (code 4011) — back off and retry later',
  requestFailed: 'Trae entitlement request failed or timed out',
  intlEmpty: 'Trae intl entitlement response had no active quota pack (shape or limit changed)',
  cnEmpty: 'Trae CN entitlement response had no usable credit quota or active pack data',
} as const;

function traeNowMs(): number {
  return 1788500000000;
}

function traeMakeJwt(payload: unknown): string {
  return `eyJhbGciOiJIUzI1NiJ9.${Buffer.from(JSON.stringify(payload)).toString('base64url')}.sig`;
}

function traeIntlFixture(): Record<string, unknown> {
  return {
    user_entitlement_pack_list: [
      {
        display_desc: 'Pro',
        package_name: 'must-not-be-used',
        entitlement_base_info: {
          start_time: 1786000000,
          end_time: 1788592000,
          quota: { basic_usage_limit: 20, bonus_usage_limit: 5 },
        },
        usage: { basic_usage_amount: 5, bonus_usage_amount: 1 },
      },
    ],
  };
}

function traeCnPack(limit: unknown, usedAmount?: unknown, endSec = 1789000000): Record<string, unknown> {
  return {
    group_type: 0,
    status: 1,
    display_desc: 'Pro pack',
    entitlement_base_info: {
      end_time: endSec,
      quota: { credits_limit: limit },
    },
    ...(usedAmount === undefined ? {} : { usage: { credits_amount: usedAmount } }),
  };
}

function traeTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/trae.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/trae.json',
  };
}

function traeSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'trae' ? card : undefined);
}

function traeMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: TraeCallRecord[] } {
  const calls: TraeCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function traeAssertPlaceholder(rows: import('../src/scraper/providers/base.js').RawBucket[], expectedReason?: string): void {
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'trae-entitlements');
  assert.equal(rows[0].provider, 'trae');
  assert.equal(rows[0].display_name, 'Trae');
  assert.equal(rows[0].window_label, 'Plan allowance');
  assert.equal(rows[0].tier_type, 'periodic_fixed');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].unavailable_reason, expectedReason ?? rows[0].unavailable_reason);
  const reconciled = reconcileCardWindows(traeTestCard(), rows);
  assert.equal(reconciled.length, 1);
  assert.equal(reconciled[0], rows[0]);
}

function traeAssertStateSchema(buckets: NormalizedQuotaBucket[], nowMs: number): void {
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));
}

test('trae: matrix 1 Intl combined USD allowance, split label, renewal and derived window hours', () => {
  const endSec = 1788592000;
  const nowMs = (endSec - 7200) * 1000;
  const rows = traeMod.parseTraeIntlEntitlements(traeIntlFixture(), nowMs);
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'trae-usage');
  assert.equal(row.provider, 'trae');
  assert.equal(row.display_name, 'Trae');
  assert.equal(row.window_label, 'Plan allowance');
  assert.equal(row.tier_type, 'periodic_fixed');
  assert.equal(row.capacity.used_pct, 24);
  assert.equal(row.capacity.reset_unknown, undefined);
  assert.equal(row.capacity.resets_at, new Date(1788592000000).toISOString());
  assert.equal(row.capacity.reset_in_seconds, 7200);
  assert.equal(row.capacity.limit_window_hours, (1788592000 - 1786000000) / 3600);
  assert.equal(row.capacity.limit_window_hours, 720);
  assert.equal(row.capacity.limit_label, '$6.00 of $25.00 used (basic $5/$20, bonus $1/$5)');
  assert.ok((row.capacity.limit_label ?? '').includes('$'));
  assert.ok((row.capacity.limit_label ?? '').length <= 120);
  assert.deepEqual(row.renewal, {
    at: new Date(1788592000000).toISOString(),
    cycle: 'monthly',
    plan: 'Pro',
    source: 'provider_api',
  });
  assert.equal(row.renewal?.at, row.capacity.resets_at);
  assert.equal('waste_risk' in row, false);

  const shorter = traeIntlFixture() as { user_entitlement_pack_list: Array<{ entitlement_base_info: { start_time: number } }> };
  shorter.user_entitlement_pack_list[0].entitlement_base_info.start_time = endSec - 3600;
  assert.equal(traeMod.parseTraeIntlEntitlements(shorter, nowMs)[0].capacity.limit_window_hours, 1);

  const noStart = traeIntlFixture();
  const baseOnly = (noStart.user_entitlement_pack_list as Array<Record<string, unknown>>)[0].entitlement_base_info as Record<string, unknown>;
  delete baseOnly.start_time;
  const noStartRow = traeMod.parseTraeIntlEntitlements(noStart, nowMs)[0];
  assert.equal(noStartRow.capacity.limit_window_hours, undefined);

  const baseFallbackLabel = traeIntlFixture();
  const packs = baseFallbackLabel.user_entitlement_pack_list as Array<Record<string, unknown>>;
  delete packs[0].display_desc;
  (packs[0].entitlement_base_info as Record<string, unknown>).display_desc = 'Base Plan';
  assert.equal(traeMod.parseTraeIntlEntitlements(baseFallbackLabel, nowMs)[0].renewal?.plan, 'Base Plan');

  const card = traeTestCard();
  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 1);
  assert.equal(reconciled[0], rows[0]);
  const fin = finalizeBuckets(rows, traeSpecFor(card));
  traeAssertStateSchema(fin, nowMs);
  assert.equal(accountHasHeadroom(card, fin), true);
});

test('trae: matrix 2 Intl end_time normalization, data fallback, invalid packs and wrapper placeholder', async () => {
  const nowMs = traeNowMs();
  const expectedIso = new Date(1788592000000).toISOString();
  for (const endRaw of [1788592000, '1788592000000', 1788592000000]) {
    const payload = traeIntlFixture();
    (payload.user_entitlement_pack_list as Array<Record<string, unknown>>)[0].entitlement_base_info = {
      start_time: 1786000000,
      end_time: endRaw,
      quota: { basic_usage_limit: 20, bonus_usage_limit: 5 },
    };
    const rows = traeMod.parseTraeIntlEntitlements(payload, nowMs);
    assert.equal(rows.length, 1);
    assert.equal(rows[0].capacity.resets_at, expectedIso);
  }

  const wrappedData = {
    data: {
      user_entitlement_pack_list: (traeIntlFixture().user_entitlement_pack_list as unknown[]),
    },
  };
  assert.equal(traeMod.parseTraeIntlEntitlements(wrappedData, nowMs)[0].capacity.resets_at, expectedIso);

  const baseOf = (mutate: (pack: Record<string, unknown>, base: Record<string, unknown>, quota: Record<string, unknown>) => void): Record<string, unknown> => {
    const payload = traeIntlFixture();
    const pack = (payload.user_entitlement_pack_list as Array<Record<string, unknown>>)[0];
    const base = pack.entitlement_base_info as Record<string, unknown>;
    const quota = base.quota as Record<string, unknown>;
    mutate(pack, base, quota);
    return payload;
  };
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, base) => { delete base.quota; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, _b, q) => { q.basic_usage_limit = 0; q.bonus_usage_limit = 0; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, _b, q) => { q.bonus_usage_limit = 'abc'; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((_p, b) => { b.end_time = 1700000000; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(baseOf((p) => { p.usage = { basic_usage_amount: 'bad' }; }), nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(null, nowMs), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(traeIntlFixture(), Number.NaN), []);

  const mock = traeMakeFetch(() => ({ user_entitlement_pack_list: [{ entitlement_base_info: { end_time: 1788592000 } }] }));
  const rows = await traeMod.scrapeTrae({
    fetchJson: mock.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: traeMakeJwt({ sub: 'u1' }) },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(rows, traeExpectedReasons.intlEmpty);
  assert.equal(JSON.stringify(rows).includes('trae-usage'), false);
});

test('trae: matrix 3 CN aggregate credits use reset_unknown and enrich to priority 50 NONE', () => {
  const nowMs = 1788500000000;
  const payload = {
    is_credits_billing: true,
    usage_summary: { total_amount: 2000, consumed_amount: 500 },
    user_entitlement_pack_list: [
      { group_type: 0, status: 1, display_desc: 'Pro', entitlement_base_info: { end_time: 1789000000 } },
      { group_type: 0, status: 1, display_desc: 'Addon', entitlement_base_info: { end_time: 1789100000 } },
      { group_type: 1, status: 1, display_desc: 'BonusGroup', entitlement_base_info: { end_time: 1789200000 } },
      { group_type: 0, status: 0, display_desc: 'InactivePlan', entitlement_base_info: { end_time: 1789300000 } },
    ],
  };
  const rows = traeMod.parseTraeCnEntitlements(payload, nowMs);
  assert.equal(rows.length, 1);
  const row = rows[0];
  assert.equal(row.model_id, 'trae-usage');
  assert.equal(row.capacity.used_pct, 25);
  assert.equal(row.capacity.reset_unknown, true);
  assert.equal(row.capacity.reset_in_seconds, 0);
  assert.equal(row.capacity.resets_at, undefined);
  assert.equal(row.renewal, undefined);
  assert.equal(row.capacity.limit_label, '500 / 2000 credits');
  assert.ok(!row.capacity.limit_label?.includes('$'));
  assert.equal(row.notes, 'Pro · Addon');

  const enriched = enrichBucket(row);
  assert.equal(enriched.waste_risk, 'NONE');
  assert.equal(enriched.routing_priority, 50);
  assert.equal(PRIORITY.UNKNOWN_RESET, 50);
  assert.equal(enriched.routing_priority, PRIORITY.UNKNOWN_RESET);
  assert.equal(enriched.waste_score, 0);
  assert.notEqual(enriched.waste_risk, 'CRITICAL');

  const card = traeTestCard();
  const fin = finalizeBuckets(rows, traeSpecFor(card));
  assert.equal(fin[0].routing_priority, 50);
  traeAssertStateSchema(fin, nowMs);
  assert.equal(reconcileCardWindows(card, rows).length, 1);

  const noLabels = traeMod.parseTraeCnEntitlements({ is_credits_billing: true, usage_summary: { total_amount: 100, consumed_amount: 10 }, user_entitlement_pack_list: [] }, nowMs);
  assert.equal(noLabels[0].notes, undefined);
});

test('trae: matrix 4 CN pack-sum fallback filters packs and handles total_amount <= 0 and USD label', () => {
  const nowMs = traeNowMs();
  const twoPacks = [
    traeCnPack(1000, 200, 1788592000),
    {
      group_type: 1,
      status: 1,
      entitlement_base_info: { end_time: '1788592000' },
      product_extra: { subscription_extra: { quota: { credits_limit: 500 } } },
      usage: { credits_amount: 50 },
    },
    traeCnPack(0, 999),
    traeCnPack(5000, 1, 1700000000),
    traeCnPack('abc', 400),
    traeCnPack(-5, 5),
  ];
  const missingFlag = traeMod.parseTraeCnEntitlements({ user_entitlement_pack_list: twoPacks }, nowMs);
  assert.equal(missingFlag.length, 1);
  assert.equal(missingFlag[0].model_id, 'trae-usage');
  assert.equal(missingFlag[0].capacity.used_pct, 16.7);
  assert.equal(missingFlag[0].capacity.limit_label, '250 / 1500 credits');
  assert.equal(missingFlag[0].capacity.reset_unknown, true);
  assert.equal(missingFlag[0].capacity.resets_at, undefined);
  assert.equal(missingFlag[0].renewal, undefined);

  const ignoredSummary = traeMod.parseTraeCnEntitlements({
    is_credits_billing: false,
    usage_summary: { total_amount: 99999, consumed_amount: 1 },
    user_entitlement_pack_list: twoPacks,
  }, nowMs);
  assert.equal(ignoredSummary[0].capacity.limit_label, '250 / 1500 credits');

  const zeroAggregate = traeMod.parseTraeCnEntitlements({
    is_credits_billing: true,
    usage_summary: { total_amount: 0, consumed_amount: 0 },
    user_entitlement_pack_list: twoPacks,
  }, nowMs);
  assert.equal(zeroAggregate[0].capacity.limit_label, '250 / 1500 credits');
  assert.equal(zeroAggregate[0].capacity.used_pct, 16.7);

  const omittedUsage = traeMod.parseTraeCnEntitlements({ user_entitlement_pack_list: [traeCnPack(1000, undefined)] }, nowMs);
  assert.equal(omittedUsage[0].capacity.used_pct, 0);
  assert.equal(omittedUsage[0].capacity.limit_label, '0 / 1000 credits');

  const badUsage = traeMod.parseTraeCnEntitlements({
    user_entitlement_pack_list: [traeCnPack(500, 'abc'), traeCnPack(500, 100, 1788600000)],
  }, nowMs);
  assert.equal(badUsage[0].capacity.limit_label, '100 / 500 credits');
  assert.equal(badUsage[0].capacity.used_pct, 20);

  const expireFallback = traeMod.parseTraeCnEntitlements({
    user_entitlement_pack_list: [{ status: 1, quota: undefined, expire_time: 1789000000, product_extra: { subscription_extra: { quota: { credits_limit: 300 } } }, usage: { credits_amount: 60 } }],
  }, nowMs);
  assert.equal(expireFallback[0].capacity.limit_label, '60 / 300 credits');

  const usd = traeMod.parseTraeCnEntitlements({ is_dollar_usage_billing: true, user_entitlement_pack_list: twoPacks }, nowMs);
  assert.equal(usd[0].capacity.limit_label, '250 / 1500 USD');
  assert.ok(!usd[0].capacity.limit_label?.includes('credits'));
});

test('trae: matrix 4 CN unlimited credits_limit -1 emits infoBucket and empty data returns lone placeholder', async () => {
  const nowMs = traeNowMs();
  const card = traeTestCard();
  const unlimited = traeMod.parseTraeCnEntitlements({
    user_entitlement_pack_list: [traeCnPack(-1, undefined, 1789000000), traeCnPack(1000, 100, 1789000000)],
  }, nowMs);
  assert.equal(unlimited.length, 1);
  assert.equal(unlimited[0].model_id, 'trae-usage');
  assert.equal(unlimited[0].info_only, true);
  assert.equal(unlimited[0].tier_type, 'metered');
  assert.equal(unlimited[0].capacity.limit_label, 'Unlimited');
  assert.equal(unlimited[0].capacity.balance_unit_label, undefined);
  assert.equal(unlimited[0].capacity.balance_count, undefined);
  assert.ok((unlimited[0].notes ?? '').includes('Unlimited'));
  const finInfo = finalizeBuckets(unlimited, traeSpecFor(card));
  assert.equal(bucketStatus(finInfo[0]), 'info');
  assert.equal(nextPickEligible(traeSpecFor(card), finInfo)(finInfo[0]), false);
  assert.equal(accountHasHeadroom(card, finInfo), false);
  assert.equal(reconcileCardWindows(card, unlimited).length, 1);
  traeAssertStateSchema(finInfo, nowMs);

  assert.deepEqual(traeMod.parseTraeCnEntitlements({ user_entitlement_pack_list: [traeCnPack(-1, undefined, 1700000000)] }, nowMs), []);
  assert.deepEqual(traeMod.parseTraeCnEntitlements({ is_credits_billing: true, usage_summary: { total_amount: -1, consumed_amount: 0 } }, nowMs), []);
  assert.deepEqual(traeMod.parseTraeCnEntitlements(null, nowMs), []);

  let emptyIdx = 0;
  const emptyMock = traeMakeFetch(() => { emptyIdx += 1; return emptyIdx === 1 ? { Result: { Token: 'fake-cn-jwt' } } : { is_credits_billing: true, usage_summary: { total_amount: 0, consumed_amount: 0 }, user_entitlement_pack_list: [] }; });
  const res = await traeMod.scrapeTrae({
    fetchJson: emptyMock.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: 'fake-cn-cookie=1' },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(res, traeExpectedReasons.cnEmpty);
});

test('trae: matrix 5 enterprise JWT guard skips Intl fetch and stops CN before entitlement call', async () => {
  const nowMs = traeNowMs();
  const tobJwt = traeMakeJwt({ data: { tob_tenant_id: 'tob_123' } });
  const tenantTobJwt = traeMakeJwt({ data: { tenant_id: 'tob_enterprise' } });
  assert.equal(traeMod.isTraeEnterpriseJwt(tobJwt), true);
  assert.equal(traeMod.isTraeEnterpriseJwt(tenantTobJwt), true);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ data: { tenant_id: 'user_1' } })), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ data: { tob_tenant_id: '' } })), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ sub: 'u1' })), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt(null)), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(traeMakeJwt({ data: [] })), false);
  for (const bad of ['garbage', 'a.b', 'a..c', '', 'e30.!!!.sig']) {
    assert.equal(traeMod.isTraeEnterpriseJwt(bad), false, bad);
  }
  assert.equal(traeMod.isTraeEnterpriseJwt(null as unknown as string), false);
  assert.equal(traeMod.isTraeEnterpriseJwt(123 as unknown as string), false);

  const spy = traeMakeFetch(() => {
    throw new Error('fetch must not be called for enterprise token');
  });
  const intlRows = await traeMod.scrapeTrae({
    fetchJson: spy.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: tobJwt },
    nowMs: () => nowMs,
  });
  assert.equal(spy.calls.length, 0);
  traeAssertPlaceholder(intlRows, traeExpectedReasons.enterprise);
  assert.equal(JSON.stringify(intlRows).includes(tobJwt), false);

  const personalJwt = traeMakeJwt({ sub: 'u1' });
  assert.equal(traeMod.isTraeEnterpriseJwt(personalJwt), false);
  const okMock = traeMakeFetch(() => traeIntlFixture());
  const okRows = await traeMod.scrapeTrae({
    fetchJson: okMock.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: personalJwt },
    nowMs: () => nowMs,
  });
  assert.equal(okMock.calls.length, 1);
  assert.equal(okRows[0].model_id, 'trae-usage');

  let cnCalls = 0;
  const cnFetch = traeMakeFetch(() => {
    cnCalls += 1;
    return { Result: { Token: tobJwt } };
  });
  const cnRows = await traeMod.scrapeTrae({
    fetchJson: cnFetch.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: 'fake-cn-cookie=enterprise' },
    nowMs: () => nowMs,
  });
  assert.equal(cnCalls, 1);
  traeAssertPlaceholder(cnRows, traeExpectedReasons.enterprise);
  assert.equal(JSON.stringify(cnRows).includes(tobJwt), false);
});

test('trae: matrix 6 CN cookie exchange and v2 entitlement exact requests and no secret leakage', async () => {
  const nowMs = traeNowMs();
  const rawCookie = '  session_fake=cn-cookie-secret-123; other=x  ';
  const trimmedCookie = rawCookie.trim();
  let idx = 0;
  const mock = traeMakeFetch(() => {
    idx += 1;
    if (idx === 1) return { Result: { Token: '  fake-cn-jwt  ' } };
    return {
      is_credits_billing: true,
      usage_summary: { total_amount: 2000, consumed_amount: 500 },
      user_entitlement_pack_list: [{ group_type: 0, status: 1, display_desc: 'Pro' }],
    };
  });
  const rows = await traeMod.scrapeTrae({
    fetchJson: mock.fetchJson,
    env: { TRAE_REGION: ' CN ', TRAE_COOKIE: rawCookie, TRAE_GLOBAL_CLUSTER: 'us', TRAE_ACCESS_TOKEN: 'must-be-ignored' },
    nowMs: () => nowMs,
  });
  assert.equal(mock.calls.length, 2);
  assert.deepEqual(mock.calls.map((c) => c.url), [
    'https://api.trae.cn/cloudide/api/v3/common/GetUserToken',
    'https://api.trae.cn/trae/api/v2/pay/user_current_entitlement_list',
  ]);
  const c1 = mock.calls[0];
  assert.equal(c1.init?.method, 'POST');
  assert.equal(c1.init?.redirect, 'manual');
  assert.equal(c1.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.deepEqual(c1.init?.headers, {
    Cookie: trimmedCookie,
    'Content-Type': 'application/json',
    Origin: 'https://www.trae.cn',
    Referer: 'https://www.trae.cn/',
  });
  assert.equal(c1.init?.body, '{}');

  const c2 = mock.calls[1];
  assert.equal(c2.init?.method, 'POST');
  assert.equal(c2.init?.redirect, 'manual');
  assert.equal(c2.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.deepEqual(c2.init?.headers, {
    Authorization: 'Cloud-IDE-JWT fake-cn-jwt',
    Cookie: trimmedCookie,
    'Content-Type': 'application/json',
    Origin: 'https://www.trae.cn',
    Referer: 'https://www.trae.cn/',
  });
  const authHeader = (c2.init?.headers as Record<string, string>).Authorization;
  assert.ok(authHeader.startsWith('Cloud-IDE-JWT '));
  assert.ok(!authHeader.startsWith('Bearer '));
  assert.deepEqual(JSON.parse(String(c2.init?.body)), { require_usage: true, full_data: true });
  assert.equal(JSON.parse(String(c2.init?.body)).require_usage, true);
  for (const c of mock.calls) assert.equal(c.url.includes('ExchangeToken'), false);

  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'trae-usage');
  assert.equal(rows[0].capacity.used_pct, 25);
  const outText = JSON.stringify(rows);
  assert.equal(outText.includes('fake-cn-jwt'), false);
  assert.equal(outText.includes(trimmedCookie), false);
  assert.equal(outText.includes('session_fake'), false);
});

test('trae: matrix 6 CN GetUserToken code/missing Token and HTTP failure mapping without leaks', async () => {
  const nowMs = traeNowMs();
  const cookie = 'session_fake=cn-cookie-supersecret';
  for (const [body, expected] of [
    [{ code: 1001 }, traeExpectedReasons.cnSession],
    [{ code: 1001, Result: { Token: 'should-not-be-used' } }, traeExpectedReasons.cnSession],
    [{ Result: {} }, traeExpectedReasons.cnSession],
    [{ Result: { Token: '   ' } }, traeExpectedReasons.cnSession],
    [{ code: 4014, message: `reflect ${cookie}` }, traeExpectedReasons.device4014],
    [{ code: 4008, message: cookie }, traeExpectedReasons.rate4008],
    [{ code: 4011 }, traeExpectedReasons.rate4011],
    [{ code: 9999 }, traeExpectedReasons.cnSession],
  ] as Array<[unknown, string]>) {
    const mock = traeMakeFetch(() => body);
    const rows = await traeMod.scrapeTrae({
      fetchJson: mock.fetchJson,
      env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
      nowMs: () => nowMs,
    });
    assert.equal(mock.calls.length, 1, JSON.stringify(body));
    traeAssertPlaceholder(rows, expected);
    assert.equal(JSON.stringify(rows).includes(cookie), false);
    assert.equal(JSON.stringify(rows).includes('reflect'), false);
  }

  const http401 = traeMakeFetch(() => {
    throw new scraperBase.HttpError(401, 'https://api.trae.cn/cloudide/api/v3/common/GetUserToken', `body ${cookie}`);
  });
  const r401 = await traeMod.scrapeTrae({
    fetchJson: http401.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  assert.equal(http401.calls.length, 1);
  traeAssertPlaceholder(r401, 'Trae credential rejected or expired (HTTP 401) — refresh TRAE_COOKIE');
  assert.equal(JSON.stringify(r401).includes(cookie), false);

  let n = 0;
  const http429Call2 = traeMakeFetch(() => {
    n += 1;
    if (n === 1) return { Result: { Token: 'fake-cn-jwt-secret-xyz' } };
    throw new scraperBase.HttpError(429, 'https://api.trae.cn/trae/api/v2/pay/user_current_entitlement_list', `bad ${cookie} fake-cn-jwt-secret-xyz`, 45);
  });
  const r429 = await traeMod.scrapeTrae({
    fetchJson: http429Call2.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  assert.equal(http429Call2.calls.length, 2);
  traeAssertPlaceholder(r429, 'Trae entitlement rate limited (HTTP 429) — retry after 45s');
  assert.equal(JSON.stringify(r429).includes(cookie), false);
  assert.equal(JSON.stringify(r429).includes('fake-cn-jwt-secret-xyz'), false);

  const timeout = traeMakeFetch(() => {
    throw new Error(`socket timeout with ${cookie}`);
  });
  const rTimeout = await traeMod.scrapeTrae({
    fetchJson: timeout.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(rTimeout, traeExpectedReasons.requestFailed);

  let cnBizN = 0;
  const cnBiz = traeMakeFetch(() => {
    cnBizN += 1;
    return cnBizN === 1 ? { code: 0, Result: { Token: 'fake-cn-jwt' } } : { code: 1001, message: cookie };
  });
  const rCnBiz = await traeMod.scrapeTrae({
    fetchJson: cnBiz.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: cookie },
    nowMs: () => nowMs,
  });
  assert.equal(cnBiz.calls.length, 2);
  traeAssertPlaceholder(rCnBiz, traeExpectedReasons.cnSession);
  assert.equal(JSON.stringify(rCnBiz).includes(cookie), false);
});

test('trae: matrix 7 Intl cluster hosts, exact headers, device-id toggle, region isolation and 4014', async () => {
  const nowMs = traeNowMs();
  const token = traeMakeJwt({ sub: 'intl-user-1' });
  for (const [cluster, expectedHost, deviceId, expectDevice] of [
    [undefined, 'api-sg-central.trae.ai', undefined, false],
    ['sg', 'api-sg-central.trae.ai', undefined, false],
    [' US ', 'api-us-east.trae.ai', ' device-abc ', true],
    ['bogus', 'api-sg-central.trae.ai', '', false],
  ] as Array<[string | undefined, string, string | undefined, boolean]>) {
    const mock = traeMakeFetch(() => traeIntlFixture());
    const env: Record<string, string> = { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token };
    if (cluster !== undefined) env.TRAE_GLOBAL_CLUSTER = cluster;
    if (deviceId !== undefined) env.TRAE_DEVICE_ID = deviceId;
    const rows = await traeMod.scrapeTrae({ fetchJson: mock.fetchJson, env, nowMs: () => nowMs });
    assert.equal(mock.calls.length, 1);
    const call = mock.calls[0];
    assert.equal(call.url, `https://${expectedHost}/trae/api/v1/pay/user_current_entitlement_list`);
    assert.ok(!call.url.includes('trae.cn'));
    assert.equal(call.init?.method, 'POST');
    assert.equal(call.init?.redirect, 'manual');
    assert.equal(call.init?.body, '{}');
    assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
    const expectedHeaders: Record<string, string> = {
      'Content-Type': 'application/json',
      Accept: 'application/json',
      Authorization: `Cloud-IDE-JWT ${token}`,
      'X-Cloudide-Token': token,
      'x-ide-token': token,
      'x-app-id': '6eefa01c-1036-4c7e-9ca5-d891f63bfcd8',
      'x-app-version': '3.5.51',
      'x-ide-version': '3.5.51',
    };
    if (expectDevice) expectedHeaders['x-device-id'] = deviceId?.trim() ?? '';
    assert.deepEqual(call.init?.headers, expectedHeaders);
    assert.equal('x-device-id' in (call.init?.headers as Record<string, string>), expectDevice);
    assert.equal(rows[0].model_id, 'trae-usage');
  }

  const biz4014 = traeMakeFetch(() => ({ code: 4014, message: `reflected ${token}` }));
  const r4014 = await traeMod.scrapeTrae({
    fetchJson: biz4014.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token, TRAE_DEVICE_ID: 'dev1' },
    nowMs: () => nowMs,
  });
  assert.equal(biz4014.calls.length, 1);
  traeAssertPlaceholder(r4014, traeExpectedReasons.device4014);
  assert.equal(JSON.stringify(r4014).includes(token), false);

  const http401 = traeMakeFetch(() => {
    throw new scraperBase.HttpError(401, 'https://api-sg-central.trae.ai/trae/api/v1/pay/user_current_entitlement_list', token);
  });
  const r401 = await traeMod.scrapeTrae({
    fetchJson: http401.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token },
    nowMs: () => nowMs,
  });
  assert.equal(http401.calls.length, 1);
  traeAssertPlaceholder(r401, 'Trae credential rejected or expired (HTTP 401) — refresh TRAE_ACCESS_TOKEN');
  assert.equal(JSON.stringify(r401).includes(token), false);

  const http500 = traeMakeFetch(() => {
    throw new scraperBase.HttpError(503, 'https://api-sg-central.trae.ai/x', token);
  });
  const r500 = await traeMod.scrapeTrae({
    fetchJson: http500.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: token },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(r500, 'Trae entitlement request failed (HTTP 503)');
});

test('trae: missing credentials and unknown region never cross regions or call transport', async () => {
  const nowMs = traeNowMs();
  const spy = traeMakeFetch(() => {
    throw new Error('no transport expected');
  });
  const missingIntl = await traeMod.scrapeTrae({
    fetchJson: spy.fetchJson,
    env: { TRAE_REGION: 'intl', TRAE_ACCESS_TOKEN: '  ', TRAE_COOKIE: 'cookie-set-but-not-intl' },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(missingIntl, traeExpectedReasons.missingIntlToken);

  const missingCn = await traeMod.scrapeTrae({
    fetchJson: spy.fetchJson,
    env: { TRAE_REGION: 'cn', TRAE_COOKIE: ' ', TRAE_ACCESS_TOKEN: traeMakeJwt({ sub: 'u1' }), TRAE_GLOBAL_CLUSTER: 'us' },
    nowMs: () => nowMs,
  });
  traeAssertPlaceholder(missingCn, traeExpectedReasons.missingCnCookie);
  assert.equal(spy.calls.length, 0);

  const unknownRegion = traeMakeFetch(() => traeIntlFixture());
  await traeMod.scrapeTrae({
    fetchJson: unknownRegion.fetchJson,
    env: { TRAE_REGION: 'us', TRAE_ACCESS_TOKEN: traeMakeJwt({ sub: 'u1' }) },
    nowMs: () => nowMs,
  });
  assert.equal(unknownRegion.calls.length, 1);
  assert.ok(unknownRegion.calls[0].url.startsWith('https://api-sg-central.trae.ai/'));
  assert.ok(!unknownRegion.calls.some((c) => c.url.includes('ide_user_ent_usage') || c.url.includes('ExchangeToken')));
});

test('trae: card spec, SCRAPERS registration, reconciliation, StateSchema and pure parser safety', () => {
  const rawCard = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/trae.json', import.meta.url), 'utf8'),
  ) as Record<string, unknown>;
  assert.equal('billing' in rawCard, false);
  const rawWindows = rawCard.windows as Array<Record<string, unknown>>;
  assert.equal(rawWindows.length, 1);
  assert.equal('hours' in rawWindows[0], false);

  const card = traeTestCard();
  assert.equal(card.id, 'trae');
  assert.equal(card.label, 'Trae');
  assert.equal(card.company, 'ByteDance');
  assert.equal(card.url, 'https://www.trae.ai/');
  assert.equal(card.website, 'https://www.bytedance.com');
  assert.equal(card.palette, 'orange');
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
  assert.equal(SCRAPERS['trae'], traeMod.scrapeTrae);
  assert.equal(typeof SCRAPERS['trae'], 'function');
  assert.equal(typeof SCRAPERS['gemini-app'], 'function');
  assert.deepEqual(Object.keys(traeMod).sort(), [
    'isTraeEnterpriseJwt',
    'parseTraeCnEntitlements',
    'parseTraeIntlEntitlements',
    'scrapeTrae',
  ]);

  assert.deepEqual(traeMod.parseTraeCnEntitlements(Symbol('x'), traeNowMs()), []);
  assert.deepEqual(traeMod.parseTraeIntlEntitlements(123, traeNowMs()), []);
});
```

- [ ] **Step 2: Run focused test to verify it fails (RED — brand-new module `ERR_MODULE_NOT_FOUND`)**

Run from repo root (only Step 1 applied; `src/scraper/providers/trae.ts` does NOT exist yet and `src/scraper/collect.ts` is still unmodified):

```bash
npx tsx --test --test-name-pattern="^trae:" test/unit.test.ts; echo "exit=$?"
```

Expected (verified by planner replay on HEAD `6236199`): process exits `1` (`exit=1`), test file module evaluation fails while resolving the new namespace import with `Error [ERR_MODULE_NOT_FOUND]: Cannot find module '<abs-path>/src/scraper/providers/trae.js' imported from <abs-path>/test/unit.test.ts`, and node test summary prints `ℹ tests 1`, `ℹ pass 0`, `ℹ fail 1` (0 tests pass; failure happens before any `test(...)` body or `traeTestCard()` card-file read runs). This `ERR_MODULE_NOT_FOUND` at module load IS the explicitly valid RED for a brand-new provider module per runbook §5 Stage A line 169. Do NOT proceed if the failure is a SyntaxError, `Duplicate identifier` (means a top-level name collision — none should exist at HEAD `6236199`), or `ENOENT` on `config/cards/trae.json`.

- [ ] **Step 3: Implement `trae.ts`, card JSON, `SCRAPERS` registration and registry count assertion**

Create `src/scraper/providers/trae.ts` with this exact complete content (header comment block explains why `Cloud-IDE-JWT` scheme, mandatory `require_usage: true`, never `ExchangeToken`, never cross-region, CN `reset_unknown` and local enterprise skip; all failure strings fixed and non-secret; only `httpJsonMeta` default transport, single attempt):

```ts
// =============================================================================
// Trae Intl & CN — entitlements scraper (existing card `trae`)
// =============================================================================
// Intl (`api-sg-central.trae.ai` or `api-us-east.trae.ai`) sends `TRAE_ACCESS_TOKEN`
// with the literal `Cloud-IDE-JWT ` scheme (NOT Bearer) plus Cloud-IDE headers and
// combines basic+bonus USD on one `trae-usage` row (`renewal` from `end_time`).
// CN (`api.trae.cn` only) trades `TRAE_COOKIE` for an in-memory `Result.Token` via
// GetUserToken, then POSTs v2 `user_current_entitlement_list` with MANDATORY
// `require_usage: true` (omitting it lets usage amounts come back absent and look
// like 0 used). Never call `ExchangeToken` — it spends/rotates Trae's refresh token
// and signs the IDE out. Never fall back across regions or call ide_user_ent_usage.
// CN `usage_summary` credits have no authoritative aggregate reset: pack expiries
// are bonus/promo expiries, so rows carry `reset_unknown: true` (priority 50 NONE,
// never `resets_at` from a pack). Enterprise JWTs are skipped locally before
// fetching because enterprise hosts 404 and personal endpoints return a personal
// free pack. Secrets and upstream messages never enter reasons, notes or logs.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  HttpError,
  httpJsonMeta,
  infoBucket,
  planWindowBucket,
  roundPct,
  strictNumber,
  timestampMsFrom,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';
import type { QuotaRenewal } from '../../types/quota.js';

const TRAE_INTL_SG_BASE = 'https://api-sg-central.trae.ai';
const TRAE_INTL_US_BASE = 'https://api-us-east.trae.ai';
const TRAE_CN_ORIGIN = 'https://www.trae.cn';
const TRAE_CN_API_BASE = 'https://api.trae.cn';
const TRAE_INTL_ENT_PATH = '/trae/api/v1/pay/user_current_entitlement_list';
const TRAE_CN_ENT_PATH = '/trae/api/v2/pay/user_current_entitlement_list';
const TRAE_CN_TOKEN_PATH = '/cloudide/api/v3/common/GetUserToken';
const TRAE_APP_ID = '6eefa01c-1036-4c7e-9ca5-d891f63bfcd8';
const TRAE_IDE_VERSION = '3.5.51';

const TRAE_MISSING_INTL_TOKEN_REASON = 'set TRAE_ACCESS_TOKEN (IDE JWT from Trae intl) for TRAE_REGION=intl';
const TRAE_MISSING_CN_COOKIE_REASON = 'set TRAE_COOKIE from a signed-in api.trae.cn request for TRAE_REGION=cn';
const TRAE_ENTERPRISE_REASON = 'Trae enterprise seat quota is not exposed by consumer endpoints';
const TRAE_CN_SESSION_REASON = 'Trae CN session expired — re-paste TRAE_COOKIE';
const TRAE_INTL_SESSION_REASON = 'Trae intl token expired — re-paste TRAE_ACCESS_TOKEN';
const TRAE_DEVICE_REASON = 'Trae entitlement request rejected (code 4014) — check token or TRAE_DEVICE_ID';
const TRAE_REQUEST_FAILED_REASON = 'Trae entitlement request failed or timed out';
const TRAE_INTL_EMPTY_REASON = 'Trae intl entitlement response had no active quota pack (shape or limit changed)';
const TRAE_CN_EMPTY_REASON = 'Trae CN entitlement response had no usable credit quota or active pack data';
const TRAE_UNLIMITED_NOTES = 'Unlimited credits per active plan pack (no fixed quota denominator)';

export interface TraeScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

type TraeFetchJson = typeof httpJsonMeta;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return isRecord(value) ? value : undefined;
}

function nonBlankString(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}

function optionalTraeAmount(raw: unknown): number | undefined {
  if (raw === undefined || raw === null) return 0;
  const n = strictNumber(raw);
  return n !== undefined && n >= 0 ? n : undefined;
}

function traePackList(root: Record<string, unknown>): unknown[] {
  if (Array.isArray(root.user_entitlement_pack_list)) return root.user_entitlement_pack_list;
  const data = asRecord(root.data);
  if (data && Array.isArray(data.user_entitlement_pack_list)) return data.user_entitlement_pack_list;
  return [];
}

function traePlaceholder(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'trae-entitlements',
      provider: 'trae',
      display_name: 'Trae',
      window_label: 'Plan allowance',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

export function isTraeEnterpriseJwt(jwt: string): boolean {
  try {
    if (typeof jwt !== 'string') return false;
    const parts = jwt.split('.');
    if (parts.length !== 3 || !parts[0] || !parts[1] || !parts[2]) return false;
    if (!/^[A-Za-z0-9_-]+$/.test(parts[1])) return false;
    const parsed: unknown = JSON.parse(Buffer.from(parts[1], 'base64url').toString('utf8'));
    const data = isRecord(parsed) ? asRecord(parsed.data) : undefined;
    if (!data) return false;
    if (data.tob_tenant_id) return true;
    return typeof data.tenant_id === 'string' && data.tenant_id.startsWith('tob');
  } catch {
    return false;
  }
}

export function parseTraeIntlEntitlements(payload: unknown, nowMs: number): RawBucket[] {
  try {
    const root = asRecord(payload);
    if (!root || !Number.isFinite(nowMs)) return [];
    for (const item of traePackList(root)) {
      const pack = asRecord(item);
      const base = pack ? asRecord(pack.entitlement_base_info) : undefined;
      const quota = base ? asRecord(base.quota) : undefined;
      if (!pack || !base || !quota) continue;
      const basicLimit = strictNumber(quota.basic_usage_limit);
      if (basicLimit === undefined || basicLimit < 0) continue;
      const bonusRaw = quota.bonus_usage_limit;
      const bonusLimit =
        bonusRaw === undefined || bonusRaw === null ? 0 : strictNumber(bonusRaw);
      if (bonusLimit === undefined || bonusLimit < 0) continue;
      const total = basicLimit + bonusLimit;
      if (!Number.isFinite(total) || total <= 0) continue;
      const endMs = timestampMsFrom(base.end_time);
      if (endMs === undefined || endMs <= nowMs) continue;
      const usage = asRecord(pack.usage);
      const basicUsed = optionalTraeAmount(usage?.basic_usage_amount);
      const bonusUsed = optionalTraeAmount(usage?.bonus_usage_amount);
      if (basicUsed === undefined || bonusUsed === undefined) continue;
      const used = basicUsed + bonusUsed;
      if (!Number.isFinite(used)) continue;
      const startMs = timestampMsFrom(base.start_time);
      const windowHours =
        startMs !== undefined && endMs > startMs ? (endMs - startMs) / 3_600_000 : undefined;
      const resetsAt = new Date(endMs).toISOString();
      const planName = nonBlankString(pack.display_desc) ?? nonBlankString(base.display_desc);
      const renewal: QuotaRenewal = {
        at: resetsAt,
        cycle: 'monthly',
        ...(planName !== undefined ? { plan: planName } : {}),
        source: 'provider_api',
      };
      const limitLabel =
        `$${used.toFixed(2)} of $${total.toFixed(2)} used ` +
        `(basic $${basicUsed}/$${basicLimit}, bonus $${bonusUsed}/$${bonusLimit})`;
      return [
        {
          ...planWindowBucket({
            provider: 'trae',
            model_id: 'trae-usage',
            display_name: 'Trae',
            window_label: 'Plan allowance',
            tier_type: 'periodic_fixed',
            used_pct: roundPct((used / total) * 100),
            reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
            resets_at: resetsAt,
            ...(windowHours !== undefined ? { limit_window_hours: windowHours } : {}),
            limit_label: limitLabel.slice(0, 120),
            last_updated: new Date(nowMs).toISOString(),
          }),
          renewal,
        },
      ];
    }
    return [];
  } catch {
    return [];
  }
}

function traeCnRow(
  used: number,
  total: number,
  dollar: boolean,
  notes: string | undefined,
  nowMs: number,
): RawBucket {
  return planWindowBucket({
    provider: 'trae',
    model_id: 'trae-usage',
    display_name: 'Trae',
    window_label: 'Plan allowance',
    tier_type: 'periodic_fixed',
    used_pct: roundPct((used / total) * 100),
    reset_in_seconds: 0,
    reset_unknown: true,
    limit_label: dollar ? `${used} / ${total} USD` : `${used} / ${total} credits`,
    last_updated: new Date(nowMs).toISOString(),
    ...(notes !== undefined ? { notes } : {}),
  });
}

export function parseTraeCnEntitlements(payload: unknown, nowMs: number): RawBucket[] {
  try {
    const root = asRecord(payload);
    if (!root || !Number.isFinite(nowMs)) return [];
    const packs = traePackList(root);
    const summary = asRecord(root.usage_summary);
    if (root.is_credits_billing === true && summary) {
      const total = strictNumber(summary.total_amount);
      const used = strictNumber(summary.consumed_amount);
      if (total !== undefined && total > 0 && used !== undefined && used >= 0) {
        const labels: string[] = [];
        for (const item of packs) {
          const pack = asRecord(item);
          if (!pack || pack.group_type !== 0 || (pack.status !== undefined && pack.status !== 1)) {
            continue;
          }
          const label = nonBlankString(pack.display_desc);
          if (label !== undefined) labels.push(label);
        }
        return [
          traeCnRow(used, total, false, labels.length > 0 ? labels.join(' · ') : undefined, nowMs),
        ];
      }
    }

    let total = 0;
    let used = 0;
    for (const item of packs) {
      const pack = asRecord(item);
      if (!pack || (pack.status !== undefined && pack.status !== 1)) continue;
      const base = asRecord(pack.entitlement_base_info);
      const quota = asRecord(base?.quota);
      const extraQuota = asRecord(asRecord(asRecord(pack.product_extra)?.subscription_extra)?.quota);
      const limit = strictNumber(quota?.credits_limit ?? extraQuota?.credits_limit);
      if (limit === undefined) continue;
      const endMs =
        timestampMsFrom(base?.end_time) ??
        timestampMsFrom(pack.expire_time) ??
        timestampMsFrom(base?.expire_time);
      if (endMs === undefined || endMs <= nowMs) continue;
      if (limit === -1) {
        return [
          infoBucket({
            provider: 'trae',
            model_id: 'trae-usage',
            display_name: 'Trae',
            window_label: 'Plan allowance',
            limit_label: 'Unlimited',
            notes: TRAE_UNLIMITED_NOTES,
            last_updated: new Date(nowMs).toISOString(),
          }),
        ];
      }
      if (limit <= 0) continue;
      const packUsed = optionalTraeAmount(asRecord(pack.usage)?.credits_amount);
      if (packUsed === undefined) continue;
      total += limit;
      used += packUsed;
    }
    if (!Number.isFinite(total) || total <= 0 || !Number.isFinite(used)) return [];
    return [traeCnRow(used, total, root.is_dollar_usage_billing === true, undefined, nowMs)];
  } catch {
    return [];
  }
}

function traeBusinessCode(data: unknown): number | undefined {
  const code = strictNumber(asRecord(data)?.code);
  return code !== undefined && code !== 0 ? code : undefined;
}

function traeRateCodeReason(code: number): string {
  return `Trae entitlement rate/quota limited (code ${code}) — back off and retry later`;
}

function traeBusinessCodeReason(code: number, region: 'intl' | 'cn'): string {
  if (code === 4014) return TRAE_DEVICE_REASON;
  if (code === 4008 || code === 4011) return traeRateCodeReason(code);
  if (code === 1001) return region === 'cn' ? TRAE_CN_SESSION_REASON : TRAE_INTL_SESSION_REASON;
  return `Trae entitlement request rejected (code ${code})`;
}

function traeHttpErrorReason(err: unknown, region: 'intl' | 'cn'): string {
  if (err instanceof HttpError) {
    if (err.status === 401 || err.status === 403) {
      const envName = region === 'cn' ? 'TRAE_COOKIE' : 'TRAE_ACCESS_TOKEN';
      return `Trae credential rejected or expired (HTTP ${err.status}) — refresh ${envName}`;
    }
    if (err.status === 429) {
      if (
        typeof err.retryAfterSeconds === 'number' &&
        Number.isFinite(err.retryAfterSeconds) &&
        err.retryAfterSeconds > 0
      ) {
        return `Trae entitlement rate limited (HTTP 429) — retry after ${err.retryAfterSeconds}s`;
      }
      return 'Trae entitlement rate limited (HTTP 429)';
    }
    return `Trae entitlement request failed (HTTP ${err.status})`;
  }
  return TRAE_REQUEST_FAILED_REASON;
}

async function scrapeTraeIntl(
  env: NodeJS.ProcessEnv,
  fetchJson: TraeFetchJson,
  atMs: number,
): Promise<RawBucket[]> {
  const token = (env.TRAE_ACCESS_TOKEN ?? '').trim();
  if (!token) return traePlaceholder(TRAE_MISSING_INTL_TOKEN_REASON);
  if (isTraeEnterpriseJwt(token)) return traePlaceholder(TRAE_ENTERPRISE_REASON);

  const base =
    (env.TRAE_GLOBAL_CLUSTER ?? '').trim().toLowerCase() === 'us'
      ? TRAE_INTL_US_BASE
      : TRAE_INTL_SG_BASE;
  const deviceId = (env.TRAE_DEVICE_ID ?? '').trim();
  const res = await fetchJson<unknown>(
    `${base}${TRAE_INTL_ENT_PATH}`,
    {
      method: 'POST',
      redirect: 'manual',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json',
        Authorization: `Cloud-IDE-JWT ${token}`,
        'X-Cloudide-Token': token,
        'x-ide-token': token,
        'x-app-id': TRAE_APP_ID,
        'x-app-version': TRAE_IDE_VERSION,
        'x-ide-version': TRAE_IDE_VERSION,
        ...(deviceId ? { 'x-device-id': deviceId } : {}),
      },
      body: '{}',
    },
    HTTP_TIMEOUT_MS,
  );
  const code = traeBusinessCode(res.data);
  if (code !== undefined) return traePlaceholder(traeBusinessCodeReason(code, 'intl'));
  const rows = parseTraeIntlEntitlements(res.data, atMs);
  return rows.length > 0 ? rows : traePlaceholder(TRAE_INTL_EMPTY_REASON);
}

async function scrapeTraeCn(
  env: NodeJS.ProcessEnv,
  fetchJson: TraeFetchJson,
  atMs: number,
): Promise<RawBucket[]> {
  const cookie = (env.TRAE_COOKIE ?? '').trim();
  if (!cookie) return traePlaceholder(TRAE_MISSING_CN_COOKIE_REASON);

  const exchange = await fetchJson<unknown>(
    `${TRAE_CN_API_BASE}${TRAE_CN_TOKEN_PATH}`,
    {
      method: 'POST',
      redirect: 'manual',
      headers: {
        Cookie: cookie,
        'Content-Type': 'application/json',
        Origin: TRAE_CN_ORIGIN,
        Referer: `${TRAE_CN_ORIGIN}/`,
      },
      body: '{}',
    },
    HTTP_TIMEOUT_MS,
  );
  const code1 = traeBusinessCode(exchange.data);
  const tokenValue = asRecord(asRecord(exchange.data)?.Result)?.Token;
  const jwt = typeof tokenValue === 'string' ? tokenValue.trim() : '';
  if (code1 !== undefined || !jwt) {
    if (code1 === 4014) return traePlaceholder(TRAE_DEVICE_REASON);
    if (code1 === 4008 || code1 === 4011) return traePlaceholder(traeRateCodeReason(code1));
    return traePlaceholder(TRAE_CN_SESSION_REASON);
  }
  if (isTraeEnterpriseJwt(jwt)) return traePlaceholder(TRAE_ENTERPRISE_REASON);

  const res = await fetchJson<unknown>(
    `${TRAE_CN_API_BASE}${TRAE_CN_ENT_PATH}`,
    {
      method: 'POST',
      redirect: 'manual',
      headers: {
        Authorization: `Cloud-IDE-JWT ${jwt}`,
        Cookie: cookie,
        'Content-Type': 'application/json',
        Origin: TRAE_CN_ORIGIN,
        Referer: `${TRAE_CN_ORIGIN}/`,
      },
      body: JSON.stringify({ require_usage: true, full_data: true }),
    },
    HTTP_TIMEOUT_MS,
  );
  const code2 = traeBusinessCode(res.data);
  if (code2 !== undefined) return traePlaceholder(traeBusinessCodeReason(code2, 'cn'));
  const rows = parseTraeCnEntitlements(res.data, atMs);
  return rows.length > 0 ? rows : traePlaceholder(TRAE_CN_EMPTY_REASON);
}

export async function scrapeTrae(deps?: TraeScraperDeps): Promise<RawBucket[]> {
  const env = deps?.env ?? process.env;
  const region: 'intl' | 'cn' =
    (env.TRAE_REGION ?? '').trim().toLowerCase() === 'cn' ? 'cn' : 'intl';
  try {
    const atMs = (deps?.nowMs ?? (() => Date.now()))();
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    if (region === 'cn') return await scrapeTraeCn(env, fetchJson, atMs);
    return await scrapeTraeIntl(env, fetchJson, atMs);
  } catch (err) {
    return traePlaceholder(traeHttpErrorReason(err, region));
  }
}
```

Use `Write` for a complete replacement of `config/cards/trae.json` with this exact content (all identity fields preserved, `url` stays `https://www.trae.ai/`, `shown: false`, no `hours` on the one window, no `billing` key, `notes` removes `"console-only"` and is 397 chars ≤500):

```json
{
  "id": "trae",
  "label": "Trae",
  "company": "ByteDance",
  "url": "https://www.trae.ai/",
  "website": "https://www.bytedance.com",
  "palette": "orange",
  "order": 190,
  "aliases": [
    "trae",
    "trae ai"
  ],
  "shown": false,
  "windows": [
    {
      "id": "trae-usage",
      "label": "Plan allowance",
      "kind": "monthly",
      "tier": "periodic_fixed",
      "optional": true,
      "display": "percent"
    }
  ],
  "usage": {},
  "notes": "Hidden by default; set TRAE_REGION=intl (default) with TRAE_ACCESS_TOKEN (USD basic+bonus allowance) or TRAE_REGION=cn with TRAE_COOKIE (credits; aggregate reset is unknown so reset_unknown is set). Optional TRAE_GLOBAL_CLUSTER=sg|us selects intl host; TRAE_DEVICE_ID adds x-device-id on intl. Enterprise seats unsupported. CN users may override url to https://www.trae.cn in data/cards/trae.json."
}
```

In `src/scraper/collect.ts`, apply these TWO exact `Edit` replacements (do NOT touch any other `SCRAPERS` key). `collect.ts` is edited only now — after Step 2 RED was recorded.

Edit A `old_string`:
```ts
import { scrapeGeminiApp } from './providers/gemini-app.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
```

Edit A `new_string`:
```ts
import { scrapeGeminiApp } from './providers/gemini-app.js';
import { scrapeTrae } from './providers/trae.js';
import type { ProviderScraper, RawBucket } from './providers/base.js';
```

Edit B `old_string`:
```ts
  'gemini-app': scrapeGeminiApp,
};
```

Edit B `new_string`:
```ts
  'gemini-app': scrapeGeminiApp,
  'trae': scrapeTrae,
};
```

In `test/unit.test.ts`, apply this ONE exact `Edit` replacement so the pre-existing WP-06 registry-count assertion expects 18 keys now that `'trae'` is registered (leave the rest of that Gemini test untouched):

Edit `old_string`:
```ts
test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.equal(Object.keys(SCRAPERS).length, 17);
```

Edit `new_string`:
```ts
test('gemini-app: SCRAPERS registers only gemini-app and leaves gemini, google and ollama untouched', () => {
  assert.equal(Object.keys(SCRAPERS).length, 18);
```

- [ ] **Step 4: Run focused and full tests plus typecheck to verify GREEN**

Run from repo root:

```bash
npx tsx --test --test-name-pattern="^trae:" test/unit.test.ts
npm test
npm run typecheck
```

Expected (all three exit `0`):
- Focused run: `ℹ tests 11`, `ℹ pass 11`, `ℹ fail 0`.
- `npm test`: `ℹ tests 170`, `ℹ pass 170`, `ℹ fail 0` (`159` baseline + `11` new).
- `npm run typecheck`: exit `0`, no errors printed.

If a test fails, fix the implementation (not the pinned contract numbers/strings) and re-run this step. Tests make ZERO real network calls (every `scrapeTrae` test passes an injected `fetchJson` spy and explicit `env` + `nowMs`) and read ONLY shipped `config/cards/trae.json` lazily via `kiroFs` — never `data/cards`, `.env`, IDE storage or browser stores.

- [ ] **Step 5: Document the five Trae env vars in `.env.example`**

In `.env.example` (LF line endings), use `Edit` with the exact full-line `old_string` and `new_string` below (old block verified to occur **exactly once** between `GEMINI_WEB_LABEL=` and the Qwen header). All five variables are written **blank** (`VAR=`) per Global Constraint 15/17; comments pin `TRAE_REGION` `intl`/`cn` (no cross-region fallback), `TRAE_ACCESS_TOKEN` for Intl only, `TRAE_GLOBAL_CLUSTER` `sg`/`us` for Intl host selection only, optional `TRAE_DEVICE_ID` `x-device-id` omitted when blank, and `TRAE_COOKIE` `.trae.cn` Cookie header rules (Local Storage `Cloud-IDE-Token` rejected, in-memory exchange only, never `ExchangeToken`/cookie rotation/AES decode, enterprise seats unsupported). No invented env names.

`old_string`:
```text
GEMINI_WEB_LABEL=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

`new_string`:
```text
GEMINI_WEB_LABEL=

# --- Trae Intl & CN (existing card `trae`, USD allowance or credits) ---------
# Region selector: `intl` (default) or `cn` only. Unknown values default to `intl`.
# The scraper NEVER retries or falls back across regions or hosts. Card `trae`
# ships hidden (`shown: false`) with `url` https://www.trae.ai/ (CN users can
# override `url` to https://www.trae.cn in a user data/cards/trae.json override).
TRAE_REGION=
# Intl IDE JWT (`eyJ…`) from a signed-in Trae intl IDE/user-config request. Sent
# ONLY to https://api-sg-central.trae.ai or https://api-us-east.trae.ai with the
# literal `Cloud-IDE-JWT ` scheme (not Bearer). Ignored on CN (CN MVP uses
# TRAE_COOKIE exchange only, never CN ide_user_ent_usage JWT fallback).
TRAE_ACCESS_TOKEN=
# Optional IDE-registered device id sent as `x-device-id` on Intl requests only
# (omitted entirely when blank; some Intl endpoints return 401 code 4014 without
# it). Never sent to trae.cn by this scraper.
TRAE_DEVICE_ID=
# CN Cookie header copied from a signed-in `api.trae.cn` dashboard DevTools
# request (`.trae.cn` parent cookies). Local Storage `Cloud-IDE-Token` is NOT
# accepted by GetUserToken. Sent only to https://api.trae.cn, exchanged in memory
# for Result.Token via GetUserToken and discarded — never persisted or logged.
# Never calls ExchangeToken (rotates refresh token / signs out IDE) or rotates
# cookies; never decodes AES storage.json blobs or reads IDE/browser stores.
TRAE_COOKIE=
# Intl cluster host selector only: `sg` (default -> api-sg-central.trae.ai) or
# `us` (-> api-us-east.trae.ai). Completely ignored when TRAE_REGION=cn (CN host
# is always https://api.trae.cn). Enterprise seats are unsupported: enterprise
# JWTs are detected locally and skipped before Intl requests (enterprise hosts
# 404; personal endpoints would report a personal free pack).
TRAE_GLOBAL_CLUSTER=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

- [ ] **Step 6: Document Trae in `docs/setup.md` (table row + subsection)**

In `docs/setup.md` apply these TWO exact `Edit` replacements with full-line `old_string`/`new_string` blocks (each `old_string` verified to occur **exactly once** in pristine `docs/setup.md`). Neither block touches the pre-existing Claude `sk-ant-sid` example lines.

Edit A (`trae` credential table row after `gemini-app` before `qwen`) `old_string`:
```text
| `gemini-app` | Gemini App | Consumer Gemini web 5-hour session + weekly compute pools (hidden card) | `GEMINI_WEB_COOKIE` (full Cookie header from `https://gemini.google.com/usage` DevTools); optional `GEMINI_WEB_ACCOUNT_INDEX`, `GEMINI_WEB_LABEL` | `gemini.google.com[/u/N]/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Edit A `new_string`:
```text
| `gemini-app` | Gemini App | Consumer Gemini web 5-hour session + weekly compute pools (hidden card) | `GEMINI_WEB_COOKIE` (full Cookie header from `https://gemini.google.com/usage` DevTools); optional `GEMINI_WEB_ACCOUNT_INDEX`, `GEMINI_WEB_LABEL` | `gemini.google.com[/u/N]/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery` |
| `trae` | Trae | Intl USD allowance (basic + bonus) or CN credits pool (hidden card, `shown: false`) | Intl: `TRAE_ACCESS_TOKEN` (IDE JWT); CN: `TRAE_COOKIE` (`.trae.cn` Cookie header from `api.trae.cn` DevTools); optional `TRAE_REGION`, `TRAE_GLOBAL_CLUSTER`, `TRAE_DEVICE_ID` | `api-sg-central.trae.ai` or `api-us-east.trae.ai` `/trae/api/v1/pay/user_current_entitlement_list` · `api.trae.cn/cloudide/api/v3/common/GetUserToken` + `api.trae.cn/trae/api/v2/pay/user_current_entitlement_list` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

Edit B (Trae subsection immediately before `### Qwen — no public quota endpoint`) `old_string`:
```text
### Qwen — no public quota endpoint

Your Qwen CLI is configured against an **Alibaba ModelStudio Token Plan**
```

Edit B `new_string`:
```text
### Trae — Intl USD allowance or CN credits (`trae`)

Existing card `trae` (label **Trae**) ships hidden (`shown: false`) and registers
`SCRAPERS['trae']`. It declares ONE shared optional window `trae-usage`
(label **Plan allowance**, `kind: "monthly"`, `tier: "periodic_fixed"`, `display: "percent"`)
whose `capacity.limit_label` carries the region's real unit — USD dollars on
Intl or credits on CN. International (`trae.ai`) and CN (`trae.cn`) are separate
accounts and regions: the scraper NEVER retries a credential against the other
region's hosts, NEVER calls `ExchangeToken` (that endpoint spends and rotates
Trae's refresh token and signs the IDE out), and NEVER reads IDE local storage,
AES `storage.json` blobs, browser cookie databases or `.env` directly.

Set `TRAE_REGION` to `intl` (default; case-insensitive after trim, unknown values
fall back to `intl`) or `cn` (also case-insensitive after trim). Only five
Trae variables exist in `.env.example` — all shipped blank:
`TRAE_REGION`, `TRAE_ACCESS_TOKEN`, `TRAE_DEVICE_ID`, `TRAE_COOKIE` and
`TRAE_GLOBAL_CLUSTER`. Leave the card hidden unless you use it, or turn on
`shown` in the Cards view once configured.

**International (`TRAE_REGION=intl`, `TRAE_ACCESS_TOKEN`):**
1. In a signed-in Trae international IDE session (or the Trae user-config store
   where you manage your own IDE config), copy the IDE JWT (`eyJ…`) value
   yourself and paste it into `TRAE_ACCESS_TOKEN` in `.env`. Never paste the
   literal `Cloud-IDE-JWT ` prefix or `Bearer ` — the scraper prepends the exact
   scheme `Cloud-IDE-JWT ` (never `Bearer`) and sends `X-Cloudide-Token` and
   `x-ide-token` with the raw token plus `x-app-id` `6eefa01c-1036-4c7e-9ca5-d891f63bfcd8`
   and `x-app-version` / `x-ide-version` `3.5.51`.
2. Pick the host cluster with `TRAE_GLOBAL_CLUSTER`: `sg` (default) calls
   `POST https://api-sg-central.trae.ai/trae/api/v1/pay/user_current_entitlement_list`;
   `us` calls `POST https://api-us-east.trae.ai/trae/api/v1/pay/user_current_entitlement_list`.
   `TRAE_GLOBAL_CLUSTER` is the ONLY cluster variable — it is ignored on CN.
3. Optional `TRAE_DEVICE_ID`: when non-blank after trim, its trimmed value is
   sent as `x-device-id` on Intl requests only. When unset or blank the
   `x-device-id` key is omitted entirely (some endpoints otherwise answer
   HTTP 401 or body `code: 4014`, which needs an IDE-registered device id).

Intl calls send JSON body `{}`, `redirect: 'manual'` and the `HTTP_TIMEOUT_MS`
timeout with a single attempt (`httpJsonMeta`). The pure mapper takes the first
valid active pack (`end_time` > now, numeric non-negative basic limit plus
optional bonus limit, finite `total > 0` — never divided by zero and never
filled from tier prices) and combines basic + bonus USD into ONE `trae-usage`
row: `used = basic_used + bonus_used`, `total = basic_limit + bonus_limit`,
`used_pct = roundPct(100 * used / total)`. `limit_label` keeps the basic/bonus
split visible, e.g. `$6.00 of $25.00 used (basic $5/$20, bonus $1/$5)`; `renewal`
is attached on that one row as `{ at: ISO(end_time), cycle: 'monthly', plan: display_desc, source: 'provider_api' }`
(`plan` uses `display_desc` on pack or `entitlement_base_info`, never
`package_name`, and is omitted when no label is reported). `limit_window_hours`
is derived from `end_time - start_time` when both are valid.

**CN (`TRAE_REGION=cn`, `TRAE_COOKIE` — MVP cookie route only):**
1. Sign in to the Trae CN dashboard in your browser, open DevTools → **Network**,
   reload, and select a request to `api.trae.cn`. Copy the full `Cookie` **request**
   header value (`.trae.cn` parent cookies) into `TRAE_COOKIE`. Local Storage
   `Cloud-IDE-Token` is NOT accepted by `GetUserToken` — copying it from
   Application → Local Storage will fail; copy the `Cookie` header instead.
2. Call 1 is `POST https://api.trae.cn/cloudide/api/v3/common/GetUserToken` with
   headers `Cookie`, `Content-Type: application/json`, `Origin: https://www.trae.cn`,
   `Referer: https://www.trae.cn/` and body `{}`. The returned `Result.Token` JWT
   is trimmed and held ONLY in an in-memory variable (never written to disk,
   never logged or placed in `notes`/`unavailable_reason`/URLs).
3. Call 2 is `POST https://api.trae.cn/trae/api/v2/pay/user_current_entitlement_list`
   with `Authorization: Cloud-IDE-JWT <Result.Token>`, the same `Cookie` header,
   `Content-Type`/`Origin`/`Referer` headers and JSON body
   `{"require_usage": true, "full_data": true}` — `require_usage: true` (boolean)
   is MANDATORY on v2 because omitting it can return packs without usage amounts
   and look like 0 used. `GetUserToken` exchanges the cookie for a short-lived
   token without rotating the cookie, and `Set-Cookie` responses are ignored.

CN MVP supports ONLY this `TRAE_COOKIE` exchange route. `TRAE_ACCESS_TOKEN`
without `TRAE_COOKIE` on CN returns the missing-`TRAE_COOKIE` UNAVAILABLE
placeholder with **zero HTTP calls**: the optional `ide_user_ent_usage` CN JWT
fallback from `docs/scraper-plan.md` is excluded from MVP (and `ide_user_ent_usage`
is never called), and `TRAE_GLOBAL_CLUSTER` is ignored so CN always uses
`https://api.trae.cn` (never `trae.ai` hosts).

**CN credits math, unknown reset and unlimited packs:** when `is_credits_billing === true`
and `usage_summary` has finite `total_amount > 0` and `consumed_amount >= 0`, the
aggregate is authoritative: one `trae-usage` row with `used_pct = roundPct(100 * consumed_amount / total_amount)`
and `limit_label` `<used> / <total> credits` (no `$`). Because CN packs have
independent bonus/sign-in expiries and no authoritative aggregate reset
timestamp, the row sets `capacity.reset_unknown: true` and `reset_in_seconds: 0`
and leaves `resets_at` undefined (never inferred from a pack's `end_time`).
UI, text and CLI render `unknown` reset and `classifyRisk` returns
`waste_risk: 'NONE'`, `routing_priority: 50` (`PRIORITY.UNKNOWN_RESET`) and
`waste_score: 0` rather than a CRITICAL expiry countdown. `notes` lists active
plan labels (`group_type === 0`, `status` omitted or `1`, `display_desc`) joined
by ` · `.

When `is_credits_billing !== true` or `total_amount <= 0`/invalid, the parser
falls back to summing active non-expired packs (pack `status` omitted or `1`,
normalized `entitlement_base_info.end_time` → `expire_time` > now) reading
`credits_limit` from `entitlement_base_info.quota` or
`product_extra.subscription_extra.quota`: `limit === 0` feature packs, negative
limits other than `-1`, non-numeric limits like `"abc"` and packs with invalid
`usage.credits_amount` are skipped (`strictNumber` never coerces `"abc"` to 0);
`usage.credits_amount` defaults to `0` ONLY when omitted/null on a positive-limit
pack. Root `is_dollar_usage_billing === true` labels the sum `<used> / <total> USD`
instead of `credits`. An active non-expired pack with `credits_limit === -1`
renders an informational `infoBucket` row (`info_only: true`, `INFO` chip,
`limit_label: "Unlimited"`, `balance_unit_label` omitted, no percent bar and never
`next_pick`), not a 0% quota row.

**Enterprise seat guard, failure placeholder and non-secret errors:**
`isTraeEnterpriseJwt` decodes only the JWT payload locally (base64url JSON, no
network call) and returns true when `data.tob_tenant_id` is truthy or
`data.tenant_id` starts with `'tob'`. On Intl an enterprise `TRAE_ACCESS_TOKEN`
returns `UNAVAILABLE` with exact reason `Trae enterprise seat quota is not exposed by consumer endpoints`
and **0 HTTP calls** (enterprise hosts 404 and personal endpoints would return
the user's personal free pack instead). An exchanged CN JWT matching that check
stops before Call 2 after 1 HTTP call with the same reason.

Every total/auth/business/shape/timeout failure returns ONE undeclared
`trae-entitlements` UNAVAILABLE placeholder (`window_label: "Plan allowance"`,
`tier_type: "periodic_fixed"`) so `reconcileCardWindows` passes that single row
through without synthesizing a second `trae-usage` row (pure parsers return `[]`
on invalid/empty data and the wrapper substitutes the placeholder). HTTP 401/403
advises refreshing `TRAE_ACCESS_TOKEN` (Intl) or `TRAE_COOKIE` (CN); business
`code: 1001` on CN or missing `Result.Token` returns `Trae CN session expired — re-paste TRAE_COOKIE`
after 1 call; `code: 4014` reports the device/token reason mentioning `4014` and
`TRAE_DEVICE_ID`; `code: 4008`/`4011` report a rate/quota block with the numeric
code and back off (never retried in a tight loop); HTTP 429 mentions `429` and
`Retry-After` seconds when positive. Reasons NEVER echo cookie values, JWTs,
`ExchangeToken` URLs, upstream `message`/`body` text or `err.message`.

**Card console URL for CN users:** shipped `url` stays `https://www.trae.ai/`
(`website` stays `https://www.bytedance.com`, no `billing` key on the card because
Intl `renewal` is provider-reported and CN has no confirmed billing cycle).
CN users who want the card header link to open CN can override `url` to
`https://www.trae.cn` in a personal `data/cards/trae.json` override (or via the
Cards view) — never edit the read-only shipped `config/cards/trae.json` and never
put tokens in `data/cards/trae.json`.

### Qwen — no public quota endpoint

Your Qwen CLI is configured against an **Alibaba ModelStudio Token Plan**
```

- [ ] **Step 7: Update `AGENTS.md` Trae provider quirk bullet (full-line anchors)**

In `AGENTS.md` insert the Trae provider quirk bullet immediately after the Gemini App bullet's last lines and before the Claude 429 bullet line, using `Edit` with the exact full-line `old_string` and `new_string` below (verified to occur **exactly once**). Do NOT edit the `reset_unknown` bullet under `### Data contract` or any other card bullet.

`old_string`:
```text
  refresh cookie; NEVER echo cookie, `location` URL, body text, `err.message` or
  GraphQL `errors[].message` into `unavailable_reason`/`notes`. Pure parser uses
  `nowMs` only, never throws and returns 1–2 non-empty rows.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

`new_string`:
```text
  refresh cookie; NEVER echo cookie, `location` URL, body text, `err.message` or
  GraphQL `errors[].message` into `unavailable_reason`/`notes`. Pure parser uses
  `nowMs` only, never throws and returns 1–2 non-empty rows.
- **Trae (`trae`) uses `Cloud-IDE-JWT` on region-locked hosts; CN aggregate reset is `reset_unknown`, never `ExchangeToken` or cross-region.**
  Card `trae` declares ONE optional `trae-usage` window (`label: "Plan allowance"`,
  `kind: "monthly"`, `tier: "periodic_fixed"`, `display: "percent"`, no `hours`,
  no `billing`); `shown: false` by default and `url` stays `https://www.trae.ai/`
  (CN users override `url` to `https://www.trae.cn` only in a user
  `data/cards/trae.json` override). `TRAE_REGION` trims/lowercases to `'cn'` else
  `'intl'` (default `'intl'`). `Authorization` is literal `'Cloud-IDE-JWT ' + token`
  — NEVER `'Bearer '`. Intl (`TRAE_ACCESS_TOKEN` required; missing → 0 HTTP calls)
  calls `POST https://api-sg-central.trae.ai/trae/api/v1/pay/user_current_entitlement_list`
  (`TRAE_GLOBAL_CLUSTER` trimmed lowercase `'us'` → `api-us-east.trae.ai`, else `sg`;
  `TRAE_GLOBAL_CLUSTER` is the ONLY cluster env name) with `Content-Type`/`Accept`,
  `Cloud-IDE-JWT` Authorization, `X-Cloudide-Token`, `x-ide-token`, `x-app-id`
  `6eefa01c-1036-4c7e-9ca5-d891f63bfcd8`, `x-app-version`/`x-ide-version` `3.5.51`,
  `'x-device-id'` key ONLY when trimmed `TRAE_DEVICE_ID` non-blank (omitted key
  otherwise), body `'{}'`, `redirect: 'manual'`, `HTTP_TIMEOUT_MS`, single
  `httpJsonMeta` attempt (`fetchJson ?? httpJsonMeta` in `TraeScraperDeps`, never
  `httpJson`). Intl `parseTraeIntlEntitlements` picks the FIRST valid active pack
  (`endMs = timestampMsFrom(base.end_time) > nowMs`, basic ≥0, bonus omitted/null → 0
  else finite ≥0, `total > 0`), combines basic+bonus USD on ONE `trae-usage` row
  (`limit_label` exact `` `$${used.toFixed(2)} of $${total.toFixed(2)} used (basic $${basicUsed}/$${basicLimit}, bonus $${bonusUsed}/$${bonusLimit})` ``),
  `limit_window_hours` from start/end when valid, `resets_at` ISO and `renewal`
  (`{ at, cycle: 'monthly', plan: display_desc (never package_name), source: 'provider_api' }`
  via spread after `planWindowBucket` — `planWindowBucket` has no `renewal` arg).
  CN MVP uses `TRAE_COOKIE` cookie exchange ONLY (never CN `TRAE_ACCESS_TOKEN`
  `ide_user_ent_usage` fallback, never `TRAE_GLOBAL_CLUSTER`, host always
  `https://api.trae.cn`): Call 1 `POST /cloudide/api/v3/common/GetUserToken`
  (headers ONLY `Cookie`/`Content-Type`/`Origin: https://www.trae.cn`/`Referer: https://www.trae.cn/`,
  body `'{}'`) → trimmed `Result.Token` kept in memory only; Call 2
  `POST /trae/api/v2/pay/user_current_entitlement_list` adds `Authorization:
  Cloud-IDE-JWT <jwt>` and body `{ require_usage: true, full_data: true }` —
  **`require_usage: true` is mandatory on v2** (without it usage amounts can be
  omitted and look like 0 used). NEVER call `ExchangeToken` (spends/rotates the
  refresh token and signs the IDE out), never persist/log cookie or JWT, never
  cross regions or send Intl tokens to `trae.cn` / CN cookies to `trae.ai`.
  Business `code` via `strictNumber` finite non-zero stops immediately (Call 1:
  `4014` device/token reason, `4008`/`4011` rate/quota reason, all other non-zero
  or missing/blank Token → `'Trae CN session expired — re-paste TRAE_COOKIE'` after
  1 call; Intl/Call 2 also map `1001` to session reason and other codes to numeric
  `code` reason; never echo body `message`). CN `parseTraeCnEntitlements` uses
  aggregate `usage_summary` ONLY when `is_credits_billing === true` with finite
  `total_amount > 0` and `consumed_amount >= 0` (`limit_label` `` `${used} / ${total} credits` ``),
  else falls through to active non-expired pack-sum (`status` undefined or `1`,
  `end_time`/`expire_time` via `timestampMsFrom` > `nowMs`, positive `credits_limit`
  from `base.quota` or `product_extra.subscription_extra.quota`, `'abc'` skipped
  by `strictNumber` never coerced to 0, `limit === 0` skipped, omitted
  `credits_amount` → 0 only when `limit > 0`; root `is_dollar_usage_billing === true`
  labels `USD`). CN credit rows set `reset_unknown: true` with `reset_in_seconds: 0`
  and NO `resets_at` from bonus pack expiries (`row.capacity.resets_at === undefined`)
  → `enrichBucket` gives `waste_risk: 'NONE'` and `routing_priority: 50`
  (`PRIORITY.UNKNOWN_RESET`), never `CRITICAL`. Active non-expired `limit === -1`
  returns `infoBucket` (`info_only: true`, `limit_label: 'Unlimited'`, `notes`
  explaining unlimited, `balance_unit_label` omitted — `INFO` chip, no percent bar).
  `isTraeEnterpriseJwt` pure local base64url payload decode (3 non-empty segments,
  plain object payload and plain object `data`; never throws, false on malformed)
  matches truthy `data.tob_tenant_id` or `data.tenant_id` starting `'tob'` and
  returns `'Trae enterprise seat quota is not exposed by consumer endpoints'` on
  undeclared `trae-entitlements` before Intl fetch (0 HTTP calls) and before CN
  Call 2 (1 call); enterprise endpoints 404 and personal endpoints return a free
  pack. Parsers return `[]` when nothing valid; `scrapeTrae` substitutes ONE lone
  undeclared `trae-entitlements` `unavailableBucket` (`window_label: 'Plan allowance'`)
  on missing credential/empty/any failure so `reconcileCardWindows` never
  synthesizes a duplicate `trae-usage`; never interpolate `err.message`,
  `err.body` or cookie/JWT into reasons/`notes` and never log in `trae.ts`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
```

- [ ] **Step 8: Run all task verification gates and check touched files**

Run every gate from repo root:

```bash
npx tsx --test --test-name-pattern="^trae:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
git status --short
```

Expected:
- Focused run: exit `0`, `ℹ tests 11`, `ℹ pass 11`, `ℹ fail 0`.
- `npm test`: exit `0`, `ℹ tests 170`, `ℹ pass 170`, `ℹ fail 0`.
- `npm run typecheck`: exit `0`, no errors.
- `npm run cards:check`: exit `0`, output contains `cards: 47` (`cards: 47 (6 shown)` in a clean checkout without gitignored user overrides, or `cards: 47 (7 shown)` on this machine's main checkout due to gitignored `data/cards/github-copilot.json` override — do not fail on the parenthetical), contains exact row `  tmpl  trae           Trae                1w  shipped` (`tmpl` because `shown: false`, `1w`, `shipped`), has NO `warn` or `FAIL` line for `trae` (window is `periodic_fixed` + `percent`, so no metered-percent warning), and ends with `cards:check OK`.
- `git status --short` shows ONLY these 7 deliverable paths — 6 unstaged-modified tracked files (` M `) and 1 untracked new file (`?? `), with NO `docs/cards.md` modification (intentionally deferred to controller sweep per Plan Notes), no `package.json`/`README.md`/`data/`/`.env`/`dist-ui/` changes and no other card files modified: ` M .env.example`, ` M AGENTS.md`, ` M config/cards/trae.json`, ` M docs/setup.md`, ` M src/scraper/collect.ts`, ` M test/unit.test.ts`, `?? src/scraper/providers/trae.ts` (git-ignored `.superpowers/` files do not appear in default `git status --short`). If any other non-ignored file was modified or created by a command, clean up ONLY your own accidental artifact (never touch others' files).

- [ ] **Step 9: Pre-commit secret scans, stage 7 explicit paths, and commit**

Run the added-lines-only secret scan on the **6 modified tracked files** (NEVER run bare `grep sk-ant-sid docs/setup.md`, which hits pre-existing Claude example lines — untouched) and the full-file secret scan on the **1 new module**:

```bash
git diff HEAD -U0 -- src/scraper/collect.ts config/cards/trae.json test/unit.test.ts .env.example docs/setup.md AGENTS.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
grep -nE "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/trae.ts; echo "exit=$?"
```

Expected: both commands print `exit=1` (the final `grep` found zero token-pattern matches — clean). Note `git diff ... | grep` exit status without pipefail comes from the last `grep` (`grep -E`), which prints `exit=1` when there are no matches. If either finds a match, fix your added line (never introduce fake secrets matching those prefixes) and re-run both scans until `exit=1`.

Stage ONLY the exact 7 deliverable paths (6 modified + 1 new = 7 files) and commit ONE commit (never `git add .` or bare `git add -A`, do NOT push, do NOT restart the Windows service, do NOT edit `package.json`/`README.md` version or version history, do NOT touch `data/` or `.env`):

```bash
git add src/scraper/providers/trae.ts src/scraper/collect.ts config/cards/trae.json test/unit.test.ts .env.example docs/setup.md AGENTS.md
git commit -m "feat(scraper): add Trae Intl and CN entitlements scraper"
git status --short
git log -1 --stat --oneline
```

Expected: `git status --short` prints nothing (clean working tree); `git log -1 --stat --oneline` shows ONE commit touching exactly these 7 files (`src/scraper/providers/trae.ts`, `src/scraper/collect.ts`, `config/cards/trae.json`, `test/unit.test.ts`, `.env.example`, `docs/setup.md`, `AGENTS.md` — 6 modified tracked files + 1 new module). Record the commit SHA and verification results (RED `ERR_MODULE_NOT_FOUND` summary `tests 1 / pass 0 / fail 1`, focused 11/11, full 170/170, typecheck exit 0, `cards:check` `cards: 47` + exact `trae` row + `cards:check OK`, secret scans `exit=1`) in the task report — AND explicitly include the controller follow-up that `docs/cards.md` was left untouched per runbook §5.1 and now needs the deferred sweep for Trae (currently still lists `Trae (trae)` in the no-scraper coding table, `All 30 cards` / `17` scraper-backed counts — and Perplexity/llama.cpp after WP-08/WP-09). Never include raw tokens, cookies or JWTs in the report.
