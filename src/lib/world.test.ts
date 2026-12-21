import { describe, expect, it } from 'vitest';
import {
  canReorder,
  chapterRefLabel,
  collisionMessage,
  dropInList,
  filterEntriesByName,
  dropOnEntry,
  dropOnGroup,
  groupEntries,
  layoutOf,
  moveGroupInLayout,
  moveInLayout,
  moveInList,
  sortSlotsAlpha
} from './world';
import { fieldText, templateFor, withField } from './templates';
import type { EntryGroup, EntrySummary, EntryType } from './types';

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

describe('entry groups', () => {
  const grp = (id: string, name: string, sort_order: number, type: EntryType = 'character'): EntryGroup =>
    ({ id, world_id: 'w', type, name, sort_order, collapsed: false });
  const m = (name: string, group_id: string | null, sort_order: number): EntrySummary => ({ ...e(name), group_id, sort_order });
  const g1 = grp('g1', 'Smith', 1);
  const g2 = grp('g2', 'Harrow', 2);
  const a = m('a', 'g1', 1), b = m('b', 'g1', 2), c = m('c', 'g2', 3), d = m('d', null, 4);
  const all = [d, c, b, a];
  const names = (blocks: { group: EntryGroup | null; entries: EntrySummary[] }[]) =>
    blocks.map((x) => [x.group?.id ?? null, x.entries.map((y) => y.name)]);
  const slots = () => [
    { group_id: 'g1', entry_ids: ['a', 'b'] },
    { group_id: 'g2', entry_ids: ['c'] },
    { group_id: null, entry_ids: ['d'] }
  ];

  it('groupEntries makes blocks in group order, members in saved order, ungrouped last', () => {
    const [sec] = groupEntries(all, 'all', '', [g2, g1]);
    expect(names(sec.blocks)).toEqual([['g1', ['a', 'b']], ['g2', ['c']], [null, ['d']]]);
    expect(sec.entries.map((x) => x.name)).toEqual(['a', 'b', 'c', 'd']);
  });
  it('without groups there is one ungrouped block holding everything', () => {
    const [sec] = groupEntries([e('Bo'), e('Al')]);
    expect(names(sec.blocks)).toEqual([[null, ['Al', 'Bo']]]);
  });
  it('an unknown group id shows the entry as ungrouped', () => {
    const [sec] = groupEntries([m('x', 'gone', 1)], 'all', '', [g1]);
    expect(names(sec.blocks)).toEqual([['g1', []], [null, ['x']]]);
  });
  it('a search keeps matches under their group and hides empty blocks', () => {
    const [sec] = groupEntries(all, 'all', 'b', [g1, g2]);
    expect(names(sec.blocks)).toEqual([['g1', ['b']]]);
  });
  it('an empty group stays visible without a search and is hidden with one', () => {
    const empty = grp('g9', 'Nobody yet', 3);
    expect(names(groupEntries(all, 'all', '', [g1, g2, empty])[0].blocks)).toEqual([['g1', ['a', 'b']], ['g2', ['c']], ['g9', []], [null, ['d']]]);
    expect(names(groupEntries(all, 'all', 'a', [g1, g2, empty])[0].blocks)).toEqual([['g1', ['a']]]);
  });
  it('keeps an empty Ungrouped block when every entry is grouped, so there is somewhere to drop', () => {
    const [sec] = groupEntries([a, b, c], 'all', '', [g1, g2]);
    expect(names(sec.blocks)).toEqual([['g1', ['a', 'b']], ['g2', ['c']], [null, []]]);
    expect(names(groupEntries([a, b, c], 'all', 'a', [g1, g2])[0].blocks)).toEqual([['g1', ['a']]]);
  });
  it('layoutOf lists every group of the type (empty ones too) then the ungrouped slot', () => {
    const [sec] = groupEntries(all, 'all', '', [g1, g2]);
    const g3 = grp('g3', 'Empty', 3);
    const other = grp('p1', 'North', 1, 'place');
    expect(layoutOf(sec, [g1, g2, g3, other])).toEqual([...slots().slice(0, 2), { group_id: 'g3', entry_ids: [] }, slots()[2]]);
  });
  it('moveInLayout moves within a slot only', () => {
    expect(moveInLayout(slots(), 'a', 1)![0].entry_ids).toEqual(['b', 'a']);
    expect(moveInLayout(slots(), 'b', 1)).toBeNull();
    expect(moveInLayout(slots(), 'd', -1)).toBeNull();
    expect(moveInLayout(slots(), 'zzz', 1)).toBeNull();
  });
  it('dropOnEntry reorders in a slot and moves across slots before the target', () => {
    expect(dropOnEntry(slots(), 'a', 'b')![0].entry_ids).toEqual(['b', 'a']);
    const across = dropOnEntry(slots(), 'a', 'c')!;
    expect([across[0].entry_ids, across[1].entry_ids]).toEqual([['b'], ['a', 'c']]);
    expect(dropOnEntry(slots(), 'd', 'b')![0].entry_ids).toEqual(['a', 'd', 'b']);
    expect(dropOnEntry(slots(), 'a', 'a')).toBeNull();
  });
  it('dropOnGroup appends to the end of that slot (null = ungrouped)', () => {
    const out = dropOnGroup(slots(), 'd', 'g1')!;
    expect([out[0].entry_ids, out[2].entry_ids]).toEqual([['a', 'b', 'd'], []]);
    expect(dropOnGroup(slots(), 'a', null)![2].entry_ids).toEqual(['d', 'a']);
    expect(dropOnGroup(slots(), 'b', 'g1')).toBeNull();
    expect(dropOnGroup(slots(), 'a', 'g1')![0].entry_ids).toEqual(['b', 'a']);
  });
  it('moveGroupInLayout swaps neighbouring groups and never passes the ungrouped slot', () => {
    expect(moveGroupInLayout(slots(), 'g2', -1)!.map((x) => x.group_id)).toEqual(['g2', 'g1', null]);
    expect(moveGroupInLayout(slots(), 'g1', -1)).toBeNull();
    expect(moveGroupInLayout(slots(), 'g2', 1)).toBeNull();
  });
  it('sortSlotsAlpha sorts inside each slot, case-insensitively', () => {
    const byId = new Map([['p', e('pear')], ['A', e('Apple')], ['b', e('banana')]].map(([id, x]) => [id as string, { ...(x as EntrySummary), id: id as string }]));
    const out = sortSlotsAlpha([{ group_id: 'g1', entry_ids: ['p', 'b', 'A'] }, { group_id: null, entry_ids: ['b'] }], byId);
    expect(out[0].entry_ids).toEqual(['A', 'b', 'p']);
    expect(out[1].entry_ids).toEqual(['b']);
  });
  it('helpers never mutate their input', () => {
    const s = slots();
    const copy = JSON.stringify(s);
    moveInLayout(s, 'a', 1); dropOnEntry(s, 'a', 'c'); dropOnGroup(s, 'd', 'g1'); moveGroupInLayout(s, 'g2', -1);
    expect(JSON.stringify(s)).toBe(copy);
  });
});
