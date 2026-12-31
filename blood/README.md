# `llmquota-blood` — Native Blood Desktop Client

Native GPU desktop client for `llmquotad`, written in [Blood](https://github.com/anomalyco/blood) (`v0.0.28`) using `pkg/ui` and `pkg/http`, parallel to [`rust/egui/`](../rust/egui/) and [`cpp/`](../cpp/).

## Setup

Install Blood `v0.0.28`:

- **Windows (x86-64, experimental):** requires Clang 16+, `lld-link.exe`, MSVC Build Tools, and Windows 10/11 SDK (included with Visual Studio's LLVM + C++ workloads):
  ```powershell
  powershell -ExecutionPolicy Bypass -File install.ps1 -Version 0.0.28
  ```
- **macOS (Apple Silicon) / Linux (x86-64 or arm64):**
  ```sh
  curl -fsSL https://blood-lang.org/install.sh | sh
  export PATH="$HOME/.blood/bin:$PATH"
  ```

Blood's `pkg/ui` compiles a native shell per platform with zero external DLLs on Windows (Win32 + DirectComposition + D3D12 + DirectWrite).

## Commands

Run inside `blood/`:

```sh
blood pkg lock                                            # refresh package.lock
blood check --all-errors                                  # full type, ownership & capability check
blood lint                                                # lint checks
blood test                                                # unit + headless UI tests
blood build llmquota_blood.main -o target/llmquota-blood  # (.exe on Windows)
```

Or run `npm run native:build` from the repo root, which builds and stages `bin/llmquota-blood(.exe)` alongside `llmquotad`, `llmquota`, `llmquota-egui`, and `llmquota-imgui` (skipping gracefully if `blood` is not installed).

## CLI Flags & Environment

- `--base-url <url>` / `LLMQUOTA_API_URL` — pin a loopback `llmquotad` URL (`http://127.0.0.1[:port]`, `localhost`, or `[::1]`). When omitted, the client reads `<data>/endpoint.json` dynamically.
- `--daemon <path>` / `LLMQUOTAD` — override the `llmquotad` binary path (defaults to `llmquotad(.exe)` beside the client executable).
- `LLMQUOTA_DATA` / `LLMQUOTA_DATA_DIR` — override the data directory holding `blood-prefs.json` and `endpoint.json`.

## Features & Parity

- **Live Polling & Daemon Integration:** Arms `.Boot` via `ui.dispatch_with` before entering `ui.Window.run_with` (15s steady, 3s pending/HTTP 503, 2s offline), auto-launches `llmquotad --launch` with a 15s cooldown, caches `GET /api/session` Bearer tokens lazily with single retry on `401`, and reports `409` mock-mode and `429 Retry-After` cleanly.
- **Branding, Layout & Compact List:** Animated Threadbull canvas logo (`https://threadbull.com`), live `updated Xs ago` timestamp, server version mismatch warning, responsive 1–4 column card grid (~210px min width), colored palette letter tiles (opening provider console URL), account aliases, inline Okabe-Ito token-rate sparklines, and full-card hover/click preview without footer.
- **Full Provider Cards:** Left status accent stripe, golden `★ NEXT` border ring, amber stale/cached age badge, canvas progress bars with elapsed-clock needle markers, `limit_label`, renewal line strictly from real `renewal` or declared `billing`, deduped soonest-first banked `reset_credits`, metered balance/spend rules, collapsible per-model `TOKEN USAGE` table, footer (`website` fallback `url` + `open console ↗`), and per-card `☰` menu popover (alias, refresh, graph view, alert threshold, quiet note, refresh, hide).
- **Token Pulse Sparklines & Expanded Chart:** Okabe-Ito 3-stack bars (output orange, uncached sky blue, cached bluish green; linear height, sqrt segment split), preset (`15m`/`1h`/`8h`/`24h`) and cropped custom grids (`5m`–`24h`), expanded modal chart with peak/current tok/s, Y-axis scale ticks, X-axis time ticks, stack totals, per-model breakdown, and refresh/quiet cadence note.
- **Settings, Registry & Onboarding:** Full Settings popover (`PUT /api/settings`) including theme (`System`/`Light`/`Dark`), refresh/view/alert presets + custom inputs, smart quiet, alert toggles, log retention/rotation, hide unavailable; enhanced Cards Registry view with search, filter pills (`All`, `Shown`, `Detected`, `Has scraper`, `No scraper`), metadata columns, and `Pick Providers…`; Provider Discovery & First-Run Onboarding modal (`GET /api/discover`, `POST /api/cards/select`).
- **Remote Servers & Alerts:** Multi-server switcher & Remote Access dialog (`GET/PUT /api/access`, `POST /api/access/reset`), `#key=` link parsing, `X-LLMQuota-Key` header auth (never in URL query/path or logs), Read-only/Admin badges & write-lock banner, and derived alert edge tracking persisted in `blood-prefs.json` (silent first-arm).

## Limitations

- **`https://` remote servers:** TLS certificate pinning for self-signed remote `llmquotad` links is not yet available in the Blood client; pasting an `https://` link shows a clean explanatory error instead of bypassing verification.
- **Windows PE metadata:** `package.blood` declares `windows: Windows { icon: "assets/llmquota-blood.ico", ... }`, which Blood embeds natively on Windows with no `rc.exe` or C FFI.

## Invariants

- Never fabricates quota numbers or reset times (`reset_unknown: true` displays `unknown`).
- Never leaks response bodies, keys, tokens, or redirect URLs into UI errors or logs.
- Persists UI prefs in `<data>/blood-prefs.json` (plain file, never OS registries).
- Preserves direction-neutral sort labels (`Name`, `Availability`, `Utilization`, `Expiring`, `Custom`), dual filled/outlined `▲▼` reverse button, hover-reactive wrapped sort description footer, and modal backdrop click/hover swallowing.
