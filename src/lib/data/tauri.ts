import { invoke } from '@tauri-apps/api/core';
import type { DataAdapter } from './adapter';

export const tauriAdapter: DataAdapter = {
  getBook: () => invoke('get_book'),
  listChapters: (bookId) => invoke('list_chapters_cmd', { bookId }),
  getChapter: (id) => invoke('get_chapter_cmd', { id }),
  createChapter: ({ bookId, kind, numberLabel = null, title, afterId = null }) =>
    invoke('create_chapter_cmd', { bookId, kind, numberLabel, title, afterId }),
  updateChapterMeta: (id, meta) => invoke('update_chapter_meta_cmd', { id, meta }),
  saveChapterContent: (id, content) => invoke('save_chapter_content_cmd', { id, content }),
  reorderChapters: (bookId, orderedIds) => invoke('reorder_chapters_cmd', { bookId, orderedIds }),
  deleteChapter: (id) => invoke('delete_chapter_cmd', { id }),
  createManualRevision: (id) => invoke('create_manual_revision_cmd', { id }),
  listRevisions: (chapterId) => invoke('list_revisions_cmd', { chapterId }),
  restoreRevision: (revisionId) => invoke('restore_revision_cmd', { revisionId }),
  previewImport: (path) => invoke('preview_import_cmd', { path }),
  commitImport: ({ bookId, sourceName, format, trackedChangesFound, chapters }) =>
    invoke('commit_import_cmd', { bookId, sourceName, format, trackedChangesFound, chapters })
};
