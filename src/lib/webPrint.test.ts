// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { POPUP_BLOCKED, printHtml } from './webPrint';

afterEach(() => {
  document.body.innerHTML = '';
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** jsdom does not load srcdoc frames or implement print; make the frame fire `load` and give it a window we control. */
function fakeFrames(print: () => void) {
  const orig = document.createElement.bind(document);
  vi.spyOn(document, 'createElement').mockImplementation(((tag: string) => {
    const el = orig(tag);
    if (tag === 'iframe') {
      const win = Object.assign(new EventTarget(), { focus() {}, print });
      Object.defineProperty(el, 'contentWindow', { get: () => win });
      queueMicrotask(() => el.dispatchEvent(new Event('load')));
    }
    return el;
  }) as typeof document.createElement);
}

describe('printHtml', () => {
  it('puts the document in a hidden frame and opens the print dialog once', async () => {
    const print = vi.fn();
    fakeFrames(print);
    await printHtml('<html><body>Hello</body></html>', 'Book');
    const frame = document.querySelector('iframe')!;
    expect(frame.srcdoc).toContain('Hello');
    expect(frame.getAttribute('aria-hidden')).toBe('true');
    expect(print).toHaveBeenCalledTimes(1);
  });

  it('falls back to a new tab when the frame cannot print, and explains a blocked pop-up', async () => {
    fakeFrames(() => { throw new Error('no print'); });
    URL.createObjectURL = vi.fn(() => 'blob:x');
    URL.revokeObjectURL = vi.fn();
    const open = vi.spyOn(window, 'open').mockReturnValue({} as Window);
    await printHtml('<html></html>');
    expect(open).toHaveBeenCalledTimes(1);
    expect(document.querySelector('iframe')).toBeNull();
    open.mockReturnValue(null);
    await expect(printHtml('<html></html>')).rejects.toBe(POPUP_BLOCKED);
    expect(POPUP_BLOCKED).toMatch(/pop-ups/i);
  });
});
