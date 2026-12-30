# AGENTS.md — LLMQuota

Agent hub and documentation router. **This is the only file auto-loaded for
every agent.** Do not read all the docs: read this file, then load **only** the
docs for your role from the graph below. Facts live in exactly one owner doc and
are linked elsewhere — never copied.

Product overview and user-facing install: [`README.md`](README.md).

## System snapshot

- Local-only LLM quota dashboard, all in Rust (`rust/`, one Cargo workspace).
  One per-user process, `llmquotad` (`rust/daemon`), runs the scraper loop
  (`rust/scrapers`, `SCRAPE_INTERVAL` default 60s) that writes
  `<data>/state.json`, the HTTP API and embedded web UI on `127.0.0.1:8787`
  (`rust/server`) and the tray (`rust/platform`). The `llmquota` CLI
  (`rust/cli`) is the agent query plus `scrape`, `cards check`, `reset-state`,
  `gemini-login`, `autostart`, `stop` and `migrate`. Shared quota
  rules, state, cards and settings live in `rust/core`.
- Four UIs coexist by design with purposefully redundant presentation code,
  all on the same HTTP API: the React web UI (`src/ui/`, TypeScript, built by
  Vite into the committed `dist-ui/`, viewed in a browser), the egui client
  (`rust/egui/`, mirror rules in `rust/egui/README.md`), the C++ Dear ImGui
  client (`cpp/`), and the Blood native client (`blood/`, `blood/README.md`).
  The five shipped executables are `llmquotad`, `llmquota`, `llmquota-egui`,
  `llmquota-imgui`, and `llmquota-blood` (no webview `-app` binary). The native
  clients start `llmquotad --launch` when the API is down; egui and C++ can also
  show other machines' llmquotad, added from a link with a key (remote access:
  `docs/rust.md#lan-mode-and-remote-access`).
- Node is only for the web UI: `src/ui/` plus the shared TypeScript it
  imports (`src/lib/`, `src/cards/`, `src/types/quota.ts`, `src/version.ts`).
  `package.json` `version` is the single version source (`rust/core/build.rs`
  and `src/version.ts` read it).
- The TypeScript server, scrapers and agent CLI were removed after the Rust
  port; "Port of src/…" comments in Rust name the file each module came from
  (see git history before the removal). `rust/parity` goldens, recorded from
  that TypeScript code, pin every endpoint, scrape and CLI answer.
- Cards are JSON specs (`config/cards/` shipped defaults, `<data>/cards/` user
  overrides), loaded dynamically by the registry — a provider id is a plain
  string, not an enum.

## Universal invariants (apply to every role)

1. **Never fabricate quota numbers.** Missing credential, no active plan or a
   failed request emits an unavailable bucket with a reason
   (`rust/scrapers/src/base.rs`); provider failures render UNAVAILABLE and never
   panic out of the daemon tick. Never invent a reset time:
   unknown resets use `capacity.reset_unknown: true`, never bare `reset_in_seconds: 0`
   (semantics: `docs/dashboard.md#window-semantics-and-shared-routing-rules`).
2. **`<data>/state.json` is the only state contract and belongs to the daemon.**
   The server validates it on read (`rust/core/src/state.rs`, Zod-compatible
   messages). Agent and out-of-band scrapes **must** write elsewhere via
   `llmquota scrape --once --out=PATH` / `SCRAPE_OUT` (agent refresh uses
   `<data>/agent-state.json` — including `--mock` drift state). Never overwrite
   the daemon's snapshot from an agent process; the daemon itself writes it under
   the state lock.
3. **Keep secrets and state out of git, logs and error reasons.** Never commit
   `.env` or data-folder state (`state.json` holds account emails/usage). Never
   push local-only branch `local/runbook` or `DEPLOY.local.md`. Never interpolate
   keys, cookies, JWTs, `err.message`, upstream bodies or redirect URLs into
   `unavailable_reason`/`notes`/logs — key-based scrapers map errors to
   status-only reasons with `describe_http_failure` (`rust/scrapers/src/providers/util.rs`). Run the secret scan in
   `docs/setup.md#secrets` before committing. Persist user/runtime state in plain
   files under the data folder (or `CARD_DIRS`), never the Windows registry or OS
   stores (the logon task and LaunchAgent are the OS's own autostart entries).
   **Provider keys stay on the server**: no client (web page, egui, C++) ever
   holds or receives one; a client's prefs hold only an llmquota server's
   address and its access key. Never put an access key in a URL path or query
   (only after `#` in a link, and in the `X-LLMQuota-Key` header), and never
   serve `/api/session`, keys or key resets to another device.
4. **Card registry rules.** `config/cards/<id>.json` shipped files are read-only
   for runtime edits — API/UI writes always land in the last `CARD_DIRS` entry
   (`<data>/cards/`), creating an override; `DELETE` refuses shipped cards (hide with
   `shown: false`). Never commit local card tweaks into `config/cards/`. Card `id`s
   are append-only join keys with `state.json` `provider` and saved drag order.
   `shown: false` means hidden template (excluded from dashboard grid, scrapers,
   mock, summary numbers, text renderer and `cards_without_data`, still in
   `GET /api/cards`/Cards view). `url` is the provider console link; `website` is
   the company site for footer logo/name (fallback `url`); never derive one from
   the other. Store palette *names* only (classes in `src/ui/lib/meta.ts`).
   Billing dates come from a real `renewal` or declared `billing` — never derived
   from window periods. Full spec: `docs/cards.md`.
5. **One shared rule set per language.** In Rust, status, windows,
   availability, next-pick gating and alerts live in `rust/core/src/rules.rs`
   (the CLI's sort rankings in `rust/core/src/agent.rs`) and are used by the
   server, scrapers and CLI — never re-implemented. Risk thresholds live only in
   `rust/scrapers/src/calculator.rs`; scrapers return raw buckets and let the
   calculator enrich and gate them. The web UI's TypeScript copies
   (`src/lib/status.ts`, `windows.ts`, `availability.ts`, `utilization.ts`,
   `alerts.ts`) must give the same answers: change both sides together and
   check with `npm test` and the parity suite. `src/types/quota.ts` has **no**
   runtime imports (never import `src/cards/` from it — it pulls in zod).
6. **UI build is committed.** Any `src/ui/**` change must run `npm run ui:build`
   and commit the rebuilt `dist-ui/` in the same commit. Keep
   `server.watch.usePolling: true` in `vite.config.ts` (native fs events miss
   tool writes; removing it caused blank UIs with stale `?t=` exports).
   `llmquotad` embeds `dist-ui/`, so a UI rebuild also needs
   `cargo run -p llmquota-parity -- record --only http-surface` and the new
   goldens in the same commit (`rust/parity/README.md`).
7. **Release executables go in `bin/`.** `npm run native:build` builds the Rust
   workspace release, the C++ client (`cpp/`, CMake), and the Blood client
   (`blood/`, `blood build` when installed) and stages `llmquotad`,
   `llmquota`, `llmquota-egui`, `llmquota-imgui`, and `llmquota-blood` (`.exe` on
   Windows) together into `<repo>/bin/` via `scripts/build-native.mjs` (Cargo
   intermediates stay in `rust/target/`, CMake's in `cpp/build/release/`). `bin/` binaries are gitignored — never commit them.
   `dist-ui/` is a web bundle and remains committed.
8. **Alerts are derived, not stored in state.** The active set is computed
   from the snapshot (`rust/core/src/rules.rs`; the web UI's `src/lib/alerts.ts`).
   Only notification firing is stateful (`rust/scrapers/src/alerts.rs`,
   `<data>/alerts.json`, silent first-arm, edge-only, never panics out of tick).
   Contract: `docs/api.md#alerts`.
9. **Verification and releases.** `cargo test --workspace` and the parity
   checks (`rust/parity/README.md`) must pass for Rust changes, and
   `npm run typecheck && npm test` for web UI changes; run per-area gates in
   `docs/operations.md#verification`. Every push
   to a shared branch carries an annotated tag `v<version>` matching
   `package.json` (bump via `npm version <patch|minor|major> --no-git-tag-version`
   + README Version history row, bump/tag before each push to `master`, never
   reuse/move a pushed tag or force-push `master`). Full runbook:
   `docs/operations.md#releasing-and-pushing`. On non-main branches (anything
   other than `main`/`master`), once verification passes and there are no open
   questions, automatically commit and push without asking; always ask before
   committing or pushing to `main`/`master`.
10. **Local deployed service (this machine).** `llmquotad` runs at logon from
    the **`LLM Quota Dashboard`** scheduled task on `127.0.0.1:8787` (written by
    the tray's **Launch at Login** or `llmquota autostart on`). Stop it with
    `llmquota stop` or the tray's **Quit** (both exit cleanly, so the task's
    restart policy leaves it stopped). Restart table and smoke checks:
    `docs/operations.md#running-at-login`.

## Role-based reading graph

```
                            AGENTS.md (you are here)
        ┌──────────────────┬───────────────────┬──────────────────┐
        ▼                  ▼                   ▼                  ▼
 docs/setup.md      docs/cards.md      docs/dashboard.md    docs/agent.md
 (credentials,      (card schema,      (UI, risk, shared    (CLI contract,
  provider quirks)   registry, billing) rules, sort math)    query rules)
        ▲                  │                   ▲                  │
        │                  │                   │                  │
        ├──────────► docs/architecture.md ◄─────┴──────────────────┘
        │           (layout, extending, scraper conventions)
        │                  ▲
 docs/usage.md ────────────┘        docs/api.md (HTTP, security, alerts)
 (token logs, tracker, pulse data,  docs/operations.md (commands, verify, release, login)
  catalogs)                         docs/rust.md (install, tray, data folder, build)
                                    rust/egui/README.md · cpp/README.md (native clients)
                                    rust/parity/README.md (goldens)
```

Cross-links run **from** each topic's owner doc to related owners (edges in the
tables below); always prefer the owner doc over a second copy.

Find your primary role and read only the listed docs/sections before editing:

| Your role | Read first (canonical) | Follow-up edge — only if your change touches it |
|---|---|---|
| **Provider scraper** (`rust/scrapers/src/providers/`) | `docs/architecture.md#scraper-conventions` + **only your provider's `###` section** in `docs/setup.md` (run `grep -n "^### " docs/setup.md`, jump to your section — do not read the whole 80 KB file) | `docs/cards.md#dynamic-behavior` if declared/optional windows change; `docs/dashboard.md#window-semantics-and-shared-routing-rules` if emitting `infoBucket` or `reset_unknown`; `docs/setup.md#multiple-accounts-on-one-provider` for `keyedAccounts` |
| **Card spec / registry / renewal** (`config/cards/`, `rust/core/src/cards.rs`, `src/cards/`) | `docs/cards.md` + `docs/architecture.md#extending` | `docs/setup.md#cards-without-a-quota-api` (the 6 intentionally scraperless cards) or one provider's `setup.md` section; `docs/api.md#card-api` for card write endpoints |
| **Web UI** (`src/ui/`) | `docs/dashboard.md` | `docs/cards.md` for spec fields; `docs/api.md` for endpoints/`PUT /api/settings`; `docs/usage.md` for pulse/catalog display rules |
| **Agent CLI** (`rust/cli/src/query.rs`, `rust/core/src/agent.rs`) | `docs/agent.md` (contract, freshness, CLI invariants) + `docs/dashboard.md#window-semantics-and-shared-routing-rules` | `skills/llmquota/SKILL.md` only when changing CLI flags or JSON fields (keep it in sync) |
| **HTTP API / server / alerts** (`rust/server/`) | `docs/api.md` (security model, endpoints, `#alerts`) | `docs/dashboard.md#1-status-panels-that-name-providers` (summary rules) and `#window-semantics-and-shared-routing-rules` |
| **Token usage / logs / pulse / catalogs** (`rust/scrapers/src/usage/`, pulse settings) | `docs/usage.md` + `docs/architecture.md#extending` (`SOURCES` single-list rule) | `docs/dashboard.md` refresh-rate/pulse UI sections if changing schedules/settings; Antigravity catalog specifics in `docs/setup.md` (linked from `usage.md`) |
| **Native Rust client** (`rust/egui/`) | `rust/egui/README.md` (build → `bin/`, run, scope, mirror rules) | `docs/dashboard.md#window-semantics-and-shared-routing-rules` and `rust/core/src/rules.rs` when mirroring status/pool/order logic |
| **Native C++ client** (`cpp/`) | `cpp/README.md` (build, run, layout) | `rust/egui/README.md` (scope limits and mirror rules it shares with egui) |
| **Native Blood client** (`blood/`) | `blood/README.md` (setup, check/lint/test/build, scope) | `docs/dashboard.md#window-semantics-and-shared-routing-rules` and `rust/core/src/rules.rs` when mirroring status/pool/order logic |
| **Daemon / tray / autostart / install** (`rust/daemon`, `rust/platform`) | `docs/rust.md` | `docs/operations.md#running-at-login` |
| **Ops / release / tooling** (`scripts/`, `package.json`, CI, `rust/parity`) | `docs/operations.md` | `rust/parity/README.md` for goldens; `docs/setup.md#secrets` and `#operational-tuning` (scoped sections only) |
| **Pure quota math / availability** (`rust/core/src/rules.rs`, `calculator.rs`, the UI's `src/lib/`) | `docs/dashboard.md` (Waste Risk + shared window rules) | `docs/agent.md` and `docs/api.md` (consumers of the shared rules; keep the TypeScript copies in step) |

**Never load for general context** (open only when explicitly given a reason):
`HANDOFF.md` (stale gitignored session notes), `DEPLOY.local.md` (local-only
pointer), `.superpowers/**`, `docs/superpowers/**` (archived task plans/reports),
and `docs/scraper-plan.md` (107 KB historical endpoint research — open only a
specific provider's anchor when researching a *new* endpoint, never the file).
When `docs/setup.md` is needed, read its `#secrets`/`#operational-tuning` or one
provider's `###` section, not the whole file.

## Single-owner topic map (no duplication, no conflicts)

Add or change a fact **in its owner below** and link to its anchor from anywhere
else. When code behavior changes, update the owner doc and remove stale copies —
never patch two summaries separately.

| Topic | Canonical owner file |
|---|---|
| Product pitch, user install, CLI quick-start table, version history | `README.md` (version history table is updated on release only) |
| Provider credentials, env vars, endpoints, units, per-provider quirks and failure reasons, secrets, env tuning | `docs/setup.md` |
| Card JSON fields/defaults, overlay dirs, `shown`, `optional` windows and placeholder reconciliation, renewal vs `billing`, starter counts, UI Cards view | `docs/cards.md` |
| Status panels and `summarizeState`, Waste Risk table, `info_only`/`reset_unknown`/`isSuppressedWindow` and shared ranking/pick rules, sort formulas, pulse/refresh UI behavior | `docs/dashboard.md` |
| CLI flags/output contract, JSON fields, resolution order/freshness, query coding rules, `agent.md` env vars | `docs/agent.md` (user-facing skill mirror: `skills/llmquota/SKILL.md`) |
| HTTP endpoints, auth/CORS/host guards, remote keys and roles and their error codes, rate limits, derived alert firing contract, per-card refresh merge | `docs/api.md` |
| Project layout, data flow, how to extend (cards, scrapers, `SOURCES`, windows, billing), cross-provider scraper conventions | `docs/architecture.md` |
| Token log source formats/locations, incremental `UsageTracker` rules, attribution, pulse grid/storage internals, model catalog sources | `docs/usage.md` |
| Commands, verification matrix, release/tag/push runbook, running at login and restart/ops, Vite polling troubleshooting | `docs/operations.md` |
| Install from a release, tray menu, data folder layout, LAN mode and remote access (keys, links, several servers, HTTPS), building from source, switching over from Node | `docs/rust.md` |
| Parity goldens: what they pin, how to check and re-record | `rust/parity/README.md` |
| Native Rust client features, loopback security, `bin/` build/run, scope limits and Rust-side mirror conventions | `rust/egui/README.md` |
