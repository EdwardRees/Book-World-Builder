// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { CharacterKnowledge, EntrySummary, Fact, FactKnowers, IronyGap, Knowledge, WorldChapter } from '$lib/types';

const ch = (id: string, book: string, n: string): WorldChapter => ({ id, book_id: book, book_title: `Book ${book}`, kind: 'chapter', number_label: n, title: '', position: 1 });
const chapters = [ch('c1', '1', '1'), ch('c2', '1', '2'), ch('c3', '2', '1')];
const entry = (id: string, name: string, type = 'character'): EntrySummary => ({ id, name, type } as unknown as EntrySummary);
const entries = [entry('aria', 'Aria'), entry('bram', 'Bram'), entry('tower', 'Tower', 'place')];
const fact = (id: string, text: string, over: Partial<Fact> = {}): Fact => ({ id, world_id: 'w', about_entry_id: null, about_entry_name: null, text, is_true: true, from_chapter_id: null, reveal_chapter_id: null, knower_count: 0, created_at: 't', updated_at: 't', ...over });
const facts = [fact('f1', 'The queen lives', { about_entry_id: 'aria', about_entry_name: 'Aria', reveal_chapter_id: 'c2', knower_count: 1 }), fact('f2', 'The harbor is cursed', { is_true: false })];
const rec = (id: string, over: Partial<Knowledge> = {}): Knowledge => ({ id, fact_id: 'f1', entry_id: 'aria', entry_name: 'Aria', learned_chapter_id: 'c1', learned_cleared: false, stance: 'knows', how: 'overheard', notes: null, created_at: 't', updated_at: 't', ...over });
const known = (r: Knowledge, f: Fact, reader = false): CharacterKnowledge => ({ record: r, fact: f, reader_knows: reader });

const api = vi.hoisted(() => ({
  listFacts: vi.fn(), listEntries: vi.fn(), listWorldChapters: vi.fn(), characterKnowledge: vi.fn(), factKnowers: vi.fn(), ironyGaps: vi.fn(),
  createFact: vi.fn(), updateFact: vi.fn(), deleteFact: vi.fn(), createKnowledge: vi.fn(), updateKnowledge: vi.fn(), deleteKnowledge: vi.fn()
}));
const url = vi.hoisted(() => ({ search: '' }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/state', () => ({ page: { get url() { return new URL(`http://x/lens${url.search}`); } } }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { world_id: 'w' }, flush: async () => {} } }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const $ = (s: string) => document.querySelector<HTMLElement>(s)!;
const $$ = (s: string) => [...document.querySelectorAll<HTMLElement>(s)];
const set = (el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement, v: string) => { el.value = v; el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true })); flushSync(); };
const click = async (el: HTMLElement) => { el.click(); await settle(); };
const btn = (root: ParentNode, text: string) => [...root.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent!).trim().startsWith(text))!;
const cellText = (c: Element) => [...c.childNodes].map((n) => n.textContent!.trim()).filter(Boolean).join(' ');
const rows = (sel = '#lens-results tbody tr') => $$(sel).map((r) => [...r.children].map(cellText).filter(Boolean).join(' ').replace(/\s+/g, ' ').trim());

async function render(search = '') {
  url.search = search;
  app = mount(Page, { target: document.body });
  await settle();
}
beforeEach(() => {
  for (const f of Object.values(api)) f.mockReset();
  api.listFacts.mockResolvedValue(structuredClone(facts));
  api.listEntries.mockResolvedValue(structuredClone(entries));
  api.listWorldChapters.mockResolvedValue(structuredClone(chapters));
  api.characterKnowledge.mockResolvedValue([known(rec('r1'), facts[0], true)]);
  api.factKnowers.mockResolvedValue({ fact: facts[0], reader_knows: true, knowers: [rec('r1'), rec('r2', { entry_id: 'bram', entry_name: 'Bram', stance: 'suspects', learned_chapter_id: null })] } satisfies FactKnowers);
  api.ironyGaps.mockResolvedValue([{ fact: facts[1], stance: 'believes', learned_chapter_id: 'c1' }, { fact: facts[0], stance: null, learned_chapter_id: null }] satisfies IronyGap[]);
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('story lens page', () => {
  it('loads the world and shows the first character as of the end of the story', async () => {
    await render();
    expect(api.listFacts).toHaveBeenCalledWith('w');
    expect(api.characterKnowledge).toHaveBeenLastCalledWith('aria', null);
    expect([...$('#lens-char').querySelectorAll('option')].map((o) => o.textContent)).toEqual(['Aria', 'Bram']);
    expect([...$('#lens-asof').querySelectorAll('option')].map((o) => o.textContent)).toEqual(['The end of the story', 'Book 1: Chapter 1', 'Book 1: Chapter 2', 'Book 2: Chapter 1']);
    expect(rows()).toEqual(['The queen lives about Aria Knows Book 1: Chapter 1 overheard Yes Edit Remove…']);
    expect($('h2').textContent).toContain('What Aria knows at the end of the story');
  });
  it('passes the chosen chapter and character to the adapter', async () => {
    await render();
    set($('#lens-asof') as HTMLSelectElement, 'c2'); await settle();
    expect(api.characterKnowledge).toHaveBeenLastCalledWith('aria', 'c2');
    expect($('h2').textContent).toContain('as of Book 1: Chapter 2');
    set($('#lens-char') as HTMLSelectElement, 'bram'); await settle();
    expect(api.characterKnowledge).toHaveBeenLastCalledWith('bram', 'c2');
  });
  it('shows who knows a fact with the reader state, and says when nobody does', async () => {
    await render();
    await click(btn(document, 'By fact'));
    expect(api.factKnowers).toHaveBeenLastCalledWith('f1', null);
    expect($('[data-reader]').textContent).toContain('The reader knows it');
    expect($('[data-reader]').textContent).toContain('Book 1: Chapter 2');
    expect(rows()).toEqual(['Aria Knows Book 1: Chapter 1 overheard Edit Remove…', 'Bram Suspects From the start overheard Edit Remove…']);
    api.factKnowers.mockResolvedValue({ fact: facts[0], reader_knows: false, knowers: [] });
    set($('#lens-asof') as HTMLSelectElement, 'c1'); await settle();
    expect($('[data-reader]').textContent).toContain('does not know it yet');
    expect($('#lens-results').textContent).toContain('No character knows this as of Book 1: Chapter 1');
  });
  it('lists irony gaps with the character standing', async () => {
    await render();
    await click(btn(document, 'Irony gaps'));
    expect(api.ironyGaps).toHaveBeenLastCalledWith('aria', null);
    expect(rows()).toEqual(['The harbor is cursed lie or rumour Believes only From the start', 'The queen lives about Aria Does not know Book 1: Chapter 2']);
    api.ironyGaps.mockResolvedValue([]);
    set($('#lens-asof') as HTMLSelectElement, 'c3'); await settle();
    expect($('#lens-results').textContent).toContain('No gaps for Aria');
  });
  it('honours mode, entry and fact in the address (the audit and entry links)', async () => {
    await render('?mode=fact&fact=f2');
    expect(api.factKnowers).toHaveBeenLastCalledWith('f2', null);
    expect(($('#lens-fact') as HTMLSelectElement).value).toBe('f2');
    unmount(app!); document.body.innerHTML = '';
    await render('?mode=character&entry=bram');
    expect(api.characterKnowledge).toHaveBeenLastCalledWith('bram', null);
  });
  it('adds a fact with the form and reloads', async () => {
    await render();
    await click(btn(document, 'Add a fact'));
    const form = $('form[aria-label="Add fact"]');
    await click(btn(form, 'Save fact'));
    expect(form.textContent).toContain('Write the fact.');
    expect(api.createFact).not.toHaveBeenCalled();
    set(form.querySelector('textarea')!, 'Zed is a spy');
    const sels = form.querySelectorAll('select');
    set(sels[0], 'bram'); set(sels[2], 'c3');
    set(form.querySelector('input[type="checkbox"]')!, 'on'); (form.querySelector('input[type="checkbox"]') as HTMLInputElement).click(); flushSync();
    api.createFact.mockResolvedValue(fact('f3', 'Zed is a spy'));
    api.listFacts.mockResolvedValue([...facts, fact('f3', 'Zed is a spy')]);
    await click(btn(form, 'Save fact'));
    expect(api.createFact).toHaveBeenCalledWith('w', { text: 'Zed is a spy', about_entry_id: 'bram', is_true: false, from_chapter_id: null, reveal_chapter_id: 'c3' });
    expect($('form[aria-label="Add fact"]')).toBeNull();
    expect($$('[data-fact-row]').length).toBe(3);
  });
  it('shows a backend error in the form and keeps it open; Esc cancels', async () => {
    await render();
    await click(btn(document, 'Add a fact'));
    api.createFact.mockRejectedValue('Text is too long (max 2000 characters)');
    set($('form textarea') as HTMLTextAreaElement, 'x');
    await click(btn($('form'), 'Save fact'));
    expect($('form [role="alert"]').textContent).toContain('too long');
    $('form').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await settle();
    expect(document.querySelector('form')).toBeNull();
  });
  it('edits and deletes a fact with a confirmation', async () => {
    await render();
    await click(btn($('[data-fact-row="f2"]'), 'Edit fact'));
    const form = $('form[aria-label="Edit fact"]');
    expect(form.querySelector('textarea')!.value).toBe('The harbor is cursed');
    expect((form.querySelector('input[type="checkbox"]') as HTMLInputElement).checked).toBe(false);
    api.updateFact.mockResolvedValue(facts[1]);
    await click(btn(form, 'Save fact'));
    expect(api.updateFact).toHaveBeenCalledWith('f2', { text: 'The harbor is cursed', about_entry_id: null, is_true: false, from_chapter_id: null, reveal_chapter_id: null });
    await click(btn($('[data-fact-row="f1"]'), 'Delete fact'));
    expect(document.body.textContent).toContain('and the 1 record of who knows it');
    expect(api.deleteFact).not.toHaveBeenCalled();
    api.deleteFact.mockResolvedValue(undefined);
    await click(btn($('[data-fact-row="f1"]'), 'Confirm delete'));
    expect(api.deleteFact).toHaveBeenCalledWith('f1');
  });
  it('adds a record for the chosen character, preselecting the lens chapter', async () => {
    await render();
    set($('#lens-asof') as HTMLSelectElement, 'c2'); await settle();
    await click(btn(document, 'Add what Aria knows'));
    const form = $('form[aria-label="Add what a character knows"]');
    const sels = form.querySelectorAll('select');
    expect(sels[0].disabled).toBe(true);
    expect(sels[0].value).toBe('aria');
    expect(sels[3].value).toBe('c2');
    await click(btn(form, 'Save'));
    expect(form.textContent).toContain('Choose a fact.');
    set(sels[1], 'f2'); set(sels[2], 'believes');
    set(form.querySelector('input')!, ' heard it ');
    api.createKnowledge.mockResolvedValue(rec('r9'));
    await click(btn(form, 'Save'));
    expect(api.createKnowledge).toHaveBeenCalledWith('f2', 'aria', { learned_chapter_id: 'c2', stance: 'believes', how: 'heard it', notes: null });
  });
  it('edits and removes a record, with the fact and character fixed', async () => {
    await render();
    await click(btn($('[data-record="r1"]'), 'Edit record'));
    const form = $('form[aria-label="Edit what a character knows"]');
    const sels = form.querySelectorAll('select');
    expect([sels[0].disabled, sels[1].disabled]).toEqual([true, true]);
    set(sels[2], 'suspects');
    api.updateKnowledge.mockResolvedValue(rec('r1'));
    await click(btn(form, 'Save'));
    expect(api.updateKnowledge).toHaveBeenCalledWith('r1', { learned_chapter_id: 'c1', stance: 'suspects', how: 'overheard', notes: null });
    await click(btn($('[data-record="r1"]'), 'Remove record'));
    api.deleteKnowledge.mockResolvedValue(undefined);
    await click(btn($('[data-record="r1"]'), 'Confirm remove'));
    expect(api.deleteKnowledge).toHaveBeenCalledWith('r1');
  });
  it('explains a record whose chapter was deleted', async () => {
    api.characterKnowledge.mockResolvedValue([known(rec('r1', { learned_chapter_id: null, learned_cleared: true }), facts[0])]);
    await render();
    expect(rows()[0]).toContain('Chapter deleted');
    expect(rows()[0]).toContain('Not yet');
  });
  it('shows load errors and lens errors', async () => {
    api.listFacts.mockRejectedValue('boom');
    await render();
    expect($('[role="alert"]').textContent).toBe('boom');
    unmount(app!); document.body.innerHTML = '';
    api.listFacts.mockResolvedValue([]);
    api.characterKnowledge.mockRejectedValue('That chapter does not exist in this world');
    await render();
    expect(document.body.textContent).toContain('That chapter does not exist');
  });
  it('has a keyboard-reachable form path for everything (no canvas, only tables, selects and buttons)', async () => {
    await render();
    expect(document.querySelector('canvas')).toBeNull();
    expect($$('table').length).toBe(2);
  });
});
