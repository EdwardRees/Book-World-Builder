import { Extension } from '@tiptap/core';

/**
 * Mod-Shift-V pastes the clipboard as plain text: no marks, links or block styling carried over,
 * and line breaks become paragraphs. If the clipboard cannot be read (permission denied or
 * unavailable) the key is left to the webview's own paste handling.
 */
export const PastePlain = Extension.create({
  name: 'pastePlain',
  addKeyboardShortcuts() {
    return {
      'Mod-Shift-v': () => {
        const clip = typeof navigator !== 'undefined' ? navigator.clipboard : undefined;
        if (!clip?.readText) return false;
        void clip
          .readText()
          .then((text) => {
            if (text && this.editor.isEditable && !this.editor.isDestroyed) this.editor.view.pasteText(text);
          })
          .catch(() => {});
        return true;
      }
    };
  }
});
