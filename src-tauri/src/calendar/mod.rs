//! Custom calendars and story-time dates (IDEA.md 4.9, V1.5 "timeline and custom calendars").
//!
//! Everything here is pure: no database access. A [`Calendar`] is an ordered list of months (name plus
//! number of days), optional weekday names and optional eras. A [`Date`] is `{era?, year, month?, day?}`
//! and may be imprecise (a year alone is common).
//!
//! Model, kept deliberately small:
//! - Eras have a stable id. A date stores the era id, so renaming or reordering eras moves nothing.
//!   An era maps its own year count onto one continuous "absolute" year line: `up` eras count
//!   `offset + year`, `down` eras (like BCE) count `offset - year`. A date with no era is already an
//!   absolute year. This is what makes dates in different eras comparable.
//! - A partial date is a span: its earliest and latest possible day ([`lower`], [`upper`]). Dates sort
//!   by earliest day, then by latest day, so within one start day the more precise date comes first.
//! - Not modelled: leap years or variable month lengths, year zero rules, weekday computation (weekday
//!   names are stored for display only). Months are referenced by position, so reordering months in a
//!   calendar changes what a stored date means.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

pub const MAX_MONTHS: usize = 60;
pub const MAX_DAYS_PER_MONTH: u32 = 1000;
pub const MAX_WEEKDAYS: usize = 30;
pub const MAX_ERAS: usize = 30;
pub const MAX_NAME: usize = 60;
/// Years and offsets stay within this so all age arithmetic is far from overflow.
pub const MAX_YEAR: i64 = 1_000_000_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Month {
    pub name: String,
    pub days: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Up,
    Down,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Era {
    /// Stable id that dates refer to. Blank on input means "new": the caller assigns one.
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub direction: Direction,
    /// Absolute year = offset + year (up) or offset - year (down).
    pub offset: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Calendar {
    pub months: Vec<Month>,
    #[serde(default)]
    pub weekdays: Vec<String>,
    #[serde(default)]
    pub eras: Vec<Era>,
}

/// A story-time date. `era` is an era id. A day needs a month.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct Date {
    #[serde(default)]
    pub era: Option<String>,
    pub year: i64,
    #[serde(default)]
    pub month: Option<u32>,
    #[serde(default)]
    pub day: Option<u32>,
}

#[cfg(test)]
impl Date {
    pub fn year(year: i64) -> Date {
        Date { era: None, year, month: None, day: None }
    }
}

/// The built-in calendar every world starts with.
pub fn gregorian_like() -> Calendar {
    let m = |name: &str, days| Month { name: name.into(), days };
    Calendar {
        months: vec![
            m("January", 31), m("February", 28), m("March", 31), m("April", 30), m("May", 31), m("June", 30),
            m("July", 31), m("August", 31), m("September", 30), m("October", 31), m("November", 30), m("December", 31),
        ],
        weekdays: ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"].iter().map(|s| s.to_string()).collect(),
        eras: vec![
            Era { id: "ce".into(), name: "CE".into(), direction: Direction::Up, offset: 0 },
            Era { id: "bce".into(), name: "BCE".into(), direction: Direction::Down, offset: 1 },
        ],
    }
}

fn name_ok(what: &str, n: &str, max: usize) -> Result<(), String> {
    if n.trim().is_empty() {
        return Err(format!("{what} cannot be empty."));
    }
    if n.chars().count() > max || n.chars().any(char::is_control) {
        return Err(format!("{what} is too long or has invalid characters ({max} characters at most)."));
    }
    Ok(())
}

/// Checks a calendar definition and returns it cleaned (names trimmed). Blank era ids are left blank
/// for the caller to assign; non-blank ids must be unique.
pub fn validate_calendar(cal: &Calendar) -> Result<Calendar, String> {
    let mut out = cal.clone();
    if out.months.is_empty() {
        return Err("A calendar needs at least one month.".into());
    }
    if out.months.len() > MAX_MONTHS {
        return Err(format!("A calendar can have at most {MAX_MONTHS} months."));
    }
    let mut seen: Vec<String> = vec![];
    for (i, m) in out.months.iter_mut().enumerate() {
        m.name = m.name.trim().to_string();
        name_ok(&format!("Month {} name", i + 1), &m.name, MAX_NAME)?;
        if m.days == 0 || m.days > MAX_DAYS_PER_MONTH {
            return Err(format!("{} needs between 1 and {MAX_DAYS_PER_MONTH} days.", m.name));
        }
        let low = m.name.to_lowercase();
        if seen.contains(&low) {
            return Err(format!("Two months are named \"{}\".", m.name));
        }
        seen.push(low);
    }
    if out.weekdays.len() > MAX_WEEKDAYS {
        return Err(format!("A calendar can have at most {MAX_WEEKDAYS} weekday names."));
    }
    for (i, w) in out.weekdays.iter_mut().enumerate() {
        *w = w.trim().to_string();
        name_ok(&format!("Weekday {} name", i + 1), w, MAX_NAME)?;
    }
    if out.eras.len() > MAX_ERAS {
        return Err(format!("A calendar can have at most {MAX_ERAS} eras."));
    }
    let mut names: Vec<String> = vec![];
    let mut ids: Vec<String> = vec![];
    for (i, e) in out.eras.iter_mut().enumerate() {
        e.name = e.name.trim().to_string();
        e.id = e.id.trim().to_string();
        name_ok(&format!("Era {} name", i + 1), &e.name, MAX_NAME)?;
        if e.offset.unsigned_abs() > MAX_YEAR as u64 {
            return Err(format!("Era \"{}\" has an offset that is too large.", e.name));
        }
        if !e.id.is_empty() {
            if e.id.chars().count() > 64 || !e.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("Era \"{}\" has an invalid id.", e.name));
            }
            if ids.contains(&e.id) {
                return Err(format!("Two eras share the id \"{}\".", e.id));
            }
            ids.push(e.id.clone());
        }
        let low = e.name.to_lowercase();
        if names.contains(&low) {
            return Err(format!("Two eras are named \"{}\".", e.name));
        }
        names.push(low);
    }
    Ok(out)
}

fn era_of<'a>(cal: &'a Calendar, id: &str) -> Option<&'a Era> {
    cal.eras.iter().find(|e| e.id == id)
}

/// Checks a date against a calendar: known era, year in range (at least 1 inside an era), month within the
/// calendar, day within the month, and no day without a month.
pub fn validate_date(cal: &Calendar, d: &Date) -> Result<(), String> {
    if d.year.unsigned_abs() > MAX_YEAR as u64 {
        return Err("The year is out of range.".into());
    }
    if let Some(era) = &d.era {
        if era_of(cal, era).is_none() {
            return Err("That era is not part of this calendar.".into());
        }
        if d.year < 1 {
            return Err("Years inside an era start at 1.".into());
        }
    }
    match (d.month, d.day) {
        (None, Some(_)) => Err("A day needs a month.".into()),
        (Some(m), day) => {
            let Some(month) = (m >= 1).then(|| cal.months.get(m as usize - 1)).flatten() else {
                return Err(format!("This calendar has {} months; month {m} does not exist.", cal.months.len()));
            };
            match day {
                Some(day) if day < 1 || day > month.days => Err(format!("{} has {} days; day {day} does not exist.", month.name, month.days)),
                _ => Ok(()),
            }
        }
        (None, None) => Ok(()),
    }
}

/// Position on the continuous year line.
pub fn absolute_year(cal: &Calendar, d: &Date) -> i64 {
    match d.era.as_deref().and_then(|id| era_of(cal, id)) {
        Some(e) => match e.direction {
            Direction::Up => e.offset + d.year,
            Direction::Down => e.offset - d.year,
        },
        None => d.year,
    }
}

/// (absolute year, month, day). Compared lexicographically.
pub type Key = (i64, u32, u32);

fn days_in(cal: &Calendar, month: u32) -> u32 {
    cal.months.get((month as usize).wrapping_sub(1)).map_or(1, |m| m.days)
}

/// The earliest day the date can mean: missing month and day count as the first.
pub fn lower(cal: &Calendar, d: &Date) -> Key {
    (absolute_year(cal, d), d.month.unwrap_or(1), d.day.unwrap_or(1))
}

/// The latest day the date can mean: a missing month is the last month, a missing day the month's last.
pub fn upper(cal: &Calendar, d: &Date) -> Key {
    let m = d.month.unwrap_or(cal.months.len() as u32);
    (absolute_year(cal, d), m, d.day.unwrap_or_else(|| days_in(cal, m)))
}

/// Story-time order: earliest possible day first, then the narrower span.
pub fn compare(cal: &Calendar, a: &Date, b: &Date) -> Ordering {
    (lower(cal, a), upper(cal, a)).cmp(&(lower(cal, b), upper(cal, b)))
}

/// True only when `end` cannot be on or after `start`: its latest day is before start's earliest.
/// Imprecise dates that overlap are never flagged.
pub fn end_precedes_start(cal: &Calendar, start: &Date, end: &Date) -> bool {
    upper(cal, end) < lower(cal, start)
}

/// "3 Mirrel 3019 Third Age", "Mirrel 3019 Third Age", "3019 Third Age"; the era is left off when there is none.
pub fn format_date(cal: &Calendar, d: &Date) -> String {
    let mut parts: Vec<String> = vec![];
    if let Some(m) = d.month {
        if let Some(day) = d.day {
            parts.push(day.to_string());
        }
        parts.push(cal.months.get((m as usize).wrapping_sub(1)).map_or(format!("month {m}"), |x| x.name.clone()));
    }
    parts.push(d.year.to_string());
    if let Some(id) = &d.era {
        parts.push(era_of(cal, id).map_or(id.clone(), |e| e.name.clone()));
    }
    parts.join(" ")
}

/// Heading text for grouping: era and year only ("Third Age 3019").
pub fn format_year(cal: &Calendar, d: &Date) -> String {
    format_date(cal, &Date { era: d.era.clone(), year: d.year, month: None, day: None })
}

/// "1 Jan 5" style range: "A" for a point, "A to B" for a span.
pub fn format_range(cal: &Calendar, start: &Date, end: Option<&Date>) -> String {
    match end {
        Some(e) if e != start => format!("{} to {}", format_date(cal, start), format_date(cal, e)),
        _ => format_date(cal, start),
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgeStatus {
    /// Alive (or no death date) at the as-of date.
    Alive,
    /// The as-of date is after the death date; the age is the age at death.
    AfterDeath,
    /// The as-of date is before birth; there is no age.
    BeforeBirth,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Age {
    pub min: i64,
    pub max: i64,
    pub status: AgeStatus,
}

/// Whole years from `born` to `at` (both full keys): the year difference, less one if the birthday has not come.
fn years_between(born: Key, at: Key) -> i64 {
    at.0 - born.0 - i64::from((at.1, at.2) < (born.1, born.2))
}

/// Age of someone born on `born` at `as_of`, as a range when the dates are imprecise. Needs a birth date.
/// Never guesses: an imprecise birth or as-of date widens the range instead.
pub fn age_at(cal: &Calendar, born: &Date, died: Option<&Date>, as_of: &Date) -> Age {
    if upper(cal, as_of) < lower(cal, born) {
        return Age { min: 0, max: 0, status: AgeStatus::BeforeBirth };
    }
    let (at_lo, at_hi, status) = match died {
        // Surely past the death date: the age is fixed at the moment of death.
        Some(d) if lower(cal, as_of) > upper(cal, d) => (lower(cal, d), upper(cal, d), AgeStatus::AfterDeath),
        Some(d) => (lower(cal, as_of).min(upper(cal, d)), upper(cal, as_of).min(upper(cal, d)), AgeStatus::Alive),
        None => (lower(cal, as_of), upper(cal, as_of), AgeStatus::Alive),
    };
    let min = years_between(upper(cal, born), at_lo).max(0);
    let max = years_between(lower(cal, born), at_hi).max(min);
    Age { min, max, status }
}

pub fn age_text(a: &Age) -> String {
    match a.status {
        AgeStatus::BeforeBirth => "Not yet born".into(),
        _ if a.min == a.max => a.min.to_string(),
        _ if a.max - a.min == 1 => format!("{} or {}", a.min, a.max),
        _ => format!("{} to {}", a.min, a.max),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(era: Option<&str>, year: i64, month: Option<u32>, day: Option<u32>) -> Date {
        Date { era: era.map(String::from), year, month, day }
    }

    /// Two eras, odd months: "Third Age" counts up from 0 and the "Fourth Age" starts at absolute year 3021.
    fn middle() -> Calendar {
        validate_calendar(&Calendar {
            months: vec![Month { name: "Frost".into(), days: 30 }, Month { name: " Mirrel ".into(), days: 20 }, Month { name: "Ash".into(), days: 10 }],
            weekdays: vec!["Sun".into(), "Moon".into()],
            eras: vec![
                Era { id: "ta".into(), name: "Third Age".into(), direction: Direction::Up, offset: 0 },
                Era { id: "fa".into(), name: "Fourth Age".into(), direction: Direction::Up, offset: 3020 },
                Era { id: "pre".into(), name: "Before the Fall".into(), direction: Direction::Down, offset: 1 },
            ],
        })
        .unwrap()
    }

    #[test]
    fn calendar_validation_cleans_and_rejects() {
        let c = middle();
        assert_eq!(c.months[1].name, "Mirrel");
        assert!(validate_calendar(&gregorian_like()).is_ok());
        let bad = |f: &dyn Fn(&mut Calendar)| {
            let mut c = middle();
            f(&mut c);
            validate_calendar(&c).unwrap_err()
        };
        assert!(bad(&|c| c.months.clear()).contains("at least one month"));
        assert!(bad(&|c| c.months[0].days = 0).contains("between 1 and"));
        assert!(bad(&|c| c.months[0].days = 5000).contains("between 1 and"));
        assert!(bad(&|c| c.months[0].name = "  ".into()).contains("cannot be empty"));
        assert!(bad(&|c| c.months[1].name = "frost".into()).contains("Two months"));
        assert!(bad(&|c| c.months = (0..61).map(|i| Month { name: format!("m{i}"), days: 1 }).collect()).contains("at most"));
        assert!(bad(&|c| c.weekdays = vec!["".into()]).contains("cannot be empty"));
        assert!(bad(&|c| c.eras[1].id = "ta".into()).contains("share the id"));
        assert!(bad(&|c| c.eras[1].name = "third age".into()).contains("Two eras"));
        assert!(bad(&|c| c.eras[0].offset = MAX_YEAR + 1).contains("too large"));
        assert!(bad(&|c| c.eras[0].id = "a b".into()).contains("invalid id"));
        assert!(bad(&|c| c.months[0].name = "x\u{0}y".into()).contains("invalid characters"));
        // Blank era ids are allowed (the caller assigns them).
        let mut c = middle();
        c.eras[0].id = String::new();
        assert!(validate_calendar(&c).is_ok());
    }

    #[test]
    fn date_validation() {
        let c = middle();
        assert!(validate_date(&c, &Date::year(5)).is_ok());
        assert!(validate_date(&c, &Date::year(-40)).is_ok(), "no era: any absolute year");
        assert!(validate_date(&c, &d(Some("ta"), 3019, Some(2), Some(20))).is_ok());
        assert!(validate_date(&c, &d(Some("ta"), 3019, Some(2), Some(21))).unwrap_err().contains("Mirrel has 20 days"));
        assert!(validate_date(&c, &d(None, 1, Some(4), None)).unwrap_err().contains("3 months"));
        assert!(validate_date(&c, &d(None, 1, Some(0), None)).is_err());
        assert!(validate_date(&c, &d(None, 1, None, Some(3))).unwrap_err().contains("needs a month"));
        assert!(validate_date(&c, &d(None, 1, Some(1), Some(0))).is_err());
        assert!(validate_date(&c, &d(Some("zz"), 1, None, None)).unwrap_err().contains("era"));
        assert!(validate_date(&c, &d(Some("ta"), 0, None, None)).unwrap_err().contains("start at 1"));
        assert!(validate_date(&c, &Date::year(MAX_YEAR + 1)).is_err());
        assert!(validate_date(&c, &Date::year(i64::MIN)).is_err(), "no overflow on abs()");
    }

    #[test]
    fn eras_share_one_year_line() {
        let c = middle();
        assert_eq!(absolute_year(&c, &d(Some("ta"), 3021, None, None)), 3021);
        assert_eq!(absolute_year(&c, &d(Some("fa"), 1, None, None)), 3021);
        assert_eq!(absolute_year(&c, &d(Some("pre"), 1, None, None)), 0);
        assert_eq!(absolute_year(&c, &d(Some("pre"), 11, None, None)), -10);
        assert_eq!(compare(&c, &d(Some("ta"), 3021, None, None), &d(Some("fa"), 1, None, None)), Ordering::Equal);
        assert_eq!(compare(&c, &d(Some("pre"), 500, None, None), &d(Some("ta"), 1, None, None)), Ordering::Less);
        assert_eq!(compare(&c, &d(Some("fa"), 2, None, None), &d(Some("ta"), 3500, None, None)), Ordering::Less, "FA 2 = 3022 < 3500");
    }

    #[test]
    fn comparison_with_partial_dates() {
        let c = middle();
        let y = |y| Date::year(y);
        let ym = |y, m| d(None, y, Some(m), None);
        let ymd = |y, m, dd| d(None, y, Some(m), Some(dd));
        assert_eq!(compare(&c, &y(5), &y(6)), Ordering::Less);
        assert_eq!(compare(&c, &ymd(5, 1, 1), &y(5)), Ordering::Less, "exact first day precedes the whole year");
        assert_eq!(compare(&c, &y(5), &ymd(5, 2, 4)), Ordering::Less, "year-only starts at the year's start");
        assert_eq!(compare(&c, &ym(5, 2), &ymd(5, 2, 7)), Ordering::Less);
        assert_eq!(compare(&c, &ymd(5, 3, 10), &y(6)), Ordering::Less);
        assert_eq!(compare(&c, &ymd(5, 2, 7), &ymd(5, 2, 7)), Ordering::Equal);
        let mut v = vec![ymd(5, 3, 1), y(6), ym(5, 2), y(5), ymd(5, 1, 1), y(4)];
        v.sort_by(|a, b| compare(&c, a, b));
        assert_eq!(v, vec![y(4), ymd(5, 1, 1), y(5), ym(5, 2), ymd(5, 3, 1), y(6)]);
    }

    #[test]
    fn end_before_start_only_when_certain() {
        let c = middle();
        let ymd = |y, m, dd| d(None, y, Some(m), Some(dd));
        assert!(end_precedes_start(&c, &ymd(5, 2, 3), &ymd(5, 2, 2)));
        assert!(!end_precedes_start(&c, &ymd(5, 2, 3), &ymd(5, 2, 3)));
        assert!(!end_precedes_start(&c, &ymd(5, 2, 3), &Date::year(5)), "the year may include a later day");
        assert!(end_precedes_start(&c, &ymd(6, 1, 1), &Date::year(5)));
        assert!(!end_precedes_start(&c, &Date::year(5), &ymd(5, 1, 1)));
        // Across eras: Fourth Age 1 is absolute year 3021, before Third Age 3025.
        assert!(end_precedes_start(&c, &d(Some("ta"), 3025, None, None), &d(Some("fa"), 1, None, None)));
        assert!(!end_precedes_start(&c, &d(Some("ta"), 3025, None, None), &d(Some("fa"), 6, None, None)));
        assert!(end_precedes_start(&c, &d(Some("fa"), 6, None, None), &d(Some("ta"), 3025, None, None)));
    }

    #[test]
    fn formatting() {
        let c = middle();
        assert_eq!(format_date(&c, &d(Some("ta"), 3019, Some(2), Some(3))), "3 Mirrel 3019 Third Age");
        assert_eq!(format_date(&c, &d(Some("ta"), 3019, Some(2), None)), "Mirrel 3019 Third Age");
        assert_eq!(format_date(&c, &d(Some("ta"), 3019, None, None)), "3019 Third Age");
        assert_eq!(format_date(&c, &Date::year(-4)), "-4");
        assert_eq!(format_year(&c, &d(Some("ta"), 3019, Some(2), Some(3))), "3019 Third Age");
        assert_eq!(format_date(&c, &d(Some("gone"), 1, Some(9), None)), "month 9 1 gone", "stale references still print something");
        assert_eq!(format_range(&c, &Date::year(1), Some(&Date::year(3))), "1 to 3");
        assert_eq!(format_range(&c, &Date::year(1), Some(&Date::year(1))), "1");
        assert_eq!(format_range(&c, &Date::year(1), None), "1");
        assert_eq!(format_date(&gregorian_like(), &d(Some("bce"), 44, Some(3), Some(15))), "15 March 44 BCE");
    }

    #[test]
    fn ages() {
        let c = middle();
        let ymd = |y, m, dd| d(None, y, Some(m), Some(dd));
        // Exact: birthday not yet reached, then reached.
        let born = ymd(100, 2, 5);
        assert_eq!(age_at(&c, &born, None, &ymd(130, 2, 4)), Age { min: 29, max: 29, status: AgeStatus::Alive });
        assert_eq!(age_at(&c, &born, None, &ymd(130, 2, 5)), Age { min: 30, max: 30, status: AgeStatus::Alive });
        assert_eq!(age_at(&c, &born, None, &ymd(100, 2, 5)).min, 0);
        // Year-only birth widens the range; never a single guessed number.
        let a = age_at(&c, &Date::year(100), None, &ymd(130, 2, 5));
        assert_eq!((a.min, a.max), (29, 30));
        assert_eq!(age_text(&a), "29 or 30");
        // Year-only both ends.
        let a = age_at(&c, &Date::year(100), None, &Date::year(130));
        assert_eq!((a.min, a.max), (29, 30));
        // Same year-only year: could be 0 or (less than one year) 0.
        let a = age_at(&c, &Date::year(100), None, &Date::year(100));
        assert_eq!((a.min, a.max), (0, 0));
        // Before birth.
        let a = age_at(&c, &born, None, &ymd(99, 3, 10));
        assert_eq!(a.status, AgeStatus::BeforeBirth);
        assert_eq!(age_text(&a), "Not yet born");
        // After death: fixed at death. Dying on 100-2-4 aged 29 (day before the birthday).
        let a = age_at(&c, &ymd(70, 2, 5), Some(&ymd(100, 2, 4)), &ymd(500, 1, 1));
        assert_eq!(a, Age { min: 29, max: 29, status: AgeStatus::AfterDeath });
        // Alive at as-of date before death.
        let a = age_at(&c, &ymd(70, 2, 5), Some(&ymd(100, 2, 4)), &ymd(90, 2, 5));
        assert_eq!(a, Age { min: 20, max: 20, status: AgeStatus::Alive });
        // As-of overlaps the death year (imprecise): the range is capped by death, not extended past it.
        let a = age_at(&c, &ymd(70, 1, 1), Some(&ymd(100, 1, 10)), &Date::year(100));
        assert_eq!((a.min, a.max, a.status), (30, 30, AgeStatus::Alive));
        // Across eras: born Third Age 3000, as of Fourth Age 3 (= 3023).
        let a = age_at(&c, &d(Some("ta"), 3000, Some(1), Some(1)), None, &d(Some("fa"), 3, Some(1), Some(1)));
        assert_eq!((a.min, a.max), (23, 23));
        assert_eq!(age_text(&Age { min: 10, max: 14, status: AgeStatus::Alive }), "10 to 14");
    }
}
