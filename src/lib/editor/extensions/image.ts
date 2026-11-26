import { Node, mergeAttributes } from '@tiptap/core';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    image: {
      insertImage: (attrs: { assetId: string; alt?: string; caption?: string }) => ReturnType;
    };
  }
}

export interface ImageOptions {
  /** Display URL for an asset id. The node only ever stores the id, never a path or URL. */
  resolveSrc: (assetId: string) => Promise<string>;
  /** The asset's own alt text, used when the image has none of its own. */
  resolveAlt: (assetId: string) => Promise<string>;
}

/**
 * A block image. Attributes: `assetId` (required), `alt` (this use's alt text; empty falls back to the
 * asset's alt text) and an optional `caption`.
 */
export const Image = Node.create<ImageOptions>({
  name: 'image',
  group: 'block',
  atom: true,
  selectable: true,
  draggable: true,
  addOptions() {
    return {
      resolveSrc: () => Promise.reject(new Error('no image resolver configured')),
      resolveAlt: () => Promise.resolve('')
    };
  },
  addAttributes() {
    return {
      assetId: {
        default: null,
        parseHTML: (el) => el.getAttribute('data-asset-id'),
        renderHTML: (a) => (a.assetId ? { 'data-asset-id': a.assetId } : {})
      },
      alt: {
        default: '',
        parseHTML: (el) => el.getAttribute('data-alt') ?? '',
        renderHTML: (a) => (a.alt ? { 'data-alt': a.alt } : {})
      },
      caption: {
        default: '',
        parseHTML: (el) => el.querySelector('figcaption')?.textContent ?? '',
        renderHTML: () => ({})
      }
    };
  },
  parseHTML() {
    return [{ tag: 'figure[data-asset-id]' }];
  },
  renderHTML({ node, HTMLAttributes }) {
    const caption = node.attrs.caption ? [['figcaption', {}, node.attrs.caption]] : [];
    return ['figure', mergeAttributes(HTMLAttributes, { class: 'wf-image' }), ...caption] as never;
  },
  addNodeView() {
    const { resolveSrc, resolveAlt } = this.options;
    return ({ node }) => {
      let current = node;
      const dom = document.createElement('figure');
      dom.className = 'wf-image';
      dom.contentEditable = 'false';
      const img = document.createElement('img');
      const cap = document.createElement('figcaption');
      dom.append(img, cap);
      let shownId: string | null = null;
      let seq = 0;

      const render = () => {
        const id = (current.attrs.assetId as string | null) ?? '';
        const own = ((current.attrs.alt as string) ?? '').trim();
        dom.dataset.assetId = id;
        img.alt = own;
        dom.classList.toggle('no-alt', !own);
        cap.textContent = (current.attrs.caption as string) ?? '';
        cap.hidden = !cap.textContent;
        if (id !== shownId) {
          shownId = id;
          const mine = ++seq;
          dom.classList.remove('broken');
          img.removeAttribute('src');
          if (!id) { dom.classList.add('broken'); return; }
          resolveSrc(id).then(
            (src) => { if (mine === seq) img.src = src; },
            () => { if (mine === seq) dom.classList.add('broken'); }
          );
        }
        if (!own && id) {
          const mine = seq;
          resolveAlt(id).then((a) => {
            if (mine !== seq || ((current.attrs.alt as string) ?? '').trim()) return;
            img.alt = a;
            dom.classList.toggle('no-alt', !a.trim());
          }, () => {});
        }
      };
      render();
      return {
        dom,
        update(n) {
          if (n.type !== current.type) return false;
          current = n;
          render();
          return true;
        },
        stopEvent: () => false,
        ignoreMutation: () => true
      };
    };
  },
  addCommands() {
    return {
      insertImage:
        (attrs) => ({ commands }) =>
          commands.insertContent({ type: this.name, attrs: { alt: '', caption: '', ...attrs } })
    };
  }
});
