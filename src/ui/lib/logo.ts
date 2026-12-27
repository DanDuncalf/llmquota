/**
 * The LLMQuota wave mark's hover animation, as on threadbull.com: on hover the
 * thread starts knotted in a loop around the line and untangles while the line
 * turns into a gentle wave; on leave the wave flattens. The egui and C++
 * clients draw the same paths.
 */
export const LOGO_UNTANGLE_MS = 900;
export const LOGO_FLATTEN_MS = 350;

export interface LogoMotion {
  loop: number; // 1 = fully knotted, 0 = the plain curve
  wave: number; // 1 = the line fully waved, 0 = straight
  animating: boolean;
}

/** Motion while hovered, `ms` after the pointer arrived. */
export function hoverMotion(ms: number): LogoMotion {
  const p = Math.min(Math.max(ms / LOGO_UNTANGLE_MS, 0), 1);
  const e = 1 - (1 - p) ** 3;
  return { loop: 1 - e, wave: e, animating: p < 1 };
}

/** Motion after leaving, `ms` after the pointer left with the line at `wave`. */
export function leaveMotion(ms: number, waveAtLeave: number): LogoMotion {
  const q = Math.min(Math.max(ms / LOGO_FLATTEN_MS, 0), 1);
  return { loop: 0, wave: waveAtLeave * (1 - q), animating: q < 1 };
}

type Pt = [number, number];

function cubic(a: Pt, b: Pt, c: Pt, d: Pt, t: number): Pt {
  const u = 1 - t;
  const w = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
  return [w[0] * a[0] + w[1] * b[0] + w[2] * c[0] + w[3] * d[0], w[0] * a[1] + w[1] * b[1] + w[2] * c[1] + w[3] * d[1]];
}

/**
 * The mark's two strokes in its 24x24 box: the curve (M3 7 c5 0 6 10 11 10
 * 3 0 4-3 7-3, with a loop wound into its low middle while knotted) and the
 * line (y = 12, waved one full period across).
 */
export function logoPaths(loop: number, wave: number): { curve: Pt[]; line: Pt[] } {
  const TAU = Math.PI * 2;
  const curve: Pt[] = [];
  for (let i = 0; i <= 96; i++) {
    const s = i / 96;
    const q = s < 0.6 ? cubic([3, 7], [8, 7], [9, 17], [14, 17], s / 0.6) : cubic([14, 17], [17, 17], [18, 14], [21, 14], (s - 0.6) / 0.4);
    if (loop > 0 && s > 0.43 && s < 0.67) {
      const w = (s - 0.43) / 0.24;
      const r = 3.4 * loop;
      q[0] -= r * Math.sin(TAU * w);
      q[1] -= r * (1 - Math.cos(TAU * w));
    }
    curve.push(q);
  }
  const line: Pt[] = [];
  for (let i = 0; i <= 24; i++) {
    const x = 3 + (18 * i) / 24;
    line.push([x, 12 - 1.4 * wave * Math.sin((TAU * (x - 3)) / 18)]);
  }
  return { curve, line };
}

/** An SVG path through the points. */
export const toSvgPath = (pts: Pt[]): string =>
  pts.map(([x, y], i) => `${i ? 'L' : 'M'}${x.toFixed(2)} ${y.toFixed(2)}`).join('');
