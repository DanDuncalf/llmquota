# LLMQuota native client (Rust + egui)

Lightweight native desktop stand-in for the LLMQuota web dashboard on
`http://127.0.0.1:8787`. Renders directly with egui/OpenGL (`glow`) — no browser,
no WebView, no HTML. Uses the same JSON HTTP API as the web UI and the C++
ImGui client.

## What it does

- Polls `GET {base}/api/quota-state?format=json` every 15 s on a background
  thread (every 3 s while waiting for `state.json`, every 2 s while offline).
  The UI thread never blocks on network or process spawning.
- If `:8787` refuses connections, starts `llmquotad` (at most once per 15 s)
  with the same code the desktop viewer uses (`llmquota_platform::launch_daemon`):
  through its Launch at Login entry when one is installed, detached
  otherwise. The daemon runs the scrapers and the API on `:8787` and exits
  without starting a duplicate if `:8787` is already served. No Node is
  needed. `llmquotad` is found next to this executable (`bin/`, a release
  zip and `rust/target/<profile>/` all hold both), or at `--daemon <path>` /
  `LLMQUOTAD`.
- Renders the web dashboard's layout, in System, Light or Dark theme:
  - One-line toolbar: Threadbull logo link, the list/cards **expand** button,
    **Settings** (gear: order `A→Z` / `Most available` / `Most
    underutilized` / `Use it or lose it` / `Custom order`, Hide unavailable
    cards, Theme (an icon and three icon buttons), Always on top, refresh,
    graph view and alert as drop-down lists (each with Custom…), smart quiet
    and alerts as checkboxes, Reload
    data, version and fetch age) and **Cards**, which the Cards view swaps
    for **Dashboard**.
  - The compact list (default): one row per card with the provider's logo
    (`GET /api/cards/{id}/logo`, decoded with the `png` crate; a letter tile
    when there is none), name (`★` on the next pick), pulse sparkline with its
    chart popup, and the 5h + weekly/monthly used % or the metered headline
    (`src/compact.rs`, mirroring `src/ui/lib/compactRow.ts`; amber from 70%,
    red from 90%). Hovering a row shows the full card in its own borderless
    window beside the list (an immediate egui viewport; inside the window where
    the system gives no window position), one at a time and without the
    console line: the row's logo opens the console. The window takes the
    list's height and grows while Settings is open; the list and the full
    cards each keep their own window size. Cards with no usable window sit at
    the bottom, greyed.
  - The title mark animates on hover like the mark on threadbull.com
    (`theme::logo_paths`).
  - The app's own icon (title bar, taskbar, and executable/File Explorer icon on Windows) is Ferris the crab
    (`assets/ferris-icon.png` / `assets/ferris-icon.ico`, public domain).
  - Themes: every color is a dark-theme Tailwind shade; `src/palette.rs` swaps
    each for its mirror shade in the light theme (the web UI's
    `tailwind.config.js` rule), and egui's own visuals follow.
  - The card grid (expand): equal-height-per-row narrow cards (one per `(provider, account)`) with
    bounded scrolling body, left status accent stripe, `★ NEXT` golden ring,
    one lead status chip under the name (drawn icons; a stale card adds its
    age), the account alias or email, renewal dates when known, banked reset
    credits, capacity bars colored by each window's status with elapsed-clock
    needles, live countdowns (`reset unknown` honored), metered/currency/
    info-only rows (a lone balance has no heading and says BALANCE),
    `TOKEN USAGE` tables only when there was traffic or a monthly total, and
    footer console/company links. The title bar shows one `updated` time.
  - Account-specific token-rate pulse sparklines (`15m`, `1h`, `8h`, `24h`, or a
    custom 5 min to 24 h length cropped from the next longer grid) with
    150 ms hover-grace chart popups, Okabe-Ito stack totals, model labels, and
    refresh/quiet status notes (omitted when activity in the selected range is
    zero).
  - Drag-and-drop card reordering from the `⠿` handle or header whitespace,
    with grab/grabbing cursor, source dimming, a translucent floating ghost
    copy of the dragged card following the cursor, emerald drop-target ring,
    and custom order persistence.
  - The Settings menu and the per-card `☰` pane: a Name box (the account alias,
    `account_aliases`) and Refresh rate, Graph view and Alert at lists, each
    with Default, the presets and Custom… (a small pop-up stating the range: refresh 10–300 s, graph 5–1440 min,
    alert 1–100 %), opened inside the pane so picking one keeps it open; plus
    Refresh and Hide (`PUT /api/settings`, `POST /api/cards/{id}/refresh`,
    and `PUT /api/cards/{id}` hide/show) plus the `Cards` registry view with
    search filter and reversible `Show` / `Hide` controls. All writes fetch
    a Bearer token lazily from `GET /api/session`, send no `Origin` header,
    and handle 429 `Retry-After`, 401 (one token refresh + retry), and 409 (mock).
- Closing the window does NOT stop the scraper or API service.

## UI preferences

- Stored in the daemon's data folder as `native-egui-ui.json`, resolved with
  the daemon's own rule (`llmquota_core::paths`; in a checkout that is
  `<repo_root>/data/`, as before; `llmquotad --print-data-dir` shows it;
  gitignored, written
  atomically). Persists `custom_order`, `sort_mode`, `layout` (`list` or
  `cards`), `theme` (`system`, `light`, `dark`), `hide_unavailable` and
  `on_top` (`list`, the default: above other windows in the compact list;
  `always`; `off`) and the window sizes `list_width`, `cards_width` and
  `cards_height` (points; the small list's height follows the list) across
  restarts (falling back to `alpha` if `sort_mode` is `custom` with an empty
  `custom_order`).

## Prerequisites

- Rust stable via <https://rustup.rs/> (MSVC toolchain on Windows requires
  Visual Studio 2022 Build Tools with the C++ desktop workload).
- Linux build libraries (Ubuntu/Debian):

  ```bash
  sudo apt-get update
  sudo apt-get install -y libgl1-mesa-dev libegl1-mesa-dev libx11-dev libxext-dev \
    libxrandr-dev libxinerama-dev libxcursor-dev libxi-dev libxkbcommon-dev \
    libxkbcommon-x11-0 libwayland-dev xorg-dev pkg-config libwebkit2gtk-4.1-dev
  ```

  (WebKitGTK is for `llmquota-app`, which builds in the same workspace.)

- macOS: Xcode Command Line Tools (`xcode-select --install`) plus Rust. No
  Homebrew libraries needed for `glow`/winit.

## Build and test

The client is a member of the Rust workspace in `rust/`. All four release
executables (`llmquotad`, `llmquota`, `llmquota-app`, `llmquota-egui`) are
staged together into `<repo>/bin/` (gitignored except `.gitkeep`); Cargo
intermediates stay in `rust/target/`. The build script
(`scripts/build-native.mjs`) finds Cargo on `PATH` or in `~/.cargo/bin` (Git Bash
shells here often lack `~/.cargo/bin` in `PATH`; for raw `cargo` commands prefix
`export PATH="$HOME/.cargo/bin:$PATH"`) and copies only the final executable to `bin/`:

```bash
npm run native:build   # cargo build --release --locked → bin/ (all four executables)
npm run native:test    # cargo test --locked -p llmquota-egui -p llmquota-platform
```

Prebuilt per-OS binaries are also produced as GitHub Actions artifacts by the
`native-egui` workflow (from `bin/`).

## Run

```bash
# Starts the llmquotad beside it when the API is offline:
./bin/llmquota-egui

# Another daemon binary and/or custom loopback port:
./bin/llmquota-egui --daemon /path/to/llmquotad --base-url http://127.0.0.1:8787
```

(On Windows run `bin\llmquota-egui.exe`.)

Environment variables:

- `LLMQUOTAD` — default for `--daemon`.
- `LLMQUOTA_DATA` — the data folder (where the preferences file lives), as for the daemon.

Without `--base-url` the client reads the local daemon's port from
`endpoint.json` in its data folder, so it follows a daemon that rolled off a
busy port (see docs/rust.md, Port), and shows the port dialog when the daemon
asks for it.

Security: `--base-url` accepts only `http://` on `127.0.0.1`, `localhost` or
`[::1]` (no userinfo, no path). Redirects and environment HTTP proxies are
disabled in the client so the write token cannot be forwarded off loopback.
Other servers are added in Settings → **Servers…** → **Add server…** from their links and
reached with their own access key in `X-LLMQuota-Key` (never the write
token); an `https://` server's certificate is pinned to the fingerprint in its
link ([remote access](../../docs/rust.md#lan-mode-and-remote-access)).

## Scope limits

- **Card creation, full-spec editing, and deletion**: only `Show` / `Hide`
  toggling is supported in the native UI (`Cards` view and card `☰` menu).
  Creating cards, editing billing dates, or deleting user cards still uses
  the web UI at `http://127.0.0.1:8787` or JSON files under `data/cards/`.
- **Background refresh cadence**: the native client polls the full
  `/api/quota-state?format=json` snapshot every 15 s rather than running
  independent per-card client timers; per-card refresh rates configure the
  daemon schedule on the server via `PUT /api/settings`.

## Code conventions for contributors

- The native client talks only to the llmquota HTTP API (`client.rs`, `app.rs`):
  this computer's on loopback, or an added server's with its access key;
  it never reads or writes `data/state.json` directly and never re-scrapes
  providers itself.
- Two separate UI codebases coexist by design: the React web UI (`src/ui/`)
  and this Rust/egui UI (`rust/egui/`). Components and rendering helpers are
  purposefully redundant across them (no shared cross-language UI layer);
  parity comes from mirroring shared semantics, not unifying UI code.
- Display/status/routing semantics must mirror the shared TypeScript rules
  (`src/lib/status.ts`, `src/lib/windows.ts` — e.g. `pool_order_rank` in
  `src/model.rs` mirrors `poolOrderRank`, Gemini pool rows before Claude pool
  rows, `info_only`/`reset_unknown` handled like `docs/dashboard.md`). When a
  shared rule changes, update both sides and their unit tests together.
- Shared scraper/card/status contracts live in the role docs routed from
  `AGENTS.md`; keep Windows GUI builds (`bin/llmquota-egui.exe`) closed before
  rebuilding or linking fails on the locked exe.
