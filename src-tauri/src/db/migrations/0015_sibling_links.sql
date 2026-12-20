-- Siblings are recorded by the writer, not computed from shared parents. One row per unordered pair, stored
-- with entry_a_id < entry_b_id so the same two people are always found the same way round.
CREATE TABLE sibling_links (
  id TEXT PRIMARY KEY,
  entry_a_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  entry_b_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind TEXT NOT NULL DEFAULT 'full' CHECK (kind IN ('full','half','step')),
  notes TEXT,
  CHECK (entry_a_id < entry_b_id),
  UNIQUE (entry_a_id, entry_b_id)
);
CREATE INDEX idx_sibling_links_b ON sibling_links(entry_b_id);
