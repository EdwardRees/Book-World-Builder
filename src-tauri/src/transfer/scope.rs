//! Which rows belong to a world. The map is written by hand from the schema's foreign keys and kept honest by a test
//! (`every_table_is_classified`): a new migration that adds a table fails it until the table is listed here, either as
//! owned by a world (it is exported and imported with it) or as local-only (it never leaves the computer).

/// Tables that stay on this computer: app settings, installed themes and the transfer bookkeeping itself.
// Only the tests read this list (it guards every table being classified), so the lint is silenced outside tests.
#[cfg_attr(not(test), allow(dead_code))]
pub const LOCAL_ONLY: &[&str] = &["settings", "app_themes", "world_sync"];

/// A table whose rows belong to a world, and the WHERE clause that selects them (`?1` is the world id).
pub struct Owned {
    pub table: &'static str,
    pub world_where: &'static str,
}

const fn o(table: &'static str, world_where: &'static str) -> Owned {
    Owned { table, world_where }
}

pub const OWNED: &[Owned] = &[
    o("worlds", "id = ?1"),
    o("books", "world_id = ?1"),
    o("assets", "world_id = ?1"),
    o("audit_dismissals", "world_id = ?1"),
    o("boards", "world_id = ?1"),
    o("calendars", "world_id = ?1"),
    o("entries", "world_id = ?1"),
    o("entry_groups", "world_id = ?1"),
    o("entry_templates", "world_id = ?1"),
    o("facts", "world_id = ?1"),
    o("glossary_terms", "world_id = ?1"),
    o("maps", "world_id = ?1"),
    o("relationships", "world_id = ?1"),
    o("slug_redirects", "world_id = ?1"),
    o("tags", "world_id = ?1"),
    o("timeline_events", "world_id = ?1"),
    o("view_layouts", "world_id = ?1"),
    o("book_styles", "book_id IN (SELECT id FROM books WHERE world_id = ?1)"),
    o("book_style_settings", "book_id IN (SELECT id FROM books WHERE world_id = ?1)"),
    o("imports", "book_id IN (SELECT id FROM books WHERE world_id = ?1)"),
    o("chapters", "book_id IN (SELECT id FROM books WHERE world_id = ?1)"),
    o("entry_book_states", "book_id IN (SELECT id FROM books WHERE world_id = ?1)"),
    o("chapter_revisions", "chapter_id IN (SELECT c.id FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id = ?1)"),
    o("mentions", "chapter_id IN (SELECT c.id FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id = ?1)"),
    o("aliases", "entry_id IN (SELECT id FROM entries WHERE world_id = ?1)"),
    o("entry_tags", "entry_id IN (SELECT id FROM entries WHERE world_id = ?1)"),
    o("entry_links", "source_entry_id IN (SELECT id FROM entries WHERE world_id = ?1)"),
    o("family_links", "child_id IN (SELECT id FROM entries WHERE world_id = ?1)"),
    o("memberships", "character_id IN (SELECT id FROM entries WHERE world_id = ?1)"),
    o("partnerships", "entry_a_id IN (SELECT id FROM entries WHERE world_id = ?1)"),
    o("sibling_links", "entry_a_id IN (SELECT id FROM entries WHERE world_id = ?1)"),
    o("timeline_event_participants", "event_id IN (SELECT id FROM timeline_events WHERE world_id = ?1)"),
    o("fact_knowledge", "fact_id IN (SELECT id FROM facts WHERE world_id = ?1)"),
    o("board_items", "board_id IN (SELECT id FROM boards WHERE world_id = ?1)"),
    o("board_links", "board_id IN (SELECT id FROM boards WHERE world_id = ?1)"),
    o("map_pins", "map_id IN (SELECT id FROM maps WHERE world_id = ?1)"),
    o("map_regions", "map_id IN (SELECT id FROM maps WHERE world_id = ?1)"),
    o("map_paths", "map_id IN (SELECT id FROM maps WHERE world_id = ?1)"),
    o("asset_blobs", "asset_id IN (SELECT id FROM assets WHERE world_id = ?1)"),
];

/// The tables a single book owns, with the WHERE clause that selects its rows (`?1` is the book id). A book file is
/// seeded from these; the shared world rows it needs are added by `collect` (entries the book refers to and so on).
pub const BOOK_OWNED: &[(&str, &str)] = &[
    ("books", "id = ?1"),
    ("book_styles", "book_id = ?1"),
    ("book_style_settings", "book_id = ?1"),
    ("imports", "book_id = ?1"),
    ("chapters", "book_id = ?1"),
    ("entry_book_states", "book_id = ?1"),
    ("chapter_revisions", "chapter_id IN (SELECT id FROM chapters WHERE book_id = ?1)"),
    ("mentions", "chapter_id IN (SELECT id FROM chapters WHERE book_id = ?1)"),
];
