/**
 * Mention matcher (IDEA.md 4.6). A pure TypeScript port of the Rust scanner in
 * src-tauri/src/mentions/mod.rs; keep the two in step. Parity is enforced by
 * src/lib/mentions-parity.json, which both test suites load.
 *
 * Semantics (same as Rust):
 *  - text is split into words with Unicode word boundaries (Intl.Segmenter here,
 *    UAX #29 in Rust); aliases are split the same way and compared token by token
 *  - tokens compare case-insensitively unless the alias is case sensitive;
 *    curly apostrophes (U+2019, U+02BC) equal "'"
 *  - the last token may carry a possessive ("Mira's", "Mira’s"); the match then
 *    ends at the stem. The plural possessive "Williams'" already works because a
 *    trailing apostrophe is outside the word
 *  - text between tokens must equal the alias's (whitespace runs collapse to one
 *    space, newlines are kept) so names never match across paragraphs
 *  - one left-to-right pass; at each position the longest alias wins (most
 *    words, then furthest end) and the scan resumes after it
 *  - ambiguous aliases are never attributed to an entry. They are reported
 *    separately (`ambiguous`), and the editor draws them in a distinct style.
 */

export interface AliasDef {
  entryId: string;
  alias: string;
  caseSensitive: boolean;
  ambiguous: boolean;
}

/** One match in the scanned string. Indices are UTF-16 code-unit offsets. */
export interface Match {
  start: number;
  end: number;
  /** Entries credited with this match (deduplicated, never empty when `ambiguous` is false). */
  entryIds: string[];
  /** True when only ambiguous aliases matched here. */
  ambiguous: boolean;
  /** For ambiguous matches: every entry that shares the alias. */
  candidates: string[];
  /** Lowercased alias text of the first ambiguous winner, else null. */
  aliasKey: string | null;
}

export interface ScanSummary {
  entries: { entryId: string; mentionCount: number; firstOffset: number }[];
  ambiguous: { alias: string; count: number; candidates: string[] }[];
}

interface Pattern {
  entryId: string;
  tokens: string[];
  gaps: string[];
  caseSensitive: boolean;
  ambiguous: boolean;
  key: string;
}

interface Tok { start: number; end: number; word: string }

const segmenter = new Intl.Segmenter('en', { granularity: 'word' });

function tokenize(text: string): Tok[] {
  const out: Tok[] = [];
  for (const s of segmenter.segment(text)) {
    if (s.isWordLike) out.push({ start: s.index, end: s.index + s.segment.length, word: s.segment });
  }
  return out;
}

const normToken = (t: string, cs: boolean) => {
  const s = t.replace(/[’ʼ]/g, "'");
  return cs ? s : s.toLowerCase();
};

/** Collapses runs of non-newline whitespace to one space; newlines survive. */
function collapseGap(s: string): string {
  let out = '';
  let inWs = false;
  for (const c of s) {
    if (c !== '\n' && /\s/u.test(c)) {
      if (!inWs) out += ' ';
      inWs = true;
    } else {
      inWs = false;
      out += c;
    }
  }
  return out;
}

/** "Mira's" -> "Mira"; null when the word isn't possessive. */
function possessiveStem(w: string): string | null {
  const m = /^(.+)['’ʼ][sS]$/u.exec(w);
  return m ? m[1] : null;
}

function buildPattern(def: AliasDef): Pattern | null {
  const alias = def.alias.trim();
  const toks = tokenize(alias);
  if (toks.length === 0) return null;
  const gaps: string[] = [];
  for (let i = 1; i < toks.length; i++) gaps.push(collapseGap(alias.slice(toks[i - 1].end, toks[i].start)));
  return {
    entryId: def.entryId,
    tokens: toks.map((t) => normToken(t.word, def.caseSensitive)),
    gaps,
    caseSensitive: def.caseSensitive,
    ambiguous: def.ambiguous,
    key: collapseGap(normToken(alias, false))
  };
}

export class Matcher {
  /** Keyed by the lowercased, apostrophe-normalised first token. */
  private index = new Map<string, Pattern[]>();

  constructor(aliases: readonly AliasDef[]) {
    for (const def of aliases) {
      const p = buildPattern(def);
      if (!p) continue;
      const k = p.tokens[0].toLowerCase();
      const list = this.index.get(k);
      if (list) list.push(p);
      else this.index.set(k, [p]);
    }
  }

  get isEmpty() {
    return this.index.size === 0;
  }

  private static matchAt(p: Pattern, toks: Tok[], i: number, text: string): number | null {
    const n = p.tokens.length;
    if (i + n > toks.length) return null;
    let end = 0;
    for (let k = 0; k < n; k++) {
      const t = toks[i + k];
      if (k > 0) {
        const prev = toks[i + k - 1];
        if (collapseGap(text.slice(prev.end, t.start)) !== p.gaps[k - 1]) return null;
      }
      if (normToken(t.word, p.caseSensitive) === p.tokens[k]) {
        end = t.end;
      } else if (k === n - 1) {
        const stem = possessiveStem(t.word);
        if (stem !== null && normToken(stem, p.caseSensitive) === p.tokens[k]) end = t.start + stem.length;
        else return null;
      } else {
        return null;
      }
    }
    return end;
  }

  /** All non-overlapping matches in `text`, left to right. */
  scan(text: string): Match[] {
    if (this.index.size === 0 || text === '') return [];
    const toks = tokenize(text);
    const matches: Match[] = [];
    let i = 0;
    while (i < toks.length) {
      const { start, word } = toks[i];
      const keys = [normToken(word, false)];
      const stem = possessiveStem(word);
      if (stem !== null) keys.push(normToken(stem, false));
      let best: [number, number] | null = null;
      let bestEnd = 0;
      let winners: Pattern[] = [];
      for (const key of keys) {
        const ps = this.index.get(key);
        if (!ps) continue;
        for (const p of ps) {
          const end = Matcher.matchAt(p, toks, i, text);
          if (end === null) continue;
          const score: [number, number] = [p.tokens.length, end];
          const cmp = best === null ? 1 : score[0] !== best[0] ? score[0] - best[0] : score[1] - best[1];
          if (cmp < 0) continue;
          if (cmp === 0) winners.push(p);
          else {
            best = score;
            bestEnd = end;
            winners = [p];
          }
        }
      }
      if (best === null) {
        i += 1;
        continue;
      }
      const entryIds: string[] = [];
      for (const p of winners) if (!p.ambiguous && !entryIds.includes(p.entryId)) entryIds.push(p.entryId);
      const amb = winners.some((p) => p.ambiguous);
      matches.push({
        start,
        end: bestEnd,
        entryIds,
        ambiguous: amb,
        candidates: amb ? [...new Set(winners.map((p) => p.entryId))].sort() : [],
        aliasKey: amb ? winners.find((p) => p.ambiguous)!.key : null
      });
      i += best[0];
    }
    return matches;
  }

  /** Same shape as the Rust `ScanResult`; used for parity tests. Offsets count code points. */
  summarize(text: string): ScanSummary {
    const counts = new Map<string, { count: number; first: number }>();
    const amb = new Map<string, { count: number; candidates: Set<string> }>();
    for (const m of this.scan(text)) {
      for (const id of m.entryIds) {
        const e = counts.get(id);
        if (e) e.count++;
        else counts.set(id, { count: 1, first: [...text.slice(0, m.start)].length });
      }
      if (m.aliasKey !== null) {
        const a = amb.get(m.aliasKey) ?? { count: 0, candidates: new Set<string>() };
        a.count++;
        m.candidates.forEach((c) => a.candidates.add(c));
        amb.set(m.aliasKey, a);
      }
    }
    const cmp = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
    return {
      entries: [...counts]
        .map(([entryId, v]) => ({ entryId, mentionCount: v.count, firstOffset: v.first }))
        .sort((a, b) => a.firstOffset - b.firstOffset || cmp(a.entryId, b.entryId)),
      ambiguous: [...amb]
        .map(([alias, v]) => ({ alias, count: v.count, candidates: [...v.candidates].sort() }))
        .sort((a, b) => cmp(a.alias, b.alias))
    };
  }
}
