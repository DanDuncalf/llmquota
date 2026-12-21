#!/usr/bin/env node
// =============================================================================
// Lean service launcher for the deployed Windows dashboard
// =============================================================================
// Replaces the old `npm run dev` → concurrently → 3× npm → cmd → tsx/vite
// wrapper chain (22 processes) with three direct Node children:
//
//   node --import tsx src/scraper/index.ts   scraper daemon (state.json + pulse)
//   node --import tsx src/server/index.ts    Express API (:8787)
//   node node_modules/vite/bin/vite.js       Vite dev UI (:5173)
//
// Everything is logged to data/service.log (prefixed per child), matching the
// old run-service.cmd output. If any child exits, the others are stopped and
// the launcher exits non-zero so the scheduled task's restart policy can revive
// the pair. No watch mode: edit server/scraper code and restart the task (Vite
// still hot-reloads the UI).
// =============================================================================

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '..');
process.chdir(ROOT);

const DATA_DIR = path.join(ROOT, 'data');
fs.mkdirSync(DATA_DIR, { recursive: true });
const LOG_PATH = path.join(DATA_DIR, 'service.log');

const log = (line) => {
  try {
    fs.appendFileSync(LOG_PATH, `${line}\n`);
  } catch {
    /* logging must never kill the service */
  }
};

const stamp = () => {
  const d = new Date();
  const pad = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(
    d.getHours(),
  )}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
};

function portServed(port = 8787) {
  return new Promise((resolve) => {
    const sock = net.connect({ host: '127.0.0.1', port });
    let done = false;
    const finish = (v) => {
      if (done) return;
      done = true;
      sock.destroy();
      resolve(v);
    };
    sock.setTimeout(1500, () => finish(false));
    sock.once('connect', () => finish(true));
    sock.once('error', () => finish(false));
  });
}

if (await portServed()) {
  log(`[${stamp()}] :8787 is already served — leaving it alone`);
  process.exit(0);
}

const NODE = process.execPath;
const entry = (rel) => path.join(ROOT, rel);

const DEFS = [
  { name: 'SCRAPER', args: ['--import', 'tsx', entry('src/scraper/index.ts')] },
  { name: 'SERVER', args: ['--import', 'tsx', entry('src/server/index.ts')] },
  { name: 'UI', args: [entry('node_modules/vite/bin/vite.js')] },
];

const children = new Map();
const pending = new Map();
let shuttingDown = false;

function writePrefixed(name, chunk) {
  let buf = (pending.get(name) ?? '') + chunk.toString();
  for (;;) {
    const idx = buf.indexOf('\n');
    if (idx < 0) break;
    const line = buf.slice(0, idx).replace(/\r$/, '');
    buf = buf.slice(idx + 1);
    log(`[${name}] ${line}`);
  }
  pending.set(name, buf);
}

function stopAll(code) {
  if (shuttingDown) return;
  shuttingDown = true;
  const kids = [...children.values()];
  if (kids.length === 0) {
    process.exit(code);
    return;
  }
  let remaining = kids.length;
  const finish = () => {
    if (--remaining <= 0) process.exit(code);
  };
  for (const child of kids) {
    child.once('exit', finish);
    try {
      child.kill();
    } catch {
      finish();
    }
  }
  // Hard stop if a child ignores the polite kill.
  setTimeout(() => {
    for (const child of kids) {
      try {
        child.kill('SIGKILL');
      } catch {
        /* already gone */
      }
    }
    process.exit(code);
  }, 3000).unref();
}

function start(def) {
  const child = spawn(NODE, def.args, {
    cwd: ROOT,
    env: process.env,
    stdio: ['ignore', 'pipe', 'pipe'],
    windowsHide: true,
  });
  children.set(def.name, child);
  child.stdout.on('data', (d) => writePrefixed(def.name, d));
  child.stderr.on('data', (d) => writePrefixed(def.name, d));
  child.on('error', (err) => {
    log(`[${stamp()}] ${def.name} failed to start: ${err.message}`);
    stopAll(1);
  });
  child.on('exit', (code, signal) => {
    if (shuttingDown) return;
    log(`[${stamp()}] ${def.name} exited (code=${code ?? 'null'}, signal=${signal ?? 'none'})`);
    stopAll(1);
  });
}

process.on('SIGINT', () => stopAll(0));
process.on('SIGTERM', () => stopAll(0));

log('');
log(`[${stamp()}] starting quota dashboard (scraper + API + UI; lean launcher)`);
for (const def of DEFS) start(def);
