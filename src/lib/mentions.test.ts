import { describe, expect, it } from 'vitest';
import { Schema } from '@tiptap/pm/model';
import { Matcher, type AliasDef } from './mentions';
import parity from './mentions-parity.json';
import { buildDecorations, findDocMatches, type MentionConfig } from './editor/extensions/mentions';

const def = (entryId: string, alias: string, caseSensitive = false, ambiguous = false): AliasDef => ({ entryId, alias, caseSensitive, ambiguous });
const simple = (id: string, alias: string) => def(id, alias);
/** entry id -> count, sorted. */
const counts = (defs: AliasDef[], text: string) =>
  Object.fromEntries(new Matcher(defs).summarize(text).entries.map((e) => [e.entryId, e.mentionCount]));
const spans = (defs: AliasDef[], text: string) => new Matcher(defs).scan(text).map((m) => text.slice(m.start, m.end));

describe('Matcher', () => {
  it('handles empty text and an empty alias list', () => {
    expect(new Matcher([]).scan('Mira walked')).toEqual([]);
    expect(new Matcher([]).isEmpty).toBe(true);
    expect(new Matcher([simple('a', 'Mira')]).scan('')).toEqual([]);
    expect(new Matcher([simple('a', '  '), simple('b', '?!')]).isEmpty).toBe(true);
  });

  it('highlights exactly the name, not the possessive suffix', () => {
    expect(spans([simple('a', 'Mira')], "Mira's cat, Mira’s dog")).toEqual(['Mira', 'Mira']);
    expect(spans([simple('a', 'Williams')], "the Williams' house")).toEqual(['Williams']);
  });

  it('matches whole words, case-insensitively by default', () => {
    expect(counts([simple('a', 'Mira')], 'mira MIRA Miranda Mirador')).toEqual({ a: 2 });
  });

  it('is longest-first and never double counts', () => {
    const defs = [simple('a', 'Mira'), simple('b', 'Mira Cole'), simple('c', 'Cole')];
    expect(spans(defs, 'Mira Cole arrived. Cole left.')).toEqual(['Mira Cole', 'Cole']);
  });

  it('honours case sensitivity for common-word names', () => {
    const defs = [def('w', 'Will', true), def('g', 'Grace', true)];
    expect(spans(defs, 'I will go. Will came. Say grace. Grace smiled.')).toEqual(['Will', 'Grace']);
  });

  it('keeps ambiguous matches separate from credited ones', () => {
    const defs = [def('a', 'Mara', false, true), def('b', 'Mara', false, true)];
    const [m] = new Matcher(defs).scan('Mara spoke.');
    expect(m.entryIds).toEqual([]);
    expect(m.ambiguous).toBe(true);
    expect(m.candidates).toEqual(['a', 'b']);
  });

  it('does not match multi-word aliases across newlines', () => {
    expect(spans([simple('f', 'the Ferrywoman')], 'the\nFerrywoman')).toEqual([]);
    expect(spans([simple('f', 'the Ferrywoman')], 'the   Ferrywoman')).toEqual(['the   Ferrywoman']);
  });

  it('handles unicode and curly apostrophes in aliases', () => {
    expect(counts([simple('a', 'Éowyn'), simple('d', '李明')], '“Éowyn,” 李明 smiled. ÉOWYN!')).toEqual({ a: 2, d: 1 });
    expect(counts([simple('a', 'O’Brien')], "O'Brien and O’Brien’s")).toEqual({ a: 2 });
  });

  it('is fast enough for a whole chapter', () => {
    const defs = Array.from({ length: 300 }, (_, i) => simple(`e${i}`, `Name${i} Surname${i}`)).concat(simple('m', 'Mira'));
    const text = 'Mira walked past the old house and wondered, again and again. '.repeat(2000);
    const t0 = performance.now();
    expect(new Matcher(defs).scan(text).length).toBe(2000);
    expect(performance.now() - t0).toBeLessThan(2000);
  });
});

describe('parity with the Rust scanner (src/lib/mentions-parity.json)', () => {
  type Case = {
    name: string;
    aliases: { entry: string; alias: string; caseSensitive: boolean; ambiguous: boolean }[];
    text: string;
    entries: [string, number][];
    ambiguous: { alias: string; count: number; candidates: string[] }[];
    firstOffsets?: Record<string, number>;
  };
  for (const c of parity as Case[]) {
    it(c.name, () => {
      const r = new Matcher(c.aliases.map((a) => def(a.entry, a.alias, a.caseSensitive, a.ambiguous))).summarize(c.text);
      expect(r.entries.map((e) => [e.entryId, e.mentionCount]).sort()).toEqual([...c.entries].sort());
      for (const [id, off] of Object.entries(c.firstOffsets ?? {})) {
        expect(r.entries.find((e) => e.entryId === id)?.firstOffset).toBe(off);
      }
      expect(r.ambiguous).toEqual(c.ambiguous);
    });
  }
});

describe('document decorations', () => {
  const schema = new Schema({
    nodes: {
      doc: { content: 'paragraph+' },
      paragraph: { content: 'inline*', group: 'block' },
      text: { group: 'inline' },
      hard_break: { inline: true, group: 'inline', selectable: false }
    },
    marks: { em: {} }
  });
  const p = (...c: ReturnType<typeof schema.text>[]) => schema.node('paragraph', null, c);
  const cfg = (defs: AliasDef[], extra: Partial<MentionConfig> = {}): MentionConfig => ({
    matcher: new Matcher(defs),
    entries: new Map([
      ['f', { name: 'Ferrywoman', type: 'character' }],
      ['m', { name: 'Mira', type: 'character' }]
    ]),
    enabled: true,
    filterEntryId: null,
    ...extra
  });

  it('maps matches to document positions without crossing paragraphs', () => {
    const doc = schema.node('doc', null, [p(schema.text('the')), p(schema.text('Ferrywoman. Mira')), p(schema.text('the Ferrywoman'))]);
    const found = findDocMatches(doc, new Matcher([simple('f', 'the Ferrywoman'), simple('m', 'Mira')]));
    expect(found.map((f) => doc.textBetween(f.from, f.to))).toEqual(['Mira', 'the Ferrywoman']);
  });

  it('matches across mark boundaries within one paragraph', () => {
    const doc = schema.node('doc', null, [p(schema.text('the '), schema.text('Ferry', [schema.marks.em.create()]), schema.text('woman sat'))]);
    const found = findDocMatches(doc, new Matcher([simple('f', 'the Ferrywoman')]));
    expect(found.map((f) => doc.textBetween(f.from, f.to))).toEqual(['the Ferrywoman']);
  });

  it('a hard break stops a multi-word match', () => {
    const doc = schema.node('doc', null, [p(schema.text('the'), schema.nodes.hard_break.create(), schema.text('Ferrywoman Mira'))]);
    const found = findDocMatches(doc, new Matcher([simple('f', 'the Ferrywoman'), simple('m', 'Mira')]));
    expect(found.map((f) => doc.textBetween(f.from, f.to))).toEqual(['Mira']);
  });

  it('builds decorations, honouring toggle and entry filter, without touching the doc', () => {
    const doc = schema.node('doc', null, [p(schema.text('Mira met the Ferrywoman.'))]);
    const before = doc.toJSON();
    const defs = [simple('m', 'Mira'), simple('f', 'the Ferrywoman')];
    const all = buildDecorations(doc, cfg(defs)).find();
    expect(all).toHaveLength(2);
    expect(buildDecorations(doc, cfg(defs, { enabled: false })).find()).toHaveLength(0);
    const only = buildDecorations(doc, cfg(defs, { filterEntryId: 'm' })).find();
    expect(only).toHaveLength(1);
    expect(doc.textBetween(only[0].from, only[0].to)).toBe('Mira');
    expect(doc.toJSON()).toEqual(before);
  });

  it('draws ambiguous-only matches in a separate, non-interactive style', () => {
    const doc = schema.node('doc', null, [p(schema.text('Mara waved.'))]);
    const defs = [def('m', 'Mara', false, true), def('f', 'Mara', false, true)];
    const decos = buildDecorations(doc, cfg(defs)).find();
    expect(decos).toHaveLength(1);
    expect((decos[0] as unknown as { type: { attrs: Record<string, string> } }).type.attrs.class).toBe('mention-ambiguous');
    expect(buildDecorations(doc, cfg(defs, { filterEntryId: 'm' })).find()).toHaveLength(0);
  });
});
