// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

import { downloadFile, ensureExt, fileNameOf, isWebFile, isWebSave, mimeFor, pickWebFile, savedWhere } from './files';
import { canPickFolder, open, save, WEB_UNAVAILABLE } from './dialogs';
import { makeAdapter } from './data/make';

afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  dialog.open.mockReset();
  dialog.save.mockReset();
  document.body.innerHTML = '';
});

describe('file names', () => {
  it('takes the last segment and cleans it', () => {
    expect(fileNameOf('/Users/me/The Tide.docx')).toBe('The Tide.docx');
    expect(fileNameOf('C:\\docs\\a:b?.epub')).toBe('a b .epub');
    expect(fileNameOf(undefined)).toBe('download');
    expect(fileNameOf('   ')).toBe('download');
  });
  it('adds an extension to a path or a download name, once', () => {
    expect(ensureExt('/tmp/book', 'docx')).toBe('/tmp/book.docx');
    expect(ensureExt('/tmp/book.DOCX', 'docx')).toBe('/tmp/book.DOCX');
    expect(ensureExt({ webSave: true, name: 'book' }, 'epub')).toEqual({ webSave: true, name: 'book.epub' });
  });
  it('says where a save went', () => {
    expect(savedWhere('/tmp/a.csv')).toBe('to /tmp/a.csv');
    expect(savedWhere({ webSave: true, name: 'a.csv' })).toContain('Downloads folder');
  });
  it('knows the download types', () => {
    expect(mimeFor('x.epub')).toBe('application/epub+zip');
    expect(mimeFor('x.unknown')).toBe('application/octet-stream');
  });
});

describe('the dialogs', () => {
  it('on the desktop answer with paths and let errors through', async () => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    dialog.open.mockResolvedValue('/tmp/a.docx');
    dialog.save.mockResolvedValue('/tmp/b.docx');
    expect(await open({})).toBe('/tmp/a.docx');
    expect(await save({ defaultPath: 'b.docx' })).toBe('/tmp/b.docx');
    expect(canPickFolder()).toBe(true);
    dialog.open.mockRejectedValue('boom');
    await expect(open({})).rejects.toBe('boom');
  });

  it('in a browser, save answers with the download name and folders are refused in plain words', async () => {
    dialog.save.mockRejectedValue(new TypeError('no Tauri'));
    dialog.open.mockRejectedValue(new TypeError('no Tauri'));
    expect(await save({ defaultPath: '/x/The Tide.epub' })).toEqual({ webSave: true, name: 'The Tide.epub' });
    expect(canPickFolder()).toBe(false);
    await expect(open({ directory: true })).rejects.toBe(WEB_UNAVAILABLE);
  });

  it('in a browser, open reads the chosen file (or null when cancelled)', async () => {
    dialog.open.mockRejectedValue(new TypeError('no Tauri'));
    const p = open({ filters: [{ name: 'Manuscript', extensions: ['docx', 'odt'] }] });
    await vi.waitFor(() => expect(document.querySelector('input[type=file]')).not.toBeNull());
    const input = document.querySelector<HTMLInputElement>('input[type=file]')!;
    expect(input.accept).toBe('.docx,.odt');
    const file = new File([new Uint8Array([80, 75, 3, 4])], 'm.docx');
    Object.defineProperty(input, 'files', { value: [file] });
    input.dispatchEvent(new Event('change'));
    const got = await p;
    expect(isWebFile(got)).toBe(true);
    expect(got).toMatchObject({ name: 'm.docx' });
    expect([...(got as { bytes: Uint8Array }).bytes]).toEqual([80, 75, 3, 4]);
    expect(document.querySelector('input[type=file]')).toBeNull();

    const q = pickWebFile(['png']);
    document.querySelector('input[type=file]')!.dispatchEvent(new Event('cancel'));
    expect(await q).toBeNull();
  });
});

describe('downloads', () => {
  it('click a temporary link with the file name and revoke the URL later', () => {
    vi.useFakeTimers();
    const create = vi.fn(() => 'blob:x');
    const revoke = vi.fn();
    Object.assign(URL, { createObjectURL: create, revokeObjectURL: revoke });
    let clicked: HTMLAnchorElement | null = null;
    const spy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) { clicked = this; });
    downloadFile(new Uint8Array([1, 2, 3]), 'a.zip');
    expect(clicked!.download).toBe('a.zip');
    expect(revoke).not.toHaveBeenCalled();
    vi.advanceTimersByTime(31_000);
    expect(revoke).toHaveBeenCalledWith('blob:x');
    spy.mockRestore();
    vi.useRealTimers();
  });
});

describe('the adapter with files', () => {
  const calls: unknown[][] = [];
  const invoke = vi.fn(async () => 'invoked');
  const files = {
    call: vi.fn(async (name: string, args: Record<string, unknown>, input?: Uint8Array) => {
      calls.push([name, args, input]);
      return { value: { saved: true, path: null, bytes: 3 }, bytes: new Uint8Array([9, 9, 9]) };
    }),
    download: vi.fn()
  };
  const data = makeAdapter(invoke, files);

  it('sends paths to invoke and bytes to the bridge', async () => {
    expect(await data.exportDocx('b', '/tmp/x.docx', {} as never)).toBe('invoked');
    expect(invoke).toHaveBeenCalledWith('export_docx_cmd', { bookId: 'b', destPath: '/tmp/x.docx', options: {} });
    const r = await data.exportDocx('b', { webSave: true, name: 'x.docx' }, {} as never);
    expect(r.path).toBe('x.docx');
    expect(files.download).toHaveBeenCalledWith(new Uint8Array([9, 9, 9]), 'x.docx', expect.stringContaining('wordprocessingml'));
    await data.importAsset('w', { webFile: true, name: 'p.png', bytes: new Uint8Array([1]) });
    expect(calls.at(-1)).toEqual(['import_asset_cmd', { worldId: 'w', name: 'p.png' }, new Uint8Array([1])]);
    expect(isWebSave({ webSave: true, name: 'x' })).toBe(true);
  });

  it('sends the import\'s paragraph default with the commit', async () => {
    const args = { bookId: 'b', sourceName: 'm.docx', format: 'docx' as const, trackedChangesFound: false, chapters: [], paraDefault: { indentFirst: 18 } };
    await data.commitImport(args);
    expect(invoke).toHaveBeenCalledWith('commit_import_cmd', args);
  });

  it('does not download when the export was blocked', async () => {
    files.download.mockClear();
    files.call.mockResolvedValueOnce({ value: { saved: false, path: null, bytes: 0 }, bytes: new Uint8Array() });
    const r = await data.exportEpub('b', { webSave: true, name: 'x.epub' }, {} as never);
    expect(r.saved).toBe(false);
    expect(files.download).not.toHaveBeenCalled();
  });

  it('without a bridge, a browser file is answered in plain words', async () => {
    await expect(makeAdapter(invoke).importAsset('w', { webFile: true, name: 'p.png', bytes: new Uint8Array() })).rejects.toBe(WEB_UNAVAILABLE);
  });
});
