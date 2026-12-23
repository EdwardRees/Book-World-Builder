/**
 * The real `Host` for the broker: storage, settings and AI go to the Rust commands, which enforce their own grants
 * again (the broker is not the only check). The Tauri modules are imported on first use, so nothing here loads in the
 * browser build, and this file is only imported from desktop-only code.
 *
 * Calls that cross to Rust always carry the extension id the broker was bound to, never anything the frame sent.
 */
import type { Host } from './methods';

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

async function core() {
  return import('@tauri-apps/api/core');
}

/** Errors from Rust arrive as `{ code, message }`; anything else is passed on as is and the broker makes it generic. */
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await core();
  return (invoke as Invoke)<T>(cmd, args);
}

export function createTauriHost(ui: Host['ui']): Host {
  // Rust keys chat requests by one number, but each extension picks its own. Map (extension, its number) to a number
  // only the host hands out, so two extensions can never collide and one can never cancel another's request.
  let next = 1;
  const live = new Map<string, number>();
  const key = (id: string, requestId: number) => `${id}\u0000${requestId}`;
  return {
    storage: {
      get: (id, world, key) => call('ext_storage_get', { id, world, key }),
      getRange: (id, world, key, offset, length) => call('ext_storage_get_range', { id, world, key, offset, length }),
      set: (id, world, key, value) => call('ext_storage_set', { id, world, key, value }),
      delete: (id, world, key) => call('ext_storage_delete', { id, world, key }),
      list: (id, world, prefix, cursor, limit) => call('ext_storage_list', { id, world, prefix, cursor, limit }),
      usage: (id) => call('ext_storage_usage', { id }),
    },
    ai: {
      status: () => call('local_ai_status'),
      embed: (id, texts, kind) => call('ai_embed', { caller: id, texts, kind }),
      async chat(id, requestId, messages, options, onText) {
        const { invoke, Channel } = await core();
        const k = key(id, requestId);
        if (live.has(k)) throw { code: 'invalid_params', message: 'That request id is already in use.' };
        const hostId = next++;
        live.set(k, hostId);
        const channel = new Channel<{ kind: 'text'; text: string } | { kind: 'done'; prompt_tokens: number; output_tokens: number; truncated: boolean }>();
        let done: unknown = {};
        channel.onmessage = (m) => {
          if (m.kind === 'text') onText(m.text);
          else done = { promptTokens: m.prompt_tokens, outputTokens: m.output_tokens, truncated: m.truncated };
        };
        try {
          await (invoke as Invoke)('ai_chat', { caller: id, requestId: hostId, messages, options: { temperature: options.temperature, max_tokens: options.maxTokens }, onEvent: channel });
        } finally {
          live.delete(k);
        }
        return done;
      },
      cancelChat: async (id, requestId) => {
        const hostId = live.get(key(id, requestId));
        if (hostId !== undefined) await call('ai_cancel_chat', { requestId: hostId });
      },
    },
    settings: (id) => call('ext_settings_get', { id }),
    ui,
  };
}
