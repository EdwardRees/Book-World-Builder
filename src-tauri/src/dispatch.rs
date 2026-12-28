//! The command table. `wf_commands!` (used once, in `commands/mod.rs`) declares every command a single time and
//! generates, from that one declaration:
//!   - the plain function (`cmd_impl::<name>`), taking the shared state by reference,
//!   - the `#[tauri::command]` wrapper of the same name (desktop build only),
//!   - a row in `COMMAND_NAMES` and an arm in `dispatch_command`, the JSON entry point the web build uses.
//!
//! So adding a command is writing one ordinary function inside the macro invocation; the table cannot drift from
//! the functions. Shared state is recognised by the argument's name (`db`, `dir`, `speller`); every other argument
//! is read from the JSON object under its camelCase key, the way Tauri's `invoke` names them.

// On the desktop build only the tests use the JSON entry point; the web build uses all of it.
#![cfg_attr(feature = "desktop", allow(dead_code))]

use serde::de::DeserializeOwned;
use serde_json::Value;

/// A command's argument from the JSON object: camelCase key (what the frontend sends), snake_case as a fallback.
/// A missing key reads as `null`, so `Option` arguments are `None` and required ones fail with a clear message.
pub fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    let camel = snake_to_camel(name);
    let v = args.get(&camel).or_else(|| args.get(name)).cloned().unwrap_or(Value::Null);
    serde_json::from_value(v).map_err(|e| format!("Invalid argument `{camel}`: {e}"))
}

pub fn snake_to_camel(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut upper = false;
    for c in s.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

pub fn into_json<T: serde::Serialize, E: std::fmt::Display>(r: Result<T, E>) -> Result<Value, String> {
    let v = r.map_err(|e| e.to_string())?;
    serde_json::to_value(v).map_err(|e| e.to_string())
}

pub const UNAVAILABLE_ON_WEB: &str = "This isn't available in the web version yet.";

/// The type a context argument has in the plain function.
macro_rules! wf_impl_ty {
    (db, $t:ty) => { &$crate::commands::Db };
    (dir, $t:ty) => { &$crate::commands::AppDir };
    (speller, $t:ty) => { &::std::sync::Arc<$crate::spell::Speller> };
    ($o:ident, $t:ty) => { $t };
}

/// The type a context argument has in the Tauri wrapper.
#[cfg(feature = "desktop")]
macro_rules! wf_tauri_ty {
    (db, $t:ty) => { ::tauri::State<'_, $crate::commands::Db> };
    (dir, $t:ty) => { ::tauri::State<'_, $crate::commands::AppDir> };
    (speller, $t:ty) => { ::tauri::State<'_, ::std::sync::Arc<$crate::spell::Speller>> };
    ($o:ident, $t:ty) => { $t };
}

/// How the Tauri wrapper hands an argument on to the plain function.
#[cfg(feature = "desktop")]
macro_rules! wf_pass {
    (db, $a:ident) => { &*$a };
    (dir, $a:ident) => { &*$a };
    (speller, $a:ident) => { &*$a };
    ($o:ident, $a:ident) => { $a };
}

/// Where the JSON entry point gets an argument from.
macro_rules! wf_extract {
    (db, $ctx:ident, $args:ident, $t:ty) => { &$ctx.db };
    (dir, $ctx:ident, $args:ident, $t:ty) => { &$ctx.dir };
    (speller, $ctx:ident, $args:ident, $t:ty) => { &$ctx.speller };
    ($o:ident, $ctx:ident, $args:ident, $t:ty) => { $crate::dispatch::arg::<$t>($args, stringify!($o))? };
}

/// True for the arguments that mean the command reads or writes files on disk.
macro_rules! wf_is_os_arg {
    (path) => { true };
    (dest_path) => { true };
    (dir) => { true };
    ($o:ident) => { false };
}

/// True for the arguments that name a file: such a command cannot run as it is in the browser (see `WEB_BYTES`).
macro_rules! wf_is_file_arg {
    (path) => { true };
    (dest_path) => { true };
    ($o:ident) => { false };
}

macro_rules! wf_commands {
    ($(
        $(#[$m:meta])*
        pub fn $name:ident($($arg:ident : $ty:ty),* $(,)?) -> $ret:ty $body:block
    )*) => {
        /// The plain functions: no Tauri types, so every build can call them.
        #[allow(unused_imports)]
        mod cmd_impl {
            use super::*;
            $(
                $(#[$m])*
                pub fn $name($($arg: $crate::dispatch::wf_impl_ty!($arg, $ty)),*) -> $ret $body
            )*
        }

        $(
            #[cfg(feature = "desktop")]
            #[::tauri::command]
            pub fn $name($($arg: $crate::dispatch::wf_tauri_ty!($arg, $ty)),*) -> $ret {
                cmd_impl::$name($($crate::dispatch::wf_pass!($arg, $arg)),*)
            }
        )*

        /// Every command declared above, with whether it needs the operating system's files (so the web build
        /// answers it with an error for now).
        #[allow(dead_code)] // read by the tests
        pub const COMMAND_NAMES: &[(&str, bool)] = &[
            $( (stringify!($name), false $(|| $crate::dispatch::wf_is_os_arg!($arg))*) ),*
        ];

        /// `None` when `name` is not one of the commands above.
        #[allow(unused_variables)]
        #[cfg_attr(feature = "desktop", allow(dead_code))]
        fn dispatch_command(ctx: &Ctx, name: &str, args: &::serde_json::Value) -> Option<Result<::serde_json::Value, String>> {
            Some(match name {
                $(
                    stringify!($name) => {
                        if $crate::commands::WEB_UNSUPPORTED.contains(&stringify!($name)) || (false $(|| $crate::dispatch::wf_is_file_arg!($arg))*) {
                            Err($crate::dispatch::UNAVAILABLE_ON_WEB.to_string())
                        } else {
                            (|| -> Result<::serde_json::Value, String> {
                                $( let $arg = $crate::dispatch::wf_extract!($arg, ctx, args, $ty); )*
                                $crate::dispatch::into_json(cmd_impl::$name($($arg),*))
                            })()
                        }
                    }
                )*
                _ => return None,
            })
        }
    };
}

pub(crate) use wf_commands;
pub(crate) use wf_extract;
pub(crate) use wf_impl_ty;
pub(crate) use wf_is_file_arg;
pub(crate) use wf_is_os_arg;
#[cfg(feature = "desktop")]
pub(crate) use wf_pass;
#[cfg(feature = "desktop")]
pub(crate) use wf_tauri_ty;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{Ctx, DESKTOP_ONLY, COMMAND_NAMES, dispatch};
    use serde_json::json;

    fn ctx() -> Ctx {
        Ctx {
            db: crate::commands::Db(std::sync::Mutex::new(crate::db::open_in_memory().unwrap())),
            dir: crate::commands::AppDir(std::path::PathBuf::from("/nonexistent-inkally-web")),
            speller: std::sync::Arc::new(crate::spell::Speller::new()),
        }
    }

    #[test]
    fn snake_to_camel_matches_tauri() {
        assert_eq!(snake_to_camel("world_id"), "worldId");
        assert_eq!(snake_to_camel("as_of_chapter_id"), "asOfChapterId");
        assert_eq!(snake_to_camel("id"), "id");
    }

    /// Commands that exist only in the desktop build: the shared list, plus the lists of desktop-gated modules (so their
    /// names are never compiled into the web build).
    fn desktop_only() -> Vec<&'static str> {
        #[allow(unused_mut)]
        let mut v: Vec<&'static str> = DESKTOP_ONLY.to_vec();
        #[cfg(feature = "desktop")]
        v.extend(crate::local_ai::commands::COMMAND_NAMES);
        #[cfg(feature = "desktop")]
        v.extend(crate::extensions::commands::COMMAND_NAMES);
        v
    }

    /// The names inside `tauri::generate_handler![...]` in lib.rs.
    fn registered() -> Vec<String> {
        let src = include_str!("lib.rs");
        let start = src.find("generate_handler![").expect("generate_handler! in lib.rs") + "generate_handler![".len();
        let end = start + src[start..].find(']').unwrap();
        src[start..end]
            .split(',')
            .map(|s| s.trim().rsplit("::").next().unwrap().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    #[test]
    fn every_desktop_command_is_in_the_dispatch_table_or_on_the_desktop_only_list() {
        let table: Vec<&str> = COMMAND_NAMES.iter().map(|(n, _)| *n).collect();
        for name in registered() {
            assert!(table.contains(&name.as_str()) || desktop_only().contains(&name.as_str()), "{name} is registered with Tauri but is neither in the dispatch table nor DESKTOP_ONLY");
        }
    }

    #[test]
    fn every_dispatch_command_is_registered_with_tauri() {
        let reg = registered();
        for (n, _) in COMMAND_NAMES {
            assert!(reg.iter().any(|r| r == n), "{n} is in the dispatch table but not registered in lib.rs generate_handler!");
        }
        for n in desktop_only() {
            assert!(reg.iter().any(|r| r == n), "{n} is DESKTOP_ONLY but not registered");
        }
        let mut sorted: Vec<&str> = COMMAND_NAMES.iter().map(|(n, _)| *n).collect();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), COMMAND_NAMES.len(), "duplicate command names");
    }

    #[test]
    fn dispatch_answers_unknown_desktop_only_and_file_commands_with_clear_errors() {
        let c = ctx();
        assert!(dispatch(&c, "no_such_cmd", &json!({})).unwrap_err().contains("Unknown command"));
        assert!(dispatch(&c, "print_window_cmd", &json!({})).unwrap_err().contains("desktop app"));
        assert_eq!(dispatch(&c, "export_docx_cmd", &json!({})).unwrap_err(), UNAVAILABLE_ON_WEB);
        assert_eq!(dispatch(&c, "import_asset_cmd", &json!({})).unwrap_err(), UNAVAILABLE_ON_WEB);
        assert_eq!(dispatch(&c, "import_theme_file_cmd", &json!({})).unwrap_err(), UNAVAILABLE_ON_WEB);
        assert_eq!(dispatch(&c, "restore_backup_cmd", &json!({})).unwrap_err(), UNAVAILABLE_ON_WEB);
    }

    #[test]
    fn every_command_that_needs_files_has_a_web_answer() {
        use crate::commands::{WEB_BYTES, WEB_DIR_OK, WEB_UNSUPPORTED};
        let needs_os: Vec<&str> = COMMAND_NAMES.iter().filter(|(_, os)| *os).map(|(n, _)| *n).collect();
        assert_eq!(needs_os.len(), 26, "commands taking `dir`, `path` or `dest_path`");
        for n in &needs_os {
            let lists = [WEB_BYTES, WEB_DIR_OK, WEB_UNSUPPORTED].iter().filter(|l| l.contains(n)).count();
            assert_eq!(lists, 1, "{n} must be in exactly one of WEB_BYTES, WEB_DIR_OK, WEB_UNSUPPORTED");
        }
        for n in WEB_BYTES.iter().chain(WEB_DIR_OK).chain(WEB_UNSUPPORTED) {
            assert!(needs_os.contains(n), "{n} is listed for the web but does not take a file or the app folder");
        }
        // Every command with a path argument has a byte-based twin or is unsupported; none is silently dropped.
        for n in WEB_BYTES {
            assert!(crate::web_files::call(&ctx(), n, &json!({}), &[]).is_some(), "{n} has no byte-based twin in web_files");
        }
        // The directory-only commands really run with the browser's empty folder.
        let browser = Ctx { dir: crate::commands::AppDir(std::path::PathBuf::new()), ..ctx() };
        for n in WEB_DIR_OK {
            let r = dispatch(&browser, n, &json!({}));
            assert!(r.as_ref().err().is_none_or(|e| e.contains("Invalid argument")), "{n}: {r:?}");
        }
    }

    #[test]
    fn dispatch_runs_commands_with_camel_case_arguments() {
        let c = ctx();
        let book = dispatch(&c, "get_book", &json!({})).unwrap();
        let world_id = book["world_id"].as_str().expect("book has a world_id").to_string();
        let created = dispatch(&c, "create_book_cmd", &json!({ "worldId": world_id, "title": "Second", "subtitle": null })).unwrap();
        assert_eq!(created["title"], "Second");
        let books = dispatch(&c, "list_books_cmd", &json!({ "worldId": world_id })).unwrap();
        assert_eq!(books.as_array().unwrap().len(), 2);
        let err = dispatch(&c, "list_books_cmd", &json!({})).unwrap_err();
        assert!(err.contains("worldId"), "{err}");
    }

    #[test]
    fn dispatch_runs_the_series_commands() {
        let c = ctx();
        dispatch(&c, "get_book", &json!({})).unwrap(); // creates the default book
        let shelf = dispatch(&c, "list_shelf_cmd", &json!({})).unwrap();
        assert_eq!(shelf.as_array().unwrap().len(), 1);
        assert_eq!(shelf[0]["is_series"], false);
        let world_id = shelf[0]["world_id"].as_str().unwrap().to_string();
        let named = dispatch(&c, "name_series_cmd", &json!({ "worldId": world_id, "name": "The Saga" })).unwrap();
        assert_eq!(named["name"], "The Saga");
        assert_eq!(named["is_series"], true);
        let b = dispatch(&c, "create_standalone_book_cmd", &json!({ "title": "Solo", "subtitle": null, "author": null })).unwrap();
        assert_eq!(b["title"], "Solo");
        assert_eq!(dispatch(&c, "list_shelf_cmd", &json!({})).unwrap().as_array().unwrap().len(), 2);
        // desktop-only: the zip backup answers "not available" on the web
        assert_eq!(dispatch(&c, "safety_backup_cmd", &json!({})).unwrap_err(), UNAVAILABLE_ON_WEB);
        assert_eq!(dispatch(&c, "purge_orphan_assets_cmd", &json!({})).unwrap_err(), UNAVAILABLE_ON_WEB);
    }

    #[test]
    fn dispatch_previews_and_joins_a_book_into_a_series() {
        let c = ctx();
        let first = dispatch(&c, "get_book", &json!({})).unwrap();
        let world_id = first["world_id"].as_str().unwrap().to_string();
        let solo = dispatch(&c, "create_standalone_book_cmd", &json!({ "title": "Solo", "subtitle": null, "author": null })).unwrap();
        let solo_id = solo["book_id"].as_str().unwrap().to_string();
        let pv = dispatch(&c, "preview_join_cmd", &json!({ "bookId": solo_id, "targetWorldId": world_id })).unwrap();
        assert_eq!(pv["target_is_standalone"], true);
        assert_eq!(pv["matches"].as_array().unwrap().len(), 0);
        let choices = json!([{ "incoming_id": "x", "merge_into": null }, { "incoming_id": "y" }]);
        // the dry run: a valid join checks out and changes nothing; an invalid one is refused as the join would be
        let args = json!({ "bookId": solo_id, "targetWorldId": world_id, "choices": [], "newSeriesName": "The Saga" });
        assert_eq!(dispatch(&c, "check_join_cmd", &args).unwrap(), Value::Null);
        assert_eq!(dispatch(&c, "list_shelf_cmd", &json!({})).unwrap().as_array().unwrap().len(), 2, "nothing joined");
        let bad = json!({ "bookId": solo_id, "targetWorldId": world_id, "choices": choices, "newSeriesName": null });
        let err = dispatch(&c, "check_join_cmd", &bad).unwrap_err();
        assert!(!err.is_empty() && !err.contains("Invalid argument"), "{err}");
        let joined = dispatch(&c, "join_series_cmd", &json!({ "bookId": solo_id, "targetWorldId": world_id, "choices": [], "newSeriesName": "The Saga" })).unwrap();
        assert_eq!(joined["name"], "The Saga");
        assert_eq!(joined["is_series"], true);
        assert_eq!(joined["books"].as_array().unwrap().len(), 2);
        // choices deserialise from the TS shape (merge_into null or absent), then fail cleanly on an invalid join
        let err = dispatch(&c, "join_series_cmd", &json!({ "bookId": solo_id, "targetWorldId": world_id, "choices": choices, "newSeriesName": null })).unwrap_err();
        assert!(!err.is_empty() && !err.contains("Invalid argument"), "{err}");
        assert!(dispatch(&c, "preview_join_cmd", &json!({ "bookId": "nope", "targetWorldId": world_id })).is_err());
    }

    #[test]
    fn leave_series_is_a_web_command() {
        assert!(COMMAND_NAMES.contains(&("leave_series_cmd", false)), "leave_series_cmd takes no file or folder");
    }

    #[test]
    fn dispatch_leaves_a_series() {
        let c = ctx();
        let first = dispatch(&c, "get_book", &json!({})).unwrap();
        let world_id = first["world_id"].as_str().unwrap().to_string();
        let second = dispatch(&c, "create_book_cmd", &json!({ "worldId": world_id, "title": "Second", "subtitle": null })).unwrap();
        let second_id = second["book_id"].as_str().unwrap().to_string();
        let left = dispatch(&c, "leave_series_cmd", &json!({ "bookId": second_id })).unwrap();
        assert_eq!(left["name"], "Second");
        assert_eq!(left["is_series"], false);
        assert_ne!(left["world_id"], world_id);
        assert_eq!(left["books"].as_array().unwrap().len(), 1);
        assert_eq!(left["books"][0]["book_id"], second_id);
        assert_eq!(dispatch(&c, "list_shelf_cmd", &json!({})).unwrap().as_array().unwrap().len(), 2);
        // the book now alone in its world cannot leave; the refusal is the leave's own, not a bad argument
        let err = dispatch(&c, "leave_series_cmd", &json!({ "bookId": second_id })).unwrap_err();
        assert!(!err.is_empty() && !err.contains("Invalid argument"), "{err}");
        assert!(dispatch(&c, "leave_series_cmd", &json!({})).unwrap_err().contains("bookId"));
    }

    #[test]
    fn commit_import_takes_an_optional_paragraph_default() {
        let c = ctx();
        let book = dispatch(&c, "get_book", &json!({})).unwrap();
        let book_id = book["book_id"].as_str().unwrap().to_string();
        let chapter = json!({"kind": "chapter", "number_label": null, "title": "A", "confidence": null,
            "content": {"type": "doc", "content": [{"type": "paragraph"}]}, "notes": null});
        let args = |extra: Value| {
            let mut a = json!({"bookId": book_id, "sourceName": "m.docx", "format": "docx", "trackedChangesFound": false, "chapters": [chapter.clone()]});
            a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            a
        };
        let st = dispatch(&c, "get_book_layout_cmd", &json!({"bookId": book_id})).unwrap();
        assert!(st["settings"]["body"].get("para_defaults").is_none());
        // the first import into a new book sets its default
        dispatch(&c, "commit_import_cmd", &args(json!({"paraDefault": {"indentFirst": 18, "align": "justify"}}))).unwrap();
        let st = dispatch(&c, "get_book_layout_cmd", &json!({"bookId": book_id})).unwrap();
        assert_eq!(st["settings"]["body"]["para_defaults"], json!({"indentFirst": 18.0, "align": "justify"}));
        // the argument is optional; leaving it out keeps the book's default
        dispatch(&c, "commit_import_cmd", &args(json!({}))).unwrap();
        let st = dispatch(&c, "get_book_layout_cmd", &json!({"bookId": book_id})).unwrap();
        assert_eq!(st["settings"]["body"]["para_defaults"], json!({"indentFirst": 18.0, "align": "justify"}));
    }

    #[test]
    fn dispatch_runs_the_sibling_link_commands() {
        let c = ctx();
        let book = dispatch(&c, "get_book", &json!({})).unwrap();
        let world_id = book["world_id"].as_str().unwrap().to_string();
        let mut ids = vec![];
        for name in ["Ann", "Bo"] {
            let e = dispatch(&c, "create_entry_cmd", &json!({ "worldId": world_id, "entryType": "character", "name": name })).unwrap();
            ids.push(e["id"].as_str().unwrap().to_string());
        }
        let link = dispatch(&c, "create_sibling_link_cmd", &json!({ "input": { "entry_a_id": ids[0], "entry_b_id": ids[1], "kind": "half" } })).unwrap();
        assert_eq!(link["kind"], "half");
        let listed = dispatch(&c, "list_entry_sibling_links_cmd", &json!({ "entryId": ids[0] })).unwrap();
        assert_eq!(listed.as_array().unwrap().len(), 1);
        assert_eq!(listed[0]["other_name"], "Bo");
        let id = link["id"].as_str().unwrap();
        let upd = dispatch(&c, "update_sibling_link_cmd", &json!({ "id": id, "update": { "kind": "step" } })).unwrap();
        assert_eq!(upd["kind"], "step");
        assert_eq!(dispatch(&c, "suggest_entry_siblings_cmd", &json!({ "entryId": ids[0] })).unwrap(), json!([]));
        dispatch(&c, "delete_sibling_link_cmd", &json!({ "id": id })).unwrap();
        assert!(dispatch(&c, "list_entry_sibling_links_cmd", &json!({ "entryId": ids[0] })).unwrap().as_array().unwrap().is_empty());
    }
}
