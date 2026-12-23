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
  and `rankUtilization`/`compareUtilization` (most underutilized) must be imported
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
  exists. Cursor has no usable route either (login token in its live SQLite
  state; usage endpoints disagree between clients) — its card stays
  console-only on purpose.
- **Claude's usage endpoint rate-limits (429).** Keep the cache/poll/backoff
  behavior in `claude.ts` (see
  [`docs/setup.md#claude--needs-one-manual-step`](docs/setup.md#claude--needs-one-manual-step)).
  Do not go back to "one failed fetch = UNAVAILABLE".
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
  models all draw on the Antigravity account's pools. Every shown card gets an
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
  10% free itself, is never the next pick.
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
