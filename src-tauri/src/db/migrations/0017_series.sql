-- A world with two or more books is a series; is_series also lets a one-book world be a series on its own
-- (e.g. "start new series with this book"). Existing multi-book worlds are flagged so they stay series.
ALTER TABLE worlds ADD COLUMN is_series INTEGER NOT NULL DEFAULT 0;
UPDATE worlds SET is_series = 1 WHERE (SELECT count(*) FROM books WHERE world_id = worlds.id) >= 2;
