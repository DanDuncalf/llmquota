// =============================================================================
// Shared summary row predicates
// =============================================================================
// The JSON summary (server buildResponse) and the plain-text report count the
// same rows. They must agree, so the predicates live here once.
// =============================================================================

import { isMetered } from './windows.js';
import type { NormalizedQuotaBucket } from '../types/quota.js';

export const isCriticalRow = (b: NormalizedQuotaBucket): boolean =>
  !b.unavailable && b.waste_risk === 'CRITICAL';

export const isHighRow = (b: NormalizedQuotaBucket): boolean =>
  !b.unavailable && b.waste_risk === 'HIGH';

/** A metered row that actually reported something (not unavailable). */
export const isUsableMeteredRow = (b: NormalizedQuotaBucket): boolean =>
  !b.unavailable && isMetered(b);
