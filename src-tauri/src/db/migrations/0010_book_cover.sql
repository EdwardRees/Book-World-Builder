-- Book cover image: an optional image asset per book. Additive and non-destructive: one nullable column, nothing else
-- is touched, and every existing book simply has no cover.
--
-- ON DELETE SET NULL: deleting the asset (the Assets page, with its usage warning) clears the cover and keeps the book.
-- Deleting the book deletes the row, so nothing is left behind. The asset must be an image of the book's own world;
-- the schema cannot say that, so `set_book_cover` in Rust checks it.
ALTER TABLE books ADD COLUMN cover_asset_id TEXT REFERENCES assets(id) ON DELETE SET NULL;
CREATE INDEX idx_books_cover ON books(cover_asset_id) WHERE cover_asset_id IS NOT NULL;
