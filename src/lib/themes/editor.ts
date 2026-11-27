/** What the theme editor shows: variable labels, groups, font presets, and draft bookkeeping. Pure. */
import { BUILTIN_THEMES, VARIABLE_NAMES, legacyDefault, type ThemeDef } from './index';
import { validateName, validateVariable } from './validate';

export const LABELS: Record<string, string> = {
  '--bg': 'Page background', '--surface': 'Sidebar and cards', '--border': 'Control borders', '--divider': 'Dividers and card edges', '--hover': 'Hover background',
  '--fg': 'Text', '--muted': 'Muted text', '--accent': 'Accent', '--accent-soft': 'Selection background',
  '--m-character': 'Character mention', '--m-place': 'Place mention', '--m-group': 'Group mention',
  '--m-thing': 'Thing mention', '--m-ambiguous': 'Ambiguous mention', '--spell': 'Spelling mark',
  '--font-ui': 'Interface font', '--font-prose': 'Writing font',
  '--radius': 'Corner radius', '--density': 'Density', '--font-size-base': 'Writing text size',
  '--font-size-ui': 'Interface text size', '--line-height': 'Writing line height'
};

/** One-line help under a control (shown for variables that need explaining). */
export const HINTS: Record<string, string> = {
  '--divider': 'Decorative lines and card edges. Not contrast-checked, so it can be subtle; control borders use the one above.',
  '--radius': 'Corners of buttons and inputs, 0 to 24px (0 is square). Cards use 1.5 times this and dialogs 2 times.',
  '--density': 'Spacing in the navigation, cards and form rows, 0.8 to 1.4. 1 is the default; lower is tighter.',
  '--font-size-base': 'Text size for writing and reading, 12 to 24px. The editor and Read view show it at 1.1 times this.',
  '--font-size-ui': 'Size of the interface, 11 to 20px. Everything sized in rem (most of the app) scales with it.',
  '--line-height': 'Space between lines when writing and reading, 1.2 to 2.2 (a plain number, not px).'
};

export interface VarGroup { id: string; title: string; vars: string[]; open: boolean }

export const GROUPS: VarGroup[] = [
  { id: 'surfaces', title: 'Surfaces', vars: ['--bg', '--surface', '--border', '--divider', '--hover'], open: true },
  { id: 'text', title: 'Text', vars: ['--fg', '--muted'], open: true },
  { id: 'accent', title: 'Accent', vars: ['--accent', '--accent-soft'], open: true },
  { id: 'entries', title: 'Entry types (mentions)', vars: ['--m-character', '--m-place', '--m-group', '--m-thing', '--m-ambiguous'], open: false },
  { id: 'feedback', title: 'Feedback', vars: ['--spell'], open: false },
  { id: 'fonts', title: 'Fonts', vars: ['--font-ui', '--font-prose'], open: false },
  { id: 'shape', title: 'Shape and density', vars: ['--radius', '--density'], open: false },
  { id: 'sizes', title: 'Typography sizes', vars: ['--font-size-base', '--font-size-ui', '--line-height'], open: false }
];

export const FONT_PRESETS: { value: string; label: string }[] = [
  { value: "system-ui, -apple-system, 'Segoe UI', sans-serif", label: 'System UI' },
  { value: "Georgia, 'Times New Roman', serif", label: 'Georgia' },
  { value: "'Iowan Old Style', Georgia, serif", label: 'Iowan Old Style' },
  { value: "Charter, 'Bitstream Charter', Georgia, serif", label: 'Charter' },
  { value: "'Palatino Linotype', Palatino, serif", label: 'Palatino' },
  { value: "ui-monospace, 'SF Mono', Menlo, monospace", label: 'Monospace' },
  { value: "'Atkinson Hyperlegible', system-ui, sans-serif", label: 'Atkinson Hyperlegible' }
];

/** A theme being edited: the name and a complete variable map. */
export interface Draft { name: string; variables: Record<string, string> }

const LIGHT = BUILTIN_THEMES[0];

/** The complete variable map for a theme (missing ones come from Light, as when the theme is applied). */
export function completeVariables(t: Pick<ThemeDef, 'variables'>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const n of VARIABLE_NAMES) out[n] = t.variables[n] ?? legacyDefault(t.variables, n) ?? LIGHT.variables[n];
  return out;
}

export function draftOf(t: ThemeDef): Draft {
  return { name: t.name, variables: completeVariables(t) };
}

export function sameDraft(a: Draft, b: Draft): boolean {
  return a.name === b.name && VARIABLE_NAMES.every((n) => a.variables[n] === b.variables[n]);
}

/** Per-variable error messages for the draft (only variables with a problem appear). */
export function draftErrors(d: Draft): Record<string, string> {
  const out: Record<string, string> = {};
  for (const n of VARIABLE_NAMES) {
    const e = validateVariable(n, d.variables[n] ?? '');
    if (e) out[n] = e;
  }
  return out;
}

export const nameError = (d: Draft) => validateName(d.name);

/**
 * The variables to render a preview with: valid draft values, and Light's value for any that are invalid
 * (so half-typed input never breaks the preview or reaches CSS).
 */
export function previewVariables(d: Draft): Record<string, string> {
  const out: Record<string, string> = {};
  for (const n of VARIABLE_NAMES) {
    const v = (d.variables[n] ?? '').trim();
    out[n] = validateVariable(n, v) ? LIGHT.variables[n] : v;
  }
  return out;
}

/** A name for a copy that does not collide with `taken` (case-insensitive): "Sepia copy", "Sepia copy 2". */
export function copyName(name: string, taken: string[]): string {
  const lower = new Set(taken.map((t) => t.trim().toLowerCase()));
  const base = `${name.trim().replace(/ copy( \d+)?$/i, '')} copy`;
  let n = 1;
  let c = base;
  while (lower.has(c.toLowerCase())) c = `${base} ${++n}`;
  return c.length > 60 ? c.slice(c.length - 60).trim() : c;
}
