//! Sender devices known to LocalSendNAS and their trust level.
//!
//! The identity of a device is its fingerprint. In HTTPS mode with a client
//! certificate (recent LocalSend versions) the fingerprint is proven by the TLS
//! handshake ("verified"); otherwise it is self-declared by the client.
//! Names and IP addresses are never used as proof of identity.

use crate::db::{Db, now_iso};
use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// Follows the destination rules.
    Normal,
    /// May send without confirmation (to the allowed destinations).
    Trusted,
    /// Every transfer requires a confirmation.
    Ask,
    /// Always refused.
    Blocked,
}

impl Trust {
    pub fn as_str(self) -> &'static str {
        match self {
            Trust::Normal => "normal",
            Trust::Trusted => "trusted",
            Trust::Ask => "ask",
            Trust::Blocked => "blocked",
        }
    }
    pub fn parse(s: &str) -> Trust {
        match s {
            "trusted" => Trust::Trusted,
            "ask" => Trust::Ask,
            "blocked" => Trust::Blocked,
            _ => Trust::Normal,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub fingerprint: String,
    pub alias: String,
    pub device_model: Option<String>,
    pub device_type: Option<String>,
    pub version: Option<String>,
    pub last_ip: Option<String>,
    pub trust: Trust,
    /// None = every destination.
    pub allowed_destinations: Option<Vec<String>>,
    pub verified: bool,
    pub note: Option<String>,
    pub first_seen: String,
    pub last_seen: String,
    pub transfer_count: i64,
}

const COLS: &str = "fingerprint,alias,device_model,device_type,version,last_ip,trust,allowed_destinations,verified,note,first_seen,last_seen,transfer_count";

fn from_row(r: &Row) -> rusqlite::Result<Device> {
    let allowed: Option<String> = r.get(7)?;
    Ok(Device {
        fingerprint: r.get(0)?,
        alias: r.get(1)?,
        device_model: r.get(2)?,
        device_type: r.get(3)?,
        version: r.get(4)?,
        last_ip: r.get(5)?,
        trust: Trust::parse(&r.get::<_, String>(6)?),
        allowed_destinations: allowed.and_then(|s| serde_json::from_str(&s).ok()),
        verified: r.get::<_, i64>(8)? != 0,
        note: r.get(9)?,
        first_seen: r.get(10)?,
        last_seen: r.get(11)?,
        transfer_count: r.get(12)?,
    })
}

pub struct Seen<'a> {
    pub fingerprint: &'a str,
    pub alias: &'a str,
    pub device_model: Option<&'a str>,
    pub device_type: Option<&'a str>,
    pub version: Option<&'a str>,
    pub ip: &'a str,
    pub verified: bool,
}

/// Insert or refresh a device and return its current record.
pub fn upsert_seen(db: &Db, s: &Seen) -> Result<Device> {
    let now = now_iso();
    db.with(|c| {
        c.execute(
            "INSERT INTO devices(fingerprint,alias,device_model,device_type,version,last_ip,verified,first_seen,last_seen)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8)
             ON CONFLICT(fingerprint) DO UPDATE SET alias=excluded.alias, device_model=excluded.device_model,
               device_type=excluded.device_type, version=excluded.version, last_ip=excluded.last_ip,
               verified=MAX(verified, excluded.verified), last_seen=excluded.last_seen",
            params![s.fingerprint, s.alias, s.device_model, s.device_type, s.version, s.ip, s.verified as i64, now],
        )?;
        Ok(c.query_row(&format!("SELECT {COLS} FROM devices WHERE fingerprint=?1"), [s.fingerprint], from_row)?)
    })
}

pub fn get(db: &Db, fp: &str) -> Result<Option<Device>> {
    db.with(|c| {
        Ok(c.query_row(
            &format!("SELECT {COLS} FROM devices WHERE fingerprint=?1"),
            [fp],
            from_row,
        )
        .optional()?)
    })
}

pub fn list(db: &Db) -> Result<Vec<Device>> {
    db.with(|c| {
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM devices ORDER BY last_seen DESC"
        ))?;
        let v = st
            .query_map([], from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    })
}

pub fn update(
    db: &Db,
    fp: &str,
    trust: Trust,
    allowed: Option<Vec<String>>,
    note: Option<String>,
) -> Result<bool> {
    let allowed = allowed.map(|a| serde_json::to_string(&a).unwrap_or_else(|_| "[]".into()));
    db.with(|c| {
        Ok(c.execute(
            "UPDATE devices SET trust=?2, allowed_destinations=?3, note=?4 WHERE fingerprint=?1",
            params![fp, trust.as_str(), allowed, note],
        )? > 0)
    })
}

pub fn delete(db: &Db, fp: &str) -> Result<()> {
    db.with(|c| {
        c.execute("DELETE FROM devices WHERE fingerprint=?1", [fp])?;
        Ok(())
    })
}

pub fn increment_transfers(db: &Db, fp: &str) -> Result<()> {
    db.with(|c| {
        c.execute(
            "UPDATE devices SET transfer_count=transfer_count+1 WHERE fingerprint=?1",
            [fp],
        )?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_and_trust() {
        let db = Db::open_in_memory().unwrap();
        let s = Seen {
            fingerprint: "AB",
            alias: "Phone",
            device_model: Some("iPhone"),
            device_type: Some("mobile"),
            version: Some("2.1"),
            ip: "192.168.1.2",
            verified: false,
        };
        let d = upsert_seen(&db, &s).unwrap();
        assert_eq!(d.trust, Trust::Normal);
        assert!(!d.verified);
        update(&db, "AB", Trust::Trusted, Some(vec!["dest1".into()]), None).unwrap();
        let s2 = Seen {
            alias: "Renamed",
            verified: true,
            ip: "192.168.1.3",
            ..s
        };
        let d = upsert_seen(&db, &s2).unwrap();
        assert_eq!(d.alias, "Renamed");
        assert_eq!(d.trust, Trust::Trusted);
        assert!(d.verified);
        assert_eq!(d.allowed_destinations.unwrap(), vec!["dest1".to_string()]);
        increment_transfers(&db, "AB").unwrap();
        assert_eq!(get(&db, "AB").unwrap().unwrap().transfer_count, 1);
    }
}
