import type { BookState, RevealPoint } from './types';

/** What the wiki page's "In each book" section shows, decided from the states, the reveal point and the active book. */
export interface BookStatesView {
  /** True when the entry's reveal chapter is in the active book or a later one (the reader may not have met it yet). */
  risk: boolean;
  /** Whether notes are shown unless the user toggles: the safe choice (off when there is a risk). */
  defaultShowNotes: boolean;
  /** States to list now, in story order. Empty when notes are hidden. */
  items: BookState[];
  /** Books with a state that notes would show if the user turns them on (earlier than or equal to the active book). */
  hiddenNow: number;
  /** States in books after the active book that stay out unless "Include later books" is ticked. */
  laterCount: number;
}

export interface BookStatesInput {
  states: BookState[];
  reveal: RevealPoint | null;
  /** `series_order` of the active book; null when unknown (nothing is then treated as already read). */
  activeOrder: number | null;
  showNotes: boolean;
  includeLater: boolean;
}

/**
 * Risk rule: an entry with a reveal chapter in the active book or later may carry spoilers in its notes, so they
 * start hidden. A reveal in an earlier book, or no reveal chapter, is not a risk. Books after the active one are
 * always left out unless `includeLater`, whatever the risk.
 */
export function bookStatesView(input: BookStatesInput): BookStatesView {
  const { states, reveal, activeOrder, showNotes, includeLater } = input;
  const sorted = [...states].sort((a, b) => a.series_order - b.series_order);
  const risk = reveal !== null && (activeOrder === null || reveal.series_order >= activeOrder);
  const upTo = (s: BookState) => activeOrder !== null && s.series_order <= activeOrder;
  const eligible = includeLater ? sorted : sorted.filter(upTo);
  return {
    risk,
    defaultShowNotes: !risk,
    items: showNotes ? eligible : [],
    hiddenNow: showNotes ? 0 : eligible.length,
    laterCount: includeLater ? 0 : sorted.filter((s) => !upTo(s)).length
  };
}

/** One line saying why notes start hidden, or null when there is no risk. */
export function riskReason(reveal: RevealPoint | null, view: Pick<BookStatesView, 'risk'>): string | null {
  if (!reveal || !view.risk) return null;
  return `This entry is revealed in ${reveal.book_title}, ${reveal.kind === 'chapter' ? `chapter ${reveal.number_label ?? ''}`.trim() : reveal.title || reveal.kind}, so its per-book notes may give things away.`;
}
