//! Quick Look data (`getPreview`) and list / grid thumbnails (`getThumbnailUrl`), ported from `electron/main.ts`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::process::Command;

use crate::core::Core;
use crate::paths::{ext_lower, friendly_exec_error, is_local_remote, sha_hex};
use crate::stream::{cloud_url, local_url};

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub too_big: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsupported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn kind_of(ext: &str) -> Option<&'static str> {
    const IMAGE: &[&str] = &[".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp", ".ico", ".avif"];
    const CONVERT: &[&str] = &[".heic", ".heif", ".tif", ".tiff", ".cr2", ".cr3", ".nef", ".arw", ".dng", ".raf", ".orf", ".rw2", ".psd"];
    const VIDEO: &[&str] = &[".mp4", ".m4v", ".mov", ".webm", ".mkv", ".ogv"];
    const AUDIO: &[&str] = &[".mp3", ".m4a", ".aac", ".wav", ".flac", ".ogg", ".opus"];
    const TEXT: &[&str] = &[
        ".txt", ".md", ".json", ".csv", ".tsv", ".log", ".xml", ".yaml", ".yml", ".ini", ".conf", ".cfg", ".js", ".jsx", ".ts", ".tsx", ".py", ".go", ".rs", ".html", ".css",
        ".sh", ".java", ".c", ".cpp", ".h", ".swift", ".php", ".rb", ".sql", ".srt", ".vtt", ".example",
    ];
    [("image", IMAGE), ("convert", CONVERT), ("video", VIDEO), ("audio", AUDIO), ("pdf", &[".pdf"][..]), ("text", TEXT)]
        .into_iter()
        .find(|(_, set)| set.contains(&ext))
        .map(|(k, _)| k)
}

/// Biggest file copied from the cloud only to look at it; bigger ones are offered as "open" instead.
fn cloud_max(kind: &str) -> f64 {
    match kind {
        "image" => 60e6,
        "convert" => 120e6,
        "video" => 400e6,
        "audio" => 120e6,
        "pdf" => 80e6,
        _ => 4e6,
    }
}

/// Run a helper program (ffmpeg, sips, qlmanage); true when it finished well within the time limit.
async fn run_ok(bin: &str, args: &[&str], timeout: Duration) -> bool {
    let mut c = Command::new(bin);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000);
    }
    matches!(tokio::time::timeout(timeout, c.status()).await, Ok(Ok(s)) if s.success())
}

/// The ffmpeg to run: the app's own download, then one installed on the computer, then the bare name (PATH).
pub fn ffmpeg_path(data_dir: &Path) -> String {
    let exe = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let own = data_dir.join("bin").join("ffmpeg").join(exe);
    if own.exists() {
        return own.to_string_lossy().into_owned();
    }
    let home = crate::paths::home_dir();
    let candidates: Vec<PathBuf> = if cfg!(windows) {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into());
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        vec![
            PathBuf::from(pf).join("ffmpeg").join("bin").join(exe),
            PathBuf::from(local).join("Microsoft").join("WinGet").join("Links").join(exe),
            home.join("scoop").join("shims").join(exe),
            PathBuf::from("C:\\ProgramData\\chocolatey\\bin\\ffmpeg.exe"),
        ]
    } else {
        vec![
            "/opt/homebrew/bin/ffmpeg".into(),
            "/usr/local/bin/ffmpeg".into(),
            "/usr/bin/ffmpeg".into(),
            "/snap/bin/ffmpeg".into(),
            home.join(".local/bin/ffmpeg"),
        ]
    };
    candidates.into_iter().find(|p| p.exists()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| exe.into())
}

fn local_abs(remote: &str, file: &str) -> PathBuf {
    let p = PathBuf::from(file);
    if p.is_absolute() {
        return p;
    }
    if remote == "Local Mac" || remote.is_empty() || !is_local_remote(remote) {
        crate::paths::home_dir().join(file)
    } else {
        PathBuf::from(remote).join(file)
    }
}

pub async fn get_preview(core: &Core, remote: &str, file: &str, size: Option<f64>) -> Preview {
    let ext = ext_lower(file);
    let Some(kind) = kind_of(&ext) else { return Preview { kind: "none", ..Default::default() } };
    let res: Result<Preview, String> = async {
        tokio::fs::create_dir_all(&core.preview_dir).await.map_err(|e| e.to_string())?;
        let abs = if is_local_remote(remote) {
            local_abs(remote, file)
        } else {
            // video, sound, PDF and pictures are streamed (starts at once, any size); the rest is copied first
            if matches!(kind, "video" | "audio" | "pdf" | "image") && core.engine.usable() && core.engine.serve_endpoint().await.is_some() {
                crate::stream::forget_if_old(remote, file);
                return Ok(Preview { kind, url: Some(cloud_url(remote, file)), ..Default::default() });
            }
            if size.unwrap_or(0.0) > cloud_max(kind) {
                return Ok(Preview { kind, too_big: Some(true), ..Default::default() });
            }
            let key = sha_hex(&format!("{remote}:{file}:{}", size.map(|s| s.to_string()).unwrap_or_default()));
            let abs = core.preview_dir.join(format!("{key}{ext}"));
            if !abs.exists() {
                let part = PathBuf::from(format!("{}.part", abs.display()));
                core.rclone
                    .run(&["copyto".into(), format!("{remote}:{file}"), part.to_string_lossy().into_owned()], Duration::from_secs(600))
                    .await?;
                tokio::fs::rename(&part, &abs).await.map_err(|e| e.to_string())?;
            }
            abs
        };
        if kind == "text" {
            let data = tokio::fs::read(&abs).await.map_err(|e| e.to_string())?;
            let cap = 256 * 1024;
            let truncated = data.len() > cap;
            let text = String::from_utf8_lossy(&data[..data.len().min(cap)]).into_owned();
            return Ok(Preview { kind, text: Some(text), truncated: Some(truncated), ..Default::default() });
        }
        if kind == "convert" {
            // camera RAW, HEIC, TIFF, PSD: a JPEG made by macOS (sips), cached by path and date
            if !cfg!(target_os = "macos") {
                return Ok(Preview { kind, unsupported: Some(true), ..Default::default() });
            }
            let mtime = std::fs::metadata(&abs).and_then(|m| m.modified()).map(crate::paths::iso_time).unwrap_or_default();
            let out = core.preview_dir.join(format!("{}.jpg", sha_hex(&format!("{}:{mtime}", abs.display()))));
            if !out.exists() {
                let o = Command::new("/usr/bin/sips")
                    .args(["-s", "format", "jpeg", "-Z", "2400"])
                    .arg(&abs)
                    .arg("--out")
                    .arg(&out)
                    .stdin(Stdio::null())
                    .output()
                    .await
                    .map_err(|e| e.to_string())?;
                if !o.status.success() {
                    return Err(friendly_exec_error(&String::from_utf8_lossy(&o.stderr), "sips failed"));
                }
            }
            return Ok(Preview { kind: "image", url: Some(local_url(&out.to_string_lossy())), ..Default::default() });
        }
        Ok(Preview { kind, url: Some(local_url(&abs.to_string_lossy())), ..Default::default() })
    }
    .await;
    res.unwrap_or_else(|e| Preview { kind, error: Some(e), ..Default::default() })
}

const IMAGE_EXTS: &[&str] = &[".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp", ".ico"];
const VIDEO_EXTS: &[&str] = &[".mp4", ".mov", ".m4v", ".webm", ".mkv", ".avi"];

fn cloud_thumb_key(remote: &str, file: &str, file_id: Option<&str>) -> String {
    match file_id {
        Some(id) => format!("cloud_{}", id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect::<String>()),
        None => format!("cloud_{}", sha_hex(&format!("{remote}:{file}"))),
    }
}

/// A cloud picture was replaced by the app: remember the new one as its thumbnail (Google needs a while to make its own).
pub async fn replace_cloud_thumb(core: &Core, remote: &str, file: &str, file_id: Option<&str>, bytes: &[u8]) {
    let _ = tokio::fs::create_dir_all(&core.thumb_dir).await;
    let _ = tokio::fs::remove_file(core.thumb_dir.join(format!("{}.jpg", cloud_thumb_key(remote, file, None)))).await;
    let cached = core.thumb_dir.join(format!("{}.jpg", cloud_thumb_key(remote, file, file_id)));
    if IMAGE_EXTS.contains(&ext_lower(file).as_str()) && bytes.len() <= 20 * 1024 * 1024 {
        let _ = tokio::fs::write(&cached, bytes).await;
    } else {
        let _ = tokio::fs::remove_file(&cached).await;
    }
}

/// A small picture for the list / grid, or `None` (the file icon is shown).
pub async fn thumbnail(core: &Core, remote: &str, file: &str, file_id: Option<String>) -> Option<String> {
    let _ = tokio::fs::create_dir_all(&core.thumb_dir).await;
    let dir = &core.thumb_dir;
    let url = |p: &Path| Some(local_url(&p.to_string_lossy()));

    if remote == "Local Mac" || remote.starts_with('/') {
        let abs = local_abs(remote, file);
        let meta = tokio::fs::metadata(&abs).await.ok()?;
        if meta.is_dir() {
            return None;
        }
        let ext = ext_lower(&abs.to_string_lossy());
        if IMAGE_EXTS.contains(&ext.as_str()) {
            return url(&abs);
        }
        let mtime = meta.modified().map(crate::paths::iso_time).unwrap_or_default();
        let hash = sha_hex(&format!("{}:{mtime}", abs.display()));
        let abs_s = abs.to_string_lossy().into_owned();
        let quicklook = |out: PathBuf| {
            let abs_s = abs_s.clone();
            async move {
                if !cfg!(target_os = "macos") {
                    return None;
                }
                let dir_s = dir.to_string_lossy().into_owned();
                if !run_ok("/usr/bin/qlmanage", &["-t", "-s", "320", "-o", &dir_s, &abs_s], Duration::from_secs(4)).await {
                    return None;
                }
                let made = dir.join(format!("{}.png", Path::new(&abs_s).file_name()?.to_string_lossy()));
                if !made.exists() {
                    return None;
                }
                match tokio::fs::rename(&made, &out).await {
                    Ok(()) => Some(out),
                    Err(_) => Some(made),
                }
            }
        };
        if VIDEO_EXTS.contains(&ext.as_str()) {
            let out = dir.join(format!("video_{hash}.jpg"));
            if out.exists() {
                return url(&out);
            }
            let ff = ffmpeg_path(core.rclone.data_dir());
            let out_s = out.to_string_lossy().into_owned();
            for at in ["00:00:01", "00:00:00"] {
                if run_ok(&ff, &["-y", "-ss", at, "-i", &abs_s, "-vframes", "1", "-vf", "scale=320:-1", "-update", "1", &out_s], Duration::from_secs(4)).await && out.exists() {
                    return url(&out);
                }
            }
            return quicklook(out).await.and_then(|p| url(&p));
        }
        if ext == ".pdf" {
            let out = dir.join(format!("pdf_{hash}.png"));
            if out.exists() {
                return url(&out);
            }
            return quicklook(out).await.and_then(|p| url(&p));
        }
        if ext == ".heic" || ext == ".heif" {
            let out = dir.join(format!("heic_{hash}.jpg"));
            if out.exists() {
                return url(&out);
            }
            if cfg!(target_os = "macos") && run_ok("/usr/bin/sips", &["-s", "format", "jpeg", &abs_s, "--out", &out.to_string_lossy()], Duration::from_secs(4)).await && out.exists() {
                return url(&out);
            }
        }
        return None;
    }

    // cloud: a Google Drive thumbnail, or for other providers a copy of the picture itself
    let key = cloud_thumb_key(remote, file, file_id.as_deref());
    let cached = dir.join(format!("{key}.jpg"));
    if cached.exists() {
        return url(&cached);
    }
    if let Some(conf) = core.rclone.remote_config(remote).filter(|c| c.get("type").map(String::as_str) == Some("drive")) {
        let token = conf.get("token").and_then(|t| serde_json::from_str::<Value>(t).ok()).and_then(|t| t.get("access_token").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
        let mut target = file_id.as_deref().map(|i| i.split('\t').next().unwrap_or("").trim().to_string()).filter(|s| !s.is_empty());
        if target.is_none() {
            if let Ok(o) = core.rclone.run(&["lsjson".into(), format!("{remote}:{file}")], Duration::from_secs(20)).await {
                target = serde_json::from_str::<Value>(&o.stdout)
                    .ok()
                    .and_then(|v| v.get(0).and_then(|i| i.get("ID")).and_then(Value::as_str).map(|s| s.split('\t').next().unwrap_or("").trim().to_string()));
            }
        }
        if let (Some(id), false) = (target, token.is_empty()) {
            let http = core.engine.http();
            let meta = http
                .get(format!("https://www.googleapis.com/drive/v3/files/{id}?fields=id,thumbnailLink&supportsAllDrives=true"))
                .bearer_auth(&token)
                .timeout(Duration::from_secs(15))
                .send()
                .await
                .ok()
                .filter(|r| r.status().is_success());
            if let Some(link) = match meta {
                Some(r) => r.json::<Value>().await.ok().and_then(|v| v.get("thumbnailLink").and_then(Value::as_str).map(str::to_string)),
                None => None,
            } {
                // ask for a 320 px picture: "=s220" → "=s320"
                let high = match link.rfind("=s") {
                    Some(pos) if link[pos + 2..].chars().take_while(char::is_ascii_digit).count() > 0 => {
                        let digits = link[pos + 2..].chars().take_while(char::is_ascii_digit).count();
                        format!("{}=s320{}", &link[..pos], &link[pos + 2 + digits..])
                    }
                    _ => link.clone(),
                };
                if high.starts_with("https://") {
                    if let Ok(r) = http.get(&high).timeout(Duration::from_secs(15)).send().await {
                        if r.status().is_success() {
                            if let Ok(bytes) = r.bytes().await {
                                if tokio::fs::write(&cached, &bytes).await.is_ok() {
                                    return url(&cached);
                                }
                            }
                        }
                    }
                    return Some(high);
                }
            }
        }
    }
    if IMAGE_EXTS.contains(&ext_lower(file).as_str()) {
        let ok = core.rclone.run(&["copyto".into(), format!("{remote}:{file}"), cached.to_string_lossy().into_owned()], Duration::from_secs(6)).await.is_ok();
        if ok && cached.exists() {
            return url(&cached);
        }
    }
    None
}
