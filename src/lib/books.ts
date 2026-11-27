/** Pure helpers for the world home screen (no I/O). */

/** "Mar 3, 2026"; an em dash when the timestamp is missing or unreadable. */
export function formatEdited(iso: string | null | undefined, locale?: string): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '—';
  return d.toLocaleDateString(locale, { year: 'numeric', month: 'short', day: 'numeric' });
}

export const plural = (n: number, one: string, many = one + 's') => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/** New id order after moving the book at `index` by `dir`; null when it can't move that way. */
export function movedOrder(ids: string[], index: number, dir: -1 | 1): string[] | null {
  const j = index + dir;
  if (index < 0 || index >= ids.length || j < 0 || j >= ids.length) return null;
  const out = [...ids];
  [out[index], out[j]] = [out[j], out[index]];
  return out;
}
