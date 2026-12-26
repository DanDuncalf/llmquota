> Source: the Claude Doc "llmquota Rust server rewrite plan" (rev with the Decisions section), exported to markdown on 2026-12-26. This file is the spec; the milestone implementation plans in `../plans/2026-12-26-rust-port-*.md` argue from it.

# llmquota Rust server rewrite plan

2026-12-26 · Dan Duncalf

## Summary

Replace the Node runtime on branch `AwayFromTS` (v0.14.0) with one Rust workspace that ships three small binaries: a per-user daemon (`llmquotad`, owns the HTTP server, scrapers and tray), a desktop viewer (`llmquota-app`, a wry webview) and a console CLI (`llmquota`). The daemon serves the existing React `dist-ui/` bundle embedded in the binary, so the web UI is unchanged and LAN browsers need no download.

“The server” here means both Node processes that `scripts/service.mjs` starts today: the Express API (`src/server/`, about 1,100 lines) and the scraper daemon (`src/scraper/`, about 10,000 lines across 27 provider scrapers, 5 local log readers, model catalogs and the pulse scheduler). The Express server cannot be ported alone, because `POST /api/cards/:id/refresh` runs a scraper in-process and the 5–15 MB, no-runtime goal rules out keeping Node for the scrapers.

**Endpoint identical** is defined as: for every request in the parity corpus, the Rust and TypeScript servers return the same status code, the same `Content-Type`, the same body (JSON compared byte for byte; text and HTML compared exactly, with one declared normalization for Node stack-frame paths) and the same values for a whitelist of headers (`Cache-Control`, `Retry-After`, `Allow`, `Location`). The same request also leaves the same files in the data directory. That includes Express’s own HTML 404 and 400 pages, which the Rust server copies. The only intended differences are new behavior: LAN mode, and provider calls going through `HTTPS_PROXY` when it is set. They are listed in an allow-list file that the parity suite reads, so every difference is a written decision.

Out of scope for this plan: changing the React UI, changing any quota math, and adding providers. The port is a translation with parity tests, followed by the new desktop features.

## What the TypeScript server does today

The Express app (`src/server/index.ts`) exposes 10 API routes plus static and SPA serving, all behind a Host-header guard. Every read re-reads `data/state.json` and validates it with Zod, which also strips unknown keys from the response.

### HTTP endpoints

| Method and path | Request | Response | Status codes | Side effects |
|---|---|---|---|---|
| `GET /api/session` | none | `{ token }` | 200 | Token minted into `data/api-token` on first boot (mode 0600) |
| `GET /api/quota-state` | `?provider=<id>` filters `state.buckets`, `provider_models`, `usage_pulse.providers`; `?format=text\|txt\|plain` or `Accept: text/plain` without `application/json` gives text; `?color=1\|true\|yes` adds ANSI | JSON `{ state, cards, card_errors, pulse_settings, alerts, summary{total_buckets, total_providers, providers, available, backup, critical, high, exhausted, unavailable, metered, metered_fallback, top_recommendation?} }`, or the text report | 200; 503 `{error:"state_unavailable", message}` when state is missing or invalid | Reads state, card registry, `data/settings.json` |
| `GET /api/summary` | `?color=` | `text/plain; charset=utf-8` grouped report | 200; 503 plain text | none |
| `GET /api/health` | none | `{ ok, state_present, state_generated_at, bucket_count, provider_count, model_count, card_count, card_errors, orphan_providers, cards_without_data, cards_hidden, card_dirs }` | 200 even with no state | none |
| `GET /api/settings` | none | Pulse settings view: `{ settings{refresh_seconds, view_seconds, smart_quiet, cards, card_views, alerts...}, schedule{<card>:{configured_seconds, effective_seconds, quiet}} }` | 200 | none |
| `PUT /api/settings` | Bearer token, loopback or absent `Origin`; JSON patch of `refresh_seconds` (10–300), `view_seconds` (900, 3600, 28800, 86400), `smart_quiet`, `cards`, `card_views`, `alerts{enabled, used_pct_threshold 1–100, notify_unavailable, toast, cards}` | `{ ok: true, ...settings view }` | 200; 400 `{ok:false, errors:["path: zod message"]}`; 401; 403 | Writes `data/settings.json` |
| `GET /api/cards` | none | `{ cards, errors, dirs, writable_dir }` | 200 | none |
| `PUT /api/cards/:id` | Bearer + Origin guard; card JSON (path id wins) | `{ ok, card, errors: [] }` | 201 created, 200 updated, 400 validation, 401, 403, 500 | Atomic write to the last `CARD_DIRS` entry (`data/cards/<id>.json`) |
| `DELETE /api/cards/:id` | Bearer + Origin guard | `{ ok, file, errors: [] }` | 200; 404 unknown; 409 shipped card; 401; 403; 500 | Deletes a user card file |
| `POST /api/cards/:id/refresh` | Bearer + Origin guard | `{ ok, buckets, cached, message?, errors: [] }` | 200; 404; 409 mock snapshot; 429 with `Retry-After` (10 s per card, 30 per 60 s overall); 503; 500 | Runs one scraper with `force: true`, merges its buckets into `state.json` under the `state.json.lock` mkdir mutex, resets smart-quiet in `data/settings.json` |
| `GET /assets/*` and other static files | none | Files from `dist-ui/` | 200, 304, 206 (Range), 301 for a directory without a slash | `Cache-Control: public, max-age=31536000, immutable` under `/assets/`, `no-cache` elsewhere; ETag and Last-Modified from express.static |
| `GET` any path not under `/api` | none | `dist-ui/index.html` (SPA fallback) | 200 | none |
| Any other method or `/api/*` path | none | Express’s default HTML “Cannot GET /api/x” page | 404 | none |
| Any request whose `Host` is not `127.0.0.1:PORT`, `localhost:PORT`, `[::1]:PORT` or `API_HOST:PORT` | any | `{ ok:false, errors:["forbidden host"] }` | 403 | Runs before every route and static file |

Express also adds behavior that clients may rely on without anyone having written it: weak `ETag` headers on every `res.json` and `res.send` (with 304 on `If-None-Match`), automatic `HEAD` for every `GET`, automatic `OPTIONS` replies with an `Allow` header, a 100 KB JSON body limit (413), and an HTML 400 page with a stack trace for malformed JSON (a plain “Bad Request” page when `NODE_ENV=production`). `x-powered-by` is off. The Rust server copies all of these, and the parity corpus pins each one.

### Behaviors outside the HTTP routes

- **Scraper daemon tick**, every `SCRAPE_INTERVAL` seconds (default 60, minimum 10): reloads the card registry, runs all 27 scrapers in `SCRAPERS` plus local usage, catalogs, DeepInfra monthly, DeepSeek platform and Antigravity catalogs in parallel, finalizes and sorts buckets, writes `state.json` atomically (tmp + rename with 5 retries for Windows EPERM), then runs alert edge detection into `data/alerts.json`.
- **Pulse scheduler**, every 1 s: polls the incremental transcript tracker and merges only `usage_pulse` into `state.json` under the merge lock, on each card’s own cadence with smart-quiet.
- **Local files read** from the user’s home directory: `~/.claude/projects/**/*.jsonl`, `~/.claude/.credentials.json` (read and rewritten on OAuth refresh), `~/.claude.json`, `~/.codex/sessions`, `~/.codex/auth.json`, `~/.codex/models_cache.json`, `~/.kimi/sessions`, `~/.kimi-code/...`, `~/.qwen/projects`, `~/.qwen/settings.json`, `~/.grok/auth.json` (read only), Antigravity logs and `~/.gemini-profiles/<slug>/.gemini/oauth_creds.json`.
- **Environment variables**: 64 distinct `process.env` keys (API keys, cookies, path overrides, `API_PORT`, `API_HOST`, `CARD_DIRS`, `SCRAPE_INTERVAL`, `SCRAPE_OUT`, `USE_REAL_SCRAPERS`), with `.env` loaded first and never overriding real variables (`QUOTA_ENV_FILE` relocates it).
- **Child processes**: `curl` for the claude.ai web endpoint and the Claude OAuth refresh (Cloudflare blocks Node’s TLS fingerprint; secrets go over stdin, never argv), `gh api /copilot_internal/user` for Copilot, and the browser opener in `gemini-login`.
- **Runtime state in `data/`**: `state.json`, `state.json.lock`, `settings.json`, `alerts.json`, `api-token`, `cards/`, `claude-usage-cache.json`, `claude-refresh.lock`, `kimi-refresh.lock`, `kimi-web-refresh.lock`, `agent-state.json`, `service.log` (daily rotation), `native-egui-ui.json`.
- **No SSE or websockets.** The UI polls `GET /api/quota-state?provider=<id>` per card on the cadence in `pulse_settings.schedule`, and fetches the write token once from `/api/session`.
- **Other entry points** that also run on Node today: the agent CLI (`src/agent/cli.ts`, which reads the API, then `state.json`, then spawns a one-shot scrape), `cards:check`, `reset-state`, `gemini-login`, and the mock generator (`--mock`).
- **Existing auto-start**: a hidden Windows logon task “LLM Quota Dashboard” (`start-service.vbs` → `service.mjs`), a macOS LaunchAgent plist and a systemd user unit, all running Node from the repo checkout.

### Existing tests

`test/unit.test.ts` holds 280 `node:test` cases in 11,320 lines. They cover the pure libraries (`src/lib/*`), card spec and renewal, alerts, summary, text rendering, the usage tracker and pulse, and fixture-driven parsers for 20 providers. `test/agent-smoke.mjs` runs the CLI against the live snapshot. There are no HTTP-level tests today.

## Rust architecture

One Cargo workspace under `rust/` (beside `native/egui/`), with a shared library crate and three thin binaries. The daemon is the only process that scrapes or writes `state.json`, so the two-process merge lock becomes an in-process mutex and the scraper and API share one copy of state in memory.

(Diagram: four clients, one daemon. See the Claude Doc.)

The browsers, the desktop viewer and the CLI all talk to the same HTTP server; only the daemon scrapes providers and writes the data directory.

### Crates in the workspace

| Crate | Kind | What it holds |
|---|---|---|
| `llmquota-core` | library | State and card types, Zod-equivalent validation, `src/lib/*` rules (status, windows, availability, utilization, alerts, summary, pulse, recommend, renewal), text renderer, JS-compatible JSON writer, data-dir and `.env` loading |
| `llmquota-scrapers` | library | `RawBucket` model, `enrichBucket` and gating, the 27 provider scrapers, local usage tracker, catalogs, OAuth refresh with file locks, mock generator |
| `llmquota-server` | library | axum router, Host and Origin guards, write token, rate limiter, Express-compatible error pages, embedded `dist-ui/`, scheduler (60 s tick and 1 s pulse) |
| `llmquotad` | binary, Windows GUI subsystem | Daemon entry: single-instance lock, server, scheduler, tray, auto-start toggle, log file |
| `llmquota-app` | binary, Windows GUI subsystem | Desktop viewer: find or start the daemon, wait for health, open a wry window |
| `llmquota` | binary, console | Agent CLI (`query`), `scrape --once --out`, `cards check`, `reset-state`, `gemini-login`, `autostart on\|off`, `stop`, `migrate` |
| `native/egui` (existing) | binary | Kept as a third client. Its launcher switches from `node scripts/service.mjs` to the same daemon start logic as `llmquota-app`, and its preferences file moves to the data directory |

The CLI is a separate console binary because a Windows GUI-subsystem daemon cannot print to the terminal cleanly, and a console daemon would flash a window when it starts at login.

### Crate choices

| Need | Choice | Why |
|---|---|---|
| Async runtime | `tokio` (rt-multi-thread, time, fs, process, signal) | The tick runs about 30 network jobs at once, like today’s `Promise.all`; one runtime serves HTTP, scrapers and timers |
| HTTP server | `axum` + `hyper` | Small, tower middleware maps cleanly onto `hostGuard`, `originGuard` and `requireWriteToken`; full control of headers for Express parity |
| HTTP client | `reqwest` with `rustls`, no default features | No OpenSSL dependency, async, per-request timeouts and `redirect: manual` like the scrapers use. Honors `HTTPS_PROXY`, `HTTP_PROXY` and `NO_PROXY`, with loopback always direct so llama.cpp and the local Ollama daemon never go through a proxy |
| TLS roots | `rustls-platform-verifier` | Uses the OS trust store, so corporate CAs and proxies with their own CA work |
| JSON | `serde`, `serde_json` with `preserve_order`, plus a custom `Formatter` that writes numbers with `ryu-js` | serde_json prints `100.0` where JavaScript prints `100`; `ryu-js` follows ECMAScript Number-to-String, and `preserve_order` keeps key order equal to the TypeScript object literals |
| Validation | Hand-written `zodcompat` module in `llmquota-core` | The 400 responses echo Zod’s exact messages (“Number must be greater than or equal to 10”); no Rust validation crate produces those strings, and the schemas are small (state 150 lines, card spec 215) |
| Express error pages | Hand-copied templates of Express 4’s `finalhandler` 404 and 400 pages, plus a JSON reader that reports V8-style `JSON.parse` messages | Both pages are copied exactly; the 400 page embeds V8’s message, so the reader must name the same token and position |
| Time | `jiff` | Honors the `TZ` variable on Windows, macOS and Linux, which the parity tests need for the local-date code in `text-render.ts` and `renewal.ts` |
| Static assets | `rust-embed` (compressed, debug builds read from disk) | `dist-ui/` (about 1 MB with the source map) ships inside the daemon; the UI build stays committed as today |
| Tray and menu | `tray-icon` + `muda` on Windows and macOS; `ksni` on Linux | `ksni` speaks the StatusNotifierItem D-Bus protocol in pure Rust, avoiding the GTK and libappindicator runtime dependency that `tray-icon` needs on Linux |
| Event loop | `tao` | Needed on the main thread for the tray on macOS and Windows; the same crate wry uses, so the viewer shares it |
| Webview | `wry` + `tao` (not full Tauri) | The viewer only shows one URL; Tauri adds an IPC layer, bundler and config the viewer does not need, and costs several MB |
| Auto-start | Task Scheduler COM API through the `windows` crate; plist written by hand; XDG `.desktop` file | The logon task keeps the restart-on-crash policy today’s service relies on; writing it through COM avoids a PowerShell or `schtasks.exe` console window and lets the tray read the task’s state |
| Single instance, stop and file locks | `fs4` lock on `data/llmquotad.lock` plus the port check; a named event (Windows) or signal (macOS, Linux) for `llmquota stop` | Replaces `service.mjs`’s port probe, `stop-service.cmd` and the mkdir mutex; still honors the existing `claude-refresh.lock` and `kimi-refresh.lock` files so a running Node copy cannot race OAuth refreshes during migration |
| Paths | `directories` | Per-user data dir on each OS |
| Logging | `tracing` + `tracing-appender` (daily rotation) | Replaces the `service.mjs` log prefixing and rotation |
| LAN address | `local-ip-address` | For the Copy Network URL item |
| Version | `build.rs` reads `version` from `package.json` | `package.json` stays the single version source, so AGENTS.md invariant 9 is unchanged |

### Size budget

Release profile: `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `strip = true`. Panics stay as unwind so one scraper panic is caught per task and becomes an UNAVAILABLE bucket, as AGENTS.md invariant 1 requires. Expected sizes: `llmquotad` 6–9 MB with the embedded UI, `llmquota-app` 1.5–4 MB, `llmquota` 4–6 MB. CI fails the build if `llmquotad` passes 15 MB.

### Data directory

Default per-user locations: `%LOCALAPPDATA%\llmquota` on Windows, `~/Library/Application Support/llmquota` on macOS, `$XDG_DATA_HOME/llmquota` on Linux. A portable mode keeps today’s layout: if a `data/` folder sits next to the executable, or `--data-dir` or `LLMQUOTA_DATA` is set, that wins. Shipped cards (`config/cards/*.json`) are embedded in the binary and still overridden by user cards in `<data>/cards/`; `CARD_DIRS` keeps working. `.env` is read from `<data>/.env` unless `QUOTA_ENV_FILE` points elsewhere. `llmquota migrate --from <repo>` copies an existing `data/` and `.env` once.

## How each requirement is met

Every requirement is met on Windows and macOS with no extra runtime. Linux needs WebKitGTK for the desktop viewer only; the daemon, tray and web viewer stay dependency-free there.

| Requirement | Windows | macOS | Linux |
|---|---|---|---|
| Small binary, no runtime | Static MSVC CRT (`+crt-static`), rustls, embedded UI | Universal binary (arm64 + x86_64) built by CI | musl build for the daemon and CLI; the viewer links WebKitGTK |
| Per-user agent, not a service | Logon scheduled task (interactive token, limited run level) starts it inside the user’s session, with `USERPROFILE`, mapped drives and user env | LaunchAgent in `gui/<uid>` with `LimitLoadToSessionType = Aqua`, so it has the menu bar and the user’s home | XDG autostart starts it inside the desktop session; optional `systemd --user` unit for headless use |
| Launch at Login | Tray toggle registers or deletes the logon task “LLM Quota Dashboard” (today’s name, so an existing install is updated in place): action `llmquotad.exe --background`, 30 s logon delay, restart 3 times at 1-minute intervals, no time limit, a second instance ignored | Tray toggle writes `~/Library/LaunchAgents/com.llmquota.daemon.plist` (`RunAtLoad`, `KeepAlive.SuccessfulExit = false`, `PATH` with Homebrew dirs) and runs `launchctl bootstrap` or `bootout` | Tray toggle writes or deletes `~/.config/autostart/llmquota.desktop` |
| Web viewer | `http://127.0.0.1:8787/` served from the embedded `dist-ui/` | same | same |
| Desktop viewer | `llmquota-app.exe` uses WebView2, which ships with Windows 11 and current Windows 10; if it is missing, the viewer opens the default browser instead | WKWebView, part of the OS | Full desktop viewer on WebKitGTK 4.1 from the distro (the one Linux runtime dependency, viewer only); falls back to the browser when absent |
| Start the daemon without a console flash | Runs the logon task on demand when it is registered, so its restart policy applies; otherwise a detached spawn with `DETACHED_PROCESS \| CREATE_NEW_PROCESS_GROUP \| CREATE_NO_WINDOW` (`llmquotad` is a GUI-subsystem binary) | `launchctl kickstart` when the agent is installed, otherwise `posix_spawn` with `setsid` | `systemctl --user start` when the unit is installed, otherwise `setsid` + double fork |
| Tray | `tray-icon` notification-area icon | Menu bar extra; activation policy Accessory so there is no Dock icon | Full menu through `ksni` StatusNotifierItem; works on KDE, Xfce and Cinnamon; GNOME needs the AppIndicator extension (documented) |
| Release package | Zip of the executables, unsigned, with SmartScreen “Run anyway” steps | Zip, unsigned, with steps to clear quarantine so launchd can start the binary | tar.gz, unsigned |

### The daemon (`llmquotad`)

- Takes `<data>/llmquotad.lock`. If another daemon holds it, or port 8787 already answers `/api/health` with the llmquota shape, it exits 0, matching `service.mjs` and the existing `KeepAlive.SuccessfulExit` rule.
- Loads `.env` without overriding real variables, as `src/env.ts` does.
- Starts the axum server on `API_HOST:API_PORT` (default `127.0.0.1:8787`), the 60 s tick and the 1 s pulse scheduler on tokio, and the tray on the main thread. The HTTP client honors proxy variables for provider calls.
- Every child process (`curl`, `gh`) is spawned with `CREATE_NO_WINDOW` on Windows. A GUI-subsystem parent has no console, so without that flag each tick would flash two console windows.
- On Quit from the tray, or `llmquota stop` (replacing `stop-service.cmd`): stop accepting requests, finish or cancel the in-flight tick, flush the log, remove the lock, and exit 0 so neither the logon task nor launchd restarts it.

Launch-time environment is the main OS difference. A logon task inherits the user’s registry environment, so variables set with `setx` work. macOS LaunchAgents get only what launchd gives them, with no shell-profile variables. The daemon uses `.env` and launchd only: secrets go in `<data>/.env`, and the plist the tray writes sets `PATH` to include `/opt/homebrew/bin` and `/usr/local/bin`, as today’s plist does, so Homebrew `gh` is found. Keys exported in `~/.zshrc` are not read, and the setup docs say so plainly.

### The tray menu

| Item | Action |
|---|---|
| Open in Browser | Opens `http://127.0.0.1:<port>/` with the OS opener |
| Open Desktop App | Starts `llmquota-app` from the daemon’s own folder; focuses it if already running |
| Allow LAN Connections (check) | Saves `lan.enabled` in `<data>/settings.json`, rebinds the listener to `0.0.0.0` (and `::`) without a restart, and adds the machine’s LAN addresses and hostname to the Host allow-list |
| Copy Network URL | Copies `http://<primary LAN IPv4>:<port>/`; disabled while LAN is off |
| Launch at Login (check) | Writes or removes the OS auto-start entry; the check mark reads the entry itself, so it is always true to the OS |
| Quit | Graceful shutdown as above |

### LAN mode and the security model

Today’s model assumes loopback only: `/api/session` hands the write token to any page that can reach it, and `originGuard` rejects any non-loopback `Origin`. Turning on LAN with no other change would give the token to every device on the network. LAN access is read-only:

- `GET` routes and static files answer LAN peers whose `Host` is in the extended allow-list.
- `/api/session` returns 403 to non-loopback peers. The UI already handles a failed session bootstrap: reads keep working and only writes fail, which shows as “read-only” in the menus.
- Mutations from non-loopback peers return 403 before the token check.
- The listener rebinds back to loopback when LAN is turned off, and LAN starts off on every fresh install.
- On Windows the first non-loopback bind raises the Defender Firewall prompt, which needs admin to allow on private networks. The tray shows a one-time note explaining it.

LAN stays read-only for good: there is no pairing code or second token. Changing settings or refreshing a card is done on the machine that runs the daemon.

### The desktop viewer (`llmquota-app`)

- `GET http://127.0.0.1:<port>/api/health` with a 500 ms timeout. A 200 with the llmquota JSON shape means the daemon is up. A response without that shape means another program holds the port; the viewer shows an error rather than a stranger’s page.
- If nothing answers: start the daemon the way the OS entry would (run the logon task, `launchctl kickstart`, or `systemctl --user start`) when that entry exists, otherwise spawn `llmquotad --background` detached as in the table. Then poll `/api/health` with backoff (100 ms doubling to 1 s) for up to 20 s.
- Open a `tao` window with a `wry` webview on `http://127.0.0.1:<port>/`. Same origin, so the UI gets the write token as it does in a browser. Window size and position persist in `<data>/viewer.json`.
- Closing the window exits the viewer only; the daemon keeps running.
- A second launch focuses the existing window (named mutex on Windows, lock file elsewhere).

The egui client uses the same steps 1 and 2 in place of its current `node scripts/service.mjs` launch.

The requirement says the viewer waits for `/health`. The plan uses the existing `/api/health` instead, because `GET /health` today falls into the SPA fallback and returns `index.html` with 200; adding a `/health` route would change that response and break parity.

## Parity test strategy

One black-box suite runs the same requests against both servers. The TypeScript server is the oracle: its responses are recorded as golden files while Node still exists, so the Rust server keeps being checked against them after Node is removed. Five layers, from HTTP down to single functions.

### 1. HTTP parity suite (`rust/parity/`)

A Rust test crate starts a server as a child process on a free port with a fresh copy of a fixture data directory, sends a request corpus, and compares. It runs in two modes:

- **Differential** (needs Node): starts the TypeScript server and the Rust server side by side on identical fixture copies, sends each request to both, and compares responses and the files left behind. `PARITY_RECORD=1` writes the TypeScript results to `rust/parity/golden/`.
- **Golden** (no Node): starts only the Rust server and compares against the committed golden files. This is the mode CI runs on all three OSes and the one that survives the removal of Node.

Comparison rules: status, `Content-Type` and body must match exactly; JSON bodies are compared byte for byte, which catches number formatting and key order; a header whitelist (`Cache-Control`, `Retry-After`, `Allow`, `Location`, `ETag`, `Content-Range`, and the `Content-Security-Policy` and `X-Content-Type-Options` headers Express puts on its error pages) must match; `Date`, `Connection` and `Keep-Alive` are dropped. After each mutating request the data directory is diffed file by file. Express’s weak ETag is `W/"<length hex>-<sha1 base64 prefix>"` from the `etag` package, which is simple to reproduce, so ETag stays in the whitelist.

Express’s malformed-JSON page is copied exactly, with one declared normalization. Its first line is V8’s `JSON.parse` message (for example `SyntaxError: Unexpected token } in JSON at position 1`), which the Rust server reproduces from its own JSON reader. The lines after it are Node stack frames with absolute paths into the checkout’s `node_modules`; the Rust server prints the same frames from a fixed template, and the suite compares them with the path prefix masked. Goldens are recorded with `NODE_ENV` unset and with `NODE_ENV=production`, whose page has no stack. V8’s message wording changed between Node versions, so the goldens use the Node version the service runs today, pinned in `rust/parity/NODE_VERSION`.

### 2. Determinism seams

Both servers must produce the same bytes for the same input, so time, randomness and environment are pinned:

- **Clock**: the TypeScript server runs with `node --import parity/seams/fake-clock.mjs`, a preload that freezes `Date` at `PARITY_NOW` and lets the suite advance it (needed for the refresh rate-limit and countdown text). The Rust server reads the same variable through a `Clock` trait, compiled in only with the `parity` Cargo feature, so shipped binaries carry no test hook.
- **Time zone and locale**: `TZ=America/Los_Angeles` and a second run with `TZ=UTC`, plus `LANG=en_US.UTF-8`; `jiff` honors `TZ` on every OS. The one locale-dependent call (`toLocaleString(undefined, …)` in `claude.ts`) is pinned to en-US formatting on both sides.
- **Write token**: a fixed `api-token` file in every fixture.
- **Mock generator**: a seeded RNG on both sides from `PARITY_SEED`. On the TypeScript side this is the one test-only source change: `Math.random` calls in `mock-generator.ts` go through a small seeded helper when `PARITY_SEED` is set, and behave as today otherwise.
- **Proxy**: parity runs with no proxy variables set, so both sides go direct. A separate Rust-only test points `HTTPS_PROXY` at a recording proxy and checks that provider calls use it while loopback calls (llama.cpp, the local Ollama daemon) do not. Proxy use is the one scraper difference on the allow-list.

Apart from the seeded mock RNG, the preloads mean no TypeScript source file has to change for the HTTP and scraper layers.

### 3. Fixture data directories

Each scenario is a committed folder under `rust/parity/fixtures/`:

| Scenario | Holds |
|---|---|
| `empty` | No `state.json`; shipped cards only |
| `invalid-state` | `state.json` that fails the schema; one with extra unknown keys (to prove they are stripped) |
| `mock` | A mock-source snapshot (refresh must answer 409) |
| `full` | A real-source snapshot with every row kind: plan windows, `info_only`, `reset_unknown`, metered, currency, banked resets, multi-account Gemini, pulse series, provider models |
| `cards` | User overrides of shipped cards, hidden cards, a user-only card, and two broken card files for `card_errors` |
| `settings` | Per-card refresh and view overrides, smart-quiet resets, alert thresholds, an `alerts.json` with armed edges |

### 4. Request corpus

About 400 requests, generated from a table rather than written by hand:

- Every route with every query and header variant: `provider` present, empty, unknown and repeated (`?provider=a&provider=b`); `format` and `color` values; `Accept` combinations.
- Host guard: each allowed host, foreign hosts, a missing Host, wrong port, uppercase.
- Write guards: missing, wrong and correct tokens; absent, loopback, foreign and malformed `Origin`.
- Validation: one invalid body per Zod rule in the settings patch and card spec, so every error string is pinned; malformed JSON; a 101 KB body; a non-JSON `Content-Type`.
- Card ids with encoded characters, including `..` traversal and `%2F`.
- Refresh sequences on the fake clock: 11 refreshes of one card, 31 across cards, then the clock advanced past each window.
- Express defaults: `HEAD` and `OPTIONS` on every route, unknown methods and `/api/*` paths, `If-None-Match` revalidation, `Range` on a static asset, `/assets` without a slash, SPA paths such as `/cards` and `/apifoo`.

### 5. Mocked provider APIs and scraper parity

Scrapers are compared by running a one-shot tick on both sides (`tsx src/scraper/index.ts --once --out=…` and `llmquota scrape --once --out …`) against the same recorded upstream answers and the same fake home directory, then comparing the two `state.json` files.

- **Upstream replay server**: a small local HTTP server that answers from cassette files (method, URL, request headers, response status, headers and body). The TypeScript side reaches it through a second preload that wraps `globalThis.fetch` and rewrites provider hosts to the replay server; the Rust side uses the same host map from `PARITY_UPSTREAM` under the `parity` feature.
- **Child-process shims**: fake `curl` and `gh` executables first on `PATH`, answering from the same cassettes and logging argv and stdin, so the suite can also assert that no secret ever appears in argv.
- **Cassettes per provider**: success variants, 401, 403, 429 with `Retry-After`, 5xx, a Cloudflare challenge page, malformed JSON and a timeout. Starting material is the fixture payloads already embedded in `unit.test.ts` for 20 providers; the rest are written from the endpoint notes in each scraper header. Cassettes are scrubbed and never contain real keys.
- **Fake home**: `HOME` and `USERPROFILE` point at a fixture tree with Claude, Codex, Kimi, Qwen and Antigravity transcripts and credential files, so the usage tracker, pulse and OAuth refresh paths run.
- **Outbound request log**: the replay server records every request each side sent. The suite compares the two logs (secrets masked), which proves the Rust scrapers call the same endpoints with the same headers. That matters for the rules the scrapers encode on purpose, such as never calling Trae’s `ExchangeToken`, never refreshing Grok tokens and never forwarding a Bearer token on a redirect.
- **File effects**: rewritten credential files (Claude OAuth refresh), lock files and `claude-usage-cache.json` are diffed like the HTTP side effects.

### 6. Porting the existing unit tests

The 280 tests split three ways:

- **Shared vectors** for the pure functions (`src/lib/*`, renewal, status, summary, text renderer, alerts, provider parsers). A TypeScript script runs each exported function over the inputs the current tests use plus generated inputs (fast-check) and writes `rust/vectors/<module>.jsonl`. Rust tests load the same files. This covers most of the suite, and when a rule changes on purpose the vectors are regenerated once for both sides.
- **Hand-ported tests** for behavior that is not a pure function: the incremental `UsageTracker` (appended bytes, truncated files, Claude message dedupe), atomic writes, lock breaking, scheduler cadence and the rate limiter. Each keeps its TypeScript test name, and `rust/tests/PORTED.md` maps every original test to its Rust counterpart; CI fails if a TypeScript test has no entry.
- **UI-only tests** (`src/ui/lib/meta.ts`, `specs.ts`) stay in TypeScript, because the React UI does not change. `npm test` keeps running for them.

### 7. CLI and soak checks

- The agent CLI runs `test/agent-smoke.mjs`’s queries against the `full` fixture on both implementations and compares `--json` and text output.
- **Shadow run** before the switch: on Dan’s machine the Rust daemon runs for 48 hours with real credentials on port 8788 and its own data directory, scrapers enabled, while the Node service stays live. A comparison job diffs the two `state.json` files bucket by bucket each tick, ignoring timing fields. Provider APIs that rate-limit (Ollama Cloud’s 10 per minute, Claude’s 429 backoff) are scraped by one side only during the shadow run, or at half rate each, so the shadow run cannot lock Dan out.

## Milestones

The harness comes first, so every later milestone is finished when its slice of the parity suite is green. The Node service stays the live service until milestone 9.

### M0. Parity harness and golden recording

Build `rust/parity/`, the seam preloads, the fixtures, the request corpus, the seeded mock RNG, the replay server, the `curl` and `gh` shims and the vector dumper, all against the TypeScript server alone.

- Differential mode run TypeScript against TypeScript passes 20 times in a row with no flaky result
- Golden files for the whole corpus are committed for `TZ=America/Los_Angeles` and `TZ=UTC`
- Vector files exist for every pure module the unit suite covers

### M1. Read-only server

`llmquota-core` types and schema, the JS-compatible JSON writer, summary, alerts, settings view, text renderer, the card registry (embedded shipped cards plus user dirs), and the axum router for every `GET`, static files, SPA fallback, Host guard and Express defaults (`HEAD`, `OPTIONS`, ETag, 404 pages).

- Golden parity passes for every `GET`, `HEAD` and `OPTIONS` request on every fixture, on Windows, macOS and Linux
- Express’s 404 page matches the goldens exactly
- The React UI, served by the Rust binary from the `full` fixture, shows the same dashboard as the Node server (screenshot check)

### M2. Writes

Write token, Origin guard, Zod-compatible validation, `PUT /api/settings`, card `PUT` and `DELETE`, atomic writes, the refresh rate limiter, and `POST /api/cards/:id/refresh` wired to a stub scraper.

- Golden parity and data-directory diffs pass for every mutation, including every validation error string
- Express’s malformed-JSON page matches the goldens for both `NODE_ENV` settings, with only the stack-frame path prefix masked
- Rate-limit sequences match on the fake clock

### M3. Scraper engine

Tick loop, `enrichBucket` and gating, `finalizeBuckets` and routing sort, the incremental `UsageTracker` with all 5 sources, pulse scheduler with smart-quiet, alert edges into `alerts.json`, catalogs, and the seeded mock generator.

- All shared vectors pass for the engine modules
- Every non-provider test in `PORTED.md` has a passing Rust counterpart
- A one-shot tick on the fake home and an all-UNAVAILABLE cassette set gives the same `state.json` as TypeScript

### M4. Providers, in four batches

- API-key JSON scrapers with no state: DeepInfra, DeepSeek, Qwen, OpenRouter, MiniMax, Z.ai, Novita, Hyperbolic, Vercel AI, OpenCode Zen, Together, Fireworks, Hugging Face, Kiro.
- Local or token scrapers: Ollama Cloud (local daemon fallback, 60 s cache, 429 backoff), llama.cpp (Prometheus text), Cursor, Windsurf, Kimi (web refresh lock).
- Home-directory OAuth scrapers: ChatGPT (`~/.codex/auth.json`, no refresh), Grok (read-only `auth.json`), Gemini and Antigravity (profiles, refresh, model catalogs).
- Cookie and child-process scrapers: Claude (`curl`, OAuth refresh with file lock, usage cache), Copilot (`gh`), Gemini App, Perplexity (Cloudflare detection), Trae.

- Each provider passes cassette parity, outbound-request-log parity and file-effect parity before the next batch starts
- `POST /api/cards/:id/refresh` parity passes with real scrapers for every provider
- Provider tests in `PORTED.md` are all mapped

### M5. CLI

`llmquota query` (agent CLI with the API, then `state.json`, then one-shot scrape order), `scrape --once --out`, `cards check`, `reset-state`, `gemini-login` (loopback OAuth and browser open) and `migrate`.

- Agent smoke queries give identical `--json` and text output on the `full` fixture
- `skills/llmquota/SKILL.md` commands work unchanged with the Rust CLI on `PATH`

### M6. Daemon, tray and auto-start

Single-instance lock, data-dir resolution and portable mode, `.env`, log rotation, graceful Quit, the tray on all three OSes, Launch at Login on all three, `CREATE_NO_WINDOW` for children, and macOS `PATH` handling.

- On Windows 10 and 11, macOS 14 or later, and Ubuntu 24.04: log out and back in, and the daemon starts, shows the tray, and a scrape reads a file in the user’s home, a user environment variable and, on Windows, a mapped drive path set in `CLAUDE_CREDENTIALS_PATH`
- Windows: the tray toggle registers and removes the “LLM Quota Dashboard” logon task with its restart policy; killing `llmquotad` brings it back within about a minute, while Quit and `llmquota stop` leave it stopped
- No console window appears at login or on any tick (checked over 30 minutes)
- The Launch at Login check mark always matches the OS entry, including after the user removes it by hand
- With `HTTPS_PROXY` set, provider calls go through the proxy and loopback calls do not
- `llmquotad` is 15 MB or smaller on every OS

### M7. Desktop viewer

`llmquota-app` with health probe, OS-entry start or detached spawn, wry window, window-state persistence, single instance and browser fallback, on Windows, macOS and Linux. The egui client gets the same start logic in place of `node scripts/service.mjs` and keeps every feature it has today.

- With no daemon running, launching the viewer starts the daemon and opens the dashboard; closing the window leaves the daemon and tray running
- A port held by another program gives a clear error, not that program’s page
- Without WebView2 (Windows) or WebKitGTK (Linux), the dashboard opens in the default browser
- On Ubuntu 24.04 with GNOME (AppIndicator extension) and with KDE, the tray menu and the desktop viewer behave as on Windows and macOS
- `llmquota-egui` starts `llmquotad` when the port is free and no longer needs Node; its unit tests still pass

### M8. LAN mode

Runtime rebind, extended Host allow-list, read-only rules for non-loopback peers, Copy Network URL, firewall note.

- From a second machine, the dashboard loads and refreshes read-only; `/api/session` and every mutation answer 403
- Tests assert that no code path hands the write token to a non-loopback peer
- Turning LAN off closes the network listener at once; loopback stays up throughout
- Loopback parity goldens still pass with LAN on

### M9. Shadow run and switch-over

- 48-hour shadow run with no unexplained bucket differences
- Switch-over updates the existing “LLM Quota Dashboard” task in place to run `llmquotad.exe --background`, and removes the old LaunchAgent and systemd unit, so two daemons never compete for port 8787
- Docs updated: AGENTS.md as in the table below, `docs/api.md`, `docs/operations.md`, `docs/architecture.md`, `native/egui/README.md`, README install section
- CI builds unsigned binaries for the three OSes and attaches them to the release tag; the README explains SmartScreen’s “Run anyway” and how to clear macOS quarantine
- Node is needed only to build the UI (`npm run ui:build`), not to run anything

AGENTS.md changes at switch-over:

| Section | Today | New wording, in short |
|---|---|---|
| System snapshot | Node scraper daemon plus Express API on `127.0.0.1:8787`, two UIs | One per-user Rust daemon (`llmquotad`) scrapes, writes `<data>/state.json` and serves the API and embedded `dist-ui/` on `127.0.0.1:8787`, read-only to the LAN when enabled. Clients: web UI, `llmquota-app`, the egui client and the `llmquota` CLI |
| 2. State contract | `data/state.json` belongs to the daemon | Same rule; the path becomes `<data>/state.json` in the per-user data dir or portable `data/` |
| 3. Secrets and state | Plain files under `data/`, never the registry or OS stores | Same rule for the data dir; the logon task and LaunchAgent are auto-start entries, not state |
| 6. UI build committed | Rebuild and commit `dist-ui/` with any UI change | Same, plus: `dist-ui/` is embedded into `llmquotad` at build time, so rebuild the UI before `cargo build` |
| 7. Release executables | `npm run native:build` stages `llmquota-egui` in `bin/` | It builds the Rust workspace and stages `llmquotad`, `llmquota-app`, `llmquota` and `llmquota-egui` in `bin/`; releases are unsigned with install instructions |
| 9. Versioning | `package.json` is the single version source | Unchanged; `build.rs` reads it |
| 10. Local deployed service | Logon task runs wscript, `start-service.vbs`, then `node scripts/service.mjs`; stop with `stop-service.cmd` | Logon task “LLM Quota Dashboard” runs `llmquotad.exe --background` directly; stop with the tray’s Quit or `llmquota stop`, which exit 0 so the restart policy leaves it stopped |

### M10. Retire the TypeScript runtime (after one release)

Remove `src/server/`, `src/scraper/`, `src/agent/` and their scripts once Dan is satisfied, keeping the golden files and vectors as the permanent spec.

## Risks

The largest risk is the scraper layer, not the HTTP server: about 10,000 lines of provider rules that each encode a hard-won upstream quirk.

| Risk | Effect | Mitigation |
|---|---|---|
| Scraper rules lost in translation | Wrong quota numbers, or calls that harm accounts (spending a Trae refresh token, refreshing a single-use Grok token) | Outbound-request-log parity per provider; port in four batches; each scraper’s header comment becomes the Rust module’s doc comment |
| Providers change while the port runs | TypeScript gets fixes the Rust side misses | During the port, every TypeScript scraper change lands with a cassette update, so the golden files catch the gap |
| Cloudflare blocks Rust’s TLS fingerprint | claude.ai and Perplexity return challenges | Keep the `curl` shell-out for claude.ai exactly as today; treat a native client there as a later experiment |
| JSON bytes differ (float formatting, key order, `undefined` fields) | Parity failures, UI quirks | `ryu-js` formatter, `preserve_order`, `skip_serializing_if` on every optional field, byte-level goldens |
| Copying Zod messages and Express pages exactly | 400 and 404 bodies differ; V8 changed its `JSON.parse` wording between Node versions | One golden per validation rule; page templates copied from Express 4; V8-style messages pinned to the recorded Node version; stack-frame paths masked as the single normalization |
| Proxy honored where Node went direct | Scrapes behave differently behind a proxy than today, and a misconfigured proxy could break every card | Loopback always direct; Rust-only proxy test; listed on the allow-list; the UNAVAILABLE reason names a proxy failure without echoing its address |
| macOS keys in `~/.zshrc` are not seen | A key that works in the terminal shows UNAVAILABLE in the dashboard | Setup docs and the UNAVAILABLE reason point to `<data>/.env`; the plist sets `PATH` for Homebrew `gh` |
| A logon task can start before mapped drives are restored | A credential path on a mapped drive is missing on the first tick | 30 s logon delay on the task; the next tick retries; M6 checks a mapped-drive path |
| Unsigned binaries | SmartScreen warns on Windows; macOS quarantine stops launchd from starting the binary | README steps for both; signing can be added later without changing the design |
| Full Linux tray and viewer | More test surface; GNOME hides tray icons; WebKitGTK versions differ by distro | Test GNOME and KDE in M7; document the AppIndicator extension; browser fallback when WebKitGTK is missing |
| WebView2 missing on Windows | Desktop viewer cannot open | Detect at start and open the default browser instead |
| Node and Rust daemons running together during migration | Both scrape and race on `state.json` and OAuth refresh tokens | Rust honors the existing lock files; switch-over updates the task in place; shadow run uses its own data dir and port |
| Size budget creep | Daemon passes 15 MB | Measure in M1 with the full dependency set; CI size gate |

## Decisions

Dan answered all 12 questions on Dec 26, 2026, and the sections above follow these answers. No open questions remain.

| Question | Decision | Effect on the plan |
|---|---|---|
| Scope of “server” | The scraper daemon and the CLI move to Rust too | `llmquota` console binary with `query`, `scrape`, `cards check`, `reset-state`, `gemini-login`, `stop` and `migrate` (M5) |
| Express error pages | Copy both exactly | Templates of the 404 and 400 pages, V8-style JSON messages, one masked normalization for stack-frame paths (M1, M2) |
| egui client | Keep it, switched to start `llmquotad` | Same start logic as the viewer; preferences move to the data dir (M7) |
| Windows auto-start | Logon scheduled task | Task registered through COM with today’s name and restart policy; viewer runs the task on demand (M6) |
| Data location | Per-user OS folder, with an optional portable `data/` mode | As planned in Data directory |
| macOS environment | `.env` and launchd only | No login-shell import; the plist sets `PATH` for Homebrew |
| HTTP proxies | Honor them | `HTTPS_PROXY`, `HTTP_PROXY` and `NO_PROXY` honored, loopback direct, Rust-only test, allow-listed difference |
| LAN writes | Read-only for good | `/api/session` and all mutations answer 403 to LAN peers, with no pairing option (M8) |
| Code signing | Unsigned with instructions for now | README steps for SmartScreen and macOS quarantine (M9) |
| Linux depth | Full tray and desktop viewer | `ksni` tray and wry viewer on Linux, tested on GNOME and KDE (M7) |
| TypeScript test change | A small test-only change is fine | Seeded RNG in `mock-generator.ts` behind `PARITY_SEED` (M0) |
| Version source | Keep `package.json`; `build.rs` reads it | AGENTS.md invariant 9 unchanged |

## Sources

Everything above comes from branch `AwayFromTS` at commit `3c0ca37` (tag v0.14.0) of [danduncalf/llmquota](https://github.com/danduncalf/llmquota/tree/AwayFromTS): `src/server/index.ts`, `src/server/auth.ts`, `src/scraper/index.ts`, `src/scraper/collect.ts`, `src/scraper/usage/local-usage.ts`, the provider headers in `src/scraper/providers/`, `src/ui/lib/api.ts`, `scripts/`, `docs/api.md`, `AGENTS.md`, `native/egui/README.md` and `test/`.

