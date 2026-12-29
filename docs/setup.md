# Setup and credentials

Configure and connect each provider. For install and first run, see
[`../README.md#install-2-minutes`](../README.md#install-2-minutes). For the
product overview and documentation index, see [`../README.md`](../README.md).

Environment variables already present in your OS/user environment always win, so
`.env` is only needed for values you don't have set globally. See
[`.env.example`](../.env.example) for every knob.

## Tracked cards and their credentials

| Card id | Label | Quota source | Credential | Endpoint |
|---|---|---|---|---|
| `anthropic` | Claude | OAuth or claude.ai session | `~/.claude/.credentials.json` or `CLAUDE_SESSION_KEY` | `api.anthropic.com/api/oauth/usage` · `claude.ai/api/organizations/{org}/usage` |
| `openai` | ChatGPT | Codex session | `~/.codex/auth.json` (`codex login`) | `chatgpt.com/backend-api/wham/usage` |
| `gemini` | Antigravity | Antigravity / Code Assist OAuth, one card per account | `~/.gemini-profiles/<slug>/.gemini/oauth_creds.json` (`llmquota gemini-login`) | `daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuota` + `…:retrieveUserQuotaSummary` (merged pools) |
| `moonshot` | Kimi | Kimi Code Plan + backup wallet | `KIMI_API_KEY` (`sk-kimi-…`) or the Kimi Code OAuth credential file (self-refreshed); optional `KIMI_WEB_TOKEN` web refresh token for the monthly total cap | `api.kimi.com/coding/v1/usages` · `www.kimi.ai/apiv2/.../GetSubscriptionStats` |
| `minimax` | MiniMax | MiniMax coding plan | `MINIMAX_API_KEY` (`sk-cp-…`) | `api.minimax.io/v1/token_plan/remains` |
| `deepinfra` | DeepInfra | API key (metered spend) | `DEEPINFRA_API_KEY` | `api.deepinfra.com/payment/usage` |
| `deepseek` | DeepSeek | API key (metered balance) | `DEEPSEEK_API_KEY` | `api.deepseek.com/user/balance` |
| `deepseek` (usage) | DeepSeek | Platform dashboard | `DEEPSEEK_PLATFORM_TOKEN` (browser session token, not the API key) | `platform.deepseek.com/api/v0/usage/amount` |
| `openrouter` | OpenRouter | Prepaid credit pool, all models | `OPENROUTER_API_KEY` (`sk-or-v1-…`) | `openrouter.ai/api/v1/credits` · `openrouter.ai/api/v1/auth/key` |
| `zai` | Z.ai GLM Coding Plan | 5h + weekly credit windows | `ZAI_API_KEY` | `api.z.ai/api/monitor/usage/quota/limit` (community-observed) |
| `github-copilot` | GitHub Copilot | Monthly premium requests | none — shells out to `gh` (its own login) | `gh api /copilot_internal/user` (internal endpoint) |
| `cursor` | Cursor | Legacy Cursor Models / Other Models monthly pools or unified Weekly pool; Enterprise `usage-summary` fallback + prepaid credits | `CURSOR_API_KEY` (`crsr_…` User key, not Admin) or `CURSOR_COOKIE` (only when key unset) | `api2.cursor.sh/auth/exchange_user_api_key` · `api2.cursor.sh/aiserver.v1.DashboardService/*` · `cursor.com/api/usage-summary` |
| `windsurf` | Windsurf (Devin Desktop) | Devin daily + weekly quotas (Route A) + positive overage USD; legacy monthly credits + `planEnd` renewal (Route B) | `WINDSURF_API_KEY` (`windsurf_api_key` from `devin auth login`) + `DEVIN_ORG_ID` | `app.devin.ai/api/{org}/billing/quota/usage` · `server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus` |
| `kiro` | Kiro | Monthly credits (plan-only excluding overage) + postpaid overage spend | `KIRO_API_KEY` (`ksk_…` from `https://app.kiro.dev` → API Keys; paid plans only) | `q.us-east-1.amazonaws.com/` (`AmazonCodeWhispererService.GetUsageLimits`) |
| `ollama-cloud` | Ollama Cloud | Monthly USD included credits (or legacy session/weekly pools) + purchased credits wallet | `OLLAMA_API_KEY` (from `https://ollama.com/settings/keys`) or none — local daemon proxy via `OLLAMA_HOST` without `Authorization` | `ollama.com/api/balance` (Bearer on key path only) · local `<OLLAMA_HOST>/api/balance` (no auth header) |
| `xai` | Grok | Consumer weekly or legacy monthly credit pool + optional prepaid wallet (hidden card) | `GROK_OAUTH_TOKEN` or read-only `~/.grok/auth.json` (`grok login`; `GROK_AUTH_PATH` override) | `cli-chat-proxy.grok.com/v1/billing?format=credits` · `cli-chat-proxy.grok.com/v1/settings` |
| `gemini-app` | Gemini App | Consumer Gemini web 5-hour session + weekly compute pools (hidden card) | `GEMINI_WEB_COOKIE` (full Cookie header from `https://gemini.google.com/usage` DevTools); optional `GEMINI_WEB_ACCOUNT_INDEX`, `GEMINI_WEB_LABEL` | `gemini.google.com[/u/N]/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery` |
| `trae` | Trae | Intl USD allowance (basic + bonus) or CN credits pool (hidden card, `shown: false`) | Intl: `TRAE_ACCESS_TOKEN` (IDE JWT); CN: `TRAE_COOKIE` (`.trae.cn` Cookie header from `api.trae.cn` DevTools); optional `TRAE_REGION`, `TRAE_GLOBAL_CLUSTER`, `TRAE_DEVICE_ID` | `api-sg-central.trae.ai` or `api-us-east.trae.ai` `/trae/api/v1/pay/user_current_entitlement_list` · `api.trae.cn/cloudide/api/v3/common/GetUserToken` + `api.trae.cn/trae/api/v2/pay/user_current_entitlement_list` |
| `perplexity` | Perplexity | Consumer web remaining query counts (Pro Search, Deep Research, Labs, Agentic Research) as `INFO` count rows — no denominators or reset countdowns (hidden card, `shown: false`) | `PERPLEXITY_SESSION_TOKEN` (session JWT, Bearer — wins over cookie) or `PERPLEXITY_COOKIE` (full Cookie header); optional `PERPLEXITY_USER_AGENT` | `www.perplexity.ai/rest/rate-limit/all` (GET only) |
| `llama-cpp` | llama.cpp | Local `llama-server` runtime status (model alias, busy/total slots, per-slot `n_ctx`, sleeping flag, deferred requests) as ONE `INFO` note row — no quota bars (hidden card, `shown: false`) | `LLAMA_CPP_API_KEY` (matches `llama-server --api-key`, Bearer on `/props`/`/slots`/`/metrics` only) with `LLAMA_API_KEY` fallback; optional `LLAMA_CPP_BASE_URL` connection override (default `http://127.0.0.1:9931`) | local `<LLAMA_CPP_BASE_URL>` `/health` · `/props` · `/slots` · `/metrics` (GET only) |
| `novita` | Novita AI | Prepaid credit balance as a funded backup row (hidden card, `shown: false`) | `NOVITA_API_KEY` (novita.ai console → API Keys) | `api.novita.ai/openapi/v1/billing/balance/detail` |
| `hyperbolic` | Hyperbolic | Prepaid credits in Hyperbolic's own units, funded backup row (hidden card, `shown: false`) | `HYPERBOLIC_API_KEY` (app.hyperbolic.xyz → Settings) | `api.hyperbolic.xyz/billing/get_current_balance` |
| `vercel-ai` | Vercel AI Gateway | Team credits (funded backup) + Token Pass 5-hour window when the team has one (hidden card, `shown: false`) | `AI_GATEWAY_API_KEY` (a team AI Gateway key) | `ai-gateway.vercel.sh/v1/credits` |
| `opencode-zen` | OpenCode Zen | OpenCode Go subscription 5h + weekly + monthly percent windows (hidden card, `shown: false`) | `OPENCODE_API_KEY` (opencode.ai → Zen → API Keys; Go plan required) | `opencode.ai/zen/go/v1/usage` |
| `together` | Together AI | Month-to-date USD spend as an `INFO` count (no balance API; hidden card, `shown: false`) | `TOGETHER_API_KEY` (a project API key) | `api.together.ai/v1/billing/usage` |
| `fireworks` | Fireworks AI | Last-30-days USD spend as an `INFO` count (no balance API; hidden card, `shown: false`) | `FIREWORKS_API_KEY`; `FIREWORKS_ACCOUNT_SLUG` only when the key sees several accounts | `api.fireworks.ai/v1/accounts` · `…/accounts/{slug}/billing/summary` |
| `huggingface` | Hugging Face | Month-to-date billable Inference Providers USD as an `INFO` count (hidden card, `shown: false`) | `HF_TOKEN` (classic read, or fine-grained with Billing read) | `huggingface.co/api/settings/billing/usage-v2` |
| `ollama` | Ollama | Local daemon runtime status (version, loaded models, VRAM, installed count) as an `INFO` note row (hidden card, `shown: false`) | none (`OLLAMA_HOST` override, default `http://127.0.0.1:11434`; never sends auth) | local `<OLLAMA_HOST>` `/api/version` · `/api/ps` · `/api/tags` · `/api/status` |
| `lmstudio` | LM Studio | Local server runtime status (loaded models/instances, context length, installed count) as an `INFO` note row (hidden card, `shown: false`) | optional `LMSTUDIO_API_KEY` / `LM_API_TOKEN`; `LMSTUDIO_BASE_URL` / `LM_STUDIO_BASE_URL` (default `http://127.0.0.1:1234`) | local `<LMSTUDIO_BASE_URL>` `/api/v1/models` · `/api/v0/models` · `/v1/models` |
| `requesty` | Requesty | Org prepaid USD balance (or self-key MTD spend fallback for non-manage keys; hidden card, `shown: false`) | `REQUESTY_API_KEY` (+ `_2`, `_LABEL`) | `api-v2.requesty.ai/v1/manage/org` · `…/manage/apikey/self` |
| `chutes` | Chutes | Subscription 4h + monthly caps, or daily invocation quota, plus optional prepaid USD balance (hidden card, `shown: false`) | `CHUTES_API_KEY` (+ `_2`, `_LABEL`); optional `CHUTES_API_URL` (https only) | `api.chutes.ai/users/me/subscription_usage` · `/users/me/quotas` · `/users/me/quota_usage/{id}` · `/users/me` |
| `vertex` | Vertex AI | Consumer quota metrics (RPM/TPM limits for `aiplatform.googleapis.com`) as an `INFO` row (hidden card, `shown: false`) | ADC file (`GOOGLE_APPLICATION_CREDENTIALS` or default gcloud ADC) or `gcloud` CLI (`GCLOUD_PATH`); `GOOGLE_CLOUD_PROJECT`, `VERTEX_REGION` | `serviceusage.googleapis.com/v1beta1/projects/{project}/services/aiplatform.googleapis.com/consumerQuotaMetrics` |
| `azure-openai` | Azure OpenAI | Regional Cognitive Services TPM quota allocation as an `INFO` row (hidden card, `shown: false`) | Service Principal (`AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_SUBSCRIPTION_ID`) or `az` CLI (`AZ_PATH`); `AZURE_OPENAI_LOCATION` | `management.azure.com/subscriptions/{sub}/providers/Microsoft.CognitiveServices/locations/{loc}/usages` |
| `bedrock` | AWS Bedrock | Service Quotas (`bedrock`) + optional 24h CloudWatch invocation sum as an `INFO` row (hidden card, `shown: false`) | `AWS_ACCESS_KEY_ID` + `AWS_SECRET_ACCESS_KEY` (+ optional `AWS_SESSION_TOKEN`) or `~/.aws/credentials`; `AWS_REGION`, optional `BEDROCK_CLOUDWATCH=1` | `servicequotas.{region}.amazonaws.com/` (SigV4; optional `monitoring.{region}.amazonaws.com/` — never Cost Explorer) |
| `volcengine` | Doubao (Volcengine) | Whole cloud account available balance (CNY, or USD on BytePlus) as an `INFO` row (hidden card, `shown: false`) | `VOLCENGINE_ACCESS_KEY_ID` / `VOLCENGINE_SECRET_ACCESS_KEY` (or `VOLC_ACCESSKEY` / `VOLC_SECRETKEY`); `VOLCENGINE_REGION`, `VOLCENGINE_BILLING_HOST` | `billing.volcengineapi.com/?Action=QueryBalanceAcct&Version=2022-01-01` (Volcengine V4) |
| `hunyuan` | Hunyuan (Tencent Cloud) | Whole cloud account available balance (CNY, or USD on `.intl.`) as an `INFO` row (hidden card, `shown: false`) | `TENCENTCLOUD_SECRET_ID` / `TENCENTCLOUD_SECRET_KEY` (or `TENCENT_*`), optional `TENCENTCLOUD_TOKEN`, `TENCENTCLOUD_BILLING_HOST` | `billing.tencentcloudapi.com/` `DescribeAccountBalance` (TC3-HMAC-SHA256) |
| `baidu` | ERNIE (Baidu Cloud) | BCE account cash balance (CNY) as an `INFO` row (hidden card, `shown: false`) | `BAIDU_ACCESS_KEY` / `BAIDU_SECRET_KEY` (or `BCE_*` / `QIANFAN_*`), optional `BAIDU_BILLING_HOST` | `billing.baidubce.com/v1/finance/cash/balance` (BCE-auth-v1) |
| `groq` | Groq | Console month-to-date USD spend via Stytch B2B session (hidden card, `shown: false`) | `GROQ_SESSION_TOKEN`, `GROQ_COOKIE`, or `GROQ_SESSION_JWT`; optional `GROQ_STYTCH_PUBLIC_TOKEN`, `GROQ_STYTCH_URL`, `GROQ_LABEL` | `api.stytchb2b.groq.com/sdk/v1/b2b/sessions/authenticate` · `api.groq.com/platform/v1/organizations/{org}/activity` |
| `mistral` | Mistral | Prepaid credits (USD metered or non-USD `INFO`), MTD spend, and optional subscription/Vibe allowances (hidden card, `shown: false`) | `MISTRAL_COOKIE` (`ory_session_*` + opt. `csrftoken`) or `MISTRAL_API_KEY` (Beta Billing budget fallback); optional `MISTRAL_LABEL` | `admin.mistral.ai/api/billing/credits` · `…/v2/usage` · `/subscription` · `api.mistral.ai/v1/billing/budget` |
| `replicate` | Replicate | Month-to-date USD invoice spend + optional prepaid credits (hidden card, `shown: false`) | `REPLICATE_COOKIE` (`sessionid=...` from `replicate.com/account/billing`); optional `REPLICATE_LABEL` | `replicate.com/account/billing` · `/api/{users\|organizations}/{user}/invoices` · `/unused-credit` |
| `siliconflow` | SiliconFlow | China console wallet balance (CNY) as an `INFO` row (hidden card, `shown: false`) | `SILICONFLOW_COOKIE` (from `cloud.siliconflow.cn/me/expensebill`); optional legacy `SILICONFLOW_API_KEY` / `SILICONFLOW_BASE_URL` (notes retired 410) | `cloud.siliconflow.cn/me/expensebill` · `/walletd-server/api/v1/subject/profile/peek` |
| `qwen` | Qwen | *no public API* | — (read from `~/.qwen/settings.json`) | — |

### Claude — needs one manual step

**A. Claude Code OAuth (preferred):** run `claude` once and log in; the token
lands in `~/.claude/.credentials.json`.
The dashboard refreshes this token itself (using the refresh token in that file)
and writes the rotated pair back, so the `claude` CLI stays logged in. You only
need to log in again if the refresh token is revoked; the card then says
"Claude login expired".

**B. claude.ai web session:** DevTools → **Application** → **Cookies** →
`https://claude.ai` → copy `sessionKey` → put it in `.env`:

```bash
CLAUDE_SESSION_KEY=sk-ant-sid01-...
```

The org UUID is read automatically from `~/.claude.json`.

> ⚠️ Anthropic's Consumer Terms restrict using Pro/Max OAuth outside Claude Code
> and claude.ai. This reads only your own usage, locally — but treat the session
> cookie like a password and never commit `.env`.

#### Re-subscribing Claude — fix the card fast

When you cancel / re-subscribe, Anthropic invalidates the old session, so the
Claude card can break with one of these:

- `no Claude credential — set CLAUDE_SESSION_KEY … or CLAUDE_CODE_OAUTH_TOKEN`
- `no Claude org UUID — log into Claude Code once, or set CLAUDE_ORG_UUID`
- `Claude usage fetch failed — HTTP 403 …`

**Fix (~2 min):**

1. Grab a fresh session cookie:
   claude.ai → **F12** → **Application** → **Cookies** → `https://claude.ai` →
   copy **`sessionKey`**.
2. Put it in `.env` (the org UUID is stable — don't change it):

   ```bash
   CLAUDE_SESSION_KEY=sk-ant-sid…
   CLAUDE_ORG_UUID=00000000-0000-0000-0000-000000000000
   ```

   The org UUID lives in `~/.claude.json` → `oauthAccount.organizationUuid`.
   If `claude auth logout` wiped it, it's also in
   `~/.claude/backups/.claude.json.backup.*`.
3. Restart the daemon: `llmquota stop`, then `llmquotad --launch` (or Quit and
   start it from the tray).

**Backup balance row.** Purchased usage credits are read from
`GET api.anthropic.com/api/oauth/organizations/{org}/prepaid/credits` (same
OAuth bearer) and shown on the `claude-backup` row — this is the number under
claude.ai/settings/billing. It is fetched even when **extra usage is off**: the
usage payload blanks `spend.balance` / `extra_usage.*` in that state, so the
prepaid endpoint is the only source for a balance that exists but is disabled.
The row then carries an *extra usage off* label. Only when no balance is
reported at all does it render UNAVAILABLE with the provider's reason — no
number is invented. The claude.ai web fallback also polls
`prepaid/credits` and `overage_spend_limit` when those exist.

**Notes**

- Anthropic rate-limits the OAuth usage endpoint (HTTP 429). The scraper keeps
  the last good reading in `data/claude-usage-cache.json`, shows it with a
  `cached …` label instead of blanking the card, polls at most once every
  5 minutes, and backs off for 10 minutes after a 429. Pressing **Refresh** in
  the card's **☰** menu forces a live fetch past the 5-minute cache, but still
  honors an active rate-limit/auth backoff (and tells you when it served
  cached data). Tune with `CLAUDE_MIN_FETCH_INTERVAL_MS`,
  `CLAUDE_RATE_LIMIT_BACKOFF_MS`, and `CLAUDE_CACHE_MAX_AGE_MS`. The OAuth
  endpoint is preferred whenever an OAuth token is available; `CLAUDE_SESSION_KEY`
  (claude.ai web session) is only used when there is no OAuth login.
- `sessionKey` dies when you sign out of claude.ai — re-grab and update `.env`.
- The Claude **web** fetch already uses `curl` instead of Node `fetch`, because
  claude.ai's Cloudflare bot protection 403s Node's undici TLS fingerprint.
  Don't "simplify" it back to `fetch`. Pass the `sessionKey` cookie via
  `curl -K -` config on stdin, **never in argv** (process listings and Node
  `execFile` errors expose the full command line).
- The `claude` CLI and Claude Desktop app hold their own OAuth sessions; after
  resubscribing they may also need a re-login (`claude` → `/login`).

### ChatGPT — Codex tokens expire, and rotate

The scraper reuses the access token in `~/.codex/auth.json`. When it expires the
card says *"run `codex login`"*. The dashboard does **not** auto-refresh by
default, because OpenAI **rotates refresh tokens** and refreshing silently can
invalidate the token Codex itself holds. Opt in with `CODEX_ENABLE_REFRESH=1` —
it then writes rotated tokens back to `auth.json` (backing up to
`auth.json.bak-quota-dashboard`).

**Usage credits (backup).** `wham/usage` also carries `credits`
(`has_credits`, `unlimited`, `overage_limit_reached`, `balance`). The card adds a
`chatgpt-backup` row with `capacity.balance_credits` — OpenAI reports this in
**credits**, not USD, so it is never converted. A zero balance is rendered as
just `0 credits` (no status sentence); `overage limit reached` is the only state
appended to a nonzero number.

**Banked resets.** The ChatGPT card also lists each available usage-limit reset
credit and when it expires (soonest first), read from
`chatgpt.com/backend-api/wham/rate-limit-reset-credits`. Only credits with
`status: "available"` are shown; expired or redeemed ones are dropped. If that
endpoint fails, the card still renders and keeps the summary count from
`wham/usage` (*"N banked resets"*).

**Windows are labelled by length, not position.** The API's `primary_window` is
not always the 5-hour session: Plus/Pro return 5h in `primary_window` plus 7d in
`secondary_window`, but plans like `prolite` return **only** the 7d window in
`primary_window` with `secondary_window: null`. The provider therefore derives
the label from `limit_window_seconds` (`>= 6d` → *Weekly* / `chatgpt-weekly`,
`<= 8h` → *5h session* / `chatgpt-5h`, anything else → *"<n>h window"*), and
renders every populated window once. Don't reintroduce position-based naming.

### Kimi — plan windows + backup balance

Legacy plans also have a monthly total cap shared with Kimi web. The Code
endpoint sometimes returns `usages.limit_month_total` (with `limit_month_code`
as the Code-only share); when it omits the field the scraper reads
`subscriptionBalance.amountUsedRatio` from the Kimi web membership endpoint
(`GetSubscriptionStats`), which needs a kimi.ai web token. `KIMI_WEB_TOKEN` (or
`~/.kimi*/credentials/kimi-web.json`) holds the web `refresh_token`; it is
exchanged at `auth.kimi.com/api/account.gateway.v1.AuthService/RefreshToken`
and refreshed automatically. Either source is emitted as the declared
**Monthly** window so a spent monthly cap blocks the account in the shared
10%-in-every-cap-kind availability rule.

The Kimi Code usage response also carries `booster_wallet`, the pay-as-you-go
balance Kimi charges after the plan windows are exhausted. Its balance
amounts are in micro-cents (`amountLeft / 1e8`, so `1000000000` = $10.00), while
the promotional bonus grant (`grantMoneyLeft`) is plain cents and sits outside
`amountLeft` — both are added for the row's headline balance. The API omits
zero-valued fields, so a drained booster reports `amount` without `amountLeft`;
treat that as $0 remaining instead of UNAVAILABLE (the bonus may still leave a
spendable balance). The card adds a metered **backup balance** row with three
figures: remaining backup balance (wallet + unused bonus), the reserved total,
and month-to-date spend.

**The credential outlives the session.** `KIMI_API_KEY` only exists inside a
live Kimi Code session, so the scraper falls back to the CLI's OAuth file
(`kimi.ts` tries `$KIMI_CODE_HOME`, `~/.kimi-code`, `~/.kimi` — some slots are
emptied migration leftovers, so content is checked, not just existence). The
stored access token is itself a valid Bearer for the usages endpoint; when
expired the scraper refreshes it via `auth.kimi.com/api/oauth/token` and writes
the rotated pair back atomically, lock-file guarded, the same way the Claude
scraper does.

### Antigravity (Gemini) — one card per Google account

Google retired Gemini CLI's individual tier in 2026 (`loadCodeAssist` now
returns `UNSUPPORTED_CLIENT` for personal accounts). The same Code Assist quota
is still served to the **Antigravity** client, so `gemini-login` uses that OAuth
client by default; `--gemini` forces the legacy Gemini CLI client (still useful
for paid Google Cloud projects).

The dashboard reads Gemini CLI's credential format and asks the Code Assist
quota endpoints, so **Gemini CLI does not need to be installed** — you only need
to link each account once.

First add the OAuth client secret to `.env` (see `.env.example`):

```bash
ANTIGRAVITY_OAUTH_CLIENT_SECRET=...   # default client
GEMINI_OAUTH_CLIENT_SECRET=...        # only for --gemini
```

These are installed-app client credentials — not confidential like an API key,
but kept out of the repo because GitHub's secret scanner blocks them.

```bash
llmquota gemini-login second@example.com
llmquota gemini-login you@example.com
```

Each run opens a Google sign-in page and writes a profile in Gemini CLI's own
format:

```
~/.gemini-profiles/<slug>/.gemini/oauth_creds.json
profile.json   { "email": …, "client": "antigravity" | "gemini" }
```

Every profile is a valid `GEMINI_CLI_HOME`, so
`GEMINI_CLI_HOME=~/.gemini-profiles/<slug> gemini` uses the same login.
The scraper refreshes expired access tokens in place (backup:
`oauth_creds.json.bak-quota-dashboard`) and renders one card per account.

Quota rows start from the per-model buckets in `retrieveUserQuota` on
`daily-cloudcode-pa.googleapis.com` — the deployment Antigravity's own quota
manager polls — collapsed per shared pool (**Gemini** and **Claude** / GPT-OSS),
then **merge in the pool windows that only `retrieveUserQuotaSummary` reports**
(deduped by pool + window label, keeping per-model rows and their live reset
times when both have them). The merge matters because Starter per-model
responses contain only Gemini weekly buckets while the Claude/GPT 5h (`3p-5h`)
and weekly (`3p-weekly`) pools appear only in the summary; Pro accounts likewise
get their Claude weekly cap merged alongside their 5h rows. Summary buckets that
omit `resetTime` are marked `capacity.reset_unknown: true` (`reset_in_seconds: 0`,
no `resets_at`, priority 50) rather than inventing a reset countdown. If the
summary fetch fails when per-model rows already exist, the per-model rows are
kept; summary-only remains the fallback for legacy Gemini CLI accounts.

**Required User-Agent and model catalog.** Code Assist calls must send
`ANTIGRAVITY_USER_AGENT` from `rust/scrapers/src/providers/gemini.rs` in the form
`antigravity/cli/<x.y.z>`: bare `antigravity` or versionless `antigravity/cli`
returns a partial summary (only the 3p Claude/GPT group at 100%, missing Gemini
weekly), and non-versioned UAs like `llmquota/...` get HTTP 403 (#3501). Never
drop the `x.y.z` segment. Per-account model catalogs come from
`fetchAvailableModels` (`agentModelSorts[].groups[].modelIds` filtered to
exclude `models[id].disabled === true` — the `*-disabled` "Available on paid
plans" entries): never hardcode `agent.serves` on `config/cards/gemini.json`,
since accounts have different tiers. Keep `parseAntigravityAvailableModels`'s
curated Gemini-first / Claude-last order (never `.sort()` it alphabetically) and
keep Claude pool rows after Gemini pool rows (`poolOrderRank`, see
[`dashboard.md#window-semantics-and-shared-routing-rules`](dashboard.md#window-semantics-and-shared-routing-rules)).
Per-account `provider_models` carry `account` so web and native UIs match them
by `(provider, account)`.

Existing CLI homes can also be picked up without moving files:

```bash
GEMINI_CLI_HOMES=/path/to/home-a,/path/to/home-b
GEMINI_ACCOUNT_PROJECTS=me@example.com=my-gcp-project-123
```

### Gemini App (consumer web) — manual cookie from gemini.google.com/usage

Card `gemini-app` (label **Gemini App**, ships hidden with `shown: false`) tracks
the **consumer Gemini web app** compute limits shown at
`https://gemini.google.com/usage` (Google's compute-based limits refresh every
5 hours until the weekly cap). There are **three separate Google cards** and
they never share quota data or credentials:

- `gemini` (label *Antigravity*): Antigravity / Google Code Assist OAuth pools
  (`~/.gemini-profiles/<slug>` from `llmquota gemini-login`). On **2026-06-18**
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

Transport reads raw text via `deps.fetch` + `res.text()` (**never**
`httpJsonMeta`, which would `JSON.parse` fail on the anti-XSSI `)]}'` prefix)
and strips that prefix before parsing the multi-chunk `@defer` array or single
object across all `data.viewer` chunks. Send only `Cookie`, `Referer` and
`Accept` headers (`Cookie` never in the URL query); dedupe first pool per
`GXU_FIVE_HOURLY` / `GXU_WEEKLY`; reset from string `gxu.windowRefreshesAt` via
`Date.parse` (`resets_at` ISO + `reset_in_seconds` from `nowMs`, never `renewal`).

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
`isTraeEnterpriseJwt` decodes only the JWT payload locally (3 non-empty `.`-separated
segments, plain-object payload and plain-object `data` from base64url JSON, never
throws, false on malformed, no network call) and returns true when `data.tob_tenant_id` is truthy or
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
Fetch via `deps.fetch ?? globalThis.fetch` and read `await res.text()` — **never**
`httpJsonMeta`, because `JSON.parse` on a 2xx HTML challenge throws a generic
non-`HttpError` Error and loses the `cf-mitigated`/HTML signal. Keep runtime
exports of `perplexity.ts` to `parsePerplexityRateLimits` and `scrapePerplexity`
(plus type-only `PerplexityScraperDeps`), and call `deps.nowMs ?? (() => Date.now())`
once per scrape for `Retry-After` math.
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

### Novita AI — prepaid balance (`novita`)

One metered row from `GET https://api.novita.ai/openapi/v1/billing/balance/detail`
(`Authorization: Bearer`). Every amount is an integer string in **1/10000 USD**
(`10000` = $1.00). `availableBalance` (cash top-ups plus the credit limit) is what
a request can spend, so it becomes `balance_usd` with `backup_enabled: true`. A
zero, negative or non-numeric balance shows UNAVAILABLE on declared
`novita-balance[-n]` instead of a `$0` row so an empty wallet never wins next pick. The card ships `shown: false`; show it in the Cards view.

```bash
NOVITA_API_KEY=
```

### Hyperbolic — prepaid credits (`hyperbolic`)

One metered row from `GET https://api.hyperbolic.xyz/billing/get_current_balance`
(`{ "credits": <number> }`). The endpoint is what Hyperbolic's dashboard and the
Eliza/AgentKit plugins call, but it is not in a published API reference and the
unit of `credits` is only community-attested, so the number is shown verbatim as
credits (`balance_credits`, like ChatGPT's) with `backup_enabled: true` and never
converted to USD. Zero, negative or non-numeric values show UNAVAILABLE on the
declared `hyperbolic-balance[-n]` id. After setting your key, compare the card
with the Hyperbolic dashboard once to confirm the number matches.

```bash
HYPERBOLIC_API_KEY=
```

### Vercel AI Gateway — team credits and Token Pass (`vercel-ai`)

`GET https://ai-gateway.vercel.sh/v1/credits` returns decimal USD strings:
`balance` (prepaid AI Gateway Credits, excluding Token Pass credit) becomes the
funded-backup metered row (`vercel-ai-balance`, `backup_enabled: true`), and an
active Token Pass `window` (fixed 5 hours,
$5/month pass) becomes the optional `vercel-ai-5h` plan row (`Token Pass 5h`,
`periodic_fixed`). Window reset is `window.resets_at` or `token_pass.resets_at`
when the monthly remainder binds; bad limit/used emits UNAVAILABLE on
`vercel-ai-5h`, and non-positive `balance` on `vercel-ai-balance`. The window's free headroom is
`min(limit - used, pass.remaining)` — with $1 left for the month at most 25% of a
$4 window is really available, and the monthly reset then applies. An idle window
has no reset time yet, so it reports `reset unknown`. Once the pass is spent,
requests draw on the credits balance. Zero credits show UNAVAILABLE. A team without
a pass simply has no 5h row.

```bash
AI_GATEWAY_API_KEY=
```

### OpenCode — Go subscription windows (`opencode-zen`)

`GET https://opencode.ai/zen/go/v1/usage` with the OpenCode API key returns
`usage.rolling`, `usage.weekly` and `usage.monthly`, each `{ status, percent,
resetsAt }` — `percent` is already **used** percent and `resetsAt` is computed
server-side (the monthly window anchors on the subscription anniversary). They
become the 5 hour, Weekly and Monthly plan rows; a `rate-limited` status forces
100%. Windows `opencode-zen-5h`, `opencode-zen-weekly` and `opencode-zen-monthly`
are all `optional: true` (`monthly` declares no `hours`); a malformed single window
renders UNAVAILABLE on its own declared id while a request-level failure returns
ONE undeclared `opencode-go-usage[-n]` placeholder so `reconcileCardWindows` does
not synthesize rows. A key without an OpenCode Go subscription gets 403 and the card shows one
UNAVAILABLE row. The pay-as-you-go Zen balance has no key-authenticated endpoint
(console session only) and is deliberately not read. The endpoint is source-verified
against two independent clients; if OpenCode starts requiring extra headers the card
will show an HTTP-status reason.

```bash
OPENCODE_API_KEY=
```
### Together AI — month-to-date spend (`together`)

`GET https://api.together.ai/v1/billing/usage?month=YYYY-MM&granularity=day&limit=1000`
(project API key) returns USD line items through yesterday (UTC). The card sums
every line-item `cost` into one **INFO** count (`infoBucket` on declared `together-spend`, `balance_count`
in USD rounded to 2 dp) — Together exposes no balance, so
the row never becomes routable capacity, a plan bar or a next pick. A non-USD report
or an unexpected `next_cursor` shows UNAVAILABLE instead of a partial total. The
result is cached for 5 minutes (failures for 1 minute, longer after a 429
`Retry-After`).

```bash
TOGETHER_API_KEY=
```

### Fireworks AI — last-30-days spend (`fireworks`)

The card lists the key's accounts (`GET https://api.fireworks.ai/v1/accounts`),
then reads `GET /v1/accounts/{slug}/billing/summary?startTime=…&endTime=…` for the
last 30 days. Costs are Google-Money shaped (`units` string + `nanos / 1e9`); only
USD line items count (`units` string + `nanos / 1e9`). Fireworks has no balance API,
so the result is one **INFO** count on declared `fireworks-spend` (`balance_count`
USD) that never becomes routable capacity; no valid item among non-empty items is
UNAVAILABLE on that declared id. A key that sees several accounts shows
UNAVAILABLE until `FIREWORKS_ACCOUNT_SLUG` (or `_2`, … per key) names the one to
meter — the card never guesses an org. With a slug set, discovery is skipped.
Cached for 5 minutes.

```bash
FIREWORKS_API_KEY=
FIREWORKS_ACCOUNT_SLUG=
```

### Hugging Face — month-to-date Inference spend (`huggingface`)

`GET https://huggingface.co/api/settings/billing/usage-v2?startDate=<unix>&endDate=<unix>`
returns `usage.inferenceProviders.{usedNanoUsd, includedNanoUsd, limitNanoUsd}`.
The card shows `max(0, used - included) / 1e9` USD as one **INFO** count on declared
`huggingface-spend` (both `usedNanoUsd` and `includedNanoUsd` must be finite and
>= 0) — exactly
what the billing page charges — with gross, included and any spending limit in the
notes. The response is undocumented upstream (field names are source-verified against
CodexBar), so anything that stops matching shows UNAVAILABLE. A 403 means the token
lacks Billing read. The prepaid compute-credit wallet only appears to a browser
session and is not read. Cached for 5 minutes.

```bash
HF_TOKEN=
```

### DeepInfra — netted prepaid balance

DeepInfra reports **monthly spend** from its billing API (not token usage; see
[`usage.md`](usage.md)), and prepaid balance from `/payment/checklist`.
`stripe_balance` is USD and negative means available credit (credit is only
drawn down when the monthly invoice posts). `deepinfra.com/dash` shows **credit
minus un-invoiced usage**, so the scraper computes `credit - max(0, recent)`
(clamped at $0) to match the site — keep that netting in
`rust/scrapers/src/providers/deepinfra.rs` if the endpoint changes.

### Ollama (local) — runtime status (`ollama`)

Reads the local Ollama daemon with no auth (`OLLAMA_HOST`, default
`http://127.0.0.1:11434`; bare hosts default to port 11434 and wildcard binds
`0.0.0.0`/`[::]`/`::` map to `127.0.0.1`). **Never** sends `OLLAMA_API_KEY` or
`Authorization` to local Ollama. Queries `/api/version`, `/api/ps`, and
best-effort `/api/tags` + `/api/status`, emitting one `INFO` row
(`ollama-runtime`) summarizing version, loaded models, VRAM usage (never a VRAM
%), installed count, and cloud-disabled state.

### LM Studio — local runtime status (`lmstudio`)

Reads `LMSTUDIO_BASE_URL` (or `LM_STUDIO_BASE_URL`, default
`http://127.0.0.1:1234`) with optional bearer `LMSTUDIO_API_KEY` (or
`LM_API_TOKEN`). Tries `/api/v1/models`, falling back on `404` to
`/api/v0/models` and then `/v1/models`. Emits one `INFO` row
(`lmstudio-runtime`) with loaded model/instance counts, context length, loaded
size, and installed count (OpenAI-compat `/v1/models` reports available count
only).

### Requesty — prepaid balance and key spend (`requesty`)

Multi-account via `REQUESTY_API_KEY` (+ `_2`, `_LABEL`). Calls
`GET https://api-v2.requesty.ai/v1/manage/org` for the USD org balance (and
best-effort `/v1/manage/apikey/self` for MTD spend/cap). If `/manage/org`
returns `403` (inference key without `manage` permission), falls back to
`/v1/manage/apikey/self` and emits an `INFO` MTD spend row (`requesty-spend`).
A `$0` org balance reports UNAVAILABLE rather than a funded backup row.

### Chutes — subscription caps, daily quota, and balance (`chutes`)

Multi-account via `CHUTES_API_KEY` (+ `_2`, `_LABEL`), with optional
HTTPS-only `CHUTES_API_URL` (default `https://api.chutes.ai`). Calls
`/users/me/subscription_usage` for 4h (`chutes-4h`) and monthly
(`chutes-monthly`, omitted when `uncapped: true`) caps; when inactive, checks
`/users/me/quotas` and at most one `/users/me/quota_usage/{id}` (`chutes-daily`,
resets at next UTC midnight, or `INFO` for `"unlimited"`). Best-effort
`/users/me` emits `chutes-balance` only when `balance > 0`.

### Vertex AI — regional quota metrics (`vertex`)

Uses pure-HTTP ADC `authorized_user` token refresh
(`GOOGLE_APPLICATION_CREDENTIALS` or default gcloud ADC path), falling back to
`gcloud` (`GCLOUD_PATH`; `gcloud.cmd` on Windows). Project comes from
`GOOGLE_CLOUD_PROJECT` / `GCP_PROJECT` / `VERTEX_PROJECT_ID`, ADC
`quota_project_id`, or `gcloud config get-value core/project`; region defaults
to `us-central1` (`VERTEX_REGION` / `GOOGLE_CLOUD_LOCATION`). Reads the free
Service Usage `consumerQuotaMetrics` endpoint for `aiplatform.googleapis.com`
(with `x-goog-user-project`) and emits one `INFO` row (`vertex-quota`).

### Azure OpenAI — regional TPM quota (`azure-openai`)

Uses Service Principal OAuth2 when `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, and
`AZURE_CLIENT_SECRET` are set, otherwise falls back to
`az account get-access-token` (`AZ_PATH`; `az.cmd` on Windows). Reads
`AZURE_SUBSCRIPTION_ID` (or `az` output), `AZURE_OPENAI_LOCATION` /
`AZURE_LOCATION` (default `eastus`), optional `AZURE_OPENAI_MODEL` filter, and
optional HTTPS-only `AZURE_MANAGEMENT_ENDPOINT`. Calls ARM Cognitive Services
regional `usages` (`api-version=2024-10-01`, same-origin `nextLink` cap 5) and
emits one `INFO` row (`azure-openai-quota`).

### AWS Bedrock — Service Quotas + optional CloudWatch (`bedrock`)

Pure-Rust AWS SigV4 using `AWS_ACCESS_KEY_ID` + `AWS_SECRET_ACCESS_KEY` (+
optional `AWS_SESSION_TOKEN`) or `~/.aws/credentials` (`AWS_PROFILE` /
`AWS_SHARED_CREDENTIALS_FILE`). Region defaults to `us-east-1` (`AWS_REGION` /
`AWS_DEFAULT_REGION`; `cn-*` uses `amazonaws.com.cn`). Calls free
`servicequotas.{region}.{domain}` `ListServiceQuotas` (cap 5 pages) — **never**
billed Cost Explorer. Set `BEDROCK_CLOUDWATCH=1` to also add 24h invocations
from `monitoring.{region}.{domain}` `GetMetricStatistics`. Emits one `INFO`
row (`bedrock-quota`).

### Doubao / Volcengine — account balance (`volcengine`)

Pure-Rust Volcengine V4 HMAC-SHA256 (`VOLCENGINE_ACCESS_KEY_ID` /
`VOLCENGINE_SECRET_ACCESS_KEY`, fallback `VOLC_ACCESSKEY` / `VOLC_SECRETKEY`;
`VOLCENGINE_REGION` default `cn-north-1`, optional hostname-only
`VOLCENGINE_BILLING_HOST` default `billing.volcengineapi.com`). Calls
`QueryBalanceAcct` and reports error `Code` only. Emits `INFO`
(`volcengine-balance`) in CNY (or USD for `byteplusapi.com`); negative/arrears
balances render UNAVAILABLE. Whole cloud account balance, not Ark-only quota.

### Hunyuan / Tencent Cloud — account balance (`hunyuan`)

Pure-Rust TC3-HMAC-SHA256 (`TENCENTCLOUD_SECRET_ID` / `TENCENTCLOUD_SECRET_KEY`,
fallback `TENCENT_*`; optional `TENCENTCLOUD_TOKEN`, hostname-only
`TENCENTCLOUD_BILLING_HOST` default `billing.tencentcloudapi.com`). Calls
`DescribeAccountBalance`, checks `Response.Error.Code` even on HTTP 200, and
divides cents by `100`. Emits `INFO` (`hunyuan-balance`) in CNY (or USD for
`.intl.`). Negative balances render UNAVAILABLE. Whole cloud account balance.

### ERNIE / Baidu Cloud — cash balance (`baidu`)

Pure-Rust BCE-auth-v1 (`BAIDU_ACCESS_KEY` / `BAIDU_SECRET_KEY`, fallback
`BCE_*` / `QIANFAN_*`; optional hostname-only `BAIDU_BILLING_HOST` default
`billing.baidubce.com`). Posts empty body to `/v1/finance/cash/balance` and
emits `INFO` (`baidu-balance`) in CNY (negative balances render UNAVAILABLE).
Vouchers/resource packs are not included.

### Groq — console spend via Stytch cookie (`groq`)

Opt-in manual cookie/session (`GROQ_SESSION_TOKEN` preferred opaque
`stytch_session`, `GROQ_COOKIE`, or short-lived `GROQ_SESSION_JWT`; optional
`GROQ_STYTCH_PUBLIC_TOKEN`, `GROQ_STYTCH_URL`, `GROQ_LABEL`). Refreshes via
Stytch B2B `sessions/authenticate` (checking both JSON `data.session_jwt` and
all `Set-Cookie` headers for `stytch_session_jwt`), decodes org ID, and sums
month-to-date console activity as an `INFO` row (`groq-spend`).

### Mistral — admin cookie or Beta Billing key (`mistral`)

Opt-in manual cookie (`MISTRAL_COOKIE` with `ory_session_*` and optional
`csrftoken`) or `MISTRAL_API_KEY` (Beta Billing API fallback for
`/v1/billing/budget`). Cookie mode reads `/api/billing/credits` (USD → metered
backup row when > 0; EUR/other → `INFO`, never `balance_usd`),
`/api/billing/v2/usage` (price-table MTD spend `INFO`), and best-effort
`/subscription` + `console.mistral.ai` tRPC (forwarding only `csrftoken` and
`ory_session_*`). Login redirects to `/self-service/login` report session
expired without echoing redirect query params.

### Replicate — billing page + invoices (`replicate`)

Opt-in manual cookie (`REPLICATE_COOKIE` containing `sessionid` from
`replicate.com/account/billing`; optional `REPLICATE_LABEL`). Extracts account
kind/username from the billing page's `react-component-props` JSON, reads the
active `monthly-usage` invoice (`replicate-spend` `INFO`), and best-effort
`/unused-credit` (`replicate-balance` metered backup when > 0).

### SiliconFlow — China console wallet (`siliconflow`)

Opt-in manual cookie (`SILICONFLOW_COOKIE` from
`cloud.siliconflow.cn/me/expensebill`; optional `SILICONFLOW_LABEL`). Discovers
`x-subject-id`, reads `/walletd-server/api/v1/subject/profile/peek`, and scales
the pico-CNY (`10^-12 CNY`) integer string to CNY (`siliconflow-balance` `INFO`;
`<= 0` renders UNAVAILABLE). Legacy `SILICONFLOW_API_KEY` (+ allowlisted
`SILICONFLOW_BASE_URL`) is only checked when the cookie is unset and explicitly
reports HTTP `410` / code `20092` retirement.

### Cards without a quota API

Six of the shipped cards intentionally have **no** `SCRAPERS` entry. For each,
no verified read-only endpoint exists for API keys or opt-in sessions. They keep
`shown: false` and `"windows": []`, so `collectCardBuckets()` renders one
UNAVAILABLE row ("no scraper registered for this card yet") if you show one —
never a made-up number. Do not "complete" them with estimated numbers.

| Card id | Why there is no scraper |
|---|---|
| `cerebras` | Rate limits and billing are console-only; no usage or balance API with an API key was found. |
| `cohere` | Only per-key rate limits; no balance or usage endpoint. |
| `google` | AI Studio / Gemini API has no quota or balance endpoint for an API key (limits are per project in the console). Distinct from `gemini` (Antigravity) and `gemini-app`. |
| `lambda` | No balance or usage endpoint in Lambda Cloud or the Inference API (console only). |
| `nebius` | Token Factory has no balance endpoint (a feature request is open); the balance is shown in the console only. |
| `sambanova` | No balance or usage API was found. |

### Qwen — no public quota endpoint

Your Qwen CLI is configured against an **Alibaba ModelStudio Token Plan**
(`~/.qwen/settings.json` → `providerMetadata["token-plan"]`), a single
subscription fronting models from several vendors (qwen3.x, deepseek-v4,
kimi-k2.x, glm-5.x, MiniMax-M2.x). As of writing there is no discoverable usage
API for it, so the quota window shows ⚠️ UNAVAILABLE while its model catalog and
token usage come from local config + logs.

### Multiple accounts on one provider

Any **API-key provider** supports several accounts with numbered variables —
one card, one row group per account, exactly like the multi-account Antigravity
card:

```bash
DEEPSEEK_API_KEY=sk-first        DEEPSEEK_API_LABEL=work
DEEPSEEK_API_KEY_2=sk-second     DEEPSEEK_API_LABEL_2=personal
```

The label is optional (unlabeled extra accounts show as `key ····wxyz`, a
non-secret fingerprint). The sequence stops at the first missing number, so
keep them contiguous. It is implemented by `keyedAccounts()` in
`rust/scrapers/src/base.rs` (`key_account_name`/`account_model_suffix`),
which stamps `account` on every bucket; a single unlabeled account renders
exactly as before (no account column). Used by DeepSeek, DeepInfra, MiniMax,
OpenRouter, Z.ai (`ZAI_API_KEY`), Novita, Hyperbolic, Fireworks, Together,
Vercel AI Gateway (`AI_GATEWAY_API_KEY`), OpenCode Go (`OPENCODE_API_KEY`) and
Hugging Face (`HF_TOKEN`). Single-account-only providers (Windsurf, Kiro,
Ollama Cloud, llama.cpp, Trae, Perplexity, Gemini App) deliberately do **not**
loop numbered keys. **OAuth/session providers** (Claude, ChatGPT/Codex, Kimi-login)
need a per-profile credential store (like `~/.gemini-profiles` does for
Antigravity) rather than extra env vars.

### OpenRouter — one prepaid pool for every model

OpenRouter is an aggregator: there are no per-model quota windows. You buy
credits and every request — any model, each at its own per-token price —
draws down the same pool. The card is one metered row: balance and lifetime
usage from `GET /api/v1/credits`, plus the key's own spend/limit and the
free-tier flag (200 req/day when no credits are purchased) from
`GET /api/v1/auth/key`. Key from <https://openrouter.ai/keys>:

```bash
OPENROUTER_API_KEY=sk-or-v1-...
```

A funded pool counts as paid-overflow headroom (`backup_enabled`), same as
Claude's purchased credits — an empty free-tier pool does not.

### Z.ai (GLM Coding Plan) — community-observed quota endpoint

The GLM Coding Plan is credit-metered with stacked 5-hour and weekly windows
(Lite 2,000/10,000, Pro 12,000/60,000, Max 28,000/140,000 credits). Z.ai does
not document a usage API; the scraper uses the community-observed
`GET https://api.z.ai/api/monitor/usage/quota/limit` with your Coding Plan key:

```bash
ZAI_API_KEY=...
```

The parser is deliberately defensive about the response shape. If Z.ai changes
it, the card goes UNAVAILABLE with an explanation instead of showing invented
numbers — please report the payload when that happens.

### GitHub Copilot — via the gh CLI, no key

GitHub exposes no public Copilot quota API. The scraper runs
`gh api --hostname github.com /copilot_internal/user` (an internal endpoint)
through the GitHub CLI's own login — it never reads gh's tokens:

```bash
gh auth login   # once; needs the gh CLI on PATH
```

The card shows the monthly premium-request allowance (percentage left, reset
date, plan name). No `gh`, or no Copilot seat on the account → UNAVAILABLE
with the reason.

### Cursor — User API key (or session cookie)

Cursor's card ships hidden (`shown: false`) and scrapes read-only dashboard RPCs —
it never reads Cursor IDE `state.vscdb` or browser cookie stores and never calls
`SetHardLimit` or inference endpoints.

1. Open <https://cursor.com/dashboard/api> (Dashboard → API Keys) and create a
   **User API key** (`crsr_…`). A Team Admin key (`admin:*` scope) is rejected by
   the token exchange and is not supported.
2. Paste it into `.env` (gitignored; never commit `.env`):
   `CURSOR_API_KEY=crsr_your_key_here`
3. Optional `CURSOR_TEAM_ID` sets `x-cursor-team-id` on the DashboardService RPCs
   (and is never sent to the exchange endpoint).
4. Optional `CURSOR_COOKIE` accepts a pasted `WorkosCursorSessionToken` value from
   `cursor.com/dashboard` (bare value, `WorkosCursorSessionToken=…`, or full Cookie
   header). It is used **only when `CURSOR_API_KEY` is unset/blank**: a set-but-failing
   `CURSOR_API_KEY` returns UNAVAILABLE rather than mixing accounts via cookie.

How it works: `CURSOR_API_KEY` is exchanged in memory at
`POST api2.cursor.sh/auth/exchange_user_api_key` for a ~1h JWT (cached per SHA-256
of the key and refreshed when under 5 minutes remain, or once after an RPC 401; the
returned refresh token is ignored and never rotated). Quota reads are cached for
120s in memory and honor `Retry-After` on HTTP 429. Legacy plans emit two
alternative `monthly` pools (`cursor-models-monthly` and `cursor-api-monthly`, both
already in 0–100 percent units); merged/unified plans (`isMerged`, weekly
`includedUsagePeriod`, or `unified*` membership) emit `cursor-unified-weekly`
(168h weekly reset, monthly billing date on renewal). When period percent fields
are absent (Enterprise/token-based plans), it tries `cursor.com/api/usage-summary`
with a same-account cookie derived from the exchanged JWT (`sub` last `|` segment
+ `::` + JWT) or `CURSOR_COOKIE` on the cookie path (`individualUsage.overall`
then `teamUsage.pooled`, `roundPct((used / limit) * 100)`, never 0% from
`maxRequestUsage`). Exchange sends only `Authorization` + `Content-Type`; RPCs
send the JWT bearer + `Connect-Protocol-Version: 1` (never the raw `crsr_` key).
Never emit `totalPercentUsed` as a third legacy bar or convert `planUsage.limit`
into Other Models dollars. Positive prepaid
credit balances (`GetComplatCreditBalance` `usdRemainingCents`) add a funded
`cursor-credits` metered row (`roundMoney(cents / 100)`) and are omitted at $0.
All four declared windows are `optional: true`; total failure returns the lone
undeclared `cursor-usage` placeholder.

After saving `.env`, restart the dashboard service (or refresh the card in the UI)
and enable the hidden Cursor card in the Cards view if you want it on the dashboard.
Missing credentials or failed requests render UNAVAILABLE with a non-secret reason.

### Windsurf / Devin Desktop — CLI token and org id

Windsurf's card ships hidden (`shown: false`) and models current Devin plans:
Pro has daily + weekly caps, Max has weekly only (`hide_daily_quota: true`), and
legacy Enterprise plans can report `BILLING_STRATEGY_CREDITS` monthly credits.
The scraper never reads browser localStorage, cookie databases, SQLite, or Devin
CLI `credentials.toml` itself.

1. Run the official Devin CLI login once: `devin auth login`.
2. Open the Devin CLI `credentials.toml` file in a text editor, copy the value of
   `windsurf_api_key` (`devin-session-token$…`), and set both variables in
   `.env` (gitignored; never commit `.env`): `WINDSURF_API_KEY=<pasted value>`
   and `DEVIN_ORG_ID=<org slug or org_... / org-... id>` from the
   <https://app.devin.ai/> browser URL.

Bare `org_…`/`org-…` ids use `/api/organizations/<id>/billing/quota/usage` with
`x-cog-org-id`; bare slugs use `/api/org/<slug>/billing/quota/usage`. Only an HTTP
404 tries the alternate bare-id/slug path once — 401/403/429 never fall back or
retry, and never switch to another org.

Route A `GET https://app.devin.ai/api/<org>/billing/quota/usage` is the sole
daily/weekly source in MVP; its `daily_percentage`/`weekly_percentage` are
already **used** percent (2 means 2% used, not 98% remaining).
`hide_daily_quota`/`hide_weekly_quota` omit that optional row, malformed or
past-reset expected windows render UNAVAILABLE on that window id, and
`overage_balance` (USD dollars; `overage_balance_cents / 100` fallback) emits
`windsurf-overage` only when positive with `backup_enabled: true` and no monthly
reset. After Route A succeeds, Route B
`POST https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus`
sends the token in body `metadata.apiKey` (no `Authorization` header) best-effort
for legacy monthly credits (`usedPromptCredits / monthlyPromptCredits * 100`) and
`planEnd` monthly `renewal` — Route B remaining-percent fields never emit
daily/weekly bars, and a Route A 401/403 never falls back to Route B: the card
returns UNAVAILABLE on ONE lone undeclared `windsurf-quota` placeholder advising
`run devin auth login and update WINDSURF_API_KEY (check DEVIN_ORG_ID)` (never
interpolating `err.message` or upstream body). CLI tokens persist until logout or revocation.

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
a non-secret reason on undeclared `kiro-usage`. `kiro-monthly` is non-optional
(`optional: false`) and `nextDateReset` (validated `1e9..4.1e9` epoch **seconds**,
scientific-notation strings accepted via `strictNumber`) never takes a bonus
pack's `expiresAt`; `kiro-overage` `spend_usd` uses `roundMoney` (4 decimals).
Over-limit without non-empty `bonuses` is `kiro-usage` UNAVAILABLE (no
`kiro-overage` row).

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
without echoing token, `err.message` or `err.body`. Consumer `/rest/rate-limits` and cookie
gRPC-web fallbacks are intentionally not called.

**xAI Acceptable Use Policy:** xAI's AUP restricts automated/bot access and
bypassing rate protections. Use this only on your own account, keep normal
`SCRAPE_INTERVAL` polling (minutes, never tight loops), and restart the dashboard
service (or use card Refresh in the Cards view) after enabling the hidden `xai`
card in the Cards view.

## Running under WSL2 (or plain Linux)

Everything runs under WSL2/Linux with no code changes — the Linux build of
`llmquotad` and `llmquota`, `llmquota cards check`, `llmquota scrape --mock`,
the API endpoints and a real scrape all work as-is.

**The dual-home problem.** Your credentials live in the Windows home
(`C:\Users\<name>\.claude`, `.codex`, …), but WSL has its own home and the
scrapers look under `~`. Point the WSL home at the Windows copies with
symlinks through `/mnt/c`:

```bash
ln -s /mnt/c/Users/<name>/.claude ~/.claude
ln -s /mnt/c/Users/<name>/.claude.json ~/.claude.json
ln -s /mnt/c/Users/<name>/.codex ~/.codex
ln -s /mnt/c/Users/<name>/.qwen ~/.qwen
ln -s /mnt/c/Users/<name>/.gemini-profiles ~/.gemini-profiles
ln -s /mnt/c/Users/<name>/.kimi ~/.kimi
ln -s /mnt/c/Users/<name>/.kimi-code ~/.kimi-code
```

`.env` can be symlinked into the WSL data folder (`llmquotad --print-data-dir`)
the same way if you want one copy. Prefer symlinks over the `*_PATH` env overrides: the local usage-log
scan (`~/.claude/projects`, `~/.codex/sessions`, `~/.kimi-code/sessions`) has
no env override, and symlinks cover it too.

**Gotchas (verified during testing):**

- **One writer at a time.** Claude/Kimi token self-refresh writes back through
  `/mnt/c` and works — but never run the Windows daemon and a WSL instance at
  the same time. Two writers can clobber the same token files.
- **Don't share build folders.** Build or unzip the Linux binaries in a
  Linux-native path (`~/…`), never into `/mnt/c/…` — the Windows and Linux
  builds would overwrite each other in `rust/target` and `bin/`.
- **WSL2 idle-shutdown kills `nohup`'d background processes** between separate
  `wsl --` invocations. For a persistent service use a systemd user unit
  running `llmquotad --no-tray` ([`operations.md#running-at-login`](operations.md#running-at-login));
  WSL runs systemd when `[boot] systemd=true` is set in `/etc/wsl.conf`.
- **Stopping it:** `llmquota stop` (it signals the pid in the daemon's lock
  file), never `pkill` by pattern from a `bash -c` wrapper, which matches the
  wrapper itself.
- **Mock mode just works.** `llmquotad --mock` is zero-config; without
  credentials, real scrapes degrade gracefully to UNAVAILABLE cards by design.

## Secrets

- `.env` is gitignored and must stay that way. `.env.example` contains only
  blank placeholders — never add real values to it.
- Credentials are read from the OS environment first, then `.env`, and from
  local credential files (`~/.claude/.credentials.json`, `~/.codex/auth.json`,
  `~/.gemini-profiles/*/.gemini/oauth_creds.json`, `~/.qwen/settings.json`,
  `~/.kimi*/credentials/kimi-code.json`). Treat these as read-only unless the
  task explicitly is about credential refresh.
- Never commit `state.json`; it can contain account emails and usage data.
- `llmquota gemini-login` needs `ANTIGRAVITY_OAUTH_CLIENT_SECRET` (or
  `GEMINI_OAUTH_CLIENT_SECRET` with `--gemini`) in the environment or `.env`.
  Those installed-app client secrets are deliberately not in the repo because
  GitHub secret scanning blocks them — do not hardcode them back.
- Before committing, scan for tokens/keys/PII:
  `grep -rniE "sk-ant|sk-kimi|sk-cp|gho_|ghp_|github_pat|sessionKey=" . --exclude-dir=node_modules`

## Operational tuning

| Variable | Purpose |
|---|---|
| `SCRAPE_INTERVAL` | Scrape cadence in seconds (minimum 10, default 60) |
| `SCRAPE_OUT` | Where an out-of-band one-shot scrape writes (the daemon always writes `data/state.json`) |
| `SCRAPE_HTTP_TIMEOUT_MS`, `SCRAPE_HTTP_RETRIES` | Per-request timeout and retry count for provider scrapers |
| `CATALOG_TTL_MS` | Model catalog cache (default 15 min) |
| `USAGE_LOOKBACK_HOURS`, `USAGE_MAX_FILE_BYTES` | Local token-usage tracker tuning (baseline window, per-file read cap) |
| `CLAUDE_MIN_FETCH_INTERVAL_MS`, `CLAUDE_RATE_LIMIT_BACKOFF_MS`, `CLAUDE_CACHE_MAX_AGE_MS` | Claude 429 handling (defaults 5 min, 10 min, 6 h) |
| `CODEX_ENABLE_REFRESH` | `1` lets the scraper rotate Codex tokens |
| `API_PORT`, `API_HOST` | API bind address (default `127.0.0.1:8787`). Keep it loopback: reads are unauthenticated and writes are only gated by the per-install token in `data/api-token` (plus Host/Origin checks), so binding to a LAN address exposes the dashboard to anyone on the network |

The agent layer's variables are listed in [`agent.md`](agent.md#environment).
