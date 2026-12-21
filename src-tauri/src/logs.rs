//! The Rclone log shown in the log drawer: the last 300 lines are kept (so lines from start-up are there when the
//! drawer opens later) and each new line is pushed to the page as the `rclone:log` event.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use tauri::{AppHandle, Emitter};

use crate::types::LogEntry;

const KEEP: usize = 300;

pub struct Logs {
    app: AppHandle,
    backlog: Mutex<VecDeque<LogEntry>>,
    counter: AtomicU64,
}

#[derive(Clone, Copy)]
pub enum Level {
    Info,
    Warn,
    Error,
    Command,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
            Level::Command => "command",
        }
    }
}

impl Logs {
    pub fn new(app: AppHandle) -> Self {
        Self { app, backlog: Mutex::new(VecDeque::with_capacity(KEEP)), counter: AtomicU64::new(0) }
    }

    pub fn log(&self, level: Level, message: impl Into<String>) {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let now = chrono::Local::now();
        let entry = LogEntry {
            id: format!("log-{}-{n}", now.timestamp_millis()),
            timestamp: now.format("%H:%M:%S").to_string(),
            level: level.as_str(),
            message: message.into(),
        };
        if let Ok(mut b) = self.backlog.lock() {
            if b.len() >= KEEP {
                b.pop_front();
            }
            b.push_back(entry.clone());
        }
        let _ = self.app.emit("rclone:log", entry);
    }

    pub fn info(&self, m: impl Into<String>) {
        self.log(Level::Info, m)
    }
    pub fn warn(&self, m: impl Into<String>) {
        self.log(Level::Warn, m)
    }
    pub fn error(&self, m: impl Into<String>) {
        self.log(Level::Error, m)
    }
    pub fn command(&self, m: impl Into<String>) {
        self.log(Level::Command, m)
    }

    pub fn backlog(&self) -> Vec<LogEntry> {
        self.backlog.lock().map(|b| b.iter().cloned().collect()).unwrap_or_default()
    }
}

/// Arguments as they would be typed, for the log (quotes around anything with a space).
pub fn show_args(bin: &str, args: &[String]) -> String {
    let mut out = bin.to_string();
    for a in args {
        out.push(' ');
        if a.contains(char::is_whitespace) {
            out.push('"');
            out.push_str(a);
            out.push('"');
        } else {
            out.push_str(a);
        }
    }
    out
}
