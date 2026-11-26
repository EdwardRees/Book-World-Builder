import { describe, expect, it } from 'vitest';
import { mergeChapters, splitChapter, wordCount } from './import';
import type { ProposedChapter, TipTapNode } from './types';

const para = (t: string): TipTapNode => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const ch = (title: string, ...blocks: TipTapNode[]): ProposedChapter => ({
  kind: 'chapter', number_label: '1', title, confidence: 0.9, needs_review: false, word_count: 0,
  content: { type: 'doc', content: blocks }
});

describe('import review helpers', () => {
  it('counts words across blocks', () => {
    expect(wordCount(ch('x', para('one two'), para('three')).content)).toBe(3);
  });

  it('merges into the earlier chapter, keeping its heading', () => {
    const m = mergeChapters(ch('A', para('a b')), ch('B', { type: 'paragraph' }, para('c')));
    expect(m.title).toBe('A');
    expect(m.content.content).toHaveLength(2);
    expect(m.word_count).toBe(3);
  });

  it('splits at a block', () => {
    const [a, b] = splitChapter(ch('A', para('one'), para('two three'), para('four')), 1);
    expect(a.content.content).toHaveLength(1);
    expect(b.content.content).toHaveLength(2);
    expect(b.needs_review).toBe(true);
  });

  it('splitting at a heading promotes it to the new chapter title', () => {
    const h: TipTapNode = { type: 'heading', attrs: { level: 3 }, content: [{ type: 'text', text: 'The Storm' }] };
    const [, b] = splitChapter(ch('A', para('one'), h, para('rain')), 1);
    expect(b.title).toBe('The Storm');
    expect(b.content.content).toHaveLength(1);
  });

  it('never produces an empty document', () => {
    const [a] = splitChapter(ch('A', para('one'), para('two')), 0);
    expect(a.content.content).toEqual([{ type: 'paragraph' }]);
  });
});
