import { Extension } from '@tiptap/core';
import { NodeSelection, Plugin } from '@tiptap/pm/state';
import type { EditorView } from '@tiptap/pm/view';

/**
 * Drag handles for top-level blocks (IDEA.md 4.2). The handle itself is drawn by CSS
 * (`.prose > *::before` in Editor.svelte), so no DOM is added to the document and nothing
 * can leak into saved content. Pressing the mouse on that gutter glyph selects the block and
 * makes it draggable; ProseMirror's built-in drag-and-drop (with the drop cursor) then moves it.
 *
 * Why not @tiptap/extension-drag-handle: it needs @floating-ui plus the collaboration peer
 * dependencies (yjs) for a feature this small. Drag-only is not accessible, so Alt+Up / Alt+Down
 * (indent.ts) move the current block from the keyboard.
 */
export const HANDLE_ZONE_PX = 32;

/** The top-level block element containing `target`, or null. */
function topBlock(view: EditorView, target: EventTarget | null): HTMLElement | null {
  let el = target as HTMLElement | null;
  while (el && el.parentElement !== view.dom) el = el.parentElement;
  return el && el.nodeType === 1 ? el : null;
}

export const BlockHandles = Extension.create({
  name: 'blockHandles',
  addProseMirrorPlugins() {
    let armed: HTMLElement | null = null;
    const disarm = () => {
      armed?.removeAttribute('draggable');
      armed = null;
      document.removeEventListener('mouseup', disarm, true);
      document.removeEventListener('dragend', disarm, true);
    };
    return [
      new Plugin({
        props: {
          handleDOMEvents: {
            mousedown(view, event) {
              const e = event as MouseEvent;
              if (e.button !== 0 || !view.editable) return false;
              // The gutter glyph is a pseudo-element, so the event target is the block itself,
              // with the pointer to the left of the block's box.
              const block = e.target === view.dom ? null : topBlock(view, e.target);
              if (!block || e.target !== block) return false;
              const rect = block.getBoundingClientRect();
              if (e.clientX >= rect.left || e.clientX < rect.left - HANDLE_ZONE_PX) return false;
              disarm();
              armed = block;
              block.draggable = true;
              document.addEventListener('mouseup', disarm, true);
              document.addEventListener('dragend', disarm, true);
              return true; // keep ProseMirror from turning the press into a text selection
            },
            dragstart(view, event) {
              // Select the armed block just before ProseMirror starts the drag, so the dragged
              // slice is exactly that block. (Selecting on mousedown would be undone by the
              // focus/selectionchange that follows.)
              if (!armed || event.target !== armed) return false;
              const $pos = view.state.doc.resolve(view.posAtDOM(armed, 0));
              if ($pos.depth < 1) return false;
              view.dispatch(view.state.tr.setSelection(NodeSelection.create(view.state.doc, $pos.before(1))));
              return false; // let ProseMirror's own dragstart take the selection as the slice
            }
          }
        },
        view: () => ({ destroy: disarm })
      })
    ];
  }
});
