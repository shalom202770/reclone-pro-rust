//! Changing files: new folder, delete, rename, move several items, public share link
//! (ports of `createDirectory`, `deleteItem`, `renameItem`, `file:move-items`, `rclone:get-share-link`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use crate::core::Core;
use crate::paths::{clean_cloud_path, is_local_remote, permission_error, sanitize_local_path};

fn no_rclone() -> String {
    tr!("Rclone CLI אינו זמין", "rclone is not available")
}

/// A local path from the UI; relative ones are taken from the remote's folder (Electron's `resolveLocalPath`).
pub fn resolve_local(file: &str, remote: Option<&str>) -> PathBuf {
    match remote {
        Some(r) if r.starts_with('/') && !Path::new(file).is_absolute() => sanitize_local_path(&Path::new(r).join(file).to_string_lossy()),
        _ => sanitize_local_path(file),
    }
}

/// A file or folder name typed by the user must stay a single name (no path tricks).
fn single_name(name: &str) -> Result<&str, String> {
    let n = name.trim();
    if n.is_empty() || n == "." || n == ".." || n.contains('/') || n.contains('\\') || n.contains('\0') {
        return Err(tr!("שם לא תקין: \"{name}\"", "Not a valid name: \"{name}\""));
    }
    Ok(n)
}

pub async fn create_folder(core: &Core, remote: &str, dir: &str, name: &str) -> Result<bool, String> {
    let name = single_name(name)?;
    if is_local_remote(remote) {
        let full = sanitize_local_path(if dir.is_empty() { "~" } else { dir }).join(name);
        tokio::fs::create_dir_all(&full).await.map_err(|e| {
            let m = permission_error(&full, &e);
            core.logs.error(m.clone());
            m
        })?;
        core.logs.info(tr!("נוצרה תיקייה מקומית: {}", "Folder created: {}", full.display()));
        return Ok(true);
    }
    if !core.rclone.detected() {
        return Err(no_rclone());
    }
    let clean = clean_cloud_path(dir);
    let target = if clean.is_empty() { name.to_string() } else { format!("{clean}/{name}") };
    core.rclone.check_can_write(remote, &target)?;
    let rclone = core.rclone.clone();
    let t = format!("{remote}:{target}");
    core.via("operations/mkdir", json!({ "fs": format!("{remote}:"), "remote": target }), Duration::from_secs(120), async move {
        rclone.run(&["mkdir".into(), t], Duration::from_secs(120)).await.map(|_| json!({}))
    })
    .await?;
    core.logs.info(tr!("נוצרה תיקייה בענן: {remote}:{target}", "Folder created: {remote}:{target}"));
    Ok(true)
}

/// Deletes for good (like Electron). Local folders are removed with everything inside.
pub async fn delete_item(core: &Core, remote: &str, item: &str, is_dir: bool) -> Result<bool, String> {
    if is_local_remote(remote) {
        let full = sanitize_local_path(item);
        // never the home folder or a drive / file system root
        if full.parent().is_none() || full == crate::paths::home_dir() {
            return Err(tr!("מחיקה של \"{}\" נחסמה", "Deleting \"{}\" is not allowed", full.display()));
        }
        let res = match tokio::fs::symlink_metadata(&full).await {
            Ok(m) if m.is_dir() => tokio::fs::remove_dir_all(&full).await,
            Ok(_) => tokio::fs::remove_file(&full).await,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), // already gone, as rm -f
            Err(e) => Err(e),
        };
        res.map_err(|e| {
            let m = permission_error(&full, &e);
            core.logs.error(m.clone());
            m
        })?;
        core.logs.info(tr!("נמחק פריט מקומי: {}", "Deleted: {}", full.display()));
        return Ok(true);
    }
    if !core.rclone.detected() {
        return Err(no_rclone());
    }
    let clean = clean_cloud_path(item);
    if clean.is_empty() {
        return Err(tr!("מחיקה של כל החשבון נחסמה", "Deleting a whole account is not allowed"));
    }
    let (method, cmd) = if is_dir { ("operations/purge", "purge") } else { ("operations/deletefile", "deletefile") };
    let rclone = core.rclone.clone();
    let t = format!("{remote}:{clean}");
    core.via(method, json!({ "fs": format!("{remote}:"), "remote": clean }), Duration::from_secs(300), async move {
        rclone.run(&[cmd.into(), t], Duration::from_secs(300)).await.map(|_| json!({}))
    })
    .await?;
    core.logs.info(tr!("נמחק פריט ענן: {remote}:{clean}", "Deleted: {remote}:{clean}"));
    Ok(true)
}

pub async fn rename_item(core: &Core, remote: &str, old: &str, new: &str) -> Result<bool, String> {
    if is_local_remote(remote) {
        let (from, to) = (sanitize_local_path(old), sanitize_local_path(new));
        tokio::fs::rename(&from, &to).await.map_err(|e| {
            let m = permission_error(&to, &e);
            core.logs.error(m.clone());
            m
        })?;
        core.logs.info(tr!("שם פריט מקומי שונה ל-{}", "Renamed to {}", to.display()));
        return Ok(true);
    }
    if !core.rclone.detected() {
        return Err(no_rclone());
    }
    let (a, b) = (clean_cloud_path(old), clean_cloud_path(new));
    core.rclone.check_can_write(remote, &b)?;
    core.rclone.run(&["moveto".into(), format!("{remote}:{a}"), format!("{remote}:{b}")], Duration::from_secs(600)).await?;
    core.logs.info(tr!("שם פריט ענן שונה: {b}", "Renamed to {b}"));
    Ok(true)
}

/// Several local items into one folder ("new folder with selection"). Same as Electron: local only.
pub async fn move_items(sources: Vec<String>, target: &str, remote: Option<String>) -> Value {
    let dst = resolve_local(target, remote.as_deref());
    let res: Result<(), String> = async {
        tokio::fs::create_dir_all(&dst).await.map_err(|e| e.to_string())?;
        for s in sources {
            let src = resolve_local(&s, remote.as_deref());
            if !src.exists() {
                continue;
            }
            let Some(name) = src.file_name() else { continue };
            let to = dst.join(name);
            if to.exists() {
                return Err(tr!("כבר קיים פריט בשם \"{}\" ביעד", "\"{}\" already exists in the target folder", name.to_string_lossy()));
            }
            tokio::fs::rename(&src, &to).await.map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    .await;
    match res {
        Ok(()) => json!({ "success": true }),
        Err(e) => json!({ "success": false, "error": e }),
    }
}

pub async fn share_link(core: &Core, remote: &str, file: &str, is_dir: Option<bool>) -> Value {
    if remote.is_empty() || is_local_remote(remote) {
        return json!({ "success": false, "error": "Public links are only available for cloud remotes." });
    }
    if !core.rclone.detected() {
        return json!({ "success": false, "error": "Rclone is not available." });
    }
    let clean = clean_cloud_path(file);
    let rclone = core.rclone.clone();
    let t = format!("{remote}:{clean}");
    let res = core
        .via("operations/publiclink", json!({ "fs": format!("{remote}:"), "remote": clean }), Duration::from_secs(30), async move {
            let out = rclone.run(&["link".into(), t], Duration::from_secs(30)).await?;
            let url = out.stdout.lines().map(str::trim).find(|l| (l.starts_with("https://") || l.starts_with("http://")) && !l.contains(char::is_whitespace));
            Ok(json!({ "url": url }))
        })
        .await;
    match res {
        Ok(v) => match v.get("url").and_then(Value::as_str).filter(|u| u.starts_with("http://") || u.starts_with("https://")) {
            // removes only Google's ?usp=... tracking, never other parameters
            Some(u) => json!({ "success": true, "url": crate::share_link::clean(u, is_dir) }),
            None => json!({ "success": false, "error": "Could not create a public link." }),
        },
        Err(e) => json!({ "success": false, "error": e.trim() }),
    }
}
