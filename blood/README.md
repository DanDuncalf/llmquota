# `llmquota-blood` — Native Blood Desktop Client

Native GPU desktop client for `llmquotad`, written in [Blood](https://github.com/anomalyco/blood) (`v0.0.28`) using `pkg/ui` and `pkg/http`, parallel to [`rust/egui/`](../rust/egui/) and [`cpp/`](../cpp/).

## Setup

Install Blood `v0.0.28`:

- **Windows (x86-64, experimental):** requires Clang 16+, `lld-link.exe`, MSVC Build Tools, and Windows 10/11 SDK (included with Visual Studio's LLVM + C++ workloads):
  ```powershell
  # Official installer (adds %LOCALAPPDATA%\Programs\Blood\bin to user PATH)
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
blood pkg lock                                         # refresh package.lock
blood check                                            # incremental type & capability check
blood lint                                             # lint checks
blood test                                             # unit + headless UI tests
blood build llmquota_blood.main -o ../bin/llmquota-blood  # (.exe on Windows)
```

Or run `npm run native:build` from the repo root, which builds and stages `bin/llmquota-blood(.exe)` alongside `llmquotad`, `llmquota`, `llmquota-egui`, and `llmquota-imgui` (skipping gracefully if `blood` is not installed).

## Scope & Mirroring

- Talks strictly to loopback `http://127.0.0.1:8787` (or loopback `LLMQUOTA_API_URL`), with CSRF `/api/session` tokens for writes (`POST /api/cards/<id>/refresh`, `PUT /api/cards/<id>`).
- Never fabricates quota numbers or reset times (`reset_unknown: true` displays `unknown`).
- Never leaks response bodies, keys, or tokens into error messages.
- Persists UI preferences (`layout`, `sort_mode`, `sort_reversed`, `hide_unavailable`, `theme`, `custom_order`) in `<data>/blood-prefs.json` (plain file, never OS registries).
- Mirrors the direction-neutral sort labels (`Name`, `Availability`, `Utilization`, `Expiring`, `Custom`), dual filled/outlined `▲▼` reverse button, inline wrapped sort details footer, and modal overlay click/hover swallowing of the Rust egui and C++ Dear ImGui clients.
