// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import PanZoomCanvas from './PanZoomCanvas.svelte';
import type { View } from '$lib/boards';
import { reactive } from '$lib/testing/reactive.svelte';

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

function open(start: View = { zoom: 1, cx: 0, cy: 0 }, onbackground?: () => void) {
  const props = reactive({ view: start });
  const fit = vi.fn(() => ({ zoom: 0.5, cx: 10, cy: 20 }));
  app = mount(PanZoomCanvas, {
    target: document.body,
    props: {
      get view() { return props.view; },
      set view(v: View) { props.view = v; },
      label: 'Test canvas',
      onbackground,
      fit,
      actions: createRawSnippet(() => ({ render: () => '<button type="button">Extra</button>' })),
      children: createRawSnippet(() => ({ render: () => '<circle r="5" />' }))
    }
  });
  flushSync();
  return { props, fit, stage: document.querySelector<HTMLElement>('[role=application]')! };
}
const key = (t: Element, k: string, init: KeyboardEventInit = {}) => { t.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init })); flushSync(); };
const pointer = (t: Element, type: string, x: number, y: number, id = 1) => {
  t.dispatchEvent(Object.assign(new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true }), { pointerId: id }));
  flushSync();
};
const button = (label: string) => [...document.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent)!.startsWith(label))!;

describe('PanZoomCanvas', () => {
  it('has a named, focusable stage, the zoom toolbar and the page actions', () => {
    const { stage } = open();
    expect(stage.getAttribute('aria-label')).toBe('Test canvas');
    expect(stage.tabIndex).toBe(0);
    expect(button('Zoom in')).toBeTruthy();
    expect(button('Extra')).toBeTruthy();
    expect(document.querySelector('svg circle')).toBeTruthy();
  });

  it('draws the view as the svg viewBox', () => {
    const { props } = open({ zoom: 2, cx: 100, cy: 50 });
    expect(document.querySelector('svg')!.getAttribute('viewBox')).toBe('-100 -80 400 260'); // an 800x520 stage at 2x, centred on (100, 50)
    props.view = { zoom: 1, cx: 0, cy: 0 };
    flushSync();
    expect(document.querySelector('svg')!.getAttribute('viewBox')).toBe('-400 -260 800 520');
  });

  it('zooms with the buttons, the keys and the wheel, and resets to 100 percent', () => {
    const { props, stage } = open();
    button('Zoom in').click();
    flushSync();
    expect(props.view.zoom).toBeCloseTo(1.25);
    button('Zoom out').click();
    key(stage, '-');
    expect(props.view.zoom).toBeCloseTo(0.8);
    key(stage, '0');
    expect(props.view.zoom).toBe(1);
    key(stage, '+');
    expect(props.view.zoom).toBeCloseTo(1.25);
    stage.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true }));
    flushSync();
    expect(props.view.zoom).toBeGreaterThan(1.25);
    button('Reset zoom').click();
    flushSync();
    expect(props.view.zoom).toBe(1);
  });

  it('keeps the zoom between the board limits', () => {
    const { props, stage } = open();
    for (let i = 0; i < 40; i++) key(stage, '+');
    expect(props.view.zoom).toBe(4);
    for (let i = 0; i < 80; i++) key(stage, '-');
    expect(props.view.zoom).toBe(0.1);
  });

  it('pans with the arrow keys when the stage has focus, further with Shift, but not from a key inside it', () => {
    const { props, stage } = open();
    key(stage, 'ArrowRight');
    expect(props.view.cx).toBeCloseTo(80);
    key(stage, 'ArrowDown', { shiftKey: true });
    expect(props.view.cy).toBeCloseTo(208);
    const inner = document.querySelector('svg')!;
    key(inner, 'ArrowLeft');
    expect(props.view.cx).toBeCloseTo(80);
  });

  it('pans by dragging the background and not at all for a tiny movement', () => {
    const { props, stage } = open();
    pointer(stage, 'pointerdown', 100, 100);
    pointer(stage, 'pointermove', 101, 100);
    expect(props.view.cx).toBe(0);
    pointer(stage, 'pointermove', 160, 130);
    expect(props.view.cx).toBeCloseTo(-60);
    expect(props.view.cy).toBeCloseTo(-30);
    pointer(stage, 'pointerup', 160, 130);
    pointer(stage, 'pointermove', 300, 300);
    expect(props.view.cx).toBeCloseTo(-60);
  });

  it('pinch with two pointers zooms', () => {
    const { props, stage } = open();
    pointer(stage, 'pointerdown', 100, 100, 1);
    pointer(stage, 'pointerdown', 200, 100, 2);
    pointer(stage, 'pointermove', 300, 100, 2); // fingers apart: zoom in
    expect(props.view.zoom).toBeGreaterThan(1);
    const z = props.view.zoom;
    pointer(stage, 'pointermove', 150, 100, 2); // together: zoom out
    expect(props.view.zoom).toBeLessThan(z);
  });

  it('Fit to view asks the page for the view that shows everything', () => {
    const { props, fit } = open();
    button('Fit to view').click();
    flushSync();
    expect(fit).toHaveBeenCalledWith({ width: 800, height: 520 });
    expect(props.view).toEqual({ zoom: 0.5, cx: 10, cy: 20 });
  });

  it('a cancelled press, or a press with two fingers, does not count as a background click', () => {
    const bg = vi.fn();
    const { stage } = open(undefined, bg);
    pointer(stage, 'pointerdown', 100, 100);
    pointer(stage, 'pointercancel', 100, 100);
    expect(bg).not.toHaveBeenCalled();
    pointer(stage, 'pointerdown', 100, 100, 1);
    pointer(stage, 'pointerdown', 200, 100, 2);
    pointer(stage, 'pointerup', 200, 100, 2);
    pointer(stage, 'pointerup', 100, 100, 1);
    expect(bg).not.toHaveBeenCalled();
  });

  it('a press and release on the background without moving calls onbackground once; a drag does not', () => {
    const bg = vi.fn();
    const { stage } = open(undefined, bg);
    pointer(stage, 'pointerdown', 100, 100);
    pointer(stage, 'pointerup', 101, 100);
    expect(bg).toHaveBeenCalledTimes(1);
    pointer(stage, 'pointerdown', 100, 100);
    pointer(stage, 'pointermove', 160, 130);
    pointer(stage, 'pointerup', 160, 130);
    expect(bg).toHaveBeenCalledTimes(1);
  });
});
