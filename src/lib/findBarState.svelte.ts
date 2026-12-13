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
const rank: Record<EditorLock, number> = { scanning: 0, replacing: 1, stale: 2 };
/** Each lock remembers who took it (a Find bar instance), so a late `finally` from a closed bar cannot release a lock another bar holds. */
const locks = new WeakMap<Editor, { state: EditorLock; owner?: object }>();
/** Bumped on every lock change, so UI (the toolbar) can react to a lock, which the WeakMap alone cannot signal. */
export const lockStatus = $state({ version: 0 });
export const lockOf = (ed: Editor | undefined) => (ed ? locks.get(ed)?.state : undefined);
/**
 * Makes the editor read-only in `state`. Never moves a lock down (`stale` > `replacing` > `scanning`):
 * returns false, changing nothing, if the editor already holds a stronger lock.
 */
export function lockEditor(ed: Editor, state: EditorLock, owner?: object): boolean {
  const cur = locks.get(ed);
  if (cur && rank[cur.state] > rank[state]) return false;
  locks.set(ed, { state, owner });
  lockStatus.version++;
  // Read-only covers typing only: the FindReplace plugin also rejects doc changes (commands, toolbar) while locked.
  ed.setEditable(false, false); // no `update` event: it would autosave the editor's (possibly old) text
  return true;
}
/**
 * Makes the editor editable again, unless it is in `stale`, or in a state other than `only` (when given),
 * or the lock was taken by someone other than `owner` (when given).
 */
export function unlockEditor(ed: Editor, only?: EditorLock, owner?: object) {
  const cur = locks.get(ed);
  if (!cur || cur.state === 'stale' || (only && cur.state !== only) || (owner && cur.owner !== owner)) return;
  locks.delete(ed);
  lockStatus.version++;
  if (!ed.isDestroyed) ed.setEditable(true, false);
}
