/**
 * The desktop bridge for local AI. Kept out of the shared `DataAdapter` on purpose: these commands exist only in the
 * desktop build (`src-tauri/src/local_ai`, not `wf_commands!`), and the Tauri modules are imported on first use so
 * nothing here is loaded, or reachable, in the browser version.
 */
import type { AiStatus, ChatChoices, LocalAiApi, PullEvent } from './types';

export const localAiApi: LocalAiApi = {
  async status() {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<AiStatus>('local_ai_status');
  },
  async startOllama() {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<boolean>('local_ai_start_ollama');
  },
  async pull(onEvent) {
    const { invoke, Channel } = await import('@tauri-apps/api/core');
    const channel = new Channel<PullEvent>();
    channel.onmessage = onEvent;
    await invoke('local_ai_pull', { onEvent: channel });
  },
  async cancelPull() {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('local_ai_cancel_pull');
  },
  async chatChoices() {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<ChatChoices>('local_ai_chat_choices');
  },
  async setChatModel(tag) {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('local_ai_set_chat_model', { tag });
  },
  async openUrl(url) {
    const { openUrl } = await import('@tauri-apps/plugin-opener');
    await openUrl(url);
  }
};
