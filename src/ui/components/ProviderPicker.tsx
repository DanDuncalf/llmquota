// =============================================================================
// ProviderPicker — detect local providers and batch-select shown cards
// =============================================================================

import { useEffect, useMemo, useState } from 'react';
import type { DetectedProvider, LoadedCard } from '../lib/api.js';
import { selectCards } from '../lib/api.js';
import { ProviderChip } from './ProviderChip.js';

export function ProviderPicker({
  cards,
  detected,
  mode,
  scanning,
  onRescan,
  onClose,
  onApplied,
}: {
  cards: LoadedCard[];
  detected: DetectedProvider[];
  mode: 'onboarding' | 'manual';
  scanning: boolean;
  onRescan: () => void;
  onClose: () => void;
  onApplied: (message: string) => Promise<void> | void;
}) {
  const detectedMap = useMemo(
    () => new Map(detected.map((d) => [d.id, d])),
    [detected],
  );

  const initialSelection = useMemo(() => {
    if (mode === 'onboarding') {
      const auto = detected
        .filter((d) => d.confidence === 'high' && d.has_scraper)
        .map((d) => d.id);
      if (auto.length > 0) return new Set(auto);
    }
    return new Set(cards.filter((c) => c.shown).map((c) => c.id));
  }, [mode, detected, cards]);

  const [selected, setSelected] = useState<Set<string>>(initialSelection);
  const [query, setQuery] = useState('');
  const [showTemplates, setShowTemplates] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !busy) onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [busy, onClose]);

  const toggle = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const selectDetected = () => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const d of detected) {
        if (d.confidence === 'high' && d.has_scraper) next.add(d.id);
      }
      return next;
    });
  };

  const q = query.trim().toLowerCase();
  const matches = (c: LoadedCard) =>
    !q ||
    [c.id, c.label, c.company ?? '', ...c.aliases, detectedMap.get(c.id)?.reason ?? ''].some((v) =>
      v.toLowerCase().includes(q),
    );

  const detectedCards = cards
    .filter((c) => detectedMap.has(c.id) && matches(c))
    .sort((a, b) => {
      const da = detectedMap.get(a.id)!;
      const db = detectedMap.get(b.id)!;
      if (da.confidence !== db.confidence) return da.confidence === 'high' ? -1 : 1;
      return a.label.localeCompare(b.label);
    });

  const supportedCards = cards
    .filter((c) => !detectedMap.has(c.id) && Boolean(c.data_method) && matches(c))
    .sort((a, b) => a.label.localeCompare(b.label));

  const templateCards = cards
    .filter((c) => !detectedMap.has(c.id) && !c.data_method && matches(c))
    .sort((a, b) => a.label.localeCompare(b.label));

  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      const res = await selectCards([...selected]);
      await onApplied(
        `Updated cards (${selected.size} shown, ${res.changed} changed)`,
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const skip = async () => {
    if (mode !== 'onboarding') {
      onClose();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await selectCards(null, true);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const renderRow = (card: LoadedCard) => {
    const det = detectedMap.get(card.id);
    const checked = selected.has(card.id);
    return (
      <label
        key={card.id}
        className={`flex items-center justify-between gap-3 rounded-md border px-2.5 py-2 cursor-pointer transition-colors ${
          checked
            ? 'border-accent-500/50 bg-accent-500/10'
            : 'border-surface-700/60 bg-surface-900/40 hover:bg-surface-800/60'
        }`}
      >
        <div className="flex items-center gap-2.5 min-w-0">
          <input
            type="checkbox"
            checked={checked}
            onChange={() => toggle(card.id)}
            className="h-3.5 w-3.5 shrink-0 accent-cyan-400"
          />
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 min-w-0">
              <ProviderChip spec={card} className="!px-1.5 !py-0 text-[10px] shrink-0" plain />
              <span className="text-[10px] font-mono text-zinc-500 truncate">{card.id}</span>
            </div>
            {det ? (
              <p className="text-[10px] text-emerald-300/90 mt-0.5 truncate">
                detected · {det.reason}
              </p>
            ) : (
              <p className="text-[10px] text-zinc-500 mt-0.5 truncate">
                {card.data_method ?? 'No quota API yet'}
              </p>
            )}
          </div>
        </div>
        <span className="shrink-0 text-[10px] text-zinc-500">
          {card.data_method ? card.data_method : 'template'}
        </span>
      </label>
    );
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      role="dialog"
      aria-modal="true"
      aria-label="Pick your providers"
    >
      <div className="card w-full max-w-2xl max-h-[85vh] flex flex-col !p-0 overflow-hidden shadow-2xl border-surface-600">
        <div className="flex items-start justify-between gap-3 px-4 py-3 border-b border-surface-700/60">
          <div>
            <h2 className="text-base font-semibold text-zinc-100">Pick your providers</h2>
            <p className="text-[11px] text-zinc-400 mt-0.5">
              Checked locally for CLI sign-ins, config dirs, env keys, logs, and local servers. No secret values leave this machine.
            </p>
          </div>
          <button
            type="button"
            onClick={onRescan}
            disabled={scanning || busy}
            className="shrink-0 rounded-md border border-surface-700 bg-surface-800 hover:bg-surface-700 px-2.5 py-1 text-[11px] text-zinc-200 disabled:opacity-50"
          >
            {scanning ? 'Scanning…' : 'Re-scan'}
          </button>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 border-b border-surface-700/40 bg-surface-900/40">
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter providers…"
            aria-label="Filter providers"
            className="w-56 bg-surface-900 border border-surface-700 rounded-md px-2 py-1 text-xs text-zinc-200 placeholder:text-zinc-600 focus:outline-none focus:ring-1 focus:ring-accent-500"
          />
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={selectDetected}
              disabled={busy || detected.length === 0}
              className="rounded border border-emerald-500/40 bg-emerald-500/10 hover:bg-emerald-500/20 px-2 py-1 text-[11px] text-emerald-300 disabled:opacity-40"
            >
              Select detected
            </button>
            <button
              type="button"
              onClick={() => setSelected(new Set())}
              disabled={busy || selected.size === 0}
              className="rounded border border-surface-700 hover:bg-surface-800 px-2 py-1 text-[11px] text-zinc-400 disabled:opacity-40"
            >
              Clear all
            </button>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto px-4 py-3 space-y-4">
          {error && (
            <div className="rounded-md border border-red-500/40 bg-red-500/10 px-3 py-2 text-[11px] text-red-200">
              {error}
            </div>
          )}

          <div>
            <h3 className="text-[10px] uppercase tracking-wider text-emerald-300/90 mb-2">
              Detected on this machine ({detectedCards.length})
            </h3>
            {detectedCards.length === 0 ? (
              <p className="text-[11px] text-zinc-500 italic">
                No matching providers detected locally. Select any below to add them.
              </p>
            ) : (
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                {detectedCards.map(renderRow)}
              </div>
            )}
          </div>

          {supportedCards.length > 0 && (
            <div>
              <h3 className="text-[10px] uppercase tracking-wider text-zinc-400 mb-2">
                Supported — ready to connect ({supportedCards.length})
              </h3>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                {supportedCards.map(renderRow)}
              </div>
            </div>
          )}

          {templateCards.length > 0 && (
            <div>
              <button
                type="button"
                onClick={() => setShowTemplates((v) => !v)}
                className="text-[11px] text-zinc-400 hover:text-zinc-200 underline decoration-zinc-600 underline-offset-2"
              >
                {showTemplates ? 'Hide' : 'Show'} {templateCards.length} template cards (no quota API yet)
              </button>
              {showTemplates && (
                <div className="mt-2 grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                  {templateCards.map(renderRow)}
                </div>
              )}
            </div>
          )}
        </div>

        <div className="flex items-center justify-between gap-3 px-4 py-3 border-t border-surface-700/60 bg-surface-900/50">
          <span className="text-[11px] text-zinc-400">{selected.size} selected</span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void skip()}
              disabled={busy}
              className="rounded-md border border-surface-700 hover:bg-surface-800 px-3 py-1.5 text-xs text-zinc-300 disabled:opacity-50"
            >
              {mode === 'onboarding' ? 'Skip' : 'Cancel'}
            </button>
            <button
              type="button"
              onClick={() => void apply()}
              disabled={busy}
              className="rounded-md bg-accent-500 hover:bg-accent-600 px-3 py-1.5 text-xs font-medium text-surface-950 disabled:opacity-50"
            >
              {busy ? 'Applying…' : 'Apply selection'}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
