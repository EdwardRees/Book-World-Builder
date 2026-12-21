// @vitest-environment jsdom
// The home page with the real manuscript store over an in-memory data layer: series and standalone books on the
// shelf and in Manage, starting a series, adding to a series, deleting a book with its world, and a world switch.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookInfo, BookSummary, DeleteImpact, ShelfWorld } from '$lib/types';

type W = { id: string; name: string; flag: boolean; books: BookSummary[]; entries: number };
const db = vi.hoisted(() => ({ worlds: [] as W[], active: '', n: 0 }));

const sum = (id: string, world: string, order: number, title = id.toUpperCase()): BookSummary => ({
  book_id: id, world_id: world, title, subtitle: null, author: null, series_order: order, trim_size: '5x8',
  chapter_count: 2, word_count: 500, last_edited: '2026-01-02T00:00:00Z', cover_asset_id: null
});
const all = () => db.worlds.flatMap((w) => w.books);
const find = (id: string) => all().find((b) => b.book_id === id)!;
const info = (id: string): BookInfo => {
  const b = find(id);
  return { book_id: b.book_id, world_id: b.world_id, title: b.title, subtitle: null, author: null, trim_size: '5x8' };
};
const worldOf = (bookId: string) => db.worlds.find((w) => w.books.some((b) => b.book_id === bookId))!;
const ordered = (w: W) => [...w.books].sort((a, b) => a.series_order - b.series_order);
const impactOf = (id: string): DeleteImpact => {
  const w = worldOf(id);
  return { chapter_count: 2, word_count: 500, cleared_references: 4, world_deleted: w.books.length === 1, entry_count: w.entries };
};

const api = vi.hoisted(() => ({
  getBook: vi.fn(),
  listBooks: vi.fn(),
  listChapters: vi.fn(),
  getChapter: vi.fn(),
  createChapter: vi.fn(),
  setActiveBook: vi.fn(),
  listShelf: vi.fn(),
  createStandaloneBook: vi.fn(),
  createBook: vi.fn(),
  nameSeries: vi.fn(),
  reorderBooks: vi.fn(),
  bookDeleteImpact: vi.fn(),
  safetyBackup: vi.fn(),
  purgeOrphanAssets: vi.fn(),
  deleteBook: vi.fn(),
  updateBook: vi.fn(),
  getAsset: vi.fn(),
  setBookCover: vi.fn(),
  deleteAsset: vi.fn(),
  saveChapterContent: vi.fn(),
  updateChapterBreakdown: vi.fn()
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/navigation', () => ({ goto }));
vi.mock('$lib/stores/web.svelte', () => ({ web: { active: false } }));
vi.mock('$lib/assets', () => ({ assetUrl: vi.fn(async () => null), forgetAsset: vi.fn(), pickAndImport: vi.fn(async () => null) }));
vi.mock('$lib/stores/settings.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  const settings = reactive({ loaded: true, homeView: 'shelf', setHomeView: vi.fn(async (v: string) => { settings.homeView = v; }) });
  return { settings };
});
import Page from './+page.svelte';
import { manuscript } from '$lib/stores/manuscript.svelte';
import { settings } from '$lib/stores/settings.svelte';

function wire() {
  api.getBook.mockImplementation(async () => info(db.active));
  api.listBooks.mockImplementation(async (wid: string) => ordered(db.worlds.find((w) => w.id === wid)!));
  api.listChapters.mockImplementation(async (bid: string) => [{ id: `c-${bid}`, position: 1, kind: 'chapter', number_label: '1', title: 'One', word_count: 0, status: 'draft' }]);
  api.getChapter.mockImplementation(async (id: string) => ({ id, book_id: id.slice(2), content: '{}', word_count: 0, title: 'One', kind: 'chapter', number_label: '1' }));
  api.setActiveBook.mockImplementation(async (id: string) => { db.active = id; return info(id); });
  // Books come back newest-first on purpose: the UI must show them in story order.
  api.listShelf.mockImplementation(async (): Promise<ShelfWorld[]> =>
    db.worlds.map((w) => ({ world_id: w.id, name: w.name, is_series: w.flag || w.books.length >= 2, books: [...ordered(w)].reverse() })));
  api.createStandaloneBook.mockImplementation(async (title: string) => {
    const id = `n${++db.n}`;
    db.worlds.push({ id: `wn${db.n}`, name: title, flag: false, books: [sum(id, `wn${db.n}`, 1, title)], entries: 0 });
    return info(id);
  });
  api.createBook.mockImplementation(async (wid: string, title: string) => {
    const w = db.worlds.find((x) => x.id === wid)!;
    const id = `n${++db.n}`;
    w.books.push(sum(id, wid, w.books.length + 1, title));
    return info(id);
  });
  api.nameSeries.mockImplementation(async (wid: string, name: string) => {
    const w = db.worlds.find((x) => x.id === wid)!;
    w.name = name; w.flag = true;
    return { world_id: w.id, name: w.name, is_series: true, books: ordered(w) };
  });
  api.reorderBooks.mockImplementation(async (wid: string, ids: string[]) => {
    const w = db.worlds.find((x) => x.id === wid)!;
    ids.forEach((id, i) => (w.books.find((b) => b.book_id === id)!.series_order = i + 1));
    return ordered(w);
  });
  api.bookDeleteImpact.mockImplementation(async (id: string) => impactOf(id));
  api.safetyBackup.mockImplementation(async () => {});
  api.purgeOrphanAssets.mockImplementation(async () => {});
  api.deleteBook.mockImplementation(async (id: string) => {
    const impact = impactOf(id);
    const w = worldOf(id);
    w.books = w.books.filter((b) => b.book_id !== id);
    if (w.books.length === 0) db.worlds = db.worlds.filter((x) => x !== w);
    if (db.worlds.length === 0) db.worlds.push({ id: 'wd', name: 'Untitled', flag: false, books: [sum('d', 'wd', 1, 'Untitled')], entries: 0 });
    if (db.active === id) db.active = all()[0].book_id;
    return { impact, books: w.books.length ? ordered(w) : [], active: info(db.active) };
  });
}

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 12; i++) { await tick(); await Promise.resolve(); } flushSync(); };
async function show() { app = mount(Page, { target: document.body }); await settle(); }
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
const button = (scope: ParentNode, t: string) => [...scope.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(t))!;
const radio = (label: string) => [...document.querySelectorAll<HTMLInputElement>('input[type=radio]')].find((r) => r.parentElement!.textContent!.trim() === label)!;
/** Each shelf group: its label (or null for standalone books) and the book ids it shows, in order. */
const shelfGroups = () => [...document.querySelectorAll<HTMLElement>('[data-shelf-group]')].map((g) => ({
  label: g.getAttribute('data-shelf-group') === 'series' ? document.getElementById(g.getAttribute('aria-labelledby')!)!.textContent!.trim() : null,
  books: [...g.querySelectorAll<HTMLElement>('[data-book]')].map((li) => li.dataset.book)
}));

beforeEach(async () => {
  db.n = 0;
  db.worlds = [
    { id: 'w1', name: 'The Saga', flag: true, books: [sum('s1', 'w1', 1, 'Saga One'), sum('s2', 'w1', 2, 'Saga Two')], entries: 12 },
    { id: 'w2', name: 'Lone', flag: false, books: [sum('lone', 'w2', 1, 'Lone')], entries: 3 }
  ];
  db.active = 's1';
  for (const f of Object.values(api)) f.mockReset();
  wire();
  goto.mockClear();
  settings.homeView = 'shelf';
  await manuscript.init();
  // init only refreshes the active world; the page is what loads the shelf
  manuscript.shelf = [];
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('shelf of series and standalone books', () => {
  it('loads the shelf on open and shows a series as a labelled group in story order and a standalone book alone', async () => {
    await show();
    expect(api.listShelf).toHaveBeenCalled();
    expect(shelfGroups()).toEqual([
      { label: 'The Saga', books: ['s1', 's2'] },
      { label: null, books: ['lone'] }
    ]);
  });

  it('the + book leads to a standalone book: a new world, made active, on the shelf on its own', async () => {
    await show();
    document.querySelector<HTMLButtonElement>('button.add')!.click();
    await settle();
    const title = document.querySelector<HTMLInputElement>('#new-book-title')!;
    type(title, 'Fresh');
    document.querySelector('form.create')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.createStandaloneBook).toHaveBeenCalledWith('Fresh', null, null);
    expect(api.createBook).not.toHaveBeenCalled();
    expect(manuscript.book?.book_id).toBe('n1');
    radio('Shelf').click();
    await settle();
    expect(shelfGroups().at(-1)).toEqual({ label: null, books: ['lone', 'n1'] });
  });

  it('"Start new series with this book" asks for a name, names the series and shows it as a group', async () => {
    await show();
    const li = document.querySelector<HTMLElement>('[data-book="lone"]')!;
    const trigger = li.querySelector<HTMLButtonElement>('[data-act="menu"]')!;
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    trigger.click();
    await settle();
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    button(li, 'Start new series with this book').click();
    await settle();
    const name = document.querySelector<HTMLInputElement>('form.name-series input')!;
    expect(document.activeElement).toBe(name);
    type(name, '  Lone Saga ');
    document.querySelector('form.name-series')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.nameSeries).toHaveBeenCalledWith('w2', 'Lone Saga');
    expect(shelfGroups()).toEqual([
      { label: 'The Saga', books: ['s1', 's2'] },
      { label: 'Lone Saga', books: ['lone'] },
      { label: null, books: [] } // the "+" book still ends the shelf
    ]);
  });

  it('the book menu closes with Escape and gives focus back to its button', async () => {
    await show();
    const trigger = document.querySelector<HTMLButtonElement>('[data-book="lone"] [data-act="menu"]')!;
    trigger.click();
    await settle();
    const item = button(document.querySelector('[data-book="lone"]')!, 'Start new series');
    expect(document.activeElement).toBe(item);
    item.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(trigger);
  });

  it('"Add book to this series" creates the book in that series\' world', async () => {
    await show();
    const group = document.querySelector<HTMLElement>('[data-shelf-group="series"]')!;
    group.querySelector<HTMLButtonElement>('[data-act="add-to-series"]')!.click();
    await settle();
    const title = group.querySelector<HTMLInputElement>('form.add-to-series input')!;
    type(title, 'Saga Three');
    group.querySelector('form.add-to-series')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.createBook).toHaveBeenCalledWith('w1', 'Saga Three');
    expect(shelfGroups()[0]).toEqual({ label: 'The Saga', books: ['s1', 's2', 'n1'] });
  });

  it('opening a book of another world switches world (worldEpoch) and the shelf follows the active book', async () => {
    await show();
    const start = manuscript.worldEpoch;
    const shelfLoads = api.listShelf.mock.calls.length;
    document.querySelector<HTMLButtonElement>('[data-book="lone"] button.book')!.click();
    await settle();
    expect(api.setActiveBook).toHaveBeenCalledWith('lone');
    expect(manuscript.book?.world_id).toBe('w2');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(api.listShelf.mock.calls.length).toBeGreaterThan(shelfLoads);
    expect(goto).toHaveBeenCalledWith('/write');
  });
});

describe('Manage view', () => {
  beforeEach(() => { settings.homeView = 'manage'; });
  const manageGroups = () => [...document.querySelectorAll<HTMLElement>('[data-manage-group]')].map((g) => ({
    label: document.getElementById(g.getAttribute('aria-labelledby')!)!.textContent!.trim(),
    books: [...g.querySelectorAll<HTMLElement>('[data-book]')].map((li) => li.dataset.book)
  }));
  const act = (id: string, a: string) => document.querySelector<HTMLButtonElement>(`[data-book="${id}"] [data-act="${a}"]`)!;

  it('lists the same grouping as the shelf', async () => {
    await show();
    expect(manageGroups()).toEqual([
      { label: 'The Saga', books: ['s1', 's2'] },
      { label: 'Standalone books', books: ['lone'] }
    ]);
  });

  it('reorders within a series in that series\' world', async () => {
    await show();
    expect(act('s1', 'up').disabled).toBe(true);
    expect(act('s2', 'down').disabled).toBe(true);
    act('s2', 'up').click();
    await settle();
    expect(api.reorderBooks).toHaveBeenCalledWith('w1', ['s2', 's1']);
    expect(manageGroups()[0].books).toEqual(['s2', 's1']);
  });

  it('deleting a standalone book says the whole world goes, backs up first, then removes it from the shelf', async () => {
    await show();
    act('lone', 'delete').click();
    await settle();
    expect(api.bookDeleteImpact).toHaveBeenCalledWith('lone');
    const confirm = document.querySelector<HTMLElement>('[data-book="lone"] [role=group]')!;
    expect(confirm.textContent).toContain('deletes the whole world');
    expect(confirm.textContent).toContain('3 entries');
    expect(confirm.textContent).toContain('2 chapters');
    expect(confirm.textContent).toContain('500 words');
    expect(confirm.textContent).not.toContain('lose their chapter setting');
    expect(api.deleteBook).not.toHaveBeenCalled();
    button(confirm, 'Delete book and world').click();
    await settle();
    expect(api.safetyBackup).toHaveBeenCalledOnce();
    expect(api.deleteBook).toHaveBeenCalledWith('lone', true);
    expect(api.safetyBackup.mock.invocationCallOrder[0]).toBeLessThan(api.deleteBook.mock.invocationCallOrder[0]);
    expect(document.querySelector('[data-book="lone"]')).toBeNull();
    radio('Shelf').click();
    await settle();
    expect(shelfGroups()).toEqual([{ label: 'The Saga', books: ['s1', 's2'] }, { label: null, books: [] }]);
  });

  it('after deleting a standalone book (its world goes too) removes orphaned image files, after the shelf refresh', async () => {
    await show();
    act('lone', 'delete').click();
    await settle();
    button(document.querySelector('[data-book="lone"] [role=group]')!, 'Delete book and world').click();
    await settle();
    expect(api.purgeOrphanAssets).toHaveBeenCalledOnce();
    const purgeAt = api.purgeOrphanAssets.mock.invocationCallOrder[0];
    expect(api.deleteBook.mock.invocationCallOrder[0]).toBeLessThan(purgeAt);
    expect(api.listShelf.mock.invocationCallOrder.at(-1)!).toBeLessThan(purgeAt);
  });

  it('a failed clean-up of image files does not block the delete or show an error', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    api.purgeOrphanAssets.mockRejectedValueOnce('Could not read the assets folder');
    await show();
    act('lone', 'delete').click();
    await settle();
    button(document.querySelector('[data-book="lone"] [role=group]')!, 'Delete book and world').click();
    await settle();
    expect(api.purgeOrphanAssets).toHaveBeenCalledOnce();
    expect(document.querySelector('[role=alert]')).toBeNull();
    expect(document.querySelector('[data-book="lone"]')).toBeNull();
    radio('Shelf').click();
    await settle();
    expect(shelfGroups()).toEqual([{ label: 'The Saga', books: ['s1', 's2'] }, { label: null, books: [] }]);
    warn.mockRestore();
  });

  it('does not delete when the safety backup fails, and says why', async () => {
    api.safetyBackup.mockRejectedValueOnce('Could not write the backup');
    await show();
    act('lone', 'delete').click();
    await settle();
    button(document.querySelector('[data-book="lone"] [role=group]')!, 'Delete book').click();
    await settle();
    expect(api.deleteBook).not.toHaveBeenCalled();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Could not write the backup');
    expect(document.querySelector('[data-book="lone"]')).not.toBeNull();
  });

  it('deleting a book of a series keeps the world and says so', async () => {
    await show();
    act('s2', 'delete').click();
    await settle();
    const confirm = document.querySelector<HTMLElement>('[data-book="s2"] [role=group]')!;
    expect(confirm.textContent).not.toContain('whole world');
    expect(confirm.textContent).toContain('other books');
    button(confirm, 'Delete book').click();
    await settle();
    expect(api.deleteBook).toHaveBeenCalledWith('s2', true);
    expect(manageGroups()[0]).toEqual({ label: 'The Saga', books: ['s1'] });
    expect(api.purgeOrphanAssets).not.toHaveBeenCalled(); // the world and its images stay
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['s1']);
  });

  it('deleting a book of another world leaves the active world\'s book list alone', async () => {
    await show();
    act('lone', 'delete').click();
    await settle();
    button(document.querySelector('[data-book="lone"] [role=group]')!, 'Delete book').click();
    await settle();
    expect(manuscript.book?.book_id).toBe('s1');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['s1', 's2']);
  });

  it('deleting the active standalone book moves to the book the backend chose, in its world', async () => {
    await manuscript.switchBook('lone');
    await show();
    const start = manuscript.worldEpoch;
    act('lone', 'delete').click();
    await settle();
    button(document.querySelector('[data-book="lone"] [role=group]')!, 'Delete book').click();
    await settle();
    expect(manuscript.book?.book_id).toBe('s1');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['s1', 's2']);
  });
});
