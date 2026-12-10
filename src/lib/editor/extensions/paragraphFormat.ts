import { Extension } from '@tiptap/core';
import type { ParaFormat } from '$lib/types';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    paragraphFormat: {
      /** Sets the layout of the selected paragraphs and headings. Missing or null fields are cleared (the book default applies). */
      setParagraphFormat: (fmt: ParaFormat) => ReturnType;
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

const has = (v: unknown) => v !== null && v !== undefined;
const decl = (k: Key, v: number | string, prop: string) => `${prop}: ${v}${SPECS[k].unit}`;

/** Inline CSS for a paragraph's own format. Set fields only (0 is set); '' when nothing is. */
export function formatToStyle(fmt: ParaFormat): string {
  return FORMAT_KEYS.filter((k) => has(fmt[k])).map((k) => decl(k, fmt[k]!, SPECS[k].css)).join('; ');
}

/** The book default as CSS variables for the editor root; the editor's paragraph CSS falls back to today's look for unset ones. */
export function paraDefaultsVars(fmt: ParaFormat | null | undefined): string {
  if (!fmt) return '';
  return FORMAT_KEYS.filter((k) => has(fmt[k])).map((k) => decl(k, fmt[k]!, SPECS[k].cssVar)).join('; ');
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
  if (k === 'align') return (ALIGNS as readonly string[]).includes(raw) ? raw : null;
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
      const v = attrs[k] as number | string | null | undefined;
      return has(v) ? { style: decl(k, v!, SPECS[k].css) } : {};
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
      }
    };
  }
});
