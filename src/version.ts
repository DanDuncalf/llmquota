// =============================================================================
// Product branding
// =============================================================================
// LLMQuota is the app (package name `llmquota`, CLI command `llmquota`).
// Threadbull (threadbull.com) is the company — the dashboard logo and footer
// link stay Threadbull's, with a "by Threadbull" subtitle under the wordmark.
// The version comes from package.json — the one place to bump it.
// =============================================================================

import pkg from '../package.json';

export const APP_TITLE = 'LLMQuota';
export const APP_NAME = 'LLMQuota';
/** The company behind the app — used only next to the logo. */
export const APP_VENDOR = 'Threadbull';
export const APP_VERSION: string = pkg.version;
export const APP_VERSION_LABEL = `v${APP_VERSION}`;
