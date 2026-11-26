// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { BUILTIN_THEMES, VARIABLE_NAMES, applyTheme, resolveTheme, type ThemeDef } from './index';

const [light, dark, hc] = BUILTIN_THEMES;
const custom: ThemeDef = { id: 'sepia', name: 'Sepia', variables: { '--bg': '#f4ecd8', '--fg': '#222', '--evil': 'x' } };

describe('built-in themes', () => {
  it('each defines the same, complete variable set', () => {
    expect(VARIABLE_NAMES).toContain('--bg');
    expect(VARIABLE_NAMES).toContain('--m-character');
    expect(VARIABLE_NAMES).toContain('--spell');
    for (const t of [light, dark, hc]) expect(Object.keys(t.variables).sort()).toEqual([...VARIABLE_NAMES].sort());
    expect(BUILTIN_THEMES.map((t) => t.id)).toEqual(['light', 'dark', 'high-contrast']);
  });
});

describe('applyTheme', () => {
  it('sets variables and data-theme on the root', () => {
    const root = document.createElement('div');
    applyTheme(root, dark);
    expect(root.style.getPropertyValue('--bg')).toBe(dark.variables['--bg']);
    expect(root.style.getPropertyValue('--m-place')).toBe(dark.variables['--m-place']);
    expect(root.dataset.theme).toBe('dark');
  });

  it('falls back to Light for missing variables and ignores unknown names', () => {
    const root = document.createElement('div');
    applyTheme(root, custom);
    expect(root.style.getPropertyValue('--bg')).toBe('#f4ecd8');
    expect(root.style.getPropertyValue('--surface')).toBe(light.variables['--surface']);
    expect(root.style.getPropertyValue('--evil')).toBe('');
    expect(root.dataset.theme).toBe('sepia');
  });

  it('switching themes leaves nothing behind from the previous one', () => {
    const root = document.createElement('div');
    applyTheme(root, hc);
    applyTheme(root, custom);
    expect(root.style.getPropertyValue('--accent')).toBe(light.variables['--accent']);
    expect(root.style.getPropertyValue('--border')).toBe(light.variables['--border']);
    applyTheme(root, light);
    for (const n of VARIABLE_NAMES) expect(root.style.getPropertyValue(n)).toBe(light.variables[n]);
  });
});

describe('resolveTheme', () => {
  it('finds by id and falls back to Light', () => {
    const all = [...BUILTIN_THEMES, custom];
    expect(resolveTheme(all, 'sepia')).toBe(custom);
    expect(resolveTheme(all, 'gone').id).toBe('light');
    expect(resolveTheme(all, null).id).toBe('light');
  });
});
