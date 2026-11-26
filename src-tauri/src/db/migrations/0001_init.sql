PRAGMA foreign_keys = ON;

-- ---------------------------------------------------------------
-- Containers
-- ---------------------------------------------------------------

CREATE TABLE worlds (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);

CREATE TABLE books (
  id            TEXT PRIMARY KEY,
  world_id      TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  title         TEXT NOT NULL,
  subtitle      TEXT,
  author        TEXT,
  series_order  INTEGER NOT NULL DEFAULT 1,   -- order of books within the world
  language      TEXT NOT NULL DEFAULT 'en',
  trim_size     TEXT NOT NULL DEFAULT '5x8',  -- used for page estimates
  created_at    TEXT NOT NULL,
  updated_at    TEXT NOT NULL
);
CREATE INDEX idx_books_world ON books(world_id, series_order);

-- ---------------------------------------------------------------
-- Assets (images). Files live on disk in the app folder.
-- ---------------------------------------------------------------

CREATE TABLE assets (
  id          TEXT PRIMARY KEY,
  world_id    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  rel_path    TEXT NOT NULL,                  -- path inside the app data folder
  file_name   TEXT NOT NULL,
  mime_type   TEXT NOT NULL,
  byte_size   INTEGER NOT NULL,
  sha256      TEXT NOT NULL,
  width       INTEGER,
  height      INTEGER,
  alt_text    TEXT NOT NULL DEFAULT '',       -- required before export (app-level check)
  created_at  TEXT NOT NULL
);
CREATE INDEX idx_assets_world ON assets(world_id);
CREATE INDEX idx_assets_hash  ON assets(world_id, sha256);

-- ---------------------------------------------------------------
-- Entry templates (built-in ones ship as JSON files; this table holds the author's own)
-- ---------------------------------------------------------------
CREATE TABLE entry_templates (
  id          TEXT PRIMARY KEY,
  world_id    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  type        TEXT NOT NULL,
  name        TEXT NOT NULL,
  definition  TEXT NOT NULL,                  -- JSON: field definitions, prompts, section order
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);
CREATE INDEX idx_templates_world ON entry_templates(world_id, type);

-- ---------------------------------------------------------------
-- World entries (characters, factions, places, ...)
-- ---------------------------------------------------------------

CREATE TABLE entries (
  id                 TEXT PRIMARY KEY,
  world_id           TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  type               TEXT NOT NULL
                       CHECK (type IN ('character','faction','family','place','item','event','concept','system','other')),
  name               TEXT NOT NULL,
  slug               TEXT NOT NULL,
  subtype            TEXT,                         -- e.g. region, city, village, landmark; house, clan
  parent_id          TEXT REFERENCES entries(id) ON DELETE SET NULL,   -- containment (city in region); cycles blocked in app code
  template_id        TEXT REFERENCES entry_templates(id) ON DELETE SET NULL,
  summary            TEXT,
  body               TEXT NOT NULL DEFAULT '{}',   -- wiki-facing rich text (TipTap JSON)
  notes              TEXT NOT NULL DEFAULT '{}',   -- private author notes; never published
  fields             TEXT NOT NULL DEFAULT '{}',   -- JSON object for the infobox (role, age, ...)
  profile_asset_id   TEXT REFERENCES assets(id) ON DELETE SET NULL,
  visibility         TEXT NOT NULL DEFAULT 'private'
                       CHECK (visibility IN ('private','unlisted','public')),   -- unused in V1
  reveal_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,           -- unused in V1
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL,
  UNIQUE (world_id, slug)
);
CREATE INDEX idx_entries_world_type ON entries(world_id, type);
CREATE INDEX idx_entries_name       ON entries(world_id, name COLLATE NOCASE);
CREATE INDEX idx_entries_parent ON entries(parent_id);

-- Old slugs kept after a rename so links don't break.
CREATE TABLE slug_redirects (
  world_id   TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  old_slug   TEXT NOT NULL,
  entry_id   TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  PRIMARY KEY (world_id, old_slug)
);

CREATE TABLE aliases (
  id              TEXT PRIMARY KEY,
  entry_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  alias           TEXT NOT NULL,
  kind            TEXT NOT NULL DEFAULT 'alias'
                    CHECK (kind IN ('primary','alias','nickname','title','former')),
  case_sensitive  INTEGER NOT NULL DEFAULT 0 CHECK (case_sensitive IN (0,1)),
  ambiguous       INTEGER NOT NULL DEFAULT 0 CHECK (ambiguous IN (0,1)),  -- needs manual review
  UNIQUE (entry_id, alias)
);
CREATE INDEX idx_aliases_lookup ON aliases(alias COLLATE NOCASE);

-- ---------------------------------------------------------------
-- Manuscript
-- ---------------------------------------------------------------

CREATE TABLE chapters (
  id                 TEXT PRIMARY KEY,
  book_id            TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  position           INTEGER NOT NULL,            -- 1-based order within the book
  kind               TEXT NOT NULL DEFAULT 'chapter'
                       CHECK (kind IN ('front_matter','part','prologue','introduction','chapter','epilogue','back_matter')),
  number_label       TEXT,                        -- the N in "Chapter N"; NULL for introduction/epilogue
  title              TEXT NOT NULL DEFAULT '',
  content            TEXT NOT NULL DEFAULT '{}',  -- TipTap JSON
  plain_text         TEXT NOT NULL DEFAULT '',    -- derived: search, word count, mention scanning
  word_count         INTEGER NOT NULL DEFAULT 0,  -- derived

  -- chapter breakdown
  summary            TEXT,
  pov_entry_id       TEXT REFERENCES entries(id) ON DELETE SET NULL,
  location_entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  timeline_note      TEXT,
  notes              TEXT NOT NULL DEFAULT '{}',
  status             TEXT NOT NULL DEFAULT 'draft'
                       CHECK (status IN ('draft','revising','final')),

  import_id          TEXT REFERENCES imports(id) ON DELETE SET NULL,
  import_confidence  REAL,                        -- 0..1 from chapter detection

  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);
CREATE INDEX idx_chapters_book ON chapters(book_id, position);

-- Periodic snapshots: the app holds the only copy of the manuscript.
CREATE TABLE chapter_revisions (
  id          TEXT PRIMARY KEY,
  chapter_id  TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  content     TEXT NOT NULL,
  word_count  INTEGER NOT NULL,
  reason      TEXT NOT NULL DEFAULT 'auto'
                CHECK (reason IN ('auto','manual','pre_import','pre_restore')),
  created_at  TEXT NOT NULL
);
CREATE INDEX idx_revisions_chapter ON chapter_revisions(chapter_id, created_at);

CREATE TABLE imports (
  id             TEXT PRIMARY KEY,
  book_id        TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  source_name    TEXT NOT NULL,                   -- original file name
  format         TEXT NOT NULL CHECK (format IN ('docx','odt')),
  chapter_count  INTEGER NOT NULL,
  tracked_changes_found INTEGER NOT NULL DEFAULT 0,   -- tracked changes accepted on import
  imported_at    TEXT NOT NULL
);

-- ---------------------------------------------------------------
-- Derived index: where each entry appears (rebuilt per chapter on save)
-- ---------------------------------------------------------------

CREATE TABLE mentions (
  chapter_id    TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  entry_id      TEXT NOT NULL REFERENCES entries(id)  ON DELETE CASCADE,
  mention_count INTEGER NOT NULL,
  first_offset  INTEGER,                          -- character offset in plain_text (approximate)
  PRIMARY KEY (chapter_id, entry_id)
);
CREATE INDEX idx_mentions_entry ON mentions(entry_id);

-- ---------------------------------------------------------------
-- Connections
-- ---------------------------------------------------------------

CREATE TABLE relationships (
  id                 TEXT PRIMARY KEY,
  world_id           TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  from_entry_id      TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  to_entry_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind               TEXT NOT NULL,               -- e.g. sibling, mentor, rival, ally
  label              TEXT,                        -- free-text display label
  directional        INTEGER NOT NULL DEFAULT 1 CHECK (directional IN (0,1)),
  description        TEXT,
  start_chapter_id   TEXT REFERENCES chapters(id) ON DELETE SET NULL,   -- NULL = from the start
  end_chapter_id     TEXT REFERENCES chapters(id) ON DELETE SET NULL,   -- NULL = ongoing
  visibility         TEXT NOT NULL DEFAULT 'private'
                       CHECK (visibility IN ('private','unlisted','public')),
  reveal_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  created_at         TEXT NOT NULL,
  CHECK (from_entry_id <> to_entry_id)
);
CREATE INDEX idx_rel_from ON relationships(from_entry_id);
CREATE INDEX idx_rel_to   ON relationships(to_entry_id);

-- Group membership over time (factions, and families/houses). Type consistency
-- (character -> faction/family) is enforced in application code or by triggers.
CREATE TABLE memberships (
  id                TEXT PRIMARY KEY,
  character_id      TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  group_id          TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,   -- a faction or family entry
  role              TEXT,
  rank              TEXT,
  start_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  end_chapter_id    TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  notes             TEXT,
  CHECK (character_id <> group_id)
);
CREATE INDEX idx_memberships_char    ON memberships(character_id);
CREATE INDEX idx_memberships_group   ON memberships(group_id);

-- ---------------------------------------------------------------
-- Family structure, tags, wiki links, and audit
-- ---------------------------------------------------------------
-- One row per parent -> child link. Siblings, grandparents, cousins and
-- in-laws are computed from these rows, never stored.
CREATE TABLE family_links (
  id                TEXT PRIMARY KEY,
  parent_id         TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  child_id          TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind              TEXT NOT NULL DEFAULT 'biological'
                      CHECK (kind IN ('biological','adoptive','step','foster','guardian')),
  child_order       INTEGER,                                          -- display order among siblings
  start_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,  -- e.g. when an adoption happens
  end_chapter_id    TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  notes             TEXT,
  CHECK (parent_id <> child_id),
  UNIQUE (parent_id, child_id)
);
CREATE INDEX idx_family_parent ON family_links(parent_id);
CREATE INDEX idx_family_child  ON family_links(child_id);

-- Marriages and other partnerships. Remarriage is simply another row.
CREATE TABLE partnerships (
  id                TEXT PRIMARY KEY,
  entry_a_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  entry_b_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind              TEXT NOT NULL DEFAULT 'marriage'
                      CHECK (kind IN ('marriage','partnership','betrothal','other')),
  start_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  end_chapter_id    TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  end_reason        TEXT CHECK (end_reason IN ('divorce','death','separation','annulment','other')),
  notes             TEXT,
  CHECK (entry_a_id <> entry_b_id)
);
CREATE INDEX idx_partner_a ON partnerships(entry_a_id);
CREATE INDEX idx_partner_b ON partnerships(entry_b_id);

CREATE TABLE tags (
  id        TEXT PRIMARY KEY,
  world_id  TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  name      TEXT NOT NULL COLLATE NOCASE,
  UNIQUE (world_id, name)
);

CREATE TABLE entry_tags (
  entry_id  TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  tag_id    TEXT NOT NULL REFERENCES tags(id)    ON DELETE CASCADE,
  PRIMARY KEY (entry_id, tag_id)
);

-- Derived index of [[wiki links]] inside entry bodies (rebuilt when a body is saved).
-- A NULL target means a broken link.
CREATE TABLE entry_links (
  source_entry_id  TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  target_entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  target_text      TEXT NOT NULL,             -- the text as typed inside [[ ]]
  PRIMARY KEY (source_entry_id, target_text)
);
CREATE INDEX idx_entry_links_target ON entry_links(target_entry_id);

-- Findings the author has chosen to silence in the world audit.
CREATE TABLE audit_dismissals (
  world_id      TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  check_id      TEXT NOT NULL,                -- e.g. 'unmentioned_entry'
  subject_key   TEXT NOT NULL,                -- id or text the finding is about
  dismissed_at  TEXT NOT NULL,
  PRIMARY KEY (world_id, check_id, subject_key)
);

-- ---------------------------------------------------------------
-- Maps (2D, image-backed; all coordinates normalized 0..1)
-- ---------------------------------------------------------------

CREATE TABLE maps (
  id               TEXT PRIMARY KEY,
  world_id         TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  name             TEXT NOT NULL,
  parent_map_id    TEXT REFERENCES maps(id) ON DELETE SET NULL,   -- world -> region -> town
  entry_id         TEXT REFERENCES entries(id) ON DELETE SET NULL,   -- the place this map depicts
  image_asset_id   TEXT REFERENCES assets(id) ON DELETE SET NULL,
  scale_note       TEXT,
  layers           TEXT NOT NULL DEFAULT '{}',                    -- reserved: future drawn vector layers
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL
);
CREATE INDEX idx_maps_world ON maps(world_id);

CREATE TABLE map_pins (
  id        TEXT PRIMARY KEY,
  map_id    TEXT NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  label     TEXT NOT NULL,
  x         REAL NOT NULL CHECK (x BETWEEN 0 AND 1),
  y         REAL NOT NULL CHECK (y BETWEEN 0 AND 1),
  icon      TEXT
);
CREATE INDEX idx_pins_map ON map_pins(map_id);

CREATE TABLE map_regions (
  id        TEXT PRIMARY KEY,
  map_id    TEXT NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  label     TEXT NOT NULL,
  points    TEXT NOT NULL,                    -- JSON [[x,y],...]
  fill      TEXT
);
CREATE INDEX idx_regions_map ON map_regions(map_id);

CREATE TABLE map_paths (
  id        TEXT PRIMARY KEY,
  map_id    TEXT NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  label     TEXT,
  kind      TEXT NOT NULL DEFAULT 'road'
              CHECK (kind IN ('road','river','border','route','other')),
  points    TEXT NOT NULL,                    -- JSON [[x,y],...]
  style     TEXT
);
CREATE INDEX idx_paths_map ON map_paths(map_id);

-- ---------------------------------------------------------------
-- Glossary / personal dictionary
-- ---------------------------------------------------------------

CREATE TABLE glossary_terms (
  id                      TEXT PRIMARY KEY,
  world_id                TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  term                    TEXT NOT NULL,
  definition              TEXT,
  ignore_spellcheck       INTEGER NOT NULL DEFAULT 1 CHECK (ignore_spellcheck IN (0,1)),
  protect_from_autocorrect INTEGER NOT NULL DEFAULT 1 CHECK (protect_from_autocorrect IN (0,1)),
  created_at              TEXT NOT NULL,
  UNIQUE (world_id, term)
);

-- ---------------------------------------------------------------
-- Book style (per book) and app settings
-- ---------------------------------------------------------------

-- JSON config: trim size, fonts, chapter opener style, scene-break ornament,
-- drop caps, etc. Created in V1 (trim size drives page estimates); feeds the
-- preview, EPUB and print output in V2.
CREATE TABLE book_styles (
  book_id     TEXT PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,
  config      TEXT NOT NULL DEFAULT '{}',
  updated_at  TEXT NOT NULL
);

-- Key/value app settings (active theme id, tab-indent on/off, etc.).
-- Themes themselves are files, not rows.
CREATE TABLE settings (
  key    TEXT PRIMARY KEY,
  value  TEXT NOT NULL
);
