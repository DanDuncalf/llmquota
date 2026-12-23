# Remaining Scrapers — Plan Index (27 cards)

Spec: [`../specs/2026-12-22-remaining-scrapers-design.md`](../specs/2026-12-22-remaining-scrapers-design.md). Run the plans **in this order**, each with `superpowers:subagent-driven-development`; every plan ends with a green `npm test`, `npm run typecheck` and `npm run cards:check` (`cards: 47`).

| Plan | File | Tasks | Cards | Tests after | `SCRAPERS` keys after |
|---|---|---|---|---|---|
| baseline | — | — | — | 197 | 20 |
| 1 | [`2026-12-22-remaining-scrapers-1-balances.md`](2026-12-22-remaining-scrapers-1-balances.md) | 3 | foundation, `novita`, `hyperbolic` | 211 | 22 |
| 2 | [`2026-12-22-remaining-scrapers-2-plan-windows.md`](2026-12-22-remaining-scrapers-2-plan-windows.md) | 2 | `vercel-ai`, `opencode-zen` | 225 | 24 |
| 3 | [`2026-12-22-remaining-scrapers-3-spend-info.md`](2026-12-22-remaining-scrapers-3-spend-info.md) | 4 | ttl-cache, `together`, `fireworks`, `huggingface` | 246 | 27 |
| 4 | [`2026-12-22-remaining-scrapers-4-audit.md`](2026-12-22-remaining-scrapers-4-audit.md) | 1 | 20 scraperless cards (docs + pinned test) | 247 | 27 |

Dependencies: Plan 1 task 1 (`rs*` test helpers, `describeHttpFailure`, `keyedAccounts(base, env)`) is required by everything after it; Plan 3 task 1 (`ttl-cache.ts`) is required by the three spend scrapers.

End state: **7 of the 27 cards get a `SCRAPERS` entry** (`novita`, `hyperbolic`, `vercel-ai`, `opencode-zen`, `together`, `fireworks`, `huggingface`); **20 stay scraperless on purpose** (`azure-openai`, `baidu`, `bedrock`, `cerebras`, `chutes`, `cohere`, `google`, `groq`, `hunyuan`, `lambda`, `lmstudio`, `mistral`, `nebius`, `ollama`, `replicate`, `requesty`, `sambanova`, `siliconflow`, `vertex`, `volcengine`). Reasons: spec coverage matrix.
