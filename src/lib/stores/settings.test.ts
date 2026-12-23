import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({ listSettings: vi.fn(), setSetting: vi.fn(async (_k: string, _v: string) => {}) }));
vi.mock('$lib/data', () => ({ data: api }));
import { settings } from './settings.svelte';

beforeEach(() => {
  api.listSettings.mockReset();
  api.setSetting.mockReset();
  api.setSetting.mockResolvedValue(undefined);
  settings.lastPages = {};
  settings.readMode = 'book';
  settings.chaptersLayout = 'cards';
  settings.chaptersStatus = 'all';
  settings.chaptersPov = 'all';
  settings.homeView = 'shelf';
  settings.extensions = false;
  settings.loaded = false;
});

describe('last page per area (settings store)', () => {
  it('loads the stored map and drops stale entries', async () => {
    api.listSettings.mockResolvedValue({ nav_last_pages: JSON.stringify({ world: '/atlas', book: '/gone' }) });
    await settings.load();
    expect(settings.lastPages).toEqual({ world: '/atlas' });
  });
  it('starts empty when nothing is stored or the value is junk', async () => {
    api.listSettings.mockResolvedValue({ nav_last_pages: '{{{' });
    await settings.load();
    expect(settings.lastPages).toEqual({});
  });
  it('stores a visit as JSON under one key, and only when it changes', async () => {
    await settings.visit('/timeline');
    expect(api.setSetting).toHaveBeenCalledWith('nav_last_pages', JSON.stringify({ world: '/timeline' }));
    await settings.visit('/timeline/');
    await settings.visit('/print');
    await settings.visit('/nowhere');
    expect(api.setSetting).toHaveBeenCalledTimes(1);
    await settings.visit('/export/style');
    expect(settings.lastPages).toEqual({ world: '/timeline', publish: '/export/style' });
    expect(api.setSetting).toHaveBeenCalledTimes(2);
  });
  it('keeps the in-memory value when saving fails', async () => {
    api.setSetting.mockRejectedValue('nope');
    await settings.visit('/atlas');
    expect(settings.lastPages).toEqual({ world: '/atlas' });
  });
});

describe('read mode (settings store)', () => {
  it('loads a stored reference mode', async () => {
    api.listSettings.mockResolvedValue({ read_mode: 'reference' });
    await settings.load();
    expect(settings.readMode).toBe('reference');
  });
  it('defaults to book when missing or junk', async () => {
    api.listSettings.mockResolvedValue({});
    await settings.load();
    expect(settings.readMode).toBe('book');
    api.listSettings.mockResolvedValue({ read_mode: 'zzz' });
    await settings.load();
    expect(settings.readMode).toBe('book');
  });
  it('persists a change under read_mode', async () => {
    await settings.setReadMode('reference');
    expect(settings.readMode).toBe('reference');
    expect(api.setSetting).toHaveBeenCalledWith('read_mode', 'reference');
  });
  it('keeps the in-memory value when saving fails', async () => {
    api.setSetting.mockRejectedValue('nope');
    expect(settings.readMode).toBe('book');
    await settings.setReadMode('reference');
    expect(settings.readMode).toBe('reference');
  });
  it('keeps book and still finishes loading when the settings cannot be read', async () => {
    api.listSettings.mockRejectedValue(new Error('down'));
    await settings.load();
    expect(settings.readMode).toBe('book');
    expect(settings.loaded).toBe(true);
  });
});

describe('chapter dashboard choices (settings store)', () => {
  it('defaults to cards, all, all', async () => {
    api.listSettings.mockResolvedValue({ chapters_layout: 'zzz', chapters_status: 'zzz' });
    await settings.load();
    expect([settings.chaptersLayout, settings.chaptersStatus, settings.chaptersPov]).toEqual(['cards', 'all', 'all']);
  });
  it('loads stored values', async () => {
    api.listSettings.mockResolvedValue({ chapters_layout: 'list', chapters_status: 'final', chapters_pov: 'e1' });
    await settings.load();
    expect([settings.chaptersLayout, settings.chaptersStatus, settings.chaptersPov]).toEqual(['list', 'final', 'e1']);
  });
  it('persists each change under its key', async () => {
    await settings.setChaptersLayout('list');
    await settings.setChaptersStatus('draft');
    await settings.setChaptersPov('none');
    expect(api.setSetting).toHaveBeenCalledWith('chapters_layout', 'list');
    expect(api.setSetting).toHaveBeenCalledWith('chapters_status', 'draft');
    expect(api.setSetting).toHaveBeenCalledWith('chapters_pov', 'none');
  });
  it('keeps the in-memory values when saving fails', async () => {
    api.setSetting.mockRejectedValue('nope');
    expect(settings.chaptersLayout).toBe('cards');
    await settings.setChaptersLayout('list');
    await settings.setChaptersStatus('final');
    await settings.setChaptersPov('e1');
    expect([settings.chaptersLayout, settings.chaptersStatus, settings.chaptersPov]).toEqual(['list', 'final', 'e1']);
  });
});

describe('home view (settings store)', () => {
  it('defaults to shelf', async () => {
    api.listSettings.mockResolvedValue({});
    await settings.load();
    expect(settings.homeView).toBe('shelf');
  });
  it('loads manage from the stored value', async () => {
    api.listSettings.mockResolvedValue({ home_view: 'manage' });
    await settings.load();
    expect(settings.homeView).toBe('manage');
  });
  it('treats garbage as shelf', async () => {
    api.listSettings.mockResolvedValue({ home_view: 'zzz' });
    await settings.load();
    expect(settings.homeView).toBe('shelf');
  });
  it('persists the change', async () => {
    await settings.setHomeView('manage');
    expect(api.setSetting).toHaveBeenCalledWith('home_view', 'manage');
  });
  it('keeps the in-memory value when saving fails', async () => {
    api.setSetting.mockRejectedValue('nope');
    expect(settings.homeView).toBe('shelf');
    await settings.setHomeView('manage');
    expect(settings.homeView).toBe('manage');
  });
});

describe('spell hint (settings store)', () => {
  it('loads spell_hint_seen', async () => {
    api.listSettings.mockResolvedValue({ spell_hint_seen: 'true' });
    await settings.load();
    expect(settings.spellHintSeen).toBe(true);
    api.listSettings.mockResolvedValue({});
    await settings.load();
    expect(settings.spellHintSeen).toBe(false);
  });
  it('markSpellHintSeen saves it', async () => {
    settings.spellHintSeen = false;
    await settings.markSpellHintSeen();
    expect(settings.spellHintSeen).toBe(true);
    expect(api.setSetting).toHaveBeenCalledWith('spell_hint_seen', 'true');
  });
});

describe('extensions switch', () => {
  it('is off unless explicitly stored as true', async () => {
    api.listSettings.mockResolvedValue({});
    await settings.load();
    expect(settings.extensions).toBe(false);
    api.listSettings.mockResolvedValue({ extensions_enabled: 'maybe' });
    await settings.load();
    expect(settings.extensions).toBe(false);
    api.listSettings.mockResolvedValue({ extensions_enabled: 'true' });
    await settings.load();
    expect(settings.extensions).toBe(true);
  });
  it('is stored when changed', async () => {
    await settings.setExtensions(true);
    expect(api.setSetting).toHaveBeenCalledWith('extensions_enabled', 'true');
    expect(settings.extensions).toBe(true);
  });
});
