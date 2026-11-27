// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { BUILTIN_THEMES, VARIABLE_NAMES } from '$lib/themes';
import type { UserTheme } from '$lib/types';

const api = vi.hoisted(() => {
  const state = { users: [] as { id: string; name: string; variables: Record<string, string> }[] };
  const builtin = ['light', 'dark', 'high-contrast'];
  const slug = (n: string) => n.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'theme';
  const uniq = (want: string) => { let id = slug(want), n = 1; while (builtin.includes(id) || state.users.some((u) => u.id === id)) id = `${slug(want)}-${++n}`; return id; };
  return {
    state,
    listThemes: vi.fn(async () => ({ themes: state.users, warnings: [], dir: '/tmp/themes' })),
    getSetting: vi.fn(async () => null),
    setSetting: vi.fn(async () => {}),
    openThemesFolder: vi.fn(async () => {}),
    saveTheme: vi.fn(async (id: string | null, name: string, variables: Record<string, string>) => {
      if (id && builtin.includes(id)) throw 'built-in';
      const t = { id: id ?? uniq(name), name, variables };
      state.users = [...state.users.filter((u) => u.id !== t.id), t];
      return t;
    }),
    deleteTheme: vi.fn(async (id: string) => { state.users = state.users.filter((u) => u.id !== id); }),
    importThemeJson: vi.fn(async (text: string) => {
      const o = JSON.parse(text);
      if (Object.values(o.variables).some((v) => String(v).includes(';'))) throw 'Imported theme: "--bg" contains the character ";"';
      const t = { id: uniq(o.id), name: o.name, variables: o.variables };
      state.users = [...state.users, t];
      return t;
    }),
    importThemeFile: vi.fn(async (_p: string) => { const t = { id: uniq('filed'), name: 'Filed', variables: { '--bg': '#101010' } }; state.users = [...state.users, t]; return t; }),
    getThemeJson: vi.fn(async (id: string) => JSON.stringify({ id }, null, 2)),
    exportThemeFile: vi.fn(async () => {})
  };
});
const nav = vi.hoisted(() => ({ before: null as null | ((e: { cancel: () => void; to: { url: URL } | null; willUnload: boolean }) => void), goto: vi.fn(async (_to: unknown) => {}) }));
const dialog = vi.hoisted(() => ({ open: vi.fn(async () => '/tmp/in.json' as string | null), save: vi.fn(async () => '/tmp/out.json' as string | null) }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/navigation', () => ({ beforeNavigate: (fn: typeof nav.before) => { nav.before = fn; }, goto: nav.goto }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);
import Page from './+page.svelte';
import { themeStore } from '$lib/stores/theme.svelte';

const light = BUILTIN_THEMES[0];
const sepiaVars = { ...light.variables, '--bg': '#f4ecd8', '--fg': '#2b2118' };
let app: ReturnType<typeof mount> | undefined;

async function settle() { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); }
async function mountPage(users: UserTheme[] = []) {
  api.state.users = users;
  await themeStore.load();
  app = mount(Page, { target: document.body });
  await settle();
}
beforeEach(() => {
  for (const f of [api.listThemes, api.saveTheme, api.deleteTheme, api.importThemeJson, api.importThemeFile, api.getThemeJson, api.exportThemeFile, api.setSetting, nav.goto, dialog.open, dialog.save]) f.mockClear();
  themeStore.all = BUILTIN_THEMES;
  themeStore.activeId = 'light';
  nav.before = null;
  dialog.open.mockResolvedValue('/tmp/in.json');
  dialog.save.mockResolvedValue('/tmp/out.json');
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; document.documentElement.removeAttribute('style'); });

const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(t)) as HTMLButtonElement;
const field = (v: string) => document.querySelector<HTMLInputElement>(`#${CSS.escape(v)}-hex`)!;
const type = (el: HTMLInputElement | HTMLTextAreaElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
const radio = (name: string) => [...document.querySelectorAll<HTMLInputElement>('input[name=theme-list]')].find((r) => r.closest('label')!.textContent!.includes(name))!;
const pick = async (name: string) => { const r = radio(name); r.checked = true; r.dispatchEvent(new Event('change', { bubbles: true })); await settle(); };
const preview = () => document.querySelector<HTMLElement>('[data-testid=theme-preview]')!;
const listText = () => document.querySelector('[role=radiogroup]')!.textContent!;
const status = () => [...document.querySelectorAll('[role=status]')].map((e) => e.textContent).join(' | ');
const click = async (t: string) => { btn(t).click(); await settle(); };
/** A button inside the open dialog (the toolbar behind it may have one with the same label). */
const dlgBtn = (t: string) => [...document.querySelectorAll('[role=dialog] button, [role=alertdialog] button')].find((b) => b.textContent!.trim().startsWith(t)) as HTMLButtonElement;
const clickIn = async (t: string) => { dlgBtn(t).click(); await settle(); };

describe('themes page: layout and preview', () => {
  it('lists the themes as a radio group with Light selected, built-in tags and the in-use marker', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    const names = [...document.querySelectorAll('[role=radiogroup] label')].map((l) => l.textContent!.replace(/\s+/g, ' ').trim());
    expect(names).toHaveLength(4);
    expect(radio('Light').checked).toBe(true);
    expect(listText()).toContain('built-in');
    expect(listText()).toContain('in use');
    expect(document.querySelectorAll('[data-var]')).toHaveLength(VARIABLE_NAMES.length);
  });
  it('shows Light border passing 3:1, and flags a pale border as failing (1.36:1)', async () => {
    await mountPage();
    expect(document.querySelector('.badge[data-pair="--border|--bg"]')!.textContent).not.toContain('fail');
    type(field('--border'), '#ddd8cf');
    const b = document.querySelector('.badge[data-pair="--border|--bg"]')!;
    expect(b.textContent).toContain('1.36:1');
    expect(b.textContent).toContain('fail');
    expect(document.querySelector('section[aria-label="Contrast checks"] h3')!.textContent).toMatch(/below target/);
  });
  it('editing updates the scoped preview only, and marks the theme unsaved', async () => {
    await mountPage();
    type(field('--bg'), '#102030');
    expect(preview().style.getPropertyValue('--bg')).toBe('#102030');
    expect(document.documentElement.style.getPropertyValue('--bg')).toBe(light.variables['--bg']); // app theme untouched
    expect(listText()).toContain('unsaved');
    expect(status()).toContain('Unsaved changes');
    expect(btn('Revert').disabled).toBe(false);
  });
  it('radius, density and size controls update the preview live and are not contrast-checked', async () => {
    await mountPage();
    const num = (v: string) => document.querySelector<HTMLInputElement>(`#${CSS.escape(v)}-num`)!;
    type(num('--radius'), '12');
    expect(preview().style.getPropertyValue('--radius')).toBe('12px');
    type(num('--density'), '1.3');
    expect(preview().style.getPropertyValue('--density')).toBe('1.3');
    type(num('--font-size-base'), '20');
    type(num('--line-height'), '2');
    expect(preview().style.getPropertyValue('--font-size-base')).toBe('20px');
    expect(preview().style.getPropertyValue('--line-height')).toBe('2');
    expect(document.documentElement.style.getPropertyValue('--radius')).toBe('4px'); // app untouched
    expect(listText()).toContain('unsaved');
    expect(document.querySelectorAll('.badge[data-pair*="--radius"], .badge[data-pair*="--divider"]')).toHaveLength(0);
  });
  it('an out-of-range size blocks Save with a message and leaves the preview on the default', async () => {
    await mountPage();
    const radius = document.querySelector<HTMLInputElement>('#--radius-num')!;
    type(radius, '40');
    expect(document.getElementById('--radius-err')!.textContent).toContain('0 to 24');
    expect(btn('Save').disabled).toBe(true);
    expect(preview().style.getPropertyValue('--radius')).toBe('4px');
    type(radius, '24');
    expect(document.getElementById('--radius-err')).toBeNull();
    expect(btn('Save').disabled).toBe(false);
  });
  it('saving sends every variable including the new ones, and an older theme is completed with defaults', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: { '--bg': '#f4ecd8', '--border': '#445566' } }]);
    await pick('Sepia');
    expect(document.querySelector<HTMLInputElement>('#--density-num')!.value).toBe('1');
    expect(field('--divider').value).toBe('#445566'); // its old look is kept
    type(document.querySelector<HTMLInputElement>('#--density-num')!, '1.2');
    await click('Save');
    const sent = api.saveTheme.mock.calls.at(-1)![2] as Record<string, string>;
    expect(sent['--density']).toBe('1.2');
    expect(sent['--radius']).toBe('4px');
    expect(sent['--divider']).toBe('#445566');
    expect(Object.keys(sent).sort()).toEqual([...VARIABLE_NAMES].sort());
  });
  it('"Suggest from accent" only fills the draft after Apply, and Revert undoes it', async () => {
    await mountPage();
    const hex = document.querySelector<HTMLInputElement>('input[aria-label="Accent colour"]')!;
    type(hex, '#ffea00');
    expect(field('--accent').value).toBe(light.variables['--accent']); // review only
    expect(listText()).not.toContain('unsaved');
    await click('Apply to draft');
    expect(field('--accent').value).not.toBe(light.variables['--accent']);
    expect(field('--accent').value).toMatch(/^#[0-9a-f]{6}$/);
    expect(field('--m-character').value).toBe(field('--accent').value);
    expect(listText()).toContain('unsaved');
    expect(document.querySelector('section[aria-label="Contrast checks"] h3')!.textContent).toMatch(/all \d+ meet/);
    expect(preview().style.getPropertyValue('--accent')).toBe(field('--accent').value);
    await click('Revert');
    expect(field('--accent').value).toBe(light.variables['--accent']);
  });
  it('drafts are kept per theme when switching', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    type(field('--bg'), '#102030');
    await pick('Sepia');
    expect(field('--bg').value).toBe('#f4ecd8');
    await pick('Light');
    expect(field('--bg').value).toBe('#102030');
  });
});

describe('themes page: validation', () => {
  it('shows inline messages, blocks Save, and keeps the preview safe', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    type(field('--fg'), '#12');
    const err = document.getElementById(field('--fg').getAttribute('aria-describedby')!)!;
    expect(err.textContent).toContain('not a colour');
    expect(btn('Save').disabled).toBe(true);
    expect(document.querySelector('[data-testid=invalid-summary]')!.textContent).toContain('1 value needs fixing');
    expect(preview().style.getPropertyValue('--fg')).toBe(light.variables['--fg']);
    type(field('--fg'), 'red; background: url(x)');
    expect(document.getElementById('--fg-err')!.textContent).toContain('not allowed');
    expect(preview().getAttribute('style')).not.toContain('url(');
    // a bad font stack
    const fontsDetails = [...document.querySelectorAll('details')].find((d) => d.textContent!.includes('Interface font'))!;
    expect(fontsDetails).toBeTruthy();
    const sel = document.querySelector<HTMLSelectElement>('#--font-ui-sel')!;
    sel.value = '__custom';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    type(document.querySelector<HTMLInputElement>('#--font-ui-custom')!, 'Arial; x');
    expect(document.getElementById('--font-ui-err')!.textContent).toContain('not allowed');
    expect(document.querySelector('[data-testid=invalid-summary]')!.textContent).toContain('2 values need fixing');
    type(field('--fg'), '#222222');
    type(document.querySelector<HTMLInputElement>('#--font-ui-custom')!, 'Arial, sans-serif');
    expect(btn('Save').disabled).toBe(false);
    expect(document.querySelector('[data-testid=invalid-summary]')).toBeNull();
  });
});

describe('themes page: font custom mode', () => {
  it('does not carry an open custom-stack field over to another theme', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    const sel = document.querySelector<HTMLSelectElement>('#--font-ui-sel')!;
    sel.value = '__custom';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(document.querySelector('#--font-ui-custom')).not.toBeNull();
    await pick('Sepia');
    expect(document.querySelector('#--font-ui-custom')).toBeNull();
  });
});

describe('themes page: save, revert, reset', () => {
  it('Save on a user theme updates it in place, trimmed, and clears the marker', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    type(field('--bg'), '  #ffeedd ');
    await click('Save');
    expect(api.saveTheme).toHaveBeenCalledTimes(1);
    const [id, name, vars] = api.saveTheme.mock.calls[0];
    expect([id, name, vars['--bg']]).toEqual(['sepia', 'Sepia', '#ffeedd']);
    expect(Object.keys(vars).sort()).toEqual([...VARIABLE_NAMES].sort());
    expect(status()).toContain('Saved “Sepia”');
    expect(listText()).not.toContain('unsaved');
    expect(field('--bg').value).toBe('#ffeedd');
  });
  it('Save on a built-in saves a copy and leaves the built-in alone', async () => {
    await mountPage();
    expect(btn('Save as copy')).toBeTruthy();
    type(field('--accent'), '#ff0066');
    await click('Save as copy');
    expect(api.saveTheme).toHaveBeenCalledWith(null, 'Light copy', expect.objectContaining({ '--accent': '#ff0066' }));
    expect(radio('Light copy').checked).toBe(true);
    expect(radio('Light').closest('label')!.textContent).not.toContain('unsaved');
    await pick('Light');
    expect(field('--accent').value).toBe(light.variables['--accent']);
    expect(status()).not.toContain('Unsaved');
  });
  it('shows a save failure from the backend', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    type(field('--bg'), '#000000');
    api.saveTheme.mockRejectedValueOnce('The themes folder is full');
    await click('Save');
    expect(document.querySelector('[role=alert]')!.textContent).toContain('The themes folder is full');
    expect(listText()).toContain('unsaved'); // edits are kept
  });
  it('Revert discards edits; Reset returns to how the page found the theme', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    type(field('--bg'), '#000001');
    await click('Revert');
    expect(field('--bg').value).toBe('#f4ecd8');
    expect(btn('Reset').disabled).toBe(true);
    type(field('--bg'), '#000002');
    await click('Save');
    expect(field('--bg').value).toBe('#000002');
    expect(btn('Reset').disabled).toBe(false); // differs from how it was on opening
    await click('Reset');
    expect(document.querySelector('[role=alertdialog]')).not.toBeNull();
    await clickIn('Reset');
    expect(document.querySelector('[role=alertdialog]')).toBeNull();
    expect(field('--bg').value).toBe('#f4ecd8');
    expect(listText()).toContain('unsaved'); // a reset is an edit until saved
  });
});

describe('themes page: duplicate, rename, delete, apply', () => {
  it('Duplicate saves a copy with a unique name and selects it', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    await click('Duplicate');
    expect(api.saveTheme).toHaveBeenCalledWith(null, 'Sepia copy', expect.objectContaining({ '--bg': '#f4ecd8' }));
    expect(radio('Sepia copy').checked).toBe(true);
    await click('Duplicate');
    expect(api.saveTheme).toHaveBeenLastCalledWith(null, 'Sepia copy 2', expect.any(Object));
  });
  it('Rename changes the name as an unsaved edit; built-ins cannot be renamed or deleted', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    expect(btn('Rename').disabled).toBe(true);
    expect(btn('Delete').disabled).toBe(true);
    await pick('Sepia');
    await click('Rename');
    const input = document.querySelector<HTMLInputElement>('#theme-name')!;
    expect(input.value).toBe('Sepia');
    type(input, 'Warm Paper');
    document.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(listText()).toContain('Warm Paper');
    expect(listText()).toContain('unsaved');
    await click('Save');
    expect(api.saveTheme).toHaveBeenCalledWith('sepia', 'Warm Paper', expect.any(Object));
  });
  it('Delete asks first (Cancel keeps it), then removes it and selects a neighbour', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    await click('Delete');
    const dlg = document.querySelector('[role=alertdialog]')!;
    expect(dlg.textContent).toContain('cannot be undone');
    ([...dlg.querySelectorAll('button')].find((b) => b.textContent === 'Cancel') as HTMLButtonElement).click();
    await settle();
    expect(api.deleteTheme).not.toHaveBeenCalled();
    expect(document.querySelector('[role=alertdialog]')).toBeNull();
    await click('Delete');
    ([...document.querySelectorAll('[role=alertdialog] button')].find((b) => b.textContent === 'Delete theme') as HTMLButtonElement).click();
    await settle();
    expect(api.deleteTheme).toHaveBeenCalledWith('sepia');
    expect(listText()).not.toContain('Sepia');
    expect(document.querySelector('[role=radiogroup] input:checked')).not.toBeNull();
  });
  it('deleting the theme in use switches the app back to Light', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await themeStore.select('sepia');
    await settle();
    await pick('Sepia');
    await click('Delete');
    ([...document.querySelectorAll('[role=alertdialog] button')].find((b) => b.textContent === 'Delete theme') as HTMLButtonElement).click();
    await settle();
    expect(themeStore.activeId).toBe('light');
    expect(api.setSetting).toHaveBeenLastCalledWith('theme', 'light');
  });
  it('Apply to app uses the existing theme mechanism, only for saved themes', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    type(field('--bg'), '#000009');
    expect(btn('Apply to app').disabled).toBe(true);
    await click('Revert');
    await click('Apply to app');
    expect(api.setSetting).toHaveBeenCalledWith('theme', 'sepia');
    expect(document.documentElement.style.getPropertyValue('--bg')).toBe('#f4ecd8');
    expect(btn('Apply to app').disabled).toBe(true); // now in use
  });
});

describe('themes page: import and export', () => {
  const openImport = async () => { await click('Import…'); return document.querySelector<HTMLTextAreaElement>('[role=dialog] textarea')!; };
  it('pasted JSON imports and selects the new theme', async () => {
    await mountPage();
    const ta = await openImport();
    type(ta, JSON.stringify({ id: 'ocean', name: 'Ocean', variables: { '--bg': '#001f3f' } }));
    await clickIn('Import');
    expect(api.importThemeJson).toHaveBeenCalledTimes(1);
    expect(document.querySelector('[role=dialog]')).toBeNull();
    expect(radio('Ocean').checked).toBe(true);
    expect(status()).toContain('Imported “Ocean”');
  });
  it('shows validation errors in the dialog and keeps it open', async () => {
    await mountPage();
    const ta = await openImport();
    type(ta, JSON.stringify({ id: 'evil', name: 'Evil', variables: { '--bg': 'red;' } }));
    await clickIn('Import');
    expect(document.querySelector('[role=dialog] [role=alert]')!.textContent).toContain('contains the character ";"');
    expect(document.querySelector('[role=dialog]')).not.toBeNull();
    expect(radio('Evil')).toBeUndefined();
  });
  it('reports malformed text (not JSON)', async () => {
    api.importThemeJson.mockRejectedValueOnce('not valid JSON (expected value at line 1 column 1)');
    await mountPage();
    const ta = await openImport();
    type(ta, 'nope');
    await clickIn('Import');
    expect(document.querySelector('[role=dialog] [role=alert]')!.textContent).toContain('not valid JSON');
  });
  it('Esc closes the dialog', async () => {
    await mountPage();
    const ta = await openImport();
    ta.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(document.querySelector('[role=dialog]')).toBeNull();
  });
  it('the file dialog path goes to the backend; non-.json choices never do', async () => {
    await mountPage();
    await openImport();
    await clickIn('Choose a .json file');
    expect(dialog.open).toHaveBeenCalledWith(expect.objectContaining({ multiple: false, filters: [{ name: 'Theme', extensions: ['json'] }] }));
    expect(api.importThemeFile).toHaveBeenCalledWith('/tmp/in.json');
    expect(radio('Filed').checked).toBe(true);
    await openImport();
    dialog.open.mockResolvedValueOnce('/tmp/evil.exe');
    await clickIn('Choose a .json file');
    expect(api.importThemeFile).toHaveBeenCalledTimes(1);
    expect(document.querySelector('[role=dialog] [role=alert]')!.textContent).toContain('.json');
    dialog.open.mockResolvedValueOnce(null); // cancelled
    await clickIn('Choose a .json file');
    expect(api.importThemeFile).toHaveBeenCalledTimes(1);
  });
  it('Export shows the saved JSON, copies it and saves it to a .json path', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    type(field('--bg'), '#000007');
    await click('Export');
    expect(api.getThemeJson).toHaveBeenCalledWith('sepia');
    const ta = document.querySelector<HTMLTextAreaElement>('[role=dialog] textarea')!;
    expect(ta.value).toContain('"id": "sepia"');
    expect(document.body.textContent).toContain('unsaved edits are not included');
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    await clickIn('Copy to clipboard');
    expect(writeText).toHaveBeenCalledWith(ta.value);
    expect(status()).toContain('Copied');
    dialog.save.mockResolvedValueOnce('/tmp/mine');
    await clickIn('Save as');
    expect(api.exportThemeFile).toHaveBeenCalledWith('sepia', '/tmp/mine.json');
    await clickIn('Close');
    expect(document.querySelector('[role=dialog]')).toBeNull();
  });
  it('built-ins export too', async () => {
    await mountPage();
    await click('Export');
    expect(api.getThemeJson).toHaveBeenCalledWith('light');
  });
});

describe('themes page: unsaved guard', () => {
  const nav1 = (willUnload = false) => ({ cancel: vi.fn(), to: { url: new URL('http://localhost/write') }, willUnload });
  it('does nothing when there are no unsaved edits', async () => {
    await mountPage();
    const e = nav1();
    nav.before!(e);
    await settle();
    expect(e.cancel).not.toHaveBeenCalled();
    expect(document.querySelector('[role=alertdialog]')).toBeNull();
  });
  it('cancels and asks in-app; Stay keeps the edits, Discard leaves', async () => {
    await mountPage();
    type(field('--bg'), '#102030');
    const e = nav1();
    nav.before!(e);
    await settle();
    expect(e.cancel).toHaveBeenCalled();
    const dlg = document.querySelector('[role=alertdialog]')!;
    expect(dlg.textContent).toContain('unsaved');
    const stay = [...dlg.querySelectorAll('button')].find((b) => b.textContent!.startsWith('Stay')) as HTMLButtonElement;
    expect(document.activeElement).toBe(stay);
    stay.click();
    await settle();
    expect(nav.goto).not.toHaveBeenCalled();
    expect(field('--bg').value).toBe('#102030');
    nav.before!(nav1());
    await settle();
    ([...document.querySelectorAll('[role=alertdialog] button')].find((b) => b.textContent!.startsWith('Discard')) as HTMLButtonElement).click();
    await settle();
    expect(nav.goto).toHaveBeenCalledTimes(1);
    expect(String(nav.goto.mock.calls[0][0])).toBe('http://localhost/write');
    expect(listText()).not.toContain('unsaved');
  });
  it('a reload still cancels (browser prompt) without an in-app dialog; a saved theme no longer blocks', async () => {
    await mountPage();
    type(field('--bg'), '#102030');
    const e = nav1(true);
    nav.before!(e);
    await settle();
    expect(e.cancel).toHaveBeenCalled();
    expect(document.querySelector('[role=alertdialog]')).toBeNull();
    await click('Revert');
    const e2 = nav1();
    nav.before!(e2);
    expect(e2.cancel).not.toHaveBeenCalled();
  });
});

describe('themes page: keyboard', () => {
  it('Ctrl+S saves a valid edited user theme', async () => {
    await mountPage([{ id: 'sepia', name: 'Sepia', variables: sepiaVars }]);
    await pick('Sepia');
    type(field('--bg'), '#abcdef');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', ctrlKey: true, bubbles: true, cancelable: true }));
    await settle();
    expect(api.saveTheme).toHaveBeenCalledWith('sepia', 'Sepia', expect.objectContaining({ '--bg': '#abcdef' }));
  });
  it('arrow keys on the radio group are native; every action is a real button', async () => {
    await mountPage();
    for (const b of ['Save as copy', 'Revert', 'Reset', 'Duplicate', 'Rename', 'Delete', 'Import', 'Export', 'Apply to app']) expect(btn(b), b).toBeTruthy();
    expect(document.querySelectorAll('input[name=theme-list]')[0].getAttribute('type')).toBe('radio');
  });
});
