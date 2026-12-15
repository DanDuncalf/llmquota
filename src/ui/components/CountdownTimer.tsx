// =============================================================================
// CountdownTimer — HH:MM:SS that ticks every second
// =============================================================================
// Receives a target ISO timestamp (or seconds-from-now). Updates every 1s and
// renders "resetting…" when expired. Pure CSS, no extra deps.
// =============================================================================

import { useEffect, useState } from 'react';

interface Props {
  /** Seconds remaining until reset at snapshot time; fallback when no ISO instant. */
  reset_in_seconds: number;
  /** Absolute reset instant (ISO) — preferred so stale snapshots stay accurate. */
  resets_at?: string;
  className?: string;
}

function formatHMS(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds));
  const d = Math.floor(s / 86400);
  const h = Math.floor((s % 86400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  if (d > 0) return `${d}d ${pad(h)}:${pad(m)}:${pad(sec)}`;
  if (h > 0) return `${pad(h)}:${pad(m)}:${pad(sec)}`;
  return `${pad(m)}:${pad(sec)}`;
}

/** Prefer the absolute reset instant over the snapshot's second count. */
function remainingSeconds(resetInSeconds: number, resetsAt?: string): number {
  if (resetsAt) {
    const ts = Date.parse(resetsAt);
    if (Number.isFinite(ts)) return Math.max(0, Math.floor((ts - Date.now()) / 1000));
  }
  return resetInSeconds;
}

export function CountdownTimer({ reset_in_seconds, resets_at, className }: Props) {
  // Start with the value passed in, then decrement locally each second so the
  // card stays smooth between server polls.
  const [remaining, setRemaining] = useState(() =>
    remainingSeconds(reset_in_seconds, resets_at),
  );

  // Re-sync whenever the server sends a fresh value (it will jump up or down).
  useEffect(() => {
    setRemaining(remainingSeconds(reset_in_seconds, resets_at));
  }, [reset_in_seconds, resets_at]);

  useEffect(() => {
    const id = window.setInterval(() => {
      setRemaining((r) => Math.max(0, r - 1));
    }, 1000);
    return () => window.clearInterval(id);
  }, []);

  const isUrgent = remaining > 0 && remaining < 3600;
  const isExpired = remaining <= 0;

  const base = 'font-mono tabular-nums tracking-tight';

  const color = isExpired
    ? 'text-zinc-500'
    : isUrgent
      ? 'text-amber-300'
      : 'text-zinc-300';

  return (
    <span
      className={`${base} ${color} ${className ?? ''}`}
      title={resets_at ? `Resets at ${new Date(resets_at).toLocaleString()}` : undefined}
    >
      {isExpired ? 'resetting…' : formatHMS(remaining)}
    </span>
  );
}