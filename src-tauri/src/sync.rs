//! Folder sync, step one: a dry run that shows what would be copied, updated and deleted. Nothing is changed.
//! Port of `previewSync` / `cancelSyncPreview` in `electron/rclone.ts`.
//! `--combined -` prints one line per file ("+ new", "* changed", "- only in target", "= same"); the JSON log on
//! stderr gives the sizes.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::core::Core;
use crate::logs::show_args;
use crate::paths::{filter_args, rclone_target, sync_problem};
use crate::types::{SyncFilters, SyncMode, SyncPreview, SyncPreviewEntry};

const LIMIT: usize = 2000;

#[allow(clippy::too_many_arguments)]
pub async fn preview(
    core: &Core,
    id: String,
    src_remote: String,
    src_path: String,
    dst_remote: String,
    dst_path: String,
    mode: SyncMode,
    checksum: bool,
    filters: Option<SyncFilters>,
) -> SyncPreview {
    let mut res = SyncPreview::default();
    if let Some(p) = sync_problem(&src_remote, &src_path, &dst_remote, &dst_path, mode) {
        res.error = Some(format!("blocked:{p}"));
        return res;
    }
    if !core.rclone.detected() {
        res.error = Some("Rclone is not available".into());
        return res;
    }
    if !crate::paths::is_local_remote(&dst_remote) && crate::paths::clean_cloud_path(&dst_path).is_empty() {
        if let Err(e) = core.rclone.check_can_write(&dst_remote, "") {
            res.error = Some(e);
            return res;
        }
    }
    let verb = match mode {
        SyncMode::Mirror => "sync",
        SyncMode::Move => "move",
        SyncMode::Update => "copy",
    };
    let mut args: Vec<String> = vec![
        verb.into(),
        rclone_target(&src_remote, &src_path),
        rclone_target(&dst_remote, &dst_path),
        "--dry-run".into(),
        "--combined".into(),
        "-".into(),
        "--use-json-log".into(),
        "--fast-list".into(),
        "--checkers=16".into(),
    ];
    args.extend(filter_args(filters.as_ref()));
    if checksum {
        args.push("--checksum".into());
    }
    core.logs.command(show_args(&core.rclone.path(), &args));

    let mut cmd = core.rclone.command(&args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            res.error = Some(e.to_string());
            return res;
        }
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    if let (Some(pid), Ok(mut map)) = (child.id(), core.sync_previews.lock()) {
        let flag = cancelled.clone();
        map.insert(
            id.clone(),
            Box::new(move || {
                flag.store(true, Ordering::SeqCst);
                crate::transfers::proc_ctl::terminate(pid);
            }),
        );
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_task = tauri::async_runtime::spawn(async move {
        let mut lines_out = Vec::new();
        if let Some(s) = stdout {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                lines_out.push(l);
            }
        }
        lines_out
    });
    let err_task = tauri::async_runtime::spawn(async move {
        let mut sizes: HashMap<String, f64> = HashMap::new();
        let mut del_dirs = Vec::new();
        let mut err_tail = String::new();
        if let Some(s) = stderr {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if !line.starts_with('{') {
                    if !line.trim().is_empty() {
                        err_tail = line.trim().to_string();
                    }
                    continue;
                }
                let Ok(j) = serde_json::from_str::<Value>(&line) else { continue };
                let skipped = j.get("skipped").and_then(Value::as_str);
                let object = j.get("object").and_then(Value::as_str);
                if skipped == Some("remove directory") && mode == SyncMode::Mirror {
                    if let Some(o) = object {
                        del_dirs.push(o.to_string());
                    }
                    continue;
                }
                if let (Some(k @ ("copy" | "delete")), Some(o), Some(size)) = (skipped, object, j.get("size").and_then(Value::as_f64)) {
                    sizes.insert(format!("{k}|{o}"), size);
                    continue;
                }
                if j.get("level").and_then(Value::as_str) == Some("error") {
                    if let Some(m) = j.get("msg").and_then(Value::as_str) {
                        err_tail = m.to_string();
                    }
                }
            }
        }
        (sizes, del_dirs, err_tail)
    });

    let status = child.wait().await;
    let out_lines = out_task.await.unwrap_or_default();
    let (sizes, del_dirs, err_tail) = err_task.await.unwrap_or_default();
    if let Ok(mut map) = core.sync_previews.lock() {
        map.remove(&id);
    }

    for line in out_lines {
        let b = line.as_bytes();
        if b.len() < 3 || b[1] != b' ' {
            continue;
        }
        let p = line[2..].to_string();
        let list = match b[0] {
            b'+' => "copy",
            b'*' => "update",
            b'-' if mode == SyncMode::Mirror => "del",
            b'=' => "same",
            _ => continue,
        };
        match list {
            "copy" => res.counts.copy += 1,
            "update" => res.counts.update += 1,
            "del" => res.counts.del += 1,
            _ => {
                res.counts.same += 1;
                continue;
            }
        }
        let arr = match list {
            "copy" => &mut res.copy,
            "update" => &mut res.update,
            _ => &mut res.del,
        };
        if arr.len() < LIMIT {
            arr.push(SyncPreviewEntry { path: p, size: -1.0 });
        } else {
            res.truncated = true;
        }
    }
    res.del_dirs = del_dirs.into_iter().take(LIMIT).collect();
    for (list, kind) in [(&mut res.copy, "copy"), (&mut res.update, "copy"), (&mut res.del, "delete")] {
        for e in list.iter_mut() {
            if let Some(n) = sizes.get(&format!("{kind}|{}", e.path)) {
                e.size = *n;
            }
        }
    }
    for (key, n) in &sizes {
        let (kind, p) = key.split_once('|').unwrap_or(("", key));
        if kind == "delete" {
            res.bytes.del += n;
        } else if res.update.iter().any(|e| e.path == p) {
            res.bytes.update += n;
        } else {
            res.bytes.copy += n;
        }
    }
    if cancelled.load(Ordering::SeqCst) {
        res.error = Some("cancelled".into());
        return res;
    }
    match status {
        Ok(s) if s.success() => {}
        Ok(s) => res.error = Some(if err_tail.is_empty() { format!("rclone exit {}", s.code().unwrap_or(-1)) } else { err_tail }),
        Err(e) => res.error = Some(e.to_string()),
    }
    res
}

pub fn cancel(core: &Core, id: &str) {
    let stop = core.sync_previews.lock().ok().and_then(|mut m| m.remove(id));
    if let Some(stop) = stop {
        stop();
    }
}
