//! World audit (lite), IDEA.md 4.9.3: local checks that each point back at the problem, with
//! findings the author can dismiss. The audit runs on demand and stores nothing except dismissals
//! (`audit_dismissals`); a dismissal is keyed by (world, check, subject) and survives every re-run
//! until restored. A finding whose subject disappears just stops being reported; its dismissal row
//! stays (harmless) until [`prune_dismissals`] is asked for.

pub mod checks;
pub mod names;

use crate::commands::knowledge;
use crate::db::{now, DbError, DbResult};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashSet;

pub const SEVERITY_WARNING: &str = "warning";
pub const SEVERITY_INFO: &str = "info";

/// Check ids with their display labels, in report order.
pub const CHECKS: &[(&str, &str)] = &[
    (checks::BROKEN_LINKS, "Broken wiki links"),
    (checks::DATE_ORDER, "Ranges that end before they start"),
    (checks::MISSING_ALT, "Images missing alt text"),
    (checks::ALIAS_COLLISION, "Alias collisions"),
    (checks::UNKNOWN_NAME, "Names that may need an entry"),
    (checks::UNMENTIONED_ENTRY, "Entries never mentioned"),
    (checks::ISOLATED_ENTRY, "Entries with no connections"),
    (checks::AMBIGUOUS_ALIASES, "Ambiguous aliases"),
    (checks::SYSTEM_NO_LIMITS, "Systems with no limits"),
    (checks::TIMELINE_ORDER, "Timeline dates out of order"),
    (checks::STATE_NO_MENTIONS, "Book states with no mentions"),
    (checks::KNOWLEDGE_BEFORE_FACT, "Knowledge before the fact existed"),
    (checks::KNOWLEDGE_BEFORE_REVEAL, "Knowledge before the reader's reveal"),
    (checks::KNOWLEDGE_CHAPTER_CLEARED, "Knowledge whose chapter was deleted"),
];

/// A chapter, for "where it occurs" lists. `count` is the occurrences in that chapter (0 when n/a).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ChapterRef {
    pub chapter_id: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub count: i64,
}

/// Where the UI should jump to show the problem.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// An entry's page (`/world?entry=ID`).
    Entry { entry_id: String },
    /// A `[[text]]` link written in `entry_id`'s body that resolves to nothing.
    WikiLink { entry_id: String, text: String },
    /// An image: the chapter that holds it, or the entry whose profile image it is.
    Asset { asset_id: String, entry_id: Option<String>, chapter_id: Option<String> },
    /// A recurring unknown name, with where it occurs (the UI offers "Create entry").
    NameCandidate { name: String, count: i64, chapters: Vec<ChapterRef> },
    /// The existing ambiguous-alias review.
    AmbiguousReview { count: i64 },
    /// An event on the timeline page.
    TimelineEvent { event_id: String },
    /// A fact on the story lens page (`/lens?mode=fact&fact=ID`).
    Fact { fact_id: String },
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Finding {
    pub check_id: String,
    /// Stable id or text the dismissal keys on.
    pub subject_key: String,
    /// `warning` or `info`.
    pub severity: String,
    pub title: String,
    pub message: String,
    pub target: Target,
    pub dismissed: bool,
}

pub(crate) fn finding(check_id: &str, subject_key: String, severity: &str, title: String, message: String, target: Target) -> Finding {
    Finding { check_id: check_id.to_string(), subject_key, severity: severity.to_string(), title, message, target, dismissed: false }
}

/// "Chapter 3. Title", or the title/kind for other chapter kinds (mirrors the UI's `chapterRefLabel`).
pub(crate) fn chapter_label(kind: &str, number_label: Option<&str>, title: &str) -> String {
    if kind == "chapter" {
        let head = format!("Chapter {}", number_label.unwrap_or(""));
        let head = head.trim();
        if title.is_empty() { head.to_string() } else { format!("{head}. {title}") }
    } else if title.is_empty() {
        kind.replace('_', " ")
    } else {
        title.to_string()
    }
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct CheckResult {
    pub check_id: String,
    pub label: String,
    /// Findings still to act on (not dismissed).
    pub count: i64,
    /// Dismissed findings of this check that still apply.
    pub dismissed_count: i64,
    /// Active findings; with `include_dismissed` the dismissed ones follow (flagged `dismissed`).
    pub findings: Vec<Finding>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct AuditReport {
    pub world_id: String,
    pub ran_at: String,
    /// Every check, in report order, even when it found nothing.
    pub checks: Vec<CheckResult>,
    pub total_count: i64,
    pub dismissed_count: i64,
    /// Dismissals whose subject no longer produces a finding (see [`prune_dismissals`]).
    pub stale_dismissal_count: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Dismissal {
    pub check_id: String,
    pub subject_key: String,
    pub dismissed_at: String,
}

fn require_world(conn: &Connection, world_id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if n == 0 { Err(DbError::NotFound(format!("world {world_id}"))) } else { Ok(()) }
}

fn run_check(conn: &Connection, check_id: &str, world_id: &str) -> DbResult<Vec<Finding>> {
    match check_id {
        checks::BROKEN_LINKS => checks::broken_links(conn, world_id),
        checks::DATE_ORDER => checks::date_order(conn, world_id),
        checks::MISSING_ALT => checks::missing_alt(conn, world_id),
        checks::ALIAS_COLLISION => checks::alias_collision(conn, world_id),
        checks::UNKNOWN_NAME => checks::unknown_name_candidate(conn, world_id),
        checks::UNMENTIONED_ENTRY => checks::unmentioned_entry(conn, world_id),
        checks::ISOLATED_ENTRY => checks::isolated_entry(conn, world_id),
        checks::AMBIGUOUS_ALIASES => checks::ambiguous_aliases(conn, world_id),
        checks::SYSTEM_NO_LIMITS => checks::system_no_limits(conn, world_id),
        checks::TIMELINE_ORDER => checks::timeline_order(conn, world_id),
        checks::STATE_NO_MENTIONS => checks::state_without_mentions(conn, world_id),
        checks::KNOWLEDGE_BEFORE_FACT => checks::knowledge_problems(conn, world_id, knowledge::PROBLEM_BEFORE_FACT),
        checks::KNOWLEDGE_BEFORE_REVEAL => checks::knowledge_problems(conn, world_id, knowledge::PROBLEM_BEFORE_REVEAL),
        checks::KNOWLEDGE_CHAPTER_CLEARED => checks::knowledge_problems(conn, world_id, knowledge::PROBLEM_CHAPTER_CLEARED),
        other => Err(DbError::Invalid(format!("unknown audit check '{other}'"))),
    }
}

/// Runs every check. Dismissed findings are left out (and only counted) unless `include_dismissed`,
/// in which case they follow the active ones with `dismissed: true`.
pub fn run_audit(conn: &Connection, world_id: &str, include_dismissed: bool) -> DbResult<AuditReport> {
    require_world(conn, world_id)?;
    let dismissed: HashSet<(String, String)> =
        list_dismissed(conn, world_id)?.into_iter().map(|d| (d.check_id, d.subject_key)).collect();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut results = Vec::new();
    let (mut total, mut total_dismissed) = (0, 0);
    for (id, label) in CHECKS {
        let all = run_check(conn, id, world_id)?;
        let (mut active, mut gone): (Vec<Finding>, Vec<Finding>) = (vec![], vec![]);
        for mut f in all {
            let key = (f.check_id.clone(), f.subject_key.clone());
            let is_dismissed = dismissed.contains(&key);
            seen.insert(key);
            f.dismissed = is_dismissed;
            if is_dismissed { gone.push(f) } else { active.push(f) }
        }
        let (count, dismissed_count) = (active.len() as i64, gone.len() as i64);
        total += count;
        total_dismissed += dismissed_count;
        if include_dismissed {
            active.extend(gone);
        }
        results.push(CheckResult { check_id: id.to_string(), label: label.to_string(), count, dismissed_count, findings: active });
    }
    let stale = dismissed.iter().filter(|k| !seen.contains(*k)).count() as i64;
    Ok(AuditReport {
        world_id: world_id.to_string(),
        ran_at: now(),
        checks: results,
        total_count: total,
        dismissed_count: total_dismissed,
        stale_dismissal_count: stale,
    })
}

/// Silences a finding. Dismissing twice keeps the first time. The subject need not currently exist.
pub fn dismiss_finding(conn: &Connection, world_id: &str, check_id: &str, subject_key: &str) -> DbResult<()> {
    require_world(conn, world_id)?;
    if !CHECKS.iter().any(|(id, _)| *id == check_id) {
        return Err(DbError::Invalid(format!("unknown audit check '{check_id}'")));
    }
    if subject_key.trim().is_empty() {
        return Err(DbError::Invalid("A finding needs a subject to dismiss.".into()));
    }
    conn.execute(
        "INSERT OR IGNORE INTO audit_dismissals (world_id, check_id, subject_key, dismissed_at) VALUES (?1,?2,?3,?4)",
        params![world_id, check_id, subject_key, now()],
    )?;
    Ok(())
}

/// Un-dismisses a finding. A no-op when it was not dismissed.
pub fn restore_finding(conn: &Connection, world_id: &str, check_id: &str, subject_key: &str) -> DbResult<()> {
    conn.execute(
        "DELETE FROM audit_dismissals WHERE world_id=?1 AND check_id=?2 AND subject_key=?3",
        params![world_id, check_id, subject_key],
    )?;
    Ok(())
}

pub fn list_dismissed(conn: &Connection, world_id: &str) -> DbResult<Vec<Dismissal>> {
    let mut st = conn.prepare(
        "SELECT check_id, subject_key, dismissed_at FROM audit_dismissals WHERE world_id=?1 ORDER BY check_id, subject_key",
    )?;
    let rows = st.query_map([world_id], |r| Ok(Dismissal { check_id: r.get(0)?, subject_key: r.get(1)?, dismissed_at: r.get(2)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Deletes dismissals that no longer match any finding (the subject was fixed or deleted).
/// Only ever called on explicit request. Returns how many were removed.
pub fn prune_dismissals(conn: &Connection, world_id: &str) -> DbResult<i64> {
    let report = run_audit(conn, world_id, true)?;
    let live: HashSet<(String, String)> = report
        .checks
        .iter()
        .flat_map(|c| c.findings.iter().map(|f| (f.check_id.clone(), f.subject_key.clone())))
        .collect();
    let mut removed = 0;
    for d in list_dismissed(conn, world_id)? {
        if !live.contains(&(d.check_id.clone(), d.subject_key.clone())) {
            restore_finding(conn, world_id, &d.check_id, &d.subject_key)?;
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::assets::*;
    use crate::commands::chapters::*;
    use crate::commands::entries::*;
    use crate::commands::family::*;
    use crate::commands::glossary::*;
    use crate::commands::maps::*;
    use crate::commands::relationships::*;
    use crate::db::{new_id, open_in_memory};
    use serde_json::json;

    fn setup() -> (Connection, BookInfo) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b)
    }

    fn doc(text: &str) -> String {
        json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":text}]}]}).to_string()
    }

    fn chapter(conn: &Connection, b: &BookInfo, title: &str, text: &str) -> String {
        let ch = create_chapter(conn, &b.book_id, "chapter", None, title, None).unwrap();
        if !text.is_empty() {
            save_chapter_content(conn, &ch.id, &doc(text), 300).unwrap();
        }
        ch.id
    }

    fn entry(conn: &Connection, b: &BookInfo, t: &str, name: &str) -> String {
        create_entry(conn, &b.world_id, t, name).unwrap().summary.id
    }

    fn findings(conn: &Connection, b: &BookInfo, check: &str) -> Vec<Finding> {
        run_audit(conn, &b.world_id, false).unwrap().checks.into_iter().find(|c| c.check_id == check).unwrap().findings
    }

    fn keys(fs: &[Finding]) -> Vec<String> {
        fs.iter().map(|f| f.subject_key.clone()).collect()
    }

    fn asset(conn: &Connection, world: &str, alt: &str) -> String {
        let id = new_id();
        conn.execute(
            "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, width, height, alt_text, created_at)
             VALUES (?1,?2,?3,'pic.png','image/png',1,?1,10,10,?4,'t')",
            rusqlite::params![id, world, format!("assets/{id}.png"), alt],
        )
        .unwrap();
        id
    }

    #[test]
    fn state_without_mentions_is_info_and_skips_unwritten_books() {
        let (conn, b) = setup();
        let b2 = crate::commands::books::create_book(&conn, &b.world_id, "Two", None, None).unwrap();
        let a = entry(&conn, &b, "character", "Aria");
        let bram = entry(&conn, &b, "character", "Bram");
        chapter(&conn, &b, "One", "Aria walked in.");
        let st = |e: &str, bk: &str| crate::commands::book_states::upsert_book_state(&conn, e, bk, Some("cameo".into()), None, None).unwrap();
        st(&a, &b.book_id); // mentioned: fine
        st(&bram, &b.book_id); // book One has text, Bram is not in it
        st(&a, &b2.book_id); // book Two has no mentions at all: planned, not reported
        let f = findings(&conn, &b, checks::STATE_NO_MENTIONS);
        assert_eq!(keys(&f), [format!("{bram}:{}", b.book_id)]);
        assert_eq!(f[0].severity, SEVERITY_INFO);
        assert_eq!(f[0].target, Target::Entry { entry_id: bram });
    }

    #[test]
    fn knowledge_checks_report_before_fact_before_reveal_and_deleted_chapters() {
        use crate::commands::knowledge::{create_fact, create_knowledge, FactEdit, KnowledgeEdit};
        let (conn, b) = setup();
        let (c1, c2, c3) = (chapter(&conn, &b, "One", ""), chapter(&conn, &b, "Two", ""), chapter(&conn, &b, "Three", ""));
        let b2 = crate::commands::books::create_book(&conn, &b.world_id, "Two", None, None).unwrap();
        let d1 = create_chapter(&conn, &b2.book_id, "chapter", None, "Far", None).unwrap().id;
        let (aria, bram, cora) = (entry(&conn, &b, "character", "Aria"), entry(&conn, &b, "character", "Bram"), entry(&conn, &b, "character", "Cora"));
        let fact = create_fact(&conn, &b.world_id, FactEdit { text: "The queen lives".into(), is_true: true, from_chapter_id: Some(c2.clone()), reveal_chapter_id: Some(c3.clone()), ..Default::default() }).unwrap();
        let k = |who: &str, ch: Option<&str>| {
            create_knowledge(&conn, &fact.id, who, KnowledgeEdit { learned_chapter_id: ch.map(Into::into), stance: "knows".into(), how: None, notes: None }).unwrap().id
        };
        let early = k(&aria, Some(&c1)); // before existing and before reveal
        let secret = k(&bram, Some(&c2)); // exists, reader not yet told
        k(&cora, Some(&c3)); // at the reveal: fine
        let far_fact = create_fact(&conn, &b.world_id, FactEdit { text: "Far away".into(), is_true: true, ..Default::default() }).unwrap();
        let gone = create_knowledge(&conn, &far_fact.id, &cora, KnowledgeEdit { learned_chapter_id: Some(d1), stance: "knows".into(), how: None, notes: None }).unwrap().id;
        crate::commands::books::delete_book(&conn, &b2.book_id, true).unwrap();
        let before_fact = findings(&conn, &b, checks::KNOWLEDGE_BEFORE_FACT);
        assert_eq!(keys(&before_fact), [format!("knowledge:{early}")]);
        assert_eq!((before_fact[0].severity.as_str(), &before_fact[0].target), (SEVERITY_WARNING, &Target::Fact { fact_id: fact.id.clone() }));
        let before_reveal = findings(&conn, &b, checks::KNOWLEDGE_BEFORE_REVEAL);
        assert_eq!(keys(&before_reveal), [format!("knowledge:{early}"), format!("knowledge:{secret}")]);
        assert_eq!(before_reveal[0].severity, SEVERITY_INFO);
        let cleared = findings(&conn, &b, checks::KNOWLEDGE_CHAPTER_CLEARED);
        assert_eq!(keys(&cleared), [format!("knowledge:{gone}")]);
        assert_eq!(cleared[0].severity, SEVERITY_WARNING);
        dismiss_finding(&conn, &b.world_id, checks::KNOWLEDGE_BEFORE_REVEAL, &format!("knowledge:{secret}")).unwrap();
        assert_eq!(keys(&findings(&conn, &b, checks::KNOWLEDGE_BEFORE_REVEAL)), [format!("knowledge:{early}")]);
    }

    #[test]
    fn empty_world_reports_every_check_with_nothing() {
        let (conn, b) = setup();
        let r = run_audit(&conn, &b.world_id, false).unwrap();
        assert_eq!(r.checks.len(), CHECKS.len());
        assert!(r.checks.iter().all(|c| c.findings.is_empty() && c.count == 0));
        assert_eq!((r.total_count, r.dismissed_count, r.stale_dismissal_count), (0, 0, 0));
        assert!(run_audit(&conn, "nope", false).is_err());
    }

    #[test]
    fn broken_links_report_the_source_entry() {
        let (conn, b) = setup();
        let a = entry(&conn, &b, "character", "Aria");
        entry(&conn, &b, "place", "Tower");
        update_entry(&conn, &a, EntryUpdate { body: Some(doc("See [[Tower]] and [[Nowhere]].")), ..Default::default() }).unwrap();
        let f = findings(&conn, &b, "broken_links");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].subject_key, format!("{a}|Nowhere"));
        assert_eq!(f[0].target, Target::WikiLink { entry_id: a.clone(), text: "Nowhere".into() });
        assert_eq!(f[0].severity, "warning");
        // Creating the missing entry resolves it (links are rebuilt on save).
        create_entry(&conn, &b.world_id, "place", "Nowhere").unwrap();
        update_entry(&conn, &a, EntryUpdate { body: Some(doc("See [[Tower]] and [[Nowhere]].")), ..Default::default() }).unwrap();
        assert!(findings(&conn, &b, "broken_links").is_empty());
    }

    #[test]
    fn unmentioned_entries_skip_exempt_types_and_empty_manuscripts() {
        let (conn, b) = setup();
        let mira = entry(&conn, &b, "character", "Mira");
        let _ = entry(&conn, &b, "concept", "Honour");
        // No manuscript text yet: nothing to report.
        assert!(findings(&conn, &b, "unmentioned_entry").is_empty());
        let _ = chapter(&conn, &b, "One", "Brann walked alone.");
        let brann = entry(&conn, &b, "character", "Brann");
        // Entries created after the text was saved have no mentions until a rescan; rescan like the app does.
        crate::mentions::rescan_world(&conn, &b.world_id).unwrap();
        let f = findings(&conn, &b, "unmentioned_entry");
        assert_eq!(keys(&f), vec![mira.clone()], "concept exempt, Brann mentioned");
        assert_eq!(f[0].target, Target::Entry { entry_id: mira });
        assert!(!keys(&f).contains(&brann));
    }

    #[test]
    fn unknown_names_skip_known_entries_aliases_and_glossary_terms() {
        let (conn, b) = setup();
        let text = "We saw Zorba. We heard Zorba. We left Zorba. We found Karn. We fed Karn. We left Karn. \
                    We met Vex. We met Vex. We met Vex. We saw Aldous. We saw Aldous. We saw Aldous.";
        let c1 = chapter(&conn, &b, "One", text);
        entry(&conn, &b, "character", "Zorba");
        let karn = entry(&conn, &b, "character", "Someone");
        add_alias(&conn, &karn, "Karn", "nickname", false, false).unwrap();
        create_glossary_term(&conn, &b.world_id, GlossaryInput { term: "Vex".into(), definition: None, ignore_spellcheck: None, protect_from_autocorrect: None }).unwrap();
        let f = findings(&conn, &b, "unknown_name_candidate");
        assert_eq!(keys(&f), vec!["aldous"]);
        match &f[0].target {
            Target::NameCandidate { name, count, chapters } => {
                assert_eq!((name.as_str(), *count), ("Aldous", 3));
                assert_eq!(chapters.len(), 1);
                assert_eq!(chapters[0].chapter_id, c1);
            }
            t => panic!("{t:?}"),
        }
        // Creating the entry makes it vanish.
        entry(&conn, &b, "character", "Aldous");
        assert!(findings(&conn, &b, "unknown_name_candidate").is_empty());
    }

    #[test]
    fn alias_collisions_are_warnings_unless_every_alias_is_ambiguous() {
        let (conn, b) = setup();
        let a = entry(&conn, &b, "character", "Mara");
        let c = entry(&conn, &b, "character", "Marcus");
        let d = entry(&conn, &b, "faction", "Guard");
        let e = entry(&conn, &b, "faction", "Watch");
        add_alias(&conn, &a, "Red", "nickname", false, false).unwrap();
        add_alias(&conn, &c, "red", "nickname", false, false).unwrap(); // case-insensitive
        add_alias(&conn, &d, "Sentinel", "alias", false, true).unwrap();
        add_alias(&conn, &e, "Sentinel", "alias", false, true).unwrap();
        // The same text twice on one entry is not a collision.
        add_alias(&conn, &a, "Solo", "alias", false, false).unwrap();
        let f = findings(&conn, &b, "alias_collision");
        assert_eq!(keys(&f), vec!["red", "sentinel"]);
        assert_eq!(f[0].severity, "warning");
        assert_eq!(f[1].severity, "info");
        assert!(f[0].message.contains("Mara") && f[0].message.contains("Marcus"), "{}", f[0].message);
        assert!(matches!(&f[0].target, Target::Entry { entry_id } if *entry_id == a));
    }

    #[test]
    fn range_that_a_chapter_reorder_inverts_is_reported() {
        let (conn, b) = setup();
        let c1 = chapter(&conn, &b, "One", "");
        let c2 = chapter(&conn, &b, "Two", "");
        let c3 = chapter(&conn, &b, "Three", "");
        let x = entry(&conn, &b, "character", "X");
        let y = entry(&conn, &b, "character", "Y");
        let guild = entry(&conn, &b, "faction", "Guild");
        create_relationship(&conn, RelationshipInput {
            from_entry_id: x.clone(), to_entry_id: y.clone(), kind: "ally".into(), label: None, directional: false,
            description: None, start_chapter_id: Some(c1.clone()), end_chapter_id: Some(c2.clone()),
        })
        .unwrap();
        create_membership(&conn, MembershipInput {
            character_id: x.clone(), group_id: guild, role: None, rank: None, start_chapter_id: Some(c1.clone()),
            end_chapter_id: Some(c3.clone()), notes: None,
        })
        .unwrap();
        assert!(findings(&conn, &b, "date_order").is_empty());
        // Move chapter 2 to the front: the relationship (c1 -> c2) now ends before it starts.
        reorder_chapters(&conn, &b.book_id, &[c2.clone(), c1.clone(), c3.clone()]).unwrap();
        let f = findings(&conn, &b, "date_order");
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].subject_key.starts_with("relationships:"));
        assert!(f[0].message.contains("ends at") && f[0].message.contains("Two"), "{}", f[0].message);
        assert_eq!(f[0].target, Target::Entry { entry_id: x.clone() });
        // Putting it back clears the finding.
        reorder_chapters(&conn, &b.book_id, &[c1, c2, c3]).unwrap();
        assert!(findings(&conn, &b, "date_order").is_empty());
    }

    #[test]
    fn date_order_covers_memberships_partnerships_and_family_links() {
        let (conn, b) = setup();
        let c1 = chapter(&conn, &b, "One", "");
        let c2 = chapter(&conn, &b, "Two", "");
        let p = entry(&conn, &b, "character", "Parent");
        let k = entry(&conn, &b, "character", "Kid");
        let g = entry(&conn, &b, "faction", "Guild");
        let m = create_membership(&conn, MembershipInput { character_id: p.clone(), group_id: g, role: None, rank: None, start_chapter_id: None, end_chapter_id: None, notes: None }).unwrap();
        let pt = create_partnership(&conn, PartnershipInput { entry_a_id: p.clone(), entry_b_id: k.clone(), kind: None, start_chapter_id: None, end_chapter_id: None, end_reason: None, notes: None }).unwrap();
        let fl = create_family_link(&conn, FamilyLinkInput { parent_id: p.clone(), child_id: k.clone(), kind: None, child_order: None, start_chapter_id: None, end_chapter_id: None, notes: None }).unwrap();
        // Write invalid ranges directly, as an old database or restore could.
        conn.execute("UPDATE memberships SET start_chapter_id=?1, end_chapter_id=?2 WHERE id=?3", [&c2, &c1, &m.id]).unwrap();
        conn.execute("UPDATE partnerships SET start_chapter_id=?1, end_chapter_id=?2 WHERE id=?3", [&c2, &c1, &pt.id]).unwrap();
        conn.execute("UPDATE family_links SET start_chapter_id=?1, end_chapter_id=?2 WHERE id=?3", [&c2, &c1, &fl.id]).unwrap();
        let f = findings(&conn, &b, "date_order");
        let mut k2 = keys(&f);
        k2.sort();
        assert_eq!(k2, vec![format!("family_links:{}", fl.id), format!("memberships:{}", m.id), format!("partnerships:{}", pt.id)]);
        // Equal start and end, and open-ended ranges, are fine.
        conn.execute("UPDATE memberships SET start_chapter_id=?1, end_chapter_id=?1 WHERE id=?2", [&c2, &m.id]).unwrap();
        conn.execute("UPDATE partnerships SET start_chapter_id=?1, end_chapter_id=NULL WHERE id=?2", [&c2, &pt.id]).unwrap();
        assert_eq!(findings(&conn, &b, "date_order").len(), 1);
    }

    #[test]
    fn isolated_entries_ignore_anything_connected() {
        let (conn, b) = setup();
        let lone = entry(&conn, &b, "character", "Lone");
        let a = entry(&conn, &b, "character", "Aria");
        let bb = entry(&conn, &b, "character", "Bo");
        entry(&conn, &b, "place", "Linked");
        let linker = entry(&conn, &b, "place", "Linker");
        let region = entry(&conn, &b, "place", "Region");
        let town = entry(&conn, &b, "place", "Town");
        let pinned = entry(&conn, &b, "place", "Pinned");
        let povc = entry(&conn, &b, "character", "Pov");
        create_relationship(&conn, RelationshipInput {
            from_entry_id: a.clone(), to_entry_id: bb.clone(), kind: "ally".into(), label: None, directional: false,
            description: None, start_chapter_id: None, end_chapter_id: None,
        })
        .unwrap();
        update_entry(&conn, &linker, EntryUpdate { body: Some(doc("To [[Linked]].")), ..Default::default() }).unwrap();
        update_entry(&conn, &town, EntryUpdate { parent_id: Some(Some(region.clone())), ..Default::default() }).unwrap();
        let m = create_map(&conn, &b.world_id, MapInput { name: "M".into(), image_asset_id: None, parent_map_id: None, entry_id: None, scale_note: None }).unwrap();
        create_pin(&conn, &m.id, PinInput { label: "p".into(), x: 0.5, y: 0.5, icon: None, entry_id: Some(pinned.clone()) }).unwrap();
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "One", None).unwrap();
        update_chapter_breakdown(&conn, &ch.id, BreakdownUpdate { pov_entry_id: Some(Some(povc.clone())), ..Default::default() }).unwrap();
        let f = findings(&conn, &b, "isolated_entry");
        assert_eq!(keys(&f), vec![lone], "{f:?}");
    }

    #[test]
    fn a_sibling_link_counts_as_a_connection() {
        let (conn, b) = setup();
        let lone = entry(&conn, &b, "character", "Lone");
        let a = entry(&conn, &b, "character", "Ann");
        let s = entry(&conn, &b, "character", "Sib");
        create_sibling_link(&conn, SiblingLinkInput { entry_a_id: a, entry_b_id: s, kind: None, notes: None }).unwrap();
        let f = findings(&conn, &b, "isolated_entry");
        assert_eq!(keys(&f), vec![lone], "{f:?}");
    }

    #[test]
    fn systems_without_limits_are_warned_about() {
        let (conn, b) = setup();
        let bare = entry(&conn, &b, "system", "Bare");
        let empty = entry(&conn, &b, "system", "Empty");
        let done = entry(&conn, &b, "system", "Done");
        entry(&conn, &b, "concept", "Not a system");
        update_entry(&conn, &empty, EntryUpdate { fields: Some(serde_json::json!({"limits": []})), ..Default::default() }).unwrap();
        update_entry(&conn, &done, EntryUpdate { fields: Some(serde_json::json!({"limits": [{"text": "No iron"}]})), ..Default::default() }).unwrap();
        let f = findings(&conn, &b, "system_no_limits");
        assert_eq!(keys(&f), vec![bare, empty]);
        assert!(f.iter().all(|x| x.severity == "warning"));
    }

    #[test]
    fn missing_alt_covers_chapter_images_and_profile_images() {
        let (conn, b) = setup();
        let no_alt = asset(&conn, &b.world_id, "");
        let has_alt = asset(&conn, &b.world_id, "A castle");
        let prof_bad = asset(&conn, &b.world_id, "  ");
        let prof_ok = asset(&conn, &b.world_id, "Portrait");
        let content = json!({"type":"doc","content":[
            {"type":"image","attrs":{"assetId":no_alt,"alt":""}},
            {"type":"image","attrs":{"assetId":has_alt,"alt":""}},
            {"type":"image","attrs":{"assetId":"gone","alt":""}},
            {"type":"image","attrs":{"assetId":no_alt,"alt":"described inline"}}
        ]})
        .to_string();
        let ch = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "One", None).unwrap();
        save_chapter_content(&conn, &ch.id, &content, 300).unwrap();
        let a = entry(&conn, &b, "character", "Aria");
        let z = entry(&conn, &b, "character", "Zed");
        update_entry(&conn, &a, EntryUpdate { profile_asset_id: Some(Some(prof_bad.clone())), ..Default::default() }).unwrap();
        update_entry(&conn, &z, EntryUpdate { profile_asset_id: Some(Some(prof_ok)), ..Default::default() }).unwrap();
        let f = findings(&conn, &b, "missing_alt");
        let mut k = keys(&f);
        k.sort();
        let mut want = vec![
            format!("chapter:{}:{}:missing_alt", ch.id, no_alt),
            format!("chapter:{}:gone:missing_asset", ch.id),
            format!("profile:{a}"),
        ];
        want.sort();
        assert_eq!(k, want, "{f:?}");
        let profile = f.iter().find(|x| x.subject_key.starts_with("profile:")).unwrap();
        assert_eq!(profile.target, Target::Asset { asset_id: prof_bad, entry_id: Some(a), chapter_id: None });
        let chap = f.iter().find(|x| x.subject_key.ends_with(":missing_alt") && x.subject_key.starts_with("chapter:")).unwrap();
        assert_eq!(chap.target, Target::Asset { asset_id: no_alt.clone(), entry_id: None, chapter_id: Some(ch.id.clone()) });
        // Adding alt text clears the asset finding.
        update_asset_alt(&conn, &no_alt, "A road").unwrap();
        assert_eq!(findings(&conn, &b, "missing_alt").len(), 2);
    }

    #[test]
    fn ambiguous_aliases_surface_as_one_info_finding() {
        let (conn, b) = setup();
        let a = entry(&conn, &b, "character", "Ann");
        let c = entry(&conn, &b, "character", "Cat");
        add_alias(&conn, &a, "Doc", "nickname", false, true).unwrap();
        add_alias(&conn, &c, "Doc", "nickname", false, true).unwrap();
        assert!(findings(&conn, &b, "ambiguous_aliases").is_empty());
        chapter(&conn, &b, "One", "Doc came. Then Doc left.");
        let f = findings(&conn, &b, "ambiguous_aliases");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].severity, "info");
        assert_eq!(f[0].target, Target::AmbiguousReview { count: 1 });
    }

    #[test]
    fn dismissals_persist_across_runs_and_can_be_restored() {
        let (conn, b) = setup();
        let lone = entry(&conn, &b, "character", "Lone");
        let other = entry(&conn, &b, "character", "Other");
        assert_eq!(findings(&conn, &b, "isolated_entry").len(), 2);
        dismiss_finding(&conn, &b.world_id, "isolated_entry", &lone).unwrap();
        dismiss_finding(&conn, &b.world_id, "isolated_entry", &lone).unwrap(); // idempotent
        for _ in 0..2 {
            let r = run_audit(&conn, &b.world_id, false).unwrap();
            let c = r.checks.iter().find(|c| c.check_id == "isolated_entry").unwrap();
            assert_eq!(keys(&c.findings), vec![other.clone()]);
            assert_eq!((c.count, c.dismissed_count), (1, 1));
            assert_eq!((r.total_count, r.dismissed_count), (1, 1));
        }
        let r = run_audit(&conn, &b.world_id, true).unwrap();
        let c = r.checks.iter().find(|c| c.check_id == "isolated_entry").unwrap();
        assert_eq!(c.findings.len(), 2);
        assert_eq!(c.count, 1);
        assert_eq!(c.findings.iter().filter(|f| f.dismissed).map(|f| f.subject_key.clone()).collect::<Vec<_>>(), vec![lone.clone()]);
        assert_eq!(list_dismissed(&conn, &b.world_id).unwrap().len(), 1);
        restore_finding(&conn, &b.world_id, "isolated_entry", &lone).unwrap();
        restore_finding(&conn, &b.world_id, "isolated_entry", &lone).unwrap(); // no-op
        assert_eq!(findings(&conn, &b, "isolated_entry").len(), 2);
        assert!(list_dismissed(&conn, &b.world_id).unwrap().is_empty());
        assert!(dismiss_finding(&conn, &b.world_id, "bogus", "x").is_err());
        assert!(dismiss_finding(&conn, &b.world_id, "isolated_entry", "  ").is_err());
        assert!(dismiss_finding(&conn, "nope", "isolated_entry", "x").is_err());
    }

    #[test]
    fn dismissal_of_a_vanished_subject_is_kept_until_pruned() {
        let (conn, b) = setup();
        let lone = entry(&conn, &b, "character", "Lone");
        dismiss_finding(&conn, &b.world_id, "isolated_entry", &lone).unwrap();
        delete_entry(&conn, &lone).unwrap();
        let r = run_audit(&conn, &b.world_id, true).unwrap();
        assert_eq!(r.total_count, 0);
        assert_eq!(r.stale_dismissal_count, 1);
        assert_eq!(list_dismissed(&conn, &b.world_id).unwrap().len(), 1, "never auto-deleted");
        // A still-live dismissal is not pruned.
        let keep = entry(&conn, &b, "character", "Keep");
        dismiss_finding(&conn, &b.world_id, "isolated_entry", &keep).unwrap();
        assert_eq!(prune_dismissals(&conn, &b.world_id).unwrap(), 1);
        let left = list_dismissed(&conn, &b.world_id).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].subject_key, keep);
    }

    #[test]
    fn dismissals_are_per_check() {
        let (conn, b) = setup();
        let lone = entry(&conn, &b, "character", "Lone");
        dismiss_finding(&conn, &b.world_id, "unmentioned_entry", &lone).unwrap();
        // A different check on the same subject is unaffected.
        assert_eq!(findings(&conn, &b, "isolated_entry").len(), 1);
    }

    #[test]
    fn chapter_labels_match_the_ui() {
        assert_eq!(chapter_label("chapter", Some("3"), "Ashes"), "Chapter 3. Ashes");
        assert_eq!(chapter_label("chapter", Some("3"), ""), "Chapter 3");
        assert_eq!(chapter_label("epilogue", None, ""), "epilogue");
        assert_eq!(chapter_label("prologue", None, "Before"), "Before");
    }
}
