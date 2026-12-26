# Agent query layer (CLI)

The dashboard ships its own agent-facing query layer in `src/agent/` — the
`llmquota` CLI. It reads the live API first, falls back to `data/state.json`,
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
llmquota.cmd                       # every vendor with an active card, text
llmquota.cmd kimi                  # text (add E:\path\to\llmquota to PATH → llmquota)
llmquota.cmd deepseek              # text with dollars_left
llmquota.cmd gpt-6.1-sol           # text via model -> provider
llmquota.cmd agy                   # both linked Gemini/Agy accounts
llmquota.cmd you@example.com       # one Agy account by email/local-part
llmquota.cmd kimi --json           # the full JSON payload instead of text
llmquota.cmd --list --refresh      # every vendor, fresh scrape
llmquota.cmd --list --sort available       # most remaining plan capacity first
llmquota.cmd --list --sort underutilized   # pace-adjusted underutilized first
llmquota.cmd --list --sort expiring        # least window time left with ≥10% free first
```

On macOS/Linux use `npm run query -- <args>` (or an equivalent `llmquota`
wrapper) instead of `llmquota.cmd`. With no query, `llmquota` lists every vendor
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
(`rankAvailability`, `rankUtilization`, `rankExpiring` in `src/lib/utilization.ts`).
In short: `available` = most remaining headroom on the longest plan window;
`underutilized` = burn furthest behind elapsed window clock on the longest window;
`expiring` ("use it or lose it") = least window time left among all usable plan
windows with ≥10% free. The sort order never changes `recommended_next`.

## Data freshness and failure behavior

`data/state.json` belongs to the scraper daemon. When the agent CLI needs
fresher data it runs a one-shot scrape that writes **`data/agent-state.json`**
(`SCRAPE_OUT`) and reads that file back — so an agent running without provider
credentials can never overwrite the dashboard's snapshot. Any other out-of-band
caller can do the same with `npm run scrape -- --once --out=PATH`.

Resolution order on every call:

1. `GET http://127.0.0.1:8787/api/quota-state` (dashboard running)
2. `data/state.json` (dashboard stopped — still works, but ages)
3. one-shot `tsx src/scraper/index.ts --once` when stale and refresh is allowed

The agent layer is GET-only against the API, so it is unaffected by the API's
write token (`data/api-token`); its freshness refresh is a local one-shot
scrape, never an API mutation.

If a scrape fails, the CLI still returns the last snapshot and appends a
`refresh failed: …` warning. A missing/unreadable state file returns `ok: false`
with a hint.

## Invariants for editing `src/agent/`

- **Never re-derive quota numbers.** Reshape `data/state.json` (or the API copy)
  only; anything computed in `src/agent/` must already exist in the snapshot.
- **Never write `data/state.json`.** `refreshState()` spawns
  `src/scraper/index.ts --once` with `SCRAPE_OUT=data/agent-state.json` and reads
  its own snapshot back. `--out=PATH` / `SCRAPE_OUT` is the supported escape
  hatch for every out-of-band scrape — including `--mock` (whose drift state is
  persisted to that same path).
- **Reuse the dashboard's shared rules.** Import shared status, suppression,
  recommendation, availability and ranking helpers from `src/lib/` and
  `src/scraper/calculator` (listed in
  [`dashboard.md#window-semantics-and-shared-routing-rules`](dashboard.md#window-semantics-and-shared-routing-rules))
  — never write local copies in `normalize.ts`.
- **Keep the JSON shape stable.** `--json` is consumed by orchestration scripts
  (e.g. Python dispatchers); rename fields only with a repo-wide reference
  sweep, and update `skills/llmquota/SKILL.md` when flags or output fields change.

## Environment

| Variable | Default | Purpose |
|---|---|---|
| `LLMQUOTA_STATE` | `<repo>/data/state.json` | explicit snapshot path |
| `LLMQUOTA_AGENT_STATE` | `<repo>/data/agent-state.json` | snapshot written and read back by one-shot agent scrapes |
| `LLMQUOTA_API` | `http://127.0.0.1:8787` | dashboard API base |
| `LLMQUOTA_AUTO_REFRESH` | `1` | `0` disables implicit scrapes |
| `LLMQUOTA_MAX_AGE_SEC` | `300` | staleness threshold for auto-refresh |
| `LLMQUOTA_REFRESH_TIMEOUT_MS` | `90000` | scrape timeout |

`npm run test:agent` spawns the CLI against the live snapshot: one default text
run, then `--json` queries for a company (`moonshot`), a model, a prepaid
balance (`deepseek`), both Agy accounts, an account local-part, an Agy model,
the full list, all three sort orders and an unknown query. It is a live-data
smoke test that asserts specific providers/accounts exist on this machine — a
failure usually means "check the dashboard state" before assuming a code
regression.

The CLI runs through `tsx` (a production dependency), so the runtime-only
install (`npm install --omit=dev`) is sufficient — no Vite, Tailwind or
TypeScript needed. The agent layer is read-only against the API, so the write
token in `data/api-token` never applies to it.
