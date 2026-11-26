import { Mark, mergeAttributes } from '@tiptap/core';

export const SmallCaps = Mark.create({
  name: 'smallCaps',
  parseHTML() {
    return [{ tag: 'span[data-small-caps]' }, { style: 'font-variant-caps=small-caps' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['span', mergeAttributes(HTMLAttributes, { 'data-small-caps': '', style: 'font-variant-caps: small-caps' }), 0];
  }
});
