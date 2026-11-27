/** WCAG 2.x contrast maths for the theme editor. Pure: no DOM, no stores. */

export interface Rgba { r: number; g: number; b: number; a: number }

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

/**
 * Parses `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, and `rgb()`/`rgba()` (comma or space syntax, 0-255 or
 * percentages, alpha as number or percentage). Anything else (named colours, hsl, var()) is null.
 */
export function parseColor(input: string): Rgba | null {
  const s = input.trim().toLowerCase();
  if (s.startsWith('#')) {
    const h = s.slice(1);
    if (!/^[0-9a-f]+$/.test(h) || ![3, 4, 6, 8].includes(h.length)) return null;
    const full = h.length <= 4 ? [...h].map((c) => c + c).join('') : h;
    const n = (i: number) => parseInt(full.slice(i, i + 2), 16);
    return { r: n(0), g: n(2), b: n(4), a: full.length === 8 ? n(6) / 255 : 1 };
  }
  const m = /^rgba?\(\s*([^)]*)\)$/.exec(s);
  if (!m) return null;
  const parts = m[1].split(/\s*[,/]\s*|\s+/).filter(Boolean);
  if (parts.length < 3 || parts.length > 4) return null;
  const chan = (p: string) => {
    const mm = /^(\d+(?:\.\d+)?|\.\d+)(%?)$/.exec(p);
    if (!mm) return null;
    const v = parseFloat(mm[1]);
    return clamp(mm[2] ? (v / 100) * 255 : v, 0, 255);
  };
  const [r, g, b] = [chan(parts[0]), chan(parts[1]), chan(parts[2])];
  if (r === null || g === null || b === null) return null;
  let a = 1;
  if (parts[3] !== undefined) {
    const mm = /^(\d+(?:\.\d+)?|\.\d+)(%?)$/.exec(parts[3]);
    if (!mm) return null;
    a = clamp(mm[2] ? parseFloat(mm[1]) / 100 : parseFloat(mm[1]), 0, 1);
  }
  return { r, g, b, a };
}

/** `#rrggbb` for the colour (alpha dropped), used to seed the native colour picker. */
export function toHex(c: Rgba): string {
  return '#' + [c.r, c.g, c.b].map((v) => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0')).join('');
}

/** WCAG relative luminance, 0 (black) to 1 (white). */
export function luminance(c: Pick<Rgba, 'r' | 'g' | 'b'>): number {
  const lin = (v: number) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
}

/** Alpha-composites `top` over an opaque `under`. */
function over(top: Rgba, under: Rgba): Rgba {
  const a = top.a;
  return { r: top.r * a + under.r * (1 - a), g: top.g * a + under.g * (1 - a), b: top.b * a + under.b * (1 - a), a: 1 };
}

/**
 * Contrast ratio 1..21 of `fg` on `bg` (CSS colour strings). A translucent background is taken as over white;
 * a translucent foreground is composited over the background. Null when either colour cannot be parsed.
 */
export function contrastRatio(fg: string, bg: string): number | null {
  const f = parseColor(fg);
  const b0 = parseColor(bg);
  if (!f || !b0) return null;
  const b = over(b0, { r: 255, g: 255, b: 255, a: 1 });
  const l1 = luminance(over(f, b));
  const l2 = luminance(b);
  const [hi, lo] = l1 >= l2 ? [l1, l2] : [l2, l1];
  return (hi + 0.05) / (lo + 0.05);
}

export type TextGrade = 'AAA' | 'AA' | 'fail';
export type UiGrade = 'pass' | 'fail';

/** Normal-size text: AAA from 7:1, AA from 4.5:1. */
export function textGrade(ratio: number): TextGrade {
  return ratio >= 7 ? 'AAA' : ratio >= 4.5 ? 'AA' : 'fail';
}
/** Non-text UI (borders, focus rings, control edges): 3:1. */
export function uiGrade(ratio: number): UiGrade {
  return ratio >= 3 ? 'pass' : 'fail';
}

export interface PairSpec {
  fg: string;
  bg: string;
  label: string;
  kind: 'text' | 'ui';
}

/** The foreground/background combinations the app actually draws, checked by the editor. */
export const PAIRS: PairSpec[] = [
  { fg: '--fg', bg: '--bg', label: 'Body text on page', kind: 'text' },
  { fg: '--muted', bg: '--bg', label: 'Muted text on page', kind: 'text' },
  { fg: '--fg', bg: '--surface', label: 'Text on sidebar and cards', kind: 'text' },
  { fg: '--muted', bg: '--surface', label: 'Muted text on cards', kind: 'text' },
  { fg: '--fg', bg: '--hover', label: 'Text on hover', kind: 'text' },
  { fg: '--fg', bg: '--accent-soft', label: 'Text on selection', kind: 'text' },
  { fg: '--accent', bg: '--bg', label: 'Accent and links on page', kind: 'text' },
  { fg: '--bg', bg: '--accent', label: 'Button label on accent', kind: 'text' },
  { fg: '--m-character', bg: '--bg', label: 'Character mention', kind: 'text' },
  { fg: '--m-place', bg: '--bg', label: 'Place mention', kind: 'text' },
  { fg: '--m-group', bg: '--bg', label: 'Group mention', kind: 'text' },
  { fg: '--m-thing', bg: '--bg', label: 'Thing mention', kind: 'text' },
  { fg: '--m-ambiguous', bg: '--bg', label: 'Ambiguous mention', kind: 'text' },
  { fg: '--spell', bg: '--bg', label: 'Spelling mark', kind: 'text' },
  { fg: '--border', bg: '--bg', label: 'Border on page', kind: 'ui' },
  { fg: '--border', bg: '--surface', label: 'Border on sidebar and cards', kind: 'ui' },
  { fg: '--accent', bg: '--surface', label: 'Accent controls on cards', kind: 'ui' }
];

export interface PairResult extends PairSpec {
  /** Null when a colour could not be parsed (named colour, hsl, ...). */
  ratio: number | null;
  grade: TextGrade | UiGrade | 'unknown';
  pass: boolean;
}

/** Evaluates every pair against a (complete) variable map; `fallback` fills variables the map omits. */
export function evaluatePairs(vars: Record<string, string>, fallback: Record<string, string> = {}, pairs: PairSpec[] = PAIRS): PairResult[] {
  return pairs.map((p) => {
    const ratio = contrastRatio(vars[p.fg] ?? fallback[p.fg] ?? '', vars[p.bg] ?? fallback[p.bg] ?? '');
    if (ratio === null) return { ...p, ratio, grade: 'unknown', pass: false };
    const grade = p.kind === 'text' ? textGrade(ratio) : uiGrade(ratio);
    return { ...p, ratio, grade, pass: grade !== 'fail' };
  });
}

/** The pairs that involve this variable as foreground; or, when it is only ever a background, those where it is. */
export function pairsFor(variable: string, results: PairResult[]): PairResult[] {
  const asFg = results.filter((r) => r.fg === variable);
  return asFg.length ? asFg : results.filter((r) => r.bg === variable && r.kind === 'text').slice(0, 3);
}
