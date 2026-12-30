/**
 * `book.changes` without touching the shared data layer. The desktop adapter is wrapped in a Proxy that notes every
 * call that is not a pure read; a {@link ChangeFeed} coalesces those notes into one `changes` event a second.
 *
 * Every adapter method must be listed in exactly one of the two tables below; `changes.test.ts` reads the adapter
 * interface and fails when a method is in neither, so adding a method forces a decision here. Anything unlisted is
 * treated as a write of every kind (over-notifying is safe; missing a change is not).
 */

export type ChangeKind = 'book' | 'chapter' | 'entry' | 'relationship' | 'knowledge' | 'timeline' | 'glossary';
/** `all` stands for every kind (an import, a restore, a book joining a series). */
type Marked = ChangeKind | 'all' | null;

/** Methods that do not change book data (including ones that write a file, like an export or a backup). */
export const READS: ReadonlySet<string> = new Set([
  'getBook', 'listBooks', 'listShelf', 'previewJoin', 'checkJoin', 'bookDeleteImpact', 'getBookStyle',
  'getBookLayout', 'listChapters', 'listChapterOverview', 'getChapter', 'listRevisions', 'previewImport', 'getEntry',
  'listEntries', 'listEntryGroups', 'entryAppearances', 'chapterCharacters', 'ambiguousReviewList',
  'chapterAmbiguous', 'listWorldAliases', 'listTemplates', 'entryLinks', 'entryBacklinks', 'brokenLinks',
  'resolveSlug', 'firstAppearance', 'listTags', 'entryTags', 'wikiIndex', 'search', 'findInManuscript',
  'relationshipKinds', 'listEntryRelationships', 'listWorldRelationships', 'listWorldChapters',
  'listCharacterMemberships', 'listGroupMembers', 'getGraph', 'listGlossary', 'listSettings', 'getSetting',
  'spellCheck', 'spellSuggest', 'listThemes', 'getThemeJson', 'getAsset', 'listAssets', 'assetDataUrl', 'assetUsage',
  'imagesMissingAlt', 'listMaps', 'getMap', 'mapsForEntry', 'listBoards', 'getBoard', 'boardsForEntry',
  'listViewLayout', 'listEntryBookStates', 'listBookStates', 'seriesBible', 'entryRevealPoint', 'exportBibleCsv',
  'listFacts', 'listEntryKnowledge', 'characterKnowledge', 'factKnowers', 'ironyGaps', 'listEntryFamilyLinks',
  'listEntrySiblingLinks', 'suggestEntrySiblings', 'listEntryPartnerships', 'getFamilyGraph', 'characterRelatives',
  'exportFamilyImage', 'placeBreadcrumb', 'placeChildren', 'placeTree', 'placeConnections', 'runAudit',
  'listDismissedFindings', 'listCalendars', 'listTimeline', 'getLifeDates', 'entryAge', 'exportDocx', 'exportOdt',
  'exportEpub', 'epubPreview', 'printDocument', 'openPrintWindow', 'printWindow', 'wikiSitePreview',
  'exportWikiSite', 'backupStatus', 'inspectBackup', 'legacyFind', 'safetyBackup', 'createBackup',
  'openThemesFolder', 'exportThemeFile', 'exportTransfer', 'inspectTransfer',
]);

/** Methods that may change data. The value is what an extension could notice, or null if nothing it can read. */
export const WRITES: Readonly<Record<string, Marked>> = {
  // changes book
  createBook: 'book',
  createStandaloneBook: 'book',
  nameSeries: 'book',
  reorderBooks: 'book',
  updateBook: 'book',
  // changes all
  joinSeries: 'all',
  leaveSeries: 'all',
  deleteBook: 'all',
  commitImport: 'all',
  restoreBackup: 'all',
  importTransfer: 'all',
  legacyImport: 'all',
  // changes chapter
  createChapter: 'chapter',
  updateChapterMeta: 'chapter',
  updateChapterBreakdown: 'chapter',
  saveChapterContent: 'chapter',
  replaceInChapters: 'chapter',
  reorderChapters: 'chapter',
  deleteChapter: 'chapter',
  restoreRevision: 'chapter',
  // changes entry
  createEntry: 'entry',
  reorderEntries: 'entry',
  clearEntryOrder: 'entry',
  createEntryGroup: 'entry',
  renameEntryGroup: 'entry',
  deleteEntryGroup: 'entry',
  setEntryGroupCollapsed: 'entry',
  saveEntryLayout: 'entry',
  updateEntry: 'entry',
  deleteEntry: 'entry',
  addAlias: 'entry',
  updateAlias: 'entry',
  deleteAlias: 'entry',
  addEntryTag: 'entry',
  removeEntryTag: 'entry',
  renameTag: 'entry',
  deleteTag: 'entry',
  upsertBookState: 'entry',
  deleteBookState: 'entry',
  setEntryReveal: 'entry',
  // changes relationship
  createRelationship: 'relationship',
  updateRelationship: 'relationship',
  deleteRelationship: 'relationship',
  createMembership: 'relationship',
  updateMembership: 'relationship',
  deleteMembership: 'relationship',
  createFamilyLink: 'relationship',
  updateFamilyLink: 'relationship',
  deleteFamilyLink: 'relationship',
  createSiblingLink: 'relationship',
  updateSiblingLink: 'relationship',
  deleteSiblingLink: 'relationship',
  createPartnership: 'relationship',
  updatePartnership: 'relationship',
  deletePartnership: 'relationship',
  // changes knowledge
  createFact: 'knowledge',
  updateFact: 'knowledge',
  deleteFact: 'knowledge',
  createKnowledge: 'knowledge',
  updateKnowledge: 'knowledge',
  deleteKnowledge: 'knowledge',
  // changes timeline
  createCalendar: 'timeline',
  updateCalendar: 'timeline',
  deleteCalendar: 'timeline',
  createTimelineEvent: 'timeline',
  updateTimelineEvent: 'timeline',
  deleteTimelineEvent: 'timeline',
  setLifeDates: 'timeline',
  // changes glossary
  createGlossaryTerm: 'glossary',
  updateGlossaryTerm: 'glossary',
  deleteGlossaryTerm: 'glossary',
  // changes nothing an extension can read
  setActiveBook: null,
  setBookCover: null,
  updateBookStyle: null,
  updateBookLayout: null,
  resetBookLayout: null,
  purgeOrphanAssets: null,
  createManualRevision: null,
  createTemplate: null,
  updateTemplate: null,
  deleteTemplate: null,
  setSetting: null,
  saveTheme: null,
  deleteTheme: null,
  importThemeJson: null,
  importThemeFile: null,
  importAsset: null,
  updateAssetAlt: null,
  deleteAsset: null,
  createMap: null,
  updateMap: null,
  deleteMap: null,
  createMapPin: null,
  updateMapPin: null,
  deleteMapPin: null,
  createMapRegion: null,
  updateMapRegion: null,
  deleteMapRegion: null,
  createMapPath: null,
  updateMapPath: null,
  deleteMapPath: null,
  createBoard: null,
  updateBoard: null,
  deleteBoard: null,
  createBoardItem: null,
  updateBoardItem: null,
  moveBoardItems: null,
  deleteBoardItem: null,
  deleteBoardItems: null,
  reorderBoardItems: null,
  restoreBoardItems: null,
  createBoardLink: null,
  updateBoardLink: null,
  setBoardLinkDirection: null,
  deleteBoardLink: null,
  saveViewLayout: null,
  resetViewLayout: null,
  dismissFinding: null,
  restoreFinding: null,
  pruneDismissals: null,
};

export const ALL_KINDS: readonly ChangeKind[] = ['book', 'chapter', 'entry', 'relationship', 'knowledge', 'timeline', 'glossary'];

/** What a call of `method` changes, or `none`. Unlisted methods count as changing everything. */
export function changeOf(method: string): readonly ChangeKind[] {
  if (READS.has(method)) return [];
  const m = Object.hasOwn(WRITES, method) ? WRITES[method] : 'all';
  return m === null ? [] : m === 'all' ? ALL_KINDS : [m];
}

/** Wraps an adapter so that each successful non-read call reports what it changed. The wrapper forwards everything else untouched. */
export function watchAdapter<T extends object>(adapter: T, onChange: (kinds: readonly ChangeKind[], method: string) => void): T {
  return new Proxy(adapter, {
    get(target, prop, receiver) {
      const v = Reflect.get(target, prop, receiver);
      if (typeof v !== 'function' || typeof prop !== 'string' || READS.has(prop)) return v;
      return async (...args: unknown[]) => {
        const result = await (v as (...a: unknown[]) => unknown).apply(target, args);
        const kinds = changeOf(prop);
        if (kinds.length) onChange(kinds, prop);
        return result;
      };
    },
  });
}

/** Gathers changes for a window, then reports each kind once. `resync` is immediate: the extension may have missed things. */
export class ChangeFeed {
  private pending = new Set<ChangeKind>();
  private timer: ReturnType<typeof setTimeout> | null = null;
  constructor(private flushMs: number, private emit: (e: { kinds: ChangeKind[] } | { resync: true }) => void) {}

  note(kinds: readonly ChangeKind[]): void {
    kinds.forEach((k) => this.pending.add(k));
    if (!this.timer) this.timer = setTimeout(() => this.flush(), this.flushMs);
  }

  flush(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    if (!this.pending.size) return;
    const kinds = [...this.pending];
    this.pending.clear();
    this.emit({ kinds });
  }

  resync(): void {
    this.pending.clear();
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.emit({ resync: true });
  }

  dispose(): void {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.pending.clear();
  }
}
