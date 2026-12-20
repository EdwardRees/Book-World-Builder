import { beforeEach, describe, expect, it, vi } from 'vitest';

const assetDataUrl = vi.fn();
vi.mock('$lib/data', () => ({ data: { assetDataUrl: (id: string) => assetDataUrl(id) } }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

import { assetUrl, forgetAsset, thumbSize, thumbUrl } from './assets';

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

describe('thumbSize', () => {
  it('scales so the shorter side is the target, keeping the shape', () => {
    expect(thumbSize(4000, 3000, 96)).toEqual({ width: 128, height: 96 });
    expect(thumbSize(3000, 4000, 96)).toEqual({ width: 96, height: 128 });
    expect(thumbSize(500, 500, 96)).toEqual({ width: 96, height: 96 });
  });
  it('leaves images that are already small, and unusable sizes, alone', () => {
    expect(thumbSize(96, 200, 96)).toBeNull();
    expect(thumbSize(50, 50, 96)).toBeNull();
    expect(thumbSize(0, 0, 96)).toBeNull();
    expect(thumbSize(NaN, 10, 96)).toBeNull();
  });
});

describe('thumbUrl', () => {
  it('falls back to the full-size URL when the image cannot be shrunk, and caches that', async () => {
    assetDataUrl.mockResolvedValue('data:image/png;base64,FULL');
    // jsdom has no image decoding, so shrinking fails
    expect(await thumbUrl('t1')).toBe('data:image/png;base64,FULL');
    await thumbUrl('t1');
    expect(assetDataUrl).toHaveBeenCalledTimes(1);
  });
  it('does not cache a failed fetch', async () => {
    assetDataUrl.mockRejectedValueOnce(new Error('gone')).mockResolvedValue('data:x');
    await expect(thumbUrl('t2')).rejects.toThrow('gone');
    await Promise.resolve();
    expect(await thumbUrl('t2')).toBe('data:x');
  });
});
