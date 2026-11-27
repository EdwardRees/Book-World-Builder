-- V1.5: custom calendars and the in-world timeline.
-- Additive and non-destructive: three new tables, nothing existing is altered. The default calendar of each world
-- is created lazily by the Rust side (`timeline::ensure_default_calendar`), so existing, new and restored worlds
-- are all covered by one idempotent path. Story order (books.series_order, chapters.position) is untouched; the
-- timeline is a separate in-world chronology.

-- A world's calendar. `months`, `weekdays` and `eras` are JSON arrays validated by the Rust `calendar` module.
CREATE TABLE calendars (
  id          TEXT PRIMARY KEY,
  world_id    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  months      TEXT NOT NULL,                      -- [{"name","days"}] in order
  weekdays    TEXT NOT NULL DEFAULT '[]',         -- [name]; display only
  eras        TEXT NOT NULL DEFAULT '[]',         -- [{"id","name","direction","offset"}]
  is_default  INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0,1)),
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);
CREATE INDEX idx_calendars_world ON calendars(world_id);
CREATE UNIQUE INDEX idx_calendars_default ON calendars(world_id) WHERE is_default = 1;

-- An in-world event. Dates are {era id, year, month, day}; month and day may be NULL (imprecise). The order is
-- computed from the calendar when listed, never stored.
CREATE TABLE timeline_events (
  id           TEXT PRIMARY KEY,
  world_id     TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  calendar_id  TEXT NOT NULL REFERENCES calendars(id) ON DELETE CASCADE,
  title        TEXT NOT NULL,
  summary      TEXT,
  start_era    TEXT,
  start_year   INTEGER NOT NULL,
  start_month  INTEGER CHECK (start_month IS NULL OR start_month >= 1),
  start_day    INTEGER CHECK (start_day IS NULL OR start_day >= 1),
  end_era      TEXT,
  end_year     INTEGER,
  end_month    INTEGER CHECK (end_month IS NULL OR end_month >= 1),
  end_day      INTEGER CHECK (end_day IS NULL OR end_day >= 1),
  entry_id     TEXT REFERENCES entries(id) ON DELETE SET NULL,    -- optional entry of type 'event'
  chapter_id   TEXT REFERENCES chapters(id) ON DELETE SET NULL,   -- optional chapter that shows it
  created_at   TEXT NOT NULL,
  updated_at   TEXT NOT NULL
);
CREATE INDEX idx_timeline_world ON timeline_events(world_id, calendar_id);
CREATE INDEX idx_timeline_entry ON timeline_events(entry_id);
CREATE INDEX idx_timeline_chapter ON timeline_events(chapter_id);

CREATE TABLE timeline_event_participants (
  event_id  TEXT NOT NULL REFERENCES timeline_events(id) ON DELETE CASCADE,
  entry_id  TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  PRIMARY KEY (event_id, entry_id)
);
CREATE INDEX idx_timeline_participants_entry ON timeline_event_participants(entry_id);
