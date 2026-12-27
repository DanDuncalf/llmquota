// =============================================================================
// HamburgerMenu — "☰" dropdown rendered in a portal
// =============================================================================
// Shared by the card menu and the dashboard header's global menu. The card is
// overflow-hidden (which clipped the lower options), so the menu is fixed-
// positioned in a body portal and opens toward whichever side of the button
// has more viewport room. Closes on outside pointer-down, scroll or resize.
// =============================================================================

import { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { CSSProperties, ReactNode } from 'react';

const MENU_WIDTH = 208;

export function HamburgerMenu({
  busy,
  label,
  title,
  buttonClassName,
  icon,
  width = MENU_WIDTH,
  openRequest,
  children,
}: {
  busy?: boolean;
  /** aria-label / tooltip for the button. */
  label: string;
  title?: string;
  buttonClassName?: string;
  /** Button content in place of "☰". */
  icon?: ReactNode;
  /** Menu width in px (default 208). */
  width?: number;
  /** Each new non-zero value opens the menu (the tray's Remote Access… item). */
  openRequest?: number;
  /** Renders the menu rows; call `close()` after handling a click. */
  children: (close: () => void) => ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const [menuStyle, setMenuStyle] = useState<CSSProperties>({});
  const btnRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => {
      const t = e.target as Node;
      if (btnRef.current?.contains(t) || menuRef.current?.contains(t)) return;
      setOpen(false);
    };
    const dismiss = (e: Event) => {
      if (e.target instanceof Node && menuRef.current?.contains(e.target)) return;
      setOpen(false);
    };
    document.addEventListener('pointerdown', close);
    window.addEventListener('resize', dismiss);
    window.addEventListener('scroll', dismiss, true);
    return () => {
      document.removeEventListener('pointerdown', close);
      window.removeEventListener('resize', dismiss);
      window.removeEventListener('scroll', dismiss, true);
    };
  }, [open]);

  const toggle = () => {
    if (open) {
      setOpen(false);
      return;
    }
    const r = btnRef.current?.getBoundingClientRect();
    if (!r) return;
    const left = Math.max(8, Math.min(r.right - width, window.innerWidth - width - 8));
    const spaceBelow = window.innerHeight - r.bottom - 8;
    const spaceAbove = r.top - 8;
    // Open toward whichever side has more room; scroll only if neither fits.
    setMenuStyle(
      spaceBelow >= spaceAbove
        ? { position: 'fixed', left, top: r.bottom + 4, width, maxHeight: spaceBelow }
        : { position: 'fixed', left, bottom: window.innerHeight - r.top + 4, width, maxHeight: spaceAbove },
    );
    setOpen(true);
  };

  // Opens once per request; `toggle` reads the button's place each time.
  useEffect(() => {
    if (openRequest && !open) toggle();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openRequest]);

  return (
    <>
      <button
        ref={btnRef}
        onClick={toggle}
        disabled={busy}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={label}
        title={title ?? label}
        className={
          buttonClassName ??
          'px-1.5 py-0.5 text-sm leading-none rounded border border-surface-700 text-zinc-500 hover:text-zinc-200 hover:bg-surface-700 transition-colors disabled:opacity-40'
        }
      >
        {busy ? '…' : (icon ?? '☰')}
      </button>
      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            style={menuStyle}
            className="z-[100] overflow-y-auto rounded-md border border-surface-600 bg-surface-800 shadow-lg shadow-black/40 py-1"
          >
            {children(() => setOpen(false))}
          </div>,
          document.body,
        )}
    </>
  );
}
