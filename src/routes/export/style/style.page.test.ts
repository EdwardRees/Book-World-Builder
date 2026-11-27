// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { defaultLayout } from '$lib/testing/bookLayoutFixture';
import type { BookLayoutSettings } from '$lib/types';

const api = vi.hoisted(() => ({ getBookLayout: vi.fn(), updateBookLayout: vi.fn(), resetBookLayout: vi.fn() }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { book_id: 'b1', title: 'The Tide' }, flush: async () => {} } }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
let stored: { settings: BookLayoutSettings; saved: boolean };
beforeEach(async () => {
  stored = { settings: defaultLayout(), saved: false };
  api.getBookLayout.mockReset().mockImplementation(async () => structuredClone(stored));
  api.updateBookLayout.mockReset().mockImplementation(async (_id: string, patch: BookLayoutSettings) => { stored = { settings: structuredClone(patch), saved: true }; return structuredClone(stored); });
  api.resetBookLayout.mockReset().mockImplementation(async () => { stored = { settings: defaultLayout(), saved: false }; return structuredClone(stored); });
  app = mount(Page, { target: document.body });
  await settle();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const byLabel = <T extends HTMLElement>(text: string) => {
  const l = [...document.querySelectorAll('label')].find((x) => x.textContent!.trim().startsWith(text));
  if (!l) throw new Error(`no label ${text}`);
  return l.querySelector<T>('input, select, textarea')!;
};
const type = (el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement, v: string) => {
  el.value = v;
  el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
  flushSync();
};
const button = (t: string) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent!.trim().startsWith(t))!;
const heading = () => document.querySelector('[data-testid="preview-heading"]')!.textContent;

describe('book style page', () => {
  it('loads the active book and shows the defaults with a preview', () => {
    expect(api.getBookLayout).toHaveBeenCalledWith('b1');
    expect(byLabel<HTMLSelectElement>('Trim size').value).toBe('trade');
    expect(byLabel<HTMLInputElement>('Size (pt)').value).toBe('11');
    expect(document.body.textContent).toContain('built-in defaults apply');
    expect(heading()).toBe('Chapter 5. The Long Table');
    expect(button('Save').disabled).toBe(true);
    expect(button('Reset').disabled).toBe(true);
  });

  it('updates the preview live', () => {
    type(byLabel<HTMLSelectElement>('Number style'), 'roman');
    expect(heading()).toBe('Chapter V. The Long Table');
    type(byLabel<HTMLInputElement>('Scene-break symbol'), '~');
    expect(document.querySelector('[data-testid="preview-break"]')!.textContent).toBe('~');
    expect(button('Save').disabled).toBe(false);
  });

  it('shows custom width and height only for the custom size, and a preset size otherwise', () => {
    expect(document.body.textContent).toContain('152 × 229 mm');
    expect([...document.querySelectorAll('label')].some((l) => l.textContent!.startsWith('Width'))).toBe(false);
    type(byLabel<HTMLSelectElement>('Trim size'), 'custom');
    expect(byLabel<HTMLInputElement>('Width (mm)').value).toBe('152');
    type(byLabel<HTMLInputElement>('Width (mm)'), '120');
    // the preview page is redrawn in the new proportions: 280 px for 120 mm, so 229 mm is about 534 px tall
    expect(document.querySelector<HTMLElement>('[data-testid="preview-page"]')!.style.minHeight).toContain('534.33');
    type(byLabel<HTMLSelectElement>('Trim size'), 'a5');
    expect(document.body.textContent).toContain('148 × 210 mm');
  });

  it('shows per-field messages, blocks saving and keeps the last valid preview', () => {
    type(byLabel<HTMLInputElement>('Size (pt)'), '99');
    const err = document.querySelector('[data-error="body.font_size_pt"]')!;
    expect(err.textContent).toContain('between 8 and 18');
    const input = byLabel<HTMLInputElement>('Size (pt)');
    expect(input.getAttribute('aria-invalid')).toBe('true');
    expect(input.getAttribute('aria-describedby')).toContain(err.id);
    expect(button('Save').disabled).toBe(true);
    expect(document.body.textContent).toContain('last valid settings');
    type(byLabel<HTMLInputElement>('Size (pt)'), '12');
    expect(document.querySelector('[data-error]')).toBeNull();
    expect(button('Save').disabled).toBe(false);
  });

  it('rejects hiding both number and title', () => {
    type(byLabel<HTMLSelectElement>('Number style'), 'none');
    byLabel<HTMLInputElement>('Show the chapter title').click();
    flushSync();
    expect(document.querySelector('[data-error="chapter.show_title"]')!.textContent).toContain('number or a title');
  });

  it('flags margins that leave no room, with an error on the margins group', () => {
    type(byLabel<HTMLSelectElement>('Trim size'), 'pocket');
    type(byLabel<HTMLInputElement>('Inner'), '40');
    type(byLabel<HTMLInputElement>('Outer'), '40');
    expect(document.querySelector('[data-error="margins"]')!.textContent).toContain('text width');
  });

  it('counts matter characters, shows the text box only when included, and flags overlong text', () => {
    expect(document.querySelector('textarea')).toBeNull();
    byLabel<HTMLInputElement>('Dedication').click();
    flushSync();
    const ta = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Dedication text"]')!;
    type(ta, 'For Mira');
    expect(document.body.textContent).toContain('8 / 1,000 characters');
    type(ta, 'x'.repeat(1001));
    expect(document.querySelector('[data-error="matter.dedication"]')!.textContent).toContain('too long');
  });

  it('saves the whole form through the adapter and shows it as saved', async () => {
    type(byLabel<HTMLInputElement>('Scene-break symbol'), '~');
    button('Save').click();
    await settle();
    expect(api.updateBookLayout).toHaveBeenCalledTimes(1);
    const [id, sent] = api.updateBookLayout.mock.calls[0];
    expect(id).toBe('b1');
    expect(sent.scene_break_glyph).toBe('~');
    expect(sent.trim.preset).toBe('trade');
    expect(document.querySelector('[role="status"]')!.textContent).toContain('saved');
    expect(document.body.textContent).not.toContain('built-in defaults apply');
    expect(button('Save').disabled).toBe(true);
    expect(button('Reset').disabled).toBe(false);
  });

  it('shows a rejection from the backend and keeps the edits', async () => {
    api.updateBookLayout.mockRejectedValueOnce('Unknown font \'x\'.');
    type(byLabel<HTMLInputElement>('Scene-break symbol'), '~');
    button('Save').click();
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('Unknown font');
    expect(byLabel<HTMLInputElement>('Scene-break symbol').value).toBe('~');
  });

  it('resets to the defaults after a confirmation that can be cancelled', async () => {
    stored = { settings: { ...defaultLayout(), scene_break_glyph: '~' }, saved: true };
    unmount(app!);
    document.body.innerHTML = '';
    app = mount(Page, { target: document.body });
    await settle();
    expect(byLabel<HTMLInputElement>('Scene-break symbol').value).toBe('~');
    button('Reset').click();
    flushSync();
    button('Cancel').click();
    flushSync();
    expect(api.resetBookLayout).not.toHaveBeenCalled();
    button('Reset').click();
    flushSync();
    button('Yes, reset').click();
    await settle();
    expect(api.resetBookLayout).toHaveBeenCalledWith('b1');
    expect(byLabel<HTMLInputElement>('Scene-break symbol').value).toBe('* * *');
    expect(document.body.textContent).toContain('Reset to the built-in defaults');
  });

  it('shows load errors', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    api.getBookLayout.mockRejectedValueOnce('database error');
    app = mount(Page, { target: document.body });
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('database error');
  });
});
