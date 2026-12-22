// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookSummary, DeleteImpact } from '$lib/types';
import type { ShelfItem } from '$lib/bookshelf';
import BookManager from './BookManager.svelte';

const mk = (n: number, over: Partial<BookSummary> = {}): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8',
  chapter_count: n * 2, word_count: n * 1000, last_edited: '2026-03-03T12:00:00.000Z', cover_asset_id: null, ...over
});

let books: BookSummary[];
const impact: DeleteImpact = { chapter_count: 4, word_count: 2000, cleared_references: 3, world_deleted: false, entry_count: 0 };
const cb = {
  oncreate: vi.fn(async (_t: string, _s: string | null, _a: string | null) => {}),
  onupdate: vi.fn(async (_id: string, _u: { title: string; subtitle: string | null; author: string | null }) => {}),
  onmove: vi.fn(async (_w: string, _id: string, _d: -1 | 1) => {}),
  ondelete: vi.fn(async (_id: string) => {}),
  onimpact: vi.fn(async (_id: string) => impact),
  onopen: vi.fn()
};
let app: ReturnType<typeof mount> | undefined;
const series = (bs: BookSummary[], name = 'The Saga'): ShelfItem => ({ kind: 'series', worldId: 'w', name, books: bs });

beforeEach(() => {
  books = [mk(1, { subtitle: 'The start', author: 'A. Writer' }), mk(2), mk(3)];
  for (const f of Object.values(cb)) f.mockClear();
  cb.onimpact.mockImplementation(async () => impact);
  app = mount(BookManager, { target: document.body, props: { items: [series(books)], activeId: 'b2', ...cb } });
  flushSync();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const settle = async () => { for (let i = 0; i < 6; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const card = (id: string) => document.querySelector<HTMLElement>(`[data-book="${id}"]`)!;
const btn = (id: string, act: string) => card(id).querySelector<HTMLButtonElement>(`[data-act="${act}"]`)!;
const text = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(t))!;
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
const labelled = (scope: ParentNode, label: string) => [...scope.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(label))!.querySelector('input')!;

describe('BookManager cards', () => {
  it('lists books in order with title, chapters, words, last edited and the active marker', () => {
    const items = [...document.querySelectorAll('ol.books > li')];
    expect(items.map((li) => li.querySelector('h4')!.textContent!.replace(/\s+/g, ' ').trim())).toEqual(['1. Book 1', '2. Book 2 Active', '3. Book 3']);
    const first = card('b1').textContent!;
    expect(first).toContain('The start');
    expect(first).toContain('by A. Writer');
    expect(first).toMatch(/Chapters\s*2/);
    expect(first).toMatch(/Words\s*1,000/);
    expect(first).toMatch(/Last edited\s*Mar 3, 2026/);
    expect(btn('b2', 'open').textContent).toContain('Continue writing');
    expect(btn('b1', 'open').textContent).toContain('Open');
  });

  it('every action button names its book for screen readers', () => {
    expect(btn('b3', 'up').textContent).toContain('Book 3');
    expect(btn('b3', 'delete').textContent).toContain('Book 3');
  });

  it('opens a book', () => {
    btn('b3', 'open').click();
    expect(cb.onopen).toHaveBeenCalledWith('b3');
  });
});

describe('reordering', () => {
  it('has move buttons that are disabled at the ends', () => {
    expect(btn('b1', 'up').disabled).toBe(true);
    expect(btn('b1', 'down').disabled).toBe(false);
    expect(btn('b3', 'down').disabled).toBe(true);
    expect(btn('b2', 'up').disabled || btn('b2', 'down').disabled).toBe(false);
  });
  it('moves with the buttons and announces the new position', async () => {
    btn('b2', 'up').click();
    await settle();
    expect(cb.onmove).toHaveBeenCalledWith('w', 'b2', -1);
    expect(document.querySelector('[role=status]')!.textContent).toBe('Moved “Book 2” to position 1 of 3.');
    cb.onmove.mockClear();
    btn('b2', 'down').click();
    await settle();
    expect(cb.onmove).toHaveBeenCalledWith('w', 'b2', 1);
  });
  it('shows an error when the move fails', async () => {
    cb.onmove.mockRejectedValueOnce('Reorder failed');
    btn('b2', 'up').click();
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toBe('Reorder failed');
  });
});

describe('renaming', () => {
  it('opens a form with the current values and saves trimmed edits', async () => {
    btn('b1', 'rename').click();
    await settle();
    const form = card('b1').querySelector('form')!;
    expect(labelled(form, 'Title').value).toBe('Book 1');
    expect(labelled(form, 'Subtitle').value).toBe('The start');
    expect(document.activeElement).toBe(labelled(form, 'Title'));
    type(labelled(form, 'Title'), '  New name ');
    type(labelled(form, 'Subtitle'), '   ');
    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(cb.onupdate).toHaveBeenCalledWith('b1', { title: 'New name', subtitle: null, author: 'A. Writer' });
    expect(card('b1').querySelector('form')).toBeNull();
    expect(document.activeElement).toBe(btn('b1', 'rename'));
  });
  it('cancels with the button or Escape and refuses an empty title', async () => {
    btn('b1', 'rename').click();
    await settle();
    const form = card('b1').querySelector('form')!;
    type(labelled(form, 'Title'), '  ');
    expect((form.querySelector('button[type=submit]') as HTMLButtonElement).disabled).toBe(true);
    form.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(card('b1').querySelector('form')).toBeNull();
    expect(cb.onupdate).not.toHaveBeenCalled();
    btn('b1', 'rename').click();
    await settle();
    text('Cancel').click();
    await settle();
    expect(card('b1').querySelector('form')).toBeNull();
  });
  it('shows the backend error and keeps the form open', async () => {
    cb.onupdate.mockRejectedValueOnce('Title must be 1 to 300 characters');
    btn('b1', 'rename').click();
    await settle();
    card('b1').querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Title must be');
    expect(card('b1').querySelector('form')).not.toBeNull();
  });
});

describe('creating', () => {
  it('adds a book from the form, then clears it', async () => {
    const form = document.querySelector<HTMLFormElement>('form.create')!;
    const submit = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
    expect(submit.disabled).toBe(true);
    type(labelled(form, 'Title'), ' Sequel ');
    type(labelled(form, 'Subtitle'), 'Part two');
    expect(submit.disabled).toBe(false);
    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(cb.oncreate).toHaveBeenCalledWith('Sequel', 'Part two', null);
    expect(labelled(form, 'Title').value).toBe('');
  });
});

describe('deleting', () => {
  it('asks first, explains the impact, and deletes only on confirmation', async () => {
    btn('b2', 'delete').click();
    await settle();
    expect(cb.onimpact).toHaveBeenCalledWith('b2');
    expect(cb.ondelete).not.toHaveBeenCalled();
    const c = card('b2').querySelector('[role=group]')!;
    expect(c.textContent).toContain('4 chapters');
    expect(c.textContent).toContain('2,000 words');
    expect(c.textContent).toContain('3 relationship, membership, timeline or reveal link');
    expect(document.activeElement!.id).toBe('cancel-delete-b2');
    text('Delete book').click();
    await settle();
    expect(cb.ondelete).toHaveBeenCalledWith('b2');
    expect(document.querySelector('[role=status]')!.textContent).toBe('Deleted “Book 2”.');
  });
  it('cancel leaves everything alone and returns focus to the Delete button', async () => {
    btn('b3', 'delete').click();
    await settle();
    document.getElementById('cancel-delete-b3')!.click();
    await settle();
    expect(cb.ondelete).not.toHaveBeenCalled();
    expect(card('b3').querySelector('[role=group]')).toBeNull();
    expect(document.activeElement).toBe(btn('b3', 'delete'));
  });
  it('does not mention links when none are affected', async () => {
    cb.onimpact.mockImplementationOnce(async () => ({ chapter_count: 0, word_count: 0, cleared_references: 0, world_deleted: false, entry_count: 0 }));
    btn('b3', 'delete').click();
    await settle();
    expect(card('b3').textContent).not.toContain('lose their chapter setting');
    expect(card('b3').textContent).toContain('0 chapters');
  });
  it('groups series under their name and standalone books together; standalone books have no move buttons', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    const solo = mk(4, { world_id: 'w4' });
    app = mount(BookManager, { target: document.body, props: { items: [series([mk(1), mk(2)], 'My World'), { kind: 'book', worldId: 'w4', book: solo }], activeId: 'b1', ...cb } });
    flushSync();
    const groups = [...document.querySelectorAll<HTMLElement>('[data-manage-group]')];
    expect(groups.map((g) => g.querySelector('h3')!.textContent)).toEqual(['Untitled series', 'Standalone books']);
    expect([...groups[1].querySelectorAll('[data-book]')].map((li) => (li as HTMLElement).dataset.book)).toEqual(['b4']);
    expect(btn('b4', 'up')).toBeNull();
    expect(card('b4').querySelector('h4')!.textContent!.trim()).toBe('Book 4');
  });
  it('a standalone (only) book can be deleted: the confirmation says the whole world goes, with its entry count', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    cb.onimpact.mockImplementationOnce(async () => ({ chapter_count: 2, word_count: 1000, cleared_references: 7, world_deleted: true, entry_count: 1 }));
    app = mount(BookManager, { target: document.body, props: { items: [{ kind: 'book', worldId: 'w', book: mk(1) }], activeId: 'b1', ...cb } });
    flushSync();
    expect(btn('b1', 'delete').disabled).toBe(false);
    expect(document.body.textContent).not.toContain("can't be deleted");
    btn('b1', 'delete').click();
    await settle();
    const c = card('b1').querySelector('[role=group]')!;
    expect(c.textContent).toContain('deletes the whole world');
    expect(c.textContent).toContain('1 entry');
    expect(c.textContent).toContain('2 chapters');
    expect(c.textContent).not.toContain('lose their chapter setting');
    text('Delete book and world').click();
    await settle();
    expect(cb.ondelete).toHaveBeenCalledWith('b1');
    expect(document.querySelector('[role=status]')!.textContent).toBe('Deleted “Book 1” and its world.');
  });
  it('shows the error and keeps the confirmation when deleting fails (for example the safety backup)', async () => {
    cb.ondelete.mockRejectedValueOnce('Could not write the backup');
    btn('b3', 'delete').click();
    await settle();
    text('Delete book').click();
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toBe('Could not write the backup');
    expect(card('b3').querySelector('[role=group]')).not.toBeNull();
  });
  const remount = (props: Record<string, unknown>) => {
    unmount(app!);
    document.body.innerHTML = '';
    app = mount(BookManager, { target: document.body, props: { items: [series(books)], activeId: 'b2', ...cb, ...props } });
    flushSync();
  };
  const worldImpact = { chapter_count: 2, word_count: 1000, cleared_references: 0, world_deleted: true, entry_count: 1 };
  it('desktop: says a safety backup is taken first, with no browser wording or Backup link', async () => {
    for (const imp of [impact, worldImpact]) {
      remount({});
      cb.onimpact.mockImplementationOnce(async () => imp);
      btn('b3', 'delete').click();
      await settle();
      const c = card('b3').querySelector('[role=group]')!;
      expect(c.textContent).toContain('A safety backup is taken first.');
      expect(c.textContent).not.toContain('browser');
      expect(c.querySelector('a[href="/backup"]')).toBeNull();
    }
  });
  it('web: says no backup is taken and links to the Backup page', async () => {
    for (const imp of [impact, worldImpact]) {
      remount({ isWeb: true });
      cb.onimpact.mockImplementationOnce(async () => imp);
      btn('b3', 'delete').click();
      await settle();
      const c = card('b3').querySelector('[role=group]')!;
      expect(c.textContent).not.toContain('safety backup');
      expect(c.textContent).toContain('no backup is taken');
      expect(c.querySelector<HTMLAnchorElement>('a[href="/backup"]')!.textContent).toBe('Download a backup first');
    }
  });
  it('desktop: the status names the safety backup file when the page reports one', async () => {
    cb.ondelete.mockResolvedValueOnce('safety-20260301T093000Z.zip' as never);
    btn('b3', 'delete').click();
    await settle();
    text('Delete book').click();
    await settle();
    expect(document.querySelector('[role=status]')!.textContent).toBe(
      'Deleted “Book 3”. A safety backup was saved first as safety-20260301T093000Z.zip (listed on the Backup page).'
    );
  });
  it('shows an error if the impact lookup fails and does not open the confirmation', async () => {
    cb.onimpact.mockRejectedValueOnce('boom');
    btn('b3', 'delete').click();
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toBe('boom');
    expect(card('b3').querySelector('[role=group]')).toBeNull();
  });
});
