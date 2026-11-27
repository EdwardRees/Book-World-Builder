import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({ listSettings: vi.fn(), setSetting: vi.fn(async (_k: string, _v: string) => {}) }));
vi.mock('$lib/data', () => ({ data: api }));
import { settings } from './settings.svelte';

beforeEach(() => {
  api.listSettings.mockReset();
  api.setSetting.mockReset();
  api.setSetting.mockResolvedValue(undefined);
  settings.lastPages = {};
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
