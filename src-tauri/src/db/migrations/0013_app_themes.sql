-- Custom app themes kept inside the database. The desktop app stores each theme as a `.json` file in `<app data>/themes/`
-- and leaves this table empty; the browser build has no folder, so it keeps themes here (its app folder argument is
-- empty). Because they live in the same file as everything else, a backup of the database carries them.
-- `variables` is the theme's CSS-variable object as JSON text; every read re-validates it like a theme file.
CREATE TABLE app_themes (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  variables  TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
