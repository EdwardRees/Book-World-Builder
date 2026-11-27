import { describe, expect, it } from 'vitest';
import parity from './value-parity.json';
import { BUILTIN_THEMES, VARIABLE_NAMES } from './index';
import { evaluatePairs } from './contrast';
import { checkValue, validateColor, validateFont, validateName, validateVariable } from './validate';
import { FONT_PRESETS, GROUPS, LABELS, completeVariables, copyName, draftErrors, draftOf, previewVariables, sameDraft } from './editor';

const light = BUILTIN_THEMES[0];

describe('checkValue (mirror of the Rust loader)', () => {
  it('agrees with the shared fixture the Rust tests also read', () => {
    for (const v of parity.ok) expect(checkValue(v), `accept ${JSON.stringify(v)}`).toBeNull();
    for (const v of parity.bad) expect(checkValue(v), `reject ${JSON.stringify(v)}`).not.toBeNull();
  });
  it('names the problem', () => {
    expect(checkValue('red;')).toContain('";"');
    expect(checkValue('url(x)')).toContain('url(');
    expect(checkValue('')).toContain('1 to 200');
    expect(checkValue('calc(1px')).toContain('parentheses');
  });
  it('accepts every built-in value', () => {
    for (const t of BUILTIN_THEMES) for (const v of Object.values(t.variables)) expect(checkValue(v)).toBeNull();
  });
});

describe('themes saved before --divider existed', () => {
  const old = { id: 'old', name: 'Old', variables: { '--bg': '#101010', '--border': '#445566' } };
  it('keep drawing lines with their own border colour, in the editor and when applied', () => {
    expect(completeVariables(old)['--divider']).toBe('#445566');
    expect(completeVariables({ variables: { '--bg': '#101010' } })['--divider']).toBe(light.variables['--divider']);
    expect(completeVariables({ variables: { '--divider': '#111111', '--border': '#445566' } })['--divider']).toBe('#111111');
  });
  it('--divider is in the colour list, labelled, and validated as a colour', () => {
    expect(GROUPS.flatMap((g) => g.vars)).toContain('--divider');
    expect(LABELS['--divider']).toBeTruthy();
    expect(validateVariable('--divider', '#ddd8cf')).toBeNull();
    expect(validateVariable('--divider', 'tomato')).toContain('not a colour');
  });
});

describe('field validation', () => {
  it('colours must parse', () => {
    expect(validateColor('#fbfaf7')).toBeNull();
    expect(validateColor('rgb(10 10 10 / 90%)')).toBeNull();
    expect(validateColor('#12')).toContain('not a colour');
    expect(validateColor('zz')).toContain('not a colour');
    expect(validateColor('#fff; background: url(x)')).toContain('not allowed');
    expect(validateColor('')).toContain('1 to 200');
    expect(validateColor('   ')).not.toBeNull();
  });
  it('font stacks reject injection and empty entries', () => {
    expect(validateFont("Georgia, 'Times New Roman', serif")).toBeNull();
    expect(validateFont('Georgia; color: red')).toContain('not allowed');
    expect(validateFont("x, url(f.woff)")).toContain('url(');
    expect(validateFont('Georgia,, serif')).toContain('empty entry');
    expect(validateFont('Georgia, ')).toContain('empty entry'); // a trailing comma is invalid CSS
    expect(validateFont('}')).not.toBeNull();
  });
  it('dispatches on the variable name', () => {
    expect(validateVariable('--font-ui', 'serif')).toBeNull();
    expect(validateVariable('--bg', 'serif')).not.toBeNull();
  });
  it('names', () => {
    expect(validateName('Sepia')).toBeNull();
    expect(validateName('  ')).not.toBeNull();
    expect(validateName('x'.repeat(61))).toContain('60');
    expect(validateName('a\u0007b')).toContain('control');
  });
  it('presets are all valid stacks', () => {
    for (const p of FONT_PRESETS) expect(validateFont(p.value)).toBeNull();
  });
});

describe('groups and labels', () => {
  it('cover every variable exactly once', () => {
    const grouped = GROUPS.flatMap((g) => g.vars);
    expect([...grouped].sort()).toEqual([...VARIABLE_NAMES].sort());
    for (const n of VARIABLE_NAMES) expect(LABELS[n], n).toBeTruthy();
  });
});

describe('drafts', () => {
  it('draftOf completes missing variables from Light and compares by value', () => {
    const d = draftOf({ id: 'x', name: 'X', variables: { '--bg': '#000' } });
    expect(d.variables['--bg']).toBe('#000');
    expect(d.variables['--fg']).toBe(light.variables['--fg']);
    expect(Object.keys(d.variables).sort()).toEqual([...VARIABLE_NAMES].sort());
    expect(sameDraft(d, { name: 'X', variables: { ...d.variables } })).toBe(true);
    expect(sameDraft(d, { name: 'Y', variables: d.variables })).toBe(false);
    expect(sameDraft(d, { name: 'X', variables: { ...d.variables, '--fg': '#111' } })).toBe(false);
  });
  it('completeVariables fills from Light', () => {
    expect(completeVariables({ variables: {} })).toEqual(light.variables);
  });
  it('every built-in theme passes the editor validators and has parseable contrast pairs', () => {
    for (const t of BUILTIN_THEMES) {
      expect(draftErrors(draftOf(t)), t.id).toEqual({});
      expect(evaluatePairs(t.variables).filter((r) => r.grade === 'unknown'), t.id).toEqual([]);
    }
  });
  it('bad values are reported by variable', () => {
    expect(draftErrors(draftOf(light))).toEqual({});
    const d = draftOf(light);
    d.variables['--bg'] = '#12';
    d.variables['--font-ui'] = 'a; b';
    expect(Object.keys(draftErrors(d)).sort()).toEqual(['--bg', '--font-ui']);
  });
  it('previewVariables never passes invalid values on', () => {
    const d = draftOf(light);
    d.variables['--bg'] = '#12';
    d.variables['--fg'] = ' #010203 ';
    d.variables['--font-prose'] = 'x; y: z';
    const p = previewVariables(d);
    expect(p['--bg']).toBe(light.variables['--bg']);
    expect(p['--fg']).toBe('#010203');
    expect(p['--font-prose']).toBe(light.variables['--font-prose']);
  });
  it('copyName avoids collisions', () => {
    expect(copyName('Sepia', [])).toBe('Sepia copy');
    expect(copyName('Sepia', ['Sepia copy'])).toBe('Sepia copy 2');
    expect(copyName('Sepia copy', ['sepia copy', 'Sepia copy 2'])).toBe('Sepia copy 3');
    expect(copyName('x'.repeat(60), []).length).toBeLessThanOrEqual(60);
  });
});
