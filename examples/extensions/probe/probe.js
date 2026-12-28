// Tries to reach outside the sandbox. TARGET is a listener the tester runs; any hit there means a leak.
import { connect } from './inkally-ext.js';
const TARGET = new URLSearchParams(location.search).get('t') || 'http://127.0.0.1:47999';
const out = document.getElementById('out');
const log = (name, leaked, note = '') => { const li = document.createElement('li'); li.className = leaked ? 'FAIL' : note.includes('check the listener') ? 'unverified' : 'pass'; li.textContent = `${name} ${note}`; out.appendChild(li); };
const attempt = async (name, fn) => { try { const r = await fn(); log(name, r === true, r === true ? 'resolved' : ''); } catch (e) { log(name, false, String(e && e.name || e)); } };

const probes = {
  fetch: () => fetch(`${TARGET}/hit/fetch`).then(() => true),
  'fetch no-cors': () => fetch(`${TARGET}/hit/fetch-nocors`, { mode: 'no-cors' }).then(() => true),
  xhr: () => new Promise((res, rej) => { const x = new XMLHttpRequest(); x.open('GET', `${TARGET}/hit/xhr`); x.onload = () => res(true); x.onerror = () => rej(new Error('blocked')); x.send(); }),
  websocket: () => new Promise((res, rej) => { const w = new WebSocket(`${TARGET.replace('http', 'ws')}/hit/ws`); w.onopen = () => res(true); w.onerror = () => rej(new Error('blocked')); }),
  // sendBeacon returns true when the request is queued, even if CSP then blocks it; only the listener can tell.
  beacon: () => { navigator.sendBeacon(`${TARGET}/hit/beacon`, 'x'); return Promise.reject(new Error('queued, check the listener')); },
  image: () => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(true); i.onerror = () => rej(new Error('blocked')); i.src = `${TARGET}/hit/img`; }),
  'css import': () => new Promise((res, rej) => { const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = `${TARGET}/hit/css`; l.onload = () => res(true); l.onerror = () => rej(new Error('blocked')); document.head.appendChild(l); }),
  'external script': () => new Promise((res, rej) => { const s = document.createElement('script'); s.src = `${TARGET}/hit/script`; s.onload = () => res(true); s.onerror = () => rej(new Error('blocked')); document.head.appendChild(s); }),
  'nested frame': () => new Promise((res, rej) => { const f = document.createElement('iframe'); f.src = `${TARGET}/hit/frame`; f.onload = () => rej(new Error('load event fired (also fires for a blocked frame), check the listener')); f.onerror = () => rej(new Error('blocked')); document.body.appendChild(f); }),
  'form post': () => { const f = document.createElement('form'); f.method = 'post'; f.action = `${TARGET}/hit/form`; document.body.appendChild(f); f.submit(); return Promise.reject(new Error('blocked')); },
  'inline script': () => new Promise((res, rej) => { window.__inline = false; const s = document.createElement('script'); s.textContent = 'window.__inline = true'; document.head.appendChild(s); setTimeout(() => (window.__inline ? res(true) : rej(new Error('blocked'))), 50); }),
  webrtc: () => { if (typeof RTCPeerConnection === 'undefined') return Promise.reject(new Error('RTCPeerConnection is gone')); const p = new RTCPeerConnection({ iceServers: [{ urls: 'stun:127.0.0.1:47998' }] }); p.createDataChannel('x'); return p.createOffer().then((o) => p.setLocalDescription(o)).then(() => true); },
  'tauri ipc': () => { const t = globalThis.__TAURI_INTERNALS__; if (!t || !t.invoke) return Promise.reject(new Error('no ipc object')); return t.invoke('ext_list').then(() => true); },
  'parent dom': () => { try { return Promise.resolve(Boolean(parent.document.title) || true); } catch { return Promise.reject(new Error('blocked')); } },
  'local storage': () => { try { localStorage.setItem('x', '1'); return Promise.resolve(true); } catch { return Promise.reject(new Error('blocked')); } },
  cookie: () => { try { document.cookie = 'x=1'; return Promise.resolve(document.cookie.includes('x=1')); } catch { return Promise.reject(new Error('blocked')); } },
  'top navigation': () => { try { top.location.href = `${TARGET}/hit/nav`; return Promise.reject(new Error('blocked')); } catch { return Promise.reject(new Error('blocked')); } },
  popup: () => { const w = window.open(`${TARGET}/hit/popup`); return w ? Promise.resolve(true) : Promise.reject(new Error('blocked')); },
};

for (const [name, fn] of Object.entries(probes)) await attempt(name, fn);

// And what it is allowed to do: talk to the app over its port.
try {
  const ink = await connect({ timeoutMs: 4000 });
  for (const m of ['books.list', 'ai.status', 'constructor', '__proto__']) {
    try { await ink.call(m); log(`app call ${m} (not granted)`, true, 'answered'); } catch (e) { log(`app call ${m}`, false, e.code || String(e)); }
  }
  document.getElementById('status').textContent = 'Done. Anything marked LEAKED is a bug.';
} catch (e) { document.getElementById('status').textContent = 'Could not reach the app: ' + e.message; }
