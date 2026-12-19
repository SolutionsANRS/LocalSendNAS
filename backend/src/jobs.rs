//! Background file operations (copy, move, delete) started from the web
//! interface, with progress reported over the event bus.

use crate::events::Events;
use crate::fsx;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Copy,
    Move,
    Delete,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Conflict {
    #[default]
    Rename,
    Skip,
    Overwrite,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobState {
    pub id: String,
    pub kind: JobKind,
    pub total_items: usize,
    pub done_items: usize,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub current: String,
    pub status: String,
    pub errors: Vec<String>,
}

#[derive(Default)]
pub struct Jobs {
    jobs: Mutex<HashMap<String, (JobState, Arc<AtomicBool>)>>,
}

impl Jobs {
    pub fn list(&self) -> Vec<JobState> {
        self.jobs.lock().values().map(|j| j.0.clone()).collect()
    }

    pub fn cancel(&self, id: &str) -> bool {
        self.jobs
            .lock()
            .get(id)
            .map(|j| j.1.store(true, Ordering::Relaxed))
            .is_some()
    }

    pub fn running(&self) -> usize {
        self.jobs
            .lock()
            .values()
            .filter(|j| j.0.status == "running")
            .count()
    }

    /// Start a job. `items` are already confined source paths; `target` is a
    /// confined directory (copy/move).
    pub fn start(
        self: &Arc<Self>,
        events: Arc<EventsHandle>,
        kind: JobKind,
        items: Vec<PathBuf>,
        target: Option<PathBuf>,
        conflict: Conflict,
        recycle: bool,
    ) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        let state = JobState {
            id: id.clone(),
            kind,
            total_items: items.len(),
            done_items: 0,
            total_bytes: 0,
            done_bytes: 0,
            current: String::new(),
            status: "running".into(),
            errors: vec![],
        };
        {
            let mut j = self.jobs.lock();
            // forget finished jobs
            j.retain(|_, v| v.0.status == "running");
            j.insert(id.clone(), (state, cancel.clone()));
        }
        let jobs = self.clone();
        let id2 = id.clone();
        tokio::task::spawn_blocking(move || {
            let mut ctx = Ctx {
                jobs: &jobs,
                id: &id2,
                events: &events,
                cancel: &cancel,
                last_emit: std::time::Instant::now(),
            };
            if kind != JobKind::Delete {
                let total: u64 = items.iter().map(|p| tree_size(p)).sum();
                ctx.update(|s| s.total_bytes = total);
            }
            for item in &items {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let name = item
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                ctx.update(|s| s.current = name.clone());
                let r = match kind {
                    JobKind::Delete => delete_item(item, recycle),
                    JobKind::Copy | JobKind::Move => {
                        let target = target.as_ref().expect("target");
                        transfer_item(&mut ctx, item, target, conflict, kind == JobKind::Move)
                    }
                };
                if let Err(e) = r {
                    ctx.update(|s| s.errors.push(format!("{name} : {e}")));
                }
                ctx.update(|s| s.done_items += 1);
                ctx.emit(true);
            }
            let cancelled = cancel.load(Ordering::Relaxed);
            ctx.update(|s| {
                s.status = if cancelled {
                    "cancelled".into()
                } else if s.errors.is_empty() {
                    "done".into()
                } else {
                    "error".into()
                };
            });
            ctx.emit(true);
        });
        id
    }
}

/// Wrapper so that jobs can emit events without depending on AppState.
pub struct EventsHandle(pub Arc<crate::state::AppState>);
impl EventsHandle {
    fn events(&self) -> &Events {
        &self.0.events
    }
}

struct Ctx<'a> {
    jobs: &'a Jobs,
    id: &'a str,
    events: &'a EventsHandle,
    cancel: &'a AtomicBool,
    last_emit: std::time::Instant,
}

impl Ctx<'_> {
    fn update(&mut self, f: impl FnOnce(&mut JobState)) {
        if let Some(j) = self.jobs.jobs.lock().get_mut(self.id) {
            f(&mut j.0);
        }
    }
    fn emit(&mut self, force: bool) {
        if !force && self.last_emit.elapsed().as_millis() < 300 {
            return;
        }
        self.last_emit = std::time::Instant::now();
        if let Some(j) = self.jobs.jobs.lock().get(self.id) {
            self.events.events().emit("job", json!(j.0));
        }
    }
}

fn tree_size(p: &Path) -> u64 {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::read_dir(p)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| tree_size(&e.path()))
            .sum(),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Move to the shared folder's `#recycle` bin when it exists (Synology),
/// otherwise delete permanently.
pub fn recycle_dir_for(p: &Path) -> Option<PathBuf> {
    // /volumeX/<share>/... -> /volumeX/<share>/#recycle
    let mut comps = p.components();
    let mut base = PathBuf::new();
    for _ in 0..3 {
        base.push(comps.next()?.as_os_str());
    }
    let r = base.join("#recycle");
    r.is_dir().then_some(r)
}

fn delete_item(p: &Path, recycle: bool) -> std::io::Result<()> {
    if recycle && let Some(bin) = recycle_dir_for(p) {
        let rel = p
            .strip_prefix(bin.parent().unwrap_or(Path::new("/")))
            .unwrap_or(p);
        let target = fsx::unique_path(&bin.join(rel));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if std::fs::rename(p, &target).is_ok() {
            return Ok(());
        }
    }
    let m = std::fs::symlink_metadata(p)?;
    if m.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

fn transfer_item(
    ctx: &mut Ctx,
    src: &Path,
    target_dir: &Path,
    conflict: Conflict,
    is_move: bool,
) -> std::io::Result<()> {
    let name = src
        .file_name()
        .ok_or_else(|| std::io::Error::other("nom invalide"))?;
    let mut dst = target_dir.join(name);
    if dst.starts_with(src) {
        return Err(std::io::Error::other(
            "impossible de placer un dossier dans lui-même",
        ));
    }
    if dst == src {
        if is_move {
            return Ok(());
        }
        dst = fsx::unique_path(&dst);
    }
    if dst.symlink_metadata().is_ok() {
        match conflict {
            Conflict::Skip => return Ok(()),
            Conflict::Rename => dst = fsx::unique_path(&dst),
            Conflict::Overwrite => {
                if dst.is_dir() != src.is_dir() {
                    return Err(std::io::Error::other("conflit fichier/dossier"));
                }
                if dst.is_file() {
                    std::fs::remove_file(&dst)?;
                }
            }
        }
    }
    if is_move && std::fs::rename(src, &dst).is_ok() {
        let sz = tree_size(&dst);
        ctx.update(|s| s.done_bytes += sz);
        return Ok(());
    }
    copy_tree(ctx, src, &dst, conflict)?;
    if is_move {
        delete_item(src, false)?;
    }
    Ok(())
}

fn copy_tree(ctx: &mut Ctx, src: &Path, dst: &Path, conflict: Conflict) -> std::io::Result<()> {
    if ctx.cancel.load(Ordering::Relaxed) {
        return Err(std::io::Error::other("annulé"));
    }
    let m = std::fs::symlink_metadata(src)?;
    if m.file_type().is_symlink() {
        return Ok(()); // never follow links when copying
    }
    if m.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)?.flatten() {
            let n = e.file_name();
            if fsx::is_protected_name(&n.to_string_lossy()) {
                continue;
            }
            let mut d = dst.join(&n);
            if d.symlink_metadata().is_ok() && !e.path().is_dir() {
                match conflict {
                    Conflict::Skip => continue,
                    Conflict::Rename => d = fsx::unique_path(&d),
                    Conflict::Overwrite => {}
                }
            }
            copy_tree(ctx, &e.path(), &d, conflict)?;
        }
        return Ok(());
    }
    let tmp = dst.with_file_name(format!(".lsn-{}.part", uuid::Uuid::new_v4()));
    let r = (|| {
        let mut input = std::fs::File::open(src)?;
        let mut out = std::io::BufWriter::with_capacity(256 * 1024, std::fs::File::create(&tmp)?);
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if ctx.cancel.load(Ordering::Relaxed) {
                return Err(std::io::Error::other("annulé"));
            }
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            ctx.update(|s| s.done_bytes += n as u64);
            ctx.emit(false);
        }
        out.flush()?;
        drop(out);
        if let Ok(mt) = m.modified()
            && let Ok(f) = std::fs::File::options().write(true).open(&tmp)
        {
            let _ = f.set_modified(mt);
        }
        std::fs::rename(&tmp, dst)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
