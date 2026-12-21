//! Shared engine state (one per app, kept by Tauri as managed state) and the "engine first, command line second"
//! rule used by every cloud request.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tauri::AppHandle;

use crate::logs::Logs;
use crate::rcd::{Engine, RcdError};
use crate::rclone::Rclone;
use crate::transfers::Transfers;

/// Stops something that runs in the background (a dry run, a search).
pub type Cancel = Box<dyn FnOnce() + Send>;

pub struct Core {
    pub app: AppHandle,
    pub logs: Arc<Logs>,
    pub rclone: Arc<Rclone>,
    pub engine: Arc<Engine>,
    pub transfers: Arc<Transfers>,
    pub sync_previews: Mutex<HashMap<String, Cancel>>,
    pub searches: Mutex<HashMap<String, Cancel>>,
    /// cloud files copied only to be looked at (emptied at start and at quit)
    pub preview_dir: PathBuf,
    /// thumbnails (video frames, PDF first pages, cloud pictures)
    pub thumb_dir: PathBuf,
    /// true once the first rclone detection at start-up is done (Electron finishes it before the window opens;
    /// here the window opens at once, so the first status questions wait for it)
    started: tokio::sync::watch::Sender<bool>,
}

impl Core {
    pub fn new(app: AppHandle, data_dir: PathBuf) -> Self {
        let logs = Arc::new(Logs::new(app.clone()));
        let rclone = Arc::new(Rclone::new(data_dir.clone(), logs.clone()));
        let engine = Arc::new(Engine::new(rclone.clone(), logs.clone(), data_dir.join("rcd.pid")));
        let transfers = Arc::new(Transfers::new(app.clone(), rclone.clone(), logs.clone()));
        let tmp = std::env::temp_dir();
        Self {
            app,
            logs,
            rclone,
            engine,
            transfers,
            sync_previews: Mutex::new(HashMap::new()),
            searches: Mutex::new(HashMap::new()),
            preview_dir: tmp.join("reclone-rs-preview"),
            thumb_dir: tmp.join("reclone-rs-thumbs"),
            started: tokio::sync::watch::channel(false).0,
        }
    }

    pub fn mark_started(&self) {
        self.started.send_replace(true);
    }

    /// Wait (at most 20 s) until the start-up detection of rclone has finished.
    pub async fn wait_started(&self) {
        let mut rx = self.started.subscribe();
        let _ = tokio::time::timeout(Duration::from_secs(20), rx.wait_for(|v| *v)).await;
    }

    /// Try the background engine; use the plain command only when the engine itself is unavailable.
    /// A real error from rclone (not found, quota...) is returned as is.
    pub async fn via<F>(&self, method: &str, params: Value, timeout: Duration, fallback: F) -> Result<Value, String>
    where
        F: Future<Output = Result<Value, String>>,
    {
        if !self.engine.usable() {
            return fallback.await;
        }
        match self.engine.call(method, params, timeout).await {
            Ok(v) => Ok(v),
            Err(RcdError::Unavailable(_)) => fallback.await,
            Err(RcdError::Request(m)) => Err(m),
        }
    }
}
