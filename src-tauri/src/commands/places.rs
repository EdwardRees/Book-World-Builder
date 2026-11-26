//! Place hierarchy queries (IDEA.md 4.9.2). Containment is `entries.parent_id`; only place-in-place
//! nesting is meaningful (enforced by `update_entry`), so every query here follows `place` parents only and
//! treats a place whose parent is something else (older data) as a root.
use super::relationships::{list_entry_relationships, EntryRelationship};
use crate::db::{DbError, DbResult};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// The deepest hierarchy any query walks (guards against bad data that loops).
const MAX_DEPTH: i64 = 100;

/// Relationship kinds reserved for places (see `relationships::SUGGESTED_KINDS`).
pub const KIND_RESIDENT: &str = "resident_of";
pub const KIND_RULER: &str = "ruler_of";
pub const KIND_BASED: &str = "based_in";

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PlaceRef {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub subtype: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PlaceChild {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub subtype: Option<String>,
    pub summary: Option<String>,
    /// How many places are directly inside this one.
    pub child_count: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PlaceTreeNode {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub subtype: Option<String>,
    pub summary: Option<String>,
    pub children: Vec<PlaceTreeNode>,
}

/// Someone or something tied to a place by a reserved relationship kind.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PlaceOccupant {
    pub entry_id: String,
    pub name: String,
    pub slug: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub relationship_id: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct PlaceConnections {
    /// `resident_of`: notable residents.
    pub residents: Vec<PlaceOccupant>,
    /// `ruler_of`: who rules the place (characters or factions).
    pub rulers: Vec<PlaceOccupant>,
    /// `based_in`: factions (or anyone) based here.
    pub based_here: Vec<PlaceOccupant>,
}

fn exists(conn: &Connection, id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM entries WHERE id=?1", [id], |r| r.get(0))?;
    if n == 0 { Err(DbError::NotFound(format!("entry {id}"))) } else { Ok(()) }
}

/// The chain of places from the outermost container down to the entry itself (last), by a recursive CTE.
/// The walk goes upward through `place` parents only and stops at the first non-place parent.
pub fn place_breadcrumb(conn: &Connection, entry_id: &str) -> DbResult<Vec<PlaceRef>> {
    exists(conn, entry_id)?;
    let mut stmt = conn.prepare(
        "WITH RECURSIVE up(id, parent_id, depth) AS (
             SELECT id, parent_id, 0 FROM entries WHERE id = ?1
             UNION ALL
             SELECT e.id, e.parent_id, up.depth + 1 FROM entries e JOIN up ON e.id = up.parent_id
             WHERE e.type = 'place' AND up.depth < ?2
         )
         SELECT e.id, e.name, e.slug, e.subtype FROM up JOIN entries e ON e.id = up.id ORDER BY up.depth DESC",
    )?;
    let rows = stmt.query_map(params![entry_id, MAX_DEPTH], |r| {
        Ok(PlaceRef { id: r.get(0)?, name: r.get(1)?, slug: r.get(2)?, subtype: r.get(3)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The places directly inside a place, A-Z.
pub fn place_children(conn: &Connection, entry_id: &str) -> DbResult<Vec<PlaceChild>> {
    exists(conn, entry_id)?;
    let mut stmt = conn.prepare(
        "SELECT c.id, c.name, c.slug, c.subtype, c.summary,
                (SELECT count(*) FROM entries g WHERE g.parent_id = c.id AND g.type = 'place')
         FROM entries c WHERE c.parent_id = ?1 AND c.type = 'place' ORDER BY c.name COLLATE NOCASE, c.id",
    )?;
    let rows = stmt.query_map([entry_id], |r| {
        Ok(PlaceChild { id: r.get(0)?, name: r.get(1)?, slug: r.get(2)?, subtype: r.get(3)?, summary: r.get(4)?, child_count: r.get(5)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Every place in the world, nested by `parent_id` and sorted A-Z at each level. A place whose parent is
/// missing or not a place is a root. Each place appears once, even if the data somehow loops.
pub fn place_tree(conn: &Connection, world_id: &str) -> DbResult<Vec<PlaceTreeNode>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, slug, subtype, summary, parent_id FROM entries WHERE world_id = ?1 AND type = 'place'
         ORDER BY name COLLATE NOCASE, id",
    )?;
    let rows = stmt
        .query_map([world_id], |r| {
            Ok((PlaceTreeNode { id: r.get(0)?, name: r.get(1)?, slug: r.get(2)?, subtype: r.get(3)?, summary: r.get(4)?, children: vec![] }, r.get::<_, Option<String>>(5)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let ids: HashSet<&str> = rows.iter().map(|(n, _)| n.id.as_str()).collect();
    let mut kids: HashMap<String, Vec<String>> = HashMap::new();
    let mut roots = Vec::new();
    for (n, parent) in &rows {
        match parent {
            Some(p) if ids.contains(p.as_str()) && *p != n.id => kids.entry(p.clone()).or_default().push(n.id.clone()),
            _ => roots.push(n.id.clone()),
        }
    }
    let mut by_id: HashMap<String, PlaceTreeNode> = rows.into_iter().map(|(n, _)| (n.id.clone(), n)).collect();
    fn build(id: &str, by_id: &mut HashMap<String, PlaceTreeNode>, kids: &HashMap<String, Vec<String>>, depth: i64) -> Option<PlaceTreeNode> {
        let mut node = by_id.remove(id)?; // removed on use: a place is placed at most once
        if depth < MAX_DEPTH {
            for k in kids.get(id).into_iter().flatten() {
                if let Some(c) = build(k, by_id, kids, depth + 1) {
                    node.children.push(c);
                }
            }
        }
        Some(node)
    }
    Ok(roots.iter().filter_map(|r| build(r, &mut by_id, &kids, 0)).collect())
}

/// Residents, rulers and based-here entries of a place, from relationships of kind `resident_of`,
/// `ruler_of` and `based_in`.
///
/// Direction: the author normally writes occupant -> place ("Mira resident_of Saltmarsh"), but the reverse
/// (place -> occupant) is accepted too, and so are non-directional links: the occupant is simply the other
/// end. The one exception is a place on the other end (a kingdom `ruler_of` a city): that only counts when
/// it points at this place, so a city doesn't list the kingdom that contains it as its resident.
pub fn place_connections(conn: &Connection, entry_id: &str) -> DbResult<PlaceConnections> {
    exists(conn, entry_id)?;
    let mut out = PlaceConnections::default();
    for r in list_entry_relationships(conn, entry_id)? {
        let list = match r.relationship.kind.as_str() {
            KIND_RESIDENT => &mut out.residents,
            KIND_RULER => &mut out.rulers,
            KIND_BASED => &mut out.based_here,
            _ => continue,
        };
        if r.other_type == "place" && r.outgoing && r.relationship.directional {
            continue;
        }
        if list.iter().any(|o| o.entry_id == r.other_entry_id) {
            continue;
        }
        list.push(occupant(conn, &r)?);
    }
    for l in [&mut out.residents, &mut out.rulers, &mut out.based_here] {
        l.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.entry_id.cmp(&b.entry_id)));
    }
    Ok(out)
}

fn occupant(conn: &Connection, r: &EntryRelationship) -> DbResult<PlaceOccupant> {
    let slug: String = conn.query_row("SELECT slug FROM entries WHERE id=?1", [&r.other_entry_id], |x| x.get(0))?;
    Ok(PlaceOccupant {
        entry_id: r.other_entry_id.clone(),
        name: r.other_name.clone(),
        slug,
        entry_type: r.other_type.clone(),
        relationship_id: r.relationship.id.clone(),
        label: r.relationship.label.clone(),
        description: r.relationship.description.clone(),
        start_chapter_id: r.relationship.start_chapter_id.clone(),
        end_chapter_id: r.relationship.end_chapter_id.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::commands::entries::*;
    use crate::commands::relationships::{create_relationship, RelationshipInput};
    use crate::db::open_in_memory;

    fn setup() -> (Connection, String) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b.world_id)
    }
    fn mk(c: &Connection, w: &str, ty: &str, name: &str, parent: Option<&str>) -> String {
        let id = create_entry(c, w, ty, name).unwrap().summary.id;
        if let Some(p) = parent {
            update_entry(c, &id, EntryUpdate { parent_id: Some(Some(p.into())), ..Default::default() }).unwrap();
        }
        id
    }
    fn names(v: &[PlaceRef]) -> Vec<&str> {
        v.iter().map(|p| p.name.as_str()).collect()
    }
    fn rel(c: &Connection, from: &str, to: &str, kind: &str, directional: bool) {
        create_relationship(
            c,
            RelationshipInput { from_entry_id: from.into(), to_entry_id: to.into(), kind: kind.into(), label: None, directional, description: None, start_chapter_id: None, end_chapter_id: None },
        )
        .unwrap();
    }

    #[test]
    fn a_place_can_only_be_inside_a_place() {
        let (c, w) = setup();
        let region = mk(&c, &w, "place", "Region", None);
        let city = mk(&c, &w, "place", "City", Some(&region));
        let person = mk(&c, &w, "character", "Mira", None);
        let faction = mk(&c, &w, "faction", "Guild", None);
        let set = |id: &str, p: &str| update_entry(&c, id, EntryUpdate { parent_id: Some(Some(p.into())), ..Default::default() });
        let e = set(&city, &person).unwrap_err().to_string();
        assert!(e.contains("only be inside another place"), "{e}");
        assert!(set(&city, &faction).is_err());
        assert_eq!(get_entry(&c, &city).unwrap().summary.parent_id.as_deref(), Some(region.as_str()));
        // other entry types keep their freedom (an item may sit under anything)
        let item = mk(&c, &w, "item", "Crown", None);
        assert!(set(&item, &city).is_ok());
        assert!(set(&item, &person).is_ok());
        // unrelated edits to a place that already has an odd parent (older data) still work
        c.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", params![person, city]).unwrap();
        update_entry(&c, &city, EntryUpdate { summary: Some(Some("A port.".into())), ..Default::default() }).unwrap();
        // the existing cycle rules still hold
        assert!(set(&region, &region).is_err());
        let sub = mk(&c, &w, "place", "Sub", Some(&region));
        assert!(set(&region, &sub).unwrap_err().to_string().contains("loop"));
    }

    #[test]
    fn breadcrumb_runs_root_to_entry_and_stops_at_non_places() {
        let (c, w) = setup();
        let cont = mk(&c, &w, "place", "Continent", None);
        let reg = mk(&c, &w, "place", "Region", Some(&cont));
        let city = mk(&c, &w, "place", "City", Some(&reg));
        assert_eq!(names(&place_breadcrumb(&c, &city).unwrap()), vec!["Continent", "Region", "City"]);
        assert_eq!(names(&place_breadcrumb(&c, &cont).unwrap()), vec!["Continent"]);
        assert!(matches!(place_breadcrumb(&c, "nope"), Err(DbError::NotFound(_))));
        // legacy data: a parent that isn't a place ends the chain
        let person = mk(&c, &w, "character", "Mira", None);
        c.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", params![person, cont]).unwrap();
        assert_eq!(names(&place_breadcrumb(&c, &city).unwrap()), vec!["Continent", "Region", "City"]);
        // a building under a city (non-place entry) still gets a place trail
        let item = mk(&c, &w, "item", "Crown", Some(&city));
        assert_eq!(names(&place_breadcrumb(&c, &item).unwrap()), vec!["Continent", "Region", "City", "Crown"]);
        let b = place_breadcrumb(&c, &city).unwrap();
        assert_eq!(b[2].slug, "city");
    }

    #[test]
    fn breadcrumb_terminates_on_looping_data() {
        let (c, w) = setup();
        let a = mk(&c, &w, "place", "A", None);
        let b = mk(&c, &w, "place", "B", Some(&a));
        c.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", params![b, a]).unwrap(); // bypasses the check
        let crumbs = place_breadcrumb(&c, &a).unwrap();
        assert!(!crumbs.is_empty() && crumbs.len() <= (MAX_DEPTH as usize) + 1);
        let tree = place_tree(&c, &w).unwrap();
        // both are in a loop so neither is a root: nothing is lost silently except the loop, which can't be drawn
        assert!(tree.len() <= 2);
    }

    #[test]
    fn children_are_places_only_sorted_with_counts() {
        let (c, w) = setup();
        let reg = mk(&c, &w, "place", "Region", None);
        let zed = mk(&c, &w, "place", "zed town", Some(&reg));
        let abe = mk(&c, &w, "place", "Abe City", Some(&reg));
        mk(&c, &w, "place", "Docks", Some(&abe));
        mk(&c, &w, "place", "Market", Some(&abe));
        let item = mk(&c, &w, "item", "Crown", None);
        update_entry(&c, &item, EntryUpdate { parent_id: Some(Some(reg.clone())), ..Default::default() }).unwrap();
        let kids = place_children(&c, &reg).unwrap();
        assert_eq!(kids.iter().map(|k| (k.name.as_str(), k.child_count)).collect::<Vec<_>>(), vec![("Abe City", 2), ("zed town", 0)]);
        assert_eq!(kids[0].slug, "abe-city");
        assert!(place_children(&c, &zed).unwrap().is_empty());
        assert!(place_children(&c, "nope").is_err());
    }

    #[test]
    fn tree_nests_every_place_once_and_roots_the_oddities() {
        let (c, w) = setup();
        let cont = mk(&c, &w, "place", "Continent", None);
        let reg_b = mk(&c, &w, "place", "Bravo", Some(&cont));
        let reg_a = mk(&c, &w, "place", "Alpha", Some(&cont));
        let city = mk(&c, &w, "place", "City", Some(&reg_a));
        let lone = mk(&c, &w, "place", "Island", None);
        let person = mk(&c, &w, "character", "Mira", None);
        let odd = mk(&c, &w, "place", "Odd", None);
        c.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", params![person, odd]).unwrap(); // parent isn't a place
        // other worlds' places never leak in
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','x','x')", []).unwrap();
        mk(&c, "w2", "place", "Elsewhere", None);
        let tree = place_tree(&c, &w).unwrap();
        assert_eq!(tree.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), vec!["Continent", "Island", "Odd"]);
        let cont_node = &tree[0];
        assert_eq!(cont_node.children.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), vec!["Alpha", "Bravo"]);
        assert_eq!(cont_node.children[0].children[0].id, city);
        assert!(tree[1].children.is_empty() && tree[1].id == lone && reg_b != reg_a);
        fn count(n: &PlaceTreeNode) -> usize { 1 + n.children.iter().map(count).sum::<usize>() }
        assert_eq!(tree.iter().map(count).sum::<usize>(), 6);
        // a place whose parent is later deleted becomes a root
        delete_entry(&c, &cont).unwrap();
        assert_eq!(place_tree(&c, &w).unwrap().len(), 4);
        assert!(place_tree(&c, "empty-world").unwrap().is_empty());
    }

    #[test]
    fn connections_accept_either_direction_and_group_by_kind() {
        let (c, w) = setup();
        let city = mk(&c, &w, "place", "Saltmarsh", None);
        let kingdom = mk(&c, &w, "place", "Kingdom", None);
        let mira = mk(&c, &w, "character", "Mira", None);
        let ben = mk(&c, &w, "character", "Ben", None);
        let queen = mk(&c, &w, "character", "Queen", None);
        let guild = mk(&c, &w, "faction", "Guild", None);
        let navy = mk(&c, &w, "faction", "Navy", None);
        let al = mk(&c, &w, "character", "al", None);
        rel(&c, &mira, &city, "resident_of", true); // the usual way
        rel(&c, &city, &ben, "resident_of", true); // place -> character: accepted
        rel(&c, &al, &city, "resident_of", false); // undirected: accepted
        rel(&c, &queen, &city, "ruler_of", true);
        rel(&c, &guild, &city, "based_in", true);
        rel(&c, &navy, &city, "based_in", true);
        rel(&c, &mira, &city, "friend", false); // other kinds ignored
        rel(&c, &kingdom, &city, "ruler_of", true); // place -> this place: counts
        rel(&c, &city, &kingdom, "based_in", true); // this place -> a place: not a based-here entry
        let got = place_connections(&c, &city).unwrap();
        let n = |v: &[PlaceOccupant]| v.iter().map(|o| o.name.clone()).collect::<Vec<_>>();
        assert_eq!(n(&got.residents), vec!["al", "Ben", "Mira"]);
        assert_eq!(n(&got.rulers), vec!["Kingdom", "Queen"]);
        assert_eq!(n(&got.based_here), vec!["Guild", "Navy"]);
        assert_eq!(got.residents[2].slug, "mira");
        assert_eq!(got.rulers[1].entry_type, "character");
        // from the kingdom's side: its rule over the city points outward (skipped); the city's based_in
        // points at the kingdom, so the city is listed as based there
        let k = place_connections(&c, &kingdom).unwrap();
        assert!(k.rulers.is_empty());
        assert_eq!(n(&k.based_here), vec!["Saltmarsh"]);
        assert!(place_connections(&c, "nope").is_err());
        // an unconnected place has empty lists
        let lone = mk(&c, &w, "place", "Nowhere", None);
        assert_eq!(place_connections(&c, &lone).unwrap(), PlaceConnections::default());
    }
}
