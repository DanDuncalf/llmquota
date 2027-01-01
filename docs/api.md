# HTTP API

`llmquotad`'s HTTP server on `:8787` (`rust/server`, a byte-compatible copy of
the original Express server) serves the dashboard UI (built `dist-ui/`),
the text report and the JSON API. For the product overview and documentation
index, see [`../README.md`](../README.md).

## Security model

Local tool, no login: on this computer the adversary is a malicious web page
in your browser, so the API layers defenses instead of accounts.

- **No CORS headers** — cross-origin pages can't read any response (SOP).
- **Host guard** — a request from this computer whose `Host` is not this
  server (i.e. a DNS-rebinding attack) gets 403 before routing.
- **Writes need a token** — `PUT`/`POST`/`DELETE` routes require
  `Authorization: Bearer <token>` with the per-install token in
  `data/api-token` (created on first server boot). The dashboard UI fetches it
  from `GET /api/session`; same-origin loopback pages only. Mutations also
  reject a non-loopback `Origin` header.
- **Reads are open on this computer** — `GET` routes need no token, so `curl`
  and the agent layer keep working.
- `POST /api/cards/:id/refresh` is additionally rate-limited (10 s per card,
  30/min overall → HTTP 429 with `Retry-After`).

### Other devices (LAN mode)

A request is from this computer when its peer is a loopback address and it
carries no `Forwarded`, `X-Forwarded-For` or `Via` header. Anything else is
another device:

- While LAN mode is off, every answer is `403 lan_off`.
- The page and its static files need no key (they hold no data).
- Every `/api/*` call needs `X-LLMQuota-Key: <key>`. A valid key replaces the
  Host guard. Keys are never accepted in a URL path or query.
- **Read-only key**: `GET` only. **Admin key**: also `PUT /api/settings`,
  `POST /api/cards/:id/refresh` and `PUT /api/cards/:id` for an existing card,
  with no write token, behind the same-origin `Origin` check.
- Never from another device, whatever the key: `GET /api/session`, `GET /api/discover`,
  `POST /api/cards/select`, a new card, `DELETE /api/cards/:id`, `PUT /api/access`,
  `POST /api/access/reset` (`403 owner_only`).
- Ten wrong keys from one address in a minute block it (`429
  too_many_attempts` with `Retry-After`, 60 s doubling to 15 min); a valid key
  always passes.
- With HTTPS on, plain HTTP from another device gets `400 tls_required`.

Refusals have the body
`{ "ok": false, "error": "<code>", "errors": ["<message>"], "server": "llmquota", "api": 1 }`:

| Status | `error` | Meaning |
|---|---|---|
| 401 | `key_required` | no `X-LLMQuota-Key` |
| 401 | `key_invalid` | not this server's key (it may have been reset) |
| 403 | `lan_off` | LAN mode is off on this server |
| 403 | `read_only` | a write with the read-only key |
| 403 | `owner_only` | only on the server's own machine |
| 429 | `too_many_attempts` | too many wrong keys from this address |
| 400 | `tls_required` | HTTPS is on: use the `https://` link |

## Query it from the terminal (curl)

```bash
curl -s http://127.0.0.1:8787/api/summary                 # full grouped report
curl -s 'http://127.0.0.1:8787/api/summary?color=1'       # with ANSI color
curl -s 'http://127.0.0.1:8787/api/quota-state?format=text'
curl -s http://127.0.0.1:8787/api/quota-state | jq '.summary'
curl -s http://127.0.0.1:8787/api/quota-state | jq '.state.provider_models[] | {provider, usage}'
curl -s http://127.0.0.1:8787/api/summary | tail -3       # "what should I use next?"
```

Mutations from scripts add the token header:

```bash
curl -s -X PUT -H "Authorization: Bearer $(cat data/api-token)" \
     -H 'Content-Type: application/json' -d '{"smart_quiet": true}' \
     http://127.0.0.1:8787/api/settings
```

`Accept: text/plain` (without `application/json`) also returns the text report, so
plain `curl` works with no query param. Browser `fetch` keeps getting JSON.
`format=text|txt|plain` forces text, `format=json` forces JSON; `color=1` adds
ANSI color.

## Endpoints

| Endpoint | Returns |
|---|---|
| `GET /` | the dashboard UI (built `dist-ui/`; `npm run ui:build` refreshes it) |
| `GET /api/session` | `{ token }` — the per-install write token for the UI (this computer only) |
| `GET /api/access` | this computer: `{ local: true, lan, tls, fp, port, addresses, read: { key, created_at, env, links }, admin: {…} }`; another device: `{ local: false, role }` (`read` or `admin`) |
| `PUT /api/access` | `{ lan?: bool, tls?: bool }`; returns the same as `GET`; this computer only, **token** |
| `POST /api/access/reset` | `{ key: "read" \| "admin" }`: a new key, the old one stops at once (409 when it is set by the environment); this computer only, **token** |
| `GET /api/summary` | text report (grouped by risk, ends with the recommended next window) |
| `GET /api/quota-state` | `{ state, summary, cards, card_errors, pulse_settings, alerts }` (text when requested); `?provider=<id>` returns only that card's `state` slice (summary still covers the full snapshot) |
| `GET /api/health` | `ok`, snapshot timestamp, bucket/provider/model/card counts, `card_errors`, `orphan_providers`, `cards_without_data`, `cards_hidden`, `card_dirs`; `shutting_down: true` (only present during graceful shutdown) |
| `GET /api/cards` | `{ cards, errors, dirs, writable_dir }` |
| `PUT /api/cards/:id` | create/update a card (id in the path wins; zod-validated; **token**) |
| `DELETE /api/cards/:id` | remove a **user** card's JSON file; shipped cards return 409 (hide with `shown: false`); **token** |
| `POST /api/cards/:id/refresh` | force-scrape one card (`force: true`, bypassing per-scraper freshness caches such as Claude's 5-minute cache while still honoring provider rate-limit backoffs), merge its buckets into `state.json`; returns `{ ok, buckets, cached, message?, errors }`; also resets smart-quiet for that card; **token**, rate-limited |
| `GET /api/cards/:id/logo` | the card's site logo as a PNG (Google's favicon service for its `website`, else `url`, host; cached in memory a day, misses ten minutes), for the native clients, which have no ICO decoder; 404 `{ ok: false, errors }` when there is none |
| `GET /api/discover` | read-only local provider detection: `{ ok, needs_onboarding, detected: [{ id, confidence, reason, has_scraper, shown }] }`; checks credential presence, env var names, local config dirs, recent logs, and loopback ports (never returns secrets, emails, or paths; this computer only) |
| `POST /api/cards/select` | `{ shown?: string[], dismiss_only?: bool }` — batch-writes `shown` overrides to `<data>/cards/` and marks onboarding complete (`<data>/onboarding-done`); this computer only, **token** |
| `GET /api/settings` | `{ settings: { refresh_seconds, view_seconds, smart_quiet, cards, card_views, alerts, account_aliases }, schedule }` |
| `PUT /api/settings` | patch `refresh_seconds`, `view_seconds`, `smart_quiet`, `cards` (`{ id: seconds \| null }`), `card_views` (`{ id: view_seconds \| null }`; `view_seconds` is 300–86400), `account_aliases` (`{ id: { account: alias \| null } }`, account `""` for a card with none, alias up to 40 characters, trimmed; null or blank clears) and/or `alerts` (`{ enabled?, used_pct_threshold? (1–100), notify_unavailable?, toast?, cards: { id: % \| null } }` — per-card alert threshold, null clears to global); **token**. The clients now keep the graph range themselves (docs/dashboard.md, "Settings: this device or the server"); `view_seconds` and `card_views` stay for older clients |

Routes marked **token** require `Authorization: Bearer <data/api-token>` and
a loopback (or absent) `Origin` — see [Security model](#security-model).

## Alerts

`alerts` in the quota-state response is the **active alert set**, derived on
every read from the snapshot + alert settings (never stored in
`data/state.json`). The single derivation is `computeActiveAlerts()` in
`src/lib/alerts.ts` — dashboard, daemon and agent layer must all call it rather
than re-implementing. Two
kinds: `threshold` (a plan window's `used_pct` reached its threshold — per-card
override ?? `alerts.used_pct_threshold`; `info_only` rows never fire) and
`unavailable` (a shown provider
has no usable window). Notifications fire **only on state change** via
`planAlertNotifications` (stateful `data/alerts.json`; never throws out of the
daemon tick): the first
observation (no `data/alerts.json`) arms the current set silently — a card
that was already unavailable never toasts just because the daemon started —
and after that each alert notifies once on arrival, re-arming only after it
clears. Standing alerts are always visible in this `alerts` array (surfaced
by the CLI and any client of `/api/quota-state`). Channels for a notifying
alert: the service log always, plus
a system notification from the open dashboard tab (Web Notification API) when
`alerts.toast` is on — the daemon itself only logs; the dashboard UI
edge-detects arrivals from `alerts[]` client-side with `diffAlertArrivals` and a
localStorage fired set. Configuration
lives in `data/settings.json` under `alerts` and is patchable via
`PUT /api/settings` (see above) or the dashboard's ☰ menus.

`pulse_settings.schedule[cardId]` reports `{ configured_seconds, effective_seconds, quiet }`
computed from the global default, per-card override and smart-quiet rules. The
UI uses it to poll each card with `GET /api/quota-state?provider=<id>` on its own
cadence. Settings are stored in `data/settings.json` (seconds internally; refresh
accepts any whole number 10–300, the UI offers 10/20/60/120/300; the graph
view accepts 900 / 3600 / 28800 / 86400 — 15 min / 1 h / 8 h / 24 h).

If `state.json` is missing or invalid, `/api/quota-state` and the text routes
return HTTP 503 with a "is the scraper running?" message.

## Card API

Updates always go to the writable directory — `data/cards/` by default, i.e. the
last entry of `CARD_DIRS` — never back into the shipped `config/cards/` JSON.
Editing a shipped card therefore creates a user override with the same id, which
wins on the next load. `DELETE` only removes user cards; shipped cards return
HTTP 409 and must be hidden with `shown: false` instead. Writes are atomic
(`tmp` + `rename`). The card editor in the UI uses these endpoints — see
[`cards.md`](cards.md#managing-cards-in-the-ui).

`POST /api/cards/:id/refresh` merges **buckets only** — usage tables and model
catalogs refresh on the next full daemon tick, and `generated_at` keeps the
daemon's tick time. It is rejected with HTTP 409 when the snapshot is mock data.
When a provider still serves cached data (e.g. Claude's active 429/auth backoff
or a fetch failure falling back to last-good data), `cached` is `true` and
`message` explains why and when the next retry is due; on a fresh fetch
`cached` is `false` and `message` is omitted.
