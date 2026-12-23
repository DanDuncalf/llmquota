# Remaining Scrapers — Plan 4: Audit Of The 20 Intentionally Scraperless Cards Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Record, in docs and in one pinned unit test, that 20 of the 27 originally scraperless cards intentionally keep no scraper, and fix the starter-library counts now that 7 have one.

**Architecture:** No provider code. One docs-and-test task: `docs/cards.md` counts/table, a reasoned `docs/setup.md` section, one `AGENTS.md` rule, and a `scraperless audit` test that pins `Object.keys(SCRAPERS).length === 27` and the 20 absent ids.

**Tech Stack:** TypeScript run directly by `tsx`, Node `node:test` + `node:assert/strict`, Zod card/state schemas already in the repo; no new dependencies.

## Global Constraints

- Repo root `E:\llama\llmquota`, branch `master`. Baseline before Plan 1: `npm test` = 197 pass / 0 fail; `npm run typecheck` and `npm run cards:check` pass with `cards: 47`; `config/cards/` has 47 card JSON files; `SCRAPERS` in `src/scraper/collect.ts` has 20 keys.
- Shipped card count stays **47**: every card in this series already exists. Only `config/cards/<id>.json` of the card being implemented is edited, and it keeps `id`, `label`, `company`, `url`, `website`, `palette`, `order`, `aliases`, `"shown": false` and `"usage": {}`; no `billing` block is invented.
- **Never fabricate quota numbers** (AGENTS.md). A provider with no credential, an empty wallet, or a failing/odd response emits `unavailableBucket` with a secret-free reason; a scraper is a pure data producer that returns `RawBucket[]` and never calls `enrichBucket`, `finalizeBuckets` or `gateBlockedPlanWindows`, and never throws.
- Reasons and `notes` never interpolate `err.message`, response bodies, `location` headers or credentials. Credentials go only to the provider's own hardcoded https host (no override env), via `Authorization: Bearer`, with `redirect: 'manual'`.
- Tests use dependency injection only (`fetchJson`, `env`, `nowMs`, `cache`): zero network, zero `.env`, zero `process.env` mutation. Fixture keys are the clearly fake `test-key-123` family.
- **Line endings:** the working tree is CRLF (`core.autocrlf=true`). Every edit below uses a *single-line* anchor so it matches regardless of line endings; inserted multi-line text may be LF (git normalizes). Append test blocks with `cat >> test/unit.test.ts <<'EOF'` (quoted heredoc) or an editor — never overwrite the file.
- Stage with explicit paths only (`git add <path> …`) — never `git add .` or `-A`. Never stage `data/`, `.env` or anything not listed in the task's commit step.
- No version bump, no README Version-history row, no `src/ui/**` change and no `dist-ui` rebuild (existing `percent` / `currency` / `note` rows and the `INFO` chip already render every row this series emits).
- Focused test command (verified against the installed tsx/Node): `npx tsx --test --test-name-pattern="<regex>" test/unit.test.ts`. Before a task's provider module exists the whole file fails to load (`ERR_MODULE_NOT_FOUND`), which counts as the expected failing state.
- **Requires Plans 1–3 complete.** Start from 27 `SCRAPERS` keys and 246 passing tests; end at 27 keys and 247 tests.
- Do not add or edit any `config/cards/*.json` here, and do not give any of the 20 cards a `SCRAPERS` entry or a declared window.

---

## Plan Notes and File Structure

**Series order (run back to back, in this order):** Plan 1 (balances) → Plan 2 (plan windows) → Plan 3 (spend INFO rows) → Plan 4 (audit). Plan 4 changes no behavior; it documents and pins the end state.

**Cumulative counters for this plan** (tests = `npm test` total; keys = `Object.keys(SCRAPERS).length`):

| After task | Tests | `SCRAPERS` keys |
|---|---|---|
| 1 (audit) | 247 | 27 |

**Files this plan touches:** `docs/cards.md`, `docs/setup.md`, `AGENTS.md`, `test/unit.test.ts`.


---

### Task 1: Record the 20 intentionally scraperless cards and pin the final registry

**Files:**
- Modify: `docs/cards.md` (Starter library paragraph + table)
- Modify: `docs/setup.md` (new "Cards without a quota API" section)
- Modify: `AGENTS.md` (one rule bullet)
- Test: `test/unit.test.ts` (append at EOF)

**Interfaces:**
- Consumes: `SCRAPERS`, `rsCard` (Plan 1 task 1); the seven scrapers registered by Plans 1–3.
- Produces: the executable audit (`scraperless audit` test) and the docs section that `AGENTS.md` links to.

- [ ] **Step 1: Write the failing test**

Append to the end of `test/unit.test.ts`:

```typescript
// -----------------------------------------------------------------------------
// scraperless audit: the 20 cards that intentionally keep no scraper
// -----------------------------------------------------------------------------
test('scraperless audit: 20 audited cards stay unregistered and SCRAPERS has exactly 27 keys', () => {
  const scraperless = [
    'azure-openai', 'baidu', 'bedrock', 'cerebras', 'chutes', 'cohere', 'google', 'groq', 'hunyuan', 'lambda',
    'lmstudio', 'mistral', 'nebius', 'ollama', 'replicate', 'requesty', 'sambanova', 'siliconflow', 'vertex', 'volcengine',
  ];
  const scrapers = ['novita', 'hyperbolic', 'vercel-ai', 'opencode-zen', 'together', 'fireworks', 'huggingface'];
  assert.equal(scraperless.length, 20);
  assert.equal(Object.keys(SCRAPERS).length, 27);
  for (const id of scraperless) {
    assert.equal(id in SCRAPERS, false, `${id} must stay scraperless`);
    const card = rsCard(id);
    assert.equal(card.shown, false, `${id} ships hidden`);
    assert.deepEqual(card.windows, [], `${id} declares no windows`);
  }
  for (const id of scrapers) {
    assert.equal(typeof SCRAPERS[id], 'function', `${id} must be registered`);
    assert.equal(rsCard(id).shown, false, `${id} ships hidden`);
  }
  assert.equal(typeof SCRAPERS['ollama-cloud'], 'function');
  assert.equal(SCRAPERS['ollama'], undefined);
  assert.equal(scraperless.filter((id) => scrapers.includes(id)).length, 0);
});
```

- [ ] **Step 2: Run the focused test**

~~~~bash
npx tsx --test --test-name-pattern="^scraperless audit:" test/unit.test.ts
~~~~

Expected: PASS already (`ℹ pass 1`) **if Plans 1–3 are complete** (27 keys). It is written first so that, if any earlier plan was skipped, it FAILS on the exact count and tells you which registration is missing. If it fails with a key count other than 27, stop and finish the earlier plans first.

- [ ] **Step 3: Update `docs/cards.md` (Starter library)**

Make these single-line / fragment replacements (the table rows are single lines; edit each as a whole):

1. In `docs/cards.md` replace
   `**20 scraper-backed** ones (Claude`
   with
   `**27 scraper-backed** ones (Claude`
2. In `docs/cards.md` replace
   `Perplexity (`perplexity`), and llama.cpp (`llama-cpp`)`
   with
   `Perplexity (`perplexity`), llama.cpp (`llama-cpp`), Novita AI (`novita`), Hyperbolic (`hyperbolic`), Vercel AI Gateway (`vercel-ai`), OpenCode Zen (`opencode-zen`), Together AI (`together`), Fireworks AI (`fireworks`) and Hugging Face (`huggingface`)`
3. In `docs/cards.md` replace
   `**27 hidden templates without a scraper**`
   with
   `**20 hidden templates without a scraper**`
4. In `docs/cards.md` replace
   `grows (**47 = 20 + 27**):`
   with
   `grows (**47 = 27 + 20**):`
5. In `docs/cards.md` replace
   `| inference APIs / gateways | Groq (`groq`), Together AI (`together`), Cerebras (`cerebras`), Fireworks AI (`fireworks`), Novita AI (`novita`), SiliconFlow (`siliconflow`), Hyperbolic (`hyperbolic`), Nebius AI Studio (`nebius`), Lambda (`lambda`) |`
   with
   `| inference APIs / gateways | Groq (`groq`), Cerebras (`cerebras`), SiliconFlow (`siliconflow`), Nebius AI Studio (`nebius`), Lambda (`lambda`) |`
6. In `docs/cards.md` replace
   `| other hosted APIs | Cohere (`cohere`), Hugging Face (`huggingface`), Replicate (`replicate`), SambaNova (`sambanova`), Chutes (`chutes`), OpenCode Zen (`opencode-zen`), Requesty (`requesty`), Vercel AI Gateway (`vercel-ai`) |`
   with
   `| other hosted APIs | Cohere (`cohere`), Replicate (`replicate`), SambaNova (`sambanova`), Chutes (`chutes`), Requesty (`requesty`) |`
7. In `docs/cards.md` replace
   `All 27 cards in the table above ship with`
   with
   `All 20 cards in the table above ship with`
8. In `docs/cards.md` replace
   `(group counts `2 + 9 + 6 + 8 + 2 = 27`)`
   with
   `(group counts `2 + 5 + 6 + 5 + 2 = 20`; the reasons are in docs/setup.md)`

- [ ] **Step 4: Add the audit section to `docs/setup.md`**

Insert immediately **before** the heading `### Qwen — no public quota endpoint`:

~~~~markdown
### Cards without a quota API

Twenty of the shipped cards intentionally have **no** `SCRAPERS` entry. For each, the
read-only, env-credentialed, non-billable endpoint that would be needed either does
not exist, is retired, or needs cookies / cloud IAM signing this project refuses to
take on (browser-cookie stores, SigV4/TC3/V4 signing, SDKs). They keep `shown: false`
and `"windows": []`, so `collectCardBuckets()` renders one UNAVAILABLE row ("no
scraper registered for this card yet") if you show one — never a made-up number.

| Card id | Why there is no scraper |
|---|---|
| `azure-openai` | Azure OpenAI has no key-authenticated quota or balance read; spend and quota live in Azure Cost Management / Resource Manager behind Entra (IAM) tokens. CodexBar's own Azure provider only validates a deployment. |
| `baidu` | ERNIE / Qianfan balance needs Baidu Cloud AK/SK request signing; no env-key balance route was found. |
| `bedrock` | Needs AWS SigV4 plus Cost Explorer (billed $0.01 per request) or CloudWatch; no env-key quota read, and a polling scraper would add AWS charges. |
| `cerebras` | Rate limits and billing are console-only; no usage or balance API with an API key was found. |
| `chutes` | `/users/me/subscription_usage` and `/users/me/quotas` exist (401 without a key) but Chutes' OpenAPI types both responses as plain `string`; CodexBar needs ~300 lines of heuristic parsing. Not implemented rather than guessing fields. |
| `cohere` | Only per-key rate limits; no balance or usage endpoint. |
| `google` | AI Studio / Gemini API has no quota or balance endpoint for an API key (limits are per project in the console). Distinct from `gemini` (Antigravity) and `gemini-app`. |
| `groq` | Spend and usage are only visible to a console browser session (Stytch cookie); an API key sees per-minute rate-limit headers on inference responses only. |
| `hunyuan` | Tencent Cloud `DescribeAccountBalance` needs TC3-HMAC-SHA256 signing and reports the whole cloud account balance, not Hunyuan quota. |
| `lambda` | No balance or usage endpoint in Lambda Cloud or the Inference API (console only). |
| `lmstudio` | Local runtime with no quota. A status row would only repeat the `llama-cpp` runtime pattern, so it stays a template. |
| `mistral` | Billing usage and credits are only served to an `admin.mistral.ai` browser session (cookies). |
| `nebius` | Token Factory has no balance endpoint (a feature request is open); the balance is shown in the console only. |
| `ollama` | Local daemon. AGENTS.md pins local `ollama` scraperless; Ollama Cloud is the separate `ollama-cloud` card. |
| `replicate` | Spend and credit are only served to a replicate.com browser session (cookies); the API token is not a website credential. |
| `requesty` | Only per-key usage statistics via a management key and a key UUID (`GET api-v2.requesty.ai/v1/manage/apikey/{id}/usage` with a request body); no balance. |
| `sambanova` | No balance or usage API was found. |
| `siliconflow` | `GET /v1/user/info` is retired: `api.siliconflow.com` answers HTTP 410 (code 20092) and CodexBar documents the China API retirement on 2026-08-14; the balance is now console-session only. |
| `vertex` | Quota comes from Cloud Monitoring and needs gcloud ADC OAuth, not an env key. |
| `volcengine` | `QueryBalanceAcct` needs Volcengine AK/SK V4 signing. |

~~~~

- [ ] **Step 5: Record the rule in AGENTS.md**

Insert immediately **before** the bullet that starts with `- **Claude's usage endpoint rate-limits (429).**`:

~~~~markdown
- **Twenty cards are scraperless on purpose — do not "complete" them with fake numbers.** `azure-openai`, `baidu`, `bedrock`, `cerebras`, `chutes`, `cohere`, `google`, `groq`, `hunyuan`, `lambda`, `lmstudio`, `mistral`, `nebius`, `ollama`, `replicate`, `requesty`, `sambanova`, `siliconflow`, `vertex`, `volcengine` have no honest key-authenticated read-only quota/balance endpoint (reasons in [`docs/setup.md#cards-without-a-quota-api`](docs/setup.md#cards-without-a-quota-api)). Re-open one only with a verified endpoint, and then also drop it from the pinned list in the `scraperless audit` unit test.
~~~~

- [ ] **Step 6: Run the verification gates**

~~~~bash
npx tsx --test --test-name-pattern="^scraperless audit:" test/unit.test.ts
npm test
npm run typecheck
npm run cards:check
~~~~

Expected: focused `ℹ pass 1`; full `ℹ tests 247`, `ℹ pass 247`, `ℹ fail 0`; typecheck clean; `cards: 47 (<n> shown)`, no `warn`, `cards:check OK`. `Object.keys(SCRAPERS).length` is exactly **27**.

- [ ] **Step 7: Commit**

~~~~bash
git add docs/cards.md docs/setup.md AGENTS.md test/unit.test.ts
git commit -m "docs(cards): record the 20 intentionally scraperless cards and pin the 27-scraper registry"
~~~~
