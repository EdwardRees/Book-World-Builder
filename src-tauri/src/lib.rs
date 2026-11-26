mod commands;
mod db;
mod import;

use commands::*;
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("worldforge.db"))?;
            app.manage(Db(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_book,
            list_chapters_cmd,
            get_chapter_cmd,
            create_chapter_cmd,
            update_chapter_meta_cmd,
            save_chapter_content_cmd,
            reorder_chapters_cmd,
            delete_chapter_cmd,
            create_manual_revision_cmd,
            list_revisions_cmd,
            restore_revision_cmd,
            preview_import_cmd,
            commit_import_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
