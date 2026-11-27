// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import Knows from './Knows.svelte';
import type { CharacterKnowledge, Fact, WorldChapter } from '$lib/types';

const chapters: WorldChapter[] = [1, 2].map((n) => ({ id: `c${n}`, book_id: 'b', book_title: 'B', kind: 'chapter', number_label: String(n), title: '', position: n }));
const fact = (id: string, text: string, is_true = true): Fact => ({ id, world_id: 'w', about_entry_id: null, about_entry_name: null, text, is_true, from_chapter_id: null, reveal_chapter_id: null, knower_count: 0, created_at: 't', updated_at: 't' });
const facts = [fact('f1', 'The queen lives'), fact('f2', 'A rumour', false)];
const record = (id: string, f: Fact, over = {}): CharacterKnowledge => ({
  fact: f, reader_knows: true,
  record: { id, fact_id: f.id, entry_id: 'aria', entry_name: 'Aria', learned_chapter_id: 'c2', learned_cleared: false, stance: 'suspects', how: 'a letter', notes: null, created_at: 't', updated_at: 't', ...over }
});
const onadd = vi.fn(async () => {}), onupdate = vi.fn(async () => {}), ondelete = vi.fn(async () => {});
let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 6; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const btn = (text: string) => [...document.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent!).trim().startsWith(text))!;
const render = (records: CharacterKnowledge[], f = facts) => { app = mount(Knows, { target: document.body, props: { entryId: 'aria', entryName: 'Aria', records, facts: f, chapters, onadd, onupdate, ondelete } }); flushSync(); };
beforeEach(() => { onadd.mockClear(); onupdate.mockClear(); ondelete.mockClear(); });
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('Knows section', () => {
  it('lists what the character learned with stance, chapter and how, and links to the lens', () => {
    render([record('r1', facts[0]), record('r2', facts[1], { stance: 'believes', learned_chapter_id: null })]);
    const items = [...document.querySelectorAll('li')].map((l) => l.textContent!.replace(/\s+/g, ' '));
    expect(items[0]).toContain('The queen lives');
    expect(items[0]).toContain('Suspects; learned: Chapter 2; a letter');
    expect(items[1]).toContain('Believes (a lie or rumour); learned: From the start');
    expect(document.querySelector('a')!.getAttribute('href')).toBe('/lens?mode=character&entry=aria');
  });
  it('says so when nothing is recorded, and points at the lens page when there are no facts', () => {
    render([], []);
    expect(document.body.textContent).toContain('Nothing recorded yet.');
    expect(document.body.textContent).toContain('There are no facts yet.');
    expect(document.querySelector('button')).toBeNull();
  });
  it('adds a record with the character fixed', async () => {
    render([]);
    btn('Add what Aria knows').click(); await settle();
    const form = document.querySelector('form')!;
    const sels = form.querySelectorAll('select');
    expect(sels[0].disabled).toBe(true);
    sels[1].value = 'f2'; sels[1].dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    [...form.querySelectorAll('button')].find((b) => b.textContent === 'Save')!.click(); await settle();
    expect(onadd).toHaveBeenCalledWith('f2', { learned_chapter_id: null, stance: 'knows', how: null, notes: null });
    expect(document.querySelector('form')).toBeNull();
  });
  it('edits and removes with a confirmation', async () => {
    render([record('r1', facts[0])]);
    btn('Edit').click(); await settle();
    const form = document.querySelector('form')!;
    form.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await settle();
    expect(document.querySelector('form')).toBeNull();
    btn('Remove').click(); await settle();
    expect(ondelete).not.toHaveBeenCalled();
    btn('Remove').click(); await settle();
    expect(ondelete).toHaveBeenCalledWith('r1');
  });
});
