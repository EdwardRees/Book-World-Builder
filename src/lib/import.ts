import type { ImportCounts, ImportFlag, ProposedChapter, TipTapDoc, TipTapNode } from '$lib/types';

/** A proposed chapter plus the author's choice to bring it in. Skippable items (contents, copyright) start out left out. */
export type ReviewChapter = ProposedChapter & { include: boolean };

export function toReview(c: ProposedChapter): ReviewChapter {
  return { ...c, include: !c.suggest_skip };
}

export function textOf(n: TipTapNode): string {
  if (n.type === 'text') return n.text ?? '';
  const inner = (n.content ?? []).map(textOf).join(n.type === 'bulletList' || n.type === 'orderedList' ? ' ' : '');
  return inner;
}

export function wordCount(doc: TipTapDoc): number {
  return doc.content.map(textOf).join(' ').split(/\s+/).filter(Boolean).length;
}

const isEmptyPara = (n: TipTapNode) => n.type === 'paragraph' && !(n.content?.length);

function withBlocks(blocks: TipTapNode[]): TipTapDoc {
  return { type: 'doc', content: blocks.length ? blocks : [{ type: 'paragraph' }] };
}

export const noCounts = (): ImportCounts => ({ tables: 0, notes: 0, images: 0, images_missing_alt: 0, images_skipped: 0, comments: 0, blank_breaks: 0 });

/** Images (and those without alt text) in a document, counted the way the export alt-text gate counts them: scene-break ornaments do not count. */
export function imageCounts(doc: TipTapDoc): { images: number; missingAlt: number } {
  let images = 0;
  let missingAlt = 0;
  const walk = (n: TipTapNode) => {
    if (n.type === 'image') {
      images++;
      if (!String(n.attrs?.alt ?? '').trim()) missingAlt++;
    }
    n.content?.forEach(walk);
  };
  doc.content.forEach(walk);
  return { images, missingAlt };
}

const LENGTH_CODES = new Set(['short', 'long', 'empty']);
/** Length findings describe the text as detected; after a merge or split they would be stale. */
const keepFlags = (flags: ImportFlag[]) => flags.filter((f) => !LENGTH_CODES.has(f.code));

function joinNotes(a: TipTapDoc | null, b: TipTapDoc | null): TipTapDoc | null {
  if (!a) return b;
  if (!b) return a;
  return { type: 'doc', content: [...a.content, ...b.content] };
}

/** Appends chapter `b`'s content to `a` (keeping a's heading). Counts, notes and the include choice come along. */
export function mergeChapters(a: ReviewChapter, b: ReviewChapter): ReviewChapter {
  const blocks = [...a.content.content.filter((n) => !isEmptyPara(n)), ...b.content.content.filter((n) => !isEmptyPara(n))];
  const content = withBlocks(blocks);
  const counts = noCounts();
  for (const k of Object.keys(counts) as (keyof ImportCounts)[]) counts[k] = (a.counts?.[k] ?? 0) + (b.counts?.[k] ?? 0);
  return {
    ...a, content, word_count: wordCount(content), needs_review: a.needs_review,
    notes: joinNotes(a.notes ?? null, b.notes ?? null), counts,
    flags: keepFlags(a.flags ?? []), suggest_skip: a.suggest_skip && b.suggest_skip,
    include: a.include || b.include
  };
}

/**
 * Splits at block index `i`: blocks [0,i) stay, blocks [i,..) start a new chapter.
 * Picture counts are recounted for both halves; table, note and comment counts cannot be apportioned
 * and stay with the first half.
 */
export function splitChapter(c: ReviewChapter, i: number): [ReviewChapter, ReviewChapter] {
  const blocks = c.content.content;
  const first = withBlocks(blocks.slice(0, i));
  const rest = blocks.slice(i);
  // If the split point is a heading, use its text as the new title and drop it from the body.
  const head = rest[0]?.type === 'heading' ? rest[0] : null;
  const second = withBlocks(head ? rest.slice(1) : rest);
  const a = imageCounts(first);
  const b = imageCounts(second);
  const base = c.counts ?? noCounts();
  return [
    {
      ...c, content: first, word_count: wordCount(first), flags: keepFlags(c.flags ?? []),
      counts: { ...base, images: a.images, images_missing_alt: a.missingAlt }
    },
    {
      kind: 'chapter', number_label: null, title: head ? textOf(head) : '', confidence: 0.5, needs_review: true,
      content: second, word_count: wordCount(second), reason: 'Manual split', flags: [], suggest_skip: false,
      counts: { ...noCounts(), images: b.images, images_missing_alt: b.missingAlt }, notes: null, include: true
    }
  ];
}

/** Items the author should look at: low confidence or a length finding. A suggested skip is information, not a problem. */
export function needsCheck(c: ProposedChapter): boolean {
  return c.needs_review || (c.flags ?? []).some((f) => f.code !== 'skip');
}

export interface ImportSummary { included: number; words: number; tables: number; notes: number; comments: number; images: number; missingAlt: number; skippedImages: number; check: number }

/** Totals over the items that will be imported. */
export function summarize(chapters: ReviewChapter[]): ImportSummary {
  const s: ImportSummary = { included: 0, words: 0, tables: 0, notes: 0, comments: 0, images: 0, missingAlt: 0, skippedImages: 0, check: 0 };
  for (const c of chapters) {
    if (!c.include) continue;
    s.included++;
    s.words += wordCount(c.content);
    s.tables += c.counts?.tables ?? 0;
    s.notes += c.counts?.notes ?? 0;
    s.comments += c.counts?.comments ?? 0;
    s.skippedImages += c.counts?.images_skipped ?? 0;
    const im = imageCounts(c.content);
    s.images += im.images;
    s.missingAlt += im.missingAlt;
    if (needsCheck(c)) s.check++;
  }
  return s;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Short, plain statements about what an item contains, for its row on the review screen. */
export function describeCounts(c: ProposedChapter): string[] {
  const n = c.counts ?? noCounts();
  const im = imageCounts(c.content);
  const out: string[] = [];
  if (im.images) out.push(`${plural(im.images, 'image')}${im.missingAlt ? `, ${im.missingAlt} without alt text` : ''}`);
  if (n.images_skipped) out.push(`${plural(n.images_skipped, 'image')} not imported`);
  if (n.tables) out.push(`${plural(n.tables, 'table')} (rows kept as lines with |)`);
  if (n.notes) out.push(`${plural(n.notes, 'footnote/endnote', 'footnotes/endnotes')} (listed under Notes at the end)`);
  if (n.comments) out.push(`${plural(n.comments, 'comment')} (in the chapter's author notes)`);
  if (n.blank_breaks) out.push(`${plural(n.blank_breaks, 'blank-line scene break')}`);
  return out;
}

/** A one-line label for a block in the "Show text / split" list. */
export function blockLabel(b: TipTapNode): string {
  if (b.type === 'sceneBreak') return '* * *';
  if (b.type === 'image') return `[Image${String(b.attrs?.alt ?? '').trim() ? `: ${String(b.attrs?.alt).trim()}` : ', no alt text'}]`;
  return textOf(b).slice(0, 140) || '(empty)';
}
