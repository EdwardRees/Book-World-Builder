use super::*;
use crate::audit::run_audit;
use crate::calendar::{AgeStatus, Date, Direction, Era, Month};
use crate::commands::chapters::{create_chapter, ensure_default_book, BookInfo};
use crate::commands::entries::{create_entry, delete_entry, get_entry, update_entry};
use crate::db::open_in_memory;

fn setup() -> (Connection, BookInfo) {
    let conn = open_in_memory().unwrap();
    let b = ensure_default_book(&conn).unwrap();
    (conn, b)
}

fn ent(conn: &Connection, b: &BookInfo, t: &str, name: &str) -> String {
    create_entry(conn, &b.world_id, t, name).unwrap().summary.id
}

fn d(era: Option<&str>, year: i64, month: Option<u32>, day: Option<u32>) -> Date {
    Date { era: era.map(String::from), year, month, day }
}

fn ev(title: &str, start: Date) -> TimelineEventInput {
    TimelineEventInput { title: title.into(), start, ..Default::default() }
}

fn custom(name: &str) -> CalendarInput {
    CalendarInput {
        name: name.into(),
        months: vec![Month { name: "Frost".into(), days: 30 }, Month { name: "Mirrel".into(), days: 20 }],
        weekdays: vec![],
        eras: vec![
            Era { id: "ta".into(), name: "Third Age".into(), direction: Direction::Up, offset: 0 },
            Era { id: String::new(), name: "Fourth Age".into(), direction: Direction::Up, offset: 3020 },
        ],
        is_default: None,
        remap_dates: None,
    }
}

fn titles(v: &[TimelineEvent]) -> Vec<&str> {
    v.iter().map(|e| e.title.as_str()).collect()
}

#[test]
fn every_world_gets_one_gregorian_like_default_calendar_lazily() {
    let (conn, b) = setup();
    assert_eq!(conn.query_row("SELECT count(*) FROM calendars", [], |r| r.get::<_, i64>(0)).unwrap(), 0, "nothing is created by the migration");
    let cals = list_calendars(&conn, &b.world_id).unwrap();
    assert_eq!(cals.len(), 1);
    assert!(cals[0].is_default && cals[0].name == "Gregorian-like");
    assert_eq!(cals[0].calendar.months.len(), 12);
    assert_eq!(ensure_default_calendar(&conn, &b.world_id).unwrap().id, cals[0].id, "idempotent");
    assert_eq!(list_calendars(&conn, &b.world_id).unwrap().len(), 1);
    assert!(matches!(list_calendars(&conn, "nope"), Err(DbError::NotFound(_))));
}

#[test]
fn calendars_are_validated_and_eras_get_stable_ids() {
    let (conn, b) = setup();
    let c = create_calendar(&conn, &b.world_id, custom("Middle")).unwrap();
    assert!(!c.is_default, "a user-made calendar does not take over the default");
    assert_eq!(list_calendars(&conn, &b.world_id).unwrap()[0].name, "Gregorian-like", "default first");
    assert_eq!(c.calendar.eras[0].id, "ta");
    assert!(!c.calendar.eras[1].id.is_empty(), "blank era id was assigned");
    let fourth = c.calendar.eras[1].id.clone();
    // Names are unique ignoring case; bad definitions are rejected with the reason.
    assert!(create_calendar(&conn, &b.world_id, custom("MIDDLE")).unwrap_err().to_string().contains("already a calendar"));
    let mut bad = custom("Bad");
    bad.months[0].days = 0;
    assert!(create_calendar(&conn, &b.world_id, bad).unwrap_err().to_string().contains("between 1 and"));
    assert!(create_calendar(&conn, &b.world_id, CalendarInput { name: "  ".into(), ..custom("x") }).is_err());
    // Updating keeps existing era ids, so dates stay attached to their era after a rename and reorder.
    let mut upd = custom("Middle renamed");
    upd.eras = vec![
        Era { id: fourth.clone(), name: "The Fourth Age".into(), direction: Direction::Up, offset: 3020 },
        Era { id: "ta".into(), name: "Third Age".into(), direction: Direction::Up, offset: 0 },
    ];
    let u = update_calendar(&conn, &c.id, upd).unwrap();
    assert_eq!((u.name.as_str(), u.calendar.eras[0].id.as_str()), ("Middle renamed", fourth.as_str()));
    // Making it the default moves the flag (never two defaults).
    let mut mk = custom("Middle renamed");
    mk.is_default = Some(true);
    assert!(update_calendar(&conn, &c.id, mk).unwrap().is_default);
    let all = list_calendars(&conn, &b.world_id).unwrap();
    assert_eq!(all.iter().filter(|c| c.is_default).count(), 1);
    assert_eq!(all[0].id, c.id);
}

#[test]
fn events_sort_by_story_time_with_partial_dates_and_eras() {
    let (conn, b) = setup();
    let c = create_calendar(&conn, &b.world_id, CalendarInput { is_default: Some(true), ..custom("Middle") }).unwrap();
    let fa = c.calendar.eras[1].id.clone();
    let mk = |t: &str, s: Date| create_timeline_event(&conn, &b.world_id, ev(t, s)).unwrap();
    mk("Late exact", d(Some("ta"), 3019, Some(2), Some(5)));
    mk("Year only", d(Some("ta"), 3019, None, None));
    mk("Early exact", d(Some("ta"), 3019, Some(1), Some(1)));
    mk("Month only", d(Some("ta"), 3019, Some(2), None));
    mk("Fourth age", d(Some(&fa), 1, None, None)); // absolute year 3021
    mk("No era", d(None, 3020, None, None));
    mk("Ancient", d(None, -500, None, None));
    mk("b same", d(Some("ta"), 3025, None, None));
    mk("A same", d(Some("ta"), 3025, None, None));
    let all = list_timeline(&conn, &b.world_id, None, None).unwrap();
    assert_eq!(
        titles(&all),
        ["Ancient", "Early exact", "Year only", "Month only", "Late exact", "No era", "Fourth age", "A same", "b same"],
        "exact day before the year it starts; month before a later day; eras share one line; ties by title"
    );
    assert_eq!(all[2].label, "3019 Third Age");
    assert_eq!(all[2].group, "3019 Third Age");
    assert_eq!(all[4].label, "5 Mirrel 3019 Third Age");
    assert_eq!(all[6].group, "1 Fourth Age");
}

#[test]
fn story_order_is_untouched_by_the_timeline() {
    let (conn, b) = setup();
    let c1 = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "One", None).unwrap();
    let c2 = create_chapter(&conn, &b.book_id, "chapter", Some("2".into()), "Two", Some(&c1.id)).unwrap();
    // The flashback chapter (2) happens earlier in the world than chapter 1.
    let mut a = ev("Later", Date::year(900));
    a.chapter_id = Some(c1.id.clone());
    let mut e = ev("Earlier", Date::year(100));
    e.chapter_id = Some(c2.id.clone());
    create_timeline_event(&conn, &b.world_id, a).unwrap();
    create_timeline_event(&conn, &b.world_id, e).unwrap();
    let t = list_timeline(&conn, &b.world_id, None, None).unwrap();
    assert_eq!(titles(&t), ["Earlier", "Later"]);
    assert_eq!(t[0].chapter_id.as_deref(), Some(c2.id.as_str()));
    let pos: Vec<(String, i64)> = conn
        .prepare("SELECT id, position FROM chapters ORDER BY position")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(pos, vec![(c1.id.clone(), 1), (c2.id.clone(), 2)], "manuscript order unchanged");
    // Deleting the chapter keeps the event but clears the link.
    conn.execute("DELETE FROM chapters WHERE id=?1", [&c2.id]).unwrap();
    assert_eq!(list_timeline(&conn, &b.world_id, None, None).unwrap()[0].chapter_id, None);
}

#[test]
fn event_input_is_validated() {
    let (conn, b) = setup();
    let w = &b.world_id;
    let err = |i: TimelineEventInput| create_timeline_event(&conn, w, i).unwrap_err().to_string();
    assert!(err(ev("  ", Date::year(1))).contains("title"));
    assert!(err(ev(&"x".repeat(201), Date::year(1))).contains("too long"));
    assert!(err(ev("T", d(None, 1, Some(13), None))).contains("Start date"));
    assert!(err(ev("T", d(Some("zz"), 1, None, None))).contains("era"));
    assert!(err(ev("T", d(None, 1, Some(2), Some(30)))).contains("28 days"));
    let mut e = ev("T", d(None, 5, Some(3), Some(3)));
    e.end = Some(d(None, 5, Some(3), Some(2)));
    assert!(err(e).contains("before the start"));
    let mut e = ev("T", d(None, 5, Some(3), Some(3)));
    e.end = Some(d(None, 5, Some(13), None));
    assert!(err(e).contains("End date"));
    // End may equal start, or be a year-only date that includes the start.
    let mut ok = ev("Span", d(None, 5, Some(3), Some(3)));
    ok.end = Some(Date::year(5));
    create_timeline_event(&conn, w, ok).unwrap();
    // Linked entry must be an `event` entry in this world; participants and chapter must exist in this world.
    let person = ent(&conn, &b, "character", "Aria");
    let mut e = ev("T", Date::year(1));
    e.entry_id = Some(person.clone());
    assert!(err(e).contains("type event"));
    let mut e = ev("T", Date::year(1));
    e.participant_ids = vec!["nope".into()];
    assert!(err(e).contains("not found"));
    let mut e = ev("T", Date::year(1));
    e.chapter_id = Some("nope".into());
    assert!(err(e).contains("not found"));
    let mut e = ev("T", Date::year(1));
    e.calendar_id = Some("nope".into());
    assert!(err(e).contains("not found"));
    // Another world's references are refused.
    conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    let foreign = create_entry(&conn, "w2", "character", "Stranger").unwrap().summary.id;
    let mut e = ev("T", Date::year(1));
    e.participant_ids = vec![foreign];
    assert!(err(e).contains("another world"));
    let foreign_cal = ensure_default_calendar(&conn, "w2").unwrap().id;
    let mut e = ev("T", Date::year(1));
    e.calendar_id = Some(foreign_cal);
    assert!(err(e).contains("another world"));
    // Unknown JSON keys are refused at the boundary.
    assert!(serde_json::from_value::<TimelineEventInput>(json!({"title":"x","start":{"year":1},"bogus":1})).is_err());
    assert!(serde_json::from_value::<TimelineEventInput>(json!({"title":"x","start":{"year":1,"bogus":2}})).is_err());
}

#[test]
fn participants_links_filter_update_and_delete() {
    let (conn, b) = setup();
    let w = &b.world_id;
    let aria = ent(&conn, &b, "character", "Aria");
    let bo = ent(&conn, &b, "character", "Bo");
    let battle = ent(&conn, &b, "event", "Battle of the Ford");
    let mut e1 = ev("Battle", Date::year(10));
    e1.entry_id = Some(battle.clone());
    e1.participant_ids = vec![aria.clone(), aria.clone(), bo.clone()];
    e1.summary = Some("  Fought at dawn. ".into());
    let e1 = create_timeline_event(&conn, w, e1).unwrap();
    assert_eq!(e1.participants.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Aria", "Bo"], "deduplicated, A-Z");
    assert_eq!(e1.summary.as_deref(), Some("Fought at dawn."));
    assert_eq!(e1.entry.as_ref().unwrap().name, "Battle of the Ford");
    let mut e2 = ev("Wedding", Date::year(20));
    e2.participant_ids = vec![bo.clone()];
    create_timeline_event(&conn, w, e2).unwrap();
    assert_eq!(titles(&list_timeline(&conn, w, None, Some(&aria)).unwrap()), ["Battle"]);
    assert_eq!(titles(&list_timeline(&conn, w, None, Some(&bo)).unwrap()), ["Battle", "Wedding"]);
    assert_eq!(titles(&list_timeline(&conn, w, None, Some(&battle)).unwrap()), ["Battle"], "linked entry counts too");
    assert!(list_timeline(&conn, w, None, Some("nobody")).unwrap().is_empty());
    // Update replaces everything, including participants.
    let mut u = ev("Battle (renamed)", Date::year(30));
    u.participant_ids = vec![bo.clone()];
    let u = update_timeline_event(&conn, &e1.id, u).unwrap();
    assert_eq!((u.title.as_str(), u.participants.len(), u.entry.is_none()), ("Battle (renamed)", 1, true));
    assert_eq!(titles(&list_timeline(&conn, w, None, None).unwrap()), ["Wedding", "Battle (renamed)"]);
    // Deleting an entry removes it as participant and clears the link; the event stays.
    delete_entry(&conn, &bo).unwrap();
    let t = list_timeline(&conn, w, None, None).unwrap();
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|e| e.participants.is_empty()));
    delete_timeline_event(&conn, &e1.id).unwrap();
    assert_eq!(list_timeline(&conn, w, None, None).unwrap().len(), 1);
    assert!(matches!(delete_timeline_event(&conn, &e1.id), Err(DbError::NotFound(_))));
    assert_eq!(conn.query_row("SELECT count(*) FROM timeline_event_participants", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn calendar_changes_and_deletes_respect_the_dates_in_use() {
    let (conn, b) = setup();
    let w = &b.world_id;
    let c = create_calendar(&conn, w, custom("Middle")).unwrap();
    let default = ensure_default_calendar(&conn, w).unwrap();
    let mut e = ev("Late", d(Some("ta"), 5, Some(2), Some(20)));
    e.calendar_id = Some(c.id.clone());
    create_timeline_event(&conn, w, e).unwrap();
    // Shrinking Mirrel below day 20, dropping the era in use, or dropping month 2 would orphan the event.
    let mut shrink = custom("Middle");
    shrink.months[1].days = 19;
    assert!(update_calendar(&conn, &c.id, shrink).unwrap_err().to_string().contains("Late"));
    let mut no_era = custom("Middle");
    no_era.eras.remove(0);
    assert!(update_calendar(&conn, &c.id, no_era).unwrap_err().to_string().contains("era"));
    let mut one_month = custom("Middle");
    one_month.months.truncate(1);
    assert!(update_calendar(&conn, &c.id, one_month).is_err());
    let mut grow = custom("Middle");
    grow.months[1].days = 40;
    assert!(update_calendar(&conn, &c.id, grow).is_ok());
    // A character's life date counts as a use too.
    let aria = ent(&conn, &b, "character", "Aria");
    set_life_dates(&conn, &aria, Some(&c.id), Some(d(Some("ta"), 1, Some(2), Some(30))), None).unwrap();
    let mut shrink = custom("Middle");
    shrink.months[1].days = 25;
    assert!(update_calendar(&conn, &c.id, shrink).unwrap_err().to_string().contains("Aria"));
    // Delete: not the default, not while used.
    assert!(delete_calendar(&conn, &default.id).unwrap_err().to_string().contains("default"));
    assert!(delete_calendar(&conn, &c.id).unwrap_err().to_string().contains("timeline event"));
    let id = list_timeline(&conn, w, Some(&c.id), None).unwrap()[0].id.clone();
    delete_timeline_event(&conn, &id).unwrap();
    assert!(delete_calendar(&conn, &c.id).unwrap_err().to_string().contains("birth or death"));
    set_life_dates(&conn, &aria, Some(&c.id), None, None).unwrap();
    delete_calendar(&conn, &c.id).unwrap();
    assert_eq!(list_calendars(&conn, w).unwrap().len(), 1);
}

#[test]
fn life_dates_are_stored_beside_the_free_text_and_validated() {
    let (conn, b) = setup();
    let aria = ent(&conn, &b, "character", "Aria");
    let place = ent(&conn, &b, "place", "Keep");
    update_entry(&conn, &aria, EntryUpdate { fields: Some(json!({"born": "the year of the comet", "role": "Queen"})), ..Default::default() }).unwrap();
    let life = set_life_dates(&conn, &aria, None, Some(d(Some("ce"), 1990, Some(3), Some(15))), Some(Date::year(2050))).unwrap();
    assert_eq!(life.born.as_ref().unwrap().label, "15 March 1990 CE");
    assert_eq!(life.died.as_ref().unwrap().label, "2050");
    let e = get_entry(&conn, &aria).unwrap();
    assert_eq!(e.fields["born"], "the year of the comet", "free text kept");
    assert_eq!(e.fields["role"], "Queen");
    assert_eq!(e.fields["_born"]["year"], 1990);
    assert_eq!(get_life_dates(&conn, &aria).unwrap(), life);
    // Other field edits (the infobox sends the whole object back) keep the dates.
    let mut f = e.fields.clone();
    f["role"] = json!("Regent");
    update_entry(&conn, &aria, EntryUpdate { fields: Some(f), ..Default::default() }).unwrap();
    assert_eq!(get_life_dates(&conn, &aria).unwrap(), life);
    // Rejections: not a character, bad date, bad shapes via the generic update path.
    assert!(set_life_dates(&conn, &place, None, Some(Date::year(1)), None).unwrap_err().to_string().contains("character"));
    assert!(set_life_dates(&conn, &aria, None, Some(d(None, 1, Some(2), Some(30))), None).is_err());
    assert_eq!(get_life_dates(&conn, &aria).unwrap(), life, "a rejected change changes nothing");
    let bad = |v: Value| update_entry(&conn, &aria, EntryUpdate { fields: Some(json!({ "_born": v })), ..Default::default() }).unwrap_err().to_string();
    assert!(bad(json!("1990")).contains("object"));
    assert!(bad(json!({"year": 1})).contains("calendar_id"));
    assert!(bad(json!({"calendar_id": "nope", "year": 1})).contains("does not exist"));
    let cal = ensure_default_calendar(&conn, &b.world_id).unwrap().id;
    assert!(bad(json!({"calendar_id": cal, "year": "x"})).contains("not a valid date"));
    assert!(bad(json!({"calendar_id": cal, "year": 1, "extra": 2})).contains("not a valid date"));
    assert!(bad(json!({"calendar_id": cal, "year": 1, "month": 13})).contains("_born"));
    // Another world's calendar.
    conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    let other = ensure_default_calendar(&conn, "w2").unwrap().id;
    assert!(bad(json!({"calendar_id": other, "year": 1})).contains("another world"));
    assert!(set_life_dates(&conn, &aria, Some(&other), Some(Date::year(1)), None).unwrap_err().to_string().contains("another world"));
    // Clearing removes the structured dates only.
    let cleared = set_life_dates(&conn, &aria, None, None, None).unwrap();
    assert_eq!(cleared, LifeDates::default());
    let e = get_entry(&conn, &aria).unwrap();
    assert!(e.fields.get("_born").is_none() && e.fields["born"] == "the year of the comet");
    // Null values are tolerated (treated as unset).
    update_entry(&conn, &aria, EntryUpdate { fields: Some(json!({"_born": null})), ..Default::default() }).unwrap();
}

#[test]
fn ages_as_of_a_date_or_event() {
    let (conn, b) = setup();
    let c = create_calendar(&conn, &b.world_id, CalendarInput { is_default: Some(true), ..custom("Middle") }).unwrap();
    let w = &b.world_id;
    let aria = ent(&conn, &b, "character", "Aria");
    let none = ent(&conn, &b, "character", "Nobody");
    assert_eq!(entry_age(&conn, &aria, &Date::year(10), None).unwrap(), None, "no birth date, no age");
    set_life_dates(&conn, &aria, None, Some(d(Some("ta"), 3000, Some(2), Some(5))), Some(d(Some("ta"), 3050, Some(1), Some(1)))).unwrap();
    let age = |as_of: Date| entry_age(&conn, &aria, &as_of, None).unwrap().unwrap();
    let a = age(d(Some("ta"), 3010, Some(2), Some(5)));
    assert_eq!((a.min, a.max, a.status, a.text.as_str()), (10, 10, AgeStatus::Alive, "10"));
    assert_eq!(age(d(Some("ta"), 3010, Some(2), Some(4))).min, 9);
    // Year-only as-of gives a range, never a guess.
    let a = age(d(Some("ta"), 3010, None, None));
    assert_eq!((a.min, a.max, a.text.as_str()), (9, 10, "9 or 10"));
    // A Fourth Age date works through the shared year line (FA 5 = 3025).
    let fa = c.calendar.eras[1].id.clone();
    assert_eq!(age(d(Some(&fa), 5, Some(2), Some(5))).min, 25);
    // After the death date the age stops at the age at death; before birth there is none.
    let a = age(d(Some(&fa), 100, None, None));
    assert_eq!((a.status, a.min, a.max), (AgeStatus::AfterDeath, 49, 49));
    assert_eq!(age(d(Some("ta"), 2990, None, None)).status, AgeStatus::BeforeBirth);
    // An event's start can be the as-of date (the UI passes it with its calendar).
    let e = create_timeline_event(&conn, w, ev("Coronation", d(Some("ta"), 3030, Some(2), Some(5)))).unwrap();
    assert_eq!(entry_age(&conn, &aria, &e.start, Some(&e.calendar_id)).unwrap().unwrap().text, "30");
    // A date in another calendar with the same month lengths converts exactly (no "approx").
    let other = create_calendar(&conn, w, custom("Other")).unwrap();
    let a = entry_age(&conn, &aria, &e.start, Some(&other.id)).unwrap().unwrap();
    assert_eq!((a.text.as_str(), a.approx, a.note.as_deref()), ("30", false, None));
    // Invalid as-of dates are rejected; characters without a birth date have no age.
    assert!(entry_age(&conn, &aria, &d(None, 1, Some(9), None), None).is_err());
    assert_eq!(entry_age(&conn, &none, &Date::year(1), None).unwrap(), None);
    // Death only (no birth) gives no age either.
    set_life_dates(&conn, &none, None, None, Some(Date::year(5))).unwrap();
    assert_eq!(entry_age(&conn, &none, &Date::year(1), None).unwrap(), None);
}

#[test]
fn audit_reports_events_and_lives_that_are_out_of_order() {
    let (conn, b) = setup();
    let w = &b.world_id;
    let aria = ent(&conn, &b, "character", "Aria");
    let ok = ent(&conn, &b, "character", "Fine");
    let mut good = ev("Fine span", d(None, 5, Some(1), Some(1)));
    good.end = Some(Date::year(5));
    create_timeline_event(&conn, w, good).unwrap();
    let mut span = ev("Backwards", d(None, 5, Some(3), Some(3)));
    span.end = Some(d(None, 6, None, None));
    let id = create_timeline_event(&conn, w, span).unwrap().id;
    // The write path refuses a backwards span, so damage the row directly (old data or a restore).
    conn.execute("UPDATE timeline_events SET end_year=4 WHERE id=?1", [&id]).unwrap();
    set_life_dates(&conn, &aria, None, Some(d(None, 100, Some(1), Some(1))), Some(d(None, 50, None, None))).unwrap();
    set_life_dates(&conn, &ok, None, Some(Date::year(100)), Some(d(None, 100, Some(5), Some(5)))).unwrap();
    let report = run_audit(&conn, w, false).unwrap();
    let c = report.checks.iter().find(|c| c.check_id == "timeline_order").unwrap();
    let keys: Vec<&str> = c.findings.iter().map(|f| f.subject_key.as_str()).collect();
    assert_eq!(keys, [format!("event:{id}"), format!("life:{aria}")]);
    assert!(c.findings[0].message.contains("Backwards") && c.findings[1].title.contains("Aria"));
    let v = serde_json::to_value(&c.findings[0].target).unwrap();
    assert_eq!(v, json!({"kind": "timeline_event", "event_id": id}));
}

#[test]
fn removed_dates_keep_derived_data_rebuildable() {
    // Nothing about the order is stored: shuffling eras changes the sort on the next list call.
    let (conn, b) = setup();
    let w = &b.world_id;
    let c = create_calendar(&conn, w, CalendarInput { is_default: Some(true), ..custom("Middle") }).unwrap();
    let fa = c.calendar.eras[1].id.clone();
    create_timeline_event(&conn, w, ev("In Fourth", d(Some(&fa), 1, None, None))).unwrap();
    create_timeline_event(&conn, w, ev("In Third", d(Some("ta"), 3100, None, None))).unwrap();
    assert_eq!(titles(&list_timeline(&conn, w, None, None).unwrap()), ["In Fourth", "In Third"]);
    let mut moved = custom("Middle");
    moved.eras[0].offset = 0;
    moved.eras[1] = Era { id: fa, name: "Fourth Age".into(), direction: Direction::Up, offset: 4000 };
    update_calendar(&conn, &c.id, moved).unwrap();
    assert_eq!(titles(&list_timeline(&conn, w, None, None).unwrap()), ["In Third", "In Fourth"]);
}

#[test]
fn a_stale_fields_save_cannot_drop_reserved_life_dates() {
    let (conn, b) = setup();
    let aria = ent(&conn, &b, "character", "Aria");
    update_entry(&conn, &aria, EntryUpdate { fields: Some(json!({"role": "Queen"})), ..Default::default() }).unwrap();
    let life = set_life_dates(&conn, &aria, None, Some(Date::year(10)), Some(Date::year(80))).unwrap();
    // An infobox that loaded its fields before the dates were set sends an object without them.
    update_entry(&conn, &aria, EntryUpdate { fields: Some(json!({"role": "Regent"})), ..Default::default() }).unwrap();
    let e = get_entry(&conn, &aria).unwrap();
    assert_eq!(e.fields["role"], "Regent");
    assert_eq!(get_life_dates(&conn, &aria).unwrap(), life, "dates survive");
    // A stale value for a reserved key (the form loaded _born before the date changed) cannot revert it.
    let stale = e.fields.clone();
    let newer = set_life_dates(&conn, &aria, None, Some(Date::year(12)), Some(Date::year(80))).unwrap();
    let mut f = stale;
    f["_born"] = json!({"calendar_id": life.born.as_ref().unwrap().calendar_id, "year": 10});
    f["_invented"] = json!(1);
    update_entry(&conn, &aria, EntryUpdate { fields: Some(f), ..Default::default() }).unwrap();
    assert_eq!(get_life_dates(&conn, &aria).unwrap(), newer, "the stored date wins over a stale one");
    assert!(get_entry(&conn, &aria).unwrap().fields.get("_invented").is_none(), "a reserved key cannot be added through update_entry");
    // Only set_life_dates clears them.
    set_life_dates(&conn, &aria, None, None, None).unwrap();
    let e = get_entry(&conn, &aria).unwrap();
    assert!(e.fields.get("_born").is_none() && e.fields.get("_died").is_none());
    assert_eq!(e.fields["role"], "Regent");
}

fn in_cal(cal: &str, title: &str, start: Date) -> TimelineEventInput {
    TimelineEventInput { calendar_id: Some(cal.into()), ..ev(title, start) }
}

#[test]
fn events_carry_their_axis_span() {
    let (conn, b) = setup();
    let w = &b.world_id;
    let c = create_calendar(&conn, w, custom("Middle")).unwrap(); // 30 + 20 = 50 days a year
    let mk = |t: &str, s: Date, end: Option<Date>| create_timeline_event(&conn, w, TimelineEventInput { end, ..in_cal(&c.id, t, s) }).unwrap();
    let exact = mk("Exact", d(Some("ta"), 5, Some(2), Some(3)), None);
    assert_eq!((exact.from_day, exact.to_day, exact.uncertain), (5 * 50 + 30 + 2, 5 * 50 + 30 + 3, false));
    let year = mk("Year", d(Some("ta"), 5, None, None), None);
    assert_eq!((year.from_day, year.to_day, year.uncertain), (250, 300, true));
    let range = mk("Range", d(Some("ta"), 5, Some(1), Some(1)), Some(d(Some("ta"), 6, None, None)));
    assert_eq!((range.from_day, range.to_day, range.uncertain), (250, 350, true), "from the start's first day to the end's last day");
    let fa = mk("Fourth", d(Some(&c.calendar.eras[1].id), 1, Some(1), Some(1)), None);
    assert_eq!(fa.from_day, 3021 * 50, "eras share the year line");
    // Listing computes the same values.
    let listed = list_timeline(&conn, w, Some(&c.id), None).unwrap();
    assert_eq!(listed.iter().find(|e| e.title == "Exact").unwrap().from_day, exact.from_day);
}

#[test]
fn ages_across_calendars_are_converted_and_labelled_approximate() {
    let (conn, b) = setup();
    let w = &b.world_id;
    let c = create_calendar(&conn, w, custom("Middle")).unwrap(); // 50 days a year
    let tenday = create_calendar(
        &conn,
        w,
        CalendarInput {
            months: vec![Month { name: "A".into(), days: 10 }, Month { name: "B".into(), days: 10 }, Month { name: "C".into(), days: 10 }],
            ..custom("Tenday")
        },
    )
    .unwrap(); // 30 days a year
    let aria = ent(&conn, &b, "character", "Aria");
    // Born 5 Mirrel 3000: 34 of 50 days of the year have elapsed (0.68).
    set_life_dates(&conn, &aria, Some(&c.id), Some(d(Some("ta"), 3000, Some(2), Some(5))), None).unwrap();
    let in_tenday = |day| entry_age(&conn, &aria, &d(Some("ta"), 3010, Some(3), Some(day)), Some(&tenday.id)).unwrap().unwrap();
    // 3 C 1 is 20 of 30 days (0.667): before the birthday; day 2 is 0.7: after it.
    let a = in_tenday(1);
    assert_eq!((a.min, a.max, a.approx, a.status), (9, 9, true, AgeStatus::Alive));
    assert!(a.note.as_deref().unwrap().contains("Approximate") && a.note.as_deref().unwrap().contains("Tenday"));
    assert_eq!(in_tenday(2).min, 10);
    // The same calendar stays exact, with no note.
    let a = entry_age(&conn, &aria, &d(Some("ta"), 3010, Some(2), Some(5)), None).unwrap().unwrap();
    assert_eq!((a.min, a.approx, a.note), (10, false, None));
    // A year-only as-of in the other calendar is a range; it is still flagged because the birth date has a month.
    let a = entry_age(&conn, &aria, &d(Some("ta"), 3010, None, None), Some(&tenday.id)).unwrap().unwrap();
    assert_eq!((a.min, a.max, a.approx), (9, 10, true));
    // A date that no longer fits its calendar gives "unknown" with a reason, never a number.
    conn.execute("UPDATE calendars SET months='[{\"name\":\"Frost\",\"days\":30}]' WHERE id=?1", [&c.id]).unwrap();
    let a = entry_age(&conn, &aria, &d(Some("ta"), 3010, Some(3), Some(1)), Some(&tenday.id)).unwrap().unwrap();
    assert_eq!((a.status, a.text.as_str(), a.approx), (AgeStatus::Unknown, "Unknown", false));
    assert!(a.note.unwrap().contains("birth date does not fit"));
    // An as-of calendar from another world is refused.
    conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    let foreign = ensure_default_calendar(&conn, "w2").unwrap().id;
    assert!(entry_age(&conn, &aria, &Date::year(3010), Some(&foreign)).unwrap_err().to_string().contains("another world"));
}

#[test]
fn reordering_months_is_refused_when_dates_use_them_unless_dates_follow() {
    let (conn, b) = setup();
    let w = &b.world_id;
    let c = create_calendar(&conn, w, custom("Middle")).unwrap(); // Frost 30, Mirrel 20
    let aria = ent(&conn, &b, "character", "Aria");
    let late = create_timeline_event(&conn, w, TimelineEventInput { end: Some(d(Some("ta"), 6, Some(1), Some(2))), ..in_cal(&c.id, "Late", d(Some("ta"), 5, Some(2), Some(20))) }).unwrap();
    let yearly = create_timeline_event(&conn, w, in_cal(&c.id, "Yearly", d(Some("ta"), 7, None, None))).unwrap();
    set_life_dates(&conn, &aria, Some(&c.id), Some(d(Some("ta"), 1, Some(1), Some(5))), Some(d(Some("ta"), 9, Some(2), Some(1)))).unwrap();
    let swapped = |remap: Option<bool>| {
        let mut i = custom("Middle");
        i.months.reverse();
        i.remap_dates = remap;
        i
    };
    let before = list_calendars(&conn, w).unwrap().into_iter().find(|x| x.id == c.id).unwrap();
    let err = update_calendar(&conn, &c.id, swapped(None)).unwrap_err().to_string();
    assert!(err.contains(MONTHS_MOVED) && err.contains("move dates with their months"), "{err}");
    assert_eq!(get_calendar(&conn, &c.id).unwrap().calendar.months, before.calendar.months, "nothing changed");
    assert_eq!(get_event(&conn, &late.id).unwrap().start.month, Some(2));
    assert!(update_calendar(&conn, &c.id, swapped(Some(false))).is_err());

    // With the flag every date follows its month (matched by name): Mirrel is now month 1, Frost month 2.
    let updated = update_calendar(&conn, &c.id, swapped(Some(true))).unwrap();
    assert_eq!(updated.calendar.months[0].name, "Mirrel");
    let late2 = get_event(&conn, &late.id).unwrap();
    assert_eq!((late2.start.month, late2.start.day, late2.end.as_ref().unwrap().month), (Some(1), Some(20), Some(2)));
    assert!(late2.label.contains("20 Mirrel") && late2.label.contains("2 Frost"), "{}", late2.label);
    assert_eq!(get_event(&conn, &yearly.id).unwrap().start, d(Some("ta"), 7, None, None), "year-only dates are untouched");
    let life = get_life_dates(&conn, &aria).unwrap();
    assert_eq!(life.born.unwrap().label, "5 Frost 1 Third Age");
    assert_eq!(life.died.unwrap().label, "1 Mirrel 9 Third Age");

    // A rename in place never needs the flag, and neither does reordering months nothing uses.
    let mut rename = custom("Middle");
    rename.months = vec![Month { name: "Mirren".into(), days: 20 }, Month { name: "Frost".into(), days: 30 }];
    update_calendar(&conn, &c.id, rename).unwrap();
    assert_eq!(get_event(&conn, &late.id).unwrap().label, late2.label.replace("Mirrel", "Mirren"));
    let unused = create_calendar(&conn, w, custom("Unused")).unwrap();
    let mut flip = custom("Unused");
    flip.months.reverse();
    update_calendar(&conn, &unused.id, flip).unwrap();

    // Inserting a month in front shifts every position, so it is guarded too; removing a used month is refused even
    // with the flag, and a remap that would leave a date out of range rolls everything back.
    let mut insert = custom("Middle");
    insert.months = vec![Month { name: "New".into(), days: 5 }, Month { name: "Mirren".into(), days: 20 }, Month { name: "Frost".into(), days: 30 }];
    assert!(update_calendar(&conn, &c.id, insert.clone()).unwrap_err().to_string().contains(MONTHS_MOVED));
    insert.remap_dates = Some(true);
    update_calendar(&conn, &c.id, insert).unwrap();
    assert_eq!(get_event(&conn, &late.id).unwrap().start.month, Some(2), "Mirren is now month 2");
    let mut drop_used = custom("Middle");
    drop_used.months = vec![Month { name: "New".into(), days: 5 }, Month { name: "Frost".into(), days: 30 }];
    drop_used.remap_dates = Some(true);
    let err = update_calendar(&conn, &c.id, drop_used).unwrap_err().to_string();
    assert!(err.contains("Mirren") && err.contains("uses it"), "{err}");
    let mut too_short = custom("Middle");
    too_short.months = vec![Month { name: "Frost".into(), days: 4 }, Month { name: "Mirren".into(), days: 20 }, Month { name: "New".into(), days: 5 }];
    too_short.remap_dates = Some(true);
    assert!(update_calendar(&conn, &c.id, too_short).is_err());
    assert_eq!(get_event(&conn, &late.id).unwrap().start.month, Some(2), "the failed remap rolled back");
    assert_eq!(get_life_dates(&conn, &aria).unwrap().born.unwrap().date.month, Some(3));
}
