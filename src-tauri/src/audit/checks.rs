//! The individual world audit checks (IDEA.md 4.9.3). Each is a pure function over a connection and
//! a world id that returns findings; none of them writes. Dismissals are applied by the caller.

use super::names::{known_set, scan_candidates, ChapterText};
use super::{chapter_label, finding, Finding, Target, SEVERITY_INFO, SEVERITY_WARNING};
use crate::commands::assets::images_missing_alt;
use crate::commands::books::STORY_ORDER;
use crate::commands::entries::{collision_index, world_alias_rows};
use crate::commands::links;
use crate::commands::relationships::chapter_ranks;
use crate::db::DbResult;
use crate::mentions;
use rusqlite::Connection;
use std::collections::HashMap;

pub const BROKEN_LINKS: &str = "broken_links";
pub const UNMENTIONED_ENTRY: &str = "unmentioned_entry";
pub const UNKNOWN_NAME: &str = "unknown_name_candidate";
pub const ALIAS_COLLISION: &str = "alias_collision";
pub const DATE_ORDER: &str = "date_order";
pub const ISOLATED_ENTRY: &str = "isolated_entry";
pub const MISSING_ALT: &str = "missing_alt";
pub const AMBIGUOUS_ALIASES: &str = "ambiguous_aliases";
pub const SYSTEM_NO_LIMITS: &str = "system_no_limits";
pub const TIMELINE_ORDER: &str = "timeline_order";
pub const STATE_NO_MENTIONS: &str = "state_without_mentions";
pub const KNOWLEDGE_BEFORE_FACT: &str = "knowledge_before_fact";
pub const KNOWLEDGE_BEFORE_REVEAL: &str = "knowledge_before_reveal";
pub const KNOWLEDGE_CHAPTER_CLEARED: &str = "knowledge_chapter_cleared";

/// Entry types that are not expected to be named in the prose (ideas, rules, miscellany), so
/// `unmentioned_entry` does not report them.
pub const MENTION_EXEMPT_TYPES: &[&str] = &["concept", "system", "other"];

fn quote_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        _ => format!("{} and {}", names[..names.len() - 1].join(", "), names[names.len() - 1]),
    }
}

/// `[[wiki links]]` that resolve to nothing. Subject: `source_entry_id|target_text`.
pub fn broken_links(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    Ok(links::broken_links(conn, world_id)?
        .into_iter()
        .map(|b| {
            finding(
                BROKEN_LINKS,
                format!("{}|{}", b.source_id, b.target_text),
                SEVERITY_WARNING,
                format!("Broken link [[{}]]", b.target_text),
                format!("“{}” links to [[{}]], but no entry, alias or former name matches it.", b.source_name, b.target_text),
                Target::WikiLink { entry_id: b.source_id, text: b.target_text },
            )
        })
        .collect())
}

/// Entries with no row in the mentions index. Types in [`MENTION_EXEMPT_TYPES`] are skipped, and
/// nothing is reported while the manuscript has no text at all (everything would be noise).
/// Subject: the entry id.
pub fn unmentioned_entry(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let text_chapters: i64 = conn.query_row(
        "SELECT count(*) FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id=?1 AND trim(c.plain_text) <> ''",
        [world_id],
        |r| r.get(0),
    )?;
    if text_chapters == 0 {
        return Ok(vec![]);
    }
    let mut st = conn.prepare(
        "SELECT e.id, e.name, e.type FROM entries e WHERE e.world_id=?1
         AND NOT EXISTS (SELECT 1 FROM mentions m WHERE m.entry_id = e.id)
         ORDER BY e.name COLLATE NOCASE, e.id",
    )?;
    let rows = st
        .query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter(|(_, _, t)| !MENTION_EXEMPT_TYPES.contains(&t.as_str()))
        .map(|(id, name, t)| {
            finding(
                UNMENTIONED_ENTRY,
                id.clone(),
                SEVERITY_INFO,
                format!("{name} is never mentioned"),
                format!("The {t} “{name}” does not appear in the manuscript under its name or any alias."),
                Target::Entry { entry_id: id },
            )
        })
        .collect())
}

/// Recurring capitalized names with no entry, alias or glossary term (see [`super::names`]).
/// Subject: the normalized lowercase name.
pub fn unknown_name_candidate(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let mut st = conn.prepare(&format!(
        "SELECT c.id, c.kind, c.number_label, c.title, c.plain_text FROM chapters c
         JOIN books b ON b.id = c.book_id WHERE b.world_id=?1 ORDER BY {STORY_ORDER}"
    ))?;
    let chapters = st
        .query_map([world_id], |r| {
            Ok(ChapterText { chapter_id: r.get(0)?, kind: r.get(1)?, number_label: r.get(2)?, title: r.get(3)?, plain_text: r.get(4)? })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut names: Vec<String> = Vec::new();
    for a in mentions::load_aliases(conn, world_id)? {
        names.push(a.alias);
    }
    for sql in ["SELECT name FROM entries WHERE world_id=?1", "SELECT term FROM glossary_terms WHERE world_id=?1"] {
        let mut st = conn.prepare(sql)?;
        names.extend(st.query_map([world_id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?);
    }
    let known = known_set(names.iter().map(String::as_str));
    Ok(scan_candidates(&chapters, &known)
        .into_iter()
        .map(|c| {
            let n = c.chapters.len();
            finding(
                UNKNOWN_NAME,
                c.key,
                SEVERITY_INFO,
                format!("“{}” may need an entry", c.name),
                format!(
                    "“{}” appears {} times in {} {} but has no entry, alias or glossary term.",
                    c.name,
                    c.count,
                    n,
                    if n == 1 { "chapter" } else { "chapters" }
                ),
                Target::NameCandidate { name: c.name, count: c.count, chapters: c.chapters },
            )
        })
        .collect())
}

/// The same alias text (case-insensitive) on two or more entries. A collision where every colliding
/// alias is already marked ambiguous is deliberate and reported as info; any other is a warning.
/// Subject: the lowercased alias text.
pub fn alias_collision(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let rows = world_alias_rows(conn, world_id)?;
    let idx = collision_index(&rows);
    let mut keys: Vec<&String> = idx.keys().collect();
    keys.sort();
    let mut out = Vec::new();
    for key in keys {
        let group = &idx[key];
        let mut owners: Vec<(&str, &str)> = group.iter().map(|r| (r.entry_id.as_str(), r.entry_name.as_str())).collect();
        owners.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then(a.0.cmp(b.0)));
        owners.dedup_by(|a, b| a.0 == b.0);
        if owners.len() < 2 {
            continue;
        }
        let all_ambiguous = group.iter().all(|r| r.ambiguous);
        let names: Vec<String> = owners.iter().map(|(_, n)| format!("“{n}”")).collect();
        let shown = group[0].alias.trim();
        out.push(finding(
            ALIAS_COLLISION,
            key.clone(),
            if all_ambiguous { SEVERITY_INFO } else { SEVERITY_WARNING },
            format!("“{shown}” belongs to {} entries", owners.len()),
            if all_ambiguous {
                format!("“{shown}” is shared by {} and is marked ambiguous on each, so it is not counted for any of them.", quote_list(&names))
            } else {
                format!("“{shown}” is an alias of {}. Mentions of it count for each of them.", quote_list(&names))
            },
            Target::Entry { entry_id: owners[0].0.to_string() },
        ));
    }
    Ok(out)
}

struct Span {
    table: &'static str,
    id: String,
    entry_id: String,
    what: String,
    start: String,
    end: String,
}

/// Relationships, memberships, partnerships and family links whose end chapter comes before the
/// start chapter in story order. The write paths reject this, but a chapter reorder (or an old
/// database or restore) can invert a range. Subject: `table:id`.
pub fn date_order(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let ranks = chapter_ranks(conn, world_id)?;
    let mut labels: HashMap<String, String> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT c.id, c.kind, c.number_label, c.title FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id=?1")?;
        let rows = st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?)))?;
        for row in rows {
            let (id, kind, num, title) = row?;
            labels.insert(id, chapter_label(&kind, num.as_deref(), &title));
        }
    }
    let queries: [(&'static str, &str); 4] = [
        (
            "relationships",
            "SELECT r.id, r.from_entry_id, r.kind || ' between ' || f.name || ' and ' || t.name, r.start_chapter_id, r.end_chapter_id
             FROM relationships r JOIN entries f ON f.id = r.from_entry_id JOIN entries t ON t.id = r.to_entry_id
             WHERE r.world_id=?1 AND r.start_chapter_id IS NOT NULL AND r.end_chapter_id IS NOT NULL ORDER BY r.created_at, r.id",
        ),
        (
            "memberships",
            "SELECT m.id, m.character_id, 'Membership of ' || c.name || ' in ' || g.name, m.start_chapter_id, m.end_chapter_id
             FROM memberships m JOIN entries c ON c.id = m.character_id JOIN entries g ON g.id = m.group_id
             WHERE c.world_id=?1 AND m.start_chapter_id IS NOT NULL AND m.end_chapter_id IS NOT NULL ORDER BY m.id",
        ),
        (
            "partnerships",
            "SELECT p.id, p.entry_a_id, 'Partnership of ' || a.name || ' and ' || b.name, p.start_chapter_id, p.end_chapter_id
             FROM partnerships p JOIN entries a ON a.id = p.entry_a_id JOIN entries b ON b.id = p.entry_b_id
             WHERE a.world_id=?1 AND p.start_chapter_id IS NOT NULL AND p.end_chapter_id IS NOT NULL ORDER BY p.id",
        ),
        (
            "family_links",
            "SELECT l.id, l.parent_id, 'Family link from ' || p.name || ' to ' || c.name, l.start_chapter_id, l.end_chapter_id
             FROM family_links l JOIN entries p ON p.id = l.parent_id JOIN entries c ON c.id = l.child_id
             WHERE p.world_id=?1 AND l.start_chapter_id IS NOT NULL AND l.end_chapter_id IS NOT NULL ORDER BY l.id",
        ),
    ];
    let mut spans: Vec<Span> = Vec::new();
    for (table, sql) in queries {
        let mut st = conn.prepare(sql)?;
        let rows = st.query_map([world_id], |r| {
            Ok(Span { table, id: r.get(0)?, entry_id: r.get(1)?, what: r.get(2)?, start: r.get(3)?, end: r.get(4)? })
        })?;
        for row in rows {
            spans.push(row?);
        }
    }
    let mut out = Vec::new();
    for s in spans {
        let (Some(rs), Some(re)) = (ranks.get(&s.start), ranks.get(&s.end)) else { continue };
        if rs > re {
            let ls = labels.get(&s.start).cloned().unwrap_or_default();
            let le = labels.get(&s.end).cloned().unwrap_or_default();
            out.push(finding(
                DATE_ORDER,
                format!("{}:{}", s.table, s.id),
                SEVERITY_WARNING,
                "Ends before it starts".to_string(),
                format!("{} ends at {le}, which comes before it starts at {ls}.", s.what),
                Target::Entry { entry_id: s.entry_id },
            ));
        }
    }
    Ok(out)
}

/// Entries with no connection at all. A connection is any of: a relationship, membership, family
/// link, sibling link or partnership; a resolved `[[wiki link]]` in either direction (self-links ignored); a map
/// pin, region or path (or a map attached to the entry); a place parent or child; being a
/// chapter's POV or location. Tags and manuscript mentions do not count (mentions have their own
/// check). No entry type is exempt. Subject: the entry id.
pub fn isolated_entry(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let mut st = conn.prepare(
        "SELECT e.id, e.name, e.type FROM entries e WHERE e.world_id=?1
         AND e.parent_id IS NULL
         AND NOT EXISTS (SELECT 1 FROM entries c WHERE c.parent_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM relationships r WHERE r.from_entry_id = e.id OR r.to_entry_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM memberships m WHERE m.character_id = e.id OR m.group_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM family_links f WHERE f.parent_id = e.id OR f.child_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM partnerships p WHERE p.entry_a_id = e.id OR p.entry_b_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM sibling_links s WHERE s.entry_a_id = e.id OR s.entry_b_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM entry_links l WHERE
              (l.source_entry_id = e.id AND l.target_entry_id IS NOT NULL AND l.target_entry_id <> e.id)
              OR (l.target_entry_id = e.id AND l.source_entry_id <> e.id))
         AND NOT EXISTS (SELECT 1 FROM map_pins x WHERE x.entry_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM map_regions x WHERE x.entry_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM map_paths x WHERE x.entry_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM maps x WHERE x.entry_id = e.id)
         AND NOT EXISTS (SELECT 1 FROM chapters c WHERE c.pov_entry_id = e.id OR c.location_entry_id = e.id)
         ORDER BY e.name COLLATE NOCASE, e.id",
    )?;
    let rows = st
        .query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .map(|(id, name, t)| {
            finding(
                ISOLATED_ENTRY,
                id.clone(),
                SEVERITY_INFO,
                format!("{name} has no connections"),
                format!("The {t} “{name}” has no relationships, memberships, family, links, places or map markers."),
                Target::Entry { entry_id: id },
            )
        })
        .collect())
}

/// System entries with no items in their `limits` list (a rule with no limits is usually unfinished).
/// Subject: the entry id.
pub fn system_no_limits(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let mut st = conn.prepare("SELECT id, name, fields FROM entries WHERE world_id=?1 AND type='system' ORDER BY name COLLATE NOCASE, id")?;
    let rows = st
        .query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter(|(_, _, fields)| {
            let v: serde_json::Value = serde_json::from_str(fields).unwrap_or_default();
            !v.get("limits").and_then(|l| l.as_array()).is_some_and(|l| !l.is_empty())
        })
        .map(|(id, name, _)| {
            finding(
                SYSTEM_NO_LIMITS,
                id.clone(),
                SEVERITY_WARNING,
                format!("{name} has no limits listed"),
                format!("The system “{name}” has no limits. A rule that never stops tends to solve every plot problem; list what it cannot do."),
                Target::Entry { entry_id: id },
            )
        })
        .collect())
}

/// Images without alt text: inline chapter images (via `images_missing_alt`, including dangling
/// asset references) and entry profile images. Subjects: `chapter:<id>:<asset>:<reason>` and
/// `profile:<entry id>`.
pub fn missing_alt(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let mut out = Vec::new();
    let mut st = conn.prepare("SELECT id FROM books WHERE world_id=?1 ORDER BY series_order, created_at, id")?;
    let books = st.query_map([world_id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    for book in books {
        for m in images_missing_alt(conn, &book)? {
            let chapter = chapter_label(&m.chapter_kind, m.chapter_number_label.as_deref(), &m.chapter_title);
            let file = m.file_name.clone().unwrap_or_else(|| "an image".to_string());
            let (title, message) = if m.reason == "missing_asset" {
                (
                    format!("Image file missing in {chapter}"),
                    format!("{chapter} contains {} reference{} to an image that no longer exists.", m.count, if m.count == 1 { "" } else { "s" }),
                )
            } else {
                (
                    format!("{file} has no alt text"),
                    format!("{file} is used {} time{} in {chapter} without alt text.", m.count, if m.count == 1 { "" } else { "s" }),
                )
            };
            out.push(finding(
                MISSING_ALT,
                format!("chapter:{}:{}:{}", m.chapter_id, m.asset_id, m.reason),
                SEVERITY_WARNING,
                title,
                message,
                Target::Asset { asset_id: m.asset_id, entry_id: None, chapter_id: Some(m.chapter_id) },
            ));
        }
    }
    let mut st = conn.prepare(
        "SELECT e.id, e.name, a.id, a.file_name FROM entries e JOIN assets a ON a.id = e.profile_asset_id
         WHERE e.world_id=?1 AND trim(a.alt_text) = '' ORDER BY e.name COLLATE NOCASE, e.id",
    )?;
    let rows = st
        .query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (entry_id, name, asset_id, file) in rows {
        out.push(finding(
            MISSING_ALT,
            format!("profile:{entry_id}"),
            SEVERITY_WARNING,
            format!("Profile image of {name} has no alt text"),
            format!("The profile image {file} of “{name}” has no alt text."),
            Target::Asset { asset_id, entry_id: Some(entry_id), chapter_id: None },
        ));
    }
    Ok(out)
}

/// One info finding when ambiguous aliases occur in the text, linking to the existing review.
/// Subject: the constant `ambiguous_aliases` (one finding per world).
pub fn ambiguous_aliases(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let items = mentions::ambiguous_review_list(conn, world_id)?;
    if items.is_empty() {
        return Ok(vec![]);
    }
    let n = items.len() as i64;
    let total: i64 = items.iter().map(|i| i.total_count).sum();
    Ok(vec![finding(
        AMBIGUOUS_ALIASES,
        "ambiguous_aliases".to_string(),
        SEVERITY_INFO,
        format!("{n} ambiguous {} to review", if n == 1 { "alias" } else { "aliases" }),
        format!("{n} ambiguous alias{} occur{} {total} times in the manuscript and are not counted for any entry.", if n == 1 { "" } else { "es" }, if n == 1 { "s" } else { "" }),
        Target::AmbiguousReview { count: n },
    )])
}

/// Timeline events that end before they start and characters recorded as dying before they were born (only when
/// certain; overlapping imprecise dates are fine). Subjects: `event:<id>` and `life:<entry id>`.
pub fn timeline_order(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    Ok(crate::commands::timeline::order_problems(conn, world_id)?
        .into_iter()
        .map(|p| {
            let target = if p.is_event { Target::TimelineEvent { event_id: p.id } } else { Target::Entry { entry_id: p.id } };
            finding(TIMELINE_ORDER, p.subject, SEVERITY_WARNING, p.title, p.message, target)
        })
        .collect())
}

/// An entry with a recorded state for a book that has text (some mention in it) where the entry itself is never
/// mentioned. Info only: it may be deliberate ("mentioned only", an alias the scanner does not know). Books with
/// no mentions at all (not written yet) are skipped, since planning ahead is the point of a state. Subject:
/// `<entry id>:<book id>`.
pub fn state_without_mentions(conn: &Connection, world_id: &str) -> DbResult<Vec<Finding>> {
    let mut st = conn.prepare(
        "SELECT s.entry_id, s.book_id, e.name, b.title FROM entry_book_states s
         JOIN entries e ON e.id = s.entry_id JOIN books b ON b.id = s.book_id
         WHERE e.world_id=?1
           AND EXISTS (SELECT 1 FROM mentions m JOIN chapters c ON c.id = m.chapter_id WHERE c.book_id = s.book_id)
           AND NOT EXISTS (SELECT 1 FROM mentions m JOIN chapters c ON c.id = m.chapter_id WHERE c.book_id = s.book_id AND m.entry_id = s.entry_id)
         ORDER BY b.series_order, b.created_at, b.id, e.name COLLATE NOCASE, e.id",
    )?;
    let rows = st
        .query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .map(|(entry_id, book_id, name, book)| {
            finding(
                STATE_NO_MENTIONS,
                format!("{entry_id}:{book_id}"),
                SEVERITY_INFO,
                format!("{name} has a state in {book} but is never mentioned there"),
                format!("“{name}” has a role or summary recorded for “{book}”, but no chapter of that book mentions them. That is fine for someone only referred to indirectly; otherwise check the aliases."),
                Target::Entry { entry_id },
            )
        })
        .collect())
}

/// Story-lens consistency (`commands::knowledge::consistency_problems`), one check per kind. Subject:
/// `knowledge:<record id>`. A character learning a fact before it exists, or whose learned-at chapter was deleted,
/// is a warning; learning it before the reader does is usually the point of a secret, so it is info. A fact's text
/// is never put in a finding title beyond a short excerpt, and findings are shown only in the app.
pub fn knowledge_problems(conn: &Connection, world_id: &str, kind: &str) -> DbResult<Vec<Finding>> {
    let (check, severity) = match kind {
        crate::commands::knowledge::PROBLEM_BEFORE_FACT => (KNOWLEDGE_BEFORE_FACT, SEVERITY_WARNING),
        crate::commands::knowledge::PROBLEM_BEFORE_REVEAL => (KNOWLEDGE_BEFORE_REVEAL, SEVERITY_INFO),
        _ => (KNOWLEDGE_CHAPTER_CLEARED, SEVERITY_WARNING),
    };
    Ok(crate::commands::knowledge::consistency_problems(conn, world_id)?
        .into_iter()
        .filter(|p| p.kind == kind)
        .map(|p| {
            let excerpt: String = p.fact_text.chars().take(60).collect();
            let excerpt = if p.fact_text.chars().count() > 60 { format!("{excerpt}…") } else { excerpt };
            let (title, message) = match kind {
                crate::commands::knowledge::PROBLEM_BEFORE_FACT => (
                    format!("{} knows a fact before it existed", p.entry_name),
                    format!("“{}” is recorded as learned by {} at a chapter before the fact comes to exist. Fix the learned-at chapter or the fact's starting chapter.", excerpt, p.entry_name),
                ),
                crate::commands::knowledge::PROBLEM_BEFORE_REVEAL => (
                    format!("{} knows a fact before the reader does", p.entry_name),
                    format!("“{}” is recorded as learned by {} before the chapter where the reader learns it. That is normal for a secret; dismiss it if it is intended.", excerpt, p.entry_name),
                ),
                _ => (
                    format!("{}'s learned-at chapter was deleted", p.entry_name),
                    format!("The chapter where {} learned “{}” no longer exists (its book or chapter was deleted), so the record now reads as known from the start. Pick a chapter again.", p.entry_name, excerpt),
                ),
            };
            finding(check, format!("knowledge:{}", p.knowledge_id), severity, title, message, Target::Fact { fact_id: p.fact_id })
        })
        .collect())
}
