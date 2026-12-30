export type ChapterKind =
  | 'front_matter' | 'part' | 'prologue' | 'introduction' | 'chapter' | 'epilogue' | 'back_matter';
export type ChapterStatus = 'draft' | 'revising' | 'final';

export interface BookInfo {
  world_id: string; book_id: string; title: string; subtitle: string | null; author: string | null;
  /** Page size in inches, 'WxH' (e.g. '5x8'). */
  trim_size: string;
}
/** Omitted keys are unchanged; null clears the subtitle or author. */
export interface BookUpdate { title?: string; subtitle?: string | null; author?: string | null; trim_size?: string }
/** A book as listed on the world home screen (story order; `series_order` is 1..n). */
export interface BookSummary {
  book_id: string; world_id: string; title: string; subtitle: string | null; author: string | null;
  series_order: number; trim_size: string; chapter_count: number; word_count: number;
  /** ISO timestamp of the latest chapter edit. */
  last_edited: string;
  /** The cover image (an asset id), or null. */
  cover_asset_id: string | null;
}
/** What deleting a book removes or detaches. */
export interface DeleteImpact {
  chapter_count: number; word_count: number;
  /** Relationship, membership, family, reveal and timeline rows whose chapter link is cleared (the rows stay). */
  cleared_references: number;
  /** True when this was the world's only book, so the world (its entries, maps, glossary and so on) goes too. */
  world_deleted: boolean;
  /** Entries in the world (what is lost when `world_deleted`). */
  entry_count: number;
}
/** One world on the shelf: a standalone book or a series, books in story order. */
export interface ShelfWorld { world_id: string; name: string; is_series: boolean; books: BookSummary[] }
/** An entry in the joining book that looks like one already in the series. */
export interface MatchCandidate { incoming_id: string; incoming_name: string; entry_type: string; series_id: string; series_name: string }
/** What joining would do, worked out without changing anything. */
export interface JoinPreview { book_id: string; target_world_id: string; target_is_standalone: boolean; matches: MatchCandidate[]; moving_entries: number }
/** The writer's decision for one matched entry: `merge_into: null` keeps it separate. */
export interface JoinChoice { incoming_id: string; merge_into: string | null }
export interface DeleteBookReport { impact: DeleteImpact; books: BookSummary[]; active: BookInfo }

export interface ChapterSummary {
  id: string;
  position: number;
  kind: ChapterKind;
  number_label: string | null;
  title: string;
  word_count: number;
  status: ChapterStatus;
}

export interface ChapterOverview extends ChapterSummary {
  summary_text: string | null;
  pov_entry_id: string | null;
}

export interface Chapter extends ChapterSummary {
  /** The book this chapter belongs to. */
  book_id: string;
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

export interface ReplaceEdit { chapter_id: string; content: string; expected_updated_at: string }
export interface ReplaceResult { chapter_id: string; word_count: number; updated_at: string }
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

/** A finding about one proposed chapter: `short`, `long`, `empty` (length) or `skip` (not manuscript text). */
export interface ImportFlag { code: string; message: string }
/** What the importer found inside one chapter. */
export interface ImportCounts {
  tables: number; notes: number; images: number; images_missing_alt: number; images_skipped: number; comments: number; blank_breaks: number;
}
export interface ProposedChapter {
  kind: ChapterKind;
  number_label: string | null;
  title: string;
  confidence: number;
  needs_review: boolean;
  word_count: number;
  content: TipTapDoc;
  /** Why this item starts here, e.g. `Heading 1` or `text pattern "Chapter 3"`. */
  reason: string;
  flags: ImportFlag[];
  /** Contents, copyright and title pages: left out unless the author includes them. */
  suggest_skip: boolean;
  counts: ImportCounts;
  /** Author notes made from imported comments. */
  notes: TipTapDoc | null;
}
export interface ImportPreview {
  source_name: string;
  format: 'docx' | 'odt';
  tracked_changes_found: boolean;
  /** What the splitter keyed on, for example "Chapters split at Heading 2 (30 found)." */
  split_note: string;
  chapters: ProposedChapter[];
  /** One line per picture that could not be imported. */
  skipped_images: string[];
  /** The paragraph layout most of the body text uses, or null; it becomes the book's default when the import is committed. */
  para_default: ParaFormat | null;
}
/** Paragraph layout, named like the paragraph node attrs: points, except `lineHeight` (a multiplier). Unset fields use the book default. */
export type ParaFormat = {
  indentFirst?: number; indentLeft?: number; indentRight?: number; spaceBefore?: number; spaceAfter?: number; lineHeight?: number;
  align?: 'left' | 'center' | 'right' | 'justify';
};
export interface ImportChapterInput {
  kind: ChapterKind; number_label: string | null; title: string; confidence: number | null; content: TipTapDoc;
  notes: TipTapDoc | null;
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
  /** Writer-chosen position within its type; null/absent until that type is ordered. */
  sort_order?: number | null;
  /** The writer's own group inside its type; null/absent when ungrouped. */
  group_id?: string | null;
}
/** A writer-made group of entries inside one type (e.g. a family of characters). */
export interface EntryGroup {
  id: string; world_id: string; type: EntryType; name: string; sort_order: number; collapsed: boolean;
}
/** One block of a type's arrangement: a group (null = ungrouped) and its member ids in order. */
export interface LayoutSlot { group_id: string | null; entry_ids: string[] }
export interface EntryLayout { entries: EntrySummary[]; groups: EntryGroup[] }
export interface Entry extends EntrySummary {
  world_id: string;
  fields: Record<string, unknown>;
  /** TipTap JSON, serialized */
  body: string;
  notes: string;
  aliases: Alias[];
  /** Profile image (asset id). */
  profile_asset_id: string | null;
  /** An author template id, a built-in 'builtin:<name>' reference, or null (the default for the type applies). */
  template_ref: string | null;
  updated_at: string;
}
/** Omitted keys are left unchanged; null clears a nullable field. */
export interface EntryUpdate {
  name?: string; type?: EntryType; subtype?: string | null; summary?: string | null;
  parent_id?: string | null; fields?: Record<string, unknown>; body?: string; notes?: string;
  /** An image asset in the same world; null removes the profile image. */
  profile_asset_id?: string | null;
  /** 'builtin:<name>', an author template id in the same world, or null for the default. */
  template_ref?: string | null;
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

// ---- Relationships, memberships, graph ----
export interface KindSuggestion { kind: string; label: string; directional: boolean }
export interface Relationship {
  id: string; world_id: string; from_entry_id: string; to_entry_id: string; kind: string;
  label: string | null; directional: boolean; description: string | null;
  start_chapter_id: string | null; end_chapter_id: string | null;
}
export interface RelationshipInput {
  from_entry_id: string; to_entry_id: string; kind: string; label?: string | null; directional: boolean;
  description?: string | null; start_chapter_id?: string | null; end_chapter_id?: string | null;
}
/** Omitted keys are unchanged; null clears. `reverse` swaps from and to. */
export interface RelationshipUpdate {
  kind?: string; label?: string | null; directional?: boolean; description?: string | null;
  start_chapter_id?: string | null; end_chapter_id?: string | null; reverse?: boolean;
}
export interface EntryRelationship extends Relationship {
  other_entry_id: string; other_name: string; other_type: EntryType;
  /** True when this entry is the `from` end. */
  outgoing: boolean;
}
export interface Membership {
  id: string; character_id: string; group_id: string; role: string | null; rank: string | null;
  start_chapter_id: string | null; end_chapter_id: string | null; notes: string | null;
}
export interface MembershipInput {
  character_id: string; group_id: string; role?: string | null; rank?: string | null;
  start_chapter_id?: string | null; end_chapter_id?: string | null; notes?: string | null;
}
export interface MembershipUpdate {
  role?: string | null; rank?: string | null; start_chapter_id?: string | null;
  end_chapter_id?: string | null; notes?: string | null;
}
export interface CharacterMembership extends Membership { group_name: string; group_type: EntryType }
export interface GroupMember extends Membership { member_name: string }
/** A chapter in story order (books by series order, then position). */
export interface WorldChapter {
  id: string; book_id: string; book_title: string; kind: ChapterKind; number_label: string | null;
  title: string; position: number;
}
export type EdgeSource = 'relationship' | 'membership';
export interface GraphNode { id: string; name: string; type: EntryType; degree: number; profile_asset_id?: string | null }
export interface GraphEdge {
  id: string; source: EdgeSource; from: string; to: string; kind: string; label: string | null;
  directional: boolean; start_chapter_id: string | null; end_chapter_id: string | null;
}
export interface Graph { nodes: GraphNode[]; edges: GraphEdge[] }

// ---- Glossary, settings, spell-check ----
export interface GlossaryTerm {
  id: string; world_id: string; term: string; definition: string | null;
  ignore_spellcheck: boolean; protect_from_autocorrect: boolean; created_at: string;
}
export interface GlossaryInput {
  term: string; definition?: string | null; ignore_spellcheck?: boolean; protect_from_autocorrect?: boolean;
}
/** Omitted keys are unchanged; null clears the definition. */
export interface GlossaryUpdate {
  term?: string; definition?: string | null; ignore_spellcheck?: boolean; protect_from_autocorrect?: boolean;
}
export interface SpellCheckResult {
  /** False when no dictionary is bundled for the book's language. */
  supported: boolean;
  misspelled: string[];
}

// ---- App themes ----
export interface UserTheme { id: string; name: string; variables: Record<string, string> }
export interface ThemeList { themes: UserTheme[]; warnings: string[]; dir: string }

// ---- Assets (images), book style ----
export interface Asset {
  id: string; world_id: string; file_name: string; mime_type: string; byte_size: number; sha256: string;
  width: number | null; height: number | null; alt_text: string; created_at: string;
}
export interface NameRef { id: string; name: string }
export interface AssetUsage {
  profile_entries: NameRef[]; chapters: NameRef[]; entry_texts: NameRef[]; maps: number; boards: number; book_style: boolean;
  /** Books using it as their cover image. */
  covers: NameRef[];
}
export interface DeleteReport { deleted: boolean; usage: AssetUsage }
export interface MissingAlt {
  chapter_id: string; chapter_kind: ChapterKind; chapter_number_label: string | null; chapter_title: string;
  position: number; asset_id: string;
  /** Null when the asset record no longer exists. */
  file_name: string | null;
  reason: 'missing_alt' | 'missing_asset';
  count: number;
}
export type SceneBreakStyle = '***' | 'fleuron' | 'asset';
/** How the finished book looks (kept apart from app themes). Unknown keys are preserved. */
export interface BookStyle {
  scene_break?: { style: SceneBreakStyle; asset_id?: string | null; size?: number | null };
  /** Overrides the words-per-page estimate for this book. */
  words_per_page?: number;
  [key: string]: unknown;
}

// ---- Book layout (typed per-book style: trim, margins, fonts, chapter headings, front/back matter) ----
export type NumberFormat = 'none' | 'number' | 'word' | 'roman';
export interface MatterText { include: boolean; text: string }
export interface BookLayoutSettings {
  trim: { preset: string; width_mm: number; height_mm: number };
  margins: { inner_mm: number; outer_mm: number; top_mm: number; bottom_mm: number };
  body: {
    font_family: string; font_size_pt: number; line_height: number; paragraph_style: 'indent' | 'spaced';
    /** The book's paragraph default (usually from an import); `paragraph_style` applies when it is absent. Set to null to clear. */
    para_defaults?: ParaFormat | null;
  };
  scene_break_glyph: string;
  chapter: { number_format: NumberFormat; show_title: boolean; new_page: boolean; drop_mm: number };
  matter: {
    title_page: boolean;
    copyright: MatterText; dedication: MatterText; epigraph: MatterText;
    acknowledgements: MatterText; about_author: MatterText;
  };
}
export interface BookLayoutState {
  settings: BookLayoutSettings;
  /** False while the book still uses the built-in defaults. */
  saved: boolean;
}

export interface ExportOptions {
  /** Null exports the whole book. */
  chapter_ids: string[] | null;
  title_page: boolean;
  /** A Word table-of-contents field, filled in when the file is opened in Word. */
  toc: boolean;
  /** 'book' uses the book's own style settings (page size, margins, fonts, front and back matter). */
  layout: 'manuscript' | 'clean' | 'book';
  /** What to do with each chapter's author notes. */
  notes: 'drop' | 'comments';
  /** Export even though some images have no alt text. */
  allow_missing_alt: boolean;
}
export interface EpubOptions {
  /** Null exports the whole book. */
  chapter_ids: string[] | null;
  allow_missing_alt: boolean;
}
export interface EpubPreviewPage {
  id: string;
  kind: 'cover' | 'title' | 'matter' | 'chapter';
  title: string;
  /** An HTML fragment generated by the exporter; images are data: URLs. */
  html: string;
}
export interface EpubPreview {
  css: string;
  pages: EpubPreviewPage[];
}
export interface PrintOptions {
  /** Null prints the whole book. */
  chapter_ids: string[] | null;
  /** A table of contents (titles and links, no page numbers). */
  toc: boolean;
  /** Running page numbers through @page margin boxes (only engines that support them draw them). */
  page_numbers: boolean;
}
export interface PrintDocument {
  title: string;
  /** A complete, standalone HTML document (CSS paged media, images as data: URLs, CSP). */
  html: string;
  page_w_mm: number;
  page_h_mm: number;
  margin_inner_mm: number;
  margin_outer_mm: number;
  margin_top_mm: number;
  margin_bottom_mm: number;
  chapters: number;
  warnings: string[];
}
// ---- Published wiki (spoiler-aware static site) ----
export type WikiHorizon = { kind: 'everything' } | { kind: 'book'; id: string } | { kind: 'chapter'; id: string };
export interface WikiSiteOptions {
  horizon: WikiHorizon;
  /** Per-book entry state text (author-facing; off unless chosen). */
  include_states: boolean;
  include_relationships: boolean;
  include_timeline: boolean;
  /** A theme id: built in or from the themes folder. */
  theme: string;
}
export interface WikiEntryStatus { id: string; name: string; type: EntryType; reveal_chapter_id: string | null; included: boolean }
export interface WikiNameMention { withheld_name: string; pages: string[] }
/** What the site would contain. Names of withheld entries are for the author only and are never written into the site. */
export interface WikiSiteReport {
  horizon_label: string;
  entries: WikiEntryStatus[];
  included: number; withheld: number;
  relationships_included: number; relationships_withheld: number;
  memberships_included: number; memberships_withheld: number;
  events_included: number; events_withheld: number;
  states_included: number;
  name_mentions: WikiNameMention[];
  warnings: string[];
  pages: number; files: number; bytes: number;
}
export interface WikiExportResult {
  path: string; kind: 'folder' | 'zip'; files: number; bytes: number; included: number; withheld: number; warnings: string[];
}

export interface ExportResult {
  /** False when nothing was written because images lack alt text (see `missing_alt`). */
  saved: boolean;
  path: string | null;
  bytes: number;
  chapters: number;
  missing_alt: MissingAlt[];
  warnings: string[];
}

export interface BackupCounts {
  chapters: number; words: number; entries: number; assets: number; asset_files: number; theme_files: number;
}
export interface BackupManifest {
  app: string; format: number; app_version: string; schema_version: number; created_at: string;
  kind: 'manual' | 'auto' | 'pre-restore' | 'safety' | string; counts: BackupCounts;
}
export interface BackupInfo { path: string; file_name: string; size: number; manifest: BackupManifest }
/** A backup to read: a file the user picked, or an automatic/pre-restore backup by bare file name. */
export type BackupRef = { kind: 'file'; path: string } | { kind: 'named'; name: string };
export interface BackupPreview { file_name: string; size: number; manifest: BackupManifest; current: BackupCounts }
export interface RestoreReport { pre_restore: BackupInfo; restored: BackupManifest }
export interface BackupFile { name: string; kind: 'auto' | 'pre-restore' | 'safety'; size: number; created_at: string }
export interface BackupStatus {
  dir: string; keep_auto: number; last_auto_at: string | null; last_manual_at: string | null; backups: BackupFile[];
}

/** TEMPORARY: what was found of the old WorldForge book (desktop). */
export interface LegacyFound { dir: string; old: BackupCounts; current: BackupCounts }

// ---- Maps (coordinates are normalized 0..1) ----
export type MapPoint = [number, number];
export type PathKind = 'road' | 'river' | 'border' | 'route' | 'other';
export type PinIcon = 'pin' | 'city' | 'town' | 'castle' | 'tower' | 'ruin' | 'cave' | 'mountain' | 'port' | 'camp' | 'star' | 'flag';
export interface MapRecord {
  id: string; world_id: string; name: string; parent_map_id: string | null; entry_id: string | null;
  image_asset_id: string | null; scale_note: string | null; created_at: string; updated_at: string;
}
export interface MapSummary {
  id: string; name: string; parent_map_id: string | null; entry_id: string | null; entry_name: string | null;
  image_asset_id: string | null; pin_count: number; region_count: number; path_count: number;
}
export interface MapInput {
  name: string; image_asset_id?: string | null; parent_map_id?: string | null; entry_id?: string | null;
  scale_note?: string | null;
}
/** Omitted keys are unchanged; null clears. The entry must be a place, in the same world. */
export interface MapUpdate {
  name?: string; image_asset_id?: string | null; parent_map_id?: string | null; entry_id?: string | null;
  scale_note?: string | null;
}
export interface MapPin {
  id: string; map_id: string; entry_id: string | null; label: string; x: number; y: number; icon: PinIcon | null;
}
export interface PinInput { label: string; x: number; y: number; icon?: PinIcon | null; entry_id?: string | null }
export interface PinUpdate { label?: string; x?: number; y?: number; icon?: PinIcon | null; entry_id?: string | null }
export interface MapRegion {
  id: string; map_id: string; entry_id: string | null; label: string; points: MapPoint[]; fill: string | null;
}
export interface RegionInput { label: string; points: MapPoint[]; fill?: string | null; entry_id?: string | null }
export interface RegionUpdate { label?: string; points?: MapPoint[]; fill?: string | null; entry_id?: string | null }
export interface MapPath {
  id: string; map_id: string; entry_id: string | null; label: string | null; kind: PathKind; points: MapPoint[];
  style: string | null;
}
export interface PathInput {
  label?: string | null; kind: PathKind; points: MapPoint[]; style?: string | null; entry_id?: string | null;
}
export interface PathUpdate {
  label?: string | null; kind?: PathKind; points?: MapPoint[]; style?: string | null; entry_id?: string | null;
}
export interface MapDetail { map: MapRecord; pins: MapPin[]; regions: MapRegion[]; paths: MapPath[] }
export interface EntryMapItem {
  map_id: string; map_name: string; kind: 'pin' | 'region' | 'path'; item_id: string; label: string | null; x: number; y: number;
}
export interface EntryMaps { maps: { id: string; name: string }[]; items: EntryMapItem[] }

// ---- Canvas boards (board units: one unit is a pixel at zoom 1) ----
export type BoardItemKind = 'note' | 'entry' | 'image';
export type BoardColor = 'yellow' | 'green' | 'blue' | 'pink' | 'orange' | 'purple' | 'gray' | 'white';
export interface BoardRecord {
  id: string; world_id: string; name: string; view_cx: number; view_cy: number; view_zoom: number;
  created_at: string; updated_at: string;
}
export interface BoardSummary { id: string; name: string; item_count: number; link_count: number; updated_at: string }
export interface BoardItem {
  id: string; board_id: string; kind: BoardItemKind; x: number; y: number; width: number; height: number; z: number; pinned: boolean;
  text: string | null; color: BoardColor | null;
  entry_id: string | null; entry_name: string | null; entry_type: EntryType | null; entry_slug: string | null;
  entry_summary: string | null;
  asset_id: string | null; asset_alt: string | null; asset_width: number | null; asset_height: number | null;
}
/** Arrowheads of a connector, read from its `from` item to its `to` item: none, at the `to` end, at the `from` end, or both. */
export type LinkDirection = 'none' | 'forward' | 'back' | 'both';
export interface BoardLink { id: string; board_id: string; from_item_id: string; to_item_id: string; label: string | null; direction: LinkDirection }
/** Items come back in stacking order, back to front. */
export interface BoardDetail { board: BoardRecord; items: BoardItem[]; links: BoardLink[] }
export interface BoardItemInput {
  kind: BoardItemKind; x: number; y: number; width?: number; height?: number; text?: string | null;
  color?: BoardColor | null; entry_id?: string | null; asset_id?: string | null;
}
/** Omitted keys are unchanged; null clears text or colour. */
export interface BoardItemUpdate {
  x?: number; y?: number; width?: number; height?: number; z?: number; pinned?: boolean; text?: string | null; color?: BoardColor | null;
}
/** An item as it was, to put back with the same id (undo of a delete). */
export interface BoardItemRestore {
  id: string; kind: BoardItemKind; x: number; y: number; width: number; height: number; z: number; pinned: boolean;
  text: string | null; color: BoardColor | null; entry_id: string | null; asset_id: string | null;
}
/** A layering change: to the very front or back, or one step past the nearest item that is not selected. */
export type LayerOp = 'front' | 'back' | 'forward' | 'backward';
/** An item's stacking order after a reorder. */
export interface ItemZ { id: string; z: number }
export interface BoardLinkRestore { id: string; from_item_id: string; to_item_id: string; label: string | null; direction?: LinkDirection }
export interface BoardRestored { items: BoardItem[]; links: BoardLink[] }
export interface BoardUpdate { name?: string; view_cx?: number; view_cy?: number; view_zoom?: number }
/** A position change; a resize also carries the new size. */
export interface ItemMove { id: string; x: number; y: number; width?: number; height?: number }
export interface EntryBoardRef { id: string; name: string }

// ---- Draggable graph and family tree (manual node positions, keyed by entry id) ----
export type LayoutView = 'graph' | 'family';
/** Graph: the pinned position. Family: an offset added to the computed position. */
export interface NodePosition { node_key: string; x: number; y: number }

// ---- Per-book entry state and the series bible ----
/** Limits enforced in Rust; mirrored here for maxlength attributes. */
export const BOOK_STATE_LIMITS = { role: 60, status: 60, summary: 5000 } as const;
/** An entry's state in one book (how it looks or stands there), in story order of the books. */
export interface BookState {
  id: string; entry_id: string; book_id: string; book_title: string; series_order: number;
  role: string | null; summary: string | null; status: string | null; created_at: string; updated_at: string;
}
/** The chapter an entry is revealed at (its reveal point), with the book it is in. */
export interface RevealPoint {
  chapter_id: string; book_id: string; book_title: string; series_order: number;
  kind: ChapterKind; number_label: string | null; title: string;
}
/** The same state seen from the book's side. */
export interface BookEntryState {
  id: string; entry_id: string; entry_name: string; entry_slug: string; entry_type: EntryType; book_id: string;
  role: string | null; summary: string | null; status: string | null; updated_at: string;
}
export interface BibleBook { book_id: string; title: string; series_order: number }
export interface BibleCell {
  book_id: string; mention_count: number; chapter_count: number; role: string | null; status: string | null; has_summary: boolean;
}
export interface BibleFirst {
  book_id: string; book_title: string; chapter_id: string; kind: ChapterKind; number_label: string | null; title: string;
  /** 0-based position of the chapter in the world's story order. */
  rank: number;
}
export interface BibleRow {
  entry_id: string; name: string; slug: string; type: EntryType;
  /** Every other name the entry goes by (for alias-aware filtering). */
  aliases: string[];
  first: BibleFirst | null;
  /** Only books with mentions or a state. */
  cells: BibleCell[];
}
export interface SeriesBible { books: BibleBook[]; rows: BibleRow[] }

// ---- Wiki: templates, links, tags, index, search ----
export type FieldKind = 'text' | 'longtext' | 'number' | 'entry-link' | 'select' | 'list';
/** One item of a 'list' field: short text and an optional note. Stored as an array in the entry's fields. */
export interface ListItem { text: string; note?: string }
export interface TemplateField {
  /** lowercase letters, digits and underscores; starts with a letter. */
  key: string;
  label: string;
  kind: FieldKind;
  placeholder?: string;
  help?: string;
  /** entry-link only: the entry types that may be linked (empty or missing = any). */
  entry_types?: EntryType[];
  /** select only. */
  options?: string[];
}
export interface TemplateSection { title: string; prompt?: string }
export interface TemplateDefinition {
  subtype?: string;
  description?: string;
  fields: TemplateField[];
  sections: TemplateSection[];
}
/** An author-made template as stored (entry_templates). */
export interface TemplateRecord {
  id: string; world_id: string; type: EntryType; name: string; definition: TemplateDefinition;
  created_at: string; updated_at: string;
}
export interface TemplateInput { type: EntryType; name: string; definition: TemplateDefinition }
export interface TemplateUpdate { type?: EntryType; name?: string; definition?: TemplateDefinition }

export interface LinkTarget { id: string; name: string; slug: string; type: EntryType; summary: string | null }
/** A `[[link]]` an entry's body makes; target is null when it matches no entry (a broken link). */
export interface EntryLinkRow { target_text: string; target: LinkTarget | null }
export interface Backlink {
  source_id: string; source_name: string; source_slug: string; source_type: EntryType;
  source_summary: string | null; texts: string[];
}
export interface BrokenLink {
  source_id: string; source_name: string; source_slug: string; source_type: EntryType; target_text: string;
}
export interface SlugResolution { entry_id: string; slug: string; redirected: boolean }

export interface Tag { id: string; name: string; count: number }
export interface IndexEntry {
  id: string; type: EntryType; name: string; slug: string; subtype: string | null; summary: string | null;
  updated_at: string; tags: Tag[];
}
export type IndexSort = 'name' | 'recent';

export type SearchScope = 'all' | 'entries' | 'chapters' | 'facts';
/** A story-lens fact whose text matched; open it at `/lens?mode=fact&fact=<id>`. */
export interface FactHit {
  id: string;
  /** Matches wrapped in \u0001 ... \u0002; split with snippetParts(). Never render as HTML. */
  snippet: string;
  is_true: boolean; about_entry_id: string | null; about_entry_name: string | null;
}
export interface EntryHit {
  id: string; name: string; slug: string; type: EntryType; summary: string | null;
  /** Matches wrapped in \u0001 ... \u0002; split with snippetParts(). Never render as HTML. */
  snippet: string;
}
export interface ViaEntry { entry_id: string; name: string; mention_count: number }
export interface ChapterHit {
  chapter_id: string; book_id: string; book_title: string; kind: ChapterKind; number_label: string | null;
  title: string; position: number; snippet: string | null; via_entries: ViaEntry[];
}
export interface SearchResults { entries: EntryHit[]; chapters: ChapterHit[]; facts: FactHit[] }
export interface FoundEntry { entry_id: string; name: string; slug: string; type: EntryType; matched: string; terms: string[] }
export interface ManuscriptFind { entries: FoundEntry[]; chapters: ChapterHit[] }

// ---- Family lines (IDEA.md 4.9.1) ----
export type FamilyLinkKind = 'biological' | 'adoptive' | 'step' | 'foster' | 'guardian';
export type PartnershipKind = 'marriage' | 'partnership' | 'betrothal' | 'other';
export type EndReason = 'divorce' | 'death' | 'separation' | 'annulment' | 'other';
export interface FamilyLink {
  id: string; parent_id: string; child_id: string; kind: FamilyLinkKind; child_order: number | null;
  start_chapter_id: string | null; end_chapter_id: string | null; notes: string | null;
}
export interface FamilyLinkInput {
  parent_id: string; child_id: string; kind?: FamilyLinkKind; child_order?: number | null;
  start_chapter_id?: string | null; end_chapter_id?: string | null; notes?: string | null;
}
/** Omitted keys are unchanged; null clears. */
export interface FamilyLinkUpdate {
  kind?: FamilyLinkKind; child_order?: number | null; start_chapter_id?: string | null; end_chapter_id?: string | null; notes?: string | null;
}
export interface EntryFamilyLink extends FamilyLink { other_entry_id: string; other_name: string; entry_is_parent: boolean }
export interface Partnership {
  id: string; entry_a_id: string; entry_b_id: string; kind: PartnershipKind;
  start_chapter_id: string | null; end_chapter_id: string | null; end_reason: EndReason | null; notes: string | null;
}
export interface PartnershipInput {
  entry_a_id: string; entry_b_id: string; kind?: PartnershipKind; start_chapter_id?: string | null;
  end_chapter_id?: string | null; end_reason?: EndReason | null; notes?: string | null;
}
export interface PartnershipUpdate {
  kind?: PartnershipKind; start_chapter_id?: string | null; end_chapter_id?: string | null; end_reason?: EndReason | null; notes?: string | null;
}
export interface EntryPartnership extends Partnership { other_entry_id: string; other_name: string }
export interface FamilyNode { id: string; name: string; slug: string; profile_asset_id: string | null; born: string | null; died: string | null }
export type SiblingKind = 'full' | 'half' | 'step';
export interface SiblingLink { id: string; entry_a_id: string; entry_b_id: string; kind: SiblingKind; notes: string | null }
export interface SiblingLinkInput { entry_a_id: string; entry_b_id: string; kind?: SiblingKind; notes?: string | null }
export interface SiblingLinkUpdate { kind?: SiblingKind; notes?: string | null }
export interface EntrySiblingLink extends SiblingLink { other_entry_id: string; other_name: string }
export interface SiblingSuggestion { entry_id: string; name: string; slug: string; kind: SiblingKind }
export interface FamilyGraph { focus_id: string; nodes: FamilyNode[]; links: FamilyLink[]; partnerships: Partnership[]; sibling_links: SiblingLink[]; truncated_from?: number | null }
export interface Relative { id: string; name: string; slug: string }
export interface LinkedRelative extends Relative { kind: FamilyLinkKind; link_id: string }
export interface PartnerRelative extends Relative { kind: PartnershipKind; ended: boolean; end_reason: EndReason | null; partnership_id: string }
export interface CharacterRelatives {
  parents: LinkedRelative[]; partners: PartnerRelative[]; children: LinkedRelative[];
  siblings: Relative[]; half_siblings: Relative[]; step_siblings: Relative[];
  grandparents: Relative[]; aunts_uncles: Relative[]; cousins: Relative[]; in_laws: Relative[];
}

// ---- Place hierarchy (IDEA.md 4.9.2) ----
export interface PlaceRef { id: string; name: string; slug: string; subtype: string | null }
export interface PlaceChild extends PlaceRef { summary: string | null; child_count: number }
export interface PlaceTreeNode extends PlaceRef { summary: string | null; children: PlaceTreeNode[] }
export interface PlaceOccupant {
  entry_id: string; name: string; slug: string; type: EntryType; relationship_id: string; label: string | null;
  description: string | null; start_chapter_id: string | null; end_chapter_id: string | null;
}
export interface PlaceConnections { residents: PlaceOccupant[]; rulers: PlaceOccupant[]; based_here: PlaceOccupant[] }

// ---- World audit (lite) ----
export type AuditSeverity = 'warning' | 'info';
export type AuditCheckId =
  | 'broken_links' | 'date_order' | 'missing_alt' | 'alias_collision' | 'unknown_name_candidate'
  | 'unmentioned_entry' | 'isolated_entry' | 'ambiguous_aliases' | 'system_no_limits' | 'timeline_order' | 'state_without_mentions'
  | 'knowledge_before_fact' | 'knowledge_before_reveal' | 'knowledge_chapter_cleared';
/** A chapter with how often a name occurs in it (count is 0 when not applicable). */
export interface AuditChapterRef {
  chapter_id: string; kind: ChapterKind; number_label: string | null; title: string; count: number;
}
/** Where to jump to see the problem. */
export type AuditTarget =
  | { kind: 'entry'; entry_id: string }
  | { kind: 'wiki_link'; entry_id: string; text: string }
  | { kind: 'asset'; asset_id: string; entry_id: string | null; chapter_id: string | null }
  | { kind: 'name_candidate'; name: string; count: number; chapters: AuditChapterRef[] }
  | { kind: 'ambiguous_review'; count: number }
  | { kind: 'timeline_event'; event_id: string }
  | { kind: 'fact'; fact_id: string };
export interface AuditFinding {
  check_id: AuditCheckId;
  /** Stable id or text the dismissal keys on. */
  subject_key: string;
  severity: AuditSeverity;
  title: string;
  message: string;
  target: AuditTarget;
  dismissed: boolean;
}
export interface AuditCheckResult {
  check_id: AuditCheckId;
  label: string;
  /** Active (not dismissed) findings. */
  count: number;
  dismissed_count: number;
  /** Active findings first; dismissed ones follow only when they were asked for. */
  findings: AuditFinding[];
}
export interface AuditReport {
  world_id: string;
  ran_at: string;
  checks: AuditCheckResult[];
  total_count: number;
  dismissed_count: number;
  /** Dismissals whose subject no longer produces a finding. */
  stale_dismissal_count: number;
}
export interface AuditDismissal { check_id: AuditCheckId; subject_key: string; dismissed_at: string }

// ---- Timeline and calendars ----
/** A story-time date. `era` is an era id; month and day may be null (imprecise); a day needs a month. */
export interface StoryDate { era: string | null; year: number; month: number | null; day: number | null }
export interface CalendarMonth { name: string; days: number }
export interface CalendarEra { id: string; name: string; direction: 'up' | 'down'; offset: number }
export interface CalendarRecord {
  id: string; world_id: string; name: string; months: CalendarMonth[]; weekdays: string[]; eras: CalendarEra[];
  is_default: boolean; created_at: string; updated_at: string;
}
/** An era with a blank id is new (the backend assigns one). */
export interface CalendarInput {
  name: string; months: CalendarMonth[]; weekdays: string[]; eras: CalendarEra[]; is_default?: boolean;
  /** Rewrite stored dates to follow their months when months are moved, inserted or removed (matched by name). */
  remap_dates?: boolean;
}
/** Start of the backend's refusal when an edit would change which month stored dates mean. */
export const MONTHS_MOVED_PREFIX = 'Months moved:';
export interface TimelineEntryRef { id: string; name: string; type: EntryType }
export interface TimelineEvent {
  id: string; world_id: string; calendar_id: string; title: string; summary: string | null;
  start: StoryDate; end: StoryDate | null;
  /** Formatted range, e.g. "3 Mirrel 3019 Third Age". */
  label: string;
  /** Year heading the event is grouped under, e.g. "3019 Third Age". */
  group: string;
  /** First day the event can cover, numbered within its calendar (absolute year x days per year + days elapsed). */
  from_day: number;
  /** One past the last day it can cover. */
  to_day: number;
  /** The start (or end) has no day, so the span is a range of possible days. */
  uncertain: boolean;
  entry: TimelineEntryRef | null;
  chapter_id: string | null;
  participants: TimelineEntryRef[];
  updated_at: string;
}
export interface TimelineEventInput {
  calendar_id?: string | null; title: string; summary?: string | null; start: StoryDate; end?: StoryDate | null;
  entry_id?: string | null; chapter_id?: string | null; participant_ids: string[];
}
export interface LifeDate { calendar_id: string; date: StoryDate; label: string }
export interface LifeDates { born: LifeDate | null; died: LifeDate | null }
export interface AgeInfo {
  min: number; max: number; status: 'alive' | 'after_death' | 'before_birth' | 'unknown'; text: string;
  /** Calendars that cut the year differently were compared by share of the year: show it as approximate. */
  approx: boolean;
  /** Why the age is approximate or unknown. */
  note: string | null;
}

// ---- Story lens: who knows what ----
/** Limits enforced in Rust; mirrored here for maxlength attributes. */
export const KNOWLEDGE_LIMITS = { text: 2000, how: 300, notes: 2000 } as const;
export type Stance = 'knows' | 'believes' | 'suspects';
export const STANCES: Stance[] = ['knows', 'believes', 'suspects'];
/** A secret, lie or rumour that belongs to the world. A null chapter is open ("from the start"). */
export interface Fact {
  id: string; world_id: string; about_entry_id: string | null; about_entry_name: string | null; text: string;
  is_true: boolean; from_chapter_id: string | null; reveal_chapter_id: string | null; knower_count: number;
  created_at: string; updated_at: string;
}
export interface FactEdit {
  text: string; about_entry_id: string | null; is_true: boolean; from_chapter_id: string | null; reveal_chapter_id: string | null;
}
export interface Knowledge {
  id: string; fact_id: string; entry_id: string; entry_name: string; learned_chapter_id: string | null;
  /** The learned-at chapter was deleted and has not been set again. */
  learned_cleared: boolean; stance: Stance; how: string | null; notes: string | null; created_at: string; updated_at: string;
}
export interface KnowledgeEdit { learned_chapter_id: string | null; stance: Stance; how: string | null; notes: string | null }
export interface CharacterKnowledge { record: Knowledge; fact: Fact; reader_knows: boolean }
export interface FactKnowers { fact: Fact; reader_knows: boolean; knowers: Knowledge[] }
export interface IronyGap { fact: Fact; stance: Stance | null; learned_chapter_id: string | null }

// ---- Moving a world, series or book between computers ----
export type TransferScope = { kind: 'world'; world_id: string } | { kind: 'book'; world_id: string; book_id: string };
export type ImportMode = 'replace' | 'copy';
/** How the copy on this computer relates to a file. */
export type SyncState = 'new_here' | 'identical' | 'in_sync' | 'local_changed' | 'diverged' | 'never_transferred';
export interface TransferCounts { books: number; chapters: number; entries: number; images: number; boards: number }
export interface TransferManifest {
  format: number; app: string; schema_version: number; scope_kind: 'world' | 'book'; world_id: string; world_name: string;
  is_series: boolean; book_id: string | null; book_title: string | null; exported_at: string; based_on: string | null; counts: TransferCounts; fingerprint: string;
}
export interface TransferLocal { exists: boolean; books: number; chapters: number; entries: number; images: number; last_change: string | null }
export interface TransferPreview {
  manifest: TransferManifest; local: TransferLocal; state: SyncState; last_synced_at: string | null;
  file_older: boolean; id_conflict: boolean; can_replace: boolean;
}
export interface TransferReport { world_id: string; book_id: string | null; mode: ImportMode; replaced: boolean; counts: TransferCounts }
