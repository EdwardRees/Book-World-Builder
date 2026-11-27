-- V2: per-book entry state (how an entry looks or stands in a specific book) and the series bible built on it.
-- Additive and non-destructive: one new table, nothing existing is altered.
--
-- Deleting an entry or a book removes its states (ON DELETE CASCADE): a state with no entry or no book has
-- nothing to describe. Entry and book belonging to the same world is checked in Rust, as for boards.
-- State summaries are folded into entries.body_text (and so the search index) by the Rust side.

CREATE TABLE entry_book_states (
  id          TEXT PRIMARY KEY,
  entry_id    TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  book_id     TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  role        TEXT,       -- short free text: "protagonist", "cameo", "mentioned only"
  summary     TEXT,       -- how the entry looks or stands at the start of (or during) this book, in the author's words
  status      TEXT,       -- short free text: "alive", "dead", "missing"
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  UNIQUE (entry_id, book_id)
);
CREATE INDEX idx_entry_book_states_book ON entry_book_states(book_id);
