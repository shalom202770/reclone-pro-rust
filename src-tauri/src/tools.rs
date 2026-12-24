//! File tools: media / image conversion, zip / extract, checksum, item info, duplicate finder. Ports of the
//! `media:convert`, `image:convert`, `archive:*`, `file:checksum`, `file:metadata`, `file:find-duplicates` handlers.
//! Cloud files are copied to a private temp folder with plain ASCII names, worked on there, and the result is
//! uploaded next to the original, so odd characters in real names never reach a helper program.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use sha2::Digest;
use tauri_plugin_notification::NotificationExt;
use tokio::process::Command;

use crate::core::Core;
use crate::files::resolve_local;
use crate::paths::{clean_cloud_path, friendly_exec_error, is_local_remote, iso_time};
use crate::preview::ffmpeg_path;

const FFMPEG_MISSING: &str = "ffmpeg-missing";

#[derive(Debug)]
struct ToolError {
    message: String,
    missing: bool,
}

/// Run a helper program with an argument list (never a shell). Err holds its friendliest error line.
async fn run(bin: &str, args: &[String], cwd: Option<&Path>, envs: &[(&str, &str)], timeout: Duration) -> Result<(), ToolError> {
    let mut c = Command::new(bin);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    for (k, v) in envs {
        c.env(k, v);
    }
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000);
    }
    let out = match tokio::time::timeout(timeout, c.output()).await {
        Err(_) => return Err(ToolError { message: tr!("הפעולה ארכה יותר מדי זמן ובוטלה", "Timed out and cancelled"), missing: false }),
        Ok(Err(e)) => return Err(ToolError { missing: e.kind() == std::io::ErrorKind::NotFound, message: e.to_string() }),
        Ok(Ok(o)) => o,
    };
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let msg = friendly_exec_error(&stderr, &format!("{bin} exit {}", out.status.code().unwrap_or(-1)));
    Err(ToolError { message: msg.chars().take(300).collect(), missing: false })
}

/// PowerShell with the paths in environment variables (never pasted into the script).
async fn ps(script: &str, src: &Path, dst: &Path, timeout: Duration) -> Result<(), ToolError> {
    let args = vec!["-NoProfile".to_string(), "-NonInteractive".into(), "-Command".into(), script.into()];
    run("powershell", &args, None, &[("RC_SRC", &src.to_string_lossy()), ("RC_DST", &dst.to_string_lossy())], timeout).await
}

fn notify(core: &Core, title: &str, body: &str) {
    let _ = core.app.notification().builder().title(title).body(body).show();
}

fn log_fail(core: &Core, label: &str, e: &ToolError) {
    core.logs.error(format!("{label}: {}", e.message));
}

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string())
}

fn temp_work(prefix: &str) -> Result<PathBuf, ToolError> {
    let mut b = [0u8; 6];
    rand::fill(&mut b[..]);
    let p = std::env::temp_dir().join(format!("{prefix}{}", hex::encode(b)));
    std::fs::create_dir_all(&p).map_err(|e| ToolError { message: e.to_string(), missing: false })?;
    Ok(p)
}

/// Old temp folders of zip / extract / convert jobs left by an app that was closed in the middle (older than a day).
pub fn clean_old_temp() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !["reclone-rs-zip-", "reclone-rs-extract-", "reclone-rs-convert-"].iter().any(|p| n.starts_with(p)) {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > Duration::from_secs(24 * 3600));
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn tool_err(e: impl ToString) -> ToolError {
    ToolError { message: e.to_string(), missing: false }
}

async fn rclone_copyto(core: &Core, from: String, to: String, timeout: Duration) -> Result<(), ToolError> {
    if let Some((remote, path)) = to.split_once(':') {
        core.rclone.check_can_write(remote, path).map_err(|message| ToolError { message, missing: false })?;
    }
    core.rclone.run(&["copyto".into(), from, to], timeout).await.map(|_| ()).map_err(tool_err)
}

// ---- conversion ----

fn media_args(input: &Path, output: &Path, preset: &str) -> Option<Vec<String>> {
    let (i, o) = (input.to_string_lossy().into_owned(), output.to_string_lossy().into_owned());
    let v: Vec<&str> = match preset {
        "mp4" => vec!["-i", &i, "-c:v", "libx264", "-preset", "fast", "-crf", "22", "-c:a", "aac", "-b:a", "192k", "-y", &o],
        "mp3" => vec!["-i", &i, "-vn", "-acodec", "libmp3lame", "-b:a", "192k", "-y", &o],
        "web" => vec!["-i", &i, "-c:v", "libx264", "-preset", "medium", "-crf", "28", "-vf", "scale=-2:720", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart", "-y", &o],
        _ => return None,
    };
    Some(v.into_iter().map(str::to_string).collect())
}

async fn image_convert_file(core: &Core, input: &Path, output: &Path, fmt: &str) -> Result<(), ToolError> {
    let (i, o) = (input.to_string_lossy().into_owned(), output.to_string_lossy().into_owned());
    if cfg!(target_os = "macos") {
        run("/usr/bin/sips", &["-s".into(), "format".into(), fmt.into(), i, "--out".into(), o], None, &[], Duration::from_secs(120)).await
    } else {
        run(&ffmpeg_path(core.rclone.data_dir()), &["-y".into(), "-i".into(), i, o], None, &[], Duration::from_secs(120)).await
    }
}

/// Download → work → upload next to the original → clean up.
async fn on_cloud_copy<'a, F, Fut>(core: &'a Core, remote: &str, cloud_in: &str, cloud_out: &str, out_ext: &str, work: F) -> Result<(), ToolError>
where
    F: FnOnce(PathBuf, PathBuf) -> Fut,
    Fut: std::future::Future<Output = Result<(), ToolError>> + 'a,
{
    let tmp = temp_work("reclone-rs-convert-")?;
    let res = async {
        let (src, dst) = (clean_cloud_path(cloud_in), clean_cloud_path(cloud_out));
        let local_in = tmp.join(format!("input{}", crate::paths::ext_lower(&src)));
        let local_out = tmp.join(format!("output{out_ext}"));
        rclone_copyto(core, format!("{remote}:{src}"), local_in.to_string_lossy().into_owned(), Duration::from_secs(900)).await?;
        work(local_in, local_out.clone()).await?;
        rclone_copyto(core, local_out.to_string_lossy().into_owned(), format!("{remote}:{dst}"), Duration::from_secs(900)).await
    }
    .await;
    let _ = std::fs::remove_dir_all(&tmp);
    res
}

pub async fn media_convert(core: &Core, input: &str, output: &str, preset: &str, remote: Option<String>) -> Value {
    if media_args(Path::new(""), Path::new(""), preset).is_none() {
        return json!({ "success": false, "error": "Unknown preset" });
    }
    let ff = ffmpeg_path(core.rclone.data_dir());
    let res = match remote.as_deref().filter(|r| !is_local_remote(r)) {
        None => {
            let (i, o) = (resolve_local(input, remote.as_deref()), resolve_local(output, remote.as_deref()));
            run(&ff, &media_args(&i, &o, preset).unwrap_or_default(), None, &[], Duration::from_secs(600)).await
        }
        Some(r) => {
            let ext = if preset == "mp3" { ".mp3" } else { ".mp4" };
            let ff2 = ff.clone();
            let p = preset.to_string();
            on_cloud_copy(core, r, input, output, ext, move |i, o| async move { run(&ff2, &media_args(&i, &o, &p).unwrap_or_default(), None, &[], Duration::from_secs(600)).await }).await
        }
    };
    match res {
        Ok(()) => {
            notify(core, &tr!("ההמרה הושלמה", "Conversion finished"), &file_name(output));
            json!({ "success": true })
        }
        Err(e) => {
            log_fail(core, &tr!("המרה נכשלה", "Conversion failed"), &e);
            json!({ "success": false, "error": if e.missing { FFMPEG_MISSING.to_string() } else { e.message } })
        }
    }
}

fn swap_ext(p: &str, ext: &str) -> String {
    let base = match (p.rfind('.'), p.rfind(['/', '\\'])) {
        (Some(dot), Some(sep)) if dot > sep => &p[..dot],
        (Some(dot), None) => &p[..dot],
        _ => p,
    };
    let out = format!("{base}{ext}");
    if out == p {
        format!("{base}_converted{ext}")
    } else {
        out
    }
}

pub async fn image_convert(core: &Core, input: &str, fmt: &str, remote: Option<String>) -> Value {
    if fmt != "jpeg" && fmt != "png" {
        return json!({ "success": false, "error": "Unknown format" });
    }
    let ext = if fmt == "jpeg" { ".jpg" } else { ".png" };
    let res = match remote.as_deref().filter(|r| !is_local_remote(r)) {
        None => {
            let i = resolve_local(input, remote.as_deref());
            let o = PathBuf::from(swap_ext(&i.to_string_lossy(), ext));
            image_convert_file(core, &i, &o, fmt).await.map(|_| {
                notify(core, &tr!("ההמרה הושלמה", "Conversion finished"), &file_name(&o.to_string_lossy()));
                o.to_string_lossy().into_owned()
            })
        }
        Some(r) => {
            let src = clean_cloud_path(input);
            let dst = swap_ext(&src, ext);
            let f = fmt.to_string();
            on_cloud_copy(core, r, &src, &dst, ext, move |i, o| async move { image_convert_file(core, &i, &o, &f).await }).await.map(|_| {
                notify(core, &tr!("ההמרה הושלמה", "Conversion finished"), &file_name(&dst));
                dst
            })
        }
    };
    match res {
        Ok(out) => json!({ "success": true, "outputPath": out }),
        Err(e) => {
            log_fail(core, &tr!("המרה נכשלה", "Conversion failed"), &e);
            let missing = e.missing && !cfg!(target_os = "macos");
            json!({ "success": false, "error": if missing { FFMPEG_MISSING.to_string() } else { e.message } })
        }
    }
}

// ---- saving bytes made in the page (edited pictures, PDFs made from pictures) ----

/// Largest file the page may hand over in one piece.
const SAVE_MAX: usize = 300 * 1024 * 1024;

/// "photo.jpg" -> "photo (2).jpg", "photo (3).jpg", … the first name `taken` says is free.
fn free_name(path: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(path) {
        return path.to_string();
    }
    let (base, ext) = match (path.rfind('.'), path.rfind(['/', '\\'])) {
        (Some(dot), Some(sep)) if dot > sep + 1 => (&path[..dot], &path[dot..]),
        (Some(dot), None) if dot > 0 => (&path[..dot], &path[dot..]),
        _ => (path, ""),
    };
    (2..10_000).map(|n| format!("{base} ({n}){ext}")).find(|p| !taken(p)).unwrap_or_else(|| format!("{base} (copy){ext}"))
}

/// Write next to the target first and swap it in, so a full disk or a crash never leaves a half-written original.
async fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), ToolError> {
    let err = |e: std::io::Error| ToolError { message: e.to_string(), missing: false };
    let real = tokio::fs::canonicalize(target).await.unwrap_or_else(|_| target.to_path_buf()); // keep a symlink a symlink
    let dir = real.parent().unwrap_or(Path::new("/"));
    let mut rnd = [0u8; 6];
    rand::fill(&mut rnd[..]);
    let tmp = dir.join(format!(".reclone-save-{}", hex::encode(rnd)));
    let res = async {
        tokio::fs::write(&tmp, bytes).await?;
        if let Ok(m) = tokio::fs::metadata(&real).await {
            let _ = tokio::fs::set_permissions(&tmp, m.permissions()).await;
        }
        tokio::fs::rename(&tmp, &real).await
    }
    .await;
    if res.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    res.map_err(err)
}

/// Write `data_b64` (base64) to `path`, on this computer or in the cloud. Without `overwrite` an existing name gets a
/// " (2)" suffix instead of being replaced. Returns `{ success, outputPath }`.
pub async fn save_file_bytes(core: &Core, path: &str, data_b64: &str, overwrite: bool, remote: Option<String>, file_id: Option<String>) -> Value {
    use base64::Engine as _;
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data_b64.as_bytes()) else {
        return json!({ "success": false, "error": "Bad data" });
    };
    if bytes.is_empty() || bytes.len() > SAVE_MAX {
        return json!({ "success": false, "error": tr!("הקובץ ריק או גדול מדי", "The file is empty or too large") });
    }
    let res: Result<String, ToolError> = match remote.as_deref().filter(|r| !is_local_remote(r)) {
        None => {
            let target = resolve_local(path, remote.as_deref()).to_string_lossy().into_owned();
            let out = if overwrite { target } else { free_name(&target, |p| Path::new(p).exists()) };
            write_atomic(Path::new(&out), &bytes).await.map(|_| out)
        }
        Some(r) => save_to_cloud(core, r, path, &bytes, overwrite, file_id).await,
    };
    match res {
        Ok(out) => json!({ "success": true, "outputPath": out }),
        Err(e) => {
            log_fail(core, &tr!("השמירה נכשלה", "Saving failed"), &e);
            json!({ "success": false, "error": e.message })
        }
    }
}

async fn save_to_cloud(core: &Core, r: &str, path: &str, bytes: &[u8], overwrite: bool, file_id: Option<String>) -> Result<String, ToolError> {
    let dst = clean_cloud_path(path);
    if dst.is_empty() {
        return Err(ToolError { message: "Bad path".into(), missing: false });
    }
    let out = if overwrite {
        dst
    } else {
        let dir = dst.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
        // when the folder cannot be listed, stop: guessing that the name is free could replace a file
        let listed = core.rclone.run(&["lsf".into(), "--max-depth".into(), "1".into(), format!("{r}:{dir}")], Duration::from_secs(60)).await.map_err(tool_err)?;
        let names: Vec<&str> = listed.stdout.lines().map(|l| l.trim_end_matches('/')).collect();
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        free_name(&dst, |p| names.iter().any(|n| format!("{prefix}{n}") == p))
    };
    let tmp = temp_work("reclone-rs-convert-")?;
    let local = tmp.join(format!("upload{}", crate::paths::ext_lower(&out)));
    let res = async {
        tokio::fs::write(&local, bytes).await.map_err(|e| ToolError { message: e.to_string(), missing: false })?;
        rclone_copyto(core, local.to_string_lossy().into_owned(), format!("{r}:{out}"), Duration::from_secs(900)).await
    }
    .await;
    let _ = std::fs::remove_dir_all(&tmp);
    res?;
    if overwrite {
        // the file keeps its id and its path: what was remembered about the old content must go
        crate::stream::forget(r, &out);
        crate::preview::replace_cloud_thumb(core, r, &out, file_id.as_deref(), bytes).await;
    }
    Ok(out)
}

// ---- archives ----

async fn zip_into(src: &Path, out_zip: &Path) -> Result<(), ToolError> {
    if cfg!(windows) {
        return ps("Compress-Archive -LiteralPath $env:RC_SRC -DestinationPath $env:RC_DST -Force", src, out_zip, Duration::from_secs(300)).await;
    }
    let parent = src.parent().unwrap_or(Path::new("/"));
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut args = vec!["-q".to_string()];
    if src.is_dir() {
        args.insert(0, "-r".into());
    }
    args.push(out_zip.to_string_lossy().into_owned());
    args.push(name);
    run("zip", &args, Some(parent), &[], Duration::from_secs(300)).await
}

pub async fn archive_compress(core: &Core, source: &str, output: &str, remote: Option<String>) -> Value {
    let res = match remote.as_deref().filter(|r| !is_local_remote(r)) {
        None => {
            let (src, out) = (resolve_local(source, remote.as_deref()), resolve_local(output, remote.as_deref()));
            zip_into(&src, &out).await.map(|_| notify(core, &tr!("הדחיסה הושלמה", "Compression finished"), &file_name(&out.to_string_lossy())))
        }
        Some(r) => {
            let res = async {
                let tmp = temp_work("reclone-rs-zip-")?;
                let inner = async {
                    let clean_src = clean_cloud_path(source);
                    let clean_out = clean_cloud_path(output);
                    let name = clean_src.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("archive").to_string();
                    let local = tmp.join(&name);
                    let zip_path = tmp.join(format!("{name}.zip"));
                    // a folder is zipped as a folder, a single file as just that file
                    let is_dir = core
                        .rclone
                        .run(&["lsjson".into(), "--stat".into(), format!("{r}:{clean_src}")], Duration::from_secs(120))
                        .await
                        .ok()
                        .and_then(|o| serde_json::from_str::<Value>(&o.stdout).ok())
                        .and_then(|v| v.get("IsDir").and_then(Value::as_bool))
                        .unwrap_or(true);
                    if is_dir {
                        std::fs::create_dir_all(&local).map_err(tool_err)?;
                        core.rclone.run(&["copy".into(), format!("{r}:{clean_src}"), local.to_string_lossy().into_owned()], Duration::from_secs(600)).await.map_err(tool_err)?;
                    } else {
                        rclone_copyto(core, format!("{r}:{clean_src}"), local.to_string_lossy().into_owned(), Duration::from_secs(600)).await?;
                    }
                    zip_into(&local, &zip_path).await?;
                    rclone_copyto(core, zip_path.to_string_lossy().into_owned(), format!("{r}:{clean_out}"), Duration::from_secs(600)).await?;
                    notify(core, &tr!("הדחיסה הושלמה", "Compression finished"), &tr!("{} נוצר ב-{r}", "{} created in {r}", file_name(&clean_out)));
                    Ok(())
                }
                .await;
                let _ = std::fs::remove_dir_all(&tmp);
                inner
            };
            res.await
        }
    };
    match res {
        Ok(()) => json!({ "success": true }),
        Err(e) => {
            log_fail(core, &tr!("דחיסה נכשלה", "Compression failed"), &e);
            json!({ "success": false, "error": e.message })
        }
    }
}

async fn extract_into(archive: &Path, dest: &Path, local: bool) -> Result<(), ToolError> {
    std::fs::create_dir_all(dest).map_err(tool_err)?;
    let a = archive.to_string_lossy().to_lowercase();
    let (arc, dst) = (archive.to_string_lossy().into_owned(), dest.to_string_lossy().into_owned());
    let t = Duration::from_secs(300);
    if a.ends_with(".zip") {
        if cfg!(windows) {
            return ps("Expand-Archive -LiteralPath $env:RC_SRC -DestinationPath $env:RC_DST -Force", archive, dest, t).await;
        }
        return run("unzip", &["-o".into(), "-q".into(), arc, "-d".into(), dst], None, &[], t).await;
    }
    if local && a.ends_with(".7z") {
        return run("7z", &["x".into(), arc, format!("-o{dst}"), "-y".into()], None, &[], t).await;
    }
    if local && a.ends_with(".rar") {
        return run("unrar", &["x".into(), arc, format!("{dst}{}", std::path::MAIN_SEPARATOR), "-y".into()], None, &[], t).await;
    }
    if !local || a.ends_with(".tar") || a.ends_with(".tar.gz") || a.ends_with(".tgz") {
        return run("tar", &["-xf".into(), arc, "-C".into(), dst], None, &[], t).await;
    }
    Err(tool_err(format!("Unsupported archive format: {}", crate::paths::ext_lower(&a))))
}

pub async fn archive_extract(core: &Core, archive: &str, dest: &str, remote: Option<String>) -> Value {
    let res = match remote.as_deref().filter(|r| !is_local_remote(r)) {
        None => {
            let (arc, dst) = (resolve_local(archive, remote.as_deref()), resolve_local(dest, remote.as_deref()));
            extract_into(&arc, &dst, true).await.map(|_| notify(core, &tr!("החילוץ הושלם", "Extraction finished"), &file_name(&arc.to_string_lossy())))
        }
        Some(r) => {
            let tmp = match temp_work("reclone-rs-extract-") {
                Ok(t) => t,
                Err(e) => return json!({ "success": false, "error": e.message }),
            };
            let inner = async {
                let clean_arc = clean_cloud_path(archive);
                let clean_dst = clean_cloud_path(dest);
                // plain ASCII temp name keeping the archive kind
                let kind = if clean_arc.to_lowercase().ends_with(".zip") { "archive.zip" } else { "archive.tar" };
                let arc_file = tmp.join(kind);
                let out = tmp.join("extracted");
                rclone_copyto(core, format!("{r}:{clean_arc}"), arc_file.to_string_lossy().into_owned(), Duration::from_secs(600)).await?;
                extract_into(&arc_file, &out, false).await?;
                core.rclone.run(&["copy".into(), out.to_string_lossy().into_owned(), format!("{r}:{clean_dst}")], Duration::from_secs(600)).await.map_err(tool_err)?;
                notify(core, &tr!("החילוץ הושלם", "Extraction finished"), &tr!("{} חולץ ב-{r}", "{} extracted in {r}", file_name(&clean_arc)));
                Ok(())
            }
            .await;
            let _ = std::fs::remove_dir_all(&tmp);
            inner
        }
    };
    match res {
        Ok(()) => json!({ "success": true }),
        Err(e) => {
            log_fail(core, &tr!("חילוץ נכשל", "Extraction failed"), &e);
            json!({ "success": false, "error": e.message })
        }
    }
}

// ---- checksum, info, duplicates ----

fn hash_file(path: &Path, algorithm: &str) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    if algorithm == "md5" {
        let mut h = md5::Md5::new();
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(hex::encode(h.finalize()))
    } else {
        let mut h = sha2::Sha256::new();
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(hex::encode(h.finalize()))
    }
}

pub async fn checksum(core: &Core, file: &str, algorithm: &str, remote: Option<String>) -> Value {
    if algorithm != "md5" && algorithm != "sha256" {
        return json!({ "success": false, "error": "Unknown algorithm" });
    }
    // a cloud file: rclone reads it (the provider's own hash when it has one)
    if let Some(r) = remote.as_deref().filter(|r| !is_local_remote(r)) {
        let target = format!("{r}:{}", clean_cloud_path(file));
        return match core.rclone.run(&["hashsum".into(), algorithm.into(), target, "--download".into()], Duration::from_secs(1800)).await {
            Ok(o) => match o.stdout.split_whitespace().next().filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()) && !h.is_empty()) {
                Some(h) => json!({ "success": true, "hash": h.to_lowercase(), "algorithm": algorithm }),
                None => json!({ "success": false, "error": tr!("הקובץ אינו קיים", "The file does not exist") }),
            },
            Err(e) => json!({ "success": false, "error": e }),
        };
    }
    let path = resolve_local(file, remote.as_deref());
    if !path.exists() {
        return json!({ "success": false, "error": tr!("הקובץ אינו קיים", "The file does not exist") });
    }
    let alg = algorithm.to_string();
    match tauri::async_runtime::spawn_blocking(move || hash_file(&path, &alg)).await {
        Ok(Ok(h)) => json!({ "success": true, "hash": h, "algorithm": algorithm }),
        Ok(Err(e)) => json!({ "success": false, "error": e.to_string() }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

fn walk_counts(dir: &Path, files: &mut u64, dirs: &mut u64, size: &mut u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            *dirs += 1;
            walk_counts(&e.path(), files, dirs, size);
        } else if ft.is_file() {
            *files += 1;
            *size += e.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
}

pub async fn metadata(core: &Core, file: &str, remote: Option<String>) -> Value {
    if let Some(r) = remote.as_deref().filter(|r| !matches!(*r, "" | "Local Mac" | "local") && !r.starts_with('/')) {
        let clean = clean_cloud_path(file);
        let target = if clean.is_empty() { format!("{r}:") } else { format!("{r}:{clean}") };
        let rclone = core.rclone.clone();
        let t = target.clone();
        let res = core
            .via("operations/size", json!({ "fs": target }), Duration::from_secs(120), async move {
                let o = rclone.run(&["size".into(), t, "--json".into()], Duration::from_secs(120)).await?;
                serde_json::from_str::<Value>(&o.stdout).map_err(|e| e.to_string())
            })
            .await;
        return match res {
            Ok(v) => {
                let name = file.split('/').rfind(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| if file.is_empty() { r.to_string() } else { file.to_string() });
                json!({ "success": true, "metadata": {
                    "path": format!("{r}:{file}"), "name": name, "isDir": true,
                    "size": v.get("bytes").and_then(Value::as_f64).unwrap_or(0.0),
                    "fileCount": v.get("count").and_then(Value::as_f64).unwrap_or(0.0),
                    "dirCount": 0, "permissions": "Remote Storage",
                } })
            }
            Err(e) => json!({ "success": false, "error": e }),
        };
    }
    let path = resolve_local(file, remote.as_deref());
    let res = tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let m = std::fs::metadata(&path).map_err(|_| tr!("הפריט לא נמצא", "Item not found"))?;
        let (mut files, mut dirs, mut size) = (0u64, 0u64, m.len());
        if m.is_dir() {
            walk_counts(&path, &mut files, &mut dirs, &mut size);
        }
        #[cfg(unix)]
        let perms = {
            use std::os::unix::fs::PermissionsExt;
            format!("{:o}", m.permissions().mode() & 0o777)
        };
        #[cfg(not(unix))]
        let perms = if m.permissions().readonly() { "444".to_string() } else { "666".to_string() };
        Ok(json!({
            "path": path.to_string_lossy(),
            "name": path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            "isDir": m.is_dir(), "size": size, "fileCount": files, "dirCount": dirs,
            "created": m.created().ok().map(iso_time), "modified": m.modified().ok().map(iso_time), "accessed": m.accessed().ok().map(iso_time),
            "permissions": perms,
        }))
    })
    .await;
    match res {
        Ok(Ok(meta)) => json!({ "success": true, "metadata": meta }),
        Ok(Err(e)) => json!({ "success": false, "error": e }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

/// Same size first, then the WHOLE file's SHA-256 (the result is used to decide what can be deleted). Local only.
pub async fn find_duplicates(dir: &str, remote: Option<String>) -> Value {
    let root = resolve_local(dir, remote.as_deref());
    let res = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<Value>, String> {
        if !root.is_dir() {
            return Err(tr!("התיקייה לא קיימת", "The folder does not exist"));
        }
        let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        let mut stack = vec![root];
        while let Some(d) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else { continue };
            for e in entries.flatten() {
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() {
                    stack.push(e.path());
                } else if ft.is_file() {
                    let s = e.metadata().map(|m| m.len()).unwrap_or(0);
                    if s > 0 {
                        by_size.entry(s).or_default().push(e.path());
                    }
                }
            }
        }
        let mut groups = Vec::new();
        for (size, files) in by_size.into_iter().filter(|(_, f)| f.len() > 1) {
            let mut by_hash: HashMap<String, Vec<String>> = HashMap::new();
            for f in files {
                if let Ok(h) = hash_file(&f, "sha256") {
                    by_hash.entry(h).or_default().push(f.to_string_lossy().into_owned());
                }
            }
            for (hash, list) in by_hash.into_iter().filter(|(_, l)| l.len() > 1) {
                groups.push(json!({ "hash": hash, "size": size, "files": list }));
            }
        }
        Ok(groups)
    })
    .await;
    match res {
        Ok(Ok(d)) => json!({ "success": true, "duplicates": d }),
        Ok(Err(e)) => json!({ "success": false, "error": e }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_names() {
        let taken = ["a/p.jpg", "a/p (2).jpg"];
        assert_eq!(free_name("a/q.jpg", |p| taken.contains(&p)), "a/q.jpg");
        assert_eq!(free_name("a/p.jpg", |p| taken.contains(&p)), "a/p (3).jpg");
        assert_eq!(free_name("a.b/readme", |p| p == "a.b/readme"), "a.b/readme (2)");
    }

    #[tokio::test]
    async fn atomic_write_replaces_and_leaves_nothing_behind() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.jpg");
        std::fs::write(&p, b"old").unwrap();
        write_atomic(&p, b"new content").await.unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"new content");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
        // a folder that does not exist: an error, and no file
        assert!(write_atomic(&d.path().join("none/x.jpg"), b"x").await.is_err());
    }

    #[test]
    fn swap_extension() {
        assert_eq!(swap_ext("/a/b/photo.heic", ".jpg"), "/a/b/photo.jpg");
        assert_eq!(swap_ext("/a/b/photo.jpg", ".jpg"), "/a/b/photo_converted.jpg");
        assert_eq!(swap_ext("dir.x/photo", ".png"), "dir.x/photo.png");
    }

    #[test]
    fn hashes() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.txt");
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(hash_file(&p, "md5").unwrap(), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hash_file(&p, "sha256").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
