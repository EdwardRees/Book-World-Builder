/**
 * inkally-ext.js: the small client an InkAlly extension uses to talk to the app. No dependencies. Extensions may use it
 * or write their own; the app never trusts it, it only speaks the same plain messages.
 *
 *   import { connect } from './inkally-ext.js';
 *   const ink = await connect();
 *   const { books } = await ink.call('books.list');
 *   ink.on('changes', (e) => { ... });
 *   const reply = await ink.chat([{ role: 'user', content: 'Hi' }], {}, (text) => { ... });
 */

/** @param {{ apiVersion?: number, target?: any, timeoutMs?: number }} [opts] */
export async function connect(opts = {}) {
  const apiVersion = opts.apiVersion ?? 1;
  const target = opts.target ?? globalThis.parent;
  const nonce = Math.random().toString(36).slice(2) + Date.now().toString(36);
  /** @type {any} */
  let port = null;
  let nextId = 1;
  /** @type {Map<number, { resolve: (v: any) => void, reject: (e: any) => void }>} */
  const waiting = new Map();
  /** @type {Map<string, Set<(data: any) => void>>} */
  const listeners = new Map();
  let nextChat = 1;

  const fail = (/** @type {any} */ e) => Object.assign(new Error(e?.message ?? 'The request failed.'), { code: e?.code ?? 'internal' });

  function onPort(/** @type {{ data: any }} */ ev) {
    const m = ev.data;
    if (!m || typeof m !== 'object') return;
    if (m.t === 'ping') return port.postMessage({ t: 'pong', n: m.n });
    if (m.t === 'res') {
      const w = waiting.get(m.id);
      if (!w) return;
      waiting.delete(m.id);
      if (m.ok) w.resolve(m.result);
      else w.reject(fail(m.error));
    } else if (m.t === 'evt') {
      for (const fn of listeners.get(m.name) ?? []) {
        try { fn(m.data); } catch { /* a listener's error is its own */ }
      }
    }
  }

  await new Promise((resolve, reject) => {
    const timeout = setTimeout(() => reject(new Error('InkAlly did not answer.')), opts.timeoutMs ?? 10000);
    const hello = () => target.postMessage({ type: 'hello', apiVersion, nonce }, '*');
    const onWindow = (/** @type {any} */ ev) => {
      if (ev.source !== target || !ev.data || ev.data.type !== 'welcome' || !ev.ports || !ev.ports[0]) return;
      clearInterval(retry);
      clearTimeout(timeout);
      globalThis.removeEventListener('message', onWindow);
      port = ev.ports[0];
      port.onmessage = onPort;
      resolve(undefined);
    };
    globalThis.addEventListener('message', onWindow);
    hello();
    // The same nonce each time: the app treats a repeat as the same hello, not a reload.
    const retry = setInterval(hello, 250);
  });

  function call(/** @type {string} */ method, /** @type {any} */ params = undefined) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      waiting.set(id, { resolve, reject });
      try {
        port.postMessage({ t: 'req', id, method, params });
      } catch (e) {
        waiting.delete(id);
        reject(fail(e));
      }
    });
  }

  function on(/** @type {string} */ name, /** @type {(data: any) => void} */ fn) {
    const set = listeners.get(name) ?? new Set();
    set.add(fn);
    listeners.set(name, set);
    return () => set.delete(fn);
  }

  /** Streams a reply: `onText` gets each piece as it arrives; the promise resolves with the final summary. */
  function chat(/** @type {any[]} */ messages, /** @type {any} */ options = {}, /** @type {(t: string) => void} */ onText = () => {}, /** @type {AbortSignal | undefined} */ signal = undefined) {
    const requestId = nextChat++;
    const off = on('ai.chat.text', (d) => { if (d && d.requestId === requestId && typeof d.text === 'string') onText(d.text); });
    if (signal) signal.addEventListener('abort', () => void call('ai.cancelChat', { requestId }).catch(() => {}), { once: true });
    return call('ai.chat', { requestId, messages, options }).finally(off);
  }

  return { call, on, chat };
}
