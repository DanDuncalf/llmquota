# llmquota parity harness

Black-box checks that the Rust server answers every request exactly like the
TypeScript server. Spec: `docs/superpowers/specs/2026-12-26-rust-server-port-design.md`
("Parity test strategy"). Plan: `docs/superpowers/plans/2026-12-26-rust-port-m0a-http-parity-harness.md`.

## Run it

From `rust/` (the TypeScript side needs `npm ci` at the repo root and Node 22):

```bash
cargo run -p llmquota-parity -- check                       # TS server vs the committed goldens
cargo run -p llmquota-parity -- check --target rust:target/debug/llmquotad
cargo run -p llmquota-parity -- diff --b rust:target/debug/llmquotad   # live, side by side
cargo run -p llmquota-parity -- diff --repeat 20             # TS vs TS stability
cargo run -p llmquota-parity -- record                       # re-record goldens (Node 22 only)
cargo run -p llmquota-parity -- count
```

Options: `--tz <zone>` (repeatable; default `America/Los_Angeles` and `UTC`),
`--only <scenario>`. Set `PARITY_VERBOSE=1` to see server output.

## How it works

- `src/sandbox.rs` copies `src/`, `config/` and `dist-ui/` into a temp root
  (the TS server resolves `data/` from its own source path), links
  `node_modules`, copies a fixture into `data/`, and pins `dist-ui/` mtimes to
  `PARITY_NOW` (2026-12-20T18:00:00Z) so static `ETag` and `Last-Modified`
  are stable.
- `src/server.rs` starts the server with an empty environment (plus `PATH`,
  an empty `HOME`, `TZ`, `LANG=en_US.UTF-8`, `API_PORT`), the fake clock
  preload `seams/fake-clock.mjs` and `PARITY_CLOCK_FILE`. A Rust target gets
  the same environment plus `LLMQUOTA_DATA` and `LLMQUOTA_ROOT`.
- `src/corpus.rs` is the request table (about 430 requests in 18 scenarios).
  `fresh_each` scenarios restore the fixture before each request without
  restarting the server, so in-memory state (the refresh rate limiter) carries
  over only where a scenario wants it.
- `src/record.rs` keeps status, `Content-Type`, the whitelisted headers and
  the body, plus a file-by-file data-dir diff after every mutating request.
- `src/normalize.rs` holds the only normalizations: the sandbox root path
  becomes `<ROOT>`, and Node stack-frame paths up to `node_modules` become
  `<NM>`. An `ETag` that equals Express's weak ETag of the body is recorded
  as `<express-etag-of-body>`, because bodies that embed the sandbox path
  change on every run.

## Goldens

`golden/<zone>/<scenario>.json` holds one record per request; bodies over
2 KB live in `golden/blobs/<sha256>.txt`, and large static files are stored as
a hash only. `NODE_VERSION` pins the Node major the goldens came from, because
V8's `JSON.parse` messages appear in Express's 400 page.

Fixtures come from `tools/build-fixtures.ts` (`npx tsx rust/parity/tools/build-fixtures.ts`),
which is deterministic. After an intended TypeScript change, rebuild fixtures
if needed, run `record`, and commit fixtures and goldens with the change.
A UI rebuild (`npm run ui:build`) changes `dist-ui/`, so it needs
`record --only http-surface`; that scenario requests the built bundles under
the stable ids `<built css>` and `<built js>`.
