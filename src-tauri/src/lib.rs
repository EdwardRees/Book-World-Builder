mod audit;
mod backup;
mod calendar;
mod clock;
mod commands;
mod db;
mod dispatch;
mod export;
mod import;
#[cfg(feature = "desktop")]
mod legacy;
#[cfg(feature = "desktop")]
mod extensions;
#[cfg(feature = "desktop")]
mod local_ai;
mod mentions;
mod spell;
mod transfer;
#[cfg(feature = "web")]
mod web;
#[cfg_attr(feature = "desktop", allow(dead_code))]
mod web_files;

#[cfg(feature = "desktop")]
use commands::*;
#[cfg(feature = "desktop")]
use std::sync::Mutex;
#[cfg(feature = "desktop")]
use tauri::Manager;

#[cfg(feature = "desktop")]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("ext", |ctx, req| {
            let state = ctx.app_handle().state::<extensions::commands::ExtState>();
            let reply = match state.registry.lock() {
                Ok(reg) => extensions::scheme::serve(&reg, &state.root, req.method().as_str(), req.uri().path()),
                Err(_) => extensions::scheme::serve_unavailable(),
            };
            let mut b = tauri::http::Response::builder().status(reply.status);
            for (k, v) in &reply.headers {
                b = b.header(*k, v.as_str());
            }
            b.body(reply.body).unwrap_or_default()
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = db::open(&dir.join("inkally.db"))?;
            app.manage(Db(Mutex::new(conn)));
            std::fs::create_dir_all(dir.join("assets"))?;
            commands::themes::seed_examples(&commands::themes::themes_dir(&dir));
            app.manage(AppDir(dir.clone()));
            // Extensions: their own database and folder, apart from the book data. The registry is shared with the
            // local-model service so an extension can only use the AI while it is enabled and granted `ai`.
            let ext = extensions::commands::ExtState::new(
                dir.join("extensions"),
                extensions::registry::Registry::open(&dir.join("extensions.db"))
                    .map_err(|e| format!("extensions database: {}", e.message))?,
                &app.package_info().version.to_string(),
            );
            for id in ext.startup() {
                eprintln!("extension switched off at start-up (files changed or missing): {id}");
            }
            let grants = std::sync::Arc::new(extensions::registry::SharedRegistry(ext.registry.clone()));
            app.manage(ext);
            app.manage(local_ai::commands::AiState::new(
                local_ai::service::LocalAi::new(
                    dir.clone(),
                    local_ai::client::Endpoint::from_env_value(std::env::var("OLLAMA_HOST").ok().as_deref()),
                    Box::new(local_ai::service::RealMachine),
                )
                .with_grants(grants),
            ));
            // Safety net: at most one automatic backup a day, off the main thread. It runs under the
            // database lock (so it cannot overlap a restore) and never blocks or fails startup.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let dir = handle.state::<AppDir>().0.clone();
                let db = handle.state::<Db>();
                let Ok(conn) = db.0.lock() else { return };
                backup::cleanup_stale(&dir);
                match backup::auto_backup_if_needed(&conn, &dir, backup::KEEP_AUTO, chrono::Utc::now()) {
                    Ok(Some(b)) => eprintln!("automatic backup written: {}", b.file_name),
                    Ok(None) => {}
                    Err(e) => eprintln!("automatic backup failed: {e}"),
                }
            });
            // The main window is built here, not by the config, so the extension hardening applies to it.
            extensions::harden::build_main_window(app)?;
            let speller = std::sync::Arc::new(spell::Speller::new());
            app.manage(speller.clone());
            // Warm the default dictionary off the main thread so the first check is instant.
            std::thread::spawn(move || {
                speller.load("en_US");
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            local_ai::commands::local_ai_status,
            local_ai::commands::local_ai_start_ollama,
            local_ai::commands::local_ai_pull,
            local_ai::commands::local_ai_cancel_pull,
            local_ai::commands::ai_embed,
            local_ai::commands::ai_chat,
            local_ai::commands::ai_cancel_chat,
            local_ai::commands::local_ai_chat_choices,
            local_ai::commands::local_ai_set_chat_model,
            extensions::commands::ext_list,
            extensions::commands::ext_frame_url,
            extensions::commands::ext_stage_dir,
            extensions::commands::ext_stage_file,
            extensions::commands::ext_confirm_install,
            extensions::commands::ext_cancel_install,
            extensions::commands::ext_set_enabled,
            extensions::commands::ext_set_grants,
            extensions::commands::ext_remove,
            extensions::commands::ext_settings_get,
            extensions::commands::ext_setting_set,
            extensions::commands::ext_settings_reset,
            extensions::commands::ext_storage_get,
            extensions::commands::ext_storage_get_range,
            extensions::commands::ext_storage_set,
            extensions::commands::ext_storage_delete,
            extensions::commands::ext_storage_list,
            extensions::commands::ext_storage_usage,
            get_book,
            list_books_cmd,
            create_book_cmd,
            list_shelf_cmd,
            create_standalone_book_cmd,
            name_series_cmd,
            preview_join_cmd,
            check_join_cmd,
            join_series_cmd,
            leave_series_cmd,
            reorder_books_cmd,
            book_delete_impact_cmd,
            delete_book_cmd,
            set_active_book_cmd,
            list_chapters_cmd,
            list_chapter_overview_cmd,
            get_chapter_cmd,
            create_chapter_cmd,
            update_chapter_meta_cmd,
            update_chapter_breakdown_cmd,
            save_chapter_content_cmd,
            replace_in_chapters_cmd,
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
            reorder_entries_cmd,
            clear_entry_order_cmd,
            list_entry_groups_cmd,
            create_entry_group_cmd,
            rename_entry_group_cmd,
            delete_entry_group_cmd,
            set_entry_group_collapsed_cmd,
            save_entry_layout_cmd,
            update_entry_cmd,
            delete_entry_cmd,
            add_alias_cmd,
            update_alias_cmd,
            delete_alias_cmd,
            entry_appearances_cmd,
            list_templates_cmd,
            create_template_cmd,
            update_template_cmd,
            delete_template_cmd,
            entry_links_cmd,
            entry_backlinks_cmd,
            broken_links_cmd,
            resolve_slug_cmd,
            first_appearance_cmd,
            list_tags_cmd,
            entry_tags_cmd,
            add_entry_tag_cmd,
            remove_entry_tag_cmd,
            rename_tag_cmd,
            delete_tag_cmd,
            wiki_index_cmd,
            search_cmd,
            find_in_manuscript_cmd,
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
            list_glossary_cmd,
            create_glossary_term_cmd,
            update_glossary_term_cmd,
            delete_glossary_term_cmd,
            list_settings_cmd,
            get_setting_cmd,
            set_setting_cmd,
            spell_check_cmd,
            spell_suggest_cmd,
            update_book_cmd,
            get_book_style_cmd,
            update_book_style_cmd,
            get_book_layout_cmd,
            update_book_layout_cmd,
            reset_book_layout_cmd,
            import_asset_cmd,
            get_asset_cmd,
            list_assets_cmd,
            update_asset_alt_cmd,
            asset_data_url_cmd,
            asset_usage_cmd,
            delete_asset_cmd,
            purge_orphan_assets_cmd,
            images_missing_alt_cmd,
            list_maps_cmd,
            get_map_cmd,
            create_map_cmd,
            update_map_cmd,
            delete_map_cmd,
            create_map_pin_cmd,
            update_map_pin_cmd,
            delete_map_pin_cmd,
            create_map_region_cmd,
            update_map_region_cmd,
            delete_map_region_cmd,
            create_map_path_cmd,
            update_map_path_cmd,
            delete_map_path_cmd,
            maps_for_entry_cmd,
            list_boards_cmd,
            get_board_cmd,
            create_board_cmd,
            update_board_cmd,
            delete_board_cmd,
            create_board_item_cmd,
            update_board_item_cmd,
            move_board_items_cmd,
            delete_board_item_cmd,
            delete_board_items_cmd,
            reorder_board_items_cmd,
            restore_board_items_cmd,
            create_board_link_cmd,
            update_board_link_cmd,
            set_board_link_direction_cmd,
            delete_board_link_cmd,
            boards_for_entry_cmd,
            list_view_layout_cmd,
            save_view_layout_cmd,
            reset_view_layout_cmd,
            list_entry_book_states_cmd,
            list_book_states_cmd,
            upsert_book_state_cmd,
            delete_book_state_cmd,
            series_bible_cmd,
            set_book_cover_cmd,
            export_bible_csv_cmd,
            entry_reveal_point_cmd,
            list_facts_cmd,
            create_fact_cmd,
            update_fact_cmd,
            delete_fact_cmd,
            create_knowledge_cmd,
            update_knowledge_cmd,
            delete_knowledge_cmd,
            list_entry_knowledge_cmd,
            character_knowledge_cmd,
            fact_knowers_cmd,
            irony_gaps_cmd,
            create_family_link_cmd,
            update_family_link_cmd,
            delete_family_link_cmd,
            list_entry_family_links_cmd,
            create_sibling_link_cmd,
            update_sibling_link_cmd,
            delete_sibling_link_cmd,
            list_entry_sibling_links_cmd,
            suggest_entry_siblings_cmd,
            create_partnership_cmd,
            update_partnership_cmd,
            delete_partnership_cmd,
            list_entry_partnerships_cmd,
            get_family_graph_cmd,
            character_relatives_cmd,
            export_family_image_cmd,
            place_breadcrumb_cmd,
            place_children_cmd,
            place_tree_cmd,
            place_connections_cmd,
            run_audit_cmd,
            dismiss_finding_cmd,
            restore_finding_cmd,
            list_dismissed_findings_cmd,
            prune_dismissals_cmd,
            list_themes_cmd,
            open_themes_folder_cmd,
            legacy_find_cmd,
            legacy_import_cmd,
            save_theme_cmd,
            delete_theme_cmd,
            import_theme_json_cmd,
            import_theme_file_cmd,
            get_theme_json_cmd,
            export_theme_file_cmd,
            export_transfer_cmd,
            inspect_transfer_cmd,
            import_transfer_cmd,
            export_docx_cmd,
            export_odt_cmd,
            export_epub_cmd,
            epub_preview_cmd,
            print_document_cmd,
            open_print_window_cmd,
            print_window_cmd,
            wiki_site_preview_cmd,
            export_wiki_site_cmd,
            set_entry_reveal_cmd,
            backup_status_cmd,
            create_backup_cmd,
            safety_backup_cmd,
            inspect_backup_cmd,
            restore_backup_cmd,
            list_calendars_cmd,
            create_calendar_cmd,
            update_calendar_cmd,
            delete_calendar_cmd,
            list_timeline_cmd,
            create_timeline_event_cmd,
            update_timeline_event_cmd,
            delete_timeline_event_cmd,
            get_life_dates_cmd,
            set_life_dates_cmd,
            entry_age_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
