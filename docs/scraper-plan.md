# Scraper implementation plan — consumer/IDE plans, Ollama and llama.cpp

> **Superpowers handoff package:** this document is the researched **spec**.
> Execution-ready foundation TDD plan:
> [`superpowers/plans/2026-12-22-quota-scrapers-foundation.md`](superpowers/plans/2026-12-22-quota-scrapers-foundation.md)
> (Tasks 1–4). Orchestration runbook, work-package contracts, reserved task IDs,
> and ledger protocol:
> [`superpowers/plans/2026-12-22-quota-scrapers-ledger.md`](superpowers/plans/2026-12-22-quota-scrapers-ledger.md).

Research compiled **2026-12-22** by parallel research subagents and cross-checked
against official docs, open-source client source code (CodexBar, OpenUsage,
oh-my-pi, magpie, Codex CLI / Grok Build CLI, Ollama and llama.cpp upstream),
upstream `.proto`/OpenAPI schemas, and unauthenticated live probes from this
machine. **No credentialed request to these new providers has been made yet.**
Treat every endpoint as internal/undocumented unless explicitly noted as
documented (Ollama `/api/balance` and `/api/usage` are documented); live-account
verification is required before enabling any card by default.

## Scope and recommended card mapping

| Research target | Verdict | Credential (user-supplied env; never browser cookie DBs) | Target card | Proposed phase |
|---|---|---|---|---|
| Grok consumer (`xai`) | Feasible — shared weekly/monthly credit pool (high confidence) | `GROK_OAUTH_TOKEN` or read-only `~/.grok/auth.json` (`grok login`) | Existing `xai` | 2 |
| Consumer Gemini app (Gemini Advanced / Google AI plans) | Feasible — unofficial GraphQL quota query (high confidence on contract; medium on static-cookie longevity) | `GEMINI_WEB_COOKIE` (+ optional `GEMINI_WEB_ACCOUNT_INDEX`) | **New `gemini-app`** (do not repurpose `google`) | 3 |
| Cursor | Feasible — `crsr_…` User API key → 1h JWT → Connect JSON RPCs (high confidence) | `CURSOR_API_KEY` (fallback `CURSOR_COOKIE`) | Existing `cursor` | 1 |
| Windsurf / Devin Desktop | Feasible — Devin CLI `windsurf_api_key` → JSON quota endpoint (high confidence) | `WINDSURF_API_KEY` (+ `DEVIN_ORG_ID`) | Existing `windsurf` | 1 |
| Kiro | Feasible — official `ksk_…` API key → `GetUsageLimits` (high confidence on fields) | `KIRO_API_KEY` (Phase 4 optional read-only `kiro-cli` OAuth cache) | Existing `kiro` | 1 |
| Perplexity Pro/Max | Partially feasible — remaining counts only (no denominators/resets) + Cloudflare risk | `PERPLEXITY_SESSION_TOKEN` or `PERPLEXITY_COOKIE` | Existing `perplexity` | 4 (after Phase 0 count rows) |
| Trae International & CN | Feasible — private entitlement APIs (medium-high confidence) | `TRAE_REGION`, `TRAE_ACCESS_TOKEN` or CN `TRAE_COOKIE` | Existing `trae` | 3 |
| Ollama (local + Cloud) | Local: no quota (do not draw bars). Cloud: documented monthly credit balance (high confidence) | `OLLAMA_API_KEY` or local signed-in daemon proxy | Keep `ollama` hidden local runtime; **new `ollama-cloud`** for quotas | 1 (cloud) |
| llama.cpp (`llama-server`) | Runtime metrics only — no subscription quota | `LLAMA_CPP_BASE_URL`, `LLAMA_CPP_API_KEY` (fallback `LLAMA_API_KEY`) | **Added now:** `config/cards/llama-cpp.json` (`shown: false`) | 4 (after Phase 0 `info_only` rows) |

**Why new ids for Gemini consumer and Ollama Cloud:**
- `config/cards/google.json` currently describes **AI Studio / Gemini API**
  (`url: https://aistudio.google.com/`, aliases `google ai studio`, `aistudio`,
  `gemini api`), and `config/cards/gemini.json` is **Antigravity / Code Assist**
  (which also owns aliases `google`, `google ai`, `google gemini`). Card ids and
  aliases are join keys — keep `google` and `gemini` untouched and add
  `gemini-app` with non-colliding aliases.
- Local `ollama` is an unlimited local runtime, whereas Ollama Cloud has
  monthly USD credit pools and paid overflow. Adding `ollama-cloud` keeps those
  identities separate. Adding both new cards later moves the shipped total from
  **45 to 47** — update `docs/cards.md` when those JSON files are added.

---

## Phase 0 — shared prerequisites (land before the dependent scrapers)

### 0.1 HTTP transport helpers and secret-safe error reporting

`httpJson()` in `src/scraper/providers/base.ts` discards response headers, and
`HttpError` only carries status/url/body. Several providers require `Retry-After`
on `429` (and Ollama documents it specifically on `/api/balance` and `/api/usage`).

Add a shared helper in `base.ts` (used by all new scrapers; keep `httpJson` behavior
for existing callers):

- Return `{ data, status, headers }` or accept an `onHeaders` callback; attach
  `retryAfterSeconds?: number` to `HttpError` when `Retry-After` parses as integer
  seconds (or an HTTP date converted to delta seconds).
- Default `AbortSignal.timeout(10_000)`–`15_000` and `redirect: 'manual'`.
  - Never follow cross-origin redirects with `Authorization` or `Cookie`
    attached. For cookie providers, `Location` pointing at a login domain
    (`accounts.google.com`, `console.trae.ai`) is an auth-expired signal.
  - Host allowlist per provider. Never take an API base host from an unvalidated
    provider/env string and then send a bearer token to it (exception: explicit
    loopback `OLLAMA_HOST` / `LLAMA_CPP_BASE_URL`, which must **not** receive cloud
    API keys — see Ollama below).
- Error strings must contain status + short sanitized body/reason only, with all
  env cookie/token values redacted (`text.split(secret).join('<redacted>')`, plus
  generic patterns `sessionKey=...`, `Cookie:`, `Bearer ...`). Never include
  request headers, curl argv, or full URLs containing secrets. Follow the
  `claude.ts` `curl -K -` stdin pattern if any future provider needs `curl` for
  TLS fingerprinting; never put secrets in process argv.
- Pure parsing helpers to share and unit-test in `base.ts` (or a small
  `providers/quota-parse.ts`): strict finite number from `number | string`
  (reject `""`, `null`, booleans, NaN — never coerce missing to `0` silently),
  epoch seconds-vs-ms normalizer (`ts < 1e12 ? ts * 1000 : ts`, reject outside
  plausible `2001..2100` range), ISO/epoch-ms `resets_at` builder.

### 0.2 Declared `optional` windows must not swallow real errors

`reconcileCardWindows()` (`src/scraper/cards.ts`) skips a missing `optional: true`
window whenever any non-placeholder rows are returned, and a provider-level
placeholder (an `unavailable` bucket whose `model_id` is **not** a declared window
id) suppresses synthesis of all other rows. Therefore every multi-plan scraper
must follow this contract:

1. Omit an `optional` window **only** on an explicit plan-capability signal
   (e.g. Windsurf `hide_daily_quota: true`, Kiro/Gemini account has no such pool,
   Ollama `allowance_usd === 0`).
2. If the plan is expected to have a window and that window's fields fail to
   parse, emit an `unavailableBucket({ model_id: <that exact window id>, ... })`
   for it while still returning the other valid rows. Never silently omit it.
3. On total failure (missing credential, HTTP 401/403/429, timeout, unusable top
   level), emit **one** provider-level `unavailableBucket` whose `model_id` is a
   reserved undeclared id (listed per provider below) and let
   `reconcileCardWindows` pass it through without a wall of duplicate rows.
4. Return `RawBucket[]` only; let `collect.ts` run `finalizeBuckets` /
   `enrichBucket` and `gateBlockedPlanWindows()`. Never throw out of the scraper.

### 0.3 Informational (`info_only`) non-routing rows for counts and local runtimes

Several real data points **must not** become percentage quota bars:

- Perplexity returns `remaining_*` query counts with **no total denominators**.
- Ollama local `/api/ps` reports loaded model footprint / VRAM bytes, **not** total
  GPU VRAM, free VRAM, or queue capacity.
- llama.cpp `/slots` and `/props` report slot occupancy and context size, which
  are **runtime load**, not subscription quota.

Existing code makes naive shapes dangerous (verified in repo):

- A non-unavailable plan row with `used_pct: 0, reset_in_seconds: 0` gets
  `CRITICAL` / `routing_priority: 1` and huge `waste_score` (`classifyRisk`,
  `src/scraper/calculator.ts:85`), becoming the dashboard's `next_pick`.
- Every non-unavailable `metered` row passes `nextPickEligible` at priority `99`
  (`src/lib/availability.ts:148`) and gets a `METERED` chip; a meter-only provider
  counts as `available`. `balance_credits` is rendered as `"credits"` by
  `meteredHeadline` (`src/lib/metered.ts`), so it must **not** carry query counts.
- `display: "note"` alone only controls row body rendering: status chip,
  availability grouping, summary panels and routing still use `tier_type`.
  Also `WindowRow` resolves `display` via the declared window spec — a scraper
  note row without a matching declared window or an `info_only` UI check falls
  back to percent/currency rendering.

**Small cross-layer addition (Phase 0C):**

- Add optional bucket fields `info_only?: boolean`,
  `capacity.balance_count?: number` (>= 0 finite) and
  `capacity.balance_unit_label?: string` (e.g. `"queries"`, max 32 chars) to
  `src/types/quota.ts` and `src/types/state-schema.ts` `BucketSchema`.
- Treat `info_only` rows as **non-routing and non-blocking** in one shared place:
  - `isPlanRow` / `hasRoutingHeadroom` (`src/lib/windows.ts` / `availability.ts`):
    exclude `info_only` (or exclude via a single shared predicate used by all).
  - `nextPickEligible`: return `false` for `info_only` (never a plan or paid
    fallback pick).
  - `usableBackup`: return `false` for `info_only`.
  - `providerAvailability`: add `'info'` to `ProviderAvailability`. A provider
    with non-unavailable rows that are **all** `info_only` returns `'info'`;
    a provider with real plan/metered rows ignores `info_only` rows in plan
    headroom math. `summarizeState` needs no schema change: it only pushes
    `'available'`/`'backup'` into `summary.available`, `fullyUnavailable`
    requires every row `unavailable`, and `isUsableMeteredRow` excludes
    `info_only` — so informational-only providers land in `summary.providers`
    without appearing in `available`, `backup`, `metered`, or `unavailable`
    (never firing unavailable alerts). `BucketStatus` adds `'info'` with label
    `INFO` (drives `statusMeta` chip and text-render label), and agent
    `ProviderStatus` adds `'info'` (additive on new info-only cards only).
  - `enrichBucket` / `calculator.ts`: for `info_only`, return `waste_risk: 'NONE'`,
    `routing_priority: PRIORITY.INFO_ONLY` (add a constant well above 999 or
    filter explicitly by `info_only` everywhere priority is read), `waste_score: 0`
    (or omit `waste_score`). Filtering by `info_only` in predicates is mandatory —
    do not rely on priority number alone.
  - `computeActiveAlerts` (`src/lib/alerts.ts`): never fire threshold alerts on
    `info_only` rows.
  - UI `ProviderCard.tsx` + text renderer + agent `normalize.ts`: render a
    neutral `INFO` (or provider palette) chip — check `info_only` **before**
    `METERED` — render `notes` or `` `${balance_count} ${balance_unit_label} left` ``
    with **no bar**, and make `WindowRow` check `info_only` before `displayOf`.
- Pure helper + unit tests in `test/unit.test.ts` for `info_only` vs
  `nextPickEligible`, `usableBackup`, `accountHasHeadroom`, alerts and summary.

### 0.4 Explicit unknown-reset flag (`capacity.reset_unknown`) for Trae CN

Trae CN's aggregate `usage_summary` gives exact `total_amount` and
`consumed_amount` (so `used_pct` is real), but its packs have independent expiries
(sign-in/bonus packs) and **no authoritative aggregate reset timestamp**.
Putting `reset_in_seconds: 0` on a `periodic_fixed` row with `<40%` used triggers
the `<24h` `CRITICAL` branch in `classifyRisk`, and any pack-expiry-derived reset
would lie to the countdown/waste score.

Add optional `capacity.reset_unknown?: boolean` (`src/types/quota.ts` +
`state-schema.ts`): when true, `reset_in_seconds` is carried as `0` for schema
compatibility but **ignored**. `classifyRisk` branches before the time rules to
return `waste_risk: 'NONE'`, `waste_score: 0`, and a neutral priority constant
`PRIORITY.UNKNOWN_RESET` in `src/lib/status.ts` (between LOW plan priority and
metered 99, e.g. `50`, so genuine known-reset plan windows win). Sweep every
reader of `reset_in_seconds` with `Grep` (`CountdownTimer`, `WindowRow`,
`src/lib/windows.ts`, `src/agent/normalize.ts`, `src/server/text-render.ts`,
`src/lib/alerts.ts`) so unknown-reset rows display `"reset unknown"` rather than
`0s` / `now`. Unit-test the classifier branch and countdown formatting.

### 0.5 Paid overflow vs postpaid overage caps (`usableBackup`)

`usableBackup()` (`src/lib/availability.ts:24`) returns true only when
`backup_enabled === true` **and** (`balance_usd > 0` or `balance_credits > 0`).
Postpaid overage caps (Cursor on-demand budgets, Kiro overage limits, Claude extra
usage) report **spend/cap**, not a prepaid `balance_usd`. Therefore:

- On prepaid wallets (Grok `prepaidBalance` when verified spendable, Cursor
  prepaid credit balances, Windsurf `overage_balance` credits, Ollama `purchased`
  USD credits), set `backup_enabled` from provider toggle and `balance_usd > 0`.
- On pure postpaid `spend_usd` / cap rows (Kiro overage, Cursor on-demand limit),
  **do not** set `backup_enabled: true` expecting `summary.backup` — today it
  silently fails `usableBackup`, and simply setting it true would become wrong
  if `usableBackup` later changes. Either leave `backup_enabled` unset
  (provider reports `cooldown` when plan caps are exhausted — honest and safe)
  or propose a separate reviewed `usableBackup` extension with an explicit
  verified remaining-allowance field and unit tests.

### 0.6 Credential and account etiquette (all scrapers)

- Env secrets only, with `.env.example` documenting **blank** placeholders.
  Never read browser cookie databases, Chrome DPAPI/App-Bound stores, or Cursor
  IDE `state.vscdb`. Never log cookie/header values into `data/service.log` or
  `data/state.json` (`unavailable_reason` and `notes` are persisted).
- Never write or self-refresh another tool's single-use/rotating refresh tokens:
  - Grok CLI `~/.grok/auth.json` refresh tokens are lock-guarded and single-use —
    read only; on expiry tell user to run `grok login`.
  - Trae `/cloudide/api/v3/trae/oauth/ExchangeToken` **spends and rotates** the
    refresh token and breaks the IDE's session — never call it from a scraper.
  - Kiro OAuth access tokens last ~1h and refresh tokens rotate — prefer
    `KIRO_API_KEY`; if a read-only `kiro-cli` SQLite fallback is ever added, open
    with `SQLITE_OPEN_READONLY` + busy timeout and never write/refresh back.
- Never fall back from an explicit env credential to a *different* local account
  or org's cache (silent account mixing fabricates quota for the wrong login).
- Never probe quota by sending a model inference/chat request (costs real quota
  or creates threads). All endpoints below are non-billable metadata reads.
- Poll on `SCRAPE_INTERVAL` or slower. Ollama Cloud `/api/balance` and `/api/usage`
  have a documented **10 req/min per user** shared rate limit — cache responses
  for at least 60s and honor `Retry-After`. Cache Cursor exchanged JWTs in memory
  (per API-key hash) and do not poll Cursor tighter than ~120s.

---

## 1. Grok consumer — card `xai` (phase 2)

**Verdict:** shared weekly/monthly included credit pool is implementable now
(high confidence) from xAI's own Grok Build CLI billing endpoint. Do **not**
confuse with `api.x.ai` developer prepaid credits. Consumer chat per-mode query
caps (`/rest/rate-limits`) are brittle and deferred.

### Credentials

- Primary: `GROK_OAUTH_TOKEN` env (user-pasted CLI OAuth bearer), or read-only
  `$GROK_HOME/auth.json` (default `%USERPROFILE%\.grok\auth.json`, explicit
  override `GROK_AUTH_PATH`). Installed via official Grok CLI (`npm i -g
  @xai-official/grok` or xAI installer) and `grok login`.
- `auth.json` is a JSON object **keyed by scope URL**, e.g.
  `"https://auth.x.ai::<client_id>"`. Pick an entry under `https://auth.x.ai::`
  with `auth_mode: "oidc"`, non-empty `key`, non-expired `expires_at` (if
  `expires_at` absent, official fallback is `create_time + 30 days`; prefer a
  strict unexpired entry). Ignore `"xai::api_key"` (`xai-…` developer keys do not
  buy consumer quota). Ignore Team principals for personal billing if `principal_type
  === "Team"` metadata is present in the entry.

### Primary request

```http
GET https://cli-chat-proxy.grok.com/v1/billing?format=credits
Authorization: Bearer <oauth key>
x-xai-token-auth: xai-grok-cli
Accept: application/json
```

Optional best-effort plan label (never fail quota if it fails):

```http
GET https://cli-chat-proxy.grok.com/v1/settings
Authorization: Bearer <oauth key>
x-xai-token-auth: xai-grok-cli
Accept: application/json
```

`/v1/settings` returns `subscription_tier_display` (e.g. `"SuperGrok"`,
`"SuperGrok Heavy"`). Official client may also send `x-userid` and
`x-grok-client-version`; CodexBar works with the three headers above.

### Response → buckets

- `config.creditUsagePercent`: **percent USED** (0–100) → `used_pct` directly
  (never `100 -`). Treat omitted proto-style percent as `0` **only** when a
  valid `currentPeriod` proves the pool exists AND `isUnifiedBillingUser` is true
  or legacy ratio corroborates; when a period exists with neither percent nor
  legacy amounts, treat usage as unknown → `unavailableBucket`.
- `config.currentPeriod`: `{ type, start, end }` RFC3339 strings.
  - Compute `limit_window_hours = (endMs - startMs) / 3_600_000` from the pair
    (never mix `start` from one period with `billingPeriodEnd` from another).
  - Choose declared window by measured period: duration near 168h (or
    `type === "USAGE_PERIOD_TYPE_WEEKLY"`) → `xai-weekly` (`kind: "weekly"`,
    `window_label: "Weekly"`); monthly period (~28–31d or
    `USAGE_PERIOD_TYPE_MONTHLY`) → `xai-monthly` (`kind: "monthly"`,
    `window_label: "Monthly"`). Label by duration per repo rule.
  - `resets_at = currentPeriod.end`, `reset_in_seconds = max(0, round((endMs - now)/1000))`,
    `tier_type: "periodic_fixed"` (fixed start/end allowance period).
- Legacy non-unified accounts (`config.isUnifiedBillingUser === false` — live
  grok.com UI suppresses the unified pool when false): fallback to
  `config.monthlyLimit.val` and `config.used.val` (both in **USD cents**) →
  `used_pct = 100 * used / monthlyLimit` when `monthlyLimit > 0`, using
  `billingPeriodStart`/`billingPeriodEnd` only when both belong to the same
  legacy period. Do not emit legacy monthly bars for unified users.
- `config.productUsage[]` (`product`, `usagePercent`) are **shares of the same
  pool**, not separate caps. Put them in `notes` only if sum ≈
  `creditUsagePercent` (±1 pt); never emit as separate windows.
- `config.prepaidBalance` (`{ val: <USD cents> }`): optional metered wallet
  `xai-prepaid`. Proto3 omits zero fields, so a present `{}` object means `$0.00`
  (verified `Cent` serde default), while absent/null `prepaidBalance` means
  unknown → omit row. `balance_usd = val / 100`. Leave `backup_enabled` **unset**
  until on-demand routing compatibility is verified on a live account (do not
  assume wallet funds paid overflow).
- `onDemandUsed` / `onDemandCap` are spend-cap ratios, **not** included plan
  quota — do not substitute them into `creditUsagePercent`.
- Plan window declarations in `config/cards/xai.json` (both `optional: true` so
  legacy/unified/monthly variants never synthesize phantom siblings):
  `xai-weekly` (`kind: "weekly"`, `tier: "periodic_fixed"`, `hours: 168`),
  `xai-monthly` (`kind: "monthly"`, `tier: "periodic_fixed"`), and optional
  `xai-prepaid` (`kind: "metered"`, `tier: "metered"`, `display: "currency"`).
  Total-failure placeholder id: **`xai-billing`** (undeclared).
- Update `xai.json` `notes` and `url` (`https://grok.com/?_s=usage` or
  `https://grok.com`) once the scraper lands; keep `shown: false` by default.

### Renewal, deferred routes and risks

- **Subscription renewal date:** `grok.com/rest/subscriptions` (Stripe
  `currentPeriodEnd`, Google `expiryTime`, etc.) is verified in public JS bundles
  for cookie clients, but acceptance of CLI OAuth bearer is unverified. Do not
  wire `renewal` from it in Phase 2 until verified live; leave card `billing` for
  user-declared renewal (never copy weekly `currentPeriod.end` into `renewal`).
- **gRPC-web fallback** `POST https://grok.com/grok_api_v2.GrokBuildBilling/GetGrokCreditsConfig`:
  deferred. Cookie-only calls fail since Aug 2026 with HTTP 200 + `grpc-status: 16`
  (CodexBar #2812, browser WKE/IndexedDB binding). Only consider with OAuth bearer
  after primary endpoint fails live verification.
- **`POST https://grok.com/rest/rate-limits`** (`{ modelName }`): response has
  `windowSizeSeconds`, `remainingQueries`/`totalQueries`, `remainingTokens`/
  `totalTokens` in current grok.com JS, but requires browser `sso`/`cf_clearance`
  cookies (OAuth bearer acceptance unverified), sometimes `x-statsig-id`, has
  mixed query/token fields in client UI hooks, and has **no verified absolute
  reset timestamp**. Do not implement in initial scraper.
- `grok usage --json` is **not** verified in public `xai-org/grok-build` source
  (that commit's `grok usage <session_id>` prints local session token/cost
  history). Do not shell out to `grok agent` or `grok usage` for quota.
- Risks: undocumented internal contract; 401 on expired OAuth →
  `unavailableBucket("Grok OAuth token expired — run grok login or set GROK_OAUTH_TOKEN")`;
  team principal errors; ToS — xAI Acceptable Use Policy restricts automated/bot
  access and bypassing rate protections. Poll on normal `SCRAPE_INTERVAL`
  (minutes), read-only. Never log OAuth bearer.

Sources:
- [Grok Build `billing.rs`](https://github.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-shell/src/extensions/billing.rs)
- [Grok Build auth docs](https://raw.githubusercontent.com/xai-org/grok-build/main/crates/codegen/xai-grok-pager/docs/user-guide/02-authentication.md), [`model.rs`](https://raw.githubusercontent.com/xai-org/grok-build/main/crates/codegen/xai-grok-login/src/model.rs), [`storage.rs`](https://raw.githubusercontent.com/xai-org/grok-build/main/crates/codegen/xai-grok-login/src/storage.rs), [`usage_cmd.rs`](https://raw.githubusercontent.com/xai-org/grok-build/blob/2bdd1d6a6369de0e8c68132ea4539e9abd9e14a8/crates/codegen/xai-grok-pager/src/usage_cmd.rs)
- [CodexBar GrokCreditsProxyFetcher.swift](https://raw.githubusercontent.com/steipete/CodexBar/main/Sources/CodexBarCore/Providers/Grok/GrokCreditsProxyFetcher.swift), [GrokCLISettingsFetcher.swift](https://raw.githubusercontent.com/steipete/CodexBar/main/Sources/CodexBarCore/Providers/Grok/GrokCLISettingsFetcher.swift), [issue #2812](https://github.com/steipete/CodexBar/issues/2812), [issue #4432](https://github.com/steipete/CodexBar/issues/4432)
- Live grok.com chunks [`15qnbbd1etu62.js`](https://grok.com/_next/static/chunks/15qnbbd1etu62.js), [`2amy1owbtup-y.js`](https://grok.com/_next/static/chunks/2amy1owbtup-y.js) (hashed chunk names rotate); [grok2api `quota.go`](https://raw.githubusercontent.com/chenyme/grok2api/main/backend/internal/infra/provider/web/quota.go); [xAI Acceptable Use Policy](https://x.ai/legal/acceptable-use-policy)

---

## 2. Consumer Gemini app — **new card `gemini-app`** (phase 3)

**Verdict:** `UsagePageQuery` GraphQL GET is implementable now (high confidence
on response contract — hash verified live HTTP 200 on 2026-12-22; static-cookie
longevity medium). Google's [official limits doc](https://support.google.com/gemini/answer/16275805?hl=en)
confirms compute-based limits that **refresh every 5 hours until the weekly cap**
and are visible at `https://gemini.google.com/usage`.

**Do not repurpose `google`** (AI Studio/Gemini API) and do not reuse `gemini`
(Antigravity/Code Assist). Also note: on **2026-06-18** Google stopped serving
Gemini CLI / Code Assist OAuth to individual Google AI Pro/Ultra accounts
(`retrieveUserQuota` returns 403 `SUBSCRIPTION_REQUIRED`; `loadCodeAssist` tier
`UNSUPPORTED_CLIENT`), so the existing Code Assist CLI route **cannot** supply
consumer Gemini web quotas.

### New card JSON (add in implementation phase, `shown: false`)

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
    { "id": "gemini-app-5h", "label": "5h session", "kind": "five_hour", "tier": "rolling_window", "hours": 5, "optional": true },
    { "id": "gemini-app-weekly", "label": "Weekly", "kind": "weekly", "tier": "periodic_fixed", "hours": 168, "optional": true }
  ],
  "usage": {},
  "notes": "Consumer Gemini web app 5-hour and weekly compute pools (gemini.google.com/usage). Needs GEMINI_WEB_COOKIE copied from DevTools; separate from Antigravity and AI Studio."
}
```

Aliases intentionally avoid `google` and `google ai` (owned by `gemini`).

### Credentials

- `GEMINI_WEB_COOKIE`: full `Cookie` header value copied by user from DevTools →
  Network on `gemini.google.com/usage` (must include `SID`, `HSID`, `SSID`,
  `APISID`, `SAPISID`, `__Secure-1PSID`, usually `__Secure-1PSIDTS` and `OSID` —
  missing `OSID` has been observed causing `/app` redirect to `ServiceLogin`).
  Never auto-read browser cookie stores.
- `GEMINI_WEB_ACCOUNT_INDEX`: optional integer `N >= 0` for `/u/N` path prefix
  (default 0 = bare origin path). `/u/N` is browser-profile-local and **not** a
  stable account identity. Never silently iterate `/u/1..3` and present the first
  non-empty response as the same account. Optional `GEMINI_WEB_LABEL` supplies a
  safe display `account` label; stamp `account` from a verified email field only
  if present, otherwise from `GEMINI_WEB_LABEL`.

### Primary request (`UsagePageQuery`)

```ts
const base = `https://gemini.google.com${accountIndex > 0 ? `/u/${accountIndex}` : ''}`;
const qs = new URLSearchParams({
  query_signature: '2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg=',
  variables: JSON.stringify({
    g1Request: { entrypoints: ['GEMINI_USAGE_SETTINGS_UPGRADE_BANNER'] },
    workspaceRequest: { recommendationsForSurfaceRequests: [] },
    includeUsageLimits: true,
  }),
});
// GET `${base}/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery?${qs}`
// Headers: Cookie: <GEMINI_WEB_COOKIE>, Referer: `${base}/usage`, Accept: */*
```

No `SAPISIDHASH` or CSRF token is required on this GET in CodexBar's plugin.

### Response → buckets

- Strip leading anti-XSSI `)]}'` and parse JSON as an **array of chunks**
  (GraphQL `@defer` can place `getUsageInfo` in a later chunk — never parse only
  chunk 0).
- Find the chunk with `data.viewer` and read:
  `viewer.if_can_see_usage_limits.rpcs.getUsageInfo`, falling back to
  `viewer.rpcs.getUsageInfo`. **Ignore** any sibling under
  `if_extra_usage_enabled` (those are AI-credit/overage pools, not plan windows).
- Check `viewer.status.rejectionReason`: `"UNAUTHENTICATED"` → auth-expired
  unavailable. GraphQL `errors[].extensions.status.code` `7` (`PERMISSION_DENIED`)
  or `16` (`UNAUTHENTICATED`) with null `getUsageInfo` can mean expired cookie OR
  wrong `/u/N` slot — report reason naming `GEMINI_WEB_ACCOUNT_INDEX`, never
  switch slots automatically.
- From `getUsageInfo.pools[]`:
  - `poolType === "GXU_FIVE_HOURLY"` → window `gemini-app-5h`, `tier_type:
    'rolling_window'`, `limit_window_hours: 5`, `window_label: "5h session"`.
  - `poolType === "GXU_WEEKLY"` → window `gemini-app-weekly`, `tier_type:
    'periodic_fixed'`, `limit_window_hours: 168`, `window_label: "Weekly"`.
  - `percentageUsed` is a **fraction 0..1** (fixture `0.24` = 24%) →
    `used_pct = percentageUsed * 100`. Validate `0 <= percentageUsed <= 1`.
    Preserve a genuine `0`; treat `null`/missing/NaN/negative/>1 as unknown
    (`unavailableBucket` for that window id), never default to 0.
  - `gxu.windowRefreshesAt` (ISO timestamp) → `resets_at` and
    `reset_in_seconds = max(0, round((Date.parse(resets_at) - now) / 1000))`.
  - Do **not** map pool `remainingCredits` onto the percent windows.
- `subscriptionTier` (`"TIER1"` mapped to `"Pro"` in CodexBar; other enum strings
  unverified): show raw value or `"Pro"` only for verified mapping in
  `limit_label`/`notes`; never invent tier names.
- Because 5h + weekly stack as distinct kinds (`five_hour` and `weekly`),
  `accountHasHeadroom` and `gateBlockedPlanWindows` handle a drained weekly cap
  correctly once both windows exist. Mark windows `optional: true` (workspace or
  free shapes may omit pools) and emit undeclared provider-level placeholder
  **`gemini-app-usage`** when neither pool is present.

### Cookie rotation, renewal and fallback

- `__Secure-1PSIDTS` rotates on ~30-minute timescales and responses carry
  `Set-Cookie` updates (`SIDCC`, `__Secure-1PSIDCC`). Static `.env` cookies may
  stop working without rotation; Chrome DBSC (Device Bound Session Credentials)
  can also make exported cookies non-renewable outside the browser.
  - Phase 3 first version: stateless cookie + clear re-paste instruction on
    auth failure. If rotation is added in a later iteration, persist merged
    cookies only in a gitignored plain file under `data/` (`0600`, atomic write)
    and never log `Set-Cookie`.
- **Renewal:** no verified Google One AI Pro/Ultra next-charge endpoint. Never
  derive `renewal` from `windowRefreshesAt`; user may set card `billing`.
- **Fallback reasons:** missing env → `set GEMINI_WEB_COOKIE from gemini.google.com/usage DevTools`;
  cross-origin redirect to `accounts.google.com` → session expired; redirect to
  `google.com/sorry` → Google verification challenge required (open
  `gemini.google.com/usage` in browser); HTTP 429 → rate limited; invalid
  signature / non-JSON / missing pools → response shape changed. Never log cookie.
- **Deferred `batchexecute` `jSf9Qc` route:** requires fetching `/app` HTML for
  `"SNlM0e"` (`at` XSRF) and `"cfb2h"` (`bl`), form POST `f.req` with `rpcids=jSf9Qc`
  (often plus `SAPISIDHASH <ts>_<sha1>` computed from `SAPISID`), and parsing
  length-prefixed `["wrb.fr", "jSf9Qc", "<json>"]` rows (`kind 1` = 5h,
  `kind 2` = weekly, `row[1]` = used fraction, `row[3][0][0]` = reset epoch sec).
  Its `kind 3` vs `kind 6` AI-credit labels **conflict across sources** — do not
  map AI credit kinds to metered USD balances. Keep `jSf9Qc` as a fallback only
  if `UsagePageQuery` proves less durable in live use.
- ToS: Google Terms restrict automated access that violates machine-readable
  instructions or bypasses protections. Minutes-cadence read-only GET only.

Sources:
- [CodexBar `gemini-web.ts` plugin](https://raw.githubusercontent.com/steipete/CodexBar/main/Sources/CodexBarCore/Resources/Plugins/gemini-web.ts), [CodexBar `docs/gemini.md`](https://raw.githubusercontent.com/steipete/CodexBar/main/docs/gemini.md), [CodexBar Gemini tests](https://raw.githubusercontent.com/steipete/CodexBar/main/TestsPlugin/GeminiWebPluginTests.swift)
- [TokenYou `gemini.js`](https://github.com/diegoparras/tokenyou/blob/main/src/adapters/gemini.js) + [fixture](https://github.com/diegoparras/tokenyou/blob/main/test/fixtures/gemini-usage.txt)
- [zexadev `tier.go`](https://github.com/zexadev/gemini-web2api-go/blob/main/internal/app/tier.go), [`quota.go`](https://github.com/zexadev/gemini-web2api-go/blob/main/internal/app/quota.go), [`client.go`](https://github.com/zexadev/gemini-web2api-go/blob/main/internal/app/client.go), [`rotate.go`](https://github.com/zexadev/gemini-web2api-go/blob/main/internal/app/rotate.go)
- [Official Gemini Apps limits](https://support.google.com/gemini/answer/16275805?hl=en), [Code Assist individual OAuth deprecation](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals?hl=en), [Gemini CLI #28017](https://github.com/google-gemini/gemini-cli/discussions/28017), [Google Terms](https://policies.google.com/terms?hl=en)

---

## 3. Cursor — existing card `cursor` (phase 1)

**Verdict:** implementable with high confidence using a **`crsr_…` User API key**
exchanged in memory for a ~1h JWT and Connect JSON RPCs on `api2.cursor.sh`.
No SQLite, no browser cookie store. Updates two outdated 2026 assumptions:
`state.vscdb` is not required, and Cursor now has both legacy monthly pools and
new unified weekly memberships.

### Credentials and token exchange

- `CURSOR_API_KEY`: a **User API key** (`crsr_…`, from Dashboard → API Keys at
  `https://cursor.com/dashboard/api`), **not** a Team Admin key (`admin:*` scope —
  exchange rejects admin keys). A User key also permits running agents/managing
  keys, so treat it as a full-strength secret.
- Exchange (do not send `x-cursor-client-*` headers here):

```http
POST https://api2.cursor.sh/auth/exchange_user_api_key
Authorization: Bearer crsr_...
Content-Type: application/json

{}
```

→ `{ accessToken, refreshToken }`. `accessToken` JWT `exp` is ~1h. The returned
`refreshToken` also carries ~1h `exp` and **cannot** be used at `/oauth/token` —
ignore it and re-exchange `CURSOR_API_KEY` instead. Cache `{accessToken, exp}` in
memory keyed by `sha256(apiKey)`; refresh when `exp - now < 5 min` or once after
a `401` from a DashboardService RPC (retry the RPC once, then unavailable).

Secondary cookie auth (Phase 3 fallback or optional `CURSOR_COOKIE` override):
user-pasted `WorkosCursorSessionToken` cookie from `cursor.com/dashboard` (accept
bare value, `WorkosCursorSessionToken=…`, or full Cookie header). Never read
`state.vscdb` or browser cookies.

### Primary requests (`api2.cursor.sh`)

For all `DashboardService` POSTs below:

```text
Authorization: Bearer <accessToken>
Content-Type: application/json
Connect-Protocol-Version: 1
x-cursor-team-id: <teamId>     # optional, only when env CURSOR_TEAM_ID is set
body: {}
```

1. **`GetCurrentPeriodUsage`**:
   `POST https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage`
2. **`GetPlanInfo`**:
   `POST https://api2.cursor.sh/aiserver.v1.DashboardService/GetPlanInfo`

Verified `GetCurrentPeriodUsage` shape:

```json
{
  "billingCycleStart": "1768399334000",
  "billingCycleEnd": "1771077734000",
  "enabled": true,
  "planUsage": {
    "totalSpend": 23222, "includedSpend": 23222, "bonusSpend": 0,
    "remaining": 16778, "limit": 40000,
    "autoPercentUsed": 0, "apiPercentUsed": 46.444, "totalPercentUsed": 15.48
  },
  "spendLimitUsage": { "limitType": "user", "individualLimit": 10000, "individualUsed": 0 }
}
```

- `billingCycleStart` / `billingCycleEnd` are **epoch-ms strings** (tolerate
  numbers or ISO strings — parse helper must handle all three).
- `autoPercentUsed`, `apiPercentUsed`, `totalPercentUsed` are already **0–100
  percent units** (`0.36` means 0.36% — do **not** multiply by 100).
- `limit`, `used` etc. are USD cents, but `planUsage.limit` is **not** the size of
  the Other Models pool — never convert `apiPercentUsed` into dollars via
  `planUsage.limit`.

`GetPlanInfo` returns `planInfo.planName` (`"Pro+"`, `"Max"`/etc.), `isMerged`
(boolean), `planInfo.includedUsagePeriod` (`INCLUDED_USAGE_PERIOD_WEEKLY` /
`MONTHLY`, or numeric `2`/`1`) and `planInfo.includedUsageResetsAt` (epoch-ms
string).

### Plan-shape mapping (never mix legacy and unified)

Declare all of these `optional: true` in `config/cards/cursor.json` (only one
shape set is emitted per account; missing optional windows are hidden):

| Window id | `kind` | `tier` | When emitted | `used_pct` and reset |
|---|---|---|---|---|
| `cursor-models-monthly` (`label: "Cursor Models"`) | `monthly` | `periodic_fixed` | Legacy/non-merged plan with finite `autoPercentUsed` | `autoPercentUsed` (0–100); `resets_at` from `billingCycleEnd` |
| `cursor-api-monthly` (`label: "Other Models"`) | `monthly` | `periodic_fixed` | Legacy/non-merged plan with finite `apiPercentUsed` | `apiPercentUsed` (0–100); `resets_at` from `billingCycleEnd` |
| `cursor-unified-weekly` (`label: "Weekly"`) | `weekly` | `periodic_fixed`, `hours: 168` | Unified / merged plan (`isMerged === true` or `membershipType` in `plus`, `premium`, `super`, `unified_ultra` or starting `unified_`) | `totalPercentUsed` (fallback `autoPercentUsed`); `resets_at` from `planInfo.includedUsageResetsAt` (fallback `GetSandUsageStatus.nextResetTimestampUtc` only when `isUnified === true`) |

- On legacy plans, both monthly rows share `kind: "monthly"`:
  `accountHasHeadroom` treats same-kind pools as alternatives (one pool ≥10%
  free suffices) and `gateBlockedPlanWindows` gates only when no monthly pool
  qualifies; an individually exhausted pool still gets priority 999 from
  `used_pct >= 99`. Add unit tests covering this two-pool headroom behavior so a
  full Other Models pool does not block Cursor Models routing.
- Compute `limit_window_hours` from `billingCycleStart`/`End` (or fixed 168 for
  unified weekly). Do not emit `planUsage.totalPercentUsed` as an extra bar on
  legacy plans (it blends two separate pools).
- **Missing percent fields are never 0%:** if `planUsage` or percent fields are
  absent (`TOKEN_BASED_CONTRACT` / Enterprise) → try cookie `usage-summary`
  fallback below; if still missing → undeclared provider-level placeholder
  **`cursor-usage`**.

### Cookie fallback and credit/overage rows

`GET https://cursor.com/api/usage-summary` with header
`Cookie: WorkosCursorSessionToken=<urlencoded>` (derived cookie from a JWT:
`<userId> = last non-empty '|'-separated JWT sub segment`, cookie value
`encodeURIComponent(`${userId}::${accessToken}`)` — send as **Cookie**, not
`Authorization: Bearer`). Its `billingCycleStart`/`End` here are **ISO strings**
(unlike `api2` ms strings!). Use `individualUsage.overall` or
`teamUsage.pooled` (`used`/`limit` in cents) for Enterprise pooled contracts
that have no `planUsage` percent.

Optional prepaid credit rows (`tier_type: 'metered'`, `kind: "metered"`,
`display: "currency"`, `optional: true`):

- Unified prepaid balance:
  `POST https://api2.cursor.sh/aiserver.v1.DashboardService/GetComplatCreditBalance`
  (spelling verified) → `usdRemainingCents` (cents, omitted when 0) →
  `balance_usd = cents / 100` (`0` when `hasCreditGrants`/`usdRemainingCents`
  present and zero — metered row itself is fine at `$0` only if `backup_enabled`
  is false, but prefer omitting an empty optional purchased row).
- Legacy grants + Stripe wallet: `GetCreditGrantsBalance` → `{ totalCents,
  usedCents }` remaining = `max(0, totalCents - usedCents)` plus negative
  `customerBalance` from `GET https://cursor.com/api/auth/stripe` (cookie auth;
  `customerBalance < 0` is prepaid credit → `abs(customerBalance)/100` USD).
  Sum into one `cursor-credits` metered row (`model_id: "cursor-credits"`) with
  `balance_usd`, `backup_enabled: balance > 0`. Never give prepaid credits a
  monthly `reset_in_seconds` expiry guess.
- On-demand / postpaid spend cap: `GetHardLimit` (`hardLimit` in **USD dollars**,
  `noUsageBasedAllowed` boolean) or `individualUsage.onDemand` in
  `usage-summary` (`used`/`limit` cents). `noUsageBasedAllowed === true` (or
  `onDemand.enabled === false`) means on-demand spending is **off** — an
  unavailable/disabled backup row is fine per declared windows. Do not mark a
  pure `spend_usd` row `backup_enabled: true` expecting `usableBackup` (Phase 0.5).
  Never call `SetHardLimit`.
- `GetSandUsageStatus` (extra Grok Bot weekly pool, `usagePercent` **used**,
  `nextResetTimestampUtc` ISO or ms, `isUnified`) is optional and best-effort —
  omit unless it has a verified non-shared allowance (`hasNonZeroIncludedLimit`
  and not `usesPooledEnterpriseAllowance`). Do not confuse with Grok card's pool.

### Renewal, rate limits, docs updates

- `renewal` on **one** bucket: `{ at: ISO(billingCycleEnd), cycle: "monthly", plan: planInfo.planName, source: "provider_api" }` — on unified plans keep window
  `resets_at` on the weekly reset and `renewal.at` on the monthly billing cycle.
- Poll at normal `SCRAPE_INTERVAL` with ≥120s in-memory cache; on HTTP 429 honor
  `Retry-After`. Documented `api.cursor.com` rate limit (20 req/min default) applies
  to the official Team Admin API (`POST https://api.cursor.com/teams/spend`,
  Basic auth with `admin:*` key), an optional future Teams-admin mode only.
- ToS: Cursor Terms §1.5 includes “scrape”/“extract” restrictions; internal
  RPCs are undocumented. Read-only, low-frequency own-account calls only.
- When implementing, update `config/cards/cursor.json` `notes` (remove
  “console-only” claim), declared windows above, `docs/setup.md`, `.env.example`,
  and the Cursor bullet in `AGENTS.md` (which currently mandates console-only).

Sources:
- [Cursor official API docs](https://cursor.com/docs/api), [Teams Admin API](https://cursor.com/docs/account/teams/admin-api), [Cursor ToS](https://cursor.com/terms-of-service)
- [CodexBar `docs/cursor.md`](https://github.com/steipete/CodexBar/blob/c0ff15c2be760698b3088d19841c4fd9a49d1298/docs/cursor.md), [`CursorStatusProbe.swift`](https://github.com/steipete/CodexBar/blob/c0ff15c2be760698b3088d19841c4fd9a49d1298/Sources/CodexBarCore/Providers/Cursor/CursorStatusProbe.swift), [`CursorStatusProbe+UsageSummary.swift`](https://github.com/steipete/CodexBar/blob/c0ff15c2be760698b3088d19841c4fd9a49d1298/Sources/CodexBarCore/Providers/Cursor/CursorStatusProbe%2BUsageSummary.swift), [`CursorUnifiedUsageStatus.swift`](https://github.com/steipete/CodexBar/blob/c0ff15c2be760698b3088d19841c4fd9a49d1298/Sources/CodexBarCore/Providers/Cursor/CursorUnifiedUsageStatus.swift)
- [OpenUsage `CursorUsageMapper.swift`](https://github.com/robinebers/openusage/blob/c36bce4a1aedcc653fc05c0df09b2ec10f034373/Sources/OpenUsage/Providers/Cursor/CursorUsageMapper.swift), [OpenUsage issue #829](https://github.com/robinebers/openusage/issues/829)
- [oh-my-pi `usage/cursor.ts`](https://github.com/can1357/oh-my-pi/blob/db8cb3c180eff88a54bdfde8e77063020e0d3d4d/packages/ai/src/usage/cursor.ts), [`oauth/cursor.ts`](https://github.com/can1357/oh-my-pi/blob/db8cb3c180eff88a54bdfde8e77063020e0d3d4d/packages/ai/src/registry/oauth/cursor.ts)
- [OmniRoute Cursor API key doc](https://github.com/cheaper-inference/OmniRoute/blob/release/v3.8.55/docs/providers/CURSOR-API-KEY-AND-CLI.md), [lazyagent Cursor limits](https://lazyagent.dev/docs/maintenance/limits), [forum 1h exchange token report](https://forum.cursor.com/t/cached-auth-token-from-exchange-user-api-key-1h-ttl-is-never-refreshed-on-the-run-path/164755)

---

## 4. Windsurf / Devin Desktop — existing card `windsurf` (phase 1)

**Verdict:** implementable with high confidence from a persistent Devin CLI
`windsurf_api_key`. Model current Devin plans, not 2025 prompt credits:
self-serve **Pro** has **daily + weekly** token-budget caps, **Max** has
**weekly only**, and current **Teams** draws from shared prepaid on-demand
credits. Legacy Enterprise can still use monthly prompt/flex credits.

### Credentials

- Primary env `WINDSURF_API_KEY`: value of `windsurf_api_key`
  (`devin-session-token$…`) from Devin CLI `credentials.toml` after running
  official `devin auth login` once (user opens the file and pastes the value into
  `.env`; scraper itself uses the env var and never reads localStorage or SQLite).
  Docs state CLI tokens persist until logout/revocation.
- `DEVIN_ORG_ID`: org slug or internal org id (`org-…` / `org_…`) — find in
  `app.devin.ai` browser URL or `%APPDATA%\devin\config.json` `devin.org_id`.
  Also support numbered `keyedAccounts('WINDSURF_API_KEY')` only if org pairing is
  explicit per account — otherwise keep single env account to avoid mixing orgs.

### Route A (recommended primary): JSON quota endpoint

Path normalization for `orgSegment`:

- Starts with `org/` or `organizations/` → use verbatim (`x-cog-org-id` = inner id
  when `organizations/<id>`).
- Starts with `org_` or `org-` → path segment `organizations/<id>` **and** send
  header `x-cog-org-id: <id>`.
- Otherwise treat as slug → path segment `org/<slug>`.

```http
GET https://app.devin.ai/api/<orgSegment>/billing/quota/usage
Authorization: Bearer <WINDSURF_API_KEY>
x-cog-org-id: <internalOrgId>    # when known
Accept: application/json
```

If only `DEVIN_ORG_ID` is given without knowing whether it is slug vs id, try
`organizations/<id>` then `org/<id>` **on HTTP 404 only** (never retry/fallback on
401/403, never cross-fallback to another org). If `DEVIN_ORG_ID` is omitted and
slug is unknown, return `unavailableBucket("set DEVIN_ORG_ID for Windsurf quota")`.

Verified live response (Pro):

```json
{
  "daily_percentage": 2,
  "weekly_percentage": 1,
  "daily_reset_at": "2026-09-14T00:00:00-08:00",
  "weekly_reset_at": "2026-09-20T00:00:00-08:00",
  "hide_daily_quota": false,
  "has_quota_allocation": true,
  "is_quota_plan": true,
  "overage_balance": 10
}
```

Mapping (`periodic_fixed` rows, percent units **already used %** — verified by
Pulse cross-check against app 98% remaining = 2% endpoint value):

| Condition | Bucket | Fields |
|---|---|---|
| `is_quota_plan === true` and `has_quota_allocation !== false` and `hide_daily_quota !== true` | `windsurf-daily` (`kind: "daily"`, `hours: 24`, `label: "Daily"`) | `used_pct = daily_percentage`, `resets_at = daily_reset_at`, `reset_in_seconds` from timestamp |
| Same and `hide_weekly_quota !== true` | `windsurf-weekly` (`kind: "weekly"`, `hours: 168`, `label: "Weekly"`) | `used_pct = weekly_percentage`, `resets_at = weekly_reset_at` |
| `hide_daily_quota === true` (Max) or `hide_weekly_quota === true` | omit that optional window | Plan genuinely lacks cap |
| `daily_percentage` missing/invalid on a plan where `hide_daily_quota !== true` | `unavailableBucket` with `model_id: "windsurf-daily"` | Never emit 0% on parse failure |
| `is_quota_plan === false` or `has_quota_allocation === false` | No included plan windows; still emit positive `windsurf-overage` metered row below, or an undeclared placeholder **`windsurf-quota`** if nothing else is valid | Never emit 0%-used plan bars |

- Parse `daily_percentage`/`weekly_percentage` from number or numeric string;
  validate finite 0–100+ (clamp only tiny float overshoot `100.000…`, reject
  negative/NaN). Accept ISO strings (with timezone offset — do not assume local
  midnight) or epoch s/ms numbers for `*_reset_at`. Drop or mark unavailable a
  window whose reset is already in the past.
- Pro daily and weekly share distinct kinds `daily` and `weekly`, so existing
  `accountHasHeadroom` stacks them correctly.
- `overage_balance` (**USD dollars**, `10` = `$10`) else `overage_balance_cents /
  100` (Paseo schema field): emit optional metered row `windsurf-overage` with
  `balance_usd`, `window_label: "On-demand credits"`, `notes: "Rolls over; spent
  after included quota"`, `backup_enabled: balance > 0`. Purchased/on-demand USD
  credits roll over and do **not** expire monthly — no monthly reset timestamp.

Declare in `config/cards/windsurf.json` with `optional: true`:
`windsurf-daily` (`kind: "daily"`, `hours: 24`), `windsurf-weekly` (`kind: "weekly"`,
`hours: 168`), `windsurf-monthly-credits` (`kind: "monthly"`, legacy only), and
`windsurf-overage` (`kind: "metered"`, `tier: "metered"`, `display: "currency"`).
Update `notes` (currently says only “Credit-based plans”) and `url`
(`https://app.devin.ai/` or keep `https://windsurf.com/profile` — verify which
console shows quotas live; `windsurf.com/_backend` remained live in probes).

### Route B (`server.codeium.com` Connect JSON): legacy credits, plan name, `planEnd` renewal

Use only for `planEnd` renewal, legacy `BILLING_STRATEGY_CREDITS` windows, and
cross-checking overage balances — **Route A is the sole source of daily/weekly
plan windows in MVP**, avoiding competing `dailyQuotaRemainingPercent` semantics.
Do not mask Route A 401 by presenting a stale Route B cache.

```http
POST https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus
Content-Type: application/json
Connect-Protocol-Version: 1
Accept: application/json

{
  "metadata": {
    "apiKey": "<WINDSURF_API_KEY>",
    "ideName": "devin",
    "ideVersion": "1.108.2",
    "extensionName": "devin",
    "extensionVersion": "1.108.2",
    "locale": "en"
  }
}
```

- Token goes in body `metadata.apiKey` (no `Authorization` header). Cap body read
  at 1 MiB (model configs make response ~167 KB). Hardcode
  `https://server.codeium.com` — only allow custom enterprise hosts over `https:`
  with explicit env opt-in, never from unvalidated response fields.
- Read `planInfo` from top-level `payload.planInfo` first (authoritative per
  oh-my-pi), fallback `planStatus.planInfo`. Key fields:
  `billingStrategy` (`BILLING_STRATEGY_QUOTA` / `_CREDITS` / `_ACU`),
  `planName`, `hideDailyQuota`, `hideWeeklyQuota`.
- `planStatus.dailyQuotaRemainingPercent` / `weeklyQuotaRemainingPercent` are
  **REMAINING** percent (`used_pct = clamp(100 - r, 0, 100)`) — inverse of Route A.
  Proto3 JSON omits `0`, so treat omitted percent as 0 remaining (`used_pct = 100`)
  **only** when that specific window's `dailyQuotaResetAtUnix` /
  `weeklyQuotaResetAtUnix` (int64 epoch-second string) is present and in the
  future. Do not copy openusage-windows' bug that mixes `dailyQuotaRemainingPercent`
  into weekly and labels it used.
- `planStatus.overageBalanceMicros` (int64 string) → `Number(v) / 1_000_000` USD
  (cross-check against Route A `overage_balance` on live fixture; both must use
  consistent scale).
- Legacy credit strategy (`BILLING_STRATEGY_CREDITS`): window
  `windsurf-monthly-credits` `used_pct = usedPromptCredits / monthlyPromptCredits
  * 100` when `monthlyPromptCredits > 0` (fields `usedPromptCredits`,
  `usedFlowCredits`, `availablePromptCredits` in `planStatus`, monthly grants in
  `planInfo`). Percent ratio is unit-invariant; absolute credit display has a
  known factor-100 discrepancy between sources (`/100` in PaceBar vs raw in
  oh-my-pi), so put raw numbers in `limit_label` only after one live check.
  `planEnd` (RFC3339 Timestamp string) → `resets_at` and
  `renewal: { at: planEnd, cycle: "monthly", plan: planName, source: "provider_api" }`.
  Negative `availablePromptCredits` (`-1`) means unlimited/N/A — never treat as
  -1 credits or 100% used.
- Legacy `windsurf.com/_backend/.../GetPlanStatus` protobuf route (CodexBar) is
  deferred: Connect JSON + CLI token avoids protobuf dependency and 4 localStorage
  tokens.

Risks/fallback: 401/403 → `run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)`;
429 → respect `Retry-After` (Phase 0.1) → unavailable; never call write RPCs.
Cognition Platform Terms §2.3/2.4 restrict reverse engineering of software
components and reserve suspension — own-account read-only polling only.

Sources:
- [Official Devin quota docs](https://docs.devin.ai/desktop/accounts/quota), [plans & usage](https://docs.devin.ai/desktop/accounts/usage), [self-serve billing](https://docs.devin.ai/admin/billing/self-serve), [Devin CLI Windsurf auth](https://docs.devin.ai/cli/enterprise/windsurf-auth)
- [Pulse `Docs/providers/devin.md`](https://github.com/guanbear/Pulse-codex-reset/blob/3d16a3d1b3abdcaac82baee8d67f29a75b6b71ac/Docs/providers/devin.md), [`DevinUsageService.swift`](https://github.com/guanbear/Pulse-codex-reset/blob/3d16a3d1b3abdcaac82baee8d67f29a75b6b71ac/Sources/Pulse/Providers/DevinUsageService.swift)
- [Paseo `server/usage.ts`](https://github.com/ryosuz/paseo-devin-usage/blob/983e347ac7ebd8997271e5399c0e48b60048e585/server/usage.ts), [openusage-windows `plugin.js`](https://github.com/mesomya/openusage-windows/blob/971f4ba68870218a302191d2760abb552c274709/plugins/devin/plugin.js) and [doc](https://github.com/mesomya/openusage-windows/blob/971f4ba68870218a302191d2760abb552c274709/docs/providers/devin.md)
- [quota-axi `devin.ts`](https://github.com/zaphodis42/quota-axi/blob/d9f6cdc9f3cbdc3edd1cc076706e19c317b288a9/src/providers/devin.ts), [oh-my-pi `usage/devin.ts`](https://github.com/can1357/oh-my-pi/blob/db8cb3c180eff88a54bdfde8e77063020e0d3d4d/packages/ai/src/usage/devin.ts) and [`.proto` files](https://github.com/can1357/oh-my-pi/tree/db8cb3c180eff88a54bdfde8e77063020e0d3d4d/packages/ai/src/providers/devin/proto/exa)
- [Cognition Platform Terms](https://cognition.com/legal/platform-terms-of-service)

---

## 5. Kiro — existing card `kiro` (phase 1 for API key; phase 4 optional OAuth fallback)

**Verdict:** `KIRO_API_KEY` (`ksk_…`, official user-generated API key) is clean,
long-lived, revocable and returns real monthly credit usage and overage config
(high confidence on contract and fixtures). Avoid spawning `kiro-cli chat` for
quota (writes session files and V3 `/usage` prompt bug #4853).

### Credentials

- Phase 1: `KIRO_API_KEY` env (`ksk_…`) created by the user at
  `https://app.kiro.dev` → API Keys. Only paid plans (Pro / Pro+ / Pro Max /
  Power) can create API keys per official docs; Free users need OAuth fallback.
- Phase 4 optional OAuth fallback (do **not** build first):
  - `kiro-cli` SQLite at `$KIRO_DATA_DIR/data.sqlite3` or
    `%APPDATA%\kiro-cli\data.sqlite3` (Windows path derived from `directories`
    crate `data_dir()`, **unverified live**; CodexBar only hardcodes mac/Linux
    paths). Open **read-only** (`SQLITE_OPEN_READONLY`, `busy_timeout` ~250ms) —
    requires a SQLite reader dependency, which this repo currently does not have.
    Given the repo's zero-SQLite-driver dependency footprint, prefer instructing
    Free-plan users to upgrade or paste a short-lived token env var over adding a
    native SQLite package. Document this trade-off before adding it.
  - Table `auth_kv`: keys `kirocli:odic:token` (Builder ID/IDC:
    `{access_token, refresh_token, expires_at, region}`) and
    `kirocli:social:token` (`{access_token, refresh_token, expires_at,
    profile_arn}`); profile row in `state` key `api.codewhisperer.profile`
    (`{arn}`). Choose the non-expired newest session; never write or refresh
    tokens from LLMQuota.
  - Kiro IDE plain JSON `%USERPROFILE%\.aws\sso\cache\kiro-auth-token.json`
    (`accessToken`, `expiresAt` ISO, `profileArn`) is an official token cache and
    can be read read-only as an opt-in fallback if present.

### Primary request (`AmazonCodeWhispererService.GetUsageLimits`)

For `KIRO_API_KEY`:

```http
POST https://q.us-east-1.amazonaws.com/
Content-Type: application/x-amz-json-1.0
X-Amz-Target: AmazonCodeWhispererService.GetUsageLimits
Authorization: Bearer ksk_...
tokentype: API_KEY

{"origin":"AI_EDITOR","resourceType":"AGENTIC_REQUEST"}
```

(`codewhisperer.us-east-1.amazonaws.com` is also verified for OAuth clients;
`api-key` on Frankfurt `q.eu-central-1.amazonaws.com` is unverified — use
`us-east-1` for API keys.) For future OAuth tokens: derive region from
`profileArn` (`arn:aws:codewhisperer:<region>:…:profile/…`), allowlist
`q.<region>.amazonaws.com` / `codewhisperer.<region>.amazonaws.com` (fail closed
on unknown region so a bearer is never sent to a mismatched host), and body
`{"profileArn": "<arn>"}` (or `{}` for Builder ID without profile ARN). Reads
consume no credits. Never send the API key to an arbitrary host.

### Verified response → buckets

```json
{
  "daysUntilReset": 0,
  "nextDateReset": 1788220800,
  "overageConfiguration": { "overageStatus": "ENABLED" },
  "subscriptionInfo": { "subscriptionTitle": "KIRO POWER", "type": "Q_DEVELOPER_STANDALONE_POWER", "overageCapability": "OVERAGE_CAPABLE" },
  "usageBreakdownList": [{
    "resourceType": "CREDIT", "displayName": "Credit", "unit": "INVOCATIONS", "currency": "USD",
    "usageLimit": 10000, "usageLimitWithPrecision": 10000.0,
    "currentUsage": 13603, "currentUsageWithPrecision": 13603.49,
    "currentOverages": 3603, "currentOveragesWithPrecision": 3603.49,
    "overageCap": 10000, "overageCapWithPrecision": 10000.0,
    "overageRate": 0.04, "overageCharges": 144.139711109352,
    "nextDateReset": 1788220800,
    "bonuses": [], "overageCredits": []
  }]
}
```

- Require exactly one `usageBreakdownList[]` entry with `resourceType === "CREDIT"`.
- Prefer `*WithPrecision` fields falling back to integer fields (both verified).
  Compute **plan-only** consumption excluding overage:
  `totalUsed = currentUsageWithPrecision ?? currentUsage`,
  `overageUsed = currentOveragesWithPrecision ?? currentOverages ?? 0`,
  `planUsed = totalUsed - overageUsed`,
  `planLimit = usageLimitWithPrecision ?? usageLimit`.
  Validate finite numbers, `planLimit > 0`, `planUsed >= 0`; reject `planUsed >
  planLimit` to UNAVAILABLE unless `bonuses` is non-empty (bonus spend can be
  folded into `currentUsage` — if `bonuses` non-empty and `planUsed > planLimit`,
  clamp reported bar to `100` with `limit_label` noting bonus usage only after
  verifying on a live bonus fixture; otherwise return unavailable). In the
  fixture `13603.49 - 3603.49 = 10000` exactly.
- Window `kiro-monthly` (`kind: "monthly"`, `tier: "periodic_fixed"`, label
  `"Monthly credits"`, non-optional): `used_pct = roundPct(100 * planUsed / planLimit)`,
  `limit_label` e.g. `` `${planUsed} / ${planLimit} credits · ${subscriptionTitle}` ``.
  Official monthly allowances: Free 50, Pro 1,000, Pro+ 2,000, Pro Max 5,000,
  Power 10,000 — use only for sanity context, never to synthesize a missing
  `planLimit`.
- `nextDateReset` (breakdown-level first, fallback root) is Unix **seconds**
  (may serialize as `1.7882208E9`): validate in `1e9..4.1e9` then ×1000 →
  `resets_at`, `reset_in_seconds`. Never treat `nextDateReset` as milliseconds.
- `renewal` on `kiro-monthly`: `{ at: resets_at, cycle: "monthly", plan: subscriptionTitle, source: "provider_api" }` (`nextDateReset` is the plan credit reset /
  next billing boundary — official billing docs confirm plan credits renew on
  the billing cycle; do not hardcode day 1 for grandfathered accounts).
- `bonuses[]` (`displayName`, `currentUsage`/`WithPrecision`,
  `usageLimit`/`WithPrecision`, `expiresAt` Unix seconds): put summary in `notes`
  only — bonus packs have independent expiries (often ~12-month rollover), not
  monthly resets. (`freeTrialUsage` exists in IDE cache, not verified in the API
  fixture — parse defensively only if observed live.)
- Overage info row `kiro-overage` (`optional: true`, `kind: "metered"`,
  `tier: "metered"`, `display: "currency"`): emit `spend_usd = overageCharges`
  when finite and `>= 0`, `limit_label` describing `overageCap` and
  `overageRate` ($/credit) and `notes` whether `overageStatus` is `ENABLED` or
  `DISABLED`. Leave `backup_enabled` **unset** (postpaid cap — Phase 0.5).
- Missing/invalid CREDIT breakdown or provider-level failure → one undeclared
  `unavailableBucket` id **`kiro-usage`** with reason (`set KIRO_API_KEY from app.kiro.dev API Keys`,
  `Kiro key rejected (HTTP 401/403)`, `HTTP 429`, timeout, or schema mismatch).
- Update `kiro.json` `notes` and `url` (`https://app.kiro.dev` / usage console
  URL verified live during implementation), keep `shown: false` by default.

Sources:
- [CodexBar `KiroUsageLimitsAPI.swift`](https://github.com/steipete/CodexBar/blob/main/Sources/CodexBarCore/Providers/Kiro/KiroUsageLimitsAPI.swift), [live fixture tests](https://github.com/steipete/CodexBar/blob/main/Tests/CodexBarTests/KiroUsageLimitsAPITests.swift), [`docs/kiro.md`](https://github.com/steipete/CodexBar/blob/main/docs/kiro.md)
- [hive issue #8726](https://github.com/hivecommons/hive/issues/8726) (`tokentype: API_KEY` and body verified), [winusage `docs/providers/kiro.md`](https://github.com/abuhanna/winusage/blob/main/docs/providers/kiro.md), [ai-usagebar `db.rs`/`vendor-endpoints.md`](https://github.com/akitaonrails/ai-usagebar/blob/main/docs/vendor-endpoints.md)
- Official docs: [billing](https://kiro.dev/docs/billing.md), [add-on credits](https://kiro.dev/docs/billing/add-on-credits.md), [authentication / API keys](https://kiro.dev/docs/getting-started/authentication.md), [CLI headless](https://kiro.dev/docs/cli/headless.md), [slash commands `/usage`](https://kiro.dev/docs/reference/slash-commands.md), [CLI V3 `/usage` bug #4853](https://github.com/steipete/CodexBar/issues/4853)

---

## 6. Perplexity — existing card `perplexity` (phase 4, requires Phase 0 `info_only` count rows)

**Verdict:** query limits are exposed via a read-only endpoint, but response
gives **only remaining counts — no total denominators and no reset timestamps**.
Cloudflare Bot Management frequently blocks non-browser TLS fingerprints.
Reliability for unattended scraping: **medium-low (~50–60%)**. Never fabricate a
plan denominator or infer `used_pct` from “highest `remaining_*` ever seen”
(Perplexity changes caps dynamically; extensions that do that drift).

### Credentials and requests

Env:
- `PERPLEXITY_SESSION_TOKEN` (session JWT value, usually `eyJ…`, sent as
  `Authorization: Bearer <token>`), or
- `PERPLEXITY_COOKIE` (full Cookie header pasted by user — include
  `__Secure-next-auth.session-token` / `__Secure-authjs.session-token`, or
  `next-auth.session-token`/`authjs.session-token`, and any `.0`/`.1` chunks in
  order, plus `cf_clearance` if copied from the same browser). Optional
  `PERPLEXITY_USER_AGENT` to pair with a copied `cf_clearance` UA.

1. Query limits:
   ```http
   GET https://www.perplexity.ai/rest/rate-limit/all
   Authorization: Bearer <PERPLEXITY_SESSION_TOKEN>   # OR Cookie: <PERPLEXITY_COOKIE>
   Accept: application/json
   Origin: https://www.perplexity.ai
   Referer: https://www.perplexity.ai/
   X-App-ApiVersion: 2.18
   X-App-ApiClient: default
   User-Agent: <realistic Chrome UA or PERPLEXITY_USER_AGENT>
   ```
   (`Bearer <JWT>` verified working on `/rest/...` in UsagePal and `pi-perplexity`.)
2. Optional plan label:
   `GET https://www.perplexity.ai/api/user` → `subscription_tier` (`"pro"`/`"max"`
   per UsagePal; field values unverified live). Do **not** trust
   `/rest/user/settings` `subscription_tier` — fixture had `"yearly"` (billing
   interval) there. Put plan string in `limit_label`/`notes` only when recognized.
3. Optional credit pool (`Computer` / Max / purchased credits — separate from
   search query quotas):
   `GET https://www.perplexity.ai/rest/billing/credits?version=2.18&source=default`
   with `Origin: https://www.perplexity.ai`, `Referer: https://www.perplexity.ai/account/usage`.

### Verified `/rest/rate-limit/all` fields and mapping

```json
{
  "remaining_pro": 600,
  "remaining_research": 10,
  "remaining_labs": 25,
  "remaining_agentic_research": 0,
  "model_specific_limits": { "gpt-5.2": { "remaining": 50 } },
  "free_queries": { "available": true, "remaining_detail": { "kind": "exact", "remaining": 10 } }
}
```

- Map verified numeric `remaining_*` fields to **`info_only` count rows**
  (Phase 0.3: no `%` bar, neutral chip, never in `next_pick` or `usableBackup`):
  - `perplexity-pro` ← `remaining_pro` (label `"Pro Search"`, `limit_label` plan
    name if verified; `balance_count = remaining_pro`, `balance_unit_label: "queries"`).
  - `perplexity-research` ← `remaining_research` (label `"Deep Research"`).
  - Optional (`optional: true`, only emitted when field present): `perplexity-labs`
    ← `remaining_labs`, `perplexity-agentic` ← `remaining_agentic_research`.
- Because `info_only` rows cannot win `next_pick` and have no denominator, a
  Perplexity card showing only `info_only` rows renders informative counts with
  the neutral `'info'` status from Phase 0.3 — never misleading green
  `available` capacity and never `summary.unavailable` alerts.
  Declare `perplexity-pro`, `perplexity-research`, `perplexity-labs` and
  `perplexity-agentic` in `config/cards/perplexity.json` all with `optional: true`
  (plan-dependent fields omitted cleanly); when neither `remaining_pro` nor
  `remaining_research` is a valid finite count, return the undeclared placeholder
  **`perplexity-usage`** so no phantom optional rows appear. Also declare an
  optional `perplexity-credits` metered currency row only if Phase 0 credit-unit
  verification passes.
- **Reset semantics:** Perplexity uses rolling limits (official help: Pro Search
  weekly average-use limits, Research monthly rolling limits; not fixed UTC
  midnight). Omit reset display — with `info_only` rows there is no countdown bar.
  Never put `reset_in_seconds: 0` on a non-`info_only` plan row here.
- Credit pool response fields: `balance_cents`, `renewal_date_ts` (Unix sec),
  `total_usage_cents`, `current_period_purchased_cents`, `credit_grants[]`
  (`type`, `amount_cents`, `expires_at_ts`), `meter_usage[]`, `spending_limit_cents`,
  `auto_topup_enabled`. HTTP 404 with `{"detail":{"error_code":"no_ubb_customer"}}`
  is **normal** for accounts without usage-based credit billing → omit optional
  credit row (`perplexity-credits`), never report auth failure. **Unit caveat:**
  sources conflict on whether `balance_cents` equals USD cents vs Computer
  credit units (`$1 = 100` credits makes 10,000 credits coincide with 10,000¢).
  Until verified against the dashboard live, display raw value in `limit_label`
  or do not emit `balance_usd` — never label an unverified unit as USD.
- Do **not** emit Perplexity developer `pplx-…` API balance on this card:
  `pplx-` keys have no balance endpoint; console group balance
  (`console.perplexity.ai/rest/pplx-api/v2/groups` → `groups/{id}` →
  `customerInfo.balance` USD) requires a console web session and is out of scope.
- Never call `/rest/sse/perplexity_ask` to “probe” limits (creates threads and
  burns quota). On 401/403/429: fail to `unavailableBucket`, no retry storm.
- Cloudflare detection: if status 403 or header `cf-mitigated: challenge` or
  response is HTML (`<html` / `Just a moment`), return undeclared provider-level
  placeholder **`perplexity-usage`** with reason `"Perplexity Cloudflare challenge — paste a fresh session cookie or retry later"`.
  Plain Node `fetch` may be challenged more often than Chrome-impersonating
  clients (`curl_cffi`). Repo rule for Claude forbids Node `fetch` specifically
  because plain `curl` works for `claude.ai`; for Perplexity test stock `curl`
  first — do **not** add a browser-TLS-impersonation dependency or Cloudflare
  bypass solver in this phase.

Sources:
- [`perplexity-web-mcp` `rate_limits.py`](https://github.com/devdotbo/perplexity-web-mcp/blob/main/src/perplexity_web_mcp/rate_limits.py), [fixtures](https://github.com/devdotbo/perplexity-web-mcp/blob/main/tests/test_rate_limits.py)
- [CodexBar `perplexity.js`](https://github.com/steipete/CodexBar/blob/main/Sources/CodexBarCore/Resources/Plugins/perplexity.js), [docs](https://github.com/steipete/CodexBar/blob/main/docs/perplexity.md)
- [UsagePal `perplexity/plugin.js`](https://github.com/Halloweedev/usagepal/blob/main/plugins/perplexity/plugin.js), [pi-perplexity `browser.ts`](https://github.com/ivanrvpereira/pi-perplexity/blob/main/src/auth/browser.ts)
- [TokenHound Perplexity spec](https://github.com/dougcunha/TokenHound/blob/main/docs/specs/08-PROVIDER-PERPLEXITY.md), [codenotch `PerplexityUsage.swift`](https://github.com/vinzdg/codenotch/blob/main/Sources/Providers/PerplexityUsage.swift), [TokenYou `perplexity.js`](https://github.com/diegoparras/tokenyou/blob/main/src/adapters/perplexity.js)
- [Plan limits/reset summary with official help links](https://aiplantracker.com/limits/perplexity/)

---

## 7. Trae — existing card `trae` (phase 3)

**Verdict:** private ByteDance Cloud-IDE entitlement endpoints return real usage
without sending a prompt. International uses **USD dollar allowances**; CN uses
**credits** and supports a cookie-to-token exchange that does not rotate the
cookie. Treat International (`trae.ai`) and CN (`trae.cn`) as separate regions
that must never fall back across each other. Confidence: ~80% International,
~90% CN cookie route (none live-verified by us — neither IDE is installed here).

### Credentials & region config

Env:
- `TRAE_REGION`: `"intl"` or `"cn"` (default `"intl"`). Never retry a token
  against the other region's host (cross-region JWTs produce 401 `code: 4014`).
- International / JWT route: `TRAE_ACCESS_TOKEN` (IDE JWT `eyJ…`), optional
  `TRAE_DEVICE_ID` (send as `x-device-id` / `X-Device-Id` if set — some endpoints
  return `401 code 4014` without an IDE-registered device id).
- CN cookie route (recommended for CN): `TRAE_COOKIE` — user copies Cookie header
  from a signed-in `api.trae.cn` dashboard request (`.trae.cn` parent cookies;
  Local Storage `Cloud-IDE-Token` is NOT accepted by `GetUserToken`).

Do **not** decode Trae's obfuscated AES `storage.json` blobs
(`iCubeAuthInfo://icube.cloudide`) and do **not** implement device-proof signing
or `ExchangeToken` refresh (rotates/spends refresh token and signs out IDE).
For CN users, a user override `data/cards/trae.json` can set `url` to
`https://www.trae.cn` (shipped default `url` stays `https://www.trae.ai/`).

### International route (`TRAE_REGION=intl`, env `TRAE_ACCESS_TOKEN`)

Endpoint by account region:
- SG/global: `POST https://api-sg-central.trae.ai/trae/api/v1/pay/user_current_entitlement_list`
- US accounts (`TRAE_API_REGION` / explicit region hint `US` — verify from JWT or
  user config; allowlist both `api-sg-central.trae.ai` and `api-us-east.trae.ai`
  only): `POST https://api-us-east.trae.ai/trae/api/v1/pay/user_current_entitlement_list`
  (`api.trae.ai/trae/api/v2/pay/ide_user_ent_usage` with `X-User-Region: GLOBAL` is
  an unverified alternative — do not mix into primary without live capture).

Headers and body:

```text
Content-Type: application/json
Accept: application/json
Authorization: Cloud-IDE-JWT <jwt>       # literal scheme, NOT Bearer
X-Cloudide-Token: <jwt>
x-ide-token: <jwt>
x-app-id: 6eefa01c-1036-4c7e-9ca5-d891f63bfcd8
x-app-version: 3.5.51
x-ide-version: 3.5.51
x-device-id: <TRAE_DEVICE_ID>            # omit key entirely when env unset
body: {}
```

Response mapping (`user_entitlement_pack_list[]`, also tolerate
`data.user_entitlement_pack_list`):
- Pick the active subscription pack(s) carrying `entitlement_base_info.quota` or
  `usage` (skip packs with no numeric limits; plan label from pack `display_desc`
  or `entitlement_base_info.display_desc` — not `package_name`).
- Fields:
  - `entitlement_base_info.quota.basic_usage_limit` (USD limit),
    `bonus_usage_limit` (bonus USD limit), `start_time`, `end_time` (sec or ms —
    normalize `< 1e12` → seconds × 1000).
  - `usage.basic_usage_amount` (USD used), `bonus_usage_amount` (USD used).
- Emit ONE combined window **`trae-usage`** (`kind: "monthly"`,
  `tier: "periodic_fixed"`, `label: "Monthly Dollar Usage"`, declared
  `optional: true` — see failure rule below):
  - `total = basic_usage_limit + (bonus_usage_limit || 0)`,
    `used = (basic_usage_amount || 0) + (bonus_usage_amount || 0)` (treat omitted
    `usage` amounts as 0 only when `limit > 0` and pack is active; never omit
    `limit`).
  - `total > 0` required; `used_pct = roundPct(100 * used / total)`.
  - Put the split in `limit_label` so bonus exhaustion is still visible:
    `$X.XX of $Y.YY used (basic $a/$A, bonus $b/$B)` (keep within 120 chars).
  - `resets_at` from `entitlement_base_info.end_time` normalized; compute
    `limit_window_hours` from `start_time`→`end_time` when both valid.
  - Combining into one row avoids ambiguous `accountHasHeadroom` kind semantics
    for basic vs bonus (consumption order between basic and bonus is unverified
    in source — verify live later before splitting into two gated windows).
  - `renewal` on `trae-usage`: `{ at: ISO(endMs), cycle: "monthly", plan: display_desc, source: "provider_api" }`.

### CN cookie route (`TRAE_REGION=cn`, env `TRAE_COOKIE`) — recommended

1. Exchange cookie for a short-lived JWT **in memory only** (does not rotate
   cookie):

   ```http
   POST https://api.trae.cn/cloudide/api/v3/common/GetUserToken
   Cookie: <TRAE_COOKIE>
   Content-Type: application/json
   Origin: https://www.trae.cn
   Referer: https://www.trae.cn/

   {}
   ```

   Response `Result.Token` (string JWT). Discard on failure; never persist or log.
2. Fetch entitlements:

   ```http
   POST https://api.trae.cn/trae/api/v2/pay/user_current_entitlement_list
   Authorization: Cloud-IDE-JWT <Result.Token>
   Cookie: <TRAE_COOKIE>
   Content-Type: application/json
   Origin: https://www.trae.cn
   Referer: https://www.trae.cn/

   {"require_usage": true, "full_data": true}
   ```

   - Verify `is_credits_billing === true` for credit parsing. Use authoritative
     aggregate `usage_summary.total_amount` and `usage_summary.consumed_amount`:
     `total = total_amount`, `used = consumed_amount`, require finite `total > 0`
     and `used >= 0`, `used_pct = roundPct(100 * used / total)`.
   - Emit **`trae-usage`** (`kind: "monthly"` or `"other"` — use `"monthly"` only
     if billing cycle confirmed monthly from `display_desc`/plan; otherwise use
     `kind: "other"` with `limit_window_hours` omitted and label `"Plan credits"`,
     `tier: "periodic_fixed"`), `capacity.reset_unknown: true` (**Phase 0.4 — never
     pass 0 reset without the flag** and never infer `resets_at` from bonus pack
     expiries). `limit_label` `` `${used} / ${total} credits` ``, `notes` plan
     label from active `user_entitlement_pack_list[]` entries where
     `group_type === 0` and (`status` undefined or `1`), reading `display_desc`.
   - If aggregate fields are absent but packs are valid, Phase 3 fallback can sum
     active non-expired packs from `user_entitlement_pack_list[]` (checking
     `entitlement_base_info.quota.credits_limit` or
     `product_extra.subscription_extra.quota.credits_limit`, `usage.credits_amount`,
     `end_time`/`expire_time` normalized): skip `limit === 0` packs (feature
     toggles), treat `limit === -1` on any active pack as unlimited (emit an
     `info_only` unlimited note row via Phase 0.3, not 0% quota), sum finite
     positive `limit` and `used` (`limit_label` sum), still `reset_unknown: true`.
     Do not mix USD (`is_dollar_usage_billing === true`) with credits — if flag is
     true on packs, treat amounts as USD and label accordingly.

### CN JWT fallback (`TRAE_ACCESS_TOKEN` without cookie) — optional

`POST https://api.trae.cn/trae/api/v2/pay/ide_user_ent_usage` with headers
`Authorization: Cloud-IDE-JWT <jwt>`, `X-User-Region: CN`,
`X-Device-Id: <TRAE_DEVICE_ID>` (if set), `Content-Type: application/json`,
body `{"require_usage": true, "req_source": 2}` (`require_usage: true` is
essential — without it `usage` amounts can be omitted and look like 0 used!).
Same pack fields (`credits_limit`/`credits_amount` on v2; v1
`/trae/api/v1/pay/ide_user_ent_usage` returns `basic_usage_*`). Prefer Route A
cookie exchange because JWT route frequently needs device id (`4014`).

### Enterprise guard, renewal and failure handling

- Enterprise seats: `api.enterprise.trae.cn` 404s on these paths and personal
  `api.trae.cn` returns the user's personal free pack. Decode JWT payload
  `data` claim locally (base64url JSON, **no signature trust needed** for local
  guard but never log JWT): if `data.tob_tenant_id` or `data.tenant_id` starts
  with `tob` → return `unavailableBucket("Trae enterprise seat quota is not exposed by consumer endpoints")`.
- CN `product_type` enum conflicts across sources — use `display_desc` string
  for plan labels. `code === 1001` or HTTP 401/403 → expired session (re-paste
  `TRAE_COOKIE` / `TRAE_ACCESS_TOKEN`); `4014` → missing/invalid device id or
  cross-region token; `4008`/`4011` in body → rate/quota block (back off, do not
  retry in tight loop). HTTP 429 honor `Retry-After`.
- Failure windows: declare `trae-usage` `optional: true`. On total failure
  return one undeclared placeholder **`trae-entitlements`** (id deliberately
  different from the declared `trae-usage` so `reconcileCardWindows` passes the
  placeholder alone per Phase 0.2). If the combined denominator is malformed on
  an otherwise healthy entitlement response, emit `unavailableBucket` with
  `model_id: "trae-usage"` and `unavailable: true` so the card explains the parse
  failure on its declared row.
- Official Global plan pricing page lists Dollar Usage tiers (`$8 / $20 / $60 /
  $200` monthly tier prices) — never use tier names/prices to fabricate a missing
  `quota` denominator.

Sources:
- [magpie Trae plugin `index.mjs`](https://github.com/magpie-community/plugins/blob/main/packages/trae/index.mjs) (Global `dollarUsageOf`, hosts, headers, `ExchangeToken` rotation warning)
- [CodexBar `traecn.js`](https://github.com/steipete/CodexBar/blob/main/Sources/CodexBarCore/Resources/Plugins/traecn.js) and [docs](https://github.com/steipete/CodexBar/blob/main/docs/traecn.md)
- [token-monitor Trae `limits.js`](https://github.com/Javis603/token-monitor/blob/main/src/shared/providers/trae/limits.js) and `docs/providers/trae.md`
- [deepseek-harness-trae `quota.ts`](https://github.com/Fleey/deepseek-harness-trae/blob/main/src/trae/quota.ts), [HitMargin `ai-proxy` Trae login](https://github.com/HitMargin/ai-proxy/blob/main/.tmp-trae-login.ts)
- [Official Trae global plans](https://docs.trae.ai/ide/new-plans-and-billing), [pricing](https://www.trae.ai/pricing)

---

## 8. Ollama — keep local `ollama` honest; **new `ollama-cloud`** card for quotas (phase 1 cloud, phase 4 local info row)

**Verdict:** local Ollama has **no subscription quota** — do not draw bars on
the local `ollama` card. Ollama Cloud **now has an official, documented JSON
balance API** (`GET /api/balance`) plus `/api/usage` (historical usage, not
remaining quota) and local daemon cloud-proxy routes that sign with the local
daemon's machine key.

### 8A. Local Ollama (`config/cards/ollama.json`, stays `shown: false` until local info mode)

Verified on local daemon (`OLLAMA_HOST`, default `127.0.0.1:11434`):

- `GET /api/version` → `{"version":"..."}`; `GET /` text `Ollama is running`.
- `GET /api/tags` → `{"models":[{name, model, modified_at, size, digest, details, capabilities}]}` (installed models).
- `GET /api/ps` → `{"models":[{name, model, size, size_vram, context_length, expires_at, ...}]}` (`size` = loaded footprint bytes, `size_vram` = VRAM bytes, `expires_at` = keep-alive unload). Does **not** expose total GPU VRAM, free VRAM, GPU util or queue depth.
- Local queue overload returns **HTTP 503** `server busy, please try again. maximum pending requests exceeded` (never 429 quota). No local usage history DB and no `/metrics` Prometheus route; local `server.log` GIN lines lack model/token counts and runner timing lines are interleaved — do not feed local Ollama into `usage_pulse` from log scraping.
- `OLLAMA_HOST` normalization (mirror `envconfig`): bare `host` → `http://host:11434`; `http://host` without port defaults to port `80` (surprising upstream behavior — test); rewrite `0.0.0.0` / `::` to `127.0.0.1` for client connections. **Never** send `OLLAMA_API_KEY` to a local or arbitrary `OLLAMA_HOST`.
- Optional Phase 4 local status: if user enables the local card, emit one
  `info_only` runtime row via Phase 0.3 (e.g. `ollama-local` `display: "note"`)
  with `notes` summarizing reachability, N loaded models and VRAM residency
  bytes (`size_vram`), plus local cloud sign-in state from version-dependent
  `GET /api/status` (`cloud.disabled` bool). Offline daemon → `unavailableBucket`
  reason `"Ollama daemon unreachable at <host>"`. Keep local card hidden by default.

### 8B. Ollama Cloud — **new card `ollama-cloud`**

Add `config/cards/ollama-cloud.json` (`shown: false`, non-colliding aliases):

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
    { "id": "ollama-monthly", "label": "Monthly credits", "kind": "monthly", "tier": "periodic_fixed", "optional": true },
    { "id": "ollama-session", "label": "Session", "kind": "five_hour", "tier": "periodic_fixed", "hours": 5, "optional": true },
    { "id": "ollama-weekly", "label": "Weekly", "kind": "weekly", "tier": "periodic_fixed", "hours": 168, "optional": true },
    { "id": "ollama-purchased", "label": "Purchased credits", "kind": "metered", "tier": "metered", "display": "currency", "optional": true }
  ],
  "usage": {},
  "notes": "Ollama Cloud monthly USD credit allowance (or legacy session/weekly pools) via documented GET /api/balance. Poll at most once per minute (10 req/min shared limit)."
}
```

Current Ollama pricing (verified `https://ollama.com/pricing`): Pay-as-you-go
`$0/mo` (3 concurrent), Pro `$20/mo` (`$200`/yr) with `$60/mo` included credits
(3 concurrent), Max `$100/mo` with `$300/mo` credits (10 concurrent), Team
`$500/mo` early access with `$1,000/mo` shared credits. Included credits reset
monthly on subscription start day (even on annual billing) and do not roll over;
included credits are spent before purchased balance. Legacy session/weekly
plans remain for existing subscribers until they switch to credit plans.

**Auth and fetch strategy:**

1. `OLLAMA_API_KEY` (`https://ollama.com/settings/keys`, official API key — does
   not expire until revoked). Supports `keyedAccounts('OLLAMA_API_KEY')` numbered
   multi-account convention (`base.ts`) — stamp `account` and `accountModelSuffix`
   consistently when >1 account, or keep single account first if simpler (specify
   one and test). Direct calls go **only** to `https://ollama.com` with
   `Authorization: Bearer <OLLAMA_API_KEY>`.
2. Fallback when no `OLLAMA_API_KEY` is set: local signed-in daemon proxy
   `GET <OLLAMA_HOST>/api/balance` **without any Authorization header** — local
   handler strips caller auth and signs upstream `ollama.com` request with the
   daemon's ed25519 machine key (`ollama signin`). Available on current `main` of
   Ollama; older daemons return `404` → report clear unavailable reason
   (`set OLLAMA_API_KEY or upgrade/sign in to local Ollama`), never forward a
   cloud Bearer token to a local custom host.

**`GET https://ollama.com/api/balance` (documented)** — no query parameters:

Modern credit-plan response (`included.allowance_usd` present):

```json
{
  "included": {
    "balance_usd": 72.5,
    "allowance_usd": 100,
    "period": { "from": "2026-09-15T09:30:00Z", "until": "2026-10-15T09:30:00Z" }
  },
  "purchased": { "balance_usd": 25 }
}
```

Legacy response (`included.session` / `included.weekly` present):

```json
{
  "included": {
    "session": { "remaining_percent": 75, "resets_at": "2026-10-01T07:00:00Z" },
    "weekly": { "remaining_percent": 40, "resets_at": "2026-10-05T00:00:00Z" }
  },
  "purchased": { "balance_usd": 25 }
}
```

Exact mapping:

- **Modern monthly** (`allowance_usd > 0`, finite `balance_usd` in
  `0..allowance_usd` tolerance, valid `period.until`):
  - `model_id: "ollama-monthly"`, `kind: "monthly"` (via card window),
    `tier_type: "periodic_fixed"`, `window_label: "Monthly credits"`.
  - `used_pct = roundPct(100 * (allowance_usd - balance_usd) / allowance_usd)`
    (`balance_usd` is **remaining** included USD — subtract first).
  - `resets_at = period.until`, `reset_in_seconds` from it (omit fixed `hours` —
    calendar periods vary in length; compute `limit_window_hours` from
    `period.from`→`period.until` if needed).
  - `limit_label` `` `$${balance_usd.toFixed(2)} of $${allowance_usd.toFixed(2)} left` ``.
  - Attach `balance_usd` on bucket if helpful, but row display stays `percent`.
  - `allowance_usd === 0` → omit optional `ollama-monthly` (pay-as-you-go with
    $0 included credits — do not divide 0/0).
- **Legacy session** (`included.session.remaining_percent` present): window
  `ollama-session`, `used_pct = roundPct(100 - remaining_percent)`
  (`remaining_percent` is 0–100 **remaining** — invert!), `resets_at` from
  `session.resets_at`, `limit_window_hours: 5` (OSS clients model session as 5h —
  medium confidence; label `"Session"`, trust `resets_at` not `now + 5h`).
  Note `isSuppressedWindow` may hide a 0%-used `five_hour` row when weekly is
  100% — expected shared dashboard rule.
- **Legacy weekly:** window `ollama-weekly` (`kind: "weekly"`, `hours: 168`),
  `used_pct = 100 - weekly.remaining_percent`, `resets_at = weekly.resets_at`.
- **Purchased credits** (`purchased.balance_usd`): emit `ollama-purchased`
  `meteredBucket` (`tier_type: "metered"`, `display: "currency"`) with
  `balance_usd`, `notes: "Drawn after included credits; unexpired credits only"`,
  and `backup_enabled: balance_usd > 0` **only when `balance_usd > 0`**. When
  `$0`, **omit** the optional row — a non-unavailable `$0` metered row still
  passes `nextPickEligible` (`nextPickEligible` checks only `!unavailable` for
  metered rows) and could be picked as a fallback with no money behind it.
  Positive `balance_usd` also satisfies `usableBackup`.
- Neither legacy nor modern `included` data valid and no positive purchased
  row → undeclared provider-level placeholder **`ollama-balance`** with reason.
- `/api/balance` does **not** return next subscription charge date; `period.until`
  is credit reset, not billing charge. Do not attach `renewal` from it — use card
  `billing` only if user declares a known charge date.

**Optional plan label:** `POST https://ollama.com/api/me` with
`Authorization: Bearer <key>` and `Content-Type: application/json`, body `{}` —
**`GET /api/me` returns 405** (verified live). Response `plan` (e.g. `"pro"`,
`"max"`, or `"free"`); endpoint is in Go source but not published OpenAPI, so
best-effort `notes`/`limit_label` enrichment only — its failure never fails
`/api/balance`.

**Rate limits & error mapping (documented):**

- `/api/balance` and `/api/usage`: **10 requests/min per user, shared across all
  API keys and devices**. Cache each account response ≥60s (and coordinate
  cache per user across keys if multi-account keys belong to the same user).
  Poll at normal `SCRAPE_INTERVAL` ≥60s — never faster.
- `400` invalid params → parser bug / bad request (unavailable). `401` invalid
  credentials; `403` suspended account; `429` rate limit with `Retry-After`
  header (Phase 0.1 extracts it — include `retry in Ns` in unavailable reason
  and cache/backoff at least that long); `503` reporting temporarily unavailable.
  Live unauthenticated probe verified `401 {"error":"invalid credentials"}`.

**`GET /api/usage` (documented) — historical usage only, not quota windows:**

- Query `?range=24h|7d|30d&group_by=model` (do not send unsupported/repeated
  params → `400`). Returns `totals` and hourly (`24h`: 24 complete + partial
  current hour) or daily buckets with `request_count`, optional `usage_usd`,
  `input_tokens`, `cached_input_tokens`, `output_tokens` (`required` in OpenAPI
  is only `request_count` because legacy-plan ranges omit token fields).
- Does **not** expose modern-plan hourly/daily remaining quotas (modern limits
  are monthly USD credits + concurrency caps). Unverified user comments mention
  hourly/daily windows on HTML `settings/usage` — do not scrape HTML with
  cookies when JSON APIs exist.
- If wired later into `ProviderModels.usage` (requires code in
  `src/scraper/usage/build.ts` / `catalogs.ts`, not just card JSON `usage`
  fields — those strings are selectors read by hardcoded switch logic): Ollama
  `input_tokens` **already includes** `cached_input_tokens`, whereas LLMQuota
  `TokenTally` expects fresh `input` disjoint from `cache_read`:
  `cache_read = cached_input_tokens ?? 0`,
  `input = max(0, (input_tokens ?? 0) - cache_read)`,
  `output = output_tokens ?? 0`, `cache_write = 0`. Never double-count cached
  input, never prorate partial buckets silently, and do not feed delayed hourly
  billing aggregates into 15s `usage_pulse`. Cloud catalog `GET
  https://ollama.com/api/tags` returned 200 live without auth (cloud model
  catalog) — requires an explicit `catalogs.ts` fetcher to display.

Sources:
- [Official `/api/balance` docs](https://docs.ollama.com/api/balance), [OpenAPI spec](https://docs.ollama.com/openapi.yaml), [cloud usage docs](https://docs.ollama.com/api/cloud-usage) and [overview](https://docs.ollama.com/cloud/usage), [authentication](https://docs.ollama.com/api/authentication), [API errors / `Retry-After`](https://docs.ollama.com/api/errors)
- [Ollama pricing](https://ollama.com/pricing), [FAQ](https://docs.ollama.com/faq), [OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility), [troubleshooting / logs](https://docs.ollama.com/troubleshooting)
- [Ollama `server/routes.go`](https://github.com/ollama/ollama/blob/main/server/routes.go), [`server/cloud_proxy.go`](https://github.com/ollama/ollama/blob/main/server/cloud_proxy.go), [`routes_reporting_test.go`](https://github.com/ollama/ollama/blob/main/server/routes_reporting_test.go), [`api/types.go`](https://github.com/ollama/ollama/blob/main/api/types.go), [`envconfig/config.go`](https://github.com/ollama/ollama/blob/main/envconfig/config.go)
- [Orca PR #37829](https://github.com/stablyai/orca/pull/37829) (`/api/balance` matched dashboard to the cent), [Orca issue #21476](https://github.com/stablyai/orca/issues/21476) (`/api/me` POST, plan values, JSON API window gap), [`ollama_cost.py`](https://github.com/swoldanski/ollama-cost/blob/main/ollama_cost.py), [Ollama #15663](https://github.com/ollama/ollama/issues/15663) (no quota headers), [#17223](https://github.com/ollama/ollama/issues/17223) (no local usage DB)

---

## 9. llama.cpp — card added now (`config/cards/llama-cpp.json`), scraper in phase 4

**Verdict:** `llama-server` has **no subscription quota, billing cycle or native
rate-limit window**. It does have verified health, model, props, slot and
Prometheus metrics endpoints. Never turn context/slot occupancy into a fake
quota bar. Card JSON is added now as a hidden (`shown: false`) template; a
scraper is planned after Phase 0 `info_only` support so a healthy runtime row
cannot win `next_pick` or masquerade as `METERED` capacity.

**Upstream version facts (verified at commit `a1798caa4710c4e0a59bdad63f2e8aae69e1b65f`,
2026-12-22, and release `v1.2.0`):**

- **Default port is now `9931` on current builds** (host `127.0.0.1`), **not**
  `8080` — `common/common.h` sets `port = 9931`, `tools/server/README.md`
  documents default `9931`. Many Docker examples still pass `--port 8080`, so
  make the URL configurable and put the port in `notes`. (Exact release that
  changed the default is untraced.)
- Default `total_slots` (`n_parallel`) is `1`. Slots endpoint is enabled by
  default; current disable flag is `--no-slots` (env `LLAMA_ARG_ENDPOINT_SLOTS`).
  `--props` gates **POST** `/props` only — GET `/props` is always enabled.

### Card already created in this change

`config/cards/llama-cpp.json`:
- `id: "llama-cpp"`, `label: "llama.cpp"`, `company: "ggml-org"`, `palette: "teal"`,
  `order: 445` (between Ollama 440 and LM Studio 450), `website:
  "https://github.com/ggml-org/llama.cpp"`, `url: "http://127.0.0.1:9931/"`
  (root serves the embedded web UI).
- `aliases`: `llama.cpp`, `llama-server`, `llama cpp`, `llamacpp`.
- `shown: false`, `windows: []`, `usage: {}`, `billing` omitted. `notes` explains
  runtime load vs quota and default port `9931` (change `url` for `--port 8080`).

### Env config (LLMQuota-side names)

- `LLAMA_CPP_BASE_URL` (LLMQuota env, default `http://127.0.0.1:9931`): loopback
  `http://127.0.0.1` / `http://localhost` URLs by default (allow private LAN only
  with explicit opt-in). Strip trailing `/`. Scraper env URL takes precedence
  over card `url`; update `limit_label` or card user override `url` for link
  consistency.
- API key: `process.env.LLAMA_CPP_API_KEY ?? process.env.LLAMA_API_KEY` (upstream
  `llama-server --api-key` env is `LLAMA_API_KEY`; `LLAMA_CPP_API_KEY` is our
  disambiguating prefix when other servers share the env). Sent only as
  `Authorization: Bearer <key>` — never in URL query params (URLs can end up in
  `HttpError` messages/logs). When server was started without `--api-key`, omit
  `Authorization`.

### Endpoints and behavior (verified in upstream source)

| Endpoint | Flag / auth requirement | Verified fields & semantics |
|---|---|---|
| `GET /health` (also `/v1/health`) | **Public even with `--api-key`**; does not wake sleeping server or reset idle timer | Ready: HTTP `200` `{"status":"ok"}`. Loading/not ready: HTTP `503` `{"error":{"message":"Loading model","type":"unavailable_error","code":503}}` from pre-routing middleware (503 can precede 401). Router mode caveat: router `/health` can be 200 while a child model is unloaded — also inspect `/models` `status.value` in router mode. |
| `GET /props` | GET enabled by default (`--props` gates POST only); requires key if `--api-key` set | `model_alias`, `model_ftype`, `total_slots` (`n_parallel`), `default_generation_settings.n_ctx` (**per-slot** context `meta.slot_n_ctx`, not total pool), `endpoint_slots` bool, `endpoint_metrics` bool, `endpoint_props` bool (POST), `is_sleeping` bool, `modalities`. Router mode: pass `?model=<id>`. |
| `GET /v1/models` or `GET /models` | Enabled without `--props`; key required if configured | Non-router response contains **both** OpenAI `data` and Ollama-style `models` arrays — read `data`: `id`, `aliases`, `meta: { n_ctx, n_ctx_train, n_params, size, ftype, ... }` (`meta` may be `null` while loading). Router mode uses router route with `status: { value: "loaded" | ... }` and `context_length`. |
| `GET /slots` | Enabled by default; `--no-slots` disables; returns HTTP `501` when disabled; key required if configured | Array of slots: `id`, `is_processing` (bool), `n_ctx`, `n_prompt_tokens`, `n_prompt_tokens_processed`, `n_prompt_tokens_cache`, `next_token: [{ n_decoded, n_remain, ... }]`. `prompt`/`generated` strings appear **only** if `LLAMA_SERVER_SLOTS_DEBUG` set — never persist prompt text into `notes`. **Do not pass `fail_on_no_slot=0`** — handler checks non-empty query value, so `=0` still triggers failure mode; omit param entirely. |
| `GET /metrics` | Requires **`--metrics`** else HTTP `501`; key required if configured; plain text `text/plain`, **not JSON** — `httpJson()` throws, parse text directly | Metric prefix `llamacpp:`. Counters: `prompt_tokens_total` (**excludes cached tokens**), `prompt_tokens_cached_total`, `tokens_predicted_total`, `prompt_seconds_total`, `tokens_predicted_seconds_total`, `kv_preemptions_total`, `kv_preempted_tokens_total`. Gauges: `requests_processing`, `requests_deferred`, `prompt_tokens_seconds`, `predicted_tokens_seconds` (averaged **between scrapes** and bucket resets on scrape). Response header `Process-Start-Time-Unix` helps detect server restarts/counter resets. No per-model label on core series. |
| `POST /v1/chat/completions` | Inference — **never call from scraper** | Response has `usage` (`completion_tokens`, `prompt_tokens`, `prompt_tokens_details.cached_tokens`, `total_tokens`) and `timings` (`prompt_per_second`, `predicted_per_second`, `cache_n`, `prompt_n`, `predicted_n`, `predicted_ms`, ...). Passive historical token totals are only available via cumulative `/metrics` deltas or proxying logs. |

Auth details verified in `server-http.cpp`: public routes are `/health`,
`/v1/health` and embedded UI assets; `/props`, `/models`, `/v1/models`, `/slots`,
`/metrics` all require the API key when `--api-key` is configured (401 with
`{"error":{"message":"Invalid API Key",...}}`). Accepted headers are
`Authorization: Bearer <key>` or `X-Api-Key: <key>`.

### Proposed future scraper (`src/scraper/providers/llama-cpp.ts`, register `"llama-cpp"`)

With Phase 0 `info_only` support:

1. Probe `GET /health`:
   - Network error / refused → single provider-level `unavailableBucket`
     (`model_id: "llama-cpp-runtime"` declared with `display: "note"` when card
     updated, or undeclared placeholder with `windows: []`) reason
     `"llama-server unreachable at <baseUrl>"`.
   - HTTP `503` loading → `unavailableBucket` reason `"llama-server loading model"` (or emit `info_only` `"loading model"` row — choose `unavailable` because server is not yet serving).
2. When healthy, fetch `GET /props` (key attached if configured; 401 →
   `unavailableBucket` `"invalid API key — set LLAMA_CPP_API_KEY"`), then
   `GET /slots` only if `props.endpoint_slots !== false` (treat HTTP 501 as
   disabled, not server failure), `GET /metrics` only if
   `props.endpoint_metrics === true` (parse text; 501 → skip silently).
3. Emit **one** `info_only` bucket (and declare matching window in
   `config/cards/llama-cpp.json` with `display: "note"`, `kind: "other"`,
   `tier: "metered"`, `optional: true` at the same time as enabling scraper):
   - `notes` example: `"ready · model <model_alias> · 0/1 slots busy · n_ctx 8192/slot" + optional deferred count + optional server model-load status`.
   - If emitting busy-slot count numerically via Phase 0.3 `balance_count`, set
     `balance_count` = active slots and `balance_unit_label` = `"slots busy of N"` — or keep purely textual in `notes` (cleaner because denominator `total_slots` is context).
   - `is_sleeping === true` mentioned in `notes`. Never persist `model_path` if it
     leaks private directory layout? Model filename is already common on cards;
     prefer `model_alias` over full `model_path`.
4. Slot occupancy / KV preemptions are **runtime pressure**, never `used_pct` of a
   quota cap. If operators later want overload routing (avoid a busy local
   server), that belongs in a separate explicit routing policy, not `waste_score`.
5. Token counters from `/metrics` are process-lifetime cumulative (and throughput
   gauges reset between scrapes) — do not fabricate 1h/5h/24h rollups from them.

Sources (commit `a1798caa4710c4e0a59bdad63f2e8aae69e1b65f`):
- [`common/common.h`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/common/common.h#L675), [`common/arg.cpp`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/common/arg.cpp#L3458-L3480) (`--port`, `LLAMA_API_KEY`, `--slots`, `--metrics`)
- [`tools/server/README.md`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/tools/server/README.md) (endpoints, flags, `/metrics` table, health/auth behavior)
- [`tools/server/server.cpp`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/tools/server/server.cpp#L200-L245) (routes), [`server-http.cpp`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/tools/server/server-http.cpp) (API key middleware and public routes)
- [`server-context.cpp`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/tools/server/server-context.cpp) (`/health`, `/props`, `/slots`, `/models` handlers and metric scrape reset comment), [`server-task.cpp`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/tools/server/server-task.cpp#L1674-L1818) (`to_metrics` exact metric names), [`server-common.cpp`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/tools/server/server-common.cpp#L101-L170) (error codes and `timings` JSON), [`server-http.cpp`](https://github.com/ggml-org/llama.cpp/blob/a1798caa4710c4e0a59bdad63f2e8aae69e1b65f/tools/server/server-http.cpp#L347-L392) (Bearer / `X-Api-Key` parsing)

---

## Phased implementation roadmap and verification gates

### Phase 0 — shared contracts (must merge first where noted)
1. `base.ts`: header-preserving HTTP helper, `HttpError.retryAfterSeconds`,
   strict number/timestamp parsers with unit tests.
2. `info_only` + `balance_count`/`balance_unit_label` support across types, state
   schema, availability/recommend/summary, alerts, UI `WindowRow` chip/body,
   text renderer and agent CLI normalization. **UI changed → run `npm run ui:build`
   and commit rebuilt `dist-ui/` in the same commit.**
3. `capacity.reset_unknown` flag + `classifyRisk` branch + full
   `reset_in_seconds` reader sweep and tests.
4. Unit tests in `test/unit.test.ts` proving:
   - `info_only` never wins `nextPickEligible`, never counts as `usableBackup`,
     never fires threshold alerts, never triggers `CRITICAL` waste risk;
   - `reset_unknown` never scores `CRITICAL`/`HIGH` from `reset_in_seconds: 0`
     and never renders a `0s` countdown;
   - positive prepaid `balance_usd` with `backup_enabled: true` still passes
     `usableBackup`, while `spend_usd`-only rows do not falsely report `backup`.

### Phase 1 — clean env-key scrapers with verified denominators (no browser cookies)
Implement independently, one scraper per commit with pure parser unit tests:
- `cursor` (`src/scraper/providers/cursor.ts` — `CURSOR_API_KEY` exchange cache +
  `GetCurrentPeriodUsage` + `GetPlanInfo` + prepaid credit rows; cookie fallback
  optional).
- `windsurf` (`src/scraper/providers/windsurf.ts` — Route A primary, Route B for
  `planEnd` renewal and legacy credit plans).
- `kiro` (`src/scraper/providers/kiro.ts` — `KIRO_API_KEY` only in this phase).
- `ollama-cloud` (`src/scraper/providers/ollama-cloud.ts` + new
  `config/cards/ollama-cloud.json` — `OLLAMA_API_KEY` or local proxy fallback,
  ≥60s cache and `Retry-After` handling; keep local `ollama` hidden).

### Phase 2 — CLI OAuth read path
- `xai` (`src/scraper/providers/xai.ts` — `GROK_OAUTH_TOKEN` or read-only
  `~/.grok/auth.json` against `cli-chat-proxy.grok.com/v1/billing?format=credits`).

### Phase 3 — user-pasted web cookie / region routes
- `gemini-app` (new card JSON + `src/scraper/providers/gemini-app.ts` —
  `UsagePageQuery` GraphQL multi-chunk parser; leave `google` and `gemini` alone).
- `trae` (`src/scraper/providers/trae.ts` — `TRAE_REGION` intl JWT and CN cookie
  `GetUserToken` flow; uses Phase 0 `reset_unknown` on CN aggregate credits).

### Phase 4 — runtime/count cards and optional local-cache fallbacks
- `perplexity` (requires Phase 0 `info_only` rows; test Cloudflare pass rate on
  this machine before enabling by default; never add Cloudflare bypass code).
- `llama-cpp` scraper + update `config/cards/llama-cpp.json` to declare its
  `display: "note"` runtime window (requires Phase 0 `info_only`).
- Optional local `ollama` `info_only` runtime row.
- Optional Kiro read-only OAuth file fallback only if API-key-only coverage is
  insufficient and SQLite dependency trade-off is explicitly accepted.

### Per-scraper definition of done (every phase)

1. Scraper lives in `src/scraper/providers/<id>.ts`, returns `RawBucket[]`, and
   is registered under exact card id in `SCRAPERS` (`src/scraper/collect.ts`).
   Register only after card JSON exists with matching `windows[].id`s (or
   intentional dynamic `windows: []` + declared `display` handling).
2. Pure parser functions exported for unit tests, fed sanitized in-repo fixtures
   covering: happy path (modern + legacy plan variants), proto3 omitted zero
   fields, missing `limit`/`planUsage`, numeric strings, epoch seconds vs ms
   strings, expired/reset-in-past rows, HTTP 401/403/429 (with `Retry-After`),
   HTML/Cloudflare challenge responses, and partial multi-window failure.
   Fixtures must use fake tokens (`cookie-value-123`, `test-jwt`) and example
   emails — run the repo's secret grep before committing.
3. Every error path returns `unavailableBucket` (never throws out of the
   daemon tick, never fabricates `0%` from missing fields, never leaks cookie or
   bearer into `unavailable_reason` or `console.warn`).
4. Declared card `windows` match emitted `model_id`s, `kind` stacking semantics
   (`accountHasHeadroom`) are unit-tested for multi-cap plans, and `optional` is
   used only with Phase 0.2 rules. Card `notes` and `url` are updated from stale
   template text; all new cards default to `"shown": false` until verified live
   on a real account by the maintainer.
5. Update `.env.example` (blank values, comments explaining manual credential
   steps on Windows), `docs/setup.md` provider section, `docs/cards.md` card count
   / starter-library table (45 → 46 → 47 as new cards land), `AGENTS.md` provider
   quirk bullets (especially replacing Cursor's current “console-only” rule once
   implemented), and `docs/api.md`/docs tables if any endpoint assumptions changed.
6. Checks run and passing: `npm run typecheck`, `npm test`,
   `npm run cards:check`, plus `npm run ui:build` whenever `src/ui/**` changed
   (commit `dist-ui/` with UI changes).
7. Live verification (safe state ownership): test with `--once --out=data/<name>-test-state.json`
   or `SCRAPE_OUT=data/<name>-test-state.json` so out-of-band test runs never
   clobber the daemon's `data/state.json` (`AGENTS.md` invariant). Verify card on
   the dashboard only after enabling (`shown: true` user override), then restart
   the Windows service for backend changes (`scripts/stop-service.cmd` +
   `Start-ScheduledTask -TaskName 'LLM Quota Dashboard'`).
