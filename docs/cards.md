# Cards

Every card on the dashboard is a JSON specification — not a component. One file
per card, loaded at runtime. For the product overview and documentation index,
see [`../README.md`](../README.md).

```
config/cards/*.json   ← shipped with the repo (git)
data/cards/*.json     ← yours (gitignored); same id overrides the shipped card
```

```json
{
  "id": "deepseek",
  "label": "DeepSeek",
  "company": "DeepSeek",
  "url": "https://platform.deepseek.com/usage",
  "palette": "blue",
  "order": 70,
  "aliases": ["deepseek", "deep seek"],
  "windows": [
    { "id": "deepseek-balance", "label": "metered balance",
      "kind": "metered", "tier": "metered", "display": "currency" }
  ],
  "usage": { "catalog": "api:deepseek", "platform": "deepseek" }
}
```

| field | meaning |
|---|---|
| `id` | join key with `state.json` `provider` and the JSON filename; also the UI's drag-order key |
| `label`, `company` | card title and provider name |
| `url` | console/usage page opened by the card's badge and footer link |
| `website` | the company's own site (e.g. `https://www.anthropic.com` for Claude); the footer logo + company name link here. Falls back to `url` when omitted |
| `windows[]` | the rows the card should have. `id` must match the scraper's `model_id`. Empty array = render whatever arrives (per-account cards like Gemini) |
| `windows[].kind` | `five_hour` \| `weekly` \| `daily` \| `monthly` \| `metered` \| `other` — used for headline windows and the "weekly capacity" sort |
| `windows[].tier` | `rolling_window` \| `periodic_fixed` \| `metered` |
| `windows[].hours` | window length; drives ordering and the agent's weekly view |
| `windows[].optional` | `true` = hide the row when the provider omits it (a cap only some plans have, e.g. ChatGPT 5h). Unreported non-optional windows still render UNAVAILABLE |
| `windows[].display` | `percent` \| `currency` \| `note` — picks the row body; no provider branching in the UI |
| `windows[].limit_label` | small grey caption under the row, e.g. "Pro plan" |
| `palette` | one of `orange emerald indigo sky fuchsia blue teal violet rose amber zinc` — Tailwind classes live in `src/ui/lib/meta.ts` (Tailwind scans `.ts/.tsx`, not JSON), so add palettes there, never class strings in JSON |
| `shown` | `false` = hidden template: listed in the Cards view, never counted as available capacity and never shown on the dashboard |
| `billing` | optional `{ cycle, date, note }` — manual billing schedule. `date` is any known charge date (`YYYY-MM-DD`); the next one is computed from `cycle` (`monthly` / `annual` / `weekly`) |
| `usage` | `catalog` (`api:*` / `local:*` / `observed`), `logs` (CLI log family), `monthly`, `platform` |
| `order` | ascending sort rank (lower = further left); ties fall back to label |
| `agent` | optional: `harness` + `serves` model list for query matching |

The schema and its defaults live in `src/cards/spec.ts`; the vocabulary (palette
names, window kinds/tiers/displays, id pattern) lives in `src/cards/vocab.ts`.

## Dynamic behavior

The registry re-scans both directories on every request and every scrape tick
(cached on file mtimes). Add or edit a card (or delete a user card) and it
appears/disappears on the next dashboard poll (≤15 s) and scrape tick (≤60 s) —
no restart, no UI rebuild. Writes always land in `data/cards/`, never in the
shipped `config/cards/` defaults.

**A JSON-only card works immediately.** With no scraper registered, the card
renders as UNAVAILABLE with the reason — one row per declared window — plus
local token usage if any log source matches. Write a scraper only when you want
real numbers (see [`architecture.md#extending`](architecture.md#extending)).

`info_only` rows render an `INFO` chip with a count or note (never a percent bar)
and `capacity.reset_unknown` rows render `unknown` reset — semantics live in
[`dashboard.md#window-semantics-and-shared-routing-rules`](dashboard.md#window-semantics-and-shared-routing-rules).

**A declared window is never silently dropped.** If the scraper reports only
one of two declared windows, the missing one shows as UNAVAILABLE
("not reported by provider"). The exception is a window marked
`"optional": true`: its absence means this plan does not have that cap (ChatGPT's
5h session on plans that only report a weekly window), so the row is hidden
rather than reported as unavailable. If the scraper instead returns a
provider-level placeholder (an unavailable bucket whose id the card does not
declare, e.g. `claude-usage`), nothing is synthesized on top of it. An
unavailable *declared* window — such as a disabled backup row — does not
suppress the other promised rows.

## Renewal / billing dates

A card shows `⟳ renews Dec 8 · monthly` when a billing date is known. There are
two sources, and no third one — a cadence is never guessed:

1. **Provider API.** When a provider's API returns a real charge/cycle date the
   scraper attaches `renewal: { at, cycle, auto_renew, source: "provider_api" }`
   to one bucket (`rust/scrapers/src/providers/`): ChatGPT (`chatgpt.rs`,
   `/backend-api/subscriptions`), Cursor unified plans (`cursor.ts`, monthly
   `billingCycleEnd`), Kiro (`kiro.ts`, `nextDateReset`), Trae Intl (`trae.ts`,
   pack `end_time`) and Windsurf legacy Route B (`windsurf.ts`, `planEnd`).
   `auto_renew: false` renders as `ends Dec 8` instead of `renews`. Window
   period ends (like Gemini App `windowRefreshesAt` or Grok period end) are
   **not** billing dates and never become `renewal`.
2. **Card JSON.** Every other provider needs the date declared — most billing
   APIs simply do not return one:

   ```json
   "billing": { "cycle": "monthly", "date": "2024-12-12", "note": "Pro · $20/mo" }
   ```

   `date` is any known charge date (past or future); the next occurrence is
   computed day-of-month-preserving (Jan 31 → Feb 28), so the card never goes
   stale. The Cards editor exposes the same cycle / date / note inputs.

Provider-reported dates win over the declared anchor. A card with a plan window
and no date always shows `⟳ renewal date not set` (plus a `set` link that opens
the editor); metered/prepaid cards (DeepSeek, DeepInfra) show no line at all.

Why the others cannot be filled automatically: Claude's OAuth profile only reports
`subscription_created_at` (no billing interval), Kimi's wallet `periodEnd` is a
lifetime date, MiniMax reports quota-window end times, DeepSeek and DeepInfra
are prepaid balances, Qwen has no quota endpoint, and Gemini/Antigravity is a
free tier. Set `billing` for those you pay for; leave the rest empty.

## Starter library

A fresh checkout ships **47 cards**: **27 scraper-backed** ones (Claude
(`anthropic`), ChatGPT (`openai`), Antigravity (`gemini`), Kimi (`moonshot`),
DeepInfra (`deepinfra`), DeepSeek (`deepseek`), MiniMax (`minimax`), Qwen
(`qwen`), OpenRouter (`openrouter`), Z.ai (`zai`), GitHub Copilot
(`github-copilot`), Cursor (`cursor`), Windsurf (`windsurf`), Kiro (`kiro`),
Ollama Cloud (`ollama-cloud`), Grok (`xai`), Gemini App (`gemini-app`), Trae
(`trae`), Perplexity (`perplexity`), llama.cpp (`llama-cpp`), Novita AI (`novita`), Hyperbolic (`hyperbolic`), Vercel AI Gateway (`vercel-ai`), OpenCode Zen (`opencode-zen`), Together AI (`together`), Fireworks AI (`fireworks`) and Hugging Face (`huggingface`) — 6 ship shown
by default: Claude, ChatGPT, Antigravity, Kimi, DeepInfra and DeepSeek) plus
**20 hidden templates without a scraper** that you can show as your fleet
grows (**47 = 27 + 20**):

| group | cards |
|---|---|
| coding plans / agent IDEs | Gemini (`google`), Mistral (`mistral`) |
| inference APIs / gateways | Groq (`groq`), Cerebras (`cerebras`), SiliconFlow (`siliconflow`), Nebius AI Studio (`nebius`), Lambda (`lambda`) |
| cloud platforms | Azure OpenAI (`azure-openai`), Vertex AI (`vertex`), AWS Bedrock (`bedrock`), Doubao (`volcengine`), Hunyuan (`hunyuan`), ERNIE (`baidu`) |
| other hosted APIs | Cohere (`cohere`), Replicate (`replicate`), SambaNova (`sambanova`), Chutes (`chutes`), Requesty (`requesty`) |
| local runtimes | Ollama (`ollama`), LM Studio (`lmstudio`) |

All 20 cards in the table above ship with `shown: false`, declare `"windows": []`
and have no `SCRAPERS` entry (group counts `2 + 5 + 6 + 5 + 2 = 20`; the reasons are in docs/setup.md). Several
hidden scraper-backed cards such as Cursor, Kiro, MiniMax, Windsurf, Grok (`xai`),
Trae (`trae`) and Perplexity (`perplexity`) declare windows while still shipping
`shown: false`. Ollama Cloud (`ollama-cloud`) and llama.cpp (`llama-cpp`) are
separate scraper-backed cards from local Ollama (`ollama`), which remains in the
local runtimes row above with no scraper.

`shown: false` means **not available**: hidden cards are excluded from the
dashboard grid, the "Available" panel, `summary.providers`,
`summary.total_providers`, the text renderer and the agent's provider list.
Show one in the Cards view (or `PUT /api/cards/<id>` with `"shown": true`)
and it appears on the next scrape tick — as UNAVAILABLE until a scraper reports
measurements for it. Hidden cards still appear in `GET /api/cards` and the Cards
view so they can be shown.

The Cards view lists every card with its **Data** column (how its scraper gets
the numbers, from the `data_method` field the API adds to each card: "API key",
"Claude Code sign-in", "No scraper" for a template; under it, what's missing
when nothing arrives, like "no DEEPSEEK_API_KEY set", or "hidden") and its
**Updated** column (the age of its newest reading). A card whose file is your
own copy in `<data>/cards/` is tagged **edited**.

Three Google cards are separate on purpose: `gemini` (label *Antigravity*)
tracks Google Code Assist / Antigravity OAuth pools, `google` (label *Gemini*)
is the AI Studio / Gemini API card, and `gemini-app` (label *Gemini App*) tracks
consumer Gemini web app 5-hour and weekly compute pools from
`gemini.google.com/usage` via `GEMINI_WEB_COOKIE`. Each has its own card id;
`gemini-app` registers only `SCRAPERS['gemini-app']` and never overwrites
`SCRAPERS.gemini` or the scraperless `google` template. Show whichever you
actually use. Endpoint research and deferred follow-up ideas live in
[`scraper-plan.md`](scraper-plan.md) (large historical research backlog — open
only a specific section when implementing that provider, never the whole file).

## Managing cards in the UI

On a fresh local install (no user overrides in `<data>/cards/` and no
`<data>/onboarding-done` marker), the UI calls `GET /api/discover` and opens a
**Pick your providers** dialog showing what was detected locally (CLI/IDE
sign-ins, config dirs, env key presence, recent log activity, and running local
servers — never secret values, emails, or paths). Applying a selection or
clicking **Skip** saves `<data>/onboarding-done`; you can re-open the picker
anytime via **Detect providers** in the **Cards** view.

The header's **Cards (N)** button opens the card registry:

- filter pills (**All**, **Shown**, **Detected**, **Has scraper**, **No scraper**)
  and a text search box; detected cards show `detected · <reason>` in the Data column

- list of every loaded card with source (`shipped` / `user`), window count and
  whether it has data
- **Show / Hide** — flip a card between the dashboard and hidden-template state
  (always saved as a user override in `data/cards/`)
- **New card** / **Edit** — form for all spec fields, including windows, with
  server-side validation errors shown inline. Editing a shipped card writes a
  full user override to `data/cards/<id>.json`; `config/cards/` is never touched
- **Delete** — removes the user card's JSON file (a shipped default with the
  same id reappears). Shipped cards cannot be deleted — use **Hide** instead,
  so the repo never picks up local edits
- load errors (unparseable files, filename/id mismatch) and orphan providers
  (buckets with no card) are listed so nothing is invisible

Each dashboard card also has a **☰ menu** (top right) with **Refresh**
(re-scrape that card immediately), **Hide**, **Edit** (opens the Cards view
with the editor) and — for user cards only — **Delete**.

The HTTP endpoints behind this are listed in [`api.md`](api.md#card-api).

## Validate before committing

```bash
llmquota cards check    # schema + duplicate window ids + state.json cross-check
```

Card JSON is validated at load time by the Rust zod-compatible validator
(`rust/core/src/cards.rs`, `rust/core/src/zod.rs`), not by `tsc`. One bad file must
never take the dashboard down: the loader reports `{file, message}` in
`GET /api/cards` and `/api/health`, and keeps the previous good version of that
card. A filename/id mismatch is also reported. Run `llmquota cards check` before
committing.
