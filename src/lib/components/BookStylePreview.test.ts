// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { defaultLayout } from '$lib/testing/bookLayoutFixture';
import BookStylePreview from './BookStylePreview.svelte';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const show = (settings = defaultLayout(), width = 300) => { app = mount(BookStylePreview, { target: document.body, props: { settings, width } }); flushSync(); };
const page = () => document.querySelector<HTMLElement>('[data-testid="preview-page"]')!;

describe('BookStylePreview', () => {
  it('draws the heading, glyph and paragraphs from the settings', () => {
    const s = defaultLayout();
    s.chapter.number_format = 'word';
    s.scene_break_glyph = '❦';
    show(s);
    expect(document.querySelector('[data-testid="preview-heading"]')!.textContent).toBe('Chapter Five. The Long Table');
    expect(document.querySelector('[data-testid="preview-break"]')!.textContent).toBe('❦');
    expect(document.querySelectorAll('.page p').length).toBe(4);
  });
  it('applies width, margins, font and paragraph style', () => {
    const s = defaultLayout();
    s.body.font_family = 'Garamond';
    s.body.paragraph_style = 'spaced';
    s.trim.preset = 'custom';
    s.trim.width_mm = 100;
    s.trim.height_mm = 200;
    show(s, 200);
    const st = page().style;
    expect(st.width).toBe('200px');
    expect(st.fontFamily).toContain('Garamond');
    expect(st.paddingLeft).toBe('40px'); // inner margin 20 mm at 2 px per mm
    expect(st.paddingRight).toBe('30px');
    expect(st.minHeight).toBe('400px');
    expect((document.querySelector('.page p') as HTMLElement).style.textIndent).toBe('0px');
  });
  it('indents for indented paragraphs and respects a hidden title', () => {
    const s = defaultLayout();
    s.chapter.show_title = false;
    show(s);
    expect(document.querySelector('[data-testid="preview-heading"]')!.textContent).toBe('Chapter 5');
    expect(parseFloat((document.querySelector('.page p') as HTMLElement).style.textIndent)).toBeGreaterThan(0);
  });
  it('falls back to a generic font for an unknown name', () => {
    const s = defaultLayout();
    s.body.font_family = 'x; } body { color: red';
    show(s);
    expect(page().style.fontFamily).toBe('serif');
  });
});
