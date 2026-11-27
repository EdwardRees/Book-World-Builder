-- Full-text search over story-lens fact text. Additive: one new FTS5 table, three triggers and a backfill; no existing
-- table is changed. Built the same way as `entries_fts` and `chapters_fts` (migration 0002): a self-contained FTS5 table
-- keyed by UNINDEXED ids, kept in sync by triggers so every write path (and a world's cascade delete) is covered.
--
-- Only the fact's own text is indexed, not who knows it (`how`, `notes`) and not the subject entry. The published wiki
-- never reads this table (a test checks the built site for fact text).
CREATE VIRTUAL TABLE facts_fts USING fts5(
  fact_id UNINDEXED, world_id UNINDEXED, text,
  tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3'
);

INSERT INTO facts_fts (fact_id, world_id, text) SELECT id, world_id, text FROM facts;

CREATE TRIGGER facts_fts_ai AFTER INSERT ON facts BEGIN
  INSERT INTO facts_fts (fact_id, world_id, text) VALUES (new.id, new.world_id, new.text);
END;
CREATE TRIGGER facts_fts_au AFTER UPDATE OF text, world_id ON facts BEGIN
  DELETE FROM facts_fts WHERE fact_id = old.id;
  INSERT INTO facts_fts (fact_id, world_id, text) VALUES (new.id, new.world_id, new.text);
END;
CREATE TRIGGER facts_fts_ad AFTER DELETE ON facts BEGIN
  DELETE FROM facts_fts WHERE fact_id = old.id;
END;
