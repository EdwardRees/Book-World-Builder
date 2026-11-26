use crate::db::DbResult;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;

pub fn get_setting(conn: &Connection, key: &str) -> DbResult<Option<String>> {
    Ok(conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> DbResult<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn list_settings(conn: &Connection) -> DbResult<HashMap<String, String>> {
    let mut st = conn.prepare("SELECT key, value FROM settings")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    #[test]
    fn settings_upsert_and_list() {
        let c = open_in_memory().unwrap();
        assert_eq!(get_setting(&c, "tab_indent").unwrap(), None);
        set_setting(&c, "tab_indent", "false").unwrap();
        set_setting(&c, "spellcheck", "true").unwrap();
        set_setting(&c, "tab_indent", "true").unwrap();
        assert_eq!(get_setting(&c, "tab_indent").unwrap().as_deref(), Some("true"));
        let all = list_settings(&c).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all["spellcheck"], "true");
    }
}
