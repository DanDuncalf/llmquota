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
- Shows the status summary counts, next-pick recommendation, active alerts,
  and one native card per `(provider, account)` with declared window order,
  hidden 0%-5h-behind-exhausted-weekly suppression, `shown: false` card
  exclusion, status labels, plan-only percent bars, metered balances,
  info-only counts/notes and reset countdowns (`reset unknown` honored).
- Per-card **Refresh** calls `POST /api/cards/{id}/refresh` with Bearer token
  obtained lazily from `GET /api/session`. It sends no `Origin` header and
  handles 429 `Retry-After`, 401 (one token refresh + retry) and 409 (mock).
- Closing the window does NOT stop the scraper or API service.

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

## MVP scope intentionally omitted

Card create/edit/delete, settings editing, drag-and-drop ordering, model usage
tables, token pulse sparklines and OS toast notifications. The existing web UI
at `http://127.0.0.1:8787` remains available for those tasks.
