import { invoke } from '@tauri-apps/api/core';
import type { DataAdapter } from './adapter';

export const tauriAdapter: DataAdapter = {
  getBook: () => invoke('get_book'),
  updateBook: (bookId, update) => invoke('update_book_cmd', { bookId, update }),
  getBookStyle: (bookId) => invoke('get_book_style_cmd', { bookId }),
  updateBookStyle: (bookId, patch) => invoke('update_book_style_cmd', { bookId, patch }),
  listChapters: (bookId) => invoke('list_chapters_cmd', { bookId }),
  getChapter: (id) => invoke('get_chapter_cmd', { id }),
  createChapter: ({ bookId, kind, numberLabel = null, title, afterId = null }) =>
    invoke('create_chapter_cmd', { bookId, kind, numberLabel, title, afterId }),
  updateChapterMeta: (id, meta) => invoke('update_chapter_meta_cmd', { id, meta }),
  updateChapterBreakdown: (id, update) => invoke('update_chapter_breakdown_cmd', { id, update }),
  saveChapterContent: (id, content) => invoke('save_chapter_content_cmd', { id, content }),
  reorderChapters: (bookId, orderedIds) => invoke('reorder_chapters_cmd', { bookId, orderedIds }),
  deleteChapter: (id) => invoke('delete_chapter_cmd', { id }),
  createManualRevision: (id) => invoke('create_manual_revision_cmd', { id }),
  listRevisions: (chapterId) => invoke('list_revisions_cmd', { chapterId }),
  restoreRevision: (revisionId) => invoke('restore_revision_cmd', { revisionId }),
  previewImport: (path) => invoke('preview_import_cmd', { path }),
  commitImport: ({ bookId, sourceName, format, trackedChangesFound, chapters }) =>
    invoke('commit_import_cmd', { bookId, sourceName, format, trackedChangesFound, chapters }),

  createEntry: (worldId, entryType, name) => invoke('create_entry_cmd', { worldId, entryType, name }),
  getEntry: (id) => invoke('get_entry_cmd', { id }),
  listEntries: (worldId, entryType = null) => invoke('list_entries_cmd', { worldId, entryType }),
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

  importAsset: (worldId, path) => invoke('import_asset_cmd', { worldId, path }),
  getAsset: (id) => invoke('get_asset_cmd', { id }),
  listAssets: (worldId) => invoke('list_assets_cmd', { worldId }),
  updateAssetAlt: (id, alt) => invoke('update_asset_alt_cmd', { id, alt }),
  assetDataUrl: (id) => invoke('asset_data_url_cmd', { id }),
  assetUsage: (id) => invoke('asset_usage_cmd', { id }),
  deleteAsset: (id, force = false) => invoke('delete_asset_cmd', { id, force }),
  imagesMissingAlt: (bookId) => invoke('images_missing_alt_cmd', { bookId }),

  exportDocx: (bookId, destPath, options) => invoke('export_docx_cmd', { bookId, destPath, options }),

  backupStatus: () => invoke('backup_status_cmd'),
  createBackup: (destPath) => invoke('create_backup_cmd', { destPath }),
  inspectBackup: (source) => invoke('inspect_backup_cmd', { source }),
  restoreBackup: (source) => invoke('restore_backup_cmd', { source })
};
