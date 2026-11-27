-- V2 Phase B: typed per-book style settings for the finished book (trim size, margins, fonts, chapter
-- headings, front and back matter). Additive: one new table, nothing existing is altered.
--
-- The older `book_styles` table (0001) holds loose JSON config (scene-break choice, words per page) and keeps
-- working as before; this table is separate so neither shape has to bend to the other.
-- A book without a row here uses the built-in defaults (no row is ever required). `settings` is JSON,
-- validated and normalised by Rust (commands/book_styles.rs). Deleting the book removes the row.

CREATE TABLE book_style_settings (
  book_id     TEXT PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,
  settings    TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);
