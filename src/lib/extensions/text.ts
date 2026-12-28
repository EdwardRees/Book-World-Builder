/** Plain text from the app's editor JSON, so extensions never depend on the editor's internal document format. */

interface Node { type?: string; text?: string; content?: Node[]; attrs?: Record<string, unknown> }

export interface PlainText {
  text: string;
  /** Where each block starts and ends in `text` (end exclusive). */
  blocks: { start: number; end: number; kind: 'paragraph' | 'heading' | 'scene_break' | 'other' }[];
}

const isNode = (n: unknown): n is Node => typeof n === 'object' && n !== null && !Array.isArray(n);
const kids = (n: Node): Node[] => (Array.isArray(n.content) ? n.content.filter(isNode) : []);

const inline = (n: Node): string => (n.type === 'text' ? (n.text ?? '') : n.type === 'hardBreak' ? '\n' : kids(n).map(inline).join(''));

/** One line per block, blocks separated by a newline. Unparseable content gives empty text rather than an error. */
export function toPlainText(json: string | null | undefined): PlainText {
  let doc: unknown;
  try {
    doc = JSON.parse(json || '{}');
  } catch {
    return { text: '', blocks: [] };
  }
  if (!isNode(doc)) return { text: '', blocks: [] };
  let text = '';
  const blocks: PlainText['blocks'] = [];
  const add = (s: string, kind: PlainText['blocks'][number]['kind']) => {
    if (text) text += '\n';
    const start = text.length;
    text += s;
    blocks.push({ start, end: text.length, kind });
  };
  const walk = (n: Node, depth = 0): void => {
    if (depth > 20) return;
    if (typeof n.text === 'string' && n.type === 'text') return add(n.text, 'other');
    switch (n.type) {
      case 'paragraph': return add(inline(n), 'paragraph');
      case 'heading': return add(inline(n), 'heading');
      case 'sceneBreak': return add('* * *', 'scene_break');
      case 'image': return; // images carry no text
      case 'doc': case 'blockquote': case 'bulletList': case 'orderedList': case 'listItem':
        return void kids(n).forEach((c) => walk(c, depth + 1));
      default: {
        const s = inline(n);
        if (s) add(s, 'other');
        else kids(n).forEach((c) => walk(c, depth + 1));
      }
    }
  };
  walk(doc);
  return { text, blocks };
}
