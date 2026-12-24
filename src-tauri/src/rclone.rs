//! Finding the rclone program and running it. Every call passes an argument list straight to the program
//! (never through a shell), so remote and file names can hold any character.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use tokio::process::Command;

use crate::logs::Logs;
use crate::types::{DetectResult, RcloneSettings};

/// Folders where rclone, brew and ffmpeg usually live; put in front of PATH once at start (an app started from
/// Finder gets a very short PATH).
pub fn extend_path() {
    let home = crate::paths::home_dir();
    let extra: Vec<String> = if cfg!(windows) {
        Vec::new()
    } else {
        vec![
            "/opt/homebrew/bin".into(),
            "/opt/homebrew/sbin".into(),
            "/usr/local/bin".into(),
            format!("{}/.local/bin", home.display()),
            "/usr/bin".into(),
            "/bin".into(),
            "/usr/sbin".into(),
            "/sbin".into(),
        ]
    };
    if extra.is_empty() {
        return;
    }
    let current = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{current}", extra.join(":")));
}

#[derive(Clone)]
struct Info {
    path: String,
    detected: bool,
    version: String,
    config_path: String,
    /// the path came from rclone itself (not the default guess); only then is it passed on with --config
    config_known: bool,
}

pub struct Rclone {
    info: RwLock<Info>,
    data_dir: PathBuf,
    logs: Arc<Logs>,
}

pub struct Output {
    pub stdout: String,
}

impl Rclone {
    pub fn new(data_dir: PathBuf, logs: Arc<Logs>) -> Self {
        // RCLONE_CONFIG wins over the usual place, as it does for rclone itself
        let config_path = std::env::var("RCLONE_CONFIG")
            .ok()
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| crate::paths::home_dir().join(".config/rclone/rclone.conf").to_string_lossy().into_owned());
        Self {
            info: RwLock::new(Info { path: "rclone".into(), detected: false, version: String::new(), config_path, config_known: false }),
            data_dir,
            logs,
        }
    }

    pub fn path(&self) -> String {
        self.info.read().map(|i| i.path.clone()).unwrap_or_else(|_| "rclone".into())
    }
    pub fn detected(&self) -> bool {
        self.info.read().map(|i| i.detected).unwrap_or(false)
    }
    pub fn config_path(&self) -> String {
        self.info.read().map(|i| i.config_path.clone()).unwrap_or_default()
    }
    /// The accounts file as rclone itself reported it, or `None` (then rclone finds it on its own).
    pub fn known_config_path(&self) -> Option<String> {
        self.info.read().ok().filter(|i| i.config_known).map(|i| i.config_path.clone())
    }
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
    pub fn own_binary(&self) -> PathBuf {
        self.data_dir.join("bin").join(if cfg!(windows) { "rclone.exe" } else { "rclone" })
    }

    pub fn settings(&self) -> RcloneSettings {
        let i = self.info.read().map(|i| i.clone()).unwrap_or_else(|e| e.into_inner().clone());
        RcloneSettings { rclone_path: i.path, rclone_detected: i.detected, rclone_version: i.version, rclone_config_path: i.config_path }
    }

    /// A ready command for the current rclone (no shell, no window on Windows, killed if dropped).
    pub fn command(&self, args: &[String]) -> Command {
        let mut c = Command::new(self.path());
        c.args(args).stdin(Stdio::null()).kill_on_drop(true);
        #[cfg(windows)]
        {
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c
    }

    /// Run to the end and return its output. Err holds the friendliest line of stderr.
    pub async fn run(&self, args: &[String], timeout: Duration) -> Result<Output, String> {
        let mut c = self.command(args);
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        let fut = c.output();
        let out = tokio::time::timeout(timeout, fut)
            .await
            .map_err(|_| tr!("הפעולה ארכה יותר מדי זמן ובוטלה", "Timed out and cancelled"))?
            .map_err(|e| e.to_string())?;
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        if out.status.success() {
            Ok(Output { stdout })
        } else {
            Err(crate::paths::friendly_exec_error(&stderr, &format!("rclone exit {}", out.status.code().unwrap_or(-1))))
        }
    }

    /// Find a working rclone: a path from Settings, the app's own download, the usual install places, then PATH.
    pub async fn detect(&self, custom: Option<String>) -> DetectResult {
        let home = crate::paths::home_dir();
        let mut candidates: Vec<String> = Vec::new();
        if let Some(c) = custom.filter(|c| !c.trim().is_empty()) {
            candidates.push(c);
        }
        candidates.push(self.own_binary().to_string_lossy().into_owned());
        if cfg!(windows) {
            candidates.push("C:\\Program Files\\rclone\\rclone.exe".into());
            candidates.push(home.join("AppData\\Local\\Programs\\rclone\\rclone.exe").to_string_lossy().into_owned());
            candidates.push("rclone.exe".into());
        } else {
            for p in ["/opt/homebrew/bin/rclone", "/usr/local/bin/rclone", "/usr/bin/rclone"] {
                candidates.push(p.into());
            }
            candidates.push(home.join(".local/bin/rclone").to_string_lossy().into_owned());
        }
        candidates.push(self.path());
        candidates.push("rclone".into());
        candidates.dedup();

        for test in candidates {
            let p = Path::new(&test);
            if p.is_absolute() && !p.exists() {
                continue;
            }
            let mut c = Command::new(&test);
            c.arg("version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
            #[cfg(windows)]
            {
                c.creation_flags(0x0800_0000);
            }
            let Ok(Ok(out)) = tokio::time::timeout(Duration::from_secs(15), c.output()).await else { continue };
            if !out.status.success() {
                continue;
            }
            let version = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").trim().to_string();
            // Where this rclone keeps its accounts (also honours RCLONE_CONFIG). Asked BEFORE the binary is marked
            // as found: the engine starts only once `detected` is true, and must never start with a guessed path.
            let mut cfg = Command::new(&test);
            cfg.args(["config", "file"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
            #[cfg(windows)]
            {
                cfg.creation_flags(0x0800_0000);
            }
            let config_path = match tokio::time::timeout(Duration::from_secs(15), cfg.output()).await {
                Ok(Ok(o)) => config_file_from_output(&format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
                _ => None,
            };
            {
                let mut i = self.info.write().unwrap_or_else(|e| e.into_inner());
                i.path = test.clone();
                i.version = version.clone();
                i.config_known = config_path.is_some();
                if let Some(p) = config_path {
                    i.config_path = p;
                }
                i.detected = true;
            }
            self.logs.info(tr!("זוהה Rclone תקין במערכת: \"{test}\" ({version})", "Found rclone: \"{test}\" ({version})"));
            return DetectResult { detected: true, path: test, version, config_path: self.config_path() };
        }

        let version = if cfg!(windows) {
            tr!("לא מותקן (נדרשת הורדה והגדרה או נתיב ידני)", "Not installed (download it, or set its path)")
        } else {
            tr!("לא מותקן (נדרשת התקנה דרך Homebrew או הגדרת נתיב)", "Not installed (download it, install it with Homebrew, or set its path)")
        };
        {
            let mut i = self.info.write().unwrap_or_else(|e| e.into_inner());
            i.detected = false;
            i.version = version.clone();
        }
        self.logs.warn(tr!("קובץ ההרצה של Rclone לא נמצא במערכת.", "rclone was not found on this computer."));
        DetectResult { detected: false, path: self.path(), version, config_path: self.config_path() }
    }

    /// One account's settings read straight from rclone.conf (`None` if not there).
    pub fn remote_config(&self, name: &str) -> Option<std::collections::HashMap<String, String>> {
        let text = std::fs::read_to_string(self.config_path()).ok()?;
        let mut current = String::new();
        let mut out = std::collections::HashMap::new();
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                current = t[1..t.len() - 1].to_string();
                continue;
            }
            if current == name {
                if let Some((k, v)) = t.split_once('=') {
                    out.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

/// "Shared with me" is a list, not a folder: what is written to its top level lands in "My Drive" and seems to vanish.
/// `config` is the account's section of rclone.conf, `path` the item that would be written.
fn is_shared_top(config: &std::collections::HashMap<String, String>, path: &str) -> bool {
    config.get("shared_with_me").is_some_and(|v| v == "true") && !path.trim_matches('/').contains('/')
}

impl Rclone {
    /// Refuses writing `path` on the top level of a "Shared with me" account; folders inside it are fine.
    pub fn check_can_write(&self, remote: &str, path: &str) -> Result<(), String> {
        if self.remote_config(remote).is_some_and(|c| is_shared_top(&c, path)) {
            return Err(tr!("אי אפשר לשמור ישירות ב\"שותפו איתי\". פתחו תיקייה ששותפה איתכם ושמרו בתוכה.", "Nothing can be saved directly in \"Shared with me\". Open a folder that was shared with you and save inside it."));
        }
        Ok(())
    }
}

#[cfg(test)]
mod shared_with_me_tests {
    use super::is_shared_top;

    #[test]
    fn only_the_top_level_of_shared_with_me_is_refused() {
        let shared = [("shared_with_me".to_string(), "true".to_string())].into();
        assert!(is_shared_top(&shared, "file.txt"));
        assert!(is_shared_top(&shared, "/file.txt"));
        assert!(is_shared_top(&shared, ""));
        assert!(!is_shared_top(&shared, "Folder/file.txt"));
        assert!(!is_shared_top(&[("team_drive".to_string(), "0A".to_string())].into(), "file.txt"));
    }
}

/// The path printed by `rclone config file`, same rule as the Electron regex `(?:stored at:|file:)\s*(.+)`.
fn config_file_from_output(text: &str) -> Option<String> {
    let low = text.to_lowercase();
    let pos = ["stored at:", "file:"].iter().find_map(|k| low.find(k).map(|p| p + k.len()))?;
    let path = text[pos..].trim_start().lines().next()?.trim().to_string();
    (!path.is_empty()).then_some(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn config_file_line() {
        let out = "Configuration file is stored at:\n/tmp/reclone-qa-sandbox/rclone.conf\n";
        assert_eq!(super::config_file_from_output(out).as_deref(), Some("/tmp/reclone-qa-sandbox/rclone.conf"));
        assert_eq!(super::config_file_from_output("nothing"), None);
    }
}
