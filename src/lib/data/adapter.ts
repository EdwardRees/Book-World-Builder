import type {
  BreakdownUpdate,
  AliasKind, AliasUpdate, AmbiguousReviewItem, Appearance, ChapterAmbiguous, ChapterEntryMention,
  Entry, EntrySummary, EntryType, EntryUpdate, WorldAlias,
  BookInfo, Chapter, ChapterKind, ChapterMeta, ChapterSummary, ImportChapterInput, ImportPreview, Revision, SaveResult
} from '$lib/types';

/** The single interface the UI uses for data. Never call invoke() elsewhere. */
export interface DataAdapter {
  getBook(): Promise<BookInfo>;
  listChapters(bookId: string): Promise<ChapterSummary[]>;
  getChapter(id: string): Promise<Chapter>;
  createChapter(args: {
    bookId: string; kind: ChapterKind; numberLabel?: string | null; title: string; afterId?: string | null;
  }): Promise<ChapterSummary>;
  updateChapterMeta(id: string, meta: ChapterMeta): Promise<ChapterSummary>;
  /** POV must be a character and location a place in the book's world; rejects otherwise. */
  updateChapterBreakdown(id: string, update: BreakdownUpdate): Promise<Chapter>;
  saveChapterContent(id: string, contentJson: string): Promise<SaveResult>;
  reorderChapters(bookId: string, orderedIds: string[]): Promise<ChapterSummary[]>;
  deleteChapter(id: string): Promise<ChapterSummary[]>;
  createManualRevision(id: string): Promise<void>;
  listRevisions(chapterId: string): Promise<Revision[]>;
  restoreRevision(revisionId: string): Promise<Chapter>;
  /** Parses a .docx/.odt on disk and proposes chapters. Desktop only. */
  previewImport(path: string): Promise<ImportPreview>;
  commitImport(args: {
    bookId: string; sourceName: string; format: 'docx' | 'odt'; trackedChangesFound: boolean; chapters: ImportChapterInput[];
  }): Promise<ChapterSummary[]>;

  // ---- Entries, aliases, mentions ----
  createEntry(worldId: string, type: EntryType, name: string): Promise<Entry>;
  getEntry(id: string): Promise<Entry>;
  listEntries(worldId: string, type?: EntryType | null): Promise<EntrySummary[]>;
  updateEntry(id: string, update: EntryUpdate): Promise<Entry>;
  deleteEntry(id: string): Promise<void>;
  /** Alias operations return the refreshed entry (including collision info). */
  addAlias(entryId: string, alias: string, kind: AliasKind, caseSensitive: boolean, ambiguous: boolean): Promise<Entry>;
  updateAlias(id: string, update: AliasUpdate): Promise<Entry>;
  deleteAlias(id: string): Promise<Entry>;
  entryAppearances(entryId: string): Promise<Appearance[]>;
  chapterCharacters(chapterId: string): Promise<ChapterEntryMention[]>;
  ambiguousReviewList(worldId: string): Promise<AmbiguousReviewItem[]>;
  chapterAmbiguous(chapterId: string): Promise<ChapterAmbiguous[]>;
  /** Every alias in the world with its entry's name/type; feeds the reading view's highlighter. */
  listWorldAliases(worldId: string): Promise<WorldAlias[]>;
}
