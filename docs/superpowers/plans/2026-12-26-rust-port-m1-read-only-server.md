# Rust port M1: read-only server Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `llmquotad` answers every `GET`, `HEAD` and `OPTIONS` request in the parity corpus byte-identically to the TypeScript server, on every fixture, in both recorded time zones.

**Architecture:** Three new workspace members: `llmquota-core` (types, JS-compatible JSON writer, Zod-compatible state and card parsing, the `src/lib/*` rules, summary, alerts, settings view, text renderer, card registry), `llmquota-server` (an axum router that reproduces Express 4 and express.static behavior), and `llmquotad` (M1: a headless binary that reads `API_PORT`, `API_HOST`, `LLMQUOTA_DATA`, `LLMQUOTA_ROOT` and serves). With `LLMQUOTA_ROOT` set, shipped cards and `dist-ui/` are read from that root on disk, so `source_path` values and static mtimes match the TypeScript layout; embedding comes in M6.

**Tech Stack:** Rust 1.100, tokio, axum 0.8, serde/serde_json (`preserve_order`), ryu-js, jiff, sha1.

**Spec:** [`../specs/2026-12-26-rust-server-port-design.md`](../specs/2026-12-26-rust-server-port-design.md), milestone M1. Harness: [`2026-12-26-rust-port-m0a-http-parity-harness.md`](2026-12-26-rust-port-m0a-http-parity-harness.md).

## Global Constraints

- Every task ends with `cargo test --workspace` green and `parity check --target rust:target/debug/llmquotad --match <task slice>` green for both zones. `parity` gains `--match <substring>` (compare only records whose id contains it; every request is still sent so state stays the same).
- Port each TS function with its name in snake_case and a doc line naming the TS source (`// Port of src/lib/status.ts bucketStatus`), so later reviews can diff rule by rule.
- Never change TypeScript to make parity easier; differences go to the allow-list only by Dan's decision.
- Output JSON with object keys in the TypeScript construction order and numbers formatted like ECMAScript `Number.prototype.toString`.

## Review Focus

1. `localeCompare` in the card sort (ICU root collation): labels with mixed case and punctuation must sort as Node does. Test against every shipped card label plus the fixtures' labels.
2. Zod strips unknown keys and outputs keys in schema order, not input order: the `extra-keys` fixture pins this.
3. The registry keeps the last good copy of a card whose file later breaks, which is process history: reproduce it, and test a file that breaks after a good load.
4. `Number.toLocaleString()` (format.ts) under `LANG=en_US.UTF-8`: grouping with commas for integers.
5. Express answers a request with no `Host` with Node's bare `400` (no headers beyond `Connection: close`), before any middleware.

---

### Task 1: Workspace members and the Express shell
`llmquotad` boots; Host guard; Express `finalhandler` 404 page; automatic `HEAD` and `OPTIONS` (`Allow` list in route registration order); express.static semantics for `dist-ui/` (weak ETag `W/"<size hex>-<mtime ms hex>"`, `Last-Modified`, `Cache-Control`, `Accept-Ranges`, single `Range` → 206, unsatisfiable → 416 page, `If-None-Match`/`If-Modified-Since` → 304, directory without slash → 301 redirect page, `index: false`); SPA fallback for non-`/api` GETs; bare 400 for a missing Host.
Parity slice: `http-surface` records for static paths, SPA, 404s and the Host guard.

### Task 2: JSON writer and card registry
`json::to_string_js` with ryu-js numbers; card spec parsing with Zod defaults and messages; registry dirs (`CARD_DIRS` resolved against the root), precedence, sort, errors, last-good cache; `/api/session`, `/api/health`, `/api/cards`.
Parity slice: those three routes on every fixture.

### Task 3: State schema and settings view
`StateSchema` as serde structs in schema key order with unknown keys dropped and Zod-equivalent failure (→ `None`); `loadPulseSettingsFile`, `buildPulseSettingsView`; `/api/settings`.

### Task 4: Rules and the quota-state JSON
Port `src/lib/{status,windows,availability,utilization,metered,credits,recommend,summary,alerts,pulse,time,numbers,format,freshness}.ts`, `src/server/summary.ts`, `src/cards/renewal.ts`; `/api/quota-state` JSON with `provider` filtering and the 503.

### Task 5: Text renderer
`src/server/text-render.ts` and `src/version.ts` (version from `package.json` via `build.rs`); `/api/summary`, `format=`, `color=` and `Accept` negotiation.

### Task 6: Whole read surface green, CI
All `reads-*` and `http-surface` records green in both zones; a GitHub Actions job runs `parity check --target rust:…` in golden mode on Windows, macOS and Linux without Node.
