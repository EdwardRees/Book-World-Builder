// @vitest-environment jsdom
// The home page with the real manuscript store over an in-memory data layer: "Leave series…" from the shelf and from
// Manage, the leave dialog, the safety backup before the leave, and the shelf and store after it.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookInfo, BookSummary, DeleteImpact, MatchCandidate, ShelfWorld } from '$lib/types';

type W = { id: string; name: string; flag: boolean; books: BookSummary[]; entries: number };
const db = vi.hoisted(() => ({ worlds: [] as W[], active: '', n: 0, matches: [] as MatchCandidate[] }));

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
  updateChapterBreakdown: vi.fn(),
  previewJoin: vi.fn(),
  checkJoin: vi.fn(),
  joinSeries: vi.fn(),
  leaveSeries: vi.fn()
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/navigation', () => ({ goto }));
const web = vi.hoisted(() => ({ active: false }));
vi.mock('$lib/stores/web.svelte', () => ({ web }));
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
  api.saveChapterContent.mockResolvedValue({ word_count: 0, updated_at: 't', revision_created: false });
  api.previewJoin.mockImplementation(async (bookId: string, target: string) => {
    const t = db.worlds.find((w) => w.id === target)!;
    return { book_id: bookId, target_world_id: target, target_is_standalone: !t.flag && t.books.length === 1, matches: db.matches, moving_entries: 3 };
  });
  api.checkJoin.mockResolvedValue(undefined);
  api.joinSeries.mockImplementation(async (bookId: string, target: string, _choices: unknown, name: string | null) => {
    const from = worldOf(bookId);
    const t = db.worlds.find((w) => w.id === target)!;
    const b = from.books[0];
    db.worlds = db.worlds.filter((w) => w !== from);
    t.books.push({ ...b, world_id: target, series_order: t.books.length + 1 });
    if (name) { t.name = name; t.flag = true; }
    return { world_id: t.id, name: t.name, is_series: true, books: ordered(t) };
  });
  // the book goes to a new world named after it; the series keeps the rest, renumbered
  api.leaveSeries.mockImplementation(async (bookId: string) => {
    const from = worldOf(bookId);
    const b = from.books.find((x) => x.book_id === bookId)!;
    from.books = ordered(from).filter((x) => x !== b).map((x, i) => ({ ...x, series_order: i + 1 }));
    const w: W = { id: `wl-${bookId}`, name: b.title, flag: false, books: [{ ...b, world_id: `wl-${bookId}`, series_order: 1 }], entries: 2 };
    db.worlds.push(w);
    return { world_id: w.id, name: w.name, is_series: false, books: ordered(w) };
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
  db.matches = [];
  web.active = false;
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


const dialog = () => document.querySelector<HTMLElement>('[role=dialog]');
const key = (k: string) => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
/** Opens "Leave series…" from a book's shelf menu. */
async function openLeave(bookId = 's1') {
  const li = document.querySelector<HTMLElement>(`[data-book="${bookId}"]`)!;
  li.querySelector<HTMLButtonElement>('[data-act="menu"]')!.click();
  await settle();
  li.querySelector<HTMLButtonElement>('[data-menu="leave-series"]')!.click();
  await settle();
}

describe('Leave series… in the book menus', () => {
  it('is offered for each book of a series with 2+ books, not for a book alone in its world', async () => {
    db.worlds.push({ id: 'w3', name: 'Solo Saga', flag: true, books: [sum('solo', 'w3', 1, 'Solo')], entries: 0 });
    await show();
    for (const id of ['s1', 's2']) {
      document.querySelector<HTMLButtonElement>(`[data-book="${id}"] [data-act="menu"]`)!.click();
      await settle();
      expect(document.querySelector(`[data-book="${id}"] [data-menu="leave-series"]`)!.textContent).toBe('Leave series…');
      expect(document.querySelector(`[data-book="${id}"] [data-menu="join-series"]`)).toBeNull();
    }
    for (const id of ['lone', 'solo']) {
      document.querySelector<HTMLButtonElement>(`[data-book="${id}"] [data-act="menu"]`)!.click();
      await settle();
      expect(document.querySelector(`[data-book="${id}"] [data-menu="leave-series"]`)).toBeNull();
    }
  });

  it('is offered in Manage for books of a series with 2+ books only, and opens the same dialog', async () => {
    settings.homeView = 'manage';
    await show();
    expect(document.querySelector('[data-book="lone"] [data-act="leave"]')).toBeNull();
    const leave = document.querySelector<HTMLButtonElement>('[data-book="s2"] [data-act="leave"]')!;
    expect(leave.textContent).toContain('Leave series…');
    expect(leave.textContent).toContain('Saga Two');
    leave.click();
    await settle();
    expect(dialog()!.textContent).toContain('“Saga Two”');
  });
});

describe('the leave dialog', () => {
  it('names the book and says plainly what goes with it and what the series keeps; focus moves in', async () => {
    await show();
    await openLeave();
    const d = dialog()!;
    expect(d.getAttribute('aria-modal')).toBe('true');
    expect(document.getElementById(d.getAttribute('aria-labelledby')!)!.textContent).toContain('Saga One');
    expect(d.textContent).toContain('“Saga One” leaves the series “The Saga” and becomes a standalone book with a world of its own.');
    expect(d.textContent).toContain('A copy of the characters this book uses goes with it. The series keeps its own');
    expect(d.textContent).toContain('maps');
    expect(d.textContent).toContain('glossary');
    expect(d.textContent).toContain('timeline events and facts set in this book\'s chapters; other events and facts only when all the characters in them go with it');
    expect(d.textContent).not.toContain('timeline events, when both ends');
    expect(d.textContent).toContain('A relationship that began in this book will start from the beginning, one that ended in it will have no end');
    expect(d.textContent).toContain('Nothing is deleted.');
    expect(d.textContent).toContain('A safety backup is taken first.');
    expect(d.contains(document.activeElement)).toBe(true);
    expect(document.activeElement!.textContent).toContain('leaves the series');
  });

  it('confirming saves edits, takes the safety backup, then leaves; the shelf shows the book standalone and still active', async () => {
    api.safetyBackup.mockResolvedValue('safety-1.zip');
    await show();
    const start = manuscript.worldEpoch;
    manuscript.queueSave('c-s1', '{"type":"doc"}');
    await openLeave();
    expect(api.leaveSeries).not.toHaveBeenCalled();
    button(dialog()!, 'Leave series').click();
    await settle();
    expect(api.leaveSeries).toHaveBeenCalledWith('s1');
    const save = api.saveChapterContent.mock.invocationCallOrder[0];
    const backup = api.safetyBackup.mock.invocationCallOrder[0];
    expect(save).toBeLessThan(backup);
    expect(backup).toBeLessThan(api.leaveSeries.mock.invocationCallOrder[0]);
    expect(dialog()).toBeNull();
    expect(manuscript.book?.book_id).toBe('s1');
    expect(manuscript.book?.world_id).toBe('wl-s1');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['s1']);
    // a series of one book left is shown as a group only when named; The Saga is named
    expect(shelfGroups()).toEqual([{ label: 'The Saga', books: ['s2'] }, { label: null, books: ['lone', 's1'] }]);
    expect(document.querySelector('[data-book="s1"] .badge')!.textContent).toBe('Active');
    await new Promise((r) => setTimeout(r, 60)); // the live region is cleared, then filled, so a repeat is read again
    expect(document.querySelector('[data-home-status]')!.textContent).toBe(
      '“Saga One” left the series “The Saga” and is now a standalone book. A safety backup was saved first as safety-1.zip (listed on the Backup page).'
    );
    // standalone now, the book still has a menu (to start or join a series): focus returns to it
    expect(document.activeElement).toBe(document.querySelector('[data-book="s1"] [data-act="menu"]'));
  });

  it('another book leaving keeps the active book, whose series list loses the book', async () => {
    await show();
    await openLeave('s2');
    button(dialog()!, 'Leave series').click();
    await settle();
    expect(manuscript.book?.book_id).toBe('s1');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['s1']);
    expect(shelfGroups()).toEqual([{ label: 'The Saga', books: ['s1'] }, { label: null, books: ['lone', 's2'] }]);
  });

  it('a failed safety backup blocks the leave and shows why; the dialog stays open', async () => {
    api.safetyBackup.mockRejectedValueOnce('Could not write the backup');
    await show();
    await openLeave();
    button(dialog()!, 'Leave series').click();
    await settle();
    expect(api.leaveSeries).not.toHaveBeenCalled();
    expect(dialog()!.querySelector('[role=alert]')!.textContent).toContain('Could not write the backup');
    expect(dialog()!.contains(document.activeElement)).toBe(true);
  });

  it('a refusal from the leave is shown in the dialog, which stays open; nothing changes', async () => {
    api.leaveSeries.mockRejectedValueOnce('This book is the only one in its world.');
    await show();
    await openLeave();
    button(dialog()!, 'Leave series').click();
    await settle();
    expect(dialog()!.querySelector('[role=alert]')!.textContent).toContain('only one in its world');
    expect(button(dialog()!, 'Leave series').disabled).toBe(false);
    expect(shelfGroups()).toEqual([{ label: 'The Saga', books: ['s1', 's2'] }, { label: null, books: ['lone'] }]);
  });

  it('keeps focus in the dialog while leaving (the buttons are disabled)', async () => {
    let release!: (v: string | null) => void;
    api.safetyBackup.mockImplementationOnce(() => new Promise<string | null>((r) => (release = r)));
    await show();
    await openLeave();
    button(dialog()!, 'Leave series').click();
    await settle();
    expect(button(dialog()!, 'Leave series').disabled).toBe(true);
    expect(dialog()!.contains(document.activeElement)).toBe(true);
    key('Escape');
    await settle();
    expect(dialog()).not.toBeNull();
    release(null);
    await settle();
  });

  it('on the web shows the backup note with a link to the Backup page', async () => {
    web.active = true;
    await show();
    await openLeave();
    const link = dialog()!.querySelector<HTMLAnchorElement>('a[href="/backup"]')!;
    expect(link.textContent).toBe('Download a backup first');
  });

  it('works from the keyboard: Tab stays inside, Escape cancels and focus returns to the menu button', async () => {
    await show();
    await openLeave();
    const trigger = document.querySelector<HTMLButtonElement>('[data-book="s1"] [data-act="menu"]')!;
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true }));
    expect(document.activeElement).toBe(button(dialog()!, 'Leave series'));
    key('Tab');
    expect(document.activeElement).toBe(button(dialog()!, 'Cancel'));
    key('Escape');
    await settle();
    expect(dialog()).toBeNull();
    expect(api.leaveSeries).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(trigger);
  });

  it('leaving from Manage moves focus to the book\'s Open button, as its Leave button is gone', async () => {
    settings.homeView = 'manage';
    await show();
    document.querySelector<HTMLButtonElement>('[data-book="s2"] [data-act="leave"]')!.click();
    await settle();
    button(dialog()!, 'Leave series').click();
    await settle();
    expect(dialog()).toBeNull();
    expect(document.querySelector('[data-book="s2"] [data-act="leave"]')).toBeNull();
    expect(document.activeElement).toBe(document.querySelector('[data-book="s2"] [data-act="open"]'));
  });

  it('Cancel from Manage returns focus to the Leave button', async () => {
    settings.homeView = 'manage';
    await show();
    const leave = document.querySelector<HTMLButtonElement>('[data-book="s2"] [data-act="leave"]')!;
    leave.click();
    await settle();
    button(dialog()!, 'Cancel').click();
    await settle();
    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(leave);
  });
});
