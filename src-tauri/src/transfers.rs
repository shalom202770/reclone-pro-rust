//! Transfers (port of `startTransfer`, `parseRcloneOutput`, pause / resume / cancel in `electron/rclone.ts` and the
//! 100 ms progress throttle in `electron/main.ts`).
//!
//! Each transfer is its own rclone process: pause and resume act on that process only, and a failed or killed transfer
//! never touches the background engine the file browser depends on. Progress comes from rclone's JSON stats lines.
//!
//! Throttle: per transfer at most one "running" update every 100 ms (the newest one wins, the last one is never lost);
//! any other status (completed, failed, paused...) goes out at once and drops a pending update.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::logs::{show_args, Logs};
use crate::paths::{clean_cloud_path, eta_hebrew, is_local_remote, permission_error, rclone_error, sanitize_local_path, sync_problem};
use crate::rclone::Rclone;
use crate::types::{TransferSettings, TransferSubFile, TransferTask, TransferUpdate};

const THROTTLE: Duration = Duration::from_millis(100);

struct Active {
    pid: u32,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct Throttle {
    last_sent: Option<Instant>,
    pending: Option<TransferUpdate>,
    armed: bool,
}

pub struct Transfers {
    app: AppHandle,
    rclone: Arc<Rclone>,
    logs: Arc<Logs>,
    active: Mutex<HashMap<String, Active>>,
    throttle: Mutex<HashMap<String, Throttle>>,
    channel: Mutex<Option<Channel<Value>>>,
}

fn mbps(bytes_per_sec: f64) -> String {
    format!("{:.2} MB/s", bytes_per_sec / (1024.0 * 1024.0))
}

impl Transfers {
    pub fn new(app: AppHandle, rclone: Arc<Rclone>, logs: Arc<Logs>) -> Self {
        Self {
            app,
            rclone,
            logs,
            active: Mutex::new(HashMap::new()),
            throttle: Mutex::new(HashMap::new()),
            channel: Mutex::new(None),
        }
    }

    /// The page registers one channel at start-up (and again after a reload); every progress update goes through it.
    pub fn set_channel(&self, ch: Channel<Value>) {
        if let Ok(mut c) = self.channel.lock() {
            *c = Some(ch);
        }
    }

    fn deliver(&self, u: &TransferUpdate) {
        let Ok(v) = serde_json::to_value(u) else { return };
        let sent = self.channel.lock().ok().and_then(|c| c.as_ref().map(|ch| ch.send(v.clone()).is_ok())).unwrap_or(false);
        if !sent {
            let _ = self.app.emit("rclone:transfer-progress", v);
        }
    }

    /// Send an update through the 100 ms throttle.
    pub fn emit(self: &Arc<Self>, u: TransferUpdate) {
        let id = u.id.clone();
        let running = u.status == Some("running");
        let mut map = match self.throttle.lock() {
            Ok(m) => m,
            Err(e) => e.into_inner(),
        };
        if !running {
            map.remove(&id); // a pending timer finds nothing and stops
            drop(map);
            self.notify_finished(&u);
            self.deliver(&u);
            return;
        }
        let t = map.entry(id.clone()).or_default();
        let now = Instant::now();
        let elapsed = t.last_sent.map(|l| now.duration_since(l));
        if elapsed.is_none_or(|e| e >= THROTTLE) {
            t.pending = None;
            t.last_sent = Some(now);
            drop(map);
            self.deliver(&u);
            return;
        }
        t.pending = Some(u);
        if t.armed {
            return;
        }
        t.armed = true;
        let wait = THROTTLE - elapsed.unwrap_or_default();
        drop(map);
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(wait).await;
            let next = {
                let mut map = me.throttle.lock().unwrap_or_else(|e| e.into_inner());
                match map.get_mut(&id) {
                    Some(t) => {
                        t.armed = false;
                        t.last_sent = Some(Instant::now());
                        t.pending.take()
                    }
                    None => None,
                }
            };
            if let Some(u) = next {
                me.deliver(&u);
            }
        });
    }

    /// System notification when one transfer ends (same texts as the Electron edition).
    fn notify_finished(&self, u: &TransferUpdate) {
        #[cfg(desktop)]
        {
            use tauri_plugin_notification::NotificationExt;
            let (title, body) = match u.status {
                Some("completed") => (
                    tr!("ההעברה הושלמה", "Transfer finished"),
                    u.task_name.as_ref().map(|n| tr!("העברת \"{n}\" הסתיימה בהצלחה", "\"{n}\" was transferred")).unwrap_or_else(|| tr!("ההעברה הסתיימה בהצלחה", "The transfer finished")),
                ),
                Some("failed") => (
                    tr!("ההעברה נכשלה", "Transfer failed"),
                    u.task_name
                        .as_ref()
                        .map(|n| tr!("העברת \"{n}\" נכשלה: {}", "\"{n}\" failed: {}", u.error.clone().unwrap_or_else(|| tr!("שגיאה", "error"))))
                        .unwrap_or_else(|| tr!("ההעברה נכשלה", "The transfer failed")),
                ),
                _ => return,
            };
            let _ = self.app.notification().builder().title(title).body(body).show();
        }
    }

    fn fail(self: &Arc<Self>, task: &TransferTask, error: String) {
        self.logs.error(error.clone());
        self.emit(TransferUpdate {
            id: task.id.clone(),
            task_name: Some(task.name.clone()),
            status: Some("failed"),
            error: Some(error),
            speed: Some("0 B/s".into()),
            speed_bytes: Some(0.0),
            ..Default::default()
        });
    }

    pub fn start(self: &Arc<Self>, task: TransferTask, settings: TransferSettings) {
        self.logs.command(tr!("התחלת העברה: {} מ-[{}:{}] ל-[{}:{}]", "Transfer started: {} from [{}:{}] to [{}:{}]", task.name, task.src_remote, task.src_path, task.dst_remote, task.dst_path));
        if !self.rclone.detected() {
            return self.fail(&task, tr!("לא ניתן לבצע העברה ללא מנוע Rclone פעיל במערכת.", "rclone is not available, so nothing can be transferred."));
        }
        let src_local = is_local_remote(&task.src_remote);
        let dst_local = is_local_remote(&task.dst_remote);
        let src_path: PathBuf = if src_local { sanitize_local_path(&task.src_path) } else { PathBuf::from(clean_cloud_path(&task.src_path)) };
        let dst_path: PathBuf = if dst_local { sanitize_local_path(&task.dst_path) } else { PathBuf::from(clean_cloud_path(&task.dst_path)) };

        // a sync names the folder it fills, so a shared folder itself is a fine target; a plain copy names the new item
        if !dst_local {
            let dst = dst_path.to_string_lossy();
            if task.sync_mode.is_none() || dst.is_empty() {
                if let Err(e) = self.rclone.check_can_write(&task.dst_remote, &dst) {
                    return self.fail(&task, e);
                }
            }
        }

        // 1. local source must exist and be readable
        if src_local {
            if !src_path.exists() {
                return self.fail(&task, tr!("הקובץ או התיקייה המקומיים לא נמצאו בנתיב: {}", "Not found on this computer: {}", src_path.display()));
            }
            let readable = if src_path.is_dir() { std::fs::read_dir(&src_path).map(|_| ()) } else { std::fs::File::open(&src_path).map(|_| ()) };
            if let Err(e) = readable {
                return self.fail(&task, permission_error(&src_path, &e));
            }
        }
        // 2. local target folder must exist (created) and be writable
        if dst_local {
            let dir = if task.is_dir == Some(false) { dst_path.parent().map(PathBuf::from).unwrap_or_else(|| dst_path.clone()) } else { dst_path.clone() };
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return self.fail(&task, permission_error(&dir, &e));
            }
            if std::fs::metadata(&dir).map(|m| m.permissions().readonly()).unwrap_or(false) {
                let e = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
                return self.fail(&task, permission_error(&dir, &e));
            }
        }

        let mut single_file = match task.is_dir {
            Some(true) => false,
            Some(false) => true,
            None => src_local && !src_path.is_dir(),
        };

        // a folder sync the user saw in the dry run: checked again here, right before it runs
        if let Some(mode) = task.sync_mode {
            if let Some(problem) = sync_problem(&task.src_remote, &task.src_path, &task.dst_remote, &task.dst_path, mode) {
                return self.emit(TransferUpdate {
                    id: task.id.clone(),
                    task_name: Some(task.name.clone()),
                    status: Some("failed"),
                    error: Some(format!("blocked:{problem}")),
                    speed: Some("0 B/s".into()),
                    speed_bytes: Some(0.0),
                    ..Default::default()
                });
            }
            single_file = false;
        }

        let mut op = match task.sync_mode {
            Some(crate::types::SyncMode::Mirror) => "sync".to_string(),
            Some(crate::types::SyncMode::Move) => "move".to_string(),
            Some(crate::types::SyncMode::Update) => "copy".to_string(),
            None => task.operation.clone().unwrap_or_else(|| if single_file { "copyto".into() } else { "copy".into() }),
        };
        op = match (single_file, op.as_str()) {
            (true, "copy") => "copyto".into(),
            (true, "move") => "moveto".into(),
            (false, "copyto") => "copy".into(),
            (false, "moveto") => "move".into(),
            _ => op,
        };
        // never anything but these five
        if !matches!(op.as_str(), "copy" | "copyto" | "move" | "moveto" | "sync") {
            return self.fail(&task, tr!("פעולה לא מוכרת: {op}", "Unknown operation: {op}"));
        }
        if op == "sync" && task.sync_mode != Some(crate::types::SyncMode::Mirror) {
            return self.fail(&task, tr!("סנכרון מראה מותר רק אחרי תצוגה מקדימה שאושרה", "A mirror sync runs only after an approved preview"));
        }

        let endpoint = |local: bool, remote: &str, p: &PathBuf| -> String {
            if local {
                p.to_string_lossy().into_owned()
            } else {
                format!("{remote}:{}", p.to_string_lossy())
            }
        };
        let mut args: Vec<String> = vec![
            op,
            endpoint(src_local, &task.src_remote, &src_path),
            endpoint(dst_local, &task.dst_remote, &dst_path),
            format!("--transfers={}", settings.transfers.filter(|n| *n > 0).unwrap_or(8)),
            format!("--checkers={}", settings.checkers.filter(|n| *n > 0).unwrap_or(16)),
            format!("--retries={}", settings.retries.filter(|n| *n > 0).unwrap_or(3)),
            "--drive-chunk-size=64M".into(),
            "--buffer-size=32M".into(),
            "--stats=1s".into(),
            "--stats-log-level=NOTICE".into(),
            "--use-json-log".into(),
        ];
        if settings.checksum {
            args.push("--checksum".into());
        }
        let bw = crate::bwlimit::build(&settings);
        if !bw.is_empty() {
            args.push(format!("--bwlimit={bw}"));
        }
        if single_file {
            // never --no-check-dest here: it switches --ignore-existing off, and a file with the same name is replaced
            args.push("--no-traverse".into());
        } else {
            args.push("--fast-list".into());
        }
        // plain copies never overwrite; an approved sync updates changed files
        if task.sync_mode.is_none() {
            args.push("--ignore-existing".into());
        } else {
            args.extend(crate::paths::filter_args(task.filters.as_ref()));
        }
        self.logs.command(tr!("הפעלת פקודה: {}", "Running: {}", show_args(&self.rclone.path(), &args)));

        let mut cmd = self.rclone.command(&args);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return self.fail(&task, tr!("שגיאת תהליך: {}", "Process error: {}", permission_error(&src_path, &e))),
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Ok(mut a) = self.active.lock() {
            a.insert(task.id.clone(), Active { pid: child.id().unwrap_or(0), cancelled: cancelled.clone() });
        }

        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            let last_error = Arc::new(Mutex::new(String::new()));
            let moved = Arc::new(AtomicU64::new(0)); // files rclone reports as sent
            let mut readers = Vec::new();
            for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>), child.stderr.take().map(|s| Box::new(s) as Box<_>)].into_iter().flatten() {
                let me = me.clone();
                let id = task.id.clone();
                let last_error = last_error.clone();
                let moved = moved.clone();
                readers.push(tauri::async_runtime::spawn(async move {
                    let mut lines = BufReader::new(stream).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        me.read_line(&id, &line, &last_error, &moved);
                    }
                }));
            }
            let status = child.wait().await;
            for r in readers {
                let _ = r.await;
            }
            if let Ok(mut a) = me.active.lock() {
                a.remove(&task.id);
            }
            if cancelled.load(Ordering::SeqCst) {
                return; // "cancelled" was already sent
            }
            match status {
                // rclone left the one file alone because its name is taken: say so, it is not a success
                Ok(s) if s.success() && single_file && moved.load(Ordering::Relaxed) == 0 => {
                    me.fail(&task, tr!("כבר יש ביעד קובץ בשם \"{}\". שום דבר לא השתנה.", "The target already has a file named \"{}\". Nothing was changed.", task.name));
                }
                Ok(s) if s.success() => {
                    me.logs.info(tr!("ההעברה הושלמה בהצלחה: {}", "Transfer finished: {}", task.name));
                    me.emit(TransferUpdate {
                        id: task.id.clone(),
                        task_name: Some(task.name.clone()),
                        status: Some("completed"),
                        percentage: Some(100.0),
                        speed: Some("0 B/s".into()),
                        speed_bytes: Some(0.0),
                        eta: Some(tr!("הסתיים", "Done")),
                        sub_files: Some(Vec::new()),
                        ..Default::default()
                    });
                }
                Ok(s) => {
                    let raw = last_error.lock().map(|e| e.clone()).unwrap_or_default();
                    let raw = if raw.is_empty() { tr!("קוד יציאה {}", "exit code {}", s.code().unwrap_or(-1)) } else { raw };
                    me.fail(&task, rclone_error(&raw, &task.name, &task.dst_remote));
                }
                Err(e) => me.fail(&task, tr!("שגיאת תהליך: {e}", "Process error: {e}")),
            }
        });
    }

    /// One line of rclone output: a JSON stats line becomes a progress update, errors are remembered.
    fn read_line(self: &Arc<Self>, id: &str, line: &str, last_error: &Mutex<String>, moved: &AtomicU64) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let remember = |e: &str| {
            if let Ok(mut l) = last_error.lock() {
                *l = e.to_string();
            }
        };
        let Ok(json) = serde_json::from_str::<Value>(trimmed) else {
            let low = trimmed.to_lowercase();
            if trimmed.contains("ERROR") || trimmed.contains("Failed to") || low.contains("permission denied") || low.contains("operation not permitted") || low.contains("no such file") {
                remember(trimmed);
            }
            self.logs.info(format!("[Rclone] {trimmed}"));
            return;
        };
        if json.get("level").and_then(Value::as_str) == Some("error") || json.get("error").is_some() {
            let msg = json.get("msg").and_then(Value::as_str).or_else(|| json.get("error").and_then(Value::as_str)).unwrap_or("");
            if !msg.is_empty() {
                remember(msg);
            }
        }
        let Some(stats) = json.get("stats") else { return };
        let n = |k: &str| stats.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let bytes = n("bytes");
        let total = match n("totalBytes") {
            t if t > 0.0 => t,
            _ => 1.0,
        };
        let speed = n("speed");
        moved.fetch_max(n("transfers") as u64, Ordering::Relaxed);
        let sub_files = stats
            .get("transferring")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .map(|f| {
                        let g = |k: &str| f.get(k).and_then(Value::as_f64);
                        TransferSubFile {
                            name: f.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                            size: g("size").unwrap_or(0.0),
                            transferred: g("bytes").unwrap_or(0.0),
                            percentage: g("percentage").unwrap_or(0.0),
                            speed: g("speed").filter(|s| *s > 0.0).map(mbps),
                            eta: f.get("eta").filter(|e| !e.is_null()).map(|e| eta_hebrew(e.as_f64())),
                            status: "transferring",
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.emit(TransferUpdate {
            id: id.to_string(),
            status: Some("running"),
            transferred: Some(bytes),
            size: Some(total),
            percentage: Some(((bytes / total) * 100.0).round().min(100.0)),
            speed_bytes: Some(speed),
            speed: Some(mbps(speed)),
            eta: Some(if stats.get("eta").is_some_and(|e| !e.is_null()) { eta_hebrew(stats.get("eta").and_then(Value::as_f64)) } else { "--".into() }),
            transfers_count: Some(n("transfers")),
            total_transfers_count: Some(n("totalTransfers")),
            sub_files: Some(sub_files),
            ..Default::default()
        });
    }

    fn pid_of(&self, id: &str) -> Option<(u32, Arc<AtomicBool>)> {
        self.active.lock().ok()?.get(id).map(|a| (a.pid, a.cancelled.clone()))
    }

    pub fn pause(self: &Arc<Self>, id: &str) {
        let Some((pid, _)) = self.pid_of(id) else { return };
        if proc_ctl::suspend(pid, true) {
            self.emit(TransferUpdate { id: id.into(), status: Some("paused"), speed: Some("0 B/s".into()), speed_bytes: Some(0.0), ..Default::default() });
            self.logs.info(tr!("משימה הושהתה: {id}", "Paused: {id}"));
        }
    }

    pub fn resume(self: &Arc<Self>, id: &str) {
        let Some((pid, _)) = self.pid_of(id) else { return };
        if proc_ctl::suspend(pid, false) {
            self.emit(TransferUpdate { id: id.into(), status: Some("running"), ..Default::default() });
            self.logs.info(tr!("משימה חודשה: {id}", "Resumed: {id}"));
        }
    }

    pub fn cancel(self: &Arc<Self>, id: &str) {
        let Some((pid, cancelled)) = self.pid_of(id) else { return };
        cancelled.store(true, Ordering::SeqCst);
        proc_ctl::terminate(pid);
        if let Ok(mut a) = self.active.lock() {
            a.remove(id);
        }
        self.emit(TransferUpdate { id: id.into(), status: Some("cancelled"), speed: Some("0 B/s".into()), speed_bytes: Some(0.0), ..Default::default() });
        self.logs.warn(tr!("משימה בוטלה: {id}", "Cancelled: {id}"));
    }

    /// App is closing: no rclone transfer may outlive it.
    pub fn stop_all(&self) {
        let list: Vec<(u32, Arc<AtomicBool>)> = self.active.lock().map(|a| a.values().map(|v| (v.pid, v.cancelled.clone())).collect()).unwrap_or_default();
        for (pid, c) in list {
            c.store(true, Ordering::SeqCst);
            proc_ctl::terminate(pid);
        }
    }
}

/// Pause / resume / stop one process by its id.
pub mod proc_ctl {
    #[cfg(unix)]
    pub fn suspend(pid: u32, pause: bool) -> bool {
        if pid == 0 {
            return false;
        }
        // SAFETY: plain signal to the rclone child we started
        unsafe { libc::kill(pid as i32, if pause { libc::SIGSTOP } else { libc::SIGCONT }) == 0 }
    }

    #[cfg(unix)]
    pub fn terminate(pid: u32) {
        if pid == 0 {
            return;
        }
        // SAFETY: as above. SIGCONT after SIGTERM so a paused process can act on it.
        unsafe {
            libc::kill(pid as i32, libc::SIGTERM);
            libc::kill(pid as i32, libc::SIGCONT);
        }
    }

    /// Windows has no SIGSTOP: every thread of the process is suspended / resumed.
    #[cfg(windows)]
    pub fn suspend(pid: u32, pause: bool) -> bool {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
        use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME};
        if pid == 0 {
            return false;
        }
        // SAFETY: documented Win32 calls on handles we open and close here
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
            let mut any = false;
            if Thread32First(snap, &mut entry) != 0 {
                loop {
                    if entry.th32OwnerProcessID == pid {
                        let h = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                        if !h.is_null() {
                            if pause {
                                SuspendThread(h);
                            } else {
                                ResumeThread(h);
                            }
                            CloseHandle(h);
                            any = true;
                        }
                    }
                    if Thread32Next(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
            any
        }
    }

    #[cfg(windows)]
    pub fn terminate(pid: u32) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        if pid == 0 {
            return;
        }
        // SAFETY: handle opened and closed here
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                TerminateProcess(h, 1);
                CloseHandle(h);
            }
        }
    }
}
