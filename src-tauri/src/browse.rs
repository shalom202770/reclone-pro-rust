//! Accounts, folder listings and free space (port of `listRemotes`, `listItems`, `listLocalItems`,
//! `getStorageUsage` in `electron/rclone.ts`).

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::core::Core;
use crate::paths::{clean_cloud_path, guess_mime, home_dir, is_local_remote, iso_time, permission_error, sanitize_local_path};
use crate::types::{RcloneItem, RemoteInfo, RemoteStorageInfo};

fn remote_info(name: &str, kind: &str) -> RemoteInfo {
    let union = kind == "union";
    RemoteInfo {
        name: name.to_string(),
        kind: kind.to_string(),
        icon: if union { "layers" } else { "cloud" }.into(),
        is_local: false,
        is_union: Some(union),
        is_shared_drive: false,
        is_shared_with_me: false,
    }
}

/// "This computer" first, then every rclone account with its type.
pub async fn list_remotes(core: &Core) -> Vec<RemoteInfo> {
    let mut remotes = vec![RemoteInfo { name: "Local Mac".into(), kind: "local".into(), icon: "laptop".into(), is_local: true, is_union: None, is_shared_drive: false, is_shared_with_me: false }];
    if core.rclone.detected() {
        match core.rclone.run(&["listremotes".into(), "--long".into()], Duration::from_secs(30)).await {
            Ok(out) => {
                for line in out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
                    // "name:   type" — the name may contain spaces, the type never does
                    let (name, kind) = match line.rsplit_once(char::is_whitespace) {
                        Some((n, t)) if n.trim_end().ends_with(':') => (n.trim_end().trim_end_matches(':'), t.trim()),
                        _ => (line.trim_end_matches(':'), "cloud"),
                    };
                    if !name.is_empty() {
                        remotes.push(remote_info(name, if kind.is_empty() { "cloud" } else { kind }));
                    }
                }
            }
            Err(_) => match core.rclone.run(&["listremotes".into()], Duration::from_secs(30)).await {
                Ok(out) => {
                    for line in out.stdout.lines().map(str::trim).filter(|l| !l.is_empty()) {
                        let mut r = remote_info(line.trim_end_matches(':'), "cloud");
                        r.is_union = None;
                        remotes.push(r);
                    }
                }
                Err(e) => core.logs.error(tr!("שגיאה בקריאת remotes מ-Rclone: {e}", "Could not read the account list from rclone: {e}")),
            },
        }
    }
    // straight from rclone.conf when rclone gave nothing
    if remotes.len() == 1 {
        if let Ok(text) = std::fs::read_to_string(core.rclone.config_path()) {
            let mut section: Option<String> = None;
            let mut kind = "cloud".to_string();
            let flush = |section: &Option<String>, kind: &str, remotes: &mut Vec<RemoteInfo>| {
                if let Some(s) = section {
                    if !remotes.iter().any(|r| &r.name == s) {
                        remotes.push(remote_info(s, kind));
                    }
                }
            };
            for line in text.lines().map(str::trim) {
                if line.starts_with('[') && line.ends_with(']') {
                    flush(&section, &kind, &mut remotes);
                    section = Some(line[1..line.len() - 1].to_string());
                    kind = "cloud".into();
                } else if let Some(v) = line.strip_prefix("type").map(str::trim_start).and_then(|r| r.strip_prefix('=')) {
                    kind = v.trim().to_string();
                }
            }
            flush(&section, &kind, &mut remotes);
        }
    }
    for r in remotes.iter_mut().filter(|r| r.kind == "drive") {
        let conf = core.rclone.remote_config(&r.name).unwrap_or_default();
        r.is_shared_drive = conf.get("team_drive").is_some_and(|v| !v.is_empty());
        r.is_shared_with_me = conf.get("shared_with_me").is_some_and(|v| v == "true");
    }
    remotes
}

fn list_local(dir: &Path, show_hidden: bool) -> Result<Vec<RcloneItem>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| permission_error(dir, &e))?;
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".DS_Store" || (!show_hidden && name.starts_with('.')) {
            continue;
        }
        let full = entry.path();
        let path = full.to_string_lossy().into_owned();
        // follows links like Node's fs.stat; a broken link or a file we may not read is still listed
        match std::fs::metadata(&full) {
            Ok(m) => {
                let is_dir = m.is_dir();
                items.push(RcloneItem {
                    mime_type: Some(if is_dir { "inode/directory".into() } else { guess_mime(&name).into() }),
                    size: if is_dir { 0 } else { m.len() as i64 },
                    mod_time: m.modified().map(iso_time).unwrap_or_else(|_| iso_time(std::time::SystemTime::now())),
                    is_dir,
                    path,
                    name,
                    id: None,
                });
            }
            Err(_) => items.push(RcloneItem {
                is_dir: entry.file_type().map(|t| t.is_dir()).unwrap_or(false),
                path,
                name,
                size: 0,
                mime_type: None,
                mod_time: iso_time(std::time::SystemTime::now()),
                id: None,
            }),
        }
    }
    Ok(items)
}

pub async fn list_items(core: &Core, remote: &str, dir: &str, show_hidden: bool) -> Result<Vec<RcloneItem>, String> {
    if is_local_remote(remote) {
        let target = sanitize_local_path(if dir.is_empty() { "~" } else { dir });
        let res = tauri::async_runtime::spawn_blocking(move || list_local(&target, show_hidden)).await.map_err(|e| e.to_string())?;
        if let Err(e) = &res {
            core.logs.error(e.clone());
        }
        return res;
    }
    if !core.rclone.detected() {
        return Err(tr!("Rclone אינו זמין עבור פריטי ענן ({remote}).", "rclone is not available for cloud items ({remote})."));
    }
    let clean = clean_cloud_path(dir);
    let full = if clean.is_empty() { format!("{remote}:") } else { format!("{remote}:{clean}") };
    core.logs.command(format!("{} lsjson \"{full}\" --max-depth 1", core.rclone.path()));
    // No --fast-list: with --max-depth 1 it still walks the whole drive.
    let rclone = core.rclone.clone();
    let full_c = full.clone();
    let listed = core
        .via(
            "operations/list",
            json!({ "fs": format!("{remote}:"), "remote": clean, "opt": { "recurse": false } }),
            Duration::from_secs(120),
            async move {
                let out = rclone.run(&["lsjson".into(), full_c, "--max-depth".into(), "1".into()], Duration::from_secs(120)).await?;
                let list: Value = serde_json::from_str(&out.stdout).map_err(|e| e.to_string())?;
                // the command line answers relative to the folder; mark it so the paths get the folder in front
                Ok(json!({ "list": list, "relative": true }))
            },
        )
        .await
        .inspect_err(|e| core.logs.error(tr!("שגיאה בטעינת קבצים מ-{remote}: {e}", "Could not list files in {remote}: {e}")))?;
    let relative = listed.get("relative").and_then(Value::as_bool).unwrap_or(false);
    let raw: Vec<RcloneItem> = serde_json::from_value(listed.get("list").cloned().unwrap_or(Value::Array(vec![]))).map_err(|e| e.to_string())?;
    let items = raw
        .into_iter()
        .filter(|i| show_hidden || !i.name.starts_with('.'))
        .map(|mut i| {
            let rel = i.path.replace('\\', "/").trim_start_matches('/').to_string();
            let rel = if rel.is_empty() { i.name.clone() } else { rel };
            // the engine's paths already start at the account root; the command line's start at the folder
            i.path = if relative && !clean.is_empty() { format!("{clean}/{rel}") } else { rel };
            i
        })
        .collect();
    Ok(items)
}

#[cfg(unix)]
pub fn disk_space(path: &Path) -> Option<RemoteStorageInfo> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs writes into the zeroed struct we own; the path is a valid C string
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let block = s.f_frsize as f64;
    let total = s.f_blocks as f64 * block;
    let free = s.f_bavail as f64 * block;
    Some(RemoteStorageInfo { total, used: total - free, free, trashed: None })
}

#[cfg(windows)]
pub fn disk_space(path: &Path) -> Option<RemoteStorageInfo> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: valid NUL-terminated wide string and out-pointers to our locals
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok == 0 {
        return None;
    }
    Some(RemoteStorageInfo { total: total as f64, used: (total - free) as f64, free: avail as f64, trashed: None })
}

pub async fn storage_usage(core: &Core, remote: &str) -> RemoteStorageInfo {
    if matches!(remote, "Local Mac" | "local" | "") {
        return disk_space(&home_dir()).unwrap_or_default();
    }
    if !core.rclone.detected() {
        return RemoteStorageInfo::default();
    }
    let rclone = core.rclone.clone();
    let target = format!("{remote}:");
    let t = target.clone();
    let res = core
        .via("operations/about", json!({ "fs": target }), Duration::from_secs(45), async move {
            let out = rclone.run(&["about".into(), t, "--json".into()], Duration::from_secs(45)).await?;
            serde_json::from_str::<Value>(&out.stdout).map_err(|e| e.to_string())
        })
        .await;
    match res {
        Ok(j) => {
            let n = |k: &str| j.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            RemoteStorageInfo { total: n("total"), used: n("used"), free: n("free"), trashed: Some(n("trashed")) }
        }
        Err(e) => {
            core.logs.warn(tr!("לא ניתן לחשב נפח עבור {remote}: {e}", "Could not read free space of {remote}: {e}"));
            RemoteStorageInfo::default()
        }
    }
}
