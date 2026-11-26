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
