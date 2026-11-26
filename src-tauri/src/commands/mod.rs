pub mod chapters;

use crate::db::{DbError, DbResult};
use chapters::*;
use rusqlite::Connection;
use std::sync::Mutex;
use tauri::State;

pub struct Db(pub Mutex<Connection>);

impl Db {
    fn with<T>(&self, f: impl FnOnce(&Connection) -> DbResult<T>) -> DbResult<T> {
        let conn = self.0.lock().map_err(|_| DbError::Invalid("database lock poisoned".into()))?;
        f(&conn)
    }
}

#[tauri::command]
pub fn get_book(db: State<Db>) -> DbResult<BookInfo> {
    db.with(ensure_default_book)
}

#[tauri::command]
pub fn list_chapters_cmd(db: State<Db>, book_id: String) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| list_chapters(c, &book_id))
}

#[tauri::command]
pub fn get_chapter_cmd(db: State<Db>, id: String) -> DbResult<Chapter> {
    db.with(|c| get_chapter(c, &id))
}

#[tauri::command]
pub fn create_chapter_cmd(
    db: State<Db>,
    book_id: String,
    kind: String,
    number_label: Option<String>,
    title: String,
    after_id: Option<String>,
) -> DbResult<ChapterSummary> {
    db.with(|c| create_chapter(c, &book_id, &kind, number_label, &title, after_id.as_deref()))
}

#[tauri::command]
pub fn update_chapter_meta_cmd(db: State<Db>, id: String, meta: ChapterMeta) -> DbResult<ChapterSummary> {
    db.with(|c| update_chapter_meta(c, &id, meta))
}

#[tauri::command]
pub fn save_chapter_content_cmd(db: State<Db>, id: String, content: String) -> DbResult<SaveResult> {
    db.with(|c| save_chapter_content(c, &id, &content, AUTO_REVISION_INTERVAL_SECS))
}

#[tauri::command]
pub fn reorder_chapters_cmd(db: State<Db>, book_id: String, ordered_ids: Vec<String>) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| reorder_chapters(c, &book_id, &ordered_ids))
}

#[tauri::command]
pub fn delete_chapter_cmd(db: State<Db>, id: String) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| delete_chapter(c, &id))
}

#[tauri::command]
pub fn create_manual_revision_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| create_manual_revision(c, &id))
}

#[tauri::command]
pub fn list_revisions_cmd(db: State<Db>, chapter_id: String) -> DbResult<Vec<Revision>> {
    db.with(|c| list_revisions(c, &chapter_id))
}

#[tauri::command]
pub fn restore_revision_cmd(db: State<Db>, revision_id: String) -> DbResult<Chapter> {
    db.with(|c| restore_revision(c, &revision_id))
}

#[tauri::command]
pub fn preview_import_cmd(path: String) -> DbResult<crate::import::ImportPreview> {
    let p = std::path::Path::new(&path);
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let bytes = std::fs::read(p).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
    crate::import::preview_from_bytes(&name, &bytes)
}

#[tauri::command]
pub fn commit_import_cmd(
    db: State<Db>,
    book_id: String,
    source_name: String,
    format: String,
    tracked_changes_found: bool,
    chapters: Vec<crate::import::commit::ImportChapter>,
) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| {
        crate::import::commit::commit_import(c, &book_id, &source_name, &format, tracked_changes_found, chapters)?;
        list_chapters(c, &book_id)
    })
}
