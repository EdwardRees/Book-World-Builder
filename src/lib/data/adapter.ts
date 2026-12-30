import type { OpenTarget, SaveTarget } from '../files';
import type {
  TransferScope, TransferManifest, TransferPreview, TransferReport, ImportMode,
  BreakdownUpdate,
  AliasKind, AliasUpdate, AmbiguousReviewItem, Appearance, ChapterAmbiguous, ChapterEntryMention,
  Entry, EntryGroup, EntryLayout, EntrySummary, EntryType, EntryUpdate, LayoutSlot, WorldAlias,
  TemplateRecord, TemplateInput, TemplateUpdate, EntryLinkRow, Backlink, BrokenLink, SlugResolution, Tag, IndexEntry, IndexSort,
  SearchScope, SearchResults, ManuscriptFind,
  GlossaryInput, GlossaryTerm, GlossaryUpdate, SpellCheckResult,
  CharacterMembership, EntryRelationship, Graph, GroupMember, KindSuggestion, Membership, MembershipInput,
  MembershipUpdate, Relationship, RelationshipInput, RelationshipUpdate, WorldChapter,
  EntryMaps, MapDetail, MapInput, MapPath, MapPin, MapRecord, MapRegion, MapSummary, MapUpdate, PathInput, PathUpdate,
  PinInput, PinUpdate, RegionInput, RegionUpdate,
  BoardDetail, BoardItem, BoardItemInput, BoardItemRestore, BoardItemUpdate, BoardLink, BoardLinkRestore, BoardRecord, BoardRestored, BoardSummary, BoardUpdate, EntryBoardRef, ItemMove, ItemZ, LayerOp, LinkDirection, LayoutView, NodePosition,
  BookEntryState, BookState, RevealPoint, SeriesBible,
  CharacterKnowledge, Fact, FactEdit, FactKnowers, IronyGap, Knowledge, KnowledgeEdit,
  CharacterRelatives, EntryFamilyLink, EntryPartnership, FamilyGraph, FamilyLink, FamilyLinkInput, FamilyLinkUpdate, Partnership, SiblingLink, SiblingLinkInput, SiblingLinkUpdate, EntrySiblingLink, SiblingSuggestion,
  PartnershipInput, PartnershipUpdate, PlaceChild, PlaceConnections, PlaceRef, PlaceTreeNode,
  AuditCheckId, AuditDismissal, AuditReport,
  AgeInfo, CalendarInput, CalendarRecord, LifeDates, StoryDate, TimelineEvent, TimelineEventInput,
  Asset, AssetUsage, ThemeList, UserTheme, BookInfo, BookLayoutSettings, BookLayoutState, BookStyle, BookSummary, BookUpdate, DeleteBookReport, DeleteImpact, DeleteReport, ShelfWorld, MatchCandidate, JoinPreview, JoinChoice, MissingAlt, BackupInfo, BackupPreview, BackupRef, BackupStatus, LegacyFound, RestoreReport, ExportOptions, ExportResult, WikiExportResult, WikiSiteOptions, WikiSiteReport, EpubOptions, EpubPreview, PrintDocument, PrintOptions, Chapter, ChapterKind, ChapterMeta, ChapterOverview, ChapterSummary, ImportChapterInput, ImportPreview, ParaFormat, ReplaceEdit, ReplaceResult, Revision, SaveResult
} from '$lib/types';

type DeepPartial<T> = { [K in keyof T]?: T[K] extends object ? DeepPartial<T[K]> : T[K] };

/** The single interface the UI uses for data. Never call invoke() elsewhere. */
export interface DataAdapter {
  /** The active book (the persisted choice, else the first book in story order). */
  getBook(): Promise<BookInfo>;
  /** Books of the world in story order, with chapter and word totals. */
  listBooks(worldId: string): Promise<BookSummary[]>;
  /** Appended at the end of the story order. Title is required. */
  createBook(worldId: string, title: string, subtitle?: string | null, author?: string | null): Promise<BookInfo>;
  /** Every world with its books, oldest world first: standalone books and series. */
  listShelf(): Promise<ShelfWorld[]>;
  /** A new book in a world of its own. Title is required. */
  createStandaloneBook(title: string, subtitle?: string | null, author?: string | null): Promise<BookInfo>;
  /** Names a world as a series (1 to 80 characters); a one-book world becomes a series too. */
  nameSeries(worldId: string, name: string): Promise<ShelfWorld>;
  /** What joining the book into the target world would do (matches to decide on, entries that move). Changes nothing. */
  previewJoin(bookId: string, targetWorldId: string): Promise<JoinPreview>;
  /** A dry run of joinSeries with the same arguments: resolves when the join would go through, rejects with the join's
   *  own refusal otherwise. Changes nothing; call it before the safety backup so a refused join leaves no backup. */
  checkJoin(bookId: string, targetWorldId: string, choices: JoinChoice[], newSeriesName?: string | null): Promise<void>;
  /** Moves the book into the target world with one choice per matched entry. A one-book target becomes a series
   *  (named newSeriesName). Take the safety backup first. */
  joinSeries(bookId: string, targetWorldId: string, choices: JoinChoice[], newSeriesName?: string | null): Promise<ShelfWorld>;
  /** Takes a book out of its series (a world with 2+ books) into a new standalone world named after it, with copies of
   *  the entries it uses; the series keeps everything. Resolves to the new world. Take the safety backup first. */
  leaveSeries(bookId: string): Promise<ShelfWorld>;
  /** Desktop: writes a safety-<time>.zip into the backups folder (listed on the Backup page, never rotated away) and
   *  resolves to its file name. Web: resolves to null at once (it relies on transactions). */
  safetyBackup(): Promise<string | null>;
  /** Desktop: deletes image files no asset record refers to (left behind when a world is deleted). Web: resolves at
   *  once (images live in the database and go with their rows). */
  purgeOrphanAssets(): Promise<void>;
  /** Must list every book of the world exactly once; renumbers 1..n. */
  reorderBooks(worldId: string, orderedIds: string[]): Promise<BookSummary[]>;
  /** What deleting would remove (for the confirmation). */
  bookDeleteImpact(bookId: string): Promise<DeleteImpact>;
  /** Needs confirm=true; refuses the world's last book. Chapters go with it, links to them are cleared. */
  deleteBook(bookId: string, confirm: boolean): Promise<DeleteBookReport>;
  /** Persists the active book and returns it. */
  setActiveBook(bookId: string): Promise<BookInfo>;
  /** Title, author and trim size ('5x8', '5.5x8.5'; inches). Rejects an invalid trim size. */
  updateBook(bookId: string, update: BookUpdate): Promise<BookInfo>;
  /**
   * Sets (or, with a null asset, removes) the book's cover image. Needs alt text: `alt` is saved on the asset, or the
   * asset's own is used; with neither it is refused. Returns the alt text.
   */
  setBookCover(bookId: string, assetId: string | null, alt?: string | null): Promise<string | null>;
  getBookStyle(bookId: string): Promise<BookStyle>;
  /** Merge patch: given keys are replaced, null removes a key, other keys are kept. Returns the new config. */
  updateBookStyle(bookId: string, patch: Partial<Record<keyof BookStyle, unknown>>): Promise<BookStyle>;
  /** The book's typed style settings (page size, margins, fonts, chapter headings, front/back matter); defaults when none are saved. */
  getBookLayout(bookId: string): Promise<BookLayoutState>;
  /** Merge patch (nested objects merge); validated as a whole. Rejects with a readable message and saves nothing when invalid. */
  updateBookLayout(bookId: string, patch: DeepPartial<BookLayoutSettings>): Promise<BookLayoutState>;
  /** Removes the saved settings; returns the built-in defaults. */
  resetBookLayout(bookId: string): Promise<BookLayoutState>;
  listChapters(bookId: string): Promise<ChapterSummary[]>;
  listChapterOverview(bookId: string): Promise<ChapterOverview[]>;
  getChapter(id: string): Promise<Chapter>;
  createChapter(args: {
    bookId: string; kind: ChapterKind; numberLabel?: string | null; title: string; afterId?: string | null;
  }): Promise<ChapterSummary>;
  updateChapterMeta(id: string, meta: ChapterMeta): Promise<ChapterSummary>;
  /** POV must be a character and location a place in the book's world; rejects otherwise. */
  updateChapterBreakdown(id: string, update: BreakdownUpdate): Promise<Chapter>;
  saveChapterContent(id: string, contentJson: string): Promise<SaveResult>;
  /** Whole-book replace: every edit applies or none does (each chapter must still have its `expected_updated_at`); each changed chapter is snapshotted first. */
  replaceInChapters(bookId: string, edits: ReplaceEdit[]): Promise<ReplaceResult[]>;
  reorderChapters(bookId: string, orderedIds: string[]): Promise<ChapterSummary[]>;
  deleteChapter(id: string): Promise<ChapterSummary[]>;
  createManualRevision(id: string): Promise<void>;
  listRevisions(chapterId: string): Promise<Revision[]>;
  restoreRevision(revisionId: string): Promise<Chapter>;
  /**
   * Parses a .docx/.odt and proposes chapters. `path` is a desktop path, or the picked file's bytes in a browser. Pictures in the file are stored as
   * assets of `worldId` here, so the preview already refers to them by id.
   */
  previewImport(path: OpenTarget, worldId: string): Promise<ImportPreview>;
  commitImport(args: {
    bookId: string; sourceName: string; format: 'docx' | 'odt'; trackedChangesFound: boolean; chapters: ImportChapterInput[];
    /** The preview's `para_default`: becomes the book's paragraph default unless the book already has chapters and one. */
    paraDefault?: ParaFormat | null;
  }): Promise<ChapterSummary[]>;

  // ---- Entries, aliases, mentions ----
  createEntry(worldId: string, type: EntryType, name: string): Promise<Entry>;
  getEntry(id: string): Promise<Entry>;
  listEntries(worldId: string, type?: EntryType | null): Promise<EntrySummary[]>;
  reorderEntries(worldId: string, type: EntryType, orderedIds: string[]): Promise<EntrySummary[]>;
  clearEntryOrder(worldId: string, type: EntryType): Promise<EntrySummary[]>;
  listEntryGroups(worldId: string): Promise<EntryGroup[]>;
  createEntryGroup(worldId: string, type: EntryType, name: string): Promise<EntryGroup>;
  renameEntryGroup(id: string, name: string): Promise<EntryGroup>;
  deleteEntryGroup(id: string): Promise<void>;
  setEntryGroupCollapsed(id: string, collapsed: boolean): Promise<EntryGroup>;
  /** Stores a type's whole arrangement (group order, members, ungrouped) atomically; see `save_entry_layout`. */
  saveEntryLayout(worldId: string, type: EntryType, slots: LayoutSlot[]): Promise<EntryLayout>;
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

  // ---- Wiki: templates, links, tags, index, search ----
  /** The author's own templates (built-in ones ship as JSON files in the app). */
  listTemplates(worldId: string): Promise<TemplateRecord[]>;
  /** Rejects with a readable reason when the definition is invalid or the name is taken. */
  createTemplate(worldId: string, input: TemplateInput): Promise<TemplateRecord>;
  updateTemplate(id: string, update: TemplateUpdate): Promise<TemplateRecord>;
  /** Entries using it keep their field values and fall back to the default template for their type. */
  deleteTemplate(id: string): Promise<void>;
  /** The [[links]] in an entry's body with what each resolves to (null target = broken). */
  entryLinks(entryId: string): Promise<EntryLinkRow[]>;
  /** Entries linking to this one, grouped by source. */
  entryBacklinks(entryId: string): Promise<Backlink[]>;
  /** Every unresolved [[link]] in the world (for the world audit). */
  brokenLinks(worldId: string): Promise<BrokenLink[]>;
  /** Looks up a wiki URL slug: current slugs, then old ones (redirected: true means "go to the new slug"). */
  resolveSlug(worldId: string, slug: string): Promise<SlugResolution | null>;
  /** The earliest chapter (story order) that mentions the entry. */
  firstAppearance(entryId: string): Promise<Appearance | null>;
  listTags(worldId: string): Promise<Tag[]>;
  entryTags(entryId: string): Promise<Tag[]>;
  /** Tags the entry, creating the tag if needed (names are unique ignoring case). Returns the entry's tags. */
  addEntryTag(entryId: string, name: string): Promise<Tag[]>;
  removeEntryTag(entryId: string, tagId: string): Promise<Tag[]>;
  renameTag(id: string, name: string): Promise<Tag>;
  deleteTag(id: string): Promise<void>;
  /** Index pages: optionally one type and/or one tag; A-Z ('name') or most recently edited first ('recent'). */
  wikiIndex(worldId: string, opts?: { type?: EntryType | null; tagId?: string | null; sort?: IndexSort; limit?: number | null }): Promise<IndexEntry[]>;
  /** Full-text search over entries (name, aliases, summary, body) and chapters. Any input is safe. */
  search(worldId: string, query: string, scope?: SearchScope, limit?: number): Promise<SearchResults>;
  /**
   * Manuscript find. With expandAliases, a query that is exactly an entry's name or alias also finds the
   * chapters where any of that entry's aliases appear (from the mentions index).
   */
  findInManuscript(worldId: string, query: string, expandAliases?: boolean, limit?: number): Promise<ManuscriptFind>;

  // ---- Relationships, memberships, graph ----
  relationshipKinds(): Promise<KindSuggestion[]>;
  /** Both entries must exist in the same world and differ; start may not come after end in story order. */
  createRelationship(input: RelationshipInput): Promise<Relationship>;
  updateRelationship(id: string, update: RelationshipUpdate): Promise<Relationship>;
  deleteRelationship(id: string): Promise<void>;
  /** Both directions, with the other entry's name and type. */
  listEntryRelationships(entryId: string): Promise<EntryRelationship[]>;
  listWorldRelationships(worldId: string): Promise<Relationship[]>;
  /** Every chapter in the world in story order. */
  listWorldChapters(worldId: string): Promise<WorldChapter[]>;
  /** Character must be a character entry and the group a faction or family, in the same world. */
  createMembership(input: MembershipInput): Promise<Membership>;
  updateMembership(id: string, update: MembershipUpdate): Promise<Membership>;
  deleteMembership(id: string): Promise<void>;
  listCharacterMemberships(characterId: string): Promise<CharacterMembership[]>;
  /** With asOfChapterId, only members active at that chapter. */
  listGroupMembers(groupId: string, asOfChapterId?: string | null): Promise<GroupMember[]>;
  /** Relationships and memberships active as of the chapter (null = whole story). */
  getGraph(worldId: string, asOfChapterId?: string | null): Promise<Graph>;

  // ---- Glossary, settings, spell-check ----
  listGlossary(worldId: string): Promise<GlossaryTerm[]>;
  /** Rejects with a readable message when the term already exists (ignoring case). */
  createGlossaryTerm(worldId: string, input: GlossaryInput): Promise<GlossaryTerm>;
  updateGlossaryTerm(id: string, update: GlossaryUpdate): Promise<GlossaryTerm>;
  deleteGlossaryTerm(id: string): Promise<void>;
  /** Key/value app settings (values are strings). */
  listSettings(): Promise<Record<string, string>>;
  getSetting(key: string): Promise<string | null>;
  setSetting(key: string, value: string): Promise<void>;
  /** Distinct misspelled words among `words` (book language dictionary minus the world's ignore list). */
  spellCheck(bookId: string, words: string[]): Promise<SpellCheckResult>;
  spellSuggest(bookId: string, word: string, limit?: number): Promise<string[]>;

  // ---- App themes ----
  /** Valid theme files from the app data `themes/` folder; bad files come back as warnings, never errors. */
  listThemes(): Promise<ThemeList>;
  /** Opens the themes folder in the system file manager. */
  openThemesFolder(): Promise<void>;
  /** Creates (`id` null, a unique id is derived from the name) or updates a user theme. Built-in ids are refused; values are validated like the loader's. */
  saveTheme(id: string | null, name: string, variables: Record<string, string>): Promise<UserTheme>;
  /** Deletes a user theme's file (built-ins are refused). */
  deleteTheme(id: string): Promise<void>;
  /** Validates pasted theme JSON and stores it under a unique id (never replaces a theme). */
  importThemeJson(text: string): Promise<UserTheme>;
  /** Imports a `.json` file chosen with the open dialog (a path on the desktop, the file's bytes in a browser); validated in Rust. */
  importThemeFile(path: OpenTarget): Promise<UserTheme>;
  /** The saved theme (built-in or user) as pretty JSON. */
  getThemeJson(id: string): Promise<string>;
  /** Writes the saved theme's JSON to an absolute `.json` path from the save dialog. */
  exportThemeFile(id: string, destPath: SaveTarget): Promise<void>;

  // ---- Moving a world, series or book between computers ----
  /** Writes a world (a series is one) or a single book to a `.inkally-world` file and says what it holds. */
  exportTransfer(scope: TransferScope, dest: SaveTarget): Promise<TransferManifest>;
  /** Reads a `.inkally-world` file and compares it with what is here. Changes nothing. */
  inspectTransfer(file: OpenTarget): Promise<TransferPreview>;
  /** Replaces the local copy with the file's (the desktop saves a safety backup first) or adds it as a separate copy. */
  importTransfer(file: OpenTarget, mode: ImportMode): Promise<TransferReport>;

  // ---- Assets (images) ----
  /** Stores an image (png/jpeg/gif/webp, 25 MB max): copied into the app folder on the desktop, kept in the database in a browser. Identical bytes return the existing asset. */
  importAsset(worldId: string, path: OpenTarget): Promise<Asset>;
  getAsset(id: string): Promise<Asset>;
  listAssets(worldId: string): Promise<Asset[]>;
  updateAssetAlt(id: string, alt: string): Promise<Asset>;
  /** The image as a data: URL (no file path ever reaches the webview). */
  assetDataUrl(id: string): Promise<string>;
  assetUsage(id: string): Promise<AssetUsage>;
  /** Refuses (deleted: false) while the asset is referenced, unless force. */
  deleteAsset(id: string, force?: boolean): Promise<DeleteReport>;
  /** Inline images lacking alt text (or pointing at a deleted asset); export requires this to be empty. */
  imagesMissingAlt(bookId: string): Promise<MissingAlt[]>;

  // ---- Maps (coordinates normalized 0..1) ----
  listMaps(worldId: string): Promise<MapSummary[]>;
  /** The map with all its pins, regions and paths. */
  getMap(id: string): Promise<MapDetail>;
  /** The image must be an image asset and the parent map in the same world; an attached entry must be a place. */
  createMap(worldId: string, input: MapInput): Promise<MapRecord>;
  /** Rejects parent cycles. */
  updateMap(id: string, update: MapUpdate): Promise<MapRecord>;
  /** Deletes the map's pins, regions and paths; sub-maps become top-level. */
  deleteMap(id: string): Promise<void>;
  createMapPin(mapId: string, input: PinInput): Promise<MapPin>;
  updateMapPin(id: string, update: PinUpdate): Promise<MapPin>;
  deleteMapPin(id: string): Promise<void>;
  /** Regions need 3+ points, paths 2+; every coordinate 0..1. Colours: #rgb, #rrggbb or a basic colour name. */
  createMapRegion(mapId: string, input: RegionInput): Promise<MapRegion>;
  updateMapRegion(id: string, update: RegionUpdate): Promise<MapRegion>;
  deleteMapRegion(id: string): Promise<void>;
  createMapPath(mapId: string, input: PathInput): Promise<MapPath>;
  updateMapPath(id: string, update: PathUpdate): Promise<MapPath>;
  deleteMapPath(id: string): Promise<void>;
  /** Maps attached to the entry plus the pins/regions/paths that link to it, each with a location. */
  mapsForEntry(entryId: string): Promise<EntryMaps>;

  // ---- Canvas boards ----
  listBoards(worldId: string): Promise<BoardSummary[]>;
  /** The board with its items (back to front, entry and image details joined in) and connectors. */
  getBoard(id: string): Promise<BoardDetail>;
  createBoard(worldId: string, name: string): Promise<BoardRecord>;
  /** Rename, or save the view (centre and zoom). */
  updateBoard(id: string, update: BoardUpdate): Promise<BoardRecord>;
  /** Deletes the board's items and connectors only. */
  deleteBoard(id: string): Promise<void>;
  /** Notes, entry cards (one per entry per board) and images (an image asset of the world). Colours are names. */
  createBoardItem(boardId: string, input: BoardItemInput): Promise<BoardItem>;
  updateBoardItem(id: string, update: BoardItemUpdate): Promise<BoardItem>;
  /** Moves (and, when a move carries a width and height, resizes) several items at once, all or nothing. Pinned items stay put; the result lists their ids. */
  moveBoardItems(boardId: string, moves: ItemMove[]): Promise<string[]>;
  /** Also removes the item's connectors. */
  deleteBoardItem(id: string): Promise<void>;
  /** Deletes several items of the board (and their connectors) in one transaction, all or nothing. Pinned items are kept; the result lists their ids. */
  deleteBoardItems(boardId: string, ids: string[]): Promise<string[]>;
  /** Restacks the board (the chosen items keep their order relative to each other) and renumbers z as 0..n; returns the items whose z changed. */
  reorderBoardItems(boardId: string, ids: string[], op: LayerOp): Promise<ItemZ[]>;
  /**
   * Puts items and connectors back with the ids, positions, sizes and stacking order they had (undo of a delete, redo of
   * a create), validated like new ones and all or nothing. Refuses an id that is in use.
   */
  restoreBoardItems(boardId: string, items: BoardItemRestore[], links: BoardLinkRestore[]): Promise<BoardRestored>;
  /** Two different items of the board, once per pair (either direction). */
  createBoardLink(boardId: string, fromItemId: string, toItemId: string, label?: string | null, direction?: LinkDirection): Promise<BoardLink>;
  updateBoardLink(id: string, label: string | null): Promise<BoardLink>;
  /** Arrowheads: none, towards the connector's `to` item (forward), towards its `from` item (back) or both. */
  setBoardLinkDirection(id: string, direction: LinkDirection): Promise<BoardLink>;
  deleteBoardLink(id: string): Promise<void>;
  /** Boards that show the entry as a card. */
  boardsForEntry(entryId: string): Promise<EntryBoardRef[]>;

  // ---- Graph and family tree layouts ----
  /** Saved node positions of a view: pinned positions (graph) or offsets from the computed layout (family). */
  listViewLayout(worldId: string, view: LayoutView): Promise<NodePosition[]>;
  /** Inserts or replaces positions, all or nothing. Keys are entry ids of the world. */
  saveViewLayout(worldId: string, view: LayoutView, positions: NodePosition[]): Promise<void>;
  /** Deletes every saved position of the view; resolves with how many were removed. */
  resetViewLayout(worldId: string, view: LayoutView): Promise<number>;

  // ---- Per-book entry state and the series bible ----
  /** One entry's states, in story order of the books. */
  listEntryBookStates(entryId: string): Promise<BookState[]>;
  /** One book's states, entries by name. */
  listBookStates(bookId: string): Promise<BookEntryState[]>;
  /** Creates or replaces the entry's state for the book (blank fields clear). At least one of role, summary, status is required; the entry and book must share a world. */
  upsertBookState(entryId: string, bookId: string, state: { role: string | null; summary: string | null; status: string | null }): Promise<BookState>;
  deleteBookState(entryId: string, bookId: string): Promise<void>;
  /** Every entry against every book (mention counts, role, status) plus first appearances. */
  seriesBible(worldId: string): Promise<SeriesBible>;
  /** The chapter (with its book) an entry is revealed at, or null when it has none (revealed from the start). */
  entryRevealPoint(entryId: string): Promise<RevealPoint | null>;
  /** Writes the table (header and rows as shown) to a `.csv` path from the save dialog; Rust does the CSV escaping. Returns the bytes written. */
  exportBibleCsv(destPath: SaveTarget, header: string[], rows: string[][]): Promise<number>;

  // ---- Story lens: who knows what ----
  /** Every fact of the world by text, with its subject's name and how many characters know it. */
  listFacts(worldId: string): Promise<Fact[]>;
  /** Text 1 to 2000 characters. A null chapter is open (from the start); chapters and the subject entry must be in the world. */
  createFact(worldId: string, input: FactEdit): Promise<Fact>;
  updateFact(id: string, input: FactEdit): Promise<Fact>;
  /** Also removes who knows it. */
  deleteFact(id: string): Promise<void>;
  /** The entry must be a character in the fact's world. Several records per character and fact are allowed (a stance can progress). */
  createKnowledge(factId: string, entryId: string, input: KnowledgeEdit): Promise<Knowledge>;
  updateKnowledge(id: string, input: KnowledgeEdit): Promise<Knowledge>;
  deleteKnowledge(id: string): Promise<void>;
  /** A character's whole history of records (story order of learning), for the entry page. */
  listEntryKnowledge(entryId: string): Promise<CharacterKnowledge[]>;
  /** What the character knows as of the chapter (inclusive; null = end of the story): the latest record per fact. */
  characterKnowledge(entryId: string, asOfChapterId: string | null): Promise<CharacterKnowledge[]>;
  /** Who knows the fact as of the chapter: the latest record per character, and whether the reader knows it yet. */
  factKnowers(factId: string, asOfChapterId: string | null): Promise<FactKnowers>;
  /** Facts the reader knows by the chapter that the character does not (no record, or only believes or suspects). */
  ironyGaps(entryId: string, asOfChapterId: string | null): Promise<IronyGap[]>;

  // ---- Family lines ----
  /** Parent and child must be different characters in the same world; rejects duplicates and links that would make someone their own ancestor. */
  createFamilyLink(input: FamilyLinkInput): Promise<FamilyLink>;
  updateFamilyLink(id: string, update: FamilyLinkUpdate): Promise<FamilyLink>;
  deleteFamilyLink(id: string): Promise<void>;
  /** Every parent link the character is in: parents first, then children (with the other end's name). */
  listEntryFamilyLinks(entryId: string): Promise<EntryFamilyLink[]>;
  /** Two different characters in the same world; the pair is stored once, whichever order it is given in. */
  createSiblingLink(input: SiblingLinkInput): Promise<SiblingLink>;
  updateSiblingLink(id: string, update: SiblingLinkUpdate): Promise<SiblingLink>;
  deleteSiblingLink(id: string): Promise<void>;
  /** Every sibling the character has recorded, with the other end's name. */
  listEntrySiblingLinks(entryId: string): Promise<EntrySiblingLink[]>;
  /** People the parent links imply are siblings but who are not recorded yet. Stores nothing. */
  suggestEntrySiblings(entryId: string): Promise<SiblingSuggestion[]>;
  /** Two different characters; rejects an overlapping partnership of the same kind between the same two. */
  createPartnership(input: PartnershipInput): Promise<Partnership>;
  updatePartnership(id: string, update: PartnershipUpdate): Promise<Partnership>;
  deletePartnership(id: string): Promise<void>;
  listEntryPartnerships(entryId: string): Promise<EntryPartnership[]>;
  /**
   * The people within N generations above and below a character, with the links between them, as of a
   * chapter (null = whole story). Partners are always included; spouses' own families only on request.
   */
  getFamilyGraph(
    entryId: string, ancestors: number, descendants: number, includeSpouseFamilies: boolean, wholeFamily?: boolean,
    asOfChapterId?: string | null
  ): Promise<FamilyGraph>;
  /** Computed relatives (siblings, half-siblings, grandparents, cousins, in-laws...) for the infobox. */
  characterRelatives(entryId: string): Promise<CharacterRelatives>;
  /** Saves an exported tree image to an absolute .svg/.png path from the save dialog. For png, `data` is base64. Returns bytes written. */
  exportFamilyImage(destPath: SaveTarget, format: 'svg' | 'png', data: string): Promise<number>;

  // ---- Place hierarchy ----
  /** Outermost container first, the entry last. */
  placeBreadcrumb(entryId: string): Promise<PlaceRef[]>;
  /** The places directly inside a place, A-Z. */
  placeChildren(entryId: string): Promise<PlaceChild[]>;
  /** Every place in the world nested by containment. */
  placeTree(worldId: string): Promise<PlaceTreeNode[]>;
  /** Residents, rulers and who is based here, from resident_of / ruler_of / based_in relationships. */
  placeConnections(entryId: string): Promise<PlaceConnections>;

  // ---- World audit (lite) ----
  /**
   * Runs every audit check on demand (nothing is stored). Dismissed findings are only counted unless
   * includeDismissed is set, in which case they follow the active ones flagged `dismissed`.
   */
  runAudit(worldId: string, includeDismissed: boolean): Promise<AuditReport>;
  /** Silences a finding until restored; it stays dismissed across runs. */
  dismissFinding(worldId: string, checkId: AuditCheckId, subjectKey: string): Promise<void>;
  restoreFinding(worldId: string, checkId: AuditCheckId, subjectKey: string): Promise<void>;
  listDismissedFindings(worldId: string): Promise<AuditDismissal[]>;
  /** Forgets dismissals whose problem no longer exists (only on request). Returns how many were removed. */
  pruneDismissals(worldId: string): Promise<number>;

  // ---- Timeline and calendars ----
  /** The world's calendars, default first. A world without one gets the built-in "Gregorian-like" calendar. */
  listCalendars(worldId: string): Promise<CalendarRecord[]>;
  /** Adds a calendar. Rejects invalid months, days, eras or a duplicate name with a readable reason. */
  createCalendar(worldId: string, input: CalendarInput): Promise<CalendarRecord>;
  /** Rejects a change that would leave an existing event or birth/death date invalid (removed era, shorter month). */
  updateCalendar(id: string, input: CalendarInput): Promise<CalendarRecord>;
  /** Refuses the default calendar and any calendar still used by events or birth/death dates. */
  deleteCalendar(id: string): Promise<void>;
  /**
   * Events of one calendar (default: the default calendar) in story-time order, optionally only those an entry
   * takes part in or is linked to. This is in-world chronology; manuscript order is unaffected.
   */
  listTimeline(worldId: string, opts?: { calendarId?: string | null; entryId?: string | null }): Promise<TimelineEvent[]>;
  /** Linked entry must be of type event, participants and chapter in the same world; end may not precede start. */
  createTimelineEvent(worldId: string, input: TimelineEventInput): Promise<TimelineEvent>;
  /** Replaces the whole event, including participants. */
  updateTimelineEvent(id: string, input: TimelineEventInput): Promise<TimelineEvent>;
  deleteTimelineEvent(id: string): Promise<void>;
  /** Structured birth and death of a character (stored beside the free-text born/died fields). */
  getLifeDates(entryId: string): Promise<LifeDates>;
  /** Sets or clears (null) both dates in the calendar (default: the world's default). Characters only. */
  setLifeDates(entryId: string, born: StoryDate | null, died: StoryDate | null, calendarId?: string | null): Promise<LifeDates>;
  /** Age as of a date; null without a birth date or when the date is in another calendar. A range when imprecise. */
  entryAge(entryId: string, asOf: StoryDate, calendarId?: string | null): Promise<AgeInfo | null>;

  // ---- Export ----
  /**
   * Writes the book (or the chosen chapters) as .docx to an absolute path chosen with the save dialog.
   * Resolves with saved: false (and writes nothing) while images lack alt text, unless allow_missing_alt is set.
   */
  exportDocx(bookId: string, destPath: SaveTarget, options: ExportOptions): Promise<ExportResult>;
  /** Writes the book as OpenDocument Text (.odt) with the same options, path rules and alt-text gate as exportDocx. */
  exportOdt(bookId: string, destPath: SaveTarget, options: ExportOptions): Promise<ExportResult>;
  /** Writes the book as an EPUB 3 file (the book style always applies). Same path and alt-text rules as exportDocx. */
  exportEpub(bookId: string, destPath: SaveTarget, options: EpubOptions): Promise<ExportResult>;
  /** The EPUB's pages and stylesheet for the in-app e-reader preview. Writes nothing. Null chapter ids means all. */
  epubPreview(bookId: string, chapterIds: string[] | null): Promise<EpubPreview>;
  /** The print document (standalone HTML with paged-media CSS, plus page geometry) for the page preview and the print window. Writes nothing. */
  printDocument(bookId: string, options: PrintOptions): Promise<PrintDocument>;
  /** Opens the separate print window, which loads the same document and shows only it. */
  openPrintWindow(bookId: string, options: PrintOptions): Promise<void>;
  /** Opens the system print dialog for the calling (print) window. The user picks a printer or "Save as PDF" there. */
  printWindow(): Promise<void>;
  /** What the published wiki would contain at a spoiler horizon: counts, withheld entries (names for the author only) and warnings. Writes nothing. */
  wikiSitePreview(worldId: string, options: WikiSiteOptions): Promise<WikiSiteReport>;
  /** Writes the spoiler-aware static wiki to a new or empty folder, or to a .zip file when the path ends in .zip. */
  exportWikiSite(worldId: string, destPath: SaveTarget, options: WikiSiteOptions): Promise<WikiExportResult>;
  /** Sets (or with null clears) the chapter at which an entry is revealed in the published wiki. */
  setEntryReveal(entryId: string, chapterId: string | null): Promise<void>;

  // ---- Backup and restore ----
  /** Last backup times and the automatic/pre-restore backups in the app's backups folder (newest first). */
  backupStatus(): Promise<BackupStatus>;
  /** Writes a zip (consistent database snapshot + images + themes) to an absolute .zip path from the save dialog. */
  createBackup(destPath: string): Promise<BackupInfo>;
  /** Fully validates a backup and describes it, changing nothing. Rejects with a readable reason. */
  inspectBackup(source: BackupRef): Promise<BackupPreview>;
  /**
   * Replaces the current book with a backup (after saving a pre-restore backup of the current state).
   * The caller must reload the app afterwards: every store holds stale data.
   */
  restoreBackup(source: BackupRef): Promise<RestoreReport>;

  // ---- TEMPORARY: data from the old name, WorldForge (desktop only; see src-tauri/src/legacy.rs) ----
  /** Looks for the WorldForge book on this computer; null when there is none. Changes nothing. */
  legacyFind(): Promise<LegacyFound | null>;
  /** Replaces the current book with the WorldForge one (a safety backup is saved first). The caller must reload. */
  legacyImport(): Promise<RestoreReport>;
}
