import { data } from '$lib/data';
import { mergePatch } from '$lib/breakdown';
import type { BookInfo, BreakdownUpdate, Chapter, ChapterKind, ChapterMeta, ChapterSummary } from '$lib/types';

export type SaveState = 'saved' | 'dirty' | 'saving' | 'error';

class Manuscript {
  book = $state<BookInfo | null>(null);
  chapters = $state<ChapterSummary[]>([]);
  current = $state<Chapter | null>(null);
  /** Bumped whenever `current` is replaced wholesale, so the editor remounts. */
  version = $state(0);
  /** Bumped when a breakdown save is rejected, so the panel can resync its inputs. */
  breakdownRejected = $state(0);
  saveState = $state<SaveState>('saved');
  error = $state<string | null>(null);

  totalWords = $derived(this.chapters.reduce((n, c) => n + c.word_count, 0));

  #timer: ReturnType<typeof setTimeout> | null = null;
  #pending: { id: string; json: string } | null = null;
  #bdTimer: ReturnType<typeof setTimeout> | null = null;
  #bdPending: { id: string; patch: BreakdownUpdate } | null = null;

  async init() {
    try {
      this.book = await data.getBook();
      this.chapters = await data.listChapters(this.book.book_id);
      if (this.chapters.length === 0) {
        const first = await data.createChapter({
          bookId: this.book.book_id, kind: 'chapter', numberLabel: '1', title: 'Untitled'
        });
        this.chapters = [first];
      }
      await this.open(this.chapters[0].id);
    } catch (e) {
      this.error = String(e);
    }
  }

  async open(id: string) {
    await this.flush();
    this.current = await data.getChapter(id);
    this.version++;
    this.saveState = 'saved';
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

  async flushBreakdown() {
    if (this.#bdTimer) clearTimeout(this.#bdTimer);
    this.#bdTimer = null;
    const p = this.#bdPending;
    if (!p) return;
    this.#bdPending = null;
    try {
      await data.updateChapterBreakdown(p.id, p.patch);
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
