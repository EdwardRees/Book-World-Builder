//! The browser build's byte-based twins of the commands that take file paths on the desktop (`WEB_BYTES` in
//! `commands/mod.rs`). A command that reads a file gets the file's bytes as `input` (and its name in the arguments);
//! a command that writes a file returns the built file's bytes in `Reply::bytes` and the usual result as JSON. The
//! browser does the picking and the downloading. The work itself is the same code the desktop commands run: they and
//! these differ only in where the bytes come from and go to.
//!
//! Compiled in every build so the logic is unit-tested natively; only the `web` build's `dispatch_bytes` calls it.

use crate::commands::{assets, book_states, family, Ctx};
use crate::db::DbError;
use crate::dispatch::{arg, into_json};
use rusqlite::Connection;
use serde_json::Value;

/// A command's answer: its JSON result plus, for exports, the file to download.
#[derive(Debug)]
pub struct Reply {
    pub json: Value,
    pub bytes: Vec<u8>,
}

fn with_conn<T>(ctx: &Ctx, f: impl FnOnce(&Connection) -> Result<T, DbError>) -> Result<T, String> {
    let conn = ctx.db.0.lock().map_err(|_| "database lock poisoned".to_string())?;
    f(&conn).map_err(|e| e.to_string())
}

/// The browser's data folder is empty: images live in the database (see `assets::blob_mode`).
fn no_dir() -> &'static std::path::Path {
    std::path::Path::new("")
}

/// Runs the byte-based command `name`; `None` when `name` has no byte-based twin (the caller then uses plain `dispatch`).
/// `input` is the picked file's bytes for the commands that read one.
pub fn call(ctx: &Ctx, name: &str, args: &Value, input: &[u8]) -> Option<Result<Reply, String>> {
    Some(match name {
        "preview_import_cmd" => preview_import(ctx, args, input),
        "import_asset_cmd" => import_asset(ctx, args, input),
        "export_docx_cmd" => export_book(ctx, args, "docx"),
        "export_odt_cmd" => export_book(ctx, args, "odt"),
        "export_epub_cmd" => export_book(ctx, args, "epub"),
        "export_wiki_site_cmd" => export_wiki(ctx, args),
        "export_bible_csv_cmd" => export_csv(args),
        "export_family_image_cmd" => export_family_image(args),
        "import_theme_file_cmd" => import_theme_file(ctx, args, input),
        "export_theme_file_cmd" => export_theme_file(ctx, args),
        "export_transfer_cmd" => export_transfer(ctx, args),
        "inspect_transfer_cmd" => inspect_transfer(ctx, input),
        "import_transfer_cmd" => import_transfer(ctx, args, input),
        _ => return None,
    })
}

/// A picked theme `.json` file: the same validation as pasted JSON; the theme is stored in the database.
fn import_theme_file(ctx: &Ctx, args: &Value, input: &[u8]) -> Result<Reply, String> {
    let file_name: String = arg(args, "name")?;
    if !file_name.to_lowercase().ends_with(".json") {
        return Err("Only .json theme files can be imported.".to_string());
    }
    let theme = with_conn(ctx, |c| crate::commands::themes::db_import_theme_bytes(c, input))?;
    Ok(Reply { json: into_json(Ok::<_, DbError>(theme))?, bytes: Vec::new() })
}

/// A world or book as the `.inkally-world` file to download; the JSON result says what it holds.
fn export_transfer(ctx: &Ctx, args: &Value) -> Result<Reply, String> {
    let scope: crate::transfer::collect::Scope = arg(args, "scope")?;
    let (manifest, bytes) = with_conn(ctx, |c| {
        let bytes = crate::transfer::file::export_bytes(c, no_dir(), &scope)?;
        Ok((crate::transfer::file::read_manifest(&bytes)?, bytes))
    })?;
    Ok(Reply { json: into_json(Ok::<_, DbError>(manifest))?, bytes })
}

/// A picked `.inkally-world` file compared with what is here (nothing is changed).
fn inspect_transfer(ctx: &Ctx, input: &[u8]) -> Result<Reply, String> {
    let preview = with_conn(ctx, |c| crate::transfer::preview::inspect_bytes(c, input))?;
    Ok(Reply { json: into_json(Ok::<_, DbError>(preview))?, bytes: Vec::new() })
}

/// Applies a picked file. The browser build keeps no safety backup here: the page offers to save a copy first.
fn import_transfer(ctx: &Ctx, args: &Value, input: &[u8]) -> Result<Reply, String> {
    let mode: crate::transfer::apply::ImportMode = arg(args, "mode")?;
    let report = with_conn(ctx, |c| crate::transfer::apply::apply_bytes(c, no_dir(), input, mode))?;
    Ok(Reply { json: into_json(Ok::<_, DbError>(report))?, bytes: Vec::new() })
}

/// A theme's JSON as the file to download.
fn export_theme_file(ctx: &Ctx, args: &Value) -> Result<Reply, String> {
    let id: String = arg(args, "id")?;
    let text = with_conn(ctx, |c| crate::commands::themes::db_get_theme_json(c, &id))?;
    Ok(Reply { json: Value::Null, bytes: text.into_bytes() })
}

fn preview_import(ctx: &Ctx, args: &Value, input: &[u8]) -> Result<Reply, String> {
    let world_id: String = arg(args, "world_id")?;
    let file_name: String = arg(args, "name")?;
    let mut preview = crate::import::preview_from_bytes(&file_name, input).map_err(|e| e.to_string())?;
    // Pictures go into the asset store now so the review (and the commit) refer to them by id, as on the desktop.
    with_conn(ctx, |c| crate::import::store::store_images(c, no_dir(), &world_id, &mut preview))?;
    Ok(Reply { json: into_json(Ok::<_, DbError>(preview))?, bytes: Vec::new() })
}

fn import_asset(ctx: &Ctx, args: &Value, input: &[u8]) -> Result<Reply, String> {
    let world_id: String = arg(args, "world_id")?;
    let file_name: String = arg(args, "name")?;
    let asset = with_conn(ctx, |c| assets::import_asset_bytes(c, no_dir(), &world_id, &file_name, input))?;
    Ok(Reply { json: into_json(Ok::<_, DbError>(asset))?, bytes: Vec::new() })
}

fn export_book(ctx: &Ctx, args: &Value, format: &str) -> Result<Reply, String> {
    let book_id: String = arg(args, "book_id")?;
    let (result, bytes) = with_conn(ctx, |c| match format {
        "docx" => crate::export::export_docx_to_memory(c, no_dir(), &book_id, &arg::<Option<crate::export::ExportOptions>>(args, "options").map_err(DbError::Invalid)?.unwrap_or_default()),
        "odt" => crate::export::export_odt_to_memory(c, no_dir(), &book_id, &arg::<Option<crate::export::ExportOptions>>(args, "options").map_err(DbError::Invalid)?.unwrap_or_default()),
        _ => crate::export::export_epub_to_memory(c, no_dir(), &book_id, &arg::<Option<crate::export::EpubOptions>>(args, "options").map_err(DbError::Invalid)?.unwrap_or_default()),
    })?;
    Ok(Reply { json: serde_json::to_value(result).map_err(|e| e.to_string())?, bytes: bytes.unwrap_or_default() })
}

fn export_wiki(ctx: &Ctx, args: &Value) -> Result<Reply, String> {
    let world_id: String = arg(args, "world_id")?;
    let options: crate::export::wiki_site::WikiSiteOptions = arg(args, "options")?;
    let (result, zip) = with_conn(ctx, |c| {
        let theme = crate::export::wiki_site::resolve_theme_in(c, no_dir(), &options.theme)?;
        let mut images = crate::export::DbImages::new(c, no_dir());
        crate::export::wiki_site::export_wiki_site_zip(c, &mut images, &world_id, &options, &theme)
    })?;
    Ok(Reply { json: serde_json::to_value(result).map_err(|e| e.to_string())?, bytes: zip })
}

fn export_csv(args: &Value) -> Result<Reply, String> {
    let header: Vec<String> = arg(args, "header")?;
    let rows: Vec<Vec<String>> = arg(args, "rows")?;
    let bytes = book_states::bible_csv_bytes(&header, &rows).map_err(|e| e.to_string())?;
    Ok(Reply { json: Value::from(bytes.len() as u64), bytes })
}

fn export_family_image(args: &Value) -> Result<Reply, String> {
    let format: String = arg(args, "format")?;
    let data: String = arg(args, "data")?;
    let bytes = family::family_image_bytes(&format, &data).map_err(|e| e.to_string())?;
    Ok(Reply { json: Value::from(bytes.len() as u64), bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{dispatch, AppDir, Db};
    use serde_json::json;
    use std::io::Read;

    pub const PNG: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, b'I',
        b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0xF8, 0xFF, 0xFF, 0x3F, 0, 5, 0xFE, 2, 0xFE, 0xA7, 0x35, 0x81, 0x84, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];

    fn ctx() -> Ctx {
        // What the browser build has: an empty app folder, so images live in the database.
        Ctx { db: Db(std::sync::Mutex::new(crate::db::open_in_memory().unwrap())), dir: AppDir(std::path::PathBuf::new()), speller: std::sync::Arc::new(crate::spell::Speller::new()) }
    }

    fn run(c: &Ctx, name: &str, args: Value, input: &[u8]) -> Reply {
        call(c, name, &args, input).expect("a byte-based command").unwrap()
    }

    fn ids(c: &Ctx) -> (String, String) {
        let b = dispatch(c, "get_book", &json!({})).unwrap();
        (b["world_id"].as_str().unwrap().to_string(), b["book_id"].as_str().unwrap().to_string())
    }

    fn add_chapter(c: &Ctx, book: &str, title: &str, text: &str) -> String {
        let ch = dispatch(c, "create_chapter_cmd", &json!({ "bookId": book, "kind": "chapter", "numberLabel": null, "title": title, "afterId": null })).unwrap();
        let id = ch["id"].as_str().unwrap().to_string();
        let doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }] });
        dispatch(c, "save_chapter_content_cmd", &json!({ "id": id, "content": doc.to_string() })).unwrap();
        id
    }

    fn zip_names(bytes: &[u8]) -> Vec<String> {
        let z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        z.file_names().filter_map(|n| n.ok()).map(|n| n.to_string()).collect()
    }

    #[test]
    fn plain_dispatch_still_refuses_the_path_based_commands() {
        let c = ctx();
        assert_eq!(dispatch(&c, "export_docx_cmd", &json!({})).unwrap_err(), crate::dispatch::UNAVAILABLE_ON_WEB);
        assert!(call(&c, "get_book", &json!({}), &[]).is_none(), "only the file commands have byte twins");
    }

    #[test]
    fn export_then_import_round_trips_docx_and_odt() {
        let c = ctx();
        let (world, book) = ids(&c);
        add_chapter(&c, &book, "The Gate", "Mira crossed the zephyrine river at dawn.");
        add_chapter(&c, &book, "The Road", "A second chapter about a long road.");
        for (cmd, ext, magic) in [("export_docx_cmd", "docx", &b"PK"[..]), ("export_odt_cmd", "odt", &b"PK"[..])] {
            let r = run(&c, cmd, json!({ "bookId": book, "options": {} }), &[]);
            assert_eq!(r.json["saved"], true, "{r:?}");
            assert!(r.bytes.starts_with(magic) && r.bytes.len() > 500);
            assert_eq!(r.json["bytes"].as_u64().unwrap(), r.bytes.len() as u64);
            assert!(r.json["path"].is_null(), "the page names the download, not Rust");
            assert!(zip_names(&r.bytes).iter().any(|n| n.contains("content") || n.contains("document")));
            let p = run(&c, "preview_import_cmd", json!({ "worldId": world, "name": format!("book.{ext}") }), &r.bytes);
            let titles: Vec<String> = p.json["chapters"].as_array().unwrap().iter().map(|ch| ch["title"].as_str().unwrap_or("").to_string()).collect();
            assert!(!titles.is_empty(), "{ext}: chapters proposed: {:?}", p.json);
            assert!(p.json["chapters"].to_string().contains("zephyrine"), "{ext}: text survives the round trip");
        }
    }

    #[test]
    fn epub_export_is_a_valid_epub_and_previews() {
        let c = ctx();
        let (_, book) = ids(&c);
        add_chapter(&c, &book, "The Gate", "Hello from the gate.");
        let r = run(&c, "export_epub_cmd", json!({ "bookId": book, "options": {} }), &[]);
        assert_eq!(r.json["saved"], true);
        assert!(r.bytes.starts_with(b"PK"));
        let names = zip_names(&r.bytes);
        assert!(names.iter().any(|n| n == "mimetype") && names.iter().any(|n| n.ends_with(".opf")));
        let preview = dispatch(&c, "epub_preview_cmd", &json!({ "bookId": book, "chapterIds": null })).unwrap();
        assert!(preview["pages"].to_string().contains("Hello from the gate"));
    }

    #[test]
    fn replace_in_chapters_dispatches_with_camel_case_args_and_snake_case_edits() {
        let c = ctx();
        let (_, book) = ids(&c);
        let ch = add_chapter(&c, &book, "R", "old words");
        let cur = dispatch(&c, "get_chapter_cmd", &json!({ "id": ch })).unwrap();
        let doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "new words here" }] }] });
        let r = dispatch(&c, "replace_in_chapters_cmd", &json!({ "bookId": book, "edits": [
            { "chapter_id": ch, "content": doc.to_string(), "expected_updated_at": cur["updated_at"] } ] })).unwrap();
        assert_eq!(r[0]["chapter_id"], json!(ch));
        assert_eq!(r[0]["word_count"], 3);
        let stale = dispatch(&c, "replace_in_chapters_cmd", &json!({ "bookId": book, "edits": [
            { "chapter_id": ch, "content": doc.to_string(), "expected_updated_at": "nope" } ] }));
        assert!(stale.is_err());
    }

    #[test]
    fn entry_order_commands_dispatch_with_camel_case_args() {
        let c = ctx();
        let (world, _) = ids(&c);
        let mut made = vec![];
        for n in ["Cara", "Abe", "Bea"] {
            let e = dispatch(&c, "create_entry_cmd", &json!({ "worldId": world, "entryType": "character", "name": n })).unwrap();
            made.push(e["id"].as_str().unwrap().to_string());
        }
        let r = dispatch(&c, "reorder_entries_cmd", &json!({ "worldId": world, "entryType": "character", "orderedIds": made })).unwrap();
        let names: Vec<&str> = r.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Cara", "Abe", "Bea"]);
        assert_eq!(r[0]["sort_order"], 1);
        let r = dispatch(&c, "clear_entry_order_cmd", &json!({ "worldId": world, "entryType": "character" })).unwrap();
        let names: Vec<&str> = r.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Abe", "Bea", "Cara"]);
        assert!(r[0]["sort_order"].is_null());
    }

    #[test]
    fn images_are_stored_in_the_database_displayed_exported_and_deleted() {
        let c = ctx();
        let (world, book) = ids(&c);
        let a = run(&c, "import_asset_cmd", json!({ "worldId": world, "name": "pic.png" }), PNG).json;
        let id = a["id"].as_str().unwrap().to_string();
        assert_eq!(a["mime_type"], "image/png");
        assert_eq!((a["width"].as_i64(), a["height"].as_i64()), (Some(1), Some(1)));
        // the same bytes again are the same asset
        assert_eq!(run(&c, "import_asset_cmd", json!({ "worldId": world, "name": "again.png" }), PNG).json["id"], a["id"]);
        // displayed
        let url = dispatch(&c, "asset_data_url_cmd", &json!({ "id": id })).unwrap();
        assert!(url.as_str().unwrap().starts_with("data:image/png;base64,iVBOR"));
        // bytes are in the table, not on disk
        let n: i64 = c.db.0.lock().unwrap().query_row("SELECT length(bytes) FROM asset_blobs WHERE asset_id=?1", [&id], |r| r.get(0)).unwrap();
        assert_eq!(n as usize, PNG.len());
        // the image shows up inside an exported docx
        dispatch(&c, "update_asset_alt_cmd", &json!({ "id": id, "alt": "A pixel" })).unwrap();
        let ch = add_chapter(&c, &book, "Pictures", "See the picture.");
        let doc = json!({ "type": "doc", "content": [{ "type": "image", "attrs": { "assetId": id, "alt": "A pixel" } }] });
        dispatch(&c, "save_chapter_content_cmd", &json!({ "id": ch, "content": doc.to_string() })).unwrap();
        let r = run(&c, "export_docx_cmd", json!({ "bookId": book, "options": {} }), &[]);
        assert_eq!(r.json["saved"], true, "{:?}", r.json);
        assert!(zip_names(&r.bytes).iter().any(|n| n.starts_with("word/media/")), "{:?}", zip_names(&r.bytes));
        // the whole database file carries the image (this is what a backup is)
        let mut conn = c.db.0.lock().unwrap();
        let file = conn.serialize(rusqlite::MAIN_DB).unwrap().to_vec();
        drop(conn);
        let copy = crate::db::connection_from_bytes(&file).unwrap();
        let kept: Vec<u8> = copy.query_row("SELECT bytes FROM asset_blobs WHERE asset_id=?1", [&id], |r| r.get(0)).unwrap();
        assert_eq!(kept, PNG);
        // deleting removes the bytes
        let rep = dispatch(&c, "delete_asset_cmd", &json!({ "id": id, "force": true })).unwrap();
        assert_eq!(rep["deleted"], true);
        let left: i64 = c.db.0.lock().unwrap().query_row("SELECT count(*) FROM asset_blobs", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_manuscript_with_a_picture_imports_the_picture_into_the_database() {
        let c = ctx();
        let (world, book) = ids(&c);
        let a = run(&c, "import_asset_cmd", json!({ "worldId": world, "name": "pic.png" }), PNG).json;
        let ch = add_chapter(&c, &book, "Pictures", "Words.");
        let doc = json!({ "type": "doc", "content": [{ "type": "image", "attrs": { "assetId": a["id"], "alt": "A pixel" } }] });
        dispatch(&c, "save_chapter_content_cmd", &json!({ "id": ch, "content": doc.to_string() })).unwrap();
        let file = run(&c, "export_docx_cmd", json!({ "bookId": book, "options": {} }), &[]).bytes;
        // a fresh book (as a new browser profile would have) importing that file gets the picture back
        let fresh = ctx();
        let (world2, _) = ids(&fresh);
        let p = run(&fresh, "preview_import_cmd", json!({ "worldId": world2, "name": "again.docx" }), &file).json;
        assert!(p["chapters"].to_string().contains("assetId"), "{p}");
        let stored: i64 = fresh.db.0.lock().unwrap().query_row("SELECT count(*) FROM asset_blobs", [], |r| r.get(0)).unwrap();
        assert_eq!(stored, 1);
    }

    #[test]
    fn a_non_image_is_refused_with_a_plain_message() {
        let c = ctx();
        let (world, _) = ids(&c);
        let err = call(&c, "import_asset_cmd", &json!({ "worldId": world, "name": "notes.txt" }), b"just text").unwrap().unwrap_err();
        assert!(err.contains("not a PNG, JPEG, GIF or WebP"), "{err}");
    }

    #[test]
    fn missing_alt_text_blocks_the_export_with_no_bytes() {
        let c = ctx();
        let (world, book) = ids(&c);
        let a = run(&c, "import_asset_cmd", json!({ "worldId": world, "name": "pic.png" }), PNG).json;
        let ch = add_chapter(&c, &book, "Pictures", "x");
        let doc = json!({ "type": "doc", "content": [{ "type": "image", "attrs": { "assetId": a["id"], "alt": "" } }] });
        dispatch(&c, "save_chapter_content_cmd", &json!({ "id": ch, "content": doc.to_string() })).unwrap();
        let r = run(&c, "export_epub_cmd", json!({ "bookId": book, "options": {} }), &[]);
        assert_eq!(r.json["saved"], false);
        assert!(r.bytes.is_empty() && !r.json["missing_alt"].as_array().unwrap().is_empty());
        let allowed = run(&c, "export_epub_cmd", json!({ "bookId": book, "options": { "allow_missing_alt": true } }), &[]);
        assert_eq!(allowed.json["saved"], true);
    }

    #[test]
    fn the_wiki_exports_as_one_zip_and_previews() {
        let c = ctx();
        let (world, _) = ids(&c);
        dispatch(&c, "create_entry_cmd", &json!({ "worldId": world, "entryType": "character", "name": "Mira Vance" })).unwrap();
        let opts = json!({ "horizon": { "kind": "everything" }, "theme": "light" });
        let r = run(&c, "export_wiki_site_cmd", json!({ "worldId": world, "options": opts }), &[]);
        assert_eq!(r.json["kind"], "zip");
        assert!(r.bytes.starts_with(b"PK"));
        let names = zip_names(&r.bytes);
        assert!(names.iter().any(|n| n == "index.html"), "{names:?}");
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&r.bytes)).unwrap();
        let mut s = String::new();
        z.by_name("index.html").unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains("<html"));
        let prev = dispatch(&c, "wiki_site_preview_cmd", &json!({ "worldId": world, "options": opts })).unwrap();
        assert!(prev["included"].as_u64().unwrap() >= 1, "{prev}");
    }

    #[test]
    fn csv_and_family_images_come_back_as_bytes() {
        let c = ctx();
        let csv = run(&c, "export_bible_csv_cmd", json!({ "header": ["Name", "Role"], "rows": [["Mira, the Brave", "=cmd"]] }), &[]);
        assert!(csv.bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(csv.bytes[3..].to_vec()).unwrap();
        assert_eq!(text, "Name,Role\r\n\"Mira, the Brave\",'=cmd\r\n");
        let svg = run(&c, "export_family_image_cmd", json!({ "format": "svg", "data": "<svg xmlns='http://www.w3.org/2000/svg'></svg>" }), &[]);
        assert!(svg.bytes.starts_with(b"<svg"));
        use base64::Engine;
        let png = run(&c, "export_family_image_cmd", json!({ "format": "png", "data": base64::engine::general_purpose::STANDARD.encode(PNG) }), &[]);
        assert_eq!(png.bytes, PNG);
        let bad = call(&c, "export_family_image_cmd", &json!({ "format": "png", "data": "AAAA" }), &[]).unwrap().unwrap_err();
        assert!(bad.contains("PNG"), "{bad}");
    }

    #[test]
    fn a_world_round_trips_through_the_byte_twins() {
        let c = ctx();
        let (world, hero) = {
            let conn = c.db.0.lock().unwrap();
            let b = crate::commands::books::create_standalone_book(&conn, "Book A", None, None).unwrap();
            let e = crate::commands::entries::create_entry(&conn, &b.world_id, "character", "Hero").unwrap();
            (b.world_id, e.summary.id)
        };
        let out = run(&c, "export_transfer_cmd", json!({ "scope": { "kind": "world", "world_id": world } }), &[]);
        assert_eq!(out.json["world_id"], world);
        assert!(!out.bytes.is_empty());
        let seen = run(&c, "inspect_transfer_cmd", json!({ "name": "w.inkally-world" }), &out.bytes);
        assert_eq!(seen.json["state"], "identical");
        c.db.0.lock().unwrap().execute("UPDATE entries SET name='Changed' WHERE id=?1", [&hero]).unwrap();
        let back = run(&c, "import_transfer_cmd", json!({ "mode": "replace", "name": "w.inkally-world" }), &out.bytes);
        assert_eq!(back.json["replaced"], true);
        let name: String = c.db.0.lock().unwrap().query_row("SELECT name FROM entries WHERE id=?1", [&hero], |r| r.get(0)).unwrap();
        assert_eq!(name, "Hero");
        assert!(call(&c, "import_transfer_cmd", &json!({ "mode": "copy" }), b"not a zip").unwrap().is_err());
    }

    #[test]
    fn themes_are_stored_in_the_database_and_move_as_json_files() {
        let c = ctx();
        let vars = json!({ "--bg": "#102030", "--fg": "#f0f0f0" });
        let t = dispatch(&c, "save_theme_cmd", &json!({ "id": null, "name": "Dusk", "variables": vars })).unwrap();
        assert_eq!(t["id"], "dusk");
        let list = dispatch(&c, "list_themes_cmd", &json!({})).unwrap();
        assert_eq!(list["themes"][0]["name"], "Dusk");
        assert_eq!(list["dir"], "");
        // export as a file, import it back (fresh id), reject a non-json name and bad content
        let out = run(&c, "export_theme_file_cmd", json!({ "id": "dusk" }), &[]);
        assert!(String::from_utf8(out.bytes.clone()).unwrap().contains("\"--bg\": \"#102030\""));
        let back = run(&c, "import_theme_file_cmd", json!({ "name": "dusk.json" }), &out.bytes);
        assert_eq!(back.json["id"], "dusk-2");
        assert!(call(&c, "import_theme_file_cmd", &json!({ "name": "dusk.txt" }), &out.bytes).unwrap().unwrap_err().contains(".json"));
        assert!(call(&c, "import_theme_file_cmd", &json!({ "name": "x.json" }), b"{}").unwrap().is_err());
        assert!(call(&c, "export_theme_file_cmd", &json!({ "id": "nope" }), &[]).unwrap().is_err());
        // the wiki export can use a custom theme (and refuses an unknown one)
        let theme = crate::export::wiki_site::resolve_theme_in(&c.db.0.lock().unwrap(), std::path::Path::new(""), "dusk").unwrap();
        assert_eq!(theme.variables["--bg"], "#102030");
        assert!(crate::export::wiki_site::resolve_theme_in(&c.db.0.lock().unwrap(), std::path::Path::new(""), "nope").is_err());
    }

    #[test]
    fn spell_check_uses_the_bundled_dictionary_and_added_words_are_kept_in_the_database() {
        let c = ctx();
        let (world, book) = ids(&c);
        let check = |c: &Ctx| dispatch(c, "spell_check_cmd", &json!({ "bookId": book, "words": ["house", "recieve", "Zhar'ok"] })).unwrap();
        let r = check(&c);
        assert_eq!(r["supported"], true);
        assert_eq!(r["misspelled"], json!(["recieve", "Zhar'ok"]));
        assert_eq!(dispatch(&c, "spell_suggest_cmd", &json!({ "bookId": book, "word": "recieve", "limit": 3 })).unwrap()[0], "receive");
        // "Add to dictionary" is a glossary term that is ignored by the spell-checker: a row in the database
        dispatch(&c, "create_glossary_term_cmd", &json!({ "worldId": world, "input": { "term": "Zhar'ok", "ignore_spellcheck": true, "protect_from_autocorrect": true } })).unwrap();
        assert_eq!(check(&c)["misspelled"], json!(["recieve"]));
    }

    #[test]
    fn print_html_is_built_in_the_browser_core() {
        let c = ctx();
        let (_, book) = ids(&c);
        add_chapter(&c, &book, "The Gate", "Hello from the printed gate.");
        let doc = dispatch(&c, "print_document_cmd", &json!({ "bookId": book, "options": { "chapter_ids": null, "toc": true, "page_numbers": true } })).unwrap();
        let html = doc["html"].as_str().unwrap();
        assert!(html.contains("<html") && html.contains("Hello from the printed gate.") && html.contains("@page"), "{html}");
        assert_eq!(doc["chapters"], 1);
    }

    #[test]
    fn bad_input_gets_a_plain_error() {
        let c = ctx();
        let (world, _) = ids(&c);
        let err = call(&c, "preview_import_cmd", &json!({ "worldId": world, "name": "x.pdf" }), b"%PDF").unwrap().unwrap_err();
        assert!(err.contains("Only .docx and .odt"), "{err}");
        let err = call(&c, "preview_import_cmd", &json!({ "worldId": world, "name": "x.docx" }), b"not a zip").unwrap().unwrap_err();
        assert!(!err.is_empty());
        assert!(call(&c, "preview_import_cmd", &json!({ "name": "x.docx" }), b"").unwrap().unwrap_err().contains("worldId"));
    }
}
