import type { ProposedChapter, TipTapDoc, TipTapNode } from '$lib/types';

export function textOf(n: TipTapNode): string {
  if (n.type === 'text') return n.text ?? '';
  const inner = (n.content ?? []).map(textOf).join(n.type === 'bulletList' ? ' ' : '');
  return inner;
}

export function wordCount(doc: TipTapDoc): number {
  return doc.content.map(textOf).join(' ').split(/\s+/).filter(Boolean).length;
}

const isEmptyPara = (n: TipTapNode) => n.type === 'paragraph' && !(n.content?.length);

function withBlocks(c: ProposedChapter, blocks: TipTapNode[]): TipTapDoc {
  return { type: 'doc', content: blocks.length ? blocks : [{ type: 'paragraph' }] };
}

/** Appends chapter `b`'s content to `a` (keeping a's heading). */
export function mergeChapters(a: ProposedChapter, b: ProposedChapter): ProposedChapter {
  const blocks = [...a.content.content.filter((n) => !isEmptyPara(n)), ...b.content.content.filter((n) => !isEmptyPara(n))];
  const content = withBlocks(a, blocks);
  return { ...a, content, word_count: wordCount(content), needs_review: a.needs_review };
}

/** Splits at block index `i`: blocks [0,i) stay, blocks [i,..) start a new chapter. */
export function splitChapter(c: ProposedChapter, i: number): [ProposedChapter, ProposedChapter] {
  const blocks = c.content.content;
  const first = withBlocks(c, blocks.slice(0, i));
  const rest = blocks.slice(i);
  // If the split point is a heading, use its text as the new title and drop it from the body.
  const head = rest[0]?.type === 'heading' ? rest[0] : null;
  const second = withBlocks(c, head ? rest.slice(1) : rest);
  return [
    { ...c, content: first, word_count: wordCount(first) },
    {
      kind: 'chapter', number_label: null, title: head ? textOf(head) : '', confidence: 0.5, needs_review: true,
      content: second, word_count: wordCount(second)
    }
  ];
}
