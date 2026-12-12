// @vitest-environment jsdom
// Find bar wired like the write page: the REAL manuscript store, the real find-in-book code and a real TipTap
// editor whose updates autosave through `manuscript.queueSave`, over an in-memory data layer whose saves bump
// `updated_at` (as the Rust backend does), so a stray autosave shows up as a stale whole-book replace or as old
// text written over a replaced chapter.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import type { Chapter, ReplaceEdit } from '$lib/types';

const db = vi.hoisted(() => ({
  rows: {} as Record<string, { content: string; updated_at: string }>,
  clock: 0,
  failReloadList: false,
  replaceGate: null as Promise<void> | null
}));
const api = vi.hoisted(() => ({
  getBook: vi.fn(), listBooks: vi.fn(), setActiveBook: vi.fn(), listChapters: vi.fn(), getChapter: vi.fn(),
  saveChapterContent: vi.fn(), replaceInChapters: vi.fn(), updateChapterBreakdown: vi.fn()
}));
vi.mock('$lib/data', () => ({ data: api }));

import { manuscript } from '$lib/stores/manuscript.svelte';
import { FindReplace } from '$lib/editor/extensions/findReplace';
import { lockEditor, resetFindBar, unlockEditor } from '$lib/findBarState.svelte';
import FindBar from './FindBar.svelte';

const ids = ['c1', 'c2', 'c3'];
const docOf = (...paras: string[]) => JSON.stringify({ type: 'doc', content: paras.map((t) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] })) });
const textOf = (id: string) => (JSON.parse(db.rows[id].content).content as { content?: { text: string }[] }[]).map((p) => (p.content ?? []).map((t) => t.text).join('')).join('|');
const summary = (id: string, i: number) => ({ id, position: i + 1, kind: 'chapter' as const, number_label: String(i + 1), title: `T${i + 1}`, word_count: 0, status: 'draft' as const });
const chapter = (id: string): Chapter => ({
  ...summary(id, ids.indexOf(id)), book_id: 'b1', content: db.rows[id].content, summary_text: null, pov_entry_id: null,
  location_entry_id: null, timeline_note: null, notes: '{}', updated_at: db.rows[id].updated_at
});
const bump = () => `t${++db.clock}`;

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
});

let app: ReturnType<typeof mount> | undefined;
let editor: Editor | undefined;

beforeEach(async () => {
  vi.useFakeTimers();
  resetFindBar();
  db.clock = 0; db.failReloadList = false; db.replaceGate = null;
  db.rows = { c1: { content: docOf('The cat sat.'), updated_at: bump() }, c2: { content: docOf('A cat.'), updated_at: bump() }, c3: { content: docOf('A dog.'), updated_at: bump() } };
  for (const f of Object.values(api)) f.mockReset();
  api.getBook.mockResolvedValue({ world_id: 'w', book_id: 'b1', title: 'B', subtitle: null, author: null, trim_size: '5x8' });
  api.listBooks.mockResolvedValue([]);
  api.listChapters.mockImplementation(async () => {
    if (db.failReloadList) throw new Error('disk gone');
    return ids.map(summary);
  });
  api.getChapter.mockImplementation(async (id: string) => chapter(id));
  api.saveChapterContent.mockImplementation(async (id: string, content: string) => {
    db.rows[id] = { content, updated_at: bump() };
    return { word_count: 1, updated_at: db.rows[id].updated_at, revision_created: false };
  });
  api.replaceInChapters.mockImplementation(async (_book: string, edits: ReplaceEdit[]) => {
    if (db.replaceGate) await db.replaceGate;
    for (const e of edits) if (db.rows[e.chapter_id].updated_at !== e.expected_updated_at) throw `chapter ${e.chapter_id} changed since it was searched`;
    return edits.map((e) => {
      db.rows[e.chapter_id] = { content: e.content, updated_at: bump() };
      return { chapter_id: e.chapter_id, word_count: 1, updated_at: db.rows[e.chapter_id].updated_at };
    });
  });
  await manuscript.init();
  manuscript.error = null;
});
afterEach(() => {
  if (app) unmount(app);
  editor?.destroy();
  app = undefined; editor = undefined;
  document.body.innerHTML = '';
  vi.useRealTimers();
});

function render() {
  const host = document.createElement('div');
  document.body.appendChild(host);
  editor = new Editor({
    element: host,
    content: JSON.parse(manuscript.current!.content),
    extensions: [StarterKit, FindReplace],
    // as Editor.svelte's onUpdate -> onchange -> the write page's manuscript.queueSave
    onUpdate: ({ editor: ed }) => manuscript.queueSave(manuscript.current!.id, JSON.stringify(ed.getJSON()))
  });
  app = mount(FindBar, { target: document.body, props: { editor, onclose: () => {} } });
  flushSync();
}
const settle = async (ms = 300) => { await vi.advanceTimersByTimeAsync(ms); flushSync(); };
const input = (label: string) => document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
const button = (label: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === label)!;
const confirmBtn = (label: string) => [...document.querySelectorAll<HTMLButtonElement>('[aria-label="Confirm replace all"] button')].find((b) => b.textContent!.trim() === label)!;
const type = async (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); await settle(); };
const alertText = () => document.querySelector('[role="alert"]')?.textContent ?? '';
async function askReplaceAll(query = 'cat', replacement = 'dog') {
  render();
  await type(input('Find'), query);
  await type(input('Replace with'), replacement);
  const sel = document.querySelector<HTMLSelectElement>('select[aria-label="Search in"]')!;
  sel.value = 'book'; sel.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); await settle();
  button('Replace all').click(); await settle(0);
}

describe('Find bar with the real manuscript store and autosave', () => {
  it('locking and unlocking the editor never autosaves its text', async () => {
    render();
    lockEditor(editor!, 'scanning');
    unlockEditor(editor!);
    lockEditor(editor!, 'stale');
    await settle(5000);
    expect(api.saveChapterContent).not.toHaveBeenCalled();
  });

  it('whole-book Replace all succeeds when the open chapter has a match, and no old text is written back later', async () => {
    await askReplaceAll();
    expect(document.body.textContent).toContain('Replace 2 matches in 2 chapters?');
    confirmBtn('Replace').click(); await settle(0);
    expect(alertText()).toBe('');
    expect(document.body.textContent).toContain('Replaced 2 matches in 2 chapters.');
    expect(editor!.isEditable).toBe(true);
    await settle(5000);
    expect(textOf('c1')).toBe('The dog sat.');
    expect(textOf('c2')).toBe('A dog.');
    expect(api.saveChapterContent).not.toHaveBeenCalled();
  });

  it('when the reload fails, the stale editor never writes its old text over the replaced chapter', async () => {
    await askReplaceAll();
    db.failReloadList = true;
    confirmBtn('Replace').click(); await settle(0);
    expect(alertText()).toContain('The text was replaced, but the chapter could not be reloaded');
    expect(editor!.isEditable).toBe(false);
    await settle(5000);
    expect(textOf('c1')).toBe('The dog sat.');
    expect(api.saveChapterContent).not.toHaveBeenCalled();
  });

  it('a locked editor ignores commands (toolbar Bold) and autosaves nothing', async () => {
    render();
    editor!.commands.setTextSelection({ from: 5, to: 8 });
    const before = editor!.getJSON();
    lockEditor(editor!, 'replacing');
    editor!.chain().focus().toggleBold().run();
    editor!.commands.insertContent('x');
    expect(editor!.getJSON()).toEqual(before);
    await settle(5000);
    expect(api.saveChapterContent).not.toHaveBeenCalled();
    unlockEditor(editor!);
    editor!.chain().toggleBold().run();
    expect(editor!.getHTML()).toContain('<strong>cat</strong>');
  });

  it('refuses to open another chapter while a whole-book replace is writing', async () => {
    let release!: () => void;
    db.replaceGate = new Promise<void>((r) => { release = r; });
    await askReplaceAll();
    confirmBtn('Replace').click(); await settle(0);
    expect(manuscript.replacing).toBe(true);
    api.getChapter.mockClear();
    await manuscript.open('c3');
    expect(api.getChapter).not.toHaveBeenCalled();
    expect(manuscript.current?.id).toBe('c1');
    release(); await settle(0);
    expect(manuscript.replacing).toBe(false);
    expect(textOf('c1')).toBe('The dog sat.');
    await manuscript.open('c3');
    expect(manuscript.current?.id).toBe('c3');
  });

  it('asks with exactly the number of matches the replace changes', async () => {
    db.rows.c1 = { content: docOf('Cat sat. cat ran.'), updated_at: bump() };
    await askReplaceAll('cat', 'cat');
    expect(document.body.textContent).toContain('Replace 1 match in 1 chapter?');
    confirmBtn('Replace').click(); await settle(0);
    expect(document.body.textContent).toContain('Replaced 1 match in 1 chapter.');
    expect(textOf('c1')).toBe('cat sat. cat ran.');
  });
});
