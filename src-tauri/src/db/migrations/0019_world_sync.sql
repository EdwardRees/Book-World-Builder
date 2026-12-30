-- What a world (or one of its books) looked like the last time it was exported or imported on this computer, so an
-- import can warn when the local copy has changed since. Deliberately has no foreign key: it must outlive a Replace,
-- which deletes and re-inserts the world. `for_book` is '' for the whole world. The key columns are not called
-- `world_id`/`book_id` on purpose: code that moves or lists "every table with a world_id" (joining a book to a series)
-- must not mistake this bookkeeping for world data.
CREATE TABLE world_sync (
  for_world    TEXT NOT NULL,
  for_book     TEXT NOT NULL DEFAULT '',
  fingerprint  TEXT NOT NULL,
  synced_at    TEXT NOT NULL,
  exported_at  TEXT,
  kind         TEXT NOT NULL CHECK (kind IN ('export','import')),
  PRIMARY KEY (for_world, for_book)
);
