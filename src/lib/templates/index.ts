import type {
  EntryType, FieldKind, ListItem, TemplateDefinition, TemplateField, TemplateRecord, TemplateSection
} from '$lib/types';

/**
 * Entry templates ("starters", IDEA.md 4.9.3). Built-in ones are the JSON files in this folder: drop in a
 * new `<name>.json` (id `builtin:<name>`) and it is picked up with no code change. Authors' own templates
 * live in the database (see `fromRecord`). Both share one shape, `EntryTemplate`.
 */
export interface EntryTemplate {
  /** 'builtin:<name>' or the database id of an author template. */
  id: string;
  /** The entry type it applies to. */
  type: EntryType;
  /** The entry subtype it is the natural fit for (e.g. 'city'). */
  subtype?: string;
  name: string;
  description?: string;
  /** Built-in only: used for entries of this type that have no template chosen. */
  isDefault: boolean;
  builtin: boolean;
  fields: TemplateField[];
  sections: TemplateSection[];
}

export const FIELD_KINDS: { kind: FieldKind; label: string }[] = [
  { kind: 'text', label: 'Short text' },
  { kind: 'longtext', label: 'Long text' },
  { kind: 'number', label: 'Number' },
  { kind: 'entry-link', label: 'Link to an entry' },
  { kind: 'select', label: 'Choice from a list' },
  { kind: 'list', label: 'List of items' }
];

interface TemplateFile {
  id: string; type: EntryType; subtype?: string; name: string; description?: string; default?: boolean;
  fields?: TemplateField[]; sections?: TemplateSection[];
}

const files = import.meta.glob<TemplateFile>('./*.json', { eager: true, import: 'default' });

export const BUILT_IN_TEMPLATES: EntryTemplate[] = Object.values(files)
  .map((f) => ({
    id: f.id, type: f.type, subtype: f.subtype, name: f.name, description: f.description,
    isDefault: f.default === true, builtin: true, fields: f.fields ?? [], sections: f.sections ?? []
  }))
  .sort((a, b) => a.name.localeCompare(b.name));

export function builtinById(id: string): EntryTemplate | null {
  return BUILT_IN_TEMPLATES.find((t) => t.id === id) ?? null;
}

export function fromRecord(r: TemplateRecord): EntryTemplate {
  const d = r.definition;
  return {
    id: r.id, type: r.type, subtype: d.subtype, name: r.name, description: d.description,
    isDefault: false, builtin: false, fields: d.fields ?? [], sections: d.sections ?? []
  };
}

const same = (a?: string | null, b?: string | null) => (a ?? '').trim().toLowerCase() === (b ?? '').trim().toLowerCase();

/** The built-in template an entry gets when none is chosen: the one for its subtype, else the type's default. */
export function templateFor(type: EntryType, subtype?: string | null): EntryTemplate | null {
  const ofType = BUILT_IN_TEMPLATES.filter((t) => t.type === type);
  return (subtype ? ofType.find((t) => t.subtype && same(t.subtype, subtype)) : undefined)
    ?? ofType.find((t) => t.isDefault && !t.subtype) ?? ofType.find((t) => t.isDefault) ?? null;
}

/** The template that applies to an entry: its chosen one (author or built-in), else the default for its type. */
export function resolveTemplate(
  ref: string | null | undefined, type: EntryType, subtype: string | null | undefined, custom: TemplateRecord[]
): EntryTemplate | null {
  if (ref) {
    if (ref.startsWith('builtin:')) {
      const b = builtinById(ref);
      if (b) return b;
    } else {
      const r = custom.find((c) => c.id === ref);
      if (r) return fromRecord(r);
    }
  }
  return templateFor(type, subtype);
}

/** Templates offered for an entry type: its built-in ones then the author's. */
export function templatesForType(type: EntryType, custom: TemplateRecord[]): EntryTemplate[] {
  return [
    ...BUILT_IN_TEMPLATES.filter((t) => t.type === type),
    ...custom.filter((c) => c.type === type).map(fromRecord)
  ];
}

/** Every template, built-in first, for pickers that don't pre-filter by type. */
export function allTemplates(custom: TemplateRecord[]): EntryTemplate[] {
  return [...BUILT_IN_TEMPLATES, ...custom.map(fromRecord)];
}

export const MAX_LIST_ITEMS = 50;
export const MAX_LIST_TEXT = 200;
export const MAX_LIST_NOTE = 500;

/** The items of a list value (an array of `{text, note?}`); anything else, and blank items, give none. */
export function toListItems(v: unknown): ListItem[] {
  if (!Array.isArray(v)) return [];
  const out: ListItem[] = [];
  for (const it of v) {
    if (it == null || typeof it !== 'object') continue;
    const o = it as Record<string, unknown>;
    const text = typeof o.text === 'string' ? o.text.trim() : '';
    if (!text) continue;
    const note = typeof o.note === 'string' ? o.note.trim() : '';
    out.push(note ? { text, note } : { text });
  }
  return out;
}

export const listItems = (fields: Record<string, unknown>, key: string): ListItem[] => toListItems(fields[key]);

/** Whether a stored value is list-shaped (an array holding objects), as opposed to legacy or plain data. */
export const isListValue = (v: unknown): boolean => Array.isArray(v) && v.some((x) => x != null && typeof x === 'object');

/** First problem with draft list items, in plain words (the backend enforces the same limits), or null. Blank rows are ignored. */
export function listProblem(items: ListItem[]): string | null {
  const real = items.filter((i) => i.text.trim() || (i.note ?? '').trim());
  if (real.length > MAX_LIST_ITEMS) return `A list can have at most ${MAX_LIST_ITEMS} items.`;
  for (const [i, it] of real.entries()) {
    if (!it.text.trim()) return `Item ${i + 1} needs some text (it has a note but no text).`;
    if (it.text.trim().length > MAX_LIST_TEXT) return `Item ${i + 1} is too long (at most ${MAX_LIST_TEXT} characters).`;
    if ((it.note ?? '').trim().length > MAX_LIST_NOTE) return `Item ${i + 1}'s note is too long (at most ${MAX_LIST_NOTE} characters).`;
  }
  return null;
}

/** Returns a new fields object with a list set from draft items: trimmed, blank items dropped, empty list removes the key. */
export function withListItems(fields: Record<string, unknown>, key: string, items: ListItem[]): Record<string, unknown> {
  const next = { ...fields };
  const clean = toListItems(items);
  if (clean.length === 0) delete next[key];
  else next[key] = clean;
  return next;
}

/** Moves item `from` to `to` (clamped); returns a new array. */
export function moveItem<T>(items: T[], from: number, to: number): T[] {
  if (from < 0 || from >= items.length) return items;
  const t = Math.max(0, Math.min(items.length - 1, to));
  if (t === from) return items;
  const next = [...items];
  const [it] = next.splice(from, 1);
  next.splice(t, 0, it);
  return next;
}

/** Display value of a field; list values read as "text (note); text", other non-string JSON values are stringified. */
export function fieldText(fields: Record<string, unknown>, key: string): string {
  const v = fields[key];
  if (v == null) return '';
  if (typeof v === 'string') return v;
  if (isListValue(v)) return toListItems(v).map((i) => (i.note ? `${i.text} (${i.note})` : i.text)).join('; ');
  return String(v);
}

/** Returns a new fields object with `key` set; blank values remove the key. Other keys are preserved. */
export function withField(fields: Record<string, unknown>, key: string, value: string): Record<string, unknown> {
  const next = { ...fields };
  if (value.trim() === '') delete next[key];
  else next[key] = value;
  return next;
}

/**
 * Sets a template field from what the author entered: a number field stores a number when the text is one
 * (otherwise it keeps the text so nothing typed is lost); every other kind stores text. Blank removes the key.
 */
export function withFieldValue(fields: Record<string, unknown>, field: TemplateField, raw: string): Record<string, unknown> {
  const trimmed = raw.trim();
  if (field.kind === 'number' && trimmed !== '') {
    const n = Number(trimmed);
    const next = { ...fields };
    next[field.key] = Number.isFinite(n) ? n : raw;
    return next;
  }
  return withField(fields, field.key, raw);
}

/** Stored fields the template doesn't define (kept when an entry changes template). Reserved `_` keys are hidden. */
export function orphanFields(fields: Record<string, unknown>, template: { fields: TemplateField[] } | null): [string, string][] {
  const known = new Set(template?.fields.map((f) => f.key) ?? []);
  return Object.entries(fields)
    .map(([k]) => [k, fieldText(fields, k)] as [string, string])
    .filter(([k, t]) => !known.has(k) && !k.startsWith('_') && t.trim() !== '');
}

/** "first_appearance" -> "First appearance". */
export function humanizeKey(key: string): string {
  const s = key.replace(/_/g, ' ').trim();
  return s ? s[0].toUpperCase() + s.slice(1) : key;
}

/** A valid field key from a label: "Home town!" -> "home_town". Empty when the label has no usable letters. */
export function keyFromLabel(label: string): string {
  const k = label
    .normalize('NFKD').replace(/[̀-ͯ]/g, '')
    .toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 40);
  return /^[a-z]/.test(k) ? k : k ? `f_${k}`.slice(0, 40) : '';
}

export const validFieldKey = (k: string) => /^[a-z][a-z0-9_]{0,39}$/.test(k);

export const MAX_FIELDS = 60;
export const MAX_SECTIONS = 30;
export const MAX_OPTIONS = 40;

export function emptyDefinition(): TemplateDefinition {
  return { fields: [], sections: [] };
}

/**
 * Checks a definition the way the backend does and returns the first problem in plain words, or null.
 * The backend is the authority (it validates every save); this gives the editor the same messages early.
 */
export function definitionProblem(def: TemplateDefinition): string | null {
  if (def.fields.length > MAX_FIELDS) return `A template can have at most ${MAX_FIELDS} fields.`;
  if (def.sections.length > MAX_SECTIONS) return `A template can have at most ${MAX_SECTIONS} sections.`;
  const seen = new Set<string>();
  for (const [i, f] of def.fields.entries()) {
    const where = `Field ${i + 1}`;
    if (!f.label.trim()) return `${where} needs a label.`;
    if (!validFieldKey(f.key)) return `${where} (“${f.label}”): the key must start with a lowercase letter and use only lowercase letters, digits and underscores.`;
    if (seen.has(f.key)) return `${where} (“${f.label}”): the key “${f.key}” is used twice.`;
    seen.add(f.key);
    if (f.kind === 'select') {
      const opts = (f.options ?? []).map((o) => o.trim());
      if (opts.length === 0 || opts.some((o) => !o)) return `${where} (“${f.label}”): a choice field needs at least one option, none of them blank.`;
      if (opts.length > MAX_OPTIONS) return `${where} (“${f.label}”): at most ${MAX_OPTIONS} options.`;
      if (new Set(opts.map((o) => o.toLowerCase())).size !== opts.length) return `${where} (“${f.label}”): two options are the same.`;
    }
  }
  for (const [i, s] of def.sections.entries()) if (!s.title.trim()) return `Section ${i + 1} needs a title.`;
  return null;
}

/** A definition cleaned for saving: kind-specific properties dropped, blank text trimmed away. */
export function cleanDefinition(def: TemplateDefinition): TemplateDefinition {
  const t = (s?: string) => (s ?? '').trim();
  const fields = def.fields.map((f) => {
    const out: TemplateField = { key: f.key, label: t(f.label), kind: f.kind };
    if (t(f.placeholder)) out.placeholder = t(f.placeholder);
    if (t(f.help)) out.help = t(f.help);
    if (f.kind === 'entry-link' && f.entry_types?.length) out.entry_types = [...f.entry_types];
    if (f.kind === 'select') out.options = (f.options ?? []).map(t);
    return out;
  });
  const sections = def.sections.map((s) => (t(s.prompt) ? { title: t(s.title), prompt: t(s.prompt) } : { title: t(s.title) }));
  const out: TemplateDefinition = { fields, sections };
  if (t(def.subtype)) out.subtype = t(def.subtype);
  if (t(def.description)) out.description = t(def.description);
  return out;
}
