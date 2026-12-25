# LLMQuota native client (Rust + egui)

Lightweight native desktop stand-in for the LLMQuota web dashboard on
`http://127.0.0.1:8787`. Renders directly with egui/OpenGL (`glow`) — no browser,
no WebView, no HTML. Uses the same JSON HTTP API as the web UI and the C++
ImGui client.

## What it does

- Polls `GET {base}/api/quota-state?format=json` every 15 s on a background
  thread (every 3 s while waiting for `state.json`, every 2 s while offline).
  The UI thread never blocks on network or process spawning.
- If `:8787` refuses connections, launches `node scripts/service.mjs` detached
  from the LLMQuota repo root (at most one launch per 15 s). `service.mjs`
  starts both the scraper daemon and the Express API on `:8787` and exits
  without starting a duplicate if `:8787` is already served.
- Renders a dark web-parity dashboard:
  - Header with Threadbull logo link, version/live/mock badges,
    `Dashboard | Cards (N)` view switcher, manual **Refresh**, sort selector
    (`A→Z`, `Most available`, `Most underutilized`, `Use it or lose it`, and
    `Custom order` once arranged), comfortable/compact density toggle, and
    global `☰` settings menu.
  - 7 `StatusStat` summary panels (`Available`, `Paid backup`, `Critical`,
    `High`, `Cooldown`, `Unavailable`, `Metered`), `NEXT PICK` banner, and
    `Status legend` footer.
  - Equal-height-per-row provider cards (one per `(provider, account)`) with
    bounded scrolling body, left status accent stripe, `★ NEXT` golden ring,
    lead status chip, renewal dates, banked reset credits, gradient capacity
    bars with elapsed-clock needles, live countdowns (`reset unknown` honored),
    metered/currency/info-only rows, `TOKEN USAGE` tables with expandable model
    catalogs, and footer console/company links.
  - Account-specific token-rate pulse sparklines (`15m`, `1h`, `8h`, `24h`) with
    150 ms hover-grace chart popups, Okabe-Ito stack totals, model labels, and
    refresh/quiet status notes (omitted when activity in the selected range is
    zero).
  - Drag-and-drop card reordering from the `⠿` handle or header whitespace,
    with grab/grabbing cursor, source dimming, emerald drop-target ring, and
    custom order persistence.
  - Global and per-card `☰` menus (`PUT /api/settings`, `POST /api/cards/{id}/refresh`,
    and `PUT /api/cards/{id}` hide/show) plus the `Cards` registry view with
    search filter and reversible `Show` / `Hide` controls. All writes fetch
    a Bearer token lazily from `GET /api/session`, send no `Origin` header,
    and handle 429 `Retry-After`, 401 (one token refresh + retry), and 409 (mock).
- Closing the window does NOT stop the scraper or API service.

## UI preferences

- Stored in `<repo_root>/data/native-egui-ui.json` (gitignored, written
  atomically). Persists `custom_order`, `sort_mode`, and `compact` density across
  restarts (falling back to `alpha` if `sort_mode` is `custom` with an empty
  `custom_order`).

## Prerequisites

- Rust stable via <https://rustup.rs/> (MSVC toolchain on Windows requires
  Visual Studio 2022 Build Tools with the C++ desktop workload).
- Node.js >= 18.17 on `PATH` (or `%ProgramFiles%\nodejs\node.exe` on Windows)
  plus installed production dependencies (`npm install` or
  `npm install --omit=dev` — `tsx` is a runtime dependency). A web build
  (`dist-ui`) is NOT required by the native client, though the API can still
  serve it to browsers.
- Linux build libraries (Ubuntu/Debian):

  ```bash
  sudo apt-get update
  sudo apt-get install -y libgl1-mesa-dev libegl1-mesa-dev libx11-dev libxext-dev \
    libxrandr-dev libxinerama-dev libxcursor-dev libxi-dev libxkbcommon-dev \
    libxkbcommon-x11-0 libwayland-dev xorg-dev pkg-config
  ```

- macOS: Xcode Command Line Tools (`xcode-select --install`) plus Rust. No
  Homebrew libraries needed for `glow`/winit.

## Build and test

From the repo root (or run inside `native/egui/` without `--manifest-path`):

```bash
# PowerShell users with rustup at default location: $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo test --locked --manifest-path native/egui/Cargo.toml
cargo build --release --locked --manifest-path native/egui/Cargo.toml
```

Release binary: `native/egui/target/release/llmquota-egui` (`.exe` on Windows).
Prebuilt per-OS binaries are also produced as GitHub Actions artifacts by the
`native-egui` workflow.

## Run

```bash
# Auto-detect repo root by walking up from current dir / executable location:
./native/egui/target/release/llmquota-egui

# Explicit repo root and/or custom loopback port:
./native/egui/target/release/llmquota-egui --repo-root /path/to/llmquota --base-url http://127.0.0.1:8787
```

Environment variables:

- `LLMQUOTA_ROOT` — default for `--repo-root`.
- `LLMQUOTA_NODE` — explicit `node` executable path when `node` is not on PATH.

Security: `--base-url` accepts only `http://` on `127.0.0.1`, `localhost` or
`[::1]` (no userinfo, no path). Redirects and environment HTTP proxies are
disabled in the client so the write token cannot be forwarded off loopback.

## Scope limits

- **Card creation, full-spec editing, and deletion**: only `Show` / `Hide`
  toggling is supported in the native UI (`Cards` view and card `☰` menu).
  Creating cards, editing billing dates, or deleting user cards still uses
  the web UI at `http://127.0.0.1:8787` or JSON files under `data/cards/`.
- **OS desktop toast notifications**: the `System notification` (`alerts.toast`)
  setting can be toggled from the global `☰` menu, but the native client does
  not emit OS desktop notifications itself.
- **Background refresh cadence**: the native client polls the full
  `/api/quota-state?format=json` snapshot every 15 s rather than running
  independent per-card client timers; per-card refresh rates configure the
  daemon schedule on the server via `PUT /api/settings`.
