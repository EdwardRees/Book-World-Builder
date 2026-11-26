/** Search snippets mark matches with U+0001 ... U+0002 (see commands/search.rs). Never render them as HTML. */
export const HIT_START = '\u0001';
export const HIT_END = '\u0002';

export interface SnippetPart { text: string; hit: boolean }

/** Splits a snippet into plain and highlighted runs, safe to render as text. Stray markers are dropped. */
export function snippetParts(snippet: string): SnippetPart[] {
  const parts: SnippetPart[] = [];
  let hit = false;
  let buf = '';
  const push = () => { if (buf) parts.push({ text: buf, hit }); buf = ''; };
  for (const ch of snippet) {
    if (ch === HIT_START) { push(); hit = true; }
    else if (ch === HIT_END) { push(); hit = false; }
    else buf += ch;
  }
  push();
  return parts;
}

/** The snippet with its markers removed. */
export function snippetText(snippet: string): string {
  return snippet.split(HIT_START).join('').split(HIT_END).join('');
}
