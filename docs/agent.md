# Agent query layer (CLI)

The dashboard ships its own agent-facing query layer in `src/agent/` — the
`llmquota` CLI. It reads the live API first, falls back to `data/state.json`,
and can run a one-shot scrape when the snapshot is stale. Nothing leaves this
checkout; there is no second project to install. For the product overview and
documentation index, see [`../README.md`](../README.md).

**Output modes:** the CLI prints **human-readable text by default** — that is
what agents should read. Pass `--json` when a program (Python or any other
scripting language) needs structured fields; exit codes are 0 ok, 1 error,
2 bad usage.

| Field in the JSON | Meaning |
|---|---|
| `dollars_left` | prepaid USD balance (DeepSeek, Kimi, Claude usage credits; DeepInfra is postpaid so it reports `dollars_spent`) |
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
`reset_in_seconds: null` with `reset_in` `'unknown'`. Rows the card hides — a
0%-used 5h session behind a fully spent weekly cap — are omitted from
`five_hour`/`windows` here too, so CLI output matches the web UI.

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

## Maximizing token utilization

### Most available (plain plan capacity)

Plan quotas are percentages, not token counts, so **most available** sorts by
the remaining % of each card's highest-level plan window (longest duration:
monthly > weekly > 5h; multi-pool cards use the most free usable pool). Usable
plan cards come first, then metered balances (largest first), then unavailable.
This is the right sort when you simply want the plan with the most headroom
left; the provider does not expose plan token caps, so no token total is
invented.

### Most underutilized (pace-adjusted)

Subscriptions expire unused when a window is nearly over but its bar is still
low. The **most underutilized** sort ranks cards by burn relative to the window
clock, not raw used%:

```
gap = elapsed% - used%          (highest-level plan window: monthly > weekly > 5h)
elapsed% = 1 - reset_in_seconds / (window_hours * 3600)
```

- **Claude weekly 35% used, half the week gone** → `50 - 35 = +15`.
- **ChatGPT weekly 20% used, 3% of the week gone** → `3 - 20 = -17`.
  Claude ranks first even though its raw used% is higher.
- Multiple pools at the highest level (Antigravity weeklies) use the most
  underutilized usable pool.
- **Metered-balance cards** (highest balance first) and cards whose
  highest-level plan bar is fully used (≥99%) or whose account is gated rank
  after usable plan cards; **unavailable** cards are last.
- A window with no known duration falls back to raw free capacity
  (`100 - used%`).

How to use it:

1. Dashboard: choose **📉 Most underutilized** in the **Card order** list box;
the bars' elapsed markers show fill behind the clock.
2. CLI: `llmquota.cmd --list --sort underutilized` (or `--sort available` for
plain headroom, and add `--json` for scripts).

### Use it or lose it (expiring capacity)

Ranks cards by **window clock position**: how little of each window's own time
is left, while real headroom still remains to use before the reset wipes it.

```
elapsed%  = (1 - reset_in_seconds / (hours × 3600)) × 100   # 0–100, clamped
timeLeft% = 100 - elapsed%                                  # least first
```

`hours` is the declared window length (or the reported `limit_window_hours`).
A window is a candidate only when it is a plan row with known reset and
duration, **at least 10% free** (`MIN_FREE_PCT` — "unless almost nothing is
left"), under 99% used and not gated (priority 999). Metered, `info_only`,
unavailable and `reset_unknown` rows never qualify.

- **All usable plan windows** on the card compete (not just the longest, unlike
  Most underutilized). The card's score is its best window's `elapsed%`.
- Tie-breaks: least time left (highest `elapsed%`), then most free %, then the
  shorter absolute countdown. Cards tie on score, then on free %.
- **Tiers:** usable plan -> metered by balance -> exhausted (low headroom
  <10% free, unknown-reset/duration or gated plan rows; most remaining % first)
  -> unavailable (including info-only cards) last.
- Example: Claude weekly at 90% used with 11h19m left of 168h (~6.7% time left,
  10% free) beats Antigravity's 5h bar at 3.1% used with 4h12m left (~84% time
  left). Kimi's monthly bar (31.7% used, ~92.6% of the month
  still ahead) scores only ~7 on its own — usage is ahead of its clock and
  nothing is about to lapse — so it does not drive Kimi's card; Kimi's card
  score comes from its weekly bar (~73% free, ~89% of the week elapsed ≈ 89),
  placing Kimi between Claude and Antigravity. Most underutilized instead compares `elapsed% - used%` on
  the longest window only.
- Invoke: Dashboard **⏳ Use it or lose it**, or `llmquota.cmd --list --sort
  expiring` / `--sort=expiring`. The `--json` shape is unchanged.

The first usable plan window in that order is the capacity most likely to
expire unused, so run your next work there before its reset. `recommended_next`
still names the single window the dashboard's ★ NEXT picks; it is not changed
by the sort order.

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
the full list, all three sort orders and an unknown query. It is a live-data smoke
test: a failure usually means "check the dashboard state" before assuming a code
regression.

The CLI runs through `tsx` (a production dependency), so the runtime-only
install (`npm install --omit=dev`) is sufficient — no Vite, Tailwind or
TypeScript needed. The agent layer is read-only against the API, so the write
token in `data/api-token` never applies to it.
