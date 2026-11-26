-- Step 13: in-app wiki (templates, wiki links, tags, search).
-- Additive and non-destructive: two new entry columns, one index and two search tables with triggers.
-- The Rust side of this migration (db::migrate) then fills `body_text` and `entry_links` for existing entries.

-- Derived plain text of `body` (never hand-edited; written by the Rust save path) so search never indexes JSON syntax.
ALTER TABLE entries ADD COLUMN body_text TEXT NOT NULL DEFAULT '';

-- Reference to a built-in (JSON file) template, e.g. 'builtin:city'. `template_id` has a foreign key to
-- entry_templates and can only name an author-made template, so built-ins live here. At most one of the two is set.
ALTER TABLE entries ADD COLUMN builtin_template TEXT;

CREATE INDEX idx_entry_tags_tag ON entry_tags(tag_id);

-- Full-text indexes. Self-contained FTS5 tables keyed by UNINDEXED id columns (not by implicit rowids, which a
-- VACUUM may renumber). Kept in sync by the triggers below, so every write path (import, revision restore,
-- cascade deletes) is covered without Rust hooks.
CREATE VIRTUAL TABLE entries_fts USING fts5(
  entry_id UNINDEXED, world_id UNINDEXED, name, aliases, summary, body,
  tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3'
);
CREATE VIRTUAL TABLE chapters_fts USING fts5(
  chapter_id UNINDEXED, world_id UNINDEXED, title, body,
  tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3'
);

INSERT INTO entries_fts (entry_id, world_id, name, aliases, summary, body)
  SELECT e.id, e.world_id, e.name,
         COALESCE((SELECT group_concat(a.alias, char(10)) FROM aliases a WHERE a.entry_id = e.id), ''),
         COALESCE(e.summary, ''), e.body_text
  FROM entries e;
INSERT INTO chapters_fts (chapter_id, world_id, title, body)
  SELECT c.id, b.world_id, c.title, c.plain_text FROM chapters c JOIN books b ON b.id = c.book_id;

-- entries
CREATE TRIGGER entries_fts_ai AFTER INSERT ON entries BEGIN
  INSERT INTO entries_fts (entry_id, world_id, name, aliases, summary, body)
    VALUES (new.id, new.world_id, new.name, '', COALESCE(new.summary, ''), new.body_text);
END;
CREATE TRIGGER entries_fts_au AFTER UPDATE OF name, summary, body_text ON entries BEGIN
  DELETE FROM entries_fts WHERE entry_id = old.id;
  INSERT INTO entries_fts (entry_id, world_id, name, aliases, summary, body)
    VALUES (new.id, new.world_id, new.name,
            COALESCE((SELECT group_concat(a.alias, char(10)) FROM aliases a WHERE a.entry_id = new.id), ''),
            COALESCE(new.summary, ''), new.body_text);
END;
CREATE TRIGGER entries_fts_ad AFTER DELETE ON entries BEGIN
  DELETE FROM entries_fts WHERE entry_id = old.id;
END;

-- aliases: refresh the owning entry's aggregated alias column
CREATE TRIGGER aliases_fts_ai AFTER INSERT ON aliases BEGIN
  DELETE FROM entries_fts WHERE entry_id = new.entry_id;
  INSERT INTO entries_fts (entry_id, world_id, name, aliases, summary, body)
    SELECT e.id, e.world_id, e.name,
           COALESCE((SELECT group_concat(a.alias, char(10)) FROM aliases a WHERE a.entry_id = e.id), ''),
           COALESCE(e.summary, ''), e.body_text
    FROM entries e WHERE e.id = new.entry_id;
END;
CREATE TRIGGER aliases_fts_au AFTER UPDATE OF alias ON aliases BEGIN
  DELETE FROM entries_fts WHERE entry_id IN (old.entry_id, new.entry_id);
  INSERT INTO entries_fts (entry_id, world_id, name, aliases, summary, body)
    SELECT e.id, e.world_id, e.name,
           COALESCE((SELECT group_concat(a.alias, char(10)) FROM aliases a WHERE a.entry_id = e.id), ''),
           COALESCE(e.summary, ''), e.body_text
    FROM entries e WHERE e.id IN (old.entry_id, new.entry_id);
END;
CREATE TRIGGER aliases_fts_ad AFTER DELETE ON aliases BEGIN
  DELETE FROM entries_fts WHERE entry_id = old.entry_id;
  INSERT INTO entries_fts (entry_id, world_id, name, aliases, summary, body)
    SELECT e.id, e.world_id, e.name,
           COALESCE((SELECT group_concat(a.alias, char(10)) FROM aliases a WHERE a.entry_id = e.id), ''),
           COALESCE(e.summary, ''), e.body_text
    FROM entries e WHERE e.id = old.entry_id;
END;

-- chapters
CREATE TRIGGER chapters_fts_ai AFTER INSERT ON chapters BEGIN
  INSERT INTO chapters_fts (chapter_id, world_id, title, body)
    SELECT new.id, b.world_id, new.title, new.plain_text FROM books b WHERE b.id = new.book_id;
END;
CREATE TRIGGER chapters_fts_au AFTER UPDATE OF title, plain_text, book_id ON chapters
  WHEN old.title IS NOT new.title OR old.plain_text IS NOT new.plain_text OR old.book_id IS NOT new.book_id BEGIN
  DELETE FROM chapters_fts WHERE chapter_id = old.id;
  INSERT INTO chapters_fts (chapter_id, world_id, title, body)
    SELECT new.id, b.world_id, new.title, new.plain_text FROM books b WHERE b.id = new.book_id;
END;
CREATE TRIGGER chapters_fts_ad AFTER DELETE ON chapters BEGIN
  DELETE FROM chapters_fts WHERE chapter_id = old.id;
END;
