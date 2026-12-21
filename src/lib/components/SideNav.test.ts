// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { NAV } from '$lib/nav';
import SideNav from './SideNav.svelte';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

function render(over: Record<string, unknown> = {}) {
  const onopenchange = vi.fn();
  const onnavigate = vi.fn();
  app = mount(SideNav, {
    target: document.body,
    props: { areas: NAV, activeAreaId: 'world', activeHref: '/timeline', open: true, onopenchange, onnavigate, ...over }
  });
  flushSync();
  return { onopenchange, onnavigate };
}
const tabs = () => [...document.querySelectorAll<HTMLElement>('[role=tab]')];
const links = () => [...document.querySelectorAll<HTMLAnchorElement>('nav a')];
const key = (el: Element | Document, k: string, extra: KeyboardEventInit = {}) => {
  el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...extra }));
  flushSync();
};
const tick = () => new Promise((r) => setTimeout(r, 0));

describe('SideNav', () => {
  it('is a vertical tablist with a roving tabindex and the current area selected', () => {
    render();
    const list = document.querySelector('[role=tablist]')!;
    expect(list.getAttribute('aria-orientation')).toBe('vertical');
    expect(tabs().map((t) => t.textContent!.trim())).toEqual(NAV.map((a) => a.label));
    expect(tabs().filter((t) => t.getAttribute('aria-selected') === 'true').map((t) => t.textContent!.trim())).toEqual(['World']);
    expect(tabs().map((t) => t.tabIndex)).toEqual([-1, -1, 0, -1, -1]);
  });
  it('lists the viewed area pages in a nav landmark and marks the current page', () => {
    render();
    const nav = document.querySelector('nav')!;
    expect(nav.getAttribute('aria-label')).toBe('World pages');
    expect(links().map((a) => a.getAttribute('href'))).toContain('/timeline');
    expect(links().filter((a) => a.getAttribute('aria-current') === 'page').map((a) => a.getAttribute('href'))).toEqual(['/timeline']);
    expect(links()[0].textContent).toContain('Entries');
  });
  it('Up and Down switch area (wrapping) and the list follows', async () => {
    render();
    tabs()[2].focus();
    key(tabs()[2], 'ArrowDown');
    await tick();
    expect(document.activeElement).toBe(tabs()[3]);
    expect(document.querySelector('nav')!.getAttribute('aria-label')).toBe('Publish pages');
    expect(links().some((a) => a.getAttribute('aria-current') === 'page')).toBe(false);
    key(tabs()[3], 'End');
    await tick();
    key(tabs()[4], 'ArrowDown');
    await tick();
    expect(document.activeElement).toBe(tabs()[0]);
    key(tabs()[0], 'ArrowUp');
    await tick();
    expect(document.activeElement).toBe(tabs()[4]);
  });
  it('Right and Enter move into the list (current page first); Left and Esc return', async () => {
    render();
    tabs()[2].focus();
    key(tabs()[2], 'ArrowRight');
    await tick();
    expect(document.activeElement).toBe(links().find((a) => a.getAttribute('href') === '/timeline'));
    key(document.activeElement!, 'ArrowLeft');
    expect(document.activeElement).toBe(tabs()[2]);
    key(tabs()[2], 'Enter');
    await tick();
    expect(document.activeElement).toBe(links().find((a) => a.getAttribute('href') === '/timeline'));
    key(document.activeElement!, 'Escape');
    expect(document.activeElement).toBe(tabs()[2]);
  });
  it('Up and Down move within the list without leaving it', async () => {
    render({ activeHref: '/world' });
    tabs()[2].focus();
    key(tabs()[2], 'ArrowRight');
    await tick();
    expect(document.activeElement).toBe(links()[0]);
    key(links()[0], 'ArrowDown');
    expect(document.activeElement).toBe(links()[1]);
    key(links()[1], 'ArrowUp');
    key(links()[0], 'ArrowUp');
    expect(document.activeElement).toBe(links()[0]);
    key(links()[0], 'End');
    expect(document.activeElement).toBe(links()[links().length - 1]);
  });
  it('Ctrl or Cmd+\\ toggles the list', () => {
    const { onopenchange } = render();
    key(document, '\\', { ctrlKey: true });
    expect(onopenchange).toHaveBeenLastCalledWith(false);
    key(document, '\\', { metaKey: true });
    expect(onopenchange).toHaveBeenCalledTimes(2);
    key(document, '\\');
    expect(onopenchange).toHaveBeenCalledTimes(2);
  });
  it('the toggle button reports state and toggles', () => {
    const { onopenchange } = render();
    const btn = document.querySelector<HTMLButtonElement>('.tgl')!;
    expect(btn.getAttribute('aria-expanded')).toBe('true');
    btn.click();
    expect(onopenchange).toHaveBeenCalledWith(false);
  });
  it('hides the list when closed; Right reopens it; clicking a tab reopens it', () => {
    const { onopenchange } = render({ open: false });
    expect(document.querySelector('nav')!.hidden).toBe(true);
    tabs()[0].focus();
    key(tabs()[0], 'ArrowRight');
    expect(onopenchange).toHaveBeenCalledWith(true);
    onopenchange.mockClear();
    tabs()[0].click();
    flushSync();
    expect(onopenchange).toHaveBeenCalledWith(true);
    expect(document.querySelector('nav')!.getAttribute('aria-label')).toBe('Book pages');
  });
  it('narrow: Esc closes the sheet from the list and from the tab strip; links report navigation', async () => {
    const { onopenchange, onnavigate } = render({ narrow: true, activeHref: '/world' });
    expect(document.querySelector('.scrim')).not.toBeNull();
    tabs()[2].focus();
    key(tabs()[2], 'Escape');
    expect(onopenchange).toHaveBeenLastCalledWith(false);
    key(tabs()[2], 'ArrowRight');
    await tick();
    key(document.activeElement!, 'Escape');
    expect(onopenchange).toHaveBeenCalledTimes(2);
    expect(document.activeElement).toBe(tabs()[2]);
    links()[1].addEventListener('click', (e) => e.preventDefault());
    links()[1].click();
    expect(onnavigate).toHaveBeenCalledWith('/wiki');
  });
  it('clicking the tab of another area asks the host to open its last page; the current area does not', () => {
    const onopenarea = vi.fn();
    render({ onopenarea });
    tabs()[0].click();
    expect(onopenarea).toHaveBeenCalledWith('book');
    onopenarea.mockClear();
    tabs()[2].click(); // the current area (World)
    expect(onopenarea).not.toHaveBeenCalled();
  });
  it('arrow keys only browse areas; they never open a page', async () => {
    const onopenarea = vi.fn();
    render({ onopenarea });
    tabs()[2].focus();
    key(tabs()[2], 'ArrowDown');
    await tick();
    expect(onopenarea).not.toHaveBeenCalled();
  });
  it('entering another area by keyboard lands on its remembered page', async () => {
    render({ lastPages: { publish: '/export/wiki' } });
    tabs()[2].focus();
    key(tabs()[2], 'ArrowDown');
    await tick();
    key(tabs()[3], 'ArrowRight');
    await tick();
    expect(document.activeElement).toBe(links().find((a) => a.getAttribute('href') === '/export/wiki'));
  });
  it('falls back to the first page when the remembered one is not in the area', async () => {
    render({ lastPages: { publish: '/timeline' } });
    tabs()[2].focus();
    key(tabs()[2], 'ArrowDown');
    await tick();
    key(tabs()[2], 'ArrowRight');
    await tick();
    expect(document.activeElement).toBe(links()[0]);
  });
  it('wide: Esc in the list returns to the tab without closing it', async () => {
    const { onopenchange } = render({ activeHref: '/world' });
    tabs()[2].focus();
    key(tabs()[2], 'ArrowRight');
    await tick();
    key(document.activeElement!, 'Escape');
    expect(onopenchange).not.toHaveBeenCalled();
  });
});
