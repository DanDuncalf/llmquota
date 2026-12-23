# Remaining Scrapers — Design (27 scraperless cards)

Date: 2026-12-22 · Status: planned, not implemented · Plans: [`../plans/2026-12-22-remaining-scrapers-index.md`](../plans/2026-12-22-remaining-scrapers-index.md)

## Goal

Account for every one of the 27 shipped cards that had no `SCRAPERS` entry: give a card a real scraper **only** where an honest, read-only, non-billable endpoint exists with env-only credentials, and record — with evidence — why the rest intentionally stay scraperless. "Implement all remaining scrapers" does not license fabricating numbers or adding cloud SDKs, cookie readers or request signers to fake quota (AGENTS.md: *never fabricate quota numbers*).

**Result: 7 cards get a scraper, 20 intentionally do not.**

## Background and verified baseline (re-measured 2026-12-22)

| Fact | Value | How measured |
|---|---|---|
| Commit / tree | `a3fbfcf` on `master`, clean | `git status`, `git log` |
| `npm test` | 197 pass, 0 fail | ran |
| `npm run typecheck` | clean (`tsc --noEmit` covers `src/` only — tests are executed by `tsx`, not type-checked) | ran |
| `npm run cards:check` | `cards: 47`, `cards:check OK`, no `warn` | ran |
| `config/cards/*.json` | 47 files | listed |
| `SCRAPERS` keys | 20 (`src/scraper/collect.ts:40-61`) | read |
| Hard-coded count assertions | exactly two, both `assert.equal(Object.keys(SCRAPERS).length, 20);` at `test/unit.test.ts:6443` (gemini-app test) and `:7138` (trae test) | grep |
| Focused test command | `npx tsx --test --test-name-pattern="^llama-cpp:" test/unit.test.ts` → 12 pass | ran |
| Working-tree line endings | CRLF (`core.autocrlf=true`; index is LF) — plans use single-line edit anchors | `git ls-files --eol` |
| `qwen.ts` | 32 lines, already registered as `qwen`; returns one UNAVAILABLE row ("no public quota endpoint"). It is the precedent for an honest "no endpoint" card, and it overlaps none of the 27. | read |

How a scraperless card renders today: `collectCardBuckets()` → `synthesizeUnavailable(card, 'no scraper registered for this card yet …')` gives one UNAVAILABLE row (a card declaring `windows: []` gets a single `<id>-plan` placeholder). That is the correct, honest rendering for the 20 cards below, so they keep `"shown": false` and `"windows": []` untouched.

**Verification method used for this plan.** Every provider module, test block, card JSON and docs edit in the plans was applied, in the documented order, to a scratch copy of the repo (`.superpowers/sdd/verify/`, gitignored) and executed there: `tsc --noEmit` clean, `npm test` = **247 pass / 0 fail**, `cards:check OK`. The plan files embed those exact verified files, so the code in the plans is the code that passed. No tracked file in the real tree was modified, no credentialed request was made, and probes were unauthenticated `GET`s only.

## Coverage matrix (all 27 cards)

Dispositions: **PW** plan-window · **MB** metered-balance · **IO** info-only · **NS** intentionally-no-scraper. Plan·task numbering is `plan N · task M` (lowercase, per plan file).

| # | Card id | Disp. | Credential env | Primary read-only endpoint | Emitted ids | Implemented by | Confidence |
|---|---|---|---|---|---|---|---|
| 1 | `azure-openai` | NS | — | none (Entra / Cost Management) | — | none — intentionally scraperless (plan 4 · task 1 records it) | high |
| 2 | `baidu` | NS | — | none (AK/SK signing) | — | none (plan 4 · task 1) | medium |
| 3 | `bedrock` | NS | — | none (SigV4; Cost Explorer $0.01/req) | — | none (plan 4 · task 1) | high |
| 4 | `cerebras` | NS | — | none | — | none (plan 4 · task 1) | medium |
| 5 | `chutes` | NS | — | `GET api.chutes.ai/users/me/{subscription_usage,quotas}` exist but are untyped | — | none (plan 4 · task 1) | high |
| 6 | `cohere` | NS | — | none | — | none (plan 4 · task 1) | medium |
| 7 | `fireworks` | IO | `FIREWORKS_API_KEY[_n]`, `FIREWORKS_ACCOUNT_SLUG[_n]` | `GET api.fireworks.ai/v1/accounts` → `GET /v1/accounts/{slug}/billing/summary` | `fireworks-spend[-n]` (optional) | plan 3 · task 3 | medium (source-verified, not live) |
| 8 | `google` | NS | — | none | — | none (plan 4 · task 1) | medium |
| 9 | `groq` | NS | — | none (console cookie only) | — | none (plan 4 · task 1) | high |
| 10 | `huggingface` | IO | `HF_TOKEN[_n]` | `GET huggingface.co/api/settings/billing/usage-v2?startDate&endDate` | `huggingface-spend[-n]` (optional) | plan 3 · task 4 | medium (undocumented response) |
| 11 | `hunyuan` | NS | — | none (TC3 signing) | — | none (plan 4 · task 1) | high |
| 12 | `hyperbolic` | MB | `HYPERBOLIC_API_KEY[_n]` | `GET api.hyperbolic.xyz/billing/get_current_balance` | `hyperbolic-balance[-n]` | plan 1 · task 3 | medium (unit unverified → raw credits) |
| 13 | `lambda` | NS | — | none | — | none (plan 4 · task 1) | medium |
| 14 | `lmstudio` | NS | — | none (local runtime, no quota) | — | none (plan 4 · task 1) | high |
| 15 | `mistral` | NS | — | none (admin cookie only) | — | none (plan 4 · task 1) | high |
| 16 | `nebius` | NS | — | none (feature request open) | — | none (plan 4 · task 1) | medium |
| 17 | `novita` | MB | `NOVITA_API_KEY[_n]` | `GET api.novita.ai/openapi/v1/billing/balance/detail` | `novita-balance[-n]` | plan 1 · task 2 | high (official docs) |
| 18 | `ollama` | NS | — | none (local daemon; AGENTS.md pins it scraperless) | — | none (plan 4 · task 1) | high |
| 19 | `opencode-zen` | PW | `OPENCODE_API_KEY[_n]` | `GET opencode.ai/zen/go/v1/usage` | `opencode-zen-{5h,weekly,monthly}[-n]` (optional), `opencode-go-usage[-n]` placeholder | plan 2 · task 2 | medium-high (two independent clients, not live) |
| 20 | `replicate` | NS | — | none (cookie only) | — | none (plan 4 · task 1) | high |
| 21 | `requesty` | NS | — | none (management key + key UUID, usage only) | — | none (plan 4 · task 1) | medium |
| 22 | `sambanova` | NS | — | none | — | none (plan 4 · task 1) | medium |
| 23 | `siliconflow` | NS | — | `GET /v1/user/info` retired (410) | — | none (plan 4 · task 1) | medium-high |
| 24 | `together` | IO | `TOGETHER_API_KEY[_n]` (project key) | `GET api.together.ai/v1/billing/usage?month&granularity=day&limit=1000` | `together-spend[-n]` (optional) | plan 3 · task 2 | high (official OpenAPI) |
| 25 | `vercel-ai` | PW (+MB credits) | `AI_GATEWAY_API_KEY[_n]` | `GET ai-gateway.vercel.sh/v1/credits` | `vercel-ai-5h[-n]` (optional), `vercel-ai-balance[-n]` | plan 2 · task 1 | high (official REST reference) |
| 26 | `vertex` | NS | — | none (gcloud ADC / Cloud Monitoring) | — | none (plan 4 · task 1) | high |
| 27 | `volcengine` | NS | — | none (AK/SK V4 signing) | — | none (plan 4 · task 1) | medium |

**Counts:** PW 2 (`vercel-ai`, `opencode-zen`; `vercel-ai` also emits the funded-credits row) · MB 2 (`novita`, `hyperbolic`) · IO 3 (`together`, `fireworks`, `huggingface`) · NS 20. 2 + 2 + 3 + 20 = 27 ✓.

**`SCRAPERS` end state:** 20 + 7 = **27 keys**. Ends of plans: Plan 1 → 22, Plan 2 → 24, Plan 3 → 27, Plan 4 → 27. The 20 scraperless ids are exactly the NS rows. Test totals: baseline 197 → Plan 1 211 → Plan 2 225 → Plan 3 246 → Plan 4 247.

### Probe evidence (unauthenticated `GET`, no tokens, nothing billable)

| URL | Result | Reading |
|---|---|---|
| `ai-gateway.vercel.sh/v1/credits` | 401 `Missing Authorization header` | exists, auth-gated |
| `api.novita.ai/openapi/v1/billing/balance/detail` | 401 `UNAUTHORIZED` (a nonexistent sibling path also 401s) | **inconclusive for existence** — evidence is Novita's official docs |
| `api.hyperbolic.xyz/billing/get_current_balance` | 401 `Not authenticated`; a nonexistent `/billing/…` path → 404 | route exists |
| `opencode.ai/zen/go/v1/usage` | 401 `AuthError` | exists |
| `api.together.ai/v1/billing/usage` | 401 `UNAUTHORIZED` | exists |
| `api.fireworks.ai/v1/accounts`, `…/accounts/x/billing/summary` | 401 `You must provide an API key` | exist |
| `huggingface.co/api/settings/billing/usage-v2` | 401 | exists |
| `api.chutes.ai/users/me/{subscription_usage,quotas}` | 401 `Can't find a user with that api key` | exist, response schema untyped in Chutes' own OpenAPI (`type: string`) |
| `api.siliconflow.com/v1/user/info` | **410** `{"code":20092,"message":"This endpoint is deprecated and is no longer available."}` | retired |
| `api.siliconflow.cn/v1/user/info` | 401 `{"code":30014}` (unauth fails before retirement is visible) | inconclusive; CodexBar documents the China API as retired on 2026-08-14 |
| `api.sambanova.ai/v1/models` 200 (public); cerebras 403; cohere/mistral/groq/nebius `…/v1/models` 401 | model-list routes only | no balance routes surfaced |

## Per-provider design (the 7 scrapers)

Common shape for every scraper: `export async function scrapeX(deps?: { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number; cache? })` (zero-arg assignable to `ProviderScraper`); keys via `keyedAccounts(BASE, env)` → one row group per account with `account` stamped and `-2`, `-3` id suffixes (`keyAccountName`/`accountModelSuffix`); a single request per account over `httpJsonMeta` (timeout `AbortController` cleared in `finally`, `redirect: 'manual'`, bearer to one hardcoded host); every failure → `unavailableBucket` via `describeHttpFailure(name, err)` (status only); never throws, never calls `enrichBucket`/`finalizeBuckets`. Failure rows always use the card's **declared** window id (or, for `opencode-zen`, one undeclared placeholder) so `reconcileCardWindows` never synthesizes a duplicate.

### `novita` — MB — plan 1 · task 2
- **Request:** `GET https://api.novita.ai/openapi/v1/billing/balance/detail`, `Authorization: Bearer $NOVITA_API_KEY`, `Accept: application/json`.
- **Response** (official docs): `{ availableBalance, cashBalance, creditLimit, pendingCharges, outstandingInvoices }`, every value an integer **string** in **1/10000 USD** (`10000` = $1.00; docs example `availableBalance "1000000"` = $100). `availableBalance = cashBalance + creditLimit` in the example, i.e. spendable.
- **Mapping:** declared window `novita-balance` (`kind: metered`, `tier: metered`, `display: currency`, non-optional). `availableBalance / 10000` → `meteredBucket` `balance_usd` (`roundMoney`), `backup_enabled: true`, `limit_label: "Prepaid credits"`, notes `$X available ($cash cash + $credit credit limit)`. No reset (rollover wallet).
- **Failures:** `<= 0` → UNAVAILABLE `Novita balance is $0.00 — top up to use it as backup`; non-numeric/missing → `Novita response had no valid availableBalance (shape changed)`; HTTP → `Novita key rejected (HTTP 401|403)`, `rate limited (HTTP 429)[ — retry in Ns]`, `redirect not followed (HTTP 3xx)`, `request failed (HTTP n)`, `request failed, timed out or returned invalid JSON`; no key → `set NOVITA_API_KEY (novita.ai console → API Keys)`.
- **Sources:** https://novita.ai/docs/api-reference/basic-get-user-balance.md . **Risk:** none known; the older `GET /v3/user` returns `credit_balance` on the same ×10,000 scale but is not used.

### `hyperbolic` — MB — plan 1 · task 3
- **Request:** `GET https://api.hyperbolic.xyz/billing/get_current_balance`, bearer key.
- **Response:** `{ "credits": <number> }` per two independent open-source clients (quotacanary-oss adapter + test fixture, Hyperbolic-AgentKit/Eliza plugin). The **unit is not published**: one adapter treats `credits 1000` as $10, the AgentKit doc calls it USD. Not provable from source → reported as **raw credits** (`balance_credits`, `backup_enabled: true`, `display: currency` like ChatGPT's credits row) and **never converted to USD**.
- **Mapping:** window `hyperbolic-balance` ("Credits"); notes `N credits (units as reported by Hyperbolic, not converted to USD)`. `<= 0` → UNAVAILABLE `Hyperbolic balance is N credits — top up to use it as backup`.
- **Sources:** https://www.mintlify.com/HyperbolicLabs/Hyperbolic-AgentKit/api/hyperbolic/get-current-balance · https://github.com/noamdorr/quotacanary-oss (`src/lib/adapters/hyperbolic.ts`). **Risk:** unit and exact field must be confirmed once with a live key (plan 1 notes).

### `vercel-ai` — PW (+MB) — plan 2 · task 1
- **Request:** `GET https://ai-gateway.vercel.sh/v1/credits`, `Authorization: Bearer $AI_GATEWAY_API_KEY` (a team AI Gateway key).
- **Response** (Vercel REST reference, `lastUpdated 2026-12-17`): `{ balance: "95.50", total_used: "4.50", token_pass: null | { remaining: "12.34", resets_at: ISO, window: null | { limit: "4.00", used: "1.25", started_at: ISO|null, resets_at: ISO|null } } }` — all amounts decimal **USD strings**. `balance` excludes Token Pass credit.
- **Mapping:** `vercel-ai-balance` (non-optional, `metered`/`currency`): `balance_usd`, `backup_enabled: true`, notes `$X credits left · $Y used to date`; `<= 0` → UNAVAILABLE `… credits balance is $0.00 — add credits to use it as backup` (the window row, if any, still reports). `vercel-ai-5h` (**optional**, `kind five_hour`, `tier periodic_fixed`, `hours 5`, `percent`): `free = min(limit − used, token_pass.remaining)`, `used_pct = roundPct((1 − free/limit)·100)`; reset = `window.resets_at`, or `token_pass.resets_at` when the monthly remainder is the binding limit; an idle window (no `resets_at`) → `reset_unknown: true` (risk NONE at `PRIORITY.UNKNOWN_RESET`). Bad `limit`/`used` → UNAVAILABLE on `vercel-ai-5h`, credits unaffected. No pass/window → no 5h row (optional).
- **Why a window *and* a funded backup:** Vercel documents that once the pass (or its 5h window) is spent, requests draw on team credits — exactly the plan-row + paid-overflow shape the availability gate models.
- **Sources:** https://vercel.com/docs/ai-gateway/sdks-and-apis/rest-api.md · CodexBar `docs/vercel.md` (same headroom formula). **Risk:** the doc's sample values are illustrative — confirm once with a real key.

### `opencode-zen` — PW — plan 2 · task 2
- **Request:** `GET https://opencode.ai/zen/go/v1/usage`, `Authorization: Bearer $OPENCODE_API_KEY`, `Accept`, `User-Agent: llmquota`.
- **Response** (oh-my-pi `usage/opencode-go.ts` + CodexBar `OpenCodeGoUsageFetcher`): `{ usage: { rolling|weekly|monthly: { status: "ok"|"rate-limited", percent: 0–100 (USED, floored int), resetsAt: ISO } } }`. 403 = no OpenCode **Go** subscription.
- **Scope decision:** this is the Go subscription's windows, served from the Zen host and keyed by the same `OPENCODE_API_KEY`. The pay-as-you-go **Zen wallet** (`billing/status`, `balanceMicroCents`) is console-cookie only and is deliberately not read. The card keeps its id/aliases; no new card file.
- **Mapping:** all three windows `optional: true`, `percent`: `opencode-zen-5h` (`five_hour`, `rolling_window`, 5h), `opencode-zen-weekly` (`weekly`, `periodic_fixed`, 168h), `opencode-zen-monthly` (`monthly`, `periodic_fixed`, **no `hours`** — it anchors on the subscription anniversary). `rate-limited` → `used_pct 100`. Request-level failure/no usage object → ONE undeclared placeholder `opencode-go-usage[-n]` (suppresses synthesized rows); a malformed single window → UNAVAILABLE on its own declared id.
- **Failures:** 403 → `OpenCode key rejected (HTTP 403) — usage windows need an OpenCode Go subscription`; others via `describeHttpFailure('OpenCode', …)`.
- **Risk:** oh-my-pi also sends an `x-opencode-session` install id ("required from 09/06" in its comment) while CodexBar sends only `Authorization`/`Accept`/`User-Agent`; the plan follows CodexBar and documents the fallback (plan 2 notes).

### `together` — IO — plan 3 · task 2
- **Request:** `GET https://api.together.ai/v1/billing/usage?month=<UTC YYYY-MM>&granularity=day&limit=1000`, bearer **project** API key.
- **Response** (official OpenAPI): `{ currency: "USD", next_cursor: null|string, data: [{ date, line_items: [{ type: "usage"|"fixed", cost: "<decimal USD string>", applied_credit? }] }] }`, data through yesterday (UTC), up to 1 h behind.
- **Why INFO, not a balance or `spend_usd`:** it reports spend only — no balance, no limit. Together is prepaid, so a spend-only `metered` row would be next-pick eligible on a meter-only account with no evidence the wallet is funded. `infoBucket` (`balance_count` USD to 2 dp, unit `USD spent this month`) never routes.
- **Rules:** sum every `cost` (credit-covered usage included); non-USD, non-null `next_cursor`, missing `line_items`, or an invalid/negative `cost` → UNAVAILABLE (never a partial total). 403 → `Together key rejected (HTTP 403) — billing usage needs a project API key`. Memoized 5 min (failure 60 s, longer after 429 `Retry-After`), key = `hashKey(token):suffix:month`.
- **Source:** https://docs.together.ai/reference/billing-usage.md . **Confidence:** high.

### `fireworks` — IO — plan 3 · task 3
- **Requests:** `GET https://api.fireworks.ai/v1/accounts` (skipped when `FIREWORKS_ACCOUNT_SLUG[_n]` is set) → exactly one slug required, then `GET /v1/accounts/{slug}/billing/summary?startTime=<now−30d ISO>&endTime=<now ISO>`.
- **Response** (CodexBar `fireworks.js`): `{ lineItems: [{ totalCost: { currencyCode: "USD", units: "<int string>", nanos: <int> } }] }`; cost = `units + nanos/1e9`, USD only. Fireworks has **no balance API** (CodexBar documents this) → `infoBucket` `fireworks-spend` ("30-day spend", unit `USD spent, last 30 days`).
- **Rules:** 0 or several accounts without a slug → UNAVAILABLE (never guesses the org); non-empty `lineItems` with no valid rated USD item → UNAVAILABLE; missing/`[]` `lineItems` with a known slug → `$0.00`. The oh-my-pi *Nexus plan* windows (`nexusPlanUsage`) are a different Fireworks product, need an install lookup and three calls, and are **not** built.
- **Source:** https://github.com/steipete/CodexBar (`docs/fireworks.md`, `Resources/Plugins/fireworks.js`). **Confidence:** medium (source-verified, not live).

### `huggingface` — IO — plan 3 · task 4
- **Request:** `GET https://huggingface.co/api/settings/billing/usage-v2?startDate=<unix start of UTC month>&endDate=<unix now>`, `Bearer $HF_TOKEN` (classic read, or fine-grained with *Billing read*; 403 otherwise).
- **Response** (OpenAPI path exists; body undocumented; fields from CodexBar's live-checked plugin): `{ usage: { inferenceProviders: { usedNanoUsd, includedNanoUsd, limitNanoUsd?, numRequests? } } }` in **nano-USD**. `billable = max(0, used − included)/1e9` — what the billing UI charges. The report cutoff is **not** a reset; the prepaid wallet is browser-session-only and not read.
- **Mapping:** `infoBucket` `huggingface-spend` (unit `USD billable this month`); notes carry gross/included/limit. Missing/negative/non-numeric used or included → UNAVAILABLE `…missing inferenceProviders usage (shape changed)`.
- **Confidence:** medium — the response is undocumented upstream, so it fails closed.

### Shared module: `ttl-cache.ts` (plan 3 · task 1)
`memoTtl(cache, key, nowMs, compute)` + `hashKey` + `failureTtlMs`: ~35 lines, used by three providers (the ≥2 threshold). Injected `nowMs`/`cache` make tests sleep-free; the key is a sha-256 prefix of the credential, never the credential.

## Intentionally scraperless — the 20 (evidence)

Each of these fails the bar *read-only + env-only credential + non-billable + documented/verified response + no cookie/SDK/signing*. They keep `shown: false`, `"windows": []` and render the single UNAVAILABLE row described above.

| Card | Evidence-based reason | Sources |
|---|---|---|
| `azure-openai` | No quota/balance read with the resource key; spend/quota are Azure Cost Management / Resource Manager behind Entra tokens. CodexBar's own provider only validates a deployment. | CodexBar `docs/azure-openai.md` |
| `baidu` | Qianfan balance needs Baidu Cloud AK/SK signing; no key-auth balance route found. | search results (no Qianfan doc surfaced) |
| `bedrock` | SigV4 + Cost Explorer (billed $0.01 **per request**) or CloudWatch; polling would add AWS charges. | CodexBar `docs/bedrock.md` |
| `cerebras` | Usage/billing console-only. | inference-docs.cerebras.ai (console pages) |
| `chutes` | Endpoints exist (401 probes) but Chutes' OpenAPI types both responses as `string`; CodexBar needs ~300 lines of heuristic key-guessing. | `api.chutes.ai/openapi.json`; CodexBar `docs/chutes.md` |
| `cohere` | Per-key rate limits only. | — |
| `google` | AI Studio/Gemini API has no quota/balance endpoint for an API key. Distinct from `gemini`, `gemini-app` (untouched). | — |
| `groq` | Spend/usage only via the console Stytch session; API keys see per-minute rate-limit headers on inference responses. | CodexBar `docs/groq.md` |
| `hunyuan` | Tencent `DescribeAccountBalance` is TC3-signed and reports the whole cloud account, not Hunyuan quota. | intl.cloud.tencent.com/document/api/555/50284 |
| `lambda` | No balance/usage API in Lambda Cloud or Inference API. | docs.lambda.ai billing page |
| `lmstudio` | Local runtime, no quota. A status row would only repeat the `llama-cpp` runtime pattern; see D9. | — |
| `mistral` | Billing/credits only to an `admin.mistral.ai` session. | CodexBar `docs/mistral.md` |
| `nebius` | Token Factory has no balance endpoint (idea open on ideas.nebius.com). | docs.tokenfactory.nebius.com billing |
| `ollama` | Local daemon; AGENTS.md: local `ollama` "stays an untouched local runtime template with no scraper"; Ollama Cloud is the separate `ollama-cloud` card. | AGENTS.md |
| `replicate` | Spend/credit only to a replicate.com session; the API token is not a website credential. | CodexBar `docs/replicate.md` |
| `requesty` | Only per-key usage stats via a management key + key UUID (`GET api-v2.requesty.ai/v1/manage/apikey/{id}/usage`, request body); no balance. | docs.requesty.ai |
| `sambanova` | No balance/usage API found. | — |
| `siliconflow` | `GET /v1/user/info`: `.com` → HTTP 410 (code 20092); China API retired 2026-08-14 per CodexBar; console-session only. | probe; CodexBar `docs/siliconflow.md` |
| `vertex` | Cloud Monitoring needs gcloud ADC OAuth. | CodexBar `docs/vertexai.md` |
| `volcengine` | `QueryBalanceAcct` needs AK/SK V4 signing. | volcengine/byteplus signature docs |

## Shared design decisions

- **Multi-account.** All seven are independent key-based accounts, so the numbered-env convention applies (`keyedAccounts`): `X_API_KEY`, `X_API_KEY_2`, optional `X_API_KEY_LABEL[_n]`, one card, rows per account, a single unlabeled account renders exactly as a single account. Single-account-only exceptions are not needed here (no Windsurf/Kiro-style org mixing); `fireworks` additionally reads a per-account `FIREWORKS_ACCOUNT_SLUG[_n]`.
- **Helpers.** Everything reuses `base.ts` (`httpJsonMeta`, `HttpError`, `strictNumber`, `timestampMsFrom`, `roundMoney`, `roundPct`, `keyedAccounts`, `keyAccountName`, `accountModelSuffix`, `unavailableBucket`, `meteredBucket`, `planWindowBucket`, `infoBucket`). Two tiny additions justified by ≥2 users: `keyedAccounts(baseVar, env = process.env)` (backward compatible; all seven take an injected env) and `failure-reason.ts` `describeHttpFailure` (all seven), both in plan 1 task 1; `ttl-cache.ts` (three users) in plan 3 task 1.
- **Declared-window pattern.** Balance/spend scrapers declare one window and put failures on that id (single clean row). `vercel-ai` declares an optional 5h window beside a non-optional balance. `opencode-zen` declares three optional windows and uses one undeclared placeholder (`opencode-go-usage`) for request-level failure so the siblings are suppressed (tested against `reconcileCardWindows`).
- **Plans/batches (why this grouping):** Plan 1 balances (foundation + two simplest wallet providers), Plan 2 plan-window gateways, Plan 3 spend INFO rows (+ the cache they alone need), Plan 4 audit (docs + a pinned test). Dependencies are linear: 1 → 2 → 3 → 4; each plan leaves a green, committed tree.
- **Count assertions.** The two hard-coded `20`s are relaxed **once**, in plan 1 task 1, to `>= 20` (those tests already pin the keys they care about). The exact total (27) and the 20 absent ids are pinned once, at the end, by the `scraperless audit` test.

## What we are NOT building (Ponytail)

- No cookie readers, browser stores, DPAPI, `gh`/CLI credential files, or session cookies (Groq, Mistral, Replicate, SiliconFlow console, OpenCode Zen wallet).
- No SigV4 / TC3-HMAC / Volcengine-V4 / Baidu BCE signing, no cloud SDKs, no `gcloud` ADC (Azure, Bedrock, Vertex, Volcengine, Hunyuan, Baidu).
- No inference/chat probes to read `x-ratelimit-*` headers (burns quota/money) — kills Groq, Cerebras, Cohere "rate limit" cards.
- No heuristic key-guessing parser for Chutes; no Fireworks *Nexus* plan windows; no Together org-wide route; no Requesty per-key management flow; no pagination loop for Together (one page covers a month; an unexpected cursor fails closed).
- No UI change, no new card JSON, no version bump, no `dist-ui` rebuild, no `base.ts` generic frameworks.
- No LM Studio / Ollama runtime info rows (D9).

## Decisions and assumptions

(Made without asking — the run is non-interactive; each lists the alternative and why this wins.)

1. **Seven scrapers, twenty honest non-scrapers.** Alternative: ship 27 scrapers with guessed/console-scraped numbers. Rejected: AGENTS.md forbids fabricated quota; the evidence above shows no honest endpoint for 20.
2. **Deps inject `fetchJson: typeof httpJsonMeta`, not raw `fetch`.** Alternative: per-file raw `fetch` + `AbortController`. `httpJsonMeta` already clears its timeout in `finally`, defaults to `redirect: 'manual'`, and never echoes bodies in parse errors; precedent: `ollama-cloud.ts`. Tests still assert method/headers/`redirect` passed in `init`.
3. **`keyedAccounts` gains an optional `env` argument** instead of tests mutating `process.env` — backward compatible, removes global-state tests.
4. **An empty wallet is UNAVAILABLE, not `$0`.** `nextPickEligible` treats any non-unavailable metered row on a meter-only account as eligible regardless of `backup_enabled` (AGENTS.md), so a `$0` row could win next pick. DeepSeek's `$0` row predates this rule and is out of scope.
5. **Hyperbolic credits stay raw credits.** Alternative `credits/100` USD (one community adapter). The unit is unproven; AGENTS.md forbids converting credits without a denominator.
6. **Spend-only providers are INFO rows.** Alternative `meteredBucket.spend_usd` (DeepInfra precedent). Together/Fireworks/HF expose no balance and Together is prepaid, so a metered row would imply routable money.
7. **`opencode-zen` hosts the OpenCode *Go* windows.** Alternative: new `opencode-go` card (would break "47 cards"). The Zen wallet is cookie-only and skipped.
8. **SiliconFlow stays scraperless** although `/v1/user/info` is documented: `.com` returns 410 and CodexBar documents the retirement; shipping a scraper for a retired endpoint would be permanent UNAVAILABLE.
9. **LM Studio and Ollama: no scrapers** (both). The prompt's override condition (share a clean local-runtime info pattern) is satisfied technically, but `llama-cpp` already is that pattern; two more rows add a runtime-status chip for hidden templates, would require editing the AGENTS.md invariant ("local `ollama` … no scraper") and its pinned `SCRAPERS['ollama'] === undefined` assertions, and have no quota value. Minimal option chosen; recorded in the matrix, docs and the audit test.
10. **Docs counts in one place.** `docs/cards.md` ("20 scraper-backed + 27 templates") is rewritten once in plan 4 instead of seven sequential brittle edits; it is knowingly stale between plans 1–3 (stated in each plan).
11. **Vercel headroom uses `min(window free, pass remaining)`** (CodexBar's rule) so a nearly-spent monthly pass does not look like a free 5h window.
12. **Failures are cached briefly (60 s) for spend providers** so a revoked key or 429 does not hit the endpoint every 60 s tick.
13. **Plan code was executed, not just written** (scratch verification, 247 tests) so no plan step contains uncompiled code.

## Self-review

- **Placeholders/TBD:** none; every code step is complete, verified TypeScript/JSON/markdown embedded from the validated files.
- **All 27 accounted for:** matrix rows 1–27 (7 scrapers + 20 NS); the 20 NS ids equal the ids in the pinned `scraperless audit` test and the `docs/setup.md` table; the 7 scraper ids equal the 7 `SCRAPERS` additions.
- **Arithmetic:** `SCRAPERS` 20 → 22 → 24 → 27 → 27; tests 197 → 199 → 205 → 211 → 219 → 225 → 227 → 233 → 240 → 246 → 247 (per-task counts 2, 6, 6, 8, 6, 2, 6, 7, 6, 1).
- **Consistency:** declared window ids, emitted `model_id`s and placeholder ids agree per provider (tests assert `reconcileCardWindows` returns the delivered rows unchanged on every healthy and failure path); `cards:check` stays at 47 with zero `warn` (no `metered` + `percent` window).
- **Contracts:** AGENTS.md invariants honored — pure data producers, no fabricated numbers, info rows never route, `reset_unknown` only for idle Vercel windows, hidden cards stay hidden, card ids append-only, `dist-ui` untouched, `data/state.json` never written.
- **Residual risk:** live (credentialed) behavior of all seven endpoints is unverified by design; each plan lists the single human check per provider.
