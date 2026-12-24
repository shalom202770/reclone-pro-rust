//! Rclone and ffmpeg are not shipped inside the app: they are downloaded on request into the app's own folder
//! (`<app data>/bin`). https only, at most 5 redirects, checked against the publisher's SHA256 before anything is
//! unpacked, and unpacked with zip-slip protection. Ports of `installRclone` (`electron/rclone.ts`) and
//! `FfmpegManager` (`electron/ffmpeg.ts`).
//!   Rclone: downloads.rclone.org (version.txt, SHA256SUMS).
//!   ffmpeg: ffmpeg.martin-riedl.de (macOS, Linux; one .sha256 per build), BtbN FFmpeg-Builds on GitHub (Windows,
//!           gpl-shared, checksums.sha256).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::Emitter;

use crate::core::Core;

/// A network error with its real cause: reqwest alone says only "error sending request", which helps nobody.
fn net_error(e: &reqwest::Error) -> String {
    let mut out = e.to_string();
    let mut src = std::error::Error::source(e);
    while let Some(s) = src {
        let m = s.to_string();
        if !out.contains(&m) {
            out.push_str(": ");
            out.push_str(&m);
        }
        src = s.source();
    }
    out
}

fn client(follow: bool) -> Result<reqwest::Client, String> {
    let policy = if follow {
        reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                attempt.error("Too many redirects")
            } else if attempt.url().scheme() != "https" {
                attempt.error("Only https downloads are allowed")
            } else {
                attempt.follow()
            }
        })
    } else {
        reqwest::redirect::Policy::none()
    };
    reqwest::Client::builder()
        .user_agent("reclone-pro")
        .redirect(policy)
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        // a connection that goes silent must end with an error (and a new try), never hang the download window
        .read_timeout(Duration::from_secs(45))
        .build()
        .map_err(|e| net_error(&e))
}

async fn get_text(url: &str) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("Only https downloads are allowed".into());
    }
    let res = client(true)?.get(url).timeout(Duration::from_secs(60)).send().await.map_err(|e| net_error(&e))?;
    if !res.status().is_success() {
        return Err(format!("HTTP {}", res.status().as_u16()));
    }
    res.text().await.map_err(|e| net_error(&e))
}

/// Download to a file, reporting the percentage; returns the SHA256 of what was written.
async fn get_file(url: &str, dest: &Path, mut progress: impl FnMut(u8)) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("Only https downloads are allowed".into());
    }
    let mut res = client(true)?.get(url).send().await.map_err(|e| net_error(&e))?;
    if !res.status().is_success() {
        return Err(format!("HTTP {}", res.status().as_u16()));
    }
    let total = res.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut done: u64 = 0;
    while let Some(chunk) = res.chunk().await.map_err(|e| net_error(&e))? {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        hash.update(&chunk);
        done += chunk.len() as u64;
        if total > 0 {
            progress(((done as f64 / total as f64) * 100.0).round().min(100.0) as u8);
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    if total > 0 && done < total {
        return Err(format!("The connection ended early ({done} of {total} bytes)"));
    }
    Ok(hex::encode(hash.finalize()))
}

/// Unpack a zip into `into`; entries that would land outside it are refused.
fn unzip(zip_path: &Path, into: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { return Err(format!("unsafe path in archive: {}", entry.name().unwrap_or_default())) };
        let out = into.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut w).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if e.file_name() == name {
            return Some(p);
        }
    }
    None
}

#[cfg(unix)]
fn make_executable(p: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}
#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<(), String> {
    Ok(())
}

/// One progress message per visible change ("stage:percent"), not one per network chunk.
struct Progress<'a> {
    core: &'a Core,
    event: &'static str,
    last: String,
}

impl Progress<'_> {
    fn send(&mut self, stage: &str, percent: u8) {
        let key = format!("{stage}:{percent}");
        if key != self.last {
            self.last = key;
            let _ = self.core.app.emit(self.event, json!({ "stage": stage, "percent": percent }));
        }
    }
}

fn os_arch() -> (&'static str, &'static str) {
    (std::env::consts::OS, std::env::consts::ARCH)
}

pub async fn install_rclone(core: &Core) -> Value {
    let mut prog = Progress { core, event: "rclone:install-progress", last: String::new() };
    let work = match tempfile_dir("reclone-rclone-") {
        Ok(w) => w,
        Err(e) => return json!({ "success": false, "message": e }),
    };
    let res: Result<Value, String> = async {
        let (os, arch) = os_arch();
        let os_name = match os {
            "windows" => "windows",
            "macos" => "osx",
            _ => "linux",
        };
        let arch = match arch {
            "aarch64" => "arm64",
            "x86" => "386",
            "arm" => "arm-v7",
            _ => "amd64",
        };
        prog.send("version", 0);
        let ver = get_text("https://downloads.rclone.org/version.txt").await?.split_whitespace().nth(1).unwrap_or("").to_string();
        let valid = ver.strip_prefix('v').is_some_and(|v| v.split('.').count() == 3 && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())));
        if !valid {
            return Err("Could not read the current Rclone version".into());
        }
        let file = format!("rclone-{ver}-{os_name}-{arch}.zip");
        let base = format!("https://downloads.rclone.org/{ver}");
        core.logs.command(format!("Downloading Rclone {ver}: {base}/{file}"));
        let zip = work.join("rclone.zip");
        let actual = get_file(&format!("{base}/{file}"), &zip, |p| prog.send("download", p)).await?;

        prog.send("verify", 100);
        let sums = get_text(&format!("{base}/SHA256SUMS")).await?;
        let expected = sums
            .lines()
            .find(|l| l.trim().ends_with(&format!(" {file}")))
            .and_then(|l| l.split_whitespace().next())
            .map(str::to_lowercase)
            .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("No checksum was published for the download")?;
        if actual != expected {
            return Err("The downloaded file does not match its checksum, so it was discarded".into());
        }

        prog.send("unpack", 100);
        let x = work.join("x");
        unzip(&zip, &x)?;
        let exe = if cfg!(windows) { "rclone.exe" } else { "rclone" };
        let found = find_file(&x, exe).ok_or(format!("{exe} was not found inside the download"))?;
        let target = core.rclone.own_binary();
        std::fs::create_dir_all(target.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&target);
        std::fs::copy(&found, &target).map_err(|e| e.to_string())?;
        make_executable(&target)?;

        let target_s = target.to_string_lossy().into_owned();
        let det = core.rclone.detect(Some(target_s.clone())).await;
        core.engine.stop().await;
        core.engine.warm_up();
        prog.send("done", 100);
        Ok(if det.detected {
            json!({ "success": true, "message": det.version, "path": target_s })
        } else {
            json!({ "success": false, "message": "Rclone was unpacked but could not be started", "path": target_s })
        })
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    res.unwrap_or_else(|e| {
        core.logs.error(format!("Rclone download failed: {e}"));
        json!({ "success": false, "message": e })
    })
}

fn tempfile_dir(prefix: &str) -> Result<PathBuf, String> {
    let mut b = [0u8; 6];
    rand::fill(&mut b[..]);
    let p = std::env::temp_dir().join(format!("{prefix}{}", hex::encode(b)));
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p)
}

// ---- ffmpeg ----

fn ffmpeg_exe() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

fn ffmpeg_own_dir(core: &Core) -> PathBuf {
    core.rclone.data_dir().join("bin").join("ffmpeg")
}

pub async fn ffmpeg_status(core: &Core) -> Value {
    let p = crate::preview::ffmpeg_path(core.rclone.data_dir());
    let own = Path::new(&p) == ffmpeg_own_dir(core).join(ffmpeg_exe());
    let mut c = tokio::process::Command::new(&p);
    c.arg("-version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000);
    }
    // the first start of ffmpeg.exe can take ~10 s on Windows (antivirus scan), more on a slow computer
    let mut problem = String::new();
    let version = match tokio::time::timeout(Duration::from_secs(60), c.output()).await {
        // "ffmpeg version 9.1-https://www.martin-riedl.de ..." → "9.1"
        Ok(Ok(o)) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .next()
            .and_then(|l| l.split("ffmpeg version ").nth(1))
            .and_then(|r| r.split_whitespace().next())
            .map(|v| v.split("-http").next().unwrap_or(v).to_string())
            .unwrap_or_default(),
        Ok(Ok(o)) => {
            problem = exit_reason(o.status.code());
            String::new()
        }
        Ok(Err(e)) => {
            problem = e.to_string();
            String::new()
        }
        Err(_) => {
            problem = tr!("ffmpeg לא הגיב במשך דקה", "ffmpeg did not answer for a minute");
            String::new()
        }
    };
    json!({ "found": !version.is_empty(), "path": p, "version": version, "own": own, "problem": problem })
}

/// Why a program ended at once; Windows reports its own start failures as large exit codes.
fn exit_reason(code: Option<i32>) -> String {
    match code.map(|c| c as u32) {
        Some(0xC000_0135) => tr!("חסר קובץ DLL (אולי האנטי-וירוס מחק אותו)", "a DLL file is missing (the antivirus may have removed it)"),
        Some(0xC000_001D) => tr!("המעבד של המחשב ישן מדי לגרסה הזו", "this computer's processor is too old for this build"),
        Some(0xC000_007B) => tr!("הקובץ לא מתאים למחשב הזה", "the file does not fit this computer"),
        Some(c) if c >= 0xC000_0000 => format!("0x{c:08X}"),
        Some(c) => format!("exit {c}"),
        None => "killed".into(),
    }
}

/// Fixed address of BtbN's rolling "latest" release (a plain download: no GitHub API call, no rate limit).
const BTBN_BASE: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest";

/// The Windows builds in BtbN's `checksums.sha256` (one "<sha256>  <file name>" line per file),
/// best first: the stable branches from the newest (`ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip`), then the master
/// build. Each is a file name and its SHA256; the later ones are used when a download of the first fails. `flavour` is `win64` or `winarm64`.
fn windows_builds(checksums: &str, flavour: &str) -> Vec<(String, String)> {
    let mut files: Vec<(&str, String)> = Vec::new();
    for line in checksums.lines() {
        let mut parts = line.split_whitespace();
        let (Some(sha), Some(name)) = (parts.next(), parts.next()) else { continue };
        if sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()) {
            files.push((name.trim_start_matches('*'), sha.to_lowercase()));
        }
    }
    // "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip" -> [9, 1]
    let version_of = |name: &str| -> Option<Vec<u64>> {
        let rest = name.strip_prefix("ffmpeg-n")?;
        let (v, tail) = rest.split_once("-latest-")?;
        let tail = tail.strip_prefix(flavour)?.strip_prefix("-gpl-shared-")?;
        let ver = tail.strip_suffix(".zip")?;
        if ver.is_empty() || !ver.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return None;
        }
        v.split('.').map(|p| p.parse().ok()).collect()
    };
    let mut stable: Vec<_> = files.iter().filter_map(|(n, sha)| version_of(n).map(|v| (v, *n, sha))).collect();
    stable.sort_by(|a, b| b.0.cmp(&a.0));
    let master = format!("ffmpeg-master-latest-{flavour}-gpl-shared.zip");
    let last = files.iter().filter(|(n, _)| *n == master).map(|(n, sha)| (n.to_string(), sha.clone()));
    stable.into_iter().map(|(_, n, sha)| (n.to_string(), sha.clone())).chain(last).collect()
}

/// The download address and its expected SHA256 for this computer. `attempt` counts from 0: a new try reads the list
/// again (BtbN replaces its files once a day, so for a few minutes the list and the files may not match) and moves on to
/// the next build.
async fn pick_ffmpeg_build(attempt: usize) -> Result<(String, String, String), String> {
    let (os, arch) = os_arch();
    if os == "windows" {
        let flavour = match arch {
            "x86_64" => "win64",
            "aarch64" => "winarm64",
            other => return Err(format!("No ready-made ffmpeg for Windows {other}")),
        };
        // Read the file list from the fixed "latest" download address, never from the GitHub API: its "latest release"
        // flips to dated `autobuild-…` releases whose file names differ, and the API allows only 60 requests an hour.
        let sums = get_text(&format!("{BTBN_BASE}/checksums.sha256")).await?;
        let builds = windows_builds(&sums, flavour);
        let Some((name, expected)) = builds.get(attempt.min(builds.len().saturating_sub(1))).cloned() else {
            return Err("The ffmpeg download list has no Windows build for this computer".into());
        };
        return Ok((format!("{BTBN_BASE}/{name}"), expected, name));
    }
    let os_name = match os {
        "macos" => "macos",
        "linux" => "linux",
        other => return Err(format!("No ready-made ffmpeg for {other} {arch}")),
    };
    let a = match arch {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => return Err(format!("No ready-made ffmpeg for {os} {other}")),
    };
    // the "latest" address redirects to the real file; its .sha256 sits next to it
    let latest = format!("https://ffmpeg.martin-riedl.de/redirect/latest/{os_name}/{a}/release/ffmpeg.zip");
    let res = client(false)?.get(&latest).send().await.map_err(|e| net_error(&e))?;
    let loc = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).ok_or(format!("HTTP {}", res.status().as_u16()))?;
    let url = url::Url::parse(&latest).and_then(|b| b.join(loc)).map_err(|e| e.to_string())?.to_string();
    if !url.starts_with("https://ffmpeg.martin-riedl.de/") {
        return Err("Unexpected download address".into());
    }
    let expected = get_text(&format!("{url}.sha256")).await?.split_whitespace().next().unwrap_or("").to_lowercase();
    let label = url.rsplit('/').take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/");
    Ok((url, expected, label))
}

const FFMPEG_TRIES: usize = 3;

/// One try: choose a build, download it and check it. Returns its label for the log.
async fn fetch_ffmpeg(core: &Core, prog: &mut Progress<'_>, zip: &Path, attempt: usize) -> Result<String, String> {
    prog.send("version", 0);
    let (url, expected, label) = pick_ffmpeg_build(attempt).await?;
    core.logs.command(format!("Downloading ffmpeg: {url}"));
    let actual = get_file(&url, zip, |p| prog.send("download", p)).await?;
    prog.send("verify", 100);
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("No checksum was published for the download".into());
    }
    if actual != expected {
        return Err("The downloaded file does not match its checksum, so it was discarded".into());
    }
    Ok(label)
}

pub async fn install_ffmpeg(core: &Core) -> Value {
    let mut prog = Progress { core, event: "ffmpeg:install-progress", last: String::new() };
    let work = match tempfile_dir("reclone-ffmpeg-") {
        Ok(w) => w,
        Err(e) => return json!({ "success": false, "message": e }),
    };
    let res: Result<Value, String> = async {
        let zip = work.join("ffmpeg.zip");
        let mut attempt = 0;
        let label = loop {
            match fetch_ffmpeg(core, &mut prog, &zip, attempt).await {
                Ok(label) => break label,
                Err(e) if attempt + 1 < FFMPEG_TRIES => {
                    attempt += 1;
                    core.logs.info(format!("ffmpeg download, try {attempt} of {FFMPEG_TRIES} failed: {e}"));
                    tokio::time::sleep(Duration::from_secs(2)).await;
                }
                Err(e) => return Err(tr!("ההורדה נכשלה אחרי {FFMPEG_TRIES} ניסיונות. הסיבה: {e}", "The download failed after {FFMPEG_TRIES} tries. Reason: {e}")),
            }
        };
        prog.send("unpack", 100);
        let x = work.join("x");
        unzip(&zip, &x)?;
        let found = find_file(&x, ffmpeg_exe()).ok_or(format!("{} was not found inside the download", ffmpeg_exe()))?;
        // replace the old copy; on Windows the DLLs next to ffmpeg.exe come along
        let dir = ffmpeg_own_dir(core);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let from = found.parent().unwrap_or(Path::new("."));
        for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n == ffmpeg_exe() || (cfg!(windows) && n.to_lowercase().ends_with(".dll")) {
                std::fs::copy(e.path(), dir.join(&n)).map_err(|e| e.to_string())?;
            }
        }
        make_executable(&dir.join(ffmpeg_exe()))?;
        let st = ffmpeg_status(core).await;
        prog.send("done", 100);
        let ok = st.get("found").and_then(Value::as_bool) == Some(true) && st.get("own").and_then(Value::as_bool) == Some(true);
        let own = dir.join(ffmpeg_exe()).to_string_lossy().into_owned();
        if !ok {
            let why = st.get("problem").and_then(Value::as_str).unwrap_or("");
            core.logs.error(format!("ffmpeg was unpacked but could not be started: {why} ({own})"));
            return Ok(json!({ "success": false, "message": tr!("ffmpeg ירד ונפרס, אבל לא נפתח: {why}", "ffmpeg was downloaded but could not be started: {why}"), "path": own }));
        }
        let v = st.get("version").and_then(Value::as_str).unwrap_or("").to_string();
        core.logs.info(format!("ffmpeg {v} is ready ({label})"));
        Ok(json!({ "success": true, "message": v, "path": st.get("path") }))
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    res.unwrap_or_else(|e| {
        core.logs.error(format!("ffmpeg download failed: {e}"));
        json!({ "success": false, "message": e })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sums(names: &[&str]) -> String {
        names.iter().enumerate().map(|(i, n)| format!("{}  {n}", format!("{:x}", i % 16).repeat(64))).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn windows_build_newest_stable_for_the_right_cpu() {
        let l = sums(&[
            "ffmpeg-master-latest-win64-gpl-shared.zip",
            "ffmpeg-n8.1-latest-win64-gpl-shared-8.1.zip",
            "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip",
            "ffmpeg-n9.1-latest-win64-gpl-9.1.zip",
            "ffmpeg-n9.1-latest-winarm64-gpl-shared-9.1.zip",
        ]);
        assert_eq!(windows_builds(&l, "win64")[0].0, "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip");
        assert_eq!(windows_builds(&l, "winarm64")[0].0, "ffmpeg-n9.1-latest-winarm64-gpl-shared-9.1.zip");
    }

    #[test]
    fn windows_build_compares_versions_as_numbers() {
        let l = sums(&["ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip", "ffmpeg-n10.0-latest-win64-gpl-shared-10.0.zip"]);
        assert_eq!(windows_builds(&l, "win64")[0].0, "ffmpeg-n10.0-latest-win64-gpl-shared-10.0.zip");
    }

    #[test]
    fn windows_build_falls_back_to_master_and_ignores_dated_daily_names() {
        let only_master = sums(&["ffmpeg-master-latest-win64-gpl-shared.zip", "ffmpeg-master-latest-win64-gpl.zip"]);
        assert_eq!(windows_builds(&only_master, "win64")[0].0, "ffmpeg-master-latest-win64-gpl-shared.zip");
        // the names of the dated autobuild release carry a commit hash and no "latest": no match, no wrong pick
        let daily = sums(&["ffmpeg-n9.1-55-g7b14643730-win64-gpl-shared-9.1.zip", "ffmpeg-N-130566-g43ba638651-win64-gpl-shared.zip"]);
        assert!(windows_builds(&daily, "win64").is_empty());
    }

    #[test]
    fn windows_build_returns_its_own_checksum_and_tolerates_odd_lines() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        let l = format!("{a} *ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip\r\n{b}  ffmpeg-master-latest-win64-gpl-shared.zip\r\nnot a line\r\n");
        assert_eq!(windows_builds(&l, "win64")[0], ("ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip".to_string(), a));
        assert!(windows_builds("", "win64").is_empty());
        assert!(windows_builds("garbage", "win64").is_empty());
    }

    #[test]
    fn windows_build_later_tries_use_older_then_master() {
        let l = sums(&["ffmpeg-master-latest-win64-gpl-shared.zip", "ffmpeg-n8.1-latest-win64-gpl-shared-8.1.zip", "ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip"]);
        let names: Vec<_> = windows_builds(&l, "win64").into_iter().map(|b| b.0).collect();
        assert_eq!(names, ["ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip", "ffmpeg-n8.1-latest-win64-gpl-shared-8.1.zip", "ffmpeg-master-latest-win64-gpl-shared.zip"]);
    }

    /// The real Windows files, fetched and unpacked with the app's own code on any system (network, ~90 MB each):
    /// `cargo test real_windows_ffmpeg -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn real_windows_ffmpeg_download() {
        let list = get_text(&format!("{BTBN_BASE}/checksums.sha256")).await.unwrap();
        for flavour in ["win64", "winarm64"] {
            let (name, sha) = windows_builds(&list, flavour)[0].clone();
            let dir = tempfile::tempdir().unwrap();
            let zip = dir.path().join("f.zip");
            assert_eq!(get_file(&format!("{BTBN_BASE}/{name}"), &zip, |_| {}).await.unwrap(), sha, "{name}");
            unzip(&zip, &dir.path().join("x")).unwrap();
            let exe = find_file(&dir.path().join("x"), "ffmpeg.exe").unwrap();
            let dlls = std::fs::read_dir(exe.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".dll")).count();
            assert!(dlls >= 6, "{name}: {dlls} DLLs");
            // on Windows, start the build made for this processor
            if cfg!(all(windows, target_arch = "x86_64")) && flavour == "win64" || cfg!(all(windows, target_arch = "aarch64")) && flavour == "winarm64" {
                let out = std::process::Command::new(&exe).arg("-version").output().unwrap();
                assert!(out.status.success(), "{name}: {}", exit_reason(out.status.code()));
                println!("started: {}", String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or(""));
            }
        }
    }

    #[test]
    fn zip_slip_refused() {
        let dir = tempfile::tempdir().unwrap();
        let zpath = dir.path().join("evil.zip");
        {
            let f = std::fs::File::create(&zpath).unwrap();
            let mut z = zip::ZipWriter::new(f);
            z.start_file("../escaped.txt", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
        }
        let into = dir.path().join("x");
        assert!(unzip(&zpath, &into).is_err());
        assert!(!dir.path().join("escaped.txt").exists());
    }

    #[test]
    fn zip_unpacks_nested() {
        let dir = tempfile::tempdir().unwrap();
        let zpath = dir.path().join("ok.zip");
        {
            let f = std::fs::File::create(&zpath).unwrap();
            let mut z = zip::ZipWriter::new(f);
            z.start_file("rclone-v1-osx-arm64/rclone", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"bin").unwrap();
            z.finish().unwrap();
        }
        let into = dir.path().join("x");
        unzip(&zpath, &into).unwrap();
        assert_eq!(find_file(&into, "rclone").unwrap(), into.join("rclone-v1-osx-arm64/rclone"));
    }
}
