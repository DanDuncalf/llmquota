// =============================================================================
// Smoke test — live llmquota CLI queries against the local snapshot
// =============================================================================
//   npm run test:agent
//
// Exercises the CLI's `--json` payload for a company, a model, a prepaid
// balance, an Agy account, every provider, both sort orders and an unknown
// query, plus one default text run. Reads the live dashboard snapshot
// (data/state.json or the API on 127.0.0.1:8787).
// =============================================================================

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, '..');
const tsxCli = path.join(root, 'node_modules', 'tsx', 'dist', 'cli.mjs');
const cliPath = path.join(root, 'src', 'agent', 'cli.ts');

/** Run the CLI and return its stdout (throws with stderr on failure). */
function run(args) {
  const res = spawnSync(process.execPath, [tsxCli, cliPath, ...args], {
    cwd: root,
    env: process.env,
    encoding: 'utf8',
    timeout: 120_000,
  });
  if (res.error) throw res.error;
  assert.equal(res.status, 0, `llmquota ${args.join(' ')} failed: ${res.stderr || res.stdout}`);
  return res.stdout;
}

/** Run with `--json` and parse the payload. */
function call(args) {
  const json = JSON.parse(run([...args, '--json']));
  assert.equal(json.ok, true, `${args.join(' ')} failed: ${JSON.stringify(json.warnings)}`);
  return json;
}

// 0. default output is human-readable text, not JSON
const text = run(['kimi']);
assert.match(text, /^LLM utilization\b/, 'text output should start with the snapshot header');
assert.ok(!text.trimStart().startsWith('{'), 'text output should not be JSON');
console.log('text output ok');

// 1. company query — Kimi plan windows. Query the provider alias rather than
// kimi: an exact model id wins over the company match, and Kimi's catalog
// ships a model called kimi.
const kimi = call(['moonshot']);
const kimiProvider = kimi.providers[0];
assert.equal(kimi.matched_by, 'provider');
assert.equal(kimiProvider.provider, 'moonshot');
assert.ok(kimiProvider.weekly, 'Kimi should have a weekly window');
// The card (and therefore the agent view) hides a 0%-used 5h session while the
// weekly cap is fully spent, so five_hour is null exactly in that state.
assert.ok(
  kimiProvider.five_hour || kimiProvider.weekly.used_pct === 100,
  'Kimi 5h window is only absent when the weekly cap is exhausted',
);
assert.ok(
  kimiProvider.five_hour
    ? Number.isFinite(kimiProvider.five_hour.remaining_pct)
    : Number.isFinite(kimiProvider.weekly.remaining_pct),
);
console.log(
  'get(kimi) ok:',
  kimiProvider.five_hour
    ? '5h left ' + kimiProvider.five_hour.remaining_pct + '%'
    : '5h hidden (weekly spent)',
  '| weekly left',
  kimiProvider.weekly.remaining_pct + '%',
);

// 2. model query — resolves to the provider serving it. Use a model that
// exists in the live snapshot: the provider catalog rotates (Codex config and
// observed usage change), so a hardcoded id eventually rots.
const all = call(['--list']);
const openai = all.providers.find((p) => p.provider === 'openai');
const sampleModel = openai?.models?.[0]?.model;
assert.ok(sampleModel, 'expected openai to expose at least one model');
const model = call([sampleModel]);
assert.equal(model.matched_by, 'model');
assert.equal(model.providers[0].provider, 'openai');
console.log('get(model) ok:', sampleModel, '->', model.providers[0].provider);

// 3. metered balance — dollars left
const deepseek = call(['deepseek']);
const ds = deepseek.providers[0];
assert.equal(typeof ds.dollars_left, 'number');
console.log('get(deepseek) ok: dollars_left =', ds.dollars_left);

// 4. Agy harness — one entry per linked Google account
const agy = call(['agy']);
assert.equal(agy.matched_by, 'provider');
assert.ok(agy.providers.length >= 1, 'expected at least one Gemini/Agy account');
assert.ok(agy.providers.every((p) => p.provider === 'gemini'));
assert.ok(agy.providers.every((p) => p.account));
assert.ok(agy.providers.every((p) => p.harness === 'agy'));
assert.ok(
  agy.providers.every((p) => p.weekly || p.five_hour),
  'each Agy account should expose a weekly or 5h window',
);
assert.ok(agy.providers.every((p) => Array.isArray(p.catalog) && p.catalog.length >= 1));
console.log(
  'get(agy) ok:',
  agy.providers
    .map((p) => {
      const w = p.weekly ?? p.five_hour;
      const kind = p.weekly ? 'weekly' : '5h';
      return `${p.account} (${w.remaining_pct}% ${kind} left)`;
    })
    .join(' | '),
);

// 5. account query — target one Agy account, using the local-part of the
// first account from step 4 so no private email is hardcoded here.
const targetAccount = agy.providers[0].account;
const localPart = targetAccount.split('@')[0];
const byAccount = call([localPart]);
assert.equal(byAccount.matched_by, 'account');
assert.ok(byAccount.providers.some((p) => p.account === targetAccount));
console.log('get(account) ok:', byAccount.providers.length, 'account(s) matched local-part');

// 6. Agy model query — live plan catalog resolves to a matching account entry
const agyCatalogModel =
  (agy.providers[0].catalog ?? []).find((m) => m.startsWith('gemini-')) ?? 'gemini-4-neon-high';
const agyModel = call([agyCatalogModel]);
assert.equal(agyModel.matched_by, 'model');
assert.ok(agyModel.providers.some((p) => p.provider === 'gemini'));
console.log(`get(agy model) ok: ${agyCatalogModel}`);

// 7. list everything
const list = call(['--list']);
assert.ok(list.providers.length >= 5, 'expected at least 5 providers');
console.log('list ok:', list.providers.length, 'providers');

// 7b. available, underutilized + expiring sorts are accepted and preserve the set
const ids = (payload) =>
  payload.providers.map((p) => `${p.provider}\0${p.account ?? ''}`).sort();
for (const sort of ['available', 'underutilized', 'expiring']) {
  const sorted = call(['--list', '--sort', sort]);
  assert.equal(sorted.providers.length, list.providers.length);
  assert.deepEqual(ids(sorted), ids(list));
  const sortedQuery = call(['agy', '--sort', sort]);
  assert.equal(sortedQuery.matched_by, 'provider');
  console.log(
    `list(sort=${sort}) ok:`,
    sorted.providers.map((p) => p.display_name).join(' -> '),
  );
}

// 8. unknown query — clean, non-throwing miss with suggestions
const miss = call(['not-a-real-provider']);
assert.equal(miss.providers.length, 0);
assert.ok(miss.warnings.some((w) => w.includes('no provider or model matched')));
console.log('miss ok: suggestions present');

console.log('\nall smoke tests passed');
