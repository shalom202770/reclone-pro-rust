//! Pure helpers shared by every command: which remote is "this computer", how local and cloud paths are cleaned,
//! the sync safety check and the Hebrew texts shown to the user. Ported 1:1 from `electron/rclone.ts`.

use std::path::{Component, Path, PathBuf};

use percent_encoding::percent_decode_str;

use crate::types::{SyncFilters, SyncMode};

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// The names the UI uses for "this computer", plus absolute paths and Windows drives.
pub fn is_local_remote(remote: &str) -> bool {
    let c = remote.trim();
    if matches!(c, "" | "local" | "Local Mac" | "Local PC" | "Local Disk" | "Local Storage" | "Local") {
        return true;
    }
    if c.starts_with('/') || c.starts_with('\\') {
        return true;
    }
    let b = c.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\' || b[2] == b'/')
}

/// Lexical normalisation like Node's `path.normalize` (no file system access, symlinks untouched).
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// A local path as typed or received from the UI → a clean absolute path (quotes, `file://`, `%20`, `~` handled).
pub fn sanitize_local_path(raw: &str) -> PathBuf {
    let mut c = raw.trim().to_string();
    if c.is_empty() {
        return home_dir();
    }
    if c.len() >= 2 && ((c.starts_with('"') && c.ends_with('"')) || (c.starts_with('\'') && c.ends_with('\''))) {
        c = c[1..c.len() - 1].trim().to_string();
    }
    let lower = c.to_ascii_lowercase();
    if lower.starts_with("file://") {
        c = c[7..].to_string();
        // file:///C:/x → C:/x on Windows
        if cfg!(windows) && c.starts_with('/') && c.as_bytes().get(2) == Some(&b':') {
            c.remove(0);
        }
    } else {
        for prefix in ["local-resource://", "local mac://", "localmac://", "mac://"] {
            if lower.starts_with(prefix) {
                c = format!("/{}", c[prefix.len()..].trim_start_matches('/'));
                break;
            }
        }
    }
    if c.contains('%') {
        if let Ok(d) = percent_decode_str(&c).decode_utf8() {
            c = d.into_owned();
        }
    }
    let home = home_dir();
    let mut p = if c == "~" {
        home.clone()
    } else if let Some(rest) = c.strip_prefix("~/").or_else(|| c.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        PathBuf::from(&c)
    };
    if cfg!(windows) {
        // /c/Users/x → C:\Users\x
        let s = p.to_string_lossy().replace('\\', "/");
        let b = s.as_bytes();
        if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b[2] == b'/' || (b[2] == b':' && b.get(3) == Some(&b'/'))) {
            let rest = if b[2] == b':' { &s[4..] } else { &s[3..] };
            p = PathBuf::from(format!("{}:\\{}", (b[1] as char).to_ascii_uppercase(), rest.replace('/', "\\")));
        }
    }
    let p = normalize(&p);
    if p.is_absolute() {
        p
    } else {
        normalize(&home.join(p))
    }
}

/// A cloud path as rclone wants it: forward slashes, no leading / trailing slash, no doubled slashes.
pub fn clean_cloud_path(p: &str) -> String {
    let s = p.replace('\\', "/");
    let parts: Vec<&str> = s.split('/').filter(|x| !x.is_empty()).collect();
    parts.join("/").trim().to_string()
}

/// `remote:path` for rclone, or the absolute path on this computer.
pub fn rclone_target(remote: &str, path: &str) -> String {
    if is_local_remote(remote) {
        return sanitize_local_path(if path.is_empty() { "~" } else { path }).to_string_lossy().into_owned();
    }
    let clean = clean_cloud_path(path);
    if clean.is_empty() {
        format!("{remote}:")
    } else {
        format!("{remote}:{clean}")
    }
}

/// Why a sync between these two folders must not run, or `None` when it is fine:
/// `same` folder, one `nested` in the other, or `root` (an exact mirror onto a drive root / the home folder).
pub fn sync_problem(src_remote: &str, src_path: &str, dst_remote: &str, dst_path: &str, mode: SyncMode) -> Option<&'static str> {
    let norm = |s: String| s.replace('\\', "/").trim_end_matches('/').to_string();
    let dst_raw = rclone_target(dst_remote, dst_path);
    let a = norm(rclone_target(src_remote, src_path));
    let b = norm(dst_raw.clone());
    if a == b {
        return Some("same");
    }
    if a.starts_with(&format!("{b}/"))
        || b.starts_with(&format!("{a}/"))
        || (b.ends_with(':') && a.starts_with(&b))
        || (a.ends_with(':') && b.starts_with(&a))
    {
        return Some("nested");
    }
    if mode == SyncMode::Mirror {
        let home = norm(home_dir().to_string_lossy().into_owned());
        let is_drive = b.len() == 2 && b.as_bytes()[0].is_ascii_alphabetic() && b.as_bytes()[1] == b':';
        let dst_path_buf = PathBuf::from(&dst_raw);
        let is_fs_root = is_local_remote(dst_remote) && dst_path_buf.parent().is_none();
        if b.ends_with(':') || b.is_empty() || b == home || is_drive || is_fs_root {
            return Some("root");
        }
    }
    None
}

/// rclone filter flags of an automatic rule: name patterns and a minimum age.
pub fn filter_args(f: Option<&SyncFilters>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(f) = f else { return out };
    for pat in f.include.iter().flatten() {
        let v = pat.trim();
        if !v.is_empty() {
            out.push("--include".into());
            out.push(v.to_string());
        }
    }
    if let Some(days) = f.min_age_days {
        if days > 0.0 {
            out.push("--min-age".into());
            out.push(format!("{}d", days.floor() as u64));
        }
    }
    out
}

/// Time left, in the same Hebrew wording as the Electron edition.
pub fn eta_hebrew(secs: Option<f64>) -> String {
    let Some(secs) = secs.filter(|s| s.is_finite() && *s >= 0.0) else { return "--".into() };
    let s = secs.round() as u64;
    if s == 0 {
        return tr!("פחות מדקה", "less than a minute");
    }
    if s < 60 {
        return tr!("{s} שניות", "{s} sec");
    }
    let mins = s / 60;
    if mins < 60 {
        return tr!("{mins} דקות", "{mins} min");
    }
    let (hours, rem) = (mins / 60, mins % 60);
    let hour_text = if hours == 1 { tr!("שעה אחת", "1 hr") } else { tr!("{hours} שעות", "{hours} hr") };
    if rem == 0 {
        hour_text
    } else {
        tr!("{hour_text} ו-{rem} דקות", "{hour_text} {rem} min")
    }
}

fn base_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned())
}

/// A file system error as the user should read it (permission problems explained per system).
pub fn permission_error(target: &Path, err: &std::io::Error) -> String {
    let text = err.to_string().to_lowercase();
    let denied = err.kind() == std::io::ErrorKind::PermissionDenied
        || text.contains("permission denied")
        || text.contains("operation not permitted")
        || text.contains("access is denied");
    let name = base_name(target);
    if denied {
        if cfg!(target_os = "macos") {
            return tr!("שגיאת הרשאות macOS: אין גישה לקובץ או לתיקייה \"{name}\". יש לאפשר הרשאת \"גישה מלאה לדיסק\" (Full Disk Access) או \"קבצים ותיקיות\" עבור Reclone Pro בהגדרות המערכת (System Settings > Privacy & Security).", "macOS did not allow access to \"{name}\". Allow Full Disk Access (or Files and Folders) for Reclone Pro Rust in System Settings > Privacy & Security.");
        }
        if cfg!(windows) {
            return tr!("שגיאת הרשאות גישה ב-Windows: אין גישה לקובץ/תיקייה \"{name}\". ייתכן שנדרשות הרשאות מנהל מערכת (Administrator).", "Windows did not allow access to \"{name}\". It may need administrator rights.");
        }
        return tr!("שגיאת הרשאות מערכת (Permission Denied): אין הרשאה לקרוא או לכתוב בנתיב: {}", "Permission denied: {}", target.display());
    }
    tr!("שגיאה בגישה לנתיב \"{name}\": {err}", "Could not open \"{name}\": {err}")
}

/// rclone's last error line of a failed transfer → a sentence for the user.
pub fn rclone_error(raw: &str, task_name: &str, dst_remote: &str) -> String {
    let err = raw.trim();
    if err.is_empty() {
        return tr!("העברת \"{task_name}\" נכשלה (שגיאה לא מוגדרת)", "\"{task_name}\" failed (no error message)");
    }
    let lower = err.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["permission denied", "operation not permitted", "access is denied"]) {
        if cfg!(target_os = "macos") {
            return tr!("שגיאת הרשאות macOS: נדחתה הגישה עבור \"{task_name}\". יש לאפשר הרשאת Full Disk Access בהגדרות הפרטיות והאבטחה של macOS.", "macOS denied access to \"{task_name}\". Allow Full Disk Access in System Settings > Privacy & Security.");
        }
        return tr!("שגיאת הרשאות מערכת: נדחתה הגישה לקובץ או לתיקייה \"{task_name}\".", "Permission denied for \"{task_name}\".");
    }
    if has(&["directory not found", "no such file or directory", "cannot find the path"]) {
        return tr!("הקובץ או התיקייה המקוריים אינם קיימים או שהועברו ({task_name})", "The source no longer exists or was moved ({task_name})");
    }
    if has(&["quotaexceeded", "quota exceeded", "storage full"]) {
        return tr!("נפח האחסון בענן מלא או שחרגת ממכסת ההעלאה של החשבון ({dst_remote})", "The cloud storage is full, or the upload quota of {dst_remote} was reached");
    }
    if has(&["ratelimit", "rate limit", "user rate limit"]) {
        return tr!("חרגת ממגבלת בקשות ההעלאה של ספק הענן ({dst_remote}). נסה שוב בעוד מספר דקות.", "The provider is limiting requests ({dst_remote}). Try again in a few minutes.");
    }
    if has(&["invalid_grant", "token expired", "authentication failed"]) {
        return tr!("פג תוקף החיבור לחשבון הענן ({dst_remote}). יש להתחבר מחדש במסך ניהול חשבונות.", "The sign-in to {dst_remote} has expired. Sign in again in Settings > Accounts.");
    }
    let mut cleaned = err.to_string();
    for prefix in ["ERROR :", "ERROR:", "ERROR  :"] {
        if let Some(rest) = cleaned.strip_prefix(prefix) {
            cleaned = rest.trim_start().to_string();
        }
    }
    for op in ["copy", "copyto", "move", "moveto", "sync"] {
        let p = format!("Failed to {op}:");
        if cleaned.to_lowercase().starts_with(&p.to_lowercase()) {
            cleaned = cleaned[p.len()..].trim_start().to_string();
        }
    }
    tr!("העברת \"{task_name}\" נכשלה: {cleaned}", "\"{task_name}\" failed: {cleaned}")
}

/// Last meaningful line of a failed command's stderr (port of `friendlyExecError`).
pub fn friendly_exec_error(stderr: &str, fallback: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let bad = lines
        .iter()
        .rev()
        .find(|l| {
            let l = l.to_lowercase();
            ["error", "failed", "denied", "quota", "not found", "no space", "forbidden", "exceeded"].iter().any(|w| l.contains(w))
        })
        .or(lines.last());
    match bad {
        Some(l) => {
            // drop rclone's "2026/12/21 10:00:00 " time prefix
            let b = l.as_bytes();
            if b.len() > 20 && b[4] == b'/' && b[7] == b'/' && b[10] == b' ' && b[13] == b':' {
                l[20..].trim().to_string()
            } else {
                l.to_string()
            }
        }
        None => fallback.lines().next().unwrap_or("").to_string(),
    }
}

pub fn ext_lower(path: &str) -> String {
    Path::new(path).extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

pub fn guess_mime(name: &str) -> &'static str {
    match ext_lower(name).as_str() {
        ".png" => "image/png",
        ".jpg" | ".jpeg" => "image/jpeg",
        ".gif" => "image/gif",
        ".svg" => "image/svg+xml",
        ".webp" => "image/webp",
        ".mp4" => "video/mp4",
        ".mov" => "video/quicktime",
        ".mp3" => "audio/mpeg",
        ".pdf" => "application/pdf",
        ".zip" => "application/zip",
        ".tar" => "application/x-tar",
        ".gz" => "application/gzip",
        ".json" => "application/json",
        ".txt" => "text/plain",
        ".md" => "text/markdown",
        _ => "application/octet-stream",
    }
}

/// Like JavaScript's `Date.toISOString()`: UTC with milliseconds and a `Z`.
pub fn iso_time(t: std::time::SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Utc> = t.into();
    dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn sha_hex(s: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(s.as_bytes()))[..32].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_names() {
        for r in ["", "Local Mac", "local", "/Users/x", "C:", "C:\\x", "d:/y"] {
            assert!(is_local_remote(r), "{r}");
        }
        for r in ["gdrive", "QA_ענן_ניסוי", "s3x", "C"] {
            assert!(!is_local_remote(r), "{r}");
        }
    }

    #[test]
    fn cloud_paths() {
        assert_eq!(clean_cloud_path("/a//b/"), "a/b");
        assert_eq!(clean_cloud_path("\\a\\b"), "a/b");
        assert_eq!(clean_cloud_path(""), "");
        assert_eq!(rclone_target("g", "/x/"), "g:x");
        assert_eq!(rclone_target("g", ""), "g:");
    }

    #[test]
    fn local_paths() {
        let h = home_dir();
        assert_eq!(sanitize_local_path(""), h);
        assert_eq!(sanitize_local_path("~/a/../b"), h.join("b"));
        #[cfg(unix)]
        {
            assert_eq!(sanitize_local_path("\"/tmp/a b\""), PathBuf::from("/tmp/a b"));
            assert_eq!(sanitize_local_path("file:///tmp/a%20b"), PathBuf::from("/tmp/a b"));
            assert_eq!(sanitize_local_path("/tmp/./x/"), PathBuf::from("/tmp/x"));
        }
        #[cfg(windows)]
        {
            assert_eq!(sanitize_local_path("\"C:\\tmp\\a b\""), PathBuf::from("C:\\tmp\\a b"));
            assert_eq!(sanitize_local_path("C:/tmp/./x/"), PathBuf::from("C:\\tmp\\x"));
            assert_eq!(sanitize_local_path("file:///C:/tmp/a%20b"), PathBuf::from("C:\\tmp\\a b"));
            assert_eq!(sanitize_local_path("/c/Users/x"), PathBuf::from("C:\\Users\\x"));
        }
    }

    #[test]
    fn sync_safety() {
        let m = SyncMode::Mirror;
        let u = SyncMode::Update;
        assert_eq!(sync_problem("g", "a", "g", "a/", u), Some("same"));
        assert_eq!(sync_problem("g", "a", "g", "a/b", u), Some("nested"));
        assert_eq!(sync_problem("g", "a/b", "g", "a", u), Some("nested"));
        assert_eq!(sync_problem("g", "", "g", "a", u), Some("nested"));
        assert_eq!(sync_problem("Local Mac", "/tmp/x", "Local Mac", "/tmp/x/y", u), Some("nested"));
        assert_eq!(sync_problem("Local Mac", "/tmp/x", "g", "", m), Some("root"));
        assert_eq!(sync_problem("g", "a", "Local Mac", "/", m), Some("root"));
        let home = home_dir().to_string_lossy().into_owned();
        assert_eq!(sync_problem("g", "a", "Local Mac", &home, m), Some("root"));
        assert_eq!(sync_problem("g", "a", "Local Mac", &home, u), None);
        assert_eq!(sync_problem("g", "a", "h", "b", m), None);
        assert_eq!(sync_problem("g", "ab", "g", "a", u), None);
    }

    #[test]
    fn filters() {
        let f = SyncFilters { include: Some(vec!["*.jpg".into(), " ".into()]), min_age_days: Some(3.7) };
        assert_eq!(filter_args(Some(&f)), vec!["--include", "*.jpg", "--min-age", "3d"]);
        assert!(filter_args(None).is_empty());
    }

    #[test]
    fn eta() {
        assert_eq!(eta_hebrew(None), "--");
        assert_eq!(eta_hebrew(Some(0.2)), "פחות מדקה");
        assert_eq!(eta_hebrew(Some(42.0)), "42 שניות");
        assert_eq!(eta_hebrew(Some(600.0)), "10 דקות");
        assert_eq!(eta_hebrew(Some(3600.0)), "שעה אחת");
        assert_eq!(eta_hebrew(Some(7500.0)), "2 שעות ו-5 דקות");
    }

    #[test]
    fn errors() {
        assert!(rclone_error("ERROR : x: quota exceeded", "a", "g").contains("נפח האחסון"));
        assert_eq!(rclone_error("ERROR : Failed to copy: boom", "a", "g"), "העברת \"a\" נכשלה: boom");
        assert_eq!(friendly_exec_error("2026/12/21 10:00:00 ERROR : not found\n", "x"), "ERROR : not found");
    }
}
