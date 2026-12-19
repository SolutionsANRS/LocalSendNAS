//! Configuration/database backups, restore, and configuration export/import.

use crate::destinations::{self, DestinationConfig};
use crate::state::App;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const KEEP: usize = 10;

/// Create `backups/<timestamp>-<label>.db` (consistent SQLite copy).
pub fn create(app: &App, label: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(&app.paths.backups)?;
    let label: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = format!(
        "{}-{label}.db",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let path = app.paths.backups.join(name);
    app.db.backup_to(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    prune(&app.paths.backups);
    tracing::info!("backup created: {}", path.display());
    Ok(path)
}

fn prune(dir: &Path) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "db"))
        .collect();
    files.sort();
    while files.len() > KEEP {
        let p = files.remove(0);
        let _ = std::fs::remove_file(p);
    }
}

#[derive(Serialize)]
pub struct BackupInfo {
    pub name: String,
    pub size: u64,
    pub created: String,
}

pub fn list(dir: &Path) -> Vec<BackupInfo> {
    let mut v: Vec<BackupInfo> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "db"))
        .map(|e| {
            let m = e.metadata().ok();
            BackupInfo {
                name: e.file_name().to_string_lossy().to_string(),
                size: m.as_ref().map(|m| m.len()).unwrap_or(0),
                created: m
                    .and_then(|m| m.modified().ok())
                    .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
                    .unwrap_or_default(),
            }
        })
        .collect();
    v.sort_by(|a, b| b.name.cmp(&a.name));
    v
}

/// Restore a backup (service must be stopped). The current database is kept
/// as `localsendnas.db.before-restore`.
pub fn restore(data_dir: &Path, backup_name: &str) -> Result<()> {
    if backup_name.contains(['/', '\\']) || !backup_name.ends_with(".db") {
        bail!("nom de sauvegarde invalide");
    }
    let src = data_dir.join("backups").join(backup_name);
    if !src.is_file() {
        bail!("sauvegarde introuvable : {}", src.display());
    }
    // validate it opens and migrates
    crate::db::Db::open(&src).context("sauvegarde illisible")?;
    let db = data_dir.join("localsendnas.db");
    if db.exists() {
        std::fs::copy(&db, data_dir.join("localsendnas.db.before-restore"))?;
    }
    for ext in ["db-wal", "db-shm"] {
        let _ = std::fs::remove_file(data_dir.join(format!("localsendnas.{ext}")));
    }
    std::fs::copy(&src, &db)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
pub struct ExportedDestination {
    pub alias: String,
    pub path: String,
    pub enabled: bool,
    pub port: u16,
    pub config: DestinationConfig,
    /// Only when identities are included (keeps fingerprints).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cert_pem: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_pem: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct ExportFile {
    pub format: String,
    pub app_version: String,
    pub exported_at: String,
    pub settings: serde_json::Value,
    pub destinations: Vec<ExportedDestination>,
}

pub fn export(app: &App, include_identities: bool) -> Result<ExportFile> {
    let mut settings = serde_json::to_value(app.settings.read().clone())?;
    if let Some(o) = settings.as_object_mut() {
        o.remove("github_token");
        o.remove("setup_complete");
    }
    let dests = destinations::list(&app.db)?
        .into_iter()
        .map(|d| ExportedDestination {
            alias: d.alias,
            path: d.path,
            enabled: d.enabled,
            port: d.port,
            config: d.config,
            cert_pem: include_identities.then_some(d.cert_pem),
            key_pem: include_identities.then_some(d.key_pem),
        })
        .collect();
    Ok(ExportFile {
        format: "localsendnas-config-1".into(),
        app_version: crate::config::VERSION.into(),
        exported_at: crate::db::now_iso(),
        settings,
        destinations: dests,
    })
}

/// Import settings and destinations (replaces existing destinations).
pub fn import(app: &App, file: ExportFile) -> Result<usize> {
    if file.format != "localsendnas-config-1" {
        bail!("format de configuration non reconnu");
    }
    create(app, "avant-import")?;
    let current = app.settings.read().clone();
    let mut merged = serde_json::to_value(&current)?;
    if let (Some(m), Some(i)) = (merged.as_object_mut(), file.settings.as_object()) {
        for (k, v) in i {
            if k != "github_token" && k != "setup_complete" {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    let mut s: crate::config::Settings = serde_json::from_value(merged)?;
    s.setup_complete = current.setup_complete;
    s.github_token = current.github_token.clone();
    s.validate()
        .map_err(|e| anyhow::anyhow!("paramètre invalide : {e}"))?;
    let roots = if s.allowed_roots.is_empty() {
        app.system.volumes().into_iter().map(|v| v.path).collect()
    } else {
        s.allowed_roots.clone()
    };
    // Validate everything before changing anything.
    let mut ports = Vec::new();
    for d in &file.destinations {
        destinations::validate_alias(&d.alias)?;
        crate::fsx::confine(&d.path, &roots).map_err(|e| anyhow::anyhow!("{} : {e}", d.path))?;
        if ports.contains(&d.port) || d.port < 1024 || d.port == s.web_port {
            bail!("port {} invalide ou en double", d.port);
        }
        ports.push(d.port);
    }
    app.save_settings(s)?;
    for d in destinations::list(&app.db)? {
        destinations::delete(&app.db, &d.id)?;
    }
    let n = file.destinations.len();
    for d in file.destinations {
        let mut cfg = d.config;
        cfg.validate()?;
        let created = destinations::create(
            &app.db,
            destinations::NewDestination {
                alias: d.alias,
                path: d.path,
                enabled: d.enabled,
                port: d.port,
                config: cfg,
            },
        )?;
        if let (Some(c), Some(k)) = (d.cert_pem, d.key_pem) {
            let fp = crate::tls::fingerprint_from_pem(&c)?;
            crate::tls::server_config(&c, &k)?;
            app.db.with(|conn| {
                conn.execute(
                    "UPDATE destinations SET cert_pem=?2,key_pem=?3,fingerprint=?4 WHERE id=?1",
                    rusqlite::params![created.id, c, k, fp],
                )?;
                Ok(())
            })?;
        }
    }
    Ok(n)
}
