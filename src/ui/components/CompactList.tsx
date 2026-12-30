// =============================================================================
// CompactList — the dashboard as one small row per card
// =============================================================================
// Each row: the provider's logo and name, the token sparkline (its own hover
// chart), then the 5h + weekly/monthly used % or the metered balance
// (src/ui/lib/compactRow.ts). Hovering or focusing the rest of a row opens the
// full ProviderCard beside it, in a body portal so a tiny window can still
// show it (it overlaps the list when there is no room at the side).
// =============================================================================

import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { createPortal } from 'react-dom';
import type { NormalizedQuotaBucket, ProviderModels, UsagePulseProvider } from '../../types/quota.js';
import { isNextPick } from '../../lib/recommend.js';
import { formatPulseRefresh } from '../../lib/pulse.js';
import { unavailableReason } from '../../lib/status.js';
import { rowSummary } from '../lib/compactRow.js';
import { claimRollover, releaseRollover } from '../lib/rollover.js';
import type { RowTone } from '../lib/compactRow.js';
import type { CardLike } from '../lib/specs.js';
import { PulseSparkline } from './PulseSparkline.js';
import { ProviderLogo } from './ProviderCard.js';
import type { CardRefreshInfo, CardViewInfo } from './ProviderCard.js';

export interface CompactRowData {
  key: string;
  spec: CardLike;
  account?: string;
  /** Display name for the account (set in the card's ☰ pane). */
  alias?: string;
  buckets: NormalizedQuotaBucket[];
  models?: ProviderModels;
  pulse?: UsagePulseProvider;
  refresh?: CardRefreshInfo;
  view?: CardViewInfo;
  /** The full card shown on hover. */
  card: ReactNode;
}

const TONE_CLS: Record<RowTone, string> = {
  normal: 'text-zinc-100',
  warn: 'text-amber-300',
  danger: 'text-red-400',
  money: 'text-blue-300',
  muted: 'text-zinc-500',
};

const CARD_W = 264;
const OPEN_MS = 120;
const CLOSE_MS = 180;

/** Letter tile for a card with no site logo. */
function LetterTile({ label }: { label: string }) {
  return (
    <span
      aria-hidden
      className="flex h-4 w-4 shrink-0 items-center justify-center rounded-[4px] bg-surface-600 text-[9px] font-bold text-zinc-200"
    >
      {label.charAt(0).toUpperCase()}
    </span>
  );
}

export function CompactList({
  rows,
  topRecommendation,
  onMove,
}: {
  rows: CompactRowData[];
  topRecommendation?: NormalizedQuotaBucket;
  onMove?: (sourceKey: string, targetKey: string) => void;
}) {
  const [hover, setHover] = useState<{ key: string; rect: DOMRect } | null>(null);
  const [dragKey, setDragKey] = useState<string | null>(null);
  const [overKey, setOverKey] = useState<string | null>(null);
  const dragKeyRef = useRef<string | null>(null);
  const rolloverId = useId();
  const openTimer = useRef<number | undefined>(undefined);
  const closeTimer = useRef<number | undefined>(undefined);

  const clearTimers = () => {
    window.clearTimeout(openTimer.current);
    window.clearTimeout(closeTimer.current);
  };
  useEffect(() => () => {
    clearTimers();
    releaseRollover(rolloverId);
  }, [rolloverId]);

  const closeNow = useCallback(() => {
    window.clearTimeout(openTimer.current);
    window.clearTimeout(closeTimer.current);
    releaseRollover(rolloverId);
    setHover(null);
  }, [rolloverId]);

  const openFor = useCallback((key: string, el: HTMLElement, delay = OPEN_MS) => {
    window.clearTimeout(closeTimer.current);
    window.clearTimeout(openTimer.current);
    openTimer.current = window.setTimeout(() => {
      claimRollover(rolloverId, () => setHover(null));
      setHover({ key, rect: el.getBoundingClientRect() });
    }, delay);
  }, [rolloverId]);

  const closeSoon = useCallback(() => {
    window.clearTimeout(openTimer.current);
    window.clearTimeout(closeTimer.current);
    closeTimer.current = window.setTimeout(() => {
      // A card's ☰ menu lives in its own portal: keep the card while it is open.
      if (document.querySelector('[role="menu"]')) return;
      releaseRollover(rolloverId);
      setHover(null);
    }, CLOSE_MS);
  }, [rolloverId]);

  // Close on Escape, and on a click outside both the list and the card (the
  // ☰ menu case above leaves the card up until then).
  useEffect(() => {
    if (!hover) return;
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && closeNow();
    const onDown = (e: PointerEvent) => {
      const t = e.target as HTMLElement;
      if (t.closest('[data-compact-card], [data-compact-row], [role="menu"]')) return;
      closeNow();
    };
    window.addEventListener('keydown', onKey);
    document.addEventListener('pointerdown', onDown);
    return () => {
      window.removeEventListener('keydown', onKey);
      document.removeEventListener('pointerdown', onDown);
    };
  }, [hover, closeNow]);

  const handleDragStart = useCallback((key: string) => {
    closeNow();
    dragKeyRef.current = key;
    setDragKey(key);
  }, [closeNow]);

  const handleDragEnd = useCallback(() => {
    dragKeyRef.current = null;
    setDragKey(null);
    setOverKey(null);
  }, []);

  const handleDragOver = useCallback((key: string) => {
    setOverKey((prev) => (prev === key ? prev : key));
  }, []);

  const handleDrop = useCallback((targetKey: string) => {
    const sourceKey = dragKeyRef.current;
    dragKeyRef.current = null;
    setDragKey(null);
    setOverKey(null);
    if (!sourceKey || sourceKey === targetKey || !onMove) return;
    onMove(sourceKey, targetKey);
  }, [onMove]);

  const active = hover && !dragKey ? rows.find((r) => r.key === hover.key) : undefined;

  return (
    <>
      <ul className="mt-2 animate-fade-in overflow-hidden rounded-lg border border-surface-700/70 bg-surface-850">
        {rows.map((row) => (
          <Row
            key={row.key}
            row={row}
            topRecommendation={topRecommendation}
            highlighted={hover?.key === row.key}
            draggable={Boolean(onMove)}
            dragging={dragKey === row.key}
            dragActive={dragKey !== null}
            dropTarget={overKey === row.key && dragKey !== row.key}
            onOpen={openFor}
            onClose={closeSoon}
            onDragStart={handleDragStart}
            onDragEnd={handleDragEnd}
            onDragOver={handleDragOver}
            onDrop={handleDrop}
          />
        ))}
      </ul>
      {active && hover && (
        <HoverCard
          anchor={hover.rect}
          onEnter={() => window.clearTimeout(closeTimer.current)}
          onLeave={closeSoon}
        >
          {active.card}
        </HoverCard>
      )}
    </>
  );
}

function Row({
  row,
  topRecommendation,
  highlighted,
  draggable,
  dragging,
  dragActive,
  dropTarget,
  onOpen,
  onClose,
  onDragStart,
  onDragEnd,
  onDragOver,
  onDrop,
}: {
  row: CompactRowData;
  topRecommendation?: NormalizedQuotaBucket;
  highlighted: boolean;
  draggable: boolean;
  dragging: boolean;
  dragActive: boolean;
  dropTarget: boolean;
  onOpen: (key: string, el: HTMLElement, delay?: number) => void;
  onClose: () => void;
  onDragStart: (key: string) => void;
  onDragEnd: () => void;
  onDragOver: (key: string) => void;
  onDrop: (key: string) => void;
}) {
  const { spec, account, alias, buckets } = row;
  const shownAccount = alias ?? account;
  const summary = rowSummary(spec, buckets);
  const next = buckets.some((b) => isNextPick(b, topRecommendation));
  const name = shownAccount ? `${spec.label} · ${shownAccount}` : spec.label;
  const reason = summary.unavailable
    ? (buckets.length === 0 ? 'waiting for the scraper' : unavailableReason(buckets[0]) ?? 'unavailable')
    : undefined;

  // The full-card rollover only triggers on the provider name itself.
  const onPointerMove = (e: React.PointerEvent<HTMLLIElement>) => {
    if (dragActive) {
      onClose();
      return;
    }
    const target = e.target as HTMLElement;
    if (target.closest('[data-compact-name]')) {
      if (!highlighted) onOpen(row.key, e.currentTarget);
    } else {
      onClose();
    }
  };

  return (
    <li
      data-compact-row
      draggable={draggable}
      tabIndex={0}
      aria-label={`${name}: show the full card`}
      onPointerMove={onPointerMove}
      onPointerLeave={onClose}
      onFocus={(e) => e.target === e.currentTarget && onOpen(row.key, e.currentTarget, 0)}
      onBlur={onClose}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest('[data-compact-name]')) {
          onOpen(row.key, e.currentTarget, 0);
        }
      }}
      onDragStart={(e) => {
        const target = e.target as HTMLElement;
        if (target.closest('[data-compact-name], [data-pulse], a')) {
          e.preventDefault();
          return;
        }
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', row.key);
        onDragStart(row.key);
      }}
      onDragEnd={onDragEnd}
      onDragOver={(e) => {
        if (!draggable) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
        onDragOver(row.key);
      }}
      onDrop={(e) => {
        if (!draggable) return;
        e.preventDefault();
        onDrop(row.key);
      }}
      className={`flex h-8 items-center gap-2 border-t border-surface-700/60 px-2.5 first:border-t-0 outline-none transition-colors focus-visible:bg-surface-800 ${
        dropTarget ? 'bg-surface-800/80 ring-1 ring-inset ring-amber-300/60' : highlighted ? 'bg-surface-800' : ''
      } ${dragging ? 'opacity-35' : summary.unavailable ? 'opacity-60' : ''} ${
        draggable ? 'cursor-grab active:cursor-grabbing' : ''
      }`}
    >
      <ProviderLogo
        spec={spec}
        href={spec.website ?? spec.url}
        className="h-4 w-4"
        fallback={<LetterTile label={spec.label} />}
      />
      <span className="min-w-0 flex-1 truncate text-[12px] text-zinc-200">
        <span
          data-compact-name
          className="inline-block max-w-full cursor-pointer truncate align-middle"
          title={highlighted ? undefined : alias && account ? `${name} (${account})` : name}
        >
          {spec.label}
          {shownAccount && (
            <span className={alias ? 'text-zinc-300' : 'text-zinc-500'}> · {shownAccount}</span>
          )}
          {next && (
            <span className="ml-1 text-[10px] text-amber-300" title={highlighted ? undefined : 'Next pick'}>
              ★
            </span>
          )}
        </span>
      </span>
      <span data-pulse className="flex w-[72px] shrink-0 justify-center">
        <PulseSparkline
          pulse={row.pulse}
          models={row.models}
          viewSeconds={row.view?.effectiveSeconds}
          refreshNote={
            row.refresh
              ? `${row.refresh.quiet ? 'quiet · every' : 'refreshing every'} ${formatPulseRefresh(row.refresh.effectiveSeconds)}`
              : undefined
          }
        />
      </span>
      <span className="flex min-w-[104px] shrink-0 items-baseline justify-end gap-2 font-mono text-[12px] tabular-nums">
        {summary.values.length > 0 ? (
          summary.values.map((v, i) => (
            <span key={i} title={highlighted ? undefined : v.title} className="whitespace-nowrap">
              {v.tag && <span className="mr-0.5 text-[10px] text-zinc-500">{v.tag}</span>}
              <span className={TONE_CLS[v.tone]}>{v.text}</span>
            </span>
          ))
        ) : (
          <span className="truncate font-sans text-[11px] text-zinc-500" title={highlighted ? undefined : reason}>
            {summary.unavailable ? 'unavailable' : '—'}
          </span>
        )}
      </span>
    </li>
  );
}

/** The full card, beside the row when there is room, else over the list. */
function HoverCard({
  anchor,
  onEnter,
  onLeave,
  children,
}: {
  anchor: DOMRect;
  onEnter: () => void;
  onLeave: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [style, setStyle] = useState<React.CSSProperties>({ visibility: 'hidden' });

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const width = Math.min(CARD_W, vw - 16);
    const h = Math.min(el.scrollHeight, vh - 16);
    let left: number;
    let top: number;
    if (anchor.right + 8 + width <= vw - 8 || anchor.left - 8 - width >= 8) {
      // Beside the row, level with it.
      left = anchor.right + 8 + width <= vw - 8 ? anchor.right + 8 : anchor.left - 8 - width;
      top = anchor.top - 8;
    } else {
      // A narrow window: under the row (or above it), keeping the row visible.
      left = vw - width - 8;
      top = anchor.bottom + 4 + h <= vh - 8 ? anchor.bottom + 4 : anchor.top - 4 - h;
    }
    left = Math.max(8, Math.min(left, vw - width - 8));
    top = Math.max(8, Math.min(top, vh - h - 8));
    setStyle({ left, top, width, maxHeight: vh - 16 });
  }, [anchor, children]);

  return createPortal(
    <div
      ref={ref}
      data-compact-card
      onPointerEnter={onEnter}
      onPointerLeave={onLeave}
      style={{ position: 'fixed', ...style }}
      className="z-[90] overflow-y-auto rounded-xl shadow-2xl shadow-black/50"
    >
      {children}
    </div>,
    document.body,
  );
}
