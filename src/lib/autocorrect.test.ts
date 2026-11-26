import { describe, expect, it } from 'vitest';
import { buildProtectedTerms, normalize, overlapsProtectedTerm } from './autocorrect';

const T = ["D'Arcy", 'Al-Mira', 'Zhar’ok', 'Port Al-Mira'];

describe('overlapsProtectedTerm', () => {
  it('protects an apostrophe while the term is still being typed', () => {
    // typed "D'" : text "D'" , rule would rewrite [1,2)
    expect(overlapsProtectedTerm("D'", 1, 2, T)).toBe(true);
    expect(overlapsProtectedTerm('Hello D’', 7, 8, T)).toBe(true); // curly-typed variant too
    expect(overlapsProtectedTerm("Then D'", 6, 7, T)).toBe(true);
  });

  it('protects a hyphen run inside a completed term', () => {
    expect(overlapsProtectedTerm('See Al--Mira now', 6, 8, ['Al--Mira'])).toBe(true);
    expect(overlapsProtectedTerm('Port Al-', 7, 8, T)).toBe(true);
  });

  it('protects edits inside an existing occurrence, case-insensitively', () => {
    expect(overlapsProtectedTerm("said d'arcy", 6, 7, T)).toBe(true);
    expect(overlapsProtectedTerm("D'Arcy's", 6, 8, T)).toBe(false); // possessive tail is outside the term
    expect(overlapsProtectedTerm("D'Arcy's", 1, 2, T)).toBe(true);
  });

  it('does not block rewrites elsewhere', () => {
    expect(overlapsProtectedTerm('He said "', 8, 9, T)).toBe(false);
    expect(overlapsProtectedTerm("D'Arcy said hello...", 17, 20, T)).toBe(false);
    expect(overlapsProtectedTerm("D'Arcy'", 6, 7, T)).toBe(false); // closing quote after the whole word
    expect(overlapsProtectedTerm("rock'n'roll", 6, 7, T)).toBe(false);
    expect(overlapsProtectedTerm('wait--', 4, 6, T)).toBe(false);
  });

  it('requires word boundaries around full matches', () => {
    expect(overlapsProtectedTerm("xD'Arcy", 2, 3, T)).toBe(false);
    expect(overlapsProtectedTerm("D'Arcyx", 1, 2, T)).toBe(false);
  });

  it('handles empty input', () => {
    expect(overlapsProtectedTerm("D'", 1, 2, [])).toBe(false);
    expect(overlapsProtectedTerm("D'", 1, 1, T)).toBe(false);
  });
});

describe('buildProtectedTerms / normalize', () => {
  it('uses protected glossary terms and all entry names and aliases, de-duplicated', () => {
    const terms = buildProtectedTerms({
      glossary: [
        { term: "Zhar'ok", protect_from_autocorrect: true },
        { term: 'Flurb', protect_from_autocorrect: false }
      ],
      aliases: [
        { name: 'Mira Vale', alias: 'Mira Vale' },
        { name: 'Mira Vale', alias: "Mira d'Or" },
        { name: 'ZHAR’OK', alias: 'x' }
      ]
    });
    expect(terms).toEqual(["Zhar'ok", 'Mira Vale', "Mira d'Or"]);
  });
  it('normalizes quotes and case without changing length', () => {
    expect(normalize('D’ARCY')).toBe("d'arcy");
    expect(normalize('“x”')).toBe('"x"');
  });
});
