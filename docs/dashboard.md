# Dashboard UI

What the dashboard shows and how to read it, plus the shared window/routing
rules mirrored by the server, CLI and native client. A native Rust/egui desktop
client implements the same semantics (see [`../rust/egui/README.md`](../rust/egui/README.md)).
For the product overview and documentation index, see [`../README.md`](../README.md).

## 1. Status panels that name providers

Both the JSON summary and the text renderer derive their groups from one place:
`summarize` in `rust/core/src/rules.rs`. Hidden (`shown: false`) cards are
excluded from the dashboard grid, scraper collection, mock generation, summary
counts, text renderer and `cards_without_data` (they still appear in
`GET /api/cards` and the Cards view).

Each status lists **which providers** are behind it — not just a count:

```
PROVIDERS    Claude, ChatGPT, Antigravity, Kimi, MiniMax, DeepInfra, DeepSeek, Qwen
CRITICAL     ChatGPT
HIGH         Kimi
COOLDOWN     —
PAID BACKUP  —
METERED      DeepInfra, DeepSeek
UNAVAILABLE  Claude, MiniMax, Qwen
```

The panels are **disjoint by provider** where it matters: `UNAVAILABLE` only
names providers with no usable window at all. A provider is `AVAILABLE` only
when at least one account has at least **10% free** headroom in every declared
cap *kind* — Claude's 5h and weekly caps stack, so a drained 5h session blocks it
even while the weekly row still shows room, while Antigravity's per-pool weeklies
are independent and one routable pool is enough. The `Next pick` line uses the
same rule: it never recommends a window with under 10% free or one whose
sibling cap is exhausted. A cooled-down plan is still
available only through a **funded, enabled backup** (extra usage, credits or a
booster wallet), and those providers are also listed in `PAID BACKUP` so it is
clear that using them costs money. With the backup off or empty they stay in
`COOLDOWN` only.

## 2. One card per subscription, one row per quota window

```
CLAUDE  (anthropic)                          [UNAVAILABLE]
  plan windows    UNAVAILABLE  no Claude credential — set CLAUDE_SESSION_KEY …

CHATGPT  (openai)                                    [CRITICAL]
  5h session      CRITICAL     0.0% [----------]   5h 0m   Plus plan · 3 banked resets  ★ NEXT
  Weekly          MODERATE     0.0% [----------]   7d 0h   Plus plan
  usage-limit resets: 3 available
    Full reset (Weekly + 5 hr)     expires 2026-10-22 (in 3d 2h)
    Full reset (Weekly + 5 hr)     expires 2026-10-29 (in 10d 0h)
    Full reset (Weekly + 5 hr)     expires 2026-11-06 (in 18d 3h)

ANTIGRAVITY · you@example.com  (gemini)                        [MODERATE]
  Gemini · Weekly   MODERATE   16.8% [##--------]  6d 22h  Antigravity Starter Quota  ★ NEXT
  Claude · Weekly   MODERATE    1.1% [----------]  6d 23h  Antigravity Starter Quota

ANTIGRAVITY · second@example.com  (gemini)                    [MODERATE]
  Claude · Weekly   MODERATE    0.0% [----------]  7d 0h   Antigravity Starter Quota
  Gemini · Weekly   MODERATE    0.0% [----------]  7d 0h   Antigravity Starter Quota

KIMI  (moonshot)                                     [HIGH]
  5h session      HIGH        45.1% [#####-----]   1h 24m  Kimi Code Plan
  Weekly          MODERATE    17.7% [##--------]   2d 22h  Kimi Code Plan
  backup balance  METERED     $487.30 balance · $1,000.00 reserved · $5.13 used 2026-10

DEEPINFRA  (deepinfra)                               [METERED]
  balance & spend METERED     $3.18 prepaid credits
                              spent 2026.11 · $1.75 · month to date

DEEPSEEK  (deepseek)                                 [METERED]
  metered balance METERED     $20.02 balance
                              Pay-as-you-go · prepaid
```

The card footer shows the company logo + name and links to the company's own
`website` (falling back to the console `url` when no website is declared). The
header chip and the `open console ↗` link still open the usage console.

### Header token pulse

Where the old quota-window count chip used to sit, each card header shows a small
**stacked token-rate sparkline** over the last **15 minutes** (60 buckets of 15
seconds, sampled locally from the local agent transcripts — no provider API
calls). Each card's **☰** pane has a *Graph view* list (and Settings →
THIS DEVICE the default) to show **15 min**, **1
hour**, **8 hours**, **24 hours** or a *Custom* length from 5 minutes to 24
hours: the scraper retains 24h of pulse events and attaches the longer ranges
to each provider as pre-aggregated `views` on coarser grids (1 min / 8 min / 24
min buckets, still 60 bars). A custom length is drawn from the shortest of
those grids that covers it, keeping its newest bars (2 hours shows the last 15
bars of the 8-hour grid). Three disjoint stacks are drawn from the bottom up:
**output** (orange, including reasoning where reported), **uncached input** (sky
blue, fresh input + cache writes), and **cached input** on top (bluish green,
`cache_read`). Colors are the Okabe–Ito colorblind-safe palette. Idle buckets
draw no bar; the plot background follows the theme's surface color (dark in
dark theme, light in light theme — never hardcoded black). Bar **elevation** is
linear total tokens/s relative to the peak
bucket in the selected window, while each bar's three **segments** split that
height by square-root weight (with a minimum visible segment) so the tiny
output/uncached shares stay visible. Only one rollover is open at a time:
opening a sparkline graph closes any open row hover card or other sparkline
graph, and opening a row hover card closes any open sparkline graph. Hover or
focus opens a larger graph with a
dynamic **tokens/s y-axis** (quarter gridlines up to the window peak), **time
ticks** across the range (every 5 minutes for 15 min, quarters for longer
views, with faint vertical gridlines at the interior ticks), the peak/current
tokens/s, window totals per stack, and a per-model breakdown. Apps/browser tabs
that do not write local transcripts (e.g. Claude Desktop web chat) are not
visible to this graph. Log sources and tracker rules: [`usage.md`](usage.md).

Quota windows are still the rows in the card body; the header count is gone so
the two concepts are not conflated.

### Refresh rate

The card's refresh cadence (dashboard polling **and** pulse sampling) is stored
in seconds in `data/settings.json` and defaults to **20s**. Options are 10s,
20s, 1 min, 2 min and 5 min. Each card's **☰** opens a small pane with a
*Name* box (see Account names below) and three drop-down lists, *Refresh
rate*, *Graph view* and *Alert at*. Each list offers **Default (global)**, the
presets and **Custom…**, which opens a small pop-up that states the valid range: refresh 10 to 300 seconds
(the 10 s floor protects the provider APIs, and 5 minutes is the smart-quiet
cadence), graph view 5 to 1,440 minutes (the 24 hours of history kept) and
alert 1 to 100 % used. A value applies when it is picked, or with Set (or
Enter) in the pop-up, after which the list reads *Custom (value)*; the pane stays open, and its Refresh, Hide, Edit and
Delete buttons sit at the bottom. The **Settings** button in the toolbar
(slider icon) opens a pane built the same way, each list with its label beside
it: *Reload data* at the top; then THIS DEVICE with the theme buttons
(System, Light, Dark), *Card style*, *Graph view*, *Always on top* (desktop
clients) and *Hide unavailable cards*; then SERVER · *name* with *Refresh
rate*, *Alert at*, *Smart quiet*, *Alerts enabled*, *Alert when provider
unavailable*, *System notification* and SERVER LOGS (the presets and
**Custom…**, same limits as the card pane); then *Servers…* and *Remote
access…*, which open dialogs, the version line and **OK**, which closes the
pane (changes are saved as you make them; the card pane has **OK** too). Picks
apply at once and keep the pane open. See [Settings: this device or the
server](#settings-this-device-or-the-server) for where each one is kept.

The graph range (default **15 min**, any whole number of seconds from 300 to
86,400, per card from the card's **☰** → *Graph view* list) is this device's:
see the next section. Both panes share `HamburgerMenu`, which renders in a
portal so the card's `overflow-hidden` cannot clip them.

### Settings: this device or the server

Everything about how a window looks is kept on the device that shows it, and
any link, read-only included, may change it. Everything about what the server
does is kept on the server, shared by every device that uses it.

| Kept on this device | Kept on the server |
|---|---|
| Theme, card style (bars or dials), list or cards, sort and the custom card order (per server), hide unavailable cards, graph view (default and per card), always on top, window size and position (desktop clients), the server list | Refresh rate (default and per card), smart quiet, alerts (on or off, the threshold default and per card, unavailable alerts, system notification), logs, account names, refresh now, hide or show a card, editing a card's links |

Desktop clients keep theirs in their prefs file (`native-egui-ui.json`,
`native-imgui-ui.json` in this computer's data folder); the web page keeps its
in the browser (`localStorage`, per server address). The graph ranges used to
be server settings (`view_seconds`, `card_views` in `data/settings.json`): a
device shows the server's values until its first change, which copies them in,
and from then on only its own. The server still accepts the old fields.

With a **read-only link** the server's settings still show, greyed out, under a
line that says they belong to the server (Settings, the card's ☰ pane and the
Cards table). An **admin link** may change them, but never the keys, the LAN
switch or which cards exist. Adding, detecting and deleting cards happen only
on the server's own computer.

### Account names

Two cards for one provider differ only by account (Antigravity keys its cards
by the Google email). The *Name* box in a card's **☰** pane gives the account a
short alias, like *Work* or *Personal*, of up to 40 characters. The alias shows
in place of the account in the compact row (`Antigravity · Work`) and on the
card, with the account in the hover text. It is stored per card and account in
`settings.json` (`account_aliases`, `""` for a card with no account), so all
three clients show it; the account stays the key. Clearing the box removes it.

**Smart quiet** is on by default: when a card's local token pulse has had no
movement for 5 minutes it temporarily drops to a 5-minute refresh cadence
(shown as *quiet* in the card menu and hover graph). Any new token movement —
detected on the next check — returns it to its configured rate, and pressing
**Refresh** on the card resets it immediately to the configured rate. Every
shown card gets an idle `usage_pulse` entry on daemon start (and when a card is
newly shown) so refresh scheduling and smart-quiet work before any tokens —
but `PulseSparkline` renders **no graph at all** when the selected range has
zero tokens, leaving the header width to the provider name.

Each visible card is polled on its own schedule (`GET /api/quota-state?provider=<id>`),
so a slow or quiet card does not hold back the others. Polling and the header
refresh button only reload what the daemon has already written to `state.json`
(the header button's tooltip says *Reload displayed data*). To re-poll a single
provider immediately, use **☰ → Refresh** on that card — it calls
`POST /api/cards/<id>/refresh` with `force: true`, bypassing provider freshness
caches (such as Claude's 5-minute cache) while still honoring active 429/auth
backoffs. If the refresh still serves cached data, an amber banner explains why
and when the next retry is due.

Weekly rows use the same `% used` and reset line as other plan windows (no
separate "Weekly limit remaining" line; remaining is `100 - used_pct`).

Status is said once. The card's lead status chip sits directly under the
provider name (on metered cards too, as METERED STANDBY), and each window's own
status shows as the color of its bar (red cooldown, amber high priority,
orange high, green active, slate low, blue metered, gray unavailable) and in
its hover text. The title bar shows one `updated 21s ago` time (when the
scraper last wrote `state.json`). A card whose oldest reading is cached or
5 minutes old adds that age, in amber, beside its status chip; fresh cards
show no age.

A card whose only row is a balance shows no row heading (no "balance & spend"
or "metered balance"), and every prepaid dollar amount is labeled BALANCE.

When a billing date is known, the card header adds a line such as
`⟳ renews Dec 8 · monthly · in 10d` (provider-reported or declared on the card).
Cards without a date show nothing; the date is set with **☰ → Edit** — see
[`cards.md#renewal--billing-dates`](cards.md#renewal--billing-dates).

## 3. Per-model token usage + full model catalog

Inside each card: a `model × 1h / 5h / 24h` table of the models used in the
last 24 hours (and a monthly total where the provider reports one). A card
with no traffic in 24 hours and no monthly total shows no token section, and
models with no traffic are not listed. The table's token counts keep three
significant digits (`170M`, `1.21M`) so narrow columns never run together.

```
KIMI  (6 models · from provider API)
  model                              1h         5h         24h  reqs(24h)
  kimi-code/kimi-for-coding      23.30M     30.75M      32.41M  213
  kimi-code/k3                        —          —        202k  4
```

Status pills: ⚡ HIGH PRIORITY · 🟧 HIGH · 🟢 ACTIVE · 🟦 LOW · 🔴 COOLDOWN ·
🪙 METERED STANDBY · ⚠️ UNAVAILABLE. The clients draw these icons themselves
(the coin and others are missing from some fonts). The best window is marked
**★ NEXT**, and the card that holds it gets a gold ring.

Where the numbers come from: [`usage.md`](usage.md).

## 4. Every provider links to its own console

Each card's provider badge is a link that opens the provider's usage/console
page in a new tab, and there's an explicit **open console ↗** link in the card
footer. The target is
the card's `url` field — edit the card in the Cards view (saved to
`data/cards/`) or the shipped default in `config/cards/<id>.json` — one line
each to change:

| Provider | Opens |
|---|---|
| Claude | `claude.ai/settings/usage` |
| ChatGPT | `chatgpt.com` |
| Gemini | `antigravity.google.com/remote` |
| Kimi | `kimi.ai/settings/subscription?tab=quota` |
| MiniMax | `platform.minimax.io` |
| DeepInfra | `deepinfra.com/dash/usage` |
| DeepSeek | `platform.deepseek.com/usage` |
| Qwen | `modelstudio.console.alibabacloud.com` |

## Waste Risk Score

```
Waste Score = (100 - used_pct) / max(1, hours_until_reset)
```

| Condition | Risk | Priority (`PRIORITY` in `src/lib/status.ts`) |
|---|---|---|
| unavailable (no credential / no plan / error) | NONE | 999 (`EXHAUSTED`) |
| `info_only` (handled in `enrichBucket()` before `classifyRisk`) | NONE | 1000 (`INFO_ONLY`) |
| `used_pct >= 99` | NONE | 999 (`EXHAUSTED`) |
| `tier_type == 'metered'` (non-`info_only`) | NONE | 99 (`METERED_FALLBACK`) |
| `capacity.reset_unknown === true` | NONE | 50 (`UNKNOWN_RESET`, `waste_score` 0) |
| `hours_until_reset < 24` **and** `used_pct < 40` | CRITICAL | 1 (`CRITICAL`) |
| `hours_until_reset < 48` **and** `used_pct < 60` | HIGH | 5 (`HIGH`) |
| `used_pct >= 80` | LOW | 20 (`LOW`) |
| otherwise | MODERATE | 10 (`MODERATE`) |

Sorted by `routing_priority` ascending, `waste_score` descending; ★ NEXT is the
top of that list, skipping exhausted windows and requiring **≥10% free in every
cap kind** of the same account. The rules live in `classify_risk` in
`rust/scrapers/src/calculator.rs`.

`classifyRisk()` is per-window, so the scraper applies one more step before
writing the snapshot: `gateBlockedPlanWindows()` in `src/lib/availability.ts`.
If an account has no window with ≥10% free in some cap kind (e.g. Kimi's weekly
cap is 100% used), **all** of its plan windows become `NONE` / priority `999` —
cooled down — even if one bar still shows 0% used. That is why such a window is
not listed as CRITICAL and never becomes the next pick. Metered backup rows are
never gated. Priority `999` therefore does not imply `used_pct >= 99`.

## Window semantics and shared routing rules

These rules are canonical here and shared by the web UI, server summary/text,
CLI agent layer and native client — import the named helpers, never re-implement
them locally:

- **`info_only` buckets are not quota capacity.** Scrapers emit remaining-only
  counts, spend-only totals or local runtime status with `infoBucket()`
  (top-level `info_only: true` on the bucket). They carry
  `BucketStatus` `'info'` (`INFO` chip via `statusMeta` in `src/ui/lib/meta.ts`),
  never a percent bar — `WindowRow` (and text `rowFor`) renders
  `balance_count` + `balance_unit_label` (or `notes`) — and get `waste_risk:
  'NONE'` and `routing_priority: 1000` from `enrichBucket()`. They are excluded
  from `isPlanRow`, `nextPickEligible`, `usableBackup`, summary status groups,
  threshold alerts and never win `gateBlockedPlanWindows()` cooldowns. Only
  `providerAvailability` reports `'info'`, and only when a card has solely
  non-unavailable info rows; `accountHasHeadroom(card, rows)` is `false` for a
  pure info-only set. Rolling-window `infoBucket` rows omit `resets_at`.
- **Unknown reset times use `capacity.reset_unknown: true`, never bare zero
  seconds.** `reset_in_seconds: 0` on a plan row means "resets now" to
  `classifyRisk`. When real `used_pct` is known but no trustworthy reset
  timestamp exists (e.g. Trae CN aggregate credits), set `reset_unknown: true`
  (UI/text/CLI render `unknown`).
- **Hidden rows use `isSuppressedWindow()`.** A 0%-used `five_hour` row behind
  a fully spent weekly cap is dropped from display — and `isSuppressedWindow()`
  (`src/lib/windows.ts`) must also gate the API summary and text renderer so
  "Cooldown N" always matches the rows on screen. Never duplicate its
  condition inline.
- **Shared predicates and rankings.** The server, scrapers and CLI use one Rust
  copy (`rust/core/src/rules.rs`, the CLI rankings in `rust/core/src/agent.rs`,
  `enrich` / `classify_risk` in `rust/scrapers/src/calculator.rs`); the web UI
  uses one TypeScript copy (`providerAvailability`, `isSuppressedWindow`,
  `pickTopRecommendation` + `nextPickEligible`, `accountHasHeadroom`,
  `rankAvailability` / `compareAvailability`, `rankUtilization` /
  `compareUtilization` and `rankExpiring` / `compareExpiring` in `src/lib/`).
  Change both together: local copies are how CLI and web drifted apart before.
- **Metered eligibility in `next_pick`.** On accounts with plan windows, a
  metered row is `next_pick`-eligible only via `usableBackup`
  (`capacity.backup_enabled === true` and funded); pure meter-only accounts keep
  non-unavailable metered rows eligible. Paid wallet `backup_enabled` flags are
  set per provider (e.g. Kimi booster, ChatGPT credits, funded OpenRouter pool
  and `claude-backup` only when extra usage is on — see each provider's
  `docs/setup.md` section for currency units like Kimi micro-cents vs bonus
  cents, ChatGPT credits and prepaid wallets).
- **Pool order.** Antigravity Claude pool rows sort after Gemini pool rows
  (`poolOrderRank` in `src/lib/windows.ts`, mirrored by `pool_order_rank` in
  `rust/egui/src/model.rs`).

## Card order (drag & drop)

Cards can be dragged into any arrangement; that arrangement becomes the
**custom** order and is remembered in `localStorage`
(`quota-dashboard.card-order.v1`, mode in `quota-dashboard.card-sort.v1`,
direction in `quota-dashboard.card-sort-reversed.v1`; native clients store
`sort_reversed` in their UI prefs JSON).

The standalone **Sort order** button in the dashboard toolbar (outside Settings)
selects between **Name**, **Availability**, **Utilization**, **Expiring**, and
**Custom**, with an adjacent dual **▲▼** button that reverses the active order
(the active direction triangle is solid filled, the inactive triangle is
outlined; unavailable cards stay at the bottom; dragging a card into custom
order resets reversal). Custom appears once you have dragged a card; reversing
works in Custom mode too. A drag always switches to and updates custom mode, and
positions are computed from what's on screen, so you can drag while in any mode
and the result is still "put it where I dropped it".

### Most available (plan capacity)

Plan quotas are reported as percentages, not token counts, so the honest
comparable metric is the **remaining % of the highest-level plan window**
(monthly over weekly over 5h) — the share of the period's budget still unused.
For multi-pool cards (Antigravity weeklies), the most free usable pool wins.
Cards whose plan is gated/blocked count as exhausted; meter-only cards are
ranked next by largest balance; unavailable cards are last. No token number is
fabricated because providers do not expose plan token caps.

### Most underutilized (pace-adjusted)

Raw used% is misleading because a weekly cap that is almost over matters more
than a fresh one. This sort ranks cards by how far **behind the window clock**
their highest-level plan bar is on the same scale:

```
gap = elapsed% of window - used%
elapsed% = 1 - reset_in_seconds / (window_hours * 3600)
```

- **Highest-level bar** = the longest plan window on the card (monthly over
  weekly over 5h). If a card has several pools at that level (Antigravity's
  Gemini/Claude weeklies), the most underutilized usable pool is the card's
  score.
- **Example:** weekly on Claude is 35% used with half the week gone → `50 - 35
  = +15`. ChatGPT weekly is 20% used with only 3% gone → `3 - 20 = -17`. Claude
  sorts first even though its raw used% is higher.
- **Last:** metered-balance cards (highest balance first), then cards whose
  highest-level plan bar is fully used (≥99%) or whose account is gated, then
  unavailable cards.
- When a window has no declared/reported duration (dynamic card), the score
  falls back to raw free capacity (`100 - used%`).

The elapsed marker on each bar shows the same comparison visually: fill behind
the marker = underutilized. Use this sort (or the CLI `--sort
underutilized`) before a reset to spend capacity that would otherwise expire
unused; see [`agent.md#card-sort-modes`](agent.md#card-sort-modes).

### Use it or lose it (expiring capacity)

Ranks cards by **window clock position**: how little of each window's own time
is left, while real headroom still remains to use before the reset wipes it.

```
elapsed%  = (1 - reset_in_seconds / (hours × 3600)) × 100   # 0–100, clamped
timeLeft% = 100 - elapsed%                                  # least first
```

`hours` is the declared window length (or the reported `limit_window_hours`).
A window is a candidate only when it is a plan row with known reset and
duration, **at least 10% free** (`MIN_FREE_PCT` — "unless almost nothing is
left"), under 99% used and not gated (priority 999). Metered, `info_only`,
unavailable and `reset_unknown` rows never qualify.

- **All usable plan windows** on the card compete (not just the longest, unlike
  Most underutilized). The card's score is its best window's `elapsed%`.
- Tie-breaks: least time left (highest `elapsed%`), then most free %, then the
  shorter absolute countdown. Cards tie on score, then on free %.
- **Tiers:** usable plan -> metered by balance -> exhausted (low headroom
  <10% free, unknown-reset/duration or gated plan rows; most remaining % first)
  -> unavailable (including info-only cards) last.
- Example: Claude weekly at 90% used with 11h19m left of 168h (~6.7% time left,
  10% free) beats Antigravity's 5h bar at 3.1% used with 4h12m left (~84% time
  left). Kimi's monthly bar (31.7% used, ~92.6% of the month
  still ahead) scores only ~7 on its own — usage is ahead of its clock and
  nothing is about to lapse — so it does not drive Kimi's card; Kimi's card
  score comes from its weekly bar (~73% free, ~89% of the week elapsed ≈ 89),
  placing Kimi between Claude and Antigravity. Most underutilized instead compares `elapsed% - used%` on
  the longest window only.
- CLI: `--sort expiring`. The `--json` shape is unchanged.

- Drag from anywhere on a card; starting on a link/button or on a scroll box
  that genuinely overflows keeps the native click/scroll behaviour.
- Keys are `provider:account`, so the two Antigravity accounts reorder
  independently.
- Providers added after you saved an order appear at the end (alphabetically)
  until you drag them into place.

## Dials

Settings → **Card style** picks how the full cards show each window: **Bars**
(the default: a bar with % used and the reset countdown) or **Dials**. With
Dials, every percent window that has a reading becomes a gauge; balances,
notes, informational and unavailable windows keep their rows, and each run of
gauges wraps as many to a line as fit, centred. With Dials the cards are 30%
wider (273 minimum instead of 210, `CARD_MIN_W`), so two dials sit side by
side. The compact list and its hover
card always use bars. The choice is kept per client (web: localStorage
`quota-dashboard.card-style.v1`; egui and C++: `card_style` in their prefs
file).

One gauge, in CSS px (points in the native clients), the same in all three
clients (`src/ui/lib/dial.ts`, `rust/egui/src/model.rs` `dial`,
`cpp/src/core/dial.hpp`):

| Part | Spec |
|---|---|
| Cell | 116 wide, 126 high: the window's name (12 px, zinc-200; amber with ★ for the next pick) in the top 18, then the 104 box |
| Arc | radius 40, width 8, from 135° (lower left) clockwise 270° to the lower right; track surface-700 at 50% |
| Fill | from the start, the share of the window **used** (as the bars show it), in the status bar color's light stop |
| Ticks | 46 lines from radius 47 to 51, zinc-600, evenly over the arc |
| Alert mark | a 2 px amber (#F59E0B) needle from just outside the arc (radius 40 + 6) in to radius 14 (MARK_IN), drawn under the digits, at the card's alert threshold (its own, else the global one), drawn only while alerts are on |
| Centre | "22%" (22 px mono semibold, zinc-100) 4 above the centre, "used" (11 px, zinc-400) 14 below |
| Reset | "reset in 2h 5m" (or "reset unknown"), 11 px zinc-500, 44 below the centre, in the arc's opening |

Hovering a gauge shows the window's % used and left, its status and what the
window means.

## Compact list, card layout and theme

The **web page** always shows the full cards: its toolbar has no list switch
(the compact list's code stays, behind `COMPACT_VIEW` in `Dashboard.tsx`). The
desktop clients (egui and the C++ client) open as the compact list described
here.

Hovering the LLMQuota mark in the toolbar animates it the way the mark does on
threadbull.com: the thread starts knotted in a loop around the line and
untangles over 0.9 s while the line turns into a gentle wave, which flattens
again when the pointer leaves (`src/ui/lib/logo.ts`; egui and C++ draw the same
paths).

The desktop clients open as a **compact list**: one row per card with the
provider's logo (the same site favicon as the card footer; a letter tile when
the site has none), its name (★ marks the next pick), the token sparkline with
its hover graph, and two numbers: the **5h** session and the **wk** weekly cap
(else **mo** monthly, else **day**), or, for a card without plan windows, its
metered headline (balance, else credits, else spend). Cards whose windows are
pools of one length (Antigravity) show their first two, tagged by the word
where their labels differ (`Pro`, `Flash`). Used % turns amber from 70% and
red from 90%. Hovering the **provider name** opens the full card in its own small
window beside the list, like a tooltip that may reach past the window's edge;
one card shows at a time (and while one is up its row's native `title` tooltips
are suppressed so a browser tooltip never stacks over it), and it has no
company / open console line, because
clicking a row's logo opens that provider's console in the browser. Clicking and
dragging anywhere else on the row (outside the logo, provider name and active
sparkline) reorders rows vertically with a dimmed source row, an insertion line,
and a floating ghost preview. The
window takes exactly the list's height (it grows while the Settings pane is
open), and the list and the full cards each keep their own window size
(`list_width`, `cards_width`, `cards_height` in the prefs file). The rules
live in `src/ui/lib/compactRow.ts`; the egui and C++ clients mirror them.

The toolbar holds the logo, the **expand** button (list ↔ the grid of narrow
cards, auto-filled at a ~210px minimum, where drag-and-drop ordering lives)
and **Settings**; the full cards add **Cards**, and the Cards view swaps it
for **Dashboard**.
Cards with no usable window sit at the bottom, greyed out, or leave the list
with *Hide unavailable cards*. The status panels, next-pick banner and legend
are gone from the UI (the JSON summary and text report keep them).

**Theme** (Settings → *Theme*): **System** (default), **Light** or **Dark**.
Every Tailwind palette is routed through CSS variables
(`tailwind.config.js`); `html.light` swaps each shade for its mirror
(100 ↔ 900, 300 ↔ 700), so the same classes draw both themes.

**Always on top** (Settings → *Always on top*, desktop windows only): in egui
and the C++ client, **In the small list** (default) keeps the window above
other windows while it shows the compact list, **Always** in both views,
**Off** never (prefs `on_top`: `list`, `always` or `off`). In a browser tab
Always on top is hidden, since a page cannot float its tab.

The layout, theme, hide and always-on-top choices persist in `localStorage`
(`quota-dashboard.layout.v1`, `quota-dashboard.theme.v1`,
`quota-dashboard.hide-unavailable.v1`, `quota-dashboard.on-top.v1`).
