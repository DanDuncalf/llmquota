# llmquota parity harness

Black-box checks that the Rust binaries answer exactly as the committed
goldens say. The goldens were recorded from the TypeScript implementation
while it existed (spec: `docs/superpowers/specs/2026-12-26-rust-server-port-design.md`,
"Parity test strategy"); that code is gone, so the goldens are now the
contract. CI runs every check on Windows, macOS and Linux.

## Run it

From `rust/`, build the binaries with the `parity` feature (it adds the
fake-clock and replay hooks), then check:

```bash
cargo build -p llmquotad -p llmquota-cli --features llmquotad/parity,llmquota-cli/parity
cargo run -p llmquota-parity -- check            # server: 18 scenarios x 2 time zones
cargo run -p llmquota-parity -- scrape check     # scrapers against replayed upstreams
cargo run -p llmquota-parity -- agent check      # llmquota query, cards check, reset-state
cargo run -p llmquota-parity -- count
```

`--target <path>` picks another binary (the default is `rust/target/debug/llmquotad`
for `check` and `rust/target/debug/llmquota` for `scrape` and `agent`).
Options: `--tz <zone>` (repeatable; default `America/Los_Angeles` and `UTC`),
`--only <scenario>`, `--match <id substring>`. Set `PARITY_VERBOSE=1` to see
the binary's output.

## After an intended change

Re-record from the Rust binary and commit the new goldens with the change:

```bash
cargo run -p llmquota-parity -- record --only http-surface   # after a web UI rebuild (dist-ui/)
cargo run -p llmquota-parity -- record                       # every server scenario
cargo run -p llmquota-parity -- scrape record --only <scenario>
cargo run -p llmquota-parity -- agent record --only <case>
```

Read the golden diff before committing: a change you did not intend is a bug.

## How it works

- `src/sandbox.rs` makes a temp app root with copies of `config/`, `dist-ui/`
  and `package.json`, a fixture as `data/` and an empty home folder, and pins
  `dist-ui/` mtimes to `PARITY_NOW` (2026-12-20T18:00:00Z) so static `ETag`
  and `Last-Modified` are stable.
- `src/server.rs` starts `llmquotad --server-only` with an empty environment
  (plus `PATH`, the empty home, `TZ`, `LANG=en_US.UTF-8`, `API_PORT`,
  `LLMQUOTA_DATA`, `LLMQUOTA_ROOT`) and `PARITY_CLOCK_FILE`, the fake clock.
- `src/corpus.rs` is the request table (about 430 requests in 18 scenarios).
  `fresh_each` scenarios restore the fixture before each request without
  restarting the server, so in-memory state (the refresh rate limiter) carries
  over only where a scenario wants it.
- `src/record.rs` keeps status, `Content-Type`, the whitelisted headers and
  the body, plus a file-by-file data-dir diff after every mutating request.
- `src/normalize.rs` holds the only normalizations: the sandbox root path
  becomes `<ROOT>`, and Node stack-frame paths up to `node_modules` become
  `<NM>` (the Rust server copies Express's error pages, frames included). An
  `ETag` that equals Express's weak ETag of the body is recorded as
  `<express-etag-of-body>`.
- `src/scrape.rs` runs `llmquota scrape --once` per scenario in `scrape/`
  against `src/replay.rs`, a local server that replays `cassette.json`;
  `parity-shim` stands in for `curl` and `gh`.
- `src/agent.rs` runs `llmquota` against the fixture snapshots with the API down.

## Goldens and fixtures

`golden/<zone>/<scenario>.json` holds one record per request; bodies over
2 KB live in `golden/blobs/<sha256>.txt`, and large static files are stored as
a hash only. `fixtures/` (data folders), `scrape/` (cassettes, homes, goldens),
`agent/` and `vectors/` are plain files: edit them by hand and re-record.
