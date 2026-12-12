import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Chapter } from '$lib/types';
import { replaceInDoc } from '$lib/findReplace';

const doc = (text: string) => JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text }] }] });
const chapter = (id: string, text: string): Chapter => ({
  id, position: 1, kind: 'chapter', number_label: id.slice(1), title: `T${id}`, word_count: 0, status: 'draft',
  book_id: 'b1', content: doc(text), summary_text: null, pov_entry_id: null, location_entry_id: null, timeline_note: null, notes: '{}', updated_at: `u-${id}`
});
const texts: Record<string, string> = { c1: 'cat and cat', c2: 'dog', c3: 'a cat' };
const api = vi.hoisted(() => ({ getChapter: vi.fn(), replaceInChapters: vi.fn(), listChapters: vi.fn() }));
vi.mock('$lib/data', () => ({ data: api }));
import { scanBook, replaceInBook } from './findBook';

const opts = { caseSensitive: false, wholeWord: false };

beforeEach(() => {
  for (const f of Object.values(api)) f.mockReset();
  api.getChapter.mockImplementation(async (id: string) => chapter(id, texts[id]));
  api.replaceInChapters.mockResolvedValue([]);
});

describe('scanBook', () => {
  it('counts per chapter in order, with zero-match chapters at 0', async () => {
    const scan = await scanBook('b1', ['c1', 'c2', 'c3'], 'cat', opts);
    expect(api.getChapter.mock.calls.map((c) => c[0])).toEqual(['c1', 'c2', 'c3']);
    expect(scan.chapters.map((c) => c.count)).toEqual([2, 0, 1]);
    expect(scan.total).toBe(3);
    expect(scan.chapters[0]).toMatchObject({ id: 'c1', title: 'Tc1', label: 'Chapter 1. Tc1', updated_at: 'u-c1', content: doc('cat and cat') });
  });
  it('treats a chapter with malformed content as zero matches', async () => {
    api.getChapter.mockImplementation(async (id: string) => (id === 'c2' ? { ...chapter(id, ''), content: 'not json' } : chapter(id, texts[id])));
    const scan = await scanBook('b1', ['c1', 'c2', 'c3'], 'cat', opts);
    expect(scan.chapters.map((c) => c.count)).toEqual([2, 0, 1]);
    expect(scan.total).toBe(3);
  });
  it('returns an empty scan for an empty query', async () => {
    const scan = await scanBook('b1', ['c1'], '', opts);
    expect(scan.total).toBe(0);
    expect(scan.chapters.every((c) => c.count === 0)).toBe(true);
    expect(api.replaceInChapters).not.toHaveBeenCalled();
  });
});

describe('scanBook with a replacement', () => {
  it('counts per chapter only the matches a replace would change, keeping the find counts', async () => {
    texts.c4 = 'Cat and cat';
    try {
      const scan = await scanBook('b1', ['c4', 'c2', 'c1'], 'cat', opts, 'cat');
      expect(scan.chapters.map((c) => c.count)).toEqual([2, 0, 2]);
      expect(scan.chapters.map((c) => c.replaceCount)).toEqual([1, 0, 0]);
      expect(scan.total).toBe(4);
      expect(scan.replaceTotal).toBe(1);
      const r = await replaceInBook('b1', scan, 'cat', 'cat', opts);
      expect(r).toEqual({ replaced: scan.replaceTotal, chapters: 1 });
      expect(api.replaceInChapters.mock.calls[0][1].map((e: { chapter_id: string }) => e.chapter_id)).toEqual(['c4']);
    } finally {
      delete texts.c4;
    }
  });
});

describe('replaceInBook', () => {
  it('sends edits only for chapters with matches', async () => {
    const scan = await scanBook('b1', ['c1', 'c2', 'c3'], 'cat', opts);
    const r = await replaceInBook('b1', scan, 'cat', 'fox', opts);
    const expected = (id: string) => JSON.stringify(replaceInDoc(JSON.parse(doc(texts[id])), 'cat', 'fox', opts).doc);
    expect(api.replaceInChapters).toHaveBeenCalledTimes(1);
    expect(api.replaceInChapters).toHaveBeenCalledWith('b1', [
      { chapter_id: 'c1', content: expected('c1'), expected_updated_at: 'u-c1' },
      { chapter_id: 'c3', content: expected('c3'), expected_updated_at: 'u-c3' }
    ]);
    expect(r).toEqual({ replaced: 3, chapters: 2 });
  });
  it('propagates a backend rejection and calls nothing else', async () => {
    const scan = await scanBook('b1', ['c1'], 'cat', opts);
    api.getChapter.mockClear();
    api.replaceInChapters.mockRejectedValue('Chapter changed since the scan');
    await expect(replaceInBook('b1', scan, 'cat', 'fox', opts)).rejects.toThrow('Chapter changed since the scan');
    expect(api.replaceInChapters).toHaveBeenCalledTimes(1);
    expect(api.getChapter).not.toHaveBeenCalled();
    expect(api.listChapters).not.toHaveBeenCalled();
  });
  it('does not call the backend when nothing matches', async () => {
    const scan = await scanBook('b1', ['c2'], 'cat', opts);
    expect(await replaceInBook('b1', scan, 'cat', 'fox', opts)).toEqual({ replaced: 0, chapters: 0 });
    expect(api.replaceInChapters).not.toHaveBeenCalled();
  });
});
