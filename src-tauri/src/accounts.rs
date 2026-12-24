//! Accounts: create (with browser sign-in), Union, personal Google key, delete, read / write rclone.conf.
//! Ports of `createRemote`, `createUnionRemote`, `updateRemoteKey`, `deleteRemote`, `readConfigContent`,
//! `writeConfigContent`, `installViaHomebrew` and `google:check-client-id`.
//! A client secret is passed to rclone as an argument and never written to the log.

use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::Mutex;

use crate::core::Core;
use crate::logs::show_args;

/// The account set or its keys changed: the engine must read the new configuration.
async fn engine_config_changed(core: &Core) {
    core.engine.stop().await;
    core.engine.warm_up();
}

fn valid_remote_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && name.len() < 200 && !name.contains([':', '[', ']', '\n', '\r', '/', '\\'])
}

/// The first sign-in address rclone prints (Google, Microsoft, Dropbox, or its own local helper page).
fn oauth_url(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|w| {
        let w = w.trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>');
        let ok = ["https://accounts.google.com", "https://login.microsoftonline.com", "https://www.dropbox.com", "http://127.0.0.1:", "http://localhost:"]
            .iter()
            .any(|p| w.starts_with(p));
        ok.then(|| w.to_string())
    })
}

/// Run an rclone sign-in command; ends with its exit code.
/// rclone opens the sign-in page in the browser by itself (`config create/reconnect` have no option to stop it), so the
/// app must not open it again: two pages share one local sign-in listener, and the one that reaches it without a code
/// ends the sign-in ("No code returned by remote server"). The address is only written to the log, once, in case the
/// browser did not open.
async fn run_with_sign_in(core: &Core, args: Vec<String>, timeout: Duration) -> Result<(), String> {
    let mut cmd = core.rclone.command(&args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        core.logs.error(tr!("שגיאת הרצה: {e}", "Could not run: {e}"));
        e.to_string()
    })?;
    let logged = Arc::new(Mutex::new(false));
    let mut tasks = Vec::new();
    let streams: Vec<Box<dyn AsyncRead + Unpin + Send>> = [child.stdout.take().map(|s| Box::new(s) as Box<dyn AsyncRead + Unpin + Send>), child.stderr.take().map(|s| Box::new(s) as Box<_>)]
        .into_iter()
        .flatten()
        .collect();
    for stream in streams {
        let logged = logged.clone();
        let logs = core.logs.clone();
        tasks.push(tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let t = line.trim();
                if !t.is_empty() && !t.to_lowercase().contains("client_secret") {
                    logs.info(format!("[Rclone Auth] {t}"));
                }
                if let Some(url) = oauth_url(t) {
                    let mut o = logged.lock().await;
                    if !*o {
                        *o = true;
                        logs.info(tr!("אם הדפדפן לא נפתח, פתחו את הקישור הזה: {url}", "If the browser did not open, go to: {url}"));
                    }
                }
            }
        }));
    }
    let status = match tokio::time::timeout(timeout, child.wait()).await {
        Ok(s) => s.map_err(|e| e.to_string())?,
        Err(_) => {
            let _ = child.start_kill();
            return Err(tr!("ההתחברות לקחה יותר מדי זמן", "Signing in took too long"));
        }
    };
    for t in tasks {
        let _ = t.await;
    }
    if status.success() {
        Ok(())
    } else {
        Err(tr!("ההרשאה נכשלה או בוטלה (קוד: {})", "Sign-in failed or was cancelled (code {})", status.code().unwrap_or(-1)))
    }
}

pub async fn create_remote(core: &Core, name: &str, kind: &str, params: serde_json::Map<String, Value>) -> Result<bool, String> {
    if !valid_remote_name(name) || kind.is_empty() || kind.starts_with('-') {
        return Err(tr!("שם או סוג החשבון אינם תקינים", "The account name or type is not valid"));
    }
    core.logs.command(tr!("יצירת חשבון חדש: [{name}] סוג: {kind}", "Adding account [{name}] of type {kind}"));
    let pairs: Vec<(String, String)> = params
        .iter()
        .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.trim().to_string())))
        .filter(|(k, v)| !v.is_empty() && !k.is_empty() && !k.contains('='))
        .collect();

    if core.rclone.detected() {
        let mut args = vec!["config".to_string(), "create".into(), name.into(), kind.into()];
        if matches!(kind, "drive" | "onedrive" | "dropbox") {
            args.push("config_is_local".into());
            args.push("true".into());
        }
        for (k, v) in &pairs {
            args.push(format!("{k}={v}"));
        }
        // the log shows the command without any secret
        let shown: Vec<String> = args.iter().map(|a| if a.starts_with("client_secret=") || a.starts_with("token=") || a.starts_with("pass") { "•••".to_string() } else { a.clone() }).collect();
        core.logs.command(show_args(&core.rclone.path(), &shown));
        match run_with_sign_in(core, args, Duration::from_secs(10 * 60)).await {
            Ok(()) => {
                core.logs.info(tr!("החשבון \"{name}\" נוצר בהצלחה", "Account \"{name}\" added"));
                engine_config_changed(core).await;
                return Ok(true);
            }
            Err(e) => {
                core.logs.error(tr!("יצירת החשבון נכשלה: {e}", "Adding the account failed: {e}"));
                return Err(e);
            }
        }
    }
    // no rclone: write the section straight into rclone.conf
    let path = core.rclone.config_path();
    if let Some(dir) = std::path::Path::new(&path).parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    let mut block = format!("\n[{name}]\ntype = {kind}\n");
    for (k, v) in &pairs {
        if v.contains('\n') {
            return Err(tr!("ערך לא תקין", "Invalid value"));
        }
        block.push_str(&format!("{k} = {v}\n"));
    }
    use tokio::io::AsyncWriteExt;
    let mut f = tokio::fs::OpenOptions::new().create(true).append(true).open(&path).await.map_err(|e| e.to_string())?;
    f.write_all(block.as_bytes()).await.map_err(|e| e.to_string())?;
    core.logs.info(tr!("החשבון {name} נשמר בקובץ {path}", "Account {name} saved in {path}"));
    Ok(true)
}

pub async fn create_union(core: &Core, name: &str, upstreams: Vec<String>, policy: Option<String>) -> Result<bool, String> {
    let clean: String = name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let ups = upstreams.iter().map(|u| if u.ends_with(':') { u.clone() } else { format!("{u}:") }).collect::<Vec<_>>().join(" ");
    let mut params = serde_json::Map::new();
    params.insert("upstreams".into(), json!(ups));
    params.insert("create_policy".into(), json!(policy.filter(|p| !p.is_empty()).unwrap_or_else(|| "mfs".into())));
    params.insert("action_policy".into(), json!("epall"));
    params.insert("search_policy".into(), json!("ff"));
    let ok = create_remote(core, &clean, "union", params).await?;
    if ok {
        use tauri_plugin_notification::NotificationExt;
        let _ = core.app.notification().builder().title(tr!("כונן Union נוצר", "Union drive created")).body(tr!("הכונן \"{name}\" מאחד {} חשבונות ענן", "\"{name}\" combines {} cloud accounts", upstreams.len())).show();
    }
    Ok(ok)
}

/// Put a personal Google client_id / secret on a Drive account and sign in again. The old keys are put back if the new
/// sign-in fails or is cancelled, so the account never ends up broken.
pub async fn update_remote_key(core: &Core, name: &str, client_id: &str, client_secret: &str) -> Result<bool, String> {
    if !core.rclone.detected() {
        return Err(tr!("Rclone CLI אינו זמין", "rclone is not available"));
    }
    let safe = |v: &str| !v.is_empty() && v.len() < 512 && !v.contains(|c: char| c.is_whitespace() || c == '=');
    if !valid_remote_name(name) || !safe(client_id) || !safe(client_secret) {
        return Err(tr!("פרטי המפתח אינם תקינים", "The key details are not valid"));
    }
    let dump = core.rclone.run(&["config".into(), "dump".into()], Duration::from_secs(30)).await?;
    let dump: Value = serde_json::from_str(&dump.stdout).map_err(|e| e.to_string())?;
    let Some(old) = dump.get(name) else { return Err(tr!("החשבון לא נמצא", "Account not found")) };
    let old_id = old.get("client_id").and_then(Value::as_str).unwrap_or("").to_string();
    let old_secret = old.get("client_secret").and_then(Value::as_str).unwrap_or("").to_string();

    core.logs.command(tr!("החלפת מפתח Google בחשבון [{name}]", "Replacing the Google key of [{name}]"));
    let update = |id: &str, secret: &str| vec!["config".to_string(), "update".into(), name.into(), format!("client_id={id}"), format!("client_secret={secret}"), "--non-interactive".into()];
    core.rclone.run(&update(client_id, client_secret), Duration::from_secs(60)).await?;
    let reconnect = vec!["config".to_string(), "reconnect".into(), format!("{name}:"), "--auto-confirm".into()];
    if let Err(e) = run_with_sign_in(core, reconnect, Duration::from_secs(5 * 60)).await {
        let _ = core.rclone.run(&update(&old_id, &old_secret), Duration::from_secs(60)).await;
        core.logs.error(tr!("החלפת המפתח נכשלה, הוחזר המפתח הקודם לחשבון [{name}]", "Replacing the key failed; the previous key of [{name}] was restored"));
        return Err(e);
    }
    core.logs.info(tr!("המפתח בחשבון [{name}] הוחלף בהצלחה", "The key of [{name}] was replaced"));
    engine_config_changed(core).await;
    Ok(true)
}

pub async fn delete_remote(core: &Core, name: &str) -> Result<bool, String> {
    if !valid_remote_name(name) {
        return Err(tr!("שם החשבון אינו תקין", "The account name is not valid"));
    }
    core.logs.command(tr!("מחיקת חשבון: [{name}]", "Removing account [{name}]"));
    if core.rclone.detected() {
        match core.rclone.run(&["config".into(), "delete".into(), name.into()], Duration::from_secs(30)).await {
            Ok(_) => {
                core.logs.info(tr!("החשבון {name} נמחק בהצלחה", "Account {name} removed"));
                engine_config_changed(core).await;
                return Ok(true);
            }
            Err(e) => core.logs.error(tr!("שגיאה במחיקת חשבון דרך CLI: {e}", "Removing the account with rclone failed: {e}")),
        }
    }
    // without rclone: remove the [name] section from the file
    let path = core.rclone.config_path();
    let Ok(text) = tokio::fs::read_to_string(&path).await else { return Ok(false) };
    let mut out = Vec::new();
    let mut skipping = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            skipping = &t[1..t.len() - 1] == name;
        }
        if !skipping {
            out.push(line);
        }
    }
    tokio::fs::write(&path, format!("{}\n", out.join("\n").trim())).await.map_err(|e| e.to_string())?;
    core.logs.info(tr!("החשבון {name} הוסר מקובץ {path}", "Account {name} removed from {path}"));
    Ok(true)
}

pub async fn read_config(core: &Core) -> String {
    tokio::fs::read_to_string(core.rclone.config_path()).await.unwrap_or_default()
}

pub async fn write_config(core: &Core, content: &str) -> Result<bool, String> {
    let path = core.rclone.config_path();
    if let Some(dir) = std::path::Path::new(&path).parent() {
        tokio::fs::create_dir_all(dir).await.map_err(|e| e.to_string())?;
    }
    tokio::fs::write(&path, content).await.map_err(|e| e.to_string())?;
    core.logs.info(tr!("קובץ ההגדרות עודכן בהצלחה", "rclone.conf updated"));
    engine_config_changed(core).await;
    Ok(true)
}

/// Asks Google whether a Client ID exists (no secret needed): a known ID is sent on to the sign-in page.
pub async fn check_google_client_id(client_id: &str) -> Value {
    let id = client_id.trim();
    let format_ok = id.strip_suffix(".apps.googleusercontent.com").is_some_and(|p| {
        (10..=200).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    });
    if !format_ok {
        return json!({ "ok": false, "reason": "format" });
    }
    let mut url = url::Url::parse("https://accounts.google.com/o/oauth2/auth").expect("static url");
    url.query_pairs_mut()
        .append_pair("client_id", id)
        .append_pair("redirect_uri", "http://127.0.0.1:53682/")
        .append_pair("response_type", "code")
        .append_pair("scope", "https://www.googleapis.com/auth/drive")
        .append_pair("state", "reclone-check");
    let Ok(client) = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(15)).build() else {
        return json!({ "ok": false, "reason": "network" });
    };
    match client.get(url).send().await {
        Err(_) => json!({ "ok": false, "reason": "network" }),
        Ok(res) => {
            let loc = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            let low = loc.to_lowercase();
            let status = res.status().as_u16();
            if loc.contains("/signin/oauth/error") || low.contains("invalid_client") || low.contains("oauth%20client") || low.contains("oauth%2ferror") {
                json!({ "ok": false, "reason": "unknown" })
            } else if (300..400).contains(&status) {
                json!({ "ok": true })
            } else if status == 400 {
                json!({ "ok": false, "reason": "unknown" })
            } else {
                json!({ "ok": true })
            }
        }
    }
}

pub async fn install_via_homebrew(core: &Core) -> Value {
    let brew = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"].into_iter().find(|p| std::path::Path::new(p).exists()).unwrap_or("brew");
    core.logs.command(tr!("הפעלת התקנה דרך Homebrew: {brew} install rclone", "Installing with Homebrew: {brew} install rclone"));
    let out = tokio::process::Command::new(brew).args(["install", "rclone"]).stdin(Stdio::null()).output().await;
    match out {
        Ok(o) if o.status.success() => {
            core.logs.info(tr!("פלט התקנת Homebrew: {}", "Homebrew output: {}", String::from_utf8_lossy(&o.stdout).trim()));
            core.rclone.detect(Some("/opt/homebrew/bin/rclone".into())).await;
            json!({ "success": true, "message": tr!("ההתקנה הושלמה בהצלחה", "Installed") })
        }
        Ok(o) => {
            let m = crate::paths::friendly_exec_error(&String::from_utf8_lossy(&o.stderr), &tr!("ההתקנה נכשלה", "Installation failed"));
            core.logs.error(tr!("שגיאה בהתקנת Homebrew: {m}", "Homebrew installation failed: {m}"));
            json!({ "success": false, "message": m })
        }
        Err(e) => {
            core.logs.error(tr!("שגיאה בהתקנת Homebrew: {e}", "Homebrew installation failed: {e}"));
            json!({ "success": false, "message": e.to_string() })
        }
    }
}

/// Parse the output of `rclone backend drives <remote>:` into `[{ id, name }]` (shared drives, sorted by name).
fn parse_shared_drives(stdout: &str) -> Vec<Value> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(stdout.trim()) else { return Vec::new() };
    let mut out: Vec<(String, String)> = items
        .iter()
        .filter_map(|d| {
            let id = d.get("id")?.as_str()?.trim().to_string();
            let name = d.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
            (!id.is_empty()).then(|| (id.clone(), if name.is_empty() { id } else { name }))
        })
        .collect();
    out.sort_by_key(|a| a.1.to_lowercase());
    out.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect()
}

/// A readable, safe remote name: letters (Hebrew too), digits, `_` and `-`.
fn shared_remote_name(source: &str, drive: &str) -> String {
    let clean = |s: &str| -> String { s.trim().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>().trim_matches('_').to_string() };
    let drive = clean(drive);
    let mut name = if drive.is_empty() { format!("{source}_shared") } else { format!("{source}_{drive}") };
    name.truncate(name.char_indices().nth(80).map_or(name.len(), |(i, _)| i));
    name
}

/// The shared drives (Google "Shared drives", Hebrew "אחסון שיתופי") the signed-in Google account can open.
pub async fn list_shared_drives(core: &Core, remote: &str) -> Result<Vec<Value>, String> {
    if !valid_remote_name(remote) || !core.rclone.detected() {
        return Err(tr!("שם החשבון אינו תקין או ש-Rclone אינו זמין", "The account name is not valid or rclone is not available"));
    }
    core.logs.command(tr!("בדיקת אחסון שיתופי בחשבון [{remote}]", "Looking for shared drives of [{remote}]"));
    let out = core.rclone.run(&["backend".into(), "drives".into(), format!("{remote}:")], Duration::from_secs(60)).await.inspect_err(|e| core.logs.error(tr!("טעינת האחסון השיתופי נכשלה: {e}", "Loading shared drives failed: {e}")))?;
    Ok(parse_shared_drives(&out.stdout))
}

/// Add a Drive account that opens one shared drive. Returns the new account name.
pub async fn add_shared_drive(core: &Core, source: &str, drive_id: &str, drive_name: &str) -> Result<String, String> {
    if drive_id.is_empty() || drive_id.len() >= 100 || !drive_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(tr!("פרטי האחסון השיתופי אינם תקינים", "The shared drive details are not valid"));
    }
    add_drive_view(core, source, drive_name, "team_drive", drive_id).await
}

/// Add a Drive account that shows what other people shared with this one ("Shared with me").
pub async fn add_shared_with_me(core: &Core, source: &str) -> Result<String, String> {
    add_drive_view(core, source, &tr!("שותפו איתי", "Shared with me"), "shared_with_me", "true").await
}

/// A second account over the same Google sign-in that opens another place, chosen by one rclone option (`key=value`).
/// It copies the sign-in and the key of `source`, so no second sign-in is needed. Secrets are never written to the log.
async fn add_drive_view(core: &Core, source: &str, label: &str, key: &str, value: &str) -> Result<String, String> {
    if !valid_remote_name(source) || !core.rclone.detected() {
        return Err(tr!("שם החשבון אינו תקין או ש-Rclone אינו זמין", "The account name is not valid or rclone is not available"));
    }
    let dump = core.rclone.run(&["config".into(), "dump".into()], Duration::from_secs(30)).await?;
    let dump: Value = serde_json::from_str(&dump.stdout).map_err(|e| e.to_string())?;
    let Some(src) = dump.get(source).filter(|c| c.get("type").and_then(Value::as_str) == Some("drive")) else {
        return Err(tr!("החשבון לא נמצא או שאינו Google Drive", "The account was not found or is not Google Drive"));
    };
    let token = src.get("token").and_then(Value::as_str).unwrap_or("");
    if token.is_empty() {
        return Err(tr!("החשבון עוד לא מחובר. התחברו אליו קודם.", "This account is not signed in yet. Sign in first."));
    }
    // a name nobody uses yet
    let base = shared_remote_name(source, label);
    let mut name = base.clone();
    let mut n = 2;
    while dump.get(&name).is_some() {
        name = format!("{base}_{n}");
        n += 1;
    }
    let mut args: Vec<String> = vec!["config".into(), "create".into(), name.clone(), "drive".into(), format!("token={token}"), format!("{key}={value}")];
    for k in ["client_id", "client_secret", "scope"] {
        if let Some(v) = src.get(k).and_then(Value::as_str).filter(|v| !v.is_empty()) {
            args.push(format!("{k}={v}"));
        }
    }
    args.push("--non-interactive".into());
    core.logs.command(tr!("הוספת \"{label}\" מחשבון [{source}] בשם [{name}]", "Adding \"{label}\" of [{source}] as [{name}]"));
    core.rclone.run(&args, Duration::from_secs(60)).await.inspect_err(|e| core.logs.error(tr!("ההוספה נכשלה: {e}", "Adding failed: {e}")))?;
    // rclone may stop at a question after saving: make sure the choice really is in the account
    let check = core.rclone.run(&["config".into(), "dump".into()], Duration::from_secs(30)).await?;
    let check: Value = serde_json::from_str(&check.stdout).map_err(|e| e.to_string())?;
    if check.get(&name).and_then(|c| c.get(key)).and_then(Value::as_str) != Some(value) {
        let fix = vec!["config".to_string(), "update".into(), name.clone(), format!("{key}={value}"), "--non-interactive".into()];
        core.rclone.run(&fix, Duration::from_secs(30)).await?;
    }
    core.logs.info(tr!("\"{label}\" נוסף כחשבון {name}", "\"{label}\" added as {name}"));
    engine_config_changed(core).await;
    Ok(name)
}

#[cfg(test)]
mod shared_drive_tests {
    use super::*;

    #[test]
    fn parses_and_sorts_drives() {
        let out = r#"[{"id":"0B","kind":"drive#teamDrive","name":"beta"},{"id":"0A","name":"Alpha"},{"name":"no id"}]"#;
        let d = parse_shared_drives(out);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0]["name"], "Alpha");
        assert_eq!(d[1]["id"], "0B");
    }

    #[test]
    fn bad_output_gives_empty_list() {
        assert!(parse_shared_drives("").is_empty());
        assert!(parse_shared_drives("not json").is_empty());
        assert!(parse_shared_drives("{}").is_empty());
    }

    #[test]
    fn remote_name_is_safe() {
        assert_eq!(shared_remote_name("work", "עמותה / משרד: 2026"), "work_עמותה___משרד__2026");
        assert!(valid_remote_name(&shared_remote_name("a", "x:y/z[1]")));
        assert_eq!(shared_remote_name("a", "  "), "a_shared");
    }
}
