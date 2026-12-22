// @vitest-environment jsdom
// The home page with the real manuscript store over an in-memory data layer: "Join a series…" from the shelf and from
// Manage, the join dialog (target, review of matches, confirm), the safety backup before the join, and the store after it.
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
  joinSeries: vi.fn()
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
const inDialog = (label: string) => [...dialog()!.querySelectorAll<HTMLInputElement>('input[type=radio]')].find((r) => r.parentElement!.textContent!.trim() === label)!;
const key = (k: string) => (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }));
const submit = () => dialog()!.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
/** Opens "Join a series…" from a book's shelf menu. */
async function openJoin(bookId = 'lone') {
  const li = document.querySelector<HTMLElement>(`[data-book="${bookId}"]`)!;
  li.querySelector<HTMLButtonElement>('[data-act="menu"]')!.click();
  await settle();
  li.querySelector<HTMLButtonElement>('[data-menu="join-series"]')!.click();
  await settle();
}
const characterMatch = (n: number): MatchCandidate => ({ incoming_id: `in${n}`, incoming_name: `Ann ${n}`, entry_type: 'character', series_id: `se${n}`, series_name: `Anne ${n}` });

describe('Join a series… in the book menus', () => {
  it('is offered for a standalone book and a named series of one, not for a book of a bigger series', async () => {
    db.worlds.push({ id: 'w3', name: 'Solo Saga', flag: true, books: [sum('solo', 'w3', 1, 'Solo')], entries: 0 });
    await show();
    for (const id of ['lone', 'solo']) {
      document.querySelector<HTMLButtonElement>(`[data-book="${id}"] [data-act="menu"]`)!.click();
      await settle();
      expect(document.querySelector(`[data-book="${id}"] [data-menu="join-series"]`)!.textContent).toBe('Join a series…');
    }
    document.querySelector<HTMLButtonElement>('[data-book="s1"] [data-act="menu"]')!.click();
    await settle();
    expect(document.querySelector('[data-book="s1"] [data-menu="join-series"]')).toBeNull();
  });

  it('is offered in Manage for standalone books only, and opens the same dialog', async () => {
    settings.homeView = 'manage';
    await show();
    expect(document.querySelector('[data-book="s1"] [data-act="join"]')).toBeNull();
    const join = document.querySelector<HTMLButtonElement>('[data-book="lone"] [data-act="join"]')!;
    expect(join.textContent).toContain('Join a series…');
    join.click();
    await settle();
    expect(dialog()).not.toBeNull();
    expect(inDialog('The Saga')).toBeTruthy();
  });
});

describe('the join dialog', () => {
  it('step 1 lists the series and other standalone books to join, moving focus into the dialog', async () => {
    db.worlds.push({ id: 'w3', name: 'Other', flag: false, books: [sum('other', 'w3', 1, 'Other Book')], entries: 0 });
    await show();
    await openJoin();
    const d = dialog()!;
    expect(d.getAttribute('aria-modal')).toBe('true');
    expect(document.getElementById(d.getAttribute('aria-labelledby')!)!.textContent).toContain('Lone');
    const labels = [...d.querySelectorAll<HTMLInputElement>('input[type=radio]')].map((r) => r.parentElement!.textContent!.trim());
    expect(labels).toEqual(['The Saga', 'Combine with Other Book']);
    expect(d.contains(document.activeElement)).toBe(true);
  });

  it('says so plainly when there is nothing to join', async () => {
    db.worlds = db.worlds.filter((w) => w.id !== 'w1');
    db.active = 'lone';
    await manuscript.init();
    await show();
    await openJoin();
    expect(dialog()!.textContent).toContain('There is no series or other book to join yet.');
    expect(dialog()!.querySelector('input[type=radio]')).toBeNull();
  });

  it('choosing a standalone book asks for a required series name of at most 80 characters', async () => {
    db.worlds.push({ id: 'w3', name: 'Other', flag: false, books: [sum('other', 'w3', 1, 'Other Book')], entries: 0 });
    await show();
    await openJoin();
    expect(dialog()!.querySelector('#join-series-name')).toBeNull();
    inDialog('Combine with Other Book').click();
    flushSync();
    const name = dialog()!.querySelector<HTMLInputElement>('#join-series-name')!;
    expect(name.required).toBe(true);
    expect(name.maxLength).toBe(80);
    expect(button(dialog()!, 'Next').disabled).toBe(true);
    type(name, '   ');
    expect(button(dialog()!, 'Next').disabled).toBe(true);
    type(name, ' Twin Tales ');
    expect(button(dialog()!, 'Next').disabled).toBe(false);
    submit();
    await settle();
    expect(dialog()!.textContent).toContain('“Lone” and “Other Book” become the series “Twin Tales”, sharing one world.');
    expect(document.activeElement!.textContent).toContain('become the series');
    button(dialog()!, 'Join').click();
    await settle();
    expect(api.joinSeries).toHaveBeenCalledWith('lone', 'w3', [], 'Twin Tales');
    await new Promise((r) => setTimeout(r, 60));
    expect(document.querySelector('[data-home-status]')!.textContent).toBe('“Lone” and “Other Book” are now the series “Twin Tales”.');
    expect(shelfGroups()[1]).toEqual({ label: 'Twin Tales', books: ['other', 'lone'] });
  });

  it('the review step lists each match with Keep separate selected, and Merge into the series entry', async () => {
    db.matches = [characterMatch(1), characterMatch(2)];
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    expect(api.previewJoin).toHaveBeenCalledWith('lone', 'w1');
    const groups = [...dialog()!.querySelectorAll('fieldset[data-match]')];
    expect(groups).toHaveLength(2);
    expect(groups[0].querySelector('legend')!.textContent).toContain('Ann 1');
    expect(groups[0].querySelector('legend')!.textContent).toContain('character');
    const opts = [...groups[0].querySelectorAll<HTMLInputElement>('input[type=radio]')];
    expect(opts.map((r) => r.parentElement!.textContent!.trim())).toEqual(['Keep separate', 'Merge into Anne 1 (character)']);
    expect(dialog()!.textContent).toContain('Entries kept separate share a name; mentions of that name count for both.');
    expect(document.activeElement!.textContent).toContain('look like ones already in The Saga');
    expect(opts.map((r) => r.checked)).toEqual([true, false]);
  });

  it('confirming saves edits, takes the safety backup, then joins with the chosen choices; the book stays active in its new world', async () => {
    db.matches = [characterMatch(1), characterMatch(2)];
    await manuscript.switchBook('lone');
    await show();
    const start = manuscript.worldEpoch;
    manuscript.queueSave('c-lone', '{"type":"doc"}');
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    const second = dialog()!.querySelectorAll('fieldset[data-match]')[1];
    [...second.querySelectorAll<HTMLInputElement>('input[type=radio]')].find((r) => r.parentElement!.textContent!.includes('Merge into'))!.click();
    flushSync();
    submit();
    await settle();
    expect(api.joinSeries).not.toHaveBeenCalled();
    button(dialog()!, 'Join').click();
    await settle();
    expect(api.joinSeries).toHaveBeenCalledWith('lone', 'w1', [{ incoming_id: 'in1', merge_into: null }, { incoming_id: 'in2', merge_into: 'se2' }], null);
    expect(api.checkJoin).toHaveBeenCalledWith('lone', 'w1', [{ incoming_id: 'in1', merge_into: null }, { incoming_id: 'in2', merge_into: 'se2' }], null);
    const save = api.saveChapterContent.mock.invocationCallOrder[0];
    const check = api.checkJoin.mock.invocationCallOrder[0];
    const backup = api.safetyBackup.mock.invocationCallOrder[0];
    expect(save).toBeLessThan(check);
    expect(check).toBeLessThan(backup);
    expect(backup).toBeLessThan(api.joinSeries.mock.invocationCallOrder[0]);
    expect(dialog()).toBeNull();
    expect(manuscript.book?.book_id).toBe('lone');
    expect(manuscript.book?.world_id).toBe('w1');
    expect(manuscript.worldEpoch).toBe(start + 1);
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['s1', 's2', 'lone']);
    expect(shelfGroups()[0]).toEqual({ label: 'The Saga', books: ['s1', 's2', 'lone'] });
    await new Promise((r) => setTimeout(r, 60)); // the live region is cleared, then filled, so a repeat is read again
    expect(document.querySelector('[data-home-status]')!.textContent).toBe('“Lone” joined the series “The Saga”.');
    // the book in its series still has a menu (to leave), so focus returns to the button the dialog was opened from
    expect(document.activeElement).toBe(document.querySelector('[data-book="lone"] [data-act="menu"]'));
  });

  it('with no matches goes straight from the target to the confirm step', async () => {
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    expect(dialog()!.querySelector('fieldset[data-match]')).toBeNull();
    expect(button(dialog()!, 'Join')).toBeTruthy();
  });

  it('when the active book is in the target series, its world list gains the joined book', async () => {
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    button(dialog()!, 'Join').click();
    await settle();
    expect(manuscript.book?.book_id).toBe('s1');
    expect(manuscript.books.map((b) => b.book_id)).toEqual(['s1', 's2', 'lone']);
  });

  it('a failed safety backup blocks the join and shows why; the dialog stays open', async () => {
    api.safetyBackup.mockRejectedValueOnce('Could not write the backup');
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    button(dialog()!, 'Join').click();
    await settle();
    expect(api.joinSeries).not.toHaveBeenCalled();
    expect(dialog()!.querySelector('[role=alert]')!.textContent).toContain('Could not write the backup');
  });

  it('a refusal from the join is shown in the dialog, which stays open; nothing changes', async () => {
    api.joinSeries.mockRejectedValueOnce('An entry would have two states for the same book.');
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    button(dialog()!, 'Join').click();
    await settle();
    const alert = dialog()!.querySelector('[role=alert]')!;
    expect(alert.textContent).toContain('two states for the same book');
    expect(button(dialog()!, 'Join').disabled).toBe(false);
    expect(shelfGroups()).toEqual([{ label: 'The Saga', books: ['s1', 's2'] }, { label: null, books: ['lone'] }]);
  });

  it('warns that a named series of one loses its name', async () => {
    db.worlds.push({ id: 'w3', name: 'Solo Saga', flag: true, books: [sum('solo', 'w3', 1, 'Solo')], entries: 0 });
    await show();
    await openJoin('solo');
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    expect(dialog()!.textContent).toContain('The series name “Solo Saga” will be removed.');
  });

  it('on the web shows the backup note with a link to the Backup page', async () => {
    web.active = true;
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    const link = dialog()!.querySelector<HTMLAnchorElement>('a[href="/backup"]')!;
    expect(link.textContent).toBe('Download a backup first');
  });

  it('works from the keyboard: Enter moves on, Escape cancels and focus returns to the menu button', async () => {
    await show();
    await openJoin();
    const trigger = document.querySelector<HTMLButtonElement>('[data-book="lone"] [data-act="menu"]')!;
    const target = inDialog('The Saga');
    expect(document.activeElement).toBe(target);
    target.click();
    flushSync();
    submit(); // Enter in a form submits it
    await settle();
    expect(dialog()!.contains(document.activeElement)).toBe(true);
    key('Escape');
    await settle();
    expect(dialog()).toBeNull();
    expect(api.joinSeries).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(trigger);
  });
});

describe('the join dialog checks before the backup', () => {
  it('a refusal from the dry run is shown; no backup is taken, nothing is joined, focus stays in the dialog', async () => {
    api.checkJoin.mockRejectedValueOnce('Two sets of notes for one book.');
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    button(dialog()!, 'Join').click();
    await settle();
    expect(api.checkJoin).toHaveBeenCalledWith('lone', 'w1', [], null);
    expect(api.safetyBackup).not.toHaveBeenCalled();
    expect(api.joinSeries).not.toHaveBeenCalled();
    const d = dialog()!;
    expect(d.querySelector('[role=alert]')!.textContent).toContain('Two sets of notes for one book.');
    expect(d.querySelectorAll('[role=alert], [aria-live]')).toHaveLength(1);
    expect(d.contains(document.activeElement)).toBe(true);
    key('Escape');
    await settle();
    expect(dialog()).toBeNull();
  });

  it('keeps focus in the dialog while joining (the buttons are disabled)', async () => {
    let release!: () => void;
    api.checkJoin.mockImplementationOnce(() => new Promise<void>((r) => (release = r)));
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    button(dialog()!, 'Join').click();
    await settle();
    expect(button(dialog()!, 'Join').disabled).toBe(true);
    expect(dialog()!.contains(document.activeElement)).toBe(true);
    release();
    await settle();
  });

  it('Tab stays inside from the step summary: Shift+Tab goes to the last button', async () => {
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    expect(document.activeElement!.tagName).toBe('P');
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true }));
    expect(document.activeElement).toBe(button(dialog()!, 'Join'));
  });

  it('going Back and on with the same target keeps the merge choices; another target starts afresh', async () => {
    db.matches = [characterMatch(1)];
    db.worlds.push({ id: 'w3', name: 'Other', flag: false, books: [sum('other', 'w3', 1, 'Other Book')], entries: 0 });
    await show();
    await openJoin();
    inDialog('The Saga').click();
    flushSync();
    submit();
    await settle();
    inDialog('Merge into Anne 1 (character)').click();
    flushSync();
    button(dialog()!, 'Back').click();
    await settle();
    submit();
    await settle();
    expect(inDialog('Merge into Anne 1 (character)').checked).toBe(true);
    button(dialog()!, 'Back').click();
    await settle();
    inDialog('Combine with Other Book').click();
    flushSync();
    type(dialog()!.querySelector<HTMLInputElement>('#join-series-name')!, 'Twins');
    submit();
    await settle();
    expect(inDialog('Keep separate').checked).toBe(true);
    expect(dialog()!.textContent).toContain('look like ones already in “Other Book”');
  });
});
