import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const seam = pathToFileURL(path.join(path.dirname(fileURLToPath(import.meta.url)), 'fake-clock.mjs')).href;

function run(code, env) {
  const r = spawnSync(process.execPath, ['--import', seam, '-e', code], {
    env: { ...process.env, ...env },
    encoding: 'utf8',
  });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
}

test('Date.now and new Date() follow the clock file, re-read per call', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'clock-'));
  const file = path.join(dir, 'now');
  fs.writeFileSync(file, '1766253600000');
  const out = run(
    `const fs=require('node:fs');const a=Date.now();const b=new Date().toISOString();` +
      `fs.writeFileSync(process.env.PARITY_CLOCK_FILE,'1766253601000');` +
      `console.log(a, b, Date.now(), new Date(0).getTime(), new Date() instanceof Date)`,
    { PARITY_CLOCK_FILE: file },
  );
  assert.equal(out, '1766253600000 2025-12-20T18:00:00.000Z 1766253601000 0 true');
});

test('no-op without PARITY_CLOCK_FILE', () => {
  const out = run('console.log(Math.abs(Date.now() - ' + Date.now() + ') < 60000)', { PARITY_CLOCK_FILE: '' });
  assert.equal(out, 'true');
});
