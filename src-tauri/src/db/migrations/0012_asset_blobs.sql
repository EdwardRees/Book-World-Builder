-- Image bytes kept inside the database. The desktop app stores images as files under `<app data>/assets/` and leaves this
-- table empty; the browser build has no files, so it keeps every image here (its `assets.rel_path` is `db/<id>.<ext>`).
-- Because the bytes live in the same file as everything else, a backup of the database carries the images with it.
CREATE TABLE asset_blobs (
  asset_id TEXT PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE,
  bytes    BLOB NOT NULL
);
