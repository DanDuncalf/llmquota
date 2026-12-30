#!/usr/bin/env node
// Cross-platform native release build: builds the Rust workspace's three
// executables (llmquotad, llmquota, llmquota-egui), the C++ Dear ImGui client
// (llmquota-imgui, from cpp/ with CMake), and the Blood native client
// (llmquota-blood, from blood/ with blood) and stages them together in
// <repo>/bin/, so each client finds llmquotad beside it.
// Cargo intermediates stay in rust/target/ and CMake's in cpp/build/release/;
// only final executables go to bin/.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const cargoDir = path.join(os.homedir(), '.cargo', 'bin');
const ext = process.platform === 'win32' ? '.exe' : '';
const packages = { llmquotad: 'llmquotad', llmquota: 'llmquota-cli', 'llmquota-egui': 'llmquota-egui' };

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
const staged = Object.keys(packages).map((name) => [name, path.join(repoRoot, 'rust', 'target', 'release', name + ext)]);
const imgui = buildImgui();
if (imgui) staged.push(['llmquota-imgui', imgui]);
const blood = buildBlood();
if (blood) staged.push(['llmquota-blood', blood]);
for (const [name, src] of staged) {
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

// cmake from PATH, else the copy Visual Studio bundles (found with vswhere).
function findCmake() {
  if (spawnSync('cmake', ['--version'], { stdio: 'ignore' }).status === 0) return 'cmake';
  if (process.platform !== 'win32') return null;
  const vswhere = path.join(process.env['ProgramFiles(x86)'] ?? 'C:\\Program Files (x86)', 'Microsoft Visual Studio', 'Installer', 'vswhere.exe');
  if (!fs.existsSync(vswhere)) return null;
  const found = spawnSync(vswhere, ['-latest', '-products', '*', '-property', 'installationPath'], { encoding: 'utf8' });
  const vs = found.status === 0 ? found.stdout.trim() : '';
  const cmake = vs && path.join(vs, 'Common7', 'IDE', 'CommonExtensions', 'Microsoft', 'CMake', 'CMake', 'bin', 'cmake.exe');
  return cmake && fs.existsSync(cmake) ? cmake : null;
}

// Configure and build cpp/ in Release; returns the executable, or null when
// CMake is missing (the Rust executables are still staged).
function buildImgui() {
  const cmake = findCmake();
  if (!cmake) {
    console.warn('CMake not found (PATH or Visual Studio): skipping the C++ client llmquota-imgui.');
    return null;
  }
  const source = path.join(repoRoot, 'cpp');
  const build = path.join(source, 'build', 'release');
  const steps = [
    ['-S', source, '-B', build, '-DCMAKE_BUILD_TYPE=Release', '-DLLMQUOTA_IMGUI_TESTS=OFF'],
    ['--build', build, '--config', 'Release', '--parallel', '--target', 'llmquota-imgui'],
  ];
  for (const args of steps) {
    const run = spawnSync(cmake, args, { cwd: repoRoot, stdio: 'inherit', env });
    if (run.error || run.status !== 0) {
      console.error(`cmake ${args.join(' ')} failed${run.error ? `: ${run.error.message}` : ''}`);
      process.exit(run.status || 1);
    }
  }
  // Multi-config generators (Visual Studio, Xcode) put it under Release/.
  const exe = [path.join(build, 'Release', 'llmquota-imgui' + ext), path.join(build, 'llmquota-imgui' + ext)].find((p) => fs.existsSync(p));
  if (!exe) {
    console.error(`llmquota-imgui${ext} not found under ${build}`);
    process.exit(1);
  }
  return exe;
}

// blood from PATH, %LOCALAPPDATA%\Programs\Blood\bin (Windows), or ~/.blood/bin.
function findBlood() {
  const exeName = process.platform === 'win32' ? 'blood.exe' : 'blood';
  if (spawnSync('blood', ['--version'], { stdio: 'ignore' }).status === 0) return 'blood';
  const candidates = process.platform === 'win32'
    ? [
        process.env.LOCALAPPDATA && path.join(process.env.LOCALAPPDATA, 'Programs', 'Blood', 'bin', exeName),
        path.join(os.homedir(), '.blood', 'bin', exeName),
      ]
    : [
        path.join(os.homedir(), '.blood', 'bin', exeName),
        path.join(os.homedir(), '.local', 'blood', exeName),
      ];
  return candidates.find((p) => p && fs.existsSync(p)) ?? null;
}

// On Windows, locate Visual Studio's bundled LLVM x64 bin directory for clang.exe + lld-link.exe.
function findVsLlvmBin() {
  if (process.platform !== 'win32') return null;
  const vswhere = path.join(process.env['ProgramFiles(x86)'] ?? 'C:\\Program Files (x86)', 'Microsoft Visual Studio', 'Installer', 'vswhere.exe');
  if (!fs.existsSync(vswhere)) return null;
  const found = spawnSync(vswhere, ['-latest', '-products', '*', '-property', 'installationPath'], { encoding: 'utf8' });
  const vs = found.status === 0 ? found.stdout.trim() : '';
  const dir = vs && path.join(vs, 'VC', 'Tools', 'Llvm', 'x64', 'bin');
  return dir && fs.existsSync(path.join(dir, 'clang.exe')) ? dir : null;
}

// Build blood/ into bin/llmquota-blood(.exe); skips gracefully if blood is not installed.
function buildBlood() {
  const blood = findBlood();
  if (!blood) {
    console.warn('blood not found (PATH or standard install dir): skipping the Blood client llmquota-blood.');
    return null;
  }
  const source = path.join(repoRoot, 'blood');
  const outExe = path.join(binDir, 'llmquota-blood' + ext);
  const bloodEnv = { ...env };
  const llvmBin = findVsLlvmBin();
  if (llvmBin) {
    bloodEnv.PATH = `${llvmBin}${path.delimiter}${bloodEnv.PATH ?? ''}`;
    if (!bloodEnv.BLOOD_CC) bloodEnv.BLOOD_CC = path.join(llvmBin, 'clang.exe');
  }
  const run = spawnSync(blood, ['build', 'llmquota_blood.main', '-o', outExe], {
    cwd: source,
    stdio: 'inherit',
    env: bloodEnv,
  });
  if (run.error || run.status !== 0) {
    console.error(`blood build failed${run.error ? `: ${run.error.message}` : ''}`);
    process.exit(run.status || 1);
  }
  console.log(`Release binary staged at bin/llmquota-blood${ext}`);
  return null;
}
