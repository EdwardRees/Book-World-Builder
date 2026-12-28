/** The desktop bridge for extensions management. Tauri modules load on first use, so nothing here is in the web build. */
import type { ExtensionsApi } from './types';

/** After anything that changes who may do what, the running side (frames, panels, badges) must hear at once. */
async function applied<T>(p: Promise<T>): Promise<T> {
  const r = await p;
  try {
    const { getRuntime } = await import('./instance');
    await (await getRuntime()).refresh();
  } catch {
    // the page works without the runtime (tests, or before it started)
  }
  return r;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

export const extensionsApi: ExtensionsApi = {
  list: () => call('ext_list'),
  async pickFile() {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const picked = await open({ multiple: false, directory: false, filters: [{ name: 'InkAlly extension', extensions: ['zip'] }] });
    return typeof picked === 'string' ? picked : null;
  },
  async pickFolder() {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const picked = await open({ multiple: false, directory: true });
    return typeof picked === 'string' ? picked : null;
  },
  stage: (path) => call('ext_stage_file', { path }),
  stageDir: (path) => call('ext_stage_dir', { path }),
  confirm: (token, grants, enable) => applied(call('ext_confirm_install', { token, grants, enable })),
  cancel: (token) => call('ext_cancel_install', { token }),
  setEnabled: (id, enabled) => applied(call('ext_set_enabled', { id, enabled })),
  setGrants: (id, grants) => applied(call('ext_set_grants', { id, grants })),
  remove: (id, keepData) => applied(call('ext_remove', { id, keepData })),
  settings: (id) => call('ext_settings_get', { id }),
  setSetting: (id, key, value) => call('ext_setting_set', { id, key, value }),
  resetSettings: (id) => call('ext_settings_reset', { id }),
  async worlds() {
    const { data } = await import('$lib/data');
    return (await data.listShelf()).map((w) => ({ id: w.world_id, name: w.name }));
  },
};
