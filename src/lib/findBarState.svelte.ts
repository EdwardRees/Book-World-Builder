import type { FindOptions } from '$lib/findReplace';

/**
 * The Find bar's settings. Module-level so they survive the editor remounting (the write page
 * remounts the editor whenever another chapter opens), which a whole-book Next/Previous does.
 */
export const findBar = $state({
  open: false,
  query: '',
  replacement: '',
  caseSensitive: false,
  wholeWord: false,
  scope: 'chapter' as 'chapter' | 'book',
  /** Which match to select once the next editor mounts and the query is re-applied. */
  pending: null as 'first' | 'last' | null,
  /** A status line to show after a remount (the result of a whole-book replace). */
  message: ''
});

export const findOptions = (): FindOptions => ({ caseSensitive: findBar.caseSensitive, wholeWord: findBar.wholeWord });

export function resetFindBar() {
  Object.assign(findBar, { open: false, query: '', replacement: '', caseSensitive: false, wholeWord: false, scope: 'chapter', pending: null, message: '' });
}
