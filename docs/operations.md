# Operations

Commands, verification, releases and keeping the dashboard running. For the
product overview and documentation index, see [`../README.md`](../README.md);
for installing, the tray and the data folder, see [`rust.md`](rust.md).

## Command reference

```bash
llmquotad                          # daemon: scrapers + API/UI on :8787 + tray
llmquotad --mock                   # the same with drifting mock data
llmquotad --no-tray                # no tray icon (servers, SSH sessions)
llmquotad --print-data-dir         # where state, settings, .env and logs live

llmquota kimi                      # agent CLI, text
llmquota --json                    # every vendor, JSON (add --json to any query)
llmquota scrape --once             # one tick, then exit
llmquota scrape --once --out=PATH  # one-shot scrape to a custom snapshot
llmquota scrape --mock             # scraper loop alone, mock data
llmquota gemini-login EMAIL        # link an Antigravity / Gemini account
llmquota cards check               # validate card JSON + cross-check state.json
llmquota reset-state               # wipe state.json, regenerate a mock snapshot
llmquota autostart on|off|status   # Launch at Login from a terminal
llmquota stop                      # stop the running daemon cleanly
llmquota migrate --from <checkout> # move from the Node version

npm run ui                         # Vite dev server on :5173 (proxies /api to :8787)
npm run ui:build                   # production build of the UI → dist-ui/
npm test                           # web UI shared-logic unit tests (node --test)
npm run typecheck                  # tsc --noEmit
npm run native:build               # every executable, release build, staged in bin/
npm run native:test                # egui client and platform unit tests
```

The scraper's `--out=PATH` / `SCRAPE_OUT` is the supported way for any
out-of-band caller to write somewhere other than the daemon's `state.json`. See
[`agent.md#data-freshness-and-failure-behavior`](agent.md#data-freshness-and-failure-behavior).

Running needs none of the Node tooling: the binaries embed the built UI.
Node is only for working on the web UI (`npm install`, then the `npm run`
lines above).

## Verification

| Change | Run |
|---|---|
| Any Rust code (`rust/**`) | `cd rust && cargo test --workspace`, then the three parity checks in [`../rust/parity/README.md`](../rust/parity/README.md) |
| Web UI (`src/ui/**`, `src/lib/`, `src/cards/`) | `npm run typecheck && npm test && npm run ui:build`, commit `dist-ui/`, then `cargo run -p llmquota-parity -- record --only http-surface` and commit the goldens |
| A rule both sides share (status, windows, availability, rankings, alerts) | Both rows above: the Rust rule and its TypeScript copy must agree |
| Scraper | `llmquota scrape --once --mock --out=<tmp>/mock-state.json` — on a running install never omit `--out` (it would overwrite the daemon's real snapshot); `cargo run -p llmquota-parity -- scrape check` |
| Card JSON | `llmquota cards check` |
| Agent CLI | `cargo run -p llmquota-parity -- agent check` |
| Native clients (`rust/egui/**`, `cpp/**`) | `npm run native:test` and `npm run native:build` (stages `bin/`) |

## Releasing and pushing

**Rule: every push to a shared branch carries a version label** — an annotated
git tag `v<version>` that matches `package.json` `version`. Do not push branch
commits to `master` without its `v*` tag going along in the same push.

Release + push checklist:

1. **Verify clean tree and gates.** `git status --short` clean; run the
   [verification](#verification) rows for what changed (and `npm run ui:build`
   with rebuilt `dist-ui/` and the `http-surface` goldens committed whenever
   `src/ui/**` changed). Never stage data-folder state or `.env`.
2. **Pick a fresh version.** Check remote tags first — tags are never reused or
   moved: `git ls-remote --tags origin v<version>` must print nothing for the new
   version. Bump with `npm version <patch|minor|major> --no-git-tag-version`
   (syncs `package-lock.json`; `rust/core/build.rs` and `src/version.ts` read
   `package.json`). A version bump changes the version the server reports, so
   re-record the goldens that carry it (`cargo run -p llmquota-parity -- record`)
   in the same commit.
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

A pushed `v*` tag also starts `.github/workflows/rust-release.yml`, which
builds the unsigned zips for Windows, macOS and Linux and attaches them to the
GitHub release.

### CI build failure report (`buildfailure.md`)

Every workflow has a `report` job (`if: always()`) that runs
`scripts/report-build-failure.sh`: when the build/test matrix fails, it commits
and pushes `buildfailure.md` (failing jobs, failed steps, run link) to the
branch (tag builds push to the repo's default branch). When all jobs in the
workflow succeed, it deletes `buildfailure.md` if present. Cancelled runs (e.g.
superseded pushes in `rust-parity`) leave the file untouched, report pushes use
`[skip ci]` and only touch `buildfailure.md` (outside every workflow's `paths`
filter), and concurrent pushes are serialized per ref with a rebase retry loop.

## Running at login

`llmquotad` is a per-user process, not a system service. **Launch at Login**
in the tray (or `llmquota autostart on`) writes the OS's own entry, which
starts it at every login:

- **Windows:** the **`LLM Quota Dashboard`** scheduled task (logon trigger,
  current user, restarted up to 3 times if it crashes).
- **macOS:** the `com.llmquota.daemon` LaunchAgent in `~/Library/LaunchAgents`.
  launchd's environment is all it gets, so keys belong in `<data>/.env`.
- **Linux:** `~/.config/autostart/llmquota.desktop` (XDG autostart, run by the
  desktop session). On a machine without a desktop, run it from a systemd user
  unit instead:

  ```ini
  [Unit]
  Description=LLMQuota daemon
  After=network-online.target

  [Service]
  ExecStart=/path/to/llmquotad --no-tray
  Restart=on-failure
  RestartSec=10

  [Install]
  WantedBy=default.target
  ```

Only one daemon runs per data folder (`<data>/llmquotad.lock`); a second start
exits, and `llmquotad --launch` (what the native clients run)
starts it through the OS entry when one exists. `llmquota stop` and the
tray's **Quit** exit cleanly, so the restart policy leaves the daemon stopped.

When a restart is needed:

| Change | Restart? |
|---|---|
| A new build of `llmquotad` (Rust code, or a rebuilt `dist-ui/` it embeds) | **Yes** |
| `config/cards/**`, `<data>/cards/**` (card JSON) | No (re-scanned on mtime change) |
| `<data>/settings.json`, LAN switch | No |
| `<data>/.env` | **Yes** (read once at start) |

Restart and verify (Git Bash on Windows works the same):

```bash
llmquota stop
llmquotad --launch                          # through the logon task / LaunchAgent when present
sleep 30                                    # allow the first scrape tick
curl -s http://127.0.0.1:8787/api/health    # ok:true + fresh state_generated_at
tail -20 "$(ls "$(llmquotad --print-data-dir)"/llmquotad-*.log | tail -1)"   # newest log, if anything is off
```

If a start "seems to succeed" but nothing serves, another program holds
:8787: `netstat -ano | findstr ":8787"` (Windows) or `lsof -i :8787`. Never
run `llmquota scrape` on a live install without `--out=PATH` (it would
overwrite the daemon's `state.json`).

## Troubleshooting: blank UI / "does not provide an export named …"

Vite dev server (`npm run ui`) only — `llmquotad` serves the built UI, so
Vite's module cache is not in play there. The React app can fail to mount if
Vite's dev module cache serves a stale or 0-byte transform (a source write
landing mid-transform that the native file watcher missed). Symptom: an empty
`#root`, and a browser console error such as `does not provide an export named
'ProviderCard'`; reloading reuses the same cached `?t=` URL so it never
recovers.

`vite.config.ts` sets `server.watch.usePolling: true` so every settled write
invalidates its module regardless of fs-event delivery. If the page is still
blank, restart Vite (`Ctrl+C`, then `npm run ui` again) — that rebuilds
Vite's module graph.

Do not remove the polling setting; file events are unreliable on this checkout
(tool writes, non-system drive).
