#!/usr/bin/env node
// =============================================================================
// MCP server — threadbull (llmquota CLI)
// =============================================================================
// stdio MCP server exposing the local multi-LLM quota snapshot to any agent.
//
// Tools:
//   get_quota(query)   — by company name, model name, or account
//   list_quota()       — every active-card provider, compact
//
// Data comes from this checkout's state file/API; a one-shot scrape is run when
// the snapshot is older than LLMQUOTA_MAX_AGE_SEC (default 300s).
// =============================================================================

import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { z } from 'zod';
import { loadState, attachLoaded } from './source.js';
import { queryState, listState } from './normalize.js';
import { APP_NAME, APP_VERSION } from '../version.js';
import type { ListPayload, QueryPayload } from './normalize.js';
import type { LoadedState } from './source.js';
import { providers } from './providers.js';
import { CONFIG } from './config.js';

type Payload = QueryPayload | ListPayload;

/** A few company-name examples ("label/alias/…") derived from the card registry. */
function companyExamples(max = 6): string {
  const out: string[] = [];
  for (const p of providers()) {
    if (out.length >= max) break;
    const names = [p.label.toLowerCase()];
    for (const a of p.aliases) {
      const v = a.toLowerCase();
      if (!names.includes(v) && v.length <= 12 && !v.includes(' ')) names.push(v);
      if (names.length >= 3) break;
    }
    out.push(names.join('/'));
  }
  return out.join(', ');
}

/** A few example model names from providers that advertise a catalog. */
function modelExamples(max = 3): string {
  const names: string[] = [];
  for (const p of providers()) {
    for (const m of p.catalog ?? []) {
      if (names.length >= max) break;
      names.push(m);
    }
    if (names.length >= max) break;
  }
  return names.map((n) => `"${n}"`).join(', ');
}

const server = new McpServer({
  name: APP_NAME.toLowerCase(),
  version: APP_VERSION,
});

function finish(payload: Payload, loaded: LoadedState) {
  attachLoaded(payload, loaded);
  return {
    content: [{ type: 'text' as const, text: JSON.stringify(payload, null, 2) }],
  };
}

function failure(err: unknown) {
  return {
    content: [
      {
        type: 'text' as const,
        text: JSON.stringify(
          {
            ok: false,
            error: err instanceof Error ? err.message : String(err),
            hint:
              `Check that the llmquota checkout exists and has node_modules installed, and, for fresh data, that the dashboard is running on ${CONFIG.apiBase}.`,
          },
          null,
          2,
        ),
      },
    ],
    isError: true,
  };
}

server.registerTool(
  'get_quota',
  {
    title: 'Get LLM quota',
    description:
      'Check how much LLM capacity or credit is left before starting (or continuing) a task. ' +
      `Query by company name (${companyExamples()}), ` +
      `by model name (e.g. ${modelExamples()}), ` +
      'or by account email/local-part (e.g. "you@example.com") for the multi-account Agy harness. ' +
      'Returns JSON containing dollars_left (prepaid USD) and credits_left (ChatGPT usage credits), ' +
      'five_hour and weekly windows (used_pct, remaining_pct, resets_at, reset_in), per-model token ' +
      'usage, and which provider/window should be used next. ' +
      'Pass sort="available" for most remaining plan capacity first, or ' +
      'sort="underutilized" for lowest burn vs. elapsed window time first.',
    inputSchema: {
      query: z
        .string()
        .min(1)
        .describe(
          `Company (${companyExamples()}), model (${modelExamples()}), or account email/local-part ("you@example.com").`,
        ),
      refresh: z
        .boolean()
        .optional()
        .describe(
          'Force a fresh scrape from the providers before answering. Default: automatic when the snapshot is older than 5 minutes.',
        ),
      include_models: z
        .boolean()
        .optional()
        .describe('Include per-model 1h/5h/24h token usage (default true).'),
      sort: z
        .enum(['default', 'available', 'underutilized'])
        .optional()
        .describe(
          'Provider order: default (card order), available (most remaining plan capacity first), or underutilized (lowest burn vs. elapsed window first). Metered/exhausted then unavailable go last.',
        ),
    },
    annotations: { readOnlyHint: true, openWorldHint: true },
  },
  async ({ query, refresh, include_models, sort }) => {
    try {
      const loaded = await loadState({ refresh });
      const payload = queryState(loaded.state, query, {
        includeModels: include_models !== false,
        sort,
      });
      return finish(payload, loaded);
    } catch (err) {
      return failure(err);
    }
  },
);

server.registerTool(
  'list_quota',
  {
    title: 'List LLM quota',
    description:
      'List every provider that has an active (shown) card, with its remaining 5-hour/weekly quota and prepaid dollar balance. ' +
      'Gemini via the Agy harness appears once per linked Google account. ' +
      'Use when you do not know which provider, account, or model name to ask for. ' +
      'Pass sort="available" for most remaining plan capacity first, or ' +
      'sort="underutilized" for lowest burn vs. elapsed window time first.',
    inputSchema: {
      refresh: z
        .boolean()
        .optional()
        .describe('Force a fresh scrape before answering (default: auto when stale).'),
      sort: z
        .enum(['default', 'available', 'underutilized'])
        .optional()
        .describe(
          'Provider order: default (card order), available (most remaining plan capacity first), or underutilized (lowest burn vs. elapsed window first). Metered/exhausted then unavailable go last.',
        ),
    },
    annotations: { readOnlyHint: true, openWorldHint: true },
  },
  async ({ refresh, sort }) => {
    try {
      const loaded = await loadState({ refresh });
      return finish(listState(loaded.state, { sort }), loaded);
    } catch (err) {
      return failure(err);
    }
  },
);

const transport = new StdioServerTransport();
await server.connect(transport);

// Log to stderr only — stdout is the MCP channel.
console.error('[llmquota] MCP server ready (stdio)');
