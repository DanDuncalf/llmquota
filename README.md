# LLMQuota by Threadbull
**Install (agent one-liner):** Install https://github.com/DanDuncalf/llmquota and ensure 
it is part of this machines startup sequence. Then launch it and show me the browser 
interface.  Then install it as an MCP.

**One fuel gauge for every LLM subscription. You can see it, and so can your agents.**

<sub>Untangling the AI mess.</sub>

![LLMQuota dashboard (demo data): one card per subscription with quota bars, live token-rate sparklines in each header, status panels, a card-order control and the global settings menu](docs/images/dashboard.png)

Every LLM subscription has its own limits, console and reset clock — and your
agents can't see any of it. LLMQuota reads your **real** remaining quota from
each provider and exposes it as a local dashboard, an MCP tool and a CLI. Local
only; reuses the logins and CLI logs you already have.

## The dashboard

`http://127.0.0.1:5173` — leave the tab open, it updates itself.

- **One card per subscription**, a bar per window with % used and a live reset
  countdown; metered providers show balances. Two Google accounts get two cards.
- **★ NEXT PICK** names the window to use now (most unused capacity per hour
  before reset). **Card order**: A→Z, **Most available**, **Most underutilized**
  (lowest burn vs. elapsed window time, so capacity about to expire gets used).
- **Status panels**: critical, cooldown, metered, unavailable.
- **Token pulse** in each card header: a stacked tokens/s sparkline (output,
  uncached input, cached input) from local CLI logs. Hover for the graph,
  per-model breakdown and 15 min / 1 hour / 8 hours / 24 hours ranges.
- **Per-model token usage** (1h / 5h / 24h), full model catalogs, banked resets
  and prepaid balances.
- **Per-card and global tuning.** Each card's **☰** sets refresh rate and graph
  time frame; the header's **☰** sets global refresh, global graph view and
  smart quiet (idle cards slow to 5-minute checks). Hand-edited
  `data/settings.json` values still show as the checked option.
- Drag to reorder cards; the **Cards** tab switches on any of the 44 provider
  templates.

Screenshots use the built-in demo data (`npm run dev:mock`).

## CLI

`npm run query -- [query] [flags]` (or put `llmquota.cmd` on PATH on Windows).
Text by default; no query lists every active card.

| Flag | Effect |
|---|---|
| `llmquota [company\|model\|email]` | Query one provider, model or account |
| `--list`, `-l`, `--all` | List every active card |
| `--json` | Machine-readable JSON instead of text |
| `--text`, `--plain` | Force text output |
| `--refresh` / `--no-refresh` | Scrape fresh first / use the snapshot as-is |
| `--no-models` | Omit the per-model 24h token table |
| `--sort default\|available\|underutilized` | Default order, most free capacity first, or least burn vs. elapsed window first |
| `--help`, `-h` | Usage |

Env: `LLMQUOTA_STATE` (state file), `LLMQUOTA_API` (API base),
`LLMQUOTA_AUTO_REFRESH=0` (never scrape automatically), `LLMQUOTA_MAX_AGE_SEC`
(staleness threshold, default 300).

Example run with mock data (`npm run dev:mock` running, then
`npm run query -- --list --sort underutilized`):

```
LLM utilization — snapshot 14s old

Antigravity — second@example.com (Google)  [available]
  Gemini 2.5 Pro  used  32.7%  left  67.3%  resets in 1h 58m
  Gemini 2.5 Flash  used   8.7%  left  91.3%  resets in 21h 59m

Antigravity — you@example.com (Google)  [available]
  Gemini 2.5 Pro  used     9%  left    91%  resets in 20h 57m
  Gemini 2.5 Flash  used    30%  left    70%  resets in 18h 52m

DeepSeek (DeepSeek)  [metered]
  metered balance  $20.80 left
...
ChatGPT (OpenAI)  [backup]
  5h session      used    94%  left     6%  resets in 42m
  weekly          used  97.5%  left   2.5%  resets in 5d 19h
  backup balance  250 credits

Claude (Anthropic)  [cooldown]
  5h session      used  92.6%  left   7.4%  resets in 57m
  weekly          used  98.4%  left   1.6%  resets in 5d 19h
  backup balance  $12.50 left

next: Antigravity — second@example.com Gemini 2.5 Pro — 67.3% left, resets in 1h 58m
```

Abridged; mock values drift each run.

## Agents (MCP)

stdio command — substitute your checkout path for `/path/to/llmquota`:

```json
{ "mcpServers": { "llmquota": { "command": "node", "args": ["/path/to/llmquota/node_modules/tsx/dist/cli.mjs", "/path/to/llmquota/src/agent/mcp-server.ts"] } } }
```

- Claude Code: `claude mcp add llmquota -- node <checkout>/node_modules/tsx/dist/cli.mjs <checkout>/src/agent/mcp-server.ts`
- Codex (`~/.codex/config.toml`): same command/args under `[mcp_servers.llmquota]`
- Kimi Code / Cursor / others: the `mcpServers` block above (Kimi: `/mcp-config`)

Tools: `get_quota(query)` — one provider, model or account (`five_hour`, `weekly`,
`dollars_left`, per-model usage, `recommended_next`) — and `list_quota()` for every
provider. Answers come from the running dashboard; a snapshot older than 5 minutes is
re-scraped first. Works with the dashboard stopped too. Tell your agent:
"Before long tasks call `get_quota`; prefer `recommended_next`; use metered providers last."

## Install (2 minutes)

Needs Node 18.17+ and git.

```bash
git clone https://github.com/DanDuncalf/llmquota
cd llmquota
npm install
cp .env.example .env      # optional: API keys for key-based providers
npm run dev               # scraper + API (:8787) + dashboard (:5173)
```

Open <http://127.0.0.1:5173>. Log into the CLIs you already use (`claude`,
`codex login`, Kimi Code); run `npm run gemini-login -- you@example.com` once per
Google account; add keys in `.env` for MiniMax, DeepSeek, DeepInfra. Per-provider
details, macOS Keychain and WSL/Linux notes: [`docs/setup.md`](docs/setup.md).
Run it in the background (systemd, launchd, cron, Windows logon task):
[`docs/operations.md`](docs/operations.md#running-the-scraper-as-a-service).

## Providers

Live, on by default: Claude, ChatGPT/Codex, Gemini via Antigravity (multi-account),
Kimi Code, DeepSeek, DeepInfra. MiniMax and Qwen have scrapers but ship hidden.
**36 more cards ship as templates** (OpenRouter, Groq, Cursor, Copilot, xAI,
Mistral, Bedrock…) — a provider is a JSON file in `config/cards/`; turn one on in
the Cards view ([`docs/cards.md`](docs/cards.md)).

## How it works

```
scraper daemon (60s) ──► data/state.json ──► Express API :8787 ──► React UI :5173
   ├─ provider quota APIs                                        └─► llmquota CLI / MCP
   ├─ provider model catalogs
   └─ local CLI logs (token usage)
```

Each window gets a **Waste Risk Score**: `(100 − used%) / hours until reset`; the
highest becomes `recommended_next`
([rules](docs/dashboard.md#waste-risk-score)).

## Documentation

| Document | Contents |
|---|---|
| [`docs/setup.md`](docs/setup.md) | Credentials and quirks for every provider, `.env` tuning |
| [`docs/agent.md`](docs/agent.md) | CLI and MCP server: JSON fields, freshness, environment |
| [`docs/dashboard.md`](docs/dashboard.md) | Status panels, card windows, usage tables, Waste Risk Score, card order |
| [`docs/cards.md`](docs/cards.md) | Card JSON spec, template library, editing cards in the UI |
| [`docs/usage.md`](docs/usage.md) | Where token usage and model catalogs come from, and their caveats |
| [`docs/api.md`](docs/api.md) | HTTP API and the `curl` text report |
| [`docs/operations.md`](docs/operations.md) | npm scripts, running as a service (systemd, launchd, cron, Windows logon task), verification |
| [`docs/architecture.md`](docs/architecture.md) | Data flow, module layout, state contract, adding scrapers |
| [`AGENTS.md`](AGENTS.md) | Rules for coding agents working on this repo |

## Version history

| Version | Date | Highlights |
|---|---|---|
| 0.12.0 | 2026-12-20 | Header token pulse with 15 min / 1 hour / 8 hours / 24 hours graph ranges (per card and global, from 24 h of retained pulse events) and per-card refresh rates + smart quiet; DeepInfra and Antigravity graphs; global refresh/view/smart-quiet **☰** menu in the dashboard header (Cards view panel removed), card menus with Refresh rate and Graph view pickers plus checked `(settings.json)` rows for hand-edited values; most-available and most-underutilized (pace-adjusted) sorts in the dashboard list box, CLI and MCP; 15s/30s removed from the refresh-rate picker; mock mode generates a token pulse; cleaner refresh icon; shared JSON/text summary derivation and trimmed backend duplication. |
| 0.11.2 | 2026-12-18 | Kimi monthly total quota window — reads `limit_month_total` from the Code API or `subscriptionBalance` from Kimi web stats; monthly cap now gates availability and renders on the card. |
| 0.11.1 | 2026-12-15 | Fixed CLI/web status and countdown drift; consolidated quota logic with unit tests; coherent mock cooldown/backup scenarios. |
| 0.11.0 | 2026-12-05 | LLMQuota wordmark and 2-row summary strip; compact cards and tooltips; window pace marker. |
| 0.10.0 | 2026-12-03 | Backup balances, shared quota helpers and the text CLI default. |
| 0.1.0 | 2026-11-10 | Initial import: quota dashboard, provider scrapers, local usage logs and cards; CLI + MCP agent layer; cards-as-data registry and Cards view; DeepSeek platform usage; billing/renewal dates; WSL/Linux/macOS service scripts. |

## License

MIT. Not affiliated with Anthropic, OpenAI, Google, Moonshot, MiniMax, DeepInfra,
DeepSeek or Alibaba. Most quota endpoints are internal and undocumented, and can
change without notice; when one breaks, its card shows `UNAVAILABLE` and the
other providers keep working.
