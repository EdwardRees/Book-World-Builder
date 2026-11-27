// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import { tick } from 'svelte';
import { BUILTIN_THEMES } from '$lib/themes';
import { evaluatePairs } from '$lib/themes/contrast';
import ThemeList from './ThemeList.svelte';
import ThemePreview from './ThemePreview.svelte';
import ConfirmDialog from './ConfirmDialog.svelte';
import ThemeToolbar from './ThemeToolbar.svelte';
import NameForm from './NameForm.svelte';
import ThemeImportDialog from './ThemeImportDialog.svelte';
import ThemeExportDialog from './ThemeExportDialog.svelte';
import ContrastSummary from './ContrastSummary.svelte';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; document.documentElement.removeAttribute('style'); });
const light = BUILTIN_THEMES[0];
const dark = BUILTIN_THEMES[1];
const key = (el: Element, k: string, init: KeyboardEventInit = {}) => { el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init })); flushSync(); };
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(t))!;

describe('ThemeList', () => {
  const items = [
    { id: 'light', name: 'Light', builtin: true, dirty: false, active: true, swatches: ['#fff', '#eee', '#70f'] as [string, string, string] },
    { id: 'sepia', name: 'Sepia', builtin: false, dirty: true, active: false, swatches: ['#fa0', '#fb1', '#c30'] as [string, string, string] }
  ];
  it('is a radio group with markers, and selecting reports the id', () => {
    const onselect = vi.fn();
    app = mount(ThemeList, { target: document.body, props: { items, selectedId: 'light', onselect } });
    flushSync();
    expect(document.querySelector('[role=radiogroup]')!.getAttribute('aria-label')).toBe('Themes');
    const radios = document.querySelectorAll<HTMLInputElement>('input[type=radio]');
    expect(radios).toHaveLength(2);
    expect(radios[0].checked).toBe(true);
    const text = document.body.textContent!;
    expect(text).toContain('built-in');
    expect(text).toContain('in use');
    expect(text).toContain('unsaved');
    radios[1].checked = true;
    radios[1].dispatchEvent(new Event('change', { bubbles: true }));
    expect(onselect).toHaveBeenCalledWith('sepia');
  });
});

describe('ThemePreview', () => {
  it('applies the variables to its own container only', () => {
    app = mount(ThemePreview, { target: document.body, props: { variables: dark.variables } });
    flushSync();
    const pv = document.querySelector<HTMLElement>('[data-testid=theme-preview]')!;
    expect(pv.style.getPropertyValue('--bg')).toBe(dark.variables['--bg']);
    expect(pv.style.getPropertyValue('--m-place')).toBe(dark.variables['--m-place']);
    expect(document.documentElement.style.getPropertyValue('--bg')).toBe('');
    expect(document.body.style.getPropertyValue('--bg')).toBe('');
  });
  it('shows shape, density and size variables, and refuses out-of-range ones', () => {
    app = mount(ThemePreview, { target: document.body, props: { variables: { ...light.variables, '--radius': '12px', '--density': '1.3', '--font-size-base': '20px', '--line-height': '9' } } });
    flushSync();
    const pv = document.querySelector<HTMLElement>('[data-testid=theme-preview]')!;
    expect(pv.style.getPropertyValue('--radius')).toBe('12px');
    expect(pv.style.getPropertyValue('--density')).toBe('1.3');
    expect(pv.style.getPropertyValue('--font-size-base')).toBe('20px');
    expect(pv.style.getPropertyValue('--line-height')).toBe(''); // 9 is out of range, so it is dropped
  });
  it('is inert and contains the sections the mockup shows', () => {
    app = mount(ThemePreview, { target: document.body, props: { variables: light.variables } });
    flushSync();
    const pv = document.querySelector<HTMLElement>('[data-testid=theme-preview]')!;
    expect(pv.hasAttribute('inert')).toBe(true);
    for (const t of ['Write', 'Save chapter', 'The Emberglass', 'Corvin', 'recieved']) expect(pv.textContent).toContain(t);
  });
  it('drops unknown names and values the loader would refuse', () => {
    app = mount(ThemePreview, { target: document.body, props: { variables: { ...light.variables, '--bg': 'red; background: url(x)', '--evil': '#000', '--fg': 'url(http://x)' } } });
    flushSync();
    const pv = document.querySelector<HTMLElement>('[data-testid=theme-preview]')!;
    expect(pv.getAttribute('style')).not.toContain('url(');
    expect(pv.getAttribute('style')).not.toContain('--evil');
    expect(pv.style.getPropertyValue('--surface')).toBe(light.variables['--surface']);
  });
});

describe('ConfirmDialog', () => {
  it('focuses Cancel, Esc cancels, Tab stays inside, and the buttons work', async () => {
    const onconfirm = vi.fn(), oncancel = vi.fn();
    const opener = document.createElement('button');
    document.body.append(opener);
    opener.focus();
    app = mount(ConfirmDialog, { target: document.body, props: { title: 'Delete?', message: 'Sure?', confirmLabel: 'Delete it', danger: true, onconfirm, oncancel } });
    flushSync();
    await tick();
    const dlg = document.querySelector('[role=alertdialog]')!;
    expect(dlg.getAttribute('aria-modal')).toBe('true');
    expect(dlg.textContent).toContain('Sure?');
    expect(document.activeElement).toBe(btn('Cancel'));
    key(btn('Cancel'), 'Tab');
    key(btn('Delete it'), 'Tab');
    expect(document.activeElement).toBe(btn('Cancel'));
    key(btn('Cancel'), 'Tab', { shiftKey: true });
    expect(document.activeElement).toBe(btn('Delete it'));
    key(dlg, 'Escape');
    expect(oncancel).toHaveBeenCalledTimes(1);
    btn('Delete it').click();
    expect(onconfirm).toHaveBeenCalledTimes(1);
  });
  it('returns focus to the opener when removed', async () => {
    const opener = document.createElement('button');
    document.body.append(opener);
    opener.focus();
    app = mount(ConfirmDialog, { target: document.body, props: { title: 'T', message: 'M', confirmLabel: 'Go', onconfirm: vi.fn(), oncancel: vi.fn() } });
    flushSync();
    await tick();
    unmount(app);
    app = undefined;
    expect(document.activeElement).toBe(opener);
  });
});

describe('ThemeToolbar', () => {
  const base = { builtin: false, dirty: true, canSave: true, canReset: true, active: false, onsave: vi.fn(), onrevert: vi.fn(), onreset: vi.fn(), onduplicate: vi.fn(), onrename: vi.fn(), ondelete: vi.fn(), onimport: vi.fn(), onexport: vi.fn(), onapply: vi.fn() };
  it('a user theme enables everything it can', () => {
    app = mount(ThemeToolbar, { target: document.body, props: base });
    flushSync();
    expect(btn('Save').disabled).toBe(false);
    expect(btn('Rename').disabled).toBe(false);
    expect(btn('Delete').disabled).toBe(false);
    expect(btn('Apply to app').disabled).toBe(true); // unsaved edits
    btn('Save').click();
    btn('Delete').click();
    btn('Export').click();
    expect(base.onsave).toHaveBeenCalled();
    expect(base.ondelete).toHaveBeenCalled();
    expect(base.onexport).toHaveBeenCalled();
  });
  it('a built-in theme cannot be renamed or deleted and saves a copy', () => {
    app = mount(ThemeToolbar, { target: document.body, props: { ...base, builtin: true, dirty: false } });
    flushSync();
    expect(btn('Rename').disabled).toBe(true);
    expect(btn('Delete').disabled).toBe(true);
    expect(btn('Save as copy').disabled).toBe(false);
    expect(btn('Duplicate').disabled).toBe(false);
    expect(btn('Apply to app').disabled).toBe(false);
  });
  it('Save is disabled when invalid or clean; Revert needs edits; Apply is off for the active theme', () => {
    app = mount(ThemeToolbar, { target: document.body, props: { ...base, canSave: false, dirty: false, canReset: false, active: true } });
    flushSync();
    expect(btn('Save').disabled).toBe(true);
    expect(btn('Revert').disabled).toBe(true);
    expect(btn('Reset').disabled).toBe(true);
    expect(btn('Apply to app').disabled).toBe(true);
  });
});

describe('NameForm', () => {
  it('submits a trimmed name, validates, and cancels with Esc', () => {
    const onsubmit = vi.fn(), oncancel = vi.fn();
    app = mount(NameForm, { target: document.body, props: { name: 'Sepia', onsubmit, oncancel } });
    flushSync();
    const input = document.querySelector<HTMLInputElement>('input')!;
    expect(input.labels![0].textContent).toContain('Theme name');
    expect(input.value).toBe('Sepia');
    input.value = '   ';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    flushSync();
    expect(onsubmit).not.toHaveBeenCalled();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Enter a name');
    expect(input.getAttribute('aria-invalid')).toBe('true');
    input.value = '  Sepia Two ';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    document.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    expect(onsubmit).toHaveBeenCalledWith('Sepia Two');
    key(input, 'Escape');
    expect(oncancel).toHaveBeenCalled();
  });
});

describe('ThemeImportDialog', () => {
  it('imports pasted text, shows the error, offers file choice, Esc cancels', async () => {
    const onimport = vi.fn(), onpickfile = vi.fn(), oncancel = vi.fn();
    app = mount(ThemeImportDialog, { target: document.body, props: { error: '"--bg" contains the character ";"', onimport, onpickfile, oncancel } });
    flushSync();
    await tick();
    const ta = document.querySelector<HTMLTextAreaElement>('textarea')!;
    expect(document.activeElement).toBe(ta);
    expect(btn('Import').disabled).toBe(true);
    expect(ta.getAttribute('aria-invalid')).toBe('true');
    expect(document.querySelector('[role=alert]')!.textContent).toContain('"--bg"');
    ta.value = '{"id":"x"}';
    ta.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    btn('Import').click();
    expect(onimport).toHaveBeenCalledWith('{"id":"x"}');
    btn('Choose a .json file').click();
    expect(onpickfile).toHaveBeenCalled();
    key(ta, 'Escape');
    expect(oncancel).toHaveBeenCalled();
  });
});

describe('ThemeExportDialog', () => {
  it('shows read-only JSON and wires copy, save and close', async () => {
    const onsavefile = vi.fn(), oncopy = vi.fn(), onclose = vi.fn();
    app = mount(ThemeExportDialog, { target: document.body, props: { json: '{"id":"x"}', name: 'X', unsavedNote: true, status: 'Copied', onsavefile, oncopy, onclose } });
    flushSync();
    const ta = document.querySelector<HTMLTextAreaElement>('textarea')!;
    expect(ta.readOnly).toBe(true);
    expect(ta.value).toBe('{"id":"x"}');
    expect(document.body.textContent).toContain('unsaved edits are not included');
    expect(document.querySelector('[role=status]')!.textContent).toBe('Copied');
    btn('Copy').click();
    btn('Save as').click();
    btn('Close').click();
    expect([oncopy, onsavefile, onclose].every((f) => f.mock.calls.length === 1)).toBe(true);
    key(ta, 'Escape');
    expect(onclose).toHaveBeenCalledTimes(2);
  });
});

describe('ContrastSummary', () => {
  it('counts failures against a Dark with a faint border and passes Light', () => {
    app = mount(ContrastSummary, { target: document.body, props: { results: evaluatePairs({ ...BUILTIN_THEMES[1].variables, '--border': '#34323b' }) } });
    flushSync();
    expect(document.querySelector('h3')!.textContent).toMatch(/2 of 17 below target/);
    unmount(app);
    app = mount(ContrastSummary, { target: document.body, props: { results: evaluatePairs(light.variables) } });
    flushSync();
    expect(document.querySelector('h3')!.textContent).toMatch(/all 17 meet/);
    expect(document.querySelectorAll('.badge').length).toBe(evaluatePairs(light.variables).length);
  });
  it('all pass for high contrast', () => {
    app = mount(ContrastSummary, { target: document.body, props: { results: evaluatePairs(BUILTIN_THEMES[2].variables) } });
    flushSync();
    expect(document.querySelector('h3')!.textContent).toMatch(/all \d+ meet/);
  });
});
