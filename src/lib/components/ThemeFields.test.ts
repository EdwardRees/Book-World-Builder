// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';

import { evaluatePairs } from '$lib/themes/contrast';
import { BUILTIN_THEMES, VARIABLE_NAMES } from '$lib/themes';
import NumberField from './NumberField.svelte';
import PaletteSuggest from './PaletteSuggest.svelte';
import ColorField from './ColorField.svelte';
import FontField from './FontField.svelte';
import ContrastBadge from './ContrastBadge.svelte';
import ThemeEditor from './ThemeEditor.svelte';
import { draftErrors, draftOf } from '$lib/themes/editor';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
const light = BUILTIN_THEMES[0];
const results = evaluatePairs(light.variables);

describe('ColorField', () => {
  it('shows the value in a labelled hex field and reports typing', () => {
    const onchange = vi.fn();
    app = mount(ColorField, { target: document.body, props: { id: '--bg', label: 'Page background', value: '#fbfaf7', onchange } });
    flushSync();
    const hex = document.querySelector<HTMLInputElement>('#--bg-hex')!;
    expect(hex.labels![0].textContent).toContain('Page background');
    expect(hex.value).toBe('#fbfaf7');
    type(hex, '#112233');
    expect(onchange).toHaveBeenCalledWith('#112233');
  });
  it('the swatch picker reports a hex value and mirrors the field', () => {
    const onchange = vi.fn();
    app = mount(ColorField, { target: document.body, props: { id: '--bg', label: 'Bg', value: '#336699', onchange } });
    flushSync();
    const sw = document.querySelector<HTMLInputElement>('input[type=color]')!;
    expect(sw.value).toBe('#336699');
    sw.value = '#ff0000';
    sw.dispatchEvent(new Event('change', { bubbles: true }));
    expect(onchange).toHaveBeenCalledWith('#ff0000');
  });
  it('shows an inline error linked to the field, and badges', () => {
    app = mount(ColorField, { target: document.body, props: { id: '--fg', label: 'Text', value: '#12', error: 'is not a colour', checks: results.filter((r) => r.fg === '--fg').slice(0, 2), onchange: vi.fn() } });
    flushSync();
    const hex = document.querySelector<HTMLInputElement>('#--fg-hex')!;
    expect(hex.getAttribute('aria-invalid')).toBe('true');
    const err = document.getElementById(hex.getAttribute('aria-describedby')!)!;
    expect(err.getAttribute('role')).toBe('alert');
    expect(err.textContent).toContain('Text is not a colour');
    expect(document.querySelectorAll('.badge')).toHaveLength(2);
  });
});

describe('ContrastBadge', () => {
  const find = (fg: string, bg: string) => results.find((r) => r.fg === fg && r.bg === bg)!;
  it('says pass or fail in words, with the ratio', () => {
    app = mount(ContrastBadge, { target: document.body, props: { result: find('--fg', '--bg') } });
    flushSync();
    expect(document.querySelector('.badge')!.textContent).toMatch(/AAA\s+1\d\.\d\d:1/);
    unmount(app);
    const pale = evaluatePairs({ ...light.variables, '--border': '#ddd8cf' }).find((r) => r.fg === '--border' && r.bg === '--bg')!;
    app = mount(ContrastBadge, { target: document.body, props: { result: pale } });
    flushSync();
    const b = document.querySelector('.badge')!;
    expect(b.textContent).toContain('3:1 fail');
    expect(b.textContent).toContain('1.36:1');
    expect(b.classList.contains('ok')).toBe(false);
  });
  it('handles colours it cannot parse', () => {
    const r = evaluatePairs({ '--fg': 'tomato' }, light.variables).find((x) => x.fg === '--fg' && x.bg === '--bg')!;
    app = mount(ContrastBadge, { target: document.body, props: { result: r } });
    flushSync();
    expect(document.querySelector('.badge')!.textContent).toContain('n/a');
  });
});

describe('FontField', () => {
  it('selects a preset and reports it', () => {
    const onchange = vi.fn();
    app = mount(FontField, { target: document.body, props: { id: '--font-ui', label: 'Interface font', value: light.variables['--font-ui'], onchange } });
    flushSync();
    const sel = document.querySelector<HTMLSelectElement>('select')!;
    expect(sel.labels![0].textContent).toContain('Interface font');
    expect(document.querySelector('input[type=text]')).toBeNull();
    sel.value = "Georgia, 'Times New Roman', serif";
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    expect(onchange).toHaveBeenCalledWith("Georgia, 'Times New Roman', serif");
  });
  it('a stack that is not a preset opens the custom field; choosing Custom reveals it too', () => {
    const onchange = vi.fn();
    app = mount(FontField, { target: document.body, props: { id: '--font-ui', label: 'UI', value: 'Menlo, monospace', error: 'contains the character ";"', onchange } });
    flushSync();
    const inp = document.querySelector<HTMLInputElement>('input[type=text]')!;
    expect(inp.value).toBe('Menlo, monospace');
    expect(inp.getAttribute('aria-invalid')).toBe('true');
    expect(document.querySelector('[role=alert]')!.textContent).toContain('UI contains');
    type(inp, 'Merriweather, serif');
    expect(onchange).toHaveBeenCalledWith('Merriweather, serif');
  });
  it('Custom stack... on a preset shows the field without changing the value', () => {
    const onchange = vi.fn();
    app = mount(FontField, { target: document.body, props: { id: '--font-ui', label: 'UI', value: light.variables['--font-ui'], onchange } });
    flushSync();
    const sel = document.querySelector<HTMLSelectElement>('select')!;
    sel.value = '__custom';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(document.querySelector('input[type=text]')).not.toBeNull();
    expect(onchange).not.toHaveBeenCalled();
  });
});

describe('NumberField', () => {
  const mountNum = (props: Record<string, unknown>) => {
    const onchange = vi.fn();
    app = mount(NumberField, { target: document.body, props: { id: '--radius', label: 'Corner radius', value: '4px', onchange, ...props } });
    flushSync();
    return onchange;
  };
  const num = () => document.querySelector<HTMLInputElement>('#--radius-num')!;
  const rng = () => document.querySelector<HTMLInputElement>('input[type=range]')!;

  it('has a labelled number field and a slider showing the same value, with the unit outside the field', () => {
    mountNum({});
    expect(num().labels![0].textContent).toContain('Corner radius');
    expect(num().value).toBe('4');
    expect(rng().value).toBe('4');
    expect([rng().min, rng().max, rng().step]).toEqual(['0', '24', '1']);
    expect(rng().getAttribute('aria-label')).toBe('Corner radius slider');
    expect(document.querySelector('.unit')!.textContent).toBe('px');
  });
  it('typing a number reports it with its unit; a unitless variable reports a plain number', () => {
    const onchange = mountNum({});
    type(num(), '12');
    expect(onchange).toHaveBeenLastCalledWith('12px');
    unmount(app!); document.body.innerHTML = '';
    const o2 = mountNum({ id: '--density', label: 'Density', value: '1' });
    type(document.querySelector<HTMLInputElement>('#--density-num')!, '1.25');
    expect(o2).toHaveBeenLastCalledWith('1.25');
    expect(document.querySelector('.unit')).toBeNull();
  });
  it('the slider reports a formatted value without floating point noise', () => {
    const onchange = mountNum({ id: '--density', label: 'Density', value: '1' });
    const r = rng();
    r.value = '1.15';
    r.dispatchEvent(new Event('input', { bubbles: true }));
    expect(onchange).toHaveBeenCalledWith('1.15');
  });
  it('passes non-numbers through as typed so the error can explain them, and links the error to the field', () => {
    const onchange = mountNum({ error: 'must be a number', value: '4px' });
    type(num(), 'calc(2px)');
    expect(onchange).toHaveBeenLastCalledWith('calc(2px)');
    type(num(), '');
    expect(onchange).toHaveBeenLastCalledWith('');
    expect(num().getAttribute('aria-invalid')).toBe('true');
    expect(document.getElementById(num().getAttribute('aria-describedby')!)!.getAttribute('role')).toBe('alert');
  });
  it('clamps the slider for an out-of-range or unparseable value without touching the text', () => {
    mountNum({ value: '40px' });
    expect(rng().value).toBe('24');
    expect(num().value).toBe('40');
    unmount(app!); document.body.innerHTML = '';
    mountNum({ value: 'oops' });
    expect(rng().value).toBe('0');
    expect(num().value).toBe('oops');
  });
  it('shows a value in rem as written', () => {
    mountNum({ value: '0.5rem' });
    expect(num().value).toBe('0.5rem');
    expect(rng().value).toBe('8');
  });
});

describe('PaletteSuggest', () => {
  const props = (over: Record<string, unknown> = {}) => ({ bg: light.variables['--bg'], fg: light.variables['--fg'], surface: light.variables['--surface'], accent: '#ffea00', onapply: vi.fn(), ...over });
  const hex = () => document.querySelector<HTMLInputElement>('input[aria-label="Accent colour"]')!;
  const apply = () => [...document.querySelectorAll('button')].find((b) => b.textContent === 'Apply to draft') as HTMLButtonElement;

  it('starts from the current accent, shows the derived colours for review, and applies nothing until asked', () => {
    const p = props();
    app = mount(PaletteSuggest, { target: document.body, props: p });
    flushSync();
    expect(hex().value).toBe('#ffea00');
    expect([...document.querySelectorAll('[data-suggest]')].map((e) => e.getAttribute('data-suggest'))).toEqual(['--accent', '--accent-soft', '--m-character']);
    expect(document.querySelector('[role=status]')!.textContent).toContain('adjusted');
    expect(p.onapply).not.toHaveBeenCalled();
  });
  it('Apply sends the three variables, all passing AA on the page', () => {
    const p = props();
    app = mount(PaletteSuggest, { target: document.body, props: p });
    flushSync();
    apply().click();
    const sent = p.onapply.mock.calls[0][0] as Record<string, string>;
    expect(Object.keys(sent).sort()).toEqual(['--accent', '--accent-soft', '--m-character']);
    expect(evaluatePairs({ ...light.variables, ...sent }).filter((r) => !r.pass)).toEqual([]);
  });
  it('typing a new colour updates the suggestion; an unreadable colour shows a message and hides Apply', () => {
    app = mount(PaletteSuggest, { target: document.body, props: props({ accent: '#7a4fd6' }) });
    flushSync();
    expect(document.querySelector('[role=status]')!.textContent).toContain('already meets');
    type(hex(), '#2a9d8f');
    expect(document.querySelector('[data-suggest="--accent"] code')!.textContent).toMatch(/^#[0-9a-f]{6}$/);
    type(hex(), 'tomato');
    expect(document.querySelector('[role=alert]')!.textContent).toContain('hex');
    expect(hex().getAttribute('aria-invalid')).toBe('true');
    expect(apply()).toBeUndefined();
  });
  it('explains when the page colours themselves are unreadable', () => {
    app = mount(PaletteSuggest, { target: document.body, props: props({ bg: 'tomato' }) });
    flushSync();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Fix the page');
    expect(apply()).toBeUndefined();
  });
  it('the swatch picker is a convenience for the same field', () => {
    app = mount(PaletteSuggest, { target: document.body, props: props({ accent: '#7a4fd6' }) });
    flushSync();
    const sw = document.querySelector<HTMLInputElement>('input[type=color]')!;
    sw.value = '#336699';
    sw.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(hex().value).toBe('#336699');
  });
});

describe('ThemeEditor', () => {
  it('renders every variable once and routes edits', () => {
    const onedit = vi.fn();
    const draft = draftOf(light);
    app = mount(ThemeEditor, { target: document.body, props: { draft, errors: {}, results, onedit } });
    flushSync();
    expect(document.querySelectorAll('[data-var]')).toHaveLength(VARIABLE_NAMES.length);
    expect(VARIABLE_NAMES).toHaveLength(22);
    expect(document.querySelectorAll('input[type=range]')).toHaveLength(5); // radius, density, two sizes, line height
    type(document.querySelector<HTMLInputElement>('#--accent-hex')!, '#000000');
    expect(onedit).toHaveBeenCalledWith('--accent', '#000000');
    const sel = document.querySelector<HTMLSelectElement>('#--font-prose-sel')!;
    sel.value = "Charter, 'Bitstream Charter', Georgia, serif";
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    expect(onedit).toHaveBeenCalledWith('--font-prose', "Charter, 'Bitstream Charter', Georgia, serif");
  });
  it('opens a group that has an invalid value and counts it', () => {
    const draft = draftOf(light);
    draft.variables['--spell'] = '#1';
    app = mount(ThemeEditor, { target: document.body, props: { draft, errors: draftErrors(draft), results, onedit: vi.fn() } });
    flushSync();
    const feedback = [...document.querySelectorAll('details')].find((d) => d.textContent!.includes('Feedback'))!;
    expect(feedback.open).toBe(true);
    expect(feedback.querySelector('summary')!.textContent).toContain('1 invalid');
  });
});
