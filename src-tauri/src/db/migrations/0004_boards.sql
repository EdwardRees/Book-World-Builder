-- V1.5: canvas boards (visual notes boards with linked entries).
-- Additive and non-destructive: three new tables, nothing existing is altered.
--
-- Deleting an entry or an image asset removes the board items that point at it (ON DELETE CASCADE) and, through
-- the items, their connectors. A card for an entry that no longer exists would be a broken thing to look at, and
-- the position of an empty placeholder is not worth keeping. Sticky notes are never affected.

CREATE TABLE boards (
  id          TEXT PRIMARY KEY,
  world_id    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  -- The last pan/zoom, so a board reopens where it was left. The centre is in board units.
  view_cx     REAL NOT NULL DEFAULT 0,
  view_cy     REAL NOT NULL DEFAULT 0,
  view_zoom   REAL NOT NULL DEFAULT 1,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);
CREATE INDEX idx_boards_world ON boards(world_id);

CREATE TABLE board_items (
  id          TEXT PRIMARY KEY,
  board_id    TEXT NOT NULL REFERENCES boards(id) ON DELETE CASCADE,
  kind        TEXT NOT NULL CHECK (kind IN ('note','entry','image')),
  x           REAL NOT NULL,                      -- top-left corner, board units
  y           REAL NOT NULL,
  width       REAL NOT NULL CHECK (width > 0),
  height      REAL NOT NULL CHECK (height > 0),
  z           INTEGER NOT NULL DEFAULT 0,         -- stacking order, higher is in front
  text        TEXT,                               -- note text, or a caption for an entry card or an image
  color       TEXT,                               -- a colour name from a fixed list
  entry_id    TEXT REFERENCES entries(id) ON DELETE CASCADE,
  asset_id    TEXT REFERENCES assets(id) ON DELETE CASCADE,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  CHECK (kind <> 'entry' OR entry_id IS NOT NULL),
  CHECK (kind <> 'image' OR asset_id IS NOT NULL),
  CHECK (kind = 'entry' OR entry_id IS NULL),
  CHECK (kind = 'image' OR asset_id IS NULL)
);
CREATE INDEX idx_board_items_board ON board_items(board_id);
CREATE INDEX idx_board_items_entry ON board_items(entry_id);
CREATE INDEX idx_board_items_asset ON board_items(asset_id);

-- A connector between two items of the same board (checked in Rust). Direction is kept (from -> to) but a pair
-- can be connected only once, in either direction.
CREATE TABLE board_links (
  id            TEXT PRIMARY KEY,
  board_id      TEXT NOT NULL REFERENCES boards(id) ON DELETE CASCADE,
  from_item_id  TEXT NOT NULL REFERENCES board_items(id) ON DELETE CASCADE,
  to_item_id    TEXT NOT NULL REFERENCES board_items(id) ON DELETE CASCADE,
  label         TEXT,
  created_at    TEXT NOT NULL,
  CHECK (from_item_id <> to_item_id),
  UNIQUE (from_item_id, to_item_id)
);
CREATE INDEX idx_board_links_board ON board_links(board_id);
CREATE INDEX idx_board_links_to ON board_links(to_item_id);
