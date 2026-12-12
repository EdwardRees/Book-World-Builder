// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { ParagraphFormat as Ext } from '$lib/editor/extensions/paragraphFormat';
import type { ParaFormat } from '$lib/types';
import ParagraphFormat from './ParagraphFormat.svelte';

let app: ReturnType<typeof mount> | undefined;
let editor: Editor | undefined;
afterEach(() => { if (app) unmount(app); editor?.destroy(); app = undefined; editor = undefined; document.body.innerHTML = ''; });

function show(attrs: Record<string, unknown> = {}, defaults: ParaFormat | null = null) {
  showMany([attrs], defaults);
}
/** One paragraph per attrs object; the whole document is selected when there is more than one. */
function showMany(list: Record<string, unknown>[], defaults: ParaFormat | null = null) {
  showDoc(list.map((attrs) => ({ type: 'paragraph', attrs, content: [{ type: 'text', text: 'Hello' }] })), defaults);
}
/** Any top-level blocks; the whole document is selected when there is more than one, else the cursor goes in at `at`. */
function showDoc(content: Record<string, unknown>[], defaults: ParaFormat | null = null, at = 2) {
  const host = document.createElement('div'); // attached, so editor.focus() really moves focus
  document.body.appendChild(host);
  editor = new Editor({ element: host, extensions: [StarterKit, Ext], content: { type: 'doc', content } });
  if (content.length > 1) editor.commands.setTextSelection({ from: 2, to: editor.state.doc.content.size - 2 });
  else editor.commands.setTextSelection(at);
  app = mount(ParagraphFormat, { target: document.body, props: { editor, tick: 0, defaults } });
  flushSync();
}
const text = (t: string) => [{ type: 'text', text: t }];
const toggle = () => document.querySelector<HTMLButtonElement>('button[aria-expanded]')!;
const openIt = () => { toggle().click(); flushSync(); };
const field = (label: string) => [...document.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(label))!.querySelector('input,select') as HTMLInputElement;
const attrs = () => editor!.state.doc.firstChild!.attrs;
const attrsAt = (i: number) => editor!.state.doc.child(i).attrs;
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); };

describe('ParagraphFormat control', () => {
  it('shows the paragraph attrs, else the book default, else the app look', () => {
    show({ indentFirst: 18 }, { indentFirst: 36, indentLeft: 12, align: 'justify' });
    openIt();
    expect(field('First-line indent').value).toBe('18');
    expect(field('Left indent').value).toBe('12');
    expect(field('Right indent').value).toBe('0');
    expect(field('Line height').value).toBe('');
    expect(field('Alignment').value).toBe('justify');
  });
  it('a heading shows the app look, not the book default, where it sets nothing', () => {
    showDoc([{ type: 'heading', attrs: { level: 2, spaceBefore: 6 }, content: text('Title') }], { indentFirst: 36, spaceBefore: 12, align: 'justify' });
    openIt();
    expect(field('First-line indent').value).toBe('0');
    expect(field('Space before').value).toBe('6');
    expect(field('Alignment').value).toBe('left');
  });
  it('a paragraph inside a list shows the app look, not the book default', () => {
    const list = { type: 'bulletList', content: [{ type: 'listItem', content: [{ type: 'paragraph', content: text('Item') }] }] };
    showDoc([list], { indentFirst: 36, align: 'justify' }, 3);
    openIt();
    expect(field('First-line indent').value).toBe('0');
    expect(field('Alignment').value).toBe('left');
  });
  it('a top-level paragraph and a heading with no attrs disagree under a book default', () => {
    showDoc([{ type: 'paragraph', content: text('Body') }, { type: 'heading', attrs: { level: 2 }, content: text('Title') }], { indentFirst: 36 });
    openIt();
    expect(field('First-line indent').value).toBe('');
    expect(field('First-line indent').placeholder).toBe('mixed');
  });
  it('treats null attrs as absent', () => {
    show({ indentFirst: null }, { indentFirst: 24 });
    openIt();
    expect(field('First-line indent').value).toBe('24');
  });
  it('changing First-line indent sets only that field, merged onto existing attrs', () => {
    show({ spaceAfter: 6 }, { indentLeft: 12 });
    openIt();
    type(field('First-line indent'), '24');
    expect(attrs()).toMatchObject({ indentFirst: 24, spaceAfter: 6, indentLeft: null });
  });
  it('clamps out-of-range numbers and ignores junk', () => {
    show();
    openIt();
    type(field('Line height'), '99');
    expect(attrs().lineHeight).toBe(10);
    expect(field('Line height').value).toBe('10');
    type(field('First-line indent'), '-9999');
    expect(attrs().indentFirst).toBe(-360);
  });
  it('keeps the popover open and focus in the field after an edit', async () => {
    show();
    openIt();
    const f = field('First-line indent');
    f.focus();
    type(f, '12');
    expect(attrs().indentFirst).toBe(12);
    await new Promise((r) => requestAnimationFrame(() => r(null))); // tiptap's focus() runs in a frame
    expect(document.querySelector('.panel')).not.toBeNull();
    expect(document.activeElement).toBe(f);
  });
  it('junk the browser reports as empty clears the field and never sends a non-finite number', () => {
    show({ indentFirst: 18, spaceAfter: 6 });
    openIt();
    const f = field('First-line indent');
    expect(f.type).toBe('number');
    type(f, '1e999'); // jsdom's number sanitising turns this into ''
    expect(attrs().indentFirst).toBeNull();
    expect(attrs().spaceAfter).toBe(6);
  });
  it('editing one field on several paragraphs leaves their other attrs alone', () => {
    showMany([{ spaceAfter: 0 }, { spaceAfter: 12, indentFirst: 9 }, { spaceAfter: 24 }]);
    openIt();
    const sel = field('Alignment') as unknown as HTMLSelectElement;
    sel.value = 'center';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    expect([0, 1, 2].map((i) => attrsAt(i).spaceAfter)).toEqual([0, 12, 24]);
    expect([0, 1, 2].map((i) => attrsAt(i).align)).toEqual(['center', 'center', 'center']);
    expect(attrsAt(1).indentFirst).toBe(9);
    type(field('Space after'), '');
    expect([0, 1, 2].map((i) => attrsAt(i).spaceAfter)).toEqual([null, null, null]);
    expect(attrsAt(1).indentFirst).toBe(9);
  });
  it('shows blank with a "mixed" placeholder where the selected blocks disagree', () => {
    showMany([{ spaceAfter: 6, indentFirst: 18 }, { spaceAfter: 12, indentFirst: 18 }]);
    openIt();
    expect(field('Space after').value).toBe('');
    expect(field('Space after').placeholder).toBe('mixed');
    expect(field('First-line indent').value).toBe('18');
  });
  it('Reset clears every selected block', () => {
    showMany([{ spaceAfter: 6 }, { align: 'right' }]);
    openIt();
    [...document.querySelectorAll('button')].find((b) => b.textContent === 'Reset to book default')!.click();
    flushSync();
    expect(attrsAt(0).spaceAfter).toBeNull();
    expect(attrsAt(1).align).toBeNull();
  });
  it('aria-controls only points at the panel while it exists', () => {
    show();
    expect(toggle().hasAttribute('aria-controls')).toBe(false);
    openIt();
    expect(document.getElementById(toggle().getAttribute('aria-controls')!)).not.toBeNull();
  });
  it('an emptied field goes back to the default', () => {
    show({ indentFirst: 18, spaceAfter: 6 });
    openIt();
    type(field('First-line indent'), '');
    expect(attrs()).toMatchObject({ indentFirst: null, spaceAfter: 6 });
  });
  it('sets alignment', () => {
    show();
    openIt();
    const sel = field('Alignment') as unknown as HTMLSelectElement;
    sel.value = 'center';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    expect(attrs().align).toBe('center');
  });
  it('Reset to book default clears all format attrs', () => {
    show({ indentFirst: 18, align: 'right', lineHeight: 2 });
    openIt();
    [...document.querySelectorAll('button')].find((b) => b.textContent === 'Reset to book default')!.click();
    flushSync();
    expect(attrs()).toMatchObject({ indentFirst: null, align: null, lineHeight: null });
  });
  it('labels every input and the panel', () => {
    show();
    openIt();
    const inputs = document.querySelectorAll('.panel input, .panel select');
    expect(inputs.length).toBe(7);
    for (const i of inputs) expect(i.closest('label')?.textContent?.trim().length).toBeGreaterThan(3);
    expect(document.querySelector('[role="group"]')!.getAttribute('aria-label')).toBe('Paragraph format');
  });
  it('opens from the button, exposes state, and Escape closes and refocuses it', () => {
    show();
    expect(toggle().getAttribute('aria-expanded')).toBe('false');
    expect(document.querySelector('.panel')).toBeNull();
    openIt(); // a native button turns Enter/Space into click
    expect(toggle().getAttribute('aria-expanded')).toBe('true');
    const f = field('Left indent');
    f.focus();
    f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();
    expect(document.querySelector('.panel')).toBeNull();
    expect(document.activeElement).toBe(toggle());
  });
});
