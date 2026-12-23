#!/usr/bin/env node
// =============================================================================
// llmquota — command line query for LLMQuota
// =============================================================================
//   llmquota                       every active card's vendor, human-readable
//   llmquota claude                one company, human-readable text (default)
//   llmquota kimi-for-coding       whichever provider serves a model
//   llmquota openai --json         machine-readable JSON instead of text
//   llmquota openai --refresh      force a fresh scrape first
//
// Exit codes: 0 ok, 1 error, 2 bad usage.
// =============================================================================

import { loadState, attachLoaded } from './source.js';
import { queryState, listState } from './normalize.js';
import { meteredHeadline } from '../lib/metered.js';
import { isMetered } from '../lib/windows.js';
import { formatCredits, formatUsd } from '../lib/format.js';
import { unavailableReason } from '../lib/status.js';
import type { AgentSort, ListPayload, NormalizedWindow, QueryPayload } from './normalize.js';

interface Options {
  list: boolean;
  text: boolean;
  refresh: boolean | undefined;
  models: boolean;
  sort: AgentSort;
  help: boolean;
  words: string[];
}

function parseSort(value: string | undefined): AgentSort {
  if (value === 'default' || value === 'available' || value === 'underutilized' || value === 'expiring') return value;
  console.error(`unknown sort: ${value ?? ''} (use default, available, underutilized or expiring)`);
  process.exit(2);
}

function parseArgs(argv: string[]): Options {
  const opts: Options = {
    list: false,
    // Text is the default; `--json` opts machine callers back into JSON.
    text: true,
    refresh: undefined,
    models: true,
    sort: 'default',
    help: false,
    words: [],
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--sort') {
      opts.sort = parseSort(argv[++i]);
      continue;
    }
    if (arg.startsWith('--sort=')) {
      opts.sort = parseSort(arg.slice('--sort='.length));
      continue;
    }
    switch (arg) {
      case '--list':
      case '-l':
      case '--all':
        opts.list = true;
        break;
      case '--text':
      case '--plain':
        opts.text = true;
        break;
      case '--json':
        opts.text = false;
        break;
      case '--refresh':
        opts.refresh = true;
        break;
      case '--no-refresh':
        opts.refresh = false;
        break;
      case '--no-models':
        opts.models = false;
        break;
      case '--help':
      case '-h':
        opts.help = true;
        break;
      default:
        if (arg.startsWith('-')) {
          console.error(`unknown flag: ${arg}`);
          process.exit(2);
        }
        opts.words.push(arg);
    }
  }
  return opts;
}

function pctLine(label: string, w: NormalizedWindow): string {
  const padded = label.padEnd(14);
  if (w.info_only) {
    if (!w.available) return `  ${padded}  UNAVAILABLE — ${unavailableReason(w, 'unknown')}`;
    if (w.remaining_count != null) {
      return `  ${padded}  ${w.remaining_count} ${w.count_unit ?? 'remaining'}`;
    }
    return `  ${padded}  ${w.notes ?? w.limit_label ?? 'informational'}`;
  }
  if (w.kind === 'metered') {
    if (!w.available) return `  ${padded}  UNAVAILABLE — ${unavailableReason(w, 'unknown')}`;
    const m = meteredHeadline({
      balanceUsd: w.dollars_left,
      credits: w.credits_left,
      spendUsd: w.dollars_spent,
    });
    if (m.kind === 'balance') return `  ${padded}  ${formatUsd(m.value)} left`;
    if (m.kind === 'credits') return `  ${padded}  ${formatCredits(m.value)} credits`;
    if (m.kind === 'spend') {
      return `  ${padded}  ${formatUsd(m.value)} spent (${w.spend_period ?? 'current period'})`;
    }
    return `  ${padded}  ${w.limit_label ?? w.notes ?? 'metered'}`;
  }
  if (!w.available) return `  ${padded}  UNAVAILABLE — ${unavailableReason(w, 'unknown')}`;
  return (
    `  ${padded}  used ${String(w.used_pct).padStart(5)}%` +
    `  left ${String(w.remaining_pct).padStart(5)}%` +
    `  resets in ${w.reset_in}`
  );
}

function renderText(payload: QueryPayload | ListPayload, listMode: boolean): string {
  const lines: string[] = [];
  const age = payload.data.age ?? 'unknown';
  lines.push(`LLM utilization — snapshot ${age} old` + (payload.data.stale ? ' (STALE)' : ''));
  if ('query' in payload && payload.query) {
    lines.push(`query: ${payload.query} (matched by ${payload.matched_by ?? 'nothing'})`);
  }
  lines.push('');

  for (const p of payload.providers) {
    lines.push(`${p.display_name} (${p.company})  [${p.status}]`);
    const rows: string[] = [];
    if (p.five_hour) rows.push(pctLine('5h session', p.five_hour));
    if (p.weekly) rows.push(pctLine('weekly', p.weekly));
    for (const w of p.windows) {
      if (w === p.five_hour || w === p.weekly) continue;
      rows.push(pctLine(w.label, w));
    }
    for (const row of rows) lines.push(row);
    const anyWindowUnavailable = [p.five_hour, p.weekly, ...p.windows].some(
      (w) => w != null && !w.available,
    );
    if (p.unavailable_reason && !anyWindowUnavailable) {
      lines.push(`  UNAVAILABLE — ${p.unavailable_reason}`);
    }
    if (!listMode && p.models.length) {
      lines.push('  models (24h tokens):');
      for (const m of p.models) {
        // Query payloads carry per-window tallies; list payloads carry h24_*.
        const t = 'tokens' in m ? m.tokens?.h24 : null;
        const total = 'h24_total' in m ? m.h24_total : (t?.total ?? 0);
        const reqs = 'h24_requests' in m ? m.h24_requests : (t?.requests ?? 0);
        lines.push(`    ${m.model.padEnd(34)} ${String(total).padStart(12)}  ${reqs} reqs`);
      }
    }
    lines.push('');
  }

  if (payload.providers.length === 0) {
    lines.push('no matches');
    for (const w of payload.warnings) lines.push(`  ${w}`);
    lines.push('');
  }

  if (payload.recommended_next) {
    const r = payload.recommended_next;
    lines.push(
      isMetered(r)
        ? `next: ${r.display_name} ${r.window} — metered fallback`
        : `next: ${r.display_name} ${r.window} — ${r.remaining_pct}% left, resets in ${r.reset_in}`,
    );
  }
  for (const w of payload.warnings) lines.push(`warning: ${w}`);
  return lines.join('\n').trimEnd();
}

async function main(): Promise<void> {
  const opts = parseArgs(process.argv.slice(2));

  if (opts.help) {
    console.log(
      [
        'usage: llmquota [company|model] [--json] [--refresh|--no-refresh] [--no-models]',
        '                [--sort default|available|underutilized|expiring]',
        '       llmquota --list [--sort default|available|underutilized|expiring]',
        '',
        'With no query, llmquota lists every vendor that has an active card.',
        'Output is human-readable text by default; --json prints the full payload.',
        '',
        'examples:',
        '  llmquota',
        '  llmquota claude',
        '  llmquota gpt-6.1-sol',
        '  llmquota kimi --json',
        '  llmquota --list --refresh --json',
        '  llmquota --list --sort available       # most remaining plan capacity first',
        '  llmquota --list --sort underutilized   # lowest burn vs. elapsed window first',
        '  llmquota --list --sort expiring        # window clock nearly out, ≥10% free left first',
        '',
        'env:',
        '  LLMQUOTA_STATE              explicit state.json path',
        '  LLMQUOTA_API                dashboard API base (default http://127.0.0.1:8787)',
        '  LLMQUOTA_AUTO_REFRESH       set 0 to disable implicit scrapes',
        '  LLMQUOTA_MAX_AGE_SEC        staleness threshold for auto-refresh (default 300)',
        '  LLMQUOTA_REFRESH_TIMEOUT_MS hard limit for a one-shot scrape (default 90000)',
      ].join('\n'),
    );
    return;
  }

  const query = opts.words.join(' ').trim();
  // No query means "show me everything": every provider that has an active
  // (shown) card. --list is still accepted as an explicit spelling of that.
  const listMode = opts.list || !query;

  const loaded = await loadState({ refresh: opts.refresh });
  const payload = listMode
    ? listState(loaded.state, { sort: opts.sort })
    : queryState(loaded.state, query, { includeModels: opts.models, sort: opts.sort });

  attachLoaded(payload, loaded);

  process.stdout.write(
    opts.text ? `${renderText(payload, listMode)}\n` : `${JSON.stringify(payload, null, 2)}\n`,
  );
  if (loaded.refresh_error && opts.refresh === true) process.exitCode = 1;
}

main().catch((err: unknown) => {
  console.error(`llmquota: ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
});
