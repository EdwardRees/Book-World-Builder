import { invoke } from '@tauri-apps/api/core';
import type { DataAdapter } from './adapter';

export const tauriAdapter: DataAdapter = {
  getBook: () => invoke('get_book'),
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
  listWorldAliases: (worldId) => invoke('list_world_aliases_cmd', { worldId })
};
