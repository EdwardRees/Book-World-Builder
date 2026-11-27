-- V2: story lens ("who knows what"). Additive and non-destructive: two new tables and one trigger, nothing
-- existing is altered.
--
-- A fact is a piece of canon (a secret, a lie, a rumour) that belongs to the world. `from_chapter_id` is where the
-- fact comes to exist in the story (NULL = from the start) and `reveal_chapter_id` is where the READER learns it
-- (NULL = from the start, the same convention as entries.reveal_chapter_id). `is_true` = 0 marks a lie or rumour.
-- Deleting a chapter or book sets the chapter references NULL and keeps the rows (the rest of the app's convention).
-- Deleting the entry a fact is about keeps the fact (about_entry_id becomes NULL): the secret text is not lost.
--
-- A knowledge record says that a character learned a fact at a chapter, with a stance. Several records per
-- (character, fact) are allowed so a stance can progress (suspects, then knows); the lens uses the latest one at or
-- before the chapter asked about. Deleting the character or the fact removes its records.
--
-- `learned_cleared` remembers that learned_chapter_id was set to NULL because its chapter was deleted (alone or with
-- its book), so the audit can tell that apart from a deliberate "known from the start". The Rust side clears it
-- whenever the author saves the record again.

CREATE TABLE facts (
  id                 TEXT PRIMARY KEY,
  world_id           TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  about_entry_id     TEXT REFERENCES entries(id) ON DELETE SET NULL,
  text               TEXT NOT NULL,
  is_true            INTEGER NOT NULL DEFAULT 1 CHECK (is_true IN (0,1)),
  from_chapter_id    TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  reveal_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);
CREATE INDEX idx_facts_world ON facts(world_id);
CREATE INDEX idx_facts_about ON facts(about_entry_id);

CREATE TABLE fact_knowledge (
  id                  TEXT PRIMARY KEY,
  fact_id             TEXT NOT NULL REFERENCES facts(id) ON DELETE CASCADE,
  entry_id            TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  learned_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  learned_cleared     INTEGER NOT NULL DEFAULT 0 CHECK (learned_cleared IN (0,1)),
  stance              TEXT NOT NULL DEFAULT 'knows' CHECK (stance IN ('knows','believes','suspects')),
  how                 TEXT,
  notes               TEXT,
  created_at          TEXT NOT NULL,
  updated_at          TEXT NOT NULL
);
CREATE INDEX idx_fact_knowledge_fact ON fact_knowledge(fact_id);
CREATE INDEX idx_fact_knowledge_entry ON fact_knowledge(entry_id);

-- Fires before the chapter's own delete (and so before the SET NULL action), also for chapters removed by a book's
-- cascade.
CREATE TRIGGER trg_chapter_delete_marks_knowledge BEFORE DELETE ON chapters
BEGIN
  UPDATE fact_knowledge SET learned_cleared = 1 WHERE learned_chapter_id = OLD.id;
END;
