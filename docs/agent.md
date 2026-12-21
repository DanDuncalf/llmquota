# Agent query layer (CLI + MCP)

The dashboard ships its own agent-facing query layer in `src/agent/` — the
`llmquota` CLI and a stdio MCP server. Both read the live API first, fall back
to `data/state.json`, and can run a one-shot scrape when the snapshot is stale.
Nothing leaves this checkout; there is no second project to install. For the
product overview and documentation index, see [`../README.md`](../README.md).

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
| `recommended_next` | the exact window the dashboard's **Next pick** shows (shared `pickTopRecommendation` + `nextPickEligible`; metered fallback included) |

`status` uses the dashboard's vocabulary: `available`, `backup` (plan spent but
a funded, enabled paid backup exists), `cooldown`, `metered` (meter-only card),
or `unavailable`. Rows the card hides — a 0%-used 5h session behind a fully
spent weekly cap — are omitted from `five_hour`/`windows` here too, so CLI text
and MCP JSON match the web UI.

Queries work by **company** (`claude`, `openai`, `gemini`/`agy`, `kimi`,
`deepseek`, …), by **model** (`gpt-6.1-sol`, `gemini-3.8-flash-high`,
`kimi-for-coding`, …), or by **account** (`you@example.com`,
`second@example.com`) for the multi-account Agy harness.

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
```

Output is **human-readable text by default**; `--json` prints the full payload
for scripts and agents. With no query, `llmquota` lists every vendor that has an
active (`shown`) card — hidden template cards are not listed.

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

## MCP tools

| Tool | Arguments | Returns |
|---|---|---|
| `get_quota` | `query` (company, model, or account), optional `refresh`, optional `include_models`, optional `sort` (`default` / `available` / `underutilized`) | compact JSON payload |
| `list_quota` | optional `refresh`, optional `sort` (`default` / `available` / `underutilized`) | every provider with an active card, compact |

Both tools default to card order (`sort: "default"`). Pass `sort: "available"`
for most remaining plan capacity first, or `sort: "underutilized"` for the
pace-adjusted metric below. The provider array is sorted in place, so
`providers[0]` is the first card in the selected order.

Gemini via the **Agy harness** is reported once per linked Google account. Each
entry has `provider: "gemini"`, `harness: "agy"`, and an `account` email; query
`gemini` / `agy` / `antigravity` for both accounts, or `you@example.com` for one.

`refresh`:

* omitted → auto: scrape if the snapshot is older than `LLMQUOTA_MAX_AGE_SEC` (300 s)
* `true` → always scrape (~2 s, hits provider APIs)
* `false` → never scrape; serve the snapshot as-is

MCP servers log to **stderr** only; stdout is the protocol channel.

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
3. MCP: pass `sort: "underutilized"` (or `"available"`) to `list_quota` /
`get_quota`.

The first usable plan window in that order is the capacity most likely to
expire unused, so run your next work there before its reset. `recommended_next`
still names the single window the dashboard's ★ NEXT picks; it is not changed
by the sort order.

## Register it

**Codex** (`~/.codex/config.toml`):

```toml
[mcp_servers.llmquota]
command = 'C:\Program Files\nodejs\node.exe'
args = ['E:\path\to\llmquota\node_modules\tsx\dist\cli.mjs', 'E:\path\to\llmquota\src\agent\mcp-server.ts']
```

**Kimi CLI**

```bash
kimi mcp add llmquota -- node E:\path\to\llmquota\node_modules\tsx\dist\cli.mjs E:\path\to\llmquota\src\agent\mcp-server.ts
kimi mcp list
```

**Claude Code**

```bash
claude mcp add llmquota -- node E:\path\to\llmquota\node_modules\tsx\dist\cli.mjs E:\path\to\llmquota\src\agent\mcp-server.ts
```

**Any JSON-config client** (`mcpServers` block):

```json
{
  "mcpServers": {
    "llmquota": {
      "command": "node",
      "args": [
        "E:\\path\\to\\llmquota\\node_modules\\tsx\\dist\\cli.mjs",
        "E:\\path\\to\\llmquota\\src\\agent\\mcp-server.ts"
      ]
    }
  }
}
```

## Data freshness and failure behavior

`data/state.json` belongs to the scraper daemon. When the agent CLI/MCP needs
fresher data it runs a one-shot scrape that writes **`data/agent-state.json`**
(`SCRAPE_OUT`) and reads that file back — so an agent running without provider
credentials can never overwrite the dashboard's snapshot. Any other out-of-band
caller can do the same with `npm run scrape -- --once --out=PATH`.

Resolution order on every call:

1. `GET http://127.0.0.1:8787/api/quota-state` (dashboard running)
2. `data/state.json` (dashboard stopped — still works, but ages)
3. one-shot `tsx src/scraper/index.ts --once` when stale and refresh is allowed

If a scrape fails, the tool still returns the last snapshot and appends a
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

`npm run test:agent` spawns the real MCP server over stdio, lists tools, and
queries a company (`kimi`), a model (`gpt-6.1-sol`), a prepaid balance
(`deepseek`), both Agy accounts, plus an unknown query. It is a live-data smoke
test: a failure usually means "check the dashboard state" before assuming a code
regression.
