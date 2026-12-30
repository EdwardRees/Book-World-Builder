-- What a world (or one of its books) looked like the last time it was exported or imported on this computer, so an
-- import can warn when the local copy has changed since. Deliberately has no foreign key: it must outlive a Replace,
-- which deletes and re-inserts the world. `book_id` is '' for the whole world.
CREATE TABLE world_sync (
  world_id     TEXT NOT NULL,
  book_id      TEXT NOT NULL DEFAULT '',
  fingerprint  TEXT NOT NULL,
  synced_at    TEXT NOT NULL,
  exported_at  TEXT,
  kind         TEXT NOT NULL CHECK (kind IN ('export','import')),
  PRIMARY KEY (world_id, book_id)
);
