export type ChapterKind =
  | 'front_matter' | 'part' | 'prologue' | 'introduction' | 'chapter' | 'epilogue' | 'back_matter';
export type ChapterStatus = 'draft' | 'revising' | 'final';

export interface BookInfo { world_id: string; book_id: string; title: string }

export interface ChapterSummary {
  id: string;
  position: number;
  kind: ChapterKind;
  number_label: string | null;
  title: string;
  word_count: number;
  status: ChapterStatus;
}

export interface Chapter extends ChapterSummary {
  /** TipTap JSON, serialized */
  content: string;
  summary_text: string | null;
  updated_at: string;
}

export interface SaveResult { word_count: number; updated_at: string; revision_created: boolean }
export interface Revision { id: string; word_count: number; reason: string; created_at: string }
export interface ChapterMeta {
  kind?: ChapterKind;
  number_label?: string | null;
  title?: string;
  status?: ChapterStatus;
}

export interface TipTapNode { type: string; text?: string; attrs?: Record<string, unknown>; content?: TipTapNode[]; marks?: unknown[] }
export interface TipTapDoc { type: 'doc'; content: TipTapNode[] }

export interface ProposedChapter {
  kind: ChapterKind;
  number_label: string | null;
  title: string;
  confidence: number;
  needs_review: boolean;
  word_count: number;
  content: TipTapDoc;
}
export interface ImportPreview {
  source_name: string;
  format: 'docx' | 'odt';
  tracked_changes_found: boolean;
  chapters: ProposedChapter[];
}
export interface ImportChapterInput {
  kind: ChapterKind; number_label: string | null; title: string; confidence: number | null; content: TipTapDoc;
}
