//! One long-lived `rclone rcd` process answering requests over local HTTP (port of `electron/rcd.ts`).
//! Why: the Google login and rclone's folder knowledge stay in memory between clicks, instead of a fresh rclone
//! process per request.
//!
//! Safety: listens on 127.0.0.1 only, on a free random port; every request needs a random password that exists only
//! in this process and in the child's environment (never on its command line).

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::Value;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use crate::logs::Logs;
use crate::rclone::Rclone;

#[derive(Debug)]
pub enum RcdError {
    /// The engine cannot be used (off, not started, crashed, timed out): the caller falls back to the command line.
    Unavailable(String),
    /// rclone answered with an error about the request itself (not found, quota...). Not a reason to fall back.
    Request(String),
}

const USER: &str = "reclone";

struct Running {
    child: Child,
    port: u16,
    pass: String,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    failures: u32,
    last_failure: Option<Instant>,
}

pub struct Engine {
    rclone: Arc<Rclone>,
    logs: Arc<Logs>,
    pid_file: PathBuf,
    state: Mutex<State>,
    enabled: AtomicBool,
    disabled_by_env: bool,
    http: reqwest::Client,
}

impl Engine {
    pub fn new(rclone: Arc<Rclone>, logs: Arc<Logs>, pid_file: PathBuf) -> Self {
        Self {
            rclone,
            logs,
            pid_file,
            state: Mutex::new(State::default()),
            enabled: AtomicBool::new(true),
            disabled_by_env: std::env::var("RECLONE_NO_RCD").as_deref() == Ok("1"),
            http: reqwest::Client::builder().no_proxy().build().unwrap_or_default(),
        }
    }

    /// The engine may be used at all (switch in Settings, `RECLONE_NO_RCD=1`, rclone found).
    pub fn usable(&self) -> bool {
        self.enabled.load(Ordering::Relaxed) && !self.disabled_by_env && self.rclone.detected()
    }

    pub async fn set_enabled(self: &Arc<Self>, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
        if on {
            self.warm_up();
        } else {
            self.stop().await;
        }
    }

    /// Start in the background (safe to call many times, never fails loudly).
    pub fn warm_up(self: &Arc<Self>) {
        if !self.usable() {
            return;
        }
        let me = self.clone();
        tauri::async_runtime::spawn(async move {
            let _ = me.ensure_started().await;
        });
    }

    /// Stop the process; the next call starts a fresh one (after the account list or a key changed).
    pub async fn stop(&self) {
        let mut st = self.state.lock().await;
        if let Some(mut r) = st.running.take() {
            let _ = r.child.start_kill();
        }
        let _ = std::fs::remove_file(&self.pid_file);
    }

    /// Synchronous stop for app exit.
    pub fn stop_now(&self) {
        if let Ok(mut st) = self.state.try_lock() {
            if let Some(mut r) = st.running.take() {
                let _ = r.child.start_kill();
            }
        }
        let _ = std::fs::remove_file(&self.pid_file);
    }

    /// A leftover engine from a crash (Mac / Linux): stop it if the PID still belongs to `rclone rcd`.
    fn kill_leftover(&self) {
        #[cfg(unix)]
        if let Ok(text) = std::fs::read_to_string(&self.pid_file) {
            if let Ok(pid) = text.trim().parse::<i32>() {
                if pid > 1 {
                    let out = std::process::Command::new("ps").args(["-p", &pid.to_string(), "-o", "command="]).output();
                    if let Ok(o) = out {
                        let cmd = String::from_utf8_lossy(&o.stdout);
                        if cmd.contains("rclone") && cmd.split_whitespace().any(|w| w == "rcd") {
                            // SAFETY: plain signal to a process we verified is our own leftover rclone rcd
                            unsafe {
                                libc::kill(pid, libc::SIGTERM);
                            }
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&self.pid_file);
    }

    fn free_port() -> Result<u16, String> {
        let l = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        Ok(l.local_addr().map_err(|e| e.to_string())?.port())
    }

    fn auth(pass: &str) -> String {
        format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{USER}:{pass}")))
    }

    /// Port and password of a running engine, starting one if needed.
    async fn ensure_started(&self) -> Result<(u16, String), RcdError> {
        if !self.usable() {
            return Err(RcdError::Unavailable("disabled".into()));
        }
        let mut st = self.state.lock().await;
        if let Some(r) = st.running.as_mut() {
            match r.child.try_wait() {
                Ok(None) => return Ok((r.port, r.pass.clone())),
                _ => st.running = None, // it exited: start a new one below
            }
        }
        if st.failures >= 3 && st.last_failure.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return Err(RcdError::Unavailable("recently failed".into()));
        }
        match self.start().await {
            Ok(r) => {
                let out = (r.port, r.pass.clone());
                st.failures = 0;
                st.running = Some(r);
                self.logs.info(tr!("מנוע Rclone מהיר פעיל ברקע (פורט {})", "Background rclone engine running (port {})", out.0));
                Ok(out)
            }
            Err(e) => {
                st.failures += 1;
                st.last_failure = Some(Instant::now());
                Err(RcdError::Unavailable(e))
            }
        }
    }

    async fn start(&self) -> Result<Running, String> {
        self.kill_leftover();
        let port = Self::free_port()?;
        let pass = {
            let mut b = [0u8; 24];
            rand::fill(&mut b[..]);
            hex::encode(b)
        };
        let mut args = vec!["rcd".to_string(), "--rc-addr".into(), format!("127.0.0.1:{port}"), "--rc-serve".into()];
        // only a path rclone itself reported; otherwise rclone finds its accounts file on its own (RCLONE_CONFIG...)
        if let Some(cfg) = self.rclone.known_config_path() {
            args.push("--config".into());
            args.push(cfg);
        }
        let mut cmd = Command::new(self.rclone.path());
        cmd.args(&args)
            .env("RCLONE_RC_USER", USER)
            .env("RCLONE_RC_PASS", &pass)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        if let Some(pid) = child.id() {
            let _ = std::fs::write(&self.pid_file, pid.to_string());
        }
        // wait until it answers
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                let _ = std::fs::remove_file(&self.pid_file);
                return Err(format!("rcd exited ({status})"));
            }
            if self.raw_call(port, &pass, "rc/noop", &serde_json::json!({}), Duration::from_millis(1500)).await.is_ok() {
                return Ok(Running { child, port, pass });
            }
            if Instant::now() > deadline {
                let _ = child.start_kill();
                let _ = std::fs::remove_file(&self.pid_file);
                return Err("rcd did not start in time".into());
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    }

    async fn raw_call(&self, port: u16, pass: &str, method: &str, params: &Value, timeout: Duration) -> Result<Value, RcdError> {
        let res = self
            .http
            .post(format!("http://127.0.0.1:{port}/{method}"))
            .header(reqwest::header::AUTHORIZATION, Self::auth(pass))
            .json(params)
            .timeout(timeout)
            .send()
            .await
            .map_err(|e| RcdError::Unavailable(if e.is_timeout() { "timeout".into() } else { e.to_string() }))?;
        let status = res.status();
        let text = res.text().await.map_err(|e| RcdError::Unavailable(e.to_string()))?;
        let json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(if json.is_null() { serde_json::json!({}) } else { json });
        }
        if status.as_u16() == 401 {
            return Err(RcdError::Unavailable("auth rejected".into()));
        }
        let msg = json.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| if text.is_empty() { format!("HTTP {status}") } else { text });
        Err(RcdError::Request(msg))
    }

    /// Call an rclone remote-control method such as `operations/list`.
    pub async fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, RcdError> {
        let (port, pass) = self.ensure_started().await?;
        match self.raw_call(port, &pass, method, &params, timeout).await {
            Err(RcdError::Unavailable(e)) => {
                // a dead or stuck process must not be reused
                self.logs.warn(tr!("מנוע הרקע לא הגיב ({e}), עוברים זמנית לפקודות רגילות", "The background engine did not answer ({e}); using plain rclone commands for now"));
                self.stop().await;
                Err(RcdError::Unavailable(e))
            }
            other => other,
        }
    }

    /// Address and password for reading a cloud file directly (preview streaming of video, sound, PDF, pictures).
    pub async fn serve_endpoint(&self) -> Option<(String, String)> {
        let (port, pass) = self.ensure_started().await.ok()?;
        Some((format!("http://127.0.0.1:{port}"), Self::auth(&pass)))
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }
}
