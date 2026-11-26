/**
 * Autocorrect protection (IDEA.md 4.12): typography rewrites (smart quotes, dashes, ellipses...)
 * must never alter a glossary term or an entry name/alias such as "D'Arcy" or "Al-Mira".
 *
 * Pure functions; the editor extension (extensions/protectedTypography.ts) feeds them the text of
 * the paragraph being edited.
 */

/** Characters whose case and quote style are ignored when comparing, one char in -> one char out. */
function normChar(c: string): string {
  if (c === '’' || c === '‘' || c === 'ʼ') return "'";
  if (c === '“' || c === '”') return '"';
  const l = c.toLowerCase();
  return l.length === c.length ? l : c; // keep offsets stable for odd casings
}

/** Same length as the input, so offsets in the result are valid offsets in the original. */
export function normalize(s: string): string {
  let out = '';
  for (const c of s) out += normChar(c);
  return out;
}

const isWordChar = (c: string | undefined) => c !== undefined && /[\p{L}\p{N}]/u.test(c);

/**
 * True when the rewrite of text[from, to) overlaps a protected term. `text` is the whole
 * paragraph *including* the character(s) just typed; [from, to) is the span the rule would replace.
 *
 *  1. A complete protected term (whole-word) in the paragraph that touches the span.
 *  2. A term still being typed: a word-initial proper prefix of a term ending at `to`, e.g. the
 *     "D'" of "D'Arcy" when the apostrophe is typed, before the "Arcy" exists.
 */
export function overlapsProtectedTerm(text: string, from: number, to: number, terms: readonly string[]): boolean {
  if (!terms.length || from >= to) return false;
  const hay = normalize(text);
  for (const raw of terms) {
    const term = normalize(raw.trim());
    if (term.length < 2) continue;
    // (1) full occurrences
    for (let i = hay.indexOf(term); i !== -1; i = hay.indexOf(term, i + 1)) {
      const end = i + term.length;
      if (isWordChar(hay[i - 1]) && isWordChar(term[0])) continue;
      if (isWordChar(hay[end]) && isWordChar(term[term.length - 1])) continue;
      if (i < to && end > from) return true;
    }
    // (2) in-progress prefix ending exactly at `to` (and not followed by more word characters)
    if (isWordChar(hay[to])) continue;
    const max = Math.min(term.length - 1, to);
    for (let k = 2; k <= max; k++) {
      const start = to - k;
      if (start < 0) break;
      if (hay.startsWith(term.slice(0, k), start) && !(isWordChar(hay[start - 1]) && isWordChar(term[0]))) return true;
    }
  }
  return false;
}

export interface ProtectSources {
  glossary: readonly { term: string; protect_from_autocorrect: boolean }[];
  aliases: readonly { name: string; alias: string }[];
}

/**
 * Terms worth guarding: glossary terms with protect_from_autocorrect, plus every entry name and alias.
 * Only terms containing something a typography rule could rewrite (punctuation) or that can be
 * adjacent to one matter, but plain words are kept too: it is cheap and keeps the rule simple.
 */
export function buildProtectedTerms(src: ProtectSources): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  const add = (t: string) => {
    const v = t.trim();
    const key = normalize(v);
    if (v.length >= 2 && !seen.has(key)) {
      seen.add(key);
      out.push(v);
    }
  };
  for (const g of src.glossary) if (g.protect_from_autocorrect) add(g.term);
  for (const a of src.aliases) {
    add(a.name);
    add(a.alias);
  }
  return out;
}
