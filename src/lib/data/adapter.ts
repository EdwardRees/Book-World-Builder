import type {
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
}
