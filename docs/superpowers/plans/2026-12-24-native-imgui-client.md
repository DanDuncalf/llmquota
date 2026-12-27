# Native C++ (Dear ImGui) Client Implementation Plan

> **Status (Dec 27, 2026): built, on `AwayFromTS`.** This plan was written for the
> Node service and an MVP scope; it was carried out against the Rust daemon and
> to egui's full feature set instead. What changed from the plan:
>
> - Lives in `cpp/` (beside `rust/`), not `native/imgui/`; binary `llmquota-imgui`,
>   staged into `bin/` by `npm run native:build` (CMake from `PATH` or Visual Studio).
> - Starts `llmquotad --launch` (found beside the exe, `--daemon` or `LLMQUOTAD`)
>   instead of `node scripts/service.mjs`; no repo-root or Node lookup.
> - Ports `rust/egui` module for module, so drag-and-drop order, pulse sparklines,
>   token usage tables, the global and per-card settings menus and the Cards view
>   are in (the plan's scope list left them out). Preferences go to
>   `native-imgui-ui.json` in the daemon's data folder.
> - C++20, CMake 3.24+, Dear ImGui 1.93.1, GLFW 3.5.1, cpp-httplib 0.39.0,
>   nlohmann/json 3.12.0, doctest 2.5.3, DejaVu fonts embedded; all fetched by
>   URL with SHA-256.
> - CI: `.github/workflows/native-imgui.yml` (Windows, macOS, Linux). Usage and
>   layout: `cpp/README.md`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a lightweight cross-platform (Windows PC, Linux, macOS) native Dear ImGui dashboard in `native/imgui/` that talks to the exact same LLMQuota HTTP API on `127.0.0.1:8787` as the Rust egui client (zero browser/webview/HTML), launches the scraper daemon + API service itself when `:8787` is not serving, and renders cards, window bars, status labels, balances, alerts, and top recommendation natively.

**Architecture:** Standalone CMake project `llmquota-imgui` under `native/imgui/` (its own `build/` directory, `.gitignore`, no Node/npm involvement, no `dist-ui` dependency). A static library `llmquota_core` (`model`, `service`, `client`) holds all non-GUI logic so `unit_tests` links it without any window/OpenGL creation. The C++ client mirrors `docs/superpowers/plans/2026-12-24-native-egui-client.md` module-for-module and test-vector-for-test-vector. All HTTP calls run on one background `std::thread` using header-only `cpp-httplib`; the ImGui render loop only drains an event vector under a mutex, draws widgets, and ticks countdowns locally from `resets_at`.

**Tech Stack:** C++17, CMake >= 3.20 (`cmake_minimum_required(VERSION 3.20...3.31)` plus `CMAKE_POLICY_VERSION_MINIMUM` guard for CMake 4), GLFW `3.4` (via FetchContent git tag) + OpenGL3 (`imgui_impl_glfw` + `imgui_impl_opengl3` with ImGui's built-in GL loader — no GLAD/GLEW) + Dear ImGui `v1.91.8` (master release tag, NOT docking branch), three hash-pinned single-header downloads verified by SHA-256 (`cpp-httplib` `v0.18.5` `httplib.h` with SSL/zlib/brotli disabled at compile level, `nlohmann/json` `v3.11.3` `json.hpp`, `doctest` `v2.4.11` `doctest.h`), CTest. Verification via `ctest` + `cmake --build` and a 3-OS GitHub Actions matrix (`ubuntu-latest`, `windows-latest`, `macos-latest`).

## Global Constraints

1. **Zero server changes.** Do NOT modify `src/server/**`, `src/scraper/**`, `src/lib/**`, `src/ui/**`, `dist-ui/**`, `config/cards/**`, `package.json`, `package-lock.json`, `scripts/**`, or root `.gitignore` / `AGENTS.md`. All new code files live under `native/imgui/`, plus `.github/workflows/native-imgui.yml` and this plan file. Stage explicit paths only (never `git add .` or bare `git add -A`, never `data/`). Work on a feature branch (e.g. `feat/native-imgui`); never push or bump `package.json` version in these tasks.
2. **Native rendering only.** No webview, Edge WebView2, WKWebView, CEF, HTML renderer, or embedded browser. ImGui draws everything itself via OpenGL3 + GLFW.
3. **Identical API to the Rust egui client (shared server at `127.0.0.1:8787`):**
   - Base URL default `http://127.0.0.1:8787` (`--base-url` override). `validate_base_url` allows ONLY `http` scheme and host `127.0.0.1`, `localhost` or `[::1]` (IPv6 brackets retained in normalized output), port 1–65535 (default 8787 when omitted), no userinfo (`@`), no query/fragment, path empty or `/` (stripped in normalized output). Normalized output has NO trailing slash. Never pass tokens to non-loopback hosts.
   - Main poll AND liveness: `GET {base}/api/quota-state?format=json` with header `Accept: application/json` (explicit `format=json` guarantees JSON from `wantsText`). Returns HTTP 200 JSON `{ state, summary, cards, alerts, ... }` or HTTP 503 `{ error: "state_unavailable" }` when `state.json` missing/invalid. Do NOT poll `/api/health` in a loop (each call makes Express read and Zod-parse `state.json` from disk).
   - Write token: `GET {base}/api/session` → `{ "token": "..." }` open loopback GET. Fetch LAZILY on first card Refresh click only, cache in worker thread memory; on HTTP 401 re-fetch once and retry POST once. Never log, persist, or include token in UI/error strings.
   - Card refresh: `POST {base}/api/cards/{provider_id}/refresh` with `Authorization: Bearer <token>` and `Content-Type: application/json` body `"{}"`. **NEVER set an `Origin` header** (`originGuard` allows absent Origin; `Host: 127.0.0.1:8787` set by httplib automatically passes `hostGuard`). Handle 429 (`Retry-After` header — 10s/card, 30/min limit), 409 (mock state), 401 and 0 (transport failure) into fixed user-facing message strings — NEVER include response body text in messages. Set `cli.set_follow_location(false)` so redirects are never followed with `Authorization`.
4. **Threading rules:** UI thread never performs network I/O or process spawning of `service.mjs`. Worker thread runs all `httplib` calls and `spawn_service_detached`. Card Refresh button for provider `g.provider` is disabled while its id is in `inflight`; cleared on matching `ActionDone` event. Worker stops cleanly on GUI close via atomic `stop_` flag + condition variable notification + `join()` (no detached network thread touching freed `Worker` memory). ImGui `Text*`/`BulletText` calls MUST always pass `"%s"` as format with `std::string::c_str()` (never pass dynamic text as format string).
5. **Auto-start scrapers + API via existing `scripts/service.mjs`:** When poll GET fails at transport level (`!res`, mapped to `code = 0`), spawn `node scripts/service.mjs` detached with cwd = `repo_root` (null stdio, Windows `CreateProcessW` with `CREATE_NO_WINDOW`, Unix `fork` + `chdir` + `setsid` + `dup2` `/dev/null` + `execvp` + detached `waitpid` reaper thread so no zombies). `scripts/service.mjs` refuses to start if port 8787 is already served and otherwise spawns both `src/scraper/index.ts` and `src/server/index.ts`. Auto-spawn only on `code == 0` (never on HTTP 503/500), rate-limited by `should_spawn` to at most once per 15s (`>= 15_000` ms), reset cooldown after a successful snapshot or `RetryService`. Repo root resolution order: `--repo-root` (or `LLMQUOTA_ROOT` env, non-blank; explicit value authoritative — if invalid return empty path, do not fall back) > walk-up ancestors of cwd > walk-up ancestors of exe parent dir. Valid iff `scripts/service.mjs` AND `package.json` are regular files. Node binary resolution: trimmed non-blank `LLMQUOTA_NODE` wins > on Windows `%ProgramFiles%\nodejs\node.exe` when existing file > `"node"`. Closing GUI never kills the launched service (survives GUI exit).
6. **Domain rules identical to Rust egui plan (`src/lib/` semantics):**
   - `status_kind` precedence: `unavailable` → `Unavailable`; else `info_only` → `Info`; else `routing_priority == 999` → `Cooldown`; else `tier_type == "metered"` → `Metered`; else `waste_risk` (`CRITICAL`/`HIGH`/`MODERATE`/`LOW`, else `None` including `"NONE"`). `status_label` (`src/lib/status.ts` `STATUS_LABEL`): `UNAVAILABLE`, `COOLDOWN`, `METERED`, `INFO`, `CRITICAL`, `HIGH`, `MODERATE`, `LOW`, `NONE`. Pure ASCII labels — ImGui's default font (`ProggyClean`, Latin-1 only) has NO emoji glyphs, so never put emoji in C++ strings. Keep UI separators ASCII (`|`, `-`); avoid `·` and `—` in ImGui labels — group title separator is `" - "` in C++ (`Claude - account`? Match parity rule: Rust used ` · ` U+00B7 which IS Latin-1 and present in ImGui default font — `0xB7` middle dot IS in ProggyClean Latin-1 range `0x0020..0x00FF` as UTF-8 `0xC2 0xB7`. Both egui and ImGui render UTF-8 `·` cleanly. Use ` · ` in `title` in BOTH languages so `CardGroup.title` matches too — test asserts `"Gemini · a@example.com"` — in C++ test source write UTF-8 literal `u8"Gemini \u00B7 a@example.com"`? C++17 `u8` literal type is `const char*` (only C++20 made it `char8_t`) — with C++17 `u8"..."` is `const char*` and UTF-8 encoded guaranteed even with MSVC `/utf-8`. Use `u8"Gemini \u00b7 a@example.com"` for the expected literal in tests so it never depends on source encoding, and `"\xc2\xb7"` hex escape in production code (`"\xc2\xb7"` has hex-escape absorption hazard when next char is hex digit — next char is space `' '` which is NOT a hex digit so safe: `std::string(" \xc2\xb7 ") + a`). Simpler: use `const char* MIDDOT = " \xc2\xb7 ";` — unambiguous byte escape, pure ASCII source file!)
   - Hidden cards (`shown == false`) excluded: buckets whose `provider` matches a `shown:false` card never form groups. Providers with buckets but no card spec still render as orphan groups (`title` = `provider`, `sort_label` = `provider`, `palette` = `"zinc"`, `console_url` = `""`).
   - Group key `"{provider}:{account_or_empty}"` (`cardKey`). `title` = `"{label} · {account}"` if account present and non-empty else `base_label`; `base_label` = `card.label` if non-empty else `provider`. Sort groups by `(sort_label, account)` ascending (`std::stable_sort`).
   - `window_label`: matching declared `CardWindow.label` if non-empty, else `window_label` if non-null/non-empty, else `display_name` if non-empty, else `model_id`.
   - `classify_window` returns `"five_hour"`, `"weekly"`, `"daily"`, `"monthly"`, `"metered"`, or `"other"`: declared window `kind` wins if non-empty and one of the 6; else `hours` (declared `hours` else `capacity.limit_window_hours`) `== 5` or `model_id` ends `"-5h"` or lowercase `(window_label or "") + " " + display_name` contains `"5h"`, `"5-hour"` or `"5 hour"` → `"five_hour"`; else `hours == 168` or label contains `"weekly"` → `"weekly"`; else `tier_type == "metered"` → `"metered"`; else `"other"`.
   - Suppression (`isSuppressedWindow`): non-unavailable `five_hour` row with `used_pct <= 0` hidden iff some `other` in the SAME group (same `provider` AND same `account` value where nullopt matches nullopt/empty consistently — compare optional values directly with `==`) has `classify_window == "weekly"` and `used_pct >= 100`. Evaluate over UNFILTERED group buckets.
   - Row order (`orderBuckets`): declared window index ascending (not found = `windows.size()`), then `0` for non-metered before `1` for metered, then `hours` ascending (`declared hours` else `limit_window_hours` else `999.0`, compare via `llround(hours * 1000.0)` integer key matching Rust `order_key`), then `used_pct` descending (`std::stable_sort`).
   - Percent bar ONLY when `!unavailable && !info_only && tier_type != "metered"`, fraction `clamp(used_pct, 0, 100) / 100`, color `bar_rgb` solid from `CapacityBar.tsx` stops: `>=95` `(220,38,38)`, `>=80` `(249,115,22)`, `>=60` `(245,158,11)`, `>=40` `(14,165,233)`, `>=20` `(16,185,129)`, else `(52,211,153)`.
   - `status_rgb`: Unavailable `(113,113,122)`, Cooldown `(239,68,68)`, Metered `(59,130,246)`, Info `(161,161,170)`, Critical `(245,158,11)`, High `(249,115,22)`, Moderate `(16,185,129)`, Low `(34,197,94)`, None `(161,161,170)`. `palette_rgb`: orange `(253,186,116)`, emerald `(110,231,183)`, indigo `(165,180,252)`, sky `(125,211,252)`, fuchsia `(240,171,252)`, blue `(147,197,253)`, teal `(94,234,212)`, violet `(196,181,253)`, rose `(253,164,175)`, amber `(252,211,77)`, zinc/unknown `(212,212,216)`.
   - Countdowns: `format_reset_label` returns `"unknown"` iff `reset_unknown == true`; else `reset_seconds` = `max(0, parse_iso8601_epoch(resets_at) - now_epoch)` when `resets_at` parses (support `YYYY-MM-DDTHH:MM:SS` + optional `.digits` fraction + `Z`/`z` or `±HH:MM` or `±HHMM`), else `reset_in_seconds`. `format_duration`: `<=0` → `"now"`, `d>0` → `"{d}d {h}h"`, `h>0` → `"{h}h {m}m"`, `m>0` → `"{m}m"`, else `"{s}s"`. Computed per frame from `now_epoch_seconds()` so countdowns tick live between 15s polls.
   - `trim_num`: non-finite → `"0"`; integer (`abs(n - round(n)) < 1e-6`) → integer decimal string; else 1-decimal fixed string (classic locale, `.` decimal point on all OSes). `format_usd`: non-finite or `0` → `"$0.00"`, `< 0.01` → 4-decimal fixed with `$`, else 2-decimal fixed with `$` (classic locale). `row_value_text` and `row_note` rules identical to Rust plan Global Constraint 6 (`info_only` with `balance_count` → `"{trim_num(n)} {unit}"` trimmed-right; without `balance_count` → `notes` or `"info"`; metered → `$usd` / `"{c} credits"` / `"${spend} spend"` / `"{pct}% used"` fallback; plan → `"{pct}% used"`; `row_note` suppresses duplicate `notes` when already primary value). Weekly plan rows (`classify_window(spec, b) == "weekly"`) ALSO render a dedicated line `"Weekly limit remaining: {rem}"` where `weekly_remaining_text(used_pct)` returns `trim_num(clamp(100 - used_pct, 0, 100)) + "%"` (non-finite `used_pct` → `"100%"`, matching TS `weeklyRemainingText` and Rust `weekly_remaining_text`).
   - URL links: `is_safe_http_url` accepts only `http://` or `https://` with non-empty host before first `/`, no whitespace or control chars. `open_command(os, url)` returns `{"rundll32", "url.dll,FileProtocolHandler", url}` on `"windows"`, `{"open", url}` on `"macos"`, `{"xdg-open", url}` otherwise, or `{}` when unsafe. `open_url_detached` spawns argv directly without any shell (`CreateProcessW` on Windows — argv joined with simple double-quoting after rejecting whitespace/quotes — or POSIX `execvp`). Prefer `card.url`, fall back to `card.website`.
7. **Scope discipline (ponytail):** MVP = dashboard read view + per-card Refresh + auto service launch + alerts list + next pick + summary counts. NOT built: card CRUD editor, settings editor, drag-and-drop order, `provider_models` usage tables, pulse sparklines, OS notifications. Unit tests make ZERO real network calls, never touch `data/` or `.env`, never spawn real `node` or real provider scrapers.
8. **Polling cadence & worker timing (same as Rust):** Full poll every 15s on `Ready`, every 3s on `StatePending` (HTTP 503), every 2s on `Offline`. Command wake-up via condition variable max wait 250 ms so `Refresh now` / `Retry service` / `Refresh card` respond promptly. Track `last_spawn_ms` and `first_spawn_ms`; show `"Service did not answer on :8787 after 45s - check data/service.log (port may be occupied)"` after 45s of failed transport polls since first spawn.
9. **This machine's C++ toolchain (verified):** Visual Studio 18 Community MSVC installed at `C:\Program Files\Microsoft Visual Studio\18\Community` (MSVC `cl.exe` compiler — use it, never gcc/clang on Windows). Standalone `cmake` is NOT on PATH; VS bundles CMake 4.2.3-msvc3 (`cmake.exe` and `ctest.exe`) in `C:\Program Files\Microsoft Visual Studio\18\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin` — prepend that dir to PATH in every fresh Bash call (`export PATH="/c/Program Files/Microsoft Visual Studio/18/Community/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin:$PATH"`) and pass `-G "Visual Studio 18 2026"` on the initial configure command (generator persists in CMake cache after configure).

## Shared Test Fixture (verbatim same payload as Rust plan)

Used byte-for-byte in `tests/unit_tests.cpp` (`parse_dashboard` tests AND `client` classifier tests):

```json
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

## File Structure

All new files (no existing files modified):

- `native/imgui/CMakeLists.txt` — build + FetchContent GLFW 3.4, ImGui `v1.91.8` static lib, SHA-256 pinned single headers, `llmquota_core`, `unit_tests` (CTest), `llmquota-imgui` executable (added in Task 4).
- `native/imgui/.gitignore` — `/build/` only (binary builds in-source not needed).
- `native/imgui/src/model.hpp` / `src/model.cpp` — data structs, JSON parser and pure domain/color/value/time/layout helpers (Task 1).
- `native/imgui/src/service.hpp` / `src/service.cpp` — pure base URL/root/node/throttle/URL-safety helpers + OS process spawning & URL open (Task 2).
- `native/imgui/src/client.hpp` / `src/client.cpp` — pure `classify_quota_response` / `format_refresh_result`, `Worker` thread with mutex+CV queues (Task 3).
- `native/imgui/src/app.hpp` / `src/app.cpp` — `AppState` + `draw_dashboard` native ImGui rendering (Task 4).
- `native/imgui/src/main.cpp` — CLI args, GLFW + OpenGL3 + ImGui bootstrap, main loop, clean shutdown (Task 4).
- `native/imgui/tests/unit_tests.cpp` — doctest cases (grown across Tasks 1–3; `DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN` once in this file).
- `native/imgui/README.md` — per-OS prerequisites, build/test/run commands, flags/env, API & scope notes (Task 5).
- `.github/workflows/native-imgui.yml` — `ubuntu-latest` / `windows-latest` / `macos-latest` build + ctest + binary artifact workflow (Task 5).

## Cross-Task Interface Summary

All types live in `namespace lq`.

- Task 1 (`model`) produces: structs `Rgb { int r, g, b; }`, `Capacity`, `Bucket`, `CardWindow`, `CardSpec`, `StatusGroup`, `Summary`, `AlertItem`, `DashboardData`, `CardRow { Bucket bucket; std::string label; }`, `CardGroup { std::string key, provider, account, title, sort_label, palette, console_url; bool has_account = false; std::vector<CardRow> rows; }`, `enum class StatusKind { Unavailable, Cooldown, Metered, Info, Critical, High, Moderate, Low, None };`, and functions:
  - `std::optional<DashboardData> parse_dashboard(const std::string& body)`
  - `StatusKind status_kind(const Bucket& b)`, `const char* status_label(StatusKind s)`, `Rgb status_rgb(StatusKind s)`
  - `Rgb bar_rgb(double used_pct)`, `Rgb palette_rgb(const std::string& name)`
  - `const char* classify_window(const CardSpec* spec, const Bucket& b)`, `std::string window_label(const CardSpec* spec, const Bucket& b)`
  - `std::vector<CardGroup> build_groups(const std::vector<CardSpec>& cards, const std::vector<Bucket>& buckets)`
  - `std::string format_usd(double n)`, `std::string trim_num(double n)`, `std::string row_value_text(const Bucket& b)`, `std::optional<std::string> row_note(const Bucket& b)`, `std::string weekly_remaining_text(double used_pct)`
  - `std::optional<long long> parse_iso8601_epoch(const std::string& s)`, `long long reset_seconds(const Capacity& cap, long long now_epoch)`, `std::string format_duration(long long seconds)`, `std::string format_reset_label(const Capacity& cap, long long now_epoch)`, `long long now_epoch_seconds()`
  - `int card_columns(float avail_w)`
  - `CardGroup.account` convention: `has_account` true iff `account` was non-empty present string; `account` string holds raw account name (or `""` when absent). `console_url` is `""` when absent. (`Bucket.account` stays `std::optional<std::string>` so suppression account equality matches `Option<String>` exactly.)
- Task 2 (`service`) produces: `current_os()`, `now_ms()`, `validate_base_url` (returns `""` on invalid), `find_repo_root`, `node_program`, `should_spawn`, `is_safe_http_url`, `open_command`, `spawn_service_detached`, `open_url_detached`, `resolve_node_program` with exact signatures in Task 2 header block.
- Task 3 (`client`) produces:
  - `enum class PollStatus { Ready, StatePending, Offline };`, `struct PollResult { PollStatus status = PollStatus::Offline; std::optional<DashboardData> data; };`, `PollResult classify_quota_response(int http_status, const std::string& body)`
  - `std::string format_refresh_result(int http_status, const std::string& retry_after_header)`
  - `enum class CmdType { FetchNow, RefreshCard, RetryService };`, `struct Command { CmdType type = CmdType::FetchNow; std::string card_id; };`
  - `struct Event { enum class Kind { Status, Snapshot, ActionDone } kind; std::string text; bool ready = false; std::optional<DashboardData> snapshot; std::string card_id; };`
  - `class Worker`: `Worker(std::string base_url, std::filesystem::path repo_root, std::string repo_error)`, `~Worker()`, `void start()`, `void stop()`, `void send(const Command& c)`, `std::vector<Event> drain_events()`; non-copyable.
- Task 4 (`app` + `main`) consumes all of the above: `struct AppState` and `void draw_dashboard(AppState& app, Worker& worker)`; `float card_height_for_rows(size_t rows)` in `app.hpp` (used by layout, tested in `app`? Keep declaration in `app.hpp` and test `card_columns` from `model` — no GUI test needed).

---

### Task 1: CMake scaffold, single-header fetch and pure domain model (`model`)

**Files:**
- Create: `native/imgui/CMakeLists.txt`
- Create: `native/imgui/.gitignore`
- Create: `native/imgui/src/model.hpp`
- Create: `native/imgui/src/model.cpp`
- Create: `native/imgui/tests/unit_tests.cpp`

**Interfaces:**
- Consumes: system C++17 compiler, CMake >= 3.20, network at CMake configure for git/header fetch (verified SHA-256 + pinned git tags). Links `glfw` + `OpenGL::GL` for `imgui` static lib — so OpenGL/GLFW toolchain is verified compiling on Task 1 already.
- Produces: all `model` structs/functions listed in `## Cross-Task Interface Summary`.

Prerequisite note on THIS machine (verified 2026-12-24): Visual Studio 18 Community IS installed at `C:\Program Files\Microsoft Visual Studio\18\Community` with MSVC C++ x64 tools (`cl.exe`). Use the MSVC compiler — do NOT install gcc/clang. Standalone `cmake` is not on PATH, but Visual Studio bundles CMake **4.2.3-msvc3** at:
`C:\Program Files\Microsoft Visual Studio\18\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe`
(`ctest.exe` is in that same `bin` folder; Ninja is bundled too, though the default VS generator works). CMake 4.2.3's default Visual Studio generator on this machine is `"Visual Studio 18 2026"` (explicit `-G "Visual Studio 18 2026"` works; it finds MSVC `cl.exe` without needing vcvars). In Git Bash on this machine run local configure/build/test commands with:
```bash
export PATH="/c/Program Files/Microsoft Visual Studio/18/Community/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin:$PATH"
cmake -S native/imgui -B native/imgui/build -G "Visual Studio 18 2026" -DCMAKE_BUILD_TYPE=Release
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
CMake 4.2.3 needs `CMAKE_POLICY_VERSION_MINIMUM` (already handled in `CMakeLists.txt` below). On other machines (Linux/macOS CI or dev boxes) standard `cmake` on PATH is used:
- Ubuntu/Debian: `sudo apt-get update && sudo apt-get install -y build-essential cmake git pkg-config libgl1-mesa-dev xorg-dev ca-certificates`.
- macOS: `xcode-select --install` and `brew install cmake`.

- [ ] **Step 1: Write CMakeLists, `.gitignore`, `model.hpp`, failing `unit_tests.cpp` and `model.cpp` stubs**

Create `native/imgui/.gitignore`:
```
/build/
```

Create `native/imgui/CMakeLists.txt`:
```cmake
cmake_minimum_required(VERSION 3.20...3.31)
project(llmquota_imgui LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# CMake 4 rejects cmake_minimum_required < 3.5 in subprojects (GLFW 3.4 declares 3.4).
if(CMAKE_VERSION VERSION_GREATER_EQUAL "4.0")
  set(CMAKE_POLICY_VERSION_MINIMUM 3.5 CACHE STRING "" FORCE)
endif()

if(MSVC)
  add_compile_options(/utf-8)
endif()

include(FetchContent)
find_package(OpenGL REQUIRED)
find_package(Threads REQUIRED)

# GLFW 3.4 builds X11 on Linux by default here (Wayland disabled so pure X11 / XWayland works with fewer headers).
set(GLFW_BUILD_DOCS OFF CACHE BOOL "" FORCE)
set(GLFW_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(GLFW_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(GLFW_INSTALL OFF CACHE BOOL "" FORCE)
set(GLFW_BUILD_WAYLAND OFF CACHE BOOL "" FORCE)
FetchContent_Declare(glfw GIT_REPOSITORY https://github.com/glfw/glfw.git GIT_TAG 3.4 GIT_SHALLOW TRUE)
FetchContent_MakeAvailable(glfw)

# Dear ImGui ships no root CMakeLists — compile its 4 core units + GLFW/GL3 backends into one static lib.
FetchContent_Declare(imgui GIT_REPOSITORY https://github.com/ocornut/imgui.git GIT_TAG v1.91.8 GIT_SHALLOW TRUE)
FetchContent_GetProperties(imgui)
if(NOT imgui_POPULATED)
  FetchContent_Populate(imgui)
endif()

add_library(imgui STATIC
  ${imgui_SOURCE_DIR}/imgui.cpp
  ${imgui_SOURCE_DIR}/imgui_draw.cpp
  ${imgui_SOURCE_DIR}/imgui_tables.cpp
  ${imgui_SOURCE_DIR}/imgui_widgets.cpp
  ${imgui_SOURCE_DIR}/backends/imgui_impl_glfw.cpp
  ${imgui_SOURCE_DIR}/backends/imgui_impl_opengl3.cpp
)
target_include_directories(imgui PUBLIC ${imgui_SOURCE_DIR} ${imgui_SOURCE_DIR}/backends)
target_link_libraries(imgui PUBLIC glfw OpenGL::GL ${CMAKE_DL_LIBS})
if(APPLE)
  target_compile_definitions(imgui PRIVATE GL_SILENCE_DEPRECATION)
endif()

# Pinned single headers (SHA-256 verified). Avoids running cpp-httplib CMake (which auto-enables OpenSSL/zlib/brotli).
set(LQ_HDR_DIR "${CMAKE_BINARY_DIR}/third_party/include")
file(MAKE_DIRECTORY "${LQ_HDR_DIR}" "${LQ_HDR_DIR}/nlohmann" "${LQ_HDR_DIR}/doctest")

function(lq_download_header url dest sha)
  set(status "")
  file(DOWNLOAD "${url}" "${dest}" EXPECTED_HASH "SHA256=${sha}" TLS_VERIFY ON TIMEOUT 60 STATUS status)
  list(GET status 0 code)
  if(NOT code EQUAL 0)
    message(FATAL_ERROR "Header download failed for ${url}: ${status}")
  endif()
endfunction()

lq_download_header(
  "https://raw.githubusercontent.com/yhirose/cpp-httplib/v0.18.5/httplib.h"
  "${LQ_HDR_DIR}/httplib.h"
  "9b0c6b513681627b7757f8474d1eb79d4fb72cc7edc42844b9beb8676451aa10")
lq_download_header(
  "https://raw.githubusercontent.com/nlohmann/json/v3.11.3/single_include/nlohmann/json.hpp"
  "${LQ_HDR_DIR}/nlohmann/json.hpp"
  "9bea4c8066ef4a1c206b2be5a36302f8926f7fdc6087af5d20b417d0cf103ea6")
lq_download_header(
  "https://raw.githubusercontent.com/doctest/doctest/v2.4.11/doctest/doctest.h"
  "${LQ_HDR_DIR}/doctest/doctest.h"
  "44faa038e9c3f9728efbda143748d01124ea0a27f4bf78f35a15d8fab2e039fb")

add_library(lq_headers INTERFACE)
target_include_directories(lq_headers SYSTEM INTERFACE "${LQ_HDR_DIR}")

add_library(llmquota_core STATIC src/model.cpp)
target_link_libraries(llmquota_core PUBLIC lq_headers Threads::Threads)
if(WIN32)
  target_link_libraries(llmquota_core PUBLIC ws2_32)
endif()

enable_testing()
add_executable(unit_tests tests/unit_tests.cpp)
target_link_libraries(unit_tests PRIVATE llmquota_core)
add_test(NAME unit COMMAND unit_tests)
```

Note: `file(DOWNLOAD)` with `EXPECTED_HASH` skips re-download when cached file hash matches and re-downloads on mismatch; `STATUS` check turns network failure into a clear configure `FATAL_ERROR`.

Create `native/imgui/src/model.hpp` with exact declarations:

```cpp
#pragma once
#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace lq {

struct Rgb { int r = 0; int g = 0; int b = 0; };

struct Capacity {
    double used_pct = 0.0;
    long long reset_in_seconds = 0;
    std::optional<double> limit_window_hours;
    std::optional<std::string> resets_at;
    std::optional<double> balance_usd;
    std::optional<double> balance_credits;
    std::optional<double> spend_usd;
    std::optional<std::string> limit_label;
    std::optional<bool> backup_enabled;
    std::optional<double> balance_count;
    std::optional<std::string> balance_unit_label;
    std::optional<bool> reset_unknown;
};

struct Bucket {
    std::string model_id;
    std::string provider;
    std::optional<std::string> account;
    std::string display_name;
    std::optional<std::string> window_label;
    std::string tier_type;
    Capacity capacity;
    std::string waste_risk;
    long long routing_priority = 0;
    bool unavailable = false;
    std::optional<std::string> unavailable_reason;
    bool info_only = false;
    std::optional<std::string> notes;
};

struct CardWindow { std::string id, label, kind; std::optional<double> hours; };

struct CardSpec {
    std::string id;
    std::string label;
    std::string palette = "zinc";
    std::optional<std::string> url;
    std::optional<std::string> website;
    bool shown = true;
    long long order = 0;
    std::vector<CardWindow> windows;
};

struct StatusGroup { long long count = 0; std::vector<std::string> providers; };

struct Summary {
    StatusGroup available, backup, critical, high, exhausted, unavailable, metered;
    std::optional<Bucket> top_recommendation;
};

struct AlertItem { std::string id, message; };

struct DashboardData {
    std::string generated_at, source;
    std::vector<Bucket> buckets;
    std::vector<CardSpec> cards;
    std::vector<AlertItem> alerts;
    Summary summary;
};

enum class StatusKind { Unavailable, Cooldown, Metered, Info, Critical, High, Moderate, Low, None };

struct CardRow { Bucket bucket; std::string label; };

struct CardGroup {
    std::string key, provider, account, title, sort_label, palette, console_url;
    bool has_account = false;
    std::vector<CardRow> rows;
};

std::optional<DashboardData> parse_dashboard(const std::string& body);
StatusKind status_kind(const Bucket& b);
const char* status_label(StatusKind s);
Rgb status_rgb(StatusKind s);
Rgb bar_rgb(double used_pct);
Rgb palette_rgb(const std::string& name);
const char* classify_window(const CardSpec* spec, const Bucket& b);
std::string window_label(const CardSpec* spec, const Bucket& b);
std::vector<CardGroup> build_groups(const std::vector<CardSpec>& cards, const std::vector<Bucket>& buckets);
std::string format_usd(double n);
std::string trim_num(double n);
std::string row_value_text(const Bucket& b);
std::optional<std::string> row_note(const Bucket& b);
std::string weekly_remaining_text(double used_pct);
std::optional<long long> parse_iso8601_epoch(const std::string& s);
long long reset_seconds(const Capacity& cap, long long now_epoch);
std::string format_duration(long long seconds);
std::string format_reset_label(const Capacity& cap, long long now_epoch);
long long now_epoch_seconds();
int card_columns(float avail_w);

} // namespace lq
```

Create `native/imgui/tests/unit_tests.cpp` with full test cases for Task 1. Pure functions in `model.cpp` are stubbed with `throw std::runtime_error("not implemented");` so doctest records test failures cleanly (RED), while `parse_dashboard` stub also throws `std::runtime_error("not implemented")`.

```cpp
#define DOCTEST_CONFIG_IMPLEMENT_WITH_MAIN
#include <doctest/doctest.h>

#include "model.hpp"

#include <cmath>

namespace {
const char* FIXTURE = R"JSON({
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
})JSON";

lq::Bucket mk_bucket(const std::string& id, const std::string& provider) {
    lq::Bucket b;
    b.model_id = id;
    b.provider = provider;
    b.display_name = id;
    b.tier_type = "periodic_fixed";
    b.waste_risk = "MODERATE";
    b.routing_priority = 10;
    return b;
}
} // namespace

TEST_CASE("model: fixture groups visibility suppression and order") {
    auto d = lq::parse_dashboard(FIXTURE);
    REQUIRE(d.has_value());
    CHECK(d->summary.available.count == 1);
    CHECK(d->alerts.size() == 1);
    REQUIRE(d->summary.top_recommendation.has_value());
    CHECK(d->summary.top_recommendation->model_id == "claude-5h");

    auto groups = lq::build_groups(d->cards, d->buckets);
    REQUIRE(groups.size() == 3);
    CHECK(groups[0].title == "Claude");
    CHECK(groups[0].console_url == "https://claude.ai");
    REQUIRE(groups[0].rows.size() == 3);
    CHECK(groups[0].rows[0].bucket.model_id == "claude-5h");
    CHECK(groups[0].rows[0].label == "5h session");
    CHECK(groups[0].rows[1].bucket.model_id == "claude-weekly");
    CHECK(groups[0].rows[1].label == "Weekly");
    CHECK(groups[0].rows[2].bucket.model_id == "claude-backup");

    CHECK(groups[1].provider == "gemini");
    CHECK(groups[1].has_account);
    CHECK(groups[1].account == "a@example.com");
    CHECK(groups[1].title == std::string("Gemini") + " \xc2\xb7 " + "a@example.com");
    REQUIRE(groups[1].rows.size() == 1);
    CHECK(groups[1].rows[0].bucket.model_id == "gemini-weekly");

    CHECK(groups[2].provider == "orphan");
    CHECK(groups[2].title == "orphan");
    CHECK(groups[2].console_url.empty());
    REQUIRE(groups[2].rows.size() == 1);
    CHECK(lq::status_kind(groups[2].rows[0].bucket) == lq::StatusKind::Unavailable);
    CHECK(lq::row_value_text(groups[2].rows[0].bucket) == "no credential");
}

TEST_CASE("model: status precedence and labels") {
    lq::Bucket b = mk_bucket("x-5h", "x");
    CHECK(lq::status_kind(b) == lq::StatusKind::Moderate);
    CHECK(std::string(lq::status_label(lq::status_kind(b))) == "MODERATE");
    b.waste_risk = "CRITICAL";
    CHECK(std::string(lq::status_label(lq::status_kind(b))) == "CRITICAL");
    b.tier_type = "metered";
    CHECK(lq::status_kind(b) == lq::StatusKind::Metered);
    CHECK(std::string(lq::status_label(lq::status_kind(b))) == "METERED");
    b.info_only = true;
    CHECK(lq::status_kind(b) == lq::StatusKind::Info);
    CHECK(std::string(lq::status_label(lq::status_kind(b))) == "INFO");
    b.info_only = false;
    b.tier_type = "periodic_fixed";
    b.routing_priority = 999;
    CHECK(lq::status_kind(b) == lq::StatusKind::Cooldown);
    CHECK(std::string(lq::status_label(lq::status_kind(b))) == "COOLDOWN");
    b.unavailable = true;
    CHECK(lq::status_kind(b) == lq::StatusKind::Unavailable);
    CHECK(std::string(lq::status_label(lq::status_kind(b))) == "UNAVAILABLE");
    lq::Bucket n = mk_bucket("n", "n");
    n.waste_risk = "SOMETHING_NEW";
    CHECK(lq::status_kind(n) == lq::StatusKind::None);
    CHECK(std::string(lq::status_label(lq::status_kind(n))) == "NONE");
}

TEST_CASE("model: colors") {
    auto eq = [](lq::Rgb c, int r, int g, int b) { CHECK(c.r == r); CHECK(c.g == g); CHECK(c.b == b); };
    eq(lq::bar_rgb(95.0), 220, 38, 38);
    eq(lq::bar_rgb(80.0), 249, 115, 22);
    eq(lq::bar_rgb(60.0), 245, 158, 11);
    eq(lq::bar_rgb(40.0), 14, 165, 233);
    eq(lq::bar_rgb(20.0), 16, 185, 129);
    eq(lq::bar_rgb(0.0), 52, 211, 153);
    eq(lq::palette_rgb("orange"), 253, 186, 116);
    eq(lq::palette_rgb("blue"), 147, 197, 253);
    eq(lq::palette_rgb("nope"), 212, 212, 216);
    eq(lq::status_rgb(lq::StatusKind::Critical), 245, 158, 11);
    eq(lq::status_rgb(lq::StatusKind::Cooldown), 239, 68, 68);
}

TEST_CASE("model: classify and value text rules") {
    lq::Bucket b = mk_bucket("foo-5h", "foo");
    CHECK(std::string(lq::classify_window(nullptr, b)) == "five_hour");
    CHECK(lq::window_label(nullptr, b) == "foo-5h");
    b.window_label = "custom";
    CHECK(lq::window_label(nullptr, b) == "custom");

    lq::Bucket info = mk_bucket("p", "perplexity");
    info.tier_type = "metered";
    info.info_only = true;
    info.notes = "ready";
    info.capacity.balance_count = 25.0;
    info.capacity.balance_unit_label = "queries";
    CHECK(lq::row_value_text(info) == "25 queries");
    REQUIRE(lq::row_note(info).has_value());
    CHECK(*lq::row_note(info) == "ready");
    info.capacity.balance_count.reset();
    CHECK(lq::row_value_text(info) == "ready");
    CHECK(!lq::row_note(info).has_value());

    lq::Bucket m = mk_bucket("m", "m");
    m.tier_type = "metered";
    m.capacity.balance_usd = 12.34;
    CHECK(lq::row_value_text(m) == "$12.34");
    CHECK(lq::format_usd(0.0) == "$0.00");
    CHECK(lq::format_usd(0.005) == "$0.0050");
    m.capacity.balance_usd.reset();
    m.capacity.balance_credits = 100.0;
    CHECK(lq::row_value_text(m) == "100 credits");
    m.capacity.balance_credits.reset();
    m.capacity.spend_usd = 3.5;
    CHECK(lq::row_value_text(m) == "$3.50 spend");
    CHECK(lq::trim_num(20.0) == "20");
    CHECK(lq::trim_num(20.25) == "20.2");
    CHECK(lq::weekly_remaining_text(23.0) == "77%");
    CHECK(lq::weekly_remaining_text(41.0) == "59%");
    CHECK(lq::weekly_remaining_text(23.5) == "76.5%");
    CHECK(lq::weekly_remaining_text(100.0) == "0%");
    CHECK(lq::weekly_remaining_text(105.0) == "0%");
    CHECK(lq::weekly_remaining_text(-5.0) == "100%");
}

TEST_CASE("model: reset countdown and ISO epoch parser") {
    CHECK(lq::format_duration(0) == "now");
    CHECK(lq::format_duration(45) == "45s");
    CHECK(lq::format_duration(600) == "10m");
    CHECK(lq::format_duration(3661) == "1h 1m");
    CHECK(lq::format_duration(90000) == "1d 1h");

    CHECK(lq::parse_iso8601_epoch("1970-01-01T00:00:00Z").value_or(-1) == 0);
    REQUIRE(lq::parse_iso8601_epoch("2026-01-02T03:04:05Z").has_value());
    CHECK(*lq::parse_iso8601_epoch("2026-01-02T03:04:05Z") == 1767323045LL);
    CHECK(lq::parse_iso8601_epoch("2026-01-02T05:04:05+02:00").value_or(0) == 1767323045LL);
    CHECK(lq::parse_iso8601_epoch("2026-01-02T03:04:05.123Z").value_or(0) == 1767323045LL);
    CHECK(lq::parse_iso8601_epoch("2026-01-02T05:04:05+0200").value_or(0) == 1767323045LL);
    CHECK(!lq::parse_iso8601_epoch("not-a-date").has_value());

    lq::Capacity c;
    c.reset_in_seconds = 10;
    CHECK(lq::format_reset_label(c, 0) == "10s");
    c.reset_unknown = true;
    CHECK(lq::format_reset_label(c, 0) == "unknown");
    c.reset_unknown = false;
    c.resets_at = "2026-01-02T03:04:05Z";
    CHECK(lq::reset_seconds(c, 1767323045LL - 3661LL) == 3661LL);
    CHECK(lq::format_reset_label(c, 1767323045LL - 3661LL) == "1h 1m");
    c.resets_at = "2026-01-02T05:04:05+02:00";
    CHECK(lq::reset_seconds(c, 1767323045LL - 3661LL) == 3661LL);
    c.resets_at = "not-a-date";
    CHECK(lq::reset_seconds(c, 0) == 10);
}

TEST_CASE("model: card_columns clamps") {
    CHECK(lq::card_columns(100.0f) == 1);
    CHECK(lq::card_columns(760.0f) == 2);
    CHECK(lq::card_columns(1140.0f) == 3);
    CHECK(lq::card_columns(5000.0f) == 4);
    CHECK(lq::card_columns(0.0f) == 1);
}
```

Note `card_columns` thresholds: `/ 380.0f` so 760 → 2 and 1140 → 3 (matches test values 760/1140; use `avail_w / 380.0f` consistently — slightly wider cards than egui's 360 min, suited to ImGui full-window width).

Create `native/imgui/src/model.cpp` with this exact stub translation unit (all 19 declared functions present so the linker resolves `unit_tests.cpp`; every test fails at runtime with `not implemented`):

```cpp
#include "model.hpp"
#include <stdexcept>

namespace lq {

std::optional<DashboardData> parse_dashboard(const std::string&) { throw std::runtime_error("not implemented"); }
StatusKind status_kind(const Bucket&) { throw std::runtime_error("not implemented"); }
const char* status_label(StatusKind) { throw std::runtime_error("not implemented"); }
Rgb status_rgb(StatusKind) { throw std::runtime_error("not implemented"); }
Rgb bar_rgb(double) { throw std::runtime_error("not implemented"); }
Rgb palette_rgb(const std::string&) { throw std::runtime_error("not implemented"); }
const char* classify_window(const CardSpec*, const Bucket&) { throw std::runtime_error("not implemented"); }
std::string window_label(const CardSpec*, const Bucket&) { throw std::runtime_error("not implemented"); }
std::vector<CardGroup> build_groups(const std::vector<CardSpec>&, const std::vector<Bucket>&) { throw std::runtime_error("not implemented"); }
std::string format_usd(double) { throw std::runtime_error("not implemented"); }
std::string trim_num(double) { throw std::runtime_error("not implemented"); }
std::string row_value_text(const Bucket&) { throw std::runtime_error("not implemented"); }
std::optional<std::string> row_note(const Bucket&) { throw std::runtime_error("not implemented"); }
std::string weekly_remaining_text(double) { throw std::runtime_error("not implemented"); }
std::optional<long long> parse_iso8601_epoch(const std::string&) { throw std::runtime_error("not implemented"); }
long long reset_seconds(const Capacity&, long long) { throw std::runtime_error("not implemented"); }
std::string format_duration(long long) { throw std::runtime_error("not implemented"); }
std::string format_reset_label(const Capacity&, long long) { throw std::runtime_error("not implemented"); }
long long now_epoch_seconds() { throw std::runtime_error("not implemented"); }
int card_columns(float) { throw std::runtime_error("not implemented"); }

} // namespace lq
```

- [ ] **Step 2: Configure and run tests to verify RED**

Run:
```bash
cmake -S native/imgui -B native/imgui/build -DCMAKE_BUILD_TYPE=Release
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: CMake configure + compile succeed (this also compiles GLFW + ImGui static lib — OpenGL toolchain works). `ctest` FAILS (all 6 test cases fail with exception `not implemented`). This is the intended RED state.

- [ ] **Step 3: Implement `model.cpp` completely**

Replace `native/imgui/src/model.cpp` with:

```cpp
#include "model.hpp"

#include <nlohmann/json.hpp>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cctype>
#include <locale>
#include <map>
#include <set>
#include <sstream>
#include <tuple>
#include <unordered_map>
#include <unordered_set>

namespace lq {
namespace {

using nlohmann::json;

constexpr long long EXHAUSTED_PRIORITY = 999;

std::optional<double> opt_double(const json& j, const char* k) {
    if (!j.is_object()) return std::nullopt;
    auto it = j.find(k);
    if (it == j.end() || it->is_null() || !it->is_number()) return std::nullopt;
    return it->get<double>();
}

std::optional<bool> opt_bool(const json& j, const char* k) {
    if (!j.is_object()) return std::nullopt;
    auto it = j.find(k);
    if (it == j.end() || it->is_null() || !it->is_boolean()) return std::nullopt;
    return it->get<bool>();
}

std::optional<std::string> opt_str(const json& j, const char* k) {
    if (!j.is_object()) return std::nullopt;
    auto it = j.find(k);
    if (it == j.end() || it->is_null() || !it->is_string()) return std::nullopt;
    return it->get<std::string>();
}

std::string str_or(const json& j, const char* k, const std::string& def) {
    return opt_str(j, k).value_or(def);
}

double num_or(const json& j, const char* k, double def) {
    return opt_double(j, k).value_or(def);
}

long long int_or(const json& j, const char* k, long long def) {
    return static_cast<long long>(num_or(j, k, static_cast<double>(def)));
}

bool bool_or(const json& j, const char* k, bool def) {
    return opt_bool(j, k).value_or(def);
}

Capacity parse_capacity(const json& j) {
    Capacity c;
    if (!j.is_object()) return c;
    c.used_pct = num_or(j, "used_pct", 0.0);
    c.reset_in_seconds = int_or(j, "reset_in_seconds", 0);
    c.limit_window_hours = opt_double(j, "limit_window_hours");
    c.resets_at = opt_str(j, "resets_at");
    c.balance_usd = opt_double(j, "balance_usd");
    c.balance_credits = opt_double(j, "balance_credits");
    c.spend_usd = opt_double(j, "spend_usd");
    c.limit_label = opt_str(j, "limit_label");
    c.backup_enabled = opt_bool(j, "backup_enabled");
    c.balance_count = opt_double(j, "balance_count");
    c.balance_unit_label = opt_str(j, "balance_unit_label");
    c.reset_unknown = opt_bool(j, "reset_unknown");
    return c;
}

std::optional<Bucket> parse_bucket(const json& j) {
    if (!j.is_object()) return std::nullopt;
    auto id = opt_str(j, "model_id");
    auto prov = opt_str(j, "provider");
    if (!id || !prov) return std::nullopt;
    Bucket b;
    b.model_id = *id;
    b.provider = *prov;
    b.account = opt_str(j, "account");
    b.display_name = str_or(j, "display_name", "");
    b.window_label = opt_str(j, "window_label");
    b.tier_type = str_or(j, "tier_type", "");
    if (j.contains("capacity") && j["capacity"].is_object()) {
        b.capacity = parse_capacity(j["capacity"]);
    }
    b.waste_risk = str_or(j, "waste_risk", "");
    b.routing_priority = int_or(j, "routing_priority", 0);
    b.unavailable = bool_or(j, "unavailable", false);
    b.unavailable_reason = opt_str(j, "unavailable_reason");
    b.info_only = bool_or(j, "info_only", false);
    b.notes = opt_str(j, "notes");
    return b;
}

std::optional<CardSpec> parse_card(const json& j) {
    if (!j.is_object()) return std::nullopt;
    auto id = opt_str(j, "id");
    if (!id) return std::nullopt;
    CardSpec c;
    c.id = *id;
    c.label = str_or(j, "label", "");
    c.palette = str_or(j, "palette", "zinc");
    c.url = opt_str(j, "url");
    c.website = opt_str(j, "website");
    c.shown = bool_or(j, "shown", true);
    c.order = int_or(j, "order", 0);
    if (j.contains("windows") && j["windows"].is_array()) {
        for (const auto& wj : j["windows"]) {
            if (!wj.is_object()) return std::nullopt;
            auto wid = opt_str(wj, "id");
            if (!wid) return std::nullopt;
            CardWindow w;
            w.id = *wid;
            w.label = str_or(wj, "label", "");
            w.kind = str_or(wj, "kind", "");
            w.hours = opt_double(wj, "hours");
            c.windows.push_back(std::move(w));
        }
    }
    return c;
}

StatusGroup parse_group(const json& j) {
    StatusGroup g;
    if (!j.is_object()) return g;
    g.count = int_or(j, "count", 0);
    if (j.contains("providers") && j["providers"].is_array()) {
        for (const auto& p : j["providers"]) {
            if (p.is_string()) g.providers.push_back(p.get<std::string>());
        }
    }
    return g;
}

const CardWindow* spec_window(const CardSpec* spec, const Bucket& b) {
    if (!spec) return nullptr;
    for (const auto& w : spec->windows) {
        if (w.id == b.model_id) return &w;
    }
    return nullptr;
}

std::string lower_ascii(std::string s) {
    for (char& ch : s) ch = static_cast<char>(std::tolower(static_cast<unsigned char>(ch)));
    return s;
}

bool ends_with(const std::string& s, const std::string& suffix) {
    return s.size() >= suffix.size() && s.compare(s.size() - suffix.size(), suffix.size(), suffix) == 0;
}

bool is_suppressed(const CardSpec* spec, const Bucket& b, const std::vector<Bucket>& group) {
    if (b.unavailable || std::string(classify_window(spec, b)) != "five_hour" || b.capacity.used_pct > 0.0) {
        return false;
    }
    for (const auto& o : group) {
        if (o.provider == b.provider && o.account == b.account &&
            std::string(classify_window(spec, o)) == "weekly" && o.capacity.used_pct >= 100.0) {
            return true;
        }
    }
    return false;
}

std::tuple<int, int, long long> order_key(const CardSpec* spec, const Bucket& b) {
    int oa = static_cast<int>(spec ? spec->windows.size() : 0);
    if (spec) {
        for (size_t i = 0; i < spec->windows.size(); ++i) {
            if (spec->windows[i].id == b.model_id) {
                oa = static_cast<int>(i);
                break;
            }
        }
    }
    int am = b.tier_type == "metered" ? 1 : 0;
    double hours = 999.0;
    if (const CardWindow* w = spec_window(spec, b); w && w->hours) hours = *w->hours;
    else if (b.capacity.limit_window_hours) hours = *b.capacity.limit_window_hours;
    return std::make_tuple(oa, am, static_cast<long long>(std::llround(hours * 1000.0)));
}

long long days_from_civil(int y, unsigned m, unsigned d) {
    y -= m <= 2;
    const int era = (y >= 0 ? y : y - 399) / 400;
    const unsigned yoe = static_cast<unsigned>(y - era * 400);
    const unsigned doy = (153u * (m + (m > 2 ? -3 : 9)) + 2u) / 5u + d - 1u;
    const unsigned doe = yoe * 365u + yoe / 4u - yoe / 100u + doy;
    return static_cast<long long>(era) * 146097LL + static_cast<long long>(doe) - 719468LL;
}

int parse_fixed_digits(const std::string& s, size_t pos, size_t len) {
    if (pos + len > s.size()) return -1;
    int v = 0;
    for (size_t i = pos; i < pos + len; ++i) {
        unsigned char ch = static_cast<unsigned char>(s[i]);
        if (ch < '0' || ch > '9') return -1;
        v = v * 10 + (ch - '0');
    }
    return v;
}

std::string fmt_fixed(double n, int decimals) {
    std::ostringstream oss;
    oss.imbue(std::locale::classic());
    oss.setf(std::ios::fixed, std::ios::floatfield);
    oss.precision(decimals);
    oss << n;
    return oss.str();
}

} // namespace

std::optional<DashboardData> parse_dashboard(const std::string& body) {
    try {
        json root = json::parse(body, nullptr, false);
        if (root.is_discarded() || !root.is_object()) return std::nullopt;
        DashboardData d;
        if (auto it = root.find("state"); it != root.end() && it->is_object()) {
            d.generated_at = str_or(*it, "generated_at", "");
            d.source = str_or(*it, "source", "");
            if (it->contains("buckets") && (*it)["buckets"].is_array()) {
                for (const auto& bj : (*it)["buckets"]) {
                    auto b = parse_bucket(bj);
                    if (!b) return std::nullopt;
                    d.buckets.push_back(std::move(*b));
                }
            }
        }
        if (auto it = root.find("cards"); it != root.end() && it->is_array()) {
            for (const auto& cj : *it) {
                auto c = parse_card(cj);
                if (!c) return std::nullopt;
                d.cards.push_back(std::move(*c));
            }
        }
        if (auto it = root.find("summary"); it != root.end() && it->is_object()) {
            const json& s = *it;
            d.summary.available = parse_group(s.value("available", json::object()));
            d.summary.backup = parse_group(s.value("backup", json::object()));
            d.summary.critical = parse_group(s.value("critical", json::object()));
            d.summary.high = parse_group(s.value("high", json::object()));
            d.summary.exhausted = parse_group(s.value("exhausted", json::object()));
            d.summary.unavailable = parse_group(s.value("unavailable", json::object()));
            d.summary.metered = parse_group(s.value("metered", json::object()));
            if (s.contains("top_recommendation") && s["top_recommendation"].is_object()) {
                d.summary.top_recommendation = parse_bucket(s["top_recommendation"]);
            }
        }
        if (auto it = root.find("alerts"); it != root.end() && it->is_array()) {
            for (const auto& aj : *it) {
                if (!aj.is_object()) continue;
                d.alerts.push_back(AlertItem{str_or(aj, "id", ""), str_or(aj, "message", "")});
            }
        }
        return d;
    } catch (...) {
        return std::nullopt;
    }
}

StatusKind status_kind(const Bucket& b) {
    if (b.unavailable) return StatusKind::Unavailable;
    if (b.info_only) return StatusKind::Info;
    if (b.routing_priority == EXHAUSTED_PRIORITY) return StatusKind::Cooldown;
    if (b.tier_type == "metered") return StatusKind::Metered;
    if (b.waste_risk == "CRITICAL") return StatusKind::Critical;
    if (b.waste_risk == "HIGH") return StatusKind::High;
    if (b.waste_risk == "MODERATE") return StatusKind::Moderate;
    if (b.waste_risk == "LOW") return StatusKind::Low;
    return StatusKind::None;
}

const char* status_label(StatusKind s) {
    switch (s) {
        case StatusKind::Unavailable: return "UNAVAILABLE";
        case StatusKind::Cooldown: return "COOLDOWN";
        case StatusKind::Metered: return "METERED";
        case StatusKind::Info: return "INFO";
        case StatusKind::Critical: return "CRITICAL";
        case StatusKind::High: return "HIGH";
        case StatusKind::Moderate: return "MODERATE";
        case StatusKind::Low: return "LOW";
        case StatusKind::None: return "NONE";
    }
    return "NONE";
}

Rgb status_rgb(StatusKind s) {
    switch (s) {
        case StatusKind::Unavailable: return {113, 113, 122};
        case StatusKind::Cooldown: return {239, 68, 68};
        case StatusKind::Metered: return {59, 130, 246};
        case StatusKind::Info: return {161, 161, 170};
        case StatusKind::Critical: return {245, 158, 11};
        case StatusKind::High: return {249, 115, 22};
        case StatusKind::Moderate: return {16, 185, 129};
        case StatusKind::Low: return {34, 197, 94};
        case StatusKind::None: return {161, 161, 170};
    }
    return {161, 161, 170};
}

Rgb bar_rgb(double used_pct) {
    if (used_pct >= 95.0) return {220, 38, 38};
    if (used_pct >= 80.0) return {249, 115, 22};
    if (used_pct >= 60.0) return {245, 158, 11};
    if (used_pct >= 40.0) return {14, 165, 233};
    if (used_pct >= 20.0) return {16, 185, 129};
    return {52, 211, 153};
}

Rgb palette_rgb(const std::string& name) {
    if (name == "orange") return {253, 186, 116};
    if (name == "emerald") return {110, 231, 183};
    if (name == "indigo") return {165, 180, 252};
    if (name == "sky") return {125, 211, 252};
    if (name == "fuchsia") return {240, 171, 252};
    if (name == "blue") return {147, 197, 253};
    if (name == "teal") return {94, 234, 212};
    if (name == "violet") return {196, 181, 253};
    if (name == "rose") return {253, 164, 175};
    if (name == "amber") return {252, 211, 77};
    return {212, 212, 216};
}

const char* classify_window(const CardSpec* spec, const Bucket& b) {
    if (const CardWindow* w = spec_window(spec, b); w) {
        static const std::set<std::string> kinds = {"five_hour", "weekly", "daily", "monthly", "metered", "other"};
        if (kinds.count(w->kind)) {
            // Stable string literals for the 6 known kinds.
            if (w->kind == "five_hour") return "five_hour";
            if (w->kind == "weekly") return "weekly";
            if (w->kind == "daily") return "daily";
            if (w->kind == "monthly") return "monthly";
            if (w->kind == "metered") return "metered";
            return "other";
        }
    }
    double hours = -1.0;
    bool has_hours = false;
    if (const CardWindow* w = spec_window(spec, b); w && w->hours) {
        hours = *w->hours;
        has_hours = true;
    } else if (b.capacity.limit_window_hours) {
        hours = *b.capacity.limit_window_hours;
        has_hours = true;
    }
    std::string label = lower_ascii((b.window_label ? *b.window_label : "") + std::string(" ") + b.display_name);
    if ((has_hours && hours == 5.0) || ends_with(b.model_id, "-5h") ||
        label.find("5h") != std::string::npos || label.find("5-hour") != std::string::npos ||
        label.find("5 hour") != std::string::npos) {
        return "five_hour";
    }
    if ((has_hours && hours == 168.0) || label.find("weekly") != std::string::npos) return "weekly";
    if (b.tier_type == "metered") return "metered";
    return "other";
}

std::string window_label(const CardSpec* spec, const Bucket& b) {
    if (const CardWindow* w = spec_window(spec, b); w && !w->label.empty()) return w->label;
    if (b.window_label && !b.window_label->empty()) return *b.window_label;
    if (!b.display_name.empty()) return b.display_name;
    return b.model_id;
}

std::vector<CardGroup> build_groups(const std::vector<CardSpec>& cards, const std::vector<Bucket>& buckets) {
    std::unordered_map<std::string, const CardSpec*> by_id;
    std::unordered_set<std::string> hidden;
    for (const auto& c : cards) {
        by_id[c.id] = &c;
        if (!c.shown) hidden.insert(c.id);
    }
    std::map<std::string, std::vector<Bucket>> raw;
    for (const auto& b : buckets) {
        if (hidden.count(b.provider)) continue;
        std::string key = b.provider + ":" + (b.account ? *b.account : "");
        raw[key].push_back(b);
    }

    std::vector<CardGroup> out;
    out.reserve(raw.size());
    for (auto& kv : raw) {
        const std::vector<Bucket>& rows = kv.second;
        const Bucket& first = rows.front();
        CardGroup g;
        g.key = kv.first;
        g.provider = first.provider;
        if (first.account && !first.account->empty()) {
            g.account = *first.account;
            g.has_account = true;
        }
        auto it = by_id.find(g.provider);
        const CardSpec* spec = it == by_id.end() ? nullptr : it->second;
        std::string base_label = (spec && !spec->label.empty()) ? spec->label : g.provider;
        g.sort_label = base_label;
        g.title = g.has_account ? (base_label + " \xc2\xb7 " + g.account) : base_label;
        g.palette = (spec && !spec->palette.empty()) ? spec->palette : "zinc";
        if (spec) {
            if (spec->url && !spec->url->empty()) g.console_url = *spec->url;
            else if (spec->website && !spec->website->empty()) g.console_url = *spec->website;
        }

        std::vector<const Bucket*> ordered;
        for (const auto& b : rows) {
            if (!is_suppressed(spec, b, rows)) ordered.push_back(&b);
        }
        std::stable_sort(ordered.begin(), ordered.end(), [spec](const Bucket* a, const Bucket* b) {
            auto ka = order_key(spec, *a);
            auto kb = order_key(spec, *b);
            if (ka != kb) return ka < kb;
            return a->capacity.used_pct > b->capacity.used_pct;
        });
        for (const Bucket* b : ordered) {
            g.rows.push_back(CardRow{*b, window_label(spec, *b)});
        }
        out.push_back(std::move(g));
    }
    std::stable_sort(out.begin(), out.end(), [](const CardGroup& a, const CardGroup& b) {
        if (a.sort_label != b.sort_label) return a.sort_label < b.sort_label;
        if (a.has_account != b.has_account) return a.has_account < b.has_account;
        return a.account < b.account;
    });
    return out;
}

std::string trim_num(double n) {
    if (!std::isfinite(n)) return "0";
    if (std::abs(n - std::round(n)) < 1e-6) return std::to_string(static_cast<long long>(std::llround(n)));
    return fmt_fixed(n, 1);
}

std::string format_usd(double n) {
    if (!std::isfinite(n) || n == 0.0) return "$0.00";
    if (n < 0.01) return "$" + fmt_fixed(n, 4);
    return "$" + fmt_fixed(n, 2);
}

std::string row_value_text(const Bucket& b) {
    if (b.unavailable) {
        if (b.unavailable_reason) return *b.unavailable_reason;
        if (b.notes) return *b.notes;
        return "unavailable";
    }
    if (b.info_only) {
        if (b.capacity.balance_count) {
            std::string s = trim_num(*b.capacity.balance_count) + " " +
                            (b.capacity.balance_unit_label ? *b.capacity.balance_unit_label : "");
            while (!s.empty() && s.back() == ' ') s.pop_back();
            return s;
        }
        return b.notes ? *b.notes : "info";
    }
    if (b.tier_type == "metered") {
        if (b.capacity.balance_usd) return format_usd(*b.capacity.balance_usd);
        if (b.capacity.balance_credits) return trim_num(*b.capacity.balance_credits) + " credits";
        if (b.capacity.spend_usd) return format_usd(*b.capacity.spend_usd) + " spend";
    }
    return trim_num(b.capacity.used_pct) + "% used";
}

std::string weekly_remaining_text(double used_pct) {
    if (!std::isfinite(used_pct)) return "100%";
    return trim_num(std::max(0.0, std::min(100.0, 100.0 - used_pct))) + "%";
}

std::optional<std::string> row_note(const Bucket& b) {
    bool skip = (b.unavailable && !b.unavailable_reason.has_value()) ||
                (b.info_only && !b.capacity.balance_count.has_value());
    if (skip || !b.notes) return std::nullopt;
    bool all_space = b.notes->find_first_not_of(" \t\r\n") == std::string::npos;
    if (all_space) return std::nullopt;
    return b.notes;
}

std::optional<long long> parse_iso8601_epoch(const std::string& s) {
    if (s.size() < 20) return std::nullopt;
    if (s[4] != '-' || s[7] != '-' || (s[10] != 'T' && s[10] != 't' && s[10] != ' ') ||
        s[13] != ':' || s[16] != ':') {
        return std::nullopt;
    }
    int y = parse_fixed_digits(s, 0, 4);
    int m = parse_fixed_digits(s, 5, 2);
    int d = parse_fixed_digits(s, 8, 2);
    int hh = parse_fixed_digits(s, 11, 2);
    int mm = parse_fixed_digits(s, 14, 2);
    int ss = parse_fixed_digits(s, 17, 2);
    if (y < 0 || m < 1 || m > 12 || d < 1 || d > 31 || hh < 0 || hh > 23 || mm < 0 || mm > 59 || ss < 0 || ss > 60) {
        return std::nullopt;
    }
    size_t i = 19;
    if (i < s.size() && s[i] == '.') {
        ++i;
        size_t start = i;
        while (i < s.size() && std::isdigit(static_cast<unsigned char>(s[i]))) ++i;
        if (i == start) return std::nullopt;
    }
    long long offset_sec = 0;
    std::string tz = s.substr(i);
    if (tz == "Z" || tz == "z") {
        offset_sec = 0;
    } else if ((tz.size() == 6 && tz[3] == ':') || tz.size() == 5) {
        char sign = tz[0];
        if (sign != '+' && sign != '-') return std::nullopt;
        int oh = parse_fixed_digits(tz, 1, 2);
        int om = (tz.size() == 6) ? parse_fixed_digits(tz, 4, 2) : parse_fixed_digits(tz, 3, 2);
        if (oh < 0 || oh > 23 || om < 0 || om > 59) return std::nullopt;
        offset_sec = static_cast<long long>(oh * 3600 + om * 60) * (sign == '-' ? -1 : 1);
    } else {
        return std::nullopt;
    }
    long long base = days_from_civil(y, static_cast<unsigned>(m), static_cast<unsigned>(d)) * 86400LL +
                     hh * 3600LL + mm * 60LL + (ss == 60 ? 59 : ss);
    return base - offset_sec;
}

long long reset_seconds(const Capacity& cap, long long now_epoch) {
    if (cap.resets_at) {
        if (auto ts = parse_iso8601_epoch(*cap.resets_at)) {
            return (*ts - now_epoch) > 0 ? (*ts - now_epoch) : 0;
        }
    }
    return cap.reset_in_seconds;
}

std::string format_duration(long long seconds) {
    if (seconds <= 0) return "now";
    long long d = seconds / 86400;
    long long h = (seconds % 86400) / 3600;
    long long m = (seconds % 3600) / 60;
    if (d > 0) return std::to_string(d) + "d " + std::to_string(h) + "h";
    if (h > 0) return std::to_string(h) + "h " + std::to_string(m) + "m";
    if (m > 0) return std::to_string(m) + "m";
    return std::to_string(seconds) + "s";
}

std::string format_reset_label(const Capacity& cap, long long now_epoch) {
    if (cap.reset_unknown.value_or(false)) return "unknown";
    return format_duration(reset_seconds(cap, now_epoch));
}

long long now_epoch_seconds() {
    return std::chrono::duration_cast<std::chrono::seconds>(
               std::chrono::system_clock::now().time_since_epoch())
        .count();
}

int card_columns(float avail_w) {
    if (!std::isfinite(avail_w) || avail_w <= 0.0f) return 1;
    int n = static_cast<int>(std::floor(avail_w / 380.0f));
    return std::max(1, std::min(4, n));
}

} // namespace lq
```

Check `parse_iso8601_epoch` condition for `tz` length branch: `(tz.size() == 6 && tz[3] == ':') || tz.size() == 5` — for `tz.size() == 5` and invalid format e.g. `"ZZZZZ"` — `sign` check rejects unless starts `+`/`-`; `parse_fixed_digits` rejects non-digits. For `tz.size() == 6` with `tz[3] != ':'` e.g. `"+0200x"` → falls into `else return std::nullopt` — good. Also `s.value("available", json::object())` on `json` object `s` — `s.value(key, default)` in nlohmann 3.11 throws `type_error` if `s` not object — `s` is checked `is_object()` before — safe, and outer try/catch guards anyway.

One `classify_window` nit: `static const std::set<std::string> kinds` inside function builds heap strings once — fine, or use `std::array<const char*, 6>` without allocation; fine as written (clean enough, only called on row layout).

- [ ] **Step 4: Build and run tests to verify GREEN**

Run:
```bash
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: build succeeds with zero errors, `ctest` reports `100% tests passed, 0 tests failed out of 1` (1 CTest test binary running 6 doctest cases).

- [ ] **Step 5: Commit**

```bash
git checkout -b feat/native-imgui 2>/dev/null || git checkout feat/native-imgui
git add native/imgui/CMakeLists.txt native/imgui/.gitignore native/imgui/src/model.hpp native/imgui/src/model.cpp native/imgui/tests/unit_tests.cpp
git commit -m "feat(native): scaffold C++ ImGui project and pure quota model"
```

---

### Task 2: Service discovery, detached process launch and URL helpers (`service`)

**Files:**
- Create: `native/imgui/src/service.hpp`
- Create: `native/imgui/src/service.cpp`
- Modify: `native/imgui/CMakeLists.txt` (add `src/service.cpp` to `llmquota_core`)
- Modify: `native/imgui/tests/unit_tests.cpp` (add include + 5 test cases)

**Interfaces:**
- Consumes: C++17 `<filesystem>`, `<thread>` — nothing from `model`.
- Produces (all in `namespace lq`, declared in `service.hpp`):
  - `std::string current_os()`, `uint64_t now_ms()`
  - `std::string validate_base_url(const std::string& raw)` — normalized base or `""` on invalid
  - `std::filesystem::path find_repo_root(const std::string& explicit_root, const std::filesystem::path& cwd, const std::filesystem::path& exe, const std::function<bool(const std::filesystem::path&)>& is_file)` — returns empty path `{}` when none
  - `std::string node_program(const std::string& os, const std::string& env_node, const std::string& program_files, const std::function<bool(const std::filesystem::path&)>& is_file)`
  - `bool should_spawn(bool healthy, std::optional<uint64_t> last_spawn_ms, uint64_t now_ms_val)`
  - `bool is_safe_http_url(const std::string& url)`
  - `std::vector<std::string> open_command(const std::string& os, const std::string& url)`
  - `bool spawn_service_detached(const std::filesystem::path& root, const std::string& node_bin)`
  - `void open_url_detached(const std::string& url)`
  - `std::string resolve_node_program()`

- [ ] **Step 1: Write failing `service` tests and stubs, update CMake source list**

Edit `native/imgui/CMakeLists.txt`: replace `add_library(llmquota_core STATIC src/model.cpp)` with:

```cmake
add_library(llmquota_core STATIC src/model.cpp src/service.cpp)
```

Create `native/imgui/src/service.hpp`:
```cpp
#pragma once
#include <cstdint>
#include <filesystem>
#include <functional>
#include <optional>
#include <string>
#include <vector>

namespace lq {

std::string current_os();
uint64_t now_ms();
std::string validate_base_url(const std::string& raw);
std::filesystem::path find_repo_root(
    const std::string& explicit_root,
    const std::filesystem::path& cwd,
    const std::filesystem::path& exe,
    const std::function<bool(const std::filesystem::path&)>& is_file);
std::string node_program(const std::string& os, const std::string& env_node,
    const std::string& program_files,
    const std::function<bool(const std::filesystem::path&)>& is_file);
bool should_spawn(bool healthy, std::optional<uint64_t> last_spawn_ms, uint64_t now_ms_val);
bool is_safe_http_url(const std::string& url);
std::vector<std::string> open_command(const std::string& os, const std::string& url);
bool spawn_service_detached(const std::filesystem::path& root, const std::string& node_bin);
void open_url_detached(const std::string& url);
std::string resolve_node_program();

} // namespace lq
```

Create `native/imgui/src/service.cpp` with ONLY stubs first (pure fns `return` dummy wrong values so tests fail cleanly; OS spawn fns return `false` — Task 2 Step 3 replaces full file):
```cpp
#include "service.hpp"
namespace lq {
std::string current_os() {
#ifdef _WIN32
    return "windows";
#elif defined(__APPLE__)
    return "macos";
#else
    return "linux";
#endif
}
uint64_t now_ms() { return 0; }
std::string validate_base_url(const std::string&) { return ""; }
std::filesystem::path find_repo_root(const std::string&, const std::filesystem::path&, const std::filesystem::path&, const std::function<bool(const std::filesystem::path&)>&) { return {}; }
std::string node_program(const std::string&, const std::string&, const std::string&, const std::function<bool(const std::filesystem::path&)>&) { return ""; }
bool should_spawn(bool, std::optional<uint64_t>, uint64_t) { return true; }
bool is_safe_http_url(const std::string&) { return false; }
std::vector<std::string> open_command(const std::string&, const std::string&) { return {}; }
bool spawn_service_detached(const std::filesystem::path&, const std::string&) { return false; }
void open_url_detached(const std::string&) {}
std::string resolve_node_program() { return "node"; }
} // namespace lq
```
Note `now_ms()` stub returning `0` makes `should_spawn` stub fail pure tests. `should_spawn` stub returns `true` (wrong for healthy case).

Append to `native/imgui/tests/unit_tests.cpp` (add `#include "service.hpp"`, `#include <set>` at top alongside existing includes — edit the include block to `#include "model.hpp"\n#include "service.hpp"\n#include <set>`):

```cpp
namespace {
std::function<bool(const std::filesystem::path&)> fake_fs(std::initializer_list<const char*> paths) {
    std::set<std::filesystem::path> set;
    for (const char* p : paths) set.insert(std::filesystem::path(p).lexically_normal());
    return [set](const std::filesystem::path& p) { return set.count(p.lexically_normal()) > 0; };
}
} // namespace

TEST_CASE("service: validate_base_url loopback only") {
    CHECK(lq::validate_base_url("http://127.0.0.1:8787") == "http://127.0.0.1:8787");
    CHECK(lq::validate_base_url(" http://127.0.0.1:8787/ ") == "http://127.0.0.1:8787");
    CHECK(lq::validate_base_url("http://localhost") == "http://localhost:8787");
    CHECK(lq::validate_base_url("http://[::1]:8787") == "http://[::1]:8787");
    CHECK(lq::validate_base_url("https://127.0.0.1:8787").empty());
    CHECK(lq::validate_base_url("http://evil.example:8787").empty());
    CHECK(lq::validate_base_url("http://user:pw@127.0.0.1:8787").empty());
    CHECK(lq::validate_base_url("http://127.0.0.1:8787/api").empty());
    CHECK(lq::validate_base_url("http://127.0.0.1:8787/?x=1").empty());
    CHECK(lq::validate_base_url("http://127.0.0.1:99999").empty());
}

TEST_CASE("service: find_repo_root walks up and honors explicit") {
    auto is_file = fake_fs({"/repo/scripts/service.mjs", "/repo/package.json", "/only-pkg/package.json"});
    namespace fs = std::filesystem;
    CHECK(lq::find_repo_root("", fs::path("/repo/native/egui"), fs::path("/bin/app"), is_file) == fs::path("/repo"));
    CHECK(lq::find_repo_root("", fs::path("/nowhere"), fs::path("/repo/build/llmquota-imgui"), is_file) == fs::path("/repo"));
    CHECK(lq::find_repo_root("", fs::path("/only-pkg/sub"), fs::path("/bin/app"), is_file).empty());
    CHECK(lq::find_repo_root("/only-pkg", fs::path("/repo"), fs::path("/bin/app"), is_file).empty());
}

TEST_CASE("service: node_program and should_spawn") {
    namespace fs = std::filesystem;
    fs::path pf = fs::path("PF_ROOT");
    fs::path expected_win = pf / "nodejs" / "node.exe";
    auto is_win = [expected_win](const fs::path& p) { return p.lexically_normal() == expected_win.lexically_normal(); };
    CHECK(lq::node_program("windows", "  /custom/node-bin  ", pf.string(), is_win) == "/custom/node-bin");
    CHECK(lq::node_program("windows", "", pf.string(), is_win) == expected_win.string());
    CHECK(lq::node_program("windows", "", pf.string(), [](const fs::path&) { return false; }) == "node");
    CHECK(lq::node_program("linux", "", "/pf", [](const fs::path&) { return true; }) == "node");

    CHECK(!lq::should_spawn(true, std::nullopt, 100000));
    CHECK(lq::should_spawn(false, std::nullopt, 0));
    CHECK(!lq::should_spawn(false, std::optional<uint64_t>(1000), 15999));
    CHECK(lq::should_spawn(false, std::optional<uint64_t>(1000), 16000));
}

TEST_CASE("service: URL safety and open_command") {
    CHECK(lq::is_safe_http_url("https://claude.ai"));
    CHECK(lq::is_safe_http_url("http://127.0.0.1:8787/console"));
    CHECK(!lq::is_safe_http_url("file:///etc/passwd"));
    CHECK(!lq::is_safe_http_url("javascript:alert(1)"));
    CHECK(!lq::is_safe_http_url("https://"));
    CHECK(!lq::is_safe_http_url("http://a b.example"));

    std::vector<std::string> want_win{"rundll32", "url.dll,FileProtocolHandler", "https://claude.ai"};
    CHECK(lq::open_command("windows", "https://claude.ai") == want_win);
    CHECK(lq::open_command("macos", "https://claude.ai") == std::vector<std::string>{"open", "https://claude.ai"});
    CHECK(lq::open_command("linux", "https://claude.ai") == std::vector<std::string>{"xdg-open", "https://claude.ai"});
    CHECK(lq::open_command("linux", "file:///etc/passwd").empty());
}
```

- [ ] **Step 2: Build and run tests to verify RED**

Run:
```bash
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: build succeeds; 4 new `service:` test cases fail (`validate_base_url`, `find_repo_root`, `node_program and should_spawn`, `URL safety and open_command`) while the 6 `model:` test cases pass — 10 doctest cases total, 4 failed.

- [ ] **Step 3: Implement `service.cpp` completely**

Replace `native/imgui/src/service.cpp` with:

```cpp
#include "service.hpp"

#include <algorithm>
#include <cctype>
#include <cerrno>
#include <chrono>
#include <cstdlib>
#include <thread>

#ifdef _WIN32
#include <windows.h>
#else
#include <fcntl.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>
#endif

namespace lq {
namespace {
namespace fs = std::filesystem;

std::string trim_copy(const std::string& s) {
    size_t a = 0, b = s.size();
    while (a < b && std::isspace(static_cast<unsigned char>(s[a]))) ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1]))) --b;
    return s.substr(a, b - a);
}

std::string lower_copy(std::string s) {
    for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return s;
}

bool has_service(const fs::path& dir, const std::function<bool(const fs::path&)>& is_file) {
    return is_file(dir / "scripts" / "service.mjs") && is_file(dir / "package.json");
}

bool parse_port(const std::string& text, long& out) {
    if (text.empty() || text.size() > 5) return false;
    for (char c : text) {
        if (c < '0' || c > '9') return false;
    }
    out = std::stol(text);
    return out >= 1 && out <= 65535;
}

#ifdef _WIN32
std::wstring to_wide(const std::string& s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, nullptr, 0);
    if (n <= 0) return L"";
    std::wstring w(static_cast<size_t>(n - 1), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.c_str(), -1, w.data(), n);
    return w;
}

bool spawn_argv_detached(const std::vector<std::string>& args, const fs::path& cwd) {
    if (args.empty()) return false;
    std::string cmdline;
    for (size_t i = 0; i < args.size(); ++i) {
        if (i) cmdline += " ";
        cmdline += '"' + args[i] + '"';
    }
    std::wstring wcmd = to_wide(cmdline);
    std::wstring wcwd = cwd.empty() ? L"" : to_wide(cwd.string());
    STARTUPINFOW si{};
    si.cb = sizeof(si);
    PROCESS_INFORMATION pi{};
    BOOL ok = CreateProcessW(
        nullptr,
        wcmd.data(),
        nullptr,
        nullptr,
        FALSE,
        CREATE_NO_WINDOW,
        nullptr,
        cwd.empty() ? nullptr : wcwd.c_str(),
        &si,
        &pi);
    if (!ok) return false;
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    return true;
}
#else
bool spawn_argv_detached(const std::vector<std::string>& args, const fs::path& cwd) {
    if (args.empty() || args.size() > 7) return false;
    pid_t pid = fork();
    if (pid < 0) return false;
    if (pid == 0) {
        if (!cwd.empty()) (void)chdir(cwd.string().c_str());
        (void)setsid();
        int fd = ::open("/dev/null", O_RDWR);
        if (fd >= 0) {
            (void)dup2(fd, STDIN_FILENO);
            (void)dup2(fd, STDOUT_FILENO);
            (void)dup2(fd, STDERR_FILENO);
            if (fd > STDERR_FILENO) (void)::close(fd);
        }
        char* av[8];
        for (size_t i = 0; i < args.size(); ++i) av[i] = args[i].data();
        av[args.size()] = nullptr;
        execvp(av[0], av);
        _exit(127);
    }
    std::thread([pid]() {
        int st = 0;
        while (waitpid(pid, &st, 0) < 0 && errno == EINTR) {
        }
    }).detach();
    return true;
}
#endif

} // namespace

std::string current_os() {
#ifdef _WIN32
    return "windows";
#elif defined(__APPLE__)
    return "macos";
#else
    return "linux";
#endif
}

uint64_t now_ms() {
    return static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch()).count());
}

std::string validate_base_url(const std::string& raw) {
    std::string s = trim_copy(raw);
    const std::string prefix = "http://";
    if (s.rfind(prefix, 0) != 0) return "";
    if (s.find('@') != std::string::npos || s.find('?') != std::string::npos || s.find('#') != std::string::npos) {
        return "";
    }
    std::string rest = s.substr(prefix.size());
    size_t slash = rest.find('/');
    std::string auth = slash == std::string::npos ? rest : rest.substr(0, slash);
    std::string tail = slash == std::string::npos ? "" : rest.substr(slash);
    if (!tail.empty() && tail != "/") return "";

    long port = 8787;
    std::string host_fmt;
    if (!auth.empty() && auth.front() == '[') {
        size_t end = auth.find(']');
        if (end == std::string::npos) return "";
        std::string h = lower_copy(auth.substr(0, end + 1));
        if (h != "[::1]") return "";
        std::string after = auth.substr(end + 1);
        if (!after.empty()) {
            if (after.front() != ':') return "";
            if (!parse_port(after.substr(1), port)) return "";
        }
        host_fmt = h;
    } else {
        size_t colon = auth.rfind(':');
        std::string host = colon == std::string::npos ? lower_copy(auth) : lower_copy(auth.substr(0, colon));
        if (host != "127.0.0.1" && host != "localhost") return "";
        if (colon != std::string::npos) {
            if (!parse_port(auth.substr(colon + 1), port)) return "";
        }
        host_fmt = host;
    }
    return "http://" + host_fmt + ":" + std::to_string(port);
}

std::filesystem::path find_repo_root(
    const std::string& explicit_root,
    const fs::path& cwd,
    const fs::path& exe,
    const std::function<bool(const fs::path&)>& is_file) {
    std::string ex = trim_copy(explicit_root);
    if (!ex.empty()) {
        fs::path p(ex);
        return has_service(p, is_file) ? p : fs::path{};
    }
    for (const fs::path& start : {cwd, exe.parent_path()}) {
        fs::path p = start;
        while (!p.empty()) {
            if (has_service(p, is_file)) return p;
            fs::path parent = p.parent_path();
            if (parent == p) break;
            p = parent;
        }
    }
    return {};
}

std::string node_program(const std::string& os, const std::string& env_node,
    const std::string& program_files,
    const std::function<bool(const fs::path&)>& is_file) {
    std::string n = trim_copy(env_node);
    if (!n.empty()) return n;
    if (os == "windows") {
        std::string pf = trim_copy(program_files);
        if (!pf.empty()) {
            fs::path candidate = fs::path(pf) / "nodejs" / "node.exe";
            if (is_file(candidate)) return candidate.string();
        }
    }
    return "node";
}

bool should_spawn(bool healthy, std::optional<uint64_t> last_spawn_ms, uint64_t now_ms_val) {
    if (healthy) return false;
    if (!last_spawn_ms.has_value()) return true;
    uint64_t elapsed = now_ms_val > *last_spawn_ms ? (now_ms_val - *last_spawn_ms) : 0;
    return elapsed >= 15000;
}

bool is_safe_http_url(const std::string& url) {
    bool is_https = url.rfind("https://", 0) == 0;
    size_t scheme_len = is_https ? 8 : 7;
    if (!is_https && url.rfind("http://", 0) != 0) return false;
    for (unsigned char ch : url) {
        if (ch <= 0x20 || ch == 0x7f || ch == '"' || ch == '\\') return false;
    }
    size_t slash = url.find('/', scheme_len);
    size_t host_end = slash == std::string::npos ? url.size() : slash;
    if (host_end <= scheme_len) return false;
    size_t at = url.find('@');
    if (at != std::string::npos && at < host_end) return false;
    return true;
}

std::vector<std::string> open_command(const std::string& os, const std::string& url) {
    if (!is_safe_http_url(url)) return {};
    if (os == "windows") return {"rundll32", "url.dll,FileProtocolHandler", url};
    if (os == "macos") return {"open", url};
    return {"xdg-open", url};
}

bool spawn_service_detached(const fs::path& root, const std::string& node_bin) {
    if (root.empty()) return false;
    return spawn_argv_detached({node_bin, "scripts/service.mjs"}, root);
}

void open_url_detached(const std::string& url) {
    auto args = open_command(current_os(), url);
    if (args.empty()) return;
    (void)spawn_argv_detached(args, fs::path{});
}

std::string resolve_node_program() {
    const char* env_n = std::getenv("LLMQUOTA_NODE");
    const char* pf = std::getenv("ProgramFiles");
    return node_program(
        current_os(),
        env_n ? env_n : "",
        pf ? pf : "",
        [](const fs::path& p) {
            std::error_code ec;
            return fs::is_regular_file(p, ec);
        });
}

} // namespace lq
```

- [ ] **Step 4: Build and run tests to verify GREEN**

Run:
```bash
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: `100% tests passed, 0 tests failed out of 1` (10 doctest cases pass: 6 model + 4 service). Zero real processes spawned by tests (pure `is_file` fakes only).

- [ ] **Step 5: Commit**

```bash
git add native/imgui/src/service.hpp native/imgui/src/service.cpp native/imgui/CMakeLists.txt native/imgui/tests/unit_tests.cpp
git commit -m "feat(native): add service discovery, detached launcher and URL guards in C++"
```

---

### Task 3: HTTP transport, pure classifiers and background `Worker` (`client`)

**Files:**
- Create: `native/imgui/src/client.hpp`
- Create: `native/imgui/src/client.cpp`
- Modify: `native/imgui/CMakeLists.txt` (add `src/client.cpp` to `llmquota_core`)
- Modify: `native/imgui/tests/unit_tests.cpp` (add include + 3 test cases)

**Interfaces:**
- Consumes: `model.hpp` (`DashboardData`, `parse_dashboard`), `service.hpp` (`should_spawn`, `spawn_service_detached`, `now_ms`, `resolve_node_program`), `<httplib.h>` via `lq_headers`.
- Produces (all in `namespace lq`):
  - `enum class PollStatus { Ready, StatePending, Offline };`
  - `struct PollResult { PollStatus status = PollStatus::Offline; std::optional<DashboardData> data; };`
  - `PollResult classify_quota_response(int http_status, const std::string& body)`
  - `std::string format_refresh_result(int http_status, const std::string& retry_after_header)` (`""` header = absent)
  - `enum class CmdType { FetchNow, RefreshCard, RetryService };` + `struct Command { CmdType type = CmdType::FetchNow; std::string card_id; };`
  - `struct Event { enum class Kind { Status, Snapshot, ActionDone } kind; std::string text; bool ready = false; std::optional<DashboardData> snapshot; std::string card_id; };`
  - `class Worker` with `Worker(std::string base_url, std::filesystem::path repo_root, std::string repo_error)`, `~Worker()`, `void start()`, `void stop()`, `void send(const Command& c)`, `std::vector<Event> drain_events()`, deleted copy ctor/assignment. `repo_root` empty path `{}` = repo unknown (never spawns service).

Implementation rules for `client.cpp`:
- `httplib::Client cli(base_url_)` constructed on worker thread inside `run()`. Configure once per loop or at start: `set_connection_timeout(2, 0)`, `set_read_timeout(15, 0)`, `set_write_timeout(5, 0)` — note `set_write_timeout` method on `httplib::Client` exists in v0.18.5 (immediately adjacent to `set_read_timeout`). `set_follow_location(false)`. Also `cli.set_keep_alive(true)` default true; safe to leave default.
- All GETs pass `httplib::Headers{{"Accept", "application/json"}}` and path `"/api/quota-state?format=json"` or `"/api/session"`. NEVER add `"Origin"` header. On transport failure `auto res = cli.Get(...)` is falsy → return `(0, "")`. On HTTP status return `(res->status, res->body)` for GET; for POST errors NEVER read body into messages — only `res->get_header_value("Retry-After")`.
- Token caching: local `std::string token` inside `run()` (never member shared with UI, never logged). Lazy `fetch_token` on first RefreshCard; empty string = no token. On 401 from POST, clear `token` and re-fetch once then retry POST once if token non-empty.
- Before POST `/api/cards/{id}/refresh`, set `cli.set_read_timeout(30, 0)` (refresh scrapes provider APIs synchronously and can exceed 15s on two-step cookie exchanges), and restore `cli.set_read_timeout(15, 0)` immediately after POST returns (worker thread only, so no race).
- Card `id` for path comes from server card `provider` (zod `ID_PATTERN` `[a-z0-9_-]` only) — still validate `id` characters in `do_refresh_card` (all chars `[a-z0-9_-]` else return `card_id + ": invalid card id"`, zero HTTP call) so path injection is impossible even if server data were hostile.
- Worker loop identical to Rust egui plan Task 3: command wait with CV predicate `stop_ || !cmds_.empty()`, timeout = min(ms until next_poll, 250ms), then poll `/api/quota-state?format=json` when due:
  - `Ready` → push `Snapshot` (move `DashboardData` into `Event.snapshot`) then `Status { text: "Connected (" + base_url_ + ")", ready: true }` (dedupe status by string via `last_status`), reset `last_spawn_ms`/`first_spawn_ms` to nullopt, next poll +15s.
  - `StatePending` → status `"API up - waiting for scraper first snapshot (state.json) ..."` (`ready:false`, deduped), next poll +3s.
  - `Offline` → text logic identical to Rust plan (HTTP non-zero non-200: `"API responded HTTP <code> - retrying"`, never spawns on HTTP error; `code == 0` → `should_spawn(false, last_spawn_ms, now_ms())` gate: if allowed and `repo_root_` non-empty spawn `spawn_service_detached(repo_root_, node_bin)` and set `last_spawn_ms`/`first_spawn_ms` + `"Started service.mjs in <root>"` text or error text if spawn returns false; if `repo_root_` empty use `repo_error_` fallback; if `!should_spawn` → after >45s since `first_spawn_ms` show 45s message else `"Waiting for llmquota API on 127.0.0.1:8787 ..."`), next poll +2s.
- `stop()` sets `stop_ = true`, notifies `cv_`, joins `th_` if joinable. Destructor calls `stop()`. Window closes immediately when user closes it (Task 4 `main` calls `worker.stop()` after GLFW loop ends); idle close latency < 50 ms (CV wakes immediately).

- [ ] **Step 1: Write failing `client` tests and `client.hpp`/`client.cpp` stubs, update CMake source list**

Edit `native/imgui/CMakeLists.txt`: replace
`add_library(llmquota_core STATIC src/model.cpp src/service.cpp)`
with
`add_library(llmquota_core STATIC src/model.cpp src/service.cpp src/client.cpp)`

Create `native/imgui/src/client.hpp`:
```cpp
#pragma once

#include "model.hpp"

#include <atomic>
#include <condition_variable>
#include <deque>
#include <filesystem>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#include <vector>

namespace lq {

enum class PollStatus { Ready, StatePending, Offline };

struct PollResult {
    PollStatus status = PollStatus::Offline;
    std::optional<DashboardData> data;
};

PollResult classify_quota_response(int http_status, const std::string& body);
std::string format_refresh_result(int http_status, const std::string& retry_after_header);

enum class CmdType { FetchNow, RefreshCard, RetryService };

struct Command {
    CmdType type = CmdType::FetchNow;
    std::string card_id;
};

struct Event {
    enum class Kind { Status, Snapshot, ActionDone } kind;
    std::string text;
    bool ready = false;
    std::optional<DashboardData> snapshot;
    std::string card_id;
};

class Worker {
public:
    Worker(std::string base_url, std::filesystem::path repo_root, std::string repo_error);
    ~Worker();
    Worker(const Worker&) = delete;
    Worker& operator=(const Worker&) = delete;

    void start();
    void stop();
    void send(const Command& c);
    std::vector<Event> drain_events();

private:
    void run();
    void push_event(Event ev);

    std::string base_url_;
    std::filesystem::path repo_root_;
    std::string repo_error_;

    std::atomic<bool> stop_{false};
    bool started_ = false;
    std::thread th_;

    std::mutex cmd_mu_;
    std::condition_variable cv_;
    std::deque<Command> cmds_;

    std::mutex ev_mu_;
    std::vector<Event> events_;
};

} // namespace lq
```

Create `native/imgui/src/client.cpp` stub for RED run — keep class methods working for real (needed for offline worker lifecycle test) and stub ONLY the two pure classifiers:
```cpp
#include "client.hpp"
#include <stdexcept>
namespace lq {
PollResult classify_quota_response(int, const std::string&) { throw std::runtime_error("not implemented"); }
std::string format_refresh_result(int, const std::string&) { throw std::runtime_error("not implemented"); }

Worker::Worker(std::string base_url, std::filesystem::path repo_root, std::string repo_error)
    : base_url_(std::move(base_url)), repo_root_(std::move(repo_root)), repo_error_(std::move(repo_error)) {}
Worker::~Worker() { stop(); }
void Worker::start() { if (started_) return; started_ = true; stop_ = false; th_ = std::thread(&Worker::run, this); }
void Worker::stop() { stop_.store(true); cv_.notify_all(); if (th_.joinable()) th_.join(); }
void Worker::send(const Command& c) { { std::lock_guard<std::mutex> lk(cmd_mu_); cmds_.push_back(c); } cv_.notify_one(); }
std::vector<Event> Worker::drain_events() { std::lock_guard<std::mutex> lk(ev_mu_); std::vector<Event> out; out.swap(events_); return out; }
void Worker::push_event(Event ev) { std::lock_guard<std::mutex> lk(ev_mu_); events_.push_back(std::move(ev)); }
void Worker::run() {
    push_event(Event{Event::Kind::Status, "stub worker running", false, std::nullopt, ""});
    std::unique_lock<std::mutex> lk(cmd_mu_);
    cv_.wait(lk, [this] { return stop_.load(); });
}
} // namespace lq
```
Then append tests to `native/imgui/tests/unit_tests.cpp` (add `#include "client.hpp"` and `#include <chrono>` and `#include <thread>` to top includes of test file):

```cpp
TEST_CASE("client: classify_quota_response handles states") {
    using lq::PollStatus;
    auto ok = lq::classify_quota_response(200, FIXTURE);
    CHECK(ok.status == PollStatus::Ready);
    REQUIRE(ok.data.has_value());
    CHECK(ok.data->buckets.size() == 7);
    CHECK(ok.data->cards.size() == 3);

    CHECK(lq::classify_quota_response(503, "{\"error\":\"state_unavailable\"}").status == PollStatus::StatePending);
    CHECK(lq::classify_quota_response(200, "<html>bad</html>").status == PollStatus::Offline);
    CHECK(lq::classify_quota_response(500, "{}").status == PollStatus::Offline);

    auto empty_obj = lq::classify_quota_response(200, "{}");
    CHECK(empty_obj.status == PollStatus::Ready);
    REQUIRE(empty_obj.data.has_value());
    CHECK(empty_obj.data->buckets.empty());

    // Bucket missing required model_id fails the snapshot parse (serde parity).
    CHECK(lq::classify_quota_response(200, "{\"state\":{\"buckets\":[{\"provider\":\"x\"}]}}").status == PollStatus::Offline);
}

TEST_CASE("client: format_refresh_result covers rate limit and errors") {
    CHECK(lq::format_refresh_result(200, "") == "refreshed");
    CHECK(lq::format_refresh_result(429, "8") == "refresh rate limited - retry in 8s");
    CHECK(lq::format_refresh_result(429, "7.2") == "refresh rate limited - retry in 8s");
    CHECK(lq::format_refresh_result(429, "") == "refresh rate limited - retry shortly");
    CHECK(lq::format_refresh_result(429, "abc") == "refresh rate limited - retry shortly");
    CHECK(lq::format_refresh_result(409, "") == "refresh rejected: snapshot is mock data (HTTP 409)");
    CHECK(lq::format_refresh_result(0, "") == "refresh failed - API unreachable");
    CHECK(lq::format_refresh_result(403, "") == "refresh failed (HTTP 403)");
}

TEST_CASE("client: offline Worker with empty repo root emits status and joins") {
    // Port 1 on loopback refuses TCP immediately. repo_root empty guarantees 0 process spawns.
    lq::Worker w("http://127.0.0.1:1", std::filesystem::path{}, "no root configured");
    w.start();
    bool saw = false;
    auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(4);
    while (std::chrono::steady_clock::now() < deadline) {
        for (auto& e : w.drain_events()) {
            if (e.kind == lq::Event::Kind::Status) {
                CHECK(!e.ready);
                if (e.text == "no root configured") saw = true;
            }
        }
        if (saw) break;
        std::this_thread::sleep_for(std::chrono::milliseconds(20));
    }
    CHECK(saw);
    w.stop();
    w.stop(); // idempotent stop is safe
}
```

- [ ] **Step 2: Build and run tests to verify RED**

Run:
```bash
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: `classify_quota_response` and `format_refresh_result` test cases FAIL (thrown `not implemented`), and `offline Worker ...` FAILS after 4s timeout (`saw` false because stub worker emitted `"stub worker running"` instead of `"no root configured"`). 3 new failures.

- [ ] **Step 3: Implement `client.cpp` completely**

Replace `native/imgui/src/client.cpp` with full implementation:

```cpp
#include "client.hpp"

#include "service.hpp"

#include <httplib.h>
#include <nlohmann/json.hpp>

#include <cctype>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <utility>

namespace lq {
namespace {

std::pair<int, std::string> get_request(httplib::Client& cli, const std::string& path) {
    httplib::Headers headers{{"Accept", "application/json"}};
    auto res = cli.Get(path, headers);
    if (!res) return {0, ""};
    int status = res->status;
    return {status, status == 200 ? res->body : std::string{}};
}

std::string fetch_token(httplib::Client& cli) {
    auto [code, body] = get_request(cli, "/api/session");
    if (code != 200) return "";
    auto j = nlohmann::json::parse(body, nullptr, false);
    if (j.is_discarded() || !j.is_object() || !j.contains("token") || !j["token"].is_string()) return "";
    std::string t = j["token"].get<std::string>();
    size_t a = t.find_first_not_of(" \t\r\n");
    if (a == std::string::npos) return "";
    size_t b = t.find_last_not_of(" \t\r\n");
    return t.substr(a, b - a + 1);
}

std::pair<int, std::string> post_refresh_once(httplib::Client& cli, const std::string& token, const std::string& id) {
    httplib::Headers headers{
        {"Authorization", "Bearer " + token},
        {"Content-Type", "application/json"},
    };
    cli.set_read_timeout(30, 0);
    auto res = cli.Post("/api/cards/" + id + "/refresh", headers, std::string("{}"), "application/json");
    cli.set_read_timeout(15, 0);
    if (!res) return {0, ""};
    return {res->status, res->get_header_value("Retry-After")};
}

bool valid_card_id(const std::string& id) {
    if (id.empty() || id.size() > 64) return false;
    for (unsigned char c : id) {
        if (!((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_')) return false;
    }
    return true;
}

std::string do_refresh_card(httplib::Client& cli, std::string& token_cache, const std::string& card_id) {
    if (!valid_card_id(card_id)) return card_id + ": invalid card id";
    if (token_cache.empty()) token_cache = fetch_token(cli);
    if (token_cache.empty()) return card_id + ": could not read /api/session token";
    auto [code, retry] = post_refresh_once(cli, token_cache, card_id);
    if (code == 401) {
        token_cache = fetch_token(cli);
        if (!token_cache.empty()) {
            auto r2 = post_refresh_once(cli, token_cache, card_id);
            code = r2.first;
            retry = r2.second;
        }
    }
    return card_id + ": " + format_refresh_result(code, retry);
}

} // namespace

PollResult classify_quota_response(int http_status, const std::string& body) {
    if (http_status == 503) return {PollStatus::StatePending, std::nullopt};
    if (http_status != 200) return {PollStatus::Offline, std::nullopt};
    auto d = parse_dashboard(body);
    if (!d) return {PollStatus::Offline, std::nullopt};
    return {PollStatus::Ready, std::move(d)};
}

std::string format_refresh_result(int http_status, const std::string& retry_after_header) {
    switch (http_status) {
        case 200: return "refreshed";
        case 401: return "refresh unauthorized (HTTP 401)";
        case 409: return "refresh rejected: snapshot is mock data (HTTP 409)";
        case 429: {
            std::string t = retry_after_header;
            size_t a = t.find_first_not_of(" \t\r\n");
            size_t b = t.find_last_not_of(" \t\r\n");
            t = (a == std::string::npos) ? "" : t.substr(a, b - a + 1);
            double secs = -1.0;
            if (!t.empty()) {
                char* end = nullptr;
                double v = std::strtod(t.c_str(), &end);
                if (end == t.c_str() + t.size() && std::isfinite(v) && v > 0.0) secs = v;
            }
            if (secs > 0.0) {
                return "refresh rate limited - retry in " + std::to_string(static_cast<long long>(std::ceil(secs))) + "s";
            }
            return "refresh rate limited - retry shortly";
        }
        case 0: return "refresh failed - API unreachable";
        default: return "refresh failed (HTTP " + std::to_string(http_status) + ")";
    }
}

Worker::Worker(std::string base_url, std::filesystem::path repo_root, std::string repo_error)
    : base_url_(std::move(base_url)), repo_root_(std::move(repo_root)), repo_error_(std::move(repo_error)) {}

Worker::~Worker() { stop(); }

void Worker::start() {
    if (started_) return;
    started_ = true;
    stop_.store(false);
    th_ = std::thread(&Worker::run, this);
}

void Worker::stop() {
    stop_.store(true);
    cv_.notify_all();
    if (th_.joinable()) th_.join();
}

void Worker::send(const Command& c) {
    {
        std::lock_guard<std::mutex> lk(cmd_mu_);
        cmds_.push_back(c);
    }
    cv_.notify_one();
}

std::vector<Event> Worker::drain_events() {
    std::lock_guard<std::mutex> lk(ev_mu_);
    std::vector<Event> out;
    out.swap(events_);
    return out;
}

void Worker::push_event(Event ev) {
    std::lock_guard<std::mutex> lk(ev_mu_);
    events_.push_back(std::move(ev));
}

void Worker::run() {
    httplib::Client cli(base_url_);
    cli.set_connection_timeout(2, 0);
    cli.set_read_timeout(15, 0);
    cli.set_write_timeout(5, 0);
    cli.set_follow_location(false);

    std::string node_bin = resolve_node_program();
    std::string token_cache;
    std::optional<uint64_t> last_spawn_ms;
    std::optional<uint64_t> first_spawn_ms;
    std::string last_status;
    bool have_last_status = false;
    auto next_poll = std::chrono::steady_clock::now();

    auto emit_status = [&](const std::string& text, bool ready) {
        if (!have_last_status || last_status != text) {
            last_status = text;
            have_last_status = true;
            push_event(Event{Event::Kind::Status, text, ready, std::nullopt, ""});
        }
    };

    while (!stop_.load()) {
        auto now_tp = std::chrono::steady_clock::now();
        long long ms_until_poll = std::chrono::duration_cast<std::chrono::milliseconds>(next_poll - now_tp).count();
        if (ms_until_poll < 0) ms_until_poll = 0;
        long long wait_ms = std::min<long long>(ms_until_poll, 250);

        std::vector<Command> batch;
        {
            std::unique_lock<std::mutex> lk(cmd_mu_);
            cv_.wait_for(lk, std::chrono::milliseconds(wait_ms), [this] {
                return stop_.load() || !cmds_.empty();
            });
            while (!cmds_.empty()) {
                batch.push_back(std::move(cmds_.front()));
                cmds_.pop_front();
            }
        }
        if (stop_.load()) break;

        for (const auto& c : batch) {
            if (stop_.load()) break;
            switch (c.type) {
                case CmdType::FetchNow:
                    next_poll = std::chrono::steady_clock::now();
                    break;
                case CmdType::RetryService:
                    last_spawn_ms.reset();
                    next_poll = std::chrono::steady_clock::now();
                    break;
                case CmdType::RefreshCard: {
                    std::string msg = do_refresh_card(cli, token_cache, c.card_id);
                    push_event(Event{Event::Kind::ActionDone, msg, false, std::nullopt, c.card_id});
                    next_poll = std::chrono::steady_clock::now();
                    break;
                }
            }
        }

        if (stop_.load() || std::chrono::steady_clock::now() < next_poll) continue;

        auto [code, body] = get_request(cli, "/api/quota-state?format=json");
        PollResult res = classify_quota_response(code, body);

        long long next_ms = 15000;
        if (res.status == PollStatus::Ready && res.data) {
            last_spawn_ms.reset();
            first_spawn_ms.reset();
            Event snap{Event::Kind::Snapshot, "", true, std::move(res.data), ""};
            push_event(std::move(snap));
            emit_status("Connected (" + base_url_ + ")", true);
            next_ms = 15000;
        } else if (res.status == PollStatus::StatePending) {
            emit_status("API up - waiting for scraper first snapshot (state.json) ...", false);
            next_ms = 3000;
        } else {
            std::string text;
            if (code != 0) {
                text = "API responded HTTP " + std::to_string(code) + " - retrying";
            } else if (should_spawn(false, last_spawn_ms, now_ms())) {
                if (!repo_root_.empty()) {
                    if (spawn_service_detached(repo_root_, node_bin)) {
                        uint64_t now = now_ms();
                        last_spawn_ms = now;
                        if (!first_spawn_ms) first_spawn_ms = now;
                        text = "Started service.mjs in " + repo_root_.string();
                    } else {
                        text = "Could not launch node scripts/service.mjs in " + repo_root_.string();
                    }
                } else {
                    text = repo_error_.empty()
                        ? "API offline - repo root unknown (pass --repo-root or set LLMQUOTA_ROOT)"
                        : repo_error_;
                }
            } else {
                bool long_wait = first_spawn_ms.has_value() && now_ms() > *first_spawn_ms &&
                                 (now_ms() - *first_spawn_ms > 45000);
                text = long_wait
                    ? "Service did not answer on :8787 after 45s - check data/service.log (port may be occupied)"
                    : "Waiting for llmquota API on 127.0.0.1:8787 ...";
            }
            emit_status(text, false);
            next_ms = 2000;
        }
        next_poll = std::chrono::steady_clock::now() + std::chrono::milliseconds(next_ms);
    }
}

} // namespace lq
```

- [ ] **Step 4: Build and run tests to verify GREEN**

Run:
```bash
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: build passes, `ctest` `100% tests passed, 0 tests failed out of 1` (13 doctest cases pass). No provider/network internet calls in tests.

- [ ] **Step 5: Commit**

```bash
git add native/imgui/src/client.hpp native/imgui/src/client.cpp native/imgui/CMakeLists.txt native/imgui/tests/unit_tests.cpp
git commit -m "feat(native): add httplib background worker with lazy token and 429 handling"
```

---

### Task 4: ImGui dashboard rendering and GLFW/OpenGL3 entry point (`app`, `main`)

**Files:**
- Create: `native/imgui/src/app.hpp`
- Create: `native/imgui/src/app.cpp`
- Create: `native/imgui/src/main.cpp`
- Modify: `native/imgui/CMakeLists.txt` (append `llmquota-imgui` executable target at end)

**Interfaces:**
- Consumes: `model.hpp` helpers, `client.hpp` `Worker`/`Event`/`Command`/`CmdType`, `service.hpp` `open_url_detached`, ImGui headers `imgui.h`/`imgui_internal` (do NOT include `imgui_internal` — only `imgui.h` needed), backends `imgui_impl_glfw.h`/`imgui_impl_opengl3.h`.
- Produces: `AppState` struct, `void apply_events(AppState& app, std::vector<Event> events)`, `void draw_dashboard(AppState& app, Worker& worker)` (all in `namespace lq`), executable target `llmquota-imgui` producing `llmquota-imgui` / `llmquota-imgui.exe` (window title `"LLMQuota"`, initial size 1360x900).

UI behavior rules (same semantics as Rust egui `app.rs`):
- `apply_events` drains worker events once per frame: `Status` sets `status_text` and `ready`; `Snapshot` sets `data` (`*ev.snapshot`), `has_data = true`, `ready = true`, and rebuilds `groups = build_groups(data.cards, data.buckets)` ONCE per snapshot (never per frame); `ActionDone` erases `ev.card_id` from `inflight` and sets `notice = ev.text`.
- Main loop runs at vsync (`glfwSwapInterval(1)`). Countdowns call `now_epoch_seconds()` per frame and use `format_reset_label` on `resets_at` — live ticking between 15s API polls. Percent bar shown ONLY on plan rows (`!unavailable && !info_only && tier_type != "metered"`) with fraction `used_pct` clamped `[0, 100] / 100` and solid color `bar_rgb(used_pct)`. Metered rows show dollar/credit balance text with NO bar and NO reset countdown. `info_only` rows show count/queries text or notes with NO bar. Unavailable rows show `UNAVAILABLE` chip text and reason. Plan rows show `<pct> used - resets <duration|unknown>` plus `limit_label` if present; weekly plan rows also draw `"Weekly limit remaining: <rem>"` (via `weekly_remaining_text`) below the value line.
- Per-card `Refresh` button keyed by `g.provider`; disabled via `ImGui::BeginDisabled(true)`/`EndDisabled()` while `g.provider` in `app.inflight`; on click sends `worker.send({CmdType::RefreshCard, g.provider})` and inserts `g.provider` into `app.inflight` immediately (prevents double-clicking during scrape; cleared by `ActionDone`).
- `Console` button calls `open_url_detached(g.console_url)` (only when `console_url` non-empty and `is_safe_http_url` passes inside helper). Never opens an embedded view — launches system browser via OS opener argv.
- Card grid: `cols = card_columns(avail_w)`, `card_w = (avail_w - spacing * (cols - 1)) / cols` (floored at 220 px), `card_h` clamped `[180, 460]` from `118 + rows.size() * 76`. Use `BeginChild` with `ImGuiChildFlags_Borders` (enables child padding — do NOT pass obsoleted `ImGuiWindowFlags_AlwaysUseWindowPadding`), always paired with `EndChild()` even when `BeginChild` returns `false`. Child id from unique `g.key` (`"card_" + g.key`). `SameLine(0.0f, spacing)` between cards in the same grid row (`i % cols != 0`).
- EVERY ImGui text call passes literal `"%s"` format (or `TextUnformatted`) with `.c_str()` — never pass dynamic `std::string` directly as format arg. Pure ASCII labels + Latin-1 ` · ` in group titles only; no emoji.
- Set `io.IniFilename = nullptr` so no `imgui.ini` file is created in the working directory.

- [ ] **Step 1: Write `app.hpp`, `app.cpp`, `main.cpp` and append executable target to CMakeLists**

Create `native/imgui/src/app.hpp`:
```cpp
#pragma once

#include "client.hpp"
#include "model.hpp"

#include <set>
#include <string>
#include <vector>

namespace lq {

struct AppState {
    bool has_data = false;
    DashboardData data;
    std::vector<CardGroup> groups;
    std::string status_text = "Connecting to LLMQuota API on 127.0.0.1 ...";
    bool ready = false;
    std::string notice;
    std::set<std::string> inflight;
};

void apply_events(AppState& app, std::vector<Event> events);
void draw_dashboard(AppState& app, Worker& worker);

} // namespace lq
```

Create `native/imgui/src/app.cpp`:
```cpp
#include "app.hpp"

#include "service.hpp"

#include <imgui.h>

#include <algorithm>
#include <string>
#include <utility>

namespace lq {
namespace {

ImVec4 col(Rgb c, float a = 1.0f) {
    return ImVec4(c.r / 255.0f, c.g / 255.0f, c.b / 255.0f, a);
}

float card_height_for_rows(size_t rows) {
    return std::max(180.0f, std::min(460.0f, 118.0f + static_cast<float>(rows) * 76.0f));
}

void draw_row(const CardSpec* spec, const Bucket& b, const std::string& label) {
    StatusKind st = status_kind(b);
    ImGui::TextColored(col(status_rgb(st)), "%s", status_label(st));
    ImGui::SameLine();
    ImGui::TextWrapped("%s", label.c_str());

    bool is_plan = !b.unavailable && !b.info_only && b.tier_type != "metered";
    if (is_plan) {
        double pct = std::max(0.0, std::min(100.0, b.capacity.used_pct));
        ImGui::PushStyleColor(ImGuiCol_PlotHistogram, col(bar_rgb(pct)));
        ImGui::ProgressBar(static_cast<float>(pct / 100.0), ImVec2(-1.0f, 8.0f), "");
        ImGui::PopStyleColor(1);
    }

    std::string line = row_value_text(b);
    if (is_plan) {
        line += " - resets " + format_reset_label(b.capacity, now_epoch_seconds());
    }
    if (b.capacity.limit_label && !b.capacity.limit_label->empty()) {
        line += "  [" + *b.capacity.limit_label + "]";
    }
    ImGui::TextWrapped("%s", line.c_str());
    if (is_plan && std::string(classify_window(spec, b)) == "weekly") {
        std::string rem_line = "Weekly limit remaining: " + weekly_remaining_text(b.capacity.used_pct);
        ImGui::Text("%s", rem_line.c_str());
    }
    if (auto note = row_note(b)) {
        ImGui::TextDisabled("%s", note->c_str());
    }
    ImGui::Separator();
}

void draw_card(AppState& app, const CardGroup& g, Worker& worker, float card_w) {
    ImGui::PushStyleColor(ImGuiCol_Border, col(palette_rgb(g.palette), 0.6f));
    std::string cid = "card_" + g.key;
    bool visible = ImGui::BeginChild(cid.c_str(), ImVec2(card_w, card_height_for_rows(g.rows.size())),
                                     ImGuiChildFlags_Borders, ImGuiWindowFlags_None);
    if (visible) {
        ImGui::TextColored(col(palette_rgb(g.palette)), "%s", g.title.c_str());
        ImGui::SameLine();
        if (!g.console_url.empty()) {
            if (ImGui::SmallButton("Console")) {
                open_url_detached(g.console_url);
            }
            ImGui::SameLine();
        }
        bool busy = app.inflight.count(g.provider) > 0;
        if (busy) ImGui::BeginDisabled(true);
        if (ImGui::SmallButton(busy ? "Scraping..." : "Refresh")) {
            worker.send(Command{CmdType::RefreshCard, g.provider});
            app.inflight.insert(g.provider);
        }
        if (busy) ImGui::EndDisabled();

        ImGui::Separator();
        if (g.rows.empty()) ImGui::TextDisabled("No windows reported.");
        const CardSpec* spec = nullptr;
        for (const auto& c : app.data.cards) {
            if (c.id == g.provider) { spec = &c; break; }
        }
        for (const auto& r : g.rows) {
            draw_row(spec, r.bucket, r.label);
        }
    }
    ImGui::EndChild();
    ImGui::PopStyleColor(1);
}

} // namespace

void apply_events(AppState& app, std::vector<Event> events) {
    for (auto& ev : events) {
        switch (ev.kind) {
            case Event::Kind::Status:
                app.status_text = ev.text;
                app.ready = ev.ready;
                break;
            case Event::Kind::Snapshot:
                if (ev.snapshot) {
                    app.data = std::move(*ev.snapshot);
                    app.groups = build_groups(app.data.cards, app.data.buckets);
                    app.has_data = true;
                    app.ready = true;
                }
                break;
            case Event::Kind::ActionDone:
                if (!ev.card_id.empty()) app.inflight.erase(ev.card_id);
                app.notice = ev.text;
                break;
        }
    }
}

void draw_dashboard(AppState& app, Worker& worker) {
    ImGuiViewport* vp = ImGui::GetMainViewport();
    ImGui::SetNextWindowPos(vp->WorkPos);
    ImGui::SetNextWindowSize(vp->WorkSize);
    ImGuiWindowFlags root_flags = ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize |
                                  ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoCollapse;
    ImGui::Begin("llmquota_root", nullptr, root_flags);

    ImGui::TextUnformatted("LLMQuota");
    ImGui::SameLine();
    ImGui::TextColored(app.ready ? ImVec4(0.06f, 0.73f, 0.51f, 1.0f) : ImVec4(0.96f, 0.62f, 0.04f, 1.0f),
                       "%s", app.status_text.c_str());
    ImGui::SameLine();
    if (ImGui::Button("Refresh now")) worker.send(Command{CmdType::FetchNow, ""});
    ImGui::SameLine();
    if (ImGui::Button("Retry service")) worker.send(Command{CmdType::RetryService, ""});

    if (app.has_data) {
        ImGui::SameLine();
        std::string meta = app.data.source == "mock" ? "MOCK DATA | " : "";
        meta += "snapshot " + app.data.generated_at;
        ImGui::TextDisabled("%s", meta.c_str());

        const Summary& s = app.data.summary;
        std::string line = "Available " + std::to_string(s.available.count) +
            " | Backup " + std::to_string(s.backup.count) +
            " | Critical " + std::to_string(s.critical.count) +
            " | High " + std::to_string(s.high.count) +
            " | Exhausted " + std::to_string(s.exhausted.count) +
            " | Unavailable " + std::to_string(s.unavailable.count) +
            " | Metered " + std::to_string(s.metered.count);
        ImGui::TextWrapped("%s", line.c_str());

        if (s.top_recommendation) {
            const Bucket& top = *s.top_recommendation;
            double free_pct = std::max(0.0, 100.0 - top.capacity.used_pct);
            std::string wl = (top.window_label && !top.window_label->empty()) ? *top.window_label : top.model_id;
            std::string pick = "Next pick: " + top.display_name + " | " + wl + " | " + trim_num(free_pct) + "% free";
            ImGui::TextColored(ImVec4(0.43f, 0.91f, 0.72f, 1.0f), "%s", pick.c_str());
        }

        if (!app.data.alerts.empty()) {
            std::string hdr = "Active alerts (" + std::to_string(app.data.alerts.size()) + ")";
            if (ImGui::CollapsingHeader(hdr.c_str(), ImGuiTreeNodeFlags_DefaultOpen)) {
                for (const auto& a : app.data.alerts) {
                    ImGui::BulletText("%s", a.message.c_str());
                }
            }
        }
    }
    if (!app.notice.empty()) {
        std::string n = "Last action: " + app.notice;
        ImGui::TextDisabled("%s", n.c_str());
    }
    ImGui::Separator();

    if (app.groups.empty()) {
        ImGui::TextWrapped("%s", app.ready
            ? "Connected - no visible cards have buckets yet."
            : "Waiting for LLMQuota data. If the service is not running it is being started automatically (first scrape can take 30-60s).");
    }

    float avail = ImGui::GetContentRegionAvail().x;
    float spacing = ImGui::GetStyle().ItemSpacing.x;
    int cols = card_columns(avail);
    float card_w = (avail - spacing * (cols - 1)) / cols;
    if (card_w < 220.0f) card_w = 220.0f;

    for (size_t i = 0; i < app.groups.size(); ++i) {
        if (i % static_cast<size_t>(cols) != 0) {
            ImGui::SameLine(0.0f, spacing);
        }
        draw_card(app, app.groups[i], worker, card_w);
    }

    ImGui::End();
}

} // namespace lq
```

Create `native/imgui/src/main.cpp` (GLFW + OpenGL3 settings follow ImGui's official `example_glfw_opengl3` so macOS OpenGL 3.2/GLSL 150 and Windows/Linux GL 3.2/GLSL 130 work out of the box):

```cpp
#include "app.hpp"

#include "service.hpp"

#include <imgui.h>
#include <imgui_impl_glfw.h>
#include <imgui_impl_opengl3.h>

#include <GLFW/glfw3.h>
#ifdef _WIN32
#include <windows.h>
#endif

#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <iostream>
#include <string>

namespace fs = std::filesystem;

namespace {
struct CliOpts {
    std::string repo_root;
    std::string base_url = "http://127.0.0.1:8787";
    bool help = false;
};

CliOpts parse_cli(int argc, char** argv) {
    CliOpts o;
    if (const char* env = std::getenv("LLMQUOTA_ROOT")) o.repo_root = env;
    for (int i = 1; i < argc; ++i) {
        std::string a = argv[i];
        if (a == "--repo-root" && i + 1 < argc) o.repo_root = argv[++i];
        else if (a == "--base-url" && i + 1 < argc) o.base_url = argv[++i];
        else if (a == "--help" || a == "-h") o.help = true;
    }
    return o;
}
} // namespace

int main(int argc, char** argv) {
    CliOpts cli_opts = parse_cli(argc, argv);
    if (cli_opts.help) {
        std::cout << "llmquota-imgui [--repo-root <path>] [--base-url http://127.0.0.1:8787]\n"
                  << "  --repo-root  LLMQuota checkout for auto-starting scripts/service.mjs (or env LLMQUOTA_ROOT)\n"
                  << "  --base-url   loopback API base URL (host must be 127.0.0.1, localhost or [::1])\n";
        return 0;
    }

    std::string base_url = lq::validate_base_url(cli_opts.base_url);
    if (base_url.empty()) {
        std::cerr << "invalid --base-url '" << cli_opts.base_url << "': must be http:// on 127.0.0.1, localhost or [::1]\n";
        return 2;
    }

    std::error_code ec;
    fs::path cwd = fs::current_path(ec);
    if (ec) cwd = fs::path(".");
    fs::path exe = fs::path(argv[0]).is_absolute() ? fs::path(argv[0]) : (cwd / argv[0]);
#ifdef _WIN32
    // argv[0] on Windows is usually full path, but fall back to exe module dir when launched via shell:
    wchar_t mod[MAX_PATH];
    DWORD n = GetModuleFileNameW(nullptr, mod, MAX_PATH);
    if (n > 0 && n < MAX_PATH) exe = fs::path(std::wstring(mod, n));
#endif
    fs::path repo_root = lq::find_repo_root(
        cli_opts.repo_root, cwd, exe,
        [](const fs::path& p) {
            std::error_code e;
            return fs::is_regular_file(p, e);
        });
    std::string repo_error;
    if (repo_root.empty()) {
        repo_error = !cli_opts.repo_root.empty()
            ? ("Repo root '" + cli_opts.repo_root + "' lacks scripts/service.mjs - auto-start disabled")
            : "Repo root not found (pass --repo-root or set LLMQUOTA_ROOT) - auto-start disabled";
    }

    lq::Worker worker(base_url, repo_root, repo_error);
    lq::AppState app;
    worker.start();

    if (!glfwInit()) {
        std::cerr << "Failed to initialize GLFW\n";
        worker.stop();
        return 1;
    }

    glfwWindowHint(GLFW_CONTEXT_VERSION_MAJOR, 3);
    glfwWindowHint(GLFW_CONTEXT_VERSION_MINOR, 2);
    glfwWindowHint(GLFW_OPENGL_PROFILE, GLFW_OPENGL_CORE_PROFILE);
#ifdef __APPLE__
    glfwWindowHint(GLFW_OPENGL_FORWARD_COMPAT, GL_TRUE);
#endif
    GLFWwindow* win = glfwCreateWindow(1360, 900, "LLMQuota", nullptr, nullptr);
    if (!win) {
        std::cerr << "Failed to create GLFW OpenGL window\n";
        glfwTerminate();
        worker.stop();
        return 1;
    }
    glfwMakeContextCurrent(win);
    glfwSwapInterval(1);

    IMGUI_CHECKVERSION();
    ImGui::CreateContext();
    ImGuiIO& io = ImGui::GetIO();
    io.IniFilename = nullptr;
    ImGui::StyleColorsDark();

    ImGui_ImplGlfw_InitForOpenGL(win, true);
#ifdef __APPLE__
    const char* glsl_version = "#version 150";
#else
    const char* glsl_version = "#version 130";
#endif
    ImGui_ImplOpenGL3_Init(glsl_version);

    while (!glfwWindowShouldClose(win)) {
        glfwPollEvents();
        lq::apply_events(app, worker.drain_events());

        ImGui_ImplOpenGL3_NewFrame();
        ImGui_ImplGlfw_NewFrame();
        ImGui::NewFrame();

        lq::draw_dashboard(app, worker);

        ImGui::Render();
        int w = 0, h = 0;
        glfwGetFramebufferSize(win, &w, &h);
        glViewport(0, 0, w, h);
        glClearColor(0.07f, 0.07f, 0.08f, 1.0f);
        glClear(GL_COLOR_BUFFER_BIT);
        ImGui_ImplOpenGL3_RenderDrawData(ImGui::GetDrawData());
        glfwSwapBuffers(win);
    }

    worker.stop();

    ImGui_ImplOpenGL3_Shutdown();
    ImGui_ImplGlfw_Shutdown();
    ImGui::DestroyContext();
    glfwDestroyWindow(win);
    glfwTerminate();
    return 0;
}
```

(`<windows.h>` and `<cstdlib>` are already included above under the proper `#ifdef` / headers so `GetModuleFileNameW`, `MAX_PATH` and `std::getenv` compile on Windows and POSIX.)

Append to the END of `native/imgui/CMakeLists.txt`:
```cmake
add_executable(llmquota-imgui src/main.cpp src/app.cpp)
target_link_libraries(llmquota-imgui PRIVATE llmquota_core imgui)
if(WIN32)
  target_link_libraries(llmquota-imgui PRIVATE ws2_32)
endif()
```

- [ ] **Step 2: Build everything and run CTest**

Run:
```bash
cmake -S native/imgui -B native/imgui/build -DCMAKE_BUILD_TYPE=Release
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: configure + build succeed including `imgui` and `llmquota-imgui` targets, `ctest` `100% tests passed, 0 tests failed out of 1` (13 doctest cases). On Windows multi-config executable is `native/imgui/build/Release/llmquota-imgui.exe`; on Linux/macOS single-config is `native/imgui/build/llmquota-imgui`.

- [ ] **Step 3: Smoke-run the native window against the live service**

Verify service is up: `curl -s http://127.0.0.1:8787/api/health` → contains `"ok":true` (on Windows use `curl.exe`). If running from a shell cwd inside `native/imgui` or repo root, repo root auto-detects — also pass `--repo-root .` explicitly when running from repo root:

- Windows PowerShell: `.\native\imgui\build\Release\llmquota-imgui.exe --repo-root .`
- Linux/macOS: `./native/imgui/build/llmquota-imgui --repo-root .`

Expected manual checks (all native OpenGL window, no browser opened except explicit `Console` click):
1. Window titled `LLMQuota` opens and shows `Connected (...)` within a few seconds.
2. Summary line (`Available | Backup | Critical | High | Exhausted | Unavailable | Metered`) and `Next pick:` match the JSON at `curl -s "http://127.0.0.1:8787/api/quota-state?format=json"` (compare with node/jq).
3. Cards render per `(provider, account)` with palette border/title, status labels, bars only on plan rows (bar width matches `used_pct`), `$`/credits/query counts on metered & info rows, and `UNAVAILABLE` + reason on failed rows. `shown: false` cards and suppressed 0% 5h rows behind 100% weekly caps do NOT appear. Countdowns tick locally each second; `reset_unknown` rows show `unknown`.
4. Click `Console` on one card → system browser opens that card's console URL externally.
5. Click a card's `Refresh` → button switches to disabled `Scraping...` and `Last action:` eventually shows `<id>: refreshed`; click again within 10s → shows rate-limit message with retry seconds, no crash.
6. Close window → process exits cleanly (check Task Manager / `ps` that `llmquota-imgui` process is gone within 2s and NO zombie `node` from reaper threads accumulated — the service itself was already running so untouched) and `curl -s http://127.0.0.1:8787/api/health` STILL returns `ok:true`. Also verify invalid base URL exits with code 2: `./llmquota-imgui --base-url https://example.com` → stderr message and exit code 2 (`$LASTEXITCODE` / `echo $?`), and no `imgui.ini` written to repo root (`git status --short` clean outside `native/imgui/` and `.github/`).

- [ ] **Step 4: Commit**

```bash
git add native/imgui/CMakeLists.txt native/imgui/src/app.hpp native/imgui/src/app.cpp native/imgui/src/main.cpp
git commit -m "feat(native): render native Dear ImGui dashboard over GLFW OpenGL3"
```

---

### Task 5: Three-OS CI matrix, README, cold-start auto-launch and parity checks

**Files:**
- Create: `.github/workflows/native-imgui.yml`
- Create: `native/imgui/README.md`

**Interfaces:**
- Consumes: `native/imgui/CMakeLists.txt`, CMake targets `unit_tests` and `llmquota-imgui`.
- Produces: 3-OS CI matrix `build (ubuntu-latest)`, `build (windows-latest)`, `build (macos-latest)` running build + ctest and uploading binaries; user-facing build/run documentation.

Cross-platform proof note: this Windows machine HAS Visual Studio 18 Community MSVC and bundled CMake 4.2.3 (so the Windows MSVC build + CTest CAN and MUST be run and verified locally using the explicit `Visual Studio 18 2026` generator and bundled CMake path from Task 1). It is still Windows-only — Linux/macOS builds must be verified via GitHub Actions matrix jobs (or physical/VM hosts) before claiming all three OSes build green.

- [ ] **Step 1: Create `.github/workflows/native-imgui.yml`**

Write exact file:

````yaml
name: native-imgui

on:
  workflow_dispatch:
  push:
    paths:
      - 'native/imgui/**'
      - '.github/workflows/native-imgui.yml'

permissions:
  contents: read

jobs:
  build:
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-latest, windows-latest, macos-latest]
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      - name: Install Linux OpenGL/X11 dev libraries
        if: runner.os == 'Linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y build-essential cmake git pkg-config libgl1-mesa-dev xorg-dev
      - name: Configure CMake
        run: cmake -S native/imgui -B native/imgui/build -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5
      - name: Build
        run: cmake --build native/imgui/build --config Release --parallel
      - name: Unit tests (CTest)
        run: ctest --test-dir native/imgui/build -C Release --output-on-failure
      - name: Stage release binary
        shell: bash
        run: |
          mkdir -p native/imgui/out
          found=0
          for p in \
            native/imgui/build/Release/llmquota-imgui.exe \
            native/imgui/build/llmquota-imgui.exe \
            native/imgui/build/llmquota-imgui \
            native/imgui/build/Release/llmquota-imgui; do
            if [ -f "$p" ]; then cp "$p" native/imgui/out/; found=1; fi
          done
          if [ "$found" -ne 1 ]; then echo "binary not found"; exit 1; fi
      - uses: actions/upload-artifact@v4
        with:
          name: llmquota-imgui-${{ matrix.os }}
          path: native/imgui/out/
          if-no-files-found: error
````

- [ ] **Step 2: Write `native/imgui/README.md`**

Write exact content:

````markdown
# LLMQuota native client (C++ + Dear ImGui)

Lightweight native desktop stand-in for the LLMQuota web dashboard on
`http://127.0.0.1:8787`. Renders directly with Dear ImGui over GLFW + OpenGL3 —
no browser, no WebView, no HTML. Uses the exact same JSON HTTP API, domain rules
and display semantics as the Rust egui client and the web UI.

## What it does

- Polls `GET {base}/api/quota-state?format=json` every 15 s on a single
  background `std::thread` (every 3 s while HTTP 503 waiting for `state.json`,
  every 2 s while offline). The ImGui thread never performs HTTP calls.
- When `:8787` refuses connections, spawns `node scripts/service.mjs` detached
  from the repo root (`CREATE_NO_WINDOW` on Windows, `setsid` on Linux/macOS,
  null stdio, reaper thread on POSIX). Auto-spawn is rate-limited to once per
  15 s and only on transport-level failure (never on HTTP 503/500).
  `service.mjs` launches BOTH the scraper daemon and Express API and refuses
  to start a duplicate if `:8787` is already served. It keeps running after the
  native window closes.
- Fetches the write token lazily from `GET /api/session` on the first per-card
  **Refresh** click, caches it in worker memory, and calls
  `POST /api/cards/{id}/refresh` with `Authorization: Bearer` and NO `Origin`
  header. Handles 429 `Retry-After`, 401 (one token refresh + retry) and 409
  (mock state). Disables redirects and never echoes response error bodies.
- Shows summary group counts, next-pick recommendation, active alerts, and one
  native card per `(provider, account)` with declared window order, hidden
  0%-5h-behind-100%-weekly suppression, `shown: false` exclusion, status chips,
  plan-only percent bars, metered balances, info-only counts/notes and live
  reset countdowns (`reset unknown` honored).

## Prerequisites

- CMake >= 3.20, git, and a C++17 compiler:
  - Windows: Visual Studio 2022 (Build Tools) with "Desktop development with C++".
  - Ubuntu/Debian: `sudo apt-get install -y build-essential cmake git pkg-config libgl1-mesa-dev xorg-dev`.
  - macOS: `xcode-select --install` and CMake (`brew install cmake` or CMake.app).
- Node.js >= 18.17 (`node` on PATH, or `%ProgramFiles%\nodejs\node.exe` on
  Windows) and repo production dependencies installed (`npm install` or
  `npm install --omit=dev`). No Vite / `dist-ui` build is needed for the native
  client. The native client needs a real display session to open its OpenGL
  window (on headless CI, build + CTest run without launching the window).

All third-party C++ dependencies are fetched at CMake configure time with
pinned tags and SHA-256 hashes (GLFW 3.4 via git FetchContent, Dear ImGui
v1.91.8 via git FetchContent, and single-header `httplib.h` v0.18.5,
`json.hpp` v3.11.3, `doctest.h` v2.4.11 verified by SHA-256). `httplib` is
header-only without OpenSSL/Zlib/Brotli. CMake 4 compatibility for GLFW 3.4's
`cmake_minimum_required` is handled via `CMAKE_POLICY_VERSION_MINIMUM`.

## Configure, build and test

From the LLMQuota repo root:

```bash
cmake -S native/imgui -B native/imgui/build -DCMAKE_BUILD_TYPE=Release
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```

Executable location:

- Windows Visual Studio (multi-config): `native/imgui/build/Release/llmquota-imgui.exe`
- Linux/macOS Unix Makefiles (single-config): `native/imgui/build/llmquota-imgui`

Unit tests (`tests/unit_tests.cpp`) cover pure model, service and response
classification logic plus an offline worker smoke test against closed loopback
port 1 — they never touch the real LLMQuota daemon or provider APIs.

## Run

```bash
# Auto-detect repo root (walk up from cwd / exe dir):
./native/imgui/build/llmquota-imgui

# Explicit repo root and/or base URL:
./native/imgui/build/Release/llmquota-imgui.exe --repo-root . --base-url http://127.0.0.1:8787
```

Environment variables:

- `LLMQUOTA_ROOT` — default for `--repo-root`.
- `LLMQUOTA_NODE` — explicit `node` executable path.

Security: `--base-url` accepts only `http://` on `127.0.0.1`, `localhost` or
`[::1]` (port 1-65535, no userinfo, no path/query). Only `http(s)` console links
open in the system browser; no `Origin` header is ever sent.

## MVP scope intentionally omitted

Card create/edit/delete, settings editing, drag-and-drop ordering, model usage
tables, token pulse sparklines and OS toast notifications. The browser UI at
`http://127.0.0.1:8787` remains available for those tasks.
````

- [ ] **Step 3: Repo hygiene, typecheck and full C++ gates**

Run from repo root:
```bash
git status --short
npm run typecheck
cmake -S native/imgui -B native/imgui/build -DCMAKE_BUILD_TYPE=Release
cmake --build native/imgui/build --config Release --parallel
ctest --test-dir native/imgui/build -C Release --output-on-failure
```
Expected: `git status --short` shows ONLY new files under `native/imgui/` and `.github/workflows/native-imgui.yml` (plus the two plan markdowns if untracked) — zero modifications to `src/`, `dist-ui/`, `package.json`, `config/`, or `data/`. `npm run typecheck` passes. Build and all 13 CTest/doctest cases pass.

- [ ] **Step 4: Cold-start auto-launch acceptance and parity with the API**

On this Windows machine use the repo's stop script to stop both the scheduled task and its `service.mjs` node tree (stopping the task alone leaves children alive — documented in `docs/operations.md`).

From PowerShell at repo root:
```powershell
# 1. Warm path: start service, launch native client — verify no duplicate service stack.
Start-ScheduledTask -TaskName 'LLM Quota Dashboard'
Start-Sleep -Seconds 3
curl.exe -s http://127.0.0.1:8787/api/health
.\native\imgui\build\Release\llmquota-imgui.exe --repo-root .
# Confirm native cards match JSON and UI is responsive. Close native window.
# Confirm service still healthy and no leftover llmquota-imgui.exe process remains.

# 2. Cold path: stop service completely, confirm :8787 closed, then launch native client only.
& .\scripts\stop-service.cmd
Start-Sleep -Seconds 3
curl.exe -s http://127.0.0.1:8787/api/health
.\native\imgui\build\Release\llmquota-imgui.exe --repo-root .
```

Expected cold path:
1. Native window opens immediately with offline status text, then auto-spawns `scripts/service.mjs` (status mentions `Started service.mjs in ...` or `Waiting for llmquota API...`). Do NOT open a browser or run npm manually.
2. `Get-Content data/service.log -Tail 30` shows `[SCRAPER]` and `[SERVER]` children starting. Check there is exactly one root `service.mjs` launcher despite repeated 2s polls while it boots:
   `Get-CimInstance Win32_Process -Filter "Name='node.exe'" | Where-Object { $_.CommandLine -like '*scripts/service.mjs*' }`
   (count of `scripts\service.mjs`/`scripts/service.mjs` entries with arg `"scripts/service.mjs"` = 1 — note child `src/scraper/index.ts` and `src/server/index.ts` processes do not contain `service.mjs` in command line).
3. Within ~30s native window transitions to `Connected (...)` and renders cards. `curl.exe -s http://127.0.0.1:8787/api/health` returns `"ok":true`.
4. Per-card `Refresh` works (shows `refreshed`, or rate-limit message on rapid repeat click).
5. Close native window → `curl.exe -s http://127.0.0.1:8787/api/health` STILL returns `"ok":true` and `Get-Process llmquota-imgui` finds nothing. Optionally restore supervised task state cleanly:
   `& .\scripts\stop-service.cmd; Start-ScheduledTask -TaskName 'LLM Quota Dashboard'`

On Linux/macOS: stop the service manager unit (`systemctl --user stop llmquota.service` or launchctl `bootout`/`unload` per `docs/operations.md`), verify `curl -s http://127.0.0.1:8787/api/health` fails, run the native binary with `--repo-root .` and verify the same five points (with `ps -ef | grep service.mjs` for the single-launcher check and `pgrep llmquota-imgui` exit after window close).

Optional cross-client parity check (only if the sibling Rust egui binary is ALSO built — skip cleanly otherwise): with the daemon running, open both native clients side by side against `http://127.0.0.1:8787` and verify identical visible card group count, per-card row labels/order, status labels, `row_value_text` strings and summary group counts for the same `generated_at` snapshot — both implement identical rules over the same `/api/quota-state?format=json` payload and shared fixture.

- [ ] **Step 5: Commit and hand off CI verification**

```bash
git add .github/workflows/native-imgui.yml native/imgui/README.md docs/superpowers/plans/2026-12-24-native-imgui-client.md
git commit -m "ci(native): add C++ ImGui 3-OS build matrix and client docs"
```

Do NOT push or tag unless the user explicitly asks (AGENTS.md requires annotated version tag `v<version>` matching bumped `package.json` + README Version history on every push; release orchestration handles that separately). To verify all three OS builds via GitHub Actions once a branch is pushed per release policy, run the `native-imgui` workflow (`workflow_dispatch`) and confirm `ubuntu-latest`, `windows-latest` and `macos-latest` jobs all pass and upload `llmquota-imgui-<os>` artifacts. Record the CI run URL in the final report.
