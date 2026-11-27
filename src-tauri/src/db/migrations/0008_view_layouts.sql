-- Draggable relationship graph and family tree: manual node positions. Additive and non-destructive: one new table,
-- nothing existing is altered.
--
-- `view` is 'graph' (x, y are the pinned position of the node in graph units, like d3's fx/fy) or 'family' (x, y are an
-- offset added to the position the automatic layout computed). `node_key` is the entry id in both views, so a deleted
-- entry takes its positions with it (ON DELETE CASCADE) and a deleted world takes all of them. Resetting a view deletes
-- its rows; a node with no row simply follows the automatic layout.
CREATE TABLE view_layouts (
  world_id  TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  view      TEXT NOT NULL CHECK (view IN ('graph','family')),
  node_key  TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  x         REAL NOT NULL,
  y         REAL NOT NULL,
  PRIMARY KEY (world_id, view, node_key)
);
CREATE INDEX idx_view_layouts_entry ON view_layouts(node_key);
