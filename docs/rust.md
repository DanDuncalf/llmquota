# The Rust daemon (preview on `AwayFromTS`)

The Rust port replaces the Node service with one per-user daemon and three
small clients. It answers every HTTP request byte for byte like the
TypeScript server (checked by `rust/parity` against goldens recorded from
it) and needs no Node, npm or runtime to run. The TypeScript code stays
until the switch-over below is done.

| Binary | What it is |
|---|---|
| `llmquotad` | The daemon: scrapers, the API and the dashboard on `http://127.0.0.1:8787/`, the tray icon and Launch at Login |
| `llmquota-app` | Desktop viewer: starts the daemon if needed and shows the dashboard in a window |
| `llmquota` | Console CLI: `query` (the agent CLI), `scrape --once`, `cards check`, `reset-state`, `gemini-login`, `autostart on\|off`, `stop`, `migrate`, `shadow` |
| `llmquota-egui` | The native egui client, now a member of the same workspace (`rust/egui`); starts `llmquotad` with the viewer's launch code instead of Node |
| `llmquota-imgui` | The native C++ client (`cpp/`, Dear ImGui): the same dashboard as egui, built with CMake; starts `llmquotad --launch` when the API is offline |

## Install from a release

Unzip the archive for your OS into a folder you keep (for example
`%LOCALAPPDATA%\Programs\llmquota` or `~/Applications/llmquota`) and run
`llmquotad`. The tray icon appears; choose **Launch at Login** to start it at
every login, and **Open in Browser** or **Open Desktop App** to see it.

The binaries are not signed yet:

- **Windows:** SmartScreen may say "Windows protected your PC". Choose
  **More info**, then **Run anyway**. The first time you turn on **Allow LAN
  Connections**, Windows Firewall asks to allow `llmquotad`; allowing it on
  private networks needs an administrator.
- **macOS:** clear the download quarantine once, or launchd cannot start the
  daemon at login: `xattr -dr com.apple.quarantine ~/Applications/llmquota`.
- **Linux:** the desktop viewer needs WebKitGTK 4.1 (`libwebkit2gtk-4.1-0`;
  without it the tray opens the browser). On GNOME the tray icon needs the
  AppIndicator extension.

## Where files live

| | Location |
|---|---|
| Data (`state.json`, `settings.json`, `api-token`, `cards/`, logs) | `--data-dir`, else `LLMQUOTA_DATA`, else a `data/` folder next to the binaries (portable mode), else `<checkout>/data` when run from a checkout, else `%LOCALAPPDATA%\llmquota`, `~/Library/Application Support/llmquota` or `~/.local/share/llmquota` |
| Secrets | `<data>/.env` (in a checkout: `<checkout>/.env`). On macOS the daemon reads only this file and launchd's environment, not `~/.zshrc` |
| Dashboard and shipped cards | Embedded in `llmquotad`; an installed copy unpacks them to `<data>/app/<version>/` |
| Log | `<data>/llmquotad.log` (one day per file, the previous day in `.old`) |

`llmquotad --print-data-dir` prints the data folder.

## Tray menu

**Open in Browser**, **Open Desktop App**, **Allow LAN Connections**, **Copy
Network URL**, **Launch at Login** and **Quit**. Launch at Login writes the
"LLM Quota Dashboard" logon task (Windows, restarted up to 3 times if it
crashes), the `com.llmquota.daemon` LaunchAgent (macOS) or
`~/.config/autostart/llmquota.desktop` (Linux); the check mark reads the OS
entry itself. `llmquota autostart on|off|status` does the same from a
terminal. Quit and `llmquota stop` exit cleanly, so the restart policy leaves
the daemon stopped.

## LAN mode

Off on every install. When on, other devices on your network can open the
dashboard at the **Copy Network URL** address, read-only: they cannot see
the write token, change settings or refresh a card. Turning it off closes
the network listener at once; the machine itself keeps its access. The
switch is saved in `<data>/lan.json`; `LLMQUOTA_LAN=1` or `0` overrides it.

## Switching over from the Node service

1. **Shadow run (48 hours recommended).** Keep the Node service running and
   start the Rust daemon beside it on another port with its own data folder:

   ```bash
   API_PORT=8788 LLMQUOTA_LOCK_DIR=<checkout>/data llmquotad --data-dir ~/llmquota-shadow --no-tray
   ```

   `LLMQUOTA_LOCK_DIR` makes both daemons take the same OAuth refresh locks,
   since they refresh the same Claude and Kimi logins.

   Copy your `.env` into `~/llmquota-shadow/` first if the checkout's `.env`
   holds your keys. Compare the two snapshots from time to time:

   ```bash
   llmquota shadow <checkout>/data/state.json ~/llmquota-shadow/state.json
   ```

   It lists buckets only one side has and fields that differ; used % may
   drift by up to 2 points (`--tolerance`) and reset times by 2 minutes,
   since the two scrape at different moments. Stop the shadow copy with
   `LLMQUOTA_DATA=~/llmquota-shadow llmquota stop`.

2. **Stop the Node service** (Windows: `scripts\stop-service.cmd`; macOS:
   `launchctl bootout gui/$(id -u)/com.llmquota.dashboard`; Linux:
   `systemctl --user stop llmquota`).

3. **Migrate:** `llmquota migrate --from <checkout>` (add `--dry-run` to see
   the plan first). It copies the checkout's `data/` and `.env` into the new
   data folder without overwriting anything, removes the old LaunchAgent or
   systemd unit, updates the Windows logon task in place to run `llmquotad`,
   and starts the daemon. Run from a checkout build instead, the data folder
   is the checkout's own `data/` and nothing is copied.

## Building from source

```bash
npm run native:build   # all five executables, staged together in bin/
# or directly:
cd rust && cargo build --release -p llmquotad -p llmquota-cli -p llmquota-app -p llmquota-egui
cmake -S cpp -B cpp/build -DCMAKE_BUILD_TYPE=Release && cmake --build cpp/build --config Release
```

`npm run native:build` builds the C++ client when it finds CMake (on `PATH`,
or the copy Visual Studio bundles on Windows) and skips it otherwise; see
`cpp/README.md`.

Linux needs `libwebkit2gtk-4.1-dev` for the viewer and the usual X11, Wayland and OpenGL development packages for egui (see `rust/egui/README.md`). Rebuild the UI
(`npm run ui:build`) before `cargo build` when the UI changes, because the
daemon embeds `dist-ui/`. `rust/parity/README.md` explains the parity suite.
