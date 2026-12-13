import { describe, expect, it } from 'vitest';
import {
  canReorder,
  chapterRefLabel,
  collisionMessage,
  dropInList,
  filterEntriesByName,
  groupEntries,
  moveInList
} from './world';
import { fieldText, templateFor, withField } from './templates';
import type { EntrySummary, EntryType } from './types';

const e = (name: string, type: EntryType = 'character'): EntrySummary => ({
  id: name, type, name, slug: name.toLowerCase(), subtype: null, summary: null, parent_id: null, collision_count: 0
});

describe('groupEntries', () => {
  const all = [e('Zed', 'place'), e('bob'), e('Alice'), e('Guild', 'faction')];
  it('orders groups canonically and sorts names case-insensitively', () => {
    const g = groupEntries(all);
    expect(g.map((x) => x.type)).toEqual(['character', 'faction', 'place']);
    expect(g[0].entries.map((x) => x.name)).toEqual(['Alice', 'bob']);
  });
  it('filters by type and search, dropping empty groups', () => {
    expect(groupEntries(all, 'place').map((x) => x.type)).toEqual(['place']);
    expect(groupEntries(all, 'all', ' AL ').flatMap((x) => x.entries.map((y) => y.name))).toEqual(['Alice']);
    expect(groupEntries(all, 'item')).toEqual([]);
  });
});

describe('chapterRefLabel', () => {
  it('labels numbered chapters and special kinds', () => {
    expect(chapterRefLabel({ kind: 'chapter', number_label: '3', title: 'The Ferry' })).toBe('Chapter 3. The Ferry');
    expect(chapterRefLabel({ kind: 'chapter', number_label: '3', title: '' })).toBe('Chapter 3');
    expect(chapterRefLabel({ kind: 'prologue', number_label: null, title: '' })).toBe('prologue');
    expect(chapterRefLabel({ kind: 'back_matter', number_label: null, title: '' })).toBe('back matter');
    expect(chapterRefLabel({ kind: 'epilogue', number_label: null, title: 'Afterward' })).toBe('Afterward');
  });
});

describe('collisionMessage', () => {
  it('names the other entries', () => {
    expect(collisionMessage([])).toBe('');
    expect(collisionMessage(['A'])).toContain('Also used by A.');
    expect(collisionMessage(['A', 'B'])).toContain('A and B');
    expect(collisionMessage(['A', 'B', 'C'])).toContain('A, B and C');
  });
});

describe('templates', () => {
  it('has a character template that keeps the originally specified fields', () => {
    expect(templateFor('character')?.fields.map((f) => f.key)).toEqual(expect.arrayContaining(['role', 'age', 'goals', 'first_appearance']));
    expect(templateFor('place')).toBeNull();
  });
  it('sets and clears fields without disturbing others', () => {
    const f = withField({ role: 'mentor', extra: 1 }, 'age', '40');
    expect(f).toEqual({ role: 'mentor', extra: 1, age: '40' });
    expect(withField(f, 'role', '  ')).toEqual({ extra: 1, age: '40' });
  });
  it('reads non-string values as text', () => {
    expect(fieldText({ age: 40 }, 'age')).toBe('40');
    expect(fieldText({}, 'age')).toBe('');
  });
});

describe('filterEntriesByName', () => {
  const list = [e('Zed'), e('Mira Cole'), e('Amira'), e('mirage')];
  it('returns everything sorted for an empty query', () => {
    expect(filterEntriesByName(list, ' ').map((x) => x.name)).toEqual(['Amira', 'Mira Cole', 'mirage', 'Zed']);
  });
  it('matches case-insensitively with prefix matches first', () => {
    expect(filterEntriesByName(list, 'MIRA').map((x) => x.name)).toEqual(['Mira Cole', 'mirage', 'Amira']);
    expect(filterEntriesByName(list, 'xyz')).toEqual([]);
  });
});

describe('entry ordering', () => {
  it('puts ordered entries first, then name order', () => {
    const list = [
      { ...e('Zed'), id: 'b', sort_order: 1 },
      { ...e('Abe'), id: 'a', sort_order: 2 },
      { ...e('Mia'), id: 'c', sort_order: null },
      { ...e('Al'), id: 'd' }
    ];
    expect(groupEntries(list)[0].entries.map((x) => x.id)).toEqual(['b', 'a', 'd', 'c']);
  });
  it('moveInList', () => {
    expect(moveInList(['a', 'b', 'c'], 'b', -1)).toEqual(['b', 'a', 'c']);
    expect(moveInList(['a', 'b', 'c'], 'a', -1)).toBeNull();
    expect(moveInList(['a', 'b', 'c'], 'c', 1)).toBeNull();
    expect(moveInList(['a', 'b', 'c'], 'x', 1)).toBeNull();
  });
  it('dropInList', () => {
    expect(dropInList(['a', 'b', 'c'], 'c', 'a')).toEqual(['c', 'a', 'b']);
    expect(dropInList(['a', 'b', 'c'], 'a', 'a')).toBeNull();
  });
  it('canReorder', () => {
    expect(canReorder('all', '')).toBe(true);
    expect(canReorder('character', '')).toBe(false);
    expect(canReorder('all', '  x ')).toBe(false);
  });
  it('dropInList moves down, ignores unknown ids, and does not mutate', () => {
    const ids = ['a', 'b', 'c'];
    expect(dropInList(ids, 'a', 'c')).toEqual(['b', 'c', 'a']);
    expect(dropInList(ids, 'a', 'x')).toBeNull();
    expect(dropInList(ids, 'x', 'a')).toBeNull();
    expect(moveInList(ids, 'b', 1)).toEqual(['a', 'c', 'b']);
    expect(ids).toEqual(['a', 'b', 'c']);
  });
  it('breaks ties by id and respects differing sort_order', () => {
    const same = [
      { ...e('Same'), id: 'y', sort_order: 1 },
      { ...e('Same'), id: 'x', sort_order: 1 }
    ];
    expect(groupEntries(same)[0].entries.map((x) => x.id)).toEqual(['x', 'y']);
    const diff = [
      { ...e('A'), id: 'p', sort_order: 5 },
      { ...e('B'), id: 'q', sort_order: 2 }
    ];
    expect(groupEntries(diff)[0].entries.map((x) => x.id)).toEqual(['q', 'p']);
  });
  it('canReorder treats whitespace-only search as empty', () => {
    expect(canReorder('all', '   ')).toBe(true);
  });
});
