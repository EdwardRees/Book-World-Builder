use super::scope::*;
use crate::db::open_in_memory;
use rusqlite::Connection;

fn is_search_table(name: &str) -> bool {
    name.starts_with("sqlite_") || matches!(name, "entries_fts" | "chapters_fts" | "facts_fts") || name.contains("_fts_")
}

fn all_tables(c: &Connection) -> Vec<String> {
    c.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .filter(|n| !is_search_table(n))
        .collect()
}

#[test]
fn every_table_is_classified() {
    let c = open_in_memory().unwrap();
    for t in all_tables(&c) {
        let owned = OWNED.iter().filter(|o| o.table == t).count();
        let local = LOCAL_ONLY.contains(&t.as_str());
        assert!(owned + usize::from(local) == 1, "table `{t}` must be in exactly one of OWNED or LOCAL_ONLY: add it to transfer/scope.rs");
    }
    for o in OWNED {
        assert!(all_tables(&c).iter().any(|t| t == o.table), "OWNED names a table that does not exist: {}", o.table);
    }
}

#[test]
fn every_where_clause_runs() {
    let c = open_in_memory().unwrap();
    for o in OWNED {
        let sql = format!("SELECT * FROM {} WHERE {}", o.table, o.world_where);
        let mut st = c.prepare(&sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
        st.query(["x"]).unwrap_or_else(|e| panic!("{sql}: {e}")).next().unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    for (table, wh) in BOOK_OWNED {
        let sql = format!("SELECT * FROM {table} WHERE {wh}");
        let mut st = c.prepare(&sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
        st.query(["x"]).unwrap_or_else(|e| panic!("{sql}: {e}")).next().unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

#[test]
fn world_sync_survives_deleting_its_world() {
    let c = open_in_memory().unwrap();
    c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','W','t','t')", []).unwrap();
    c.execute("INSERT INTO world_sync (for_world, for_book, fingerprint, synced_at, kind) VALUES ('w','','f','t','export')", []).unwrap();
    c.execute("DELETE FROM worlds WHERE id='w'", []).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM world_sync", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}
