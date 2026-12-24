//! Every command the page can call (`invoke`). Names match `src/ui/lib/backend.tauri.ts`; return shapes match the
//! Electron IPC handlers, so the UI sees no difference. Errors come back as a plain message string.

use std::sync::Arc;

use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::core::Core;
use crate::types::{DetectResult, LogEntry, RcloneItem, RcloneSettings, RemoteInfo, RemoteStorageInfo, SyncFilters, SyncMode, SyncPreview, TransferSettings, TransferTask};

type Core_<'a> = State<'a, Arc<Core>>;

// ---- start-up channels (one per stream, registered by the page) ----

#[tauri::command]
pub fn subscribe_transfers(core: Core_<'_>, channel: Channel<Value>) {
    core.transfers.set_channel(channel);
}

#[tauri::command]
pub fn subscribe_search(channel: Channel<Value>) {
    if let Ok(mut c) = crate::search::CHANNEL.lock() {
        *c = Some(channel);
    }
}

// ---- rclone, engine, logs ----

#[tauri::command]
pub async fn detect_rclone(core: Core_<'_>, custom_path: Option<String>) -> Result<DetectResult, String> {
    let r = core.rclone.detect(custom_path).await;
    // a different binary may have been chosen: the old engine must not keep running
    core.engine.stop().await;
    core.engine.warm_up();
    Ok(r)
}

#[tauri::command]
pub async fn get_settings(core: Core_<'_>) -> Result<RcloneSettings, String> {
    core.wait_started().await;
    Ok(core.rclone.settings())
}

#[tauri::command]
pub async fn set_fast_engine(core: Core_<'_>, enabled: bool) -> Result<bool, String> {
    core.engine.set_enabled(enabled).await;
    Ok(true)
}

#[tauri::command]
pub fn get_log_backlog(core: Core_<'_>) -> Vec<LogEntry> {
    core.logs.backlog()
}

// ---- accounts and folders ----

#[tauri::command]
pub async fn list_remotes(core: Core_<'_>) -> Result<Vec<RemoteInfo>, String> {
    core.wait_started().await;
    Ok(crate::browse::list_remotes(&core).await)
}

#[tauri::command]
pub async fn list_items(core: Core_<'_>, remote: String, path: String, show_hidden: Option<bool>) -> Result<Vec<RcloneItem>, String> {
    core.wait_started().await;
    crate::browse::list_items(&core, &remote, &path, show_hidden.unwrap_or(false)).await
}

#[tauri::command]
pub async fn get_storage_usage(core: Core_<'_>, remote: String) -> Result<RemoteStorageInfo, String> {
    core.wait_started().await;
    Ok(crate::browse::storage_usage(&core, &remote).await)
}

// ---- transfers ----

/// async: it starts child processes, which needs the async runtime (not the window's main thread)
#[tauri::command]
pub async fn start_transfer(core: Core_<'_>, task: TransferTask, settings: Option<TransferSettings>) -> Result<(), String> {
    core.transfers.start(task, settings.unwrap_or_default());
    Ok(())
}

#[tauri::command]
pub fn pause_transfer(core: Core_<'_>, task_id: String) {
    core.transfers.pause(&task_id);
}

#[tauri::command]
pub fn resume_transfer(core: Core_<'_>, task_id: String) {
    core.transfers.resume(&task_id);
}

#[tauri::command]
pub fn cancel_transfer(core: Core_<'_>, task_id: String) {
    core.transfers.cancel(&task_id);
}

// ---- sync preview and search ----

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn preview_sync(
    core: Core_<'_>,
    id: String,
    src_remote: String,
    src_path: String,
    dst_remote: String,
    dst_path: String,
    mode: Option<SyncMode>,
    checksum: Option<bool>,
    filters: Option<SyncFilters>,
) -> Result<SyncPreview, String> {
    // anything unknown is treated as the safe "add and update"
    let mode = mode.unwrap_or(SyncMode::Update);
    Ok(crate::sync::preview(&core, id, src_remote, src_path, dst_remote, dst_path, mode, checksum.unwrap_or(false), filters).await)
}

#[tauri::command]
pub fn cancel_sync_preview(core: Core_<'_>, id: String) -> bool {
    crate::sync::cancel(&core, &id);
    true
}

#[tauri::command]
pub async fn search_start(core: Core_<'_>, id: String, remote: String, path: String, term: String) -> Result<bool, String> {
    crate::search::start(core.inner().clone(), id, remote, path, term);
    Ok(true)
}

#[tauri::command]
pub fn search_cancel(core: Core_<'_>, id: String) -> bool {
    crate::search::cancel(&core, &id);
    true
}

// ---- preview and thumbnails ----

#[tauri::command]
pub async fn get_preview(core: Core_<'_>, remote: String, file_path: String, size: Option<f64>) -> Result<crate::preview::Preview, String> {
    Ok(crate::preview::get_preview(&core, &remote, &file_path, size).await)
}

#[tauri::command]
pub async fn get_thumbnail_url(core: Core_<'_>, remote: String, file_path: String, file_id: Option<String>) -> Result<Option<String>, String> {
    Ok(crate::preview::thumbnail(&core, &remote, &file_path, file_id).await)
}

// ---- updates ----

#[tauri::command]
pub async fn check_for_updates(app: AppHandle) -> Result<Value, String> {
    Ok(crate::updater::check(&app).await)
}

#[tauri::command]
pub async fn download_update(app: AppHandle) -> Result<Value, String> {
    Ok(crate::updater::download(&app).await)
}

#[tauri::command]
pub fn install_update(app: AppHandle) {
    crate::updater::install(&app);
}

// ---- phase C: file operations ----

#[tauri::command]
pub async fn get_share_link(core: Core_<'_>, remote: String, file_path: String, is_dir: Option<bool>) -> Result<Value, String> {
    Ok(crate::files::share_link(&core, &remote, &file_path, is_dir).await)
}

#[tauri::command]
pub async fn create_folder(core: Core_<'_>, remote: String, path: String, folder_name: String) -> Result<bool, String> {
    crate::files::create_folder(&core, &remote, &path, &folder_name).await
}

#[tauri::command]
pub async fn delete_item(core: Core_<'_>, remote: String, item_path: String, is_dir: bool) -> Result<bool, String> {
    crate::files::delete_item(&core, &remote, &item_path, is_dir).await
}

#[tauri::command]
pub async fn rename_item(core: Core_<'_>, remote: String, old_path: String, new_path: String) -> Result<bool, String> {
    crate::files::rename_item(&core, &remote, &old_path, &new_path).await
}

#[tauri::command]
pub async fn move_items(source_paths: Vec<String>, target_dir: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::files::move_items(source_paths, &target_dir, remote).await)
}

// ---- phase C: accounts ----

#[tauri::command]
pub async fn create_remote(core: Core_<'_>, name: String, r#type: String, params: Option<serde_json::Map<String, Value>>) -> Result<bool, String> {
    crate::accounts::create_remote(&core, &name, &r#type, params.unwrap_or_default()).await
}

#[tauri::command]
pub async fn create_union_remote(core: Core_<'_>, name: String, upstreams: Vec<String>, policy: Option<String>) -> Result<bool, String> {
    crate::accounts::create_union(&core, &name, upstreams, policy).await
}

#[tauri::command]
pub async fn update_remote_key(core: Core_<'_>, name: String, client_id: String, client_secret: String) -> Result<bool, String> {
    crate::accounts::update_remote_key(&core, &name, &client_id, &client_secret).await
}

#[tauri::command]
pub async fn check_google_client_id(client_id: String) -> Result<Value, String> {
    Ok(crate::accounts::check_google_client_id(&client_id).await)
}

#[tauri::command]
pub async fn delete_remote(core: Core_<'_>, name: String) -> Result<bool, String> {
    crate::accounts::delete_remote(&core, &name).await
}

#[tauri::command]
pub async fn read_config_content(core: Core_<'_>) -> Result<String, String> {
    Ok(crate::accounts::read_config(&core).await)
}

#[tauri::command]
pub async fn write_config_content(core: Core_<'_>, content: String) -> Result<bool, String> {
    crate::accounts::write_config(&core, &content).await
}

#[tauri::command]
pub async fn install_via_homebrew(core: Core_<'_>) -> Result<Value, String> {
    Ok(crate::accounts::install_via_homebrew(&core).await)
}

// ---- phase C: system ----

#[tauri::command]
pub async fn pick_files_for_upload(app: AppHandle) -> Result<Vec<crate::system::PickedItem>, String> {
    Ok(crate::system::pick_files(app).await)
}

#[tauri::command]
pub async fn pick_folder_for_upload(app: AppHandle) -> Result<Option<crate::system::PickedItem>, String> {
    Ok(crate::system::pick_folder(app).await)
}

#[tauri::command]
pub fn show_notification(app: AppHandle, title: String, body: String) -> bool {
    crate::system::notify(&app, &title, &body)
}

#[tauri::command]
pub fn set_native_theme(app: AppHandle, mode: String) -> bool {
    crate::system::set_theme(&app, &mode)
}

#[tauri::command]
pub fn open_path(app: AppHandle, file_path: String, remote: Option<String>) -> Result<(), String> {
    crate::system::open_path(&app, &file_path, remote.as_deref())
}

#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> bool {
    crate::system::open_external(&app, &url)
}

// ---- phase C: downloads ----

#[tauri::command]
pub async fn install_rclone_download(core: Core_<'_>) -> Result<Value, String> {
    Ok(crate::downloads::install_rclone(&core).await)
}

#[tauri::command]
pub async fn ffmpeg_status(core: Core_<'_>) -> Result<Value, String> {
    Ok(crate::downloads::ffmpeg_status(&core).await)
}

#[tauri::command]
pub async fn install_ffmpeg(core: Core_<'_>) -> Result<Value, String> {
    Ok(crate::downloads::install_ffmpeg(&core).await)
}

// ---- phase C: tools ----

#[tauri::command]
pub async fn media_convert(core: Core_<'_>, input_path: String, output_path: String, preset: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::media_convert(&core, &input_path, &output_path, &preset, remote).await)
}

/// The side of the window where macOS put its buttons ("left" / "right" / "none").
#[tauri::command]
pub fn window_buttons_side(window: tauri::Window) -> Option<&'static str> {
    crate::system::window_buttons_side(&window)
}

/// Put the app's window in or out of full screen; returns whether it was in full screen before.
#[tauri::command]
pub fn set_window_fullscreen(window: tauri::Window, on: bool) -> bool {
    let was = window.is_fullscreen().unwrap_or(false);
    if was != on {
        let _ = window.set_fullscreen(on);
    }
    was
}

#[tauri::command]
pub async fn save_file_bytes(core: Core_<'_>, file_path: String, data_base64: String, overwrite: bool, remote: Option<String>, file_id: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::save_file_bytes(&core, &file_path, &data_base64, overwrite, remote, file_id).await)
}

#[tauri::command]
pub async fn image_convert(core: Core_<'_>, input_path: String, target_format: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::image_convert(&core, &input_path, &target_format, remote).await)
}

#[tauri::command]
pub async fn archive_compress(core: Core_<'_>, source_path: String, output_path: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::archive_compress(&core, &source_path, &output_path, remote).await)
}

#[tauri::command]
pub async fn archive_extract(core: Core_<'_>, archive_path: String, dest_dir: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::archive_extract(&core, &archive_path, &dest_dir, remote).await)
}

#[tauri::command]
pub async fn get_checksum(core: Core_<'_>, file_path: String, algorithm: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::checksum(&core, &file_path, &algorithm, remote).await)
}

#[tauri::command]
pub async fn get_file_metadata(core: Core_<'_>, file_path: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::metadata(&core, &file_path, remote).await)
}

#[tauri::command]
pub async fn find_duplicates(dir_path: String, remote: Option<String>) -> Result<Value, String> {
    Ok(crate::tools::find_duplicates(&dir_path, remote).await)
}

// ---- phase D: drag and drop ----

#[tauri::command]
pub fn drop_keys() -> Option<&'static str> {
    crate::system::drop_keys()
}

/// The interface language ("he" / "en"): the engine's own messages follow it.
#[tauri::command]
pub fn set_language(lang: String) {
    crate::i18n::set_english(lang == "en");
}

#[tauri::command]
pub async fn list_shared_drives(core: Core_<'_>, remote: String) -> Result<Vec<Value>, String> {
    crate::accounts::list_shared_drives(&core, &remote).await
}

#[tauri::command]
pub async fn add_shared_drive(core: Core_<'_>, source: String, drive_id: String, drive_name: String) -> Result<String, String> {
    crate::accounts::add_shared_drive(&core, &source, &drive_id, &drive_name).await
}

#[tauri::command]
pub async fn add_shared_with_me(core: Core_<'_>, source: String) -> Result<String, String> {
    crate::accounts::add_shared_with_me(&core, &source).await
}

#[tauri::command]
pub async fn check_space(core: Core_<'_>, dst_remote: String, dst_path: String, items: Vec<crate::space::SpaceItem>) -> Result<Value, String> {
    Ok(crate::space::check(&core, &dst_remote, &dst_path, items).await)
}
