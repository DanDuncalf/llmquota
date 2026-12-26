# Rust port M0b: scraper parity harness Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run one scrape tick on both implementations against the same recorded upstream answers, the same fake home directory and the same frozen clock, and compare the `state.json` each writes, every outbound request each sends and every file each leaves behind.

**Architecture:** `parity scrape <record|check> [--only <scenario>]` reuses the M0a sandbox. A replay server in the parity crate answers every outbound HTTP request from a scenario's cassette and logs it. On the TypeScript side a preload (`seams/fetch-replay.mjs`) rewrites each `fetch` to `PARITY_UPSTREAM/<scheme>/<host><path>`; the Rust scrapers do the same under the `parity` feature. Fake `curl` and `gh` are one Rust binary (`parity-shim`, dispatching on its file name) placed first on `PATH`; they answer from the cassette and log argv and stdin. `HOME` and `USERPROFILE` point at the scenario's `home/` tree.

**Spec:** [`../specs/2026-12-26-rust-server-port-design.md`](../specs/2026-12-26-rust-server-port-design.md), "Parity test strategy" layer 5.

## Global Constraints

- No TypeScript source change; the preloads do all interception.
- Every outbound request goes to the replay server, loopback included, so a llama.cpp or Ollama daemon on the developer's machine can never leak into a recording.
- A request with no cassette entry gets `404` with body `parity: no cassette for <METHOD> <url>`: deterministic on both sides, and visible in the request log as a gap to fill.
- Request logs are compared as sorted lists (scrapers run in parallel), with `Authorization`, `Cookie` and `x-api-key` values masked to their length.
- Goldens live in `rust/parity/scrape/<scenario>/golden.json`; cassettes never contain real keys.

## Review Focus

1. Node's transport errors (`fetch failed`, abort on timeout) show up in UNAVAILABLE reasons: a scenario with a cassette entry that drops the connection pins the exact wording the Rust side must reproduce.
2. `httpJson` retries 5xx with 400 ms and 800 ms sleeps: retries appear in the request log and must match in count.
3. The usage tracker reads files by mtime windows: the fake home's file mtimes are pinned relative to `PARITY_NOW`.
4. Claude's OAuth refresh rewrites `~/.claude/.credentials.json`: the file diff covers the fake home as well as `data/`.
5. The one-shot tick also writes `alerts.json` edge state only in daemon mode; `--once` must not, and the diff proves it.

---

### Task 1: Replay server, fetch preload and shim
`rust/parity/src/replay.rs` (`Replay::start(cassette) -> Replay { port, log() }`), `rust/parity/seams/fetch-replay.mjs`, `rust/parity/src/bin/parity-shim.rs`. Tests: unit test the cassette matcher; a node test that `fetch('https://api.example.com/x?y=1')` reaches the replay server with the original URL.

### Task 2: Scenario runner and the first scenario
`parity scrape record|check`: sandbox, fake home, env, `node --import fake-clock --import fetch-replay --import tsx src/scraper/index.ts --once --out=<sandbox>/out.json`, then state + sorted request log + file effects into the golden. First scenario `no-credentials`: empty home, no keys, empty cassette. Stability: TS vs TS twice, identical.

### Task 3: Fake-home scenario
`local-usage`: Claude, Codex, Kimi, Qwen and Antigravity transcripts and credential files under `home/`, mtimes pinned, so the usage tracker, catalogs and pulse run.

### Task 4 (M0c): shared vectors
`rust/parity/tools/dump-vectors.ts` writes `rust/vectors/<module>.jsonl` from the pure functions the unit suite covers (status, windows, availability, calculator, renewal, pulse, format, time); `rust/core` tests load them.
