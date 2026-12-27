# Operations

npm scripts, verification, and keeping the dashboard running. For the product
overview and documentation index, see [`../README.md`](../README.md).

## CLI reference

```bash
npm install
npm run scrape                # real data (default)
npm run scrape:mock           # drifting mock data
npm run scrape -- --once      # single tick then exit (for cron)
npm run scrape -- --once --out=PATH  # one-shot scrape to a custom snapshot
npm run gemini-login -- EMAIL  # link a Gemini Code Assist account
npm run server                # Express API on :8787
npm run ui                    # Vite dev server on :5173
npm run ui:build              # production build of UI → dist-ui/
npm run dev                   # all three, REAL data
npm run dev:mock              # all three, mock data
npm run reset-state           # wipe state.json, regenerate mock snapshot
npm run cards:check           # validate card JSON + cross-check state.json
npm run native:build          # Rust release → bin/ (llmquotad, llmquota, llmquota-app, llmquota-egui)
npm run native:test           # egui client and platform unit tests (cargo test --locked)
npm run query -- kimi         # agent CLI, text (same as llmquota.cmd kimi)
npm run query -- --json       # every vendor, JSON (add --json to any query)
npm run test:agent            # CLI query smoke test (live data)
npm test                      # pure-logic unit tests (node --test)
npm run typecheck             # tsc --noEmit
```

The scraper's `--out=PATH` / `SCRAPE_OUT` is the supported way for any
out-of-band caller to write somewhere other than `data/state.json`. See
[`agent.md#data-freshness-and-failure-behavior`](agent.md#data-freshness-and-failure-behavior).

**Install size:** `npm install --omit=dev` is the runtime install — no Vite,
Tailwind or TypeScript; the dashboard UI ships prebuilt in `dist-ui/`. A full
`npm install` is only needed for development (`npm run dev`) or rebuilding
the UI (`npm run ui:build` + commit `dist-ui/`).

## Verification

Verification for any non-trivial change: `npm run typecheck` must pass.

| Change | Also run |
|---|---|
| UI | `npm run ui:build` |
| Scraper | `npm run scrape:mock -- --once --out=data/mock-state.json` — on a running install never omit `--out` (it would overwrite the daemon's real snapshot) |
| Card JSON | `npm run cards:check` |
| Pure logic (`src/lib/`, `src/scraper/calculator.ts`, `src/cards/renewal.ts`, …) | `npm test` |
| `src/agent/` | `npm run test:agent` (live-data smoke test — see [`agent.md`](agent.md#environment)) |
| Native Rust client (`rust/egui/**`) | `npm run native:test` and `npm run native:build` (stages `bin/`) |
| Any card-related code | `npm run typecheck && npm run cards:check && npm run ui:build` |

## Releasing and pushing

**Rule: every push to a shared branch carries a version label** — an annotated
git tag `v<version>` that matches `package.json` `version`. Do not push branch
commits to `master` without its `v*` tag going along in the same push.

Release + push checklist:

1. **Verify clean tree and gates.** `git status --short` clean; run
   `npm run typecheck`, `npm test`, `npm run cards:check` (and
   `npm run ui:build` with rebuilt `dist-ui/` committed whenever `src/ui/**`
   changed). Never stage `data/` state or `.env`.
2. **Pick a fresh version.** Check remote tags first — tags are never reused or
   moved: `git ls-remote --tags origin v<version>` must print nothing for the new
   version. Bump with `npm version <patch|minor|major> --no-git-tag-version`
   (syncs `package-lock.json`; `src/version.ts` reads `package.json`).
3. **Update README Version history** in the same commit: new version row with
   release date (`YYYY-MM-DD`) and concise highlights.
4. **Commit and tag (annotated):**
   ```bash
   git add package.json package-lock.json README.md
   git commit -m "chore(release): v<version>"   # use the chosen version
   git tag -a v<version> -m "v<version>"        # annotated tag = version label
   ```
5. **Push branch and tag together:**
   ```bash
   git push --follow-tags origin master
   git ls-remote origin refs/heads/master refs/tags/v<version>
   ```
   `--follow-tags` pushes annotated tags that point at commits in the push. For
   a non-default branch pass the tag explicitly (`git push origin <branch>
   v<version>`). Never push local-only branches such as `local/runbook`, never
   push `DEPLOY.local.md`, and never force-push `master` unless the user
   explicitly asks. Release executables under `bin/` are build outputs and stay
   uncommitted; `dist-ui/` IS committed.

## Running the scraper as a service

Ready-made service definitions ship in `scripts/` — install steps are in each
file's header comment:

- **Linux / WSL (systemd):** [`../scripts/llmquota.service`](../scripts/llmquota.service),
  a user unit. On WSL, systemd must be enabled in `/etc/wsl.conf` (see
  [`setup.md#running-under-wsl2-or-plain-linux`](setup.md#running-under-wsl2-or-plain-linux)).
- **macOS (launchd):** [`../scripts/com.llmquota.dashboard.plist`](../scripts/com.llmquota.dashboard.plist),
  a LaunchAgent in `~/Library/LaunchAgents`.
- **Windows:** the logon task [below](#windows-logon-task-this-machine).

The systemd unit and the launchd agent both run
[`../scripts/run-service.sh`](../scripts/run-service.sh), which starts the
scraper daemon and the API server (:8787). On Windows,
[`../scripts/run-service.cmd`](../scripts/run-service.cmd) starts
[`../scripts/service.mjs`](../scripts/service.mjs), a lean Node launcher that
spawns the scraper and API server directly (`node --import tsx`, no
npm/concurrently wrapper chain). The API also serves the production dashboard
from `dist-ui/` — run `npm run ui:build` before restarting when the UI
changed. No Vite dev server runs in the deployed service, so nothing reloads
by itself: every code change needs a service restart on any platform. Every
launcher refuses to start a second copy when :8787 is already served.

Or roll your own — cron with a one-shot scrape:

```cron
* * * * * cd /path/to/llmquota && /usr/bin/env node --import tsx src/scraper/index.ts --once >> /tmp/quota-scraper.log 2>&1
```

Or a minimal systemd user unit (`~/.config/systemd/user/quota-scraper.service`;
the packaged `llmquota.service` adds install comments and runs the API too):

```ini
[Unit]
Description=LLMQuota quota scraper daemon
After=network.target

[Service]
Type=simple
WorkingDirectory=/path/to/llmquota
EnvironmentFile=/path/to/llmquota/.env
ExecStart=/usr/bin/env node --import tsx src/scraper/index.ts
Restart=on-failure
RestartSec=10

[Install]
WantedBy=default.target
```

### Windows logon task (this machine)

The dashboard is registered as a hidden logon task so it outlives terminals and
agent sessions:

- Task: **`LLM Quota Dashboard`** — trigger AtLogOn for the current user.
- Action: `wscript.exe scripts/start-service.vbs` → `node scripts/service.mjs`
  (spawns scraper + API directly; the API serves the built UI from
  `dist-ui/` at `http://127.0.0.1:8787`), logging to `data/service.log`
  (rotated daily: a log whose first entry is from an earlier day is renamed
  to `data/service.log.old` on launcher start; same-day starts append).
- Register or refresh the task:
  `powershell -ExecutionPolicy Bypass -File scripts/register-startup-task.ps1`
- Start/stop: `Start-ScheduledTask -TaskName 'LLM Quota Dashboard'` /
  `scripts\stop-service.cmd` (stops the task and kills the `service.mjs` node
  tree — stopping the task alone leaves the children running).
- The service launcher refuses to start if `:8787` is already listening.
  `npm run dev` remains the full developer stack (scraper + API + Vite dev UI
  on :5173, ~22 processes with `tsx watch` and npm/concurrently wrappers).
- After editing `src/ui/**`, run `npm run ui:build` before restarting — the
  service serves the last build, not the sources.

When a restart is needed:

| Change | Restart? |
|---|---|
| `src/scraper/**`, `src/server/**`, dependencies | **Yes** (daemon and launcher hold code in memory) |
| `src/ui/**` | **Yes**, after `npm run ui:build` |
| `config/cards/**`, `data/cards/**` (card JSON) | No (re-scanned on mtime change) |

Restart and verify from Git Bash (user overrides and runtime state stay plain
files under `data/`, never in the Windows registry):

```bash
npm run typecheck
npm run ui:build                        # only if src/ui/** changed — commit dist-ui/ too
cmd //c "scripts\\stop-service.cmd"     # stops the task AND the node tree; never Stop-ScheduledTask alone
powershell -NoProfile -Command "Start-ScheduledTask -TaskName 'LLM Quota Dashboard'"
sleep 30                                # allow the first scrape tick

curl -s http://127.0.0.1:8787/api/health   # ok:true + fresh state_generated_at
tail -20 data/service.log                 # if anything is off
```

`run-service.cmd` refuses to start while `:8787` is LISTENING; if a start
"seems to succeed" but nothing serves, hunt the stale process with
`netstat -ano | findstr ":8787"`. Never run `npm run scrape` / `scrape:mock`
on a live install without `--out=PATH` (it would overwrite `data/state.json`).

## Troubleshooting: blank UI / "does not provide an export named …"

Dev stack (`npm run dev`) only — the deployed service serves the built UI, so
Vite's module cache is not in play there. The React app can fail to mount if
Vite's dev module cache serves a stale or 0-byte transform (a source write
landing mid-transform that the native file watcher missed). Symptom: an empty
`#root`, and a browser console error such as `does not provide an export named
'ProviderCard'`; reloading reuses the same cached `?t=` URL so it never
recovers.

`vite.config.ts` sets `server.watch.usePolling: true` so every settled write
invalidates its module regardless of fs-event delivery. If the page is still
blank, restart the dev stack (`Ctrl+C`, then `npm run dev` again) — that
rebuilds Vite's module graph. (The deployed service serves the built UI and is
not affected; its Start-ScheduledTask/stop-service.cmd cycle is documented
[above](#windows-logon-task-this-machine).)

Do not remove the polling setting; file events are unreliable on this checkout
(tool writes, non-system drive).
