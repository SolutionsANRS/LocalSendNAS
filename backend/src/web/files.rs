//! File explorer and media gallery API. Every path is confined to the allowed
//! roots (symbolic links resolved) and Synology system folders are hidden.

use super::auth::Admin;
use super::{ApiError, ApiResult};
use crate::fsx::{self, confine};
use crate::jobs::{Conflict, EventsHandle, JobKind};
use crate::state::App;
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures_util::StreamExt;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/fs/roots", get(roots))
        .route("/fs/list", get(list))
        .route("/fs/tree", get(tree))
        .route("/fs/search", get(search))
        .route("/fs/props", get(props))
        .route("/fs/mkdir", post(mkdir))
        .route("/fs/rename", post(rename))
        .route("/fs/copy", post(copy))
        .route("/fs/move", post(move_items))
        .route("/fs/delete", post(delete))
        .route("/fs/jobs", get(jobs))
        .route("/fs/jobs/cancel", post(cancel_job))
        .route("/fs/raw", get(raw))
        .route("/fs/download", get(download))
        .route("/fs/zip", post(zip_download))
        .route("/fs/upload", put(upload))
        .route("/fs/thumb", get(thumb))
        .route("/media", get(media))
        .route("/media/folders", get(media_folders))
}

fn roots_of(app: &App) -> Vec<String> {
    app.allowed_roots()
}

fn rel_root(app: &App, p: &Path) -> Option<String> {
    roots_of(app).into_iter().find(|r| {
        std::fs::canonicalize(r)
            .map(|rc| p.starts_with(&rc) || p.starts_with(r))
            .unwrap_or(false)
            || p.starts_with(r)
    })
}

fn mtime_iso(m: &std::fs::Metadata) -> Option<String> {
    m.modified()
        .ok()
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
}

fn entry_json(
    p: &Path,
    m: &std::fs::Metadata,
    dest_map: &std::collections::HashMap<String, (String, String, bool)>,
) -> Value {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| p.to_string_lossy().to_string());
    let path_s = p.to_string_lossy().to_string();
    let is_dir = m.is_dir();
    let dest = dest_map
        .get(&path_s)
        .map(|(id, alias, enabled)| json!({"id": id, "alias": alias, "enabled": enabled}));
    json!({
        "name": name,
        "path": path_s,
        "is_dir": is_dir,
        "size": if is_dir { 0 } else { m.len() },
        "modified": mtime_iso(m),
        "kind": if is_dir { "folder" } else { fsx::category(&name, None) },
        "mime": if is_dir { String::new() } else { fsx::mime_for(&name) },
        "destination": dest,
        "symlink": m.file_type().is_symlink(),
    })
}

fn destination_map(app: &App) -> std::collections::HashMap<String, (String, String, bool)> {
    crate::destinations::list(&app.db)
        .unwrap_or_default()
        .into_iter()
        .map(|d| {
            let key = std::fs::canonicalize(&d.path)
                .map(|p| strip(p.to_string_lossy().to_string()))
                .unwrap_or(d.path.clone());
            (key, (d.id, d.alias, d.enabled))
        })
        .collect()
}

fn strip(s: String) -> String {
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

async fn roots(State(app): State<App>, _a: Admin) -> Json<Value> {
    let vols = app.system.volumes();
    let list: Vec<Value> = roots_of(&app)
        .iter()
        .map(|r| {
            let v = vols.iter().find(|v| v.path == *r);
            json!({
                "path": r,
                "name": v.map(|v| v.name.clone()).unwrap_or_else(|| Path::new(r).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(r.clone())),
                "total": fs4::total_space(r).unwrap_or(0),
                "available": fs4::available_space(r).unwrap_or(0),
                "exists": Path::new(r).is_dir(),
            })
        })
        .collect();
    Json(json!(list))
}

#[derive(Deserialize)]
struct ListQuery {
    path: String,
    offset: Option<usize>,
    limit: Option<usize>,
    sort: Option<String>,
    order: Option<String>,
    kind: Option<String>,
    q: Option<String>,
    show_hidden: Option<bool>,
}

async fn list(
    State(app): State<App>,
    _a: Admin,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let dir = confine(&q.path, &roots_of(&app))?;
    let a = app.clone();
    let res = tokio::task::spawn_blocking(move || -> ApiResult<Value> {
        let dmap = destination_map(&a);
        let mut entries: Vec<(PathBuf, std::fs::Metadata)> = Vec::new();
        let show_hidden = q.show_hidden.unwrap_or(false);
        let filter = q.q.as_deref().map(|s| s.to_lowercase()).filter(|s| !s.is_empty());
        for e in std::fs::read_dir(&dir)?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if fsx::is_protected_name(&name) || name == "#recycle" || (!show_hidden && name.starts_with('.')) {
                continue;
            }
            if let Some(f) = &filter
                && !name.to_lowercase().contains(f) {
                    continue;
                }
            let Ok(m) = std::fs::metadata(e.path()) else { continue };
            if let Some(k) = q.kind.as_deref().filter(|k| !k.is_empty() && *k != "all") {
                let kind = if m.is_dir() { "folder" } else { fsx::category(&name, None) };
                if kind != k && !(m.is_dir() && k != "folder_only") {
                    continue;
                }
            }
            entries.push((e.path(), m));
        }
        let desc = q.order.as_deref() == Some("desc");
        let sort = q.sort.clone().unwrap_or_else(|| "name".into());
        entries.sort_by(|(pa, ma), (pb, mb)| {
            // folders first
            let o = mb.is_dir().cmp(&ma.is_dir());
            if o != std::cmp::Ordering::Equal {
                return o;
            }
            let o = match sort.as_str() {
                "size" => ma.len().cmp(&mb.len()),
                "date" => ma.modified().ok().cmp(&mb.modified().ok()),
                "type" => pa.extension().map(|e| e.to_ascii_lowercase()).cmp(&pb.extension().map(|e| e.to_ascii_lowercase())),
                _ => natord(&pa.file_name().unwrap_or_default().to_string_lossy(), &pb.file_name().unwrap_or_default().to_string_lossy()),
            };
            if desc { o.reverse() } else { o }
        });
        let total = entries.len();
        let offset = q.offset.unwrap_or(0).min(total);
        let limit = q.limit.unwrap_or(200).clamp(1, 1000);
        let items: Vec<Value> = entries[offset..(offset + limit).min(total)].iter().map(|(p, m)| entry_json(p, m, &dmap)).collect();
        let root = rel_root(&a, &dir);
        let dir_s = dir.to_string_lossy().to_string();
        let current_dest = dmap.get(&dir_s).map(|(id, alias, enabled)| json!({"id": id, "alias": alias, "enabled": enabled}));
        Ok(json!({
            "path": dir_s,
            "root": root,
            "parent": dir.parent().filter(|p| confine(&p.to_string_lossy(), &roots_of(&a)).is_ok()).map(|p| p.to_string_lossy().to_string()),
            "items": items,
            "total": total,
            "offset": offset,
            "destination": current_dest,
            "recycle_bin": crate::jobs::recycle_dir_for(&dir).is_some(),
        }))
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(res))
}

/// Natural sort ("IMG_2" < "IMG_10"), case-insensitive.
fn natord(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    bi.next();
                }
                let o = na
                    .trim_start_matches('0')
                    .len()
                    .cmp(&nb.trim_start_matches('0').len())
                    .then(na.trim_start_matches('0').cmp(nb.trim_start_matches('0')));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
}

async fn tree(
    State(app): State<App>,
    _a: Admin,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let dir = confine(&q.path, &roots_of(&app))?;
    let a = app.clone();
    let v = tokio::task::spawn_blocking(move || -> ApiResult<Value> {
        let dmap = destination_map(&a);
        let mut out = Vec::new();
        for e in std::fs::read_dir(&dir)?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if fsx::is_protected_name(&name) || name.starts_with('.') || name == "#recycle" {
                continue;
            }
            if e.path().is_dir() {
                let has_children = std::fs::read_dir(e.path())
                    .map(|rd| rd.flatten().any(|c| c.path().is_dir() && !c.file_name().to_string_lossy().starts_with(['@', '.', '#'])))
                    .unwrap_or(false);
                let p = e.path().to_string_lossy().to_string();
                out.push(json!({"name": name, "path": p, "has_children": has_children, "destination": dmap.get(&p).map(|d| json!({"id": d.0, "alias": d.1, "enabled": d.2}))}));
            }
        }
        out.sort_by(|a, b| natord(a["name"].as_str().unwrap_or(""), b["name"].as_str().unwrap_or("")));
        Ok(json!(out))
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(v))
}

#[derive(Deserialize)]
struct SearchQuery {
    path: String,
    q: String,
    kind: Option<String>,
}

async fn search(
    State(app): State<App>,
    _a: Admin,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let dir = confine(&q.path, &roots_of(&app))?;
    let needle = q.q.trim().to_lowercase();
    if needle.len() < 2 {
        return Err(ApiError::bad("q", "Saisissez au moins 2 caractères."));
    }
    let a = app.clone();
    let v = tokio::task::spawn_blocking(move || {
        let dmap = destination_map(&a);
        let start = std::time::Instant::now();
        let mut out = Vec::new();
        let mut stack = vec![(dir, 0usize)];
        let mut truncated = false;
        while let Some((d, depth)) = stack.pop() {
            if out.len() >= 500 || start.elapsed().as_secs() > 8 {
                truncated = true;
                break;
            }
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if fsx::is_protected_name(&name) || name.starts_with('.') || name == "#recycle" {
                    continue;
                }
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_dir() && depth < 20 {
                    stack.push((e.path(), depth + 1));
                }
                if name.to_lowercase().contains(&needle)
                    && let Ok(m) = e.metadata()
                {
                    if let Some(k) = q.kind.as_deref().filter(|k| !k.is_empty() && *k != "all") {
                        let kind = if m.is_dir() {
                            "folder"
                        } else {
                            fsx::category(&name, None)
                        };
                        if kind != k {
                            continue;
                        }
                    }
                    out.push(entry_json(&e.path(), &m, &dmap));
                }
            }
        }
        json!({"items": out, "truncated": truncated})
    })
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(v))
}

async fn props(
    State(app): State<App>,
    _a: Admin,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let p = confine(&q.path, &roots_of(&app))?;
    let a = app.clone();
    let v = tokio::task::spawn_blocking(move || -> ApiResult<Value> {
        let m = std::fs::metadata(&p)?;
        let lm = std::fs::symlink_metadata(&p)?;
        let mut v = entry_json(&p, &m, &destination_map(&a));
        let o = v.as_object_mut().unwrap();
        o.insert("created".into(), json!(m.created().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())));
        o.insert("accessed".into(), json!(m.accessed().ok().map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())));
        o.insert("readonly".into(), json!(m.permissions().readonly()));
        o.insert("is_symlink".into(), json!(lm.file_type().is_symlink()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            o.insert("mode".into(), json!(format!("{:o}", m.permissions().mode() & 0o7777)));
            o.insert("uid".into(), json!(m.uid()));
            o.insert("gid".into(), json!(m.gid()));
        }
        if m.is_dir() {
            let (mut files, mut dirs, mut bytes) = (0u64, 0u64, 0u64);
            let start = std::time::Instant::now();
            let mut stack = vec![p.clone()];
            let mut complete = true;
            while let Some(d) = stack.pop() {
                if start.elapsed().as_secs() > 5 {
                    complete = false;
                    break;
                }
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    if fsx::is_protected_name(&e.file_name().to_string_lossy()) {
                        continue;
                    }
                    match e.file_type() {
                        Ok(t) if t.is_dir() => {
                            dirs += 1;
                            stack.push(e.path());
                        }
                        Ok(t) if t.is_file() => {
                            files += 1;
                            bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                        }
                        _ => {}
                    }
                }
            }
            o.insert("content".into(), json!({"files": files, "folders": dirs, "bytes": bytes, "complete": complete}));
        } else {
            let meta = crate::media::summary(&p);
            if meta.as_object().is_some_and(|m| !m.is_empty()) {
                o.insert("media".into(), meta);
            }
            let ps = p.to_string_lossy().to_string();
            let rec: Option<Value> = a
                .db
                .with(move |c| {
                    use rusqlite::OptionalExtension;
                    Ok(c.query_row(
                        "SELECT received_at, sender_alias, sha256 FROM received_files WHERE path=?1 ORDER BY id DESC LIMIT 1",
                        [ps],
                        |r| Ok(json!({"received_at": r.get::<_, String>(0)?, "sender": r.get::<_, Option<String>>(1)?, "sha256": r.get::<_, Option<String>>(2)?.filter(|h| !h.starts_with(crate::heic::HASH_PREFIX))})),
                    )
                    .optional()?)
                })
                .ok()
                .flatten();
            if let Some(r) = rec {
                o.insert("received".into(), r);
            }
        }
        Ok(v)
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(v))
}

#[derive(Deserialize)]
struct MkdirBody {
    path: String,
    name: String,
}

async fn mkdir(
    State(app): State<App>,
    _a: Admin,
    Json(b): Json<MkdirBody>,
) -> ApiResult<Json<Value>> {
    let parent = confine(&b.path, &roots_of(&app))?;
    let name = fsx::sanitize_name(&b.name)
        .ok_or_else(|| ApiError::bad("name", "Nom de dossier invalide."))?;
    let target = parent.join(&name);
    fsx::ensure_inside(&parent, &target)?;
    if target.exists() {
        return Err(ApiError::new(
            409,
            "exists",
            "Un élément porte déjà ce nom.",
        ));
    }
    std::fs::create_dir(&target)?;
    Ok(Json(json!({"ok": true, "path": target.to_string_lossy()})))
}

#[derive(Deserialize)]
struct RenameBody {
    path: String,
    new_name: String,
}

async fn rename(
    State(app): State<App>,
    _a: Admin,
    Json(b): Json<RenameBody>,
) -> ApiResult<Json<Value>> {
    let roots = roots_of(&app);
    let src = confine(&b.path, &roots)?;
    if roots.iter().any(|r| {
        std::fs::canonicalize(r)
            .map(|c| strip(c.to_string_lossy().to_string()) == src.to_string_lossy())
            .unwrap_or(false)
    }) {
        return Err(ApiError::new(
            403,
            "root",
            "Impossible de renommer un dossier racine.",
        ));
    }
    let name =
        fsx::sanitize_name(&b.new_name).ok_or_else(|| ApiError::bad("name", "Nom invalide."))?;
    let parent = src
        .parent()
        .ok_or_else(|| ApiError::bad("path", "Chemin invalide."))?;
    let dst = parent.join(&name);
    fsx::ensure_inside(parent, &dst)?;
    if dst.symlink_metadata().is_ok()
        && dst.to_string_lossy().to_lowercase() != src.to_string_lossy().to_lowercase()
    {
        return Err(ApiError::new(
            409,
            "exists",
            "Un élément porte déjà ce nom.",
        ));
    }
    std::fs::rename(&src, &dst)?;
    // keep destinations and history consistent
    let (old_s, new_s) = (
        src.to_string_lossy().to_string(),
        dst.to_string_lossy().to_string(),
    );
    let _ = app.db.with(move |c| {
        c.execute("UPDATE destinations SET path=?2 WHERE path=?1", params![old_s, new_s])?;
        c.execute("UPDATE received_files SET path=?2 WHERE path=?1", params![old_s, new_s])?;
        c.execute(
            "UPDATE received_files SET path=?2 || substr(path, length(?1)+1) WHERE path LIKE ?1 || '/%'",
            params![old_s, new_s],
        )?;
        Ok(())
    });
    app.runtime.sync(&app).await;
    Ok(Json(json!({"ok": true, "path": dst.to_string_lossy()})))
}

#[derive(Deserialize)]
struct ItemsBody {
    paths: Vec<String>,
    target: Option<String>,
    #[serde(default)]
    conflict: Conflict,
    #[serde(default = "default_true")]
    recycle: bool,
}

fn default_true() -> bool {
    true
}

fn confine_items(app: &App, paths: &[String]) -> ApiResult<Vec<PathBuf>> {
    if paths.is_empty() || paths.len() > 10_000 {
        return Err(ApiError::bad("paths", "Sélection vide ou trop grande."));
    }
    let roots = roots_of(app);
    let canon_roots: Vec<String> = roots
        .iter()
        .filter_map(|r| std::fs::canonicalize(r).ok())
        .map(|p| strip(p.to_string_lossy().to_string()))
        .collect();
    let mut out = Vec::new();
    for p in paths {
        let c = confine(p, &roots)?;
        if !c.exists() {
            return Err(ApiError::not_found());
        }
        if canon_roots.contains(&c.to_string_lossy().to_string()) {
            return Err(ApiError::new(
                403,
                "root",
                "Les dossiers racine ne peuvent pas être modifiés.",
            ));
        }
        out.push(c);
    }
    Ok(out)
}

async fn start_job(app: App, kind: JobKind, b: ItemsBody) -> ApiResult<Json<Value>> {
    let items = confine_items(&app, &b.paths)?;
    let target = match kind {
        JobKind::Delete => None,
        _ => {
            let t = confine(b.target.as_deref().unwrap_or(""), &roots_of(&app))?;
            if !t.is_dir() {
                return Err(ApiError::bad(
                    "target",
                    "Le dossier de destination n'existe pas.",
                ));
            }
            Some(t)
        }
    };
    let id = app.jobs.start(
        Arc::new(EventsHandle(app.clone())),
        kind,
        items,
        target,
        b.conflict,
        b.recycle,
    );
    Ok(Json(json!({"job": id})))
}

async fn copy(
    State(app): State<App>,
    _a: Admin,
    Json(b): Json<ItemsBody>,
) -> ApiResult<Json<Value>> {
    start_job(app, JobKind::Copy, b).await
}

async fn move_items(
    State(app): State<App>,
    _a: Admin,
    Json(b): Json<ItemsBody>,
) -> ApiResult<Json<Value>> {
    start_job(app, JobKind::Move, b).await
}

async fn delete(
    State(app): State<App>,
    _a: Admin,
    Json(b): Json<ItemsBody>,
) -> ApiResult<Json<Value>> {
    // Refuse to delete a folder used by a destination.
    let items = confine_items(&app, &b.paths)?;
    for d in crate::destinations::list(&app.db)? {
        let dp = std::fs::canonicalize(&d.path)
            .map(|p| PathBuf::from(strip(p.to_string_lossy().to_string())))
            .unwrap_or(PathBuf::from(&d.path));
        if items.iter().any(|i| dp.starts_with(i)) {
            return Err(ApiError::new(
                409,
                "destination",
                format!(
                    "Le dossier est utilisé par la destination « {} ». Supprimez d'abord la destination.",
                    d.alias
                ),
            ));
        }
    }
    start_job(app, JobKind::Delete, b).await
}

async fn jobs(State(app): State<App>, _a: Admin) -> Json<Value> {
    Json(json!(app.jobs.list()))
}

#[derive(Deserialize)]
struct JobCancel {
    id: String,
}

async fn cancel_job(State(app): State<App>, _a: Admin, Json(b): Json<JobCancel>) -> Json<Value> {
    Json(json!({"ok": app.jobs.cancel(&b.id)}))
}

/// Serve a file with HTTP Range support (video seeking).
async fn serve_file(path: &Path, headers: &HeaderMap, attachment: bool) -> ApiResult<Response> {
    let meta = tokio::fs::metadata(path).await?;
    if !meta.is_file() {
        return Err(ApiError::bad("path", "Ce n'est pas un fichier."));
    }
    let len = meta.len();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut mime = fsx::mime_for(&name);
    // Never render active content inline.
    let dangerous = matches!(
        mime.as_str(),
        "text/html"
            | "image/svg+xml"
            | "application/xhtml+xml"
            | "text/xml"
            | "application/xml"
            | "application/javascript"
            | "text/javascript"
    );
    let attachment = attachment || dangerous;
    if dangerous {
        mime = "application/octet-stream".into();
    }
    let mut file = tokio::fs::File::open(path).await?;
    let etag = format!(
        "\"{:x}-{:x}\"",
        len,
        meta.modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    let (start, end, partial) = match headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| parse_range(r, len))
    {
        Some((s, e)) => (s, e, true),
        None => (0, len.saturating_sub(1), false),
    };
    if headers.get(header::RANGE).is_some() && !partial && len > 0 {
        return Ok(Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{len}"))
            .body(Body::empty())
            .unwrap());
    }
    let count = if len == 0 { 0 } else { end - start + 1 };
    if start > 0 {
        file.seek(std::io::SeekFrom::Start(start)).await?;
    }
    let stream = tokio_util::io::ReaderStream::with_capacity(file.take(count), 128 * 1024);
    let disp = format!(
        "{}; filename=\"{}\"; filename*=UTF-8''{}",
        if attachment { "attachment" } else { "inline" },
        name.replace(['"', '\\', '\r', '\n'], "_"),
        url::form_urlencoded::byte_serialize(name.as_bytes())
            .collect::<String>()
            .replace('+', "%20")
    );
    let mut b = Response::builder()
        .status(if partial { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK })
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, count)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, etag)
        .header(header::CACHE_CONTROL, "private, max-age=300")
        .header(header::CONTENT_DISPOSITION, disp)
        .header("content-security-policy", "default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'; sandbox");
    if partial {
        b = b.header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
    }
    Ok(b.body(Body::from_stream(stream)).unwrap())
}

fn parse_range(r: &str, len: u64) -> Option<(u64, u64)> {
    let spec = r.strip_prefix("bytes=")?;
    if spec.contains(',') || len == 0 {
        return None;
    }
    let (s, e) = spec.split_once('-')?;
    let (start, end) = if s.is_empty() {
        let n: u64 = e.parse().ok()?;
        (len.saturating_sub(n), len - 1)
    } else {
        let start: u64 = s.parse().ok()?;
        let end: u64 = if e.is_empty() {
            len - 1
        } else {
            e.parse::<u64>().ok()?.min(len - 1)
        };
        (start, end)
    };
    (start <= end && start < len).then_some((start, end))
}

async fn raw(
    State(app): State<App>,
    _a: Admin,
    headers: HeaderMap,
    Query(q): Query<PathQuery>,
) -> ApiResult<Response> {
    let p = confine(&q.path, &roots_of(&app))?;
    serve_file(&p, &headers, false).await
}

async fn download(
    State(app): State<App>,
    _a: Admin,
    headers: HeaderMap,
    Query(q): Query<PathQuery>,
) -> ApiResult<Response> {
    let p = confine(&q.path, &roots_of(&app))?;
    serve_file(&p, &headers, true).await
}

#[derive(Deserialize)]
struct ZipBody {
    paths: Vec<String>,
}

/// Stream a ZIP archive (stored, no recompression) of the selection.
async fn zip_download(
    State(app): State<App>,
    _a: Admin,
    Json(b): Json<ZipBody>,
) -> ApiResult<Response> {
    let items = confine_items(&app, &b.paths)?;
    let (w, r) = tokio::io::duplex(256 * 1024);
    tokio::task::spawn_blocking(move || {
        let bridge = tokio_util::io::SyncIoBridge::new(w);
        let mut zip = zip::ZipWriter::new_stream(bridge);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .large_file(true);
        let mut buf = vec![0u8; 128 * 1024];
        for item in items {
            let base = item.parent().map(Path::to_path_buf).unwrap_or_default();
            let mut stack = vec![item];
            while let Some(p) = stack.pop() {
                let Ok(m) = std::fs::symlink_metadata(&p) else {
                    continue;
                };
                if m.file_type().is_symlink() {
                    continue;
                }
                let rel = p
                    .strip_prefix(&base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                if m.is_dir() {
                    let _ = zip.add_directory(format!("{rel}/"), opts);
                    for e in std::fs::read_dir(&p).into_iter().flatten().flatten() {
                        if !fsx::is_protected_name(&e.file_name().to_string_lossy()) {
                            stack.push(e.path());
                        }
                    }
                } else if let Ok(mut f) = std::fs::File::open(&p) {
                    if zip.start_file(rel, opts).is_err() {
                        return;
                    }
                    loop {
                        use std::io::{Read, Write};
                        match f.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                if zip.write_all(&buf[..n]).is_err() {
                                    return;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
        }
        let _ = zip.finish();
    });
    let name = format!(
        "localsendnas-{}.zip",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .body(Body::from_stream(tokio_util::io::ReaderStream::new(r)))
        .unwrap())
}

#[derive(Deserialize)]
struct UploadQuery {
    dir: String,
    name: String,
    #[serde(default)]
    conflict: Conflict,
}

/// Upload from the browser (drag and drop). Streams to a temporary file.
async fn upload(
    State(app): State<App>,
    _a: Admin,
    Query(q): Query<UploadQuery>,
    body: Body,
) -> ApiResult<Json<Value>> {
    let dir = confine(&q.dir, &roots_of(&app))?;
    if !dir.is_dir() {
        return Err(ApiError::bad("dir", "Dossier introuvable."));
    }
    let rel =
        fsx::sanitize_relative(&q.name).ok_or_else(|| ApiError::bad("name", "Nom invalide."))?;
    let mut target = dir.join(&rel);
    fsx::ensure_inside(&dir, &target)?;
    if let Some(p) = target.parent() {
        tokio::fs::create_dir_all(p).await?;
    }
    if target.symlink_metadata().is_ok() {
        match q.conflict {
            Conflict::Skip => return Ok(Json(json!({"ok": true, "skipped": true}))),
            Conflict::Rename => target = fsx::unique_path(&target),
            Conflict::Overwrite => {
                if target.is_dir() {
                    return Err(ApiError::new(409, "exists", "Un dossier porte ce nom."));
                }
            }
        }
    }
    let tmp = target.with_file_name(format!(".lsn-{}.part", uuid::Uuid::new_v4()));
    let res: ApiResult<u64> = async {
        let mut f =
            tokio::io::BufWriter::with_capacity(256 * 1024, tokio::fs::File::create(&tmp).await?);
        let mut s = body.into_data_stream();
        let mut n = 0u64;
        while let Some(c) = s.next().await {
            let c = c.map_err(|e| ApiError::bad("body", e.to_string()))?;
            n += c.len() as u64;
            f.write_all(&c).await?;
        }
        f.flush().await?;
        Ok(n)
    }
    .await;
    match res {
        Ok(n) => {
            tokio::fs::rename(&tmp, &target).await?;
            Ok(Json(
                json!({"ok": true, "path": target.to_string_lossy(), "size": n}),
            ))
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            Err(e)
        }
    }
}

#[derive(Deserialize)]
struct ThumbQuery {
    path: String,
    size: Option<String>,
}

async fn thumb(
    State(app): State<App>,
    _a: Admin,
    Query(q): Query<ThumbQuery>,
) -> ApiResult<Response> {
    let p = confine(&q.path, &roots_of(&app))?;
    let size = if q.size.as_deref() == Some("l") {
        crate::thumbs::SIZE_LARGE
    } else {
        crate::thumbs::SIZE_SMALL
    };
    let Some(t) = app.thumbs.get(&p, size).await else {
        return Ok((
            StatusCode::NOT_FOUND,
            [(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, max-age=600"),
            )],
            "",
        )
            .into_response());
    };
    let data = tokio::fs::read(&t).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "private, max-age=86400"),
        ],
        data,
    )
        .into_response())
}

#[derive(Deserialize)]
struct MediaQuery {
    destination: Option<String>,
    kind: Option<String>,
    year: Option<String>,
    month: Option<String>,
    offset: Option<i64>,
    limit: Option<i64>,
}

/// Received photos/videos (from the reception history), grouped by date taken.
async fn media(
    State(app): State<App>,
    _a: Admin,
    Query(q): Query<MediaQuery>,
) -> ApiResult<Json<Value>> {
    let limit = q.limit.unwrap_or(120).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let dest = q.destination.filter(|s| !s.is_empty());
    let kind = match q.kind.as_deref() {
        Some("image") => "image/%",
        Some("video") => "video/%",
        _ => "",
    }
    .to_string();
    let ym = match (
        q.year.filter(|y| !y.is_empty()),
        q.month.filter(|m| !m.is_empty()),
    ) {
        (Some(y), Some(m)) => Some(format!("{y}-{m:0>2}")),
        (Some(y), None) => Some(y),
        _ => None,
    };
    let (items, total, groups) = app.db.with(move |c| {
        let where_ = "WHERE (mime LIKE 'image/%' OR mime LIKE 'video/%') AND (?1 IS NULL OR destination_id=?1)
                      AND (?2 = '' OR mime LIKE ?2) AND (?3 IS NULL OR COALESCE(taken_at, received_at) LIKE ?3 || '%')";
        let total: i64 = c.query_row(&format!("SELECT COUNT(*) FROM received_files {where_}"), params![dest, kind, ym], |r| r.get(0))?;
        let mut st = c.prepare(&format!(
            "SELECT id, path, size, mime, received_at, taken_at, sender_alias, destination_id FROM received_files {where_}
             ORDER BY COALESCE(taken_at, received_at) DESC LIMIT ?4 OFFSET ?5"
        ))?;
        let items = st
            .query_map(params![dest, kind, ym, limit, offset], |r| {
                let path: String = r.get(1)?;
                Ok(json!({"id": r.get::<_, i64>(0)?, "path": path, "name": Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()),
                    "size": r.get::<_, i64>(2)?, "mime": r.get::<_, Option<String>>(3)?, "received_at": r.get::<_, String>(4)?,
                    "taken_at": r.get::<_, Option<String>>(5)?, "sender": r.get::<_, Option<String>>(6)?, "destination_id": r.get::<_, String>(7)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st = c.prepare(
            "SELECT substr(COALESCE(taken_at, received_at),1,7) ym, COUNT(*) FROM received_files WHERE (mime LIKE 'image/%' OR mime LIKE 'video/%') AND (?1 IS NULL OR destination_id=?1) GROUP BY ym ORDER BY ym DESC",
        )?;
        let groups = st
            .query_map(params![dest], |r| Ok(json!({"month": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((items, total, groups))
    })?;
    // Drop entries whose file no longer exists at that path (moved outside the app).
    let items: Vec<Value> = items
        .into_iter()
        .map(|mut i| {
            let exists = i["path"].as_str().is_some_and(|p| Path::new(p).exists());
            i["exists"] = json!(exists);
            i
        })
        .collect();
    Ok(Json(
        json!({"items": items, "total": total, "months": groups}),
    ))
}

/// Album candidates: sub-folders of the destinations (albums are real folders).
async fn media_folders(State(app): State<App>, _a: Admin) -> ApiResult<Json<Value>> {
    let dests = crate::destinations::list(&app.db)?;
    let v = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for d in dests {
            let mut subs = Vec::new();
            for e in std::fs::read_dir(&d.path).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if e.path().is_dir() && !n.starts_with(['.', '@', '#']) {
                    subs.push(json!({"name": n, "path": e.path().to_string_lossy()}));
                }
            }
            subs.sort_by(|a, b| {
                natord(
                    a["name"].as_str().unwrap_or(""),
                    b["name"].as_str().unwrap_or(""),
                )
            });
            out.push(
                json!({"destination_id": d.id, "alias": d.alias, "path": d.path, "albums": subs}),
            );
        }
        json!(out)
    })
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-5000", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=2000-", 1000), None);
        assert_eq!(parse_range("bytes=0-1,5-6", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
    }

    #[test]
    fn natural_order() {
        use std::cmp::Ordering::*;
        assert_eq!(natord("IMG_2.jpg", "IMG_10.jpg"), Less);
        assert_eq!(natord("a", "B"), Less);
        assert_eq!(natord("file010", "file10"), Equal);
    }
}
