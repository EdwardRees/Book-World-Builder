/**
 * Summary edits the Chapters page could not save when it was left (or the book was switched). The app has no
 * global notice, so they are kept here, outside the page, and handed back with an alert the next time that
 * book's chapters are shown, so the text is never lost silently.
 */
export interface LeftBehind { bookId: string; label: string; text: string; reason: string }

const kept = new Map<string, LeftBehind>();

export function keepLeftBehind(chapterId: string, item: LeftBehind) { kept.set(chapterId, item); }

/** Removes and returns what was kept for these chapter ids of this book. */
export function takeLeftBehind(bookId: string, chapterIds: string[]): Map<string, LeftBehind> {
  const out = new Map<string, LeftBehind>();
  for (const id of chapterIds) {
    const item = kept.get(id);
    if (item && item.bookId === bookId) { out.set(id, item); kept.delete(id); }
  }
  return out;
}

export function clearLeftBehind() { kept.clear(); }
