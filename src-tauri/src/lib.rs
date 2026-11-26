mod commands;
mod db;
mod import;
mod mentions;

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
            update_chapter_breakdown_cmd,
            save_chapter_content_cmd,
            reorder_chapters_cmd,
            delete_chapter_cmd,
            create_manual_revision_cmd,
            list_revisions_cmd,
            restore_revision_cmd,
            preview_import_cmd,
            commit_import_cmd,
            create_entry_cmd,
            get_entry_cmd,
            list_entries_cmd,
            update_entry_cmd,
            delete_entry_cmd,
            add_alias_cmd,
            update_alias_cmd,
            delete_alias_cmd,
            entry_appearances_cmd,
            chapter_characters_cmd,
            ambiguous_review_list_cmd,
            chapter_ambiguous_cmd,
            list_world_aliases_cmd,
            relationship_kinds_cmd,
            create_relationship_cmd,
            update_relationship_cmd,
            delete_relationship_cmd,
            list_entry_relationships_cmd,
            list_world_relationships_cmd,
            list_world_chapters_cmd,
            create_membership_cmd,
            update_membership_cmd,
            delete_membership_cmd,
            list_character_memberships_cmd,
            list_group_members_cmd,
            get_graph_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
