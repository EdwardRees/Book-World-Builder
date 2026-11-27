-- Board connectors: an optional arrowhead. Additive and non-destructive: one new column with a default, nothing else is
-- touched, and every existing connector keeps looking as it did (a plain line).
--
-- `direction` is read from the `from` item to the `to` item: 'none' (a plain line), 'forward' (an arrowhead at the `to`
-- end), 'back' (at the `from` end) or 'both'. The CHECK keeps stray values out even if Rust is bypassed.
ALTER TABLE board_links ADD COLUMN direction TEXT NOT NULL DEFAULT 'none' CHECK (direction IN ('none','forward','back','both'));
