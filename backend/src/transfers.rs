//! Reception sessions: preparation (rules, PIN, approval), streaming upload to
//! temporary files, final placement (sorting + duplicate handling), cancel.

use crate::config::DuplicateStrategy;
use crate::db::now_iso;
use crate::destinations::{AcceptMode, Destination, SortRule};
use crate::devices::{self, Trust};
use crate::fsx;
use crate::state::AppState;
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use parking_lot::Mutex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// HTTP-style error returned to LocalSend clients.
#[derive(Debug, Clone)]
pub struct ProtoError {
    pub status: u16,
    pub message: String,
}

impl ProtoError {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SenderInfo {
    pub fingerprint: String,
    pub verified: bool,
    pub alias: String,
    pub device_model: Option<String>,
    pub device_type: Option<String>,
    pub version: Option<String>,
    pub ip: IpAddr,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FileRequest {
    pub id: String,
    #[serde(rename = "fileName")]
    pub file_name: String,
    pub size: u64,
    #[serde(rename = "fileType", default)]
    pub file_type: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub modified: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Pending,
    Receiving,
    Done,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileEntry {
    pub id: String,
    #[serde(skip)]
    pub token: String,
    pub name: String,
    pub size: u64,
    pub mime: Option<String>,
    #[serde(skip)]
    pub sha256: Option<String>,
    #[serde(skip)]
    pub modified: Option<String>,
    pub status: FileStatus,
    pub final_path: Option<String>,
    pub received: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Receiving,
    Completed,
    Partial,
    Failed,
    Cancelled,
}

pub struct Session {
    pub id: String,
    pub destination_id: String,
    pub destination_alias: String,
    pub sender: SenderInfo,
    pub files: Mutex<HashMap<String, FileEntry>>,
    pub total_size: u64,
    pub received: AtomicU64,
    pub cancel: CancellationToken,
    pub created: Instant,
    pub created_iso: String,
    pub last_activity: Mutex<Instant>,
    pub status: Mutex<SessionStatus>,
    pub speed: AtomicU64,
    pub last_received: AtomicU64,
    /// Duplicate strategy resolved at preparation (Ask -> admin decision).
    pub duplicates: DuplicateStrategy,
    pub legacy_v1: bool,
}

impl Session {
    fn snapshot(&self) -> serde_json::Value {
        let files: Vec<FileEntry> = self.files.lock().values().cloned().collect();
        json!({
            "id": self.id,
            "destination_id": self.destination_id,
            "destination_alias": self.destination_alias,
            "sender_alias": self.sender.alias,
            "sender_fingerprint": self.sender.fingerprint,
            "sender_ip": self.sender.ip.to_string(),
            "sender_model": self.sender.device_model,
            "status": *self.status.lock(),
            "file_count": files.len(),
            "total_size": self.total_size,
            "received_bytes": self.received.load(Ordering::Relaxed),
            "speed": self.speed.load(Ordering::Relaxed),
            "created_at": self.created_iso,
            "files": files,
        })
    }
}

#[derive(Debug)]
pub enum Decision {
    /// Accept, optionally only some file ids, with a duplicate strategy.
    Accept {
        files: Option<Vec<String>>,
        duplicates: Option<DuplicateStrategy>,
    },
    Reject,
}

pub struct Pending {
    pub transfer_id: String,
    pub destination_id: String,
    pub info: serde_json::Value,
    pub tx: Option<oneshot::Sender<Decision>>,
}

#[derive(Default)]
pub struct TransferManager {
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    pending: Mutex<HashMap<String, Pending>>,
    pin_attempts: Mutex<HashMap<(String, IpAddr), (u32, Instant)>>,
}

pub enum PrepareOutcome {
    Accepted {
        session_id: String,
        tokens: HashMap<String, String>,
    },
    NothingToDo,
}

const MAX_PIN_ATTEMPTS: u32 = 3;
const PIN_LOCK: Duration = Duration::from_secs(300);
const SESSION_IDLE: Duration = Duration::from_secs(15 * 60);

impl TransferManager {
    pub fn active_count(&self) -> usize {
        self.sessions
            .lock()
            .values()
            .filter(|s| *s.status.lock() == SessionStatus::Receiving)
            .count()
    }

    pub fn pending_count(&self) -> usize {
        self.pending.lock().len()
    }

    pub fn active_snapshots(&self) -> Vec<serde_json::Value> {
        self.sessions
            .lock()
            .values()
            .filter(|s| *s.status.lock() == SessionStatus::Receiving)
            .map(|s| s.snapshot())
            .collect()
    }

    pub fn pending_snapshots(&self) -> Vec<serde_json::Value> {
        self.pending
            .lock()
            .values()
            .map(|p| p.info.clone())
            .collect()
    }

    pub fn total_speed(&self) -> u64 {
        self.sessions
            .lock()
            .values()
            .map(|s| s.speed.load(Ordering::Relaxed))
            .sum()
    }

    pub fn decide(&self, transfer_id: &str, d: Decision) -> bool {
        let mut p = self.pending.lock();
        if let Some(mut entry) = p.remove(transfer_id)
            && let Some(tx) = entry.tx.take()
        {
            return tx.send(d).is_ok();
        }
        false
    }

    /// Cancel an active session from the administration interface.
    pub fn cancel_session(&self, session_id: &str) -> bool {
        if let Some(s) = self.sessions.lock().get(session_id) {
            s.cancel.cancel();
            return true;
        }
        false
    }

    fn check_pin(
        &self,
        dest: &Destination,
        ip: IpAddr,
        pin: Option<&str>,
    ) -> Result<(), ProtoError> {
        if dest.config.pin.is_empty() {
            return Ok(());
        }
        let key = (dest.id.clone(), ip);
        let mut map = self.pin_attempts.lock();
        map.retain(|_, (_, t)| t.elapsed() < PIN_LOCK);
        if let Some((n, _)) = map.get(&key)
            && *n >= MAX_PIN_ATTEMPTS
        {
            return Err(ProtoError::new(429, "Too many requests"));
        }
        match pin {
            None | Some("") => Err(ProtoError::new(401, "PIN required")),
            Some(p) if constant_eq(p.as_bytes(), dest.config.pin.as_bytes()) => {
                map.remove(&key);
                Ok(())
            }
            Some(_) => {
                let e = map.entry(key).or_insert((0, Instant::now()));
                e.0 += 1;
                e.1 = Instant::now();
                Err(ProtoError::new(401, "Invalid PIN"))
            }
        }
    }
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn random_token() -> String {
    use rand::RngCore;
    let mut b = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

/// Removes the pending entry if the client disconnects while waiting.
struct PendingGuard<'a> {
    app: &'a AppState,
    id: String,
    armed: bool,
}

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        if self.armed && self.app.transfers.pending.lock().remove(&self.id).is_some() {
            let _ = set_transfer_status(
                self.app,
                &self.id,
                "cancelled",
                Some("Expéditeur déconnecté avant la validation"),
            );
            self.app.events.emit(
                "transfer_update",
                json!({"id": self.id, "status": "cancelled"}),
            );
        }
    }
}

fn set_transfer_status(
    app: &AppState,
    id: &str,
    status: &str,
    error: Option<&str>,
) -> anyhow::Result<()> {
    app.db.with(|c| {
        c.execute(
            "UPDATE transfers SET status=?2, error=COALESCE(?3,error), finished_at=CASE WHEN ?2 IN ('completed','partial','failed','cancelled','rejected') THEN ?4 ELSE finished_at END WHERE id=?1",
            params![id, status, error, now_iso()],
        )?;
        Ok(())
    })
}

fn free_space(path: &Path) -> Option<u64> {
    fs4::available_space(path).ok()
}

/// Validate a prepare-upload request and decide (possibly waiting for the
/// administrator) which files are accepted.
pub async fn prepare(
    app: &Arc<AppState>,
    dest: &Destination,
    sender: SenderInfo,
    files: Vec<FileRequest>,
    pin: Option<String>,
    legacy_v1: bool,
) -> Result<PrepareOutcome, ProtoError> {
    if app.in_maintenance() {
        return Err(ProtoError::new(409, "Blocked by another session"));
    }
    app.transfers.check_pin(dest, sender.ip, pin.as_deref())?;
    if files.is_empty() {
        return Err(ProtoError::new(400, "No files provided"));
    }
    if files.len() > 100_000 {
        return Err(ProtoError::new(400, "Too many files"));
    }

    let device = devices::upsert_seen(
        &app.db,
        &devices::Seen {
            fingerprint: &sender.fingerprint,
            alias: &sender.alias,
            device_model: sender.device_model.as_deref(),
            device_type: sender.device_type.as_deref(),
            version: sender.version.as_deref(),
            ip: &sender.ip.to_string(),
            verified: sender.verified,
        },
    )
    .map_err(|e| ProtoError::new(500, e.to_string()))?;

    if device.trust == Trust::Blocked {
        return Err(ProtoError::new(403, "Rejected"));
    }
    if !dest.config.allowed_devices.is_empty()
        && !dest.config.allowed_devices.contains(&sender.fingerprint)
    {
        return Err(ProtoError::new(403, "Rejected"));
    }

    let settings = app.settings.read().clone();
    let root = PathBuf::from(&dest.path);
    if !root.is_dir() {
        app.events.problem(
            "error",
            format!(
                "Destination « {} » : dossier introuvable ({})",
                dest.alias, dest.path
            ),
        );
        return Err(ProtoError::new(500, "Destination folder unavailable"));
    }

    // Per-file rules.
    let max_size = match (dest.config.max_file_size, settings.max_file_size) {
        (0, 0) => u64::MAX,
        (0, g) => g,
        (d, 0) => d,
        (d, g) => d.min(g),
    };
    let duplicates = dest
        .config
        .duplicate_strategy
        .unwrap_or(settings.duplicate_strategy);
    let mut accepted: Vec<FileRequest> = Vec::new();
    let mut refused: Vec<(String, &'static str)> = Vec::new();
    let mut conflicts: Vec<String> = Vec::new();
    for f in files {
        let Some(rel) = fsx::sanitize_relative(&f.file_name) else {
            refused.push((f.file_name.clone(), "name"));
            continue;
        };
        let cat = fsx::category(&f.file_name, f.file_type.as_deref());
        if !dest.config.allowed_types.is_empty()
            && !dest.config.allowed_types.iter().any(|t| t == cat)
        {
            refused.push((f.file_name.clone(), "type"));
            continue;
        }
        if f.size > max_size {
            refused.push((f.file_name.clone(), "size"));
            continue;
        }
        if duplicates == DuplicateStrategy::SkipIdentical
            && let Some(h) = f.sha256.as_deref().filter(|h| h.len() == 64)
        {
            let h = h.to_ascii_lowercase();
            let id = dest.id.clone();
            let exists = app
                .db
                .with(move |c| {
                    Ok(c.query_row(
                        "SELECT COUNT(*) FROM received_files WHERE destination_id=?1 AND sha256 IN (?2, ?3||?2)",
                        params![id, h, crate::heic::HASH_PREFIX],
                        |r| r.get::<_, i64>(0),
                    )? > 0)
                })
                .unwrap_or(false);
            if exists {
                refused.push((f.file_name.clone(), "duplicate"));
                continue;
            }
        }
        if duplicates == DuplicateStrategy::Ask
            && dest.config.sort_rule == SortRule::Flat
            && root.join(&rel).exists()
        {
            conflicts.push(f.file_name.clone());
        }
        accepted.push(f);
    }
    if accepted.is_empty() {
        if refused.iter().all(|(_, r)| *r == "duplicate") {
            return Ok(PrepareOutcome::NothingToDo);
        }
        return Err(ProtoError::new(403, "Rejected"));
    }

    let total: u64 = accepted.iter().map(|f| f.size).sum();
    if dest.config.quota_bytes > 0 {
        let used = crate::destinations::stats(&app.db, &dest.id)
            .map(|s| s.bytes as u64)
            .unwrap_or(0);
        if used + total > dest.config.quota_bytes {
            app.events.problem(
                "warn",
                format!(
                    "Destination « {} » : quota dépassé, transfert refusé",
                    dest.alias
                ),
            );
            return Err(ProtoError::new(403, "Quota exceeded"));
        }
    }
    if let Some(free) = free_space(&root) {
        // keep a safety margin of 256 MB
        if total.saturating_add(256 * 1024 * 1024) > free {
            app.events.problem(
                "warn",
                format!(
                    "Espace disque insuffisant pour un transfert vers « {} »",
                    dest.alias
                ),
            );
            return Err(ProtoError::new(403, "Insufficient storage"));
        }
    }
    if app.transfers.active_count() >= settings.max_concurrent_transfers {
        return Err(ProtoError::new(409, "Blocked by another session"));
    }

    // Record transfer.
    let transfer_id = uuid::Uuid::new_v4().to_string();
    {
        let t = transfer_id.clone();
        let dest_id = dest.id.clone();
        let dest_alias = dest.alias.clone();
        let s = sender.clone();
        let list = accepted.clone();
        app.db
            .with(move |c| {
                let tx = c.transaction()?;
                tx.execute(
                    "INSERT INTO transfers(id,destination_id,destination_alias,sender_fingerprint,sender_alias,sender_ip,sender_model,status,file_count,total_size,created_at)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,'pending',?8,?9,?10)",
                    params![t, dest_id, dest_alias, s.fingerprint, s.alias, s.ip.to_string(), s.device_model, list.len() as i64, total as i64, now_iso()],
                )?;
                {
                    let mut st = tx.prepare("INSERT INTO transfer_files(transfer_id,file_id,file_name,size,mime,status) VALUES(?1,?2,?3,?4,?5,'pending')")?;
                    for f in list.iter().take(5000) {
                        st.execute(params![t, f.id, f.file_name, f.size as i64, f.file_type])?;
                    }
                }
                tx.commit()?;
                Ok(())
            })
            .map_err(|e| ProtoError::new(500, e.to_string()))?;
    }

    // Approval.
    let trusted_here = device.trust == Trust::Trusted
        && device
            .allowed_destinations
            .as_ref()
            .is_none_or(|a| a.is_empty() || a.contains(&dest.id));
    let needs_approval = device.trust == Trust::Ask
        || !conflicts.is_empty()
        || (!trusted_here && dest.config.accept_mode == AcceptMode::Manual);

    let mut selected: Option<Vec<String>> = None;
    let mut dup = duplicates;
    if needs_approval {
        let (tx, rx) = oneshot::channel();
        let info = json!({
            "id": transfer_id,
            "destination_id": dest.id,
            "destination_alias": dest.alias,
            "sender_alias": sender.alias,
            "sender_fingerprint": sender.fingerprint,
            "sender_verified": sender.verified,
            "sender_ip": sender.ip.to_string(),
            "sender_model": sender.device_model,
            "file_count": accepted.len(),
            "total_size": total,
            "files": accepted.iter().take(500).map(|f| json!({"id": f.id, "name": f.file_name, "size": f.size, "mime": f.file_type})).collect::<Vec<_>>(),
            "conflicts": conflicts,
            "refused": refused.iter().map(|(n, r)| json!({"name": n, "reason": r})).collect::<Vec<_>>(),
            "created_at": now_iso(),
        });
        app.transfers.pending.lock().insert(
            transfer_id.clone(),
            Pending {
                transfer_id: transfer_id.clone(),
                destination_id: dest.id.clone(),
                info: info.clone(),
                tx: Some(tx),
            },
        );
        app.events.emit("transfer_pending", info);
        let mut guard = PendingGuard {
            app,
            id: transfer_id.clone(),
            armed: true,
        };
        let timeout = Duration::from_secs(settings.pending_timeout_secs);
        let decision = tokio::time::timeout(timeout, rx).await;
        guard.armed = false;
        app.transfers.pending.lock().remove(&transfer_id);
        match decision {
            Ok(Ok(Decision::Accept { files, duplicates })) => {
                selected = files;
                if let Some(d) = duplicates {
                    dup = d;
                }
            }
            Ok(Ok(Decision::Reject)) | Ok(Err(_)) => {
                let _ = set_transfer_status(app, &transfer_id, "rejected", None);
                app.events.emit(
                    "transfer_update",
                    json!({"id": transfer_id, "status": "rejected"}),
                );
                return Err(ProtoError::new(403, "Rejected"));
            }
            Err(_) => {
                let _ = set_transfer_status(
                    app,
                    &transfer_id,
                    "rejected",
                    Some("Délai de validation dépassé"),
                );
                app.events.emit(
                    "transfer_update",
                    json!({"id": transfer_id, "status": "rejected"}),
                );
                return Err(ProtoError::new(403, "Rejected"));
            }
        }
        if app.in_maintenance() {
            let _ =
                set_transfer_status(app, &transfer_id, "rejected", Some("Mise à jour en cours"));
            return Err(ProtoError::new(409, "Blocked by another session"));
        }
    }
    if dup == DuplicateStrategy::Ask {
        dup = DuplicateStrategy::Rename;
    }

    let mut map = HashMap::new();
    let mut tokens = HashMap::new();
    let mut session_total = 0;
    for f in accepted {
        if let Some(sel) = &selected
            && !sel.contains(&f.id)
        {
            continue;
        }
        let token = random_token();
        tokens.insert(f.id.clone(), token.clone());
        session_total += f.size;
        map.insert(
            f.id.clone(),
            FileEntry {
                id: f.id,
                token,
                name: f.file_name,
                size: f.size,
                mime: f.file_type,
                sha256: f.sha256.map(|h| h.to_ascii_lowercase()),
                modified: f.modified,
                status: FileStatus::Pending,
                final_path: None,
                received: 0,
                error: None,
            },
        );
    }
    if map.is_empty() {
        let _ = set_transfer_status(app, &transfer_id, "completed", None);
        return Ok(PrepareOutcome::NothingToDo);
    }

    let session = Arc::new(Session {
        id: transfer_id.clone(),
        destination_id: dest.id.clone(),
        destination_alias: dest.alias.clone(),
        sender,
        files: Mutex::new(map),
        total_size: session_total,
        received: AtomicU64::new(0),
        cancel: CancellationToken::new(),
        created: Instant::now(),
        created_iso: now_iso(),
        last_activity: Mutex::new(Instant::now()),
        status: Mutex::new(SessionStatus::Receiving),
        speed: AtomicU64::new(0),
        last_received: AtomicU64::new(0),
        duplicates: dup,
        legacy_v1,
    });
    let _ = set_transfer_status(app, &transfer_id, "receiving", None);
    let _ = devices::increment_transfers(&app.db, &session.sender.fingerprint);
    app.events.emit("transfer_update", session.snapshot());
    app.transfers
        .sessions
        .lock()
        .insert(transfer_id.clone(), session);
    Ok(PrepareOutcome::Accepted {
        session_id: transfer_id,
        tokens,
    })
}

/// Find the session for a legacy v1 upload (no session id: by sender IP).
pub fn find_v1_session(app: &AppState, ip: IpAddr, file_id: &str) -> Option<String> {
    app.transfers
        .sessions
        .lock()
        .values()
        .find(|s| {
            s.legacy_v1
                && s.sender.ip == ip
                && *s.status.lock() == SessionStatus::Receiving
                && s.files.lock().contains_key(file_id)
        })
        .map(|s| s.id.clone())
}

/// Receive one file body (streaming) for an accepted session.
pub async fn receive<S, E>(
    app: &Arc<AppState>,
    dest: &Destination,
    session_id: &str,
    file_id: &str,
    token: &str,
    ip: IpAddr,
    body: S,
) -> Result<(), ProtoError>
where
    S: Stream<Item = Result<Bytes, E>> + Unpin,
    E: std::fmt::Display,
{
    let session = app.transfers.sessions.lock().get(session_id).cloned();
    let Some(session) = session else {
        return Err(ProtoError::new(403, "Invalid token or IP address"));
    };
    if session.destination_id != dest.id
        || session.sender.ip != ip
        || *session.status.lock() != SessionStatus::Receiving
    {
        return Err(ProtoError::new(403, "Invalid token or IP address"));
    }
    let entry = {
        let mut files = session.files.lock();
        let Some(f) = files.get_mut(file_id) else {
            return Err(ProtoError::new(403, "Invalid token or IP address"));
        };
        if !constant_eq(f.token.as_bytes(), token.as_bytes()) || f.status != FileStatus::Pending {
            return Err(ProtoError::new(403, "Invalid token or IP address"));
        }
        f.status = FileStatus::Receiving;
        f.clone()
    };
    *session.last_activity.lock() = Instant::now();

    let result = write_file(app, dest, &session, &entry, body).await;
    let (status, final_path, err) = match &result {
        Ok(Placed::Stored(p)) => (
            FileStatus::Done,
            Some(p.to_string_lossy().to_string()),
            None,
        ),
        Ok(Placed::Identical(p)) => (
            FileStatus::Skipped,
            Some(p.to_string_lossy().to_string()),
            None,
        ),
        Err(e) if e.status == 422 => (FileStatus::Pending, None, Some(e.message.clone())),
        Err(e) => (FileStatus::Failed, None, Some(e.message.clone())),
    };
    {
        let mut files = session.files.lock();
        if let Some(f) = files.get_mut(file_id) {
            f.status = status;
            f.final_path = final_path.clone();
            f.error = err.clone();
        }
    }
    {
        let tid = session.id.clone();
        let fid = file_id.to_string();
        let st = match status {
            FileStatus::Done => "done",
            FileStatus::Skipped => "skipped",
            FileStatus::Pending => "pending",
            FileStatus::Receiving => "receiving",
            FileStatus::Failed => "failed",
        };
        let fp = final_path.clone();
        let e2 = err.clone();
        let recv = session.received.load(Ordering::Relaxed);
        let _ = app.db.with(move |c| {
            c.execute(
                "UPDATE transfer_files SET status=?3, final_path=?4, error=?5, received_bytes=size WHERE transfer_id=?1 AND file_id=?2",
                params![tid, fid, st, fp, e2],
            )?;
            c.execute("UPDATE transfers SET received_bytes=?2 WHERE id=?1", params![tid, recv as i64])?;
            Ok(())
        });
    }
    maybe_finish(app, &session);
    if let Ok(Placed::Stored(p)) = &result
        && crate::heic::is_heic(&p.to_string_lossy())
        && app.settings.read().convert_heic
    {
        tokio::spawn(crate::heic::convert_received(
            app.clone(),
            PathBuf::from(&dest.path),
            p.clone(),
        ));
    }
    result.map(|_| ())
}

enum Placed {
    Stored(PathBuf),
    Identical(PathBuf),
}

struct TempGuard(Option<PathBuf>);
impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

async fn write_file<S, E>(
    app: &Arc<AppState>,
    dest: &Destination,
    session: &Arc<Session>,
    entry: &FileEntry,
    mut body: S,
) -> Result<Placed, ProtoError>
where
    S: Stream<Item = Result<Bytes, E>> + Unpin,
    E: std::fmt::Display,
{
    let root = PathBuf::from(&dest.path);
    let rel = fsx::sanitize_relative(&entry.name)
        .ok_or_else(|| ProtoError::new(400, "Invalid file name"))?;
    let temp = root.join(format!(".lsn-{}.part", uuid::Uuid::new_v4()));
    fsx::ensure_inside(&root, &temp).map_err(|_| ProtoError::new(403, "Invalid path"))?;
    let mut guard = TempGuard(Some(temp.clone()));
    let file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .await
        .map_err(|e| io_error(app, dest, "création du fichier temporaire", e))?;
    let mut w = tokio::io::BufWriter::with_capacity(256 * 1024, file);
    let mut hasher = if dest.config.hash_files || entry.sha256.is_some() {
        Some(Sha256::new())
    } else {
        None
    };
    let mut written: u64 = 0;
    let idle = Duration::from_secs(120);
    loop {
        let next = tokio::select! {
            _ = session.cancel.cancelled() => return Err(ProtoError::new(500, "Transfer cancelled")),
            r = tokio::time::timeout(idle, body.next()) => r,
        };
        let chunk = match next {
            Err(_) => return Err(ProtoError::new(500, "Timeout: connection interrupted")),
            Ok(None) => break,
            Ok(Some(Err(e))) => {
                return Err(ProtoError::new(500, format!("Connection interrupted: {e}")));
            }
            Ok(Some(Ok(c))) => c,
        };
        written += chunk.len() as u64;
        if written > entry.size {
            return Err(ProtoError::new(400, "Body larger than announced size"));
        }
        if let Some(h) = hasher.as_mut() {
            h.update(&chunk);
        }
        w.write_all(&chunk)
            .await
            .map_err(|e| io_error(app, dest, "écriture", e))?;
        session
            .received
            .fetch_add(chunk.len() as u64, Ordering::Relaxed);
        if let Some(f) = session.files.lock().get_mut(&entry.id) {
            f.received = written;
        }
    }
    w.flush()
        .await
        .map_err(|e| io_error(app, dest, "écriture", e))?;
    let file = w.into_inner();
    file.sync_all()
        .await
        .map_err(|e| io_error(app, dest, "synchronisation", e))?;
    drop(file);
    if written != entry.size {
        return Err(ProtoError::new(
            500,
            format!("Incomplete file: {written}/{} bytes", entry.size),
        ));
    }
    let digest = hasher.map(|h| hex::encode(h.finalize()));
    if let (Some(expected), Some(actual)) = (&entry.sha256, &digest)
        && expected.len() == 64
        && expected != actual
    {
        return Err(ProtoError::new(422, "Checksum mismatch"));
    }

    // Same HEIC photo already received and converted to JPEG: nothing to store.
    if session.duplicates == DuplicateStrategy::SkipIdentical
        && crate::heic::is_heic(&entry.name)
        && let Some(d) = &digest
    {
        let (id, h) = (dest.id.clone(), format!("{}{d}", crate::heic::HASH_PREFIX));
        let known: Vec<String> = app
            .db
            .with(move |c| {
                let mut st = c.prepare(
                    "SELECT path FROM received_files WHERE destination_id=?1 AND sha256=?2",
                )?;
                let rows = st.query_map(params![id, h], |r| r.get(0))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap_or_default();
        if let Some(p) = known.into_iter().map(PathBuf::from).find(|p| p.is_file()) {
            return Ok(Placed::Identical(p));
        }
    }

    // Final location according to the destination's sorting rule.
    let taken = {
        let t = temp.clone();
        let name = entry.name.clone();
        tokio::task::spawn_blocking(move || {
            // media.rs dispatches on the extension: use a hint path
            let hint = t.with_file_name(format!("hint.{}", fsx::split_ext(&name).1));
            if crate::media::is_exif_container(&hint) || crate::media::is_quicktime(&hint) {
                read_taken_with_hint(&t, &hint)
            } else {
                None
            }
        })
        .await
        .ok()
        .flatten()
    };
    let now = chrono::Local::now().naive_local();
    let sub: PathBuf = match dest.config.sort_rule {
        SortRule::Flat => PathBuf::new(),
        SortRule::Year => PathBuf::from(taken.unwrap_or(now).format("%Y").to_string()),
        SortRule::YearMonth => {
            let d = taken.unwrap_or(now);
            PathBuf::from(d.format("%Y").to_string()).join(d.format("%m").to_string())
        }
        SortRule::TakenDate => {
            let d = taken.unwrap_or(now);
            PathBuf::from(d.format("%Y").to_string())
                .join(d.format("%m").to_string())
                .join(d.format("%d").to_string())
        }
        SortRule::ReceivedDate => PathBuf::from(now.format("%Y-%m-%d").to_string()),
        SortRule::Sender => PathBuf::from(
            fsx::sanitize_name(&session.sender.alias).unwrap_or_else(|| "Inconnu".into()),
        ),
        SortRule::FileType => {
            PathBuf::from(match fsx::category(&entry.name, entry.mime.as_deref()) {
                "image" => "Images",
                "video" => "Vidéos",
                "audio" => "Audio",
                "document" => "Documents",
                "archive" => "Archives",
                _ => "Autres",
            })
        }
    };
    let mut target = root.join(sub).join(&rel);
    let parent = target
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or(root.clone());
    tokio::fs::create_dir_all(&parent)
        .await
        .map_err(|e| io_error(app, dest, "création du dossier", e))?;
    fsx::ensure_inside(&root, &target).map_err(|_| ProtoError::new(403, "Invalid path"))?;

    let placed = {
        let strategy = session.duplicates;
        let temp2 = temp.clone();
        let digest2 = digest.clone();
        let size = entry.size;
        let t = target.clone();
        tokio::task::spawn_blocking(move || -> std::io::Result<Placed> {
            if t.symlink_metadata().is_ok() {
                match strategy {
                    DuplicateStrategy::Overwrite => {
                        if t.is_dir() {
                            let u = fsx::unique_path(&t);
                            std::fs::rename(&temp2, &u)?;
                            return Ok(Placed::Stored(u));
                        }
                        std::fs::rename(&temp2, &t)?;
                        Ok(Placed::Stored(t))
                    }
                    DuplicateStrategy::SkipIdentical => {
                        if let (Ok(meta), Some(d)) = (std::fs::metadata(&t), &digest2)
                            && meta.is_file()
                            && meta.len() == size
                            && sha256_file(&t).ok().as_ref() == Some(d)
                        {
                            std::fs::remove_file(&temp2)?;
                            return Ok(Placed::Identical(t));
                        }
                        let u = fsx::unique_path(&t);
                        std::fs::rename(&temp2, &u)?;
                        Ok(Placed::Stored(u))
                    }
                    _ => {
                        let u = fsx::unique_path(&t);
                        std::fs::rename(&temp2, &u)?;
                        Ok(Placed::Stored(u))
                    }
                }
            } else {
                std::fs::rename(&temp2, &t)?;
                Ok(Placed::Stored(t))
            }
        })
        .await
        .map_err(|e| ProtoError::new(500, e.to_string()))?
        .map_err(|e| io_error(app, dest, "déplacement final", e))?
    };
    guard.0 = None;
    if let Placed::Stored(p) = &placed {
        target = p.clone();
        if let Some(m) = entry
            .modified
            .as_deref()
            .and_then(|m| chrono::DateTime::parse_from_rfc3339(m).ok())
            && let Ok(f) = std::fs::File::options().write(true).open(&target)
        {
            let _ = f.set_modified(std::time::SystemTime::from(m));
        }
        let path_s = target.to_string_lossy().to_string();
        let dest_id = dest.id.clone();
        let tid = session.id.clone();
        let mime = entry
            .mime
            .clone()
            // A generic type says nothing: trust the extension instead.
            .filter(|m| !m.is_empty() && m != "application/octet-stream")
            .or_else(|| Some(fsx::mime_for(&entry.name)));
        let size = entry.size as i64;
        let taken_s = taken.map(|t| t.format("%Y-%m-%dT%H:%M:%S").to_string());
        let fp = session.sender.fingerprint.clone();
        let alias = session.sender.alias.clone();
        let digest3 = digest.clone();
        let _ = app.db.with(move |c| {
            c.execute(
                "INSERT INTO received_files(destination_id,transfer_id,path,size,mime,sha256,received_at,taken_at,sender_fingerprint,sender_alias)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![dest_id, tid, path_s, size, mime, digest3, now_iso(), taken_s, fp, alias],
            )?;
            Ok(())
        });
        tracing::info!("received {} -> {}", entry.name, target.display());
    }
    Ok(placed)
}

fn read_taken_with_hint(temp: &Path, hint: &Path) -> Option<chrono::NaiveDateTime> {
    // Media functions dispatch on extension; temp files end with .part.
    if crate::media::is_quicktime(hint) {
        crate::media::quicktime_creation(temp)
            .map(|d| d.with_timezone(&chrono::Local).naive_local())
    } else {
        let f = std::fs::File::open(temp).ok()?;
        let mut r = std::io::BufReader::new(f);
        let e = exif::Reader::new().read_from_container(&mut r).ok()?;
        let field = e
            .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
            .or_else(|| e.get_field(exif::Tag::DateTime, exif::In::PRIMARY))?;
        if let exif::Value::Ascii(ref v) = field.value {
            let dt = exif::DateTime::from_ascii(v.first()?).ok()?;
            return chrono::NaiveDate::from_ymd_opt(
                dt.year as i32,
                dt.month as u32,
                dt.day as u32,
            )?
            .and_hms_opt(dt.hour as u32, dt.minute as u32, dt.second as u32);
        }
        None
    }
}

pub fn sha256_file(p: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

fn io_error(app: &AppState, dest: &Destination, what: &str, e: std::io::Error) -> ProtoError {
    let disk_full = e.raw_os_error() == Some(28); // ENOSPC
    let msg = if disk_full {
        format!("Destination « {} » : disque plein ({what})", dest.alias)
    } else if e.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "Destination « {} » : permission refusée ({what}) sur {}. Vérifiez les droits du compte LocalSendNAS dans DSM.",
            dest.alias, dest.path
        )
    } else {
        format!("Destination « {} » : erreur {what} : {e}", dest.alias)
    };
    app.events.problem("error", msg.clone());
    ProtoError::new(500, msg)
}

/// Close the session once no file is pending/receiving.
fn maybe_finish(app: &AppState, session: &Arc<Session>) {
    let (done, failed, open) = {
        let files = session.files.lock();
        let open = files
            .values()
            .any(|f| matches!(f.status, FileStatus::Pending | FileStatus::Receiving));
        let done = files
            .values()
            .filter(|f| matches!(f.status, FileStatus::Done | FileStatus::Skipped))
            .count();
        let failed = files
            .values()
            .filter(|f| f.status == FileStatus::Failed)
            .count();
        (done, failed, open)
    };
    if open {
        app.events.emit("transfer_update", session.snapshot());
        return;
    }
    let status = if failed == 0 {
        SessionStatus::Completed
    } else if done > 0 {
        SessionStatus::Partial
    } else {
        SessionStatus::Failed
    };
    finish(app, session, status, None);
}

fn finish(app: &AppState, session: &Arc<Session>, status: SessionStatus, error: Option<&str>) {
    {
        let mut st = session.status.lock();
        if *st != SessionStatus::Receiving {
            return;
        }
        *st = status;
    }
    let s = match status {
        SessionStatus::Completed => "completed",
        SessionStatus::Partial => "partial",
        SessionStatus::Failed => "failed",
        SessionStatus::Cancelled => "cancelled",
        SessionStatus::Receiving => "receiving",
    };
    let err = error
        .map(str::to_string)
        .or_else(|| session.files.lock().values().find_map(|f| f.error.clone()));
    let _ = set_transfer_status(app, &session.id, s, err.as_deref());
    {
        let tid = session.id.clone();
        let recv = session.received.load(Ordering::Relaxed) as i64;
        let _ = app.db.with(move |c| {
            c.execute(
                "UPDATE transfers SET received_bytes=?2 WHERE id=?1",
                params![tid, recv],
            )?;
            Ok(())
        });
    }
    session.speed.store(0, Ordering::Relaxed);
    app.events.emit("transfer_update", session.snapshot());
    app.transfers.sessions.lock().remove(&session.id);
}

/// Cancel requested by the sender (`/cancel`).
pub fn cancel_by_sender(app: &AppState, dest_id: &str, session_id: Option<&str>, ip: IpAddr) {
    // A pending request from that IP: reject it.
    let pend: Vec<String> = app
        .transfers
        .pending
        .lock()
        .values()
        .filter(|p| p.destination_id == dest_id && p.info["sender_ip"] == ip.to_string())
        .map(|p| p.transfer_id.clone())
        .collect();
    for id in pend {
        app.transfers.decide(&id, Decision::Reject);
        let _ = set_transfer_status(app, &id, "cancelled", Some("Annulé par l'expéditeur"));
    }
    let sessions: Vec<Arc<Session>> = app
        .transfers
        .sessions
        .lock()
        .values()
        .filter(|s| {
            s.destination_id == dest_id
                && s.sender.ip == ip
                && session_id.is_none_or(|id| id == s.id)
        })
        .cloned()
        .collect();
    for s in sessions {
        s.cancel.cancel();
        finish(
            app,
            &s,
            SessionStatus::Cancelled,
            Some("Annulé par l'expéditeur"),
        );
    }
}

/// Cancel by the administrator.
pub fn cancel_by_admin(app: &AppState, session_id: &str) -> bool {
    let s = app.transfers.sessions.lock().get(session_id).cloned();
    if let Some(s) = s {
        s.cancel.cancel();
        finish(
            app,
            &s,
            SessionStatus::Cancelled,
            Some("Annulé depuis l'interface"),
        );
        true
    } else {
        false
    }
}

/// Periodic tasks: speed computation, idle session expiry.
pub async fn ticker(app: Arc<AppState>) {
    let mut iv = tokio::time::interval(Duration::from_secs(1));
    loop {
        iv.tick().await;
        let sessions: Vec<Arc<Session>> = app.transfers.sessions.lock().values().cloned().collect();
        for s in sessions {
            let now = s.received.load(Ordering::Relaxed);
            let prev = s.last_received.swap(now, Ordering::Relaxed);
            let delta = now.saturating_sub(prev);
            // light smoothing
            let old = s.speed.load(Ordering::Relaxed);
            s.speed.store(
                if old == 0 {
                    delta
                } else {
                    (old + delta * 2) / 3
                },
                Ordering::Relaxed,
            );
            if delta > 0 {
                *s.last_activity.lock() = Instant::now();
                app.events.emit(
                    "transfer_progress",
                    json!({"id": s.id, "received_bytes": now, "total_size": s.total_size, "speed": s.speed.load(Ordering::Relaxed)}),
                );
            }
            let receiving = s
                .files
                .lock()
                .values()
                .any(|f| f.status == FileStatus::Receiving);
            if !receiving && s.last_activity.lock().elapsed() > SESSION_IDLE {
                s.cancel.cancel();
                finish(
                    &app,
                    &s,
                    SessionStatus::Failed,
                    Some("Transfert interrompu (inactivité)"),
                );
            }
        }
    }
}

/// Remove stale temporary files left by an interrupted transfer (e.g. after
/// a NAS reboot). Only our own `.lsn-*.part` files at the root are removed.
pub fn cleanup_temp_files(dest_path: &Path) -> usize {
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(dest_path) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(".lsn-")
                && name.ends_with(".part")
                && std::fs::remove_file(e.path()).is_ok()
            {
                n += 1;
            }
        }
    }
    n
}

/// Mark transfers left "receiving"/"pending" by a previous run as failed.
pub fn recover_after_restart(app: &AppState) {
    let _ = app.db.with(|c| {
        c.execute(
            "UPDATE transfers SET status='failed', error='Interrompu par un redémarrage du service', finished_at=?1 WHERE status IN ('receiving','pending')",
            [now_iso()],
        )?;
        Ok(())
    });
}
