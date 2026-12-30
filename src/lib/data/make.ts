import type { DataAdapter } from './adapter';
import { isWebFile, isWebSave, mimeFor, type WebFile, type WebSave } from '../files';

/** The shape of Tauri's `invoke`: a command name and its camelCase args in, the result out (rejecting with the error message). */
export type Invoke = (name: string, args?: Record<string, unknown>) => Promise<any>;

/** How the browser build moves files in and out of the core (the desktop passes none: it sends paths). */
export interface FileBridge {
  /** Runs a command with the picked file's bytes in and/or a built file's bytes out. Rejects with the Rust error string. */
  call(name: string, args: Record<string, unknown>, input?: Uint8Array): Promise<{ value: any; bytes: Uint8Array }>;
  /** Hands a built file to the user as a download. */
  download(bytes: Uint8Array, filename: string, mime?: string): void;
  /** Opens the browser's print dialog for a complete HTML document (rejects with a plain message, e.g. when pop-ups are blocked). */
  print?(html: string, title?: string): Promise<void>;
}

const NO_FILES = "This isn't available in the web version yet.";

/**
 * The one mapping from DataAdapter methods to command names. The desktop and web adapters differ only in the `invoke`
 * they pass and in `files`: a method that takes a file gets a path on the desktop (sent as `path`/`destPath`) or, in a
 * browser, the picked file's bytes or the name to download as (sent through `files`; the command names are the same).
 */
export function makeAdapter(invoke: Invoke, files?: FileBridge): DataAdapter {
  const bridge = (): FileBridge => {
    if (!files) throw NO_FILES;
    return files;
  };
  /** A command that reads a picked file: its bytes go in, the file's name rides in the arguments. */
  const readWeb = async (name: string, args: Record<string, unknown>, file: WebFile) => (await bridge().call(name, { ...args, name: file.name }, file.bytes)).value;
  /** A command that builds a file: run it, then download what it built (nothing when it built nothing, e.g. alt text blocked it). */
  const writeWeb = async (name: string, args: Record<string, unknown>, dest: WebSave) => {
    const { value, bytes } = await bridge().call(name, args);
    if (bytes.length) bridge().download(bytes, dest.name, mimeFor(dest.name));
    return value;
  };
  /** The result of an export, with the downloaded file's name where the desktop result has its path. */
  const named = <T extends { saved?: boolean }>(r: T, dest: WebSave): T => (r.saved === false ? r : { ...r, path: dest.name });
  return {
    getBook: () => invoke('get_book'),
    listBooks: (worldId) => invoke('list_books_cmd', { worldId }),
    createBook: (worldId, title, subtitle = null, author = null) => invoke('create_book_cmd', { worldId, title, subtitle, author }),
    listShelf: () => invoke('list_shelf_cmd'),
    createStandaloneBook: (title, subtitle = null, author = null) => invoke('create_standalone_book_cmd', { title, subtitle, author }),
    nameSeries: (worldId, name) => invoke('name_series_cmd', { worldId, name }),
    previewJoin: (bookId, targetWorldId) => invoke('preview_join_cmd', { bookId, targetWorldId }),
    checkJoin: (bookId, targetWorldId, choices, newSeriesName = null) =>
      invoke('check_join_cmd', { bookId, targetWorldId, choices, newSeriesName }),
    joinSeries: (bookId, targetWorldId, choices, newSeriesName = null) =>
      invoke('join_series_cmd', { bookId, targetWorldId, choices, newSeriesName }),
    leaveSeries: (bookId) => invoke('leave_series_cmd', { bookId }),
    safetyBackup: () => invoke('safety_backup_cmd'),
    purgeOrphanAssets: async () => {
      await invoke('purge_orphan_assets_cmd');
    },
    reorderBooks: (worldId, orderedIds) => invoke('reorder_books_cmd', { worldId, orderedIds }),
    bookDeleteImpact: (bookId) => invoke('book_delete_impact_cmd', { bookId }),
    deleteBook: (bookId, confirm) => invoke('delete_book_cmd', { bookId, confirm }),
    setActiveBook: (bookId) => invoke('set_active_book_cmd', { bookId }),
    updateBook: (bookId, update) => invoke('update_book_cmd', { bookId, update }),
    setBookCover: (bookId, assetId, alt = null) => invoke('set_book_cover_cmd', { bookId, assetId, alt }),
    getBookStyle: (bookId) => invoke('get_book_style_cmd', { bookId }),
    updateBookStyle: (bookId, patch) => invoke('update_book_style_cmd', { bookId, patch }),
    getBookLayout: (bookId) => invoke('get_book_layout_cmd', { bookId }),
    updateBookLayout: (bookId, patch) => invoke('update_book_layout_cmd', { bookId, patch }),
    resetBookLayout: (bookId) => invoke('reset_book_layout_cmd', { bookId }),
    listChapters: (bookId) => invoke('list_chapters_cmd', { bookId }),
    listChapterOverview: (bookId) => invoke('list_chapter_overview_cmd', { bookId }),
    getChapter: (id) => invoke('get_chapter_cmd', { id }),
    createChapter: ({ bookId, kind, numberLabel = null, title, afterId = null }) =>
      invoke('create_chapter_cmd', { bookId, kind, numberLabel, title, afterId }),
    updateChapterMeta: (id, meta) => invoke('update_chapter_meta_cmd', { id, meta }),
    updateChapterBreakdown: (id, update) => invoke('update_chapter_breakdown_cmd', { id, update }),
    saveChapterContent: (id, content) => invoke('save_chapter_content_cmd', { id, content }),
    replaceInChapters: (bookId, edits) => invoke('replace_in_chapters_cmd', { bookId, edits }),
    reorderChapters: (bookId, orderedIds) => invoke('reorder_chapters_cmd', { bookId, orderedIds }),
    deleteChapter: (id) => invoke('delete_chapter_cmd', { id }),
    createManualRevision: (id) => invoke('create_manual_revision_cmd', { id }),
    listRevisions: (chapterId) => invoke('list_revisions_cmd', { chapterId }),
    restoreRevision: (revisionId) => invoke('restore_revision_cmd', { revisionId }),
    previewImport: (path, worldId) => (isWebFile(path) ? readWeb('preview_import_cmd', { worldId }, path) : invoke('preview_import_cmd', { path, worldId })),
    commitImport: ({ bookId, sourceName, format, trackedChangesFound, chapters, paraDefault }) =>
      invoke('commit_import_cmd', { bookId, sourceName, format, trackedChangesFound, chapters, paraDefault }),

    createEntry: (worldId, entryType, name) => invoke('create_entry_cmd', { worldId, entryType, name }),
    getEntry: (id) => invoke('get_entry_cmd', { id }),
    listEntries: (worldId, entryType = null) => invoke('list_entries_cmd', { worldId, entryType }),
    reorderEntries: (worldId, entryType, orderedIds) => invoke('reorder_entries_cmd', { worldId, entryType, orderedIds }),
    clearEntryOrder: (worldId, entryType) => invoke('clear_entry_order_cmd', { worldId, entryType }),
    listEntryGroups: (worldId) => invoke('list_entry_groups_cmd', { worldId }),
    createEntryGroup: (worldId, entryType, name) => invoke('create_entry_group_cmd', { worldId, entryType, name }),
    renameEntryGroup: (id, name) => invoke('rename_entry_group_cmd', { id, name }),
    deleteEntryGroup: (id) => invoke('delete_entry_group_cmd', { id }),
    setEntryGroupCollapsed: (id, collapsed) => invoke('set_entry_group_collapsed_cmd', { id, collapsed }),
    saveEntryLayout: (worldId, entryType, slots) => invoke('save_entry_layout_cmd', { worldId, entryType, slots }),
    updateEntry: (id, update) => invoke('update_entry_cmd', { id, update }),
    deleteEntry: (id) => invoke('delete_entry_cmd', { id }),
    addAlias: (entryId, alias, kind, caseSensitive, ambiguous) =>
      invoke('add_alias_cmd', { entryId, alias, kind, caseSensitive, ambiguous }),
    updateAlias: (id, update) => invoke('update_alias_cmd', { id, update }),
    deleteAlias: (id) => invoke('delete_alias_cmd', { id }),
    entryAppearances: (entryId) => invoke('entry_appearances_cmd', { entryId }),
    chapterCharacters: (chapterId) => invoke('chapter_characters_cmd', { chapterId }),
    ambiguousReviewList: (worldId) => invoke('ambiguous_review_list_cmd', { worldId }),
    chapterAmbiguous: (chapterId) => invoke('chapter_ambiguous_cmd', { chapterId }),
    listWorldAliases: (worldId) => invoke('list_world_aliases_cmd', { worldId }),

    listTemplates: (worldId) => invoke('list_templates_cmd', { worldId }),
    createTemplate: (worldId, input) => invoke('create_template_cmd', { worldId, input }),
    updateTemplate: (id, update) => invoke('update_template_cmd', { id, update }),
    deleteTemplate: (id) => invoke('delete_template_cmd', { id }),
    entryLinks: (entryId) => invoke('entry_links_cmd', { entryId }),
    entryBacklinks: (entryId) => invoke('entry_backlinks_cmd', { entryId }),
    brokenLinks: (worldId) => invoke('broken_links_cmd', { worldId }),
    resolveSlug: (worldId, slug) => invoke('resolve_slug_cmd', { worldId, slug }),
    firstAppearance: (entryId) => invoke('first_appearance_cmd', { entryId }),
    listTags: (worldId) => invoke('list_tags_cmd', { worldId }),
    entryTags: (entryId) => invoke('entry_tags_cmd', { entryId }),
    addEntryTag: (entryId, name) => invoke('add_entry_tag_cmd', { entryId, name }),
    removeEntryTag: (entryId, tagId) => invoke('remove_entry_tag_cmd', { entryId, tagId }),
    renameTag: (id, name) => invoke('rename_tag_cmd', { id, name }),
    deleteTag: (id) => invoke('delete_tag_cmd', { id }),
    wikiIndex: (worldId, { type = null, tagId = null, sort = 'name', limit = null } = {}) =>
      invoke('wiki_index_cmd', { worldId, entryType: type, tagId, sort, limit }),
    search: (worldId, query, scope = 'all', limit = 30) => invoke('search_cmd', { worldId, query, scope, limit }),
    findInManuscript: (worldId, query, expandAliases = true, limit = 200) =>
      invoke('find_in_manuscript_cmd', { worldId, query, expandAliases, limit }),

    relationshipKinds: () => invoke('relationship_kinds_cmd'),
    createRelationship: (input) => invoke('create_relationship_cmd', { input }),
    updateRelationship: (id, update) => invoke('update_relationship_cmd', { id, update }),
    deleteRelationship: (id) => invoke('delete_relationship_cmd', { id }),
    listEntryRelationships: (entryId) => invoke('list_entry_relationships_cmd', { entryId }),
    listWorldRelationships: (worldId) => invoke('list_world_relationships_cmd', { worldId }),
    listWorldChapters: (worldId) => invoke('list_world_chapters_cmd', { worldId }),
    createMembership: (input) => invoke('create_membership_cmd', { input }),
    updateMembership: (id, update) => invoke('update_membership_cmd', { id, update }),
    deleteMembership: (id) => invoke('delete_membership_cmd', { id }),
    listCharacterMemberships: (characterId) => invoke('list_character_memberships_cmd', { characterId }),
    listGroupMembers: (groupId, asOfChapterId = null) => invoke('list_group_members_cmd', { groupId, asOfChapterId }),
    getGraph: (worldId, asOfChapterId = null) => invoke('get_graph_cmd', { worldId, asOfChapterId }),

    listGlossary: (worldId) => invoke('list_glossary_cmd', { worldId }),
    createGlossaryTerm: (worldId, input) => invoke('create_glossary_term_cmd', { worldId, input }),
    updateGlossaryTerm: (id, update) => invoke('update_glossary_term_cmd', { id, update }),
    deleteGlossaryTerm: (id) => invoke('delete_glossary_term_cmd', { id }),
    listSettings: () => invoke('list_settings_cmd'),
    getSetting: (key) => invoke('get_setting_cmd', { key }),
    setSetting: (key, value) => invoke('set_setting_cmd', { key, value }),
    spellCheck: (bookId, words) => invoke('spell_check_cmd', { bookId, words }),
    spellSuggest: (bookId, word, limit = 5) => invoke('spell_suggest_cmd', { bookId, word, limit }),

    listThemes: () => invoke('list_themes_cmd'),
    openThemesFolder: () => invoke('open_themes_folder_cmd'),
    saveTheme: (id, name, variables) => invoke('save_theme_cmd', { id, name, variables }),
    deleteTheme: (id) => invoke('delete_theme_cmd', { id }),
    importThemeJson: (text) => invoke('import_theme_json_cmd', { text }),
    importThemeFile: (path) => (isWebFile(path) ? readWeb('import_theme_file_cmd', {}, path) : invoke('import_theme_file_cmd', { path })),
    getThemeJson: (id) => invoke('get_theme_json_cmd', { id }),
    exportThemeFile: async (id, destPath) => {
      if (isWebSave(destPath)) await writeWeb('export_theme_file_cmd', { id }, destPath);
      else await invoke('export_theme_file_cmd', { id, destPath });
    },

    exportTransfer: async (scope, dest) => {
      if (isWebSave(dest)) return writeWeb('export_transfer_cmd', { scope }, dest);
      return invoke('export_transfer_cmd', { scope, destPath: dest });
    },
    inspectTransfer: (file) => (isWebFile(file) ? readWeb('inspect_transfer_cmd', {}, file) : invoke('inspect_transfer_cmd', { path: file })),
    importTransfer: (file, mode) => (isWebFile(file) ? readWeb('import_transfer_cmd', { mode }, file) : invoke('import_transfer_cmd', { path: file, mode })),

    importAsset: (worldId, path) => (isWebFile(path) ? readWeb('import_asset_cmd', { worldId }, path) : invoke('import_asset_cmd', { worldId, path })),
    getAsset: (id) => invoke('get_asset_cmd', { id }),
    listAssets: (worldId) => invoke('list_assets_cmd', { worldId }),
    updateAssetAlt: (id, alt) => invoke('update_asset_alt_cmd', { id, alt }),
    assetDataUrl: (id) => invoke('asset_data_url_cmd', { id }),
    assetUsage: (id) => invoke('asset_usage_cmd', { id }),
    deleteAsset: (id, force = false) => invoke('delete_asset_cmd', { id, force }),
    imagesMissingAlt: (bookId) => invoke('images_missing_alt_cmd', { bookId }),

    listMaps: (worldId) => invoke('list_maps_cmd', { worldId }),
    getMap: (id) => invoke('get_map_cmd', { id }),
    createMap: (worldId, input) => invoke('create_map_cmd', { worldId, input }),
    updateMap: (id, update) => invoke('update_map_cmd', { id, update }),
    deleteMap: (id) => invoke('delete_map_cmd', { id }),
    createMapPin: (mapId, input) => invoke('create_map_pin_cmd', { mapId, input }),
    updateMapPin: (id, update) => invoke('update_map_pin_cmd', { id, update }),
    deleteMapPin: (id) => invoke('delete_map_pin_cmd', { id }),
    createMapRegion: (mapId, input) => invoke('create_map_region_cmd', { mapId, input }),
    updateMapRegion: (id, update) => invoke('update_map_region_cmd', { id, update }),
    deleteMapRegion: (id) => invoke('delete_map_region_cmd', { id }),
    createMapPath: (mapId, input) => invoke('create_map_path_cmd', { mapId, input }),
    updateMapPath: (id, update) => invoke('update_map_path_cmd', { id, update }),
    deleteMapPath: (id) => invoke('delete_map_path_cmd', { id }),
    mapsForEntry: (entryId) => invoke('maps_for_entry_cmd', { entryId }),
    listBoards: (worldId) => invoke('list_boards_cmd', { worldId }),
    getBoard: (id) => invoke('get_board_cmd', { id }),
    createBoard: (worldId, name) => invoke('create_board_cmd', { worldId, name }),
    updateBoard: (id, update) => invoke('update_board_cmd', { id, update }),
    deleteBoard: (id) => invoke('delete_board_cmd', { id }),
    createBoardItem: (boardId, input) => invoke('create_board_item_cmd', { boardId, input }),
    updateBoardItem: (id, update) => invoke('update_board_item_cmd', { id, update }),
    moveBoardItems: (boardId, moves) => invoke('move_board_items_cmd', { boardId, moves }),
    deleteBoardItem: (id) => invoke('delete_board_item_cmd', { id }),
    deleteBoardItems: (boardId, ids) => invoke('delete_board_items_cmd', { boardId, ids }),
    reorderBoardItems: (boardId, ids, op) => invoke('reorder_board_items_cmd', { boardId, ids, op }),
    restoreBoardItems: (boardId, items, links) => invoke('restore_board_items_cmd', { boardId, items, links }),
    createBoardLink: (boardId, fromItemId, toItemId, label = null, direction = 'none') => invoke('create_board_link_cmd', { boardId, fromItemId, toItemId, label, direction }),
    updateBoardLink: (id, label) => invoke('update_board_link_cmd', { id, label }),
    setBoardLinkDirection: (id, direction) => invoke('set_board_link_direction_cmd', { id, direction }),
    deleteBoardLink: (id) => invoke('delete_board_link_cmd', { id }),
    boardsForEntry: (entryId) => invoke('boards_for_entry_cmd', { entryId }),
    listViewLayout: (worldId, view) => invoke('list_view_layout_cmd', { worldId, view }),
    saveViewLayout: (worldId, view, positions) => invoke('save_view_layout_cmd', { worldId, view, positions }),
    resetViewLayout: (worldId, view) => invoke('reset_view_layout_cmd', { worldId, view }),
    listEntryBookStates: (entryId) => invoke('list_entry_book_states_cmd', { entryId }),
    listBookStates: (bookId) => invoke('list_book_states_cmd', { bookId }),
    upsertBookState: (entryId, bookId, { role, summary, status }) => invoke('upsert_book_state_cmd', { entryId, bookId, role, summary, status }),
    deleteBookState: (entryId, bookId) => invoke('delete_book_state_cmd', { entryId, bookId }),
    seriesBible: (worldId) => invoke('series_bible_cmd', { worldId }),
    entryRevealPoint: (entryId) => invoke('entry_reveal_point_cmd', { entryId }),
    exportBibleCsv: (destPath, header, rows) =>
      isWebSave(destPath) ? writeWeb('export_bible_csv_cmd', { header, rows }, destPath) : invoke('export_bible_csv_cmd', { destPath, header, rows }),
    listFacts: (worldId) => invoke('list_facts_cmd', { worldId }),
    createFact: (worldId, input) => invoke('create_fact_cmd', { worldId, input }),
    updateFact: (id, input) => invoke('update_fact_cmd', { id, input }),
    deleteFact: (id) => invoke('delete_fact_cmd', { id }),
    createKnowledge: (factId, entryId, input) => invoke('create_knowledge_cmd', { factId, entryId, input }),
    updateKnowledge: (id, input) => invoke('update_knowledge_cmd', { id, input }),
    deleteKnowledge: (id) => invoke('delete_knowledge_cmd', { id }),
    listEntryKnowledge: (entryId) => invoke('list_entry_knowledge_cmd', { entryId }),
    characterKnowledge: (entryId, asOfChapterId) => invoke('character_knowledge_cmd', { entryId, asOfChapterId }),
    factKnowers: (factId, asOfChapterId) => invoke('fact_knowers_cmd', { factId, asOfChapterId }),
    ironyGaps: (entryId, asOfChapterId) => invoke('irony_gaps_cmd', { entryId, asOfChapterId }),

    createFamilyLink: (input) => invoke('create_family_link_cmd', { input }),
    updateFamilyLink: (id, update) => invoke('update_family_link_cmd', { id, update }),
    deleteFamilyLink: (id) => invoke('delete_family_link_cmd', { id }),
    listEntryFamilyLinks: (entryId) => invoke('list_entry_family_links_cmd', { entryId }),
    createSiblingLink: (input) => invoke('create_sibling_link_cmd', { input }),
    updateSiblingLink: (id, update) => invoke('update_sibling_link_cmd', { id, update }),
    deleteSiblingLink: (id) => invoke('delete_sibling_link_cmd', { id }),
    listEntrySiblingLinks: (entryId) => invoke('list_entry_sibling_links_cmd', { entryId }),
    suggestEntrySiblings: (entryId) => invoke('suggest_entry_siblings_cmd', { entryId }),
    createPartnership: (input) => invoke('create_partnership_cmd', { input }),
    updatePartnership: (id, update) => invoke('update_partnership_cmd', { id, update }),
    deletePartnership: (id) => invoke('delete_partnership_cmd', { id }),
    listEntryPartnerships: (entryId) => invoke('list_entry_partnerships_cmd', { entryId }),
    getFamilyGraph: (entryId, ancestors, descendants, includeSpouseFamilies, wholeFamily = false, asOfChapterId = null) =>
      invoke('get_family_graph_cmd', { entryId, ancestors, descendants, includeSpouseFamilies, wholeFamily, asOfChapterId }),
    characterRelatives: (entryId) => invoke('character_relatives_cmd', { entryId }),
    exportFamilyImage: (destPath, format, data) =>
      isWebSave(destPath) ? writeWeb('export_family_image_cmd', { format, data }, destPath) : invoke('export_family_image_cmd', { destPath, format, data }),

    placeBreadcrumb: (entryId) => invoke('place_breadcrumb_cmd', { entryId }),
    placeChildren: (entryId) => invoke('place_children_cmd', { entryId }),
    placeTree: (worldId) => invoke('place_tree_cmd', { worldId }),
    placeConnections: (entryId) => invoke('place_connections_cmd', { entryId }),

    runAudit: (worldId, includeDismissed) => invoke('run_audit_cmd', { worldId, includeDismissed }),
    dismissFinding: (worldId, checkId, subjectKey) => invoke('dismiss_finding_cmd', { worldId, checkId, subjectKey }),
    restoreFinding: (worldId, checkId, subjectKey) => invoke('restore_finding_cmd', { worldId, checkId, subjectKey }),
    listDismissedFindings: (worldId) => invoke('list_dismissed_findings_cmd', { worldId }),
    pruneDismissals: (worldId) => invoke('prune_dismissals_cmd', { worldId }),

    listCalendars: (worldId) => invoke('list_calendars_cmd', { worldId }),
    createCalendar: (worldId, input) => invoke('create_calendar_cmd', { worldId, input }),
    updateCalendar: (id, input) => invoke('update_calendar_cmd', { id, input }),
    deleteCalendar: (id) => invoke('delete_calendar_cmd', { id }),
    listTimeline: (worldId, { calendarId = null, entryId = null } = {}) => invoke('list_timeline_cmd', { worldId, calendarId, entryId }),
    createTimelineEvent: (worldId, input) => invoke('create_timeline_event_cmd', { worldId, input }),
    updateTimelineEvent: (id, input) => invoke('update_timeline_event_cmd', { id, input }),
    deleteTimelineEvent: (id) => invoke('delete_timeline_event_cmd', { id }),
    getLifeDates: (entryId) => invoke('get_life_dates_cmd', { entryId }),
    setLifeDates: (entryId, born, died, calendarId = null) => invoke('set_life_dates_cmd', { entryId, calendarId, born, died }),
    entryAge: (entryId, asOf, calendarId = null) => invoke('entry_age_cmd', { entryId, asOf, calendarId }),

    exportDocx: (bookId, destPath, options) =>
      isWebSave(destPath) ? writeWeb('export_docx_cmd', { bookId, options }, destPath).then((r) => named(r, destPath)) : invoke('export_docx_cmd', { bookId, destPath, options }),
    exportOdt: (bookId, destPath, options) =>
      isWebSave(destPath) ? writeWeb('export_odt_cmd', { bookId, options }, destPath).then((r) => named(r, destPath)) : invoke('export_odt_cmd', { bookId, destPath, options }),
    exportEpub: (bookId, destPath, options) =>
      isWebSave(destPath) ? writeWeb('export_epub_cmd', { bookId, options }, destPath).then((r) => named(r, destPath)) : invoke('export_epub_cmd', { bookId, destPath, options }),
    epubPreview: (bookId, chapterIds) => invoke('epub_preview_cmd', { bookId, chapterIds }),
    printDocument: (bookId, options) => invoke('print_document_cmd', { bookId, options }),
    // Desktop: a separate window shows only the book, then the system print dialog. Browser: the same document goes
    // into a hidden frame and the browser's print dialog opens (see webPrint.ts); there is no separate window.
    openPrintWindow: async (bookId, options) => {
      if (!files?.print) return invoke('open_print_window_cmd', { bookId, options });
      const doc = await invoke('print_document_cmd', { bookId, options });
      await files.print(doc.html, doc.title);
    },
    printWindow: () => invoke('print_window_cmd'),
    wikiSitePreview: (worldId, options) => invoke('wiki_site_preview_cmd', { worldId, options }),
    exportWikiSite: (worldId, destPath, options) =>
      isWebSave(destPath) ? writeWeb('export_wiki_site_cmd', { worldId, options }, destPath).then((r) => ({ ...r, path: destPath.name })) : invoke('export_wiki_site_cmd', { worldId, destPath, options }),
    setEntryReveal: (entryId, chapterId) => invoke('set_entry_reveal_cmd', { entryId, chapterId }),

    backupStatus: () => invoke('backup_status_cmd'),
    createBackup: (destPath) => invoke('create_backup_cmd', { destPath }),
    inspectBackup: (source) => invoke('inspect_backup_cmd', { source }),
    restoreBackup: (source) => invoke('restore_backup_cmd', { source }),
    legacyFind: () => invoke('legacy_find_cmd'),
    legacyImport: () => invoke('legacy_import_cmd')
  };
}
