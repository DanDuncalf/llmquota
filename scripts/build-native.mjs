#!/usr/bin/env node
// Cross-platform native release build: builds llmquota-egui via Cargo and
// stages release executables into <repo>/bin/. Cargo intermediates stay in
// native/egui/target/; only final release executables go to bin/.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const cargoDir = path.join(os.homedir(), '.cargo', 'bin');
const exeName = process.platform === 'win32' ? 'llmquota-egui.exe' : 'llmquota-egui';

function findCargo() {
  const local = path.join(cargoDir, process.platform === 'win32' ? 'cargo.exe' : 'cargo');
  if (fs.existsSync(local)) return { cmd: local, envPath: `${cargoDir}${path.delimiter}${process.env.PATH ?? ''}` };
  return { cmd: 'cargo', envPath: process.env.PATH ?? '' };
}

const { cmd: cargo, envPath } = findCargo();
const env = { ...process.env, PATH: envPath };
const manifest = path.join(repoRoot, 'native', 'egui', 'Cargo.toml');
const testOnly = process.argv.includes('--test-only');

if (testOnly) {
  const test = spawnSync(cargo, ['test', '--locked', '--manifest-path', manifest], {
    cwd: repoRoot,
    stdio: 'inherit',
    env,
  });
  if (test.error) {
    console.error(`Failed to run cargo: ${test.error.message}`);
    process.exit(1);
  }
  process.exit(test.status ?? 1);
}

const build = spawnSync(cargo, ['build', '--release', '--locked', '--manifest-path', manifest], {
  cwd: repoRoot,
  stdio: 'inherit',
  env,
});
if (build.error) {
  console.error(`Failed to run cargo: ${build.error.message}`);
  process.exit(1);
}
if (build.status !== 0) process.exit(build.status ?? 1);

const binDir = path.join(repoRoot, 'bin');
const src = path.join(repoRoot, 'native', 'egui', 'target', 'release', exeName);
const dest = path.join(binDir, exeName);
fs.mkdirSync(binDir, { recursive: true });
try {
  fs.copyFileSync(src, dest);
} catch (err) {
  console.error(`Could not copy ${src} to ${dest}: ${err.message}`);
  if (process.platform === 'win32') {
    console.error('Close any running llmquota-egui.exe and retry.');
  }
  process.exit(1);
}
console.log(`Release binary staged at bin/${exeName}`);
