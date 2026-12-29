# LLMQuota native client (C++ + Dear ImGui)

`llmquota-imgui` is the C++ sibling of `llmquota-egui`: the same dashboard,
drawn with Dear ImGui on GLFW and OpenGL 3, with no browser, WebView or HTML.
It talks to `llmquotad` over the same loopback JSON API and starts it when
the API is offline, and can also show other machines' llmquotad, added from
a link with a key ([remote access](../docs/rust.md#lan-mode-and-remote-access)). It mirrors `rust/egui` module for module; the egui
README's feature list and scope limits apply here too.

## What it does

- Polls `GET {base}/api/quota-state?format=json` on a background thread every
  15 s (every 3 s while the daemon has no `state.json` yet, every 2 s while
  offline). The UI thread never blocks on the network or on starting a process.
- If `:8787` refuses connections, runs `llmquotad --launch` (at most once per
  15 s), which starts the daemon the way its Launch at Login entry would, or
  detached when there is none. `llmquotad` is found next to this executable
  (`bin/` holds both), or at `--daemon <path>` / `LLMQUOTAD`.
- Draws a one-line header (logo and name, the list/cards layout button, the
  Settings gear and `Cards`, or `Dashboard` inside Cards) over the compact
  list: one row per card with its provider logo, name, pulse sparkline (its
  chart popup still opens on hover) and two used percentages (5h plus weekly,
  else monthly) or a balance, with the account's alias in place of its email
  when one is set. Hovering the rest of a row shows the whole card beside or
  below it. A card says its status once, in one chip under the name (drawn
  icons; a stale card adds its age), colors each window's bar by its status,
  hides empty parts (no renewal date, idle token tables, the no-traffic model
  link) and labels every prepaid dollar amount BALANCE. The title bar shows
  one `updated` time. The layout button swaps the list for the card grid with
  drag-and-drop ordering and per-card `☰` menus. The Cards registry keeps its
  filter and Show/Hide. There are no status panels, next-pick banner or legend.
- A card's `☰` opens a pane: a Name box (the account alias, saved as
  `account_aliases` in the daemon's settings so every client shows it) and
  Refresh rate, Graph view and Alert at drop-down lists, each with Default,
  the presets and Custom… (a small pop-up stating the range: refresh 10–300 s, graph 5–1440 min, alert 1–100 %),
  plus Refresh and Hide. Picks apply at once and keep the pane open. A custom
  graph length crops the next longer pulse grid.
- Settings (slider icon) is a pane like the card's ☰: the theme as an icon and
  three icon buttons (System, Light, Dark), drop-down lists for the order,
  Always on top (In the small list, the default; Always; Off, via
  `GLFW_FLOATING`), refresh, graph view and alert (each with Custom…), and
  checkboxes for Hide unavailable cards, smart quiet and the alerts, then
  Reload data.
- The small list's window takes the list's height (and grows while Settings
  is open); the list and the full cards each keep their own window size. A
  row's hover card opens in its own borderless window beside the list (a
  second GLFW window with an ImGui context of its own, sharing the fonts), one
  at a time, without the console line: the row's logo opens the console.
- The title mark animates on hover like the mark on threadbull.com
  (`src/core/logo.cpp`).
- The app's own icon (title bar, taskbar, and executable/File Explorer icon on Windows) is the C++ logo; see
  `assets/README.md` for its terms.
  System follows the Windows app theme (`AppsUseLightTheme`, checked every
  2 s) and means Dark on macOS and Linux. Light mode mirrors each Tailwind
  shade (50 and 950, 100 and 900, and so on), like the web page and egui.
- Provider logos are the card footer's favicons, fetched once per card from
  `GET {base}/api/cards/{id}/logo` and decoded with stb_image; until one
  arrives, or when there is none, the row shows a letter tile.
- Writes (`POST /api/cards/{id}/refresh`, `PUT /api/settings`,
  `PUT /api/cards/{id}`) fetch a Bearer token lazily from `GET /api/session`,
  send no `Origin` header, follow no redirects, retry once on 401 and report
  429 `Retry-After` and 409 (mock data) without echoing response bodies.
- Closing the window does not stop the daemon.
- Honors display scaling like egui: the UI is laid out in points and drawn at
  the monitor's content scale (175% on Windows makes a point 1.75 pixels), with
  fonts rasterized at full pixel density. The window opens at 460x600 points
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
`layout` (`list` or `cards`), `theme` (`system`, `light` or `dark`),
`hide_unavailable`, `on_top` (`list`, `always` or `off`) and the window sizes
`list_width`, `cards_width` and `cards_height` (points). Unknown values fall
back to `list`, `system` and `list`. The server list is in the same file:
`servers` (each `id`, `alias`, `url`, `key`, `fp` for an https:// server,
`role`, its own `custom_order` and `alerts_seen`), `active_server`,
`local_alias` and `alerts_seen`. It holds llmquota access keys only, never a
provider key, and is written with owner-only permissions.

## Build and test

CMake 3.24 or newer and a C++20 compiler (MSVC 2022, GCC 12, Clang 15 or
Xcode 15). Dependencies are downloaded at configure time and checked by
SHA-256 (`cmake/Dependencies.cmake`, `cmake/Gui.cmake`): Dear ImGui, GLFW,
cpp-httplib, nlohmann/json, stb_image, doctest and the DejaVu fonts, which are embedded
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
OpenGL or windowing libraries needed).

`-DLLMQUOTA_HTTPS=ON` lets the client open `https://` server links (a server
with HTTPS on). It needs OpenSSL 3 (`libssl-dev` on Linux, Homebrew
`openssl@3` with `-DOPENSSL_ROOT_DIR=$(brew --prefix openssl@3)` on macOS, an
OpenSSL 3 install on Windows, whose DLLs must then sit beside the
executable). It is off by default, so the default build needs no OpenSSL;
without it the Add server dialog says it can't open `https://` links. The
certificate is pinned to the fingerprint in the link (`src/core/https.cpp`),
so no certificate authority is involved. The `native-imgui` workflow builds and
tests on Windows, macOS and Linux and uploads the executables.

## Run

```bash
./bin/llmquota-imgui
./bin/llmquota-imgui --daemon /path/to/llmquotad --base-url http://127.0.0.1:8787
```

Without `--base-url` the client reads the local daemon's port from
`endpoint.json` in its data folder, so it follows a daemon that rolled off a
busy port (see docs/rust.md, Port), and shows the port dialog when the daemon
asks for it.

`--base-url` accepts only `http://` on `127.0.0.1`, `localhost` or `[::1]`.
Other servers are added in Settings → **Servers…** → **Add server…** from their links.

## Layout

| Path | What |
|---|---|
| `src/core/` | Everything without a window, linked into the tests: `model` (JSON, statuses, grouping, sorting, formatting), `dates`, `pulse`, `prefs`, `service` (finding and starting `llmquotad`, opening links), `process`, `client` (the worker thread), `settings`, `layout`, `compact` (row values), `logos` (fetch and decode), `controller` (state between frames) |
| `src/ui/` | ImGui drawing: `theme`, `fonts`, `widgets`, `menus`, `pulse_widget`, `card`, `app` |
| `tests/` | doctest unit tests, ported from the egui tests, plus a loopback HTTP test of the worker |

Status, window and routing rules mirror `rust/egui/src/model.rs` and the
shared TypeScript rules it mirrors; when one changes, change all of them and
their tests together.
