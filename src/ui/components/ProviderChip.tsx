// =============================================================================
// ProviderChip — a card's palette badge, linked to its console when one exists
// =============================================================================
// The same "render the palette badge, and wrap it in an <a> when the spec has
// a console URL" pattern appears in the dashboard summary, the card header and
// the card list. Keeping it here means the badge, its link, and its tooltip
// can't drift between those three spots.
// =============================================================================

import { paletteOf } from '../lib/meta.js';
import type { CardLike } from '../lib/specs.js';

interface Props {
  spec: CardLike;
  /** Extra classes appended to the chip (e.g. `!px-1.5 !py-0 text-[10px]`). */
  className?: string;
  /** Show the ↗ open-in-new-tab arrow after the label. */
  arrow?: boolean;
  /** Host for the link tooltip / aria-label (the card header includes it). */
  host?: string;
  /** Render as a plain badge — no link, no tooltip (the card list's identity chip). */
  plain?: boolean;
}

export function ProviderChip({ spec, className = '', arrow, host, plain }: Props) {
  const chip = `chip ${paletteOf(spec.palette).badge}${className ? ` ${className}` : ''}`;

  if (plain) {
    return <span className={chip}>{spec.label}</span>;
  }

  if (spec.url) {
    const title = host
      ? `Open ${spec.label} — ${host}`
      : `Open ${spec.label} console in a new tab`;
    return (
      <a
        href={spec.url}
        target="_blank"
        rel="noopener noreferrer"
        title={title}
        aria-label={host ? `Open ${spec.label} console in a new tab (${host})` : undefined}
        className={`${chip} hover:brightness-125 focus:outline-none focus:ring-2 focus:ring-white/30 transition`}
      >
        {spec.label}
        {arrow && (
          <span aria-hidden className="ml-1 opacity-60">
            ↗
          </span>
        )}
      </a>
    );
  }

  return (
    <span className={chip} title={spec.notes}>
      {spec.label}
    </span>
  );
}
