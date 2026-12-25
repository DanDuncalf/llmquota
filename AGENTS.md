# AGENTS.md — LLMQuota

Agent-facing conventions for this repository. **Start with
[`README.md`](README.md)** for the product overview and the documentation index;
its index links the architecture, cards, setup, usage, API, agent and operations
docs. This file covers only the rules an agent must not break, linking to the
relevant doc when detail matters.

## Verification

`npm run typecheck` must pass for any non-trivial change. The per-area checks
(UI build, mock scrape smoke test, `cards:check`, `test:agent`) are listed in
[`docs/operations.md#verification`](docs/operations.md#verification).

When bumping the version, update `package.json` (the single source for the
runtime version — `src/version.ts` derives from it) and the README **Version
history** table. Use `npm version <ver> --no-git-tag-version` so
`package-lock.json` stays in sync automatically.

## Pushing and version labels

- **Every push must carry a version label.** Never `git push` branch commits
  without an annotated version tag `v<version>` (matching `package.json`
  `version`) going along in the same push. Use `git push --follow-tags origin
  <branch>` with annotated tags, or pass `v<version>` explicitly.
- **Bump and tag before each push to `master`.** Every push that advances
  `master` to a new release bumps `package.json` with
  `npm version <patch|minor|major> --no-git-tag-version` (unless preparing a
  first push of an already-bumped unpushed version like `0.13.0`), updates the
  README **Version history** row (version, release date, highlights) in a
  release commit, and puts annotated tag `v<version>` on that commit.
- **Never reuse or move a tag.** Check `git ls-remote --tags origin v<version>`
  first: if that tag already exists on the remote, bump to a new version
  instead. Never delete or force-update a pushed tag, never force-push `master`
  unless the user explicitly asks, and never push `data/` state or secrets.
- Run the verification gates in
  [`docs/operations.md#verification`](docs/operations.md#verification) before
  tagging. Full step-by-step release/push runbook:
  [`docs/operations.md#releasing-and-pushing`](docs/operations.md#releasing-and-pushing).

## Invariants

### Data contract

- **`data/state.json` is the only contract** between scraper, server and UI.
  Persist the full normalized shape; the server validates it with Zod on every
  read.
- **Never fabricate quota numbers.** When a provider has no credential, no
  active plan, or the request fails, emit `unavailableBucket({ reason })` so the
  card renders UNAVAILABLE with an explanation. Provider endpoints are
  internal/undocumented: surface failures as `unavailable` rather than throwing
  out of the daemon loop.
- **Keep `src/types/quota.ts` free of runtime imports** so every layer can share
  it. It must **not** import `src/cards/` (which pulls in zod); the browser gets
  specs over HTTP, types only.
- **Provider scrapers are pure data producers**: return `RawBucket[]` and let
  `enrichBucket()` in `calculator.ts` fill `waste_risk`, `routing_priority` and
  `waste_score`. Risk thresholds live only in `calculator.ts`; the routing
  priority constants and status vocabulary live in `src/lib/status.ts` (shared
  with lib/server/agent/UI without importing the scraper).
- **`dist-ui/` is committed.** The UI ships prebuilt so a runtime install
  (`npm install --omit=dev` — no Vite, Tailwind or TypeScript) can serve it;
  `tsx` is a runtime dependency because the service runs TypeScript directly.
  Any `src/ui/**` change must include `npm run ui:build` and the rebuilt
  `dist-ui/` in the same commit.
- **Alerts are derived, never stored in `data/state.json`.** The active set is
  `computeActiveAlerts()` (`src/lib/alerts.ts`) over buckets + alert settings +
  the summary's `unavailable` group; dashboard, daemon and agent layer must all
  use it rather than re-implementing. Only NOTIFICATION firing is stateful
  (`planAlertNotifications`): it fires ONLY on state change — the first
  observation (missing `data/alerts.json`) arms the current set silently, and
  an alert re-arms only after clearing. On-screen notifications are best-effort
  system notifications from the open dashboard tab (Web Notification API,
  edge-detected client-side from `alerts[]` with a localStorage fired set —
  `diffAlertArrivals`), and no alert path may throw out of the tick.
- **Informational (`info_only`) buckets are not quota capacity.** Scrapers use
  `infoBucket()` for remaining-only counts or local runtime status. `info_only`
  rows carry `BucketStatus` `'info'` (`INFO` chip), never render a percent bar,
  are excluded from `isPlanRow`/`nextPickEligible`/`usableBackup`/summary status
  groups/threshold alerts, and never win `gateBlockedPlanWindows()` cooldowns.
  Only `providerAvailability` reports `'info'` when a card has only non-unavailable
  info rows.
- **Unknown reset times use `capacity.reset_unknown: true`, never bare zero
  seconds.** `reset_in_seconds: 0` on a plan row means "resets now" to
  `classifyRisk`. When a provider reports real used % but no trustworthy reset
  timestamp (e.g. Trae CN aggregate credits), set `reset_unknown: true` so risk
  is `NONE` at `PRIORITY.UNKNOWN_RESET` (`50`) and UI/text/CLI show `unknown`
  rather than counting down from 0.

### Agent layer

- **Agent-triggered scrapes must never write `data/state.json`.** The daemon
  owns that file. `refreshState()` spawns `src/scraper/index.ts --once` with
  `SCRAPE_OUT=data/agent-state.json` and reads its own snapshot back. An agent
  process can run with a narrower environment (e.g. an agent-spawned subprocess
  without provider keys), so clobbering the daemon's fresher snapshot produces a
  dashboard full of bogus UNAVAILABLE cards until the next tick. `--out=PATH` /
  `SCRAPE_OUT` is the supported escape hatch for any out-of-band caller —
  **including `--mock`**, whose drift state is persisted to the same path.
- **`src/agent/` never re-derives quota numbers.** It only reshapes
  `data/state.json` (or the API copy of it) for agents. Anything computed there
  must already exist in the state file.
- **Agent views must reuse the dashboard's shared rules.** `providerAvailability`
  (status vocabulary), `isSuppressedWindow` (rows the card hides),
  `pickTopRecommendation` + `nextPickEligible` (`recommended_next`),
  `accountHasHeadroom`, `rankAvailability`/`compareAvailability` (most available)
  `rankUtilization`/`compareUtilization` (most underutilized) and
  `rankExpiring`/`compareExpiring` (expiring / use it or lose it) must be imported
  from `src/lib/`/`src/scraper/calculator`, never re-implemented. A local ranking in `normalize.ts` is how the CLI text
  drifted from the web UI before (available vs cooldown, hidden 5h rows, a
  different "next" pick).
- **Keep the agent layer's JSON shape stable.** The CLI (`--json`) is consumed
  by orchestration scripts (e.g. mogcrew's `core-dispatch.py`) and by agent
  prompts; rename fields only with a repo-wide reference sweep. The CLI prints
  **text by default** — that is what agents read; script callers (Python or any
  other language) must pass `--json`. There is no MCP server; the portable
  `skills/llmquota/SKILL.md` teaches agents the CLI usage. Details:
  [`docs/agent.md`](docs/agent.md).
- **Tests for the agent layer are live-data smoke tests**
  (`test/agent-smoke.mjs`). They assert specific providers/accounts exist on
  this machine; treat a failure as "check the dashboard state" before assuming
  a code regression.

### Provider quirks that must not regress

- **Multi-account for key-based providers is the numbered-env convention.**
  `<BASE>_API_KEY` + `<BASE>_API_KEY_2`… with optional `_LABEL[_n]`, via
  `keyedAccounts()`/`keyAccountName()`/`accountModelSuffix()` in
  `src/scraper/providers/base.ts`; scrapers loop accounts and stamp `account`
  on every bucket (one card per provider, mirroring the Gemini per-account
  pattern). A single unlabeled account must keep rendering exactly as before
  (no account column). OAuth providers (Claude/ChatGPT/Kimi-login) are NOT
  covered — they need per-profile credential stores.
- **OpenRouter is one prepaid pool, not per-model windows.** Every model draws
  the same credit balance at its own per-token price. Balance/lifetime usage
  come from `GET openrouter.ai/api/v1/credits`, key-level spend cap + free-tier
  flag from `/api/v1/auth/key`. `capacity.backup_enabled` mirrors "pool is
  funded" — an empty free-tier account is not paid-overflow headroom (same rule
  as claude-backup). Do not add per-model quota rows for it.
- **Z.ai's quota endpoint is community-observed, not documented.**
  `api.z.ai/api/monitor/usage/quota/limit` feeds the GLM Coding Plan's stacked
  5h/weekly credit windows; the scraper's parser is deliberately defensive and
  must keep failing to UNAVAILABLE (never fabricated percentages) when the
  response shape stops matching.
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
  arg (`infoBucket` stamps its own default `last_updated`), giving
  `tier_type: 'metered'`, `info_only: true`,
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
  `website`), no `billing` key, and `SCRAPERS` adds ONLY `'perplexity': scrapePerplexity`;
  runtime exports of `perplexity.ts` are EXACTLY `parsePerplexityRateLimits` and
  `scrapePerplexity` plus type-only `PerplexityScraperDeps`.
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
- **New key-based scrapers take injected deps and never leak a reason.** They export `scrapeXxx(deps?: { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number })`, read keys with `keyedAccounts(BASE, env)` and map every thrown value through `describeHttpFailure(name, err)` (`src/scraper/providers/failure-reason.ts`: provider name + HTTP status only — never `err.message` or the upstream body, both can echo the key). A prepaid wallet at or below zero is `unavailableBucket` on the declared id, not a `$0` metered row: a meter-only account's non-unavailable metered row is next-pick eligible regardless of `backup_enabled`. Endpoints that report only spend (no balance or limit) are `infoBucket` counts, never routable capacity. The 20 cards that stay scraperless on purpose are listed in [`docs/setup.md#cards-without-a-quota-api`](docs/setup.md#cards-without-a-quota-api).
- **Novita (`novita`) balance is 1/10000 USD.** `GET api.novita.ai/openapi/v1/billing/balance/detail` (Bearer `NOVITA_API_KEY[_n]`) returns integer STRINGS; `availableBalance / 10000` → `balance_usd` with `backup_enabled: true`, notes split cash vs credit limit. Zero, negative or non-numeric → `unavailableBucket` on declared `novita-balance[-n]`.
- **Hyperbolic (`hyperbolic`) credits are never converted to USD.** `GET api.hyperbolic.xyz/billing/get_current_balance` (Bearer `HYPERBOLIC_API_KEY[_n]`) returns `{ credits }` in an unverified unit; emit `balance_credits` verbatim with `backup_enabled: true`. Zero/negative/non-numeric → `unavailableBucket` on declared `hyperbolic-balance[-n]`.
- **Vercel AI Gateway (`vercel-ai`) window headroom is capped by the pass.** `GET ai-gateway.vercel.sh/v1/credits` (Bearer `AI_GATEWAY_API_KEY[_n]`) returns decimal USD STRINGS. `balance` → funded-backup `vercel-ai-balance` (`backup_enabled: true`; `<= 0` → declared-id unavailable). `token_pass.window` → optional `vercel-ai-5h` (`periodic_fixed`, 5h): `used_pct = 1 - min(limit - used, remaining) / limit`, reset = `window.resets_at` (or `token_pass.resets_at` when the monthly remainder binds); idle window (no `resets_at`) → `reset_unknown: true`. Bad limit/used → unavailable on `vercel-ai-5h`.
- **OpenCode (`opencode-zen`) reads Go-plan windows, not the Zen wallet.** `GET opencode.ai/zen/go/v1/usage` (Bearer `OPENCODE_API_KEY[_n]`) → `usage.{rolling,weekly,monthly}` each `{ status: ok|rate-limited, percent (USED 0–100), resetsAt ISO }`. Windows `opencode-zen-{5h,weekly,monthly}` are all optional; request-level failure → ONE undeclared `opencode-go-usage[-n]` placeholder, a malformed single window → unavailable on its own declared id; `rate-limited` → 100. Monthly declares no `hours`. Zen pay-as-you-go balance needs console cookies — never read.
- **Together (`together`) is spend-only INFO.** `GET api.together.ai/v1/billing/usage?month=YYYY-MM&granularity=day&limit=1000` (Bearer project key `TOGETHER_API_KEY[_n]`): sum every `line_items[].cost` (decimal USD STRING, `applied_credit` rows included) into `infoBucket` `together-spend` (`balance_count` USD, 2 dp). Non-USD, non-null `next_cursor`, missing `line_items` or a bad/negative cost → `unavailableBucket` on that declared id. Memoized via `ttl-cache.ts` (5 min ok / 60 s failure / longer `Retry-After`).
- **Fireworks (`fireworks`) is spend-only INFO and never guesses the org.** `GET api.fireworks.ai/v1/accounts` (skipped when `FIREWORKS_ACCOUNT_SLUG[_n]` is set) must yield exactly ONE slug, then `GET /v1/accounts/{slug}/billing/summary?startTime=&endTime=` (30 days). Sum only USD `lineItems[].totalCost` = `units` (string) + `nanos / 1e9` into `infoBucket` `fireworks-spend`; none valid among non-empty items → unavailable on the declared id. 0 or several accounts without a slug → unavailable. Memoized 5 min via `ttl-cache.ts`.
- **Hugging Face (`huggingface`) is spend-only INFO from an undocumented response.** `GET huggingface.co/api/settings/billing/usage-v2?startDate=<unix month start>&endDate=<unix now>` (Bearer `HF_TOKEN[_n]`): `usage.inferenceProviders.usedNanoUsd/includedNanoUsd` (both required, finite, >= 0, nano-USD) → `infoBucket` `huggingface-spend` with `max(0, used - included) / 1e9`; missing/malformed → unavailable on the declared id. The cutoff date is not a reset; the prepaid wallet is browser-only and never read. 403 → Billing-read reason. Memoized 5 min via `ttl-cache.ts`.
- **Twenty cards are scraperless on purpose — do not "complete" them with fake numbers.** `azure-openai`, `baidu`, `bedrock`, `cerebras`, `chutes`, `cohere`, `google`, `groq`, `hunyuan`, `lambda`, `lmstudio`, `mistral`, `nebius`, `ollama`, `replicate`, `requesty`, `sambanova`, `siliconflow`, `vertex`, `volcengine` have no honest key-authenticated read-only quota/balance endpoint (reasons in [`docs/setup.md#cards-without-a-quota-api`](docs/setup.md#cards-without-a-quota-api)). Re-open one only with a verified endpoint, and then also drop it from the pinned list in the `scraperless audit` unit test.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
  behavior in `claude.ts` (see
  [`docs/setup.md#claude--needs-one-manual-step`](docs/setup.md#claude--needs-one-manual-step)).
  Do not go back to "one failed fetch = UNAVAILABLE". Per-card manual Refresh
  calls `scrapeCardNow(card, { force: true })` → `scrapeClaudeWithMeta({ force: true })`,
  which bypasses ONLY `MIN_FETCH_INTERVAL_MS` — never the `retry_at` backoff — and
  returns `cached`/`message` metadata that the server passes through and the UI
  surfaces instead of reporting a plain fresh success on cached data. OAuth stays
  preferred over `CLAUDE_SESSION_KEY` whenever an OAuth token is available.
- **Do not replace the Claude web fetch's `curl` call with Node `fetch`** —
  claude.ai's Cloudflare protection rejects Node's TLS fingerprint. Pass the
  `sessionKey` cookie via `curl -K -` config on stdin, never in argv (process
  listings and Node `execFile` errors expose the full command line).
- **Label quota windows by duration, not position.** Derive labels from
  `limit_window_seconds`; `primary_window` may be the 7-day window. See
  [`docs/setup.md#chatgpt--codex-tokens-expire-and-rotate`](docs/setup.md#chatgpt--codex-tokens-expire-and-rotate).
- **Kimi's credential outlives the session.** `KIMI_API_KEY` only exists inside
  a live Kimi Code session, so keep the OAuth-file fallback and self-refresh in
  `kimi.ts`. Legacy plans also have a monthly total cap: prefer
  `usages.limit_month_total`, else read `subscriptionBalance.amountUsedRatio`
  from the Kimi web `GetSubscriptionStats` endpoint (authed by `KIMI_WEB_TOKEN`
  refresh token or `kimi-web.json`). Keep it as the declared `kimi-monthly`
  window so it stacks with 5h/weekly in the availability gate. See
  [`docs/setup.md#kimi--plan-windows--backup-balance`](docs/setup.md#kimi--plan-windows--backup-balance).
- **Currency units differ.** Kimi's backup wallet is micro-cents
  (`amount / 1e8`); its bonus grant (`grantMoneyLeft`) is plain cents and is
  **additive** to `amountLeft`, so the card must include it. A drained booster
  omits `amountLeft` (zero-valued field) — that means $0 left, not UNAVAILABLE. DeepInfra reports monthly spend, not token usage. ChatGPT's
  backup row is in **credits** (`capacity.balance_credits`), never converted to
  USD. Claude's `claude-backup` balance comes from
  `GET api.anthropic.com/api/oauth/organizations/{org}/prepaid/credits` — not
  from `extra_usage`, which is blank while the extra-usage toggle is off. Show
  the real balance with an *extra usage off* label; only fall back to
  UNAVAILABLE when no balance is reported. `claude-backup` also records the
  toggle as `capacity.backup_enabled`, because purchased credits are not
  spendable headroom while extra usage is off (ChatGPT credits and the Kimi
  booster set the same flag).
- **Claude's model catalog comes from the Anthropic Models API.**
  `GET api.anthropic.com/v1/models` accepts the Claude Code OAuth token (same
  login as the usage endpoint, with `anthropic-beta: oauth-2025-04-20`), so
  `catalogs.ts` uses it instead of the observed logs. Any failure — no login,
  revoked token, endpoint error — falls back to `observed`. Do not remove that
  fallback: without it the card loses its model list whenever the login dies.
- **DeepSeek token usage is day-granular** — see
  [`docs/usage.md`](docs/usage.md).
- **The header token pulse (`usage_pulse`) is local-log-only and refreshed
  per card.** The daemon keeps its quota scrapers on `SCRAPE_INTERVAL`; a
  separate 1s scheduler publishes each card's 60 × 15s buckets over the last
  15 minutes only when that card is due, reading local agent transcripts.
  **One shared incremental `UsageTracker`** (`src/scraper/usage/local-usage.ts`)
  feeds BOTH the header pulse and the 1h/5h/24h usage tables — the quota tick
  calls its `poll()` too; `src/scraper/usage/pulse.ts` is only the pure
  bucket-grid builder. The tracker's contract: walk the session trees once at
  process start (baseline parse of files touched in the lookback window), then
  each poll stats tracked files and reads ONLY bytes appended since the stored
  offset, discovering new files in recently-modified directories. Never add a
  per-tick full-file rescan; the Kimi session tree is ~37k files. A file that
  shrinks (truncated/rewritten) is re-read once from the top and its old events
  dropped; a torn trailing line waits for the next poll. The tracker retains
  24h of events so each provider also carries pre-aggregated `views` for the
  1h / 8h / 24h graph ranges (same 60-bar shape on coarser grids, `PULSE_RANGES`
  in `src/lib/pulse.ts`). `end_ms` lives on each `UsagePulseProvider` (cards can
  be at different points on the grid), and a full quota tick must preserve the
  published map rather than recomputing all cards. Refresh and graph-view
  settings live in `data/settings.json` via `src/settings/pulseSettings.ts`:
  global default 20s refresh / 15-minute view, per-card overrides (`cards`,
  `card_views`; view options 15 min / 1 h / 8 h / 24 h), and smart-quiet (on by
  default: a pulse-tracked card with no token movement for 5m drops to a 5m
  cadence until movement or a manual card Refresh resets it). The UI polls
  `/api/quota-state?provider=<id>` per card at the same effective cadence — do
  not turn this back into one global poll. Kimi's current CLI writes the new
  `StatusUpdate` wire format under `~/.kimi/sessions/**/wire.jsonl`, and its
  model is resolved from the startup `Using LLM model` line in
  `~/.kimi/logs/kimi.log` (subagent sessions inherit their parent session's
  model); the legacy `~/.kimi-code/sessions/**/wire.jsonl` (`usage.record`,
  carries its own `model`) is read as a second root of the same source. A Kimi
  model configured with provider `deepinfra` (e.g. `zai-org/GLM-5.2`) therefore
  attributes to the DeepInfra card. Antigravity CLI/desktop conversations write
  token usage to
  `~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl`
  (`PLANNER_RESPONSE` `input_tokens` / `cache_read_tokens` / `output_tokens`);
  that source forces the provider to `gemini` because its Gemini/Claude/GPT
  models all draw on the Antigravity account's pools, and stamps pulse `account`
  from `antigravity-cli/log/cli-*.log` conversation-to-email records so each
  per-account card draws only its own graph (`pulseKeyOf` in `src/lib/pulse.ts`).
  Every shown card gets an
  idle `usage_pulse` entry at daemon boot (and when a card is newly shown) so
  scheduling and smart-quiet work before that provider has local transcript
  activity. The UI draws the header sparkline only when the selected range has
  tokens — no tokens in range = no graph at all, leaving the header width to
  the provider name (do not draw an empty black box).
- **Adding a usage log source** is ONE entry in `SOURCES`
  (`src/scraper/usage/local-usage.ts` — label, roots, `matchName`, `parse`,
  optional `pruneDirs`/`listFiles`/`providerOverride`/`fallbackModel`); that
  single list feeds both the 1h/5h/24h tables and the header sparkline. Add
  `usage.logs` on the card for the tables. Never hardcode the log→card mapping
  outside `build.ts`; see
  [`docs/architecture.md#extending`](docs/architecture.md#extending).

### Cards

- **Card identity links use two URLs.** `url` is the provider console (the
  header chip and "open console" link); `website` is the company's own site and
  is where the footer logo + company name link. Do not derive one from the
  other when authoring a card — consoles sit on product domains (`claude.ai`,
  `chatgpt.com`, `grok.com`) that differ from the org's homepage. When a card
  omits `website`, the footer link falls back to `url`
  (`ProviderCard.tsx`); cards.md and dashboard.md document the same
  behavior.
- **Adding a card is a JSON edit, not a code change.** Personal cards live in
  `data/cards/<id>.json` (gitignored) or come from the Cards view /
  `PUT /api/cards/<id>`; `config/cards/<id>.json` is only for shipped defaults.
  **Shipped card JSON is read-only**: every write goes to the last `CARD_DIRS`
  entry (`data/cards` by default), so editing a shipped card creates an override
  and `DELETE` refuses shipped ids (hide with `shown: false`). Never write local
  edits into `config/cards`.
  The registry is the single source of identity: label, palette, console URL,
  order, aliases, declared windows. Do not reintroduce provider-id unions or
  `Record<Provider, …>` tables — `Provider` is deliberately `string` so runtime
  cards type-check. Spec: [`docs/cards.md`](docs/cards.md).
- **A card with no scraper still renders.** `collectCardBuckets()` in
  `src/scraper/collect.ts` synthesizes one UNAVAILABLE bucket per declared window
  ("no scraper registered"). To give a card real numbers, add a scraper in
  `src/scraper/providers/` and register it in `SCRAPERS` under the card id.
- **Declared windows are a promise.** `reconcileCardWindows()`
  (`src/scraper/cards.ts`) turns a missing measurement into an UNAVAILABLE row
  rather than dropping it. Windows marked `"optional": true` are the exception:
  their absence means the plan does not have that cap (ChatGPT 5h on some
  plans), so the row is hidden. It is skipped only when the scraper returned a
  provider-level placeholder (an unavailable bucket whose id is not a declared
  window) — that bucket is the card explaining itself. An unavailable *declared*
  window, such as Claude/ChatGPT's disabled backup row, does not suppress the
  rest. **Summary panels are disjoint by provider**: `unavailable` lists only
  providers with no usable window at all, so a provider in `available` never
  appears there. Both the JSON summary and the text renderer derive panels from
  `summarizeState()` in `src/server/summary.ts`. `available` requires at
  least 10% free headroom (`MIN_FREE_PCT` in `src/lib/availability.ts`) in
  every declared cap *kind* for at least one account — Claude's 5h and weekly
  caps stack, so an exhausted 5h session blocks the account even when the weekly
  row has room, while Antigravity's per-pool weeklies share a kind and only need
  one routable pool — or a meter-only provider. A cooled-down plan remains
  available only when a metered backup is both enabled
  (`capacity.backup_enabled === true`) and funded; those providers are also
  listed in `summary.backup` so the UI can flag paid overflow. The same
  `hasRoutingHeadroom`/`accountHasHeadroom` rules gate `next_pick`
  (`nextPickEligible`): a window behind an exhausted sibling cap, or with under
  10% free itself, is never the next pick. On accounts with plan windows, a
  metered row is eligible for `next_pick` only via `usableBackup` (enabled +
  funded); pure meter-only accounts keep non-unavailable metered rows eligible.
- **A plan window can be priority 999 at 0% used.** `gateBlockedPlanWindows()`
  (`src/lib/availability.ts`) runs after `enrichBucket()` in every pipeline
  (daemon, per-card refresh, mock). When an account fails the 10%-in-every-kind
  rule, all of its plan windows are stamped `waste_risk: 'NONE'` and
  `routing_priority: 999` so the stacked cap, not the individual bar, decides
  routability. Never assume `999` means `used_pct >= 99`; do not remove the gate
  and reintroduce a CRITICAL 5h row behind an exhausted weekly cap. Metered rows
  are exempt.
- **`shown: false` means "hidden template, not capacity".** Hidden cards must
  be excluded from the scraper (`collectCardBuckets`), mock generation,
  catalog/usage build, the dashboard grid, `buildResponse()` summary numbers,
  the text renderer and `cards_without_data`. They still appear in
  `GET /api/cards` and the Cards view so they can be shown. A new provider card
  defaults to `"shown": false` unless it is meant to be live. The zod schema
  still accepts the legacy `enabled` field.
- **Card ids are join keys** with `state.json` `provider`, the JSON filename and
  the UI's saved drag order (`cardKey()`). Treat them as append-only.
- **Billing dates are declared or provider-reported, never inferred.** A scraper
  that can read a real renewal date attaches `renewal` to one bucket; every
  other card declares `billing: { cycle, date }` in JSON (any known charge date —
  the next one is computed). Do not derive a cadence from usage windows. See
  [`docs/cards.md#renewal--billing-dates`](docs/cards.md#renewal--billing-dates).
- **Palette classes must stay in `src/ui/lib/meta.ts`.** Cards store a palette
  *name*; Tailwind only scans `.ts/.tsx` sources, so class strings loaded from
  JSON would never reach the CSS bundle.
- **Card JSON is validated with zod at load time (`src/cards/spec.ts`), not by
  `tsc`.** One bad file must never take the dashboard down: the loader reports
  `{file, message}` in `GET /api/cards` and `/api/health`, and keeps the previous
  good version of that card. Run `npm run cards:check` before committing.
- Single-card refresh is `POST /api/cards/<id>/refresh`; its merge semantics are
  documented in [`docs/api.md#card-api`](docs/api.md#card-api).

### UI

- React 18 function components + Tailwind. No state library; UI-only helpers
  live in `src/ui/lib/` (`specs.ts` for card lookups, `meta.ts` for palettes
  and status chips). Cross-layer pure helpers (metered selection, durations,
  window classification) live in `src/lib/`. The Cards view is
  `components/CardList.tsx` + `components/CardEditor.tsx`.
- **The catalog toggle only appears when it adds rows.** In `UsageTable`
  (`ProviderCard.tsx`) the "Show all N models" button is hidden when
  `noTraffic.length === 0` — every catalog model already has a usage row. An
  `observed` catalog is built from those rows, so without this rule an
  observed-only card would show a button that reveals nothing new.
- **Hidden 5h rows are hidden from every count.** A 0%-used `five_hour`
  row behind a fully spent weekly cap is dropped by the card body. The same
  rule lives in `isSuppressedWindow()` (`src/lib/windows.ts`) and must be used
  by the API summary and the text renderer, otherwise "Cooldown 4" will not
  match the three red rows on screen (the fourth is that hidden row, gated to
  999). Do not duplicate the condition in one layer only.
- **Keep `server.watch.usePolling` in `vite.config.ts`.** Native fs events can
  miss tool-written files (truncate/rewrite, atomic rename), leaving Vite's
  transform cache serving a stale or 0-byte module; the browser then fails to
  boot with "does not provide an export named …" and reusing the same `?t=` URL
  never recovers. Polling makes every settled write invalidate its module. A
  service restart clears a poisoned module graph.
- Keep comments explaining *why* (provider quirks, endpoint behavior), matching
  the existing dense-header style.

## This machine and secrets

- The dashboard runs as a hidden Windows logon task; see
  [`docs/operations.md#windows-logon-task-this-machine`](docs/operations.md#windows-logon-task-this-machine).
- User card overrides and runtime state are **plain files** under `data/` (or
  the `CARD_DIRS` paths). Never store them in the Windows registry or any other
  OS-specific store.
- Credential handling, credential-file etiquette and the pre-commit secret scan
  are documented in [`docs/setup.md#secrets`](docs/setup.md#secrets). Never
  commit `data/state.json` (it can contain account emails and usage data).
