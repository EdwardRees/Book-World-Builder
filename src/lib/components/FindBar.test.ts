// @vitest-environment jsdom
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { FindReplace } from '$lib/editor/extensions/findReplace';
import { findBar, resetFindBar, lockEditor, lockOf, unlockEditor } from '$lib/findBarState.svelte';
import type { BookScan } from '$lib/findBook';

const m = vi.hoisted(() => ({
  scanBook: vi.fn(),
  replaceInBook: vi.fn(),
  ms: {
    flush: vi.fn(async () => {}), open: vi.fn(async () => {}), reloadAfterReplace: vi.fn(async () => {}),
    saveState: 'saved', error: null as string | null,
    book: { book_id: 'b1' }, current: { id: 'c1' }, chapters: [{ id: 'c1' }, { id: 'c2' }, { id: 'c3' }]
  }
}));
vi.mock('$lib/findBook', () => ({ scanBook: m.scanBook, replaceInBook: m.replaceInBook }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: m.ms }));

import FindBar from './FindBar.svelte';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
});

const para = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const doc = { type: 'doc', content: [para('The cat sat. Cat!'), para('A cat.')] };

let app: ReturnType<typeof mount> | undefined;
let editor: Editor | undefined;
const onclose = vi.fn();

function render(content: object = doc) {
  const host = document.createElement('div');
  document.body.appendChild(host);
  editor = new Editor({ element: host, content, extensions: [StarterKit, FindReplace] });
  app = mount(FindBar, { target: document.body, props: { editor, onclose } });
  flushSync();
}
beforeEach(() => {
  vi.useFakeTimers();
  resetFindBar();
  onclose.mockClear();
  m.scanBook.mockReset(); m.replaceInBook.mockReset();
  m.ms.flush.mockClear(); m.ms.open.mockClear(); m.ms.reloadAfterReplace.mockClear();
  m.ms.saveState = 'saved'; m.ms.error = null;
});
afterEach(() => {
  if (app) unmount(app);
  editor?.destroy();
  app = undefined; editor = undefined;
  document.body.innerHTML = '';
  vi.useRealTimers();
});

const settle = async (ms = 300) => { await vi.advanceTimersByTimeAsync(ms); flushSync(); };
const input = (label: string) => document.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
const button = (label: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === label || b.getAttribute('aria-label') === label)!;
const confirmBtn = (label: string) => [...document.querySelectorAll<HTMLButtonElement>('[aria-label="Confirm replace all"] button')].find((b) => b.textContent!.trim() === label)!;
const type = async (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); await settle(); };
const status = () => document.querySelector('[role="status"]')!.textContent!.trim();
const key = (el: Element, k: string, shift = false) => { el.dispatchEvent(new KeyboardEvent('keydown', { key: k, shiftKey: shift, bubbles: true })); flushSync(); };
const api = () => editor!.storage.findReplace.api!;
const cur = () => api().state(editor!.view).current;
const text = () => editor!.state.doc.textContent;
const scan = (counts: number[], over: Partial<BookScan> = {}): BookScan => ({
  chapters: counts.map((count, i) => ({ id: `c${i + 1}`, title: `T${i + 1}`, label: `Chapter ${i + 1}. T${i + 1}`, count, updated_at: 'u', content: '{}' })),
  total: counts.reduce((a, b) => a + b, 0), ...over
});
const chooseBook = async () => {
  const sel = document.querySelector<HTMLSelectElement>('select[aria-label="Search in"]')!;
  sel.value = 'book'; sel.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); await settle();
};

describe('FindBar', () => {
  it('is a labelled search region with labelled fields and defaults to this chapter', () => {
    render();
    const region = document.querySelector('[role="search"]')!;
    expect(region.getAttribute('aria-label')).toBe('Find and replace');
    expect(input('Find')).not.toBeNull();
    expect(input('Replace with')).not.toBeNull();
    expect(input('Match case')).not.toBeNull();
    expect(input('Whole word')).not.toBeNull();
    expect(document.querySelector<HTMLSelectElement>('select[aria-label="Search in"]')!.value).toBe('chapter');
    expect(document.querySelector('[role="status"]')!.getAttribute('aria-live')).toBe('polite');
  });

  it('shows "n of m" for a query, selecting the first match, and "No matches" for none', async () => {
    render();
    await type(input('Find'), 'cat');
    expect(status()).toBe('1 of 3');
    expect(cur()).toBe(0);
    expect(editor!.state.selection.from).toBe(5);
    await type(input('Find'), 'zzz');
    expect(status()).toBe('No matches');
    await type(input('Find'), '');
    expect(status()).toBe('');
  });

  it('does not take focus from the Find field when searching', async () => {
    render();
    input('Find').focus();
    await type(input('Find'), 'cat');
    expect(document.activeElement).toBe(input('Find'));
  });

  it('Next and Previous buttons and Enter / Shift+Enter move the current match', async () => {
    render();
    await type(input('Find'), 'cat');
    button('Next').click(); flushSync();
    expect(status()).toBe('2 of 3');
    button('Previous').click(); flushSync();
    expect(status()).toBe('1 of 3');
    key(input('Find'), 'Enter');
    expect(status()).toBe('2 of 3');
    key(input('Find'), 'Enter', true);
    expect(status()).toBe('1 of 3');
  });

  it('match case and whole word change the matches', async () => {
    render({ type: 'doc', content: [para('cat concat Cat')] });
    await type(input('Find'), 'cat');
    expect(status()).toBe('1 of 3');
    input('Match case').click(); flushSync(); await settle();
    expect(status()).toBe('1 of 2');
    input('Whole word').click(); flushSync(); await settle();
    expect(status()).toBe('1 of 1');
  });

  it('Replace changes the current match and Replace all changes the rest, with counts', async () => {
    render();
    await type(input('Find'), 'cat');
    await type(input('Replace with'), 'dog');
    button('Replace').click(); flushSync();
    expect(text()).toBe('The dog sat. Cat!A cat.');
    expect(status()).toBe('1 of 2');
    button('Replace all').click(); flushSync();
    expect(text()).toBe('The dog sat. dog!A dog.');
    expect(status()).toBe('Replaced 2 matches.');
  });

  it('says when only the nearest matches are highlighted', async () => {
    render({ type: 'doc', content: [para('cat '.repeat(2100))] });
    await type(input('Find'), 'cat');
    expect(status()).toBe('1 of 2100 (the 2,000 nearest highlighted)');
  });

  it('Escape calls onclose and Close does too', () => {
    render();
    key(input('Find'), 'Escape');
    expect(onclose).toHaveBeenCalledOnce();
    button('Close').click();
    expect(onclose).toHaveBeenCalledTimes(2);
  });

  describe('whole book', () => {
    it('flushes, scans, and lists only chapters with matches, each with its count', async () => {
      m.scanBook.mockResolvedValue(scan([2, 0, 1]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      expect(m.ms.flush).toHaveBeenCalled();
      expect(m.scanBook).toHaveBeenLastCalledWith('b1', ['c1', 'c2', 'c3'], 'cat', { caseSensitive: false, wholeWord: false });
      const items = [...document.querySelectorAll('[aria-label="Matches by chapter"] button')].map((b) => b.textContent!.replace(/\s+/g, ' ').trim());
      expect(items).toEqual(['Chapter 1. T1 2', 'Chapter 3. T3 1']);
      expect(status()).toContain('3 matches in 2 chapters');
    });

    it('clicking a chapter opens it', async () => {
      m.scanBook.mockResolvedValue(scan([2, 0, 1]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      [...document.querySelectorAll<HTMLButtonElement>('[aria-label="Matches by chapter"] button')][1].click();
      expect(m.ms.open).toHaveBeenCalledWith('c3');
      expect(findBar.pending).toBe('first');
    });

    it('does not scan when the save fails, and says so', async () => {
      m.ms.flush.mockImplementationOnce(async () => { m.ms.saveState = 'error'; m.ms.error = 'disk full'; });
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      expect(m.scanBook).not.toHaveBeenCalled();
      expect(document.querySelector('[role="alert"]')!.textContent).toContain('disk full');
    });

    it('Next past the last match of this chapter opens the next chapter with matches', async () => {
      m.scanBook.mockResolvedValue(scan([3, 0, 1]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Next').click(); button('Next').click(); flushSync();
      expect(status()).toContain('3 of 3');
      expect(m.ms.open).not.toHaveBeenCalled();
      button('Next').click(); flushSync(); await settle(0);
      expect(m.ms.open).toHaveBeenCalledWith('c3');
      expect(findBar.pending).toBe('first');
    });

    it('Previous before the first match opens the previous chapter at its last match', async () => {
      m.ms.chapters = [{ id: 'c1' }, { id: 'c2' }, { id: 'c3' }];
      m.scanBook.mockResolvedValue(scan([1, 0, 3]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      // the editor shows chapter c1 (the first with matches), so Previous wraps to the last chapter with matches
      button('Previous').click(); flushSync(); await settle(0);
      expect(m.ms.open).toHaveBeenCalledWith('c3');
      expect(findBar.pending).toBe('last');
    });

    it('Replace all asks first, flushes, replaces, then reloads and reports', async () => {
      m.scanBook.mockResolvedValue(scan([2, 0, 1]));
      m.replaceInBook.mockResolvedValue({ replaced: 3, chapters: 2 });
      render();
      await type(input('Find'), 'cat');
      await type(input('Replace with'), 'dog');
      await chooseBook();
      m.ms.flush.mockClear();
      button('Replace all').click(); await settle(0);
      expect(document.body.textContent).toContain('Replace 3 matches in 2 chapters?');
      expect(m.replaceInBook).not.toHaveBeenCalled();
      expect(editor!.isEditable).toBe(false);
      m.ms.flush.mockClear();
      confirmBtn('Replace').click(); await settle(0);
      expect(m.ms.flush).toHaveBeenCalled();
      expect(m.replaceInBook).toHaveBeenCalledWith('b1', expect.objectContaining({ total: 3 }), 'cat', 'dog', { caseSensitive: false, wholeWord: false });
      expect(m.ms.reloadAfterReplace).toHaveBeenCalledOnce();
      expect(editor!.isEditable).toBe(true);
      expect(findBar.message).toBe("Replaced 3 matches in 2 chapters. Each chapter's earlier text is in History.");
    });

    it('Cancel leaves everything alone', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      confirmBtn('Cancel').click(); flushSync();
      expect(m.replaceInBook).not.toHaveBeenCalled();
      expect(document.body.textContent).not.toContain('chapters?');
      expect(editor!.isEditable).toBe(true);
    });

    it('a rejected replace shows an alert and changes nothing', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      m.replaceInBook.mockRejectedValue(new Error('chapter changed since the scan'));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      confirmBtn('Replace').click(); await settle(0);
      expect(document.querySelector('[role="alert"]')!.textContent).toContain('chapter changed since the scan');
      expect(m.ms.reloadAfterReplace).not.toHaveBeenCalled();
      expect(editor!.isEditable).toBe(true);
      expect(text()).toBe('The cat sat. Cat!A cat.');
    });

    it('Replace all rescans just before replacing, so a stale scan is never applied', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      m.replaceInBook.mockResolvedValue({ replaced: 2, chapters: 1 });
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      m.scanBook.mockClear();
      button('Replace all').click(); await settle(0);
      expect(m.scanBook).toHaveBeenCalledTimes(1);
      confirmBtn('Replace').click(); await settle(0);
      expect(m.scanBook.mock.invocationCallOrder[0]).toBeLessThan(m.replaceInBook.mock.invocationCallOrder[0]);
    });

    it('if the reload fails after the replace, says so, and keeps the editor read-only', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      m.replaceInBook.mockResolvedValue({ replaced: 2, chapters: 1 });
      m.ms.reloadAfterReplace.mockRejectedValueOnce(new Error('boom'));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      confirmBtn('Replace').click(); await settle(0);
      const alert = document.querySelector('[role="alert"]')!.textContent!;
      expect(alert).toContain('The text was replaced, but the chapter could not be reloaded. Reopen the chapter to see the changes.');
      expect(document.body.textContent).not.toContain('Nothing was replaced');
      expect(editor!.isEditable).toBe(false);
      unmount(app!); app = undefined;
      expect(editor!.isEditable).toBe(false);
    });

    it('moves focus to Cancel when the question opens and back to Replace all on Cancel', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').focus();
      button('Replace all').click(); await settle(0);
      expect(document.activeElement).toBe(confirmBtn('Cancel'));
      expect(document.querySelector('[role="alertdialog"]')).not.toBeNull();
      confirmBtn('Cancel').click(); await settle(0);
      expect(document.activeElement).toBe(button('Replace all'));
    });

    it('locks the editor before the scan and disables Next and the chapter list while asking', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      let editableDuringScan: boolean | undefined;
      m.scanBook.mockImplementationOnce(async () => { editableDuringScan = editor!.isEditable; return scan([2]); });
      button('Replace all').click(); await settle(0);
      expect(editableDuringScan).toBe(false);
      expect(button('Next').disabled).toBe(true);
      expect(document.querySelector<HTMLButtonElement>('[aria-label="Matches by chapter"] button')!.disabled).toBe(true);
    });

    it('rescans when the open chapter changes, so counts do not go stale', async () => {
      m.scanBook.mockResolvedValue(scan([3, 1]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      expect(status()).toContain('4 matches in 2 chapters');
      m.scanBook.mockClear();
      m.scanBook.mockResolvedValue(scan([0, 1]));
      editor!.commands.setContent({ type: 'doc', content: [para('nothing')] });
      await settle(600);
      expect(m.scanBook).not.toHaveBeenCalled(); // waits for a 1 s pause in the typing
      await settle(400); await settle(300);
      expect(m.scanBook).toHaveBeenCalledTimes(1);
      expect(status()).toContain('1 match in 1 chapter');
    });

    it('rescans straight after a single Replace in whole-book scope', async () => {
      m.scanBook.mockResolvedValue(scan([3]));
      render();
      await type(input('Find'), 'cat');
      await type(input('Replace with'), 'dog');
      await chooseBook();
      m.scanBook.mockClear();
      m.scanBook.mockResolvedValue(scan([2]));
      button('Replace').click(); await settle(0);
      expect(m.scanBook).toHaveBeenCalledTimes(1);
      expect(status()).toContain('2 matches in 1 chapter');
    });

    it('closing the bar during the pre-replace scan leaves the editor editable and asks nothing', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      let release!: (s: BookScan) => void;
      m.scanBook.mockImplementationOnce(() => new Promise<BookScan>((r) => { release = r; }));
      button('Replace all').click(); await settle(0);
      expect(editor!.isEditable).toBe(false);
      expect(document.querySelector('[role="alertdialog"]')).toBeNull(); // still scanning: no question yet
      unmount(app!); app = undefined;
      expect(editor!.isEditable).toBe(true);
      release(scan([2])); await settle(0);
      expect(editor!.isEditable).toBe(true);
      expect(document.querySelector('[role="alertdialog"]')).toBeNull();
      expect(m.replaceInBook).not.toHaveBeenCalled();
    });

    const failedReload = async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      m.replaceInBook.mockResolvedValue({ replaced: 2, chapters: 1 });
      m.ms.reloadAfterReplace.mockRejectedValueOnce(new Error('boom'));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      confirmBtn('Replace').click(); await settle(0);
      expect(editor!.isEditable).toBe(false);
    };
    const reopen = () => { unmount(app!); app = mount(FindBar, { target: document.body, props: { editor, onclose } }); flushSync(); };

    it('a stale editor stays read-only when the bar is closed, reopened and closed again', async () => {
      await failedReload();
      reopen();
      expect(editor!.isEditable).toBe(false);
      unmount(app!); app = undefined;
      expect(editor!.isEditable).toBe(false);
    });

    it('refuses a second Replace all on a stale editor with a clear alert', async () => {
      await failedReload();
      reopen(); await settle();
      m.scanBook.mockClear(); m.replaceInBook.mockClear();
      button('Replace all').click(); await settle(0);
      expect(document.querySelector('[role="alert"]')!.textContent).toContain('Reopen the chapter');
      expect(m.scanBook).not.toHaveBeenCalled();
      expect(m.replaceInBook).not.toHaveBeenCalled();
      expect(editor!.isEditable).toBe(false);
    });

    it('closing the bar while the replace is in flight keeps the editor read-only until it settles', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      let finish!: (r: { replaced: number; chapters: number }) => void;
      m.replaceInBook.mockImplementation(() => new Promise((r) => { finish = r; }));
      let reload!: () => void;
      m.ms.reloadAfterReplace.mockImplementationOnce(() => new Promise<void>((r) => { reload = r; }));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      confirmBtn('Replace').click(); await settle(0);
      unmount(app!); app = undefined;
      expect(editor!.isEditable).toBe(false);
      finish({ replaced: 2, chapters: 1 }); await settle(0);
      expect(editor!.isEditable).toBe(false); // reload still running
      reload(); await settle(0);
      expect(editor!.isEditable).toBe(true);
    });

    it('a bar reopened while the replace is in flight refuses Replace all, Replace and chapter hops until it settles', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      let finish!: (r: { replaced: number; chapters: number }) => void;
      m.replaceInBook.mockImplementation(() => new Promise((r) => { finish = r; }));
      let reload!: () => void;
      m.ms.reloadAfterReplace.mockImplementationOnce(() => new Promise<void>((r) => { reload = r; }));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      confirmBtn('Replace').click(); await settle(0);
      expect(m.replaceInBook).toHaveBeenCalledTimes(1);
      reopen(); await settle();
      m.scanBook.mockClear();
      const before = text();
      button('Replace all').click(); await settle(0);
      expect(document.querySelector('[role="alert"]')!.textContent).toContain('still running');
      expect(m.scanBook).not.toHaveBeenCalled();
      expect(document.querySelector('[role="alertdialog"]')).toBeNull();
      expect(editor!.isEditable).toBe(false);
      button('Replace').click(); await settle(0);
      expect(text()).toBe(before);
      button('Chapter 1. T1, 2 matches').click(); await settle(0);
      expect(m.ms.open).not.toHaveBeenCalled();
      const sel = document.querySelector<HTMLSelectElement>('select[aria-label="Search in"]')!;
      sel.value = 'chapter'; sel.dispatchEvent(new Event('change', { bubbles: true })); flushSync();
      button('Replace all').click(); await settle(0);
      expect(text()).toBe(before);
      unmount(app!); app = undefined; // closing the second bar must not release the first run's lock
      expect(editor!.isEditable).toBe(false);
      expect(m.replaceInBook).toHaveBeenCalledTimes(1);
      finish({ replaced: 2, chapters: 1 }); await settle(0);
      expect(editor!.isEditable).toBe(false); // reload still running
      reload(); await settle(0);
      expect(editor!.isEditable).toBe(true);
    });

    it('a late scan from a closed bar does not release the lock a reopened bar took', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      let release1!: (s: BookScan) => void;
      m.scanBook.mockImplementationOnce(() => new Promise<BookScan>((r) => { release1 = r; }));
      button('Replace all').click(); await settle(0);
      reopen(); await settle();
      expect(editor!.isEditable).toBe(true);
      let release2!: (s: BookScan) => void;
      m.scanBook.mockImplementationOnce(() => new Promise<BookScan>((r) => { release2 = r; }));
      button('Replace all').click(); await settle(0);
      expect(editor!.isEditable).toBe(false);
      release1(scan([2])); await settle(0);
      expect(editor!.isEditable).toBe(false); // still the second bar's scan
      release2(scan([2])); await settle(0);
      expect(document.querySelector('[role="alertdialog"]')).not.toBeNull();
      expect(editor!.isEditable).toBe(false);
      confirmBtn('Cancel').click(); flushSync();
      expect(editor!.isEditable).toBe(true);
    });

    const ask = async (counts = [2], over: Partial<BookScan> = {}) => {
      m.scanBook.mockResolvedValue(scan(counts, over));
      m.replaceInBook.mockResolvedValue({ replaced: 2, chapters: 1 });
      render();
      await type(input('Find'), 'cat');
      await type(input('Replace with'), 'dog');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      expect(document.querySelector('[role="alertdialog"]')).not.toBeNull();
    };

    it('freezes the search fields while asking, and a change from elsewhere cancels the question', async () => {
      await ask();
      expect(input('Find').readOnly).toBe(true);
      expect(input('Replace with').readOnly).toBe(true);
      expect(input('Match case').disabled).toBe(true);
      expect(input('Whole word').disabled).toBe(true);
      expect(document.querySelector<HTMLSelectElement>('select[aria-label="Search in"]')!.disabled).toBe(true);
      await type(input('Find'), 'a'); // e.g. Ctrl+F with a selection sets the query from outside the bar
      expect(document.querySelector('[role="alertdialog"]')).toBeNull();
      expect(editor!.isEditable).toBe(true);
      expect(input('Find').readOnly).toBe(false);
      expect(m.replaceInBook).not.toHaveBeenCalled();
    });

    it('Enter in the Find field does not move or open chapters while asking', async () => {
      await ask([1, 0, 2]);
      const before = cur();
      key(input('Find'), 'Enter', true);
      key(input('Find'), 'Enter');
      await settle(0);
      expect(m.ms.open).not.toHaveBeenCalled();
      expect(cur()).toBe(before);
      expect(document.querySelector('[role="alertdialog"]')).not.toBeNull();
    });

    it('replaces only what was asked, even if the search changes while it runs', async () => {
      await ask();
      let saved!: () => void;
      m.ms.flush.mockImplementationOnce(() => new Promise<void>((r) => { saved = r; }));
      confirmBtn('Replace').click(); await settle(0);
      findBar.query = 'a'; findBar.replacement = 'zzz'; findBar.wholeWord = true; flushSync();
      saved(); await settle(0);
      expect(m.replaceInBook).toHaveBeenCalledOnce();
      expect(m.replaceInBook).toHaveBeenCalledWith('b1', expect.objectContaining({ total: 2 }), 'cat', 'dog', { caseSensitive: false, wholeWord: false });
    });

    it('a search changed during the pre-replace scan asks nothing', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      let release!: (s: BookScan) => void;
      m.scanBook.mockImplementationOnce(() => new Promise<BookScan>((r) => { release = r; }));
      button('Replace all').click(); await settle(0);
      findBar.query = 'a'; flushSync();
      release(scan([2])); await settle(0);
      expect(document.querySelector('[role="alertdialog"]')).toBeNull();
      expect(editor!.isEditable).toBe(true);
    });

    it('asks with the count a replace will change, scanning with the replacement', async () => {
      const over = (rc: number[]): Partial<BookScan> => ({ replaceTotal: rc.reduce((a, b) => a + b, 0) });
      const withReplace = (counts: number[], rc: number[]) => {
        const s = scan(counts, over(rc));
        s.chapters.forEach((c, i) => (c.replaceCount = rc[i]));
        return s;
      };
      m.scanBook.mockResolvedValue(withReplace([2, 1], [1, 0]));
      render();
      await type(input('Find'), 'cat');
      await type(input('Replace with'), 'Cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      expect(m.scanBook).toHaveBeenLastCalledWith('b1', ['c1', 'c2', 'c3'], 'cat', { caseSensitive: false, wholeWord: false }, 'Cat');
      expect(document.body.textContent).toContain('Replace 1 match in 1 chapter?');
      // the chapter list still counts every match
      expect(document.querySelectorAll('[aria-label="Matches by chapter"] button')).toHaveLength(2);
      confirmBtn('Cancel').click(); flushSync();
      m.scanBook.mockResolvedValue(withReplace([2, 1], [0, 0]));
      button('Replace all').click(); await settle(0);
      expect(document.querySelector('[role="alertdialog"]')).toBeNull();
      expect(findBar.message).toBe('Nothing to replace: every match already reads "Cat".');
      expect(editor!.isEditable).toBe(true);
    });

    it('Escape in the question cancels it (focus back on Replace all); a second Escape closes the bar', async () => {
      await ask();
      key(confirmBtn('Cancel'), 'Escape');
      expect(onclose).not.toHaveBeenCalled();
      expect(document.querySelector('[role="alertdialog"]')).toBeNull();
      expect(editor!.isEditable).toBe(true);
      expect(document.activeElement).toBe(button('Replace all'));
      key(button('Replace all'), 'Escape');
      expect(onclose).toHaveBeenCalledOnce();
    });

    it('shows "Searching…" but does not announce it, only the result', async () => {
      let release!: (s: BookScan) => void;
      m.scanBook.mockImplementation(() => new Promise<BookScan>((r) => { release = r; }));
      render();
      await type(input('Find'), 'zzz');
      await chooseBook();
      expect(document.querySelector('.status')!.textContent).toBe('Searching…');
      expect(status()).toBe('');
      release(scan([1, 1])); await settle(0);
      expect(status()).toBe('2 matches in 2 chapters');
    });

    it('does not replace when the save before it fails', async () => {
      m.scanBook.mockResolvedValue(scan([2]));
      render();
      await type(input('Find'), 'cat');
      await chooseBook();
      button('Replace all').click(); await settle(0);
      m.ms.flush.mockImplementationOnce(async () => { m.ms.saveState = 'error'; m.ms.error = 'disk full'; });
      confirmBtn('Replace').click(); await settle(0);
      expect(m.replaceInBook).not.toHaveBeenCalled();
      expect(document.querySelector('[role="alert"]')!.textContent).toContain('disk full');
      expect(editor!.isEditable).toBe(true);
    });
  });

  describe('editor locks', () => {
    const fresh = () => new Editor({ element: document.createElement('div'), content: doc, extensions: [StarterKit] });

    it('never moves a lock down: replacing and stale refuse scanning, stale refuses replacing', () => {
      const ed = fresh();
      expect(lockEditor(ed, 'replacing')).toBe(true);
      expect(lockEditor(ed, 'scanning')).toBe(false);
      expect(lockOf(ed)).toBe('replacing');
      unlockEditor(ed, 'scanning');
      expect(ed.isEditable).toBe(false);
      expect(lockEditor(ed, 'stale')).toBe(true);
      expect(lockEditor(ed, 'scanning')).toBe(false);
      expect(lockEditor(ed, 'replacing')).toBe(false);
      unlockEditor(ed);
      expect(lockOf(ed)).toBe('stale');
      expect(ed.isEditable).toBe(false);
      ed.destroy();
    });

    it('only the owner releases a lock when an owner is given', () => {
      const ed = fresh();
      const a = {}, b = {};
      lockEditor(ed, 'scanning', a);
      unlockEditor(ed, 'scanning', b);
      expect(ed.isEditable).toBe(false);
      expect(lockEditor(ed, 'replacing', a)).toBe(true);
      unlockEditor(ed, 'replacing', a);
      expect(lockOf(ed)).toBeUndefined();
      expect(ed.isEditable).toBe(true);
      ed.destroy();
    });
  });
});
