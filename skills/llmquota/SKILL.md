---
name: llmquota
description: Check real LLM subscription quota and routing recommendations from the local LLMQuota dashboard — remaining % per window (5h/weekly/monthly), metered balances, and which provider to use next. Use when the user asks about quota, usage, limits, rate limits, "which model/provider should I use", "what has headroom", before starting long or expensive agent tasks, when a provider call fails with 429/exhaustion, or when mentioning provider accounts (Claude, ChatGPT/Codex, Gemini/Antigravity, Kimi, Z.ai/GLM, OpenRouter, DeepSeek, DeepInfra, MiniMax, GitHub Copilot). Triggers include "quota", "usage", "limits", "rate limit", "recommended next", "what should I use", "do I have capacity".
---

# llmquota — LLM quota awareness for agents

`llmquota` queries the local **LLMQuota** dashboard on this machine. It answers
three questions fast: *what do I have left, where, and what should I use next.*
It reads the live dashboard snapshot; if the dashboard is stopped it falls back
to the state file, and if the data is stale (>5 min) it can scrape fresh first.

## Run it

From the LLMQuota checkout (the directory containing `package.json` and
`src/agent/cli.ts`):

```bash
npm run query -- [query] [flags]
```

If the repo's launcher is on `PATH` (`llmquota.cmd` on Windows, `llmquota`
elsewhere), the shorter form is equivalent:

```bash
llmquota [query] [flags]
```

- **Text by default** — this is what agents should read.
- **Scripts (Python, etc.) MUST pass `--json`** to get the machine-readable payload.
- No query + `--list` shows every active provider card.

### Queries

| Query | Matches | Example |
|---|---|---|
| company / provider | card id, label or alias | `llmquota kimi`, `llmquota claude`, `llmquota openrouter`, `llmquota glm` (Z.ai), `llmquota agy` (Antigravity), `llmquota copilot` |
| model id | the provider serving that model | `llmquota gpt-6.2-sol` |
| account | email or local-part of a linked account | `llmquota dan.duncalf` |

An exact model id wins over a company match (e.g. Kimi's catalog has a model
called `kimi`, so `kimi` resolves as a model — query `moonshot` for the company).

### Flags

| Flag | Effect |
|---|---|
| `--list`, `-l`, `--all` | List every active card |
| `--json` | Machine-readable JSON (**use for scripts**) |
| `--text`, `--plain` | Force text output |
| `--refresh` / `--no-refresh` | Scrape fresh first / use the snapshot as-is |
| `--no-models` | Omit the per-model 24h token table (smaller payload) |
| `--sort default\|available\|underutilized\|expiring` | Card order: default, most free capacity first, least burn vs. elapsed window first, or `expiring` = least window time left with ≥10% free headroom first (use it or lose it) (across accounts) |
| `--help`, `-h` | Usage |

## Output modes

- **Text (default)** is for agents and humans: compact blocks per provider,
  one line per window (`used X%  left Y%  resets in Z`), metered balances, a
  `models (24h tokens)` list and a final `next:` recommendation. Read it
  directly — no parsing needed.
- **`--json`** is for programs — Python scripts, other scripting languages, or
  any tool that needs fields rather than prose. Exit code is 0 on success,
  1 on error, 2 on bad usage.

## JSON shape (top level)

```jsonc
{
  "ok": true,                // false → see "warnings"; never invent numbers then
  "query": "kimi",
  "matched_by": "provider",  // provider | model | account | none
  "data": { "generated_at": "…", "age_seconds": 42, "stale": false,
            "source": "api", "refreshed": false },
  "providers": [ { /* one per account */ } ],
  "recommended_next": { "provider": "anthropic", "window": "5h session",
                        "remaining_pct": 66, "reset_in": "22m", "risk": "CRITICAL" },
  "alerts": [ { "id": "unavailable:openrouter", "kind": "unavailable",
                "provider": "openrouter",
                "message": "openrouter is unavailable — no usable window" } ],
  "warnings": []
}
```

`alerts` holds the currently active threshold/unavailable alerts (the same
derived set the dashboard consumes). Non-empty means something needs attention
before you pour work into it.

Each `providers[]` entry: `provider`, `company`, `display_name`, `account`
(set on multi-account cards like the two Google accounts), `status`,
`five_hour`, `weekly`, `windows[]` (any other declared windows, e.g. Kimi's
monthly total cap), `dollars_left` / `credits_left` / `dollars_spent`
(metered providers), `risk`, `models[]`, `unavailable_reason`.

Each window (`five_hour`, `weekly`, …): `used_pct`, `remaining_pct`,
`resets_at`, `reset_in_seconds`, `reset_in` ("3h 4m"), `risk`
(CRITICAL/MODERATE/NONE), `routing_priority` (lower = burn this first),
`available` (false when an exhausted sibling cap gates it), `limit_label`,
`notes`, `unavailable_reason`.

## How to decide (agent guidance)

1. **Before a long task**, run `llmquota --list --sort available` (read the text
   output; scripts add `--json`) and pick from the top. Do not route work to a
   provider you haven't checked.
2. **Prefer `recommended_next`** — it is the window with the most unused
   capacity per hour before reset (pace-adjusted). It can name a different
   provider than the one you planned.
3. **Respect `available: false`** on a window: a fully-spent sibling cap
   (e.g. weekly) gates the whole account even when the row itself shows room.
   `risk: CRITICAL` + low `remaining_pct` means nearly exhausted.
4. **Metered providers last.** `dollars_left` / `credits_left` spend real
   money; plan-window quota (%) is already paid for. Use metered as overflow,
   not first choice.
5. **Use the cheapest window when equal**: lowest `used_pct` with the
   *longest* time to reset, `--sort expiring` (window clock nearly out while free headroom remains), or
   `--sort underutilized` (burn vs. elapsed time).
6. **`unavailable_reason`** on a card = no credential, login expired, or
   scrape failure. Tell the user ("Z.ai needs ZAI_API_KEY in .env") instead of
   guessing its quota.
7. **`ok: false` or warnings** → the snapshot may be missing or stale
   (`data.stale`, `data.refreshed`); say so, or run with `--refresh` once.

## Notes

- **Freshness:** `--refresh` spawns a local one-shot scrape (writes only
  `data/agent-state.json`, never the daemon's snapshot). Implicit refresh
  happens only when stale and `LLMQUOTA_AUTO_REFRESH` is not `0`.
- **Multi-account:** extra API-key accounts come from numbered env vars
  (`OPENROUTER_API_KEY_2` + `OPENROUTER_API_LABEL_2`, same for DEEPSEEK /
  DEEPINFRA / MINIMAX / ZAI); OAuth providers (Claude, ChatGPT, Kimi-login,
  Antigravity) are one login each.
- **Alerts** are configurable on the dashboard (header ☰): alert when a
  window hits X% used (global + per-card overrides in each card's ☰), and
  when a provider becomes unavailable. `alerts[]` in the JSON mirrors them.
- Env: `LLMQUOTA_STATE`, `LLMQUOTA_API` (default `http://127.0.0.1:8787`),
  `LLMQUOTA_AUTO_REFRESH=0`, `LLMQUOTA_MAX_AGE_SEC` (default 300),
  `LLMQUOTA_REFRESH_TIMEOUT_MS`.
