//! The JSON shapes of `src/types/index.ts`, field for field, so the UI cannot tell the two editions apart.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RcloneItem {
    #[serde(rename = "Path")]
    pub path: String,
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Size", default)]
    pub size: i64,
    #[serde(rename = "MimeType", skip_serializing_if = "Option::is_none", default)]
    pub mime_type: Option<String>,
    #[serde(rename = "ModTime", default)]
    pub mod_time: String,
    #[serde(rename = "IsDir", default)]
    pub is_dir: bool,
    #[serde(rename = "ID", skip_serializing_if = "Option::is_none", default)]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RemoteStorageInfo {
    pub total: f64,
    pub used: f64,
    pub free: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trashed: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub icon: String,
    pub is_local: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_union: Option<bool>,
    /// a Google Drive account that opens one shared drive (`team_drive` in rclone.conf)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_shared_drive: bool,
    /// a Google Drive account that shows "Shared with me" (`shared_with_me` in rclone.conf)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_shared_with_me: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncMode {
    Mirror,
    Update,
    Move,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncFilters {
    #[serde(default)]
    pub include: Option<Vec<String>>,
    #[serde(default)]
    pub min_age_days: Option<f64>,
}

/// What the UI sends to start a transfer (`TransferTask`). Only the fields the engine reads.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferTask {
    pub id: String,
    pub name: String,
    pub src_remote: String,
    pub src_path: String,
    pub dst_remote: String,
    pub dst_path: String,
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub is_dir: Option<bool>,
    #[serde(default)]
    pub sync_mode: Option<SyncMode>,
    #[serde(default)]
    pub filters: Option<SyncFilters>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BwSchedule {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub limit: String,
}

/// The performance settings sent with every transfer (`loadPerfSettings()` in the UI).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSettings {
    #[serde(default)]
    pub transfers: Option<u32>,
    #[serde(default)]
    pub checkers: Option<u32>,
    #[serde(default)]
    pub retries: Option<u32>,
    #[serde(default)]
    pub checksum: bool,
    #[serde(default)]
    pub bwlimit_download: String,
    #[serde(default)]
    pub bwlimit_upload: String,
    #[serde(default)]
    pub bw_schedule: Option<BwSchedule>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransferSubFile {
    pub name: String,
    pub size: f64,
    pub transferred: f64,
    pub percentage: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta: Option<String>,
    pub status: &'static str,
}

/// A progress / status update (`Partial<TransferTask> & { id }`). Missing fields are left out of the JSON.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferUpdate {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transferred: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percentage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_bytes: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfers_count: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_transfers_count: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub_files: Option<Vec<TransferSubFile>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncPreviewEntry {
    pub path: String,
    pub size: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncCounts {
    pub copy: u64,
    pub update: u64,
    pub del: u64,
    pub same: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncBytes {
    pub copy: f64,
    pub update: f64,
    pub del: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPreview {
    pub copy: Vec<SyncPreviewEntry>,
    pub update: Vec<SyncPreviewEntry>,
    pub del: Vec<SyncPreviewEntry>,
    pub del_dirs: Vec<String>,
    pub counts: SyncCounts,
    pub bytes: SyncBytes,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub id: String,
    pub timestamp: String,
    pub level: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RcloneSettings {
    pub rclone_path: String,
    pub rclone_detected: bool,
    pub rclone_version: String,
    pub rclone_config_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectResult {
    pub detected: bool,
    pub path: String,
    pub version: String,
    pub config_path: String,
}
