// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const webState = vi.hoisted(() => ({ active: false }));
const api = vi.hoisted(() => ({
  listShelf: vi.fn(),
  exportTransfer: vi.fn(),
  inspectTransfer: vi.fn(),
  importTransfer: vi.fn()
}));
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/web.svelte', () => ({ web: webState }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { flush: vi.fn(async () => {}) } }));
vi.mock('$app/navigation', () => ({ beforeNavigate: vi.fn() }));
vi.mock('$lib/dialogs', () => dialog);
import Page from './+page.svelte';

const shelf = [
  { world_id: 'w1', name: 'Aldermoor', is_series: false, books: [{ book_id: 'b1', world_id: 'w1', title: 'First Light' }] },
  { world_id: 'w2', name: 'The Saga', is_series: true, books: [] }
];
const manifest = {
  format: 1, app: 'inkally', schema_version: 19, scope_kind: 'world', world_id: 'w1', world_name: 'Aldermoor', is_series: false,
  book_id: null, book_title: null, exported_at: '2026-03-01T10:00:00Z', fingerprint: 'f',
  counts: { books: 2, chapters: 9, entries: 31, images: 4, boards: 1 }
};
const preview = (over: Record<string, unknown> = {}) => ({
  manifest, local: { exists: true, books: 2, chapters: 8, entries: 30, images: 4, last_change: '2026-03-05T08:00:00Z' },
  state: 'in_sync', last_synced_at: '2026-03-01T10:00:00Z', file_older: false, id_conflict: false, can_replace: true, ...over
});
const report = { world_id: 'w1', book_id: null, mode: 'replace', replaced: true, counts: manifest.counts };

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const mountPage = async () => { app = mount(Page, { target: document.body }); await settle(); };
const button = (label: RegExp) => [...document.querySelectorAll('button')].find((b) => label.test(b.textContent ?? ''));
const click = async (label: RegExp) => { const b = button(label); if (!b) throw new Error(`no button ${label}`); b.click(); await settle(); };
async function choose(p: unknown) {
  api.inspectTransfer.mockResolvedValueOnce(p);
  dialog.open.mockResolvedValueOnce('/tmp/Aldermoor.inkally-world');
  await mountPage();
  await click(/Choose a file/);
}

beforeEach(() => {
  webState.active = false;
  for (const f of [...Object.values(api), ...Object.values(dialog)]) f.mockReset();
  api.listShelf.mockResolvedValue(shelf);
  api.exportTransfer.mockResolvedValue(manifest);
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('Move between computers: export', () => {
  it('exports a world, a series and a book with the right scope and a .inkally-world name', async () => {
    dialog.save.mockResolvedValue('/tmp/out.inkally-world');
    await mountPage();
    await click(/Export Aldermoor…/);
    expect(dialog.save).toHaveBeenLastCalledWith(expect.objectContaining({ defaultPath: 'Aldermoor.inkally-world' }));
    expect(api.exportTransfer).toHaveBeenLastCalledWith({ kind: 'world', world_id: 'w1' }, '/tmp/out.inkally-world');
    expect(document.body.textContent).toContain('Saved Aldermoor to /tmp/out.inkally-world');
    await click(/Export series The Saga…/);
    expect(api.exportTransfer).toHaveBeenLastCalledWith({ kind: 'world', world_id: 'w2' }, '/tmp/out.inkally-world');
    await click(/Export book First Light…/);
    expect(dialog.save).toHaveBeenLastCalledWith(expect.objectContaining({ defaultPath: 'First Light.inkally-world' }));
    expect(api.exportTransfer).toHaveBeenLastCalledWith({ kind: 'book', world_id: 'w1', book_id: 'b1' }, '/tmp/out.inkally-world');
  });
  it('does nothing when the save dialog is cancelled', async () => {
    dialog.save.mockResolvedValue(null);
    await mountPage();
    await click(/Export Aldermoor…/);
    expect(api.exportTransfer).not.toHaveBeenCalled();
  });
});

describe('Move between computers: import', () => {
  it('new_here offers only Import', async () => {
    await choose(preview({ state: 'new_here', local: { exists: false, books: 0, chapters: 0, entries: 0, images: 0, last_change: null }, can_replace: false }));
    expect(document.body.textContent).toContain('This will add Aldermoor.');
    expect(button(/^Import$/)).toBeTruthy();
    expect(button(/Replace my copy/)).toBeUndefined();
  });
  it('identical has nothing to import', async () => {
    await choose(preview({ state: 'identical' }));
    expect(document.body.textContent).toContain('This file matches your copy. Nothing to import.');
    expect(button(/^Import$/)).toBeUndefined();
    expect(button(/Replace my copy/)).toBeUndefined();
    // A separate copy is still possible (for example to compare two versions side by side).
    expect(button(/Import as a separate copy/)).toBeTruthy();
  });
  it('in_sync offers replace and a separate copy', async () => {
    await choose(preview());
    expect(document.body.textContent).toContain("Your copy hasn't changed since you last moved it. Importing replaces it with this file.");
    expect(button(/^Replace my copy$/)).toBeTruthy();
    expect(button(/Import as a separate copy/)).toBeTruthy();
    expect(document.querySelector('[role="alert"]')).toBeNull();
  });
  for (const [state, text] of [
    ['local_changed', 'You have changed this on this computer since you last moved it'],
    ['never_transferred', 'This computer has its own copy of this world that was never exported or imported here.']
  ] as const) {
    it(`${state} warns, focuses Cancel and names the cost on the replace button`, async () => {
      await choose(preview({ state }));
      expect(document.querySelector('[role="alert"]')?.textContent).toContain(text);
      expect(button(/Replace my copy \(discard my changes\)/)).toBeTruthy();
      expect(button(/Import as a separate copy/)).toBeTruthy();
      expect(document.activeElement).toBe(button(/^Cancel$/));
    });
  }
  it('local_changed shows the date of the latest local change', async () => {
    await choose(preview({ state: 'local_changed' }));
    expect(document.querySelector('[role="alert"]')?.textContent).toContain(new Date('2026-03-05T08:00:00Z').toLocaleString());
  });
  it('diverged warns like a local change, focuses Cancel and explains why', async () => {
    await choose(preview({ state: 'diverged' }));
    expect(document.querySelector('[role="alert"]')?.textContent).toContain('This file was made from a different version than the one on this computer, so it may not include work you have here.');
    expect(button(/Replace my copy \(discard my changes\)/)).toBeTruthy();
    expect(document.activeElement).toBe(button(/^Cancel$/));
  });
  it('a book that is new here but whose ids live in another world can only be added as a separate copy', async () => {
    await choose(preview({ state: 'new_here', id_conflict: true, can_replace: false, local: { exists: false, books: 0, chapters: 0, entries: 0, images: 0, last_change: null } }));
    expect(button(/^Import$/)).toBeUndefined();
    expect(button(/Import as a separate copy/)).toBeTruthy();
  });
  it('says when the file is older than the last transfer', async () => {
    await choose(preview({ file_older: true }));
    expect(document.body.textContent).toContain('This file is older than your last transfer of this world.');
  });
  it('an id conflict allows only a separate copy', async () => {
    await choose(preview({ state: 'local_changed', id_conflict: true, can_replace: false }));
    expect(document.body.textContent).toContain("Some of this file's items already live in a different world here, so it can only be imported as a separate copy.");
    expect(button(/Replace my copy/)).toBeUndefined();
    expect(button(/Import as a separate copy/)).toBeTruthy();
  });
  it('Replace and copy call importTransfer with their mode, then offer Reload', async () => {
    api.importTransfer.mockResolvedValue(report);
    await choose(preview());
    await click(/^Replace my copy$/);
    expect(api.importTransfer).toHaveBeenLastCalledWith('/tmp/Aldermoor.inkally-world', 'replace');
    expect(document.body.textContent).toContain('Imported Aldermoor.');
    expect(button(/Reload/)).toBeTruthy();
    unmount(app!); document.body.innerHTML = '';
    api.inspectTransfer.mockResolvedValueOnce(preview());
    dialog.open.mockResolvedValueOnce('/tmp/Aldermoor.inkally-world');
    await mountPage();
    await click(/Choose a file/);
    await click(/Import as a separate copy/);
    expect(api.importTransfer).toHaveBeenLastCalledWith('/tmp/Aldermoor.inkally-world', 'copy');
  });
  it('a failed import shows the error and no success status', async () => {
    api.importTransfer.mockRejectedValue('This file is damaged. Nothing was changed.');
    await choose(preview());
    await click(/^Replace my copy$/);
    expect(document.querySelector('[role="alert"]')?.textContent).toContain('This file is damaged. Nothing was changed.');
    expect(document.body.textContent).not.toContain('Imported Aldermoor.');
  });
  it('a file that cannot be read shows the error', async () => {
    api.inspectTransfer.mockRejectedValueOnce('This is not a valid Inkally file.');
    dialog.open.mockResolvedValueOnce('/tmp/x.inkally-world');
    await mountPage();
    await click(/Choose a file/);
    expect(document.querySelector('[role="alert"]')?.textContent).toContain('This is not a valid Inkally file.');
  });
  it('Cancel drops the file', async () => {
    await choose(preview({ state: 'local_changed' }));
    await click(/^Cancel$/);
    expect(button(/Replace my copy/)).toBeUndefined();
  });
  it('the browser build offers to save a copy of the current version first, the desktop does not', async () => {
    await choose(preview({ state: 'local_changed' }));
    expect(button(/Save a copy of your current version first/)).toBeUndefined();
    unmount(app!); document.body.innerHTML = '';
    webState.active = true;
    api.inspectTransfer.mockResolvedValueOnce(preview({ state: 'local_changed' }));
    dialog.open.mockResolvedValueOnce({ webFile: true, name: 'a.inkally-world', bytes: new Uint8Array() });
    dialog.save.mockResolvedValue({ webSave: true, name: 'Aldermoor (before import).inkally-world' });
    await mountPage();
    await click(/Choose a file/);
    await click(/Save a copy of your current version first/);
    expect(api.exportTransfer).toHaveBeenLastCalledWith({ kind: 'world', world_id: 'w1' }, { webSave: true, name: 'Aldermoor (before import).inkally-world' });
  });
});
