import { Node, mergeAttributes } from '@tiptap/core';
import { cleanSize, effectiveSize, ORNAMENT_MAX, ORNAMENT_MIN } from '$lib/ornament';
import { createOrnamentDrag, ornamentKey } from '$lib/ornamentResize';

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
  /** Called with the new size after a committed resize (a live-region announcement). */
  announce: (size: number) => void;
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
      resolveSrc: () => Promise.reject(new Error('no image resolver configured')),
      announce: () => {}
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
    const { getDefault, resolveSrc, announce } = this.options;
    const views = this.storage.views;
    return ({ node, editor, getPos }) => {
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
        put(s);
      };
      // The resize handle: only while the node is selected and shows an image. It is part of the node's content, so
      // every re-render goes through `put`.
      let selected = false;
      const handle = document.createElement('div');
      handle.className = 'scene-break-handle';
      handle.setAttribute('role', 'slider');
      handle.tabIndex = 0;
      handle.setAttribute('aria-label', 'Ornament size, percent of text width');
      handle.setAttribute('aria-valuemin', String(ORNAMENT_MIN));
      handle.setAttribute('aria-valuemax', String(ORNAMENT_MAX));
      const image = () => dom.querySelector('img');
      const put = (...nodes: HTMLElement[]) => {
        dom.replaceChildren(...nodes);
        if (selected && nodes[0] instanceof HTMLImageElement) { dom.append(handle); syncHandle(); }
      };
      /** The size now: the effective one, else (the standard size) the rendered picture over the text column, 10 to 100. */
      const currentSize = (): number | null => {
        const n = effectiveSize(current.attrs.size, getDefault().size);
        if (n !== null) return n;
        const img = image();
        const w = dom.clientWidth;
        return img && w > 0 && img.offsetWidth > 0 ? Math.min(ORNAMENT_MAX, Math.max(ORNAMENT_MIN, Math.round((img.offsetWidth / w) * 100))) : null;
      };
      /** The handle follows the picture as drawn (the height cap can make it narrower than the size says). */
      const syncHandle = (live?: number) => {
        const n = live ?? currentSize();
        if (n === null) handle.removeAttribute('aria-valuenow'); else handle.setAttribute('aria-valuenow', String(n));
        const w = image()?.offsetWidth ?? 0;
        handle.style.left = w > 0 ? `calc(50% + ${w / 2}px)` : `calc(50% + ${(n ?? 100) / 2}%)`;
      };
      /** A sized picture is at most a third of the text height tall: cap its width by its proportions (the EPUB rule),
       *  so the box is the picture and the handle can sit on its edge. Needs the natural size, so it runs on load. */
      const cap = (img: HTMLImageElement) => {
        if (img.classList.contains('sized') && img.naturalWidth > 0 && img.naturalHeight > 0) {
          img.style.maxWidth = `calc(var(--page-text-h, 100vh) / 3 * ${img.naturalWidth / img.naturalHeight})`;
        } else img.style.removeProperty('max-width');
      };
      const preview = (n: number) => {
        const img = image();
        if (img) { img.classList.add('sized'); img.style.width = `${n}%`; cap(img); }
        syncHandle(n);
      };
      /** One transaction: one undo step. */
      let dead = false;
      const commit = (n: number) => {
        const pos = getPos();
        if (dead || !editor.isEditable || typeof pos !== 'number') return;
        if (cleanSize(current.attrs.size) !== n) {
          editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, { ...current.attrs, size: n }));
        } else render();
        announce(n);
      };
      /** Where the drag began; a drag that cancels or ends there changes nothing (an unset size stays unset). */
      let from = 50;
      const drag = createOrnamentDrag({
        size: () => (from = currentSize() ?? 50),
        textWidth: () => dom.clientWidth,
        set: (n, c) => {
          if (dead) return;
          if (!c) preview(n);
          else if (n === from) render(); // restore the live preview; no transaction, no undo entry
          else commit(n);
        }
      });
      const onEsc = (e: KeyboardEvent) => { if (e.key === 'Escape' && drag.active()) { e.preventDefault(); e.stopPropagation(); stopDrag(true); } };
      const stopDrag = (cancel: boolean, e?: PointerEvent) => {
        if (cancel) drag.cancel(); else if (e) drag.up(e);
        document.removeEventListener('keydown', onEsc, true);
      };
      handle.addEventListener('pointerdown', (e) => { drag.down(e); if (drag.active()) document.addEventListener('keydown', onEsc, true); });
      handle.addEventListener('pointermove', (e) => drag.move(e));
      handle.addEventListener('pointerup', (e) => stopDrag(false, e));
      handle.addEventListener('pointercancel', () => stopDrag(true));
      handle.addEventListener('lostpointercapture', () => stopDrag(true)); // a no-op after a normal release
      /** Keys the handle takes; everything else (undo, delete, Esc) belongs to the editor. */
      const handled = (e: KeyboardEvent) => !e.ctrlKey && !e.metaKey && !e.altKey && ornamentKey(e.key, e.shiftKey, 50) !== null;
      handle.addEventListener('keydown', (e) => {
        if (!handled(e)) return;
        const n = ornamentKey(e.key, e.shiftKey, currentSize() ?? 50);
        if (n === null) return;
        e.preventDefault();
        commit(n);
        // the node view is updated by the transaction; keep keyboard focus on the handle
        handle.focus();
      });
      const render = () => {
        const def = getDefault();
        const c = effectiveChoice(current.attrs, def);
        const size = effectiveSize(current.attrs.size, def.size);
        dom.dataset.style = c.style;
        const mine = ++seq;
        const shown = image();
        if (c.style === 'asset' && c.assetId && shown && dom.dataset.asset === c.assetId) {
          // Same picture: only the size can have changed. Keeping the element keeps focus on the handle.
          if (size !== null) { shown.classList.add('sized'); shown.style.width = `${size}%`; }
          else { shown.classList.remove('sized'); shown.style.removeProperty('width'); }
          cap(shown);
          if (size === null && !shown.getAttribute('style')) shown.removeAttribute('style');
          if (selected) syncHandle();
          return;
        }
        delete dom.dataset.asset;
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
            img.addEventListener('load', () => { cap(img); if (selected) syncHandle(); });
            img.src = src;
            dom.dataset.asset = c.assetId!;
            put(img);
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
        selectNode() { if (!editor.isEditable) return; selected = true; dom.classList.add('ProseMirror-selectednode'); if (image()) { dom.append(handle); syncHandle(); } },
        deselectNode() { selected = false; dom.classList.remove('ProseMirror-selectednode'); handle.remove(); },
        // Tab and Shift+Tab are ours but not prevented: the browser moves focus, and ProseMirror's keymap (indent,
        // which would replace the selected break) never sees them.
        stopEvent: (e) => e.target instanceof globalThis.Node && handle.contains(e.target) && (!(e instanceof KeyboardEvent) || handled(e) || e.key === 'Tab'),
        destroy() { dead = false; stopDrag(true); dead = true; views.delete(render); },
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
