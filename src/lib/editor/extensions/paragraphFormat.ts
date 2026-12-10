import { Extension } from '@tiptap/core';
import type { ParaFormat } from '$lib/types';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    paragraphFormat: {
      /** Sets the layout of the selected paragraphs and headings. Missing or null fields are cleared (the book default applies). */
      setParagraphFormat: (fmt: ParaFormat) => ReturnType;
      /**
       * Patches the layout of the selected paragraphs and headings, each keeping its own other fields.
       * A null (or invalid) value clears just that field; keys left out are untouched.
       */
      updateParagraphFormat: (patch: Partial<Record<keyof ParaFormat, number | string | null>>) => ReturnType;
    };
  }
}

type Key = keyof ParaFormat;
type Spec = { css: string; cssVar: string; unit: 'pt' | '' };
/** Attr -> CSS property, in output order. Lengths are points; lineHeight is a unitless multiplier. */
const SPECS: Record<Key, Spec> = {
  indentFirst: { css: 'text-indent', cssVar: '--para-indent-first', unit: 'pt' },
  indentLeft: { css: 'margin-left', cssVar: '--para-indent-left', unit: 'pt' },
  indentRight: { css: 'margin-right', cssVar: '--para-indent-right', unit: 'pt' },
  spaceBefore: { css: 'margin-top', cssVar: '--para-space-before', unit: 'pt' },
  spaceAfter: { css: 'margin-bottom', cssVar: '--para-space-after', unit: 'pt' },
  lineHeight: { css: 'line-height', cssVar: '--para-line-height', unit: '' },
  align: { css: 'text-align', cssVar: '--para-align', unit: '' }
};
export const FORMAT_KEYS = Object.keys(SPECS) as Key[];
const ALIGNS = ['left', 'center', 'right', 'justify'] as const;

/** Point ranges (same limits as the importer and the Rust style settings); lineHeight is a multiplier. */
const RANGE: Record<Exclude<Key, 'align'>, [number, number]> = {
  indentFirst: [-360, 720], indentLeft: [0, 720], indentRight: [0, 720],
  spaceBefore: [0, 720], spaceAfter: [0, 720], lineHeight: [0.5, 10]
};

/**
 * A field's value made safe for CSS, or null when absent or invalid. Values from stored JSON or the
 * book settings skip parseHTML, so this is the only guard: finite numbers (clamped) and the align whitelist.
 */
function clean(k: Key, v: unknown): number | string | null {
  if (k === 'align') return typeof v === 'string' && (ALIGNS as readonly string[]).includes(v) ? v : null;
  if (typeof v !== 'number' || !Number.isFinite(v)) return null;
  const [lo, hi] = RANGE[k];
  return Math.min(hi, Math.max(lo, v));
}
function decls(fmt: Record<string, unknown>, prop: (k: Key) => string): string {
  return FORMAT_KEYS.flatMap((k) => {
    const v = clean(k, fmt[k]);
    return v === null ? [] : [`${prop(k)}: ${v}${SPECS[k].unit}`];
  }).join('; ');
}

/** Inline CSS for a paragraph's own format. Valid set fields only (0 is set); '' when there are none. */
export function formatToStyle(fmt: ParaFormat): string {
  return decls(fmt, (k) => SPECS[k].css);
}

/** The book default as CSS variables for the editor root; the editor's paragraph CSS falls back to today's look for unset ones. */
export function paraDefaultsVars(fmt: ParaFormat | null | undefined): string {
  return fmt ? decls(fmt, (k) => SPECS[k].cssVar) : '';
}

type JsonNode = { type?: string; attrs?: Record<string, unknown>; content?: JsonNode[]; [key: string]: unknown };
/**
 * Saved-content form of a TipTap doc: drops null/undefined format attrs from paragraphs and headings
 * (and `attrs` when nothing is left), so old chapters keep their shape after an edit. Returns a copy.
 */
export function stripNullFormat<T extends JsonNode>(node: T): T {
  const out: JsonNode = { ...node };
  if (node.content) out.content = node.content.map((c) => stripNullFormat(c));
  if (node.attrs && (node.type === 'paragraph' || node.type === 'heading')) {
    const attrs = Object.fromEntries(Object.entries(node.attrs).filter(([k, v]) => !((FORMAT_KEYS as string[]).includes(k) && v == null)));
    if (Object.keys(attrs).length) out.attrs = attrs;
    else delete out.attrs;
  }
  return out as T;
}

const round = (n: number) => Math.round(n * 100) / 100;
/** A CSS length in pt or px, as points; null for anything else (em, %, auto…). */
function parseLength(v: string): number | null {
  const m = /^(-?\d*\.?\d+)(pt|px)$/.exec(v.trim());
  if (!m) return null;
  const n = parseFloat(m[1]);
  return round(m[2] === 'px' ? n * 0.75 : n);
}
function parseValue(k: Key, el: HTMLElement): number | string | null {
  const raw = el.style.getPropertyValue(SPECS[k].css);
  if (!raw) return null;
  if (k === 'align') return clean(k, raw);
  if (k === 'lineHeight') {
    const m = /^(\d*\.?\d+)(%?)$/.exec(raw.trim());
    return m ? round(m[2] ? parseFloat(m[1]) / 100 : parseFloat(m[1])) : null;
  }
  return parseLength(raw);
}

function attributes(keepOnSplit: boolean) {
  return Object.fromEntries(FORMAT_KEYS.map((k) => [k, {
    default: null,
    keepOnSplit,
    parseHTML: (el: HTMLElement) => parseValue(k, el),
    renderHTML: (attrs: Record<string, unknown>) => {
      const style = formatToStyle({ [k]: attrs[k] } as ParaFormat);
      return style ? { style } : {};
    }
  }]));
}

/**
 * Paragraph layout (indents, spacing, line height, alignment) as optional attrs on paragraphs and headings.
 * Unset attrs render nothing, so the book default (CSS variables on the editor) or the app look applies.
 * Enter at the end of a paragraph copies its format to the new one; at the end of a heading the new
 * paragraph starts unformatted (a heading's centring/spacing is not body formatting). A split mid-block
 * keeps the block's type and attrs, as ProseMirror always does.
 */
export const ParagraphFormat = Extension.create({
  name: 'paragraphFormat',
  addGlobalAttributes() {
    return [
      { types: ['paragraph'], attributes: attributes(true) },
      { types: ['heading'], attributes: attributes(false) }
    ];
  },
  addCommands() {
    return {
      setParagraphFormat: (fmt: ParaFormat) => ({ tr, dispatch }) => {
        const next = Object.fromEntries(FORMAT_KEYS.map((k) => [k, fmt[k] ?? null]));
        let changed = false;
        for (const { $from, $to } of tr.selection.ranges) {
          tr.doc.nodesBetween($from.pos, $to.pos, (node, pos) => {
            if (node.type.name !== 'paragraph' && node.type.name !== 'heading') return;
            changed = true;
            if (dispatch) tr.setNodeMarkup(pos, undefined, { ...node.attrs, ...next });
          });
        }
        return changed;
      },
      updateParagraphFormat: (patch) => ({ tr, dispatch }) => {
        const next = Object.fromEntries(FORMAT_KEYS.filter((k) => k in patch).map((k) => [k, clean(k, patch[k]) ?? null]));
        let changed = false;
        for (const { $from, $to } of tr.selection.ranges) {
          tr.doc.nodesBetween($from.pos, $to.pos, (node, pos) => {
            if (node.type.name !== 'paragraph' && node.type.name !== 'heading') return;
            changed = true;
            if (dispatch) tr.setNodeMarkup(pos, undefined, { ...node.attrs, ...next });
          });
        }
        return changed;
      }
    };
  }
});
