# Agent query layer (CLI)

The dashboard ships its own agent-facing query layer — the `llmquota` CLI
(`rust/cli/src/query.rs`, payloads and text in `rust/core/src/agent.rs`). It
reads the live API first, falls back to `<data>/state.json`,
and can run a one-shot scrape when the snapshot is stale. Nothing leaves this
checkout; there is no second project to install, and there is no MCP server
(agents load the portable skill [`skills/llmquota/SKILL.md`](../skills/llmquota/SKILL.md)).
For the product overview and documentation index, see [`../README.md`](../README.md).

**Output modes:** the CLI prints **human-readable text by default** — that is
what agents should read. Pass `--json` when a program (Python or any other
scripting language) needs structured fields; exit codes are 0 ok, 1 error,
2 bad usage.

| Field in the JSON | Meaning |
|---|---|
| `dollars_left` | USD balance from a metered row's `capacity.balance_usd` (DeepSeek, Kimi, Claude usage credits, netted DeepInfra balance); `null` when unknown (`dollars_spent` maps `capacity.spend_usd`) |
| `credits_left` | non-USD backup balance in credits (ChatGPT usage credits); `null` when the provider reports none |
| `renews_at` | next billing/charge date (ISO), from the provider API or the card's `billing` block; `null` when unknown |
| `renewal_cycle` | billing cadence — `monthly` / `annual` / `weekly` — when known |
| `auto_renew` | `false` when a cancelled plan ends at `renews_at` |
| `five_hour` | 5-hour session window: `used_pct`, `remaining_pct`, `resets_at`, `reset_in` |
| `weekly` | weekly window: same shape |
| `windows` | metered / other windows — plan, backup balance, and unavailable placeholders — each with its own `available` / `unavailable_reason` |
| `models` | per-model token usage over rolling 1 h / 5 h / 24 h |
| `recommended_next` | the exact window the dashboard's **Next pick** shows (shared `pickTopRecommendation` + `nextPickEligible`; paid-backup fallback on plan accounts only when enabled and funded, meter-only accounts included) |

`status` uses the dashboard's vocabulary: `available`, `backup` (plan spent but
a funded, enabled paid backup exists), `cooldown`, `metered` (meter-only card),
`info` (informational `info_only` status/count rows only — never quota or
routing picks), or `unavailable`. On `info_only` window entries `used_pct` and
`remaining_pct` are `null` and the object additionally carries `info_only: true`,
`remaining_count` and `count_unit`; their `reset_in_seconds` is `null` and
`reset_in` is `''`. Plan windows with `capacity.reset_unknown` likewise report
`reset_in_seconds: null` with `reset_in` `'unknown'`. Rows hidden by
`isSuppressedWindow()` (e.g. a 0%-used 5h session behind a fully spent weekly
cap) are omitted here too, so CLI output matches the web UI.

Queries work by **company** (`claude`, `openai`, `gemini`/`agy`, `kimi`,
`deepseek`, …), by **model** (`gpt-6.1-sol`, `gemini-3.8-flash-high`,
`kimi-for-coding`, …), or by **account** (`you@example.com`,
`second@example.com`) for the multi-account Agy harness. An exact model id wins
over a company match, so `kimi` resolves to Kimi's `kimi` model — query
`moonshot` for the company.

```bash
llmquota                               # every vendor with an active card, text
llmquota kimi                          # text (put the folder with the binaries on PATH)
llmquota deepseek                      # text with dollars_left
llmquota gpt-6.1-sol                   # text via model -> provider
llmquota agy                           # both linked Gemini/Agy accounts
llmquota you@example.com               # one Agy account by email/local-part
llmquota kimi --json                   # the full JSON payload instead of text
llmquota --list --refresh              # every vendor, fresh scrape
llmquota --list --sort available       # most remaining plan capacity first
llmquota --list --sort underutilized   # pace-adjusted underutilized first
llmquota --list --sort expiring        # least window time left with ≥10% free first
```

`llmquota query <args>` is the same command spelled out. With no query, `llmquota` lists every vendor
that has an active (`shown`) card — hidden template cards are not listed.

Text output:

```
LLM utilization — snapshot 3s old
query: openai (matched by provider)

ChatGPT (OpenAI)  [available]
  5h session   used     6%  left    94%  resets in 4h 44m
  weekly       used    17%  left    83%  resets in 6d 9h
  models (24h tokens):
    gpt-6.1-sol                           107822891  311 reqs

next: ChatGPT Weekly — 70.0% left, resets in 5d 5h
```

Gemini via the **Agy harness** is reported once per linked Google account. Each
entry has `provider: "gemini"`, `harness: "agy"`, and an `account` email; query
`gemini` / `agy` / `antigravity` for both accounts, or `you@example.com` for one.

`refresh`:

* omitted → auto: scrape if the snapshot is older than `LLMQUOTA_MAX_AGE_SEC` (300 s)
* `--refresh` → always scrape (~2 s, hits provider APIs)
* `--no-refresh` → never scrape; serve the snapshot as-is

Errors go to **stderr**; only the payload goes to stdout, so a script can parse
`--json` output directly.

## Card sort modes

`--sort default|available|underutilized|expiring` orders cards using the exact
same shared ranking helpers and formulas as the dashboard's **Card order** menu:
[`dashboard.md#card-order-drag--drop`](dashboard.md#card-order-drag--drop)
(`rank` in `rust/core/src/agent.rs`; the web UI's `rankAvailability`,
`rankUtilization` and `rankExpiring` in `src/lib/utilization.ts`).
In short: `available` = most remaining headroom on the longest plan window;
`underutilized` = burn furthest behind elapsed window clock on the longest window;
`expiring` ("use it or lose it") = least window time left among all usable plan
windows with ≥10% free. The sort order never changes `recommended_next`.

## Data freshness and failure behavior

`<data>/state.json` belongs to the daemon. When the daemon is running, it does
all the scraping: a refresh asks it to re-scrape each card that has data
(`POST /api/cards/:id/refresh`, the same call the clients make, with the write
token from `/api/session`) and reads `/api/quota-state` again, so the CLI never
calls a provider itself. Only with no daemon answering does the CLI scrape on
this computer: it runs a one-shot scrape (`llmquota scrape --once`, the same
binary) that writes **`<data>/agent-state.json`** (`SCRAPE_OUT`) and reads that
file back — so an agent running without provider
credentials can never overwrite the dashboard's snapshot. Any other out-of-band
caller can do the same with `llmquota scrape --once --out=PATH`.

Resolution order on every call:

1. `GET http://127.0.0.1:8787/api/quota-state` (dashboard running)
2. `<data>/state.json` (dashboard stopped — still works, but ages)
3. when stale and refresh is allowed: the daemon's per-card refresh if the
   API answered, otherwise a one-shot `llmquota scrape --once`

Reads are GET-only. A refresh through the daemon is the only API write the
agent layer makes, and the daemon's limits apply (30 refreshes a minute, one
per card every 10 s).

If a scrape fails, the CLI still returns the last snapshot and appends a
`refresh failed: …` warning. A missing/unreadable state file returns `ok: false`
with a hint.

## Invariants for editing the agent query

- **Never re-derive quota numbers.** Reshape `state.json` (or the API copy)
  only; anything computed in `query.rs` / `core/src/agent.rs` must already exist
  in the snapshot.
- **Never call a provider while the daemon runs.** Ask it to refresh instead.
- **Never write the daemon's `state.json`.** The no-daemon refresh spawns
  `llmquota scrape --once` with `SCRAPE_OUT=<data>/agent-state.json` and reads
  its own snapshot back. `--out=PATH` / `SCRAPE_OUT` is the supported escape
  hatch for every out-of-band scrape — including `--mock` (whose drift state is
  persisted to that same path).
- **Reuse the dashboard's shared rules.** Use the status, suppression,
  recommendation and availability rules in `rust/core/src/rules.rs`
  (listed in
  [`dashboard.md#window-semantics-and-shared-routing-rules`](dashboard.md#window-semantics-and-shared-routing-rules))
  — never write local copies in the agent code.
- **Keep the JSON shape stable.** `--json` is consumed by orchestration scripts
  (e.g. Python dispatchers); rename fields only with a repo-wide reference
  sweep, re-record the agent goldens (`cargo run -p llmquota-parity -- agent
  record`), and update `skills/llmquota/SKILL.md` when flags or output fields
  change.

## Environment

| Variable | Default | Purpose |
|---|---|---|
| `LLMQUOTA_STATE` | `<data>/state.json` | explicit snapshot path |
| `LLMQUOTA_AGENT_STATE` | `<data>/agent-state.json` | snapshot written and read back by one-shot agent scrapes |
| `LLMQUOTA_API` | the local daemon's port (`endpoint.json`), else `http://127.0.0.1:8787` | dashboard API base |
| `LLMQUOTA_AUTO_REFRESH` | `1` | `0` disables implicit scrapes |
| `LLMQUOTA_MAX_AGE_SEC` | `300` | staleness threshold for auto-refresh |
| `LLMQUOTA_REFRESH_TIMEOUT_MS` | `90000` | scrape timeout |

`cargo run -p llmquota-parity -- agent check` runs the CLI against fixture
snapshots with the API down and compares every answer with its golden
(`rust/parity/agent/`): text and JSON queries for companies, models, accounts,
prepaid balances, the three sort orders, unknown queries, stale snapshots and
refresh timeouts.

The CLI is one binary with no runtime. The agent layer is read-only against
the API, so the write token in `<data>/api-token` never applies to it.
