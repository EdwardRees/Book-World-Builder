-- Pinned items cannot be moved, resized or deleted (enforced in commands/boards.rs).
ALTER TABLE board_items ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1));
