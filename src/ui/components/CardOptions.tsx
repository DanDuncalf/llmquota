// =============================================================================
// CardOptions — the card's "☰" pane
// =============================================================================
// One small pane per card: the account's display name (alias), drop-down
// lists for refresh rate, graph view and alert threshold (each with Default,
// the presets and Custom, which takes a typed value within limits), and the
// card actions. Choices apply as soon as they are picked; the pane stays open
// so several can be changed in one visit.
// =============================================================================

import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { ALERT_THRESHOLD_OPTIONS } from '../../lib/alerts.js';
import {
  formatPulseRefresh,
  formatPulseView,
  PULSE_REFRESH_MAX,
  PULSE_REFRESH_MIN,
  PULSE_REFRESH_OPTIONS,
  PULSE_VIEW_MAX,
  PULSE_VIEW_MIN,
  PULSE_VIEW_OPTIONS,
} from '../../lib/pulse.js';
import { HamburgerMenu } from './HamburgerMenu.js';
import type { CardAlertInfo, CardRefreshInfo, CardViewInfo } from './ProviderCard.js';

/** Alias state for the card's account; `onChange(null)` clears it. */
export interface CardAliasInfo {
  value: string;
  /** What shows when there is no alias (the account, else the card label). */
  placeholder: string;
  onChange: (alias: string | null) => void;
}

export interface CardOptionsProps {
  busy: boolean;
  onRefresh: () => void;
  onHide: () => void;
  onEdit: () => void;
  /** Absent for shipped cards: their JSON is a git-tracked default. */
  onDelete?: () => void;
  /**
   * A read-only link: everything here but Graph view (this page's own) is
   * the server's and shows greyed out.
   */
  locked?: boolean;
  refresh?: CardRefreshInfo;
  view?: CardViewInfo;
  alerts?: CardAlertInfo;
  alias?: CardAliasInfo;
}

/** Limits for a typed value, in the unit the box shows. */
export interface Custom {
  unit: string;
  min: number;
  max: number;
  /** Stored value (seconds / percent) <-> what the box shows. */
  toShown: (stored: number) => number;
  toStored: (shown: number) => number;
}

export const REFRESH_CUSTOM: Custom = {
  unit: 'seconds',
  min: PULSE_REFRESH_MIN,
  max: PULSE_REFRESH_MAX,
  toShown: (s) => s,
  toStored: (s) => s,
};
export const VIEW_CUSTOM: Custom = {
  unit: 'minutes',
  min: PULSE_VIEW_MIN / 60,
  max: PULSE_VIEW_MAX / 60,
  toShown: (s) => Math.round(s / 60),
  toStored: (m) => m * 60,
};
export const LOG_KEEP_CUSTOM: Custom = { unit: 'files', min: 1, max: 100, toShown: (n) => n, toStored: (n) => n };
export const LOG_HOURS_CUSTOM: Custom = { unit: 'hours', min: 1, max: 720, toShown: (h) => h, toStored: (h) => h };
export const LOG_KEEP_OPTIONS = [1, 3, 7, 14];
export const LOG_HOURS_OPTIONS = [1, 6, 12, 24, 168];
/** "1 hour", "24 hours", "7 days". */
export function formatLogHours(h: number): string {
  if (h === 1) return '1 hour';
  if (h >= 48 && h % 24 === 0) return `${h / 24} days`;
  return `${h} hours`;
}
export function formatLogKeep(n: number): string {
  return n === 1 ? '1 file' : `${n} files`;
}

export const ALERT_CUSTOM: Custom = {
  unit: '% used',
  min: 1,
  max: 100,
  toShown: (p) => p,
  toStored: (p) => p,
};

const labelCls = 'text-[10px] uppercase tracking-wider text-zinc-500';
/** A field row: its label on the left, the control beside it. */
const rowCls = 'flex items-center gap-2';
const rowLabelCls = 'w-[84px] shrink-0 text-[12px] text-zinc-300';
/** OK closes a pane: its changes are already saved. */
export const OK_BTN =
  'ml-auto rounded border border-emerald-400/50 bg-emerald-500/20 px-3 py-1 text-[12px] text-zinc-100 transition-colors hover:bg-emerald-500/30';
const fieldCls =
  'w-full rounded border border-surface-600 bg-surface-900 px-2 py-1 text-[12px] text-zinc-100 outline-none focus:border-accent-500 disabled:opacity-50';

/**
 * A drop-down of Default + presets + Custom…. Picking an option applies it;
 * Custom… opens a small pop-up under the list that says which values are
 * valid, and the list then reads "Custom (value)".
 */
export function ChoiceField({
  label,
  busy,
  override,
  defaultLabel,
  presets,
  format,
  custom,
  note,
  onChange,
}: {
  label: string;
  busy: boolean;
  override: number | null;
  /** Absent for a setting with no Default (the global values). */
  defaultLabel?: string;
  presets: readonly number[];
  format: (v: number) => string;
  custom: Custom;
  note?: ReactNode;
  onChange: (v: number | null) => void;
}) {
  const isCustom = override !== null && !presets.includes(override);
  const [popupOpen, setPopupOpen] = useState(false);
  const [text, setText] = useState('');

  const shown = Number(text);
  const valid = text.trim() !== '' && Number.isInteger(shown) && shown >= custom.min && shown <= custom.max;
  const apply = () => {
    if (!valid) return;
    const stored = custom.toStored(shown);
    if (stored !== override) onChange(stored);
    setPopupOpen(false);
  };
  const selectValue = isCustom ? 'current' : override === null ? 'default' : String(override);

  return (
    <div className="relative block">
      <div className={rowCls}>
        <span className={rowLabelCls}>{label}</span>
        <select
          className={`${fieldCls} min-w-0 flex-1`}
          disabled={busy}
          value={selectValue}
          aria-label={label}
          onChange={(e) => {
            const v = e.target.value;
            if (v === 'custom') {
              setText(override !== null ? String(custom.toShown(override)) : '');
              setPopupOpen(true);
              return;
            }
            setPopupOpen(false);
            onChange(v === 'default' ? null : Number(v));
          }}
        >
          {isCustom && override !== null && (
            <option value="current" hidden>
              Custom ({format(override)})
            </option>
          )}
          {defaultLabel !== undefined && <option value="default">{defaultLabel}</option>}
          {presets.map((p) => (
            <option key={p} value={String(p)}>
              {format(p)}
            </option>
          ))}
          <option value="custom">Custom…</option>
        </select>
      </div>
      {popupOpen && (
        <div
          role="dialog"
          aria-label={`Custom ${label.toLowerCase()}`}
          className="absolute left-0 right-0 top-full z-50 mt-1 rounded-md border border-surface-600 bg-surface-800 p-2.5 shadow-lg"
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              e.stopPropagation();
              setPopupOpen(false);
            }
          }}
        >
          <div className="text-[12.5px] text-zinc-100">Custom {label.toLowerCase()}</div>
          <div className="mt-0.5 text-[11px] text-zinc-400">
            A whole number of {custom.unit}, {custom.min} to {custom.max}.
          </div>
          <span className="mt-2 flex items-center gap-1.5">
            <input
              type="number"
              inputMode="numeric"
              min={custom.min}
              max={custom.max}
              step={1}
              autoFocus
              className={`${fieldCls} w-20 ${text && !valid ? '!border-red-500' : ''}`}
              disabled={busy}
              value={text}
              onChange={(e) => setText(e.target.value)}
              onFocus={(e) => e.target.select()}
              onKeyDown={(e) => {
                if (e.key === 'Enter') apply();
              }}
              aria-label={`${label}, ${custom.unit}`}
            />
            <span className="text-[11px] text-zinc-500">{custom.unit}</span>
          </span>
          <span className="mt-2 flex gap-1.5">
            <button
              type="button"
              className="rounded border border-surface-600 px-2 py-0.5 text-[11px] text-zinc-300 hover:bg-surface-700"
              onClick={() => setPopupOpen(false)}
            >
              Cancel
            </button>
            <button
              type="button"
              className="rounded border border-surface-600 px-2 py-0.5 text-[11px] text-zinc-100 hover:bg-surface-700 disabled:opacity-40"
              disabled={!valid || busy}
              onClick={apply}
            >
              Set
            </button>
          </span>
        </div>
      )}
      {note && <span className="mt-0.5 block pl-[92px] text-[10px] text-zinc-500">{note}</span>}
    </div>
  );
}

/** A drop-down of named values (the Settings pane). */
export function NameField<T extends string>({
  label,
  value,
  options,
  title,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly { value: T; label: string }[];
  title?: string;
  onChange: (v: T) => void;
}) {
  return (
    <label className={rowCls} title={title}>
      <span className={rowLabelCls}>{label}</span>
      <select className={`${fieldCls} min-w-0 flex-1`} value={value} onChange={(e) => onChange(e.target.value as T)}>
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </label>
  );
}

/** A checkbox row in a pane. */
export function CheckField({
  label,
  checked,
  busy,
  title,
  onChange,
}: {
  label: string;
  checked: boolean;
  busy?: boolean;
  title?: string;
  onChange: (v: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-center gap-2 text-[12px] text-zinc-200" title={title}>
      <input
        type="checkbox"
        className="h-3.5 w-3.5 accent-emerald-500"
        checked={checked}
        disabled={busy}
        onChange={(e) => onChange(e.target.checked)}
      />
      {label}
    </label>
  );
}

function AliasField({ alias, busy }: { alias: CardAliasInfo; busy: boolean }) {
  const [text, setText] = useState(alias.value);
  useEffect(() => setText(alias.value), [alias.value]);
  const save = () => {
    const next = text.trim();
    if (next === alias.value) return;
    alias.onChange(next ? next : null);
  };
  return (
    <label className={rowCls}>
      <span className={rowLabelCls}>Name</span>
      <input
        type="text"
        maxLength={40}
        className={`${fieldCls} min-w-0 flex-1`}
        disabled={busy}
        placeholder={alias.placeholder}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') save();
          if (e.key === 'Escape') setText(alias.value);
        }}
        onBlur={save}
        title="A short name shown in place of the account, like Work or Personal"
      />
    </label>
  );
}

export function CardOptions({
  busy,
  onRefresh,
  onHide,
  onEdit,
  onDelete,
  locked = false,
  refresh,
  view,
  alerts,
  alias,
}: CardOptionsProps) {
  const serverBusy = busy || locked;
  const btnCls =
    'rounded border border-surface-600 px-2 py-1 text-[11px] text-zinc-300 hover:bg-surface-700 hover:text-zinc-100 transition-colors disabled:opacity-40';
  return (
    <div className="relative shrink-0" onClick={(e) => e.stopPropagation()}>
      <HamburgerMenu busy={busy} label="Card options" title="Card options" width={248}>
        {(close) => {
          const run = (fn: () => void) => () => {
            close();
            fn();
          };
          return (
            <div className="space-y-2.5 px-3 py-2">
              {alias && <AliasField alias={alias} busy={serverBusy} />}
              {refresh && (
                <ChoiceField
                  label="Refresh rate"
                  busy={serverBusy}
                  override={refresh.overrideSeconds}
                  defaultLabel={`Default (${formatPulseRefresh(refresh.globalSeconds)})`}
                  presets={PULSE_REFRESH_OPTIONS}
                  format={formatPulseRefresh}
                  custom={REFRESH_CUSTOM}
                  note={
                    refresh.quiet
                      ? `Quiet: every ${formatPulseRefresh(refresh.effectiveSeconds)} for now`
                      : undefined
                  }
                  onChange={refresh.onChange}
                />
              )}
              {view && (
                <ChoiceField
                  label="Graph view"
                  busy={busy}
                  override={view.overrideSeconds}
                  defaultLabel={`Default (${formatPulseView(view.globalSeconds)})`}
                  presets={PULSE_VIEW_OPTIONS}
                  format={formatPulseView}
                  custom={VIEW_CUSTOM}
                  onChange={view.onChange}
                />
              )}
              {alerts && (
                <ChoiceField
                  label="Alert at"
                  busy={serverBusy}
                  override={alerts.overrideThreshold}
                  defaultLabel={`Default (${alerts.globalThreshold}%)`}
                  presets={ALERT_THRESHOLD_OPTIONS}
                  format={(p) => `${p}%`}
                  custom={ALERT_CUSTOM}
                  onChange={alerts.onChange}
                />
              )}
              {locked && (
                <p className="text-[10px] leading-snug text-amber-200">
                  Read-only link: only Graph view, which is this device's, can change here.
                </p>
              )}
              <div className="flex flex-wrap gap-1.5 border-t border-surface-700/60 pt-2.5">
                <button type="button" className={btnCls} disabled={serverBusy} onClick={run(onRefresh)}>
                  ↻ Refresh
                </button>
                <button type="button" className={btnCls} disabled={serverBusy} onClick={run(onHide)}>
                  Hide
                </button>
                <button
                  type="button"
                  className={btnCls}
                  disabled={serverBusy}
                  onClick={run(onEdit)}
                  title="Edit the card: windows, billing date, links"
                >
                  Edit
                </button>
                {onDelete && (
                  <button
                    type="button"
                    className={`${btnCls} text-red-300 hover:text-red-200 hover:bg-red-500/10`}
                    disabled={serverBusy}
                    onClick={run(onDelete)}
                  >
                    Delete
                  </button>
                )}
                <button type="button" className={OK_BTN} title="Close (changes are saved as you make them)" onClick={close}>
                  OK
                </button>
              </div>
            </div>
          );
        }}
      </HamburgerMenu>
    </div>
  );
}
