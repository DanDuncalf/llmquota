# Rust port M0a: HTTP parity harness Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A black-box harness that starts the TypeScript server on a fixture data directory, sends a table-generated request corpus, and records or checks golden responses, so every later Rust milestone is "done when its slice of the goldens is green".

**Architecture:** A Rust workspace under `rust/` with one crate for now, `llmquota-parity` (binary `parity`). It copies the TS runtime (`src/`, `config/`, `dist-ui/`, a `node_modules` symlink) into a per-run sandbox root because the TS server hard-codes `<root>/data/`, copies a fixture into `<root>/data/`, starts `node --import <fake-clock> --import tsx src/server/index.ts`, and talks raw HTTP/1.1 over `TcpStream` so it can send requests a normal client refuses (no Host, malformed JSON, odd methods). Responses are normalized (sandbox path → `<ROOT>`) and written as JSON goldens.

**Tech Stack:** Rust 1.100 (std net only), `serde`/`serde_json` (`preserve_order`), `sha2`; Node 22 + tsx 4.23 for the oracle.

**Spec:** [`../specs/2026-12-26-rust-server-port-design.md`](../specs/2026-12-26-rust-server-port-design.md), section "Parity test strategy" layers 1–4 and milestone M0.

## Scope split (ruling)

The spec's M0 covers four separable deliverables. This plan is **M0a** (HTTP layer: seams, sandbox, fixtures, corpus, goldens). **M0b** (upstream replay server, `curl`/`gh` shims, one-shot scraper parity) and **M0c** (shared vector dumper) get their own plans before M3, the first milestone that needs them. M1 needs only M0a.

## Global Constraints

- The only TypeScript source change allowed is the seeded RNG in `src/scraper/mock-generator.ts` behind `PARITY_SEED`; with `PARITY_SEED` unset behavior is byte-identical to today.
- `npm run typecheck` and `npm test` stay green.
- The harness never touches the repo's own `data/`, `.env`, or port 8787; it uses free ports and `QUOTA_ENV_FILE` pointing at an empty file.
- Goldens are recorded with `TZ=America/Los_Angeles` and `TZ=UTC`, `LANG=en_US.UTF-8`, the fake clock at `PARITY_NOW = 2026-12-20T18:00:00.000Z`, `NODE_ENV` unset (plus the malformed-JSON requests again with `NODE_ENV=production`).
- Compared per response: status, `Content-Type`, body (exact after normalization), whitelist headers `Cache-Control`, `Retry-After`, `Allow`, `Location`, `ETag`, `Content-Range`, `Last-Modified`, `Content-Security-Policy`, `X-Content-Type-Options`; after mutating requests, the data directory file-by-file.
- Normalizations: the sandbox root path (raw and JSON-escaped) → `<ROOT>`; in HTML error bodies, stack-frame lines `    at …` have their path prefix up to `node_modules/` masked.
- `rust/parity/NODE_VERSION` pins the Node version goldens were recorded with; `record` refuses to run on another major.

## Review Focus

1. Ruling: `Last-Modified` is added to the whitelist (spec omits it) because `dist-ui/` mtimes are pinned to `PARITY_NOW` in the sandbox, which also makes express.static's mtime-based ETag deterministic.
2. A second server start on a fixture that lacks `api-token` mints a random token: every fixture ships a fixed `api-token`.
3. Card registry responses embed absolute paths (`source_path`, `dirs`, `writable_dir`): the `<ROOT>` normalization must cover them, including JSON-escaped backslashes on Windows.
4. Rate-limit sequences depend on in-memory state: a scenario is one server instance; requests in a `fresh_each` scenario restore the data dir between requests but never restart the server.
5. Response framing: Express answers HEAD with headers only and some errors with `Connection: close`; the client always sends `Connection: close` and reads to EOF, decoding chunked bodies.

---

### Task 1: Workspace and raw HTTP client

**Files:**
- Create: `rust/Cargo.toml` (workspace, members `["parity"]`, release profile from the spec), `rust/.gitignore` (`target/`)
- Create: `rust/parity/Cargo.toml`, `rust/parity/src/main.rs`, `rust/parity/src/http.rs`

**Interfaces:**
- Produces: `http::Request { method: String, path: String, headers: Vec<(String,String)>, body: Vec<u8> }`, `http::Response { status: u16, headers: Vec<(String,String)>, body: Vec<u8> }`, `http::send(port: u16, req: &Request) -> io::Result<Response>` (sends exactly the given headers plus `Connection: close` and `Content-Length` when a body is present; no implicit Host), `http::parse_response(raw: &[u8]) -> io::Result<Response>` (handles chunked).

- [ ] Write unit tests in `http.rs`: `parses_content_length_response`, `parses_chunked_response`, `head_response_has_empty_body`, `header_lookup_is_case_insensitive`.
- [ ] Run `cargo test -p llmquota-parity` → FAIL, implement, → PASS.
- [ ] Commit `feat(parity): add rust workspace and raw HTTP client`.

### Task 2: Determinism seams and TS sandbox

**Files:**
- Create: `rust/parity/seams/fake-clock.mjs` — when `PARITY_CLOCK_FILE` is set, replaces `globalThis.Date` with a subclass whose no-arg constructor and `Date.now()` read the integer ms in that file (re-read on every call so the harness can advance it); no-op otherwise.
- Modify: `src/scraper/mock-generator.ts` — `const random = process.env.PARITY_SEED ? mulberry32(Number(process.env.PARITY_SEED)) : Math.random;` and every `Math.random()` → `random()`.
- Create: `rust/parity/src/sandbox.rs`, `rust/parity/src/server.rs`

**Interfaces:**
- Produces: `sandbox::Sandbox::new(repo: &Path, fixture: &Path) -> io::Result<Sandbox>` (temp root with copied `src/`, `config/`, `dist-ui/` (mtimes pinned to `PARITY_NOW`), `package.json`, `tsconfig.json`, `node_modules` symlink, `data/` copied from fixture, empty `.env`), `Sandbox::root()`, `Sandbox::data()`, `Sandbox::restore_data()`, `Sandbox::snapshot_data() -> BTreeMap<String, Vec<u8>>`.
- Produces: `server::Target` enum (`Ts { repo }`, later `Rust { bin }`), `server::Running::start(target, sandbox, env: &Env) -> io::Result<Running>` (free port, waits for `/api/health` 200 up to 20 s), `Running::port()`, `Running::set_clock(ms: i64)`, `Drop` kills the child.

- [ ] Write `node --test rust/parity/seams/fake-clock.test.mjs`: `Date.now()` and `new Date()` follow the file; `new Date(0)` is untouched.
- [ ] Write Rust test `ts_server_boots_in_sandbox` (ignored unless `PARITY_NODE=1`): health is 200 and `state_present` is false on the `empty` fixture.
- [ ] Implement; run both tests; `npm run typecheck`; `npm test`.
- [ ] Commit `feat(parity): fake clock preload, seeded mock RNG and TS sandbox launcher`.

### Task 3: Fixtures

**Files:**
- Create: `rust/parity/tools/build-fixtures.ts` (run with `npx tsx`), `rust/parity/fixtures/{empty,invalid-state,mock,full,cards,settings}/`

Each fixture holds `api-token` (`parity-token-0123456789abcdef`). `mock` = seeded mock tick (`PARITY_SEED=42`, fake clock). `full` = the mock snapshot with `source: "real"` plus rows built with `infoBucket`, `unavailableBucket` and a `reset_unknown` plan row, so every row kind exists. `invalid-state` has a schema-failing `state.json`; `invalid-extra` is `full` with unknown keys at every level (separate fixture). `cards` = `full` + `data/cards/` with an override of a shipped card, a hidden card, a user-only card and two broken files. `settings` = `full` + `settings.json` with per-card overrides and alert thresholds + `alerts.json`.

- [ ] Script is deterministic: run it twice, `git diff --exit-code rust/parity/fixtures`.
- [ ] Commit `test(parity): add fixture data directories`.

### Task 4: Corpus, runner, record/check/diff

**Files:**
- Create: `rust/parity/src/corpus.rs`, `rust/parity/src/record.rs`, `rust/parity/src/normalize.rs`

**Interfaces:**
- Produces: `corpus::Scenario { name: String, fixture: String, fresh_each: bool, env: Vec<(String,String)>, steps: Vec<Step> }`, `Step::Request(http::Request)` and `Step::AdvanceClock(i64)`; `corpus::all() -> Vec<Scenario>` (table-generated, ≈400 requests, covering spec layer 4).
- Produces: `record::Record { id, status, content_type, headers: BTreeMap, body: Body, data_diff: Option<BTreeMap<String, FileChange>> }` with `Body::Text(String) | Body::Hash { sha256, len }` (hash for non-UTF-8 or > 256 KiB).
- CLI: `parity record --tz <tz>` writes `rust/parity/golden/<tz>/<scenario>.json`; `parity check --target ts|rust:<bin> --tz <tz>` compares and prints a unified diff per mismatching record, exit 1; `parity diff --a ts --b ts|rust:<bin> --repeat N` runs both live.

- [ ] Unit tests for `normalize` (root path raw and escaped, stack frames) and for golden round-trip.
- [ ] Commit `feat(parity): request corpus and record/check/diff runner`.

### Task 5: Goldens and stability

- [ ] `rust/parity/NODE_VERSION` = `22`.
- [ ] `parity record --tz America/Los_Angeles` and `--tz UTC`; commit goldens.
- [ ] `parity check --target ts` for both TZs passes; `parity diff --a ts --b ts --repeat 20` passes.
- [ ] `rust/parity/README.md`: how to run, what each mode does, how to re-record on an intended TS change.
- [ ] Commit `test(parity): record TypeScript goldens for the HTTP corpus`.
