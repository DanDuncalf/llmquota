# Kiro Scraper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement and register the Kiro (`kiro`) quota scraper for paid-plan monthly credits (plan-only usage with overage subtracted) and optional postpaid overage spend via `KIRO_API_KEY` (`ksk_…`), with full unit coverage and truthful card/env/docs updates.

**Architecture:** One pure-producer provider module `src/scraper/providers/kiro.ts` exposing a pure mapper `parseKiroUsageLimits(payload, nowMs)` and a thin async transport wrapper `scrapeKiro(deps?)` over `httpJsonMeta` (or injected `fetchJson`) that POSTs `AmazonCodeWhispererService.GetUsageLimits` to `https://q.us-east-1.amazonaws.com/` and returns parser output as-is on 2xx or a lone undeclared `kiro-usage` `unavailableBucket` on failure (never throws). Registered under key `'kiro'` in `SCRAPERS` (`src/scraper/collect.ts`) with two declared windows on `config/cards/kiro.json` (`kiro-monthly` `"optional": false`, `kiro-overage` `"optional": true`; card still `shown: false`). Enrichment and account gating stay downstream in `finalizeBuckets()`; all tests append to `test/unit.test.ts` using a `kiroMod` namespace import, `kiro*`-prefixed helpers, in-memory fixtures and injected transport with zero external network calls.

**Tech Stack:** TypeScript (ESM, strict mode), `tsx --test` (`node:test` + `node:assert/strict`), Zod v3 card/state schemas, shared helpers from `src/scraper/providers/base.ts`, shared headroom helpers from `src/lib/availability.ts`.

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

**WP-03 Kiro-specific global constraints (binding on Task 9):**

- **Single pinned host, URL, and method:** `POST https://q.us-east-1.amazonaws.com/` (exact trailing slash; constant `KIRO_USAGE_URL`). Never use `codewhisperer.us-east-1.amazonaws.com` in MVP and never use Frankfurt `q.eu-central-1.amazonaws.com` (unverified for API keys, spec §5 line 864). Never send `KIRO_API_KEY` to any other host or in the URL/query string. Only non-billable metadata read — never any inference/chat/write RPC (`Set*`, `Create*`, `Revoke*`, `ExchangeToken`, chat/ask/SSE).
- **Exact request init and timeout:** `init` is `{ method: 'POST', redirect: 'manual', headers: { 'Content-Type': 'application/x-amz-json-1.0', 'X-Amz-Target': 'AmazonCodeWhispererService.GetUsageLimits', tokentype: 'API_KEY', Authorization: 'Bearer ' + apiKey }, body: '{"origin":"AI_EDITOR","resourceType":"AGENTIC_REQUEST"}' }` (headers object literal exact key casing above; `tokentype` is lowercase and its value is uppercase `API_KEY`). Body JSON parsed has keys `origin: 'AI_EDITOR'` and `resourceType: 'AGENTIC_REQUEST'` ONLY — NEVER include `profileArn`. 3rd argument to `fetchJson`/`httpJsonMeta` is `HTTP_TIMEOUT_MS`. Use `httpJsonMeta` (never `httpJson`, which auto-retries 5xx). Never sleep or retry on 401/403/429 — call count on HTTP failure is exactly 1. `redirect: 'manual'` refuses cross-origin 3xx credential forwarding.
- **Single-account API-key MVP scope only:** read ONLY `deps.env ?? process.env` variable `KIRO_API_KEY` (trimmed). Do NOT call `keyedAccounts` and do NOT read `KIRO_API_KEY_2` (single declared `kiro-monthly` id must never collide across accounts). Do NOT read `%APPDATA%\kiro-cli\data.sqlite3`, `$KIRO_DATA_DIR/data.sqlite3`, `~/.aws/sso/cache/kiro-auth-token.json`, any other OAuth token cache, or browser cookie stores; do NOT spawn `kiro-cli`; NEVER refresh or write back Kiro OAuth refresh tokens (Global Constraints 11, 13). OAuth/SQLite fallback is deferred to a separately approved future plan. Omit `account` on all rows (`account === undefined`), stamp `provider: 'kiro'`.
- **Pure parser determinism and units:** `parseKiroUsageLimits(payload: unknown, nowMs: number): RawBucket[]` never calls `Date.now()` or `resetSecondsFrom` and never throws. Compute `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))` and `resets_at = new Date(endMs).toISOString()` from explicit `nowMs`, with `last_updated: new Date(nowMs).toISOString()` on `planWindowBucket`/`meteredBucket` rows (`unavailableBucket` stamps its own `last_updated` inside `base.ts`). `nextDateReset` is Unix **seconds** (may be number or numeric string such as `"1.7882208E9"`), validated in `1e9..4.1e9` before `sec * 1000` — never pass through `timestampMsFrom`'s ms branch and never multiply seconds by 1000 twice. `used_pct` is 0–100 percent units via `roundPct` (never `0–1` fraction, never > 100). `overageCharges` is USD dollars (`roundMoney` default 4 decimals) mapped to `spend_usd` — never `balance_usd` and never `balance_credits`.
- **Window and placeholder model_ids:** declared ids are ONLY `kiro-monthly` and `kiro-overage`. Total/provider failure AND pure-parser structural failure both return exactly ONE `unavailableBucket` with undeclared `model_id: 'kiro-usage'`, `tier_type: 'periodic_fixed'`, `window_label: 'Usage'`, `display_name: 'Kiro'`, `unavailable: true` (never a declared window id on a provider-level/schema placeholder, and never an `info_only` row — `kiro-overage` is a normal metered currency row per WP-03).
- **Overage is postpaid, never backup:** `kiro-overage` carries `spend_usd` only; leave `backup_enabled` unset (`undefined`, key omitted by `meteredBucket`), never set `balance_usd`, and never set a monthly reset on it. `usableBackup()` must be false on it. `parseKiroUsageLimits` and `scrapeKiro` never call `enrichBucket()`, `gateBlockedPlanWindows()`, or `finalizeBuckets()` inside `kiro.ts`.
- **Secret hygiene in `kiro.ts`:** NEVER interpolate `err.message`, `err.body`, `err.url`, `String(err)`, `JSON.stringify(payload)`, or caught stack text into `unavailable_reason` or `notes`, and NEVER `console.log`/`console.error` in `kiro.ts`. Build `HttpError` reasons from fixed templates using only `err.status` and finite numeric `err.retryAfterSeconds`; non-`HttpError` errors always get the fixed reason `'Kiro quota request failed or timed out'`. `JSON.stringify(result)` must never contain `KIRO_API_KEY` (`ksk_test_fake` or `fake-kiro-secret-999` in tests).
- **Card and docs invariants:** `config/cards/kiro.json` keeps `"id": "kiro"`, `"label": "Kiro"`, `"company": "AWS"`, `"website": "https://aws.amazon.com"`, `"palette": "indigo"`, `"order": 170`, `"aliases": ["kiro", "aws kiro"]`, `"usage": {}`, and `"shown": false`. `url` is pinned to `"https://app.kiro.dev"`. All 17 runbook Global Constraints apply (including `package.json`/`README.md` version freeze and no `docs/cards.md` edit). All 7 files ship in ONE commit.

## Plan Notes and Reconciliations

- **Task numbers and brief extraction:** all of WP-03 ships cohesively in **one self-contained `Task 9`** (`### Task 9:`). **`Task 10` is `UNUSED`** — OAuth file fallback is deliberately out of MVP scope, so no second task heading exists for it. All `##` top-level sections (`Global Constraints`, `Plan Notes and Reconciliations`, `File Structure`) sit BEFORE `### Task 9:` and nothing non-task follows `Task 9` in this file, so `task-brief PLAN 9` extracts from `### Task 9:` to EOF cleanly.
- **`reconcileCardWindows` + non-optional `kiro-monthly` verified against `src/scraper/cards.ts:75-94`:**
  - `explainedByPlaceholder` is `delivered.some((b) => b.unavailable && !declared.has(b.model_id))` (line 81–83). When true it executes `return delivered;` (line 84) BEFORE computing `missing = card.windows.filter((w) => !w.optional && !seen.has(w.id))` (line 89). Therefore a lone `kiro-usage` unavailable placeholder (`'kiro-usage'` is NOT in declared `['kiro-monthly', 'kiro-overage']`) is returned by **the exact same array reference unchanged**, and non-optional `kiro-monthly` is **NOT** synthesized on top — matching WP-03 line 429's promise and Global Constraint 6. Tests assert both reference identity (`assert.equal(reconciled, rows)`) and length 1.
  - When delivery is `[]` (not produced by our parser/scraper, but exercised to pin the contract), `reconcileCardWindows` synthesizes 1 `kiro-monthly` unavailable row (`!w.optional` is true for `"optional": false`) and skips `kiro-overage` (`optional: true`). When valid `kiro-monthly` is delivered without `kiro-overage` (`overageCharges` absent), `reconcileCardWindows` returns the 1 delivered row unchanged.
- **`meteredBucket` support for `spend_usd` verified (`src/scraper/providers/base.ts:375-412`):** `meteredBucket` DOES accept optional `spend_usd?: number` and sets it on `capacity` (`...(args.spend_usd !== undefined ? { spend_usd: args.spend_usd } : {})`), sets `tier_type: 'metered'`, `window_label: args.window_label`, `capacity.used_pct: 0`, `capacity.reset_in_seconds: 0`, passes `limit_label`/`notes`/`last_updated` through when defined, and sets `backup_enabled` ONLY when `args.backup_enabled !== undefined`. Omitting `backup_enabled` leaves the key absent (`'backup_enabled' in capacity === false` and `=== undefined`). `meteredBucket` never writes `resets_at` or `balance_usd` when those args are omitted. Card-window `kind: 'metered'` and `display: 'currency'` live on `config/cards/kiro.json` windows (`CardWindowSchema`), NOT on buckets — buckets carry `tier_type: 'metered'`.
- **`planWindowBucket` verified (`base.ts:419-455`):**
  - Its args type does **NOT** include `renewal`. Attach `renewal` on the typed `RawBucket` result via spread: `const monthly: RawBucket = { ...planWindowBucket(bucketArgs), renewal }` (same spread idiom used by `cursor.ts`/`windsurf.ts`, which replace an element with `{ ...rows[i], renewal }`).
  - `planWindowBucket` does **NOT** clamp `used_pct` (`base.ts:443` assigns `args.used_pct` verbatim). The ledger matrix 7 reminder that "`planWindowBucket`/`roundPct` clamps to 100" is only true of **`roundPct`** (`base.ts:31-33`: `Math.round(clamp(n, 0, 100) * 10) / 10` — clamps input to `[0, 100]` and rounds to 0.1). Passing `roundPct((planUsed / planLimit) * 100)` guarantees `used_pct` in `0..100` (`120` → `100`, `136` → never produced because `planUsed` excludes overage). Zod `BucketSchema` enforces `used_pct: z.number().min(0).max(100)` (`src/types/state-schema.ts:43`); tests also run `StateSchema.safeParse` on `finalizeBuckets` output.
  - `hours` / `limit_window_hours`: `CardWindowSchema.hours` is `.optional()` (`src/cards/spec.ts:62`). `kiro-monthly` card window omits `hours` and bucket omits `limit_window_hours` (same as `cursor-models-monthly` and `windsurf-monthly-credits`), because Kiro monthly credit reset follows the billing cycle (28–31 days), not a fixed 730h duration. Labeling stays duration/month-based via `window_label: 'Monthly credits'` and declared `kind: 'monthly'`: `classifyWindow` (`src/lib/windows.ts:85-91`) returns declared `kind` before inspecting hours/label regexes. Never label by array position.
- **CREDIT count rule (spec §5 line 893 vs non-CREDIT siblings):** filter `usageBreakdownList` (must be an array on a plain-object root) to records with `resourceType === 'CREDIT'` and require **count `=== 1`**. Zero CREDIT entries (`usageBreakdownList: []` or FLOW-only) or ≥2 CREDIT entries → lone `kiro-usage` placeholder with reason `'Kiro usage response schema mismatch'`. Non-CREDIT sibling entries (e.g. `resourceType: 'FLOW'`) MAY coexist with the single CREDIT entry — they are ignored, never parsed as quota rows and never cause rejection. This is tested explicitly (`[CREDIT, FLOW]` succeeds; `[]`, FLOW-only, `[CREDIT, CREDIT]` fail).
- **Precision fallback via `strictNumber` (pinned exact helper):** `precisionOrInt(prec, int)` is literally `strictNumber(prec) ?? strictNumber(int)`. `strictNumber` (`base.ts:184-189`) accepts finite numbers and non-blank numeric strings (returning finite `Number`) and returns `undefined` for `undefined`/`null`/`''`/garbage/`NaN`/`Infinity`. Because fallback uses `??` (nullish coalescing), a real precision `0` is preserved and fallback to integer happens whenever the precision field is absent, `null`, `NaN`, or non-numeric string (tested: `usageLimitWithPrecision: null` and `currentUsageWithPrecision: 'garbage'` both fall back to integer fields). Pinned math:
  - `totalUsed = precisionOrInt(b.currentUsageWithPrecision, b.currentUsage)` — must be defined.
  - `overageUsed = precisionOrInt(b.currentOveragesWithPrecision, b.currentOverages) ?? 0` — default `0` only when BOTH overage fields absent/unparseable; must be `>= 0`.
  - `planLimit = precisionOrInt(b.usageLimitWithPrecision, b.usageLimit)` — must be defined and `> 0` (never inferred from official allowance tables).
  - `planUsed = totalUsed - overageUsed` — must be finite and `>= 0`.
  - Any violation → lone `kiro-usage` placeholder with exact reason `'Kiro monthly credit usage/limit invalid'`. Official allowances (Free 50 / Pro 1,000 / Pro+ 2,000 / Pro Max 5,000 / Power 10,000, spec lines 909–911) are NEVER used to synthesize or validate `planLimit`.
- **`bonuses` handling — WP-03 matrix 7 option pinned and spec caveat reconciled:**
  - Spec §5 lines 900–905 say reject `planUsed > planLimit` to UNAVAILABLE unless `bonuses` is non-empty, and add the caution "clamp reported bar to 100 with `limit_label` noting bonus usage only after verifying on a live bonus fixture; otherwise return unavailable". WP-03 matrix 7 (runbook line 438, binding contract for this sub-plan) explicitly offers the choice "(either `notes` summarizes bonus while `used_pct` computed per verified formula, or consistent clamp+label — never produce `used_pct > 100`)".
  - **Pinned choice (consistent clamp+label, option A):**
    - When `planUsed > planLimit` AND `bonuses` is a non-empty array: emit `kiro-monthly` with `used_pct = roundPct((planUsed / planLimit) * 100)` (which is `100`, never > 100), `limit_label` = `` `${planUsed} / ${planLimit} credits · ${planLabel} (includes bonus credits)` ``, and `notes` summarizing every bonus pack. When `bonuses` is non-empty and `planUsed <= planLimit`: normal `used_pct` and normal `limit_label` (no bonus suffix), with the bonus summary still appended to `notes`.
    - When `planUsed > planLimit` AND `bonuses` is empty or not an array: return lone `kiro-usage` placeholder with exact reason `'Kiro plan usage exceeds monthly limit without bonus credits'` (never emit `used_pct > 100` or an unverified fabricated split).
    - Bonus summary `notes` format (deterministic, tested with exact string equality):
      `` `${planLabel} monthly credits (plan-only excludes overage); Bonus packs (independent expiry, not monthly reset): ${parts.join('; ')}` ``
      where each bonus part is `` `${name}: ${used ?? 'unknown'} / ${limit ?? 'unknown'} credits, expires ${expIsoOrUnknown}` `` (`name` = trimmed non-blank `displayName` else `'Bonus pack'`; `used` = `precisionOrInt(b.currentUsageWithPrecision, b.currentUsage)`; `limit` = `precisionOrInt(b.usageLimitWithPrecision, b.usageLimit)`; `expSec = strictNumber(b.expiresAt)` formatted with `new Date(expSec * 1000).toISOString()` only when `1e9 <= expSec <= 4.1e9`, else `'unknown'`). Without bonuses `notes` is `` `${planLabel} monthly credits (plan-only excludes overage)` ``.
    - Bonus `expiresAt` is NEVER used as `resets_at` or `renewal.at` and NEVER affects `reset_in_seconds` (Global Constraint 9; tested by asserting `resets_at === '2026-09-01T00:00:00.000Z'` while bonus expiry is `'2027-09-01T05:20:00.000Z'`). Live bonus clamp behavior remains a post-review controller live-checkpoint observation item (never a unit-test network call).
- **`nextDateReset` handling and missing-reset pin (explicit seconds check instead of `timestampMsFrom`):**
  - Raw value is `b.nextDateReset ?? root.nextDateReset` (breakdown-level first, root fallback when breakdown key is absent/`null`/`undefined`), parsed via `strictNumber` (so `"1.7882208E9"` → `1788220800`), validated `sec >= 1e9 && sec <= 4.1e9` (inclusive bounds per spec `1e9..4.1e9`), `endMs = sec * 1000`.
  - **Why not `timestampMsFrom`:** ledger common parser rule mentions `timestampMsFrom`, and ledger WP-03 Depends line 415 explicitly allows "`timestampMsFrom` **or explicit seconds check**". `timestampMsFrom` (`base.ts:199`) also accepts epoch **ms** in `1e12..1e13` — so a buggy payload `nextDateReset: 1788220800000` (ms mistakenly sent as seconds) would be accepted by `timestampMsFrom` as `1788220800000` ms, silently treating ms as valid. Explicit seconds range check `[1e9, 4.1e9]` rejects `1788220800000` and is pinned/tested (matrix 3). `nowMs` from explicit arg drives `reset_in_seconds = Math.max(0, Math.round((endMs - nowMs) / 1000))`, never wall-clock `Date.now()`.
  - **Missing/invalid `nextDateReset` pin:** return lone `kiro-usage` `unavailableBucket` placeholder with exact reason `'Kiro monthly reset timestamp missing or invalid'` (NOT partial `reset_unknown: true` delivery). Rationale: spec §5 lines 912–914 treats `nextDateReset` as the verified reset source for `kiro-monthly`, Global Constraint 2 requires unparseable/missing fields to fail to `unavailableBucket` rather than show a bar, and lone `kiro-usage` cleanly suppresses duplicate non-optional `kiro-monthly` synthesis. `reset_unknown` and bonus `expiresAt` are never used to fabricate a reset.
- **`subscriptionTitle` path and `renewal` shape:**
  - Title read from `asRecord(root.subscriptionInfo)?.subscriptionTitle ?? root.subscriptionTitle` — nested `subscriptionInfo.subscriptionTitle` first (matches spec §5 verified fixture line 879), root `subscriptionTitle` fallback (matches WP-03 matrix 1 shorthand). Accept only a trimmed non-blank string (`title` = trimmed string or `undefined`).
  - `planLabel` = `title ?? 'Kiro'`; normal `limit_label` = `` `${planUsed} / ${planLimit} credits · ${planLabel}` `` (`'10000 / 10000 credits · KIRO POWER'` on matrix 1, includes `KIRO POWER`).
  - `renewal` attached ONLY on `kiro-monthly` (never on `kiro-overage`): `{ at: resetsAt, cycle: 'monthly', ...(title ? { plan: title } : {}), source: 'provider_api' }` — matches `QuotaRenewal` (`src/types/quota.ts:60-73`, `cycle` is free string `'monthly'`, `source` union includes `'provider_api'`) and `RenewalSchema` (`state-schema.ts:26-33`). Never hardcode day 1; `renewal.at === resets_at` from `nextDateReset` per spec lines 915–917.
- **`kiro-overage` emission condition and fields (pinned):**
  - Emit `kiro-overage` iff `overageCharges = strictNumber(b.overageCharges)` is `!== undefined && overageCharges >= 0`. Finite `0` IS emitted when reported (`spend_usd: 0` — explicit provider-reported zero spend, not a fabricated plan row); absent, negative, or non-numeric `overageCharges` omits the row (it is `optional: true`, and `reconcileCardWindows` skips it). This is the WP-03 declared optional metered spend row rule (`config/cards/kiro.json` sets `optional: true`, spec §5 line 924 defines its `overageCharges` emission condition — same category as WP-01's optional prepaid `cursor-credits` row omitted when absent/zero), NOT omission of an expected plan-cap window on parse error: non-optional `kiro-monthly` is never silently omitted on any parse failure (parser returns `kiro-usage` placeholder or the row).
  - Fields via `meteredBucket`: `provider: 'kiro'`, `model_id: 'kiro-overage'`, `display_name: 'Kiro · Overage'`, `window_label: 'Overage'`, `spend_usd: roundMoney(overageCharges)` (`roundMoney` default `digits = 4` at `base.ts:214` → `roundMoney(144.139711109352)` = **`144.1397`**), `limit_label` and `last_updated: new Date(nowMs).toISOString()`, `notes`. No `backup_enabled`, `balance_usd`, `balance_credits`, or `resets_at` passed.
  - `limit_label` parts: `Cap ${cap} credits` when `cap = precisionOrInt(b.overageCapWithPrecision, b.overageCap)` is finite `>= 0`, and `$${rate}/credit` when `rate = strictNumber(b.overageRate)` is finite `>= 0`, joined with `' · '` (matrix 1 → `'Cap 10000 credits · $0.04/credit'`; both missing → `undefined`, key omitted by `meteredBucket`).
  - `notes` status source: `asRecord(root.overageConfiguration)?.overageStatus` (root-level per spec fixture line 878), trimmed non-blank string else `'UNKNOWN'`. Exact template: `` `Overage billing status: ${status} (postpaid spend, not prepaid backup)` `` (matrix 1 → `'Overage billing status: ENABLED (postpaid spend, not prepaid backup)'`).
  - Routing/backup behavior on shared pipeline (verified): after `finalizeBuckets`, `usableBackup(overage)` is `false` (`src/lib/availability.ts:24-30` requires `backup_enabled === true` and positive `balance_usd`/`balance_credits`), and `accountHasHeadroom(card, finalized)` only counts `isPlanRow` rows so it ignores metered `kiro-overage` — at `kiro-monthly` 100% used, `accountHasHeadroom` is `false`, `kiro-monthly` is gated to `routing_priority === 999`, and `nextPickEligible(specFor, finalized)(monthly)` is `false` (cooldown without fake prepaid backup, exactly spec §0.5 lines 195–199). Note `nextPickEligible` on a metered row returns `!b.unavailable` by shared design (`src/lib/availability.ts:149`, paid-fallback ordering at priority 99) — tests assert `usableBackup === false` and `backup_enabled === undefined`, NOT `nextPickEligible === false` on the metered row.
- **Wrapper returns parser result as-is on 2xx (exact pin per WP-03 `Interfaces`):**
  - `scrapeKiro` returns `parseKiroUsageLimits(res.data, nowMs())` directly — it does NOT wrap or replace parser `[kiro-usage]` schema placeholders with another reason, does NOT append extra rows, and returns 2-element rows `[kiro-monthly, kiro-overage]` or 1-element `[kiro-monthly]` unchanged. Only transport/env errors (no key, non-2xx `HttpError`, timeout/network/JSON parse `Error`) are converted by the wrapper's `catch`/early return into `kiroUsageUnavailable(...)` — still undeclared `kiro-usage` placeholders, so `reconcileCardWindows` leaves them unchanged.
  - Pure parser failures carry exact reasons by branch: structural/`usageBreakdownList`/CREDIT count → `'Kiro usage response schema mismatch'`; invalid limits → `'Kiro monthly credit usage/limit invalid'`; missing/invalid reset → `'Kiro monthly reset timestamp missing or invalid'`; over-limit without bonuses → `'Kiro plan usage exceeds monthly limit without bonus credits'`.
  - Wrapper HTTP/env failure exact reasons: missing/blank `KIRO_API_KEY` → `'set KIRO_API_KEY from app.kiro.dev API Keys'` (spec line 929 verbatim, ZERO fetch calls); `HttpError` 401 or 403 → `'Kiro key rejected (HTTP 401/403)'` (spec line 930 string pinned for both statuses); `HttpError` 429 → `` `Kiro quota rate limited (HTTP 429) — retry after ${err.retryAfterSeconds}s` `` when `retryAfterSeconds` is finite number, else `'Kiro quota rate limited (HTTP 429)'`; `HttpError` 3xx (300–399) → `` `Kiro quota returned an unexpected redirect (HTTP ${err.status}) — refused to follow` ``; other `HttpError` → `` `Kiro quota request failed (HTTP ${err.status})` ``; non-`HttpError` (timeout/network/invalid JSON) → `'Kiro quota request failed or timed out'`. `err instanceof HttpError` is reliable because tests and `httpJsonMeta` share `base.ts`'s single `HttpError` class (`base.ts:87-97`); never construct `HttpError` from `err.message` or touch `err.body` (`base.ts:94` message is only `HTTP <status> from <url>` and `body` holds upstream text that could reflect secrets).
- **Wrapper signature and `ProviderScraper` assignability:** export `interface KiroScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number }` and `export async function scrapeKiro(deps?: KiroScraperDeps): Promise<RawBucket[]>`. Because `deps` is optional, `scrapeKiro` is assignable to `ProviderScraper = () => Promise<RawBucket[]>` (`base.ts:18`) with no cast, and callable as `scrapeKiro()` — exact compatibility with WP-03's `scrapeKiro(): Promise<RawBucket[]>` contract (same convention as `scrapeCursor`/`scrapeWindsurf`). Register in `SCRAPERS` as `'kiro': scrapeKiro`. `nowMs` is injected via `deps.nowMs ?? (() => Date.now())` and called once on 2xx response for the parser; missing-key path never needs it.
- **Card `url` and metadata pins (`config/cards/kiro.json`):**
  - `url` pinned to `"https://app.kiro.dev"` (no trailing slash, exact spec §5 line 931 option and prompt pin). Rationale: `app.kiro.dev` is the Kiro account console where API Keys are created (`https://app.kiro.dev` → API Keys per spec line 827), matching AGENTS two-URL rule (`url` = console for header chip; `website` = company site `https://aws.amazon.com` for footer). Existing `https://kiro.dev/` is product/docs marketing. Stage A makes zero network calls, so no unverified deeper path (e.g. a guessed `/settings/keys` route) is pinned; bare console origin is explicitly allowed by spec line 931. Controller can visually confirm the API Keys page link at the post-review live checkpoint.
  - `notes` replaced with `"Paid-plan monthly credits and postpaid overage spend from Kiro GetUsageLimits via KIRO_API_KEY (ksk_…); overage spend is not prepaid backup capacity."` — removes stale `"quota shown in the app only"`, well under `CardSpecObjectSchema.notes` max 500. `id`, `label`, `company`, `website`, `palette`, `order`, `aliases`, `shown: false`, `usage: {}` all unchanged.
  - `"optional": false` is explicitly accepted by `CardWindowSchema.optional` (`z.boolean().optional()`, `src/cards/spec.ts:69`) and parses to boolean `false`. Note `toFileJson` (`src/cards/spec.ts:205`) only writes `optional` when truthy (`if (w.optional) row.optional = true`) — our task overwrites `config/cards/kiro.json` directly on disk so `"optional": false` is present verbatim (and even if a future Cards-UI save normalized it away, omitted `optional` is also falsy in `reconcileCardWindows`).
  - Verified `data/cards/` contains ONLY `github-copilot.json` and `openrouter.json` — there is no `kiro.json` user override, and tests still load `config/cards/kiro.json` directly via `kiroFs.readFileSync` + `CardSpecSchema.parse` (never `findCard`/`registry.ts`, avoiding `data/cards` shadowing and `registry.ts` loading `.env`).
- **Shared `test/unit.test.ts` bindings at HEAD `4f929e3` (file has 3436 lines, zero case-insensitive `kiro` matches, zero `StateSchema` matches):**
  - **Already bound — REUSE, never re-import or redeclare:** `PRIORITY` (line 16, unused by our block), `enrichBucket` (line 19), `usableBackup` (line 29), `accountHasHeadroom` (line 31), `gateBlockedPlanWindows` (line 32), `nextPickEligible` (line 33), `test` (line 12), `assert` (line 13), type `Provider` (line 74), `scraperBase` (`import * as scraperBase from '../src/scraper/providers/base.js'`, line 1334 — use `scraperBase.HttpError`, `scraperBase.HTTP_TIMEOUT_MS`, `scraperBase.roundMoney`, and type `typeof scraperBase.httpJsonMeta`), `CardSpecSchema` (line 1651), `reconcileCardWindows` (line 1652), `finalizeBuckets` and `SCRAPERS` (line 1653), type `LoadedCard` (line 1654 — `CardSpec` plus `source`/`source_path`, satisfied by `{ ...CardSpecSchema.parse(raw), source: 'shipped', source_path: 'config/cards/kiro.json' }` as in Windsurf/Cursor tests). Existing fs namespace aliases are `cursorFs` (line 1649) and `windsurfFs` (line 2850); our block adds its own fresh namespace alias `import * as kiroFs from 'node:fs';` (distinct identifier from both — no duplicate binding, keeps `kiro*` prefix convention).
  - **New top-level bindings added by Step 1 (all verified ABSENT from `test/unit.test.ts`):** `import * as kiroMod from '../src/scraper/providers/kiro.js';`, `import * as kiroFs from 'node:fs';`, `import { StateSchema } from '../src/types/state-schema.js';` (named export verified at `src/types/state-schema.ts:149`), plus helpers `KiroCallRecord`, `kiroNowMs`, `kiroBasePayload`, `kiroBreakdownOf`, `kiroTestCard`, `kiroMakeFetch`, `kiroSpecFor`, `kiroAssertPlaceholder`.
  - `tsconfig.json` `include` is `["src", "src/**/*.json"]`, so `npm run typecheck` (`tsc --noEmit`) typechecks `kiro.ts` and `collect.ts`; `tsx --test test/unit.test.ts` executes our appended test code. Test code uses strict-safe narrowing (`assert.ok` on finds, `as Array<Record<string, unknown>>` on fixture helper internals) with no `any` casts.
- **TDD RED/GREEN structure (single complete test block, single complete module Write):** `src/scraper/providers/kiro.ts` is a brand-new file at execution time. Step 1 appends ALL 10 `test('kiro: ...')` tests at once via `kiroMod` namespace import. Step 2 runs focused `--test-name-pattern="^kiro"` and fails at **module load with `ERR_MODULE_NOT_FOUND`** — the valid brand-new-module RED explicitly allowed by ledger §5 Stage A line 169 (state this exact reason in Expected RED; do not expect per-test assertion failures on a file that does not exist). Step 3 writes the **entire** `src/scraper/providers/kiro.ts` in ONE `Write` (no partial scaffolds or stub exports). Step 4 updates `config/cards/kiro.json` and `src/scraper/collect.ts` (also asserted by Step 1 tests, so full GREEN requires Steps 3+4 together). Step 5 runs focused GREEN, Step 6 applies docs, Step 7 runs all four verification gates, Step 8 runs secret scans and commits explicit paths. Tests use injected `fetchJson` or stub `globalThis.fetch` in `try/finally` — zero real network calls, never touch `.env` or `data/`, never read `process.env.KIRO_API_KEY` implicitly in tests (every `scrapeKiro` test passes explicit `deps.env`).
- **Secret-scan lines for pre-existing `sk-ant-sid` examples (current branch verified):** `docs/setup.md` currently contains `sk-ant-sid` ONLY on lines **43** (`CLAUDE_SESSION_KEY` example line) and **69** (`sk-ant-sid…` instruction line) — pre-existing documentation examples (Windsurf's older plan cited 42/68 before Task 7 shifted them). NEVER edit or delete those two lines, and NEVER run raw `grep sk-ant-sid docs/setup.md` as a pass/fail gate (it would always match pre-existing text). Run the added-lines-only `git diff HEAD -U0` scan on modified tracked files plus full-file grep on the new `src/scraper/providers/kiro.ts`, both expecting `exit=1`.
- **Files intentionally NOT touched:** `docs/cards.md` (runbook §5.1 assigns table/count updates to WP-04/WP-06 only), `package.json` and `package-lock.json` version (Global Constraint 17), `README.md` (Kiro stays a hidden `shown: false` template so hidden-template wording stays truthful), `docs/scraper-plan.md` (reconciliations recorded here), `src/types/*` (existing `QuotaRenewal`/`spend_usd`/`limit_label`/`reset_unknown` suffice), `src/ui/**` and `dist-ui/` (no UI changes → do NOT run `ui:build`), `data/` (including `data/state.json` and `data/cards/`) and `.env` (never read or edited).
- **Live verification (controller-only after task review is clean; never run by unit tests or plan author):** run ledger §7's direct-call snippet with `WP_MODULE="./src/scraper/providers/kiro.ts"`, `WP_FN="scrapeKiro"`, `WP_SECRET_VARS="KIRO_API_KEY"`. It imports `./src/env.js`, calls `scrapeKiro()` directly (writes zero files, never touches `data/state.json`), and runs its secret-leak guard on `KIRO_API_KEY`. If `KIRO_API_KEY` is absent in controller env (check `Boolean(process.env.KIRO_API_KEY)` without printing), run the child process with `KIRO_API_KEY` unset to verify `'set KIRO_API_KEY from app.kiro.dev API Keys'` and record `NO CREDENTIAL — unavailable path verified`. Never flip `shown` to `true` during live verification.

## File Structure

- Create `src/scraper/providers/kiro.ts` — pure `parseKiroUsageLimits`, `KiroScraperDeps`, and `scrapeKiro` wrapper over `httpJsonMeta` with fixed non-secret error reasons and undeclared `kiro-usage` placeholder.
- Modify `src/scraper/collect.ts` — import `scrapeKiro` and add `'kiro': scrapeKiro` to `SCRAPERS`.
- Modify `config/cards/kiro.json` — set `url` to `https://app.kiro.dev`, declare `kiro-monthly` (`optional: false`) and `kiro-overage` (`optional: true`), replace stale app-only `notes`; keep hidden template metadata.
- Modify `test/unit.test.ts` — append `kiroMod`/`kiroFs`/`StateSchema` imports, `kiro*` helpers, and 10 `test('kiro: ...')` tests (all selected by `--test-name-pattern="^kiro"`).
- Modify `.env.example` — blank `KIRO_API_KEY=` with `ksk_…` app.kiro.dev paid-plan-only comments after `DEVIN_ORG_ID=`.
- Modify `docs/setup.md` — `kiro` row in credential table + `### Kiro — API key (paid plans)` subsection after Windsurf.
- Modify `AGENTS.md` — add Kiro provider-quirk bullet between the Windsurf bullet and the Claude 429 bullet.

---

### Task 9: Kiro monthly credits and overage scraper, card windows, registration, and credential docs

**Files:**
- Create: `src/scraper/providers/kiro.ts`
- Modify: `src/scraper/collect.ts` (import line after Windsurf import; `'kiro': scrapeKiro` entry in `SCRAPERS`)
- Modify: `config/cards/kiro.json` (complete file overwrite)
- Test: `test/unit.test.ts` (append complete block at end of file — Step 1)
- Modify: `.env.example` (Kiro section after `DEVIN_ORG_ID=`)
- Modify: `docs/setup.md` (credential table row after `windsurf`; provider subsection after Windsurf subsection)
- Modify: `AGENTS.md` (Provider quirks bullet after Windsurf bullet)

**Interfaces:**
- Consumes (all verified in current repo):
  - From `src/scraper/providers/base.ts`:
    - `httpJsonMeta<T>(url: string, init?: RequestInit, timeoutMs?: number): Promise<HttpJsonResult<T>>` where `HttpJsonResult<T>` is `{ data: T; status: number; headers: Headers }` (`typeof httpJsonMeta` used as `fetchJson` dep type; `res.data` read by wrapper)
    - `class HttpError extends Error { constructor(readonly status: number, readonly url: string, readonly body: string, readonly retryAfterSeconds?: number) }` — read ONLY `.status` and `.retryAfterSeconds`, never `.body` or `.message`
    - `HTTP_TIMEOUT_MS: number` (default `15000`), `strictNumber(raw: unknown): number | undefined`, `roundPct(n: number): number` (clamps 0–100, rounds 0.1), `roundMoney(n: number, digits?: number): number` (default 4 decimals)
    - `planWindowBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; tier_type: TierType; used_pct: number; reset_in_seconds: number; account?: string; resets_at?: string; reset_unknown?: boolean; limit_window_hours?: number; limit_label?: string; last_updated?: string; notes?: string }): RawBucket` (no `renewal` arg — attach via object spread)
    - `meteredBucket(args: { provider: Provider; model_id: string; display_name: string; window_label: string; account?: string; balance_usd?: number; balance_credits?: number; spend_usd?: number; spend_period_label?: string; backup_enabled?: boolean; limit_label?: string; last_updated?: string; notes?: string }): RawBucket`
    - `unavailableBucket(args: { model_id: string; provider: Provider; display_name: string; window_label?: string; tier_type: TierType; reason: string; limit_label?: string; account?: string }): RawBucket`
    - Types `RawBucket`, `ProviderScraper = () => Promise<RawBucket[]>`
  - From `src/types/quota.ts`: `QuotaRenewal` shape `{ at: string; cycle?: string; auto_renew?: boolean; plan?: string; source?: 'provider_api' | 'derived'; note?: string }` (structurally satisfied by literal attached to `RawBucket` — no type import needed in `kiro.ts`).
  - Test-only already-bound helpers/types: `CardSpecSchema`, `reconcileCardWindows(card: LoadedCard, delivered: RawBucket[]): RawBucket[]`, `finalizeBuckets(raw: RawBucket[], specFor: (provider: Provider) => LoadedCard | undefined): NormalizedQuotaBucket[]`, `SCRAPERS: Record<string, ProviderScraper>`, `LoadedCard`, `scraperBase`, `enrichBucket`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`, `test`, `assert`, type `Provider`.
  - Test-only new import: `StateSchema` from `../src/types/state-schema.js` (`z.ZodObject` parsing `{ schema_version: 1, generated_at, source: 'real', buckets }` to verify `used_pct <= 100` and `spend_usd`/`renewal` schema validity).
- Produces (exact exports of `src/scraper/providers/kiro.ts`):
  - `export function parseKiroUsageLimits(payload: unknown, nowMs: number): RawBucket[]` — pure, deterministic, never throws. Returns `[kiro-monthly]` (or `[kiro-monthly, kiro-overage]` when finite `overageCharges >= 0`), or lone `[kiro-usage]` `unavailable: true` placeholder on top-level/`usageBreakdownList`/CREDIT-count schema mismatch, invalid limits, missing/invalid `nextDateReset`, or `planUsed > planLimit` with empty/absent `bonuses`. `kiro-monthly` has `tier_type: 'periodic_fixed'`, `window_label: 'Monthly credits'`, `used_pct` via `roundPct`, `resets_at` ISO, `reset_in_seconds` from `nowMs`, `limit_label` with `subscriptionTitle`, `notes`, and `renewal { at, cycle: 'monthly', plan?, source: 'provider_api' }`.
  - `export interface KiroScraperDeps { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number }`
  - `export async function scrapeKiro(deps?: KiroScraperDeps): Promise<RawBucket[]>` — reads trimmed `deps.env.KIRO_API_KEY` (default `process.env`), POSTs once to `https://q.us-east-1.amazonaws.com/`, returns `parseKiroUsageLimits(res.data, nowMs())` **as-is** on 2xx, returns lone `kiro-usage` `unavailableBucket` with pinned non-secret reasons on all failures, never throws. Assignable to `ProviderScraper` for `'kiro': scrapeKiro` in `SCRAPERS`.
  - Exports NO other runtime functions/classes and NO default export.

- [ ] **Step 1: Write the failing Kiro tests (append complete block to `test/unit.test.ts`)**

Append this exact block at the end of `test/unit.test.ts` (immediately after the final `});` of the Windsurf tests at EOF). Every import and top-level name below is fresh and verified absent from the 3436-line `test/unit.test.ts` at HEAD `4f929e3`. `test`, `assert`, `enrichBucket`, `usableBackup`, `accountHasHeadroom`, `nextPickEligible`, type `Provider`, `scraperBase`, `CardSpecSchema`, `reconcileCardWindows`, `finalizeBuckets`, `SCRAPERS`, and type `LoadedCard` are already bound earlier in the file — **do NOT re-import or redeclare any of them**:

```ts
// -----------------------------------------------------------------------------
// WP-03 Kiro: monthly credits (overage-subtracted), overage spend, API-key POST
// -----------------------------------------------------------------------------
import * as kiroMod from '../src/scraper/providers/kiro.js';
import * as kiroFs from 'node:fs';
import { StateSchema } from '../src/types/state-schema.js';

interface KiroCallRecord {
  url: string;
  init?: RequestInit;
  timeoutMs?: number;
}

function kiroNowMs(): number {
  return 1788220800000 - 3600_000;
}

function kiroBasePayload(): Record<string, unknown> {
  return {
    daysUntilReset: 0,
    nextDateReset: 1788220800,
    overageConfiguration: { overageStatus: 'ENABLED' },
    subscriptionInfo: {
      subscriptionTitle: 'KIRO POWER',
      type: 'Q_DEVELOPER_STANDALONE_POWER',
      overageCapability: 'OVERAGE_CAPABLE',
    },
    usageBreakdownList: [
      {
        resourceType: 'CREDIT',
        displayName: 'Credit',
        unit: 'INVOCATIONS',
        currency: 'USD',
        usageLimit: 10000,
        usageLimitWithPrecision: 10000,
        currentUsage: 13603,
        currentUsageWithPrecision: 13603.49,
        currentOverages: 3603,
        currentOveragesWithPrecision: 3603.49,
        overageCap: 10000,
        overageCapWithPrecision: 10000,
        overageRate: 0.04,
        overageCharges: 144.139711109352,
        nextDateReset: 1788220800,
        bonuses: [],
        overageCredits: [],
      },
    ],
  };
}

function kiroBreakdownOf(payload: Record<string, unknown>): Record<string, unknown> {
  const list = payload.usageBreakdownList as Array<Record<string, unknown>>;
  return list[0];
}

function kiroTestCard(): LoadedCard {
  const raw = JSON.parse(
    kiroFs.readFileSync(new URL('../config/cards/kiro.json', import.meta.url), 'utf8'),
  ) as unknown;
  return {
    ...CardSpecSchema.parse(raw),
    source: 'shipped',
    source_path: 'config/cards/kiro.json',
  };
}

function kiroSpecFor(card: LoadedCard): (provider: Provider) => LoadedCard | undefined {
  return (provider) => (provider === 'kiro' ? card : undefined);
}

function kiroMakeFetch(
  respond: (url: string, init?: RequestInit, timeoutMs?: number) => unknown | Promise<unknown>,
): { fetchJson: typeof scraperBase.httpJsonMeta; calls: KiroCallRecord[] } {
  const calls: KiroCallRecord[] = [];
  const fetchJson = (async (url: string, init?: RequestInit, timeoutMs?: number) => {
    calls.push({ url, init, timeoutMs });
    const data = await respond(url, init, timeoutMs);
    return { data, status: 200, headers: new Headers() };
  }) as typeof scraperBase.httpJsonMeta;
  return { fetchJson, calls };
}

function kiroAssertPlaceholder(
  rows: ReturnType<typeof kiroMod.parseKiroUsageLimits>,
  expectedReason?: string,
): void {
  assert.equal(rows.length, 1);
  assert.equal(rows[0].model_id, 'kiro-usage');
  assert.equal(rows[0].unavailable, true);
  assert.equal(rows[0].provider, 'kiro');
  assert.equal(rows[0].tier_type, 'periodic_fixed');
  assert.equal(rows[0].account, undefined);
  if (expectedReason !== undefined) {
    assert.equal(rows[0].unavailable_reason, expectedReason);
  } else {
    assert.ok((rows[0].unavailable_reason ?? '').length > 0);
  }
  const reconciled = reconcileCardWindows(kiroTestCard(), rows);
  assert.equal(reconciled, rows);
  assert.equal(reconciled.length, 1);
}

test('kiro: matrix 1 overage-subtracted plan math, renewal, overage spend_usd, and finalize pipeline', () => {
  const nowMs = kiroNowMs();
  const rows = kiroMod.parseKiroUsageLimits(kiroBasePayload(), nowMs);
  assert.equal(rows.length, 2);
  const monthly = rows[0];
  const overage = rows[1];

  assert.equal(monthly.model_id, 'kiro-monthly');
  assert.equal(monthly.provider, 'kiro');
  assert.equal(monthly.window_label, 'Monthly credits');
  assert.equal(monthly.tier_type, 'periodic_fixed');
  assert.equal(monthly.account, undefined);
  assert.equal(monthly.unavailable, undefined);
  assert.equal(monthly.capacity.used_pct, 100);
  assert.notEqual(monthly.capacity.used_pct, 136);
  assert.ok(!JSON.stringify(rows).includes('"used_pct":136'));
  assert.equal(monthly.capacity.resets_at, new Date(1788220800000).toISOString());
  assert.equal(monthly.capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(monthly.capacity.reset_in_seconds, 3600);
  assert.equal(monthly.capacity.limit_label, '10000 / 10000 credits · KIRO POWER');
  assert.ok(monthly.capacity.limit_label?.includes('KIRO POWER'));
  assert.ok(monthly.notes?.includes('KIRO POWER'));
  assert.equal(monthly.last_updated, new Date(nowMs).toISOString());
  assert.deepEqual(monthly.renewal, {
    at: '2026-09-01T00:00:00.000Z',
    cycle: 'monthly',
    plan: 'KIRO POWER',
    source: 'provider_api',
  });
  assert.equal(monthly.renewal?.at, monthly.capacity.resets_at);

  assert.equal(overage.model_id, 'kiro-overage');
  assert.equal(overage.provider, 'kiro');
  assert.equal(overage.tier_type, 'metered');
  assert.equal(overage.window_label, 'Overage');
  assert.equal(overage.capacity.spend_usd, 144.1397);
  assert.equal(overage.capacity.spend_usd, scraperBase.roundMoney(144.139711109352));
  assert.equal(overage.capacity.backup_enabled, undefined);
  assert.equal('backup_enabled' in overage.capacity, false);
  assert.equal(overage.capacity.balance_usd, undefined);
  assert.equal('balance_usd' in overage.capacity, false);
  assert.equal('resets_at' in overage.capacity, false);
  assert.equal(overage.renewal, undefined);
  assert.equal(overage.capacity.limit_label, 'Cap 10000 credits · $0.04/credit');
  assert.equal(overage.notes, 'Overage billing status: ENABLED (postpaid spend, not prepaid backup)');

  const card = kiroTestCard();
  const reconciled = reconcileCardWindows(card, rows);
  assert.equal(reconciled.length, 2);
  const finalized = finalizeBuckets(reconciled, kiroSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));

  const enrichedMonthly = finalized.find((b) => b.model_id === 'kiro-monthly');
  const enrichedOverage = finalized.find((b) => b.model_id === 'kiro-overage');
  assert.ok(enrichedMonthly);
  assert.ok(enrichedOverage);
  assert.equal(accountHasHeadroom(card, finalized), false);
  assert.equal(enrichedMonthly.routing_priority, 999);
  assert.equal(nextPickEligible(kiroSpecFor(card), finalized)(enrichedMonthly), false);
  assert.equal(usableBackup(enrichedOverage), false);
  assert.equal(usableBackup(enrichBucket(overage)), false);
});

test('kiro: matrix 2 mid-month 25% usage, integer fallback, and headroom', () => {
  const card = kiroTestCard();

  const p1 = kiroBasePayload();
  const b1 = kiroBreakdownOf(p1);
  b1.currentUsageWithPrecision = 2500;
  b1.currentOveragesWithPrecision = 0;
  const r1 = kiroMod.parseKiroUsageLimits(p1, kiroNowMs());
  assert.equal(r1[0].model_id, 'kiro-monthly');
  assert.equal(r1[0].capacity.used_pct, 25);
  assert.equal(r1[0].capacity.limit_label, '2500 / 10000 credits · KIRO POWER');
  const enriched1 = finalizeBuckets(r1, kiroSpecFor(card));
  assert.equal(accountHasHeadroom(card, enriched1), true);
  const m1 = enriched1.find((b) => b.model_id === 'kiro-monthly');
  assert.ok(m1);
  assert.notEqual(m1.routing_priority, 999);
  assert.equal(nextPickEligible(kiroSpecFor(card), enriched1)(m1), true);

  const p2 = kiroBasePayload();
  const b2 = kiroBreakdownOf(p2);
  delete b2.currentOveragesWithPrecision;
  b2.currentOverages = 0;
  delete b2.usageLimitWithPrecision;
  delete b2.currentUsageWithPrecision;
  b2.usageLimit = 10000;
  b2.currentUsage = 2500;
  assert.equal(kiroMod.parseKiroUsageLimits(p2, kiroNowMs())[0].capacity.used_pct, 25);

  const p3 = kiroBasePayload();
  const b3 = kiroBreakdownOf(p3);
  delete b3.currentOveragesWithPrecision;
  delete b3.currentOverages;
  delete b3.usageLimitWithPrecision;
  delete b3.currentUsageWithPrecision;
  b3.usageLimit = 10000;
  b3.currentUsage = 2500;
  assert.equal(kiroMod.parseKiroUsageLimits(p3, kiroNowMs())[0].capacity.used_pct, 25);

  const p4 = kiroBasePayload();
  const b4 = kiroBreakdownOf(p4);
  b4.usageLimitWithPrecision = null;
  b4.currentUsageWithPrecision = 'garbage';
  b4.currentOveragesWithPrecision = null;
  b4.usageLimit = 10000;
  b4.currentUsage = 2500;
  b4.currentOverages = 0;
  assert.equal(kiroMod.parseKiroUsageLimits(p4, kiroNowMs())[0].capacity.used_pct, 25);

  const p5 = kiroBasePayload();
  const b5 = kiroBreakdownOf(p5);
  delete b5.usageLimitWithPrecision;
  delete b5.currentUsageWithPrecision;
  delete b5.currentOveragesWithPrecision;
  b5.usageLimit = '10000';
  b5.currentUsage = '2500';
  b5.currentOverages = '0';
  assert.equal(kiroMod.parseKiroUsageLimits(p5, kiroNowMs())[0].capacity.used_pct, 25);

  const p6 = kiroBasePayload();
  const b6 = kiroBreakdownOf(p6);
  delete b6.currentOveragesWithPrecision;
  delete b6.currentUsageWithPrecision;
  delete b6.usageLimitWithPrecision;
  b6.usageLimit = 10000;
  b6.currentUsage = 2600;
  b6.currentOverages = 100;
  assert.equal(kiroMod.parseKiroUsageLimits(p6, kiroNowMs())[0].capacity.used_pct, 25);
});

test('kiro: matrix 3 scientific-notation epoch seconds, root fallback, precedence, invalid reset', () => {
  const pA = kiroBasePayload();
  kiroBreakdownOf(pA).nextDateReset = '1.7882208E9';
  const rA = kiroMod.parseKiroUsageLimits(pA, kiroNowMs());
  assert.equal(rA[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(rA[0].capacity.resets_at, new Date(1788220800000).toISOString());
  assert.equal(rA[0].capacity.reset_in_seconds, 3600);
  assert.equal(rA[0].renewal?.at, '2026-09-01T00:00:00.000Z');

  const pB = kiroBasePayload();
  delete kiroBreakdownOf(pB).nextDateReset;
  pB.nextDateReset = '1.7882208E9';
  const rB = kiroMod.parseKiroUsageLimits(pB, kiroNowMs());
  assert.equal(rB[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(rB[0].capacity.reset_in_seconds, 3600);

  const pC = kiroBasePayload();
  pC.nextDateReset = 1788224400;
  kiroBreakdownOf(pC).nextDateReset = 1788220800;
  const rC = kiroMod.parseKiroUsageLimits(pC, kiroNowMs());
  assert.equal(rC[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.equal(rC[0].capacity.reset_in_seconds, 3600);

  const pD = kiroBasePayload();
  delete kiroBreakdownOf(pD).nextDateReset;
  delete pD.nextDateReset;
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pD, kiroNowMs()),
    'Kiro monthly reset timestamp missing or invalid',
  );

  const pE = kiroBasePayload();
  kiroBreakdownOf(pE).nextDateReset = 1788220800000;
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pE, kiroNowMs()),
    'Kiro monthly reset timestamp missing or invalid',
  );

  const pF = kiroBasePayload();
  kiroBreakdownOf(pF).nextDateReset = 999999999;
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pF, kiroNowMs()),
    'Kiro monthly reset timestamp missing or invalid',
  );
});

test('kiro: matrix 4 missing/non-unique CREDIT breakdown and invalid limits return lone kiro-usage', () => {
  const schemaReason = 'Kiro usage response schema mismatch';
  const limitsReason = 'Kiro monthly credit usage/limit invalid';

  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits({ usageBreakdownList: [] }, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(
      { usageBreakdownList: [{ resourceType: 'FLOW', usageLimit: 100, currentUsage: 10, nextDateReset: 1788220800 }] },
      kiroNowMs(),
    ),
    schemaReason,
  );

  const pTwo = kiroBasePayload();
  const baseB = kiroBreakdownOf(pTwo);
  pTwo.usageBreakdownList = [baseB, { ...baseB }];
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pTwo, kiroNowMs()), schemaReason);

  const pNoList = kiroBasePayload();
  delete pNoList.usageBreakdownList;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pNoList, kiroNowMs()), schemaReason);

  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits({ usageBreakdownList: 'bad' }, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(null, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(undefined, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(42, kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits('not-an-object', kiroNowMs()), schemaReason);
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits([], kiroNowMs()), schemaReason);

  const pZero = kiroBasePayload();
  const bZero = kiroBreakdownOf(pZero);
  bZero.usageLimitWithPrecision = 0;
  bZero.usageLimit = 0;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pZero, kiroNowMs()), limitsReason);

  const pNeg = kiroBasePayload();
  const bNeg = kiroBreakdownOf(pNeg);
  bNeg.currentUsageWithPrecision = 100;
  bNeg.currentOveragesWithPrecision = 500;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pNeg, kiroNowMs()), limitsReason);

  const pMissingUsed = kiroBasePayload();
  const bMissingUsed = kiroBreakdownOf(pMissingUsed);
  delete bMissingUsed.currentUsageWithPrecision;
  delete bMissingUsed.currentUsage;
  kiroAssertPlaceholder(kiroMod.parseKiroUsageLimits(pMissingUsed, kiroNowMs()), limitsReason);

  const pCoexist = kiroBasePayload();
  const bCoexist = kiroBreakdownOf(pCoexist);
  pCoexist.usageBreakdownList = [
    bCoexist,
    { resourceType: 'FLOW', usageLimit: 999, currentUsage: 999 },
  ];
  const coexistRows = kiroMod.parseKiroUsageLimits(pCoexist, kiroNowMs());
  assert.equal(coexistRows.length, 2);
  assert.equal(coexistRows[0].model_id, 'kiro-monthly');
  assert.equal(coexistRows[0].capacity.used_pct, 100);
  assert.equal(coexistRows[1].model_id, 'kiro-overage');
});

test('kiro: card spec declares monthly optional false and overage optional true, hidden metadata, SCRAPERS', () => {
  const card = kiroTestCard();
  assert.equal(card.id, 'kiro');
  assert.equal(card.label, 'Kiro');
  assert.equal(card.company, 'AWS');
  assert.equal(card.shown, false);
  assert.equal(card.url, 'https://app.kiro.dev');
  assert.equal(card.website, 'https://aws.amazon.com');
  assert.equal(card.palette, 'indigo');
  assert.equal(card.order, 170);
  assert.deepEqual(card.aliases, ['kiro', 'aws kiro']);
  assert.doesNotMatch(card.notes ?? '', /quota shown in the app only/i);
  assert.match(card.notes ?? '', /KIRO_API_KEY/);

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
      { id: 'kiro-monthly', label: 'Monthly credits', kind: 'monthly', tier: 'periodic_fixed', hours: undefined, optional: false, display: 'percent' },
      { id: 'kiro-overage', label: 'Overage', kind: 'metered', tier: 'metered', hours: undefined, optional: true, display: 'currency' },
    ],
  );

  assert.equal(typeof SCRAPERS['kiro'], 'function');
  assert.equal(SCRAPERS['kiro'], kiroMod.scrapeKiro);

  const pNoOverage = kiroBasePayload();
  delete kiroBreakdownOf(pNoOverage).overageCharges;
  const rowsNoOverage = kiroMod.parseKiroUsageLimits(pNoOverage, kiroNowMs());
  assert.equal(rowsNoOverage.length, 1);
  assert.deepEqual(reconcileCardWindows(card, rowsNoOverage), rowsNoOverage);
  assert.equal(reconcileCardWindows(card, rowsNoOverage).length, 1);

  const synthFromEmpty = reconcileCardWindows(card, []);
  assert.equal(synthFromEmpty.length, 1);
  assert.equal(synthFromEmpty[0].model_id, 'kiro-monthly');
  assert.equal(synthFromEmpty[0].unavailable, true);

  const placeholder = kiroMod.parseKiroUsageLimits({ usageBreakdownList: [] }, kiroNowMs());
  assert.equal(reconcileCardWindows(card, placeholder), placeholder);
});

test('kiro: matrix 5 request contract — URL, POST, headers, body without profileArn, timeout, as-is result', async () => {
  const fakeKey = 'ksk_test_fake';
  const mock = kiroMakeFetch(() => kiroBasePayload());
  const res = await kiroMod.scrapeKiro({
    fetchJson: mock.fetchJson,
    env: { KIRO_API_KEY: ` ${fakeKey} ` },
    nowMs: () => kiroNowMs(),
  });

  assert.equal(mock.calls.length, 1);
  const call = mock.calls[0];
  assert.equal(call.url, 'https://q.us-east-1.amazonaws.com/');
  assert.equal(new URL(call.url).host, 'q.us-east-1.amazonaws.com');
  assert.equal(new URL(call.url).pathname, '/');
  assert.ok(!call.url.includes(fakeKey));
  assert.equal(call.timeoutMs, scraperBase.HTTP_TIMEOUT_MS);
  assert.equal(call.init?.method, 'POST');
  assert.equal(call.init?.redirect, 'manual');
  assert.deepEqual(call.init?.headers, {
    'Content-Type': 'application/x-amz-json-1.0',
    'X-Amz-Target': 'AmazonCodeWhispererService.GetUsageLimits',
    tokentype: 'API_KEY',
    Authorization: 'Bearer ksk_test_fake',
  });
  assert.equal(typeof call.init?.body, 'string');
  const parsedBody = JSON.parse(String(call.init?.body)) as Record<string, unknown>;
  assert.deepEqual(parsedBody, { origin: 'AI_EDITOR', resourceType: 'AGENTIC_REQUEST' });
  assert.equal('profileArn' in parsedBody, false);

  assert.deepEqual(res, kiroMod.parseKiroUsageLimits(kiroBasePayload(), kiroNowMs()));

  const secondKey = 'fake-kiro-secret-999';
  const res2 = await kiroMod.scrapeKiro({
    fetchJson: mock.fetchJson,
    env: { KIRO_API_KEY: fakeKey, KIRO_API_KEY_2: secondKey },
    nowMs: () => kiroNowMs(),
  });
  assert.equal(mock.calls.length, 2);
  assert.ok(!JSON.stringify(mock.calls[1].init?.headers).includes(secondKey));
  assert.ok(!JSON.stringify(res2).includes(fakeKey));
  assert.ok(!JSON.stringify(res2).includes(secondKey));

  const mockBad = kiroMakeFetch(() => ({ usageBreakdownList: [] }));
  const rBad = await kiroMod.scrapeKiro({
    fetchJson: mockBad.fetchJson,
    env: { KIRO_API_KEY: fakeKey },
    nowMs: () => kiroNowMs(),
  });
  kiroAssertPlaceholder(rBad, 'Kiro usage response schema mismatch');
});

test('kiro: matrix 6 missing key zero fetches and 401/403/429/500/timeout secrecy without retries', async () => {
  const missingFetch = kiroMakeFetch(() => {
    throw new Error('transport must not be called');
  });
  const noKey1 = await kiroMod.scrapeKiro({ fetchJson: missingFetch.fetchJson, env: {} });
  kiroAssertPlaceholder(noKey1, 'set KIRO_API_KEY from app.kiro.dev API Keys');
  const noKey2 = await kiroMod.scrapeKiro({ fetchJson: missingFetch.fetchJson, env: { KIRO_API_KEY: '   ' } });
  kiroAssertPlaceholder(noKey2, 'set KIRO_API_KEY from app.kiro.dev API Keys');
  assert.equal(missingFetch.calls.length, 0);

  const fakeKey = 'fake-kiro-secret-999';
  const endpoint = 'https://q.us-east-1.amazonaws.com/';
  const cases: Array<{ label: string; err: unknown; reason: string }> = [
    {
      label: '401',
      err: new scraperBase.HttpError(401, endpoint, `denied body ${fakeKey}`),
      reason: 'Kiro key rejected (HTTP 401/403)',
    },
    {
      label: '403',
      err: new scraperBase.HttpError(403, endpoint, `forbidden body ${fakeKey}`),
      reason: 'Kiro key rejected (HTTP 401/403)',
    },
    {
      label: '429-with-retry-after',
      err: new scraperBase.HttpError(429, endpoint, `slow down ${fakeKey}`, 45),
      reason: 'Kiro quota rate limited (HTTP 429) — retry after 45s',
    },
    {
      label: '429-no-retry-after',
      err: new scraperBase.HttpError(429, endpoint, `slow down ${fakeKey}`),
      reason: 'Kiro quota rate limited (HTTP 429)',
    },
    {
      label: '500',
      err: new scraperBase.HttpError(500, endpoint, `service exploded ${fakeKey}`),
      reason: 'Kiro quota request failed (HTTP 500)',
    },
    {
      label: '302-http-error',
      err: new scraperBase.HttpError(302, endpoint, `redirect ${fakeKey}`),
      reason: 'Kiro quota returned an unexpected redirect (HTTP 302) — refused to follow',
    },
    {
      label: 'network-error',
      err: new Error(`network socket failed carrying bearer ${fakeKey}`),
      reason: 'Kiro quota request failed or timed out',
    },
    {
      label: 'abort-timeout',
      err: Object.assign(new Error(`aborted request ${fakeKey}`), { name: 'AbortError' }),
      reason: 'Kiro quota request failed or timed out',
    },
  ];

  for (const item of cases) {
    const mock = kiroMakeFetch(() => {
      throw item.err;
    });
    const r = await kiroMod.scrapeKiro({
      fetchJson: mock.fetchJson,
      env: { KIRO_API_KEY: fakeKey },
      nowMs: () => kiroNowMs(),
    });
    kiroAssertPlaceholder(r, item.reason);
    assert.equal(mock.calls.length, 1, `${item.label} must not retry`);
    assert.ok(!JSON.stringify(r).includes(fakeKey), `${item.label} leaked fake key`);
    assert.ok(!r[0].notes?.includes(fakeKey));
  }
});

test('kiro: matrix 6 real httpJsonMeta stubbed global fetch enforces manual redirect and single 429 call', async () => {
  const fakeKey = 'fake-kiro-secret-999';
  const env = { KIRO_API_KEY: fakeKey };
  const originalFetch = globalThis.fetch;
  try {
    const urls302: string[] = [];
    const inits302: Array<RequestInit | undefined> = [];
    globalThis.fetch = (async (url: unknown, init?: RequestInit) => {
      urls302.push(String(url));
      inits302.push(init);
      return new Response(`redirect body ${fakeKey}`, {
        status: 302,
        headers: { location: 'https://evil.example.com/steal' },
      });
    }) as typeof fetch;
    const r302 = await kiroMod.scrapeKiro({ env, nowMs: () => kiroNowMs() });
    assert.equal(urls302.length, 1);
    assert.deepEqual(urls302, ['https://q.us-east-1.amazonaws.com/']);
    assert.equal(inits302[0]?.redirect, 'manual');
    assert.ok(inits302[0]?.signal instanceof AbortSignal);
    kiroAssertPlaceholder(r302);
    assert.ok(r302[0].unavailable_reason?.includes('302'));
    assert.match(r302[0].unavailable_reason ?? '', /redirect/);
    assert.ok(!JSON.stringify(r302).includes(fakeKey));

    let calls429 = 0;
    globalThis.fetch = (async (_url: unknown, init?: RequestInit) => {
      calls429 += 1;
      assert.equal(init?.redirect, 'manual');
      return new Response(`slow down ${fakeKey}`, {
        status: 429,
        headers: { 'Retry-After': '30' },
      });
    }) as typeof fetch;
    const r429 = await kiroMod.scrapeKiro({ env, nowMs: () => kiroNowMs() });
    assert.equal(calls429, 1);
    kiroAssertPlaceholder(r429, 'Kiro quota rate limited (HTTP 429) — retry after 30s');
    assert.ok(!JSON.stringify(r429).includes(fakeKey));

    let callsBadJson = 0;
    globalThis.fetch = (async () => {
      callsBadJson += 1;
      return new Response(`not json ${fakeKey}`, {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      });
    }) as typeof fetch;
    const rJson = await kiroMod.scrapeKiro({ env, nowMs: () => kiroNowMs() });
    assert.equal(callsBadJson, 1);
    kiroAssertPlaceholder(rJson, 'Kiro quota request failed or timed out');
    assert.ok(!JSON.stringify(rJson).includes(fakeKey));
    assert.ok(!rJson[0].unavailable_reason?.includes('not json'));
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('kiro: matrix 7 bonuses clamp+label and notes summary, bonus expiry never reset, over-limit rules', () => {
  const nowMs = kiroNowMs();
  const pBonus = kiroBasePayload();
  const bBonus = kiroBreakdownOf(pBonus);
  bBonus.currentUsageWithPrecision = 12000;
  bBonus.currentOveragesWithPrecision = 0;
  bBonus.bonuses = [
    {
      displayName: 'Add-on credits',
      currentUsage: 2000,
      currentUsageWithPrecision: 2000.5,
      usageLimit: 5000,
      usageLimitWithPrecision: 5000,
      expiresAt: 1819776000,
    },
  ];
  const rows = kiroMod.parseKiroUsageLimits(pBonus, nowMs);
  assert.equal(rows[0].model_id, 'kiro-monthly');
  const monthly = rows[0];
  assert.equal(monthly.capacity.used_pct, 100);
  assert.ok(monthly.capacity.used_pct <= 100);
  assert.equal(monthly.capacity.limit_label, '12000 / 10000 credits · KIRO POWER (includes bonus credits)');
  assert.equal(
    monthly.notes,
    'KIRO POWER monthly credits (plan-only excludes overage); Bonus packs (independent expiry, not monthly reset): Add-on credits: 2000.5 / 5000 credits, expires 2027-09-01T05:20:00.000Z',
  );
  assert.equal(monthly.capacity.resets_at, '2026-09-01T00:00:00.000Z');
  assert.notEqual(monthly.capacity.resets_at, '2027-09-01T05:20:00.000Z');
  assert.equal(monthly.renewal?.at, '2026-09-01T00:00:00.000Z');
  assert.equal(monthly.renewal?.cycle, 'monthly');
  assert.equal(monthly.renewal?.plan, 'KIRO POWER');

  const card = kiroTestCard();
  const finalized = finalizeBuckets(rows, kiroSpecFor(card));
  const parsed = StateSchema.safeParse({
    schema_version: 1,
    generated_at: new Date(nowMs).toISOString(),
    source: 'real',
    buckets: finalized,
  });
  assert.equal(parsed.success, true, JSON.stringify(parsed.success ? null : parsed.error.issues));

  const pUnder = kiroBasePayload();
  const bUnder = kiroBreakdownOf(pUnder);
  bUnder.currentUsageWithPrecision = 2500;
  bUnder.currentOveragesWithPrecision = 0;
  bUnder.bonuses = bBonus.bonuses;
  const rUnder = kiroMod.parseKiroUsageLimits(pUnder, nowMs);
  assert.equal(rUnder[0].capacity.used_pct, 25);
  assert.equal(rUnder[0].capacity.limit_label, '2500 / 10000 credits · KIRO POWER');
  assert.ok(rUnder[0].notes?.includes('Add-on credits'));
  assert.equal(rUnder[0].capacity.resets_at, '2026-09-01T00:00:00.000Z');

  bBonus.currentUsageWithPrecision = 12000;
  bBonus.bonuses = [];
  kiroAssertPlaceholder(
    kiroMod.parseKiroUsageLimits(pBonus, nowMs),
    'Kiro plan usage exceeds monthly limit without bonus credits',
  );

  delete bBonus.bonuses;
  const noBonuses = kiroMod.parseKiroUsageLimits(pBonus, nowMs);
  kiroAssertPlaceholder(
    noBonuses,
    'Kiro plan usage exceeds monthly limit without bonus credits',
  );
  assert.ok(!JSON.stringify(noBonuses).includes('"used_pct":120'));
});

test('kiro: overage optional emission conditions and subscriptionTitle paths', () => {
  const nowMs = kiroNowMs();

  const pAbsent = kiroBasePayload();
  delete kiroBreakdownOf(pAbsent).overageCharges;
  assert.equal(kiroMod.parseKiroUsageLimits(pAbsent, nowMs).length, 1);

  const pNeg = kiroBasePayload();
  kiroBreakdownOf(pNeg).overageCharges = -1;
  assert.equal(kiroMod.parseKiroUsageLimits(pNeg, nowMs).length, 1);

  const pBad = kiroBasePayload();
  kiroBreakdownOf(pBad).overageCharges = 'abc';
  assert.equal(kiroMod.parseKiroUsageLimits(pBad, nowMs).length, 1);

  const pZero = kiroBasePayload();
  const bZero = kiroBreakdownOf(pZero);
  bZero.overageCharges = 0;
  delete bZero.overageCapWithPrecision;
  delete bZero.overageCap;
  delete bZero.overageRate;
  pZero.overageConfiguration = { overageStatus: 'DISABLED' };
  const rZero = kiroMod.parseKiroUsageLimits(pZero, nowMs);
  assert.equal(rZero.length, 2);
  assert.equal(rZero[1].model_id, 'kiro-overage');
  assert.equal(rZero[1].capacity.spend_usd, 0);
  assert.equal(rZero[1].capacity.backup_enabled, undefined);
  assert.equal(rZero[1].capacity.limit_label, undefined);
  assert.equal(rZero[1].notes, 'Overage billing status: DISABLED (postpaid spend, not prepaid backup)');
  assert.equal(usableBackup(enrichBucket(rZero[1])), false);

  const pNoStatus = kiroBasePayload();
  delete pNoStatus.overageConfiguration;
  const rNoStatus = kiroMod.parseKiroUsageLimits(pNoStatus, nowMs);
  assert.equal(rNoStatus[1].notes, 'Overage billing status: UNKNOWN (postpaid spend, not prepaid backup)');

  const pBothTitles = kiroBasePayload();
  pBothTitles.subscriptionTitle = 'ROOT TITLE';
  assert.equal(kiroMod.parseKiroUsageLimits(pBothTitles, nowMs)[0].renewal?.plan, 'KIRO POWER');

  const pRootOnly = kiroBasePayload();
  delete (pRootOnly.subscriptionInfo as Record<string, unknown>).subscriptionTitle;
  pRootOnly.subscriptionTitle = 'KIRO PRO';
  const rRoot = kiroMod.parseKiroUsageLimits(pRootOnly, nowMs);
  assert.equal(rRoot[0].renewal?.plan, 'KIRO PRO');
  assert.equal(rRoot[0].capacity.limit_label, '10000 / 10000 credits · KIRO PRO');

  const pBlank = kiroBasePayload();
  (pBlank.subscriptionInfo as Record<string, unknown>).subscriptionTitle = '   ';
  pBlank.subscriptionTitle = '   ';
  const rBlank = kiroMod.parseKiroUsageLimits(pBlank, nowMs);
  assert.equal(rBlank[0].renewal?.plan, undefined);
  assert.equal(rBlank[0].renewal && 'plan' in rBlank[0].renewal, false);
  assert.equal(rBlank[0].renewal?.cycle, 'monthly');
  assert.equal(rBlank[0].renewal?.source, 'provider_api');
  assert.equal(rBlank[0].capacity.limit_label, '10000 / 10000 credits · Kiro');
});
```

- [ ] **Step 2: Run focused tests to verify RED (brand-new module load failure)**

Run from repo root (Git Bash):

```bash
npx tsx --test --test-name-pattern="^kiro" test/unit.test.ts
```

Expected: exit code **non-zero** (`1`), failing at **module load** with `ERR_MODULE_NOT_FOUND` (or `Cannot find module '../src/scraper/providers/kiro.js'` / `src\scraper\providers\kiro.ts` resolution error naming `providers/kiro`). Per ledger §5 Stage A line 169, module-load failure on the brand-new `src/scraper/providers/kiro.ts` is the valid Step 1 RED for a new scraper file — do NOT treat per-test assertion failures as required here, and do NOT commit in this state. Confirm `test/unit.test.ts` has no duplicate-identifier SyntaxError (error must name the missing `kiro` module, never `Identifier '<name>' has already been declared`).

- [ ] **Step 3: Write the complete provider module `src/scraper/providers/kiro.ts`**

Create `src/scraper/providers/kiro.ts` in ONE complete `Write` with this exact full file content (never leave partial exports or unimplemented stubs):

```ts
// =============================================================================
// Kiro — quota scraper (KIRO_API_KEY monthly credits + postpaid overage spend)
// =============================================================================
// Reads AmazonCodeWhispererService.GetUsageLimits on q.us-east-1.amazonaws.com
// with a paid-plan API key (`ksk_…` from https://app.kiro.dev -> API Keys).
// `currentUsage` includes overage credits, so plan-only consumption subtracts
// `currentOverages`. `nextDateReset` is Unix seconds (can serialize in scientific
// notation like "1.7882208E9"), never milliseconds. Bonus pack `expiresAt` is
// independent rollover expiry and never used as a monthly reset. Overage is
// postpaid spend (`spend_usd` only — never `backup_enabled`/`balance_usd`).
// Pure parser never calls Date.now() and never throws. MVP is single-account
// KIRO_API_KEY only: no OAuth/SQLite token caches, no kiro-cli subprocess, and no
// `profileArn` body field. Secrets and error bodies never enter reasons/notes.
// =============================================================================

import {
  HTTP_TIMEOUT_MS,
  HttpError,
  httpJsonMeta,
  meteredBucket,
  planWindowBucket,
  roundMoney,
  roundPct,
  strictNumber,
  unavailableBucket,
} from './base.js';
import type { RawBucket } from './base.js';

const KIRO_USAGE_URL = 'https://q.us-east-1.amazonaws.com/';
const KIRO_REQUEST_BODY = '{"origin":"AI_EDITOR","resourceType":"AGENTIC_REQUEST"}';

export interface KiroScraperDeps {
  fetchJson?: typeof httpJsonMeta;
  env?: NodeJS.ProcessEnv;
  nowMs?: () => number;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function kiroUsageUnavailable(reason: string): RawBucket[] {
  return [
    unavailableBucket({
      model_id: 'kiro-usage',
      provider: 'kiro',
      display_name: 'Kiro',
      window_label: 'Usage',
      tier_type: 'periodic_fixed',
      reason,
    }),
  ];
}

function precisionOrInt(precisionRaw: unknown, intRaw: unknown): number | undefined {
  return strictNumber(precisionRaw) ?? strictNumber(intRaw);
}

function kiroResetEndMs(
  breakdown: Record<string, unknown>,
  root: Record<string, unknown>,
): number | undefined {
  const sec = strictNumber(breakdown.nextDateReset ?? root.nextDateReset);
  if (sec === undefined || sec < 1e9 || sec > 4.1e9) return undefined;
  return sec * 1000;
}

function kiroSubscriptionTitle(root: Record<string, unknown>): string | undefined {
  const raw = asRecord(root.subscriptionInfo)?.subscriptionTitle ?? root.subscriptionTitle;
  if (typeof raw !== 'string') return undefined;
  const trimmed = raw.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}

function kiroBonusSummary(bonuses: unknown): string | undefined {
  if (!Array.isArray(bonuses) || bonuses.length === 0) return undefined;
  const parts = bonuses.map((entry) => {
    const b = asRecord(entry);
    const name =
      b && typeof b.displayName === 'string' && b.displayName.trim()
        ? b.displayName.trim()
        : 'Bonus pack';
    const used = b ? precisionOrInt(b.currentUsageWithPrecision, b.currentUsage) : undefined;
    const limit = b ? precisionOrInt(b.usageLimitWithPrecision, b.usageLimit) : undefined;
    const expSec = b ? strictNumber(b.expiresAt) : undefined;
    const expText =
      expSec !== undefined && expSec >= 1e9 && expSec <= 4.1e9
        ? new Date(expSec * 1000).toISOString()
        : 'unknown';
    return `${name}: ${used ?? 'unknown'} / ${limit ?? 'unknown'} credits, expires ${expText}`;
  });
  return `Bonus packs (independent expiry, not monthly reset): ${parts.join('; ')}`;
}

function kiroOverageStatus(root: Record<string, unknown>): string {
  const raw = asRecord(root.overageConfiguration)?.overageStatus;
  return typeof raw === 'string' && raw.trim() ? raw.trim() : 'UNKNOWN';
}

function kiroOverageLimitLabel(b: Record<string, unknown>): string | undefined {
  const cap = precisionOrInt(b.overageCapWithPrecision, b.overageCap);
  const rate = strictNumber(b.overageRate);
  const parts: string[] = [];
  if (cap !== undefined && cap >= 0) parts.push(`Cap ${cap} credits`);
  if (rate !== undefined && rate >= 0) parts.push(`$${rate}/credit`);
  return parts.length > 0 ? parts.join(' · ') : undefined;
}

export function parseKiroUsageLimits(payload: unknown, nowMs: number): RawBucket[] {
  const root = asRecord(payload);
  if (!root || !Array.isArray(root.usageBreakdownList)) {
    return kiroUsageUnavailable('Kiro usage response schema mismatch');
  }
  const credits = root.usageBreakdownList
    .map((entry) => asRecord(entry))
    .filter((entry): entry is Record<string, unknown> => entry?.resourceType === 'CREDIT');
  if (credits.length !== 1) {
    return kiroUsageUnavailable('Kiro usage response schema mismatch');
  }
  const b = credits[0];

  const totalUsed = precisionOrInt(b.currentUsageWithPrecision, b.currentUsage);
  const overageUsed = precisionOrInt(b.currentOveragesWithPrecision, b.currentOverages) ?? 0;
  const planLimit = precisionOrInt(b.usageLimitWithPrecision, b.usageLimit);
  if (
    totalUsed === undefined ||
    overageUsed < 0 ||
    planLimit === undefined ||
    planLimit <= 0
  ) {
    return kiroUsageUnavailable('Kiro monthly credit usage/limit invalid');
  }
  const planUsed = totalUsed - overageUsed;
  if (!Number.isFinite(planUsed) || planUsed < 0) {
    return kiroUsageUnavailable('Kiro monthly credit usage/limit invalid');
  }

  const endMs = kiroResetEndMs(b, root);
  if (endMs === undefined) {
    return kiroUsageUnavailable('Kiro monthly reset timestamp missing or invalid');
  }

  const bonusNotes = kiroBonusSummary(b.bonuses);
  const overBonusLimit = planUsed > planLimit;
  if (overBonusLimit && !bonusNotes) {
    return kiroUsageUnavailable('Kiro plan usage exceeds monthly limit without bonus credits');
  }

  const title = kiroSubscriptionTitle(root);
  const planLabel = title ?? 'Kiro';
  const resetsAt = new Date(endMs).toISOString();
  const baseLabel = `${planUsed} / ${planLimit} credits · ${planLabel}`;
  const limitLabel = overBonusLimit ? `${baseLabel} (includes bonus credits)` : baseLabel;
  const baseNote = `${planLabel} monthly credits (plan-only excludes overage)`;

  const monthly: RawBucket = {
    ...planWindowBucket({
      provider: 'kiro',
      model_id: 'kiro-monthly',
      display_name: 'Kiro · Monthly credits',
      window_label: 'Monthly credits',
      tier_type: 'periodic_fixed',
      used_pct: roundPct((planUsed / planLimit) * 100),
      reset_in_seconds: Math.max(0, Math.round((endMs - nowMs) / 1000)),
      resets_at: resetsAt,
      limit_label: limitLabel,
      last_updated: new Date(nowMs).toISOString(),
      notes: bonusNotes ? `${baseNote}; ${bonusNotes}` : baseNote,
    }),
    renewal: {
      at: resetsAt,
      cycle: 'monthly',
      ...(title ? { plan: title } : {}),
      source: 'provider_api',
    },
  };

  const rows: RawBucket[] = [monthly];
  const overageCharges = strictNumber(b.overageCharges);
  if (overageCharges !== undefined && overageCharges >= 0) {
    rows.push(
      meteredBucket({
        provider: 'kiro',
        model_id: 'kiro-overage',
        display_name: 'Kiro · Overage',
        window_label: 'Overage',
        spend_usd: roundMoney(overageCharges),
        limit_label: kiroOverageLimitLabel(b),
        last_updated: new Date(nowMs).toISOString(),
        notes: `Overage billing status: ${kiroOverageStatus(root)} (postpaid spend, not prepaid backup)`,
      }),
    );
  }
  return rows;
}

function kiroHttpErrorReason(err: HttpError): string {
  if (err.status === 401 || err.status === 403) {
    return 'Kiro key rejected (HTTP 401/403)';
  }
  if (err.status === 429) {
    return typeof err.retryAfterSeconds === 'number' && Number.isFinite(err.retryAfterSeconds)
      ? `Kiro quota rate limited (HTTP 429) — retry after ${err.retryAfterSeconds}s`
      : 'Kiro quota rate limited (HTTP 429)';
  }
  if (err.status >= 300 && err.status < 400) {
    return `Kiro quota returned an unexpected redirect (HTTP ${err.status}) — refused to follow`;
  }
  return `Kiro quota request failed (HTTP ${err.status})`;
}

export async function scrapeKiro(deps?: KiroScraperDeps): Promise<RawBucket[]> {
  try {
    const env = deps?.env ?? process.env;
    const apiKey = env.KIRO_API_KEY?.trim() ?? '';
    if (!apiKey) {
      return kiroUsageUnavailable('set KIRO_API_KEY from app.kiro.dev API Keys');
    }
    const fetchJson = deps?.fetchJson ?? httpJsonMeta;
    const nowMs = deps?.nowMs ?? (() => Date.now());
    const res = await fetchJson(
      KIRO_USAGE_URL,
      {
        method: 'POST',
        redirect: 'manual',
        headers: {
          'Content-Type': 'application/x-amz-json-1.0',
          'X-Amz-Target': 'AmazonCodeWhispererService.GetUsageLimits',
          tokentype: 'API_KEY',
          Authorization: `Bearer ${apiKey}`,
        },
        body: KIRO_REQUEST_BODY,
      },
      HTTP_TIMEOUT_MS,
    );
    return parseKiroUsageLimits(res.data, nowMs());
  } catch (err) {
    if (err instanceof HttpError) {
      return kiroUsageUnavailable(kiroHttpErrorReason(err));
    }
    return kiroUsageUnavailable('Kiro quota request failed or timed out');
  }
}
```

- [ ] **Step 4: Update `config/cards/kiro.json` and register `'kiro'` in `src/scraper/collect.ts`**

**4a. Overwrite `config/cards/kiro.json` completely** with this JSON (keeps `"shown": false`, `id`, `label`, `company`, `website`, `palette`, `order`, `aliases`, `usage` unchanged; explicit `"optional": false` on `kiro-monthly` and `"optional": true` on `kiro-overage`; no `hours` on either window; no `billing` block since `renewal` comes from provider API):

```json
{
  "id": "kiro",
  "label": "Kiro",
  "company": "AWS",
  "url": "https://app.kiro.dev",
  "website": "https://aws.amazon.com",
  "palette": "indigo",
  "order": 170,
  "aliases": [
    "kiro",
    "aws kiro"
  ],
  "shown": false,
  "windows": [
    {
      "id": "kiro-monthly",
      "label": "Monthly credits",
      "kind": "monthly",
      "tier": "periodic_fixed",
      "optional": false,
      "display": "percent"
    },
    {
      "id": "kiro-overage",
      "label": "Overage",
      "kind": "metered",
      "tier": "metered",
      "optional": true,
      "display": "currency"
    }
  ],
  "usage": {},
  "notes": "Paid-plan monthly credits and postpaid overage spend from Kiro GetUsageLimits via KIRO_API_KEY (ksk_…); overage spend is not prepaid backup capacity."
}
```

**4b. Apply two exact edits in `src/scraper/collect.ts`.**

In the import block, replace this exact line:

```ts
import { scrapeWindsurf } from './providers/windsurf.js';
```

with these two lines:

```ts
import { scrapeWindsurf } from './providers/windsurf.js';
import { scrapeKiro } from './providers/kiro.js';
```

Inside `SCRAPERS`, replace these exact three lines:

```ts
  'cursor': scrapeCursor,
  'windsurf': scrapeWindsurf,
};
```

with these four lines:

```ts
  'cursor': scrapeCursor,
  'windsurf': scrapeWindsurf,
  'kiro': scrapeKiro,
};
```

- [ ] **Step 5: Run focused tests to verify GREEN**

Run from repo root (Git Bash):

```bash
npx tsx --test --test-name-pattern="^kiro" test/unit.test.ts
```

Expected: exit code `0`, summary `pass 10`, `fail 0` (Node 24 default spec reporter prints `ℹ pass 10` / `ℹ fail 0`; all 10 `test('kiro: ...')` tests pass, zero skipped or cancelled). Do NOT proceed to commit on any failure — fix implementation in `kiro.ts` / `collect.ts` / `kiro.json` (never weaken assertions or fake network data).

- [ ] **Step 6: Update `.env.example`, `docs/setup.md`, and `AGENTS.md` with exact full-line anchors**

**6a. `.env.example`** — replace this exact 4-line block (note `DEVIN_ORG_ID=` on line 99, blank line, then the full Qwen header line — copy the Qwen header line verbatim with all 34 trailing dashes):

```text
WINDSURF_API_KEY=
DEVIN_ORG_ID=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

with this exact block (keeps the Qwen header line byte-identical, adds blank `KIRO_API_KEY=`):

```text
WINDSURF_API_KEY=
DEVIN_ORG_ID=

# --- Kiro (AWS — monthly credits + postpaid overage spend) -------------------
# Create an API key (`ksk_…`) at https://app.kiro.dev -> API Keys. Only paid plans
# (Pro / Pro+ / Pro Max / Power) can create API keys; the Free plan uses OAuth and
# is NOT covered by this scraper (no kiro-cli SQLite or token-cache reading, no
# refresh-token rotation). Single account env only (KIRO_API_KEY, no _2 loop).
KIRO_API_KEY=

# --- Qwen (Alibaba ModelStudio Token Plan) ----------------------------------
```

**6b. `docs/setup.md` credential table row** — in `## Tracked cards and their credentials`, replace these exact 2 full table rows (the `windsurf` row on line 27 and the full `qwen` row on line 28 — do not touch any other table line):

```text
| `windsurf` | Windsurf (Devin Desktop) | Devin daily + weekly quotas (Route A) + positive overage USD; legacy monthly credits + `planEnd` renewal (Route B) | `WINDSURF_API_KEY` (`windsurf_api_key` from `devin auth login`) + `DEVIN_ORG_ID` | `app.devin.ai/api/{org}/billing/quota/usage` · `server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

with these exact 3 rows (`qwen` row preserved verbatim at the end):

```text
| `windsurf` | Windsurf (Devin Desktop) | Devin daily + weekly quotas (Route A) + positive overage USD; legacy monthly credits + `planEnd` renewal (Route B) | `WINDSURF_API_KEY` (`windsurf_api_key` from `devin auth login`) + `DEVIN_ORG_ID` | `app.devin.ai/api/{org}/billing/quota/usage` · `server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus` |
| `kiro` | Kiro | Monthly credits (plan-only excluding overage) + postpaid overage spend | `KIRO_API_KEY` (`ksk_…` from `https://app.kiro.dev` → API Keys; paid plans only) | `q.us-east-1.amazonaws.com/` (`AmazonCodeWhispererService.GetUsageLimits`) |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |
```

**6c. `docs/setup.md` provider subsection** — replace this exact 4-line block (lines 369–372, ending with the complete `## Running under WSL2 (or plain Linux)` heading line) with the block below it. Never touch the pre-existing `sk-ant-sid` documentation examples at `docs/setup.md` lines 43 and 69:

```text
Restart the dashboard service (or refresh the card in the UI) and enable the
hidden Windsurf card in the Cards view if you want it on the dashboard.

## Running under WSL2 (or plain Linux)
```

Replace with:

```text
Restart the dashboard service (or refresh the card in the UI) and enable the
hidden Windsurf card in the Cards view if you want it on the dashboard.

### Kiro — API key (paid plans)

Kiro's card ships hidden (`shown: false`) and reads monthly credit usage and
postpaid overage charges with an official user API key (`ksk_…`). Only paid
plans (Pro / Pro+ / Pro Max / Power) can create API keys; Free-plan users need
OAuth, which this MVP deliberately does not read (no `kiro-cli` SQLite database,
no `~/.aws/sso/cache` token file, no refresh-token rotation).

1. Open <https://app.kiro.dev> → **API Keys** and create a key (`ksk_…`).
2. Add it to `.env` (gitignored; never commit `.env`):

   `KIRO_API_KEY=ksk_your_key_here`

The scraper POSTs `AmazonCodeWhispererService.GetUsageLimits` to
`https://q.us-east-1.amazonaws.com/` with `tokentype: API_KEY` and body
`{"origin":"AI_EDITOR","resourceType":"AGENTIC_REQUEST"}` (no `profileArn`).
`kiro-monthly` reports plan-only usage: `currentUsage` includes overage credits,
so the parser computes `(currentUsage - currentOverages) / usageLimit` from
`*WithPrecision` fields with integer fallback. `nextDateReset` is Unix seconds
and sets both `resets_at` and `monthly` `renewal` (`subscriptionTitle` becomes
`renewal.plan`). Bonus pack summaries appear in `notes` only — bonus `expiresAt`
never moves the monthly reset.

`kiro-overage` (optional) reports `spend_usd` from `overageCharges` in USD with
`overageCap`/`overageRate` context and `overageStatus` in notes. It is postpaid
spend, not a prepaid wallet: `backup_enabled` stays unset and `usableBackup`
never treats it as funded backup capacity. Missing key, invalid/missing CREDIT
breakdown, HTTP 401/403/429 (never retried), or timeout returns UNAVAILABLE with
a non-secret reason on undeclared `kiro-usage`.

Restart the dashboard service (or refresh the card in the UI) and enable the
hidden Kiro card in the Cards view if you want it on the dashboard.

## Running under WSL2 (or plain Linux)
```

Note: `KIRO_API_KEY=ksk_your_key_here` in `docs/setup.md` is documentation instruction text, not a real credential (mirrors `CURSOR_API_KEY=crsr_your_key_here` at line 307); it matches none of the pre-commit secret regexes. Never paste a real `ksk_…` value into any tracked file.

**6d. `AGENTS.md` provider-quirk bullet** — in `### Provider quirks that must not regress`, insert the new Kiro bullet between the Windsurf bullet and the Claude 429 bullet by replacing this exact 6-line block (full physical lines 172–177, including complete Claude bullet lines — never truncate any line) with the block below:

```text
  Route A 401/403 with Route B data. Total failure returns lone undeclared
  `windsurf-quota`.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
  behavior in `claude.ts` (see
  [`docs/setup.md#claude--needs-one-manual-step`](docs/setup.md#claude--needs-one-manual-step)).
  Do not go back to "one failed fetch = UNAVAILABLE".
```

Replace with:

```text
  Route A 401/403 with Route B data. Total failure returns lone undeclared
  `windsurf-quota`.
- **Kiro `KIRO_API_KEY` usage includes overage and resets in epoch seconds.**
  `KIRO_API_KEY` (`ksk_…` from `https://app.kiro.dev` → API Keys, paid plans
  Pro/Pro+/Pro Max/Power only) is single-account env only — no `keyedAccounts`,
  no OAuth/SQLite/token-cache fallback, no `kiro-cli` subprocess, and no token
  refresh/write-back. `POST https://q.us-east-1.amazonaws.com/` sends
  `X-Amz-Target: AmazonCodeWhispererService.GetUsageLimits` and header
  `tokentype: API_KEY` with body `{origin, resourceType: 'AGENTIC_REQUEST'}` and
  never a `profileArn`. `currentUsage` includes overage credits, so plan-only
  `used_pct` is `(currentUsage - currentOverages) / usageLimit` from
  `*WithPrecision` fields with integer fallback (`strictNumber`); over-limit
  without non-empty `bonuses` is `kiro-usage` UNAVAILABLE, and bonus `expiresAt`
  never sets `resets_at`/`renewal.at`. `nextDateReset` (breakdown then root) is
  epoch **seconds** (may serialize as `"1.7882208E9"`, validate `1e9..4.1e9`).
  `kiro-monthly` is non-optional (`optional: false`); `kiro-overage` is postpaid
  `spend_usd` (`roundMoney` 4 decimals), never `backup_enabled` and never
  `balance_usd`. Total/schema failure returns lone undeclared `kiro-usage` so
  `reconcileCardWindows` never synthesizes duplicate `kiro-monthly` rows.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
  behavior in `claude.ts` (see
  [`docs/setup.md#claude--needs-one-manual-step`](docs/setup.md#claude--needs-one-manual-step)).
  Do not go back to "one failed fetch = UNAVAILABLE".
```

- [ ] **Step 7: Run all four verification gates**

Run from repo root (Git Bash):

```bash
npx tsx --test --test-name-pattern="^kiro" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
```

Expected: all four commands exit `0`.
- Focused run: summary `pass 10`, `fail 0` (`ℹ pass 10` / `ℹ fail 0`).
- `npm test` (`tsx --test test/unit.test.ts`): summary `fail 0` (`ℹ fail 0`; full suite passes including pre-existing Cursor/Windsurf/foundation tests).
- `npm run typecheck` (`tsc --noEmit`): clean, no TS errors (`kiro.ts` and `collect.ts` typecheck; `SCRAPERS['kiro']` assignable to `ProviderScraper`).
- `npm run cards:check`: exits `0` ending with `cards:check OK`, no `FAIL` lines and no `kiro` warnings (`kiro` listed as `tmpl` with `2w`).

Do NOT run `npm run ui:build` (zero `src/ui/**` files changed, so `dist-ui/` stays untouched). Also confirm no stray files were created: `git status --short` shows only the 6 modified tracked deliverable files plus untracked `src/scraper/providers/kiro.ts` (and untracked plan markdown if the controller has not committed it yet). Never touch `data/` or `.env`.

- [ ] **Step 8: Pre-commit secret scans, stage explicit paths, and commit**

1. Run both pre-commit secret scans **before** `git add`. Never run raw `grep` on `docs/setup.md` (pre-existing `sk-ant-sid` examples on lines 43 and 69 would always match); the `git diff HEAD -U0` `+`-line filter excludes unchanged pre-existing lines.

```bash
git diff HEAD -U0 -- src/scraper/collect.ts config/cards/kiro.json test/unit.test.ts .env.example docs/setup.md AGENTS.md | grep '^+' | grep -E "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]"; echo "exit=$?"
```

Expected output: exactly `exit=1` (zero matched lines printed above it; `exit` is the last `grep`'s status, where `1` means zero matches).

```bash
grep -nE "sk-ant-sid|sk-kimi-[A-Za-z0-9]|gho_[A-Za-z0-9]|ghp_[A-Za-z0-9]|github_pat_[A-Za-z0-9]" src/scraper/providers/kiro.ts; echo "exit=$?"
```

Expected output: exactly `exit=1`.

If either scan prints a matching line or reports `exit=0`, STOP and remove the secret from that added code/text (never weaken the regex, never edit the pre-existing `docs/setup.md` `sk-ant-sid` lines, never commit a real credential). If you re-edit after scanning, re-run Step 7 and both scans.

2. Stage ONLY the 7 explicit deliverable paths (never `git add .` or bare `git add -A`; do NOT stage plan files, `package.json`, `dist-ui/`, `data/`, or `.env`), verify staged stat, and commit once:

```bash
git add src/scraper/providers/kiro.ts src/scraper/collect.ts config/cards/kiro.json test/unit.test.ts .env.example docs/setup.md AGENTS.md
git diff --cached --stat
git commit -m "feat(scraper): add Kiro monthly credits and overage quotas"
```

Expected: `git diff --cached --stat` lists **ONLY** these 7 files:
- `src/scraper/providers/kiro.ts` (new)
- `src/scraper/collect.ts`
- `config/cards/kiro.json`
- `test/unit.test.ts`
- `.env.example`
- `docs/setup.md`
- `AGENTS.md`

`git commit` exits `0` with a single commit on the current branch. Do NOT push, do NOT restart the Windows service, do NOT amend earlier task commits, and do NOT touch `.env` or `data/`. Report RED/GREEN/full-suite/typecheck/cards:check commands and outputs, commit SHA, and the live-verification instruction (`WP_MODULE="./src/scraper/providers/kiro.ts" WP_FN="scrapeKiro" WP_SECRET_VARS="KIRO_API_KEY"`) for the controller's post-review checkpoint.
