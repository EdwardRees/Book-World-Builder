import { beforeEach, describe, expect, it, vi } from 'vitest';

const assetDataUrl = vi.fn();
vi.mock('$lib/data', () => ({ data: { assetDataUrl: (id: string) => assetDataUrl(id) } }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

import { assetUrl, forgetAsset } from './assets';

beforeEach(() => { assetDataUrl.mockReset(); });

describe('assetUrl', () => {
  it('fetches once per id and caches', async () => {
    assetDataUrl.mockResolvedValue('data:image/png;base64,AA');
    expect(await assetUrl('a')).toBe('data:image/png;base64,AA');
    await assetUrl('a');
    expect(assetDataUrl).toHaveBeenCalledTimes(1);
    await assetUrl('b');
    expect(assetDataUrl).toHaveBeenCalledTimes(2);
  });
  it('does not cache failures and can be forgotten', async () => {
    assetDataUrl.mockRejectedValueOnce(new Error('nope')).mockResolvedValue('data:x');
    await expect(assetUrl('c')).rejects.toThrow('nope');
    await Promise.resolve();
    expect(await assetUrl('c')).toBe('data:x');
    forgetAsset('c');
    await assetUrl('c');
    expect(assetDataUrl).toHaveBeenCalledTimes(3);
  });
});
