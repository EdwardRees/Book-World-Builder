import { contrastRatio } from '$lib/themes/contrast';
import type { BookSummary, ShelfWorld } from '$lib/types';

/** The home page view: books as a shelf of spines, or the manage list. */
export type HomeView = 'shelf' | 'manage';

export function parseHomeView(v: string | undefined | null): HomeView {
  return v === 'manage' ? 'manage' : 'shelf';
}

function hash(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

function hslToHex(h: number, s: number, l: number): string {
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const v = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(v * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

/** A stable muted spine colour for a book id, with whichever of white or near-black text reads better on it. */
export function spineColors(bookId: string): { bg: string; fg: string } {
  const h = hash(bookId);
  const hue = h % 360;
  const sat = 0.35 + ((h >>> 9) % 20) / 100; // 0.35 - 0.54
  let light = 0.24 + ((h >>> 14) % 15) / 100; // 0.24 - 0.38
  // Bright hues (yellow, green) can still be too light for white text: darken until it reads.
  for (;;) {
    const bg = hslToHex(hue, sat, light);
    const white = contrastRatio('#ffffff', bg) ?? 0;
    const dark = contrastRatio('#111111', bg) ?? 0;
    if (Math.max(white, dark) >= 4.5 || light <= 0.05) {
      return { bg, fg: white >= dark ? '#ffffff' : '#111111' };
    }
    light -= 0.02;
  }
}

/** One thing on the shelf: a series (a world shown as a series) or a standalone book. */
export type ShelfItem =
  | { kind: 'series'; worldId: string; name: string; books: BookSummary[] }
  | { kind: 'book'; worldId: string; book: BookSummary };

/** Series stay grouped, their books in story order (`series_order`); any other world shows its book on its own. World order is kept. */
export function shelfItems(shelf: ShelfWorld[]): ShelfItem[] {
  return shelf.flatMap((w): ShelfItem[] =>
    w.is_series
      ? [{ kind: 'series', worldId: w.world_id, name: w.name, books: [...w.books].sort((a, b) => a.series_order - b.series_order) }]
      : w.books.map((book) => ({ kind: 'book', worldId: w.world_id, book }))
  );
}

/** A series' name for display: the default world name and blanks read as "Untitled series". */
export function seriesDisplayName(name: string): string {
  const n = name.trim();
  return n === '' || n === 'My World' ? 'Untitled series' : n;
}
