# AGENTS.md — LLMQuota

Agent hub and documentation router. **This is the only file auto-loaded for
every agent.** Do not read all the docs: read this file, then load **only** the
docs for your role from the graph below. Facts live in exactly one owner doc and
are linked elsewhere — never copied.

Product overview and user-facing install: [`README.md`](README.md).

## System snapshot

- Local-only LLM quota dashboard. Scraper daemon (`tsx src/scraper/index.ts`,
  `SCRAPE_INTERVAL` default 60s) writes `data/state.json` → Express API on
  `127.0.0.1:8787` serves the HTTP API, committed prebuilt web UI (`dist-ui/`)
  and agent CLI (`llmquota`, `src/agent/cli.ts`). Two UIs coexist by design
  with purposefully redundant presentation code: the React web UI (`src/ui/`)
  and the native Rust/egui desktop client (`rust/egui/`, mirror rules in
  `rust/egui/README.md`) both consume the same HTTP API; the native client
  is a member of the Rust workspace and auto-launches `llmquotad`.
- Runtime installs use `npm install --omit=dev`: `tsx` is a production
  dependency and runs TypeScript directly; Vite/Tailwind/TypeScript are dev-only.
  `package.json` `version` is the single version source (`src/version.ts` derives).
- Cards are JSON specs (`config/cards/` shipped defaults, `data/cards/` user
  overrides), loaded dynamically by the registry — `Provider` is deliberately
  `string`, not a union.

## Universal invariants (apply to every role)

1. **Never fabricate quota numbers.** Missing credential, no active plan or a
   failed request emits `unavailableBucket({ reason })`; provider failures render
   UNAVAILABLE and never throw out of the daemon tick. Never invent a reset time:
   unknown resets use `capacity.reset_unknown: true`, never bare `reset_in_seconds: 0`
   (semantics: `docs/dashboard.md#window-semantics-and-shared-routing-rules`).
2. **`data/state.json` is the only state contract and belongs to the daemon.**
   Server validates it with Zod on read. Agent and out-of-band scrapes **must**
   write elsewhere via `--out=PATH` / `SCRAPE_OUT` (agent refresh uses
   `data/agent-state.json` — including `--mock` drift state). Never overwrite the
   daemon's snapshot from an agent process.
3. **Keep secrets and state out of git, logs and error reasons.** Never commit
   `.env` or `data/` state (`data/state.json` holds account emails/usage). Never
   push local-only branch `local/runbook` or `DEPLOY.local.md`. Never interpolate
   keys, cookies, JWTs, `err.message`, upstream bodies or redirect URLs into
   `unavailable_reason`/`notes`/logs — key-based scrapers map errors via
   `describeHttpFailure(name, err)`. Run the secret scan in
   `docs/setup.md#secrets` before committing. Persist user/runtime state in plain
   files under `data/` (or `CARD_DIRS`), never the Windows registry or OS stores.
4. **Card registry rules.** `config/cards/<id>.json` shipped files are read-only
   for runtime edits — API/UI writes always land in the last `CARD_DIRS` entry
   (`data/cards/`), creating an override; `DELETE` refuses shipped cards (hide with
   `shown: false`). Never commit local card tweaks into `config/cards/`. Card `id`s
   are append-only join keys with `state.json` `provider` and saved drag order.
   `shown: false` means hidden template (excluded from dashboard grid, scrapers,
   mock, summary numbers, text renderer and `cards_without_data`, still in
   `GET /api/cards`/Cards view). `url` is the provider console link; `website` is
   the company site for footer logo/name (fallback `url`); never derive one from
   the other. Store palette *names* only (classes in `src/ui/lib/meta.ts`).
   Billing dates come from a real `renewal` or declared `billing` — never derived
   from window periods. Full spec: `docs/cards.md`.
5. **One shared rule set across layers.** Status vocabulary/priorities
   (`src/lib/status.ts`), window helpers (`src/lib/windows.ts`), availability and
   next-pick gating (`src/lib/availability.ts`), rankings
   (`src/lib/utilization.ts`) and `pickTopRecommendation` are imported by UI,
   server and agent layer — never re-implemented. Risk thresholds live only in
   `src/scraper/calculator.ts`; scrapers return `RawBucket[]` and let `enrichBucket`
   + `gateBlockedPlanWindows` enrich/gate them. `src/types/quota.ts` has **no**
   runtime imports (never import `src/cards/` from it — it pulls in zod).
6. **UI build is committed.** Any `src/ui/**` change must run `npm run ui:build`
   and commit the rebuilt `dist-ui/` in the same commit. Keep
   `server.watch.usePolling: true` in `vite.config.ts` (native fs events miss
   tool writes; removing it caused blank UIs with stale `?t=` exports).
7. **Release executables go in `bin/`.** `npm run native:build` builds the Rust
   workspace release and the C++ client (`cpp/`, CMake) and stages `llmquotad`,
   `llmquota`, `llmquota-app`, `llmquota-egui` and `llmquota-imgui` (`.exe` on
   Windows) together into `<repo>/bin/` via `scripts/build-native.mjs` (Cargo
   intermediates stay in `rust/target/`, CMake's in `cpp/build/release/`). `bin/` binaries are gitignored — never commit them.
   `dist-ui/` is a web bundle and remains committed.
8. **Alerts are derived, not stored in state.** Active set comes from
   `computeActiveAlerts()` (`src/lib/alerts.ts`) used by dashboard, daemon and
   agent layer. Only notification firing is stateful (`planAlertNotifications`,
   `data/alerts.json`, silent first-arm, edge-only, never throws out of tick).
   Contract: `docs/api.md#alerts`.
9. **Verification and releases.** `npm run typecheck` must pass for non-trivial
   changes; run per-area gates in `docs/operations.md#verification`. Every push
   to a shared branch carries an annotated tag `v<version>` matching
   `package.json` (bump via `npm version <patch|minor|major> --no-git-tag-version`
   + README Version history row, bump/tag before each push to `master`, never
   reuse/move a pushed tag or force-push `master`). Full runbook:
   `docs/operations.md#releasing-and-pushing`. Commit only with user approval or
   when the task calls for it.
10. **Local deployed service (this machine).** Runs as hidden Windows logon task
    **`LLM Quota Dashboard`** on `127.0.0.1:8787` (`scripts/start-service.vbs` →
    `run-service.cmd` → `node scripts/service.mjs`; serves `dist-ui/`, no Vite).
    Stop with `scripts\stop-service.cmd` (never `Stop-ScheduledTask` alone — it
    orphans child processes). Restart/restart-needed table and smoke checks:
    `docs/operations.md#windows-logon-task-this-machine`.

## Role-based reading graph

```
                            AGENTS.md (you are here)
        ┌──────────────────┬───────────────────┬──────────────────┐
        ▼                  ▼                   ▼                  ▼
 docs/setup.md      docs/cards.md      docs/dashboard.md    docs/agent.md
 (credentials,      (card schema,      (UI, risk, shared    (CLI contract,
  provider quirks)   registry, billing) rules, sort math)    src/agent rules)
        ▲                  │                   ▲                  │
        │                  │                   │                  │
        ├──────────► docs/architecture.md ◄─────┴──────────────────┘
        │           (layout, extending, scraper conventions)
        │                  ▲
 docs/usage.md ────────────┘        docs/api.md (HTTP, security, alerts)
 (token logs, tracker, pulse data,  docs/operations.md (scripts, verify, release, service)
  catalogs)                         rust/egui/README.md (Rust client, bin/ build, scope)
```

Cross-links run **from** each topic's owner doc to related owners (edges in the
tables below); always prefer the owner doc over a second copy.

Find your primary role and read only the listed docs/sections before editing:

| Your role | Read first (canonical) | Follow-up edge — only if your change touches it |
|---|---|---|
| **Provider scraper** (`src/scraper/providers/`) | `docs/architecture.md#scraper-conventions` + **only your provider's `###` section** in `docs/setup.md` (run `grep -n "^### " docs/setup.md`, jump to your section — do not read the whole 80 KB file) | `docs/cards.md#dynamic-behavior` if declared/optional windows change; `docs/dashboard.md#window-semantics-and-shared-routing-rules` if emitting `infoBucket` or `reset_unknown`; `docs/setup.md#multiple-accounts-on-one-provider` for `keyedAccounts` |
| **Card spec / registry / renewal** (`config/cards/`, `src/cards/`) | `docs/cards.md` + `docs/architecture.md#extending` | `docs/setup.md#cards-without-a-quota-api` (the 20 intentionally scraperless cards and pinned test) or one provider's `setup.md` section; `docs/api.md#card-api` for card write endpoints |
| **Web UI** (`src/ui/`) | `docs/dashboard.md` | `docs/cards.md` for spec fields; `docs/api.md` for endpoints/`PUT /api/settings`; `docs/usage.md` for pulse/catalog display rules |
| **Agent CLI** (`src/agent/`, `src/lib/` rankings) | `docs/agent.md` (contract, freshness, `src/agent/` invariants) + `docs/dashboard.md#window-semantics-and-shared-routing-rules` | `skills/llmquota/SKILL.md` only when changing CLI flags or JSON fields (keep it in sync) |
| **HTTP API / server / alerts** (`src/server/`) | `docs/api.md` (security model, endpoints, `#alerts`) | `docs/dashboard.md#1-status-panels-that-name-providers` (summary rules) and `#window-semantics-and-shared-routing-rules` |
| **Token usage / logs / pulse / catalogs** (`src/scraper/usage/`, pulse settings) | `docs/usage.md` + `docs/architecture.md#extending` (`SOURCES` single-list rule) | `docs/dashboard.md` refresh-rate/pulse UI sections if changing schedules/settings; Antigravity catalog specifics in `docs/setup.md` (linked from `usage.md`) |
| **Native Rust client** (`rust/egui/`) | `rust/egui/README.md` (build → `bin/`, run, scope, mirror rules) | `docs/dashboard.md#window-semantics-and-shared-routing-rules` and shared `src/lib/` modules when mirroring status/pool/order logic |
| **Native C++ client** (`cpp/`) | `cpp/README.md` (build, run, layout) | `rust/egui/README.md` (scope limits and mirror rules it shares with egui) |
| **Ops / release / tooling** (`scripts/`, `package.json`, CI) | `docs/operations.md` | `docs/setup.md#secrets` and `#operational-tuning` (scoped sections only); `rust/egui/README.md` for native build |
| **Pure quota math / availability** (`src/lib/`, `calculator.ts`) | `docs/dashboard.md` (Waste Risk + shared window rules) | `docs/agent.md` and `docs/api.md` (consumers of shared helpers — never let `src/lib/` import `src/scraper/`) |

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
| CLI flags/output contract, JSON fields, resolution order/freshness, `src/agent/` coding rules, `agent.md` env vars | `docs/agent.md` (user-facing skill mirror: `skills/llmquota/SKILL.md`) |
| HTTP endpoints, auth/CORS/host guards, rate limits, derived alert firing contract, per-card refresh merge | `docs/api.md` |
| Project layout, data flow, how to extend (cards, scrapers, `SOURCES`, windows, billing), cross-provider scraper conventions | `docs/architecture.md` |
| Token log source formats/locations, incremental `UsageTracker` rules, attribution, pulse grid/storage internals, model catalog sources | `docs/usage.md` |
| npm scripts, verification matrix, release/tag/push runbook, service definitions, Windows logon task restart/ops, Vite polling troubleshooting | `docs/operations.md` |
| Native Rust client features, loopback security, `bin/` build/run, scope limits and Rust-side mirror conventions | `rust/egui/README.md` |
