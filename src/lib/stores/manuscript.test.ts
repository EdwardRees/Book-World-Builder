import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { BookInfo, BookSummary, Chapter, ChapterSummary } from '$lib/types';

const info = (n: number): BookInfo => ({ world_id: 'w', book_id: `b${n}`, title: `Book ${n}`, subtitle: null, author: null, trim_size: '5x8' });
const summary = (n: number, order = n): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: order, trim_size: '5x8',
  chapter_count: 1, word_count: 0, last_edited: 't', cover_asset_id: null
});
const sum = (id: string): ChapterSummary => ({ id, position: 1, kind: 'chapter', number_label: '1', title: id, word_count: 0, status: 'draft' });
const chapter = (id: string, book: string): Chapter => ({
  ...sum(id), book_id: book, content: '{}', summary_text: null, pov_entry_id: null, location_entry_id: null, timeline_note: null, notes: '{}', updated_at: 't'
});

// chapters by book; the book each chapter lives in
let chaptersOf: Record<string, string[]>;
let activeId: string;
let books: BookSummary[];
const api = vi.hoisted(() => ({
  getBook: vi.fn(), listBooks: vi.fn(), setActiveBook: vi.fn(), listChapters: vi.fn(), createChapter: vi.fn(), getChapter: vi.fn(),
  createBook: vi.fn(), updateBook: vi.fn(), reorderBooks: vi.fn(), deleteBook: vi.fn(), saveChapterContent: vi.fn(),
  updateChapterBreakdown: vi.fn(), listShelf: vi.fn(), createStandaloneBook: vi.fn(), joinSeries: vi.fn(), leaveSeries: vi.fn()
}));
vi.mock('$lib/data', () => ({ data: api }));
import { manuscript } from './manuscript.svelte';

const bookOf = (id: string) => Object.keys(chaptersOf).find((b) => chaptersOf[b].includes(id))!;

beforeEach(() => {
  chaptersOf = { b1: ['c1', 'c2'], b2: ['d1'], b3: [] };
  activeId = 'b1';
  books = [summary(1), summary(2), summary(3)];
  for (const f of Object.values(api)) f.mockReset();
  api.getBook.mockImplementation(async () => info(Number(activeId.slice(1))));
  api.listBooks.mockImplementation(async () => books);
  api.setActiveBook.mockImplementation(async (id: string) => { activeId = id; return info(Number(id.slice(1))); });
  api.listChapters.mockImplementation(async (b: string) => chaptersOf[b].map(sum));
  api.getChapter.mockImplementation(async (id: string) => chapter(id, bookOf(id)));
  api.createChapter.mockImplementation(async ({ bookId }: { bookId: string }) => { chaptersOf[bookId].push('new-' + bookId); return sum('new-' + bookId); });
  api.saveChapterContent.mockResolvedValue({ word_count: 0, updated_at: 't', revision_created: false });
  api.listShelf.mockResolvedValue([]);
  manuscript.error = null;
});

describe('manuscript store with several books', () => {
  it('is not ready before init settles, and is ready after it, also when it fails', async () => {
    // a fresh module instance, so the answer does not depend on which test ran first
    vi.resetModules();
    const fresh = (await import('./manuscript.svelte')).manuscript;
    expect(fresh.ready).toBe(false);
    api.getBook.mockRejectedValueOnce(new Error('no db'));
    await fresh.init();
    expect(fresh.error).toContain('no db');
    expect(fresh.ready).toBe(true);
  });
  it('starts in the active book and lists every book', async () => {
    activeId = 'b2';
    await manuscript.init();
    expect(manuscript.error).toBeNull();
    expect(manuscript.ready).toBe(true);
    expect(manuscript.book?.book_id).toBe('b2');
    expect(manuscript.chapters.map((c) => c.id)).toEqual(['d1']);
    expect(manuscript.current?.id).toBe('d1');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b2', 'b3']);
  });

  it('switches books: persists the choice, swaps outline and chapter together, and flushes unsaved text first', async () => {
    await manuscript.init();
    manuscript.queueSave('c1', '{"type":"doc"}');
    await manuscript.switchBook('b2');
    expect(api.saveChapterContent).toHaveBeenCalledWith('c1', '{"type":"doc"}');
    expect(api.saveChapterContent.mock.invocationCallOrder[0]).toBeLessThan(api.setActiveBook.mock.invocationCallOrder[0]);
    expect(api.setActiveBook).toHaveBeenCalledWith('b2');
    expect(manuscript.book?.book_id).toBe('b2');
    expect(manuscript.chapters.map((c) => c.id)).toEqual(['d1']);
    expect(manuscript.current?.id).toBe('d1');
    await manuscript.switchBook('b2');
    expect(api.setActiveBook).toHaveBeenCalledTimes(1); // already active: nothing to do
  });

  it('gives an empty book its first chapter when switching to it', async () => {
    await manuscript.init();
    await manuscript.switchBook('b3');
    expect(api.createChapter).toHaveBeenCalledWith(expect.objectContaining({ bookId: 'b3', title: 'Untitled' }));
    expect(manuscript.chapters.map((c) => c.id)).toEqual(['new-b3']);
    expect(manuscript.current?.id).toBe('new-b3');
  });

  it('reports a failed switch and stays in the current book', async () => {
    await manuscript.init();
    api.setActiveBook.mockRejectedValueOnce('not found: book b9');
    await manuscript.switchBook('b9');
    expect(manuscript.error).toContain('not found');
    expect(manuscript.book?.book_id).toBe('b1');
    expect(manuscript.chapters.map((c) => c.id)).toEqual(['c1', 'c2']);
  });

  it('opening a chapter of another book makes that book active, so outline and editor agree', async () => {
    await manuscript.init();
    await manuscript.open('d1');
    expect(api.setActiveBook).toHaveBeenCalledWith('b2');
    expect(manuscript.book?.book_id).toBe('b2');
    expect(manuscript.chapters.map((c) => c.id)).toEqual(['d1']);
    expect(manuscript.current?.id).toBe('d1');
    // a chapter of the same book is just opened
    api.setActiveBook.mockClear();
    await manuscript.open('d1');
    expect(api.setActiveBook).not.toHaveBeenCalled();
  });

  it('adds new chapters to the active book after a cross-book open', async () => {
    await manuscript.init();
    await manuscript.open('d1');
    await manuscript.addChapter('chapter');
    expect(api.createChapter).toHaveBeenCalledWith(expect.objectContaining({ bookId: 'b2', afterId: 'd1' }));
  });

  it('renames the active book in both places and any other book in the list only', async () => {
    await manuscript.init();
    api.updateBook.mockImplementation(async (id: string, u: { title?: string }) => {
      books = books.map((b) => (b.book_id === id ? { ...b, title: u.title ?? b.title } : b));
      return { ...info(Number(id.slice(1))), title: u.title ?? 'x' };
    });
    await manuscript.updateAnyBook('b2', { title: 'Renamed two' });
    expect(manuscript.book?.title).toBe('Book 1');
    expect(manuscript.books[1].title).toBe('Renamed two');
    await manuscript.updateBook({ title: 'Renamed one' });
    expect(manuscript.book?.title).toBe('Renamed one');
    expect(manuscript.books[0].title).toBe('Renamed one');
  });

  it('deleting the active book loads the neighbour the backend picked; deleting another leaves the editor alone', async () => {
    await manuscript.init();
    api.deleteBook.mockImplementation(async (id: string) => {
      books = books.filter((b) => b.book_id !== id);
      delete chaptersOf[id];
      activeId = id === 'b1' ? 'b2' : activeId;
      return { impact: { chapter_count: 0, word_count: 0, cleared_references: 0 }, books, active: info(Number(activeId.slice(1))) };
    });
    await manuscript.deleteBook('b3');
    expect(api.deleteBook).toHaveBeenCalledWith('b3', true);
    expect(manuscript.book?.book_id).toBe('b1');
    expect(manuscript.current?.id).toBe('c1');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b2']);
    await manuscript.deleteBook('b1');
    expect(manuscript.book?.book_id).toBe('b2');
    expect(manuscript.chapters.map((c) => c.id)).toEqual(['d1']);
    expect(manuscript.current?.id).toBe('d1');
  });

  it('deleting a book of another world keeps the active world\'s book list', async () => {
    await manuscript.init();
    api.deleteBook.mockResolvedValueOnce({
      impact: { chapter_count: 0, word_count: 0, cleared_references: 0, world_deleted: false, entry_count: 0 },
      books: [{ ...summary(9), world_id: 'w2' }], active: info(1)
    });
    await manuscript.deleteBook('x1');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b2', 'b3']);
    expect(manuscript.book?.book_id).toBe('b1');
  });

  it('deleting the active book with its world loads the fresh book the backend made, in a new world', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    chaptersOf.fresh = [];
    api.deleteBook.mockResolvedValueOnce({
      impact: { chapter_count: 0, word_count: 0, cleared_references: 0, world_deleted: true, entry_count: 5 },
      books: [], active: { ...info(1), book_id: 'fresh', world_id: 'w-new', title: 'Untitled' }
    });
    books = [{ ...summary(1), book_id: 'fresh', world_id: 'w-new' }];
    await manuscript.deleteBook('b1');
    expect(manuscript.book?.book_id).toBe('fresh');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['fresh']);
  });
});

describe('commitBreakdown', () => {
  it('flushes another chapter\'s pending patch first, then saves the new one', async () => {
    await manuscript.init();
    api.updateChapterBreakdown.mockResolvedValue(undefined);
    manuscript.queueBreakdown('c2', { notes: '{"a":1}' });
    await manuscript.commitBreakdown('c1', { summary: 'x' });
    expect(api.updateChapterBreakdown.mock.calls).toEqual([['c2', { notes: '{"a":1}' }], ['c1', { summary: 'x' }]]);
    expect(manuscript.current?.id).toBe('c1');
    expect(manuscript.current?.summary_text).toBe('x');
  });
  it('does not throw when the save is rejected; it records the error and resyncs', async () => {
    await manuscript.init();
    api.updateChapterBreakdown.mockRejectedValue('nope');
    const before = manuscript.breakdownRejected;
    await manuscript.commitBreakdown('c1', { summary: 'x' });
    expect(manuscript.error).toBe('nope');
    expect(manuscript.breakdownRejected).toBe(before + 1);
    expect(manuscript.current?.summary_text).toBeNull();
  });
});

describe('reloadAfterReplace', () => {
  it('relists chapters and re-shows the current chapter, bumping version', async () => {
    await manuscript.init();
    const v = manuscript.version;
    api.listChapters.mockImplementation(async (b: string) => chaptersOf[b].map((id) => ({ ...sum(id), word_count: 42 })));
    api.getChapter.mockImplementation(async (id: string) => ({ ...chapter(id, bookOf(id)), content: '{"fresh":1}' }));
    await manuscript.reloadAfterReplace();
    expect(manuscript.version).toBe(v + 1);
    expect(manuscript.chapters.map((c) => c.word_count)).toEqual([42, 42]);
    expect(manuscript.current?.content).toBe('{"fresh":1}');
  });
  it('discards a stale pending autosave instead of writing it over the replaced text', async () => {
    vi.useFakeTimers();
    try {
      await manuscript.init();
      manuscript.queueSave('c1', '{"stale":1}');
      expect(manuscript.saveState).toBe('dirty');
      await manuscript.reloadAfterReplace();
      await vi.advanceTimersByTimeAsync(5000);
      expect(api.saveChapterContent).not.toHaveBeenCalled();
      expect(manuscript.saveState).toBe('saved');
    } finally {
      vi.useRealTimers();
    }
  });
  it('open refuses to switch chapters while a replace is running', async () => {
    await manuscript.init();
    manuscript.replacing = true;
    try {
      api.getChapter.mockClear();
      await manuscript.open('c2');
      expect(api.getChapter).not.toHaveBeenCalled();
      expect(manuscript.current?.id).toBe('c1');
    } finally {
      manuscript.replacing = false;
    }
    await manuscript.open('c2');
    expect(manuscript.current?.id).toBe('c2');
  });
  it('switchBook and deleteBook refuse while a replace is running', async () => {
    await manuscript.init();
    manuscript.replacing = true;
    try {
      api.setActiveBook.mockClear();
      api.deleteBook.mockClear();
      await manuscript.switchBook('b2');
      expect(api.setActiveBook).not.toHaveBeenCalled();
      expect(manuscript.book?.book_id).toBe('b1');
      expect(manuscript.error).toMatch(/replace is still running/i);
      await expect(manuscript.deleteBook('b1')).rejects.toThrow(/replace is still running/i);
      expect(api.deleteBook).not.toHaveBeenCalled();
    } finally {
      manuscript.replacing = false;
    }
    manuscript.error = null;
    await manuscript.switchBook('b2');
    expect(manuscript.book?.book_id).toBe('b2');
  });
  it('refreshes the book totals, and a failure there does not fail the reload', async () => {
    await manuscript.init();
    books = [{ ...summary(1), word_count: 99 }, summary(2), summary(3)];
    api.listBooks.mockClear();
    await manuscript.reloadAfterReplace();
    expect(api.listBooks).toHaveBeenCalledOnce();
    expect(manuscript.books[0].word_count).toBe(99);
    api.listBooks.mockRejectedValueOnce(new Error('offline'));
    await expect(manuscript.reloadAfterReplace()).resolves.toBeUndefined();
    expect(manuscript.current?.id).toBe('c1');
  });
  it('falls back to the first chapter when the current one vanished', async () => {
    await manuscript.init();
    await manuscript.open('c2');
    chaptersOf.b1 = ['c1'];
    api.getChapter.mockImplementation(async (id: string) => {
      if (id === 'c2') throw new Error('gone');
      return chapter(id, bookOf(id));
    });
    await manuscript.reloadAfterReplace();
    expect(manuscript.current?.id).toBe('c1');
    expect(manuscript.chapters.map((c) => c.id)).toEqual(['c1']);
  });
});

describe('worlds', () => {
  const other = (id: string): BookInfo => ({ ...info(Number(id.slice(1))), world_id: 'w2' });

  it('bumps worldEpoch when switching to a book of another world, not within the same world', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    await manuscript.switchBook('b2'); // same world
    expect(manuscript.worldEpoch).toBe(start);
    api.setActiveBook.mockImplementationOnce(async (id: string) => { activeId = id; return other(id); });
    await manuscript.switchBook('b3'); // another world
    expect(manuscript.book?.world_id).toBe('w2');
    expect(manuscript.worldEpoch).toBe(start + 1);
  });

  it('bumps worldEpoch when opening a chapter of a book in another world', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.setActiveBook.mockImplementationOnce(async (id: string) => { activeId = id; return other(id); });
    await manuscript.open('d1');
    expect(manuscript.book?.book_id).toBe('b2');
    expect(manuscript.worldEpoch).toBe(start + 1);
  });

  it('refreshes the shelf, and creating a standalone book refreshes it too', async () => {
    const shelf = [{ world_id: 'w', name: 'My World', is_series: true, books }];
    api.listShelf.mockResolvedValue(shelf);
    await manuscript.refreshShelf();
    expect(manuscript.shelf).toEqual(shelf);
    api.createStandaloneBook.mockResolvedValue(other('b9'));
    api.listShelf.mockClear();
    const b = await manuscript.createStandalone('Solo');
    expect(api.createStandaloneBook).toHaveBeenCalledWith('Solo', null, null);
    expect(b?.world_id).toBe('w2');
    expect(api.listShelf).toHaveBeenCalledTimes(1);
  });

  it('renaming a book (the active one or any) refreshes the shelf, so the header switcher shows the new title', async () => {
    await manuscript.init();
    const shelfNow = () => [{ world_id: 'w', name: 'My World', is_series: true, books: books.map((b) => ({ ...b })) }];
    api.listShelf.mockImplementation(async () => shelfNow());
    await manuscript.refreshShelf();
    api.updateBook.mockImplementation(async (id: string, u: { title?: string }) => {
      books = books.map((b) => (b.book_id === id ? { ...b, title: u.title ?? b.title } : b));
      return { ...info(Number(id.slice(1))), title: u.title ?? '' };
    });
    await manuscript.updateBook({ title: 'Renamed' });
    expect(manuscript.shelf[0].books.find((b) => b.book_id === 'b1')!.title).toBe('Renamed');
    await manuscript.updateAnyBook('b2', { title: 'Other' });
    expect(manuscript.shelf[0].books.find((b) => b.book_id === 'b2')!.title).toBe('Other');
  });
});

describe('joinSeries', () => {
  const inWorld = (n: number, world: string): BookSummary => ({ ...summary(n), world_id: world });

  it('the active book joining: follows it into the new world (worldEpoch bumps), keeps it active and open, lists its new world', async () => {
    activeId = 'b3';
    chaptersOf.b3 = ['e1'];
    await manuscript.init();
    const start = manuscript.worldEpoch;
    const opened = manuscript.current?.id;
    // after the join the backend reports b3 in world "s"; the old world is gone
    api.joinSeries.mockImplementation(async () => {
      api.getBook.mockImplementation(async () => ({ ...info(3), world_id: 's' }));
      api.listBooks.mockImplementation(async (w: string) => (w === 's' ? [inWorld(1, 's'), inWorld(3, 's')] : Promise.reject(new Error(`no world ${w}`))));
      return { world_id: 's', name: 'Saga', is_series: true, books: [inWorld(1, 's'), inWorld(3, 's')] };
    });
    const choices = [{ incoming_id: 'e', merge_into: null }];
    await manuscript.joinSeries('b3', 's', choices, null);
    expect(api.joinSeries).toHaveBeenCalledWith('b3', 's', choices, null);
    expect(manuscript.book?.book_id).toBe('b3');
    expect(manuscript.book?.world_id).toBe('s');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b3']);
    expect(manuscript.current?.id).toBe(opened);
    expect(api.listShelf).toHaveBeenCalled();
  });

  it('the active book joining reloads the open chapter, as a merge pointed its links at the series entries', async () => {
    activeId = 'b3';
    chaptersOf.b3 = ['e1'];
    await manuscript.init();
    const version = manuscript.version;
    api.joinSeries.mockImplementation(async () => {
      api.getBook.mockImplementation(async () => ({ ...info(3), world_id: 's' }));
      api.getChapter.mockImplementation(async (id: string) => ({ ...chapter(id, 'b3'), content: '{"merged":true}' }));
      return { world_id: 's', name: 'Saga', is_series: true, books: [inWorld(1, 's'), inWorld(3, 's')] };
    });
    await manuscript.joinSeries('b3', 's', [{ incoming_id: 'e', merge_into: 'x' }], null);
    expect(api.getChapter).toHaveBeenLastCalledWith('e1');
    expect(manuscript.current?.content).toBe('{"merged":true}');
    expect(manuscript.version).toBe(version + 1);
  });

  it('another book joining the active book\'s world: the active book stays, its world list gains the book and world pages reload', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.joinSeries.mockImplementation(async () => {
      books = [...books, inWorld(9, 'w')];
      return { world_id: 'w', name: 'Saga', is_series: true, books };
    });
    await manuscript.joinSeries('b9', 'w', [], null);
    expect(manuscript.book?.book_id).toBe('b1');
    expect(manuscript.books.map((b) => b.book_id)).toContain('b9');
    expect(manuscript.worldEpoch).toBe(start + 1);
  });

  it('a join elsewhere leaves the active book and its world alone', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.joinSeries.mockResolvedValue({ world_id: 'x', name: 'X', is_series: true, books: [] });
    await manuscript.joinSeries('b9', 'x', [], 'X');
    expect(manuscript.book?.world_id).toBe('w');
    expect(manuscript.worldEpoch).toBe(start);
  });

  it('a committed join still resolves when the re-sync reads fail; the world id falls back to the joined world', async () => {
    activeId = 'b3';
    chaptersOf.b3 = ['e1'];
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.joinSeries.mockImplementation(async () => {
      api.getBook.mockRejectedValue(new Error('read failed'));
      api.listBooks.mockRejectedValue(new Error('read failed'));
      api.listShelf.mockRejectedValue(new Error('read failed'));
      return { world_id: 's', name: 'Saga', is_series: true, books: [inWorld(1, 's'), inWorld(3, 's')] };
    });
    await expect(manuscript.joinSeries('b3', 's', [], null)).resolves.toMatchObject({ world_id: 's' });
    expect(manuscript.book?.book_id).toBe('b3');
    expect(manuscript.book?.world_id).toBe('s');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b3']);
  });

  it('a refused join changes nothing and rejects', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.joinSeries.mockRejectedValue('Two states for the same book');
    await expect(manuscript.joinSeries('b9', 'w', [], null)).rejects.toBe('Two states for the same book');
    expect(manuscript.worldEpoch).toBe(start);
    expect(manuscript.book?.book_id).toBe('b1');
  });
});

describe('leaveSeries', () => {
  const inWorld = (n: number, world: string, order = n): BookSummary => ({ ...summary(n, order), world_id: world });

  it('the active book leaving: follows it into its new world (worldEpoch bumps), keeps it active, re-reads the open chapter', async () => {
    activeId = 'b2';
    await manuscript.init();
    const start = manuscript.worldEpoch;
    const opened = manuscript.current?.id;
    const version = manuscript.version;
    // after the leave the backend reports b2 alone in world "n"; the series "w" keeps b1 and b3
    api.leaveSeries.mockImplementation(async () => {
      api.getBook.mockImplementation(async () => ({ ...info(2), world_id: 'n' }));
      api.listBooks.mockImplementation(async (w: string) => (w === 'n' ? [inWorld(2, 'n', 1)] : [summary(1), summary(3, 2)]));
      return { world_id: 'n', name: 'Book 2', is_series: false, books: [inWorld(2, 'n', 1)] };
    });
    api.getChapter.mockClear();
    await manuscript.leaveSeries('b2');
    expect(api.leaveSeries).toHaveBeenCalledWith('b2');
    expect(manuscript.book?.book_id).toBe('b2');
    expect(manuscript.book?.world_id).toBe('n');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b2']);
    // the leave rewrote links in the book's chapters to the copies, so the editor reloads the open chapter
    expect(manuscript.current?.id).toBe(opened);
    expect(api.getChapter).toHaveBeenCalledWith(opened);
    expect(manuscript.version).toBe(version + 1);
    expect(api.listShelf).toHaveBeenCalled();
  });

  it('another book leaving the active book\'s series: the active book stays, its world list loses the book and world pages reload', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.leaveSeries.mockImplementation(async () => {
      books = books.filter((b) => b.book_id !== 'b2');
      return { world_id: 'n', name: 'Book 2', is_series: false, books: [inWorld(2, 'n', 1)] };
    });
    await manuscript.leaveSeries('b2');
    expect(manuscript.book?.book_id).toBe('b1');
    expect(manuscript.book?.world_id).toBe('w');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b3']);
    expect(manuscript.worldEpoch).toBe(start + 1);
  });

  it('a leave in another series leaves the active book and its world alone', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.leaveSeries.mockResolvedValue({ world_id: 'n', name: 'Book 9', is_series: false, books: [inWorld(9, 'n', 1)] });
    await manuscript.leaveSeries('b9');
    expect(manuscript.book?.world_id).toBe('w');
    expect(manuscript.worldEpoch).toBe(start);
  });

  it('a committed leave still resolves when the re-sync reads fail; the world id falls back to the new world', async () => {
    activeId = 'b2';
    await manuscript.init();
    const start = manuscript.worldEpoch;
    const opened = manuscript.current?.id;
    api.leaveSeries.mockImplementation(async () => {
      api.getBook.mockRejectedValue(new Error('read failed'));
      api.getChapter.mockRejectedValue(new Error('read failed'));
      api.listBooks.mockRejectedValue(new Error('read failed'));
      api.listShelf.mockRejectedValue(new Error('read failed'));
      return { world_id: 'n', name: 'Book 2', is_series: false, books: [inWorld(2, 'n', 1)] };
    });
    await expect(manuscript.leaveSeries('b2')).resolves.toMatchObject({ world_id: 'n' });
    expect(manuscript.book?.book_id).toBe('b2');
    expect(manuscript.book?.world_id).toBe('n');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b2']);
    expect(manuscript.current?.id).toBe(opened);
  });

  it('a committed leave of another book still resolves when the reads fail; the active world\'s list drops it', async () => {
    await manuscript.init();
    api.leaveSeries.mockImplementation(async () => {
      api.listBooks.mockRejectedValue(new Error('read failed'));
      api.listShelf.mockRejectedValue(new Error('read failed'));
      return { world_id: 'n', name: 'Book 2', is_series: false, books: [inWorld(2, 'n', 1)] };
    });
    await expect(manuscript.leaveSeries('b2')).resolves.toMatchObject({ world_id: 'n' });
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b3']);
  });

  it('a refused leave changes nothing and rejects', async () => {
    await manuscript.init();
    const start = manuscript.worldEpoch;
    api.leaveSeries.mockRejectedValue('Only book of its world');
    await expect(manuscript.leaveSeries('b2')).rejects.toBe('Only book of its world');
    expect(manuscript.worldEpoch).toBe(start);
    expect(manuscript.book?.book_id).toBe('b1');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['b1', 'b2', 'b3']);
  });
});
