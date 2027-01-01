// The cards view's Dials style (Settings -> Card style): one gauge per percent
// window, as in docs/dashboard.md#dials. egui (rust/egui/src/model.rs `dial`)
// and the C++ client (cpp/src/core/dial.hpp) use the same numbers.

/** The gauge's box (CSS px). */
export const DIAL_SIZE = 104;
/** One dial's cell in the card: its title above the gauge's box. */
export const DIAL_CELL_W = 116;
export const DIAL_TITLE_H = 18;
export const DIAL_CELL_H = DIAL_TITLE_H + DIAL_SIZE + 4;
/** The reset line, below the centre, in the arc's opening. */
export const DIAL_RESET_DY = 44;
/** The arc's centre line and width; the tick ring just outside it. */
export const DIAL_RADIUS = 40;
export const DIAL_STROKE = 8;
export const DIAL_TICK_IN = 47;
export const DIAL_TICK_OUT = 51;
export const DIAL_TICKS = 46;
/** The alert mark runs like a speedometer needle from just outside the arc in towards the centre, under the digits. */
export const DIAL_MARK_IN = 14;
/** In the Dials style the cards view's cards are 30% wider than the bar cards' 210 minimum, so two dials sit side by side. */
export const DIAL_CARD_MIN_W = 273;
/** The arc opens at the bottom: from the lower left, clockwise round the top, to the lower right. */
export const DIAL_START_DEG = 135;
export const DIAL_SWEEP_DEG = 270;

/** Percent used, 0 to 100: what the dial fills and shows, like the bars. */
export function dialUsedPct(usedPct: number): number {
  return Math.min(100, Math.max(0, usedPct));
}

/** The angle (degrees, 0 = right, clockwise on screen) at a fraction of the arc, 0 to 1. */
export function dialAngleAt(frac: number): number {
  return DIAL_START_DEG + DIAL_SWEEP_DEG * Math.min(1, Math.max(0, frac));
}

/** A point on a circle of radius r round (cx, cy) at `deg`. */
export function dialPoint(cx: number, cy: number, r: number, deg: number): [number, number] {
  const a = (deg * Math.PI) / 180;
  return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
}

/** An SVG path for the arc from `fromDeg` to `toDeg` (clockwise) on radius r. */
export function dialArcPath(cx: number, cy: number, r: number, fromDeg: number, toDeg: number): string {
  const [x0, y0] = dialPoint(cx, cy, r, fromDeg);
  const [x1, y1] = dialPoint(cx, cy, r, toDeg);
  const large = toDeg - fromDeg > 180 ? 1 : 0;
  return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${r} ${r} 0 ${large} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
}

/** "2h 5m", "1d 14h", "12m": the time to a reset, short. */
export function shortDuration(secs: number): string {
  if (secs <= 0) return '0m';
  const d = Math.floor(secs / 86_400);
  const h = Math.floor((secs % 86_400) / 3_600);
  const m = Math.floor((secs % 3_600) / 60);
  if (d > 0) return h > 0 ? `${d}d ${h}h` : `${d}d`;
  if (h > 0) return m > 0 ? `${h}h ${m}m` : `${h}h`;
  return `${m}m`;
}
