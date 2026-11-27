import { describe, expect, it } from 'vitest';
import { chapterOptions, factLabel, learnedText, revealText } from './knowledge';
import type { Fact, WorldChapter } from './types';

const ch = (id: string, book: string, n: string): WorldChapter => ({ id, book_id: book, book_title: `Book ${book}`, kind: 'chapter', number_label: n, title: '', position: 1 });
const fact = (over: Partial<Fact> = {}): Fact => ({ id: 'f', world_id: 'w', about_entry_id: null, about_entry_name: null, text: 'The queen lives', is_true: true, from_chapter_id: null, reveal_chapter_id: null, knower_count: 0, created_at: 't', updated_at: 't', ...over });

describe('knowledge helpers', () => {
  it('prefixes the book only in multi-book worlds', () => {
    expect(chapterOptions([ch('a', '1', '1'), ch('b', '1', '2')]).map((o) => o.label)).toEqual(['Chapter 1', 'Chapter 2']);
    expect(chapterOptions([ch('a', '1', '1'), ch('b', '2', '1')]).map((o) => o.label)).toEqual(['Book 1: Chapter 1', 'Book 2: Chapter 1']);
  });
  it('describes learned-at and reveal points, including a deleted chapter', () => {
    const cs = [ch('a', '1', '1')];
    expect(learnedText(cs, { learned_chapter_id: 'a', learned_cleared: false })).toBe('Chapter 1');
    expect(learnedText(cs, { learned_chapter_id: null, learned_cleared: false })).toBe('From the start');
    expect(learnedText(cs, { learned_chapter_id: null, learned_cleared: true })).toContain('deleted');
    expect(revealText(cs, { reveal_chapter_id: null })).toBe('From the start');
    expect(revealText(cs, { reveal_chapter_id: 'a' })).toBe('Chapter 1');
  });
  it('labels facts, marking lies and subjects and truncating', () => {
    expect(factLabel(fact({ is_true: false, about_entry_name: 'Aria' }))).toBe('The queen lives [lie or rumour] (about Aria)');
    expect(factLabel(fact({ text: 'x'.repeat(100) })).length).toBe(80);
  });
});
