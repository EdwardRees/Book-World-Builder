-- Writer-made groups inside one entry type of a world (e.g. a family of characters). An entry is in at most one
-- group; deleting a group leaves its entries ungrouped. sort_order is the group's position among that type's groups.
CREATE TABLE entry_groups (
  id TEXT PRIMARY KEY,
  world_id TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  entry_type TEXT NOT NULL,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL,
  collapsed INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_entry_groups_world ON entry_groups(world_id, entry_type, sort_order);
ALTER TABLE entries ADD COLUMN group_id TEXT REFERENCES entry_groups(id) ON DELETE SET NULL;
CREATE INDEX idx_entries_group ON entries(group_id);
