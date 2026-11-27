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

export const isFontVariable = (name: string) => name.startsWith('--font-');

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
