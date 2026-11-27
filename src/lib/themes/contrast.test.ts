import { describe, expect, it } from 'vitest';
import { BUILTIN_THEMES, VARIABLE_NAMES } from './index';
import { PAIRS, contrastRatio, evaluatePairs, luminance, pairsFor, parseColor, textGrade, toHex, uiGrade } from './contrast';

const [light, dark, hc] = BUILTIN_THEMES;
const near = (a: number | null, b: number, d = 0.01) => expect(Math.abs((a ?? 999) - b)).toBeLessThan(d);

describe('parseColor', () => {
  it('reads hex in 3, 4, 6 and 8 digits', () => {
    expect(parseColor('#fff')).toEqual({ r: 255, g: 255, b: 255, a: 1 });
    expect(parseColor('#1d1b18')).toEqual({ r: 29, g: 27, b: 24, a: 1 });
    expect(parseColor('#0008')).toMatchObject({ r: 0, a: 0x88 / 255 });
    expect(parseColor('#00000080')?.a).toBeCloseTo(0.5, 2);
    expect(parseColor('  #ABC ')).toEqual({ r: 170, g: 187, b: 204, a: 1 });
  });
  it('reads rgb() in comma and space syntax, percentages and alpha', () => {
    expect(parseColor('rgb(10, 20, 30)')).toEqual({ r: 10, g: 20, b: 30, a: 1 });
    expect(parseColor('rgb(10 20 30 / 50%)')).toEqual({ r: 10, g: 20, b: 30, a: 0.5 });
    expect(parseColor('rgba(0,0,0,0.25)')?.a).toBe(0.25);
    expect(parseColor('rgb(100% 0% 0%)')).toMatchObject({ r: 255, g: 0, b: 0 });
  });
  it('returns null for anything else', () => {
    for (const bad of ['', '#12', '#12345', '#ggg', 'tomato', 'hsl(0 0% 0%)', 'rgb(1,2)', 'rgb(a,b,c)', 'var(--x)', 'rgb(1 2 3 4 5)', '#fff;']) {
      expect(parseColor(bad), bad).toBeNull();
    }
  });
});

describe('contrast maths (WCAG 2.x)', () => {
  it('matches published reference values', () => {
    near(contrastRatio('#000', '#fff'), 21, 0.001);
    near(contrastRatio('#fff', '#000'), 21, 0.001);
    near(contrastRatio('#fff', '#fff'), 1, 0.001);
    near(contrastRatio('#777777', '#ffffff'), 4.48);
    near(contrastRatio('#767676', '#ffffff'), 4.54);
    near(contrastRatio('#595959', '#ffffff'), 7.0, 0.01);
    near(contrastRatio('#0000ff', '#ffffff'), 8.59);
  });
  it('luminance of white and black', () => {
    expect(luminance({ r: 255, g: 255, b: 255 })).toBeCloseTo(1, 5);
    expect(luminance({ r: 0, g: 0, b: 0 })).toBe(0);
  });
  it('composites translucent foregrounds over the background', () => {
    near(contrastRatio('rgb(0 0 0 / 50%)', '#fff'), contrastRatio('#808080', '#fff') as number, 0.05);
    near(contrastRatio('#00000000', '#ffffff'), 1, 0.001);
  });
  it('is null when a colour cannot be parsed', () => {
    expect(contrastRatio('tomato', '#fff')).toBeNull();
    expect(contrastRatio('#fff', '')).toBeNull();
  });
  it('toHex round trips opaque colours', () => {
    expect(toHex(parseColor('#7a4fd6')!)).toBe('#7a4fd6');
  });
});

describe('grades', () => {
  it('text: AAA from 7, AA from 4.5', () => {
    expect([textGrade(7), textGrade(6.99), textGrade(4.5), textGrade(4.49), textGrade(1)]).toEqual(['AAA', 'AA', 'AA', 'fail', 'fail']);
  });
  it('ui: pass from 3', () => {
    expect([uiGrade(3), uiGrade(2.99), uiGrade(21)]).toEqual(['pass', 'fail', 'pass']);
  });
});

describe('theme pairs', () => {
  it('only refer to real variables', () => {
    for (const p of PAIRS) {
      expect(VARIABLE_NAMES).toContain(p.fg);
      expect(VARIABLE_NAMES).toContain(p.bg);
    }
  });
  it('Light border passes 3:1 on page and on cards', () => {
    const rs = evaluatePairs(light.variables).filter((x) => x.fg === '--border');
    expect(rs.map((x) => x.bg)).toEqual(['--bg', '--surface']);
    for (const r of rs) {
      expect(r.kind).toBe('ui');
      expect(r.ratio!).toBeGreaterThanOrEqual(3);
      expect(r.pass).toBe(true);
    }
    expect(light.variables['--border']).toBe('#8c867c');
  });
  it('every built-in theme passes every checked pair (no exceptions)', () => {
    for (const t of [light, dark, hc]) {
      expect(evaluatePairs(t.variables).filter((r) => !r.pass).map((r) => `${r.fg} on ${r.bg}`), t.id).toEqual([]);
    }
  });
  it('Dark border passes 3:1 on page and cards', () => {
    for (const r of evaluatePairs(dark.variables).filter((x) => x.fg === '--border')) expect(r.ratio!, r.bg).toBeGreaterThanOrEqual(3);
  });
  it('--divider is decorative: never part of a checked pair, and subtle in Light and Dark', () => {
    for (const p of PAIRS) {
      expect(p.fg).not.toBe('--divider');
      expect(p.bg).not.toBe('--divider');
    }
    expect(light.variables['--divider']).toBe('#ddd8cf');
    expect(contrastRatio(light.variables['--divider'], light.variables['--bg'])!).toBeLessThan(3);
    expect(contrastRatio(dark.variables['--divider'], dark.variables['--bg'])!).toBeLessThan(3);
    expect(hc.variables['--divider']).toBe(hc.variables['--border']);
    expect(pairsFor('--divider', evaluatePairs(light.variables))).toEqual([]);
  });
  it('passes body text on every built-in theme', () => {
    for (const t of [light, dark, hc]) {
      const r = evaluatePairs(t.variables).find((x) => x.fg === '--fg' && x.bg === '--bg')!;
      expect(r.pass, t.id).toBe(true);
    }
    expect(evaluatePairs(hc.variables).filter((r) => r.kind === 'text' && !r.pass)).toEqual([]);
  });
  it('reports unknown for colours it cannot parse and uses the fallback for omitted variables', () => {
    const r = evaluatePairs({ '--fg': 'tomato' }, light.variables);
    expect(r.find((x) => x.fg === '--fg' && x.bg === '--bg')!.grade).toBe('unknown');
    expect(r.find((x) => x.fg === '--muted' && x.bg === '--bg')!.ratio).not.toBeNull();
  });
  it('pairsFor picks foreground pairs, or background-only variables fall back to where they are the background', () => {
    const res = evaluatePairs(light.variables);
    expect(pairsFor('--muted', res).map((p) => p.bg)).toEqual(['--bg', '--surface']);
    const surface = pairsFor('--surface', res);
    expect(surface.length).toBeGreaterThan(0);
    expect(surface.every((p) => p.bg === '--surface')).toBe(true);
    expect(pairsFor('--font-ui', res)).toEqual([]);
  });
});
