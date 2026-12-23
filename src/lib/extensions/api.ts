/** The desktop bridge for extensions management. Tauri modules load on first use, so nothing here is in the web build. */
import type { ExtensionsApi } from './types';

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
  confirm: (token, grants, enable) => call('ext_confirm_install', { token, grants, enable }),
  cancel: (token) => call('ext_cancel_install', { token }),
  setEnabled: (id, enabled) => call('ext_set_enabled', { id, enabled }),
  remove: (id, keepData) => call('ext_remove', { id, keepData }),
  settings: (id) => call('ext_settings_get', { id }),
  setSetting: (id, key, value) => call('ext_setting_set', { id, key, value }),
  resetSettings: (id) => call('ext_settings_reset', { id }),
  async worlds() {
    const { data } = await import('$lib/data');
    return (await data.listShelf()).map((w) => ({ id: w.world_id, name: w.name }));
  },
};
