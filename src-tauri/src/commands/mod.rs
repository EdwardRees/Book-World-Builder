pub mod assets;
pub mod book_states;
pub mod book_styles;
pub mod boards;
pub mod books;
pub mod chapters;
pub mod entries;
pub mod entry_groups;
pub mod family;
pub mod glossary;
pub mod knowledge;
pub mod links;
pub mod maps;
pub mod places;
pub mod relationships;
pub mod search;
pub mod series;
pub mod settings;
pub mod tags;
pub mod templates;
pub mod themes;
pub mod timeline;
pub mod view_layouts;

use crate::db::{DbError, DbResult};
use assets::{Asset, AssetUsage, DeleteReport, MissingAlt, PurgeReport};
use book_states::{BookEntryState, BookState, SeriesBible};
use book_styles::StyleState;
use boards::{BoardItemRestore, BoardLinkRestore, BoardRestored};
use boards::{BoardDetail, BoardItem, BoardItemInput, BoardItemUpdate, BoardLink, BoardRecord, BoardSummary, BoardUpdate, EntryBoardRef, ItemMove, ItemZ, LayerOp};
use books::{BookSummary, BookUpdate, DeleteBookReport, DeleteImpact, ShelfWorld};
use chapters::*;
use entries::*;
use entry_groups::{EntryGroup, EntryLayout, EntryLayoutSlot};
use family::{
    CharacterRelatives, EntryFamilyLink, EntryPartnership, FamilyGraph, FamilyLink, FamilyLinkInput, FamilyLinkUpdate, Partnership,
    PartnershipInput, PartnershipUpdate, SiblingLink, SiblingLinkInput, SiblingLinkUpdate, EntrySiblingLink, SiblingSuggestion,
};
use glossary::*;
use maps::{
    EntryMaps, MapDetail, MapInput, MapPath, MapPin, MapRecord, MapRegion, MapSummary, MapUpdate, PathInput, PathUpdate, PinInput,
    PinUpdate, RegionInput, RegionUpdate,
};
use places::{PlaceChild, PlaceConnections, PlaceRef, PlaceTreeNode};
use links::{Backlink, BrokenLink, EntryLinkRow, SlugResolution};
use relationships::*;
use search::{ManuscriptFind, SearchResults, SearchScope};
use tags::{IndexEntry, IndexSort, Tag};
use templates::{Template, TemplateInput, TemplateUpdate};
use timeline::{AgeInfo, CalendarInput, CalendarRecord, LifeDates, TimelineEvent, TimelineEventInput};
use rusqlite::Connection;
use std::sync::{Arc, Mutex};

pub struct Db(pub Mutex<Connection>);

/// The app data folder: holds the database, `assets/` and `themes/`.
pub struct AppDir(pub std::path::PathBuf);

impl Db {
    fn with<T>(&self, f: impl FnOnce(&Connection) -> DbResult<T>) -> DbResult<T> {
        let conn = self.0.lock().map_err(|_| DbError::Invalid("database lock poisoned".into()))?;
        f(&conn)
    }
}

/// Everything a command can ask for besides its JSON arguments. The desktop app builds one piece at a time as
/// Tauri state; the web build (and tests) hold them together and call [`dispatch`].
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub struct Ctx {
    pub db: Db,
    pub dir: AppDir,
    pub speller: Arc<crate::spell::Speller>,
}

#[derive(serde::Serialize)]
pub struct SpellCheckResult {
    /// False when no dictionary is bundled for the book's language (nothing is flagged then).
    pub supported: bool,
    pub misspelled: Vec<String>,
}

fn book_context(c: &Connection, book_id: &str) -> DbResult<(String, String)> {
    use rusqlite::OptionalExtension;
    c.query_row("SELECT world_id, language FROM books WHERE id=?1", [book_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("book {book_id}")))
}

// Every command below is declared once, here. `wf_commands!` (src/dispatch.rs) turns each into:
//   - a plain function in `cmd_impl` taking the context pieces by reference,
//   - a `#[tauri::command]` wrapper (desktop build only) with the same name, taking `State<..>`,
//   - an entry in `COMMAND_NAMES` and in `dispatch_command` (the JSON entry point used by the web build).
// The context arguments are recognised by name: `db`, `dir` and `speller`. A command that takes `dir`, `path` or
// `dest_path` needs the operating system's files and is answered with a "not available in the web build" error.
crate::dispatch::wf_commands! {

pub fn get_book(db: State<Db>) -> DbResult<BookInfo> {
    db.with(books::active_book)
}

pub fn list_books_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<BookSummary>> {
    db.with(|c| books::list_books(c, &world_id))
}

pub fn create_book_cmd(db: State<Db>, world_id: String, title: String, subtitle: Option<String>, author: Option<String>) -> DbResult<BookInfo> {
    db.with(|c| books::create_book(c, &world_id, &title, subtitle, author))
}

pub fn reorder_books_cmd(db: State<Db>, world_id: String, ordered_ids: Vec<String>) -> DbResult<Vec<BookSummary>> {
    db.with(|c| books::reorder_books(c, &world_id, &ordered_ids))
}

pub fn book_delete_impact_cmd(db: State<Db>, book_id: String) -> DbResult<DeleteImpact> {
    db.with(|c| books::delete_impact(c, &book_id))
}

pub fn delete_book_cmd(db: State<Db>, book_id: String, confirm: bool) -> DbResult<DeleteBookReport> {
    db.with(|c| books::delete_book(c, &book_id, confirm))
}

pub fn list_shelf_cmd(db: State<Db>) -> DbResult<Vec<ShelfWorld>> {
    db.with(books::list_shelf)
}

pub fn create_standalone_book_cmd(db: State<Db>, title: String, subtitle: Option<String>, author: Option<String>) -> DbResult<BookInfo> {
    db.with(|c| books::create_standalone_book(c, &title, subtitle, author))
}

pub fn name_series_cmd(db: State<Db>, world_id: String, name: String) -> DbResult<ShelfWorld> {
    db.with(|c| books::name_series(c, &world_id, &name))
}

pub fn preview_join_cmd(db: State<Db>, book_id: String, target_world_id: String) -> DbResult<series::JoinPreview> {
    db.with(|c| series::preview_join(c, &book_id, &target_world_id))
}

pub fn check_join_cmd(
    db: State<Db>,
    book_id: String,
    target_world_id: String,
    choices: Vec<series::JoinChoice>,
    new_series_name: Option<String>,
) -> DbResult<()> {
    db.with(|c| series::check_join(c, &book_id, &target_world_id, &choices, new_series_name))
}

pub fn join_series_cmd(
    db: State<Db>,
    book_id: String,
    target_world_id: String,
    choices: Vec<series::JoinChoice>,
    new_series_name: Option<String>,
) -> DbResult<ShelfWorld> {
    db.with(|c| series::join_series(c, &book_id, &target_world_id, &choices, new_series_name))
}

pub fn leave_series_cmd(db: State<Db>, book_id: String) -> DbResult<ShelfWorld> {
    db.with(|c| series::leave_series(c, &book_id))
}

pub fn set_active_book_cmd(db: State<Db>, book_id: String) -> DbResult<BookInfo> {
    db.with(|c| books::set_active_book(c, &book_id))
}

pub fn list_chapters_cmd(db: State<Db>, book_id: String) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| list_chapters(c, &book_id))
}

pub fn list_chapter_overview_cmd(db: State<Db>, book_id: String) -> DbResult<Vec<ChapterOverview>> {
    db.with(|c| list_chapter_overview(c, &book_id))
}

pub fn get_chapter_cmd(db: State<Db>, id: String) -> DbResult<Chapter> {
    db.with(|c| get_chapter(c, &id))
}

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

pub fn update_chapter_meta_cmd(db: State<Db>, id: String, meta: ChapterMeta) -> DbResult<ChapterSummary> {
    db.with(|c| update_chapter_meta(c, &id, meta))
}

pub fn update_chapter_breakdown_cmd(db: State<Db>, id: String, update: BreakdownUpdate) -> DbResult<Chapter> {
    db.with(|c| update_chapter_breakdown(c, &id, update))
}

pub fn save_chapter_content_cmd(db: State<Db>, id: String, content: String) -> DbResult<SaveResult> {
    db.with(|c| save_chapter_content(c, &id, &content, AUTO_REVISION_INTERVAL_SECS))
}

pub fn replace_in_chapters_cmd(db: State<Db>, book_id: String, edits: Vec<ReplaceEdit>) -> DbResult<Vec<ReplaceResult>> {
    db.with(|c| replace_in_chapters(c, &book_id, &edits))
}

pub fn reorder_chapters_cmd(db: State<Db>, book_id: String, ordered_ids: Vec<String>) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| reorder_chapters(c, &book_id, &ordered_ids))
}

pub fn delete_chapter_cmd(db: State<Db>, id: String) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| delete_chapter(c, &id))
}

pub fn create_manual_revision_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| create_manual_revision(c, &id))
}

pub fn list_revisions_cmd(db: State<Db>, chapter_id: String) -> DbResult<Vec<Revision>> {
    db.with(|c| list_revisions(c, &chapter_id))
}

pub fn restore_revision_cmd(db: State<Db>, revision_id: String) -> DbResult<Chapter> {
    db.with(|c| restore_revision(c, &revision_id))
}

pub fn preview_import_cmd(db: State<Db>, dir: State<AppDir>, path: String, world_id: String) -> DbResult<crate::import::ImportPreview> {
    let p = std::path::Path::new(&path);
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let bytes = crate::import::read_input_file(p)?;
    let mut preview = crate::import::preview_from_bytes(&name, &bytes)?;
    // Pictures go into the asset store now so the review (and the commit) refer to them by id.
    db.with(|c| crate::import::store::store_images(c, &dir.0, &world_id, &mut preview))?;
    Ok(preview)
}

pub fn commit_import_cmd(
    db: State<Db>,
    book_id: String,
    source_name: String,
    format: String,
    tracked_changes_found: bool,
    chapters: Vec<crate::import::commit::ImportChapter>,
    para_default: Option<crate::import::ParaFormat>,
) -> DbResult<Vec<ChapterSummary>> {
    db.with(|c| {
        crate::import::commit::commit_import(c, &book_id, &source_name, &format, tracked_changes_found, chapters, para_default)?;
        list_chapters(c, &book_id)
    })
}

// ---------------------------------------------------------------
// Entries, aliases, mentions
// ---------------------------------------------------------------

pub fn create_entry_cmd(db: State<Db>, world_id: String, entry_type: String, name: String) -> DbResult<Entry> {
    db.with(|c| create_entry(c, &world_id, &entry_type, &name))
}

pub fn get_entry_cmd(db: State<Db>, id: String) -> DbResult<Entry> {
    db.with(|c| get_entry(c, &id))
}

pub fn list_entries_cmd(db: State<Db>, world_id: String, entry_type: Option<String>) -> DbResult<Vec<EntrySummary>> {
    db.with(|c| list_entries(c, &world_id, entry_type.as_deref()))
}

pub fn reorder_entries_cmd(db: State<Db>, world_id: String, entry_type: String, ordered_ids: Vec<String>) -> DbResult<Vec<EntrySummary>> {
    db.with(|c| reorder_entries(c, &world_id, &entry_type, &ordered_ids))
}

pub fn clear_entry_order_cmd(db: State<Db>, world_id: String, entry_type: String) -> DbResult<Vec<EntrySummary>> {
    db.with(|c| clear_entry_order(c, &world_id, &entry_type))
}

pub fn list_entry_groups_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<EntryGroup>> {
    db.with(|c| entry_groups::list_entry_groups(c, &world_id))
}

pub fn create_entry_group_cmd(db: State<Db>, world_id: String, entry_type: String, name: String) -> DbResult<EntryGroup> {
    db.with(|c| entry_groups::create_entry_group(c, &world_id, &entry_type, &name))
}

pub fn rename_entry_group_cmd(db: State<Db>, id: String, name: String) -> DbResult<EntryGroup> {
    db.with(|c| entry_groups::rename_entry_group(c, &id, &name))
}

pub fn delete_entry_group_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| entry_groups::delete_entry_group(c, &id))
}

pub fn set_entry_group_collapsed_cmd(db: State<Db>, id: String, collapsed: bool) -> DbResult<EntryGroup> {
    db.with(|c| entry_groups::set_entry_group_collapsed(c, &id, collapsed))
}

pub fn save_entry_layout_cmd(db: State<Db>, world_id: String, entry_type: String, slots: Vec<EntryLayoutSlot>) -> DbResult<EntryLayout> {
    db.with(|c| entry_groups::save_entry_layout(c, &world_id, &entry_type, &slots))
}

pub fn update_entry_cmd(db: State<Db>, id: String, update: EntryUpdate) -> DbResult<Entry> {
    db.with(|c| update_entry(c, &id, update))
}

pub fn delete_entry_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| delete_entry(c, &id))
}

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

pub fn update_alias_cmd(db: State<Db>, id: String, update: AliasUpdate) -> DbResult<Entry> {
    db.with(|c| update_alias(c, &id, update))
}

pub fn delete_alias_cmd(db: State<Db>, id: String) -> DbResult<Entry> {
    db.with(|c| delete_alias(c, &id))
}

pub fn entry_appearances_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<Appearance>> {
    db.with(|c| entry_appearances(c, &entry_id))
}

pub fn chapter_characters_cmd(db: State<Db>, chapter_id: String) -> DbResult<Vec<ChapterEntryMention>> {
    db.with(|c| chapter_characters(c, &chapter_id))
}

pub fn ambiguous_review_list_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<crate::mentions::AmbiguousReviewItem>> {
    db.with(|c| crate::mentions::ambiguous_review_list(c, &world_id))
}

pub fn chapter_ambiguous_cmd(db: State<Db>, chapter_id: String) -> DbResult<Vec<crate::mentions::ChapterAmbiguous>> {
    db.with(|c| crate::mentions::chapter_ambiguous(c, &chapter_id))
}

pub fn list_world_aliases_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<WorldAlias>> {
    db.with(|c| list_world_aliases(c, &world_id))
}

// ---------------------------------------------------------------
// Wiki: templates, links, tags, index, search
// ---------------------------------------------------------------

pub fn list_templates_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<Template>> {
    db.with(|c| templates::list_templates(c, &world_id))
}

pub fn create_template_cmd(db: State<Db>, world_id: String, input: TemplateInput) -> DbResult<Template> {
    db.with(|c| templates::create_template(c, &world_id, input))
}

pub fn update_template_cmd(db: State<Db>, id: String, update: TemplateUpdate) -> DbResult<Template> {
    db.with(|c| templates::update_template(c, &id, update))
}

pub fn delete_template_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| templates::delete_template(c, &id))
}

pub fn entry_links_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<EntryLinkRow>> {
    db.with(|c| links::entry_links(c, &entry_id))
}

pub fn entry_backlinks_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<Backlink>> {
    db.with(|c| links::entry_backlinks(c, &entry_id))
}

pub fn broken_links_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<BrokenLink>> {
    db.with(|c| links::broken_links(c, &world_id))
}

pub fn resolve_slug_cmd(db: State<Db>, world_id: String, slug: String) -> DbResult<Option<SlugResolution>> {
    db.with(|c| links::resolve_slug(c, &world_id, &slug))
}

pub fn first_appearance_cmd(db: State<Db>, entry_id: String) -> DbResult<Option<Appearance>> {
    db.with(|c| links::first_appearance(c, &entry_id))
}

pub fn list_tags_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<Tag>> {
    db.with(|c| tags::list_tags(c, &world_id))
}

pub fn entry_tags_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<Tag>> {
    db.with(|c| tags::entry_tags(c, &entry_id))
}

pub fn add_entry_tag_cmd(db: State<Db>, entry_id: String, name: String) -> DbResult<Vec<Tag>> {
    db.with(|c| tags::add_entry_tag(c, &entry_id, &name))
}

pub fn remove_entry_tag_cmd(db: State<Db>, entry_id: String, tag_id: String) -> DbResult<Vec<Tag>> {
    db.with(|c| tags::remove_entry_tag(c, &entry_id, &tag_id))
}

pub fn rename_tag_cmd(db: State<Db>, id: String, name: String) -> DbResult<Tag> {
    db.with(|c| tags::rename_tag(c, &id, &name))
}

pub fn delete_tag_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| tags::delete_tag(c, &id))
}

pub fn wiki_index_cmd(
    db: State<Db>,
    world_id: String,
    entry_type: Option<String>,
    tag_id: Option<String>,
    sort: IndexSort,
    limit: Option<usize>,
) -> DbResult<Vec<IndexEntry>> {
    db.with(|c| tags::wiki_index(c, &world_id, entry_type.as_deref(), tag_id.as_deref(), sort, limit))
}

pub fn search_cmd(db: State<Db>, world_id: String, query: String, scope: SearchScope, limit: Option<usize>) -> DbResult<SearchResults> {
    db.with(|c| search::search(c, &world_id, &query, scope, limit.unwrap_or(30)))
}

pub fn find_in_manuscript_cmd(
    db: State<Db>,
    world_id: String,
    query: String,
    expand_aliases: bool,
    limit: Option<usize>,
) -> DbResult<ManuscriptFind> {
    db.with(|c| search::find_in_manuscript(c, &world_id, &query, expand_aliases, limit.unwrap_or(200)))
}

// ---------------------------------------------------------------
// Relationships, memberships, graph
// ---------------------------------------------------------------

pub fn relationship_kinds_cmd() -> DbResult<Vec<KindSuggestion>> {
    Ok(relationship_kinds())
}

pub fn create_relationship_cmd(db: State<Db>, input: RelationshipInput) -> DbResult<Relationship> {
    db.with(|c| create_relationship(c, input))
}

pub fn update_relationship_cmd(db: State<Db>, id: String, update: RelationshipUpdate) -> DbResult<Relationship> {
    db.with(|c| update_relationship(c, &id, update))
}

pub fn delete_relationship_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| delete_relationship(c, &id))
}

pub fn list_entry_relationships_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<EntryRelationship>> {
    db.with(|c| list_entry_relationships(c, &entry_id))
}

pub fn list_world_relationships_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<Relationship>> {
    db.with(|c| list_world_relationships(c, &world_id))
}

pub fn list_world_chapters_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<WorldChapter>> {
    db.with(|c| list_world_chapters(c, &world_id))
}

pub fn create_membership_cmd(db: State<Db>, input: MembershipInput) -> DbResult<Membership> {
    db.with(|c| create_membership(c, input))
}

pub fn update_membership_cmd(db: State<Db>, id: String, update: MembershipUpdate) -> DbResult<Membership> {
    db.with(|c| update_membership(c, &id, update))
}

pub fn delete_membership_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| delete_membership(c, &id))
}

pub fn list_character_memberships_cmd(db: State<Db>, character_id: String) -> DbResult<Vec<CharacterMembership>> {
    db.with(|c| list_character_memberships(c, &character_id))
}

pub fn list_group_members_cmd(
    db: State<Db>,
    group_id: String,
    as_of_chapter_id: Option<String>,
) -> DbResult<Vec<GroupMember>> {
    db.with(|c| list_group_members(c, &group_id, as_of_chapter_id.as_deref()))
}

pub fn get_graph_cmd(db: State<Db>, world_id: String, as_of_chapter_id: Option<String>) -> DbResult<Graph> {
    db.with(|c| get_graph(c, &world_id, as_of_chapter_id.as_deref()))
}

// ---------------------------------------------------------------
// Glossary, settings, spell-check
// ---------------------------------------------------------------

pub fn list_glossary_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<GlossaryTerm>> {
    db.with(|c| list_glossary(c, &world_id))
}

pub fn create_glossary_term_cmd(db: State<Db>, world_id: String, input: GlossaryInput) -> DbResult<GlossaryTerm> {
    db.with(|c| create_glossary_term(c, &world_id, input))
}

pub fn update_glossary_term_cmd(db: State<Db>, id: String, update: GlossaryUpdate) -> DbResult<GlossaryTerm> {
    db.with(|c| update_glossary_term(c, &id, update))
}

pub fn delete_glossary_term_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| delete_glossary_term(c, &id))
}

pub fn list_settings_cmd(db: State<Db>) -> DbResult<std::collections::HashMap<String, String>> {
    db.with(settings::list_settings)
}

pub fn get_setting_cmd(db: State<Db>, key: String) -> DbResult<Option<String>> {
    db.with(|c| settings::get_setting(c, &key))
}

pub fn set_setting_cmd(db: State<Db>, key: String, value: String) -> DbResult<()> {
    db.with(|c| settings::set_setting(c, &key, &value))
}

/// Batch check of distinct words against the book language's dictionary and the world's ignore list.
pub fn spell_check_cmd(
    db: State<Db>,
    speller: State<std::sync::Arc<crate::spell::Speller>>,
    book_id: String,
    words: Vec<String>,
) -> DbResult<SpellCheckResult> {
    let (world_id, language) = db.with(|c| book_context(c, &book_id))?;
    let Some(dict) = speller.for_language(&language) else {
        return Ok(SpellCheckResult { supported: false, misspelled: vec![] });
    };
    let ignore = db.with(|c| crate::spell::world_ignore_words(c, &world_id))?;
    Ok(SpellCheckResult { supported: true, misspelled: crate::spell::check_words(&dict, &words, &ignore) })
}

pub fn spell_suggest_cmd(
    db: State<Db>,
    speller: State<std::sync::Arc<crate::spell::Speller>>,
    book_id: String,
    word: String,
    limit: Option<usize>,
) -> DbResult<Vec<String>> {
    let (_, language) = db.with(|c| book_context(c, &book_id))?;
    Ok(match speller.for_language(&language) {
        Some(dict) => crate::spell::suggest(&dict, &word, limit.unwrap_or(5).min(10)),
        None => vec![],
    })
}

// ---------------------------------------------------------------
// Books and book styles
// ---------------------------------------------------------------

/// Sets (asset id given) or removes (`None`) a book's cover image; returns the cover's alt text.
pub fn set_book_cover_cmd(db: State<Db>, book_id: String, asset_id: Option<String>, alt: Option<String>) -> DbResult<Option<String>> {
    db.with(|c| books::set_book_cover(c, &book_id, asset_id.as_deref(), alt.as_deref()))
}

pub fn update_book_cmd(db: State<Db>, book_id: String, update: BookUpdate) -> DbResult<BookInfo> {
    db.with(|c| books::update_book(c, &book_id, update))
}

pub fn get_book_style_cmd(db: State<Db>, book_id: String) -> DbResult<serde_json::Value> {
    db.with(|c| books::get_book_style(c, &book_id))
}

pub fn update_book_style_cmd(db: State<Db>, book_id: String, patch: serde_json::Value) -> DbResult<serde_json::Value> {
    db.with(|c| books::update_book_style(c, &book_id, &patch))
}

/// Typed per-book style settings (trim, margins, fonts, chapter headings, front/back matter). Defaults when none are saved.
pub fn get_book_layout_cmd(db: State<Db>, book_id: String) -> DbResult<StyleState> {
    db.with(|c| book_styles::get_style_settings(c, &book_id))
}

/// Merge patch over the current settings; validated as a whole, nothing is saved when it is rejected.
pub fn update_book_layout_cmd(db: State<Db>, book_id: String, patch: serde_json::Value) -> DbResult<StyleState> {
    db.with(|c| book_styles::update_style_settings(c, &book_id, &patch))
}

pub fn reset_book_layout_cmd(db: State<Db>, book_id: String) -> DbResult<StyleState> {
    db.with(|c| book_styles::reset_style_settings(c, &book_id))
}

// ---------------------------------------------------------------
// Assets
// ---------------------------------------------------------------

pub fn import_asset_cmd(db: State<Db>, dir: State<AppDir>, world_id: String, path: String) -> DbResult<Asset> {
    db.with(|c| assets::import_asset(c, &dir.0, &world_id, std::path::Path::new(&path)))
}

pub fn get_asset_cmd(db: State<Db>, id: String) -> DbResult<Asset> {
    db.with(|c| assets::get_asset(c, &id))
}

pub fn list_assets_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<Asset>> {
    db.with(|c| assets::list_assets(c, &world_id))
}

pub fn update_asset_alt_cmd(db: State<Db>, id: String, alt: String) -> DbResult<Asset> {
    db.with(|c| assets::update_asset_alt(c, &id, &alt))
}

pub fn asset_data_url_cmd(db: State<Db>, dir: State<AppDir>, id: String) -> DbResult<String> {
    db.with(|c| assets::asset_data_url(c, &dir.0, &id))
}

pub fn asset_usage_cmd(db: State<Db>, id: String) -> DbResult<AssetUsage> {
    db.with(|c| assets::asset_usage(c, &id))
}

pub fn delete_asset_cmd(db: State<Db>, dir: State<AppDir>, id: String, force: bool) -> DbResult<DeleteReport> {
    db.with(|c| assets::delete_asset(c, &dir.0, &id, force))
}

/// Deletes image files no asset record refers to (left behind when a world is deleted). Desktop only; the browser
/// keeps images in the database, where they go with their rows.
pub fn purge_orphan_assets_cmd(db: State<Db>, dir: State<AppDir>) -> DbResult<PurgeReport> {
    db.with(|c| assets::purge_orphan_assets(c, &assets::assets_dir(&dir.0)))
}

pub fn images_missing_alt_cmd(db: State<Db>, book_id: String) -> DbResult<Vec<MissingAlt>> {
    db.with(|c| assets::images_missing_alt(c, &book_id))
}

// ---------------------------------------------------------------
// Boards
// ---------------------------------------------------------------

pub fn list_boards_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<BoardSummary>> {
    db.with(|c| boards::list_boards(c, &world_id))
}

pub fn get_board_cmd(db: State<Db>, id: String) -> DbResult<BoardDetail> {
    db.with(|c| boards::get_board(c, &id))
}

pub fn create_board_cmd(db: State<Db>, world_id: String, name: String) -> DbResult<BoardRecord> {
    db.with(|c| boards::create_board(c, &world_id, &name))
}

pub fn update_board_cmd(db: State<Db>, id: String, update: BoardUpdate) -> DbResult<BoardRecord> {
    db.with(|c| boards::update_board(c, &id, update))
}

pub fn delete_board_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| boards::delete_board(c, &id))
}

pub fn create_board_item_cmd(db: State<Db>, board_id: String, input: BoardItemInput) -> DbResult<BoardItem> {
    db.with(|c| boards::create_item(c, &board_id, input))
}

pub fn update_board_item_cmd(db: State<Db>, id: String, update: BoardItemUpdate) -> DbResult<BoardItem> {
    db.with(|c| boards::update_item(c, &id, update))
}

pub fn move_board_items_cmd(db: State<Db>, board_id: String, moves: Vec<ItemMove>) -> DbResult<Vec<String>> {
    db.with(|c| boards::move_items(c, &board_id, &moves))
}

pub fn delete_board_item_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| boards::delete_item(c, &id))
}

pub fn restore_board_items_cmd(db: State<Db>, board_id: String, items: Vec<BoardItemRestore>, links: Vec<BoardLinkRestore>) -> DbResult<BoardRestored> {
    db.with(|c| boards::restore_items(c, &board_id, &items, &links))
}

pub fn delete_board_items_cmd(db: State<Db>, board_id: String, ids: Vec<String>) -> DbResult<Vec<String>> {
    db.with(|c| boards::delete_items(c, &board_id, &ids))
}

pub fn reorder_board_items_cmd(db: State<Db>, board_id: String, ids: Vec<String>, op: LayerOp) -> DbResult<Vec<ItemZ>> {
    db.with(|c| boards::reorder_items(c, &board_id, &ids, op))
}

pub fn create_board_link_cmd(db: State<Db>, board_id: String, from_item_id: String, to_item_id: String, label: Option<String>, direction: Option<String>) -> DbResult<BoardLink> {
    db.with(|c| boards::create_link_with_direction(c, &board_id, &from_item_id, &to_item_id, label, direction))
}

pub fn set_board_link_direction_cmd(db: State<Db>, id: String, direction: String) -> DbResult<BoardLink> {
    db.with(|c| boards::set_link_direction(c, &id, &direction))
}

pub fn update_board_link_cmd(db: State<Db>, id: String, label: Option<String>) -> DbResult<BoardLink> {
    db.with(|c| boards::update_link_label(c, &id, label))
}

pub fn delete_board_link_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| boards::delete_link(c, &id))
}

pub fn boards_for_entry_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<EntryBoardRef>> {
    db.with(|c| boards::boards_for_entry(c, &entry_id))
}

// ---------------------------------------------------------------
// Graph and family tree layouts (manual node positions)
// ---------------------------------------------------------------

pub fn list_view_layout_cmd(db: State<Db>, world_id: String, view: String) -> DbResult<Vec<view_layouts::NodePosition>> {
    db.with(|c| view_layouts::list_view_layout(c, &world_id, &view))
}

pub fn save_view_layout_cmd(db: State<Db>, world_id: String, view: String, positions: Vec<view_layouts::NodePosition>) -> DbResult<()> {
    db.with(|c| view_layouts::save_view_layout(c, &world_id, &view, &positions))
}

pub fn reset_view_layout_cmd(db: State<Db>, world_id: String, view: String) -> DbResult<usize> {
    db.with(|c| view_layouts::reset_view_layout(c, &world_id, &view))
}

// ---------------------------------------------------------------
// Maps
// ---------------------------------------------------------------

pub fn list_maps_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<MapSummary>> {
    db.with(|c| maps::list_maps(c, &world_id))
}

pub fn get_map_cmd(db: State<Db>, id: String) -> DbResult<MapDetail> {
    db.with(|c| maps::get_map(c, &id))
}

pub fn create_map_cmd(db: State<Db>, world_id: String, input: MapInput) -> DbResult<MapRecord> {
    db.with(|c| maps::create_map(c, &world_id, input))
}

pub fn update_map_cmd(db: State<Db>, id: String, update: MapUpdate) -> DbResult<MapRecord> {
    db.with(|c| maps::update_map(c, &id, update))
}

pub fn delete_map_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| maps::delete_map(c, &id))
}

pub fn create_map_pin_cmd(db: State<Db>, map_id: String, input: PinInput) -> DbResult<MapPin> {
    db.with(|c| maps::create_pin(c, &map_id, input))
}

pub fn update_map_pin_cmd(db: State<Db>, id: String, update: PinUpdate) -> DbResult<MapPin> {
    db.with(|c| maps::update_pin(c, &id, update))
}

pub fn delete_map_pin_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| maps::delete_pin(c, &id))
}

pub fn create_map_region_cmd(db: State<Db>, map_id: String, input: RegionInput) -> DbResult<MapRegion> {
    db.with(|c| maps::create_region(c, &map_id, input))
}

pub fn update_map_region_cmd(db: State<Db>, id: String, update: RegionUpdate) -> DbResult<MapRegion> {
    db.with(|c| maps::update_region(c, &id, update))
}

pub fn delete_map_region_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| maps::delete_region(c, &id))
}

pub fn create_map_path_cmd(db: State<Db>, map_id: String, input: PathInput) -> DbResult<MapPath> {
    db.with(|c| maps::create_path(c, &map_id, input))
}

pub fn update_map_path_cmd(db: State<Db>, id: String, update: PathUpdate) -> DbResult<MapPath> {
    db.with(|c| maps::update_path(c, &id, update))
}

pub fn delete_map_path_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| maps::delete_path(c, &id))
}

pub fn maps_for_entry_cmd(db: State<Db>, entry_id: String) -> DbResult<EntryMaps> {
    db.with(|c| maps::maps_for_entry(c, &entry_id))
}

// ---------------------------------------------------------------
// Family lines
// ---------------------------------------------------------------

pub fn create_family_link_cmd(db: State<Db>, input: FamilyLinkInput) -> DbResult<FamilyLink> {
    db.with(|c| family::create_family_link(c, input))
}

pub fn update_family_link_cmd(db: State<Db>, id: String, update: FamilyLinkUpdate) -> DbResult<FamilyLink> {
    db.with(|c| family::update_family_link(c, &id, update))
}

pub fn delete_family_link_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| family::delete_family_link(c, &id))
}

pub fn list_entry_family_links_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<EntryFamilyLink>> {
    db.with(|c| family::list_entry_family_links(c, &entry_id))
}

pub fn create_sibling_link_cmd(db: State<Db>, input: SiblingLinkInput) -> DbResult<SiblingLink> {
    db.with(|c| family::create_sibling_link(c, input))
}

pub fn update_sibling_link_cmd(db: State<Db>, id: String, update: SiblingLinkUpdate) -> DbResult<SiblingLink> {
    db.with(|c| family::update_sibling_link(c, &id, update))
}

pub fn delete_sibling_link_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| family::delete_sibling_link(c, &id))
}

pub fn list_entry_sibling_links_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<EntrySiblingLink>> {
    db.with(|c| family::list_entry_sibling_links(c, &entry_id))
}

pub fn suggest_entry_siblings_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<SiblingSuggestion>> {
    db.with(|c| family::suggest_entry_siblings(c, &entry_id))
}

pub fn create_partnership_cmd(db: State<Db>, input: PartnershipInput) -> DbResult<Partnership> {
    db.with(|c| family::create_partnership(c, input))
}

pub fn update_partnership_cmd(db: State<Db>, id: String, update: PartnershipUpdate) -> DbResult<Partnership> {
    db.with(|c| family::update_partnership(c, &id, update))
}

pub fn delete_partnership_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| family::delete_partnership(c, &id))
}

pub fn list_entry_partnerships_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<EntryPartnership>> {
    db.with(|c| family::list_entry_partnerships(c, &entry_id))
}

pub fn get_family_graph_cmd(
    db: State<Db>,
    entry_id: String,
    ancestors: u8,
    descendants: u8,
    include_spouse_families: bool,
    whole_family: Option<bool>,
    as_of_chapter_id: Option<String>,
) -> DbResult<FamilyGraph> {
    db.with(|c| {
        family::get_family_graph(c, &entry_id, ancestors, descendants, include_spouse_families, whole_family.unwrap_or(false), as_of_chapter_id.as_deref())
    })
}

pub fn character_relatives_cmd(db: State<Db>, entry_id: String) -> DbResult<CharacterRelatives> {
    db.with(|c| family::character_relatives(c, &entry_id))
}

/// Saves an exported family-tree image (`svg` text or base64 `png`) to a path chosen with the save dialog.
/// Returns the bytes written.
pub fn export_family_image_cmd(dest_path: String, format: String, data: String) -> DbResult<u64> {
    family::write_family_image(std::path::Path::new(&dest_path), &format, &data)
}

// ---------------------------------------------------------------
// Place hierarchy
// ---------------------------------------------------------------

pub fn place_breadcrumb_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<PlaceRef>> {
    db.with(|c| places::place_breadcrumb(c, &entry_id))
}

pub fn place_children_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<PlaceChild>> {
    db.with(|c| places::place_children(c, &entry_id))
}

pub fn place_tree_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<PlaceTreeNode>> {
    db.with(|c| places::place_tree(c, &world_id))
}

pub fn place_connections_cmd(db: State<Db>, entry_id: String) -> DbResult<PlaceConnections> {
    db.with(|c| places::place_connections(c, &entry_id))
}

// ---------------------------------------------------------------
// World audit
// ---------------------------------------------------------------

pub fn run_audit_cmd(db: State<Db>, world_id: String, include_dismissed: bool) -> DbResult<crate::audit::AuditReport> {
    db.with(|c| crate::audit::run_audit(c, &world_id, include_dismissed))
}

pub fn dismiss_finding_cmd(db: State<Db>, world_id: String, check_id: String, subject_key: String) -> DbResult<()> {
    db.with(|c| crate::audit::dismiss_finding(c, &world_id, &check_id, &subject_key))
}

pub fn restore_finding_cmd(db: State<Db>, world_id: String, check_id: String, subject_key: String) -> DbResult<()> {
    db.with(|c| crate::audit::restore_finding(c, &world_id, &check_id, &subject_key))
}

pub fn list_dismissed_findings_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<crate::audit::Dismissal>> {
    db.with(|c| crate::audit::list_dismissed(c, &world_id))
}

/// Deletes dismissals whose subject no longer produces a finding; returns how many.
pub fn prune_dismissals_cmd(db: State<Db>, world_id: String) -> DbResult<i64> {
    db.with(|c| crate::audit::prune_dismissals(c, &world_id))
}

// ---------------------------------------------------------------
// App themes
// ---------------------------------------------------------------

// The desktop keeps themes as files in `<app data>/themes/`. The browser passes an empty app folder, which
// `themes::store_in_db` reads as "keep them in the database" (the same convention as image blobs).

pub fn list_themes_cmd(db: State<Db>, dir: State<AppDir>) -> DbResult<themes::ThemeList> {
    if themes::store_in_db(&dir.0) {
        return db.with(themes::db_list_themes);
    }
    Ok(themes::list_themes(&themes::themes_dir(&dir.0)))
}

/// Creates (`id` None) or updates a user theme; the editor's Save. Validation is the loader's own.
pub fn save_theme_cmd(db: State<Db>, dir: State<AppDir>, id: Option<String>, name: String, variables: std::collections::BTreeMap<String, String>) -> DbResult<themes::Theme> {
    if themes::store_in_db(&dir.0) {
        return db.with(|c| themes::db_save_theme(c, id.as_deref(), &name, &variables));
    }
    themes::save_theme(&themes::themes_dir(&dir.0), id.as_deref(), &name, &variables)
}

pub fn delete_theme_cmd(db: State<Db>, dir: State<AppDir>, id: String) -> DbResult<()> {
    if themes::store_in_db(&dir.0) {
        return db.with(|c| themes::db_delete_theme(c, &id));
    }
    themes::delete_theme(&themes::themes_dir(&dir.0), &id)
}

pub fn import_theme_json_cmd(db: State<Db>, dir: State<AppDir>, text: String) -> DbResult<themes::Theme> {
    if themes::store_in_db(&dir.0) {
        return db.with(|c| themes::db_import_theme_json(c, &text));
    }
    themes::import_theme_json(&themes::themes_dir(&dir.0), &text)
}

/// Imports a `.json` file chosen with the open dialog (the path is checked in Rust).
pub fn import_theme_file_cmd(dir: State<AppDir>, path: String) -> DbResult<themes::Theme> {
    themes::import_theme_file(&themes::themes_dir(&dir.0), std::path::Path::new(&path))
}

pub fn get_theme_json_cmd(db: State<Db>, dir: State<AppDir>, id: String) -> DbResult<String> {
    if themes::store_in_db(&dir.0) {
        return db.with(|c| themes::db_get_theme_json(c, &id));
    }
    themes::get_theme_json(&themes::themes_dir(&dir.0), &id)
}

/// Writes a theme as JSON to a `.json` path chosen with the save dialog.
pub fn export_theme_file_cmd(dir: State<AppDir>, id: String, dest_path: String) -> DbResult<()> {
    themes::export_theme_file(&themes::themes_dir(&dir.0), &id, std::path::Path::new(&dest_path))
}

// ---------------------------------------------------------------
// Moving a world, series or book between computers
// ---------------------------------------------------------------

/// Writes the world or book to a `.inkally-world` file and says what it holds.
pub fn export_transfer_cmd(db: State<Db>, dir: State<AppDir>, scope: crate::transfer::collect::Scope, dest_path: String) -> DbResult<crate::transfer::file::Manifest> {
    db.with(|c| crate::transfer::export_to_path(c, &dir.0, &scope, std::path::Path::new(&dest_path)))
}

/// Reads a `.inkally-world` file and compares it with what is here. Changes nothing.
pub fn inspect_transfer_cmd(db: State<Db>, path: String) -> DbResult<crate::transfer::preview::TransferPreview> {
    db.with(|c| crate::transfer::inspect_path(c, std::path::Path::new(&path)))
}

/// Replaces the local copy with the file's (after a safety backup) or adds it as a separate copy.
pub fn import_transfer_cmd(db: State<Db>, dir: State<AppDir>, path: String, mode: crate::transfer::apply::ImportMode) -> DbResult<crate::transfer::apply::TransferReport> {
    db.with(|c| crate::transfer::import_from_path(c, &dir.0, std::path::Path::new(&path), mode))
}

// ---------------------------------------------------------------
// Export
// ---------------------------------------------------------------

/// Writes the book (or the chosen chapters) as a .docx at `dest_path`. When images lack alt text and
/// `options.allow_missing_alt` is false, nothing is written and the result lists them (`saved: false`).
pub fn export_docx_cmd(
    db: State<Db>,
    dir: State<AppDir>,
    book_id: String,
    dest_path: String,
    options: crate::export::ExportOptions,
) -> DbResult<crate::export::ExportResult> {
    db.with(|c| crate::export::export_docx_to_file(c, &dir.0, &book_id, std::path::Path::new(&dest_path), &options))
}

/// Writes the book (or the chosen chapters) as an OpenDocument Text (.odt) file at `dest_path`. Same options, path checks
/// and alt-text gate as the DOCX export.
pub fn export_odt_cmd(
    db: State<Db>,
    dir: State<AppDir>,
    book_id: String,
    dest_path: String,
    options: crate::export::ExportOptions,
) -> DbResult<crate::export::ExportResult> {
    db.with(|c| crate::export::export_odt_to_file(c, &dir.0, &book_id, std::path::Path::new(&dest_path), &options))
}

/// Writes the book (or the chosen chapters) as an EPUB 3 file at `dest_path` (same path checks and alt-text gate as DOCX).
pub fn export_epub_cmd(
    db: State<Db>,
    dir: State<AppDir>,
    book_id: String,
    dest_path: String,
    options: crate::export::EpubOptions,
) -> DbResult<crate::export::ExportResult> {
    db.with(|c| crate::export::export_epub_to_file(c, &dir.0, &book_id, std::path::Path::new(&dest_path), &options))
}

/// The EPUB's pages (HTML fragments) and stylesheet for the in-app e-reader preview. Writes nothing.
pub fn epub_preview_cmd(db: State<Db>, dir: State<AppDir>, book_id: String, chapter_ids: Option<Vec<String>>) -> DbResult<crate::export::epub::Preview> {
    db.with(|c| crate::export::epub_preview(c, &dir.0, &book_id, chapter_ids.as_deref()))
}

/// What the published wiki would contain at a spoiler horizon (counts, withheld entries, warnings). Writes nothing.
/// The report names withheld entries: it is for the author's eyes in the app and is never written into the site.
pub fn wiki_site_preview_cmd(db: State<Db>, dir: State<AppDir>, world_id: String, options: crate::export::wiki_site::WikiSiteOptions) -> DbResult<crate::export::wiki_site::WikiSiteReport> {
    db.with(|c| {
        let theme = crate::export::wiki_site::resolve_theme_in(c, &dir.0, &options.theme)?;
        Ok(crate::export::wiki_site::build_site(c, &world_id, &options, &theme, &mut crate::export::wiki_site::NoImages)?.report)
    })
}

/// Writes the spoiler-aware static wiki to `dest_path`: a `.zip` file, or a new or empty folder.
pub fn export_wiki_site_cmd(
    db: State<Db>,
    dir: State<AppDir>,
    world_id: String,
    dest_path: String,
    options: crate::export::wiki_site::WikiSiteOptions,
) -> DbResult<crate::export::wiki_site::WikiExportResult> {
    db.with(|c| {
        let theme = crate::export::wiki_site::resolve_theme_in(c, &dir.0, &options.theme)?;
        let mut images = crate::export::DbImages::new(c, &dir.0);
        crate::export::wiki_site::export_wiki_site(c, &mut images, &world_id, std::path::Path::new(&dest_path), &options, &theme)
    })
}

/// Sets or clears the chapter at which an entry is revealed (the published wiki hides it before that point).
pub fn set_entry_reveal_cmd(db: State<Db>, entry_id: String, chapter_id: Option<String>) -> DbResult<()> {
    db.with(|c| entries::set_entry_reveal(c, &entry_id, chapter_id.as_deref()))
}

/// The print document (standalone HTML with CSS paged-media rules, plus page geometry). Writes nothing.
pub fn print_document_cmd(db: State<Db>, dir: State<AppDir>, book_id: String, options: crate::export::print::PrintOptions) -> DbResult<crate::export::print::PrintDocument> {
    db.with(|c| crate::export::print_document(c, &dir.0, &book_id, &options))
}

// ---------------------------------------------------------------
// Backup and restore
// ---------------------------------------------------------------

pub fn backup_status_cmd(dir: State<AppDir>) -> DbResult<crate::backup::BackupStatus> {
    Ok(crate::backup::status(&dir.0))
}

/// Writes a backup zip (database snapshot + assets + themes) to a path chosen with the save dialog.
pub fn create_backup_cmd(db: State<Db>, dir: State<AppDir>, dest_path: String) -> DbResult<crate::backup::BackupInfo> {
    db.with(|c| crate::backup::create_manual_backup(c, &dir.0, std::path::Path::new(&dest_path)))
}

/// Writes a `safety-` zip into the backups folder before a risky change (deleting a book) and returns its file
/// name. Desktop only.
pub fn safety_backup_cmd(db: State<Db>, dir: State<AppDir>) -> DbResult<String> {
    db.with(|c| crate::backup::safety_backup(c, &dir.0, chrono::Utc::now()).map(|i| i.file_name))
}

/// Validates a backup (a chosen file, or an automatic backup by name) and describes it; changes nothing.
pub fn inspect_backup_cmd(db: State<Db>, dir: State<AppDir>, source: crate::backup::BackupRef) -> DbResult<crate::backup::BackupPreview> {
    db.with(|c| crate::backup::inspect_backup(c, &dir.0, &source))
}

/// Replaces the current book with a backup. Holds the database lock throughout; the frontend must
/// reload afterwards.
pub fn restore_backup_cmd(db: State<Db>, dir: State<AppDir>, source: crate::backup::BackupRef) -> DbResult<crate::backup::RestoreReport> {
    let mut conn = db.0.lock().map_err(|_| DbError::Invalid("database lock poisoned".into()))?;
    crate::backup::restore_backup(&mut conn, &dir.0, &source)
}

// ---- Timeline and calendars ----

pub fn list_calendars_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<CalendarRecord>> {
    db.with(|c| timeline::list_calendars(c, &world_id))
}

pub fn create_calendar_cmd(db: State<Db>, world_id: String, input: CalendarInput) -> DbResult<CalendarRecord> {
    db.with(|c| timeline::create_calendar(c, &world_id, input))
}

pub fn update_calendar_cmd(db: State<Db>, id: String, input: CalendarInput) -> DbResult<CalendarRecord> {
    db.with(|c| timeline::update_calendar(c, &id, input))
}

pub fn delete_calendar_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| timeline::delete_calendar(c, &id))
}

pub fn list_timeline_cmd(db: State<Db>, world_id: String, calendar_id: Option<String>, entry_id: Option<String>) -> DbResult<Vec<TimelineEvent>> {
    db.with(|c| timeline::list_timeline(c, &world_id, calendar_id.as_deref(), entry_id.as_deref()))
}

pub fn create_timeline_event_cmd(db: State<Db>, world_id: String, input: TimelineEventInput) -> DbResult<TimelineEvent> {
    db.with(|c| timeline::create_timeline_event(c, &world_id, input))
}

pub fn update_timeline_event_cmd(db: State<Db>, id: String, input: TimelineEventInput) -> DbResult<TimelineEvent> {
    db.with(|c| timeline::update_timeline_event(c, &id, input))
}

pub fn delete_timeline_event_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| timeline::delete_timeline_event(c, &id))
}

pub fn get_life_dates_cmd(db: State<Db>, entry_id: String) -> DbResult<LifeDates> {
    db.with(|c| timeline::get_life_dates(c, &entry_id))
}

pub fn set_life_dates_cmd(
    db: State<Db>,
    entry_id: String,
    calendar_id: Option<String>,
    born: Option<crate::calendar::Date>,
    died: Option<crate::calendar::Date>,
) -> DbResult<LifeDates> {
    db.with(|c| timeline::set_life_dates(c, &entry_id, calendar_id.as_deref(), born, died))
}

pub fn entry_age_cmd(db: State<Db>, entry_id: String, as_of: crate::calendar::Date, calendar_id: Option<String>) -> DbResult<Option<AgeInfo>> {
    db.with(|c| timeline::entry_age(c, &entry_id, &as_of, calendar_id.as_deref()))
}

pub fn list_entry_book_states_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<BookState>> {
    db.with(|c| book_states::list_entry_states(c, &entry_id))
}

pub fn list_book_states_cmd(db: State<Db>, book_id: String) -> DbResult<Vec<BookEntryState>> {
    db.with(|c| book_states::list_book_states(c, &book_id))
}

pub fn upsert_book_state_cmd(
    db: State<Db>,
    entry_id: String,
    book_id: String,
    role: Option<String>,
    summary: Option<String>,
    status: Option<String>,
) -> DbResult<BookState> {
    db.with(|c| book_states::upsert_book_state(c, &entry_id, &book_id, role, summary, status))
}

pub fn delete_book_state_cmd(db: State<Db>, entry_id: String, book_id: String) -> DbResult<()> {
    db.with(|c| book_states::delete_book_state(c, &entry_id, &book_id))
}

pub fn series_bible_cmd(db: State<Db>, world_id: String) -> DbResult<SeriesBible> {
    db.with(|c| book_states::series_bible(c, &world_id))
}

pub fn entry_reveal_point_cmd(db: State<Db>, entry_id: String) -> DbResult<Option<book_states::RevealPoint>> {
    db.with(|c| book_states::entry_reveal_point(c, &entry_id))
}

/// Saves the Bible table (header and rows, escaped here) as a CSV file at a path chosen with the save dialog.
/// Returns the bytes written.
pub fn export_bible_csv_cmd(dest_path: String, header: Vec<String>, rows: Vec<Vec<String>>) -> DbResult<u64> {
    book_states::write_bible_csv(std::path::Path::new(&dest_path), &header, &rows)
}

pub fn list_facts_cmd(db: State<Db>, world_id: String) -> DbResult<Vec<knowledge::Fact>> {
    db.with(|c| knowledge::list_facts(c, &world_id))
}

pub fn create_fact_cmd(db: State<Db>, world_id: String, input: knowledge::FactEdit) -> DbResult<knowledge::Fact> {
    db.with(|c| knowledge::create_fact(c, &world_id, input))
}

pub fn update_fact_cmd(db: State<Db>, id: String, input: knowledge::FactEdit) -> DbResult<knowledge::Fact> {
    db.with(|c| knowledge::update_fact(c, &id, input))
}

pub fn delete_fact_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| knowledge::delete_fact(c, &id))
}

pub fn create_knowledge_cmd(db: State<Db>, fact_id: String, entry_id: String, input: knowledge::KnowledgeEdit) -> DbResult<knowledge::Knowledge> {
    db.with(|c| knowledge::create_knowledge(c, &fact_id, &entry_id, input))
}

pub fn update_knowledge_cmd(db: State<Db>, id: String, input: knowledge::KnowledgeEdit) -> DbResult<knowledge::Knowledge> {
    db.with(|c| knowledge::update_knowledge(c, &id, input))
}

pub fn delete_knowledge_cmd(db: State<Db>, id: String) -> DbResult<()> {
    db.with(|c| knowledge::delete_knowledge(c, &id))
}

pub fn list_entry_knowledge_cmd(db: State<Db>, entry_id: String) -> DbResult<Vec<knowledge::CharacterKnowledge>> {
    db.with(|c| knowledge::list_entry_knowledge(c, &entry_id))
}

pub fn character_knowledge_cmd(db: State<Db>, entry_id: String, as_of_chapter_id: Option<String>) -> DbResult<Vec<knowledge::CharacterKnowledge>> {
    db.with(|c| knowledge::character_knowledge(c, &entry_id, as_of_chapter_id.as_deref()))
}

pub fn fact_knowers_cmd(db: State<Db>, fact_id: String, as_of_chapter_id: Option<String>) -> DbResult<knowledge::FactKnowers> {
    db.with(|c| knowledge::fact_knowers(c, &fact_id, as_of_chapter_id.as_deref()))
}

pub fn irony_gaps_cmd(db: State<Db>, entry_id: String, as_of_chapter_id: Option<String>) -> DbResult<Vec<knowledge::IronyGap>> {
    db.with(|c| knowledge::irony_gaps(c, &entry_id, as_of_chapter_id.as_deref()))
}

}

/// Commands that need the desktop shell itself (windows, the system file manager). The web build answers these
/// with an error; the desktop build registers them in `generate_handler!` like the rest.
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub const DESKTOP_ONLY: &[&str] = &["open_themes_folder_cmd", "open_print_window_cmd", "print_window_cmd", "legacy_find_cmd", "legacy_import_cmd"];

/// Commands that name a file (`path`, `dest_path`) or the app folder (`dir`). The browser build has neither, so
/// every one of them is in exactly one of these three lists (a test enforces it):
///
/// - `WEB_BYTES`: has a byte-based twin in `web_files` (the file's bytes in, or the built file's bytes out), reached
///   through `dispatch_bytes`. Called through plain `dispatch` they answer "not available".
/// - `WEB_DIR_OK`: uses `dir` only for images and custom themes; with the browser's empty folder they work as they
///   are (images and themes come from the database).
/// - `WEB_UNSUPPORTED`: answered with "not available in the web version yet" (the desktop backup zip: the browser has
///   its own backup of the database file).
// WEB_BYTES and WEB_DIR_OK are documentation the tests check (the dispatch tests read them); no non-test code does, in
// the desktop or the wasm build, so the dead-code lint is silenced outside tests.
#[cfg_attr(not(test), allow(dead_code))]
pub const WEB_BYTES: &[&str] = &[
    "preview_import_cmd",
    "import_asset_cmd",
    "export_docx_cmd",
    "export_odt_cmd",
    "export_epub_cmd",
    "export_wiki_site_cmd",
    "export_bible_csv_cmd",
    "export_family_image_cmd",
    "import_theme_file_cmd",
    "export_theme_file_cmd",
    "export_transfer_cmd",
    "inspect_transfer_cmd",
    "import_transfer_cmd",
];
#[cfg_attr(not(test), allow(dead_code))]
pub const WEB_DIR_OK: &[&str] = &[
    "asset_data_url_cmd",
    "delete_asset_cmd",
    "epub_preview_cmd",
    "wiki_site_preview_cmd",
    "print_document_cmd",
    "list_themes_cmd",
    "save_theme_cmd",
    "delete_theme_cmd",
    "import_theme_json_cmd",
    "get_theme_json_cmd",
];
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub const WEB_UNSUPPORTED: &[&str] = &[
    "backup_status_cmd",
    "create_backup_cmd",
    "safety_backup_cmd",
    "inspect_backup_cmd",
    "purge_orphan_assets_cmd",
    "restore_backup_cmd",
];

/// Runs the command `name` with its arguments as a JSON object (camelCase keys, as the frontend's `invoke` sends them)
/// and returns its result as JSON. Errors are the same user-facing strings the desktop app's invoke rejects with.
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub fn dispatch(ctx: &Ctx, name: &str, args: &serde_json::Value) -> Result<serde_json::Value, String> {
    match dispatch_command(ctx, name, args) {
        Some(r) => r,
        None if DESKTOP_ONLY.contains(&name) => Err(format!("`{name}` is only available in the desktop app.")),
        None => Err(format!("Unknown command `{name}`.")),
    }
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub fn open_themes_folder_cmd(app: tauri::AppHandle, dir: tauri::State<AppDir>) -> DbResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let d = themes::themes_dir(&dir.0);
    std::fs::create_dir_all(&d).map_err(|e| DbError::Invalid(format!("Could not create the themes folder: {e}")))?;
    app.opener()
        .open_path(d.to_string_lossy(), None::<&str>)
        .map_err(|e| DbError::Invalid(format!("Could not open the themes folder: {e}")))
}

/// TEMPORARY (see `legacy.rs`): looks for data left by the app's old name, WorldForge. Changes nothing.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn legacy_find_cmd(db: tauri::State<Db>, dir: tauri::State<AppDir>) -> DbResult<Option<crate::legacy::LegacyFound>> {
    db.with(|c| crate::legacy::find(c, &dir.0))
}

/// TEMPORARY (see `legacy.rs`): replaces the current book with the WorldForge one, after a safety backup.
/// The frontend must reload afterwards.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn legacy_import_cmd(db: tauri::State<Db>, dir: tauri::State<AppDir>) -> DbResult<crate::backup::RestoreReport> {
    let mut conn = db.0.lock().map_err(|_| DbError::Invalid("database lock poisoned".into()))?;
    crate::legacy::import(&mut conn, &dir.0)
}

/// Opens (or reuses) the "print" window, which shows only the print document so printing it does not print the app.
/// The request travels as an initialization script: a JSON literal, never string-built JavaScript.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn open_print_window_cmd(app: tauri::AppHandle, book_id: String, options: crate::export::print::PrintOptions) -> Result<(), String> {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("print") {
        let _ = w.close();
    }
    let req = serde_json::json!({ "book_id": book_id, "chapter_ids": options.chapter_ids, "toc": options.toc, "page_numbers": options.page_numbers });
    let script = format!("window.__PRINT_REQUEST__ = {};", req);
    tauri::WebviewWindowBuilder::new(&app, "print", tauri::WebviewUrl::App("print".into()))
        .title("Print preview")
        .inner_size(900.0, 800.0)
        .initialization_script(script)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Opens the system print dialog for the calling window (macOS: the native print operation; elsewhere: `window.print()`).
/// The user chooses a printer or "Save as PDF" there.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn print_window_cmd(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        window.print().map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        window.eval("window.print()").map_err(|e| e.to_string())
    }
}
