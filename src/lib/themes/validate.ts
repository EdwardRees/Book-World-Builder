/**
 * Client-side mirror of the Rust loader's value checks (`check_value` in commands/themes.rs), used only to
 * give inline messages while typing. Rust re-validates every save and import and is the authority; the two are
 * kept in step by the shared fixture `value-parity.json`, which both test suites read.
 */
import { parseColor } from './contrast';

const ALLOWED = /^[A-Za-z0-9 #%.,()'"\-_/]*$/;
const BANNED = ['url(', 'expression', 'javascript', 'image', '/*', '*/', '//', 'attr(', 'env('];

/** An error message, or null when the value is acceptable to the loader. */
export function checkValue(v: string): string | null {
  if (v.length === 0 || v.length > 200) return 'must be 1 to 200 characters';
  if (!ALLOWED.test(v)) {
    const bad = [...v].find((c) => !/[A-Za-z0-9 #%.,()'"\-_/]/.test(c)) ?? '?';
    return `contains the character ${JSON.stringify(bad)}, which is not allowed`;
  }
  const squashed = v.toLowerCase().replace(/\s+/g, '');
  for (const b of BANNED) if (squashed.includes(b)) return `contains '${b}', which is not allowed`;
  if ((v.match(/\(/g) ?? []).length !== (v.match(/\)/g) ?? []).length) return 'has unbalanced parentheses';
  return null;
}

/** A font-stack variable (`--font-ui`, `--font-prose`); the `--font-size-*` scalars are not font stacks. */
export const isFontVariable = (name: string) => name.startsWith('--font-') && !(name in SCALARS);

/**
 * The non-colour variables and their strict grammar: `digits[.digits]` (at most 3 digits each side) plus one of
 * `units` (`''` = unitless), within `min`..`max` in the canonical unit (px for lengths; rem counts as 16px).
 * Mirrors `SCALARS` in commands/themes.rs; the `scalars` section of value-parity.json keeps them in step.
 */
export interface ScalarSpec { units: string[]; min: number; max: number; step: number }
export const SCALARS: Record<string, ScalarSpec> = {
  '--radius': { units: ['px', 'rem'], min: 0, max: 24, step: 1 },
  '--density': { units: [''], min: 0.8, max: 1.4, step: 0.05 },
  '--font-size-base': { units: ['px'], min: 12, max: 24, step: 1 },
  '--font-size-ui': { units: ['px'], min: 11, max: 20, step: 1 },
  '--line-height': { units: [''], min: 1.2, max: 2.2, step: 0.05 }
};
export const isScalarVariable = (name: string) => name in SCALARS;

const NUMBER = /^(\d{1,3}(?:\.\d{1,3})?)(px|rem)?$/;

/** The value as a number in the canonical unit (px for lengths), or null when it is not of the right shape. */
export function scalarNumber(name: string, value: string): number | null {
  const spec = SCALARS[name];
  const m = spec ? NUMBER.exec(value.trim()) : null;
  if (!spec || !m || !spec.units.includes(m[2] ?? '')) return null;
  return parseFloat(m[1]) * (m[2] === 'rem' ? 16 : 1);
}

/** Validates a scalar variable: loader rules plus the grammar and range above. */
export function validateScalar(name: string, value: string): string | null {
  const v = value.trim();
  const base = checkValue(v);
  if (base) return base;
  const spec = SCALARS[name];
  const n = scalarNumber(name, v);
  if (n === null || n < spec.min || n > spec.max) {
    const what = spec.units[0] === '' ? 'a plain number' : `a number in ${spec.units.join(' or ')}`;
    return `must be ${what} from ${spec.min} to ${spec.max}${spec.units.includes('rem') ? ' (px; or rem at 16px each)' : ''}`;
  }
  return null;
}

/** The text to store for a number the user chose with a slider or number field (`4` becomes `4px` for lengths). */
export function formatScalar(name: string, n: number): string {
  const s = String(Number(n.toFixed(3)));
  return SCALARS[name].units[0] === '' ? s : s + SCALARS[name].units[0];
}

/** Validates a colour value the way the editor accepts it: loader rules plus a parseable `#hex` or `rgb()`. */
export function validateColor(value: string): string | null {
  const v = value.trim();
  const base = checkValue(v);
  if (base) return base;
  if (!parseColor(v)) return 'is not a colour; use a hex value like #1d1b18 or rgb(29 27 24)';
  return null;
}

/** Validates a font stack: loader rules plus at least one family, no empty entries. */
export function validateFont(value: string): string | null {
  const v = value.trim();
  const base = checkValue(v);
  if (base) return base;
  const parts = v.split(',').map((p) => p.trim());
  if (parts.some((p) => p === '')) return 'has an empty entry; separate font names with single commas';
  return null;
}

/** The message for one variable's value, or null. */
export function validateVariable(name: string, value: string): string | null {
  if (isScalarVariable(name)) return validateScalar(name, value);
  return isFontVariable(name) ? validateFont(value) : validateColor(value);
}

/** A theme display name: 1 to 60 characters, no control characters (the loader's rule). */
export function validateName(name: string): string | null {
  const n = name.trim();
  if (!n) return 'Enter a name.';
  if ([...n].length > 60) return 'Use 60 characters or fewer.';
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f-\u009f]/.test(n)) return 'Names cannot contain control characters.';
  return null;
}
