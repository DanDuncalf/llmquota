# Token usage and model catalogs

Provider quota APIs almost never expose per-model token counts, so usage is read
from the **local CLI logs** these agents already write. For the product overview
and documentation index, see [`../README.md`](../README.md).

| Source | Location | Fields |
|---|---|---|
| Claude Code | `~/.claude/projects/**/*.jsonl` | `message.usage.{input_tokens,output_tokens,cache_read_input_tokens,cache_creation_input_tokens}`, deduped by `message.id` (each content-block line repeats the full message usage) |
| Codex CLI | `~/.codex/sessions/**/*.jsonl` | `token_count` → `info.last_token_usage` (per-turn delta) |
| Kimi Code | `~/.kimi/sessions/**/wire.jsonl` | `StatusUpdate` → `payload.token_usage.{input_other,output,input_cache_read,input_cache_creation}` (model resolved from `~/.kimi/logs/kimi.log`) |
| Kimi Code (legacy) | `~/.kimi-code/sessions/**/wire.jsonl` | `usage.record` → `model`, `{inputOther, output, inputCacheRead, inputCacheCreation}` |
| Qwen CLI | `~/.qwen/projects/**/chats/*.jsonl` | `usageMetadata.{promptTokenCount,candidatesTokenCount,thoughtsTokenCount,cachedContentTokenCount}` |
| Antigravity | `~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl` | `PLANNER_RESPONSE` → `input_tokens`, `cache_read_tokens`, `output_tokens` (card `gemini`) |
| DeepSeek platform | `DEEPSEEK_PLATFORM_TOKEN` (not a log) | daily per-model `PROMPT_CACHE_HIT_TOKEN` / `PROMPT_CACHE_MISS_TOKEN` / `RESPONSE_TOKEN` |

## Notes and caveats

- **One incremental reader feeds both the tables and the graph.** A single
  shared tracker (`rust/scrapers/src/usage/tracker.rs`) does a baseline walk of
  files touched in the last ~26h at process start (files >16 MB are tailed),
  then every poll reads **only the bytes appended since each file's stored
  offset** and discovers new files in recently-modified directories — a quiet
  tick reads no file bytes at all. A truncated/rewritten file is re-read once
  and its old events dropped. A torn trailing line is picked up on the next
  poll. The one full read is the start-up baseline (daemon start or `--once`).
- **The four token kinds are disjoint**: fresh input, output, cache read, cache
  write. Codex/`promptTokenCount` report input including cached tokens, so the
  cached part is subtracted; the pulse's `uncached` stack is fresh input +
  cache writes.
- **Cache reads dominate.** Agentic coding re-sends a large context every turn,
  so "22 M tokens in an hour" typically means ~22 M of *cache reads* plus a few
  hundred k of real input/output. The hover tooltip breaks it down.
- **DeepSeek is day-granular.** Token counts come from platform.deepseek.com's
  daily buckets (authenticated with the browser session token, not the `sk-`
  API key), so its 24h column means *today so far*; 1h/5h are unavailable. If
  the token expires, the card keeps showing the balance and the note explains
  why.
- **Granularity.** Local logs give exact 1h/5h/24h. DeepInfra's billing API is
  the only provider that reports tokens itself, but only **monthly** — shown as a
  separate `monthly (YYYY.MM)` line rather than a fake 24h figure.
- **Attribution is by model name.** A `MiniMax-M2.7` call made through the Qwen
  CLI shows under **MiniMax**, not Qwen — because that's the vendor whose model
  was used. The Qwen card still lists it in its catalog.
- If a provider has no traffic in 24h the card says so and shows when its logs
  were last written (e.g. *"no usage in the last 24h · logs last written
  2026-10-05"*).

## Header token pulse (live 15-minute rate)

Each card header's sparkline is built by the scraper daemon's pulse scheduler
from the same shared incremental tracker that feeds the usage tables above
(Claude Code, Codex, Kimi Code, Qwen and the Antigravity CLI/desktop
conversation transcripts), not from provider APIs. It reads only appended bytes
after a one-time baseline walk,
buckets records into 60 × 15s slots, and splits each model's tokens into three
disjoint stacks: `cached` (`cache_read`, drawn on top, bluish green), `output`
(generation + reasoning where reported, orange), and `uncached` (fresh input +
cache writes, sky blue) — the Okabe–Ito colorblind-safe palette. Bar elevation
is linear total tokens/s (the hover graph has a tokens/s y-axis scaled to the
window peak); the segment split inside each bar uses square-root weights so the
small output/uncached bands stay visible. Events are attributed by
model name, so a Kimi Code window running `deepseek-v4-flash` appears on the
DeepSeek card. Kimi's current `StatusUpdate` files have no model field, so both
the tables and the graph match the model from the `Using LLM model` startup line
in `~/.kimi/logs/kimi.log` (subagent sessions inherit the parent session's
model); the legacy `~/.kimi-code` files carry their own `model`. A Kimi model
configured with provider `deepinfra` (e.g. `zai-org/GLM-5.2`) therefore paints
the DeepInfra graph and shows in the DeepInfra table. Antigravity
transcripts (`PLANNER_RESPONSE` records) paint the Antigravity card for every
model id the harness serves — Gemini, Claude and GPT models all draw on the
linked Antigravity account's pools. Because several Google accounts can share
one Antigravity profile, pulse entries carry `account`: each conversation UUID
is matched to the authenticated email in `antigravity-cli/log/cli-*.log`
(`applyAuthResult` vs `Created/Streaming conversation`), and each account's
card draws only its own series (no graph when that account has no tokens).
Every shown card gets an idle pulse entry
when the daemon starts (so its refresh schedule and smart-quiet work even
before the source reports tokens), but the sparkline is only drawn when the
selected range contains tokens — a card with no data shows no graph, so the
provider name keeps the header width. GUI/browser chat that does not write one
of these transcripts is not covered.

Each card publishes its pulse on its own refresh cadence from
`data/settings.json` (global default **20s**, per-card overrides in the card's
☰ menu, valid range 10s–5m; settings and validation live in
`rust/core/src/settings.rs`; the web UI's copy in `src/lib/pulse.ts`). The daemon's pulse
scheduler checks every second which cards are due and publishes only those;
`PULSE_RANGES` in `src/lib/pulse.ts` defines the 15 min / 1 h / 8 h / 24 h grids.
A full quota tick must preserve the published `usage_pulse` map rather than
recomputing all cards, and each `UsagePulseProvider` carries its own `end_ms`
so cards can sit at different grid positions. **Smart quiet** (on by default)
slows a card with no token movement for 5 minutes to 5-minute checks until
movement returns or a manual card Refresh resets it. The
UI polls each card separately at the same effective cadence. The 15 min graph
stays 60 × 15s bars regardless of cadence — a slower card simply updates less
often.

## Model catalogs

Each card can show the provider's full model list behind a "Show all N models"
toggle, with used models highlighted. The toggle is hidden when the catalog adds
nothing (`noTraffic.length === 0` in `ProviderCard.tsx`) — i.e. every catalog model already has a row in the usage table (always
the case for `observed`, which is built from those rows). The card's
`usage.catalog` selects the source:

| Value | Meaning |
|---|---|
| `api:<provider>` | fetch the live catalog from the provider API (cached by `CATALOG_TTL_MS`, default 15 min) |
| `local:<provider>` | read models from local CLI config, e.g. Qwen's `~/.qwen/settings.json` |
| `observed` | list only models seen in local logs |

Claude's catalog is fetched from the Anthropic Models API
(`GET api.anthropic.com/v1/models` with `anthropic-beta: oauth-2025-04-20`)
using the Claude Code OAuth token, so most plans list their models without an
Anthropic API key. Any failure (no login, revoked token, endpoint error) falls
back to `observed` — never remove that fallback. Antigravity's per-account
catalog comes from `fetchAvailableModels` filtered by `disabled`, with account
stamping and curated pool order specified in
[`setup.md#antigravity-gemini--one-card-per-google-account`](setup.md#antigravity-gemini--one-card-per-google-account).

`usage.monthly` adds the DeepInfra monthly spend line; `usage.platform` adds the
DeepSeek platform usage source. Log sources are mapped to cards through the
registry (`rust/scrapers/src/usage/build.rs`), not hardcoded. To add one, see
[`architecture.md#extending`](architecture.md#extending).
