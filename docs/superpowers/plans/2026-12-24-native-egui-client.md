# Native Rust (egui) Client Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a lightweight cross-platform (Windows, Linux, macOS) native egui dashboard in `native/egui/` that talks to the existing LLMQuota API on `127.0.0.1:8787` (zero browser/webview/HTML), launches the scraper daemon + API service itself when port 8787 is not serving, and renders cards, window bars, status chips, balances, alerts, and top recommendation natively.

**Architecture:** Standalone Rust crate `llmquota-egui` under `native/egui/` (own `Cargo.toml`, `Cargo.lock`, `.gitignore` — not a Node dependency, no web assets). Three pure, unit-tested modules (`model`, `service`, and pure classifiers in `client`) hold all business rules: API JSON deserialization, status/window/suppression/reset/value rules ported from `src/lib/`, repo-root discovery and detached service spawning, base-URL safety, and response classification. A single background `std::thread` performs all blocking `ureq` HTTP calls and talks to the UI thread over `std::sync::mpsc` channels (`Command` in, `WorkerEvent` out). The egui thread only drains events, draws widgets, and repaints every 500 ms to tick local countdowns from `resets_at`.

**Tech Stack:** Rust (stable, edition 2021), `eframe` 0.31 (egui 0.31, `glow` backend only — no `wgpu`), `ureq` 2.12 (`default-features = false` — plain loopback HTTP, no TLS/ring/proxy features), `serde` 1 + `serde_json` 1, `url` 2 (already pulled by ureq), `chrono` 0.4 (`default-features = false, features = ["std"]` for RFC 3339 parsing only), `std::process` for spawning `scripts/service.mjs`. Verification via `cargo test`, `cargo build --release`, and a 3-OS GitHub Actions matrix (`ubuntu-latest`, `windows-latest`, `macos-latest`).

## Global Constraints

1. **Zero server changes.** Do NOT modify `src/server/**`, `src/scraper/**`, `src/lib/**`, `src/ui/**`, `dist-ui/**`, `config/cards/**`, `package.json`, `package-lock.json`, `scripts/**`, or root `.gitignore` / `AGENTS.md`. All new files live under `native/egui/`, plus one new file `.github/workflows/native-egui.yml` and plan file. Do not commit `data/` or `.env` (`data/` is gitignored; never stage it). Stage explicit paths only (never `git add .` or bare `git add -A`). Work on a feature branch (e.g. `feat/native-egui`); never push or bump `package.json` version in these tasks (AGENTS.md push/version rules apply at release time).
2. **Native rendering only.** No webview, WebView2, WKWebView, CEF, HTML parser, or headless browser. All UI is egui widgets/painter drawing from parsed JSON.
3. **Identical API to the C++ client.** Both clients use the exact same endpoints on default `http://127.0.0.1:8787` and the exact same domain rules and shared test fixture:
   - `GET {base}/api/quota-state?format=json` — main poll AND liveness check (explicit `format=json` plus header `Accept: application/json`; `wantsText` in `src/server/text-render.ts` returns text only if `format` is not json and Accept contains `text/plain` without `application/json`). Returns HTTP 200 `DashboardResponse` `{ state, summary, cards, card_errors, pulse_settings, alerts }`, or HTTP 503 `{ error: "state_unavailable", ... }` while `data/state.json` is missing/invalid. Each `/api/health` or `/api/quota-state` call makes the server read and Zod-parse `state.json` from disk — do NOT poll `/api/health` in a fast loop.
   - `GET {base}/api/session` — `{ "token": "..." }` open loopback GET. Fetch LAZILY only on first `RefreshCard` click and cache in worker memory; re-fetch once on HTTP 401 and retry the POST once. Never log the token, never write it to disk, never put it in error text.
   - `POST {base}/api/cards/{provider_id}/refresh` with headers `Authorization: Bearer <token>` and `Content-Type: application/json`, body `"{}"`. **NEVER send an `Origin` header** (`originGuard` in `src/server/auth.ts` accepts absent Origin; Host header `127.0.0.1:8787` is set by `ureq` automatically and passes `hostGuard`). Handle HTTP 429 via `Retry-After` header (10s per-card / 30-per-min limiter in `RefreshRateLimiter`) and HTTP 409 (mock state) as user-facing messages, never panics.
   - Base URL validation (`validate_base_url`): only `http:` scheme (no TLS dependency; loopback server is plain HTTP), host `127.0.0.1`, `localhost`, or `::1`/`[::1]`, empty `username`/`password`, no query/fragment, path empty or `/` (trailing slash stripped). Rejects sending write tokens to non-loopback hosts. Default `http://127.0.0.1:8787`, overridable by `--base-url` CLI flag.
   - Disable redirects (`AgentBuilder::redirects(0)`) and proxy-from-env (`default-features = false` disables ureq `proxy-from-env`) so loopback traffic never leaves the machine via env proxy or 3xx redirect.
4. **Never block the egui UI thread on network, process spawn, or scraping.** All `ureq` calls and `spawn_service` run on the worker thread. `POST .../refresh` runs on the worker thread; card Refresh button is disabled for that provider id while its request is in flight. Worker loop must never panic on malformed JSON, HTTP errors, or dropped channels; if UI sender drops (`Disconnected`), worker thread exits cleanly.
5. **Auto-start scrapers + API via existing launcher.** When `GET {base}/api/quota-state?format=json` fails with a transport/connection error, spawn `node scripts/service.mjs` detached with `current_dir = repo_root` (script arg `"scripts/service.mjs"`, stdio null, Windows `CREATE_NO_WINDOW`, Unix `setsid` via `process_group(0)` + detached reaper thread calling `child.wait()`). `scripts/service.mjs` already checks port 8787 and exits 0 if served; otherwise it spawns BOTH `src/scraper/index.ts` (scraper daemon + pulse publisher) and `src/server/index.ts` (API on :8787) and supervises them. Auto-spawn attempts are rate-limited to at most once per 15s (`should_spawn`). Repo root resolution order: `--repo-root` arg > `LLMQUOTA_ROOT` env > walk-up ancestors of current dir > walk-up ancestors of executable dir; valid iff both `scripts/service.mjs` AND `package.json` exist as files. Node binary resolution: non-blank `LLMQUOTA_NODE` env first, else on Windows `%ProgramFiles%\nodejs\node.exe` if file exists, else `"node"`. Never kill the launched service when the native window closes — service keeps running independently (same as logon task / systemd / launchd service).
6. **Domain rules mirror `src/lib/` exactly (shared with C++ plan):**
   - `bucket_status` precedence (`src/lib/status.ts`): `unavailable` → `Unavailable`; else `info_only` → `Info`; else `routing_priority == 999` → `Cooldown`; else `tier_type == "metered"` → `Metered`; else `waste_risk` (`CRITICAL`/`HIGH`/`MODERATE`/`LOW`/`NONE`, unknown → `None`). Labels: `UNAVAILABLE`, `COOLDOWN`, `METERED`, `INFO`, `CRITICAL`, `HIGH`, `MODERATE`, `LOW`, `NONE`.
   - Cards with `"shown": false` are hidden templates: never render groups for them (`hiddenProviderIds` rule in `src/lib/windows.ts`). Buckets from a provider with no matching card spec still render as an orphan group (label = `provider`).
   - Group by `(provider, account)`; group `key = "{provider}:{account or ''}"` (`cardKey` in `src/ui/lib/cardOrder.ts`); group display title = `"{card.label} · {account}"` when `account` present else `label` (fallback `provider` when card label empty). Sort groups by `(label, account)` ascending (dashboard default `alpha`).
   - Row label: declared `windows[].label` matching `model_id` wins, else `window_label`, else `display_name`, else `model_id` (`windowLabel`).
   - Suppressed rows (`isSuppressedWindow`): hide a non-unavailable `five_hour` bucket with `used_pct <= 0` only when another bucket in the SAME `(provider, account)` has `classify_window == "weekly"` and `used_pct >= 100`. `classify_window` uses declared `windows[].kind` if it is one of `five_hour`, `weekly`, `daily`, `monthly`, `metered`, `other`; else `hours == 5` or `model_id` ends `-5h` or lowercase label contains `"5h"`/`"5-hour"`/`"5 hour"` → `five_hour`; else `hours == 168` or lowercase label contains `"weekly"` → `weekly`; else `tier_type == "metered"` → `metered`; else `other`. Check suppression against the group's UNFILTERED bucket list.
   - Row order (`orderBuckets` in `src/lib/windows.ts`): declared window index ascending (unlisted = `windows.len()`), then non-metered before metered among ties, then `hours` ascending (declared `hours` else `capacity.limit_window_hours` else `999.0`), then `used_pct` descending.
   - Percent bars ONLY for plan rows (`!unavailable && !info_only && tier_type != "metered"`). Bar fill fraction is `used_pct.clamp(0, 100) / 100.0` (used %, not remaining — matches `CapacityBar.tsx`). Solid fill colors from `CapacityBar.tsx` first gradient stops: `>=95` `#dc2626` (220,38,38), `>=80` `#f97316` (249,115,22), `>=60` `#f59e0b` (245,158,11), `>=40` `#0ea5e9` (14,165,233), `>=20` `#10b981` (16,185,129), else `#34d399` (52,211,153).
   - Countdowns: `format_reset_label` returns `"unknown"` when `capacity.reset_unknown == true` (never countdown from placeholder 0 — AGENTS.md invariant); else `reset_seconds = (resets_at parsed RFC3339 - now_epoch).max(0)` when `resets_at` parses, else `capacity.reset_in_seconds`; `format_duration`: `<= 0` → `"now"`, `d > 0` → `"{d}d {h}h"`, `h > 0` → `"{h}h {m}m"`, `m > 0` → `"{m}m"`, else `"{s}s"`. Compute from `resets_at` at render time so countdowns tick smoothly between 15s API polls.
   - Primary value text (`row_value_text`):
     - `unavailable` → `unavailable_reason` (if non-null) else `notes` (if non-null) else `"unavailable"`.
     - `info_only` → when `balance_count` present: `"{trim_num(n)} {balance_unit_label or ''}"` trimmed (e.g. `"25 queries"`, never a percent bar); when `balance_count` absent → `notes` if non-null else `"info"` (covers llama.cpp runtime `infoBucket`).
     - `tier_type == "metered"` → `balance_usd` via `format_usd` (`0` → `"$0.00"`, `< 0.01` → 4 decimals, else 2 decimals); else `balance_credits` → `"{trim_num(n)} credits"`; else `spend_usd` → `"{format_usd(n)} spend"`; else `"{trim_num(used_pct)}% used"`.
     - plan row → `"{trim_num(used_pct)}% used"` where `trim_num` formats integers without `.0` and others with 1 decimal.
     - Secondary note (`row_note`) returns `notes` (non-blank only) EXCEPT when already used as primary value: skip when `(unavailable && unavailable_reason.is_none())` or `(info_only && balance_count.is_none())`.
   - Colors: `status_rgb` — Unavailable (113,113,122), Cooldown (239,68,68), Metered (59,130,246), Info (161,161,170), Critical (245,158,11), High (249,115,22), Moderate (16,185,129), Low (34,197,94), None (161,161,170). `palette_rgb` (Tailwind 300 hexes): orange `0xfdba74`, emerald `0x6ee7b7`, indigo `0xa5b4fc`, sky `0x7dd3fc`, fuchsia `0xf0abfc`, blue `0x93c5fd`, teal `0x5eead4`, violet `0xc4b5fd`, rose `0xfda4af`, amber `0xfcd34d`, zinc/unknown `0xd4d4d8`. Use ASCII-safe or Latin-1 labels (`·` U+00B7 is fine in egui default fonts; do NOT rely on emoji glyphs — draw plain text status labels).
   - External links (`browser_command`): only `http://` or `https://` URLs (reject anything else returning `None`); argv (NO shell string): Windows `["rundll32", "url.dll,FileProtocolHandler", url]`, macOS `["open", url]`, other `["xdg-open", url]`. Prefer `card.url` (console), fall back to `card.website` when `url` absent. Spawn detached/null stdio on worker or UI? Spawning `xdg-open`/`open`/`rundll32` via non-blocking `Command::spawn` + detached reaper thread is instant and safe on UI thread (no network).
7. **Scope discipline (ponytail):** MVP covers the dashboard read view + per-card refresh + automatic service launch. Explicitly NOT built: card editor CRUD (`PUT`/`DELETE /api/cards`), settings editor (`PUT /api/settings`), drag-and-drop custom order, usage tables (`provider_models`), token pulse sparklines, native toast notifications (`alerts` list IS displayed in-window). Tests never hit real network or real `:8787` or touch `data/` — all unit tests are pure in-memory. Never log or print write tokens, response bodies on error paths, or `.env` values.
8. **Cross-platform requirement:** Must compile and pass tests on Windows (MSVC), Linux (Ubuntu, X11+Wayland libs), and macOS (arm64 & x86_64 via GitHub runner). OS-specific code isolated in `#[cfg(target_os = ...)]` blocks inside `service.rs` (plus `#[cfg(unix)]` / `#[cfg(windows)]` helpers).
9. **This machine's toolchain (verified):** Rust 1.95.0 `stable-x86_64-pc-windows-msvc` in `C:\Users\Dan\.cargo\bin` (prepend to PATH in every fresh shell: `export PATH="/c/users/Dan/.cargo/bin:$PATH"`). Visual Studio 18 Community MSVC linker at `C:\Program Files\Microsoft Visual Studio\18\Community` works automatically with `rustc`. Never install toolchains.

## Shared Test Fixture (used verbatim in Task 1, 3 tests)

Both this plan and the C++ ImGui plan embed this exact JSON payload in tests to guarantee identical API interpretation. (It includes `summary.available.count`, `top_recommendation`, one suppressed 0% 5h row behind a 100% weekly for account `a@example.com`, a hidden card `hidden-tool` with `shown: false`, a metered row with `balance_usd: 12.34`, and an orphan provider `orphan` with one unavailable row.)

```
FIXTURE_JSON (exact JSON string — keep the same object graph in code):
{
  "state": {
    "generated_at": "2026-01-02T03:00:00Z",
    "source": "real",
    "buckets": [
      {"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","window_label":"scraper label","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}},
      {"model_id":"claude-weekly","provider":"claude","display_name":"Claude weekly","tier_type":"periodic_fixed","waste_risk":"LOW","routing_priority":20,"capacity":{"used_pct":50,"reset_in_seconds":86400}},
      {"model_id":"claude-backup","provider":"claude","display_name":"Claude extra","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0,"balance_usd":12.34,"backup_enabled":true}},
      {"model_id":"gemini-5h","provider":"gemini","account":"a@example.com","display_name":"Gemini 5h","tier_type":"rolling_window","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":100}},
      {"model_id":"gemini-weekly","provider":"gemini","account":"a@example.com","display_name":"Gemini weekly","tier_type":"periodic_fixed","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":100,"reset_in_seconds":5000}},
      {"model_id":"hidden-1","provider":"hidden-tool","display_name":"Hidden row","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0}},
      {"model_id":"orphan-1","provider":"orphan","display_name":"Orphan win","tier_type":"metered","unavailable":true,"unavailable_reason":"no credential","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":0}}
    ]
  },
  "cards": [
    {"id":"claude","label":"Claude","palette":"orange","order":10,"url":"https://claude.ai","windows":[{"id":"claude-5h","label":"5h session","kind":"five_hour","hours":5},{"id":"claude-weekly","label":"Weekly","kind":"weekly","hours":168},{"id":"claude-backup","label":"Extra usage","kind":"metered","hours":0,"display":"currency"}]},
    {"id":"gemini","label":"Gemini","palette":"blue","order":20,"url":"https://gemini.google.com","windows":[{"id":"gemini-5h","label":"5h","kind":"five_hour","hours":5},{"id":"gemini-weekly","label":"Weekly","kind":"weekly","hours":168}]},
    {"id":"hidden-tool","label":"Hidden","palette":"zinc","shown":false,"windows":[]}
  ],
  "summary": {
    "available":{"count":1,"providers":["claude"]},
    "critical":{"count":0,"providers":[]},
    "unavailable":{"count":0,"providers":[]},
    "top_recommendation":{"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}}
  },
  "alerts": [{"id":"threshold:claude-weekly","kind":"threshold","provider":"claude","message":"Claude weekly at 50%"}]
}
```

Note on `hours: 0` above: `CardWindow.hours` is `Option<f64>` (`Some(0.0)`), and `window_hours` in `src/lib/windows.ts` returns declared `hours` when defined (`0.0` defined), which is fine for ordering after declared index; in `classify_window` `hours == 5`/`168` checks use exact float equality so `0.0` never matches. To keep the C++ mirror identical, both languages implement `window_hours` as `spec_window.hours.or(capacity.limit_window_hours)` (None → `999.0` in `order_rows`). In fixture tests `claude-backup` is at declared index 2 anyway, so order is `claude-5h`, `claude-weekly`, `claude-backup`.

## File Structure

All new files (no existing files modified):

- `native/egui/Cargo.toml` — crate manifest; `[dependencies]` pinned below; lib name `llmquota_egui`.
- `native/egui/.gitignore` — `/target` only (Cargo.lock IS committed so CI/release builds are reproducible).
- `native/egui/src/lib.rs` — `pub mod client; pub mod model; pub mod service;`
- `native/egui/src/model.rs` — serde types, status/window/order/suppression/group/value/reset/color pure functions + unit tests (Task 1).
- `native/egui/src/service.rs` — `validate_base_url`, `find_repo_root`, `node_program`, `should_spawn`, `browser_command` pure functions + `spawn_service_detached` / `open_url_detached` OS process functions + unit tests (Task 2).
- `native/egui/src/client.rs` — `classify_quota_response`, `format_refresh_result` pure classifiers + `Command`/`WorkerEvent` protocol + background worker loop over `ureq` (Task 3).
- `native/egui/src/app.rs` — `LlmQuotaApp` egui view (`eframe::App` impl) rendering snapshot/groups/alerts/summary/top pick and sending commands (Task 4).
- `native/egui/src/main.rs` — CLI arg parsing (`--repo-root`, `--base-url`, `--help`), repo root resolution, native window launch (Task 4).
- `native/egui/README.md` — per-OS prerequisites, build/run commands, flags, behavior notes (Task 5).
- `.github/workflows/native-egui.yml` — `ubuntu-latest` / `windows-latest` / `macos-latest` test + release build + artifact upload matrix (Task 5).

Exact dependency manifest for Task 1 (`native/egui/Cargo.toml`):

```toml
[package]
name = "llmquota-egui"
version = "0.1.0"
edition = "2021"

[lib]
name = "llmquota_egui"
path = "src/lib.rs"

[[bin]]
name = "llmquota-egui"
path = "src/main.rs"

[dependencies]
eframe = { version = "0.31", default-features = false, features = ["default_fonts", "glow", "x11", "wayland"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
ureq = { version = "2.12", default-features = false }
url = "2"
chrono = { version = "0.4", default-features = false, features = ["std"] }
```

## Cross-Task Interface Summary

- Task 1 (`model`) produces: `Capacity`, `Bucket`, `CardWindow`, `CardSpec`, `StatusGroup`, `Summary`, `AlertItem`, `QuotaState`, `DashboardResponse`, `StatusKind` (`Unavailable, Cooldown, Metered, Info, Critical, High, Moderate, Low, None`), `CardRow { bucket: Bucket, label: String }`, `CardGroup { key: String, provider: String, account: Option<String>, title: String, sort_label: String, palette: String, console_url: Option<String>, rows: Vec<CardRow> }`, and functions:
  - `status_kind(b: &Bucket) -> StatusKind`, `status_label(s: StatusKind) -> &'static str`, `status_rgb(s: StatusKind) -> [u8; 3]`
  - `bar_rgb(used_pct: f64) -> [u8; 3]`, `palette_rgb(name: &str) -> [u8; 3]`
  - `classify_window(spec: Option<&CardSpec>, b: &Bucket) -> &'static str`, `window_label(spec: Option<&CardSpec>, b: &Bucket) -> String`
  - `build_groups(cards: &[CardSpec], buckets: &[Bucket]) -> Vec<CardGroup>`
  - `format_usd(n: f64) -> String`, `trim_num(n: f64) -> String`, `row_value_text(b: &Bucket) -> String`, `row_note(b: &Bucket) -> Option<String>`
  - `reset_seconds(cap: &Capacity, now_epoch: i64) -> i64`, `format_duration(seconds: i64) -> String`, `format_reset_label(cap: &Capacity, now_epoch: i64) -> String`, `now_epoch() -> i64`
- Task 2 (`service`) produces:
  - `validate_base_url(raw: &str) -> Result<String, String>`
  - `find_repo_root(explicit: Option<&str>, cwd: &Path, exe: &Path, is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf>`
  - `node_program(os: &str, env_node: Option<&str>, program_files: Option<&str>, is_file: &dyn Fn(&Path) -> bool) -> String`
  - `should_spawn(healthy: bool, last_spawn_ms: Option<u64>, now_ms: u64) -> bool`
  - `browser_command(os: &str, url: &str) -> Option<Vec<String>>`
  - `spawn_service_detached(root: &Path, node_bin: &str) -> std::io::Result<()>`, `open_url_detached(url: &str) -> bool`, `current_os() -> &'static str`, `resolve_node_program() -> String`, `now_ms() -> u64`
- Task 3 (`client`) produces:
  - `enum PollOutcome { Ready(DashboardResponse), StatePending, Offline }` and `classify_quota_response(status: u16, body: &str) -> PollOutcome`
  - `format_refresh_result(status: u16, retry_after: Option<&str>) -> String`
  - `enum Command { FetchNow, RefreshCard(String), RetryService }`
  - `enum WorkerEvent { Status { text: String, ready: bool }, Snapshot(Box<DashboardResponse>), ActionDone { card_id: Option<String>, message: String } }`
  - `struct WorkerHandle { pub tx: mpsc::Sender<Command>, pub rx: mpsc::Receiver<WorkerEvent> }` (field names `tx`/`rx`)
  - `spawn_worker(base_url: String, repo_root: Option<PathBuf>, repo_error: Option<String>) -> WorkerHandle`
- Task 4 (`app` + `main`) consumes all of the above; `LlmQuotaApp::new(handle: WorkerHandle) -> Self`; binary `llmquota-egui`.

---

### Task 1: Crate scaffold and pure domain model (`model.rs`)

**Files:**
- Create: `native/egui/Cargo.toml`
- Create: `native/egui/.gitignore`
- Create: `native/egui/src/lib.rs`
- Create: `native/egui/src/model.rs`
- Create: `native/egui/src/service.rs` (temporary minimal stub so `lib.rs` compiles — replaced in full in Task 2; step shows exact minimal content)
- Create: `native/egui/src/client.rs` (temporary minimal stub replaced in Task 3)
- Create: `native/egui/src/main.rs` (temporary minimal stub replaced in Task 4)

**Interfaces:**
- Consumes: `serde`, `serde_json`, `chrono` (from Cargo.toml above).
- Produces: every `model` type and function listed in `## Cross-Task Interface Summary` for `model`. Later tasks rely on these exact names and signatures.

Prerequisite note for this machine (already verified on 2026-12-24): Rust is ALREADY installed via rustup in `C:\Users\Dan\.cargo\bin` (`cargo 1.95.0`, `rustc 1.95.0`, default toolchain `stable-x86_64-pc-windows-msvc`). Visual Studio 18 Community is installed at `C:\Program Files\Microsoft Visual Studio\18\Community` with MSVC C++ x64 tools, and `rustc` links via MSVC WITHOUT needing a developer shell (verified by compiling and running a test binary). Do NOT install Rust or Visual Studio. Every `Bash` tool call runs in a fresh Git Bash shell (env exports do NOT persist between Bash calls), so prefix EVERY cargo command with `export PATH="/c/users/Dan/.cargo/bin:$PATH";` — e.g. `export PATH="/c/users/Dan/.cargo/bin:$PATH" && cargo test --manifest-path native/egui/Cargo.toml`. PowerShell equivalent for users: `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`. Fallback if `link.exe` ever fails outside vcvars: run inside `cmd /c "\"C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat\" && cargo ..."`.

- [ ] **Step 1: Create Cargo manifest, lib skeleton, and failing model tests**

Create `native/egui/Cargo.toml` with the exact content from `## File Structure` above, `native/egui/.gitignore` containing exactly:

```
/target
```

Create `native/egui/src/lib.rs`:

```rust
pub mod client;
pub mod model;
pub mod service;
```

Create temporary stubs so only `model` tests drive this task:

`native/egui/src/service.rs`:
```rust
// Implemented in Task 2.
```

`native/egui/src/client.rs`:
```rust
// Implemented in Task 3.
```

`native/egui/src/main.rs`:
```rust
fn main() {
    eprintln!("llmquota-egui: GUI implemented in Task 4");
}
```

Create `native/egui/src/model.rs` containing ONLY the type declarations and test module below (function bodies deliberately `unimplemented!()` so tests FAIL first with panic `not implemented` — satisfying TDD fail-first):

```rust
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const EXHAUSTED_PRIORITY: i64 = 999;

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Capacity {
    #[serde(default)]
    pub used_pct: f64,
    #[serde(default)]
    pub reset_in_seconds: i64,
    #[serde(default)]
    pub limit_window_hours: Option<f64>,
    #[serde(default)]
    pub resets_at: Option<String>,
    #[serde(default)]
    pub balance_usd: Option<f64>,
    #[serde(default)]
    pub balance_credits: Option<f64>,
    #[serde(default)]
    pub spend_usd: Option<f64>,
    #[serde(default)]
    pub limit_label: Option<String>,
    #[serde(default)]
    pub backup_enabled: Option<bool>,
    #[serde(default)]
    pub balance_count: Option<f64>,
    #[serde(default)]
    pub balance_unit_label: Option<String>,
    #[serde(default)]
    pub reset_unknown: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bucket {
    pub model_id: String,
    pub provider: String,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub window_label: Option<String>,
    #[serde(default)]
    pub tier_type: String,
    #[serde(default)]
    pub capacity: Capacity,
    #[serde(default)]
    pub waste_risk: String,
    #[serde(default)]
    pub routing_priority: i64,
    #[serde(default)]
    pub unavailable: bool,
    #[serde(default)]
    pub unavailable_reason: Option<String>,
    #[serde(default)]
    pub info_only: bool,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CardWindow {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub hours: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CardSpec {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub palette: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default = "default_true")]
    pub shown: bool,
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub windows: Vec<CardWindow>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct StatusGroup {
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub providers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Summary {
    #[serde(default)]
    pub available: StatusGroup,
    #[serde(default)]
    pub backup: StatusGroup,
    #[serde(default)]
    pub critical: StatusGroup,
    #[serde(default)]
    pub high: StatusGroup,
    #[serde(default)]
    pub exhausted: StatusGroup,
    #[serde(default)]
    pub unavailable: StatusGroup,
    #[serde(default)]
    pub metered: StatusGroup,
    #[serde(default)]
    pub top_recommendation: Option<Bucket>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AlertItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct QuotaState {
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub buckets: Vec<Bucket>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DashboardResponse {
    #[serde(default)]
    pub state: QuotaState,
    #[serde(default)]
    pub summary: Summary,
    #[serde(default)]
    pub cards: Vec<CardSpec>,
    #[serde(default)]
    pub alerts: Vec<AlertItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Unavailable,
    Cooldown,
    Metered,
    Info,
    Critical,
    High,
    Moderate,
    Low,
    None,
}

#[derive(Debug, Clone)]
pub struct CardRow {
    pub bucket: Bucket,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct CardGroup {
    pub key: String,
    pub provider: String,
    pub account: Option<String>,
    pub title: String,
    pub sort_label: String,
    pub palette: String,
    pub console_url: Option<String>,
    pub rows: Vec<CardRow>,
}

pub fn status_kind(_b: &Bucket) -> StatusKind { unimplemented!() }
pub fn status_label(_s: StatusKind) -> &'static str { unimplemented!() }
pub fn status_rgb(_s: StatusKind) -> [u8; 3] { unimplemented!() }
pub fn bar_rgb(_used_pct: f64) -> [u8; 3] { unimplemented!() }
pub fn palette_rgb(_name: &str) -> [u8; 3] { unimplemented!() }
pub fn classify_window(_spec: Option<&CardSpec>, _b: &Bucket) -> &'static str { unimplemented!() }
pub fn window_label(_spec: Option<&CardSpec>, _b: &Bucket) -> String { unimplemented!() }
pub fn build_groups(_cards: &[CardSpec], _buckets: &[Bucket]) -> Vec<CardGroup> { unimplemented!() }
pub fn format_usd(_n: f64) -> String { unimplemented!() }
pub fn trim_num(_n: f64) -> String { unimplemented!() }
pub fn row_value_text(_b: &Bucket) -> String { unimplemented!() }
pub fn row_note(_b: &Bucket) -> Option<String> { unimplemented!() }
pub fn reset_seconds(_cap: &Capacity, _now_epoch: i64) -> i64 { unimplemented!() }
pub fn format_duration(_seconds: i64) -> String { unimplemented!() }
pub fn format_reset_label(_cap: &Capacity, _now_epoch: i64) -> String { unimplemented!() }

pub fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
pub fn fixture_json() -> &'static str {
    r##"{
  "state": {
    "generated_at": "2026-01-02T03:00:00Z",
    "source": "real",
    "buckets": [
      {"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","window_label":"scraper label","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}},
      {"model_id":"claude-weekly","provider":"claude","display_name":"Claude weekly","tier_type":"periodic_fixed","waste_risk":"LOW","routing_priority":20,"capacity":{"used_pct":50,"reset_in_seconds":86400}},
      {"model_id":"claude-backup","provider":"claude","display_name":"Claude extra","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0,"balance_usd":12.34,"backup_enabled":true}},
      {"model_id":"gemini-5h","provider":"gemini","account":"a@example.com","display_name":"Gemini 5h","tier_type":"rolling_window","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":100}},
      {"model_id":"gemini-weekly","provider":"gemini","account":"a@example.com","display_name":"Gemini weekly","tier_type":"periodic_fixed","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":100,"reset_in_seconds":5000}},
      {"model_id":"hidden-1","provider":"hidden-tool","display_name":"Hidden row","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0}},
      {"model_id":"orphan-1","provider":"orphan","display_name":"Orphan win","tier_type":"metered","unavailable":true,"unavailable_reason":"no credential","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":0}}
    ]
  },
  "cards": [
    {"id":"claude","label":"Claude","palette":"orange","order":10,"url":"https://claude.ai","windows":[{"id":"claude-5h","label":"5h session","kind":"five_hour","hours":5},{"id":"claude-weekly","label":"Weekly","kind":"weekly","hours":168},{"id":"claude-backup","label":"Extra usage","kind":"metered","hours":0,"display":"currency"}]},
    {"id":"gemini","label":"Gemini","palette":"blue","order":20,"url":"https://gemini.google.com","windows":[{"id":"gemini-5h","label":"5h","kind":"five_hour","hours":5},{"id":"gemini-weekly","label":"Weekly","kind":"weekly","hours":168}]},
    {"id":"hidden-tool","label":"Hidden","palette":"zinc","shown":false,"windows":[]}
  ],
  "summary": {
    "available":{"count":1,"providers":["claude"]},
    "critical":{"count":0,"providers":[]},
    "unavailable":{"count":0,"providers":[]},
    "top_recommendation":{"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}}
  },
  "alerts": [{"id":"threshold:claude-weekly","kind":"threshold","provider":"claude","message":"Claude weekly at 50%"}]
}"##
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_fixture() -> DashboardResponse {
        serde_json::from_str(fixture_json()).expect("fixture parses")
    }

    fn mk_bucket(model_id: &str, provider: &str) -> Bucket {
        Bucket {
            model_id: model_id.into(),
            provider: provider.into(),
            account: None,
            display_name: model_id.into(),
            window_label: None,
            tier_type: "periodic_fixed".into(),
            capacity: Capacity::default(),
            waste_risk: "MODERATE".into(),
            routing_priority: 10,
            unavailable: false,
            unavailable_reason: None,
            info_only: false,
            notes: None,
        }
    }

    #[test]
    fn fixture_groups_visibility_suppression_and_order() {
        let d = parse_fixture();
        assert_eq!(d.summary.available.count, 1);
        assert_eq!(d.alerts.len(), 1);
        assert_eq!(d.summary.top_recommendation.as_ref().unwrap().model_id, "claude-5h");
        let groups = build_groups(&d.cards, &d.state.buckets);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].title, "Claude");
        assert_eq!(groups[0].console_url.as_deref(), Some("https://claude.ai"));
        assert_eq!(groups[0].rows.len(), 3);
        assert_eq!(groups[0].rows[0].bucket.model_id, "claude-5h");
        assert_eq!(groups[0].rows[0].label, "5h session");
        assert_eq!(groups[0].rows[1].bucket.model_id, "claude-weekly");
        assert_eq!(groups[0].rows[1].label, "Weekly");
        assert_eq!(groups[0].rows[2].bucket.model_id, "claude-backup");
        assert_eq!(groups[1].provider, "gemini");
        assert_eq!(groups[1].account.as_deref(), Some("a@example.com"));
        assert_eq!(groups[1].title, "Gemini · a@example.com");
        assert_eq!(groups[1].rows.len(), 1);
        assert_eq!(groups[1].rows[0].bucket.model_id, "gemini-weekly");
        assert_eq!(groups[2].provider, "orphan");
        assert_eq!(groups[2].title, "orphan");
        assert_eq!(groups[2].console_url, None);
        assert_eq!(groups[2].rows.len(), 1);
        assert_eq!(status_kind(&groups[2].rows[0].bucket), StatusKind::Unavailable);
        assert_eq!(row_value_text(&groups[2].rows[0].bucket), "no credential");
    }

    #[test]
    fn status_precedence_and_labels() {
        let mut b = mk_bucket("x-5h", "x");
        assert_eq!(status_kind(&b), StatusKind::Moderate);
        assert_eq!(status_label(status_kind(&b)), "MODERATE");
        b.waste_risk = "CRITICAL".into();
        assert_eq!(status_label(status_kind(&b)), "CRITICAL");
        b.tier_type = "metered".into();
        assert_eq!(status_kind(&b), StatusKind::Metered);
        assert_eq!(status_label(status_kind(&b)), "METERED");
        b.info_only = true;
        assert_eq!(status_kind(&b), StatusKind::Info);
        assert_eq!(status_label(status_kind(&b)), "INFO");
        b.info_only = false;
        b.tier_type = "periodic_fixed".into();
        b.routing_priority = 999;
        assert_eq!(status_kind(&b), StatusKind::Cooldown);
        assert_eq!(status_label(status_kind(&b)), "COOLDOWN");
        b.unavailable = true;
        assert_eq!(status_kind(&b), StatusKind::Unavailable);
        assert_eq!(status_label(status_kind(&b)), "UNAVAILABLE");
        let mut n = mk_bucket("n", "n");
        n.waste_risk = "SOMETHING_NEW".into();
        assert_eq!(status_kind(&n), StatusKind::None);
        assert_eq!(status_label(status_kind(&n)), "NONE");
    }

    #[test]
    fn colors_and_palette_fallback() {
        assert_eq!(bar_rgb(95.0), [220, 38, 38]);
        assert_eq!(bar_rgb(80.0), [249, 115, 22]);
        assert_eq!(bar_rgb(60.0), [245, 158, 11]);
        assert_eq!(bar_rgb(40.0), [14, 165, 233]);
        assert_eq!(bar_rgb(20.0), [16, 185, 129]);
        assert_eq!(bar_rgb(0.0), [52, 211, 153]);
        assert_eq!(palette_rgb("orange"), [253, 186, 116]);
        assert_eq!(palette_rgb("blue"), [147, 197, 253]);
        assert_eq!(palette_rgb("not-a-palette"), [212, 212, 216]);
        assert_eq!(status_rgb(StatusKind::Critical), [245, 158, 11]);
        assert_eq!(status_rgb(StatusKind::Cooldown), [239, 68, 68]);
    }

    #[test]
    fn classify_fallback_and_value_text_rules() {
        let mut b = mk_bucket("foo-5h", "foo");
        assert_eq!(classify_window(None, &b), "five_hour");
        assert_eq!(window_label(None, &b), "foo-5h");
        b.window_label = Some("custom".into());
        assert_eq!(window_label(None, &b), "custom");

        let mut info = mk_bucket("p", "perplexity");
        info.tier_type = "metered".into();
        info.info_only = true;
        info.notes = Some("ready".into());
        info.capacity.balance_count = Some(25.0);
        info.capacity.balance_unit_label = Some("queries".into());
        assert_eq!(row_value_text(&info), "25 queries");
        assert_eq!(row_note(&info).as_deref(), Some("ready"));
        info.capacity.balance_count = None;
        assert_eq!(row_value_text(&info), "ready");
        assert_eq!(row_note(&info), None);

        let mut m = mk_bucket("m", "m");
        m.tier_type = "metered".into();
        m.capacity.balance_usd = Some(12.34);
        assert_eq!(row_value_text(&m), "$12.34");
        assert_eq!(format_usd(0.0), "$0.00");
        assert_eq!(format_usd(0.005), "$0.0050");
        m.capacity.balance_usd = None;
        m.capacity.balance_credits = Some(100.0);
        assert_eq!(row_value_text(&m), "100 credits");
        m.capacity.balance_credits = None;
        m.capacity.spend_usd = Some(3.5);
        assert_eq!(row_value_text(&m), "$3.50 spend");
        assert_eq!(trim_num(20.0), "20");
        assert_eq!(trim_num(20.25), "20.2");
    }

    #[test]
    fn reset_countdown_unknown_and_rfc3339_offset() {
        assert_eq!(format_duration(0), "now");
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(600), "10m");
        assert_eq!(format_duration(3661), "1h 1m");
        assert_eq!(format_duration(90000), "1d 1h");

        let mut c = Capacity { reset_in_seconds: 10, ..Default::default() };
        assert_eq!(format_reset_label(&c, 0), "10s");
        c.reset_unknown = Some(true);
        assert_eq!(format_reset_label(&c, 0), "unknown");
        c.reset_unknown = Some(false);
        c.resets_at = Some("2026-01-02T03:04:05Z".into());
        assert_eq!(reset_seconds(&c, 1_767_323_045 - 3661), 3661);
        assert_eq!(format_reset_label(&c, 1_767_323_045 - 3661), "1h 1m");
        c.resets_at = Some("2026-01-02T05:04:05+02:00".into());
        assert_eq!(reset_seconds(&c, 1_767_323_045 - 3661), 3661);
        c.resets_at = Some("not-a-date".into());
        assert_eq!(reset_seconds(&c, 0), 10);
    }
}
```

Note `serde` default on `CardWindow.hours` is `Option<f64>`; fixture `"hours":0` deserializes to `Some(0.0)` — expected above.

- [ ] **Step 2: Run tests and verify they fail**

Run: `cargo test --manifest-path native/egui/Cargo.toml`
Expected: compile succeeds and the 5 `model::tests::*` tests FAIL with panic `not implemented` (Task 1 stubs panic via `unimplemented!()`). First run downloads/compiles crates and creates `native/egui/Cargo.lock` — keep `Cargo.lock` (commit it in Step 5).

- [ ] **Step 3: Implement the model functions**

Replace the 16 stub function bodies in `native/egui/src/model.rs` (everything from `pub fn status_kind` down to `format_reset_label`, leaving `now_epoch` and `mod tests` untouched) with:

```rust
pub fn status_kind(b: &Bucket) -> StatusKind {
    if b.unavailable {
        StatusKind::Unavailable
    } else if b.info_only {
        StatusKind::Info
    } else if b.routing_priority == EXHAUSTED_PRIORITY {
        StatusKind::Cooldown
    } else if b.tier_type == "metered" {
        StatusKind::Metered
    } else {
        match b.waste_risk.as_str() {
            "CRITICAL" => StatusKind::Critical,
            "HIGH" => StatusKind::High,
            "MODERATE" => StatusKind::Moderate,
            "LOW" => StatusKind::Low,
            _ => StatusKind::None,
        }
    }
}

pub fn status_label(s: StatusKind) -> &'static str {
    match s {
        StatusKind::Unavailable => "UNAVAILABLE",
        StatusKind::Cooldown => "COOLDOWN",
        StatusKind::Metered => "METERED",
        StatusKind::Info => "INFO",
        StatusKind::Critical => "CRITICAL",
        StatusKind::High => "HIGH",
        StatusKind::Moderate => "MODERATE",
        StatusKind::Low => "LOW",
        StatusKind::None => "NONE",
    }
}

fn hex3(h: u32) -> [u8; 3] {
    [((h >> 16) & 255) as u8, ((h >> 8) & 255) as u8, (h & 255) as u8]
}

pub fn status_rgb(s: StatusKind) -> [u8; 3] {
    match s {
        StatusKind::Unavailable => [113, 113, 122],
        StatusKind::Cooldown => [239, 68, 68],
        StatusKind::Metered => [59, 130, 246],
        StatusKind::Info => [161, 161, 170],
        StatusKind::Critical => [245, 158, 11],
        StatusKind::High => [249, 115, 22],
        StatusKind::Moderate => [16, 185, 129],
        StatusKind::Low => [34, 197, 94],
        StatusKind::None => [161, 161, 170],
    }
}

pub fn bar_rgb(used_pct: f64) -> [u8; 3] {
    if used_pct >= 95.0 {
        hex3(0xdc2626)
    } else if used_pct >= 80.0 {
        hex3(0xf97316)
    } else if used_pct >= 60.0 {
        hex3(0xf59e0b)
    } else if used_pct >= 40.0 {
        hex3(0x0ea5e9)
    } else if used_pct >= 20.0 {
        hex3(0x10b981)
    } else {
        hex3(0x34d399)
    }
}

pub fn palette_rgb(name: &str) -> [u8; 3] {
    let h = match name {
        "orange" => 0xfdba74,
        "emerald" => 0x6ee7b7,
        "indigo" => 0xa5b4fc,
        "sky" => 0x7dd3fc,
        "fuchsia" => 0xf0abfc,
        "blue" => 0x93c5fd,
        "teal" => 0x5eead4,
        "violet" => 0xc4b5fd,
        "rose" => 0xfda4af,
        "amber" => 0xfcd34d,
        _ => 0xd4d4d8,
    };
    hex3(h)
}

fn spec_window<'a>(spec: Option<&'a CardSpec>, b: &Bucket) -> Option<&'a CardWindow> {
    spec?.windows.iter().find(|w| w.id == b.model_id)
}

pub fn classify_window(spec: Option<&CardSpec>, b: &Bucket) -> &'static str {
    if let Some(w) = spec_window(spec, b) {
        match w.kind.as_str() {
            "five_hour" => return "five_hour",
            "weekly" => return "weekly",
            "daily" => return "daily",
            "monthly" => return "monthly",
            "metered" => return "metered",
            "other" => return "other",
            _ => {}
        }
    }
    let hours = spec_window(spec, b)
        .and_then(|w| w.hours)
        .or(b.capacity.limit_window_hours);
    let label = format!(
        "{} {}",
        b.window_label.as_deref().unwrap_or(""),
        b.display_name
    )
    .to_lowercase();
    if hours == Some(5.0)
        || b.model_id.ends_with("-5h")
        || label.contains("5h")
        || label.contains("5-hour")
        || label.contains("5 hour")
    {
        "five_hour"
    } else if hours == Some(168.0) || label.contains("weekly") {
        "weekly"
    } else if b.tier_type == "metered" {
        "metered"
    } else {
        "other"
    }
}

pub fn window_label(spec: Option<&CardSpec>, b: &Bucket) -> String {
    if let Some(w) = spec_window(spec, b) {
        if !w.label.is_empty() {
            return w.label.clone();
        }
    }
    b.window_label
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if !b.display_name.is_empty() {
                b.display_name.clone()
            } else {
                b.model_id.clone()
            }
        })
}

fn is_suppressed(spec: Option<&CardSpec>, b: &Bucket, group: &[Bucket]) -> bool {
    if b.unavailable || classify_window(spec, b) != "five_hour" || b.capacity.used_pct > 0.0 {
        return false;
    }
    group.iter().any(|o| {
        o.provider == b.provider
            && o.account == b.account
            && classify_window(spec, o) == "weekly"
            && o.capacity.used_pct >= 100.0
    })
}

fn order_key(spec: Option<&CardSpec>, b: &Bucket) -> (usize, u8, i64) {
    let windows = spec.map(|s| s.windows.as_slice()).unwrap_or(&[]);
    let oa = windows
        .iter()
        .position(|w| w.id == b.model_id)
        .unwrap_or(windows.len());
    let am = if b.tier_type == "metered" { 1u8 } else { 0u8 };
    let hours = spec_window(spec, b)
        .and_then(|w| w.hours)
        .or(b.capacity.limit_window_hours)
        .unwrap_or(999.0);
    // 1000x preserves 1-decimal hour precision while fitting an integer sort tuple.
    (oa, am, (hours * 1000.0).round() as i64)
}

pub fn build_groups(cards: &[CardSpec], buckets: &[Bucket]) -> Vec<CardGroup> {
    let card_by_id: HashMap<&str, &CardSpec> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let hidden: HashSet<&str> = cards
        .iter()
        .filter(|c| !c.shown)
        .map(|c| c.id.as_str())
        .collect();

    let mut raw: BTreeMap<String, Vec<Bucket>> = BTreeMap::new();
    for b in buckets {
        if hidden.contains(b.provider.as_str()) {
            continue;
        }
        let key = format!("{}:{}", b.provider, b.account.as_deref().unwrap_or(""));
        raw.entry(key).or_default().push(b.clone());
    }

    let mut out: Vec<CardGroup> = Vec::with_capacity(raw.len());
    for (key, group_rows) in raw {
        let first = &group_rows[0];
        let provider = first.provider.clone();
        let account = first.account.clone();
        let spec = card_by_id.get(provider.as_str()).copied();
        let base_label = match spec {
            Some(c) if !c.label.is_empty() => c.label.clone(),
            _ => provider.clone(),
        };
        let title = match &account {
            Some(a) if !a.is_empty() => format!("{base_label} · {a}"),
            _ => base_label.clone(),
        };
        let mut sorted: Vec<&Bucket> = group_rows
            .iter()
            .filter(|b| !is_suppressed(spec, b, &group_rows))
            .collect();
        sorted.sort_by(|a, b| {
            order_key(spec, a)
                .cmp(&order_key(spec, b))
                .then_with(|| {
                    b.capacity
                        .used_pct
                        .partial_cmp(&a.capacity.used_pct)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        let rows = sorted
            .into_iter()
            .map(|b| CardRow {
                label: window_label(spec, b),
                bucket: b.clone(),
            })
            .collect();
        out.push(CardGroup {
            key,
            provider: provider.clone(),
            account,
            title,
            sort_label: base_label,
            palette: spec
                .map(|c| c.palette.clone())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| "zinc".into()),
            console_url: spec
                .and_then(|c| c.url.clone().or_else(|| c.website.clone()))
                .filter(|u| !u.is_empty()),
            rows,
        });
    }
    out.sort_by(|a, b| a.sort_label.cmp(&b.sort_label).then_with(|| a.account.cmp(&b.account)));
    out
}

pub fn trim_num(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    if (n - n.round()).abs() < 1e-6 {
        format!("{}", n.round() as i64)
    } else {
        format!("{:.1}", n)
    }
}

pub fn format_usd(n: f64) -> String {
    if n == 0.0 {
        "$0.00".into()
    } else if n < 0.01 {
        format!("${n:.4}")
    } else {
        format!("${n:.2}")
    }
}

pub fn row_value_text(b: &Bucket) -> String {
    if b.unavailable {
        return b
            .unavailable_reason
            .clone()
            .or_else(|| b.notes.clone())
            .unwrap_or_else(|| "unavailable".into());
    }
    if b.info_only {
        if let Some(n) = b.capacity.balance_count {
            let unit = b.capacity.balance_unit_label.as_deref().unwrap_or("");
            return format!("{} {}", trim_num(n), unit).trim_end().to_string();
        }
        return b.notes.clone().unwrap_or_else(|| "info".into());
    }
    if b.tier_type == "metered" {
        if let Some(usd) = b.capacity.balance_usd {
            return format_usd(usd);
        }
        if let Some(cr) = b.capacity.balance_credits {
            return format!("{} credits", trim_num(cr));
        }
        if let Some(sp) = b.capacity.spend_usd {
            return format!("{} spend", format_usd(sp));
        }
    }
    format!("{}% used", trim_num(b.capacity.used_pct))
}

pub fn row_note(b: &Bucket) -> Option<String> {
    let skip = (b.unavailable && b.unavailable_reason.is_none())
        || (b.info_only && b.capacity.balance_count.is_none());
    if skip {
        return None;
    }
    b.notes.clone().filter(|s| !s.trim().is_empty())
}

pub fn reset_seconds(cap: &Capacity, now_epoch: i64) -> i64 {
    if let Some(r) = &cap.resets_at {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(r) {
            return (dt.timestamp() - now_epoch).max(0);
        }
    }
    cap.reset_in_seconds
}

pub fn format_duration(seconds: i64) -> String {
    if seconds <= 0 {
        return "now".into();
    }
    let s = seconds;
    let d = s / 86_400;
    let h = (s % 86_400) / 3_600;
    let m = (s % 3_600) / 60;
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{s}s")
    }
}

pub fn format_reset_label(cap: &Capacity, now_epoch: i64) -> String {
    if cap.reset_unknown.unwrap_or(false) {
        "unknown".into()
    } else {
        format_duration(reset_seconds(cap, now_epoch))
    }
}
```

Clean up the now-unused `HashMap, HashSet` warning only if needed (they ARE used in `build_groups` — keep both imports at top of `model.rs`).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --manifest-path native/egui/Cargo.toml`
Expected: `test result: ok. 5 passed; 0 failed` (5 unit tests in lib, 0 in bin; doc tests 0).

- [ ] **Step 5: Commit**

```bash
git checkout -b feat/native-egui 2>/dev/null || git checkout feat/native-egui
git add native/egui/Cargo.toml native/egui/Cargo.lock native/egui/.gitignore native/egui/src/lib.rs native/egui/src/model.rs native/egui/src/service.rs native/egui/src/client.rs native/egui/src/main.rs
git commit -m "feat(native): add egui crate scaffold and pure quota display model"
```

---

### Task 2: Service discovery, detached spawning and link helpers (`service.rs`)

**Files:**
- Modify: `native/egui/src/service.rs` (replace Task 1 stub completely)

**Interfaces:**
- Consumes: `url` crate (from `Cargo.toml`), `crate` nothing from `model` (self-contained).
- Produces: `current_os`, `now_ms`, `validate_base_url`, `find_repo_root`, `node_program`, `should_spawn`, `browser_command`, `spawn_service_detached`, `open_url_detached`, `resolve_node_program` with exact signatures listed in `## Cross-Task Interface Summary` (Task 3 and Task 4 call them).

- [ ] **Step 1: Write failing tests for pure service helpers**

Replace `native/egui/src/service.rs` with the `use` lines, stub functions (`unimplemented!()` for pure fns and `Err(std::io::Error::other("stub"))` / `false` for process fns) and the test module below. Note `std::io::Error::other` requires Rust >= 1.74 (any current stable rustup works).

```rust
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn current_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn validate_base_url(_raw: &str) -> Result<String, String> { unimplemented!() }
pub fn find_repo_root(_explicit: Option<&str>, _cwd: &Path, _exe: &Path, _is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf> { unimplemented!() }
pub fn node_program(_os: &str, _env_node: Option<&str>, _program_files: Option<&str>, _is_file: &dyn Fn(&Path) -> bool) -> String { unimplemented!() }
pub fn should_spawn(_healthy: bool, _last_spawn_ms: Option<u64>, _now_ms: u64) -> bool { unimplemented!() }
pub fn browser_command(_os: &str, _url: &str) -> Option<Vec<String>> { unimplemented!() }

pub fn spawn_service_detached(root: &Path, node_bin: &str) -> std::io::Result<()> {
    spawn_detached(node_bin, &["scripts/service.mjs"], Some(root))
}

pub fn open_url_detached(url: &str) -> bool {
    let Some(argv) = browser_command(current_os(), url) else { return false; };
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    spawn_detached(refs[0], &refs[1..], None).is_ok()
}

pub fn resolve_node_program() -> String {
    node_program(
        current_os(),
        std::env::var("LLMQUOTA_NODE").ok().as_deref(),
        std::env::var("ProgramFiles").ok().as_deref(),
        &|p: &Path| p.is_file(),
    )
}

fn reap_in_thread(mut child: Child) {
    thread::spawn(move || {
        let _ = child.wait();
    });
}

fn spawn_detached(program: &str, args: &[&str], cwd: Option<&Path>) -> std::io::Result<()> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let child = cmd.spawn()?;
    reap_in_thread(child);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn fake_fs(paths: &[&str]) -> impl Fn(&Path) -> bool {
        let set: HashSet<PathBuf> = paths.iter().map(PathBuf::from).collect();
        move |p: &Path| set.contains(p)
    }

    #[test]
    fn base_url_accepts_only_loopback_http() {
        assert_eq!(validate_base_url("http://127.0.0.1:8787").unwrap(), "http://127.0.0.1:8787");
        assert_eq!(validate_base_url(" http://127.0.0.1:8787/ ").unwrap(), "http://127.0.0.1:8787");
        assert_eq!(validate_base_url("http://localhost").unwrap(), "http://localhost:8787");
        assert_eq!(validate_base_url("http://[::1]:8787").unwrap(), "http://[::1]:8787");
        assert!(validate_base_url("https://127.0.0.1:8787").is_err());
        assert!(validate_base_url("http://evil.example:8787").is_err());
        assert!(validate_base_url("http://user:pw@127.0.0.1:8787").is_err());
        assert!(validate_base_url("http://127.0.0.1:8787/api").is_err());
        assert!(validate_base_url("http://127.0.0.1:8787/?x=1").is_err());
    }

    #[test]
    fn repo_root_walks_up_and_honors_explicit() {
        let is_file = fake_fs(&[
            "/repo/scripts/service.mjs",
            "/repo/package.json",
            "/only-pkg/package.json",
        ]);
        assert_eq!(
            find_repo_root(None, Path::new("/repo/native/egui"), Path::new("/bin/app"), &is_file),
            Some(PathBuf::from("/repo"))
        );
        assert_eq!(
            find_repo_root(None, Path::new("/nowhere"), Path::new("/repo/target/release/llmquota-egui"), &is_file),
            Some(PathBuf::from("/repo"))
        );
        assert_eq!(
            find_repo_root(None, Path::new("/only-pkg/sub"), Path::new("/bin/app"), &is_file),
            None
        );
        assert_eq!(
            find_repo_root(Some("/only-pkg"), Path::new("/repo"), Path::new("/bin/app"), &is_file),
            None
        );
    }

    #[test]
    fn node_program_and_spawn_throttle() {
        let pf = if cfg!(windows) { "C:\\Program Files" } else { "/pf" };
        let expected_win = Path::new(pf).join("nodejs").join("node.exe");
        let expected_str = expected_win.to_string_lossy().into_owned();
        let is_win = |p: &Path| p == expected_win;
        let custom = Path::new("/custom").join("node-bin");
        assert_eq!(
            node_program("windows", custom.to_str(), Some(pf), &is_win),
            custom.to_string_lossy()
        );
        assert_eq!(node_program("windows", None, Some(pf), &is_win), expected_str);
        assert_eq!(node_program("windows", None, Some(pf), &|_| false), "node");
        assert_eq!(node_program("linux", None, None, &|_| true), "node");

        assert!(!should_spawn(true, None, 100_000));
        assert!(should_spawn(false, None, 0));
        assert!(!should_spawn(false, Some(1_000), 15_999));
        assert!(should_spawn(false, Some(1_000), 16_000));
    }

    #[test]
    fn browser_command_blocks_non_http_urls() {
        assert_eq!(browser_command("linux", "javascript:alert(1)"), None);
        assert_eq!(browser_command("windows", "file:///C:/Windows/win.ini"), None);
        assert_eq!(browser_command("linux", "not a url"), None);
        assert_eq!(
            browser_command("windows", "https://claude.ai").unwrap(),
            vec!["rundll32", "url.dll,FileProtocolHandler", "https://claude.ai"]
        );
        assert_eq!(browser_command("macos", "https://claude.ai").unwrap(), vec!["open", "https://claude.ai"]);
        assert_eq!(browser_command("linux", "https://claude.ai").unwrap(), vec!["xdg-open", "https://claude.ai"]);
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --manifest-path native/egui/Cargo.toml service::tests`
Expected: 4 `service::tests::*` tests FAIL with `not implemented` (the 5 model tests are filtered out or pass if run together).

- [ ] **Step 3: Implement `validate_base_url`, `find_repo_root`, `node_program`, `should_spawn`, `browser_command`**

Replace only those 5 `unimplemented!()` functions in `native/egui/src/service.rs` with:

```rust
pub fn validate_base_url(raw: &str) -> Result<String, String> {
    let u = url::Url::parse(raw.trim()).map_err(|_| "base URL must be http:// on loopback".to_string())?;
    if u.scheme() != "http" {
        return Err("base URL must use http://".into());
    }
    let host = u.host_str().unwrap_or("").trim_matches(['[', ']']);
    if !matches!(host, "127.0.0.1" | "localhost" | "::1") {
        return Err("base URL host must be 127.0.0.1, localhost or [::1]".into());
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("base URL must not contain credentials".into());
    }
    if u.query().is_some() || u.fragment().is_some() {
        return Err("base URL must not contain query or fragment".into());
    }
    let path = u.path();
    if path != "/" && !path.is_empty() {
        return Err("base URL must not include a path".into());
    }
    let port = u.port().unwrap_or(8787);
    let host_fmt = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    Ok(format!("http://{host_fmt}:{port}"))
}

fn has_service(dir: &Path, is_file: &dyn Fn(&Path) -> bool) -> bool {
    is_file(&dir.join("scripts/service.mjs")) && is_file(&dir.join("package.json"))
}

pub fn find_repo_root(
    explicit: Option<&str>,
    cwd: &Path,
    exe: &Path,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        return if has_service(&p, is_file) { Some(p) } else { None };
    }
    for start in [cwd, exe.parent().unwrap_or(exe)] {
        for dir in start.ancestors() {
            if has_service(dir, is_file) {
                return Some(dir.to_path_buf());
            }
        }
    }
    None
}

pub fn node_program(
    os: &str,
    env_node: Option<&str>,
    program_files: Option<&str>,
    is_file: &dyn Fn(&Path) -> bool,
) -> String {
    if let Some(n) = env_node.map(str::trim).filter(|s| !s.is_empty()) {
        return n.to_string();
    }
    if os == "windows" {
        if let Some(pf) = program_files.map(str::trim).filter(|s| !s.is_empty()) {
            let candidate = Path::new(pf).join("nodejs").join("node.exe");
            if is_file(&candidate) {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    "node".to_string()
}

pub fn should_spawn(healthy: bool, last_spawn_ms: Option<u64>, now_ms: u64) -> bool {
    if healthy {
        return false;
    }
    match last_spawn_ms {
        None => true,
        Some(t) => now_ms.saturating_sub(t) >= 15_000,
    }
}

pub fn browser_command(os: &str, url: &str) -> Option<Vec<String>> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    if parsed.host_str().is_none() {
        return None;
    }
    let args: Vec<String> = match os {
        "windows" => vec!["rundll32".into(), "url.dll,FileProtocolHandler".into(), url.to_string()],
        "macos" => vec!["open".into(), url.to_string()],
        _ => vec!["xdg-open".into(), url.to_string()],
    };
    Some(args)
}
```

Note: `reap_in_thread` and `spawn_detached` are already fully implemented above and reused by `open_url_detached` and `spawn_service_detached` — Task 2 only fills the 5 pure functions and leaves process-spawning code untouched.

- [ ] **Step 4: Run full test suite to verify pass**

Run: `cargo test --manifest-path native/egui/Cargo.toml`
Expected: 9 unit tests pass (`5 passed` in model + `4 passed` in service), 0 failed, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add native/egui/src/service.rs
git commit -m "feat(native): add service discovery, detached launcher and URL guards"
```

---

### Task 3: Loopback HTTP transport, pure response classifiers and background worker (`client.rs`)

**Files:**
- Modify: `native/egui/src/client.rs` (replace Task 1 stub completely)

**Interfaces:**
- Consumes: `crate::model::DashboardResponse` and `crate::service::{should_spawn, spawn_service_detached, now_ms, resolve_node_program}`.
- Produces:
  - `pub enum PollOutcome { Ready(DashboardResponse), StatePending, Offline }` + `pub fn classify_quota_response(status: u16, body: &str) -> PollOutcome`
  - `pub fn format_refresh_result(status: u16, retry_after: Option<&str>) -> String`
  - `pub enum Command { FetchNow, RefreshCard(String), RetryService }`
  - `pub enum WorkerEvent { Status { text: String, ready: bool }, Snapshot(Box<DashboardResponse>), ActionDone { card_id: Option<String>, message: String } }`
  - `pub struct WorkerHandle { pub tx: mpsc::Sender<Command>, pub rx: mpsc::Receiver<WorkerEvent> }`
  - `pub fn spawn_worker(base_url: String, repo_root: Option<PathBuf>, repo_error: Option<String>) -> WorkerHandle`

Protocol design notes (apply exactly):
- Poll `/api/quota-state?format=json` only (doubles as liveness + data read; avoids extra `state.json` Zod-parse load from `/api/health`). Poll interval: 15s on HTTP 200 valid JSON, 3s on HTTP 503 (`StatePending`), 2s on transport failure / HTTP non-200.
- Auto-spawn `scripts/service.mjs` ONLY when `code == 0` (transport/connection failure — port not accepting HTTP). Never spawn on HTTP 503 (server is already running; scraper is finishing first tick or `state.json` is momentarily invalid) or HTTP 500. Rate limit auto-spawn with `service::should_spawn` (15s cooldown, reset on a successful `Snapshot` or explicit `RetryService` command).
- Cache write token in `token: Option<String>` in worker thread memory ONLY. Fetch `/api/session` lazily on first `RefreshCard`. Never print token or response error bodies (`ureq` errors map to fixed strings / numeric HTTP status / `Retry-After` header only). Never set `Origin` header. Use `redirects(0)` on `AgentBuilder` so a redirect cannot forward `Authorization` elsewhere.
- Reuse one `ureq::Agent` on the worker thread (connection keep-alive). All network calls run on that single background thread. UI thread never touches `ureq`.

- [ ] **Step 1: Write `client.rs` with failing classifier tests and full worker code (classifiers stubbed with `unimplemented!()`)**

Replace `native/egui/src/client.rs` with:

```rust
use crate::model::DashboardResponse;
use crate::service::{now_ms, resolve_node_program, should_spawn, spawn_service_detached};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum PollOutcome {
    Ready(DashboardResponse),
    StatePending,
    Offline,
}

pub fn classify_quota_response(_status: u16, _body: &str) -> PollOutcome {
    unimplemented!()
}

pub fn format_refresh_result(_status: u16, _retry_after: Option<&str>) -> String {
    unimplemented!()
}

#[derive(Debug)]
pub enum Command {
    FetchNow,
    RefreshCard(String),
    RetryService,
}

#[derive(Debug)]
pub enum WorkerEvent {
    Status { text: String, ready: bool },
    Snapshot(Box<DashboardResponse>),
    ActionDone { card_id: Option<String>, message: String },
}

pub struct WorkerHandle {
    pub tx: mpsc::Sender<Command>,
    pub rx: mpsc::Receiver<WorkerEvent>,
}

pub fn spawn_worker(base_url: String, repo_root: Option<PathBuf>, repo_error: Option<String>) -> WorkerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
    let (ev_tx, ev_rx) = mpsc::channel::<WorkerEvent>();
    thread::spawn(move || run_loop(base_url, repo_root, repo_error, cmd_rx, ev_tx));
    WorkerHandle { tx: cmd_tx, rx: ev_rx }
}

fn get_text(agent: &ureq::Agent, url: &str) -> (u16, String) {
    match agent.get(url).set("Accept", "application/json").call() {
        Ok(res) => {
            let code = res.status();
            let body = res.into_string().unwrap_or_default();
            (code, body)
        }
        Err(ureq::Error::Status(code, res)) => {
            let body = res.into_string().unwrap_or_default();
            (code, body)
        }
        Err(ureq::Error::Transport(_)) => (0, String::new()),
    }
}

fn fetch_token(agent: &ureq::Agent, base: &str) -> Option<String> {
    let (code, body) = get_text(agent, &format!("{base}/api/session"));
    if code != 200 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    v.get("token")
        .and_then(|t| t.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn post_refresh_once(agent: &ureq::Agent, base: &str, token: &str, card_id: &str) -> (u16, Option<String>) {
    let url = format!("{base}/api/cards/{card_id}/refresh");
    let res = agent
        .post(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .send_string("{}");
    match res {
        Ok(r) => (r.status(), None),
        Err(ureq::Error::Status(code, r)) => (code, r.header("retry-after").map(str::to_owned)),
        Err(ureq::Error::Transport(_)) => (0, None),
    }
}

fn do_refresh_card(agent: &ureq::Agent, base: &str, token_cache: &mut Option<String>, card_id: &str) -> String {
    if token_cache.is_none() {
        *token_cache = fetch_token(agent, base);
    }
    let Some(first_token) = token_cache.clone() else {
        return format!("{card_id}: could not read /api/session token");
    };
    let (mut code, mut retry) = post_refresh_once(agent, base, &first_token, card_id);
    if code == 401 {
        *token_cache = fetch_token(agent, base);
        if let Some(t2) = token_cache.clone() {
            let (c2, r2) = post_refresh_once(agent, base, &t2, card_id);
            code = c2;
            retry = r2;
        }
    }
    format!("{card_id}: {}", format_refresh_result(code, retry.as_deref()))
}

fn send_status(
    ev_tx: &mpsc::Sender<WorkerEvent>,
    last: &mut Option<String>,
    text: String,
    ready: bool,
) -> bool {
    if last.as_deref() != Some(text.as_str()) {
        *last = Some(text.clone());
        ev_tx.send(WorkerEvent::Status { text, ready }).is_ok()
    } else {
        true
    }
}

fn run_loop(
    base_url: String,
    repo_root: Option<PathBuf>,
    repo_error: Option<String>,
    cmd_rx: mpsc::Receiver<Command>,
    ev_tx: mpsc::Sender<WorkerEvent>,
) {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(15))
        .redirects(0)
        .build();
    let node_bin = resolve_node_program();
    let mut token: Option<String> = None;
    let mut last_spawn_ms: Option<u64> = None;
    let mut first_spawn_ms: Option<u64> = None;
    let mut next_poll = Instant::now();
    let mut last_status: Option<String> = None;

    loop {
        let wait = next_poll
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(250));
        match cmd_rx.recv_timeout(wait) {
            Ok(cmd) => {
                let mut batch = vec![cmd];
                for c in cmd_rx.try_iter() {
                    batch.push(c);
                }
                for c in batch {
                    match c {
                        Command::FetchNow => next_poll = Instant::now(),
                        Command::RetryService => {
                            last_spawn_ms = None;
                            next_poll = Instant::now();
                        }
                        Command::RefreshCard(id) => {
                            let msg = do_refresh_card(&agent, &base_url, &mut token, &id);
                            if ev_tx
                                .send(WorkerEvent::ActionDone { card_id: Some(id), message: msg })
                                .is_err()
                            {
                                return;
                            }
                            next_poll = Instant::now();
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if Instant::now() < next_poll {
            continue;
        }

        let (code, body) = get_text(&agent, &format!("{base_url}/api/quota-state?format=json"));
        let delay = match classify_quota_response(code, &body) {
            PollOutcome::Ready(d) => {
                last_spawn_ms = None;
                first_spawn_ms = None;
                if ev_tx.send(WorkerEvent::Snapshot(Box::new(d))).is_err() {
                    return;
                }
                if !send_status(&ev_tx, &mut last_status, format!("Connected ({base_url})"), true) {
                    return;
                }
                Duration::from_secs(15)
            }
            PollOutcome::StatePending => {
                if !send_status(
                    &ev_tx,
                    &mut last_status,
                    "API up - waiting for scraper first snapshot (state.json) ...".into(),
                    false,
                ) {
                    return;
                }
                Duration::from_secs(3)
            }
            PollOutcome::Offline => {
                let text = if code != 0 {
                    format!("API responded HTTP {code} - retrying")
                } else if should_spawn(false, last_spawn_ms, now_ms()) {
                    match &repo_root {
                        Some(root) => match spawn_service_detached(root, &node_bin) {
                            Ok(()) => {
                                let now = now_ms();
                                last_spawn_ms = Some(now);
                                if first_spawn_ms.is_none() {
                                    first_spawn_ms = Some(now);
                                }
                                format!("Started service.mjs in {}", root.display())
                            }
                            Err(e) => format!("Could not launch {node_bin} scripts/service.mjs: {e}"),
                        },
                        None => repo_error
                            .clone()
                            .unwrap_or_else(|| "API offline - repo root unknown (pass --repo-root or set LLMQUOTA_ROOT)".into()),
                    }
                } else {
                    let long_wait = first_spawn_ms
                        .map(|t| now_ms().saturating_sub(t) > 45_000)
                        .unwrap_or(false);
                    if long_wait {
                        "Service did not answer on :8787 after 45s - check data/service.log (port may be occupied)".into()
                    } else {
                        "Waiting for llmquota API on 127.0.0.1:8787 ...".into()
                    }
                };
                if !send_status(&ev_tx, &mut last_status, text, false) {
                    return;
                }
                Duration::from_secs(2)
            }
        };
        next_poll = Instant::now() + delay;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fixture_json;

    #[test]
    fn classify_quota_response_handles_all_states() {
        match classify_quota_response(200, fixture_json()) {
            PollOutcome::Ready(d) => {
                assert_eq!(d.state.buckets.len(), 7);
                assert_eq!(d.cards.len(), 3);
            }
            _ => panic!("expected Ready for 200 fixture"),
        }
        assert!(matches!(
            classify_quota_response(503, "{\"error\":\"state_unavailable\"}"),
            PollOutcome::StatePending
        ));
        assert!(matches!(classify_quota_response(200, "<html>bad</html>"), PollOutcome::Offline));
        assert!(matches!(classify_quota_response(500, "{}"), PollOutcome::Offline));
        match classify_quota_response(200, "{}") {
            PollOutcome::Ready(d) => assert_eq!(d.state.buckets.len(), 0),
            _ => panic!("empty object uses serde defaults"),
        }
    }

    #[test]
    fn refresh_result_messages_cover_rate_limit_and_errors() {
        assert_eq!(format_refresh_result(200, None), "refreshed");
        assert_eq!(
            format_refresh_result(429, Some("8")),
            "refresh rate limited - retry in 8s"
        );
        assert_eq!(
            format_refresh_result(429, Some("7.2")),
            "refresh rate limited - retry in 8s"
        );
        assert_eq!(
            format_refresh_result(429, None),
            "refresh rate limited - retry shortly"
        );
        assert_eq!(
            format_refresh_result(409, None),
            "refresh rejected: snapshot is mock data (HTTP 409)"
        );
        assert_eq!(format_refresh_result(0, None), "refresh failed - API unreachable");
        assert_eq!(format_refresh_result(403, None), "refresh failed (HTTP 403)");
    }

    #[test]
    fn offline_worker_emits_status_without_root_and_stops_on_drop() {
        // Port 1 on loopback refuses TCP immediately; repo_root None guarantees 0 process spawns.
        let handle = spawn_worker("http://127.0.0.1:1".into(), None, Some("no root configured".into()));
        let mut got_status = false;
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            if let Ok(ev) = handle.rx.recv_timeout(Duration::from_millis(500)) {
                if let WorkerEvent::Status { text, ready } = ev {
                    assert!(!ready);
                    assert_eq!(text, "no root configured");
                    got_status = true;
                    break;
                }
            }
        }
        assert!(got_status, "worker did not emit offline status within 4s");
        drop(handle.tx);
        drop(handle.rx);
        thread::sleep(Duration::from_millis(100));
    }
}
```

- [ ] **Step 2: Run client tests to verify classifiers fail first**

Run: `cargo test --manifest-path native/egui/Cargo.toml client::tests`
Expected: `classify_quota_response_handles_all_states` and `refresh_result_messages_cover_rate_limit_and_errors` FAIL with `not implemented`; `offline_worker_emits_status_without_root_and_stops_on_drop` also panics when worker thread calls `classify_quota_response` (or worker keeps retrying on panic — note `run_loop` panics on worker thread if classifier unimplemented, test times out and fails `worker did not emit offline status within 4s` — either way RED).

- [ ] **Step 3: Implement the two pure classifiers**

Replace `classify_quota_response` and `format_refresh_result` stubs in `native/egui/src/client.rs` with:

```rust
pub fn classify_quota_response(status: u16, body: &str) -> PollOutcome {
    if status == 503 {
        return PollOutcome::StatePending;
    }
    if status != 200 {
        return PollOutcome::Offline;
    }
    match serde_json::from_str::<DashboardResponse>(body) {
        Ok(d) => PollOutcome::Ready(d),
        Err(_) => PollOutcome::Offline,
    }
}

pub fn format_refresh_result(status: u16, retry_after: Option<&str>) -> String {
    match status {
        200 => "refreshed".to_string(),
        401 => "refresh unauthorized (HTTP 401)".to_string(),
        409 => "refresh rejected: snapshot is mock data (HTTP 409)".to_string(),
        429 => {
            let sec = retry_after
                .and_then(|s| s.trim().parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n > 0.0);
            match sec {
                Some(s) => format!("refresh rate limited - retry in {}s", s.ceil() as u64),
                None => "refresh rate limited - retry shortly".to_string(),
            }
        }
        0 => "refresh failed - API unreachable".to_string(),
        other => format!("refresh failed (HTTP {other})"),
    }
}
```

- [ ] **Step 4: Run full test suite to verify pass**

Run: `cargo test --manifest-path native/egui/Cargo.toml`
Expected: 12 tests pass, 0 failed, 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add native/egui/src/client.rs
git commit -m "feat(native): add background ureq worker with lazy token and 429 handling"
```

---

### Task 4: Native egui dashboard view and binary entry point (`app.rs`, `main.rs`)

**Files:**
- Create: `native/egui/src/app.rs`
- Modify: `native/egui/src/main.rs` (replace Task 1 stub completely)

**Interfaces:**
- Consumes: `WorkerHandle`, `Command`, `WorkerEvent` from `crate` (`llmquota_egui::client`), `model` helpers and types, `service::{open_url_detached, validate_base_url, find_repo_root}`.
- Produces: `pub struct LlmQuotaApp` with `pub fn new(handle: WorkerHandle) -> Self` implementing `eframe::App`; `pub fn column_count(avail_w: f32) -> usize` (pure layout helper with unit tests). Binary `llmquota-egui` runs native window (title `"LLMQuota"`, initial size 1360x900, dark theme).

GUI behavior notes:
- `update` calls `self.drain_events()` first, then `ctx.request_repaint_after(Duration::from_millis(500))` so reset countdowns tick locally from `resets_at` without hammering the API. Full API poll happens on the worker thread every 15s (or 3s while state pending / 2s offline).
- Snapshot events rebuild `self.groups` ONCE on receipt (`build_groups`) — never rebuild groups/buckets every frame.
- Per-card `"Refresh"` button is keyed by `g.provider` (the API route is `POST /api/cards/{id}/refresh` per card id; refreshes all accounts of that card via `scrapeCardNow`). Disabled while `g.provider` is in `inflight`. Inflight insert happens ONLY after `handle.tx.send(Command::RefreshCard(id))` succeeds; cleared on `WorkerEvent::ActionDone`.
- Console button opens `g.console_url` via `open_url_detached` (already validates `http(s)` and uses OS opener without a shell).
- Plain text status labels (no emoji dependency), palette title color from `palette_rgb`, row status chip text colored by `status_rgb`, percent bar ONLY on plan rows (`!unavailable && !info_only && tier_type != "metered"`) filled to `used_pct/100` with `bar_rgb(used_pct)`.

- [ ] **Step 1: Write `app.rs` and `main.rs` with `column_count` unit test**

Create `native/egui/src/app.rs` (full content — UI code complete here so test run compiles everything):

```rust
use crate::client::{Command, WorkerEvent, WorkerHandle};
use crate::model::{
    bar_rgb, build_groups, format_reset_label, now_epoch, palette_rgb, row_note, row_value_text,
    status_kind, status_label, status_rgb, trim_num, Bucket, CardGroup, DashboardResponse,
};
use crate::service::open_url_detached;
use eframe::egui;
use std::collections::HashSet;
use std::time::Duration;

pub fn column_count(avail_w: f32) -> usize {
    if !avail_w.is_finite() || avail_w <= 0.0 {
        return 1;
    }
    ((avail_w / 360.0).floor() as usize).clamp(1, 4)
}

pub struct LlmQuotaApp {
    handle: WorkerHandle,
    snapshot: Option<DashboardResponse>,
    groups: Vec<CardGroup>,
    status_text: String,
    ready: bool,
    notice: String,
    inflight: HashSet<String>,
}

impl LlmQuotaApp {
    pub fn new(handle: WorkerHandle) -> Self {
        Self {
            handle,
            snapshot: None,
            groups: Vec::new(),
            status_text: "Connecting to LLMQuota API on 127.0.0.1 ...".into(),
            ready: false,
            notice: String::new(),
            inflight: HashSet::new(),
        }
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.handle.rx.try_recv() {
            match ev {
                WorkerEvent::Status { text, ready } => {
                    self.status_text = text;
                    self.ready = ready;
                }
                WorkerEvent::Snapshot(d) => {
                    self.groups = build_groups(&d.cards, &d.state.buckets);
                    self.snapshot = Some(*d);
                    self.ready = true;
                }
                WorkerEvent::ActionDone { card_id, message } => {
                    if let Some(id) = card_id {
                        self.inflight.remove(&id);
                    }
                    self.notice = message;
                }
            }
        }
    }
}

impl eframe::App for LlmQuotaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading("LLMQuota");
                let st_col = if self.ready {
                    egui::Color32::from_rgb(16, 185, 129)
                } else {
                    egui::Color32::from_rgb(245, 158, 11)
                };
                ui.colored_label(st_col, self.status_text.as_str());
                if ui.button("Refresh now").clicked() {
                    let _ = self.handle.tx.send(Command::FetchNow);
                }
                if ui.button("Retry service").on_hover_text("Re-check API and spawn service.mjs immediately if offline").clicked() {
                    let _ = self.handle.tx.send(Command::RetryService);
                }
                if let Some(d) = &self.snapshot {
                    if d.state.source == "mock" {
                        ui.colored_label(egui::Color32::from_rgb(245, 158, 11), "MOCK DATA");
                    }
                    ui.weak(format!("snapshot {}", d.state.generated_at));
                }
            });

            if let Some(d) = &self.snapshot {
                let s = &d.summary;
                let groups_info = [
                    ("Available", s.available.count, [16, 185, 129]),
                    ("Backup", s.backup.count, [59, 130, 246]),
                    ("Critical", s.critical.count, [245, 158, 11]),
                    ("High", s.high.count, [249, 115, 22]),
                    ("Exhausted", s.exhausted.count, [239, 68, 68]),
                    ("Unavailable", s.unavailable.count, [113, 113, 122]),
                    ("Metered", s.metered.count, [59, 130, 246]),
                ];
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, count, rgb)) in groups_info.iter().enumerate() {
                        ui.colored_label(egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]), format!("{name} {count}"));
                        if i + 1 < groups_info.len() {
                            ui.weak("|");
                        }
                    }
                });
                if let Some(top) = &d.summary.top_recommendation {
                    let free = (100.0 - top.capacity.used_pct).max(0.0);
                    let wl = top.window_label.as_deref().unwrap_or(&top.model_id);
                    ui.colored_label(
                        egui::Color32::from_rgb(110, 231, 183),
                        format!("Next pick: {} | {} | {}% free", top.display_name, wl, trim_num(free)),
                    );
                }
                if !d.alerts.is_empty() {
                    egui::CollapsingHeader::new(format!("Active alerts ({})", d.alerts.len()))
                        .default_open(true)
                        .show(ui, |ui| {
                            for a in &d.alerts {
                                ui.colored_label(
                                    egui::Color32::from_rgb(252, 211, 77),
                                    format!("- {}", a.message),
                                );
                            }
                        });
                }
            }
            if !self.notice.is_empty() {
                ui.weak(format!("Last action: {}", self.notice));
            }
            ui.add_space(4.0);
        });

        let mut refresh_req: Option<String> = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.groups.is_empty() {
                    ui.add_space(24.0);
                    if self.ready {
                        ui.label("Connected — no visible cards have buckets yet.");
                    } else {
                        ui.label("Waiting for LLMQuota data. If the service is not running, it is being started automatically (first scrape can take 30-60s).");
                    }
                }
                let cols = column_count(ui.available_width());
                egui::Grid::new("cards_grid")
                    .num_columns(cols)
                    .spacing([12.0, 12.0])
                    .show(ui, |ui| {
                        for (i, g) in self.groups.iter().enumerate() {
                            draw_card(ui, g, &self.inflight, &mut refresh_req);
                            if (i + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
        });

        if let Some(id) = refresh_req {
            if self.handle.tx.send(Command::RefreshCard(id.clone())).is_ok() {
                self.inflight.insert(id);
            }
        }
    }
}

fn draw_card(ui: &mut egui::Ui, g: &CardGroup, inflight: &HashSet<String>, refresh_req: &mut Option<String>) {
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width(330.0);
            ui.horizontal_wrapped(|ui| {
                let p = palette_rgb(&g.palette);
                ui.colored_label(egui::Color32::from_rgb(p[0], p[1], p[2]), g.title.as_str());
                if let Some(url) = &g.console_url {
                    if ui.small_button("Console").clicked() {
                        let _ = open_url_detached(url);
                    }
                }
                let busy = inflight.contains(&g.provider);
                let label = if busy { "Scraping..." } else { "Refresh" };
                if ui
                    .add_enabled(!busy, egui::Button::new(label).small())
                    .on_hover_text(format!("Re-scrape provider '{}'", g.provider))
                    .clicked()
                {
                    *refresh_req = Some(g.provider.clone());
                }
            });
            ui.separator();
            if g.rows.is_empty() {
                ui.weak("No windows reported.");
            }
            for row in &g.rows {
                draw_row(ui, &row.bucket, row.label.as_str());
            }
        });
}

fn draw_row(ui: &mut egui::Ui, b: &Bucket, label: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(label).strong());
        let st = status_kind(b);
        let sc = status_rgb(st);
        ui.colored_label(egui::Color32::from_rgb(sc[0], sc[1], sc[2]), status_label(st));
    });
    let is_plan = !b.unavailable && !b.info_only && b.tier_type != "metered";
    if is_plan {
        let pct = b.capacity.used_pct.clamp(0.0, 100.0);
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 8.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, ui.visuals().extreme_bg_color);
        let fill_w = rect.width() * (pct / 100.0) as f32;
        if fill_w > 0.0 {
            let fr = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
            let c = bar_rgb(pct);
            ui.painter().rect_filled(fr, egui::CornerRadius::ZERO, egui::Color32::from_rgb(c[0], c[1], c[2]));
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(row_value_text(b));
        if is_plan {
            ui.weak(format!("resets {}", format_reset_label(&b.capacity, now_epoch())));
        }
        if let Some(w) = &b.capacity.limit_label {
            if !w.is_empty() {
                ui.weak(w.as_str());
            }
        }
    });
    if let Some(note) = row_note(b) {
        ui.weak(note);
    }
    ui.separator();
}

#[cfg(test)]
mod tests {
    use super::column_count;

    #[test]
    fn column_count_clamps_between_1_and_4() {
        assert_eq!(column_count(100.0), 1);
        assert_eq!(column_count(720.0), 2);
        assert_eq!(column_count(1080.0), 3);
        assert_eq!(column_count(5000.0), 4);
        assert_eq!(column_count(f32::NAN), 1);
    }
}
```

Replace `native/egui/src/main.rs` with:

```rust
mod app;

use llmquota_egui::client::spawn_worker;
use llmquota_egui::service::{find_repo_root, validate_base_url};
use std::path::PathBuf;

fn parse_args() -> (Option<PathBuf>, String) {
    let mut root: Option<String> = std::env::var("LLMQUOTA_ROOT")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let mut base = String::from("http://127.0.0.1:8787");
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--repo-root" => root = it.next(),
            "--base-url" => {
                if let Some(v) = it.next() {
                    base = v;
                }
            }
            "--help" | "-h" => {
                println!(
                    "llmquota-egui [--repo-root <path>] [--base-url http://127.0.0.1:8787]\n\
                     \x20 --repo-root  LLMQuota checkout for auto-starting scripts/service.mjs (or env LLMQUOTA_ROOT)\n\
                     \x20 --base-url   loopback API base URL (host must be 127.0.0.1, localhost or [::1])"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    (root.map(PathBuf::from), base)
}

fn main() -> eframe::Result<()> {
    let (explicit_root, raw_base) = parse_args();
    let base_url = match validate_base_url(&raw_base) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("invalid --base-url '{raw_base}': {e}");
            std::process::exit(2);
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let exe = std::env::current_exe().unwrap_or_else(|_| cwd.join("llmquota-egui"));
    let explicit_str = explicit_root
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    let repo_root = find_repo_root(explicit_str.as_deref(), &cwd, &exe, &|p| p.is_file());
    let repo_error = if repo_root.is_none() {
        Some(match &explicit_str {
            Some(r) => format!("Repo root '{r}' lacks scripts/service.mjs - auto-start disabled"),
            None => "Repo root not found (pass --repo-root or set LLMQUOTA_ROOT) - auto-start disabled".into(),
        })
    } else {
        None
    };

    let handle = spawn_worker(base_url, repo_root, repo_error);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1360.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native(
        "LLMQuota",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(eframe::egui::Visuals::dark());
            Ok(Box::new(app::LlmQuotaApp::new(handle)))
        }),
    )
}
```

- [ ] **Step 2: Run tests and release build**

Run:
```bash
cargo test --manifest-path native/egui/Cargo.toml
cargo build --release --manifest-path native/egui/Cargo.toml
```
Expected: `cargo test` passes 13 unit tests (12 from lib + `app::tests::column_count_clamps_between_1_and_4` in bin test target — lib result line `12 passed`, bin result line `1 passed`), 0 failed, no warnings. `cargo build --release` finishes with `Finished release profile` and produces `native/egui/target/release/llmquota-egui` (`.exe` on Windows). On Linux local build requires the apt packages listed in Task 5 (`libgl1-mesa-dev`, `xorg-dev`, etc.) — install them first if linking glutin/x11 fails.

- [ ] **Step 3: Smoke-run the native window against the live service**

If `http://127.0.0.1:8787` already serves LLMQuota (check `curl -s http://127.0.0.1:8787/api/health` → contains `"ok":true`), launch from repo root:

- Windows (from Git Bash or PowerShell): `native/egui/target/release/llmquota-egui.exe --repo-root .`
- Linux/macOS: `./native/egui/target/release/llmquota-egui --repo-root .`

Expected manual checks (all native, no browser opens):
1. Window titled `LLMQuota` opens directly and connects within a few seconds (`Connected (...)` green status).
2. Top strip shows `Available` / `Backup` / `Critical` / `High` / `Exhausted` / `Unavailable` / `Metered` counts and `Next pick:` matching `curl -s http://127.0.0.1:8787/api/quota-state?format=json` `summary` values (use node/jq to compare).
3. Cards show provider palette titles, declared window labels, colored status text, progress bars only on plan rows, `$` / `credits` / query counts on metered & info rows, and `UNAVAILABLE` + reason on unavailable rows. Multi-account providers show separate cards per account. No `hidden-tool` cards (`shown:false`) appear.
4. Clicking `Console` opens the system default browser at the card's console URL (only allowed external effect — never an embedded browser).
5. Clicking a card's `Refresh` disables that button (`Scraping...`) while scraping and shows `Last action: <provider>: refreshed` when finished (or `rate limited` message if clicked again within 10s — no crash).
6. Close window; verify `curl -s http://127.0.0.1:8787/api/health` still returns `ok:true` (client never kills daemon/server on exit). Also test invalid base URL rejection: `llmquota-egui --base-url http://example.com` exits immediately with code 2 and an error on stderr (verify via `echo $?` / `$LASTEXITCODE`).

Implementation reconciliation (applied and verified during Task 4 execution — reference implementation on branch `feat/native-egui`):
- `app.rs` imports `llmquota_egui::client` / `llmquota_egui::model` / `llmquota_egui::service` (not `crate::...`) because `app.rs` is compiled in the bin target via `mod app;` in `main.rs`.
- `main.rs` creation callback calls both `cc.egui_ctx.set_theme(eframe::egui::ThemePreference::Dark)` and `set_visuals(Visuals::dark())` so the OS light theme does not override dark mode.
- `draw_card` and `draw_row` wrap their contents in `ui.vertical(...)` because `egui::Grid` cells default to horizontal layout.
- Column width `card_w` is computed once before `Grid` (`card_w` with floor 320px, inner content width `inner_w` with floor 280px passed into `draw_card`/`draw_row`) with `ui.set_width` / bar width `inner_w` so columns stay uniform and never inflate off-screen. `column_count` still uses `avail_w / 360.0` floor clamped 1..4 and its original unit test.

- [ ] **Step 4: Commit**

```bash
git add native/egui/src/app.rs native/egui/src/main.rs
git commit -m "feat(native): render native egui quota dashboard and CLI entry point"
```

---

### Task 5: Three-OS CI matrix, README and cold-start auto-launch acceptance

**Files:**
- Create: `.github/workflows/native-egui.yml`
- Create: `native/egui/README.md`

**Interfaces:**
- Consumes: `native/egui/Cargo.toml`, committed `native/egui/Cargo.lock`, binary name `llmquota-egui`.
- Produces: CI job matrix `build (ubuntu-latest)`, `build (windows-latest)`, `build (macos-latest)` that run tests + release builds and upload standalone binaries; human build/run documentation.

Note on cross-platform proof: the authoring machine had neither Rust nor C++ compilers installed and is Windows-only. The GitHub Actions matrix in this task is how `windows-latest`, `ubuntu-latest` and `macos-latest` compilation and tests get verified automatically in cloud CI. If GitHub remote/Actions is unavailable, run the same three commands (`cargo test --locked`, `cargo build --release --locked`) on a physical/VM machine of each OS before merging — do not claim macOS/Linux builds verified without either CI or on-machine run output.

- [ ] **Step 1: Create `.github/workflows/native-egui.yml`**

Write exact file content:

````yaml
name: native-egui

on:
  workflow_dispatch:
  push:
    paths:
      - 'native/egui/**'
      - '.github/workflows/native-egui.yml'

jobs:
  build:
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-latest, windows-latest, macos-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - name: Install Linux window/OpenGL dev libraries
        if: runner.os == 'Linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y libgl1-mesa-dev libegl1-mesa-dev libx11-dev libxext-dev \
            libxrandr-dev libxinerama-dev libxcursor-dev libxi-dev libxkbcommon-dev \
            libxkbcommon-x11-0 libwayland-dev xorg-dev pkg-config
      - name: Unit tests
        run: cargo test --locked --manifest-path native/egui/Cargo.toml
      - name: Release build
        run: cargo build --release --locked --manifest-path native/egui/Cargo.toml
      - name: Stage release binary
        shell: bash
        run: |
          mkdir -p native/egui/out
          if [ "${{ runner.os }}" = "Windows" ]; then
            cp native/egui/target/release/llmquota-egui.exe native/egui/out/
          else
            cp native/egui/target/release/llmquota-egui native/egui/out/
          fi
      - uses: actions/upload-artifact@v4
        with:
          name: llmquota-egui-${{ matrix.os }}
          path: native/egui/out/
          if-no-files-found: error
````

- [ ] **Step 2: Write `native/egui/README.md`**

Write exact content:

````markdown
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
````

- [ ] **Step 3: Run repo hygiene checks and full Rust gates locally**

Run from repo root:
```bash
git status --short
npm run typecheck
cargo test --locked --manifest-path native/egui/Cargo.toml
cargo build --release --locked --manifest-path native/egui/Cargo.toml
```
Expected: `git status --short` shows ONLY files under `native/egui/` and `.github/workflows/native-egui.yml` (plus this plan file if untracked) — zero changes to `src/`, `dist-ui/`, `package.json`, `config/`, or `data/` tracked state. `npm run typecheck` passes (untouched server/UI code still type-checks). Rust tests and release build pass.

- [ ] **Step 4: End-to-end cold-start auto-launch acceptance (Windows logon task or clean Linux/macOS session)**

This verifies the core requirement: "still launch the scrapers and use them if they aren't already running".

On THIS Windows machine the logon task is named `LLM Quota Dashboard` and stopping it via Task Manager leaves child processes; use the repo's stop script (`scripts/stop-service.cmd` stops the task and kills the `service.mjs` node tree). From a PowerShell window in repo root:

```powershell
# 1. Warm start check: ensure service is running, then launch client — client must NOT spawn a second service.
Start-ScheduledTask -TaskName 'LLM Quota Dashboard'
Start-Sleep -Seconds 3
curl.exe -s http://127.0.0.1:8787/api/health
.\native\egui\target\release\llmquota-egui.exe --repo-root .
# Confirm cards render and one connected client appears. Close native window. Confirm service still up.

# 2. Cold start check: stop scraper + API completely, confirm port closed, launch native client.
& .\scripts\stop-service.cmd
Start-Sleep -Seconds 3
# Expect connection refused:
curl.exe -s http://127.0.0.1:8787/api/health
.\native\egui\target\release\llmquota-egui.exe --repo-root .
```

Expected in cold start:
1. Within ~2 s native window status changes to offline → `Started service.mjs in <repo>` (or `Waiting for llmquota API...` on subsequent polls). Do NOT open a browser and do NOT run `npm run` manually.
2. `data/service.log` gets new entries from `SCRAPER` and `SERVER` children spawned by `scripts/service.mjs` (check `Get-Content data/service.log -Tail 30`). Note: because `service.mjs` reaps/logs its children and appends to `data/service.log` itself, log capture works even though native client gave `service.mjs` null stdio.
3. Native window transitions to `API up - waiting for scraper first snapshot` (if `data/state.json` removed — normally existing `state.json` makes first snapshot immediate) then `Connected (...)` with live cards. Non-interactive verification while window is open: `curl.exe -s http://127.0.0.1:8787/api/health` returns `"ok":true` and a single `service.mjs` launcher is running (`Get-CimInstance Win32_Process -Filter "Name='node.exe'" | Where-Object { $_.CommandLine -like '*scripts/service.mjs*' }` shows exactly 1 root `service.mjs` process — no duplicate stack from repeated auto-spawn retries).
4. Click one card's `Refresh` button → card updates (`refreshed` notice).
5. Close native window → `curl.exe -s http://127.0.0.1:8787/api/health` STILL returns `"ok":true` (launched service survives GUI exit). Restore normal supervised scheduled task state if desired: `& .\scripts\stop-service.cmd; Start-ScheduledTask -TaskName 'LLM Quota Dashboard'` (or leave the already-running service running — it is identical).

On Linux/macOS equivalent cold-start: stop systemd user unit (`systemctl --user stop llmquota.service`) or launchd agent (`launchctl unload ~/Library/LaunchAgents/com.llmquota.dashboard.plist` — or just stop any running instance via repo scripts), verify `curl -s http://127.0.0.1:8787/api/health` fails, run `./native/egui/target/release/llmquota-egui --repo-root .`, and assert the same behavior. If systemd/launchd `Restart` brings service back before client test, stop the unit and run test promptly.

- [ ] **Step 5: Commit and hand off CI verification**

```bash
git add .github/workflows/native-egui.yml native/egui/README.md docs/superpowers/plans/2026-12-24-native-egui-client.md
git commit -m "ci(native): add egui 3-OS build matrix and client docs"
```

Then push the feature branch and tag only if the user explicitly asks (remember AGENTS.md push rules: annotated tag `v<version>` matching `package.json`, README Version history bump — handled by the release flow, never automatic in these tasks). Trigger the `native-egui` workflow (`gh workflow run native-egui.yml --ref feat/native-egui` or push touching `native/egui/**` / `workflow_dispatch` on GitHub) and verify all three matrix jobs (`ubuntu-latest`, `windows-latest`, `macos-latest`) finish green and upload `llmquota-egui-<os>` artifacts. Record the run URL in the final report.
