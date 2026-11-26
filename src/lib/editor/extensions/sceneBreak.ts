import { Node, mergeAttributes } from '@tiptap/core';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    sceneBreak: { insertSceneBreak: () => ReturnType };
  }
}

/** A scene break inside a chapter. `style` is '***' | 'fleuron' | 'asset' (later). */
export const SceneBreak = Node.create({
  name: 'sceneBreak',
  group: 'block',
  atom: true,
  selectable: true,
  addAttributes() {
    return { style: { default: '***' } };
  },
  parseHTML() {
    return [{ tag: 'div[data-scene-break]' }];
  },
  renderHTML({ node, HTMLAttributes }) {
    const glyph = node.attrs.style === 'fleuron' ? '❦' : '* * *';
    return ['div', mergeAttributes(HTMLAttributes, { 'data-scene-break': '', class: 'scene-break' }), glyph];
  },
  addCommands() {
    return {
      insertSceneBreak:
        () => ({ commands }) =>
          commands.insertContent({ type: this.name })
    };
  }
});
