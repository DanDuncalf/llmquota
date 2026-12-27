#!/usr/bin/env node
// Cross-platform native release build: builds the Rust workspace's four
// executables (llmquotad, llmquota, llmquota-app, llmquota-egui) and stages
// them together in <repo>/bin/, so each client finds llmquotad beside it.
// Cargo intermediates stay in rust/target/; only final executables go to bin/.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const cargoDir = path.join(os.homedir(), '.cargo', 'bin');
const ext = process.platform === 'win32' ? '.exe' : '';
const packages = { llmquotad: 'llmquotad', llmquota: 'llmquota-cli', 'llmquota-app': 'llmquota-app', 'llmquota-egui': 'llmquota-egui' };

function findCargo() {
  const local = path.join(cargoDir, process.platform === 'win32' ? 'cargo.exe' : 'cargo');
  if (fs.existsSync(local)) return { cmd: local, envPath: `${cargoDir}${path.delimiter}${process.env.PATH ?? ''}` };
  return { cmd: 'cargo', envPath: process.env.PATH ?? '' };
}

const { cmd: cargo, envPath } = findCargo();
const env = { ...process.env, PATH: envPath };
const manifest = path.join(repoRoot, 'rust', 'Cargo.toml');
const testOnly = process.argv.includes('--test-only');

if (testOnly) {
  const test = spawnSync(cargo, ['test', '--locked', '--manifest-path', manifest, '-p', 'llmquota-egui', '-p', 'llmquota-platform'], {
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

const build = spawnSync(cargo, ['build', '--release', '--locked', '--manifest-path', manifest, ...Object.values(packages).flatMap((p) => ['-p', p])], {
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
fs.mkdirSync(binDir, { recursive: true });
for (const name of Object.keys(packages)) {
  const src = path.join(repoRoot, 'rust', 'target', 'release', name + ext);
  const dest = path.join(binDir, name + ext);
  try {
    fs.copyFileSync(src, dest);
  } catch (err) {
    console.error(`Could not copy ${src} to ${dest}: ${err.message}`);
    if (process.platform === 'win32') {
      console.error(`Close any running ${name}.exe (Quit in the tray for llmquotad) and retry.`);
    }
    process.exit(1);
  }
  console.log(`Release binary staged at bin/${name}${ext}`);
}
