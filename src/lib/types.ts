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
  pov_entry_id: string | null;
  location_entry_id: string | null;
  timeline_note: string | null;
  /** TipTap JSON, serialized */
  notes: string;
  updated_at: string;
}
/** Chapter breakdown edits. Omitted keys are unchanged; null clears. */
export interface BreakdownUpdate {
  summary?: string | null;
  pov_entry_id?: string | null;
  location_entry_id?: string | null;
  timeline_note?: string | null;
  notes?: string;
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

// ---- Entries, aliases, mentions ----
export type EntryType =
  | 'character' | 'faction' | 'family' | 'place' | 'item' | 'event' | 'concept' | 'system' | 'other';
export type AliasKind = 'primary' | 'alias' | 'nickname' | 'title' | 'former';

export interface AliasCollision {
  entry_id: string; entry_name: string; alias_id: string; alias: string; ambiguous: boolean;
}
export interface Alias {
  id: string; entry_id: string; alias: string; kind: AliasKind;
  case_sensitive: boolean; ambiguous: boolean; collisions: AliasCollision[];
}
export interface EntrySummary {
  id: string; type: EntryType; name: string; slug: string; subtype: string | null;
  summary: string | null; parent_id: string | null; collision_count: number;
}
export interface Entry extends EntrySummary {
  world_id: string;
  fields: Record<string, unknown>;
  /** TipTap JSON, serialized */
  body: string;
  notes: string;
  aliases: Alias[];
  updated_at: string;
}
/** Omitted keys are left unchanged; null clears a nullable field. */
export interface EntryUpdate {
  name?: string; type?: EntryType; subtype?: string | null; summary?: string | null;
  parent_id?: string | null; fields?: Record<string, unknown>; body?: string; notes?: string;
}
export interface AliasUpdate { alias?: string; kind?: AliasKind; case_sensitive?: boolean; ambiguous?: boolean }

export interface Appearance {
  chapter_id: string; book_id: string; book_title: string; kind: ChapterKind;
  number_label: string | null; title: string; position: number; mention_count: number;
}
export interface ChapterEntryMention {
  entry_id: string; name: string; type: EntryType; slug: string; mention_count: number; first_offset: number | null;
}
export interface AmbiguousCandidate { entry_id: string; name: string }
export interface ChapterAmbiguous { alias: string; count: number; candidates: AmbiguousCandidate[] }
export interface AmbiguousReviewItem {
  alias: string; total_count: number; candidates: AmbiguousCandidate[];
  chapters: { chapter_id: string; kind: ChapterKind; number_label: string | null; title: string; count: number }[];
}

/** One matchable alias plus its entry's display data (for live highlighting). */
export interface WorldAlias {
  entry_id: string; name: string; type: EntryType; alias: string; case_sensitive: boolean; ambiguous: boolean;
}
