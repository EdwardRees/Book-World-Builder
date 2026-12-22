import { data } from '$lib/data';
import { mergePatch } from '$lib/breakdown';
import type { BookInfo, BookSummary, ShelfWorld, BookUpdate, JoinChoice, BreakdownUpdate, Chapter, ChapterKind, ChapterMeta, ChapterSummary } from '$lib/types';

/** Shown when a book is switched or deleted while a whole-book Find and Replace is writing. */
const REPLACE_RUNNING = 'A replace is still running. Try again when it has finished.';

export type SaveState = 'saved' | 'dirty' | 'saving' | 'error';

class Manuscript {
  /** The active book. Book-scoped screens (write, read, import, export, progress) work on it. */
  book = $state<BookInfo | null>(null);
  /** Every book in the world, in story order (for the switcher and the world home). */
  books = $state<BookSummary[]>([]);
  /** Every world with its books (series and standalone books), for the shelf. Loaded by `refreshShelf`. */
  shelf = $state<ShelfWorld[]>([]);
  /** Bumped when the active book changes to one in a different world. (World-scoped pages watch `book.world_id` itself.) */
  worldEpoch = $state(0);
  chapters = $state<ChapterSummary[]>([]);
  current = $state<Chapter | null>(null);
  /** Bumped whenever `current` is replaced wholesale, so the editor remounts. */
  version = $state(0);
  /** Bumped when a breakdown save is rejected, so the panel can resync its inputs. */
  breakdownRejected = $state(0);
  saveState = $state<SaveState>('saved');
  /** True while a whole-book replace is writing and reloading: opening another chapter then would race the reload, so `open` refuses. */
  replacing = $state(false);
  error = $state<string | null>(null);

  totalWords = $derived(this.chapters.reduce((n, c) => n + c.word_count, 0));

  #timer: ReturnType<typeof setTimeout> | null = null;
  #pending: { id: string; json: string } | null = null;
  #bdTimer: ReturnType<typeof setTimeout> | null = null;
  #bdPending: { id: string; patch: BreakdownUpdate } | null = null;

  /** False until `init()` has settled (loaded the active book, failed, or found none), so screens do not mistake "still loading" for "no book". */
  ready = $state(false);

  async init() {
    try {
      await this.#enter(await data.getBook());
    } catch (e) {
      this.error = String(e);
    } finally {
      this.ready = true;
    }
  }

  /** Makes `info` the active book: loads its chapters (adding a first one to an empty book) and opens one. */
  async #enter(info: BookInfo) {
    let chapters = await data.listChapters(info.book_id);
    if (chapters.length === 0) {
      const first = await data.createChapter({ bookId: info.book_id, kind: 'chapter', numberLabel: '1', title: 'Untitled' });
      chapters = [first];
    }
    const first = await data.getChapter(chapters[0].id);
    // book and chapters change together, so nothing sees a new book with the old outline
    this.#setBook(info);
    this.chapters = chapters;
    await this.#show(first);
    await this.refreshBooks();
  }

  /** Sets the active book, bumping `worldEpoch` when it lives in another world than the previous one. */
  #setBook(info: BookInfo) {
    const before = this.book?.world_id;
    this.book = info;
    if (before !== undefined && before !== info.world_id) this.worldEpoch++;
  }

  async #show(ch: Chapter) {
    this.current = ch;
    this.version++;
    this.saveState = 'saved';
  }

  /** Reloads the book list (counts, titles, order) after anything that changes them. */
  async refreshBooks() {
    if (!this.book) return;
    this.books = await data.listBooks(this.book.world_id);
  }

  /** Switches the active book (remembered across launches). Unsaved text is saved first. */
  async switchBook(bookId: string) {
    if (this.book?.book_id === bookId) return;
    if (this.replacing) {
      this.error = REPLACE_RUNNING;
      return;
    }
    await this.flush();
    this.error = null;
    try {
      await this.#enter(await data.setActiveBook(bookId));
    } catch (e) {
      this.error = String(e);
    }
  }

  /** Reloads every world and its books for the shelf. */
  async refreshShelf() {
    this.shelf = await data.listShelf();
  }

  /** Creates a book in a new world of its own (not part of any series) and refreshes the shelf. */
  async createStandalone(title: string, subtitle: string | null = null, author: string | null = null): Promise<BookInfo> {
    const b = await data.createStandaloneBook(title, subtitle, author);
    await this.refreshShelf();
    return b;
  }

  async updateBook(update: BookUpdate) {
    if (!this.book) return;
    this.book = await data.updateBook(this.book.book_id, update);
    await this.refreshBooks();
    await this.#refreshShelfQuietly();
  }

  /** Renames or edits any book (not only the active one). */
  async updateAnyBook(bookId: string, update: BookUpdate) {
    const info = await data.updateBook(bookId, update);
    if (this.book?.book_id === bookId) this.book = info;
    await this.refreshBooks();
    await this.#refreshShelfQuietly();
  }

  /** After a title or detail change the shelf (and the header switcher reading it) must follow; the edit itself
   *  was saved, so a failed reload must not make it look failed: the shelf catches up on its next refresh. */
  async #refreshShelfQuietly() {
    try {
      await this.refreshShelf();
    } catch {
      // stale until the next refresh
    }
  }

  /**
   * Deletes a book (with its world when it was the world's only book). When it was the active one the book the
   * backend chose is loaded, which may be in another world or a fresh blank book. `books` only takes the report's
   * list when the deleted book was in the active world: for another world that list is not the active world's.
   * Does not refresh the shelf; callers do.
   */
  async deleteBook(bookId: string) {
    if (this.replacing) throw new Error(REPLACE_RUNNING);
    await this.flush();
    const wasActive = this.book?.book_id === bookId;
    const inActiveWorld = this.books.some((b) => b.book_id === bookId);
    const report = await data.deleteBook(bookId, true);
    if (wasActive) await this.#enter(report.active);
    else if (inActiveWorld && !report.impact.world_deleted) this.books = report.books;
    return report;
  }

  /**
   * Joins a standalone book into another world (a series, or another standalone book). The book's old world is
   * deleted, so when it is the active book its info is re-read first (world pages follow its new `world_id`) and the
   * open chapter is reloaded (a merge pointed its links at the series entries), and only then is the world list reloaded: listing the old world would fail. When the active
   * book is in the target world, that world gained entries and a book: `worldEpoch` is bumped to record it, but
   * nothing reads it yet (world pages watch `book.world_id`, which is unchanged here); the book list reloads below. Refreshes the shelf. Callers flush edits, check the join and take
   * the safety backup first; a refused join rejects and changes nothing here.
   * Once the join has committed this never rejects: a failed re-read falls back to the world the join returned (its
   * id and books), and the shelf catches up on its next refresh, so a committed join never looks failed.
   */
  async joinSeries(bookId: string, targetWorldId: string, choices: JoinChoice[], newSeriesName: string | null = null) {
    if (this.replacing) throw new Error(REPLACE_RUNNING);
    const world = await data.joinSeries(bookId, targetWorldId, choices, newSeriesName);
    if (this.book?.book_id === bookId) {
      const before = this.book;
      this.#setBook(await data.getBook().catch(() => ({ ...before, world_id: world.world_id })));
      await this.#reloadOpen(bookId);
    } else if (this.book?.world_id === targetWorldId) this.worldEpoch++;
    try {
      await this.refreshBooks();
    } catch {
      if (this.book?.world_id === world.world_id) this.books = world.books;
    }
    await this.#refreshShelfQuietly();
    return world;
  }

  /** After a join or leave rewrote a book's links, reloads its open chapter so the editor never saves the old ids
   *  back. A failed read keeps the chapter shown; the move has committed, so this never rejects. */
  async #reloadOpen(bookId: string) {
    const open = this.current;
    if (open?.book_id !== bookId) return;
    const fresh = await data.getChapter(open.id).catch(() => null);
    if (fresh && this.current?.id === open.id) await this.#show(fresh);
  }

  /**
   * Takes a book out of its series into a new standalone world. When it is the active book its info is re-read (world
   * pages follow its new `world_id`) and the open chapter is reloaded, as the leave pointed its links, POV and location
   * at the copies. When another book leaves the active book's series, that world lost mentions and chapter bounds:
   * `worldEpoch` is bumped and its book list reloads. Refreshes the shelf. Callers flush edits and take the safety
   * backup first; a refused leave rejects and changes nothing here.
   * Once the leave has committed this never rejects: failed re-reads fall back to what is known (the new world's id and
   * books, or the old list without the book), and the shelf catches up on its next refresh.
   */
  async leaveSeries(bookId: string) {
    if (this.replacing) throw new Error(REPLACE_RUNNING);
    const inActiveWorld = this.books.some((b) => b.book_id === bookId);
    const world = await data.leaveSeries(bookId);
    if (this.book?.book_id === bookId) {
      const before = this.book;
      this.#setBook(await data.getBook().catch(() => ({ ...before, world_id: world.world_id })));
      await this.#reloadOpen(bookId);
    } else if (inActiveWorld) this.worldEpoch++;
    try {
      await this.refreshBooks();
    } catch {
      if (this.book?.world_id === world.world_id) this.books = world.books;
      else this.books = this.books.filter((b) => b.book_id !== bookId);
    }
    await this.#refreshShelfQuietly();
    return world;
  }

  /**
   * Opens a chapter in the editor. A chapter of another book (reached from "appears in", the wiki, the
   * timeline, search...) makes that book the active one first, so the outline and the editor agree.
   */
  async open(id: string) {
    if (this.replacing) return;
    await this.flush();
    const ch = await data.getChapter(id);
    if (this.book && ch.book_id && ch.book_id !== this.book.book_id) {
      const info = await data.setActiveBook(ch.book_id);
      const chapters = await data.listChapters(ch.book_id);
      this.#setBook(info);
      this.chapters = chapters;
      await this.refreshBooks();
    }
    await this.#show(ch);
  }

  /** Called by the editor on every change; debounced. */
  queueSave(id: string, json: string, delayMs = 800) {
    this.#pending = { id, json };
    this.saveState = 'dirty';
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.flush(), delayMs);
  }

  /**
   * Debounced breakdown save (summary, POV, location, timeline note, notes).
   * Applied optimistically to `current` field by field; it never replaces
   * `current` and never bumps `version`, so the editor is not remounted.
   */
  queueBreakdown(id: string, patch: BreakdownUpdate, delayMs = 700) {
    this.#bdPending = { id, patch: mergePatch(this.#bdPending?.id === id ? this.#bdPending.patch : null, patch) };
    if (this.current?.id === id) {
      if ('summary' in patch) this.current.summary_text = patch.summary ?? null;
      if ('pov_entry_id' in patch) this.current.pov_entry_id = patch.pov_entry_id ?? null;
      if ('location_entry_id' in patch) this.current.location_entry_id = patch.location_entry_id ?? null;
      if ('timeline_note' in patch) this.current.timeline_note = patch.timeline_note ?? null;
      if (patch.notes !== undefined) this.current.notes = patch.notes;
    }
    if (this.#bdTimer) clearTimeout(this.#bdTimer);
    this.#bdTimer = setTimeout(() => void this.flushBreakdown(), delayMs);
  }

  /**
   * Saves a breakdown change now (for the chapters dashboard, where edits target any chapter).
   * Flushes whatever is pending first, so a different chapter's queued patch is saved, not replaced.
   * Like `flushBreakdown` it never throws on a rejected save: it sets `error`, resyncs the
   * current chapter and bumps `breakdownRejected`. Resolves to whether THIS chapter's patch was saved,
   * so a rejected flush of some other chapter's queued patch is never blamed on `id`.
   */
  async commitBreakdown(id: string, patch: BreakdownUpdate): Promise<boolean> {
    await this.flushBreakdown();
    this.queueBreakdown(id, patch);
    return this.flushBreakdown();
  }

  /** Saves the pending breakdown patch now; resolves to false when it was rejected (it never throws). */
  async flushBreakdown(): Promise<boolean> {
    if (this.#bdTimer) clearTimeout(this.#bdTimer);
    this.#bdTimer = null;
    const p = this.#bdPending;
    if (!p) return true;
    this.#bdPending = null;
    try {
      await data.updateChapterBreakdown(p.id, p.patch);
      return true;
    } catch (e) {
      this.error = String(e);
      // resync the fields from the database so the UI doesn't show a rejected value
      try {
        const fresh = await data.getChapter(p.id);
        if (this.current?.id === p.id) {
          this.current.summary_text = fresh.summary_text;
          this.current.pov_entry_id = fresh.pov_entry_id;
          this.current.location_entry_id = fresh.location_entry_id;
          this.current.timeline_note = fresh.timeline_note;
          this.current.notes = fresh.notes;
        }
      } catch {}
      this.breakdownRejected++;
      return false;
    }
  }

  async flush() {
    await this.flushBreakdown();
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
    const p = this.#pending;
    if (!p) return;
    this.#pending = null;
    this.saveState = 'saving';
    try {
      const r = await data.saveChapterContent(p.id, p.json);
      this.chapters = this.chapters.map((c) => (c.id === p.id ? { ...c, word_count: r.word_count } : c));
      if (this.current?.id === p.id) this.current.content = p.json;
      this.saveState = this.#pending ? 'dirty' : 'saved';
    } catch (e) {
      this.error = String(e);
      this.saveState = 'error';
    }
  }

  async addChapter(kind: ChapterKind = 'chapter') {
    if (!this.book) return;
    await this.flush();
    const numbered = this.chapters.filter((c) => c.kind === 'chapter').length + 1;
    const created = await data.createChapter({
      bookId: this.book.book_id,
      kind,
      numberLabel: kind === 'chapter' ? String(numbered) : null,
      title: kind === 'chapter' ? 'Untitled' : kind[0].toUpperCase() + kind.slice(1),
      afterId: this.current?.id ?? null
    });
    this.chapters = await data.listChapters(this.book.book_id);
    await this.open(created.id);
  }

  async updateMeta(id: string, meta: ChapterMeta) {
    const s = await data.updateChapterMeta(id, meta);
    this.chapters = this.chapters.map((c) => (c.id === id ? s : c));
    if (this.current?.id === id) Object.assign(this.current, s);
  }

  async move(id: string, dir: -1 | 1) {
    if (!this.book) return;
    const ids = this.chapters.map((c) => c.id);
    const i = ids.indexOf(id);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j], ids[i]];
    await this.reorder(ids);
  }

  async reorder(ids: string[]) {
    if (!this.book) return;
    this.chapters = await data.reorderChapters(this.book.book_id, ids);
  }

  async remove(id: string) {
    await this.flush();
    this.chapters = await data.deleteChapter(id);
    if (this.current?.id === id) {
      if (this.chapters.length) await this.open(this.chapters[0].id);
      else this.current = null;
    }
  }

  /** After a whole-book replace changed chapters in the database: relists them and re-opens the current one so the editor remounts with the new text. */
  async reloadAfterReplace() {
    if (!this.book || !this.current) return;
    // anything still queued is the editor's old text; saving it now would overwrite the replaced chapter
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
    this.#pending = null;
    const id = this.current.id;
    this.chapters = await data.listChapters(this.book.book_id);
    let fresh: Chapter | null = null;
    try {
      fresh = await data.getChapter(id);
    } catch {
      if (this.chapters.length) fresh = await data.getChapter(this.chapters[0].id);
    }
    if (fresh) await this.#show(fresh);
    else this.current = null;
    // the book's word count changed too; a failure here must not make the reload look failed
    try {
      await this.refreshBooks();
    } catch {
      // the totals catch up on the next refresh
    }
  }

  async restore(revisionId: string) {
    await this.flush();
    this.current = await data.restoreRevision(revisionId);
    this.version++;
    this.chapters = this.chapters.map((c) => (c.id === this.current!.id ? { ...c, word_count: this.current!.word_count } : c));
  }
}

export const manuscript = new Manuscript();

export function chapterLabel(c: { kind: string; number_label: string | null; title: string }) {
  if (c.kind === 'chapter') return `Chapter ${c.number_label ?? ''}${c.title ? '. ' + c.title : ''}`.trim();
  return c.title || c.kind;
}
