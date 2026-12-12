import { describe, it, expect } from 'vitest';
import { findInString, countInDoc, replaceInDoc, DEFAULT_FIND_OPTIONS } from './findReplace';
import type { TipTapNode } from './types';

const ci = { caseSensitive: false, wholeWord: false };
const cs = { caseSensitive: true, wholeWord: false };
const ww = { caseSensitive: false, wholeWord: true };

describe('findInString', () => {
  it('defaults are both off', () => {
    expect(DEFAULT_FIND_OPTIONS).toEqual(ci);
  });
  it('matches case-insensitively or sensitively', () => {
    const t = 'The cat sat on the Cat mat';
    expect(findInString(t, 'cat', ci)).toEqual([{ from: 4, to: 7 }, { from: 19, to: 22 }]);
    expect(findInString(t, 'cat', cs)).toEqual([{ from: 4, to: 7 }]);
  });
  it('whole word uses letter/number/mark boundaries', () => {
    const t = "cat concatenate cat's cat2 café";
    expect(findInString(t, 'cat', ww)).toEqual([{ from: 0, to: 3 }, { from: 16, to: 19 }]);
    expect(findInString(t, 'caf', ww)).toEqual([]);
    expect(findInString(t, 'café', ww)).toHaveLength(1);
  });
  it('does not overlap matches', () => {
    expect(findInString('aaa', 'aa', ci)).toEqual([{ from: 0, to: 2 }]);
  });
  it('empty query finds nothing', () => {
    expect(findInString('abc', '', ci)).toEqual([]);
  });
  it('keeps offsets in the original text when lower-casing changes length', () => {
    // 'İ' lower-cases to two UTF-16 units ('i' + combining dot)
    const t = 'İx cat';
    expect(findInString(t, 'cat', ci)).toEqual([{ from: 3, to: 6 }]);
    expect(findInString(t, 'x', ci)).toEqual([{ from: 1, to: 2 }]);
  });
});

const bold = { type: 'bold' };
const txt = (text: string, marks?: unknown[]): TipTapNode => (marks ? { type: 'text', text, marks } : { type: 'text', text });
const para = (...c: TipTapNode[]): TipTapNode => ({ type: 'paragraph', content: c });

describe('countInDoc', () => {
  it('counts across nested containers and ignores atoms', () => {
    const doc: TipTapNode = {
      type: 'doc',
      content: [
        { type: 'heading', attrs: { level: 1 }, content: [txt('Cat')] },
        { type: 'letter', content: [para(txt('a cat'))] },
        { type: 'textThread', content: [{ type: 'textMessage', content: [
          { type: 'textSender', content: [txt('cat')] },
          { type: 'textBody', content: [txt('cat cat')] },
        ] }] },
        para({ type: 'wikiLink', attrs: { label: 'cat' } }),
      ],
    };
    expect(countInDoc(doc, 'cat', ci)).toBe(5);
  });
});

describe('replaceInDoc', () => {
  it('replaces per text node, keeping marks', () => {
    const doc: TipTapNode = { type: 'doc', content: [para(txt('The cat ', [bold]), txt('cat'))] };
    const r = replaceInDoc(doc, 'cat', 'dog', ci);
    expect(r.count).toBe(2);
    expect(r.doc.content![0].content).toEqual([txt('The dog ', [bold]), txt('dog')]);
    // original untouched
    expect(doc.content![0].content![1].text).toBe('cat');
  });
  it('does not match across text nodes', () => {
    const doc: TipTapNode = { type: 'doc', content: [para(txt('ca'), txt('t', [bold]))] };
    expect(replaceInDoc(doc, 'cat', 'dog', ci).count).toBe(0);
    expect(countInDoc(doc, 'cat', ci)).toBe(0);
  });
  it('applies once per original match', () => {
    const doc: TipTapNode = { type: 'doc', content: [para(txt('cat cat'))] };
    const r = replaceInDoc(doc, 'cat', 'concat', ci);
    expect(r.count).toBe(2);
    expect(r.doc.content![0].content![0].text).toBe('concat concat');
  });
  it('empty replacement deletes and drops emptied text nodes', () => {
    const doc: TipTapNode = { type: 'doc', content: [para(txt('x'), txt('cat', [bold]), txt('cat y'))] };
    const r = replaceInDoc(doc, 'cat', '', ci);
    expect(r.count).toBe(2);
    expect(r.doc.content![0].content).toEqual([txt('x'), txt(' y')]);
  });
  it('identical replacement is a no-op and uncounted', () => {
    const doc: TipTapNode = { type: 'doc', content: [para(txt('cat Cat'))] };
    const r = replaceInDoc(doc, 'cat', 'cat', cs);
    expect(r.count).toBe(0);
    expect(r.doc.content![0].content![0].text).toBe('cat Cat');
    // case-insensitive: only the differing match counts
    expect(replaceInDoc(doc, 'cat', 'cat', ci).count).toBe(1);
  });
});
