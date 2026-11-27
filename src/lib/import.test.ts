import { describe, expect, it } from 'vitest';
import { blockLabel, describeCounts, imageCounts, mergeChapters, needsCheck, noCounts, splitChapter, summarize, toReview, wordCount } from './import';
import type { ProposedChapter, TipTapNode } from './types';

const para = (t: string): TipTapNode => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const img = (alt: string): TipTapNode => ({ type: 'image', attrs: { assetId: 'a', alt, caption: '' } });
const prop = (title: string, ...blocks: TipTapNode[]): ProposedChapter => ({
  kind: 'chapter', number_label: '1', title, confidence: 0.9, needs_review: false, word_count: 0,
  content: { type: 'doc', content: blocks }, reason: 'Heading 1', flags: [], suggest_skip: false, counts: noCounts(), notes: null
});
const ch = (title: string, ...blocks: TipTapNode[]) => toReview(prop(title, ...blocks));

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

  it('merging adds counts, joins notes and drops stale length flags', () => {
    const a = ch('A', para('a'));
    a.counts = { ...noCounts(), notes: 1, images: 1 };
    a.flags = [{ code: 'short', message: 'Very short' }, { code: 'uncertain', message: 'keep me' }];
    a.notes = { type: 'doc', content: [para('note a')] };
    const b = ch('B', para('b'));
    b.counts = { ...noCounts(), notes: 2, tables: 1 };
    b.notes = { type: 'doc', content: [para('note b')] };
    const m = mergeChapters(a, b);
    expect(m.counts).toMatchObject({ notes: 3, images: 1, tables: 1 });
    expect(m.notes?.content).toHaveLength(2);
    expect(m.flags.map((f) => f.code)).toEqual(['uncertain']);
  });

  it('a merged item is included if either part was', () => {
    const skipped = toReview({ ...prop('Contents', para('x')), suggest_skip: true });
    expect(skipped.include).toBe(false);
    expect(mergeChapters(ch('A', para('a')), skipped).include).toBe(true);
    expect(mergeChapters(skipped, ch('A', para('a'))).include).toBe(true);
  });

  it('splits at a block', () => {
    const [a, b] = splitChapter(ch('A', para('one'), para('two three'), para('four')), 1);
    expect(a.content.content).toHaveLength(1);
    expect(b.content.content).toHaveLength(2);
    expect(b.needs_review).toBe(true);
    expect(b.reason).toBe('Manual split');
    expect(b.include).toBe(true);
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

  it('splitting recounts pictures for both halves', () => {
    const [a, b] = splitChapter(ch('A', img(''), para('x'), img('alt'), img('')), 2);
    expect([a.counts.images, a.counts.images_missing_alt]).toEqual([1, 1]);
    expect([b.counts.images, b.counts.images_missing_alt]).toEqual([2, 1]);
  });
});

describe('review findings', () => {
  it('counts images the way the export alt-text gate does: blank and whitespace alt are missing, ornaments are not images', () => {
    const doc = { type: 'doc' as const, content: [img(''), img('  '), img('ok'), { type: 'sceneBreak', attrs: { style: 'asset' } }, { type: 'bulletList', content: [{ type: 'listItem', content: [img('')] }] }] };
    expect(imageCounts(doc)).toEqual({ images: 4, missingAlt: 3 });
  });

  it('a suggested skip is information, not something to check; length flags and low confidence are', () => {
    expect(needsCheck(prop('A'))).toBe(false);
    expect(needsCheck({ ...prop('A'), flags: [{ code: 'skip', message: 'x' }] })).toBe(false);
    expect(needsCheck({ ...prop('A'), flags: [{ code: 'short', message: 'x' }] })).toBe(true);
    expect(needsCheck({ ...prop('A'), needs_review: true })).toBe(true);
  });

  it('summarizes only the items that will be imported', () => {
    const a = ch('A', para('one two'), img(''));
    a.counts = { ...noCounts(), tables: 1, notes: 2, comments: 3, images_skipped: 1 };
    const skipped = toReview({ ...prop('Contents', para('x y z')), suggest_skip: true, counts: { ...noCounts(), notes: 9 } });
    const s = summarize([a, skipped]);
    expect(s).toMatchObject({ included: 1, words: 2 + 0, tables: 1, notes: 2, comments: 3, images: 1, missingAlt: 1, skippedImages: 1 });
  });

  it('describes what an item holds in plain words', () => {
    const c = prop('A', img(''), img('x'));
    c.counts = { ...noCounts(), tables: 2, notes: 1, comments: 1, images_skipped: 1 };
    const d = describeCounts(c);
    expect(d).toContain('2 images, 1 without alt text');
    expect(d).toContain('1 image not imported');
    expect(d.some((x) => x.startsWith('2 tables'))).toBe(true);
    expect(d.some((x) => x.startsWith('1 footnote/endnote'))).toBe(true);
    expect(d.some((x) => x.startsWith('1 comment'))).toBe(true);
    expect(describeCounts(prop('B', para('x')))).toEqual([]);
  });

  it('labels blocks for the split list', () => {
    expect(blockLabel({ type: 'sceneBreak' })).toBe('* * *');
    expect(blockLabel(img(''))).toBe('[Image, no alt text]');
    expect(blockLabel(img('A map'))).toBe('[Image: A map]');
    expect(blockLabel({ type: 'paragraph' })).toBe('(empty)');
  });
});
