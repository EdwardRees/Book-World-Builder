import { open } from '$lib/dialogs';
import { data } from '$lib/data';
import type { OpenTarget } from '$lib/files';
import type { Asset } from '$lib/types';

const urls = new Map<string, Promise<string>>();

/** Display URL (a data: URL) for an asset id, fetched once and cached. Failures are not cached. */
export function assetUrl(id: string): Promise<string> {
  let p = urls.get(id);
  if (!p) {
    p = data.assetDataUrl(id);
    urls.set(id, p);
    p.catch(() => urls.delete(id));
  }
  return p;
}

export function forgetAsset(id: string) {
  urls.delete(id);
  thumbs.delete(id);
}

// ---- Small display copies ----
// Portraits are stored as originals (up to 25 MB). Drawing one at 30-40 px inside a graph means decoding and repainting
// the whole file on every frame, so graphs use a downscaled copy instead.

/** Pixel size for a copy whose shorter side is `target`: unchanged when it is already that small, never enlarged. */
export function thumbSize(w: number, h: number, target: number): { width: number; height: number } | null {
  const short = Math.min(w, h);
  if (!(short > target) || !(w > 0) || !(h > 0)) return null;
  const k = target / short;
  return { width: Math.max(1, Math.round(w * k)), height: Math.max(1, Math.round(h * k)) };
}

const thumbs = new Map<string, Promise<string>>();
let running = 0;
const waiting: (() => void)[] = [];
const MAX_AT_ONCE = 2;

/** Runs `job` with at most MAX_AT_ONCE going together, so a graph of many portraits never ties up the browser at once. */
async function inTurn<T>(job: () => Promise<T>): Promise<T> {
  if (running >= MAX_AT_ONCE) await new Promise<void>((go) => waiting.push(go));
  running++;
  try { return await job(); }
  finally { running--; waiting.shift()?.(); }
}

async function shrink(url: string, target: number): Promise<string> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const size = thumbSize(img.naturalWidth, img.naturalHeight, target);
  if (!size) return url;
  const canvas = document.createElement('canvas');
  canvas.width = size.width;
  canvas.height = size.height;
  const ctx = canvas.getContext('2d');
  if (!ctx) return url;
  ctx.drawImage(img, 0, 0, size.width, size.height);
  return canvas.toDataURL('image/png');
}

/**
 * A small display URL for an asset (shorter side about `target` px), made once and cached. Any failure (an image the
 * browser cannot decode, no canvas) gives the full-size URL instead, so a portrait is never lost for being unshrinkable.
 */
export function thumbUrl(id: string, target = 96): Promise<string> {
  let p = thumbs.get(id);
  if (!p) {
    p = assetUrl(id).then((full) => inTurn(() => shrink(full, target).catch(() => full)));
    thumbs.set(id, p);
    p.catch(() => thumbs.delete(id));
  }
  return p;
}

/** File picker for one image (native on the desktop, the browser's chooser in a browser); null when cancelled. */
export async function pickImagePath(): Promise<OpenTarget | null> {
  return open({
    multiple: false,
    directory: false,
    filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp'] }]
  });
}

/** Picks an image and imports it into the world's assets; null when cancelled. */
export async function pickAndImport(worldId: string): Promise<Asset | null> {
  const path = await pickImagePath();
  return path ? data.importAsset(worldId, path) : null;
}
