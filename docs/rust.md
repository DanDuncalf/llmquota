# Installing and running llmquotad

LLMQuota is one per-user daemon and a few small clients, all built from the
Rust workspace in `rust/` (the C++ client from `cpp/`). It needs no Node, npm
or other runtime to run. It replaced the original Node service, and answers
every HTTP request byte for byte as that service did: `rust/parity` checks it
against goldens recorded from the TypeScript code before it was removed.

| Binary | What it is |
|---|---|
| `llmquotad` | The daemon: scrapers, the API and the dashboard on `http://127.0.0.1:8787/`, the tray icon and Launch at Login |
| `llmquota` | Console CLI: `query` (the agent CLI), `scrape --once`, `cards check`, `reset-state`, `gemini-login`, `autostart on\|off`, `stop`, `migrate` |
| `llmquota-egui` | The native egui client (`rust/egui`); starts `llmquotad` when the API is offline |
| `llmquota-imgui` | The native C++ client (`cpp/`, Dear ImGui): the same dashboard as egui, built with CMake; starts `llmquotad --launch` when the API is offline |

## Install from a release

Releases bundle all four binaries (`llmquotad`, `llmquota`, `llmquota-egui`,
`llmquota-imgui`), the cross-platform GUI installer (`llmquota-setup`),
`skills/llmquota/SKILL.md`, and the interactive scripts. The daemon and embedded
Web UI (`llmquotad`) are always installed; you can independently check or
uncheck the **CLI tool**, **Rust desktop UI** (`egui`), and **C++ desktop UI**
(`ImGui`) — or uncheck all three for the Web UI only.

- **Cross-platform GUI installer (`llmquota-setup`):** download and run
  `llmquota-setup-<version>-<os>` (Windows, macOS, or Linux). Online, it
  downloads only the binaries you check from GitHub Releases; run from inside
  an extracted release archive (or with `--from-dir`), it installs offline.
  Supports **Modify / Upgrade** (unchecking a component removes it),
  **Uninstall** (preserving user data unless you check delete), and headless
  flags (`--dir`, `--from-dir`, `--cli`/`--no-cli`, `--egui`, `--imgui`,
  `--web-only`, `--all`, `--autostart`/`--no-autostart`, `--path`/`--no-path`,
  `--shortcuts`/`--no-shortcuts`, `--no-launch`, `--uninstall [--remove-data]`,
  `--yes`).
- **Interactive scripts (offline from an archive, or online from Releases):**
  - Windows: `.\install.ps1` (flags: `-Cli`/`-NoCli`, `-Egui`, `-Imgui`,
    `-WebOnly`, `-All`, `-Autostart`/`-NoAutostart`, `-AddPath`/`-NoPath`,
    `-InstallDir`, `-FromDir`, `-NoLaunch`, `-Yes`).
  - macOS / Linux: `bash install.sh` (flags: `--cli`/`--no-cli`, `--egui`,
    `--imgui`, `--web-only`, `--all`, `--autostart`/`--no-autostart`,
    `--path`/`--no-path`, `--dir`, `--from-dir`, `--no-launch`, `--yes`).
- **Portable unzip:** unzip the archive for your OS into a folder you keep (for
  example `%LOCALAPPDATA%\Programs\llmquota` or `~/Applications/llmquota`) and
  run `llmquotad`. The tray icon appears; choose **Launch at Login** to start it
  at every login, and **Open in Browser** to see it.

The daemon itself now handles all lifecycle commands directly —
`llmquotad --launch | --stop | --restart | --status | --autostart on|off|status | --print-data-dir`
— so upgrades, Launch at Login, and uninstalls work even when the `llmquota`
CLI binary is not installed. (On Windows, `llmquotad` attaches to the parent
terminal when run with those flags so output prints cleanly without flashing a
console window at login.)

The binaries are not signed yet:

- **Windows:** SmartScreen may say "Windows protected your PC". Choose
  **More info**, then **Run anyway**. The first time you turn on **Allow LAN
  Connections**, Windows Firewall asks to allow `llmquotad`; allowing it on
  private networks needs an administrator.
- **macOS:** clear the download quarantine once, or launchd cannot start the
  daemon at login: `xattr -dr com.apple.quarantine ~/Applications/llmquota`.
- **Linux:** on GNOME the tray icon needs the AppIndicator extension.

## Versions

Every response from llmquotad carries `x-llmquota-version` (for example
`0.14.3`). Each client shows its own version beside "LLMQuota" in the title bar.
When the server's differs, it adds "server version v… ⚠" in amber, and the
tooltip says which side is which. A server too old to send the header gets no
warning.

## Who talks to providers

Only llmquotad. It holds the provider sign-ins and keys, runs every scraper and
fetches card logos (`GET /api/cards/:id/logo`). The web page, egui, the C++
client and the CLI talk to one llmquota server and nothing else: no provider
API, no provider site, no favicon service. A client opened on a remote server
never starts or polls the daemon on its own computer. The CLI scrapes by itself
only when no daemon answers (see [agent.md](agent.md)). An error such as
"This operation was aborted" on a card is the server's scraper timing out
(`SCRAPE_HTTP_TIMEOUT_MS`, default 15 s); its log is the newest `<data>/llmquotad-<date>.log`.

## Where files live

| | Location |
|---|---|
| Data (`state.json`, `settings.json`, `api-token`, `access-key.json`, `endpoint.json`, `port.json`, `tls/`, `cards/`, logs) | `--data-dir`, else `LLMQUOTA_DATA`, else a `data/` folder next to the binaries (portable mode), else `<checkout>/data` when run from a checkout, else `%LOCALAPPDATA%\llmquota`, `~/Library/Application Support/llmquota` or `~/.local/share/llmquota` |
| Secrets | `<data>/.env` (in a checkout: `<checkout>/.env`). On macOS the daemon reads only this file and launchd's environment, not `~/.zshrc` |
| Dashboard and shipped cards | Embedded in `llmquotad`; an installed copy unpacks them to `<data>/app/<version>/` |
| Log | `<data>/llmquotad-YYYY-MM-DD_HH-MM-SS.log`, see [Logs](#logs) |

`llmquotad --print-data-dir` prints the data folder.

## Logs

Started in the background (at login, from a client or the tray), llmquotad
writes to dated files in its data folder: `llmquotad-YYYY-MM-DD_HH-MM-SS.log`,
named for when each one started. Settings → Logs in every client:

| Setting | Default | Range |
|---|---|---|
| Keep a log | on | off sends the output nowhere |
| Keep | 3 files | 1 to 100 |
| Each log | 24 hours | 1 hour to 720 hours (30 days) |

The daemon checks every 30 seconds. When the current file's period is over it
starts a new one, then lists every `llmquotad-*.log` in the folder, sorts them by
the date in their names and deletes the oldest until `Keep` are left. Changing
the settings deletes nothing; the next new file applies them. A restart carries
on in the newest file while its period lasts. Logs from older builds
(`llmquotad.log`, `llmquotad.log.old`) are renamed into the series on the first
start. Run in a console (`llmquotad` with no `--background`), output stays in the
console and these settings don't apply.

## Port

`llmquotad` serves on `API_PORT` (in `.env`), else 8787. If another program
already holds that port, it serves on the next free one (up to 100 ports on)
and saves it in `<data>/port.json`, so it keeps the same port on every start
and links you shared keep working. A dialog then says which port it found and
lets you keep it (**OK**) or type another, which restarts the daemon there.
The first client to connect shows the dialog (egui, C++ or the web page);
if none does within a few seconds, the tray opens it in the browser. Run
headless (`--no-tray`, or at login with no tray host) it never waits for an
answer: it serves on the new port and writes a line to the log.
`llmquotad --port <n>` serves on `n` and saves it the same way. Changing
`API_PORT` starts over from the new port. The desktop clients and the
`llmquota` CLI read the port from `<data>/endpoint.json`, so they follow it;
`--base-url` (and `LLMQUOTA_API`) still fix an address.

## Tray menu

**Open in Browser**, **Open Rust App (egui)**, **Open C++ App (ImGui)**,
**Allow LAN Connections**, **Copy Read-only Link**, **Remote Access…**,
**Launch at Login** and **Quit**. Open Rust App and Open C++ App launch
`llmquota-egui` and `llmquota-imgui` next to `llmquotad` (greyed out when that
executable is not installed beside the daemon).
Copy Read-only Link copies this computer's read-only link (greyed while LAN
is off). Remote Access… opens the dashboard's Remote access dialog,
where the admin link, HTTPS and both key resets sit next to their
warnings. Launch at Login writes the
"LLM Quota Dashboard" logon task (Windows, restarted up to 3 times if it
crashes), the `com.llmquota.daemon` LaunchAgent (macOS) or
`~/.config/autostart/llmquota.desktop` (Linux); the check mark reads the OS
entry itself. `llmquota autostart on|off|status` does the same from a
terminal. On a clean quit (tray **Quit**, `llmquota stop`, SIGTERM/Ctrl+C — not a
port-roll restart), the daemon first writes `<data>/shutdown-notice` (the
serving port) and keeps serving for ~2 s with `shutting_down: true` in
`GET /api/health` before closing. Native egui and ImGui clients on the same machine watch for the notice,
confirm from their active server's own `GET /api/health` (`shutting_down: true`)
that the server they are attached to is stopping, and close their own windows
before the daemon exits — whether that server was reached by loopback, LAN IP
or hostname. Clients viewing a different server stay open; browser tabs
polling `/api/health` show "LLMQuota Server stopped — You can close this
window now." Removed on next daemon start.

Quit and `llmquota stop` exit cleanly, so the restart policy leaves
the daemon stopped.

## LAN mode and remote access

Off on every install. When on, other devices on your network can use this
computer's llmquota, each with a key. Requests from this computer never need
one. Turning it off closes the network listeners at once; the machine itself
keeps its access. The switch is saved in `<data>/lan.json`; `LLMQUOTA_LAN=1`
or `0` overrides it.

### Keys and links

On its first start llmquotad makes two keys (128-bit, Crockford base32) in
`<data>/access-key.json` (0600):

- **Read-only**: the device can look, nothing else.
- **Admin**: the device can also change refresh rates, alert settings, card
  aliases, card links and which cards show. Faster refresh rates make more
  requests to your providers and can run into their rate limits, so share it
  only with devices you control. Adding or deleting cards, the keys, LAN and
  HTTPS stay on this computer.

Each key is shared as one link, for example
`http://192.168.0.99:8787/#key=3QZ7K9M2D4X8V1R6T0N5B2C7HF&name=office`. The
key sits after `#`, which a browser never sends: opened in a browser, the
page moves it into the browser's storage, clears it from the address bar and
sends it in the `X-LLMQuota-Key` header. Some browsers may still remember the
typed address in their autocomplete. Pasted into the egui or C++ client's
Settings → **Servers…** → **Add server…**, it adds a server.

To see both links: Settings → **Remote access…** (in either desktop client
while it shows This computer, or in the web page opened on this computer), or
`llmquota key show`.

Resetting a key (Settings, or `llmquota key reset read|admin`) disconnects
every device using its link until you give it the new one; the other key and
this computer keep working. `LLMQUOTA_ACCESS_KEY` and `LLMQUOTA_ADMIN_KEY` set
the keys for headless installs (they can't be reset from the UI then).

Ten wrong keys from one address in a minute block it for 60 seconds, doubling
up to 15 minutes; a valid key always gets through.

### Several servers in the desktop clients

The egui and C++ clients keep a list of servers in their own prefs file
(`native-egui-ui.json`, `native-imgui-ui.json`): This computer, then each server
added from its link, under an alias. With two or more, a switcher sits beside
the title; one server shows at a time, never a combined view. The prefs file
holds only each server's address and llmquota key, never a provider key:
provider keys stay in the server's `.env`. A refused key shows a banner with
**Paste new link** and **Retry**. A client installed without llmquotad beside
it lists only added servers.

New alerts become system notifications on every connected client (web page,
egui and C++), titled with the server's alias; each client remembers which
alerts it has shown per server. Browsers show notifications only on a secure
page, so a browser on another device gets them only with HTTPS on.

### HTTPS (optional)

With HTTPS off, keys and quota data cross your network in plain text: fine on
a home network, but anyone watching the same Wi-Fi could read a key. Never
port-forward llmquotad to the internet; use Tailscale, WireGuard or an SSH
tunnel to reach it from outside.

Turn HTTPS on with **Use HTTPS** in the Remote access dialog (it asks
first), or `llmquota tls on`. llmquotad makes a self-signed ECDSA P-256
certificate once in `<data>/tls/` and keeps it until that folder is deleted.
Links then start with `https://` and carry the certificate's fingerprint
(`&fp=...`); the desktop clients accept exactly that certificate and refuse
any other. A browser shows a certificate warning once per device, which you
accept. This computer stays on plain HTTP; another device using an old
`http://` link is told to paste the new one. The keys don't change. The
switch is saved in `<data>/tls.json`; `LLMQUOTA_TLS=1` or `0` overrides it.
The C++ client opens `https://` links only when built with
`-DLLMQUOTA_HTTPS=ON` (see `cpp/README.md`).

## Switching over from the Node service

This is for a machine still running the Node version from an older checkout
(`master` before the Rust port, or a tag up to `v0.14.0`). That checkout keeps
working on its own; this repository no longer contains its code.

1. **Stop the Node service** (Windows: `scripts\stop-service.cmd` in the old
   checkout; macOS:
   `launchctl bootout gui/$(id -u)/com.llmquota.dashboard`; Linux:
   `systemctl --user stop llmquota`).

2. **Migrate:** `llmquota migrate --from <checkout>` (add `--dry-run` to see
   the plan first). It copies the checkout's `data/` and `.env` into the new
   data folder without overwriting anything, removes the old LaunchAgent or
   systemd unit, updates the Windows logon task in place to run `llmquotad`,
   and starts the daemon. Run from a checkout build instead, the data folder
   is the checkout's own `data/` and nothing is copied.

## Building from source

```bash
npm run native:build   # all five executables, staged together in bin/
# or directly:
cd rust && cargo build --release -p llmquotad -p llmquota-cli -p llmquota-egui
cmake -S cpp -B cpp/build -DCMAKE_BUILD_TYPE=Release && cmake --build cpp/build --config Release
```

`npm run native:build` (`scripts/build-native.mjs`, the one build step that
uses Node) runs both and builds the C++ client when it finds CMake (on `PATH`,
or the copy Visual Studio bundles on Windows), skipping it otherwise; see
`cpp/README.md`. Without Node, run the `cargo` and `cmake` lines yourself.

Linux needs the usual X11, Wayland and OpenGL development packages for egui (see `rust/egui/README.md`). The daemon
embeds the committed `dist-ui/`, so building it needs no Node; rebuild the UI
(`npm run ui:build`) before `cargo build` only when you change `src/ui/`. `rust/parity/README.md` explains the parity suite.
