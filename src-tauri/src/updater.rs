//! App updates for the Rust edition, separate from Electron's: its own GitHub repository, its own signing key,
//! `latest.json` (see TAURI_MIGRATION.md §2.2). Statuses use the same `updater:status` objects the Settings window
//! already understands: checking / up-to-date / available / downloading / downloaded / error.
//!
//! The public key comes from `plugins.updater.pubkey` in tauri.conf.json, or from `RECLONE_UPDATER_PUBKEY` at build
//! time (CI). Without one, checking reports that this build cannot update itself instead of failing silently.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Where `latest.json` of the Rust edition is published (its own repository, never the Electron one).
pub const ENDPOINT: &str = "https://github.com/shalom202770/reclone-pro-rust/releases/latest/download/latest.json";

struct Pending {
    update: Update,
    bytes: Option<Vec<u8>>,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

fn status(app: &AppHandle, v: Value) {
    let _ = app.emit("updater:status", v);
}

fn current(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

fn pubkey(app: &AppHandle) -> Option<String> {
    let from_build = option_env!("RECLONE_UPDATER_PUBKEY").map(str::to_string);
    let from_conf = app.config().plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(Value::as_str).map(str::to_string);
    from_build.or(from_conf).filter(|k| !k.trim().is_empty())
}

pub async fn check(app: &AppHandle) -> Value {
    let version = current(app);
    status(app, json!({ "status": "checking" }));
    let fail = |msg: String| {
        status(app, json!({ "status": "error", "error": msg }));
        json!({ "success": false, "currentVersion": version, "error": msg })
    };
    let Some(key) = pubkey(app) else {
        return fail(tr!("לגרסה הזו עוד לא הוגדר מפתח עדכונים, ולכן היא לא יכולה לעדכן את עצמה", "This build has no update key, so it cannot update itself"));
    };
    let Ok(url) = tauri::Url::parse(ENDPOINT) else { return fail("bad endpoint".into()) };
    let updater = match app.updater_builder().pubkey(key).endpoints(vec![url]).and_then(|b| b.build()) {
        Ok(u) => u,
        Err(e) => return fail(e.to_string()),
    };
    match updater.check().await {
        Ok(Some(update)) => {
            let v = update.version.clone();
            status(app, json!({ "status": "available", "version": v, "releaseNotes": update.body.clone().unwrap_or_default(), "releaseName": "" }));
            if let Ok(mut p) = PENDING.lock() {
                *p = Some(Pending { update, bytes: None });
            }
            json!({ "success": true, "currentVersion": version, "availableVersion": v })
        }
        Ok(None) => {
            status(app, json!({ "status": "up-to-date", "version": version }));
            json!({ "success": true, "currentVersion": version })
        }
        // nothing published yet in the Rust edition's repository (or it cannot be reached)
        Err(e) if e.to_string().contains("valid release JSON") => fail(tr!("עדיין לא פורסמה גרסה של המהדורה הזו, או שאין חיבור לשרת העדכונים", "No release of this edition has been published yet, or the update server cannot be reached")),
        Err(e) => fail(e.to_string()),
    }
}

pub async fn download(app: &AppHandle) -> Value {
    let update = PENDING.lock().ok().and_then(|p| p.as_ref().map(|p| p.update.clone()));
    let Some(update) = update else {
        let msg = tr!("אין עדכון שמחכה להורדה", "There is no update waiting to be downloaded");
        status(app, json!({ "status": "error", "error": msg }));
        return json!({ "success": false, "error": msg });
    };
    status(app, json!({ "status": "downloading", "percent": 0, "version": update.version }));
    let mut done: u64 = 0;
    let mut last = Instant::now() - Duration::from_secs(1);
    let app2 = app.clone();
    let res = update
        .download(
            move |chunk, total| {
                done += chunk as u64;
                // at most ten updates a second, like transfers
                if last.elapsed() >= Duration::from_millis(100) {
                    last = Instant::now();
                    let percent = total.filter(|t| *t > 0).map(|t| ((done as f64 / t as f64) * 100.0).round()).unwrap_or(0.0);
                    status(&app2, json!({ "status": "downloading", "percent": percent, "transferred": done, "total": total }));
                }
            },
            || {},
        )
        .await;
    match res {
        Ok(bytes) => {
            if let Ok(mut p) = PENDING.lock() {
                if let Some(p) = p.as_mut() {
                    p.bytes = Some(bytes);
                }
            }
            status(app, json!({ "status": "downloaded", "version": update.version }));
            #[cfg(desktop)]
            {
                use tauri_plugin_notification::NotificationExt;
                let _ = app
                    .notification()
                    .builder()
                    .title(tr!("עדכון מוכן להתקנה", "Update ready to install"))
                    .body(tr!("גרסה {} הורדה. אפשר להפעיל מחדש ולהתקין אותה מההגדרות.", "Version {} is downloaded. Restart from Settings to install it.", update.version))
                    .show();
            }
            json!({ "success": true })
        }
        Err(e) => {
            status(app, json!({ "status": "error", "error": e.to_string() }));
            json!({ "success": false, "error": e.to_string() })
        }
    }
}

/// Install the downloaded update and start the new version.
pub fn install(app: &AppHandle) {
    let pending = PENDING.lock().ok().and_then(|mut p| p.take());
    let Some(Pending { update, bytes: Some(bytes) }) = pending else {
        status(app, json!({ "status": "error", "error": tr!("העדכון עוד לא הורד", "The update has not been downloaded yet") }));
        return;
    };
    match update.install(bytes) {
        Ok(()) => app.restart(),
        Err(e) => status(app, json!({ "status": "error", "error": e.to_string() })),
    }
}
