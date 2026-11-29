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
