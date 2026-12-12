import type { Editor } from '@tiptap/core';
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

/**
 * Editors the Find bar has made read-only, kept outside the bar so closing and reopening it cannot undo the lock.
 * `scanning`: the bar locked the editor for a whole-book replace that has not started writing (released when the bar goes).
 * `replacing`: the write is in flight; only that run releases it.
 * `stale`: the text was replaced but the editor could not be reloaded and holds the old text; never released (reopen the chapter).
 */
export type EditorLock = 'scanning' | 'replacing' | 'stale';
const locks = new WeakMap<Editor, EditorLock>();
export const lockOf = (ed: Editor | undefined) => (ed ? locks.get(ed) : undefined);
export function lockEditor(ed: Editor, state: EditorLock) { locks.set(ed, state); ed.setEditable(false); }
/** Makes the editor editable again, unless it is in `stale` (or in a state other than `only`, when given). */
export function unlockEditor(ed: Editor, only?: EditorLock) {
  const cur = locks.get(ed);
  if (cur === 'stale' || (only && cur !== only)) return;
  locks.delete(ed);
  if (!ed.isDestroyed) ed.setEditable(true);
}
