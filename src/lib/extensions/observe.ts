/**
 * Lets the desktop app notice writes to book data. The adapter is wrapped once, where it is created; the web build
 * never calls `observed` (it sits behind `__WF_DESKTOP__`), so none of this is in that bundle.
 */
import { watchAdapter, type ChangeKind } from './changes';

type Listener = (kinds: readonly ChangeKind[], method: string) => void;
const listeners = new Set<Listener>();

export function onDataChange(fn: Listener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

export function observed<T extends object>(adapter: T): T {
  return watchAdapter(adapter, (kinds, method) => {
    for (const l of [...listeners]) {
      try {
        l(kinds, method);
      } catch {
        // one listener's failure must never fail a save
      }
    }
  });
}
