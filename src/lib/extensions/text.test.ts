import { describe, expect, it } from 'vitest';
import { toPlainText } from './text';

const doc = (...content: unknown[]) => JSON.stringify({ type: 'doc', content });
const p = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });

describe('toPlainText', () => {
  it('gives one line per block with offsets that index into the text', () => {
    const r = toPlainText(doc(p('First line.'), { type: 'heading', content: [{ type: 'text', text: 'Title' }] }, { type: 'sceneBreak' }, p('Last.')));
    expect(r.text).toBe('First line.\nTitle\n* * *\nLast.');
    expect(r.blocks.map((b) => [b.kind, r.text.slice(b.start, b.end)])).toEqual([
      ['paragraph', 'First line.'], ['heading', 'Title'], ['scene_break', '* * *'], ['paragraph', 'Last.'],
    ]);
  });

  it('joins marked-up text and keeps hard breaks, skips images, reads lists and quotes', () => {
    const r = toPlainText(doc(
      { type: 'paragraph', content: [{ type: 'text', text: 'a', marks: [{ type: 'bold' }] }, { type: 'text', text: 'b' }, { type: 'hardBreak' }, { type: 'text', text: 'c' }] },
      { type: 'image', attrs: { alt: 'x' } },
      { type: 'bulletList', content: [{ type: 'listItem', content: [p('one')] }, { type: 'listItem', content: [p('two')] }] },
      { type: 'blockquote', content: [p('quoted')] },
    ));
    expect(r.text).toBe('ab\nc\none\ntwo\nquoted');
  });

  it('never throws on bad input', () => {
    for (const bad of ['', 'not json', '{', 'null', '[]', '{"type":"doc"}', null, undefined]) expect(() => toPlainText(bad as never)).not.toThrow();
    expect(toPlainText('nope').text).toBe('');
  });

  it('stops at a sane depth instead of recursing forever', () => {
    let n: unknown = p('deep');
    for (let i = 0; i < 200; i++) n = { type: 'blockquote', content: [n] };
    expect(() => toPlainText(JSON.stringify(n))).not.toThrow();
  });
});
