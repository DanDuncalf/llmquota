import defaultColors from 'tailwindcss/colors';
import plugin from 'tailwindcss/plugin';

// -----------------------------------------------------------------------------
// Light and dark themes
// -----------------------------------------------------------------------------
// The UI is written once with dark-theme classes (text-zinc-100 on
// bg-surface-850 and so on). Every palette it uses is routed through CSS
// variables: :root holds the original (dark) values and html.light swaps each
// shade for its mirror (100 <-> 900, 300 <-> 700, ...), so light text becomes
// dark text and pale accents become deep ones without a dark: variant on every
// class. The theme switch itself lives in src/ui/lib/theme.ts.
// -----------------------------------------------------------------------------

const PALETTES = [
  'zinc', 'red', 'orange', 'amber', 'yellow', 'green', 'emerald', 'teal',
  'cyan', 'sky', 'blue', 'indigo', 'violet', 'fuchsia', 'rose',
];
const SHADES = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];

// Threadbull brand surfaces (threadbull.com design tokens) and their light twins.
const SURFACE = {
  dark: { 950: '#0E1013', 900: '#0A0C0E', 850: '#15181D', 800: '#1B1F25', 700: '#23272E', 600: '#3A4049' },
  light: { 950: '#F3F4F6', 900: '#ECEEF1', 850: '#FFFFFF', 800: '#F5F6F8', 700: '#E3E6EA', 600: '#C9CED5' },
};
const ACCENT = {
  dark: { 400: '#67E8F9', 500: '#22D3EE', 600: '#0891B2' },
  light: { 400: '#0E7490', 500: '#0891B2', 600: '#22D3EE' },
};

const channels = (hex) => {
  const h = hex.replace('#', '');
  const n = parseInt(h.length === 3 ? h.replace(/./g, '$&$&') : h, 16);
  return `${(n >> 16) & 255} ${(n >> 8) & 255} ${n & 255}`;
};
const mirror = (shade) => (shade === 50 ? 950 : shade === 950 ? 50 : 1000 - shade);
const varColor = (name) => `rgb(var(--c-${name}) / <alpha-value>)`;

function themeVars() {
  const dark = {};
  const light = {};
  for (const p of PALETTES) {
    for (const s of SHADES) {
      dark[`--c-${p}-${s}`] = channels(defaultColors[p][s]);
      light[`--c-${p}-${s}`] = channels(defaultColors[p][mirror(s)]);
    }
  }
  for (const [s, hex] of Object.entries(SURFACE.dark)) dark[`--c-surface-${s}`] = channels(hex);
  for (const [s, hex] of Object.entries(SURFACE.light)) light[`--c-surface-${s}`] = channels(hex);
  for (const [s, hex] of Object.entries(ACCENT.dark)) dark[`--c-accent-${s}`] = channels(hex);
  for (const [s, hex] of Object.entries(ACCENT.light)) light[`--c-accent-${s}`] = channels(hex);
  dark['--c-white'] = '255 255 255';
  light['--c-white'] = '24 24 27';
  return { dark, light };
}

const colors = {};
for (const p of PALETTES) {
  colors[p] = Object.fromEntries(SHADES.map((s) => [s, varColor(`${p}-${s}`)]));
}
colors.surface = Object.fromEntries(Object.keys(SURFACE.dark).map((s) => [s, varColor(`surface-${s}`)]));
colors.accent = Object.fromEntries(Object.keys(ACCENT.dark).map((s) => [s, varColor(`accent-${s}`)]));
colors.white = varColor('white');

/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/ui/**/*.{ts,tsx}'],
  darkMode: 'class',
  theme: {
    extend: {
      colors,
      fontFamily: {
        mono: ['ui-monospace', 'SFMono-Regular', 'Menlo', 'Monaco', 'Consolas', 'monospace'],
        sans: ['ui-sans-serif', 'system-ui', '-apple-system', 'Segoe UI', 'Roboto', 'sans-serif'],
      },
      animation: {
        'pulse-slow': 'pulse 3s cubic-bezier(0.4, 0, 0.6, 1) infinite',
        'fade-in': 'fadeIn 0.3s ease-out',
      },
      keyframes: {
        fadeIn: {
          '0%': { opacity: '0', transform: 'translateY(4px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
      },
    },
  },
  plugins: [
    plugin(({ addBase }) => {
      const { dark, light } = themeVars();
      addBase({ ':root': dark, 'html.light': { ...light, colorScheme: 'light' } });
    }),
  ],
};
