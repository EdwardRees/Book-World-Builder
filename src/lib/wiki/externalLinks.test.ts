// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { externalHref } from './external';

const opened = vi.hoisted(() => [] as string[]);
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: async (u: string) => void opened.push(u) }));

let EntryBody: typeof import('./EntryBody.svelte').default;
beforeAll(async () => {
  // The desktop check reads this once when the module loads.
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  EntryBody = (await import('./EntryBody.svelte')).default;
});

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; opened.length = 0; });

const link = (href: string, text: string) => ({ type: 'text', text, marks: [{ type: 'link', attrs: { href } }] });
const body = JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content: [link('https://example.com/x?a=1', 'web'), { type: 'text', text: ' ' }, link('mailto:a@b.c', 'mail'), { type: 'text', text: ' ' }, link('#top', 'anchor')] }] });

function show() {
  app = mount(EntryBody, { target: document.body, props: { body, resolveLink: () => null, href: () => '/x' } });
  flushSync();
}
const click = (text: string) => {
  const a = [...document.querySelectorAll('a')].find((x) => x.textContent === text)!;
  const ev = new MouseEvent('click', { bubbles: true, cancelable: true });
  a.dispatchEvent(ev);
  return ev;
};

describe('external links in the in-app wiki text', () => {
  it('opens web and mail links outside the app and keeps the window where it is', async () => {
    show();
    expect(click('web').defaultPrevented).toBe(true);
    expect(click('mail').defaultPrevented).toBe(true);
    await vi.waitFor(() => expect(opened).toEqual(['https://example.com/x?a=1', 'mailto:a@b.c']));
  });

  it('leaves in-page links alone', async () => {
    show();
    expect(click('anchor').defaultPrevented).toBe(false);
    await new Promise((r) => setTimeout(r, 20));
    expect(opened).toEqual([]);
  });
});

describe('externalHref', () => {
  it('only claims web and mail addresses', () => {
    const el = (h: string) => { const a = document.createElement('a'); a.setAttribute('href', h); const s = document.createElement('span'); a.append(s); return s; };
    expect(externalHref(el('https://x.test/'))).toBe('https://x.test/');
    expect(externalHref(el('HTTP://x.test/'))).toBe('HTTP://x.test/');
    for (const h of ['/wiki/a', '#a', 'javascript:alert(1)', 'file:///etc/passwd', 'data:text/html,x', '']) expect(externalHref(el(h)), h).toBeNull();
    expect(externalHref(null)).toBeNull();
    expect(externalHref(document.createElement('p'))).toBeNull();
  });
});
