//! Calendars, timeline events and structured birth/death dates (V1.5). Story-time order comes from the pure
//! [`crate::calendar`] module; this file is the storage and validation around it. The timeline is separate from the
//! manuscript order (`books.series_order`, `chapters.position`), which it never touches.
//!
//! Structured life dates live in the entry's `fields` JSON under the reserved keys `_born` and `_died` (the `_`
//! prefix keeps them out of the infobox), each `{calendar_id, era?, year, month?, day?}`. The free-text `born` and
//! `died` fields are left alone.

use super::entries::{get_entry, reindex_entry, update_entry_impl, EntryUpdate};
use crate::calendar::{self, Calendar, Date};
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const BORN_KEY: &str = "_born";
pub const DIED_KEY: &str = "_died";
const MAX_CALENDARS: i64 = 50;
const MAX_PARTICIPANTS: usize = 200;
const MAX_TITLE: usize = 200;
const MAX_SUMMARY: usize = 5000;

fn invalid(m: impl Into<String>) -> DbError {
    DbError::Invalid(m.into())
}

fn require_world(conn: &Connection, world_id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if n == 0 { Err(DbError::NotFound(format!("world {world_id}"))) } else { Ok(()) }
}

// ---------------------------------------------------------------
// Calendars
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct CalendarRecord {
    pub id: String,
    pub world_id: String,
    pub name: String,
    #[serde(flatten)]
    pub calendar: Calendar,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Replaces a calendar wholesale. Era ids that are blank get a new stable id; existing ids keep their dates.
#[derive(Debug, Deserialize, Clone)]
pub struct CalendarInput {
    pub name: String,
    pub months: Vec<calendar::Month>,
    #[serde(default)]
    pub weekdays: Vec<String>,
    #[serde(default)]
    pub eras: Vec<calendar::Era>,
    /// true makes it the world's default; false or omitted leaves the default as it is.
    #[serde(default)]
    pub is_default: Option<bool>,
    /// Months are referenced by position. When this edit moves or removes months that stored dates use, the update is
    /// refused (message starts with [`MONTHS_MOVED`]) unless this is true: then those dates are rewritten to follow
    /// their months (matched by name). Ignored on create.
    #[serde(default)]
    pub remap_dates: Option<bool>,
}

/// Start of the error for an edit that would change which month stored dates mean; the UI offers "move dates with
/// their months" when it sees it.
pub const MONTHS_MOVED: &str = "Months moved:";

const CAL_COLS: &str = "id, world_id, name, months, weekdays, eras, is_default, created_at, updated_at";

fn json_col<T: serde::de::DeserializeOwned>(r: &rusqlite::Row, i: usize) -> rusqlite::Result<T> {
    let s: String = r.get(i)?;
    serde_json::from_str(&s).map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e)))
}

fn cal_row(r: &rusqlite::Row) -> rusqlite::Result<CalendarRecord> {
    Ok(CalendarRecord {
        id: r.get(0)?,
        world_id: r.get(1)?,
        name: r.get(2)?,
        calendar: Calendar { months: json_col(r, 3)?, weekdays: json_col(r, 4)?, eras: json_col(r, 5)? },
        is_default: r.get::<_, i64>(6)? != 0,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

pub fn get_calendar(conn: &Connection, id: &str) -> DbResult<CalendarRecord> {
    conn.query_row(&format!("SELECT {CAL_COLS} FROM calendars WHERE id=?1"), [id], cal_row)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("calendar {id}")))
}

fn insert_calendar(conn: &Connection, world_id: &str, name: &str, cal: &Calendar, is_default: bool) -> DbResult<String> {
    let (id, ts) = (new_id(), now());
    conn.execute(
        "INSERT INTO calendars (id, world_id, name, months, weekdays, eras, is_default, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
        params![
            id, world_id, name,
            serde_json::to_string(&cal.months)?, serde_json::to_string(&cal.weekdays)?, serde_json::to_string(&cal.eras)?,
            is_default as i64, ts
        ],
    )?;
    Ok(id)
}

/// The world's default calendar, creating the built-in "Gregorian-like" one when the world has none. Idempotent, and
/// the single path that covers new, existing and restored worlds. If calendars exist but none is the default (which
/// the app never produces), the oldest becomes the default.
pub fn ensure_default_calendar(conn: &Connection, world_id: &str) -> DbResult<CalendarRecord> {
    if let Some(c) = conn
        .query_row(&format!("SELECT {CAL_COLS} FROM calendars WHERE world_id=?1 AND is_default=1"), [world_id], cal_row)
        .optional()?
    {
        return Ok(c);
    }
    require_world(conn, world_id)?;
    let tx = conn.unchecked_transaction()?;
    let oldest: Option<String> = tx
        .query_row("SELECT id FROM calendars WHERE world_id=?1 ORDER BY created_at, id LIMIT 1", [world_id], |r| r.get(0))
        .optional()?;
    let id = match oldest {
        Some(id) => {
            tx.execute("UPDATE calendars SET is_default=1 WHERE id=?1", [&id])?;
            id
        }
        None => insert_calendar(&tx, world_id, "Gregorian-like", &calendar::gregorian_like(), true)?,
    };
    tx.commit()?;
    get_calendar(conn, &id)
}

/// Default first, then by name. Creates the default calendar if the world has none yet.
pub fn list_calendars(conn: &Connection, world_id: &str) -> DbResult<Vec<CalendarRecord>> {
    ensure_default_calendar(conn, world_id)?;
    let mut st = conn.prepare(&format!("SELECT {CAL_COLS} FROM calendars WHERE world_id=?1 ORDER BY is_default DESC, name COLLATE NOCASE, id"))?;
    let rows = st.query_map([world_id], cal_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn prepare_calendar(input: &CalendarInput) -> DbResult<(String, Calendar)> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(invalid("A calendar needs a name (100 characters at most)."));
    }
    let mut cal = calendar::validate_calendar(&Calendar { months: input.months.clone(), weekdays: input.weekdays.clone(), eras: input.eras.clone() })
        .map_err(DbError::Invalid)?;
    for e in cal.eras.iter_mut().filter(|e| e.id.is_empty()) {
        e.id = new_id();
    }
    Ok((name, cal))
}

fn ensure_calendar_name_free(conn: &Connection, world_id: &str, name: &str, except: Option<&str>) -> DbResult<()> {
    let mut st = conn.prepare("SELECT id, name FROM calendars WHERE world_id=?1")?;
    for r in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, existing) = r?;
        if Some(id.as_str()) != except && existing.to_lowercase() == name.to_lowercase() {
            return Err(invalid(format!("There is already a calendar called \"{existing}\".")));
        }
    }
    Ok(())
}

pub fn create_calendar(conn: &Connection, world_id: &str, input: CalendarInput) -> DbResult<CalendarRecord> {
    require_world(conn, world_id)?;
    let (name, cal) = prepare_calendar(&input)?;
    ensure_default_calendar(conn, world_id)?; // a first user-made calendar must not silently become the default
    let count: i64 = conn.query_row("SELECT count(*) FROM calendars WHERE world_id=?1", [world_id], |r| r.get(0))?;
    if count >= MAX_CALENDARS {
        return Err(invalid(format!("A world can have at most {MAX_CALENDARS} calendars.")));
    }
    ensure_calendar_name_free(conn, world_id, &name, None)?;
    let tx = conn.unchecked_transaction()?;
    let make_default = input.is_default == Some(true);
    if make_default {
        tx.execute("UPDATE calendars SET is_default=0 WHERE world_id=?1", [world_id])?;
    }
    let id = insert_calendar(&tx, world_id, &name, &cal, make_default)?;
    tx.commit()?;
    get_calendar(conn, &id)
}

/// Every stored date that uses this calendar must still fit the new definition (an era that is still there, months
/// and days that still exist). Reports the first one that would not.
fn check_calendar_usages(conn: &Connection, cal_id: &str, world_id: &str, cal: &Calendar) -> DbResult<()> {
    for e in list_events_raw(conn, world_id, cal_id)? {
        let bad = calendar::validate_date(cal, &e.start)
            .and_then(|_| e.end.as_ref().map_or(Ok(()), |d| calendar::validate_date(cal, d)))
            .err();
        if let Some(why) = bad {
            return Err(invalid(format!("The event \"{}\" would no longer fit this calendar: {why}", e.title)));
        }
    }
    for (_, name, key, value) in life_dates_in_world(conn, world_id)? {
        if let Some((c, d)) = value {
            if c == cal_id {
                if let Err(why) = calendar::validate_date(cal, &d) {
                    return Err(invalid(format!("{name}'s {} date would no longer fit this calendar: {why}", key.trim_start_matches('_'))));
                }
            }
        }
    }
    Ok(())
}

/// A stored date of this calendar that names a month: `(what it is, old month position)`.
fn month_uses(conn: &Connection, cal_id: &str, world_id: &str) -> DbResult<Vec<(String, u32)>> {
    let mut out = vec![];
    let mut evs = list_events_raw(conn, world_id, cal_id)?;
    evs.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then(a.id.cmp(&b.id)));
    for e in evs {
        for m in [e.start.month, e.end.as_ref().and_then(|d| d.month)].into_iter().flatten() {
            out.push((format!("the event “{}”", e.title), m));
        }
    }
    for (_, name, key, value) in life_dates_in_world(conn, world_id)? {
        if let Some((c, d)) = value {
            if let (true, Some(m)) = (c == cal_id, d.month) {
                out.push((format!("{name}'s {} date", key.trim_start_matches('_')), m));
            }
        }
    }
    Ok(out)
}

/// The "do not silently change what dates mean" guard: refuses an edit that removes a month that dates use, or moves
/// one (reordering, inserting before it, removing one before it), unless the caller asked to remap the dates.
fn check_month_guard(old: &Calendar, new: &Calendar, uses: &[(String, u32)], remap: &calendar::MonthRemap, allow_move: bool) -> DbResult<()> {
    let month_name = |m: u32| old.months.get((m as usize).saturating_sub(1)).map_or_else(|| format!("month {m}"), |x| x.name.clone());
    // A month that is gone but whose position still exists would not be caught by the "does it still fit" check.
    if let Some((what, m)) = uses.iter().find(|(_, m)| remap.new_position(*m).is_none() && (*m as usize) <= new.months.len()) {
        return Err(invalid(format!(
            "The month {} would be removed (or renamed while it moves), but {what} uses it. Rename a month in place without moving it, or change those dates first.",
            month_name(*m)
        )));
    }
    let moved: Vec<&(String, u32)> = uses.iter().filter(|(_, m)| remap.new_position(*m).is_some_and(|n| n != *m)).collect();
    if let (Some((what, m)), false) = (moved.first(), allow_move) {
        let n = moved.len();
        return Err(invalid(format!(
            "{MONTHS_MOVED} this change moves {} (position {} of {} now), which {n} stored date{} use{}, for example {what}. Dates refer to months by position, so they would silently change meaning. Choose \"move dates with their months\" to keep every date on its month, or undo the reordering.",
            month_name(*m),
            remap.new_position(*m).unwrap_or(0),
            new.months.len(),
            if n == 1 { "" } else { "s" },
            if n == 1 { "s it" } else { "" },
        )));
    }
    Ok(())
}

/// Rewrites the stored month numbers of this calendar's dates to follow their months. Run after the calendar row holds
/// the new definition, inside the same transaction.
fn remap_stored_months(conn: &Connection, cal_id: &str, world_id: &str, remap: &calendar::MonthRemap) -> DbResult<()> {
    let to_new = |m: Option<u32>| m.map(|m| remap.new_position(m).unwrap_or(m));
    for e in list_events_raw(conn, world_id, cal_id)? {
        let (s, en) = (to_new(e.start.month), e.end.as_ref().and_then(|d| to_new(d.month)));
        if s != e.start.month || en != e.end.as_ref().and_then(|d| d.month) {
            conn.execute("UPDATE timeline_events SET start_month=?2, end_month=?3 WHERE id=?1", params![e.id, s, en])?;
        }
    }
    let mut entries: Vec<String> = vec![];
    for (entry_id, _, _, value) in life_dates_in_world(conn, world_id)? {
        if value.is_some_and(|(c, d)| c == cal_id && d.month.is_some()) && !entries.contains(&entry_id) {
            entries.push(entry_id);
        }
    }
    for entry_id in entries {
        let mut fields = get_entry(conn, &entry_id)?.fields.as_object().cloned().unwrap_or_default();
        for key in [BORN_KEY, DIED_KEY] {
            let Some((c, mut d)) = fields.get(key).filter(|v| !v.is_null()).and_then(|v| parse_life_date(v).ok()) else { continue };
            if c == cal_id && d.month.is_some() {
                d.month = to_new(d.month);
                fields.insert(key.into(), life_json(cal_id, &d));
            }
        }
        // Written directly (update_entry_impl opens its own transaction, which cannot nest in the caller's); the new
        // values were checked by check_calendar_usages, and the search text is rebuilt from the new fields.
        conn.execute("UPDATE entries SET fields=?2, updated_at=?3 WHERE id=?1", params![entry_id, Value::Object(fields).to_string(), now()])?;
        reindex_entry(conn, &entry_id)?;
    }
    Ok(())
}

pub fn update_calendar(conn: &Connection, id: &str, input: CalendarInput) -> DbResult<CalendarRecord> {
    let cur = get_calendar(conn, id)?;
    let (name, cal) = prepare_calendar(&input)?;
    ensure_calendar_name_free(conn, &cur.world_id, &name, Some(id))?;
    let tx = conn.unchecked_transaction()?;
    let remap = calendar::month_remap(&cur.calendar.months, &cal.months);
    let uses = month_uses(&tx, id, &cur.world_id)?;
    let allow_move = input.remap_dates == Some(true);
    check_month_guard(&cur.calendar, &cal, &uses, &remap, allow_move)?;
    let moves = uses.iter().any(|(_, m)| remap.new_position(*m).is_some_and(|n| n != *m));
    if !moves {
        check_calendar_usages(&tx, id, &cur.world_id, &cal)?;
    }
    let make_default = input.is_default == Some(true) && !cur.is_default;
    if make_default {
        tx.execute("UPDATE calendars SET is_default=0 WHERE world_id=?1", [&cur.world_id])?;
    }
    tx.execute(
        "UPDATE calendars SET name=?2, months=?3, weekdays=?4, eras=?5, is_default=CASE WHEN ?6 THEN 1 ELSE is_default END, updated_at=?7 WHERE id=?1",
        params![id, name, serde_json::to_string(&cal.months)?, serde_json::to_string(&cal.weekdays)?, serde_json::to_string(&cal.eras)?, make_default, now()],
    )?;
    if moves {
        // The dates follow their months; the result must still fit the new definition, or everything is rolled back.
        remap_stored_months(&tx, id, &cur.world_id, &remap)?;
        check_calendar_usages(&tx, id, &cur.world_id, &cal)?;
    }
    tx.commit()?;
    get_calendar(conn, id)
}

/// Refuses the default calendar and any calendar that events or birth/death dates still use.
pub fn delete_calendar(conn: &Connection, id: &str) -> DbResult<()> {
    let cur = get_calendar(conn, id)?;
    if cur.is_default {
        return Err(invalid("This is the default calendar. Make another calendar the default before deleting it."));
    }
    let events: i64 = conn.query_row("SELECT count(*) FROM timeline_events WHERE calendar_id=?1", [id], |r| r.get(0))?;
    if events > 0 {
        return Err(invalid(format!("{events} timeline event{} use this calendar. Move or delete them first.", if events == 1 { "" } else { "s" })));
    }
    let lives = life_dates_in_world(conn, &cur.world_id)?.into_iter().filter(|(_, _, _, v)| v.as_ref().is_some_and(|(c, _)| c == id)).count();
    if lives > 0 {
        return Err(invalid(format!("{lives} birth or death date{} use this calendar. Clear them first.", if lives == 1 { "" } else { "s" })));
    }
    conn.execute("DELETE FROM calendars WHERE id=?1", [id])?;
    Ok(())
}

// ---------------------------------------------------------------
// Events
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryRef {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub entry_type: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct TimelineEvent {
    pub id: String,
    pub world_id: String,
    pub calendar_id: String,
    pub title: String,
    pub summary: Option<String>,
    pub start: Date,
    pub end: Option<Date>,
    /// "3 Mirrel 3019 Third Age" or "1 to 3 Third Age", ready to show.
    pub label: String,
    /// "3019 Third Age": the heading this event is grouped under.
    pub group: String,
    /// First day the event can cover, as `calendar::day_index` of that calendar (absolute year times days per year
    /// plus days elapsed). The timeline axis is drawn from this, so the page needs no calendar arithmetic.
    pub from_day: i64,
    /// One past the last day it can cover (a single exact day is one day wide).
    pub to_day: i64,
    /// True when the start (or the end, if there is one) has no day, so the span is a range of possible days rather
    /// than a known stretch.
    pub uncertain: bool,
    /// The linked entry of type `event`, if any.
    pub entry: Option<EntryRef>,
    pub chapter_id: Option<String>,
    pub participants: Vec<EntryRef>,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TimelineEventInput {
    /// Defaults to the world's default calendar.
    #[serde(default)]
    pub calendar_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub summary: Option<String>,
    pub start: Date,
    #[serde(default)]
    pub end: Option<Date>,
    #[serde(default)]
    pub entry_id: Option<String>,
    #[serde(default)]
    pub chapter_id: Option<String>,
    #[serde(default)]
    pub participant_ids: Vec<String>,
}

const EVENT_COLS: &str = "t.id, t.world_id, t.calendar_id, t.title, t.summary, t.start_era, t.start_year, t.start_month, t.start_day,
    t.end_era, t.end_year, t.end_month, t.end_day, t.entry_id, e.name, e.type, t.chapter_id, t.updated_at";

fn event_row(r: &rusqlite::Row) -> rusqlite::Result<TimelineEvent> {
    let start = Date { era: r.get(5)?, year: r.get(6)?, month: r.get(7)?, day: r.get(8)? };
    let end_year: Option<i64> = r.get(10)?;
    let end = match end_year {
        Some(year) => Some(Date { era: r.get(9)?, year, month: r.get(11)?, day: r.get(12)? }),
        None => None,
    };
    let entry_id: Option<String> = r.get(13)?;
    let entry = match entry_id {
        Some(id) => Some(EntryRef { id, name: r.get::<_, Option<String>>(14)?.unwrap_or_default(), entry_type: r.get::<_, Option<String>>(15)?.unwrap_or_default() }),
        None => None,
    };
    Ok(TimelineEvent {
        id: r.get(0)?,
        world_id: r.get(1)?,
        calendar_id: r.get(2)?,
        title: r.get(3)?,
        summary: r.get(4)?,
        start,
        end,
        label: String::new(),
        group: String::new(),
        from_day: 0,
        to_day: 0,
        uncertain: false,
        entry,
        chapter_id: r.get(16)?,
        participants: vec![],
        updated_at: r.get(17)?,
    })
}

/// Events of a calendar, unsorted and without labels or participants (used when only the dates matter).
fn list_events_raw(conn: &Connection, world_id: &str, cal_id: &str) -> DbResult<Vec<TimelineEvent>> {
    let mut st = conn.prepare(&format!(
        "SELECT {EVENT_COLS} FROM timeline_events t LEFT JOIN entries e ON e.id = t.entry_id WHERE t.world_id=?1 AND t.calendar_id=?2 ORDER BY t.id"
    ))?;
    let rows = st.query_map(params![world_id, cal_id], event_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn decorate(cal: &Calendar, e: &mut TimelineEvent) {
    e.label = calendar::format_range(cal, &e.start, e.end.as_ref());
    e.group = calendar::format_year(cal, &e.start);
    (e.from_day, e.to_day) = calendar::span_days(cal, &e.start, e.end.as_ref());
    e.uncertain = e.start.day.is_none() || e.end.as_ref().is_some_and(|d| d.day.is_none());
}

fn participants_by_event(conn: &Connection, world_id: &str, cal_id: &str) -> DbResult<HashMap<String, Vec<EntryRef>>> {
    let mut st = conn.prepare(
        "SELECT p.event_id, en.id, en.name, en.type FROM timeline_event_participants p
         JOIN timeline_events t ON t.id = p.event_id JOIN entries en ON en.id = p.entry_id
         WHERE t.world_id=?1 AND t.calendar_id=?2 ORDER BY en.name COLLATE NOCASE, en.id",
    )?;
    let mut out: HashMap<String, Vec<EntryRef>> = HashMap::new();
    for r in st.query_map(params![world_id, cal_id], |r| {
        Ok((r.get::<_, String>(0)?, EntryRef { id: r.get(1)?, name: r.get(2)?, entry_type: r.get(3)? }))
    })? {
        let (ev, p) = r?;
        out.entry(ev).or_default().push(p);
    }
    Ok(out)
}

/// The world's events for one calendar (default: the default calendar) in story-time order: earliest possible day
/// first, then the narrower span (an exact date before an undated year that starts the same day), then title and id.
/// With `entry_id`, only events that entry takes part in or is linked to.
pub fn list_timeline(conn: &Connection, world_id: &str, calendar_id: Option<&str>, entry_id: Option<&str>) -> DbResult<Vec<TimelineEvent>> {
    require_world(conn, world_id)?;
    let rec = match calendar_id {
        Some(id) => {
            let c = get_calendar(conn, id)?;
            if c.world_id != world_id {
                return Err(invalid("That calendar belongs to another world."));
            }
            c
        }
        None => ensure_default_calendar(conn, world_id)?,
    };
    let mut events = list_events_raw(conn, world_id, &rec.id)?;
    let mut parts = participants_by_event(conn, world_id, &rec.id)?;
    for e in &mut events {
        decorate(&rec.calendar, e);
        e.participants = parts.remove(&e.id).unwrap_or_default();
    }
    if let Some(id) = entry_id {
        events.retain(|e| e.entry.as_ref().is_some_and(|x| x.id == id) || e.participants.iter().any(|p| p.id == id));
    }
    events.sort_by(|a, b| {
        calendar::compare(&rec.calendar, &a.start, &b.start)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(events)
}

pub fn get_event(conn: &Connection, id: &str) -> DbResult<TimelineEvent> {
    let mut e = conn
        .query_row(
            &format!("SELECT {EVENT_COLS} FROM timeline_events t LEFT JOIN entries e ON e.id = t.entry_id WHERE t.id=?1"),
            [id],
            event_row,
        )
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("timeline event {id}")))?;
    let rec = get_calendar(conn, &e.calendar_id)?;
    decorate(&rec.calendar, &mut e);
    e.participants = participants_by_event(conn, &e.world_id, &e.calendar_id)?.remove(&e.id).unwrap_or_default();
    Ok(e)
}

fn entry_in_world(conn: &Connection, world_id: &str, id: &str, what: &str, need_type: Option<&str>) -> DbResult<()> {
    let row: Option<(String, String)> =
        conn.query_row("SELECT world_id, type FROM entries WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    match row {
        None => Err(DbError::NotFound(format!("{what} {id}"))),
        Some((w, _)) if w != world_id => Err(invalid(format!("The {what} belongs to another world."))),
        Some((_, t)) if need_type.is_some_and(|n| n != t) => Err(invalid(format!("The {what} must be an entry of type {}.", need_type.unwrap_or("")))),
        _ => Ok(()),
    }
}

struct CleanEvent {
    calendar_id: String,
    title: String,
    summary: Option<String>,
    participants: Vec<String>,
}

fn check_event(conn: &Connection, world_id: &str, input: &TimelineEventInput) -> DbResult<CleanEvent> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err(invalid("An event needs a title."));
    }
    if title.chars().count() > MAX_TITLE {
        return Err(invalid(format!("The title is too long ({MAX_TITLE} characters at most).")));
    }
    let summary = input.summary.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if summary.as_ref().is_some_and(|s| s.chars().count() > MAX_SUMMARY) {
        return Err(invalid(format!("The summary is too long ({MAX_SUMMARY} characters at most).")));
    }
    let rec = match &input.calendar_id {
        Some(id) => get_calendar(conn, id)?,
        None => ensure_default_calendar(conn, world_id)?,
    };
    if rec.world_id != world_id {
        return Err(invalid("That calendar belongs to another world."));
    }
    let cal = &rec.calendar;
    calendar::validate_date(cal, &input.start).map_err(|e| invalid(format!("Start date: {e}")))?;
    if let Some(end) = &input.end {
        calendar::validate_date(cal, end).map_err(|e| invalid(format!("End date: {e}")))?;
        if calendar::end_precedes_start(cal, &input.start, end) {
            return Err(invalid("The end date comes before the start date."));
        }
    }
    if let Some(id) = &input.entry_id {
        entry_in_world(conn, world_id, id, "linked entry", Some("event"))?;
    }
    if let Some(id) = &input.chapter_id {
        let w: Option<String> = conn
            .query_row("SELECT b.world_id FROM chapters c JOIN books b ON b.id = c.book_id WHERE c.id=?1", [id], |r| r.get(0))
            .optional()?;
        match w {
            None => return Err(DbError::NotFound(format!("chapter {id}"))),
            Some(w) if w != world_id => return Err(invalid("The chapter belongs to another world.")),
            _ => {}
        }
    }
    let mut participants: Vec<String> = vec![];
    for id in &input.participant_ids {
        if !participants.contains(id) {
            participants.push(id.clone());
        }
    }
    if participants.len() > MAX_PARTICIPANTS {
        return Err(invalid(format!("An event can have at most {MAX_PARTICIPANTS} participants.")));
    }
    for id in &participants {
        entry_in_world(conn, world_id, id, "participant", None)?;
    }
    Ok(CleanEvent { calendar_id: rec.id, title, summary, participants })
}

fn write_event(tx: &Connection, id: &str, world_id: &str, c: &CleanEvent, input: &TimelineEventInput, ts: &str, is_new: bool) -> DbResult<()> {
    let (s, e) = (&input.start, input.end.as_ref());
    let (end_era, end_year, end_month, end_day) = (e.and_then(|d| d.era.clone()), e.map(|d| d.year), e.and_then(|d| d.month), e.and_then(|d| d.day));
    if is_new {
        tx.execute(
            "INSERT INTO timeline_events (id, world_id, calendar_id, title, summary, start_era, start_year, start_month, start_day,
               end_era, end_year, end_month, end_day, entry_id, chapter_id, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?16)",
            params![id, world_id, c.calendar_id, c.title, c.summary, s.era, s.year, s.month, s.day, end_era, end_year, end_month, end_day, input.entry_id, input.chapter_id, ts],
        )?;
    } else {
        tx.execute(
            "UPDATE timeline_events SET calendar_id=?3, title=?4, summary=?5, start_era=?6, start_year=?7, start_month=?8, start_day=?9,
               end_era=?10, end_year=?11, end_month=?12, end_day=?13, entry_id=?14, chapter_id=?15, updated_at=?16
             WHERE id=?1 AND world_id=?2",
            params![id, world_id, c.calendar_id, c.title, c.summary, s.era, s.year, s.month, s.day, end_era, end_year, end_month, end_day, input.entry_id, input.chapter_id, ts],
        )?;
        tx.execute("DELETE FROM timeline_event_participants WHERE event_id=?1", [id])?;
    }
    for p in &c.participants {
        tx.execute("INSERT INTO timeline_event_participants (event_id, entry_id) VALUES (?1,?2)", params![id, p])?;
    }
    Ok(())
}

pub fn create_timeline_event(conn: &Connection, world_id: &str, input: TimelineEventInput) -> DbResult<TimelineEvent> {
    require_world(conn, world_id)?;
    let clean = check_event(conn, world_id, &input)?;
    let (id, ts) = (new_id(), now());
    let tx = conn.unchecked_transaction()?;
    write_event(&tx, &id, world_id, &clean, &input, &ts, true)?;
    tx.commit()?;
    get_event(conn, &id)
}

pub fn update_timeline_event(conn: &Connection, id: &str, input: TimelineEventInput) -> DbResult<TimelineEvent> {
    let cur = get_event(conn, id)?;
    let clean = check_event(conn, &cur.world_id, &input)?;
    let tx = conn.unchecked_transaction()?;
    write_event(&tx, id, &cur.world_id, &clean, &input, &now(), false)?;
    tx.commit()?;
    get_event(conn, id)
}

pub fn delete_timeline_event(conn: &Connection, id: &str) -> DbResult<()> {
    let n = conn.execute("DELETE FROM timeline_events WHERE id=?1", [id])?;
    if n == 0 { Err(DbError::NotFound(format!("timeline event {id}"))) } else { Ok(()) }
}

// ---------------------------------------------------------------
// Structured birth and death
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct LifeDate {
    pub calendar_id: String,
    pub date: Date,
    pub label: String,
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct LifeDates {
    pub born: Option<LifeDate>,
    pub died: Option<LifeDate>,
}

/// Reads the stored object: its calendar id and date. Only checks the shape.
pub fn parse_life_date(v: &Value) -> Result<(String, Date), String> {
    let o = v.as_object().ok_or("must be an object")?;
    let cal = o.get("calendar_id").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or("needs a calendar_id")?.to_string();
    let mut rest = o.clone();
    rest.remove("calendar_id");
    let d: Date = serde_json::from_value(Value::Object(rest)).map_err(|e| format!("is not a valid date ({e})"))?;
    Ok((cal, d))
}

fn life_json(cal_id: &str, d: &Date) -> Value {
    let mut v = serde_json::to_value(d).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        o.insert("calendar_id".into(), json!(cal_id));
    }
    v
}

/// Checks `_born` and `_died` in a fields object an untrusted caller supplied: a well-formed date that fits a
/// calendar of this world. Absent or null keys are fine.
pub fn validate_life_fields(conn: &Connection, world_id: &str, fields: &Value) -> DbResult<()> {
    let Some(o) = fields.as_object() else { return Ok(()) };
    for key in [BORN_KEY, DIED_KEY] {
        let Some(v) = o.get(key).filter(|v| !v.is_null()) else { continue };
        let (cal_id, d) = parse_life_date(v).map_err(|e| invalid(format!("{key} {e}")))?;
        let rec = get_calendar(conn, &cal_id).map_err(|_| invalid(format!("{key}: that calendar does not exist.")))?;
        if rec.world_id != world_id {
            return Err(invalid(format!("{key}: that calendar belongs to another world.")));
        }
        calendar::validate_date(&rec.calendar, &d).map_err(|e| invalid(format!("{key}: {e}")))?;
    }
    Ok(())
}

/// (entry id, entry name, key, parsed value) for every stored `_born`/`_died` in the world. Unparseable values come back as None.
fn life_dates_in_world(conn: &Connection, world_id: &str) -> DbResult<Vec<(String, String, String, Option<(String, Date)>)>> {
    let mut st = conn.prepare("SELECT id, name, fields FROM entries WHERE world_id=?1 AND (fields LIKE '%\"_born\"%' OR fields LIKE '%\"_died\"%') ORDER BY name COLLATE NOCASE, id")?;
    let rows = st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.collect::<Result<Vec<_>, _>>()?;
    let mut out = vec![];
    for (id, name, fields) in rows {
        let v: Value = serde_json::from_str(&fields).unwrap_or_default();
        for key in [BORN_KEY, DIED_KEY] {
            if let Some(x) = v.get(key).filter(|x| !x.is_null()) {
                out.push((id.clone(), name.clone(), key.to_string(), parse_life_date(x).ok()));
            }
        }
    }
    Ok(out)
}

fn life_from_fields(conn: &Connection, fields: &Value) -> DbResult<LifeDates> {
    let one = |key: &str| -> DbResult<Option<LifeDate>> {
        let Some((cal_id, date)) = fields.get(key).filter(|v| !v.is_null()).and_then(|v| parse_life_date(v).ok()) else { return Ok(None) };
        let label = match get_calendar(conn, &cal_id) {
            Ok(rec) => calendar::format_date(&rec.calendar, &date),
            Err(_) => calendar::format_date(&Calendar::default(), &date),
        };
        Ok(Some(LifeDate { calendar_id: cal_id, date, label }))
    };
    Ok(LifeDates { born: one(BORN_KEY)?, died: one(DIED_KEY)? })
}

pub fn get_life_dates(conn: &Connection, entry_id: &str) -> DbResult<LifeDates> {
    let e = get_entry(conn, entry_id)?;
    life_from_fields(conn, &e.fields)
}

/// Sets (or clears, with None) a character's structured birth and death dates, in `calendar_id` or the world's default
/// calendar. The free-text born/died fields are not touched. Both dates must use the same calendar.
pub fn set_life_dates(conn: &Connection, entry_id: &str, calendar_id: Option<&str>, born: Option<Date>, died: Option<Date>) -> DbResult<LifeDates> {
    let e = get_entry(conn, entry_id)?;
    if e.summary.entry_type != "character" {
        return Err(invalid("Birth and death dates are for character entries."));
    }
    let rec = match calendar_id {
        Some(id) => get_calendar(conn, id)?,
        None => ensure_default_calendar(conn, &e.world_id)?,
    };
    if rec.world_id != e.world_id {
        return Err(invalid("That calendar belongs to another world."));
    }
    for (what, d) in [("Birth", &born), ("Death", &died)] {
        if let Some(d) = d {
            calendar::validate_date(&rec.calendar, d).map_err(|m| invalid(format!("{what} date: {m}")))?;
        }
    }
    let mut fields = e.fields.as_object().cloned().unwrap_or_default();
    for (key, d) in [(BORN_KEY, &born), (DIED_KEY, &died)] {
        match d {
            Some(d) => fields.insert(key.into(), life_json(&rec.id, d)),
            None => fields.remove(key),
        };
    }
    let u = update_entry_impl(conn, entry_id, EntryUpdate { fields: Some(Value::Object(fields)), ..Default::default() }, false)?;
    life_from_fields(conn, &u.fields)
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct AgeInfo {
    pub min: i64,
    pub max: i64,
    pub status: calendar::AgeStatus,
    /// "34", "33 or 34", "30 to 34", "Not yet born" or "Unknown".
    pub text: String,
    /// The calendars divide the year differently, so month and day were compared by their share of the year.
    pub approx: bool,
    /// Why the age is approximate or unknown, ready to show.
    pub note: Option<String>,
}

fn unknown_age(note: String) -> AgeInfo {
    AgeInfo { min: 0, max: 0, status: calendar::AgeStatus::Unknown, text: "Unknown".into(), approx: false, note: Some(note) }
}

/// A character's age as of a date, when both are known. `None` only when there is no birth date. The as-of date is in
/// `as_of_calendar_id` (default: the birth calendar); when that differs from the calendar the birth or death date was
/// entered in, the dates are compared through the shared year line (see [`calendar::age_between`]) and the result is
/// flagged `approx` when the calendars cut the year differently. A date that no longer fits its calendar gives status
/// `unknown` with a note, never a number. The age never exceeds the age at death and is a range when a date is imprecise.
pub fn entry_age(conn: &Connection, entry_id: &str, as_of: &Date, as_of_calendar_id: Option<&str>) -> DbResult<Option<AgeInfo>> {
    let life = get_life_dates(conn, entry_id)?;
    let Some(born) = life.born else { return Ok(None) };
    let Ok(born_cal) = get_calendar(conn, &born.calendar_id) else {
        return Ok(Some(unknown_age("The calendar the birth date was entered in no longer exists.".into())));
    };
    let as_of_cal = match as_of_calendar_id {
        Some(id) if id != born.calendar_id => get_calendar(conn, id)?,
        _ => born_cal.clone(),
    };
    if as_of_cal.world_id != born_cal.world_id {
        return Err(invalid("That calendar belongs to another world."));
    }
    calendar::validate_date(&as_of_cal.calendar, as_of).map_err(|e| invalid(format!("As-of date: {e}")))?;
    let died_cal = match &life.died {
        Some(d) if d.calendar_id == born.calendar_id => Some(born_cal.clone()),
        Some(d) => match get_calendar(conn, &d.calendar_id) {
            Ok(c) => Some(c),
            Err(_) => return Ok(Some(unknown_age("The calendar the death date was entered in no longer exists.".into()))),
        },
        None => None,
    };
    let died = life.died.as_ref().zip(died_cal.as_ref()).map(|(d, c)| (&c.calendar, &d.date));
    match calendar::age_between((&born_cal.calendar, &born.date), died, (&as_of_cal.calendar, as_of)) {
        Ok(r) => {
            let note = r.approx.then(|| {
                // name the calendars whose month lengths differ from the birth calendar's
                let other = [Some(&as_of_cal), died_cal.as_ref()].into_iter().flatten().find(|c| !calendar::same_year_layout(&c.calendar, &born_cal.calendar));
                format!(
                    "Approximate: “{}” and “{}” divide the year into different months, so the dates are compared by their share of the year.",
                    born_cal.name,
                    other.map_or(&born_cal.name, |c| &c.name)
                )
            });
            Ok(Some(AgeInfo { min: r.age.min, max: r.age.max, status: r.age.status, text: calendar::age_text(&r.age), approx: r.approx, note }))
        }
        Err(why) => Ok(Some(unknown_age(why))),
    }
}

// ---------------------------------------------------------------
// Audit support
// ---------------------------------------------------------------

/// A problem the audit reports: `(subject key, entry id or event id, is_event, title, message)`.
pub struct OrderProblem {
    pub subject: String,
    pub id: String,
    pub is_event: bool,
    pub title: String,
    pub message: String,
}

/// Events that end before they start, and characters born after they died (only when it is certain: imprecise dates
/// that overlap are not reported).
pub fn order_problems(conn: &Connection, world_id: &str) -> DbResult<Vec<OrderProblem>> {
    let mut out = vec![];
    let mut cals = conn.prepare(&format!("SELECT {CAL_COLS} FROM calendars WHERE world_id=?1 ORDER BY id"))?;
    let cals = cals.query_map([world_id], cal_row)?.collect::<Result<Vec<_>, _>>()?;
    let by_id: HashMap<&str, &CalendarRecord> = cals.iter().map(|c| (c.id.as_str(), c)).collect();
    for rec in &cals {
        let mut evs = list_events_raw(conn, world_id, &rec.id)?;
        evs.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then(a.id.cmp(&b.id)));
        for e in evs {
            if let Some(end) = &e.end {
                if calendar::end_precedes_start(&rec.calendar, &e.start, end) {
                    out.push(OrderProblem {
                        subject: format!("event:{}", e.id),
                        id: e.id.clone(),
                        is_event: true,
                        title: "Timeline event ends before it starts".into(),
                        message: format!(
                            "“{}” ends at {}, which comes before it starts at {}.",
                            e.title, calendar::format_date(&rec.calendar, end), calendar::format_date(&rec.calendar, &e.start)
                        ),
                    });
                }
            }
        }
    }
    let mut st = conn.prepare("SELECT id, name, fields FROM entries WHERE world_id=?1 AND fields LIKE '%\"_born\"%' AND fields LIKE '%\"_died\"%' ORDER BY name COLLATE NOCASE, id")?;
    let rows = st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.collect::<Result<Vec<_>, _>>()?;
    for (id, name, fields) in rows {
        let v: Value = serde_json::from_str(&fields).unwrap_or_default();
        let parsed = |k: &str| v.get(k).and_then(|x| parse_life_date(x).ok());
        let (Some((bc, born)), Some((dc, died))) = (parsed(BORN_KEY), parsed(DIED_KEY)) else { continue };
        let Some(rec) = by_id.get(bc.as_str()).filter(|_| bc == dc) else { continue };
        if calendar::end_precedes_start(&rec.calendar, &born, &died) {
            out.push(OrderProblem {
                subject: format!("life:{id}"),
                id,
                is_event: false,
                title: format!("{name} died before they were born"),
                message: format!(
                    "{name} is recorded as born {} and dying {}, which is earlier.",
                    calendar::format_date(&rec.calendar, &born), calendar::format_date(&rec.calendar, &died)
                ),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
