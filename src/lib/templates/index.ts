import character from './character.json';
import type { EntryType } from '$lib/types';

export interface TemplateField {
  key: string;
  label: string;
  kind: 'text' | 'longtext';
  placeholder?: string;
}
export interface EntryTemplate { type: EntryType; name: string; fields: TemplateField[] }

/** Built-in templates, keyed by entry type. Types without one have no infobox form yet. */
const BUILT_IN: Partial<Record<EntryType, EntryTemplate>> = {
  character: character as EntryTemplate
};

export function templateFor(type: EntryType): EntryTemplate | null {
  return BUILT_IN[type] ?? null;
}

/** Display value of a field; non-string JSON values are stringified. */
export function fieldText(fields: Record<string, unknown>, key: string): string {
  const v = fields[key];
  return v == null ? '' : typeof v === 'string' ? v : String(v);
}

/** Returns a new fields object with `key` set; blank values remove the key. Other keys are preserved. */
export function withField(fields: Record<string, unknown>, key: string, value: string): Record<string, unknown> {
  const next = { ...fields };
  if (value.trim() === '') delete next[key];
  else next[key] = value;
  return next;
}
