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

fn open_url(core: &Core, url: &str) {
    use tauri_plugin_opener::OpenerExt;
    if url.starts_with("https://") || url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:") {
        let _ = core.app.opener().open_url(url, None::<&str>);
    }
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

/// Run an rclone sign-in command: the address it prints is opened in the browser once; ends with its exit code.
async fn run_with_sign_in(core: &Core, args: Vec<String>, timeout: Duration, local_only: bool) -> Result<(), String> {
    let mut cmd = core.rclone.command(&args);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        core.logs.error(tr!("שגיאת הרצה: {e}", "Could not run: {e}"));
        e.to_string()
    })?;
    let opened = Arc::new(Mutex::new(false));
    let mut tasks = Vec::new();
    let streams: Vec<Box<dyn AsyncRead + Unpin + Send>> = [child.stdout.take().map(|s| Box::new(s) as Box<dyn AsyncRead + Unpin + Send>), child.stderr.take().map(|s| Box::new(s) as Box<_>)]
        .into_iter()
        .flatten()
        .collect();
    for stream in streams {
        let opened = opened.clone();
        let logs = core.logs.clone();
        let app = core.app.clone();
        tasks.push(tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let t = line.trim();
                if !t.is_empty() && !t.to_lowercase().contains("client_secret") {
                    logs.info(format!("[Rclone Auth] {t}"));
                }
                if let Some(url) = oauth_url(t) {
                    if local_only && !(url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")) {
                        continue;
                    }
                    let mut o = opened.lock().await;
                    if !*o {
                        *o = true;
                        logs.info(tr!("פותח דפדפן לאימות OAuth: {url}", "Opening the browser to sign in: {url}"));
                        use tauri::Manager;
                        if let Some(core) = app.try_state::<Arc<Core>>() {
                            open_url(&core, &url);
                        }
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
        match run_with_sign_in(core, args, Duration::from_secs(10 * 60), false).await {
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
    if let Err(e) = run_with_sign_in(core, reconnect, Duration::from_secs(5 * 60), true).await {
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
