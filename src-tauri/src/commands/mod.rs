pub mod chapters;
pub mod entries;
pub mod relationships;

use crate::db::{DbError, DbResult};
use chapters::*;
use entries::*;
use relationships::*;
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
pub fn update_chapter_breakdown_cmd(db: State<Db>, id: String, update: BreakdownUpdate) -> DbResult<Chapter> {
    db.with(|c| update_chapter_breakdown(c, &id, update))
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

// ---------------------------------------------------------------
// Entries, aliases, mentions
// ---------------------------------------------------------------

#[tauri::command]
pub fn create_entry_cmd(db: State<Db>, world_id: String, entry_type: String, name: String) -> DbResult<Entry> {
    db.with(|c| create_entry(c, &world_id, &entry_type, &name))
}

#[tauri::command]
pub fn get_entry_cmd(db: State<Db>, id: String) -> DbResult<Entry> {
    db.with(|c| get_entry(c, &id))
}

#[tauri::command]
pub fn list_entries_cmd(db: State<Db>, world_id: String, entry_type: Option<String>) -> DbResult<Vec<EntrySummary>> {
    db.with(|c| list_entries(c, &world_id, entry_type.as_deref()))
}

#[tauri::command]
pub fn update_entry_cmd(db: State<Db>, id: String, update: EntryUpdate) -> DbResult<Entry> {
    db.with(|c| update_entry(c, &id, update))
}

#[tauri::command]
pub fn delete_entry_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| delete_entry(c, &id))
}

#[tauri::command]
pub fn add_alias_cmd(
    db: State<Db>,
    entry_id: String,
    alias: String,
    kind: String,
    case_sensitive: bool,
    ambiguous: bool,
) -> DbResult<Entry> {
    db.with(|c| add_alias(c, &entry_id, &alias, &kind, case_sensitive, ambiguous))
}

#[tauri::command]
pub fn update_alias_cmd(db: State<Db>, id: String, update: AliasUpdate) -> DbResult<Entry> {
    db.with(|c| update_alias(c, &id, update))
}

#[tauri::command]
pub fn delete_alias_cmd(db: State<Db>, id: String) -> DbResult<Entry> {
    db.with(|c| delete_alias(c, &id))
}

#[tauri::command]
pub fn entry_appearances_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<Appearance>> {
    db.with(|c| entry_appearances(c, &entry_id))
}

#[tauri::command]
pub fn chapter_characters_cmd(db: State<Db>, chapter_id: String) -> DbResult<Vec<ChapterEntryMention>> {
    db.with(|c| chapter_characters(c, &chapter_id))
}

#[tauri::command]
pub fn ambiguous_review_list_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<crate::mentions::AmbiguousReviewItem>> {
    db.with(|c| crate::mentions::ambiguous_review_list(c, &world_id))
}

#[tauri::command]
pub fn chapter_ambiguous_cmd(db: State<Db>, chapter_id: String) -> DbResult<Vec<crate::mentions::ChapterAmbiguous>> {
    db.with(|c| crate::mentions::chapter_ambiguous(c, &chapter_id))
}

#[tauri::command]
pub fn list_world_aliases_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<WorldAlias>> {
    db.with(|c| list_world_aliases(c, &world_id))
}

// ---------------------------------------------------------------
// Relationships, memberships, graph
// ---------------------------------------------------------------

#[tauri::command]
pub fn relationship_kinds_cmd() -> Vec<KindSuggestion> {
    relationship_kinds()
}

#[tauri::command]
pub fn create_relationship_cmd(db: State<Db>, input: RelationshipInput) -> DbResult<Relationship> {
    db.with(|c| create_relationship(c, input))
}

#[tauri::command]
pub fn update_relationship_cmd(db: State<Db>, id: String, update: RelationshipUpdate) -> DbResult<Relationship> {
    db.with(|c| update_relationship(c, &id, update))
}

#[tauri::command]
pub fn delete_relationship_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| delete_relationship(c, &id))
}

#[tauri::command]
pub fn list_entry_relationships_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<EntryRelationship>> {
    db.with(|c| list_entry_relationships(c, &entry_id))
}

#[tauri::command]
pub fn list_world_relationships_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<Relationship>> {
    db.with(|c| list_world_relationships(c, &world_id))
}

#[tauri::command]
pub fn list_world_chapters_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<WorldChapter>> {
    db.with(|c| list_world_chapters(c, &world_id))
}

#[tauri::command]
pub fn create_membership_cmd(db: State<Db>, input: MembershipInput) -> DbResult<Membership> {
    db.with(|c| create_membership(c, input))
}

#[tauri::command]
pub fn update_membership_cmd(db: State<Db>, id: String, update: MembershipUpdate) -> DbResult<Membership> {
    db.with(|c| update_membership(c, &id, update))
}

#[tauri::command]
pub fn delete_membership_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| delete_membership(c, &id))
}

#[tauri::command]
pub fn list_character_memberships_cmd(db: State<Db>, character_id: String) -> DbResult<Vec<CharacterMembership>> {
    db.with(|c| list_character_memberships(c, &character_id))
}

#[tauri::command]
pub fn list_group_members_cmd(
    db: State<Db>,
    group_id: String,
    as_of_chapter_id: Option<String>,
) -> DbResult<Vec<GroupMember>> {
    db.with(|c| list_group_members(c, &group_id, as_of_chapter_id.as_deref()))
}

#[tauri::command]
pub fn get_graph_cmd(db: State<Db>, world_id: String, as_of_chapter_id: Option<String>) -> DbResult<Graph> {
    db.with(|c| get_graph(c, &world_id, as_of_chapter_id.as_deref()))
}
