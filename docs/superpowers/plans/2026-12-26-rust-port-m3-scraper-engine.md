# M3: scraper engine in Rust (plan)

Goal: `llmquota scrape --once --out=PATH` in Rust writes the same state file,
alerts.json and upstream requests as `node src/scraper/index.ts --once`, proven
by `parity scrape check --target rust:<bin>`. M4 then ports the providers in
batches on top of this engine.

Inputs: spec section M3, the M0b scrape harness (rust/parity/src/scrape.rs),
TS sources src/scraper/{index,collect,cards,alerts}.ts, providers/base.ts,
usage/{catalogs,build,deepseek-platform}.ts, lib/availability.ts.

## Design

- `llmquota-scrapers::Ctx` carries everything a scraper reads: env map (process
  env plus .env, real variables win), home dir, repo root, data dir, clock
  (core::clock, parity seam), and one HTTP client. Scrapers never read the
  process environment directly, so tests build a Ctx by hand.
- Buckets stay `serde_json::Value` with insertion order, as in core.
- `http.rs` mirrors Node fetch: default headers `accept: */*`,
  `accept-language: *`, `sec-fetch-mode: cors`, `user-agent: node`,
  `accept-encoding: gzip, deflate`; caller headers replace defaults
  case-insensitively. Errors: `HTTP <status> from <url>` (original URL),
  network failure `fetch failed`, abort `This operation was aborted`.
  `http_json` retries 5xx and network errors with 400 ms x attempt
  (SCRAPE_HTTP_RETRIES, default 3); `http_json_meta` is single-shot with manual
  redirects. HTTPS_PROXY is honored (spec decision). Under the `parity`
  feature, PARITY_UPSTREAM rewrites the wire URL to
  `<upstream>/<scheme>/<host><path><query>`, as seams/fetch-replay.mjs does.
- Provider registry: `card id -> async fn(&Ctx) -> Result<Vec<Value>, String>`.
  The six default cards (anthropic, openai, gemini, moonshot, deepinfra,
  deepseek) get their credential discovery in M3; their network paths land in
  M4 batch 1. Other ids are registered as M4 stubs that fail with
  `scrape failed: not ported yet` so nothing silently differs.
- Local usage (usage/local-usage.ts) is a separate task (M3 task 6) with the
  fake-home scenario from M0b task 3. Until then the tracker returns the empty
  result TS returns for an empty home.

## Tasks

1. Ctx, .env loader (core::env, same rules as src/env.ts), http.rs, base.rs
   helpers (unavailable/metered/plan-window buckets, reset_seconds_from,
   keyed_accounts, account names). Unit tests for header merging, error text,
   retries against a local hyper server.
2. cards.rs (bucket_for_window, synthesize_unavailable, reconcile),
   finalize (enrich, gate_blocked_plan_windows, sort), alerts.rs
   (process_alerts with plan_alert_notifications, alerts.json text identical to
   JSON.stringify(x, null, 2)).
3. catalogs.rs (fetch_catalogs, codex/qwen local catalogs, anthropic via the
   Claude token), deepinfra monthly, deepseek platform, build.rs
   (build_provider_models), tick.rs (collect_real + usage_pulse idle entries,
   atomic state write).
4. `llmquota` CLI crate (rust/cli) with `scrape --once [--out=PATH] [--mock]`;
   the mock path reuses the seeded generator port (PARITY_SEED).
5. Rust target for `parity scrape check --target rust:<bin>`; no-credentials
   scenario passes; CI runs it on three OSes.
6. Local usage tracker port + fake-home scenario (M0b task 3).

Done when: `parity scrape check --target rust:target/debug/llmquota` passes
no-credentials (and fake-home after task 6), cargo test passes, TS untouched.
