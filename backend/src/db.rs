//! SQLite storage with versioned migrations.

use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::Connection;
use std::path::Path;
use std::sync::Arc;

/// Ordered list of migrations. Never edit a published migration: append a new one.
const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE users (
        id INTEGER PRIMARY KEY,
        username TEXT NOT NULL UNIQUE COLLATE NOCASE,
        password_hash TEXT NOT NULL,
        created_at TEXT NOT NULL
    );
    CREATE TABLE web_sessions (
        token_hash TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        csrf TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL,
        last_seen INTEGER NOT NULL,
        ip TEXT,
        user_agent TEXT
    );
    CREATE TABLE destinations (
        id TEXT PRIMARY KEY,
        alias TEXT NOT NULL,
        path TEXT NOT NULL,
        enabled INTEGER NOT NULL DEFAULT 1,
        port INTEGER NOT NULL UNIQUE,
        cert_pem TEXT NOT NULL,
        key_pem TEXT NOT NULL,
        fingerprint TEXT NOT NULL,
        config TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE TABLE devices (
        fingerprint TEXT PRIMARY KEY,
        alias TEXT NOT NULL,
        device_model TEXT,
        device_type TEXT,
        version TEXT,
        last_ip TEXT,
        trust TEXT NOT NULL DEFAULT 'normal',
        allowed_destinations TEXT,
        verified INTEGER NOT NULL DEFAULT 0,
        note TEXT,
        first_seen TEXT NOT NULL,
        last_seen TEXT NOT NULL,
        transfer_count INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE transfers (
        id TEXT PRIMARY KEY,
        destination_id TEXT NOT NULL,
        destination_alias TEXT NOT NULL,
        sender_fingerprint TEXT,
        sender_alias TEXT NOT NULL,
        sender_ip TEXT NOT NULL,
        sender_model TEXT,
        status TEXT NOT NULL,
        file_count INTEGER NOT NULL,
        total_size INTEGER NOT NULL,
        received_bytes INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        finished_at TEXT,
        error TEXT
    );
    CREATE INDEX transfers_created ON transfers(created_at);
    CREATE INDEX transfers_dest ON transfers(destination_id);
    CREATE TABLE transfer_files (
        id INTEGER PRIMARY KEY,
        transfer_id TEXT NOT NULL REFERENCES transfers(id) ON DELETE CASCADE,
        file_id TEXT NOT NULL,
        file_name TEXT NOT NULL,
        size INTEGER NOT NULL,
        mime TEXT,
        status TEXT NOT NULL,
        final_path TEXT,
        sha256 TEXT,
        received_bytes INTEGER NOT NULL DEFAULT 0,
        error TEXT
    );
    CREATE INDEX transfer_files_t ON transfer_files(transfer_id);
    CREATE TABLE received_files (
        id INTEGER PRIMARY KEY,
        destination_id TEXT NOT NULL,
        transfer_id TEXT,
        path TEXT NOT NULL,
        size INTEGER NOT NULL,
        mime TEXT,
        sha256 TEXT,
        received_at TEXT NOT NULL,
        taken_at TEXT,
        sender_fingerprint TEXT,
        sender_alias TEXT
    );
    CREATE INDEX received_dest ON received_files(destination_id, received_at);
    CREATE INDEX received_sha ON received_files(sha256);
    CREATE INDEX received_path ON received_files(path);
    CREATE INDEX received_taken ON received_files(taken_at);
    "#,
];

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; \
             PRAGMA cache_size=-2000; PRAGMA temp_store=MEMORY;",
        )?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn schema_version(&self) -> i64 {
        self.conn
            .lock()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap_or(0)
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.conn.lock();
        let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if current as usize > MIGRATIONS.len() {
            anyhow::bail!(
                "database schema version {current} is newer than this application supports ({}); \
                 restore a backup or install a newer version",
                MIGRATIONS.len()
            );
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)
                .with_context(|| format!("migration {}", i + 1))?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
            tracing::info!("database migrated to schema {}", i + 1);
        }
        Ok(())
    }

    /// Run a closure on the connection from a blocking thread.
    pub async fn call<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut c = conn.lock();
            f(&mut c)
        })
        .await
        .context("database task panicked")?
    }

    /// Synchronous access (startup and blocking contexts only).
    pub fn with<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut c = self.conn.lock();
        f(&mut c)
    }

    /// Consistent online backup into `dest` (VACUUM INTO).
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        let c = self.conn.lock();
        c.execute("VACUUM INTO ?1", [dest.to_string_lossy().to_string()])?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        let c = self.conn.lock();
        Ok(
            c.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?,
        )
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [key, value],
        )?;
        Ok(())
    }
}

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn now_unix() -> i64 {
    chrono::Utc::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_and_are_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.db");
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        drop(db);
        let db = Db::open(&p).unwrap();
        assert_eq!(db.schema_version(), MIGRATIONS.len() as i64);
        db.set_setting("a", "1").unwrap();
        db.set_setting("a", "2").unwrap();
        assert_eq!(db.get_setting("a").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.db");
        {
            let c = Connection::open(&p).unwrap();
            c.pragma_update(None, "user_version", 999).unwrap();
        }
        assert!(Db::open(&p).is_err());
    }

    #[test]
    fn backup_works() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("t.db")).unwrap();
        db.set_setting("k", "v").unwrap();
        let b = dir.path().join("b.db");
        db.backup_to(&b).unwrap();
        let db2 = Db::open(&b).unwrap();
        assert_eq!(db2.get_setting("k").unwrap().as_deref(), Some("v"));
    }
}
