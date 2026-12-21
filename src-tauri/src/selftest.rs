//! Sandbox self-tests (development builds only). `RECLONE_SELFTEST=/path/test.js` runs a script from
//! `src-tauri/selftest/` in the page once it has loaded; the script calls the engine exactly as the UI does (through
//! `window.__recloneBackend`, which `backend.tauri.ts` sets in development builds only) and reports each result with
//! the `selftest_report` command, printed to the terminal as `[selftest] …`. In release builds both are no-ops.
//! How to run them on macOS, Windows and Linux: `TAURI_MIGRATION.md` §4b–4e and `scripts/vm/`.

use tauri::webview::{PageLoadEvent, PageLoadPayload};
use tauri::Webview;

#[tauri::command]
pub fn selftest_report(msg: String) {
    if cfg!(debug_assertions) {
        eprintln!("[selftest] {msg}");
    }
}

pub fn on_page_load(webview: &Webview, payload: &PageLoadPayload<'_>) {
    if !cfg!(debug_assertions) || payload.event() != PageLoadEvent::Finished {
        return;
    }
    if let Ok(file) = std::env::var("RECLONE_SELFTEST") {
        if let Ok(js) = std::fs::read_to_string(&file) {
            let _ = webview.eval(&js);
        }
    }
}
