//! Reclone Pro — Rust + Tauri edition. Implements the same `Backend` contract as `electron/preload.ts`
//! (see `src/types/backend.ts` and `TAURI_MIGRATION.md`).

#[macro_use]
mod i18n;
mod accounts;
mod browse;
mod bwlimit;
mod commands;
mod core;
mod downloads;
mod files;
mod logs;
mod paths;
mod preview;
mod rclone;
mod rcd;
mod search;
mod selftest;
mod share_link;
mod space;
mod stream;
mod sync;
mod system;
mod tools;
mod transfers;
mod types;
mod updater;

use std::sync::Arc;

use tauri::Manager;

use crate::core::Core;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    rclone::extend_path();
    let mut builder = tauri::Builder::default();

    // must be the first plugin: a second launch focuses the open window instead of starting another copy
    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }))
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_process::init())
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_dialog::init())
            .plugin(tauri_plugin_opener::init());
    }

    let app = builder
        .plugin(tauri_plugin_os::init())
        .setup(|app| {
            // RECLONE_DATA_DIR (debug builds only): a throw-away folder for tests, never the real profile
            let data_dir = match std::env::var("RECLONE_DATA_DIR") {
                Ok(d) if cfg!(debug_assertions) && !d.is_empty() => std::path::PathBuf::from(d),
                _ => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&data_dir)?;
            let core = Arc::new(Core::new(app.handle().clone(), data_dir));
            // copies made only to look at a cloud file, left by a crash
            let _ = std::fs::remove_dir_all(&core.preview_dir);
            tools::clean_old_temp();
            app.manage(core.clone());
            // find rclone, then warm up the engine so the first folder opens fast (a missing rclone is offered for
            // download by the window, never installed silently)
            tauri::async_runtime::spawn(async move {
                core.rclone.detect(None).await;
                core.mark_started();
                core.engine.warm_up();
            });
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol(stream::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            if request.uri().path() == "/cloud" {
                tauri::async_runtime::spawn(async move {
                    let core = app.state::<Arc<Core>>().inner().clone();
                    responder.respond(stream::handle_cloud(&request, &core.engine).await);
                });
            } else {
                // file reads block, so they run off the main thread
                std::thread::spawn(move || responder.respond(stream::handle_local(&request)));
            }
        })
        .invoke_handler(tauri::generate_handler![
            selftest::selftest_report,
            commands::subscribe_transfers,
            commands::subscribe_search,
            commands::detect_rclone,
            commands::get_settings,
            commands::set_fast_engine,
            commands::get_log_backlog,
            commands::list_remotes,
            commands::list_items,
            commands::get_storage_usage,
            commands::start_transfer,
            commands::pause_transfer,
            commands::resume_transfer,
            commands::cancel_transfer,
            commands::preview_sync,
            commands::cancel_sync_preview,
            commands::search_start,
            commands::search_cancel,
            commands::get_preview,
            commands::get_thumbnail_url,
            commands::check_for_updates,
            commands::download_update,
            commands::install_update,
            commands::get_share_link,
            commands::create_folder,
            commands::delete_item,
            commands::rename_item,
            commands::move_items,
            commands::create_remote,
            commands::create_union_remote,
            commands::update_remote_key,
            commands::list_shared_drives,
            commands::add_shared_drive,
            commands::add_shared_with_me,
            commands::check_space,
            commands::check_google_client_id,
            commands::delete_remote,
            commands::read_config_content,
            commands::write_config_content,
            commands::install_via_homebrew,
            commands::pick_files_for_upload,
            commands::pick_folder_for_upload,
            commands::show_notification,
            commands::set_native_theme,
            commands::open_path,
            commands::open_external,
            commands::install_rclone_download,
            commands::ffmpeg_status,
            commands::install_ffmpeg,
            commands::media_convert,
            commands::image_convert,
            commands::save_file_bytes,
            commands::set_window_fullscreen,
            commands::window_buttons_side,
            commands::archive_compress,
            commands::archive_extract,
            commands::get_checksum,
            commands::get_file_metadata,
            commands::find_duplicates,
            commands::drop_keys,
            commands::set_language,
        ])
        .on_page_load(selftest::on_page_load)
        .build(tauri::generate_context!())
        .expect("error while building Reclone Pro Rust");

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            // no rclone process may outlive the app
            if let Some(core) = handle.try_state::<Arc<Core>>() {
                core.transfers.stop_all();
                core.engine.stop_now();
                let _ = std::fs::remove_dir_all(&core.preview_dir);
            }
        }
    });
}
