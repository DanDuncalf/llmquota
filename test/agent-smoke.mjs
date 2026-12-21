// =============================================================================
// Smoke test — real MCP handshake against the local llmquota MCP server
// =============================================================================
//   npm run test:agent
//
// Exercises: tools/list, tools/call for a company, a model, a prepaid balance,
// an Agy account, and the list tool. Reads the live dashboard snapshot
// (state.json or the API on 127.0.0.1:8787).
// =============================================================================

import assert from 'node:assert/strict';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, '..');
const tsxCli = path.join(root, 'node_modules', 'tsx', 'dist', 'cli.mjs');
const serverPath = path.join(root, 'src', 'agent', 'mcp-server.ts');

const transport = new StdioClientTransport({
  command: process.execPath,
  args: [tsxCli, serverPath],
  stderr: 'pipe',
});

const client = new Client({ name: 'llmquota-smoke', version: '1.0.0' });
await client.connect(transport);

const { tools } = await client.listTools();
const names = tools.map((t) => t.name).sort();
assert.deepEqual(names, ['get_quota', 'list_quota']);
console.log('tools/list ok:', names.join(', '));

async function call(name, args) {
  const res = await client.callTool({ name, arguments: args });
  assert.ok(res.content?.[0]?.text, `${name} returned no text`);
  const json = JSON.parse(res.content[0].text);
  assert.equal(json.ok, true, `${name} failed: ${res.content[0].text}`);
  return json;
}

// 1. company query — Kimi plan windows
const kimi = await call('get_quota', { query: 'kimi' });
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
const all = await call('list_quota', {});
const openai = all.providers.find((p) => p.provider === 'openai');
const sampleModel = openai?.models?.[0]?.model;
assert.ok(sampleModel, 'expected openai to expose at least one model');
const model = await call('get_quota', { query: sampleModel });
assert.equal(model.matched_by, 'model');
assert.equal(model.providers[0].provider, 'openai');
console.log('get(model) ok:', sampleModel, '->', model.providers[0].provider);

// 3. metered balance — dollars left
const deepseek = await call('get_quota', { query: 'deepseek' });
const ds = deepseek.providers[0];
assert.equal(typeof ds.dollars_left, 'number');
console.log('get(deepseek) ok: dollars_left =', ds.dollars_left);

// 4. Agy harness — one entry per linked Google account
const agy = await call('get_quota', { query: 'agy' });
assert.equal(agy.matched_by, 'provider');
assert.ok(agy.providers.length >= 1, 'expected at least one Gemini/Agy account');
assert.ok(agy.providers.every((p) => p.provider === 'gemini'));
assert.ok(agy.providers.every((p) => p.account));
assert.ok(agy.providers.every((p) => p.harness === 'agy'));
assert.ok(agy.providers.every((p) => p.weekly), 'each Agy account should expose a weekly window');
assert.ok(agy.providers.every((p) => Array.isArray(p.catalog) && p.catalog.length >= 1));
console.log(
  'get(agy) ok:',
  agy.providers.map((p) => `${p.account} (${p.weekly.remaining_pct}% weekly left)`).join(' | '),
);

// 5. account query — target one Agy account, using the local-part of the
// first account from step 4 so no private email is hardcoded here.
const targetAccount = agy.providers[0].account;
const localPart = targetAccount.split('@')[0];
const byAccount = await call('get_quota', { query: localPart });
assert.equal(byAccount.matched_by, 'account');
assert.ok(byAccount.providers.some((p) => p.account === targetAccount));
console.log('get(account) ok:', byAccount.providers.length, 'account(s) matched local-part');

// 6. Agy model query — static catalog resolves to the Gemini entries
const agyModel = await call('get_quota', { query: 'gemini-3.8-flash-high' });
assert.equal(agyModel.matched_by, 'model');
assert.ok(agyModel.providers.some((p) => p.provider === 'gemini'));
console.log('get(agy model) ok: gemini-3.8-flash-high');

// 7. list everything
const list = await call('list_quota', {});
assert.ok(list.providers.length >= 5, 'expected at least 5 providers');
console.log('list ok:', list.providers.length, 'providers');

// 7b. available + underutilized sorts are accepted by both tools and preserve the set
const ids = (payload) =>
  payload.providers.map((p) => `${p.provider}\0${p.account ?? ''}`).sort();
for (const sort of ['available', 'underutilized']) {
  const sorted = await call('list_quota', { sort });
  assert.equal(sorted.providers.length, list.providers.length);
  assert.deepEqual(ids(sorted), ids(list));
  const sortedQuery = await call('get_quota', { query: 'agy', sort });
  assert.equal(sortedQuery.matched_by, 'provider');
  console.log(
    `list(sort=${sort}) ok:`,
    sorted.providers.map((p) => p.display_name).join(' -> '),
  );
}

// 8. unknown query — clean, non-throwing miss with suggestions
const miss = await call('get_quota', { query: 'not-a-real-provider' });
assert.equal(miss.providers.length, 0);
assert.ok(miss.warnings.some((w) => w.includes('no provider or model matched')));
console.log('miss ok: suggestions present');

await client.close();
console.log('\nall smoke tests passed');
