/** The one runtime for the running desktop app, built on first use. Imported only from desktop-only code. */
import { goto } from '$app/navigation';
import type { ExtensionRuntime } from './runtime';

let pending: Promise<ExtensionRuntime> | null = null;

export function getRuntime(): Promise<ExtensionRuntime> {
  pending ??= (async () => {
    const [{ ExtensionRuntime }, { extensionsApi }, { createTauriHost }, { onDataChange }, { data }, { manuscript }] = await Promise.all([
      import('./runtime'),
      import('./api'),
      import('./tauri-host'),
      import('./observe'),
      import('$lib/data'),
      import('$lib/stores/manuscript.svelte'),
    ]);
    const none = () => {};
    const rt = new ExtensionRuntime({
      list: extensionsApi.list,
      data,
      host: createTauriHost({ openChapter: none, openEntry: none, openSettings: none, openPage: none, setBadge: none, notify: none }),
      nav: {
        openChapter: (id) => void manuscript.open(id).then(() => goto('/write')).catch(() => {}),
        openEntry: (id) => void goto(`/world?entry=${encodeURIComponent(id)}`),
        openSettings: () => void goto('/extensions'),
        openPage: (extId, surfaceId) => void goto(`/extensions/view?id=${encodeURIComponent(extId)}&surface=${encodeURIComponent(surfaceId)}`),
      },
      onDataChange: (fn) => onDataChange(fn),
    });
    await rt.refresh();
    return rt;
  })();
  return pending;
}
