import Typography from '@tiptap/extension-typography';
import { InputRule } from '@tiptap/core';
import { overlapsProtectedTerm } from '$lib/autocorrect';

/**
 * Typography (smart quotes, dashes, ellipses...) that never rewrites text inside a protected
 * term (glossary terms, entry names and aliases; IDEA.md 4.12). Every stock rule is kept, but its
 * handler is wrapped: when the span it would replace overlaps a protected term the rule is
 * cancelled (returns null) and the typed characters stay exactly as typed.
 */
export const ProtectedTypography = Typography.extend<{ getProtectedTerms: () => readonly string[] }>({
  addOptions() {
    return { ...this.parent?.(), getProtectedTerms: () => [] } as never;
  },
  addInputRules() {
    const rules = (this.parent?.() ?? []) as InputRule[];
    const getTerms = () => (this.options as { getProtectedTerms: () => readonly string[] }).getProtectedTerms();
    return rules.map(
      (rule) =>
        new InputRule({
          find: rule.find,
          undoable: rule.undoable,
          handler: (props) => {
            const terms = getTerms();
            if (terms.length) {
              const { range, state } = props;
              const $to = state.doc.resolve(range.to);
              const block = $to.parent;
              const start = $to.start();
              const text = block.textBetween(0, block.content.size, undefined, '￼');
              if (overlapsProtectedTerm(text, range.from - start, range.to - start, terms)) return null;
            }
            return rule.handler(props);
          }
        })
    );
  }
});
