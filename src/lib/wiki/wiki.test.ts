import { describe, expect, it } from 'vitest';
import parity from '../wikilinks-parity.json';
import { extractLinks, normalizeTarget, scanTextLinks, splitTextLinks } from './links';
import { snippetParts, snippetText } from './snippet';
import { azGroups, azLetter, wikiHref } from './index';
import { resolveTargetText, suggestItems, type WikiTarget } from './suggest';

describe('purity of src/lib/wiki', () => {
  // Principle 4 (IDEA.md section 3): wiki components take props and callbacks only, so the V2 static export
  // can render them. They must not reach for app stores, the data adapter, the Tauri API or SvelteKit.
  const banned = [/\$lib\/stores/, /\$lib\/data/, /\$lib\/assets/, /@tauri-apps/, /\$app\//, /\$lib\/wikiData/];
  const sources = import.meta.glob<string>('./*.{svelte,ts}', { query: '?raw', import: 'default', eager: true });
  const files = Object.entries(sources).filter(([f]) => !f.endsWith('.test.ts'));
  const importLines = (src: string) => src.split('\n').filter((l) => /^\s*(import|export)\b.*\bfrom\b|^\s*import\s+['"]/.test(l));

  it('has files to check', () => {
    expect(files.filter(([f]) => f.endsWith('.svelte')).length).toBeGreaterThan(5);
  });

  for (const [f, src] of files) {
    it(`${f} imports no app state or I/O`, () => {
      for (const re of banned) {
        expect(importLines(src).filter((l) => re.test(l)), `${f} must not import ${re}`).toEqual([]);
      }
    });
  }

  it('the purity check itself catches a violation', () => {
    expect(importLines("import { data } from '$lib/data';").some((l) => banned.some((re) => re.test(l)))).toBe(true);
    expect(importLines("import { manuscript } from '$lib/stores/manuscript.svelte';").some((l) => banned.some((re) => re.test(l)))).toBe(true);
  });

  it('the editor extension stays free of app state too', () => {
    const ext = import.meta.glob<string>('../editor/extensions/wikilink.ts', { query: '?raw', import: 'default', eager: true });
    const src = Object.values(ext)[0];
    expect(src).toBeTruthy();
    for (const re of banned) expect(importLines(src).filter((l) => re.test(l))).toEqual([]);
  });
});

describe('wiki link parsing', () => {
  it('agrees with the shared Rust/TypeScript fixture', () => {
    for (const c of parity as { name: string; text: string; targets: string[] }[]) {
      expect(scanTextLinks(c.text), c.name).toEqual(c.targets);
    }
  });

  it('normalizes whitespace', () => {
    expect(normalizeTarget('  the \n  Ferrywoman ')).toBe('the Ferrywoman');
  });

  it('splits text into runs and links, keeping the original text', () => {
    expect(splitTextLinks('a [[B]] c [[  D  ]]')).toEqual([
      { text: 'a ' }, { link: 'B', raw: '[[B]]' }, { text: ' c ' }, { link: 'D', raw: '[[  D  ]]' }
    ]);
    expect(splitTextLinks('[[]] none')).toEqual([{ text: '[[]] none' }]);
    expect(splitTextLinks('')).toEqual([]);
  });

  it('extracts nodes and raw links from a document in order', () => {
    const doc = {
      type: 'doc',
      content: [
        { type: 'paragraph', content: [
          { type: 'text', text: 'Met ' },
          { type: 'wikiLink', attrs: { target: 'Mira', entryId: 'e1' } },
          { type: 'text', text: ' and [[Bran]]' }
        ] },
        { type: 'bulletList', content: [{ type: 'listItem', content: [{ type: 'paragraph', content: [{ type: 'text', text: '[[Deep]]' }] }] }] },
        { type: 'paragraph', content: [{ type: 'text', text: '[[split' }, { type: 'hardBreak' }, { type: 'text', text: 'line]]' }] },
        { type: 'paragraph', content: [{ type: 'wikiLink', attrs: { target: '  ' } }] }
      ]
    };
    expect(extractLinks(doc)).toEqual([
      { target: 'Mira', entryId: 'e1' }, { target: 'Bran', entryId: null }, { target: 'Deep', entryId: null }
    ]);
    expect(extractLinks({ type: 'doc' })).toEqual([]);
  });
});

describe('snippets', () => {
  it('splits marked text into safe runs', () => {
    expect(snippetParts('a \u0001hit\u0002 b <b>x</b>')).toEqual([
      { text: 'a ', hit: false }, { text: 'hit', hit: true }, { text: ' b <b>x</b>', hit: false }
    ]);
    expect(snippetParts('')).toEqual([]);
    expect(snippetParts('stray \u0002 end')).toEqual([{ text: 'stray ', hit: false }, { text: ' end', hit: false }]);
    expect(snippetText('a \u0001hit\u0002')).toBe('a hit');
  });
});

describe('index helpers', () => {
  it('groups A-Z ignoring case and accents, with # last', () => {
    const g = azGroups([{ name: 'zed' }, { name: 'Élan' }, { name: 'amy' }, { name: '9 Lives' }, { name: 'Adam' }]);
    expect(g.map((x) => x.letter)).toEqual(['A', 'E', 'Z', '#']);
    expect(g[0].entries.map((e) => e.name)).toEqual(['Adam', 'amy']);
    expect(azLetter('  ?odd')).toBe('#');
  });

  it('encodes slugs in wiki URLs', () => {
    expect(wikiHref('mira-cole')).toBe('/wiki/mira-cole');
    expect(wikiHref('zoës home')).toBe('/wiki/zo%C3%ABs%20home');
  });
});

describe('suggestions', () => {
  const t = (entryId: string, name: string, text: string = name): WikiTarget => ({ entryId, name, text, type: 'character' });
  const targets = [t('a', 'Mira Cole'), t('a', 'Mira Cole', 'the Ferrywoman'), t('b', 'Bran'), t('c', 'Zed')];

  it('matches names and aliases, prefix first', () => {
    expect(suggestItems(targets, 'fer').map((i) => i.text)).toEqual(['the Ferrywoman', 'fer']); // then "use as typed"
    expect(suggestItems(targets, 'mi').map((i) => i.text)).toContain('Mira Cole');
    // a query matching the entry's name finds it through its alias too
    expect(suggestItems(targets, 'mira').map((i) => i.text)).toEqual(['Mira Cole', 'the Ferrywoman', 'mira']);
  });

  it('describes aliases and offers the text as typed when nothing matches exactly', () => {
    const items = suggestItems(targets, 'Nobody');
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({ text: 'Nobody', entryId: null });
    expect(suggestItems(targets, 'ferry')[0].detail).toBe('alias of Mira Cole');
    expect(suggestItems(targets, 'bran').map((i) => i.entryId)).toEqual(['b']);
  });

  it('lists everything (capped) for an empty query', () => {
    const many = Array.from({ length: 20 }, (_, i) => t(`e${i}`, `Name ${String(i).padStart(2, '0')}`));
    expect(suggestItems(many, '')).toHaveLength(8);
  });

  it('resolves link text ignoring case and spacing, preferring names over aliases', () => {
    expect(resolveTargetText(targets, ' THE   ferrywoman ')).toBe('a');
    expect(resolveTargetText(targets, 'zed')).toBe('c');
    expect(resolveTargetText(targets, 'nobody')).toBeNull();
    expect(resolveTargetText(targets, '')).toBeNull();
    expect(resolveTargetText([t('x', 'Other', 'Will'), t('y', 'Will')], 'will')).toBe('y');
  });
});
