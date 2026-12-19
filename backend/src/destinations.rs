//! LocalSend destinations: each one is an independent virtual LocalSend device
//! (own identity, certificate, TCP port, folder and reception rules).

use crate::config::DuplicateStrategy;
use crate::db::{Db, now_iso};
use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AcceptMode {
    /// Accept automatically (unless the device requires confirmation).
    Auto,
    /// Every transfer must be validated from the web interface.
    Manual,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SortRule {
    Flat,
    Year,
    YearMonth,
    TakenDate,
    ReceivedDate,
    Sender,
    FileType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DestinationConfig {
    pub accept_mode: AcceptMode,
    /// Optional PIN required by LocalSend clients (empty = none).
    pub pin: String,
    /// Fingerprints allowed to send here (empty = every non-blocked device).
    pub allowed_devices: Vec<String>,
    /// Allowed categories: image, video, audio, document, archive, other.
    /// Empty = everything.
    pub allowed_types: Vec<String>,
    /// Maximum size per file in bytes (0 = global limit).
    pub max_file_size: u64,
    /// Optional quota of received bytes (0 = none).
    pub quota_bytes: u64,
    pub sort_rule: SortRule,
    /// None = use the global strategy.
    pub duplicate_strategy: Option<DuplicateStrategy>,
    /// Compute SHA-256 while receiving (for skip-identical and integrity).
    pub hash_files: bool,
    pub device_model: String,
    pub device_type: String,
}

impl Default for DestinationConfig {
    fn default() -> Self {
        Self {
            accept_mode: AcceptMode::Auto,
            pin: String::new(),
            allowed_devices: Vec::new(),
            allowed_types: Vec::new(),
            max_file_size: 0,
            quota_bytes: 0,
            sort_rule: SortRule::Flat,
            duplicate_strategy: None,
            hash_files: true,
            device_model: "Synology".into(),
            device_type: "server".into(),
        }
    }
}

impl DestinationConfig {
    pub fn validate(&mut self) -> Result<()> {
        self.pin = self.pin.trim().to_string();
        if !self.pin.is_empty()
            && (self.pin.len() > 32 || !self.pin.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            bail!("pin");
        }
        const TYPES: &[&str] = &["image", "video", "audio", "document", "archive", "other"];
        self.allowed_types.retain(|t| TYPES.contains(&t.as_str()));
        self.allowed_devices
            .iter_mut()
            .for_each(|f| *f = f.trim().to_uppercase());
        self.allowed_devices.retain(|f| !f.is_empty());
        self.allowed_devices.dedup();
        if !matches!(
            self.device_type.as_str(),
            "mobile" | "desktop" | "web" | "headless" | "server"
        ) {
            self.device_type = "server".into();
        }
        self.device_model = self.device_model.trim().chars().take(40).collect();
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Destination {
    pub id: String,
    pub alias: String,
    pub path: String,
    pub enabled: bool,
    pub port: u16,
    pub fingerprint: String,
    pub config: DestinationConfig,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip)]
    pub cert_pem: String,
    #[serde(skip)]
    pub key_pem: String,
}

const COLS: &str =
    "id,alias,path,enabled,port,fingerprint,config,created_at,updated_at,cert_pem,key_pem";

fn from_row(r: &Row) -> rusqlite::Result<Destination> {
    let cfg: String = r.get(6)?;
    Ok(Destination {
        id: r.get(0)?,
        alias: r.get(1)?,
        path: r.get(2)?,
        enabled: r.get::<_, i64>(3)? != 0,
        port: r.get::<_, i64>(4)? as u16,
        fingerprint: r.get(5)?,
        config: serde_json::from_str(&cfg).unwrap_or_default(),
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
        cert_pem: r.get(9)?,
        key_pem: r.get(10)?,
    })
}

pub fn validate_alias(alias: &str) -> Result<String> {
    let a: String = alias
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    if a.is_empty() {
        bail!("alias");
    }
    Ok(a)
}

pub fn list(db: &Db) -> Result<Vec<Destination>> {
    db.with(|c| {
        let mut st = c.prepare(&format!("SELECT {COLS} FROM destinations ORDER BY port"))?;
        let v = st
            .query_map([], from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    })
}

pub fn get(db: &Db, id: &str) -> Result<Option<Destination>> {
    db.with(|c| {
        Ok(c.query_row(
            &format!("SELECT {COLS} FROM destinations WHERE id=?1"),
            [id],
            from_row,
        )
        .optional()?)
    })
}

pub fn next_free_port(db: &Db, first: u16, reserved: &[u16]) -> Result<u16> {
    let used: Vec<u16> = list(db)?.iter().map(|d| d.port).collect();
    let mut p = first;
    // Skip ports already assigned and ports another program on the NAS holds.
    while used.contains(&p) || reserved.contains(&p) || !port_bindable(p) {
        p = p
            .checked_add(1)
            .ok_or_else(|| anyhow::anyhow!("no free port"))?;
    }
    Ok(p)
}

/// True when nothing else listens on this TCP port right now.
pub fn port_bindable(port: u16) -> bool {
    std::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, port)).is_ok()
}

pub struct NewDestination {
    pub alias: String,
    pub path: String,
    pub enabled: bool,
    pub port: u16,
    pub config: DestinationConfig,
}

pub fn create(db: &Db, d: NewDestination) -> Result<Destination> {
    let id = uuid::Uuid::new_v4().to_string();
    let ident = crate::tls::generate_identity("LocalSend User")?;
    let now = now_iso();
    let cfg = serde_json::to_string(&d.config)?;
    db.with(|c| {
        c.execute(
            "INSERT INTO destinations(id,alias,path,enabled,port,cert_pem,key_pem,fingerprint,config,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10)",
            params![id, d.alias, d.path, d.enabled as i64, d.port as i64, ident.cert_pem, ident.key_pem, ident.fingerprint, cfg, now],
        )?;
        Ok(())
    })?;
    Ok(get(db, &id)?.expect("inserted"))
}

pub fn update(
    db: &Db,
    id: &str,
    alias: &str,
    path: &str,
    enabled: bool,
    port: u16,
    cfg: &DestinationConfig,
) -> Result<()> {
    let cfg = serde_json::to_string(cfg)?;
    db.with(|c| {
        let n = c.execute(
            "UPDATE destinations SET alias=?2,path=?3,enabled=?4,port=?5,config=?6,updated_at=?7 WHERE id=?1",
            params![id, alias, path, enabled as i64, port as i64, cfg, now_iso()],
        )?;
        if n == 0 {
            bail!("not found");
        }
        Ok(())
    })
}

pub fn set_enabled(db: &Db, id: &str, enabled: bool) -> Result<()> {
    db.with(|c| {
        c.execute(
            "UPDATE destinations SET enabled=?2, updated_at=?3 WHERE id=?1",
            params![id, enabled as i64, now_iso()],
        )?;
        Ok(())
    })
}

/// Remove a destination. Files in its folder are never touched.
pub fn delete(db: &Db, id: &str) -> Result<()> {
    db.with(|c| {
        c.execute("DELETE FROM destinations WHERE id=?1", [id])?;
        Ok(())
    })
}

/// Replace the identity (new certificate => new fingerprint).
pub fn regenerate_identity(db: &Db, id: &str) -> Result<()> {
    let ident = crate::tls::generate_identity("LocalSend User")?;
    db.with(|c| {
        c.execute(
            "UPDATE destinations SET cert_pem=?2,key_pem=?3,fingerprint=?4,updated_at=?5 WHERE id=?1",
            params![id, ident.cert_pem, ident.key_pem, ident.fingerprint, now_iso()],
        )?;
        Ok(())
    })
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DestinationStats {
    pub files: i64,
    pub bytes: i64,
    pub last_transfer: Option<String>,
    pub transfers: i64,
}

pub fn stats(db: &Db, id: &str) -> Result<DestinationStats> {
    db.with(|c| {
        let (files, bytes): (i64, i64) = c.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size),0) FROM received_files WHERE destination_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (transfers, last): (i64, Option<String>) = c.query_row(
            "SELECT COUNT(*), MAX(created_at) FROM transfers WHERE destination_id=?1 AND status IN ('completed','partial')",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(DestinationStats { files, bytes, last_transfer: last, transfers })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_list_update_delete() {
        let db = Db::open_in_memory().unwrap();
        // Another program may hold a port on the test machine: only check the
        // rules (not below the first port, never reused, actually free).
        let p = next_free_port(&db, 53317, &[]).unwrap();
        assert!(p >= 53317 && port_bindable(p));
        let a = create(
            &db,
            NewDestination {
                alias: "NAS - Photos".into(),
                path: "/tmp/a".into(),
                enabled: true,
                port: p,
                config: Default::default(),
            },
        )
        .unwrap();
        let p2 = next_free_port(&db, 53317, &[]).unwrap();
        assert!(p2 > p && port_bindable(p2));
        let b = create(
            &db,
            NewDestination {
                alias: "NAS - Docs".into(),
                path: "/tmp/b".into(),
                enabled: true,
                port: p2,
                config: Default::default(),
            },
        )
        .unwrap();
        assert_ne!(a.fingerprint, b.fingerprint);
        assert_eq!(list(&db).unwrap().len(), 2);
        let mut cfg = a.config.clone();
        cfg.pin = "1234".into();
        update(&db, &a.id, "X", "/tmp/c", false, 53320, &cfg).unwrap();
        let a2 = get(&db, &a.id).unwrap().unwrap();
        assert_eq!(a2.alias, "X");
        assert!(!a2.enabled);
        assert_eq!(a2.config.pin, "1234");
        // duplicate port refused by UNIQUE constraint
        assert!(update(&db, &b.id, "Y", "/tmp/b", true, 53320, &cfg).is_err());
        regenerate_identity(&db, &a.id).unwrap();
        assert_ne!(get(&db, &a.id).unwrap().unwrap().fingerprint, a.fingerprint);
        delete(&db, &a.id).unwrap();
        assert_eq!(list(&db).unwrap().len(), 1);
    }

    #[test]
    fn config_validation() {
        let mut c = DestinationConfig {
            pin: "12 34".into(),
            ..Default::default()
        };
        assert!(c.validate().is_err());
        let mut c = DestinationConfig {
            allowed_types: vec!["image".into(), "evil".into()],
            device_type: "x".into(),
            ..Default::default()
        };
        c.validate().unwrap();
        assert_eq!(c.allowed_types, vec!["image"]);
        assert_eq!(c.device_type, "server");
    }
}
