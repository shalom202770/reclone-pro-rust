//! Search by name across a whole account or folder (port of `searchFiles` in `electron/rclone.ts`).
//! Results stream in batches while the tree is walked, so the first hits show up at once even on a huge drive.
//! Batches go through the page's search channel; the end is the `search:done` event.

use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::Emitter;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::core::Core;
use crate::logs::show_args;
use crate::paths::{clean_cloud_path, is_local_remote, iso_time, sanitize_local_path};
use crate::types::RcloneItem;

/// The page's one search channel (registered at start-up).
pub static CHANNEL: Mutex<Option<Channel<Value>>> = Mutex::new(None);

fn send_batch(core: &Core, id: &str, items: Vec<RcloneItem>) {
    if items.is_empty() {
        return;
    }
    let payload = json!({ "id": id, "items": items });
    let sent = CHANNEL.lock().ok().and_then(|c| c.as_ref().map(|ch| ch.send(payload.clone()).is_ok())).unwrap_or(false);
    if !sent {
        let _ = core.app.emit("search:batch", payload);
    }
}

fn done(core: &Core, id: &str, stopped: bool, error: Option<String>) {
    // only the first end counts (same rule as Electron: the entry is removed once)
    let removed = core.searches.lock().map(|mut m| m.remove(id).is_some()).unwrap_or(false);
    if !removed {
        return;
    }
    let payload = if stopped {
        json!({ "id": id, "cancelled": true })
    } else if let Some(e) = error {
        json!({ "id": id, "error": e })
    } else {
        json!({ "id": id })
    };
    let _ = core.app.emit("search:done", payload);
}

/// Escapes rclone filter wildcards so the term is matched literally.
fn glob_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | ']' | '{' | '}') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub fn start(core: Arc<Core>, id: String, remote: String, dir: String, term: String) {
    let needle = term.trim().to_string();
    if needle.is_empty() {
        let _ = core.app.emit("search:done", json!({ "id": id }));
        return;
    }
    let stopped = Arc::new(AtomicBool::new(false));

    if is_local_remote(&remote) {
        let root = sanitize_local_path(if dir.is_empty() { "~" } else { &dir });
        let flag = stopped.clone();
        if let Ok(mut m) = core.searches.lock() {
            m.insert(id.clone(), Box::new(move || flag.store(true, Ordering::SeqCst)));
        }
        let low = needle.to_lowercase();
        tauri::async_runtime::spawn_blocking(move || {
            let mut batch = Vec::new();
            let mut stack = vec![root];
            while let Some(d) = stack.pop() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(entries) = std::fs::read_dir(&d) else { continue };
                for e in entries.flatten() {
                    if stopped.load(Ordering::SeqCst) {
                        break;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let Ok(ft) = e.file_type() else { continue };
                    let full = e.path();
                    if ft.is_dir() {
                        stack.push(full.clone());
                    } else if !ft.is_file() {
                        continue;
                    }
                    if !name.to_lowercase().contains(&low) {
                        continue;
                    }
                    let meta = std::fs::metadata(&full).ok();
                    batch.push(RcloneItem {
                        path: full.to_string_lossy().into_owned(),
                        name,
                        size: if ft.is_dir() { 0 } else { meta.as_ref().map(|m| m.len() as i64).unwrap_or(0) },
                        mod_time: iso_time(meta.and_then(|m| m.modified().ok()).unwrap_or_else(std::time::SystemTime::now)),
                        is_dir: ft.is_dir(),
                        mime_type: None,
                        id: None,
                    });
                    if batch.len() >= 25 {
                        send_batch(&core, &id, std::mem::take(&mut batch));
                    }
                }
            }
            send_batch(&core, &id, batch);
            done(&core, &id, stopped.load(Ordering::SeqCst), None);
        });
        return;
    }

    if !core.rclone.detected() {
        let _ = core.app.emit("search:done", json!({ "id": id, "error": "Rclone is not available" }));
        return;
    }
    let clean = clean_cloud_path(&dir);
    let target = if clean.is_empty() { format!("{remote}:") } else { format!("{remote}:{clean}") };
    let args: Vec<String> = vec![
        "lsf".into(),
        target,
        "-R".into(),
        "--format".into(),
        "pst".into(),
        "--separator".into(),
        "\t".into(),
        "--ignore-case".into(),
        "--include".into(),
        format!("*{}*", glob_escape(&needle)),
    ];
    core.logs.command(show_args(&core.rclone.path(), &args));
    let mut cmd = core.rclone.command(&args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = core.app.emit("search:done", json!({ "id": id, "error": e.to_string() }));
            return;
        }
    };
    let pid = child.id().unwrap_or(0);
    let flag = stopped.clone();
    if let Ok(mut m) = core.searches.lock() {
        m.insert(
            id.clone(),
            Box::new(move || {
                flag.store(true, Ordering::SeqCst);
                crate::transfers::proc_ctl::terminate(pid);
            }),
        );
    }
    let low = needle.to_lowercase();
    tauri::async_runtime::spawn(async move {
        let to_item = |line: &str| -> Option<RcloneItem> {
            let mut parts = line.splitn(3, '\t');
            let (p, s, t) = (parts.next()?, parts.next()?, parts.next()?);
            let mut rel = p.replace('\\', "/");
            let is_dir = rel.ends_with('/');
            if is_dir {
                rel.pop();
            }
            let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
            // rclone also lists folders that only lead to a match: keep real name matches only
            if !name.to_lowercase().contains(&low) {
                return None;
            }
            let when = chrono::NaiveDateTime::parse_from_str(t.trim(), "%Y-%m-%d %H:%M:%S")
                .ok()
                .and_then(|n| n.and_local_timezone(chrono::Local).single())
                .map(|d| d.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
                .unwrap_or_else(|| iso_time(std::time::SystemTime::now()));
            Some(RcloneItem {
                path: if clean.is_empty() { rel } else { format!("{clean}/{rel}") },
                name,
                size: if is_dir { 0 } else { s.trim().parse().unwrap_or(0) },
                mod_time: when,
                is_dir,
                mime_type: None,
                id: None,
            })
        };
        let mut err_tail = String::new();
        let stderr = child.stderr.take();
        let err_task = tauri::async_runtime::spawn(async move {
            let mut tail = String::new();
            if let Some(s) = stderr {
                let mut lines = BufReader::new(s).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    if !l.trim().is_empty() {
                        tail = l.trim().to_string();
                    }
                }
            }
            tail
        });
        let mut pending: Vec<RcloneItem> = Vec::new();
        if let Some(out) = child.stdout.take() {
            let mut lines = BufReader::new(out).lines();
            loop {
                let next = if pending.is_empty() {
                    lines.next_line().await
                } else {
                    match tokio::time::timeout(Duration::from_millis(150), lines.next_line()).await {
                        Ok(r) => r,
                        Err(_) => {
                            send_batch(&core, &id, std::mem::take(&mut pending));
                            continue;
                        }
                    }
                };
                match next {
                    Ok(Some(l)) => {
                        if let Some(item) = to_item(&l) {
                            pending.push(item);
                        }
                        if pending.len() >= 25 {
                            send_batch(&core, &id, std::mem::take(&mut pending));
                        }
                    }
                    _ => break,
                }
            }
        }
        send_batch(&core, &id, pending);
        let status = child.wait().await;
        if let Ok(t) = err_task.await {
            err_tail = t;
        }
        let was_stopped = stopped.load(Ordering::SeqCst);
        let error = match status {
            Ok(s) if s.success() || was_stopped => None,
            Ok(s) => Some(if err_tail.is_empty() { format!("rclone exit {}", s.code().unwrap_or(-1)) } else { err_tail }),
            Err(e) => Some(e.to_string()),
        };
        done(&core, &id, was_stopped, error);
    });
}

/// Stops the walk; the search itself then reports `cancelled` once through `search:done`.
pub fn cancel(core: &Core, id: &str) {
    let stop = core.searches.lock().ok().and_then(|mut m| {
        let stop = m.remove(id)?;
        // keep the id registered so the ending search can report it
        m.insert(id.to_string(), Box::new(|| {}));
        Some(stop)
    });
    if let Some(stop) = stop {
        stop();
    }
}
