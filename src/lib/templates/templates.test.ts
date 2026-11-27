import { describe, expect, it } from 'vitest';
import {
  BUILT_IN_TEMPLATES, builtinById, cleanDefinition, definitionProblem, fieldText, fromRecord, humanizeKey, keyFromLabel,
  isListValue, listItems, listProblem, moveItem, orphanFields, resolveTemplate, toListItems, withListItems, MAX_LIST_ITEMS, MAX_LIST_TEXT, MAX_LIST_NOTE, templateFor, templatesForType, validFieldKey, withField, withFieldValue
} from './index';
import { ENTRY_TYPES } from '$lib/world';
import type { TemplateDefinition, TemplateField, TemplateRecord } from '$lib/types';

const def = (fields: Partial<TemplateField>[]): TemplateDefinition => ({
  fields: fields.map((f) => ({ key: 'k', label: 'K', kind: 'text', ...f }) as TemplateField), sections: []
});
const record = (over: Partial<TemplateRecord> = {}): TemplateRecord => ({
  id: 'tpl-1', world_id: 'w', type: 'faction', name: 'Order', created_at: '', updated_at: '',
  definition: { fields: [{ key: 'rank', label: 'Rank', kind: 'text' }], sections: [] }, ...over
});

describe('built-in templates', () => {
  it('ships the eleven starters from the spec plus systems', () => {
    expect(BUILT_IN_TEMPLATES.map((t) => t.id).sort()).toEqual([
      'builtin:belief', 'builtin:character', 'builtin:city', 'builtin:concept', 'builtin:creature', 'builtin:event',
      'builtin:faction', 'builtin:family', 'builtin:item', 'builtin:landmark', 'builtin:region', 'builtin:system'
    ]);
  });

  it('never collides with database ids (all are prefixed)', () => {
    for (const t of BUILT_IN_TEMPLATES) expect(t.id.startsWith('builtin:')).toBe(true);
  });

  it('is valid under the same rules the backend applies', () => {
    const types = ENTRY_TYPES.map((t) => t.type);
    for (const t of BUILT_IN_TEMPLATES) {
      expect(types).toContain(t.type);
      expect(definitionProblem({ fields: t.fields, sections: t.sections }), t.id).toBeNull();
      expect(t.sections.length, t.id).toBeGreaterThan(0);
    }
  });

  it('keeps the original character fields and links places by entry', () => {
    const c = builtinById('builtin:character')!;
    expect(c.fields.map((f) => f.key)).toEqual(expect.arrayContaining(['role', 'age', 'goals', 'first_appearance']));
    const ruler = builtinById('builtin:city')!.fields.find((f) => f.key === 'ruler')!;
    expect(ruler.kind).toBe('entry-link');
    expect(ruler.entry_types).toContain('character');
  });

  it('separates what people believe from what is true', () => {
    const keys = builtinById('builtin:belief')!.fields.map((f) => f.key);
    expect(keys).toEqual(expect.arrayContaining(['believed', 'truth']));
  });
});

describe('choosing a template', () => {
  it('uses the subtype match, then the type default', () => {
    expect(templateFor('character')?.id).toBe('builtin:character');
    expect(templateFor('place', 'City')?.id).toBe('builtin:city');
    expect(templateFor('place', 'landmark')?.id).toBe('builtin:landmark');
    expect(templateFor('place')).toBeNull();
    expect(templateFor('concept')?.id).toBe('builtin:concept');
    expect(templateFor('concept', 'belief')?.id).toBe('builtin:belief');
    expect(templateFor('other')).toBeNull();
  });

  it('resolves an explicit reference first, falling back when it is gone', () => {
    const custom = [record()];
    expect(resolveTemplate('tpl-1', 'faction', null, custom)?.name).toBe('Order');
    expect(resolveTemplate('builtin:event', 'character', null, custom)?.id).toBe('builtin:event');
    expect(resolveTemplate('tpl-deleted', 'character', null, custom)?.id).toBe('builtin:character');
    expect(resolveTemplate('builtin:nope', 'faction', null, custom)?.id).toBe('builtin:faction');
    expect(resolveTemplate(null, 'place', null, [])).toBeNull();
  });

  it('lists built-in then author templates for a type', () => {
    const list = templatesForType('faction', [record(), record({ id: 'x', type: 'item' })]);
    expect(list.map((t) => t.id)).toEqual(['builtin:faction', 'tpl-1']);
    expect(fromRecord(record()).builtin).toBe(false);
  });
});

describe('field values', () => {
  it('reads and sets text, removing blanks and keeping other keys', () => {
    expect(fieldText({ a: 5, b: null }, 'a')).toBe('5');
    expect(fieldText({}, 'x')).toBe('');
    expect(withField({ a: '1', b: '2' }, 'a', '  ')).toEqual({ b: '2' });
    expect(withField({ a: '1' }, 'b', 'x')).toEqual({ a: '1', b: 'x' });
  });

  it('stores numbers as numbers and keeps unparseable text', () => {
    const f: TemplateField = { key: 'pop', label: 'Pop', kind: 'number' };
    expect(withFieldValue({}, f, ' 1200 ')).toEqual({ pop: 1200 });
    expect(withFieldValue({}, f, 'about 1200')).toEqual({ pop: 'about 1200' });
    expect(withFieldValue({ pop: 3, x: 1 }, f, '')).toEqual({ x: 1 });
    expect(withFieldValue({}, { key: 'n', label: 'N', kind: 'text' }, '12')).toEqual({ n: '12' });
  });

  it('finds stored fields the template does not define, hiding reserved keys', () => {
    const t = builtinById('builtin:character')!;
    expect(orphanFields({ role: 'x', legacy: 'y', _internal: 'z', empty: '' }, t)).toEqual([['legacy', 'y']]);
    expect(orphanFields({ a: 1 }, null)).toEqual([['a', '1']]);
    // Structured birth/death live under reserved keys and never show up as stray details.
    expect(orphanFields({ _born: { calendar_id: 'c', year: 1 }, _died: { calendar_id: 'c', year: 2 } }, t)).toEqual([]);
    expect(humanizeKey('first_appearance')).toBe('First appearance');
  });
});

describe('template definitions', () => {
  it('derives valid keys from labels', () => {
    expect(keyFromLabel('Home town!')).toBe('home_town');
    expect(keyFromLabel('Éowyn’s Rank')).toBe('eowyn_s_rank');
    expect(keyFromLabel('1st place')).toBe('f_1st_place');
    expect(keyFromLabel('???')).toBe('');
    expect(validFieldKey(keyFromLabel('x'.repeat(100)))).toBe(true);
  });

  it('reports the first problem in plain words', () => {
    expect(definitionProblem(def([{}]))).toBeNull();
    expect(definitionProblem(def([{ label: ' ' }]))).toMatch(/needs a label/);
    expect(definitionProblem(def([{ key: 'Bad Key' }]))).toMatch(/key must start/);
    expect(definitionProblem(def([{ key: '_x' }]))).toMatch(/key must start/);
    expect(definitionProblem(def([{ key: 'a' }, { key: 'a' }]))).toMatch(/used twice/);
    expect(definitionProblem(def([{ kind: 'select', options: [] }]))).toMatch(/at least one option/);
    expect(definitionProblem(def([{ kind: 'select', options: ['A', 'a'] }]))).toMatch(/two options are the same/);
    expect(definitionProblem(def([{ kind: 'select', options: ['A', 'B'] }]))).toBeNull();
    expect(definitionProblem({ fields: [], sections: [{ title: ' ' }] })).toMatch(/needs a title/);
    expect(definitionProblem({ fields: Array.from({ length: 61 }, (_, i) => ({ key: `k${i}`, label: 'x', kind: 'text' as const })), sections: [] })).toMatch(/at most 60/);
  });

  it('cleans a definition for saving', () => {
    const out = cleanDefinition({
      subtype: ' city ', description: ' ',
      fields: [
        { key: 'a', label: ' A ', kind: 'text', placeholder: ' ', options: ['x'], entry_types: ['place'] },
        { key: 'b', label: 'B', kind: 'select', options: [' x ', 'y'], help: ' h ' },
        { key: 'c', label: 'C', kind: 'entry-link', entry_types: ['place'] }
      ],
      sections: [{ title: ' T ', prompt: '' }, { title: 'U', prompt: ' q ' }]
    });
    expect(out).toEqual({
      subtype: 'city',
      fields: [
        { key: 'a', label: 'A', kind: 'text' },
        { key: 'b', label: 'B', kind: 'select', options: ['x', 'y'], help: 'h' },
        { key: 'c', label: 'C', kind: 'entry-link', entry_types: ['place'] }
      ],
      sections: [{ title: 'T' }, { title: 'U', prompt: 'q' }]
    });
  });
});

describe('place templates (step 15)', () => {
  it('regions and cities carry the fields a place page shows, and the ruler links to characters', () => {
    for (const id of ['builtin:region', 'builtin:city']) {
      const keys = builtinById(id)!.fields.map((f) => f.key);
      for (const k of ['ruler', 'population', 'government', 'climate', 'founded']) expect(keys, `${id} has ${k}`).toContain(k);
      const ruler = builtinById(id)!.fields.find((f) => f.key === 'ruler')!;
      expect(ruler.kind).toBe('entry-link');
      expect(ruler.entry_types).toContain('character');
    }
    // buildings and landmarks have an owner link instead of a ruler
    expect(builtinById('builtin:landmark')!.fields.find((f) => f.key === 'owner')!.kind).toBe('entry-link');
  });
});

describe('system template and list fields (V1.5)', () => {
  it('is the default for system entries with costs, limits and exceptions as lists', () => {
    const t = templateFor('system', null)!;
    expect(t.id).toBe('builtin:system');
    for (const k of ['costs', 'limits', 'exceptions']) expect(t.fields.find((f) => f.key === k)?.kind).toBe('list');
    expect(t.fields.map((f) => f.key)).toEqual(expect.arrayContaining(['who_can_use', 'source']));
    expect(t.sections.map((s) => s.title)).toContain('Practitioners');
  });

  it('cleans, reads and sets list items', () => {
    expect(toListItems([{ text: ' Memory ', note: ' a year ' }, { text: ' ' }, { note: 'x' }, 'str', null, { text: 'B', note: '' }]))
      .toEqual([{ text: 'Memory', note: 'a year' }, { text: 'B' }]);
    expect(toListItems('nope')).toEqual([]);
    expect(withListItems({ a: '1' }, 'costs', [{ text: ' x ' }, { text: '' }])).toEqual({ a: '1', costs: [{ text: 'x' }] });
    expect(withListItems({ costs: [{ text: 'x' }], a: '1' }, 'costs', [{ text: ' ' }])).toEqual({ a: '1' });
    expect(listItems({ l: [{ text: 'z' }] }, 'l')).toEqual([{ text: 'z' }]);
    expect(isListValue([{ text: 'a' }])).toBe(true);
    expect(isListValue(['a'])).toBe(false);
  });

  it('reads list values as text and never as [object Object]', () => {
    expect(fieldText({ l: [{ text: 'A', note: 'n' }, { text: 'B' }] }, 'l')).toBe('A (n); B');
    const t = builtinById('builtin:system')!;
    expect(orphanFields({ legacy_list: [{ text: 'A' }], costs: [{ text: 'known' }] }, t)).toEqual([['legacy_list', 'A']]);
  });

  it('validates list drafts with the backend limits', () => {
    expect(listProblem([{ text: 'a' }, { text: '', note: '' }])).toBeNull();
    expect(listProblem([{ text: ' ', note: 'orphan note' }])).toMatch(/needs some text/);
    expect(listProblem([{ text: 'x'.repeat(MAX_LIST_TEXT + 1) }])).toMatch(/too long/);
    expect(listProblem([{ text: 'x', note: 'n'.repeat(MAX_LIST_NOTE + 1) }])).toMatch(/note is too long/);
    expect(listProblem(Array.from({ length: MAX_LIST_ITEMS + 1 }, (_, i) => ({ text: `t${i}` })))).toMatch(/at most 50/);
  });

  it('reorders without mutating and clamps', () => {
    const a = [1, 2, 3];
    expect(moveItem(a, 0, 1)).toEqual([2, 1, 3]);
    expect(moveItem(a, 2, 0)).toEqual([3, 1, 2]);
    expect(moveItem(a, 2, 5)).toBe(a);
    expect(moveItem(a, 9, 0)).toBe(a);
    expect(a).toEqual([1, 2, 3]);
  });

  it('accepts a list field in an author template', () => {
    expect(definitionProblem(def([{ kind: 'list' }]))).toBeNull();
    expect(cleanDefinition(def([{ kind: 'list', options: ['x'], entry_types: ['place'], help: ' h ' }])).fields)
      .toEqual([{ key: 'k', label: 'K', kind: 'list', help: 'h' }]);
  });
});
