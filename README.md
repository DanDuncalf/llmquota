# LLMQuota by Threadbull
**Install (agent one-liner):**

```text
Install https://github.com/DanDuncalf/llmquota: unzip the release for this OS into a folder that stays (or build it with `cargo build --release` in rust/, see docs/rust.md), run llmquotad, turn on Launch at Login from its tray menu (or run `llmquota autostart on`), then show me http://127.0.0.1:8787. Then install the bundled agent skill (skills/llmquota/) so agents can query it.
```

**One fuel gauge for every LLM subscription. You can see it, and so can your agents.**

<sub>Untangling the AI mess.</sub>

![LLMQuota dashboard (demo data): one card per subscription with quota bars, live token-rate sparklines in each header, status panels, a card-order control and the global settings menu](docs/images/dashboard.png)

Every LLM subscription has its own limits, console and reset clock — and your
agents can't see any of it. LLMQuota reads your **real** remaining quota from
each provider and exposes it as a local dashboard and an agent-friendly CLI.
Local only; reuses the logins and CLI logs you already have.

## The dashboard

`http://127.0.0.1:8787` — served by `llmquotad` itself; leave the tab open, it
updates itself. Two native clients draw the same dashboard without a browser
(`llmquota-egui` and the C++ `llmquota-imgui`).

- **Compact list**: one small row per subscription with the provider's logo,
  its token sparkline and the 5h + weekly (or monthly) used %, or its balance;
  hover a row for the full card, or expand to the card grid. Light, dark or
  system theme.
- **One card per subscription**, a bar per window with % used and a live reset
  countdown; metered providers show balances. Two Google accounts get two cards.
- **★ NEXT PICK** names the window to use now (most unused capacity per hour
  before reset). **Card order**: A→Z, **Most available**, **Most underutilized**
  (lowest burn vs. elapsed window time), **Use it or lose it** (least window
  time left while at least 10% is still free, across every plan window: use it
  before the reset wipes it). Underutilized asks who is behind the clock on the
  longest window; use it or lose it asks whose window clock is nearly out.
- **Token pulse** in each card header: a stacked tokens/s sparkline (output,
  uncached input, cached input) from local CLI logs. Hover for the graph,
  per-model breakdown and 15 min / 1 hour / 8 hours / 24 hours ranges.
- **Per-model token usage** (1h / 5h / 24h), full model catalogs, banked resets
  and prepaid balances.
- **Per-card and global tuning.** Each card's **☰** sets refresh rate and graph
  time frame; the toolbar's **Settings** sets global refresh, global graph view and
  smart quiet (idle cards slow to 5-minute checks). Hand-edited
  `settings.json` values (in the data folder) still show as the checked option.
- Drag to reorder cards; the **Cards** tab switches on any of the 47 provider
  templates.

Screenshots use the built-in demo data (`llmquotad --mock`).

## CLI

`llmquota [query] [flags]` (put the folder with the binaries on `PATH`).
Text by default; no query lists every active card.

| Flag | Effect |
|---|---|
| `llmquota [company\|model\|email]` | Query one provider, model or account |
| `--list`, `-l`, `--all` | List every active card |
| `--json` | Machine-readable JSON instead of text |
| `--text`, `--plain` | Force text output |
| `--refresh` / `--no-refresh` | Scrape fresh first / use the snapshot as-is |
| `--no-models` | Omit the per-model 24h token table |
| `--sort default\|available\|underutilized\|expiring` | Default order, most free capacity first, least burn vs. elapsed window first, or least window time left with ≥10% free headroom first (use it or lose it) |
| `--help`, `-h` | Usage |

Env: `LLMQUOTA_STATE` (state file), `LLMQUOTA_AGENT_STATE` (one-shot scrape
snapshot), `LLMQUOTA_API` (API base), `LLMQUOTA_AUTO_REFRESH=0` (never scrape
automatically), `LLMQUOTA_MAX_AGE_SEC` (staleness threshold, default 300),
`LLMQUOTA_REFRESH_TIMEOUT_MS` (one-shot scrape limit, default 90000).

Example run with mock data (`llmquotad --mock` running, then
`llmquota --list --sort underutilized`):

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

## Agents (CLI)

Agents query the same snapshot through the `llmquota` CLI:

```bash
llmquota kimi                  # text — what an agent reads
llmquota --list --sort available
llmquota --list --sort expiring   # least window time left with ≥10% free first
llmquota kimi --json           # machine-readable — for Python or any script
```

**Text is the default** and is meant to be read directly: one block per provider
with used % / left % / reset countdowns, metered balances, the per-model 24h
token list and a final `next:` recommendation. Use `--json` when a program needs
fields (`five_hour`, `weekly`, `dollars_left`, per-model usage,
`recommended_next`, `alerts[]`); the full shape is in
[`docs/agent.md`](docs/agent.md). Answers come from the running dashboard; a
snapshot older than 5 minutes is re-scraped first, and it works with the
dashboard stopped too. Tell your agent: "Before long tasks run `llmquota --list
--sort available`; prefer `recommended_next`; use metered providers last." Use
`--sort expiring` to spend capacity whose window is nearly over.

The CLI is one small binary with no runtime to install; it only reads from the
dashboard, so it needs no token.

**Skill for agents:** [`skills/llmquota/SKILL.md`](skills/llmquota/SKILL.md) ships
in this repo and is portable — copy it into any agent's skill folder and agents
get the query patterns, output modes and routing guidance above, auto-loaded when
quota questions come up.

**Alerts** (toolbar Settings, stored in `settings.json` in the data folder): alert when any
window hits a used-% threshold (global default + per-card overrides in each card's
☰ menu) and when a provider becomes unavailable. New alerts land in the
daemon log (`llmquotad-<date>.log`) and as an optional system notification from the open
dashboard tab (Web Notification API — allow the permission once; on Windows the
browser routes it to the Action Center). The active set also rides along in
the CLI JSON (`alerts[]`) and `/api/quota-state`.

## Install (2 minutes)

**From a release (interactive installer):**

- **GUI installer (Windows, macOS, Linux):** download and run
  `llmquota-setup-<version>-<os>` from
  [Releases](https://github.com/DanDuncalf/llmquota/releases). Check any
  combination of the **CLI tool** (`llmquota`), **Rust desktop UI**
  (`llmquota-egui`), and **C++ desktop UI** (`llmquota-imgui`) — or leave them
  unchecked for the **Web UI only** (`llmquotad`). Downloads only the binaries
  you select (or installs offline when run from an extracted release archive),
  and supports **Modify / Upgrade** and **Uninstall**.
- **Interactive scripts:** run `install.ps1` (Windows) or `bash install.sh`
  (macOS / Linux) with toggle prompts or non-interactive flags
  (`--cli`/`--no-cli`, `--egui`, `--imgui`, `--web-only`, `--all`, `--yes`).
- **Portable unzip:** unzip the archive for your OS (all four binaries plus
  `llmquota-setup` are bundled) into a folder you keep and run `llmquotad`.
  Turn on **Launch at Login** from its tray menu, then **Open in Browser**.

The binaries are not signed yet;
[`docs/rust.md`](docs/rust.md#install-from-a-release) says how to get past
SmartScreen and the macOS quarantine.

**From source** (Rust stable; on Linux also the X11/OpenGL
development packages listed in [`docs/rust.md`](docs/rust.md#building-from-source)):

```bash
git clone https://github.com/DanDuncalf/llmquota
cd llmquota/rust
cargo build --release -p llmquotad -p llmquota-cli -p llmquota-egui
./target/release/llmquotad
```

Log into the CLIs you already use (`claude`, `codex login`, Kimi Code); run
`llmquota gemini-login you@example.com` once per Google account; put keys for
MiniMax, DeepSeek, DeepInfra and the other key-based providers in `.env` in the
data folder (`llmquotad --print-data-dir` prints it; start from
[`.env.example`](.env.example)). Per-provider details, macOS Keychain and
WSL/Linux notes: [`docs/setup.md`](docs/setup.md).

Coming from the Node version? `llmquota migrate --from <old checkout>` moves
your data, `.env` and logon task across ([`docs/rust.md`](docs/rust.md#switching-over-from-the-node-service)).

**Developing the web UI** needs Node 18.17+: `npm install`, then `npm run ui`
(Vite with hot reload on `:5173`, proxying `/api` to a running `llmquotad`).
Any `src/ui/**` change must ship with a rebuilt, committed bundle:
`npm run ui:build` and commit `dist-ui/` in the same commit, because
`llmquotad` embeds it.

## Providers

Live, on by default: Claude, ChatGPT/Codex, Gemini via Antigravity (multi-account),
Kimi Code, DeepSeek, DeepInfra (6 cards). The other **41 cards** in `config/cards/`
ship hidden (`shown: false`): **21 have scrapers registered** (MiniMax, OpenRouter,
Z.ai, GitHub Copilot, Cursor, Windsurf, Kiro, Ollama Cloud, Grok, Gemini App, Trae,
Perplexity, llama.cpp, Novita, Hyperbolic, Vercel AI Gateway, OpenCode Go and more;
`qwen` reports UNAVAILABLE until a public quota endpoint exists) and **20 are
documented scraperless templates** with no public quota/balance API. A provider
is a JSON file in `config/cards/`; turn any card on in the Cards view
([`docs/cards.md`](docs/cards.md)).

## How it works

One per-user process, `llmquotad`, does everything; the other binaries are
clients of it.

```
llmquotad
 ├─ scraper loop (60 s) ── provider quota APIs, model catalogs,
 │                         local CLI logs (token usage)
 │        └──► <data>/state.json
 ├─ HTTP server 127.0.0.1:8787 ── /api/* + the embedded web UI (dist-ui/)
 └─ tray icon ── Open in Browser · Open Rust App · Open C++ App · Allow LAN ·
                  Copy Read-only Link · Remote Access… · Launch at Login · Quit

clients:  browser · llmquota-egui · llmquota-imgui (C++) · llmquota CLI
```

The Rust workspace in [`rust/`](rust/) holds the crates: `core` (state,
cards, settings, the shared quota rules), `scrapers` (27 providers, catalogs,
the token tracker), `server` (the HTTP API, LAN mode with read-only and admin keys, optional HTTPS),
`daemon`, `cli`, `platform` (tray, autostart, launching), `egui` and
`parity`. The web UI is React and TypeScript in [`src/ui/`](src/ui/), built by
Vite into the committed [`dist-ui/`](dist-ui/). The C++ client lives in
[`cpp/`](cpp/). [`docs/architecture.md`](docs/architecture.md) has the details.

Other devices can use this computer's llmquota with a link that carries a key
(`http://192.168.0.99:8787/#key=…`): a read-only key to look, an admin key to
also change rates, alerts and cards. Open the link in a browser, or add it as
a server in the egui or C++ client, which can switch between several servers.
Provider keys never leave the server's `.env`. HTTPS is optional and off by
default. See [Remote access](docs/rust.md#lan-mode-and-remote-access).

Each window gets a **Waste Risk Score**: `(100 − used%) / hours until reset`; the
highest becomes `recommended_next`
([rules](docs/dashboard.md#waste-risk-score)).

## Documentation

| Document | Contents |
|---|---|
| [`docs/setup.md`](docs/setup.md) | Credentials and quirks for every provider, `.env` tuning |
| [`docs/agent.md`](docs/agent.md) | Agent CLI: text/JSON output, fields, freshness, environment |
| [`docs/dashboard.md`](docs/dashboard.md) | Status panels, card windows, usage tables, Waste Risk Score, card order |
| [`docs/cards.md`](docs/cards.md) | Card JSON spec, template library, editing cards in the UI |
| [`docs/scraper-plan.md`](docs/scraper-plan.md) | Historical endpoint research backlog (reference only — open specific sections on demand) |
| [`docs/usage.md`](docs/usage.md) | Where token usage and model catalogs come from, and their caveats |
| [`docs/api.md`](docs/api.md) | HTTP API and the `curl` text report |
| [`docs/operations.md`](docs/operations.md) | Commands, running at login, verification, native `bin/` build, release runbook |
| [`docs/architecture.md`](docs/architecture.md) | Data flow, module layout, state contract, adding scrapers |
| [`docs/rust.md`](docs/rust.md) | Install, tray, LAN mode and remote access (keys, links, several servers, HTTPS), data folder, building from source, switching over from the Node version |
| [`rust/egui/README.md`](rust/egui/README.md) | Native Rust/egui desktop client: build, run, scope |
| [`cpp/README.md`](cpp/README.md) | Native C++ (Dear ImGui) desktop client: build, run, layout |
| [`rust/parity/README.md`](rust/parity/README.md) | The parity suite: goldens that pin every endpoint, scrape and CLI answer |
| [`AGENTS.md`](AGENTS.md) | Agent hub: universal invariants and role-based doc graph (coding agents start here and read only their role's docs) |

## Reporting bugs

Open a bug report using the
[GitHub bug report form](https://github.com/DanDuncalf/llmquota/issues/new?template=bug_report.yml)
([`.github/ISSUE_TEMPLATE/bug_report.yml`](.github/ISSUE_TEMPLATE/bug_report.yml)).

To help reproduce and fix the issue quickly, include:

- **Affected component** (and the **provider / card ID** for scraper or card bugs)
- **Version** (dashboard footer, release archive, or branch + commit hash) and **OS / install method**
- **Steps to reproduce** (plus screenshots for Web UI, egui, or ImGui bugs)
- **Redacted diagnostics** from `<data>/llmquotad-<date>.log` (run `llmquotad --print-data-dir` to find `<data>`), `llmquota cards check`, or `llmquota <provider> --no-refresh`

> **Never post secrets:** Do not attach `.env`, API keys, browser cookies, OAuth tokens, `data/api-token`, LAN access links (`#key=...`), or raw `state.json` (which contains account emails and usage data).

## Version history

Every push to GitHub carries an annotated `v<version>` tag label matching
`package.json` — see the [release and push runbook](docs/operations.md#releasing-and-pushing).

| 0.14.10 | 2027-01-01 | Settings → **Card style** (Bars or **Dials**) in the web page, egui and C++: with Dials each percent window on the full cards is a gauge (% left on a ticked arc, the alert threshold marked in amber, reset time in the opening); spec in `docs/dashboard.md#dials`. |
| 0.14.9 | 2026-12-28 | Token pulse sparkline and hover graph plot background now follows the active light/dark theme (theme `surface` color instead of hardcoded black) across web, egui and C++ clients. Tray menu adds **Open Rust App (egui)** and **Open C++ App (ImGui)** items that launch `llmquota-egui` / `llmquota-imgui` next to `llmquotad` (disabled when the binary is absent). |
| 0.14.8 | 2026-12-28 | Fixed shutdown client-closing for clients attached to the server via a non-loopback URL (e.g. added by LAN IP or machine hostname): after the local shutdown-notice wakes a native client, it confirms with its own active server's `GET /api/health` (`shutting_down: true`) before closing, so every client attached to that server closes and clients on other servers never do. |
| 0.14.7 | 2026-12-28 | Clean shutdown now notifies attached clients before the server exits: the daemon writes `<data>/shutdown-notice` (serving port) and serves `shutting_down: true` from `/api/health` for a 2s grace window. Native egui and ImGui clients attached to that server close their own windows (~150 ms) before shutdown completes; browser tabs display a clean "LLMQuota Server stopped — You can close this window now." screen. Port-roll restarts leave clients open. |
| 0.14.6 | 2026-12-28 | C++ ImGui client parity fixes: window repaints live during border resize (`WM_PAINT`/GLFW refresh callback draws a frame instead of freezing until release); compact-row full-card rollover uses full geometric row hit boxes like Rust egui (`rect.Contains(mouse)`, not `IsItemHovered` blocked by tooltips/overlapping spark buttons) and never stacks row tooltips over an open hover card; sparkline graph popups now share one per-context state and one active pointer rollover so only one chart popup opens at a time and previous ones close immediately. |
| 0.14.5 | 2026-12-28 | Removed the extra `llmquota-app` WebView2 desktop viewer so only four executables ship (`llmquotad`, `llmquota` CLI, `llmquota-egui`, `llmquota-imgui`); tray now opens the dashboard in the browser and WebKitGTK/wry dependencies are gone. Strictly one rollover at a time in the compact list: a shared rollover coordinator (`src/ui/lib/rollover.ts`) closes whichever rollover is open when another opens, and native row `title` tooltips are suppressed while a hover card is up. |
| 0.14.4 | 2026-12-28 | Fixed desktop viewer (`llmquota-app`) missing icon and swallowed `target="_blank"` links: the webview window and executable now carry the LLMQuota favicon and open console links in the default browser; Windows URL opening now uses `ShellExecuteW` (Rust platform and C++ ImGui client) instead of `rundll32`, fixing console links that failed to open. |
| 0.14.3 | 2026-12-27 | Remote access keys and roles, connection links and optional HTTPS with fingerprint pinning (`rust/core/src/pin.rs`, `rust/server/src/tls.rs`), plus multi-server and remote-access settings dialogs across the web, egui and C++ clients; cleaned up stale TypeScript server references and leftover build/service artifacts so only web-page TypeScript remains. |
| 0.14.2 | 2026-12-26 | Rust port, still in progress on `AwayFromTS`: all 27 provider scrapers, model catalogs and the local transcript tracker (Claude Code, Codex, Kimi, Qwen, Antigravity) ported to `rust/scrapers`; `llmquota scrape --once` in the new `rust/cli` crate; the Rust server's per-card refresh now scrapes and merges under the state lock. Six recorded scrape scenarios and all 36 server scenarios match the TS server. |
| 0.14.1 | 2026-12-26 | Rust port, work in progress on the `AwayFromTS` branch (the TypeScript server stays the shipped one): design spec and milestone plans under `docs/superpowers/`; parity harness (`rust/parity`) that records the TS server as golden responses in two time zones and checks a target against them, plus a scraper harness with an upstream replay server and `curl`/`gh` shims; Rust read-only server, settings and card writes, guards and refresh limiter (`rust/core`, `rust/server`, `rust/daemon`) matching every recorded endpoint; scraper engine started in `rust/scrapers` (Node-compatible HTTP client, card reconcile, alerts, Claude scraper); CI workflow for the Rust parity checks on Windows, macOS and Linux with a 15 MB size gate. Test-only TS change: seeded RNG in the mock generator (`PARITY_SEED`). |
| 0.14.0 | 2026-12-26 | Native Rust/egui client parity and compact card-layout updates; native release builds staged into gitignored `bin/` via `npm run native:build` (`scripts/build-native.mjs`) with updated native CI workflow; Antigravity/Gemini pool merging, per-account catalog and model usage updates; project docs refreshed including explicit React web UI vs native egui UI ownership with purposefully redundant UI code; Graphify knowledge graph outputs committed. |
| 0.13.0 | 2026-12-23 | Prebuilt dashboard (`dist-ui/`) now served by the API at `http://127.0.0.1:8787`, enabling runtime-only installs (`npm install --omit=dev`); service launcher drops Vite and rotates logs daily. Local API hardening: CORS removed, DNS-rebinding `Host` and cross-origin `Origin` guards, per-install write token (`data/api-token`, `GET /api/session`), refresh rate limits, and http(s)-only card links. Derived quota alerts (used-% threshold with global/per-card overrides, plus provider-unavailable alerts) with silent first-arm, edge-fired service-log entries, optional system notifications from the open dashboard tab, and `alerts[]` in the API and CLI JSON. New scrapers for OpenRouter (single prepaid pool), Z.ai GLM Coding Plan (5h/weekly credits, defensive parsing) and GitHub Copilot (via `gh` CLI login); numbered multi-account API keys (`<BASE>_API_KEY_2`, `_LABEL_2`, …) for key-based providers. Replaced the MCP server with the portable `skills/llmquota/SKILL.md` agent skill and a CLI-first workflow (human-readable text by default, `--json` for scripts); agent smoke tests now exercise the CLI. Unified incremental `UsageTracker` for both header pulse and usage tables (append-only reads after baseline walk, one `SOURCES` list, legacy `.kimi-code` sessions); empty sparklines no longer render a black box. Cross-process state-file merge lock and atomic write retries. Branding aligned on LLMQuota (by Threadbull); `tsx` promoted to a runtime dependency, React moved to devDependencies, Vite 6 / plugin-react updated. Scraper-backed cards expand to **27 of 47**: adds **Cursor**, **Windsurf / Devin**, **Kiro**, **Ollama Cloud** (new card), **Grok** consumer billing on `xai`, **Gemini App** consumer pools (new `gemini-app` card), **Trae** (Intl USD and CN credits), **Perplexity** remaining query counts, **llama.cpp** local runtime status, **Novita** and **Hyperbolic** prepaid balances, **Vercel AI Gateway** Token Pass + credits, **OpenCode Go** plan windows on `opencode-zen`, and **Together / Fireworks / Hugging Face** spend-only info rows, with **20 remaining template cards explicitly documented and test-pinned as intentionally scraperless**. Shared `info_only` non-routing buckets (`INFO` chip, never `next_pick`), `capacity.reset_unknown` (no fake reset countdowns), `keyedAccounts` numbered-env multi-account DI, secret-safe `describeHttpFailure` status-only error reasons, and TTL-cached spend endpoints. Antigravity paid ≤6h resets now classify as `5h session` (Starter stays Weekly). New **Use it or lose it** card order (**⏳ Use it or lose it** in dashboard, `--sort expiring` in CLI): least window time left first among plan bars with ≥10% free headroom. |
| 0.12.0 | 2026-12-20 | Header token pulse with 15 min / 1 hour / 8 hours / 24 hours graph ranges (per card and global, from 24 h of retained pulse events) and per-card refresh rates + smart quiet; DeepInfra and Antigravity graphs; global refresh/view/smart-quiet **☰** menu in the dashboard header (Cards view panel removed), card menus with Refresh rate and Graph view pickers plus checked `(settings.json)` rows for hand-edited values; most-available and most-underutilized (pace-adjusted) sorts in the dashboard list box and CLI; 15s/30s removed from the refresh-rate picker; mock mode generates a token pulse; cleaner refresh icon; shared JSON/text summary derivation and trimmed backend duplication. |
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
