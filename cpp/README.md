# LLMQuota native client (C++ + Dear ImGui)

`llmquota-imgui` is the C++ sibling of `llmquota-egui`: the same dashboard,
drawn with Dear ImGui on GLFW and OpenGL 3, with no browser, WebView or HTML.
It talks to `llmquotad` over the same loopback JSON API and starts it when
the API is offline. It mirrors `rust/egui` module for module; the egui
README's feature list and scope limits apply here too.

## What it does

- Polls `GET {base}/api/quota-state?format=json` on a background thread every
  15 s (every 3 s while the daemon has no `state.json` yet, every 2 s while
  offline). The UI thread never blocks on the network or on starting a process.
- If `:8787` refuses connections, runs `llmquotad --launch` (at most once per
  15 s), which starts the daemon the way its Launch at Login entry would, or
  detached when there is none. `llmquotad` is found next to this executable
  (`bin/` holds both), or at `--daemon <path>` / `LLMQUOTAD`.
- Draws the header (logo, version, live/mock badge, `Dashboard | Cards (N)`,
  refresh, sort, density, global `☰` menu), the seven status panels, the
  next pick, the card grid with drag-and-drop ordering, pulse sparklines with
  their chart popups, per-card `☰` menus, the status legend and the Cards
  registry with filter and Show/Hide.
- Writes (`POST /api/cards/{id}/refresh`, `PUT /api/settings`,
  `PUT /api/cards/{id}`) fetch a Bearer token lazily from `GET /api/session`,
  send no `Origin` header, follow no redirects, retry once on 401 and report
  429 `Retry-After` and 409 (mock data) without echoing response bodies.
- Closing the window does not stop the daemon.
- Honors display scaling like egui: the UI is laid out in points and drawn at
  the monitor's content scale (175% on Windows makes a point 1.75 pixels), with
  fonts rasterized at full pixel density. The window opens at 1360x900 points
  and rescales when it moves to a monitor with another scale. Windows gets a
  per-monitor v2 DPI manifest; on macOS the Retina factor is used as is.
- Font sizes are the web UI's CSS pixels: ImGui sizes a font by its
  ascent-to-descent height, so each face is pushed at `css_px` times its
  (ascent - descent) / unitsPerEm (1.33 for Segoe UI, 1.16 for DejaVu), which
  makes text the size Chrome draws it at the same scale.

## UI preferences

`native-imgui-ui.json` in the daemon's data folder (`llmquotad
--print-data-dir`; in a checkout, `<repo>/data/`), written atomically. Same
fields as egui's `native-egui-ui.json`: `custom_order`, `sort_mode`,
`compact`.

## Build and test

CMake 3.24 or newer and a C++20 compiler (MSVC 2022, GCC 12, Clang 15 or
Xcode 15). Dependencies are downloaded at configure time and checked by
SHA-256 (`cmake/Dependencies.cmake`, `cmake/Gui.cmake`): Dear ImGui, GLFW,
cpp-httplib, nlohmann/json, doctest and the DejaVu fonts, which are embedded
in the executable.

```bash
npm run native:build          # also builds cpp/ in Release and stages bin/llmquota-imgui
# or directly:
cmake -S cpp -B cpp/build -DCMAKE_BUILD_TYPE=Release
cmake --build cpp/build --config Release --parallel
ctest --test-dir cpp/build -C Release --output-on-failure
```

`npm run native:build` uses `cmake` from `PATH`, or on Windows the copy that
Visual Studio bundles (found with `vswhere`). Without CMake it skips this
client and stages the Rust executables only.

Linux needs the X11 and OpenGL development packages:

```bash
sudo apt-get install -y libgl1-mesa-dev libx11-dev libxrandr-dev libxinerama-dev \
  libxcursor-dev libxi-dev libxkbcommon-dev
```

`-DLLMQUOTA_IMGUI_APP=OFF` builds only the core library and its tests (no
OpenGL or windowing libraries needed). The `native-imgui` workflow builds and
tests on Windows, macOS and Linux and uploads the executables.

## Run

```bash
./bin/llmquota-imgui
./bin/llmquota-imgui --daemon /path/to/llmquotad --base-url http://127.0.0.1:8787
```

`--base-url` accepts only `http://` on `127.0.0.1`, `localhost` or `[::1]`.

## Layout

| Path | What |
|---|---|
| `src/core/` | Everything without a window, linked into the tests: `model` (JSON, statuses, grouping, sorting, formatting), `dates`, `pulse`, `prefs`, `service` (finding and starting `llmquotad`, opening links), `process`, `client` (the worker thread), `settings`, `layout`, `controller` (state between frames) |
| `src/ui/` | ImGui drawing: `theme`, `fonts`, `widgets`, `menus`, `pulse_widget`, `card`, `app` |
| `tests/` | doctest unit tests, ported from the egui tests, plus a loopback HTTP test of the worker |

Status, window and routing rules mirror `rust/egui/src/model.rs` and the
shared TypeScript rules it mirrors; when one changes, change all of them and
their tests together.
