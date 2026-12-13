-- Writer-chosen order of entries within one type of a world. NULL means "not placed": those entries list
-- alphabetically after any placed ones. Positions are 1..n per (world, type) once a writer drags.
ALTER TABLE entries ADD COLUMN sort_order INTEGER;
