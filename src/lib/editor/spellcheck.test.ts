// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { Spellcheck, TYPING_PAUSE_MS, docWords, findWords, spellKey } from './extensions/spellcheck';

describe('findWords', () => {
  it('finds words, keeps inner apostrophes (straight or curly), splits hyphens', () => {
    expect(findWords("Don't stop, Al-Mira's d’Arcy").map((w) => w.word)).toEqual(["Don't", 'stop', 'Al', "Mira's", "d'Arcy"]);
  });
  it('skips single letters and words touching digits', () => {
    expect(findWords('a I 3rd 4x b2 ok').map((w) => w.word)).toEqual(['ok']);
  });
  it('reports offsets into the original string', () => {
    const [w] = findWords('  café ');
    expect([w.start, w.end]).toEqual([2, 6]);
  });
});

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
});
let editor: Editor | undefined;
afterEach(() => { editor?.destroy(); vi.useRealTimers(); });

describe('spell-check plugin', () => {
  const doc = { type: 'doc', content: [
    { type: 'paragraph', content: [{ type: 'text', text: 'The wrold is big.' }] },
    { type: 'paragraph', content: [{ type: 'text', text: 'Zharok said wrold again' }] }
  ] };

  it('docWords positions match the document', () => {
    editor = new Editor({ element: document.createElement('div'), content: doc, extensions: [StarterKit] });
    for (const w of docWords(editor.state.doc)) expect(editor.state.doc.textBetween(w.from, w.to)).toBe(w.word);
  });

  it('underlines misspelled words via decorations, batches unique words, and never edits text', async () => {
    vi.useFakeTimers();
    const check = vi.fn(async (words: string[]) => ({ supported: true, misspelled: words.filter((w) => w === 'wrold' || w === 'Zharok') }));
    editor = new Editor({
      element: document.createElement('div'), content: doc,
      extensions: [StarterKit, Spellcheck.configure({ check, enabled: () => true, onMenu: () => {} })]
    });
    const before = editor.getJSON();
    await vi.advanceTimersByTimeAsync(500);
    expect(check).toHaveBeenCalledTimes(1);
    const sent = check.mock.calls[0][0];
    expect(sent.filter((w) => w === 'wrold')).toHaveLength(1); // distinct words only
    const decos = spellKey.getState(editor.state)!.decos.find();
    expect(decos.map((d) => editor!.state.doc.textBetween(d.from, d.to))).toEqual(['wrold', 'Zharok', 'wrold']);
    expect(editor.getHTML()).not.toContain('spell-error'); // decorations are not document content
    expect(editor.getJSON()).toEqual(before);
    // a later edit only sends the new word
    editor.commands.insertContentAt(editor.state.doc.content.size - 1, ' newwurd');
    await vi.advanceTimersByTimeAsync(500);
    expect(check).toHaveBeenCalledTimes(2);
    expect(check.mock.calls[1][0]).toEqual(['newwurd']);
  });

  it('shows nothing when disabled or when the language has no dictionary', async () => {
    vi.useFakeTimers();
    let on = false;
    const support = vi.fn();
    const check = vi.fn(async () => ({ supported: false, misspelled: [] as string[] }));
    editor = new Editor({
      element: document.createElement('div'), content: doc,
      extensions: [StarterKit, Spellcheck.configure({ check, enabled: () => on, onMenu: () => {}, onSupport: support })]
    });
    await vi.advanceTimersByTimeAsync(500);
    expect(check).not.toHaveBeenCalled();
    on = true;
    editor.storage.spellcheck.api!.reset(editor.view);
    await vi.advanceTimersByTimeAsync(500);
    expect(support).toHaveBeenCalledWith(false);
    expect(spellKey.getState(editor.state)!.decos.find()).toHaveLength(0);
  });

  it('ignore() removes a word for the session', async () => {
    vi.useFakeTimers();
    const check = async (words: string[]) => ({ supported: true, misspelled: words.filter((w) => w === 'wrold') });
    editor = new Editor({
      element: document.createElement('div'), content: doc,
      extensions: [StarterKit, Spellcheck.configure({ check, enabled: () => true, onMenu: () => {} })]
    });
    await vi.advanceTimersByTimeAsync(500);
    expect(spellKey.getState(editor.state)!.decos.find()).toHaveLength(2);
    editor.storage.spellcheck.api!.ignore(editor.view, 'Wrold');
    await vi.advanceTimersByTimeAsync(500);
    expect(spellKey.getState(editor.state)!.decos.find()).toHaveLength(0);
  });

  it('onFirstFlag fires once, the first time a word is underlined, and not when nothing is misspelled', async () => {
    vi.useFakeTimers();
    const onFirstFlag = vi.fn();
    const check = async (words: string[]) => ({ supported: true, misspelled: words.filter((w) => w === 'wrold') });
    editor = new Editor({
      element: document.createElement('div'),
      content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'All fine here' }] }] },
      extensions: [StarterKit, Spellcheck.configure({ check, enabled: () => true, onMenu: () => {}, onFirstFlag })]
    });
    await vi.advanceTimersByTimeAsync(500);
    expect(onFirstFlag).toHaveBeenCalledTimes(0);
    editor.commands.setContent({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'The wrold' }] }] });
    await vi.advanceTimersByTimeAsync(TYPING_PAUSE_MS + 500);
    expect(onFirstFlag).toHaveBeenCalledTimes(1);
    editor.commands.insertContentAt(editor.state.doc.content.size - 1, ' wrold');
    await vi.advanceTimersByTimeAsync(TYPING_PAUSE_MS + 500);
    expect(onFirstFlag).toHaveBeenCalledTimes(1);
  });

  describe('the word being typed', () => {
    const mk = async (onMenu: (i: unknown) => void = () => {}) => {
      vi.useFakeTimers();
      const check = async (words: string[]) => ({ supported: true, misspelled: words.filter((w) => w === 'wrold') });
      editor = new Editor({
        element: document.createElement('div'),
        content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'The wrold' }] }] },
        extensions: [StarterKit, Spellcheck.configure({ check, enabled: () => true, onMenu })]
      });
      await vi.advanceTimersByTimeAsync(500);
      return editor;
    };
    const count = () => spellKey.getState(editor!.state)!.decos.find().length;
    const edit = () => {
      const e = editor!;
      e.commands.setTextSelection(e.state.doc.content.size - 1);
      e.commands.insertContent('x');
      const end = e.state.doc.content.size - 1;
      e.commands.deleteRange({ from: end - 1, to: end });
    };

    it('does not flag the word being typed, then flags it after TYPING_PAUSE_MS', async () => {
      await mk();
      edit();
      await vi.advanceTimersByTimeAsync(500);
      expect(count()).toBe(0);
      await vi.advanceTimersByTimeAsync(TYPING_PAUSE_MS);
      expect(count()).toBe(1);
    });

    it('flags the word under the caret straight away when the caret merely moves into it', async () => {
      await mk();
      editor!.commands.setTextSelection(editor!.state.doc.content.size - 2);
      await vi.advanceTimersByTimeAsync(500);
      expect(count()).toBe(1);
    });

    it('Mod-. finds a misspelled word under the caret even inside the pause', async () => {
      const onMenu = vi.fn();
      await mk(onMenu);
      edit();
      await vi.advanceTimersByTimeAsync(500);
      editor!.view.someProp('handleKeyDown', (f) => f(editor!.view, new KeyboardEvent('keydown', { key: '.', metaKey: true })));
      expect(onMenu).toHaveBeenCalledTimes(1);
      expect(onMenu.mock.calls[0][0]).toMatchObject({ word: 'wrold' });
    });

    const modDot = () => editor!.view.someProp('handleKeyDown', (f) => f(editor!.view, new KeyboardEvent('keydown', { key: '.', metaKey: true })));

    it('Mod-. does nothing once spell-check is turned off', async () => {
      const onMenu = vi.fn();
      let on = true;
      vi.useFakeTimers();
      const check = async (words: string[]) => ({ supported: true, misspelled: words.filter((w) => w === 'wrold') });
      editor = new Editor({
        element: document.createElement('div'),
        content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'The wrold' }] }] },
        extensions: [StarterKit, Spellcheck.configure({ check, enabled: () => on, onMenu })]
      });
      await vi.advanceTimersByTimeAsync(500);
      editor.commands.setTextSelection(editor.state.doc.content.size - 2);
      on = false;
      modDot();
      expect(onMenu).not.toHaveBeenCalled();
    });

    it('Mod-. does nothing on an ignored word', async () => {
      const onMenu = vi.fn();
      await mk(onMenu);
      editor!.storage.spellcheck.api!.ignore(editor!.view, 'wrold');
      editor!.commands.setTextSelection(editor!.state.doc.content.size - 2);
      modDot();
      expect(onMenu).not.toHaveBeenCalled();
    });

    it('Mod-. does nothing on a correctly spelled word', async () => {
      const onMenu = vi.fn();
      await mk(onMenu);
      editor!.commands.setTextSelection(2); // inside "The"
      modDot();
      expect(onMenu).not.toHaveBeenCalled();
    });

    describe('clicking a word', () => {
      const click = (pos: number, init: MouseEventInit = {}) =>
        editor!.view.someProp('handleClick', (f) => f(editor!.view, pos, new MouseEvent('click', { clientX: 10, clientY: 20, ...init })));

      it('a plain click on an underlined word opens the menu, anchored under the word, with source click', async () => {
        const onMenu = vi.fn();
        await mk(onMenu);
        const d = spellKey.getState(editor!.state)!.decos.find()[0];
        expect(click(d.from + 2)).toBeFalsy(); // the click is not swallowed
        expect(onMenu).toHaveBeenCalledTimes(1);
        expect(onMenu).toHaveBeenCalledWith({ word: 'wrold', from: d.from, to: d.to, x: 0, y: 0, source: 'click' });
      });

      it('a click at either edge of the word, or at the end of the line, only places the caret', async () => {
        const onMenu = vi.fn();
        await mk(onMenu);
        const d = spellKey.getState(editor!.state)!.decos.find()[0];
        click(d.from);
        click(d.to); // the word ends the paragraph
        expect(onMenu).not.toHaveBeenCalled();
      });

      it('a click-opened menu is dismissed by a key other than ArrowDown, ArrowDown focuses it, edits and selection moves dismiss it', async () => {
        let open: { from: number; to: number } | null = null;
        const onDismiss = vi.fn(); const onFocusMenu = vi.fn();
        vi.useFakeTimers();
        const check = async (words: string[]) => ({ supported: true, misspelled: words.filter((w) => w === 'wrold') });
        editor = new Editor({
          element: document.createElement('div'),
          content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'The wrold' }] }] },
          extensions: [StarterKit, Spellcheck.configure({ check, enabled: () => true, onMenu: (i) => { open = i; }, clickMenu: () => open, onDismiss, onFocusMenu })]
        });
        await vi.advanceTimersByTimeAsync(500);
        const key = (k: string) => editor!.view.someProp('handleKeyDown', (f) => f(editor!.view, new KeyboardEvent('keydown', { key: k })));
        const d = spellKey.getState(editor!.state)!.decos.find()[0];
        const reopen = () => { editor!.commands.setTextSelection(d.from + 2); open = { from: d.from, to: d.to }; onDismiss.mockClear(); };
        reopen();
        expect(key('Shift')).toBeFalsy();
        expect(onDismiss).not.toHaveBeenCalled();
        expect(key('ArrowDown')).toBe(true);
        expect(onFocusMenu).toHaveBeenCalledTimes(1);
        expect(onDismiss).not.toHaveBeenCalled();
        expect(key(' ')).toBeFalsy(); // the keystroke still reaches the editor
        expect(onDismiss).toHaveBeenCalledTimes(1);
        reopen();
        editor!.commands.insertContent('x');
        expect(onDismiss).toHaveBeenCalled();
        reopen();
        editor!.commands.setTextSelection(1);
        expect(onDismiss).toHaveBeenCalled();
        open = null; onDismiss.mockClear();
        expect(key('ArrowDown')).toBeFalsy();
        expect(onDismiss).not.toHaveBeenCalled();
      });

      it('a click on a correct word, an ignored word, or outside any word does nothing', async () => {
        const onMenu = vi.fn();
        await mk(onMenu);
        const d = spellKey.getState(editor!.state)!.decos.find()[0];
        click(2); // inside "The"
        click(4); // the space between words
        expect(onMenu).not.toHaveBeenCalled();
        click(d.from + 2); // positive control: the flagged word does open it
        expect(onMenu).toHaveBeenCalledTimes(1);
        editor!.storage.spellcheck.api!.ignore(editor!.view, 'wrold');
        await vi.advanceTimersByTimeAsync(500);
        click(d.from + 2);
        expect(onMenu).toHaveBeenCalledTimes(1);
      });

      it('a click on an underlined word opens the menu in the same editor (positive control)', async () => {
        const onMenu = vi.fn();
        await mk(onMenu);
        click(2);
        expect(onMenu).not.toHaveBeenCalled();
        click(spellKey.getState(editor!.state)!.decos.find()[0].from + 2);
        expect(onMenu).toHaveBeenCalledTimes(1);
      });

      it('clicks with Shift, Ctrl, Alt or Meta held do not open the menu', async () => {
        const onMenu = vi.fn();
        await mk(onMenu);
        const pos = spellKey.getState(editor!.state)!.decos.find()[0].from + 2;
        for (const m of [{ shiftKey: true }, { ctrlKey: true }, { altKey: true }, { metaKey: true }]) click(pos, m);
        expect(onMenu).not.toHaveBeenCalled();
        click(pos);
        expect(onMenu).toHaveBeenCalledTimes(1);
      });

      it('a non-empty selection does not open the menu', async () => {
        const onMenu = vi.fn();
        await mk(onMenu);
        const d = spellKey.getState(editor!.state)!.decos.find()[0];
        editor!.commands.setTextSelection({ from: d.from, to: d.to });
        click(d.from + 2);
        expect(onMenu).not.toHaveBeenCalled();
        editor!.commands.setTextSelection(d.from + 1);
        click(d.from + 2);
        expect(onMenu).toHaveBeenCalledTimes(1);
      });
    });
  });
});
