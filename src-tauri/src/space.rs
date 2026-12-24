//! Is there room for what is about to be sent? Asked before a transfer starts, so a full account is noticed at once and
//! not as a failed upload. Every size here is a lower bound: what cannot be measured in a few seconds counts as zero,
//! so a warning is shown only when the room is certainly missing.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::browse::{disk_space, storage_usage};
use crate::core::Core;
use crate::paths::{clean_cloud_path, is_local_remote, sanitize_local_path};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceItem {
    src_remote: String,
    src_path: String,
    size: Option<f64>,
    is_dir: Option<bool>,
}

/// The time given to measuring all folders together.
const MEASURE: Duration = Duration::from_secs(4);

/// Bytes in a local file or folder, counted until `until` (links are not followed).
fn local_size(path: &Path, until: Instant) -> u64 {
    let mut sum = 0;
    let mut todo: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(p) = todo.pop() {
        if Instant::now() > until {
            break;
        }
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if m.is_dir() {
            todo.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
        } else if m.is_file() {
            sum += m.len();
        }
    }
    sum
}

/// The nearest folder that exists already: the target itself may be new.
fn existing_parent(path: &Path) -> Option<&Path> {
    path.ancestors().find(|p| p.exists())
}

async fn item_size(core: &Core, it: &SpaceItem, until: Instant) -> f64 {
    if it.is_dir == Some(false) {
        if let Some(s) = it.size.filter(|s| *s > 0.0) {
            return s;
        }
    }
    if is_local_remote(&it.src_remote) {
        let p = sanitize_local_path(&it.src_path);
        return tauri::async_runtime::spawn_blocking(move || local_size(&p, until)).await.unwrap_or(0) as f64;
    }
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return 0.0;
    }
    let target = format!("{}:{}", it.src_remote, clean_cloud_path(&it.src_path));
    let Ok(out) = core.rclone.run(&["size".into(), target, "--json".into(), "--fast-list".into()], left).await else { return 0.0 };
    serde_json::from_str::<Value>(&out.stdout).ok().and_then(|v| v.get("bytes").and_then(Value::as_f64)).unwrap_or(0.0)
}

/// `{ needed, free }` in bytes; `free` is null when it is not known, or when the room is not this account's to count
/// (a shared drive, or folders of other people under "Shared with me").
pub async fn check(core: &Core, dst_remote: &str, dst_path: &str, items: Vec<SpaceItem>) -> Value {
    let free = async {
        if is_local_remote(dst_remote) {
            let p = sanitize_local_path(dst_path);
            return existing_parent(&p).and_then(disk_space).map(|s| s.free);
        }
        let conf = core.rclone.remote_config(dst_remote).unwrap_or_default();
        if conf.get("team_drive").is_some_and(|v| !v.is_empty()) || conf.get("shared_with_me").is_some_and(|v| v == "true") {
            return None;
        }
        let s = storage_usage(core, dst_remote).await;
        (s.total > 0.0).then_some(s.free.max(0.0))
    };
    let needed = async {
        let until = Instant::now() + MEASURE;
        let mut sum = 0.0;
        for it in &items {
            sum += item_size(core, it, until).await;
        }
        sum
    };
    let (free, needed) = tokio::join!(free, needed);
    json!({ "needed": needed, "free": free })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_a_folder_with_everything_inside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::write(dir.path().join("one"), [0u8; 10]).unwrap();
        std::fs::write(dir.path().join("a/b/two"), [0u8; 32]).unwrap();
        let later = Instant::now() + Duration::from_secs(5);
        assert_eq!(local_size(dir.path(), later), 42);
        assert_eq!(local_size(&dir.path().join("one"), later), 10);
        assert_eq!(local_size(&dir.path().join("missing"), later), 0);
    }

    #[test]
    fn a_new_target_uses_the_disk_of_its_nearest_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(existing_parent(&dir.path().join("new/deeper/file.bin")), Some(dir.path()));
        assert!(disk_space(dir.path()).unwrap().free > 0.0);
    }
}
