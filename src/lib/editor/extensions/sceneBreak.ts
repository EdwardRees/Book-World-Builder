import { Node, mergeAttributes } from '@tiptap/core';
import { cleanSize, effectiveSize } from '$lib/ornament';

export type SceneBreakKind = '***' | 'fleuron' | 'asset';
/** A node's `style` is one of the kinds, or 'default' to follow the book's default. */
export type SceneBreakStyleAttr = SceneBreakKind | 'default';
export interface SceneBreakChoice { style: SceneBreakKind; assetId: string | null; /** The book default image size (percent of the text width). */ size?: number | null }

declare module '@tiptap/core' {
  interface Storage { sceneBreak: { refresh: () => void } }
  interface Commands<ReturnType> {
    sceneBreak: {
      insertSceneBreak: () => ReturnType;
      /** Changes the selected scene break. */
      setSceneBreakStyle: (attrs: { style: SceneBreakStyleAttr; assetId?: string | null }) => ReturnType;
      /** Sets the selected scene break's own ornament size (10 to 100); null or an invalid value clears it. */
      setSceneBreakSize: (size: number | null) => ReturnType;
    };
  }
}

export interface SceneBreakOptions {
  /** The book-level default (book_styles.config). */
  getDefault: () => SceneBreakChoice;
  resolveSrc: (assetId: string) => Promise<string>;
}

export const FLEURON = '❦';

/** What a node shows: its own style, or the book default; an 'asset' style without an asset falls back to '***'. */
export function effectiveChoice(attrs: { style?: string | null; assetId?: string | null }, def: SceneBreakChoice): SceneBreakChoice {
  const own = attrs.style && attrs.style !== 'default';
  const choice: SceneBreakChoice = own
    ? { style: (attrs.style as SceneBreakKind), assetId: attrs.assetId ?? null }
    : def;
  if (choice.style === 'asset') return choice.assetId ? choice : { style: '***', assetId: null };
  if (choice.style !== 'fleuron') return { style: '***', assetId: null };
  return choice;
}

/**
 * A scene break inside a chapter. `style` is '***' | 'fleuron' | 'asset' (an image ornament, with `assetId`),
 * or 'default' to follow the book-level default. Ornament images are decorative (empty alt).
 */
export const SceneBreak = Node.create<SceneBreakOptions, { views: Set<() => void>; refresh: () => void }>({
  name: 'sceneBreak',
  group: 'block',
  atom: true,
  selectable: true,
  addOptions() {
    return {
      getDefault: () => ({ style: '***', assetId: null }),
      resolveSrc: () => Promise.reject(new Error('no image resolver configured'))
    };
  },
  addStorage() {
    const views = new Set<() => void>();
    return { views, refresh: () => views.forEach((f) => f()) };
  },
  addAttributes() {
    return {
      style: {
        default: 'default',
        parseHTML: (el) => el.getAttribute('data-style') ?? 'default',
        renderHTML: (a) => ({ 'data-style': a.style })
      },
      assetId: {
        default: null,
        parseHTML: (el) => el.getAttribute('data-asset-id'),
        renderHTML: (a) => (a.assetId ? { 'data-asset-id': a.assetId } : {})
      },
      /** The image ornament's size, percent of the text width (10 to 100); null follows the book default. */
      size: {
        default: null,
        parseHTML: (el) => cleanSize(Number(el.getAttribute('data-size') ?? NaN)),
        renderHTML: (a) => {
          const n = cleanSize(a.size);
          return n === null ? {} : { 'data-size': String(n) };
        }
      }
    };
  },
  parseHTML() {
    return [{ tag: 'div[data-scene-break]' }];
  },
  renderHTML({ node, HTMLAttributes }) {
    const c = effectiveChoice(node.attrs, this.options.getDefault());
    const glyph = c.style === 'fleuron' ? FLEURON : '* * *';
    return ['div', mergeAttributes(HTMLAttributes, { 'data-scene-break': '', class: 'scene-break', role: 'separator' }), glyph];
  },
  addNodeView() {
    const { getDefault, resolveSrc } = this.options;
    const views = this.storage.views;
    return ({ node }) => {
      let current = node;
      const dom = document.createElement('div');
      dom.className = 'scene-break';
      dom.setAttribute('data-scene-break', '');
      dom.setAttribute('role', 'separator');
      dom.contentEditable = 'false';
      let seq = 0;
      const text = (glyph: string) => {
        const s = document.createElement('span');
        s.setAttribute('aria-hidden', 'true');
        s.textContent = glyph;
        dom.replaceChildren(s);
      };
      const render = () => {
        const def = getDefault();
        const c = effectiveChoice(current.attrs, def);
        const size = effectiveSize(current.attrs.size, def.size);
        dom.dataset.style = c.style;
        const mine = ++seq;
        if (c.style === 'asset' && c.assetId) {
          text('* * *'); // shown until (or instead of, on failure) the ornament loads
          resolveSrc(c.assetId).then((src) => {
            if (mine !== seq) return;
            const img = document.createElement('img');
            img.alt = ''; // decorative
            img.className = 'scene-break-img';
            if (size !== null) {
              // The one place a size becomes CSS: width is a percent of the text width (the break's own box); the
              // `sized` class caps the height at a third of the text height. No size: the class rules alone apply.
              img.classList.add('sized');
              img.style.width = `${size}%`;
            }
            img.src = src;
            dom.replaceChildren(img);
          }, () => {});
        } else {
          text(c.style === 'fleuron' ? FLEURON : '* * *');
        }
      };
      render();
      views.add(render);
      return {
        dom,
        update(n) {
          if (n.type !== current.type) return false;
          current = n;
          render();
          return true;
        },
        destroy() { views.delete(render); },
        ignoreMutation: () => true
      };
    };
  },
  addCommands() {
    return {
      insertSceneBreak:
        () => ({ commands }) =>
          commands.insertContent({ type: this.name, attrs: { style: 'default' } }),
      setSceneBreakStyle:
        ({ style, assetId = null }) => ({ commands }) =>
          commands.updateAttributes(this.name, { style, assetId: style === 'asset' ? assetId : null }),
      setSceneBreakSize:
        (size) => ({ commands }) =>
          commands.updateAttributes(this.name, { size: cleanSize(size) })
    };
  }
});
