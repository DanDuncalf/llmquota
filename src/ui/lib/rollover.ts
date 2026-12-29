// =============================================================================
// Rollover coordination — at most one hover rollover open at a time
// =============================================================================
// Sparkline graph popups and compact-row hover cards live in separate components
// and portals. Claiming a rollover immediately closes every other open one, so
// two rollovers never stack on screen. Pure and DOM-free for unit tests.
// =============================================================================

const open = new Map<string, () => void>();

export function claimRollover(id: string, close: () => void): void {
  for (const [otherId, closeOther] of [...open]) {
    if (otherId !== id) {
      open.delete(otherId);
      closeOther();
    }
  }
  open.set(id, close);
}

export function releaseRollover(id: string): void {
  open.delete(id);
}
