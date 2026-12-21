// =============================================================================
// Product branding
// =============================================================================
// The wordmark is Threadbull (threadbull.com); the CLI/MCP command stays
// `llmquota`. The version comes from package.json — the one place to bump it.
// =============================================================================

import pkg from '../package.json';

export const APP_TITLE = 'LLMQuota';
export const APP_NAME = 'Threadbull';
export const APP_VERSION: string = pkg.version;
export const APP_VERSION_LABEL = `v${APP_VERSION}`;
