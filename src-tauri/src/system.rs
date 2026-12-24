//! The operating system side: file pickers for upload, notifications, window theme, opening files and links.
//! Ports of the `dialog:*`, `app:show-notification`, `theme:set`, `shell:open-path` and `shell:open-external` handlers.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedItem {
    pub path: String,
    pub name: String,
    pub size: f64,
    pub is_dir: bool,
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

pub async fn pick_files(app: AppHandle) -> Vec<PickedItem> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title(tr!("בחר קבצים להעלאה", "Choose files to upload")).blocking_pick_files())
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    picked
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .map(|p: PathBuf| PickedItem { size: std::fs::metadata(&p).map(|m| m.len() as f64).unwrap_or(0.0), name: name_of(&p), path: p.to_string_lossy().into_owned(), is_dir: false })
        .collect()
}

pub async fn pick_folder(app: AppHandle) -> Option<PickedItem> {
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title(tr!("בחר תיקייה להעלאה", "Choose a folder to upload")).blocking_pick_folder()).await.ok().flatten()?;
    let p = picked.into_path().ok()?;
    Some(PickedItem { name: name_of(&p), path: p.to_string_lossy().into_owned(), size: 0.0, is_dir: true })
}

pub fn notify(app: &AppHandle, title: &str, body: &str) -> bool {
    app.notification().builder().title(title).body(body).show().is_ok()
}

/// Makes the macOS glass and the window frame follow the chosen look.
pub fn set_theme(app: &AppHandle, mode: &str) -> bool {
    let theme = match mode {
        "light" => Some(tauri::Theme::Light),
        "auto" => None,
        _ => Some(tauri::Theme::Dark),
    };
    for w in app.webview_windows().values() {
        let _ = w.set_theme(theme);
    }
    true
}

/// Open a local file with its default app (relative paths are taken from the remote's folder, as in Electron).
pub fn open_path(app: &AppHandle, file: &str, remote: Option<&str>) -> Result<(), String> {
    let mut abs = PathBuf::from(file);
    if let Some(r) = remote.filter(|r| !r.is_empty()) {
        if !abs.is_absolute() {
            abs = if r == "Local Mac" { crate::paths::home_dir().join(file) } else { PathBuf::from(r).join(file) };
        }
    }
    app.opener().open_path(abs.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

/// Only web and mail links leave the app.
pub fn open_external(app: &AppHandle, url: &str) -> bool {
    if url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:") {
        return app.opener().open_url(url, None::<&str>).is_ok();
    }
    false
}

/// Is Shift held right now? Drags inside the page reach the app through Tauri's native drag events, which carry no
/// keys, and Shift+drop means "move" instead of "copy".
/// Where macOS put the window's red / yellow / green buttons, which lie over our own top bar: "left", or "right" when
/// macOS itself runs right to left. "none": the system draws its own title bar above the page (Windows, Linux).
#[cfg(target_os = "macos")]
pub fn window_buttons_side(window: &tauri::Window) -> Option<&'static str> {
    use objc2_app_kit::{NSWindow, NSWindowButton};
    let ptr = window.ns_window().ok()?.cast::<NSWindow>();
    // SAFETY: Tauri owns a live NSWindow for as long as `window`, and synchronous commands run on the main thread
    let ns = unsafe { ptr.as_ref() }?;
    let close = ns.standardWindowButton(NSWindowButton::CloseButton)?;
    Some(if close.frame().origin.x > ns.frame().size.width / 2.0 { "right" } else { "left" })
}

#[cfg(not(target_os = "macos"))]
pub fn window_buttons_side(_window: &tauri::Window) -> Option<&'static str> {
    Some("none")
}

/// What the keys held at a drop ask for: "move" (Shift), "copy" (Option on macOS, Ctrl on Windows, as in Finder and
/// Explorer), or nothing.
fn drop_choice(shift: bool, copy: bool) -> Option<&'static str> {
    match (shift, copy) {
        (true, _) => Some("move"),
        (_, true) => Some("copy"),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub fn drop_keys() -> Option<&'static str> {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventSourceFlagsState(state_id: i32) -> u64;
    }
    const COMBINED_SESSION_STATE: i32 = 0;
    const MASK_SHIFT: u64 = 0x0002_0000;
    const MASK_OPTION: u64 = 0x0008_0000;
    // SAFETY: plain read of the current modifier flags
    let flags = unsafe { CGEventSourceFlagsState(COMBINED_SESSION_STATE) };
    drop_choice(flags & MASK_SHIFT != 0, flags & MASK_OPTION != 0)
}

#[cfg(windows)]
pub fn drop_keys() -> Option<&'static str> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_SHIFT};
    // SAFETY: plain read of the key state
    let down = |key: i32| unsafe { (GetAsyncKeyState(key) as u16 & 0x8000) != 0 };
    drop_choice(down(VK_SHIFT as i32), down(VK_CONTROL as i32))
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn drop_keys() -> Option<&'static str> {
    drop_choice(false, false)
}
