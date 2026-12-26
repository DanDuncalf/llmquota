// Parity seam: send every fetch to the replay server.
// Loaded with `node --import <this file>`. When PARITY_UPSTREAM is set
// (e.g. http://127.0.0.1:41234), `fetch(url, init)` goes to
// `${PARITY_UPSTREAM}/<scheme>/<host><path><search>` with the same init, so
// the replay server can answer from a cassette keyed by the original URL.
// Callers still see their original URL in errors because only the wire
// target changes. No-op when the variable is unset.
const base = process.env.PARITY_UPSTREAM;
if (base) {
  const realFetch = globalThis.fetch;
  globalThis.fetch = (input, init) => {
    const original = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    const u = new URL(original);
    const target = `${base}/${u.protocol.slice(0, -1)}/${u.host}${u.pathname}${u.search}`;
    if (typeof input === 'string' || input instanceof URL) return realFetch(target, init);
    return realFetch(new Request(target, input), init);
  };
}
