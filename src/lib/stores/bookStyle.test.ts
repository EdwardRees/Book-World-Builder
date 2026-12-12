import { beforeEach, describe, expect, it, vi } from 'vitest';

const api = vi.hoisted(() => ({
  getBookStyle: vi.fn(),
  getBookLayout: vi.fn(),
  updateBookStyle: vi.fn()
}));
vi.mock('$lib/data', () => ({ data: api }));
import { bookStyle } from './bookStyle.svelte';

/** updateBookStyle echoes the patch merged over the config, replacing top-level keys as a whole (like the backend). */
async function loadWith(config: Record<string, unknown>) {
  let stored = { ...config };
  api.getBookStyle.mockResolvedValue(stored);
  api.getBookLayout.mockResolvedValue({ settings: { body: {} } });
  api.updateBookStyle.mockImplementation(async (_id: string, patch: Record<string, unknown>) => {
    stored = { ...stored, ...patch };
    for (const k of Object.keys(stored)) if (stored[k] === null) delete stored[k];
    return stored;
  });
  await bookStyle.load('b1');
}

beforeEach(() => {
  api.getBookStyle.mockReset();
  api.getBookLayout.mockReset();
  api.updateBookStyle.mockReset();
});

describe('book default scene-break size', () => {
  it('reflects the config, and ignores an invalid value', async () => {
    await loadWith({ scene_break: { style: 'asset', asset_id: 'a1', size: 40 } });
    expect(bookStyle.sceneBreak.size).toBe(40);
    await loadWith({ scene_break: { style: 'asset', asset_id: 'a1', size: 500 } });
    expect(bookStyle.sceneBreak.size).toBeNull();
    await loadWith({});
    expect(bookStyle.sceneBreak.size).toBeNull();
  });
  it('setSceneBreak keeps the size', async () => {
    await loadWith({ scene_break: { style: 'asset', asset_id: 'a1', size: 40 } });
    await bookStyle.setSceneBreak('asset', 'a2');
    expect(api.updateBookStyle).toHaveBeenLastCalledWith('b1', { scene_break: { style: 'asset', asset_id: 'a2', size: 40 } });
    expect(bookStyle.sceneBreak.size).toBe(40);
  });
  it('setSceneBreakSize sets and then removes the key', async () => {
    await loadWith({ scene_break: { style: 'asset', asset_id: 'a1' } });
    await bookStyle.setSceneBreakSize(40);
    expect(api.updateBookStyle).toHaveBeenLastCalledWith('b1', { scene_break: { style: 'asset', asset_id: 'a1', size: 40 } });
    expect(bookStyle.sceneBreak.size).toBe(40);
    await bookStyle.setSceneBreakSize(null);
    const patch = api.updateBookStyle.mock.calls.at(-1)![1] as { scene_break: Record<string, unknown> };
    expect('size' in patch.scene_break).toBe(false);
    expect(bookStyle.sceneBreak.size).toBeNull();
  });
});
