// Pure helpers for the book style settings (typed per-book style): preset lists, field validation that mirrors the
// Rust side (commands/book_styles.rs is authoritative; this only gives early, per-field messages), the heading
// text rule, and the sizes the live preview uses. Keep the constants in step with Rust.
import type { BookLayoutSettings, NumberFormat } from '$lib/types';

export const TRIM_PRESETS: { id: string; label: string; w: number; h: number }[] = [
  { id: 'pocket', label: 'Pocket (108 × 175 mm)', w: 108, h: 175 },
  { id: 'digest', label: 'Digest (140 × 216 mm)', w: 140, h: 216 },
  { id: 'trade', label: 'Trade (152 × 229 mm, 6 × 9 in)', w: 152, h: 229 },
  { id: 'royal', label: 'Royal (156 × 234 mm)', w: 156, h: 234 },
  { id: 'a5', label: 'A5 (148 × 210 mm)', w: 148, h: 210 },
  { id: 'letter', label: 'US Letter (216 × 279 mm)', w: 216, h: 279 },
  { id: 'a4', label: 'A4 (210 × 297 mm)', w: 210, h: 297 }
];

/** (name, CSS stack). Names are the only values the backend accepts. */
export const FONTS: { name: string; css: string }[] = [
  { name: 'serif', css: 'serif' },
  { name: 'sans-serif', css: 'sans-serif' },
  { name: 'Georgia', css: "Georgia, 'Times New Roman', serif" },
  { name: 'Garamond', css: "Garamond, 'EB Garamond', 'Times New Roman', serif" },
  { name: 'Times New Roman', css: "'Times New Roman', Times, serif" },
  { name: 'Palatino', css: "Palatino, 'Palatino Linotype', 'Book Antiqua', serif" },
  { name: 'Baskerville', css: "Baskerville, 'Baskerville Old Face', 'Times New Roman', serif" },
  { name: 'Book Antiqua', css: "'Book Antiqua', Palatino, serif" },
  { name: 'Cambria', css: 'Cambria, Georgia, serif' },
  { name: 'Calibri', css: 'Calibri, Carlito, Arial, sans-serif' },
  { name: 'Arial', css: 'Arial, Helvetica, sans-serif' },
  { name: 'Helvetica', css: 'Helvetica, Arial, sans-serif' },
  { name: 'Verdana', css: 'Verdana, Geneva, sans-serif' }
];

export const LIMITS = {
  trimW: [90, 300], trimH: [120, 400], margin: [5, 50], fontPt: [8, 18], lineHeight: [1, 3], dropMm: [0, 100],
  glyphChars: 8, minTextW: 50, minTextH: 80
} as const;

export type MatterKey = 'copyright' | 'dedication' | 'epigraph' | 'acknowledgements' | 'about_author';
export const MATTER: { key: MatterKey; label: string; max: number; where: 'front' | 'back' }[] = [
  { key: 'copyright', label: 'Copyright page', max: 3000, where: 'front' },
  { key: 'dedication', label: 'Dedication', max: 1000, where: 'front' },
  { key: 'epigraph', label: 'Epigraph', max: 2000, where: 'front' },
  { key: 'acknowledgements', label: 'Acknowledgements', max: 10000, where: 'back' },
  { key: 'about_author', label: 'About the author', max: 5000, where: 'back' }
];

export function fontCss(name: string): string {
  return FONTS.find((f) => f.name === name)?.css ?? 'serif';
}

/** Width and height in mm for the current trim choice. */
export function trimSize(s: BookLayoutSettings): { w: number; h: number } {
  const p = TRIM_PRESETS.find((t) => t.id === s.trim.preset);
  return p ? { w: p.w, h: p.h } : { w: Number(s.trim.width_mm), h: Number(s.trim.height_mm) };
}

const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const range = (v: unknown, [lo, hi]: readonly [number, number]) => num(v) && v >= lo && v <= hi;

/** Field-keyed messages ('margins.inner_mm', 'matter.dedication', ...). Empty means valid. */
export function validateLayout(s: BookLayoutSettings): Record<string, string> {
  const e: Record<string, string> = {};
  const preset = TRIM_PRESETS.some((t) => t.id === s.trim.preset);
  if (!preset && s.trim.preset !== 'custom') e['trim.preset'] = 'Choose a page size from the list.';
  if (s.trim.preset === 'custom') {
    if (!range(s.trim.width_mm, LIMITS.trimW)) e['trim.width_mm'] = `Page width must be between ${LIMITS.trimW[0]} and ${LIMITS.trimW[1]} mm.`;
    if (!range(s.trim.height_mm, LIMITS.trimH)) e['trim.height_mm'] = `Page height must be between ${LIMITS.trimH[0]} and ${LIMITS.trimH[1]} mm.`;
  }
  const m = s.margins;
  for (const [k, label] of [['inner_mm', 'Inner margin'], ['outer_mm', 'Outer margin'], ['top_mm', 'Top margin'], ['bottom_mm', 'Bottom margin']] as const) {
    if (!range(m[k], LIMITS.margin)) e[`margins.${k}`] = `${label} must be between ${LIMITS.margin[0]} and ${LIMITS.margin[1]} mm.`;
  }
  const { w, h } = trimSize(s);
  if (!e['trim.width_mm'] && !e['margins.inner_mm'] && !e['margins.outer_mm'] && w - m.inner_mm - m.outer_mm < LIMITS.minTextW) {
    e['margins'] = `The margins leave less than ${LIMITS.minTextW} mm of text width on this page.`;
  }
  if (!e['trim.height_mm'] && !e['margins.top_mm'] && !e['margins.bottom_mm'] && h - m.top_mm - m.bottom_mm < LIMITS.minTextH) {
    e['margins'] = `The margins leave less than ${LIMITS.minTextH} mm of text height on this page.`;
  }
  if (!FONTS.some((f) => f.name === s.body.font_family)) e['body.font_family'] = 'Choose a font from the list.';
  if (!range(s.body.font_size_pt, LIMITS.fontPt)) e['body.font_size_pt'] = `Font size must be between ${LIMITS.fontPt[0]} and ${LIMITS.fontPt[1]} pt.`;
  if (!range(s.body.line_height, LIMITS.lineHeight)) e['body.line_height'] = `Line height must be between ${LIMITS.lineHeight[0]} and ${LIMITS.lineHeight[1]}.`;
  if (s.body.paragraph_style !== 'indent' && s.body.paragraph_style !== 'spaced') e['body.paragraph_style'] = 'Choose indented or spaced paragraphs.';
  const g = s.scene_break_glyph ?? '';
  if (!g.trim() || [...g].length > LIMITS.glyphChars || /[\u0000-\u001f\u007f-\u009f]/.test(g)) {
    e['scene_break_glyph'] = `The scene-break symbol must be 1 to ${LIMITS.glyphChars} characters.`;
  }
  if (!['none', 'number', 'word', 'roman'].includes(s.chapter.number_format)) e['chapter.number_format'] = 'Choose a number style from the list.';
  else if (s.chapter.number_format === 'none' && !s.chapter.show_title) e['chapter.show_title'] = 'A chapter heading needs a number or a title. Turn one of them on.';
  if (!range(s.chapter.drop_mm, LIMITS.dropMm)) e['chapter.drop_mm'] = `Space above the heading must be between ${LIMITS.dropMm[0]} and ${LIMITS.dropMm[1]} mm.`;
  for (const { key, label, max } of MATTER) {
    if ([...s.matter[key].text].length > max) e[`matter.${key}`] = `${label} is too long (limit ${max.toLocaleString()} characters).`;
  }
  return e;
}

// ---- chapter heading text (mirrors export/style.rs) ----

const ONES = ['', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten', 'Eleven', 'Twelve', 'Thirteen', 'Fourteen', 'Fifteen', 'Sixteen', 'Seventeen', 'Eighteen', 'Nineteen'];
const TENS = ['', '', 'Twenty', 'Thirty', 'Forty', 'Fifty', 'Sixty', 'Seventy', 'Eighty', 'Ninety'];
const ROMAN: [number, string][] = [[1000, 'M'], [900, 'CM'], [500, 'D'], [400, 'CD'], [100, 'C'], [90, 'XC'], [50, 'L'], [40, 'XL'], [10, 'X'], [9, 'IX'], [5, 'V'], [4, 'IV'], [1, 'I']];

export function toRoman(n: number): string | null {
  if (!Number.isInteger(n) || n < 1 || n > 3999) return null;
  let out = '';
  for (const [v, r] of ROMAN) while (n >= v) { out += r; n -= v; }
  return out;
}
export function toWords(n: number): string | null {
  if (!Number.isInteger(n) || n < 1 || n > 99) return null;
  if (n < 20) return ONES[n];
  return n % 10 === 0 ? TENS[n / 10] : `${TENS[Math.floor(n / 10)]}-${ONES[n % 10]}`;
}
export function formatNumber(n: number, fmt: NumberFormat): string | null {
  if (fmt === 'none') return null;
  if (fmt === 'word') return toWords(n) ?? String(n);
  if (fmt === 'roman') return toRoman(n);
  return String(n);
}

/** "Chapter 5. The Long Table", "Chapter Five", "The Long Table"... for the sample chapter in the preview. */
export function sampleHeading(n: number, title: string, fmt: NumberFormat, showTitle: boolean): string {
  const num = formatNumber(n, fmt);
  if (num === null) return title || 'Chapter';
  return showTitle && title ? `Chapter ${num}. ${title}` : `Chapter ${num}`;
}

// ---- preview geometry ----

const MM_PER_PT = 25.4 / 72;

export interface PreviewMetrics {
  pageW: number; pageH: number;
  padTop: number; padBottom: number; padInner: number; padOuter: number;
  fontPx: number; lineHeight: number; indentPx: number; gapPx: number; dropPx: number; headingPx: number;
}

/** Everything in CSS pixels for a page drawn `pageWidthPx` wide (real proportions: 1 mm = pageWidthPx / trim width). */
export function previewMetrics(s: BookLayoutSettings, pageWidthPx: number): PreviewMetrics {
  const { w, h } = trimSize(s);
  const k = pageWidthPx / w;
  const fontPx = s.body.font_size_pt * MM_PER_PT * k;
  const indent = s.body.paragraph_style === 'indent';
  return {
    pageW: pageWidthPx, pageH: h * k,
    padTop: s.margins.top_mm * k, padBottom: s.margins.bottom_mm * k, padInner: s.margins.inner_mm * k, padOuter: s.margins.outer_mm * k,
    fontPx, lineHeight: s.body.line_height,
    indentPx: indent ? 1.5 * fontPx : 0, gapPx: indent ? 0 : 0.8 * fontPx,
    dropPx: s.chapter.drop_mm * k, headingPx: fontPx * 1.8
  };
}
