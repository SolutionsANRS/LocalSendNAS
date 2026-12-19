//! Runtime paths, compile-time constants and persistent application settings.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "LocalSendNAS";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// LocalSend protocol version announced to clients.
pub const PROTOCOL_VERSION: &str = "2.1";
pub const DEFAULT_MULTICAST_GROUP: &str = "224.0.0.167";
pub const DEFAULT_DISCOVERY_PORT: u16 = 53317;
pub const DEFAULT_WEB_PORT: u16 = 53380;
pub const DEFAULT_FIRST_TRANSFER_PORT: u16 = 53317;

/// GitHub repository used for updates when none is configured.
/// Injected at build time by the release workflow (`github.repository`).
pub fn default_repo() -> &'static str {
    option_env!("LSN_DEFAULT_REPO").unwrap_or("")
}

/// Architecture family this binary was packaged for (armv7, aarch64, x86_64).
pub fn build_arch() -> &'static str {
    match option_env!("LSN_BUILD_ARCH") {
        Some(a) if !a.is_empty() => a,
        _ => {
            if cfg!(target_arch = "arm") {
                "armv7"
            } else if cfg!(target_arch = "aarch64") {
                "aarch64"
            } else if cfg!(target_arch = "x86_64") {
                "x86_64"
            } else {
                "unknown"
            }
        }
    }
}

pub fn update_public_key() -> &'static str {
    env!("LSN_UPDATE_PUBKEY")
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub db: PathBuf,
    pub thumbs: PathBuf,
    pub logs: PathBuf,
    pub backups: PathBuf,
    pub updates: PathBuf,
    pub web_cert: PathBuf,
}

impl Paths {
    pub fn new(data: &Path) -> Self {
        Self {
            data: data.to_path_buf(),
            db: data.join("localsendnas.db"),
            thumbs: data.join("thumbs"),
            logs: data.join("logs"),
            backups: data.join("backups"),
            updates: data.join("updates"),
            web_cert: data.join("web-tls.pem"),
        }
    }

    pub fn ensure(&self) -> std::io::Result<()> {
        for d in [
            &self.data,
            &self.thumbs,
            &self.logs,
            &self.backups,
            &self.updates,
        ] {
            std::fs::create_dir_all(d)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.data, std::fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateStrategy {
    /// IMG.jpg -> IMG (1).jpg
    Rename,
    /// Skip files strictly identical (same size and SHA-256), rename otherwise.
    SkipIdentical,
    /// Hold the transfer until the administrator decides.
    Ask,
    /// Replace existing file (only when explicitly selected).
    Overwrite,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    Manual,
    Notify,
    Auto,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    Stable,
    Beta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub setup_complete: bool,
    pub device_name: String,
    pub language: String,
    pub theme: String,
    pub web_port: u16,
    pub web_https: bool,
    pub multicast_group: String,
    pub discovery_port: u16,
    /// "https" (default, required by most clients) or "http".
    pub protocol: String,
    /// Seconds between periodic multicast announcements (0 = only at startup).
    pub announce_interval_secs: u64,
    pub max_concurrent_transfers: usize,
    /// Global maximum file size in bytes (0 = unlimited).
    pub max_file_size: u64,
    pub duplicate_strategy: DuplicateStrategy,
    /// Convert received HEIC/HEIF photos to JPEG.
    pub convert_heic: bool,
    /// Keep the HEIC file next to the converted JPEG.
    pub heic_keep_original: bool,
    /// Folders the web interface and destinations are allowed to use.
    pub allowed_roots: Vec<String>,
    pub thumb_cache_mb: u64,
    pub thumb_workers: usize,
    pub history_days: u32,
    pub log_days: u32,
    pub pending_timeout_secs: u64,
    pub update_repo: String,
    /// Optional read-only token for private repositories (never exported).
    pub github_token: String,
    pub update_channel: UpdateChannel,
    pub update_mode: UpdateMode,
    pub update_check_hours: u64,
    pub allow_downgrade: bool,
    pub session_hours: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            setup_complete: false,
            device_name: "NAS".into(),
            language: "fr".into(),
            theme: "light".into(),
            web_port: DEFAULT_WEB_PORT,
            web_https: false,
            multicast_group: DEFAULT_MULTICAST_GROUP.into(),
            discovery_port: DEFAULT_DISCOVERY_PORT,
            protocol: "https".into(),
            announce_interval_secs: 300,
            max_concurrent_transfers: 3,
            max_file_size: 0,
            duplicate_strategy: DuplicateStrategy::Rename,
            convert_heic: false,
            heic_keep_original: false,
            allowed_roots: Vec::new(),
            thumb_cache_mb: 256,
            thumb_workers: 1,
            history_days: 365,
            log_days: 14,
            pending_timeout_secs: 600,
            update_repo: default_repo().to_string(),
            github_token: String::new(),
            update_channel: UpdateChannel::Stable,
            update_mode: UpdateMode::Notify,
            update_check_hours: 24,
            allow_downgrade: false,
            session_hours: 12,
        }
    }
}

impl Settings {
    pub fn validate(&mut self) -> Result<(), String> {
        self.device_name = self.device_name.trim().chars().take(48).collect();
        if self.device_name.is_empty() {
            return Err("device_name".into());
        }
        if !matches!(self.language.as_str(), "fr" | "en") {
            self.language = "fr".into();
        }
        if !matches!(self.theme.as_str(), "light" | "dark" | "auto") {
            self.theme = "light".into();
        }
        if self.web_port < 1024 {
            return Err("web_port".into());
        }
        if self.discovery_port < 1024 {
            return Err("discovery_port".into());
        }
        let group: std::net::Ipv4Addr = self
            .multicast_group
            .parse()
            .map_err(|_| "multicast_group")?;
        if !group.is_multicast() {
            return Err("multicast_group".into());
        }
        if !matches!(self.protocol.as_str(), "https" | "http") {
            return Err("protocol".into());
        }
        self.max_concurrent_transfers = self.max_concurrent_transfers.clamp(1, 32);
        self.thumb_workers = self.thumb_workers.clamp(1, 4);
        self.thumb_cache_mb = self.thumb_cache_mb.clamp(16, 100_000);
        self.update_check_hours = self.update_check_hours.clamp(1, 24 * 30);
        self.pending_timeout_secs = self.pending_timeout_secs.clamp(30, 3600);
        self.session_hours = self.session_hours.clamp(1, 24 * 30);
        self.history_days = self.history_days.clamp(1, 3650);
        self.log_days = self.log_days.clamp(1, 365);
        self.update_repo = self
            .update_repo
            .trim()
            .trim_start_matches("https://github.com/")
            .trim_end_matches('/')
            .to_string();
        if !self.update_repo.is_empty() {
            let ok = self.update_repo.split('/').count() == 2
                && self
                    .update_repo
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'));
            if !ok {
                return Err("update_repo".into());
            }
        }
        let mut roots = Vec::new();
        for r in &self.allowed_roots {
            let r = r.trim().trim_end_matches(['/', '\\']).to_string();
            if !r.is_empty() && !roots.contains(&r) {
                roots.push(r);
            }
        }
        self.allowed_roots = roots;
        Ok(())
    }

    /// Settings as shown to the web UI (secrets masked).
    pub fn public(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.insert(
                "github_token".into(),
                serde_json::Value::String(String::new()),
            );
            o.insert(
                "github_token_set".into(),
                serde_json::Value::Bool(!self.github_token.is_empty()),
            );
        }
        v
    }
}
