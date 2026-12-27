# Architecture

How data moves through the dashboard, which module owns what, and how to extend
it. For the product overview and documentation index, see
[`../README.md`](../README.md).

## Data flow

```
config/cards/*.json ─┐
<data>/cards/*.json ─┴─► registry ──► scraper loop (60s) ──► <data>/state.json
                         (core)        (scrapers)                  │
                                                                   ▼
                     llmquotad HTTP server 127.0.0.1:8787 (server) ── state + cards + settings
                          │
                          ├─► React UI (embedded dist-ui/) ── browser, llmquota-app
                          ├─► llmquota-egui, llmquota-imgui
                          └─► llmquota CLI (agent query)
```

`llmquotad` runs the scraper loop and the HTTP server in one process; the tray
runs on its main thread. `<data>/state.json` is the only contract between the
scrapers, the server and the clients. Persist the full normalized shape; the
server validates it on every read (`rust/core/src/state.rs`, with Zod's
messages). The web UI's `src/types/quota.ts` describes the same shape and must
stay free of runtime imports.

## Project layout

```
llmquota/
├── config/cards/*.json         ← card specifications (shipped)
├── dist-ui/                    ← prebuilt React UI (committed; embedded in llmquotad)
├── bin/                        ← release executables staged by `npm run native:build` (gitignored)
├── rust/                       ← the Cargo workspace
│   ├── core/                   ← shared by everything: no I/O beyond files
│   │   ├── paths.rs            ← data folder, checkout and portable layouts
│   │   ├── env.rs              ← .env loader (OS env wins)
│   │   ├── state.rs, zod.rs    ← state.json validation with Zod-identical messages
│   │   ├── cards.rs            ← card spec, registry (mtime cache, overlay dirs, atomic CRUD)
│   │   ├── settings.rs         ← settings.json: pulse refresh, graph view, alerts
│   │   ├── rules.rs            ← status, windows, availability, next pick, alerts
│   │   ├── agent.rs, text.rs   ← CLI payloads, sort rankings and the grouped text report
│   │   └── clock.rs, json.rs, jsparse.rs, encoding.rs ← Node-compatible helpers
│   ├── scrapers/               ← the scrape tick
│   │   ├── tick.rs, daemon.rs  ← one tick; the loop every SCRAPE_INTERVAL
│   │   ├── providers/          ← one scraper per card id; mod.rs maps id → scraper
│   │   ├── base.rs             ← bucket builders, keyed_accounts, parsing helpers
│   │   ├── calculator.rs       ← waste-risk + routing-priority rules
│   │   ├── cards.rs            ← declared windows ↔ measured buckets, finalize
│   │   ├── credentials.rs      ← credential files and the OAuth refresh loop
│   │   ├── http.rs, ctx.rs     ← Node-fetch-compatible client; everything a scraper reads
│   │   ├── alerts.rs           ← edge-fired alert notifications (alerts.json)
│   │   ├── mock.rs             ← drifting mock state (--mock)
│   │   └── usage/              ← tracker.rs (CLI logs), pulse.rs, catalogs.rs, build.rs, deepseek_platform.rs
│   ├── server/                 ← HTTP API: routes, statics, writes, refresh, LAN mode, logos
│   ├── daemon/                 ← llmquotad: lock, logging, threads, shutdown, embedded assets
│   ├── cli/                    ← llmquota: query, scrape, cards check, reset-state, gemini-login,
│   │                             autostart, stop, migrate, shadow
│   ├── platform/               ← tray, Launch at Login, stop signal, launching, URLs
│   ├── viewer/                 ← llmquota-app (wry webview)
│   ├── egui/                   ← llmquota-egui (see rust/egui/README.md)
│   └── parity/                 ← goldens and the harness that checks every binary
├── cpp/                        ← llmquota-imgui, the C++ Dear ImGui client (CMake)
├── scripts/build-native.mjs    ← builds every executable and stages bin/
├── test/unit.test.ts           ← web UI shared-logic unit tests (node --test)
└── src/                        ← the web UI (TypeScript, built by Vite)
    ├── version.ts              ← product branding; version derives from package.json
    ├── lib/                    ← pure helpers (no I/O); TypeScript copies of rules.rs
    │   ├── alerts.ts           ← derived active alert set + notification edge detection
    │   ├── availability.ts     ← plan headroom, backup route, account gate
    │   ├── credits.ts          ← banked reset credits (dedupe + order)
    │   ├── format.ts           ← numbers: tokens, %, USD/credits, catalog labels
    │   ├── freshness.ts        ← how old a snapshot or row is
    │   ├── metered.ts          ← headline metered number (balance > credits > spend)
    │   ├── numbers.ts          ← tolerant finite-number coercion
    │   ├── pulse.ts            ← pulse grid constants + refresh/view validation
    │   ├── recommend.ts        ← shared "next pick" + availability predicates
    │   ├── status.ts           ← PRIORITY + bucket status vocabulary/routing order
    │   ├── time.ts             ← human duration formatting + reset seconds
    │   ├── utilization.ts      ← plan sort rankings (available, underutilized, expiring)
    │   └── windows.ts          ← window classification (kind + order) + row predicates
    ├── types/quota.ts          ← buckets, provider_models, TokenTally, modelKey()
    ├── cards/
    │   ├── vocab.ts            ← palette names, window kinds/tiers/displays (no zod)
    │   ├── spec.ts             ← zod schema + types (one card = one spec)
    │   └── renewal.ts          ← billing-date resolution (provider-reported vs declared)
    └── ui/
        ├── components/ProviderCard.tsx  ← spec-driven windows + usage table
        ├── components/ProviderChip.tsx  ← shared palette badge (link/span)
        ├── components/CardList.tsx      ← card registry (add/edit/delete)
        ├── components/CardEditor.tsx    ← card spec form
        ├── components/Dashboard.tsx     ← toolbar, settings, list/cards/registry views
        ├── components/CompactList.tsx   ← the compact list (rows + hover card)
        ├── components/PulseSparkline.tsx← header sparkline + hover graph
        ├── components/HamburgerMenu.tsx ← shared portal menu (card + header ☰)
        ├── components/{CapacityBar,CountdownTimer}.tsx
        └── lib/{api,meta,specs,cardOrder,session,notify,logo}.ts
```

Card files: `config/cards/<id>.json` (shipped, git) and
`<data>/cards/<id>.json` (yours; `CARD_DIRS` can override the list). The
loader is last-wins, and all API writes go to the last directory, so shipped
files are never modified by local edits. See [`cards.md`](cards.md) for the
card spec, and [`rust.md`](rust.md#where-files-live) for where `<data>` is.

## Extending

- **Add a card (no code)** — drop `<data>/cards/<id>.json` for a personal
  card, or `config/cards/<id>.json` only when shipping a default; the Cards
  view / `PUT /api/cards/<id>` writes to the writable dir automatically. Pick a
  palette, declare the windows, done. The card renders as UNAVAILABLE until a
  scraper reports it. See [`cards.md`](cards.md).
- **Give a card real numbers** — add a scraper in
  `rust/scrapers/src/providers/` returning raw buckets, then add its card id to
  the `match` in `providers/mod.rs`. Emit `unavailable_bucket` on failure
  instead of fabricating numbers. Card identity, palette, labels and order stay
  in JSON.
- **Add a log source for token usage** — add a variant to `Src` in
  `rust/scrapers/src/usage/tracker.rs` (name, provider hint, roots, file-name
  filter, parser, fallback model); that one list feeds both the 1h/5h/24h
  tables and the header sparkline. Then set `usage.logs` on the card to that
  source name — the log→card mapping is derived from the registry
  (`usage/build.rs`), not hardcoded. The tracker reads only appended bytes
  after its start-up baseline walk; never add a full-file rescan to the tick
  path.
- **Add a window to an existing card** — add it to `windows[]` with a `display`
  primitive; the scraper must emit that `model_id` or the row shows as
  UNAVAILABLE.
- **Report a billing date** — when the provider's API returns a real renewal
  date, attach `renewal: { at, cycle, auto_renew, source: 'provider_api' }` to
  one bucket. Otherwise set the card's `billing` block (JSON or Cards view) —
  never derive a cadence. See
  [`cards.md#renewal--billing-dates`](cards.md#renewal--billing-dates).
- **Tune thresholds** — `classify_risk` in `rust/scrapers/src/calculator.rs`.

## Scraper conventions

Each provider's endpoint, credential and parsing contract lives in its own
section of [`docs/setup.md`](setup.md) — read only that provider's section, and
keep the dense module-header comments in `rust/scrapers/src/providers/<name>.rs`
(updated whenever you change the contract). Cross-provider rules:

- **Pure data producers.** Scrapers return raw buckets via `plan_window_bucket`,
  `metered_bucket`, `info_bucket` or `unavailable_bucket` (`base.rs`);
  `calculator::enrich` fills `waste_risk`/`routing_priority`/`waste_score`, and
  `cards::gate_blocked_plan_windows` stamps account-gated plan windows to
  priority 999 (both run in `cards::finalize`). Risk thresholds and priority
  constants live only in `calculator.rs`.
- **Never fabricate or throw out of the tick.** Missing credentials, no active
  plan, unknown fields or upstream errors return `unavailable_bucket(...)` with
  a reason — never estimated numbers or a guessed denominator, and never a
  panic. `info_only` and
  `reset_unknown` semantics are defined once in
  [`dashboard.md#window-semantics-and-shared-routing-rules`](dashboard.md#window-semantics-and-shared-routing-rules).
- **Secret-safe error reasons.** Key-based scrapers map errors through
  `describe_http_failure(name, &err)` (`providers/util.rs`: provider name
  + HTTP status only — never the error text or upstream body, both can echo the
  key). Never interpolate cookies, JWTs, tokens, redirect `location` URLs or
  response bodies into `unavailable_reason`/`notes` or log them. Send cookies or
  bearer tokens only to the provider's own host; use the manual-redirect request
  option and `HTTP_TIMEOUT_MS` where the provider doc requires it (`http.rs`). Never read browser cookie
  stores, IDE SQLite DBs or unverified local credential files unless that
  provider's `setup.md` section explicitly specifies the file.
- **Everything from `Ctx` and memoization.** A scraper reads the
  environment, the clock, the home folder and the network only through its
  `Ctx` (`ctx.rs`), so tests can fake each one. Slow or rate-limited endpoints
  cache through `providers::util::TtlCache` (or in-memory caching like
  Cursor/Ollama, honoring `Retry-After`). Read keys with `base::keyed_accounts`
  for multi-account providers (see `setup.md#multiple-accounts-on-one-provider`)
  — single-account-only providers never loop numbered keys or switch
  orgs/accounts on fallback.
- **Placeholders vs declared windows.** Follow
  [`cards.md#dynamic-behavior`](cards.md#dynamic-behavior): missing non-optional
  declared windows are synthesized as UNAVAILABLE by `cards::reconcile`.
  A card that fails entirely can return ONE undeclared unavailable placeholder
  (an id not in `windows[]`) so `reconcile` passes that single explanation row
  through without synthesizing declared duplicates; a malformed *specific*
  window instead emits an unavailable bucket on its declared `model_id` while
  healthy sibling windows still render. A set-but-failing
  credential never falls back to a different account's cookie/credential.

See [`operations.md#verification`](operations.md#verification) for the checks to
run after card or scraper changes. A change to what a scraper sends or writes
shows up in `cargo run -p llmquota-parity -- scrape check`; add a scenario
under `rust/parity/scrape/` when a provider gains a new path.
