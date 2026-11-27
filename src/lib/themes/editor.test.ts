import { describe, expect, it } from 'vitest';
import parity from './value-parity.json';
import { BUILTIN_THEMES, VARIABLE_NAMES } from './index';
import { evaluatePairs } from './contrast';
import { SCALARS, checkValue, formatScalar, isFontVariable, scalarNumber, validateColor, validateFont, validateName, validateScalar, validateVariable } from './validate';
import { FONT_PRESETS, GROUPS, HINTS, LABELS, completeVariables, copyName, draftErrors, draftOf, previewVariables, sameDraft } from './editor';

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

describe('scalar variables (radius, density, text sizes, line height)', () => {
  it('agree with the shared fixture the Rust tests also read, case by case', () => {
    expect(Object.keys(parity.scalars).sort()).toEqual(Object.keys(SCALARS).sort());
    for (const [name, c] of Object.entries(parity.scalars)) {
      for (const v of c.ok) expect(validateScalar(name, v), `${name} accept ${JSON.stringify(v)}`).toBeNull();
      for (const v of c.bad) expect(validateScalar(name, v), `${name} reject ${JSON.stringify(v)}`).not.toBeNull();
    }
  });
  it('bounds are inclusive and the message names the range', () => {
    for (const [name, s] of Object.entries(SCALARS)) {
      expect(validateScalar(name, formatScalar(name, s.min))).toBeNull();
      expect(validateScalar(name, formatScalar(name, s.max))).toBeNull();
      const e = validateScalar(name, formatScalar(name, s.max + 1))!;
      expect(e).toContain(String(s.min));
      expect(e).toContain(String(s.max));
    }
  });
  it('the --font-size-* variables are scalars, not font stacks', () => {
    expect(isFontVariable('--font-size-base')).toBe(false);
    expect(isFontVariable('--font-size-ui')).toBe(false);
    expect(isFontVariable('--font-ui')).toBe(true);
    expect(validateVariable('--font-size-ui', 'Georgia, serif')).not.toBeNull();
  });
  it('rem radii count 16px each', () => {
    expect(scalarNumber('--radius', '0.5rem')).toBe(8);
    expect(validateScalar('--radius', '1.5rem')).toBeNull();
    expect(validateScalar('--radius', '1.6rem')).not.toBeNull();
    expect(scalarNumber('--density', '1rem')).toBeNull();
  });
  it('injection attempts are refused with the general message first', () => {
    for (const bad of ['4px; background: url(x)', 'url(x)', 'calc(2px)', 'var(--x)', '4px /* c */']) {
      for (const name of Object.keys(SCALARS)) expect(validateVariable(name, bad), `${name} ${bad}`).not.toBeNull();
    }
    expect(validateScalar('--radius', 'calc(2px')).toContain('parentheses');
  });
  it('formatScalar adds the unit and tidies floating point', () => {
    expect(formatScalar('--radius', 4)).toBe('4px');
    expect(formatScalar('--density', 1.0500000000000003)).toBe('1.05');
    expect(formatScalar('--line-height', 1.7)).toBe('1.7');
    expect(formatScalar('--font-size-base', 17.25)).toBe('17.25px');
  });
  it('are labelled, explained, grouped and defaulted in every built-in', () => {
    for (const n of Object.keys(SCALARS)) {
      expect(LABELS[n]).toBeTruthy();
      expect(HINTS[n]).toBeTruthy();
      expect(GROUPS.some((g) => g.vars.includes(n))).toBe(true);
    }
    for (const t of BUILTIN_THEMES) {
      expect([t.variables['--radius'], t.variables['--density'], t.variables['--font-size-base'], t.variables['--font-size-ui'], t.variables['--line-height']]).toEqual(['4px', '1', '16px', '16px', '1.7']);
    }
  });
  it('older themes get the defaults when opened, and previews fall back for invalid sizes', () => {
    const d = draftOf({ id: 'old', name: 'Old', variables: { '--bg': '#000' } });
    expect(d.variables['--radius']).toBe('4px');
    expect(d.variables['--line-height']).toBe('1.7');
    expect(draftErrors(d)).toEqual({});
    d.variables['--radius'] = '40px';
    d.variables['--density'] = '';
    expect(Object.keys(draftErrors(d)).sort()).toEqual(['--density', '--radius']);
    const p = previewVariables(d);
    expect(p['--radius']).toBe('4px');
    expect(p['--density']).toBe('1');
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
