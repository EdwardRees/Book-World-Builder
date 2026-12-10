// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { Editor, type JSONContent } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { TextSelection } from '@tiptap/pm/state';
import { ParagraphFormat } from '$lib/editor/extensions/paragraphFormat';
import type { BookSummary } from '$lib/types';

const mkBook = (n: number): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: 1, word_count: 0, last_edited: 't', cover_asset_id: null
});
const api = vi.hoisted(() => ({
  previewImport: vi.fn(),
  commitImport: vi.fn(async () => []),
  listChapters: vi.fn(async () => [{ id: 'c1' }])
}));
const store = vi.hoisted(() => ({
  manuscript: {
    book: { book_id: 'b1', title: 'Book 1', world_id: 'w' } as { book_id: string; title: string; world_id: string } | null,
    books: [] as BookSummary[],
    chapters: [] as { id: string }[],
    flush: vi.fn(async () => {}),
    open: vi.fn(async () => {}),
    switchBook: vi.fn(async () => {}),
    refreshBooks: vi.fn(async () => {})
  }
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => store);
vi.mock('$app/navigation', () => ({ goto }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => '/tmp/m.docx') }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
const counts = { tables: 0, notes: 0, images: 0, images_missing_alt: 0, images_skipped: 0, comments: 0, blank_breaks: 0 };
const doc = (...blocks: unknown[]) => ({ type: 'doc', content: blocks });
const para = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const proposed = (over: Record<string, unknown> = {}) => ({
  kind: 'chapter', number_label: '1', title: 'One', confidence: 1, needs_review: false, word_count: 2, content: doc(para('a b')),
  reason: 'Heading 1 + text pattern "Chapter 1. One"', flags: [], suggest_skip: false, counts, notes: null, ...over
});
const previewOf = (chapters: unknown[], over: Record<string, unknown> = {}) => ({
  source_name: 'm.docx', format: 'docx', tracked_changes_found: false, split_note: 'Chapters split at Heading 1 (1 found).', skipped_images: [], para_default: null, chapters, ...over
});

beforeEach(() => {
  api.previewImport.mockResolvedValue(previewOf([proposed()]));
  for (const f of [api.commitImport, api.listChapters, store.manuscript.open, store.manuscript.switchBook, store.manuscript.refreshBooks, goto]) f.mockClear();
  store.manuscript.book = { book_id: 'b1', title: 'Book 1', world_id: 'w' };
  store.manuscript.books = [mkBook(1), mkBook(2), mkBook(3)];
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const button = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(t))!;
async function reviewScreen() {
  app = mount(Page, { target: document.body });
  flushSync();
  button('Choose file').click();
  await settle();
}

describe('import target book', () => {
  it('defaults to the active book and lets you pick another', async () => {
    await reviewScreen();
    const sel = document.querySelector<HTMLSelectElement>('.target select')!;
    expect(sel.labels![0].textContent).toContain('Add to book');
    expect(sel.value).toBe('b1');
    expect(button('Add 1 chapters').textContent).toContain('“Book 1”');
    sel.value = 'b3';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(button('Add 1 chapters').textContent).toContain('“Book 3”');
  });

  it('commits into the chosen book and then switches to it', async () => {
    await reviewScreen();
    const sel = document.querySelector<HTMLSelectElement>('.target select')!;
    sel.value = 'b2';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    button('Add 1 chapters').click();
    await settle();
    expect(api.commitImport).toHaveBeenCalledWith(expect.objectContaining({ bookId: 'b2', sourceName: 'm.docx' }));
    expect(store.manuscript.switchBook).toHaveBeenCalledWith('b2');
    expect(goto).toHaveBeenCalledWith('/write');
  });

  it('passes the preview\'s paragraph default to the commit (or null when there is none)', async () => {
    api.previewImport.mockResolvedValue(previewOf([proposed()], { para_default: { indentFirst: 18, spaceAfter: 0 } }));
    await reviewScreen();
    button('Add 1 chapters').click();
    await settle();
    expect(api.commitImport).toHaveBeenCalledWith(expect.objectContaining({ paraDefault: { indentFirst: 18, spaceAfter: 0 } }));
    unmount(app!);
    app = undefined;
    api.commitImport.mockClear();
    api.previewImport.mockResolvedValue(previewOf([proposed()]));
    await reviewScreen();
    button('Add 1 chapters').click();
    await settle();
    expect(api.commitImport).toHaveBeenCalledWith(expect.objectContaining({ paraDefault: null }));
  });

  it('imports into the active book without switching when that stays selected', async () => {
    await reviewScreen();
    button('Add 1 chapters').click();
    await settle();
    expect(api.commitImport).toHaveBeenCalledWith(expect.objectContaining({ bookId: 'b1' }));
    expect(store.manuscript.switchBook).not.toHaveBeenCalled();
    expect(api.listChapters).toHaveBeenCalledWith('b1');
  });

  it('shows no picker when the world has a single book', async () => {
    store.manuscript.books = [mkBook(1)];
    await reviewScreen();
    expect(document.querySelector('.target')).toBeNull();
    expect(button('Add 1 chapters').textContent).toContain('“Book 1”');
  });
});

const texts = (sel: string) => [...document.querySelectorAll(sel)].map((e) => e.textContent!.replace(/\s+/g, ' ').trim());

describe('detection results on the review screen', () => {
  it('asks for the preview in the world of the target book', async () => {
    await reviewScreen();
    expect(api.previewImport).toHaveBeenCalledWith('/tmp/m.docx', 'w');
  });

  it('shows the split note and, for every item, why it starts there', async () => {
    api.previewImport.mockResolvedValue(previewOf([
      proposed(),
      proposed({ number_label: null, title: 'Interlude', reason: 'Heading 1 + text pattern "Interlude"' })
    ]));
    await reviewScreen();
    expect(texts('[data-testid="split-note"]')).toEqual(['Chapters split at Heading 1 (1 found).']);
    expect(texts('[data-testid="reason"]')).toEqual(['Starts here: Heading 1 + text pattern "Chapter 1. One"', 'Starts here: Heading 1 + text pattern "Interlude"']);
  });

  it('shows length findings and counts them as items to check', async () => {
    api.previewImport.mockResolvedValue(previewOf([
      proposed({ flags: [{ code: 'short', message: 'Very short (12 words).' }] }),
      proposed({ title: 'Two' })
    ]));
    await reviewScreen();
    expect(texts('.flagline')).toEqual(['Check: Very short (12 words).']);
    expect(document.querySelector('.warn')!.textContent).toContain('1 to check');
    expect(document.querySelectorAll('li.flag')).toHaveLength(1);
  });

  it('reports tables, notes, comments and images per item and in total', async () => {
    api.previewImport.mockResolvedValue(previewOf([
      proposed({
        counts: { ...counts, tables: 1, notes: 2, comments: 3, images: 2, images_skipped: 1 },
        content: doc(para('a b'), { type: 'image', attrs: { assetId: 'x', alt: 'A map' } }, { type: 'image', attrs: { assetId: 'y', alt: '' } })
      })
    ], { skipped_images: ['b.emf: EMF pictures are not supported (use PNG, JPEG, GIF or WebP)'] }));
    await reviewScreen();
    const item = texts('.counts li');
    expect(item).toContain('2 images, 1 without alt text');
    expect(item).toContain('1 image not imported');
    expect(item.some((t) => t.startsWith('1 table'))).toBe(true);
    expect(item.some((t) => t.startsWith('2 footnotes/endnotes'))).toBe(true);
    expect(item.some((t) => t.startsWith('3 comments'))).toBe(true);
    const found = texts('.found li');
    expect(found).toHaveLength(4);
    expect(found[0]).toContain('2 images imported');
    // the alt-text warning matches the export gate
    expect(document.querySelector('[data-testid="alt-warning"]')!.textContent).toContain('1 image has no alt text');
    expect(document.querySelector('[data-testid="skipped-images"]')!.textContent).toContain('EMF pictures are not supported');
  });

  it('has no alt-text warning when every image has alt text', async () => {
    api.previewImport.mockResolvedValue(previewOf([proposed({ content: doc(para('a'), { type: 'image', attrs: { assetId: 'x', alt: 'ok' } }) })]));
    await reviewScreen();
    expect(document.querySelector('[data-testid="alt-warning"]')).toBeNull();
  });
});

describe('front matter and skipped items', () => {
  const withFront = () => previewOf([
    proposed({ kind: 'front_matter', number_label: null, title: 'Contents', confidence: 0.5, reason: 'Contents list', suggest_skip: true, flags: [{ code: 'skip', message: 'Looks like front matter.' }] }),
    proposed({ kind: 'front_matter', number_label: null, title: 'Dedication', confidence: 0.5, needs_review: true, reason: 'Dedication' }),
    proposed()
  ]);

  it('leaves suggested skips unticked and does not count them as problems', async () => {
    api.previewImport.mockResolvedValue(withFront());
    await reviewScreen();
    const boxes = [...document.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    expect(boxes.map((b) => b.checked)).toEqual([false, true, true]);
    expect(boxes[0].getAttribute('aria-label')).toBe('Import “Contents”');
    expect(texts('.flagline')).toEqual(['Left out by default: Looks like front matter.']);
    expect(button('Add 2 chapters')).toBeTruthy();
    expect(document.querySelector('.commit .hint')!.textContent).toContain('1 item is left out');
    expect(document.querySelector('.warn')!.textContent).toContain('1 to check'); // only the dedication
  });

  it('commits only the ticked items, with their author notes', async () => {
    const notes = doc(para('On “x”: Fix this. (Ed)'));
    api.previewImport.mockResolvedValue(previewOf([
      proposed({ kind: 'front_matter', number_label: null, title: 'Contents', suggest_skip: true, flags: [] }),
      proposed({ notes })
    ]));
    await reviewScreen();
    button('Add 1 chapters').click();
    await settle();
    const call = api.commitImport.mock.calls[0] as unknown as [{ chapters: { title: string; notes: unknown }[] }];
    expect(call[0].chapters.map((c) => c.title)).toEqual(['One']);
    expect(call[0].chapters[0].notes).toEqual(notes);
  });

  it('can bring a skipped item in with the keyboard-operable checkbox, and cannot commit with nothing ticked', async () => {
    api.previewImport.mockResolvedValue(previewOf([proposed({ kind: 'front_matter', number_label: null, title: 'Contents', suggest_skip: true })]));
    await reviewScreen();
    expect((button('Add 0 chapters') as HTMLButtonElement).disabled).toBe(true);
    const box = document.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    box.click();
    await settle();
    expect(box.checked).toBe(true);
    expect((button('Add 1 chapters') as HTMLButtonElement).disabled).toBe(false);
  });

  it('offers part as a kind and every control is a native button, select, input or checkbox', async () => {
    api.previewImport.mockResolvedValue(previewOf([proposed({ kind: 'part', title: 'Part One' })]));
    await reviewScreen();
    const kinds = [...document.querySelectorAll<HTMLOptionElement>('select[aria-label="Kind"] option')].map((o) => o.value);
    expect(kinds).toContain('part');
    const roles = [...document.querySelectorAll('[onclick], [role="button"]')].filter((e) => !['BUTTON', 'A', 'INPUT', 'SELECT', 'SUMMARY'].includes(e.tagName));
    expect(roles).toEqual([]);
  });

  it('shows the pictures in the block list and keeps comment-derived notes out of the text', async () => {
    api.previewImport.mockResolvedValue(previewOf([proposed({
      content: doc(para('first'), { type: 'image', attrs: { assetId: 'x', alt: '' } }, para('last')),
      notes: doc(para('On “first”: Tighten. (Ed)'))
    })]));
    await reviewScreen();
    button('Show text / split').click();
    await settle();
    expect(texts('.blocks .txt')).toEqual(['first', '[Image, no alt text]', 'last']);
    expect(document.querySelector('.blocks')!.textContent).not.toContain('Tighten');
    expect(document.body.textContent).toContain('Author notes that will be created from comments');
  });
});

describe('imported paragraph formatting, end to end', () => {
  const fmt = { indentFirst: 36, spaceAfter: 12 };
  const fpara = (t: string) => ({ type: 'paragraph', attrs: fmt, content: [{ type: 'text', text: t }] });
  let editor: Editor | undefined;
  afterEach(() => { editor?.destroy(); editor = undefined; });

  it('commits the attrs and the book default, and the editor renders them and keeps them on Enter', async () => {
    // jsdom has no layout; ProseMirror needs these when a transaction scrolls.
    const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
    Range.prototype.getBoundingClientRect = () => rect as DOMRect;
    Range.prototype.getClientRects = () => Object.assign([] as unknown[], { item: () => null }) as unknown as DOMRectList;
    Element.prototype.scrollIntoView = () => {};

    api.previewImport.mockResolvedValue(previewOf([proposed({ content: doc(fpara('First line'), fpara('Second line')) })], { para_default: fmt }));
    await reviewScreen();
    button('Add 1 chapters').click();
    await settle();

    // page level: what is committed
    expect(api.commitImport).toHaveBeenCalledWith(expect.objectContaining({ paraDefault: { indentFirst: 36, spaceAfter: 12 } }));
    const call = api.commitImport.mock.calls[0] as unknown as [{ chapters: { content: { content: { attrs: Record<string, unknown> }[] } }[] }];
    const committed = call[0].chapters[0].content;
    expect(committed.content.map((n) => n.attrs)).toEqual([fmt, fmt]);

    // editor level: the committed content, opened in the real editor
    editor = new Editor({
      element: document.createElement('div'),
      content: committed as JSONContent,
      extensions: [StarterKit, ParagraphFormat]
    });
    const ps = () => [...editor!.view.dom.querySelectorAll('p')] as HTMLElement[];
    expect(ps()).toHaveLength(2);
    for (const p of ps()) {
      expect(p.style.textIndent).toBe('36pt');
      expect(p.style.marginBottom).toBe('12pt');
    }

    const end = editor.state.doc.child(0).nodeSize - 1;
    editor.view.dispatch(editor.state.tr.setSelection(TextSelection.create(editor.state.doc, end)));
    const ev = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
    editor.view.someProp('handleKeyDown', (f) => f(editor!.view, ev));
    expect(editor.state.doc.childCount).toBe(3);
    expect(editor.state.doc.child(1).attrs).toMatchObject(fmt);
    expect(ps()[1].style.textIndent).toBe('36pt');
  });
});
