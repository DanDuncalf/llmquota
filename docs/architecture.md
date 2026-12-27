# Architecture

How data moves through the dashboard, which module owns what, and how to extend
it. For the product overview and documentation index, see
[`../README.md`](../README.md).

## Data flow

```
config/cards/*.json ─┐
data/cards/*.json  ──┴─► registry ──► scraper (60s) ──► data/state.json
                                          │
                                          └─► Express API :8787 (state + cards)
                                                   │
                                                   ├─► React UI (built dist-ui/)
                                                   └─► src/agent (llmquota CLI)
```

`data/state.json` is the only contract between the scraper, server and UI.
Persist the full normalized shape; the server validates it with Zod on every
read. `src/types/quota.ts` (buckets, `provider_models`, `TokenTally`,
`modelKey()`) is shared by every layer and must stay free of runtime imports.

## Project layout

```
llmquota/
├── data/state.json             ← written by scraper, read by API
├── data/agent-state.json       ← one-shot scrape written by the agent layer
├── config/cards/*.json         ← card specifications (shipped)
├── data/cards/*.json           ← card specifications (yours, gitignored)
├── dist-ui/                    ← prebuilt React UI (committed; served by Express)
├── bin/                        ← release executables staged by `npm run native:build` (gitignored)
├── rust/egui/                ← Rust/egui desktop client (see rust/egui/README.md)
├── llmquota.cmd                ← PATH wrapper for the agent CLI
├── scripts/build-native.mjs    ← cross-platform native release build → bin/
├── test/agent-smoke.mjs        ← CLI query smoke test (live data)
├── test/unit.test.ts           ← pure-logic unit tests (node --test)
└── src/
    ├── env.ts                  ← tiny dependency-free .env loader (OS env wins)
    ├── atomic-write.ts         ← atomic JSON state writes + cross-process merge lock
    ├── version.ts              ← product branding; version derives from package.json
    ├── lib/                    ← pure cross-layer helpers (no I/O)
    │   ├── alerts.ts           ← derived active alert set + notification edge detection
    │   ├── availability.ts     ← plan headroom, backup route, account gate
    │   ├── credits.ts          ← banked reset credits (dedupe + order)
    │   ├── format.ts           ← numbers: tokens, %, USD/credits, catalog labels
    │   ├── metered.ts          ← headline metered number (balance > credits > spend)
    │   ├── numbers.ts          ← tolerant finite-number coercion
    │   ├── pulse.ts            ← pulse grid constants + refresh/view validation
    │   ├── recommend.ts        ← shared "next pick" + availability predicates
    │   ├── status.ts           ← PRIORITY + bucket status vocabulary/routing order
    │   ├── summary.ts          ← shared summary row predicates
    │   ├── time.ts             ← human duration formatting + reset seconds
    │   ├── utilization.ts      ← plan sort rankings (available, underutilized, expiring)
    │   └── windows.ts          ← window classification (kind + order) + row predicates
    ├── types/quota.ts          ← buckets, provider_models, TokenTally, modelKey()
    ├── types/state-schema.ts   ← zod schema for data/state.json (server validation)
    ├── cards/
    │   ├── vocab.ts            ← palette names, window kinds/tiers/displays (no zod)
    │   ├── spec.ts             ← zod schema + types (one card = one spec)
    │   ├── renewal.ts          ← billing-date resolution (provider-reported vs declared)
    │   └── registry.ts         ← dynamic loader, mtime cache, overlay dirs, atomic CRUD
    ├── agent/
    │   ├── cli.ts              ← `llmquota` CLI (text default, --json)
    │   ├── normalize.ts        ← compact shape + query matching + recommendation
    │   ├── providers.ts        ← provider metadata derived from the cards
    │   ├── source.ts           ← API → state.json → one-shot scrape
    │   └── config.ts           ← paths, API base, refresh policy
    ├── scraper/
    │   ├── index.ts            ← orchestrator (real default, --mock for fake)
    │   ├── alerts.ts           ← daemon-side alert edge detection + service-log notifications
    │   ├── collect.ts          ← scraper registry + per-card collection (daemon + API refresh)
    │   ├── cards.ts            ← declared windows ↔ measured buckets (synthesize UNAVAILABLE)
    │   ├── calculator.ts       ← pure waste-risk + routing-priority rules
    │   ├── mock-generator.ts   ← drifting mock state with the same shape as real
    │   ├── providers/          ← one scraper per provider (base.ts has keyedAccounts/httpJsonMeta;
    │   │                         credentials.ts has OAuth refresh; failure-reason.ts secret-safe reasons;
    │   │                         ttl-cache.ts memoization) — registered in SCRAPERS in collect.ts
    │   └── usage/
    │       ├── local-usage.ts  ← incremental CLI-log tracker → usage tables + pulse events
    │       ├── pulse.ts        ← pure 15s/1h/8h/24h bucket-grid builder (header sparkline)
    │       ├── catalogs.ts     ← provider model lists (+ DeepInfra monthly)
    │       ├── deepseek-platform.ts ← day-granular platform usage
    │       └── build.ts        ← merges catalogs + rollups per provider
    ├── scripts/
    │   ├── gemini-login.ts     ← link a Google account (Antigravity OAuth)
    │   ├── cards-check.ts      ← validate cards + cross-check state.json
    │   └── reset-state.ts
    ├── server/
    │   ├── index.ts            ← Express + Zod validation + card CRUD
    │   ├── auth.ts             ← write token, host/origin guards, refresh rate limit
    │   ├── summary.ts          ← shared summary derivation (JSON + text views)
    │   └── text-render.ts      ← grouped report for curl / text clients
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
        └── lib/{api,meta,specs,cardOrder,session,notify}.ts
```

Card files: `config/cards/<id>.json` (shipped, git) and
`data/cards/<id>.json` (user, gitignored; `CARD_DIRS` can override the list).
The loader is last-wins, and all API writes go to the last directory, so shipped
files are never modified by local edits. See [`cards.md`](cards.md) for the card
spec.

## Extending

- **Add a card (no code)** — drop `data/cards/<id>.json` (gitignored) for a
  personal card, or `config/cards/<id>.json` only when shipping a default; the
  Cards view / `PUT /api/cards/<id>` writes to the writable dir automatically.
  Pick a palette, declare the windows, done. The card renders as UNAVAILABLE
  until a scraper reports it. See [`cards.md`](cards.md).
- **Give a card real numbers** — add a scraper in `src/scraper/providers/`
  returning `RawBucket[]`, then register it under the card id in `SCRAPERS` in
  `src/scraper/collect.ts`. Emit `unavailableBucket({...})` on failure instead of
  fabricating numbers. Card identity, palette, labels and order stay in JSON.
- **Add a log source for token usage** — add one entry to `SOURCES` in
  `src/scraper/usage/local-usage.ts` (label, `roots`, a `matchName` filter + a
  `parse` function, optional `pruneDirs`/`listFiles`/`providerOverride`/`fallbackModel`); that
  single list feeds both the 1h/5h/24h tables and the header sparkline. Then set
  `usage.logs` on the card to that source name — the log→card mapping is
  derived from the registry (`build.ts`), not hardcoded. The tracker reads only
  appended bytes after its start-up baseline walk; never add a full-file rescan
  to the tick path.
- **Add a window to an existing card** — add it to `windows[]` with a `display`
  primitive; the scraper must emit that `model_id` or the row shows as
  UNAVAILABLE.
- **Report a billing date** — when the provider's API returns a real renewal
  date, attach `renewal: { at, cycle, auto_renew, source: 'provider_api' }` to
  one bucket. Otherwise set the card's `billing` block (JSON or Cards view) —
  never derive a cadence. See
  [`cards.md#renewal--billing-dates`](cards.md#renewal--billing-dates).
- **Tune thresholds** — `classifyRisk()` in `src/scraper/calculator.ts`.

## Scraper conventions

Each provider's endpoint, credential and parsing contract lives in its own
section of [`docs/setup.md`](setup.md) — read only that provider's section, and
keep the dense module-header comments in `src/scraper/providers/<name>.ts`
(updated whenever you change the contract). Cross-provider rules:

- **Pure data producers.** Scrapers return `RawBucket[]` via `planWindowBucket`,
  `infoBucket` or `unavailableBucket`; `enrichBucket()` (`calculator.ts`) fills
  `waste_risk`/`routing_priority`/`waste_score`, and `gateBlockedPlanWindows()`
  (`src/lib/availability.ts`) stamps account-gated plan windows to priority 999.
  Risk thresholds live only in `calculator.ts`; priority constants and status
  vocabulary live in `src/lib/status.ts`. `src/types/quota.ts` must stay free of
  runtime imports (it must never import `src/cards/`, which pulls in zod).
- **Never fabricate or throw out of the tick.** Missing credentials, no active
  plan, unknown fields or upstream errors return `unavailableBucket({ reason })`
  — never estimated numbers or a guessed denominator. `info_only` and
  `reset_unknown` semantics are defined once in
  [`dashboard.md#window-semantics-and-shared-routing-rules`](dashboard.md#window-semantics-and-shared-routing-rules).
- **Secret-safe error reasons.** Key-based scrapers map thrown errors through
  `describeHttpFailure(name, err)` (`providers/failure-reason.ts`: provider name
  + HTTP status only — never `err.message` or upstream body, both can echo the
  key). Never interpolate cookies, JWTs, tokens, redirect `location` URLs or
  response bodies into `unavailable_reason`/`notes` or log them. Send cookies or
  bearer tokens only to the provider's own host; honor `redirect: 'manual'` and
  `HTTP_TIMEOUT_MS` where the provider doc requires it. Never read browser cookie
  stores, IDE SQLite DBs or unverified local credential files unless that
  provider's `setup.md` section explicitly specifies the file.
- **Injected deps and memoization.** New key-based scrapers accept optional
  `deps?: { fetchJson?: typeof httpJsonMeta; env?: NodeJS.ProcessEnv; nowMs?: () => number }`
  (use raw `deps.fetch ?? globalThis.fetch` + `res.text()` only when the body is
  not plain JSON, e.g. HTML-challenge detection or Prometheus metrics, per the
  provider's `setup.md` section). Slow or rate-limited endpoints cache via
  `providers/ttl-cache.ts` (or in-memory caching like Cursor/Ollama, honoring
  `Retry-After`). Read keys with `keyedAccounts()` for multi-account providers
  (see `setup.md#multiple-accounts-on-one-provider`) — single-account-only
  providers never loop numbered keys or switch orgs/accounts on fallback.
- **Placeholders vs declared windows.** Follow
  [`cards.md#dynamic-behavior`](cards.md#dynamic-behavior): missing non-optional
  declared windows are synthesized as UNAVAILABLE by `reconcileCardWindows()`.
  A card that fails entirely can return ONE undeclared `unavailableBucket`
  placeholder (an id not in `windows[]`) so `reconcileCardWindows` passes that
  single explanation row through without synthesizing declared duplicates; a
  malformed *specific* window instead emits `unavailableBucket` on its declared
  `model_id` while healthy sibling windows still render. A set-but-failing
  credential never falls back to a different account's cookie/credential.

See [`operations.md#verification`](operations.md#verification) for the checks to
run after card or scraper changes.
