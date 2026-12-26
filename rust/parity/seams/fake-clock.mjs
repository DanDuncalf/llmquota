// Parity seam: freeze the wall clock for the TypeScript oracle.
// Loaded with `node --import <this file>`. When PARITY_CLOCK_FILE is set,
// `Date.now()` and `new Date()` return the integer milliseconds stored in that
// file, re-read on every call so the harness can advance time between
// requests. Explicit `new Date(x)` is untouched. No-op when the variable is
// unset, so the shipped server is never affected.
import fs from 'node:fs';

const file = process.env.PARITY_CLOCK_FILE;
if (file) {
  const RealDate = globalThis.Date;
  const now = () => Number(fs.readFileSync(file, 'utf8').trim());
  class FakeDate extends RealDate {
    constructor(...args) {
      if (args.length === 0) super(now());
      else super(...args);
    }
    static now() {
      return now();
    }
  }
  globalThis.Date = FakeDate;
}
