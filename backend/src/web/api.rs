//! JSON API: setup, authentication, dashboard, destinations, transfers,
//! devices, settings, diagnostics and live events.

use super::auth::{self, Admin};
use super::{ApiError, ApiResult};
use crate::config::{self, Settings};
use crate::destinations::{self, DestinationConfig, NewDestination};
use crate::devices::{self, Trust};
use crate::net::ConnInfo;
use crate::state::App;
use crate::transfers::Decision;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use futures_util::Stream;
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::path::PathBuf;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/auth/state", get(auth_state))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/code", post(change_code))
        .route("/setup/info", get(setup_info))
        .route("/setup", post(setup))
        .route("/events", get(events))
        .route("/dashboard", get(dashboard))
        .route("/stats", get(stats))
        .route(
            "/destinations",
            get(list_destinations).post(create_destination),
        )
        .route(
            "/destinations/{id}",
            put(update_destination).delete(delete_destination),
        )
        .route("/destinations/{id}/toggle", post(toggle_destination))
        .route("/destinations/{id}/duplicate", post(duplicate_destination))
        .route("/destinations/{id}/test", post(test_destination))
        .route(
            "/destinations/{id}/regenerate",
            post(regenerate_destination),
        )
        .route("/transfers", get(list_transfers).delete(clear_transfers))
        .route("/transfers/live", get(live_transfers))
        .route("/transfers/{id}", get(transfer_detail))
        .route("/transfers/{id}/accept", post(accept_transfer))
        .route("/transfers/{id}/reject", post(reject_transfer))
        .route("/transfers/{id}/cancel", post(cancel_transfer))
        .route("/devices", get(list_devices))
        .route("/devices/nearby", get(nearby_devices))
        .route("/devices/{fp}", put(update_device).delete(delete_device))
        .route("/settings", get(get_settings).put(put_settings))
        .route("/settings/export", get(export_settings))
        .route("/settings/import", post(import_settings))
        .route("/backups", get(list_backups).post(create_backup))
        .route("/thumbs/clear", post(clear_thumbs))
        .route("/diagnostics", get(diagnostics))
        .route("/diagnostics/logs", get(logs_tail))
        .route("/diagnostics/export", get(export_diagnostics))
}

fn client_ip(conn: &ConnInfo) -> String {
    conn.remote.ip().to_canonical().to_string()
}

// ------------------------------------------------------------------ auth

fn user_count(app: &App) -> i64 {
    app.db
        .with(|c| Ok(c.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?))
        .unwrap_or(0)
}

async fn auth_state(State(app): State<App>, headers: HeaderMap) -> Json<Value> {
    let s = app.settings.read().clone();
    let setup_required = user_count(&app) == 0;
    let mut parts = axum::http::Request::builder()
        .body(())
        .unwrap()
        .into_parts()
        .0;
    parts.headers = headers;
    let admin =
        <Admin as axum::extract::FromRequestParts<App>>::from_request_parts(&mut parts, &app)
            .await
            .ok();
    Json(json!({
        "setup_required": setup_required,
        "authenticated": admin.is_some(),
        "code_set": auth::code_is_set(&app.db),
        "csrf": admin.as_ref().map(|a| a.csrf.clone()),
        "language": s.language,
        "theme": s.theme,
        "version": config::VERSION,
        "demo": app.demo,
    }))
}

#[derive(Deserialize)]
struct LoginBody {
    code: Option<String>,
    /// First sign-in after an update from a version with a password: the old
    /// password, replaced by `new_code`.
    password: Option<String>,
    new_code: Option<String>,
}

/// The single administrator: (id, hash).
fn admin_row(app: &App) -> ApiResult<Option<(i64, String)>> {
    app.db
        .with(|c| {
            use rusqlite::OptionalExtension;
            Ok(c.query_row(
                "SELECT id, password_hash FROM users ORDER BY id LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
        })
        .map_err(ApiError::internal)
}

/// Throttled verification of the code (or old password) of the administrator.
async fn verify_admin(app: &App, ip: std::net::IpAddr, secret: String) -> ApiResult<i64> {
    let Some((id, hash)) = admin_row(app)? else {
        return Err(ApiError::new(
            409,
            "setup_required",
            "Configuration requise.",
        ));
    };
    app.auth.begin(ip).map_err(|wait| {
        ApiError::new(
            429,
            "locked",
            format!(
                "Trop de tentatives. Réessayez dans {} s.",
                wait.as_secs() + 1
            ),
        )
    })?;
    let ok = tokio::task::spawn_blocking(move || auth::verify_password(&secret, &hash))
        .await
        .map_err(ApiError::internal)?;
    if !ok {
        app.events.problem(
            "warn",
            format!("Échec de connexion à l'interface depuis {ip}"),
        );
        return Err(ApiError::new(401, "bad_credentials", "Code incorrect."));
    }
    app.auth.success(ip);
    Ok(id)
}

/// Store a new code and close every session.
fn store_code(app: &App, uid: i64, code: &str) -> ApiResult<()> {
    let h = auth::hash_password(code)?;
    app.db.with(move |c| {
        let tx = c.transaction()?;
        tx.execute(
            "UPDATE users SET password_hash=?2 WHERE id=?1",
            params![uid, h],
        )?;
        tx.execute("DELETE FROM web_sessions", [])?;
        tx.execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES('admin_code','1')",
            [],
        )?;
        tx.commit()?;
        Ok(())
    })?;
    Ok(())
}

async fn login(
    State(app): State<App>,
    Extension(conn): Extension<ConnInfo>,
    headers: HeaderMap,
    Json(b): Json<LoginBody>,
) -> ApiResult<Response> {
    let ip = conn.remote.ip().to_canonical();
    let uid = if auth::code_is_set(&app.db) {
        let code = b.code.unwrap_or_default();
        auth::validate_code(&code)?;
        verify_admin(&app, ip, code).await?
    } else {
        let code = b.new_code.unwrap_or_default();
        auth::validate_code(&code)?;
        let uid = verify_admin(&app, ip, b.password.unwrap_or_default()).await?;
        store_code(&app, uid, &code)?;
        uid
    };
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let (token, csrf) = auth::create_session(&app, uid, &ip.to_string(), ua)?;
    let max_age = app.settings.read().session_hours as i64 * 3600;
    let cookie = auth::set_cookie(&token, conn.tls, max_age);
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(json!({"ok": true, "csrf": csrf})),
    )
        .into_response())
}

async fn logout(
    State(app): State<App>,
    _admin: Admin,
    Extension(conn): Extension<ConnInfo>,
    headers: HeaderMap,
) -> Response {
    let mut parts = axum::http::Request::builder()
        .body(())
        .unwrap()
        .into_parts()
        .0;
    parts.headers = headers;
    if let Some(t) = auth::cookie_value(&parts) {
        auth::destroy_session(&app, &t);
    }
    (
        [(header::SET_COOKIE, auth::set_cookie("", conn.tls, 0))],
        Json(json!({"ok": true})),
    )
        .into_response()
}

#[derive(Deserialize)]
struct CodeBody {
    current: String,
    new: String,
}

async fn change_code(
    State(app): State<App>,
    _admin: Admin,
    Extension(conn): Extension<ConnInfo>,
    Json(b): Json<CodeBody>,
) -> ApiResult<Json<Value>> {
    auth::validate_code(&b.new)?;
    let ip = conn.remote.ip().to_canonical();
    let uid = verify_admin(&app, ip, b.current).await.map_err(|e| {
        // 401 would close the session in the interface
        if e.status == 401 {
            ApiError::new(403, "bad_credentials", "Code actuel incorrect.")
        } else {
            e
        }
    })?;
    store_code(&app, uid, &b.new)?;
    Ok(Json(json!({"ok": true, "relogin": true})))
}

// ------------------------------------------------------------------ setup

async fn setup_info(State(app): State<App>) -> ApiResult<Json<Value>> {
    if user_count(&app) > 0 {
        return Err(ApiError::new(409, "already_setup", "Déjà configuré."));
    }
    Ok(Json(json!({
        "volumes": app.system.volumes(),
        "default_folder": app.system.default_receive_folder(),
        "system": app.system,
        "settings": app.settings.read().public(),
    })))
}

#[derive(Deserialize)]
struct SetupBody {
    code: String,
    device_name: String,
    receive_folder: String,
    destination_alias: Option<String>,
    web_port: Option<u16>,
    auto_accept: bool,
    pin: Option<String>,
    update_channel: Option<config::UpdateChannel>,
    update_mode: Option<config::UpdateMode>,
    language: Option<String>,
}

async fn setup(
    State(app): State<App>,
    Extension(conn): Extension<ConnInfo>,
    headers: HeaderMap,
    Json(b): Json<SetupBody>,
) -> ApiResult<Response> {
    if user_count(&app) > 0 {
        return Err(ApiError::new(409, "already_setup", "Déjà configuré."));
    }
    auth::validate_code(&b.code)?;
    let mut s = app.settings.read().clone();
    s.device_name = b.device_name.clone();
    if let Some(p) = b.web_port {
        s.web_port = p;
    }
    if let Some(c) = b.update_channel {
        s.update_channel = c;
    }
    if let Some(m) = b.update_mode {
        s.update_mode = m;
    }
    if let Some(l) = b.language {
        s.language = l;
    }
    s.validate()
        .map_err(|e| ApiError::bad("settings", format!("Paramètre invalide : {e}")))?;

    // Reception folder: must be inside a detected volume.
    let roots: Vec<String> = app.system.volumes().into_iter().map(|v| v.path).collect();
    let folder = crate::fsx::confine(b.receive_folder.trim(), &roots)?;
    std::fs::create_dir_all(&folder)?;
    let mut cfg = DestinationConfig {
        accept_mode: if b.auto_accept {
            destinations::AcceptMode::Auto
        } else {
            destinations::AcceptMode::Manual
        },
        ..Default::default()
    };
    cfg.pin = b.pin.unwrap_or_default();
    cfg.validate()
        .map_err(|_| ApiError::bad("pin", "Code PIN invalide (lettres et chiffres uniquement)."))?;

    let hash = auth::hash_password(&b.code)?;
    let uid: i64 = app.db.with(move |c| {
        let tx = c.transaction()?;
        tx.execute(
            "INSERT INTO users(username,password_hash,created_at) VALUES('admin',?1,?2)",
            params![hash, crate::db::now_iso()],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES('admin_code','1')",
            [],
        )?;
        tx.commit()?;
        Ok(id)
    })?;
    let alias = b
        .destination_alias
        .filter(|a| !a.trim().is_empty())
        .unwrap_or_else(|| format!("{} - LocalSend", s.device_name));
    if destinations::list(&app.db)?.is_empty() {
        let port = destinations::next_free_port(
            &app.db,
            config::DEFAULT_FIRST_TRANSFER_PORT,
            &[s.web_port],
        )?;
        destinations::create(
            &app.db,
            NewDestination {
                alias: destinations::validate_alias(&alias)?,
                path: folder.to_string_lossy().to_string(),
                enabled: true,
                port,
                config: cfg,
            },
        )?;
    }
    s.setup_complete = true;
    let port_changed = s.web_port != app.settings.read().web_port;
    app.save_settings(s)?;
    app.runtime.sync(&app).await;
    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let (token, csrf) = auth::create_session(&app, uid, &client_ip(&conn), ua)?;
    tracing::info!("initial setup completed");
    let cookie = auth::set_cookie(
        &token,
        conn.tls,
        app.settings.read().session_hours as i64 * 3600,
    );
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(json!({"ok": true, "csrf": csrf, "restart_required": port_changed})),
    )
        .into_response())
}

// ------------------------------------------------------------------ events

async fn events(
    State(app): State<App>,
    _admin: Admin,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = app.events.subscribe();
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let e = Event::default().event(ev.kind).data(ev.data.to_string());
                    return Some((Ok(e), rx));
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

// ------------------------------------------------------------------ dashboard

async fn dashboard(State(app): State<App>, _admin: Admin) -> ApiResult<Json<Value>> {
    let dests = destinations::list(&app.db)?;
    let statuses = app.runtime.statuses();
    let (files, bytes, transfers_total): (i64, i64, i64) = app.db.with(|c| {
        let (f, b) = c.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size),0) FROM received_files",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let t = c.query_row("SELECT COUNT(*) FROM transfers", [], |r| r.get(0))?;
        Ok((f, b, t))
    })?;
    let recent: Vec<Value> = app.db.with(|c| {
        let mut st = c.prepare(
            "SELECT id,destination_alias,sender_alias,status,file_count,total_size,received_bytes,created_at,error FROM transfers ORDER BY created_at DESC LIMIT 8",
        )?;
        let v = st
            .query_map([], |r| {
                Ok(json!({"id": r.get::<_, String>(0)?, "destination_alias": r.get::<_, String>(1)?, "sender_alias": r.get::<_, String>(2)?,
                    "status": r.get::<_, String>(3)?, "file_count": r.get::<_, i64>(4)?, "total_size": r.get::<_, i64>(5)?,
                    "received_bytes": r.get::<_, i64>(6)?, "created_at": r.get::<_, String>(7)?, "error": r.get::<_, Option<String>>(8)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    })?;
    let mut problems: Vec<String> = Vec::new();
    for d in &dests {
        if d.enabled {
            if let Some(e) = statuses.get(&d.id).and_then(|s| s.error.clone()) {
                problems.push(format!("{} : {e}", d.alias));
            }
            if !std::path::Path::new(&d.path).is_dir() {
                problems.push(format!("{} : dossier introuvable ({})", d.alias, d.path));
            }
        }
    }
    let disc = app.runtime.discovery.lock().clone();
    if let Some(e) = &disc.error {
        problems.push(e.clone());
    }
    let upd = app.updates.snapshot();
    Ok(Json(json!({
        "service": {"running": true, "uptime_secs": app.started.elapsed().as_secs(), "maintenance": app.in_maintenance(), "demo": app.demo},
        "version": config::VERSION,
        "destinations_total": dests.len(),
        "destinations_active": dests.iter().filter(|d| d.enabled && statuses.get(&d.id).is_some_and(|s| s.running)).count(),
        "transfers_active": app.transfers.active_count(),
        "transfers_pending": app.transfers.pending_count(),
        "transfers_total": transfers_total,
        "speed": app.transfers.total_speed(),
        "files_received": files,
        "bytes_received": bytes,
        "volumes": app.system.volumes(),
        "recent": recent,
        "discovery": disc,
        "problems": problems,
        "update": {"available": upd.available.as_ref().filter(|a| a.compatible).map(|a| a.version.clone()), "last_check": upd.last_check},
    })))
}

#[derive(Deserialize)]
struct StatsQuery {
    period: Option<String>,
    from: Option<String>,
    to: Option<String>,
    destination: Option<String>,
}

async fn stats(
    State(app): State<App>,
    _admin: Admin,
    Query(q): Query<StatsQuery>,
) -> ApiResult<Json<Value>> {
    let now = chrono::Utc::now();
    let (from, to, bucket) = match q.period.as_deref().unwrap_or("week") {
        "day" => (now - chrono::Duration::hours(24), now, "hour"),
        "month" => (now - chrono::Duration::days(30), now, "day"),
        "year" => (now - chrono::Duration::days(365), now, "month"),
        "custom" => {
            let f = q
                .from
                .as_deref()
                .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .ok_or_else(|| ApiError::bad("from", "Date de début invalide"))?;
            let t =
                q.to.as_deref()
                    .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                    .ok_or_else(|| ApiError::bad("to", "Date de fin invalide"))?;
            let f = f.and_hms_opt(0, 0, 0).unwrap().and_utc();
            let t = t.and_hms_opt(23, 59, 59).unwrap().and_utc();
            let days = (t - f).num_days();
            (
                f,
                t,
                if days <= 2 {
                    "hour"
                } else if days <= 120 {
                    "day"
                } else {
                    "month"
                },
            )
        }
        _ => (now - chrono::Duration::days(7), now, "day"),
    };
    let fmt = match bucket {
        "hour" => "%Y-%m-%dT%H:00",
        "month" => "%Y-%m",
        _ => "%Y-%m-%d",
    };
    let from_s = from.to_rfc3339();
    let to_s = to.to_rfc3339();
    let dest = q.destination.clone().filter(|d| !d.is_empty());
    let (series, by_dest, by_type, totals) = app.db.with(move |c| {
        let mut st = c.prepare(&format!(
            "SELECT strftime('{fmt}', received_at) AS b, COUNT(*), COALESCE(SUM(size),0) FROM received_files
             WHERE received_at >= ?1 AND received_at <= ?2 AND (?3 IS NULL OR destination_id = ?3) GROUP BY b ORDER BY b"
        ))?;
        let series = st
            .query_map(params![from_s, to_s, dest], |r| Ok(json!({"bucket": r.get::<_, String>(0)?, "files": r.get::<_, i64>(1)?, "bytes": r.get::<_, i64>(2)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st = c.prepare(
            "SELECT r.destination_id, COALESCE(d.alias, '?'), COUNT(*), COALESCE(SUM(r.size),0) FROM received_files r LEFT JOIN destinations d ON d.id=r.destination_id
             WHERE r.received_at >= ?1 AND r.received_at <= ?2 AND (?3 IS NULL OR r.destination_id = ?3) GROUP BY r.destination_id",
        )?;
        let by_dest = st
            .query_map(params![from_s, to_s, dest], |r| {
                Ok(json!({"destination_id": r.get::<_, String>(0)?, "alias": r.get::<_, String>(1)?, "files": r.get::<_, i64>(2)?, "bytes": r.get::<_, i64>(3)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st = c.prepare(
            "SELECT CASE WHEN mime LIKE 'image/%' THEN 'image' WHEN mime LIKE 'video/%' THEN 'video' WHEN mime LIKE 'audio/%' THEN 'audio' ELSE 'other' END t,
             COUNT(*), COALESCE(SUM(size),0) FROM received_files WHERE received_at >= ?1 AND received_at <= ?2 AND (?3 IS NULL OR destination_id = ?3) GROUP BY t",
        )?;
        let by_type = st
            .query_map(params![from_s, to_s, dest], |r| Ok(json!({"type": r.get::<_, String>(0)?, "files": r.get::<_, i64>(1)?, "bytes": r.get::<_, i64>(2)?})))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let totals: (i64, i64, i64) = c.query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN status IN ('completed','partial') THEN 1 ELSE 0 END),0), COALESCE(SUM(CASE WHEN status IN ('failed','cancelled','rejected') THEN 1 ELSE 0 END),0)
             FROM transfers WHERE created_at >= ?1 AND created_at <= ?2 AND (?3 IS NULL OR destination_id = ?3)",
            params![from_s, to_s, dest],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok((series, by_dest, by_type, totals))
    })?;
    Ok(Json(json!({
        "from": from.to_rfc3339(), "to": to.to_rfc3339(), "bucket": bucket,
        "series": series, "by_destination": by_dest, "by_type": by_type,
        "transfers": {"total": totals.0, "ok": totals.1, "failed": totals.2},
    })))
}

// ------------------------------------------------------------------ destinations

fn destination_json(app: &App, d: &destinations::Destination) -> Value {
    let st = app
        .runtime
        .statuses()
        .get(&d.id)
        .cloned()
        .unwrap_or_default();
    let stats = destinations::stats(&app.db, &d.id).unwrap_or_default();
    let mut v = serde_json::to_value(d).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.insert("status".into(), json!(st));
        o.insert("stats".into(), json!(stats));
        o.insert(
            "folder_exists".into(),
            json!(std::path::Path::new(&d.path).is_dir()),
        );
        if let Some(cfg) = o.get_mut("config").and_then(|c| c.as_object_mut()) {
            let has_pin = cfg
                .get("pin")
                .and_then(|p| p.as_str())
                .is_some_and(|p| !p.is_empty());
            cfg.insert("has_pin".into(), json!(has_pin));
        }
    }
    v
}

async fn list_destinations(State(app): State<App>, _admin: Admin) -> ApiResult<Json<Value>> {
    let list: Vec<Value> = destinations::list(&app.db)?
        .iter()
        .map(|d| destination_json(&app, d))
        .collect();
    Ok(Json(json!(list)))
}

#[derive(Deserialize)]
struct DestBody {
    alias: String,
    path: String,
    #[serde(default = "yes")]
    enabled: bool,
    port: Option<u16>,
    #[serde(default)]
    config: DestinationConfig,
    #[serde(default)]
    create_folder: bool,
}

fn yes() -> bool {
    true
}

fn validate_dest(
    app: &App,
    b: &mut DestBody,
    exclude: Option<&str>,
) -> ApiResult<(String, PathBuf, u16)> {
    let alias = destinations::validate_alias(&b.alias)
        .map_err(|_| ApiError::bad("alias", "Nom affiché invalide."))?;
    b.config
        .validate()
        .map_err(|_| ApiError::bad("pin", "Code PIN invalide (lettres et chiffres, 32 max)."))?;
    let path = crate::fsx::confine(b.path.trim(), &app.allowed_roots())?;
    if b.create_folder && !path.exists() {
        std::fs::create_dir_all(&path)?;
    }
    if !path.is_dir() {
        return Err(ApiError::bad("path", "Le dossier n'existe pas."));
    }
    let web_port = app.settings.read().web_port;
    let existing = destinations::list(&app.db)?;
    let port = match b.port {
        Some(p) => p,
        None => match exclude.and_then(|id| existing.iter().find(|d| d.id == id)) {
            Some(d) => d.port,
            None => destinations::next_free_port(
                &app.db,
                config::DEFAULT_FIRST_TRANSFER_PORT,
                &[web_port],
            )?,
        },
    };
    if port < 1024 || port == web_port {
        return Err(ApiError::bad(
            "port",
            "Port invalide (≥ 1024 et différent du port de l'interface).",
        ));
    }
    if existing
        .iter()
        .any(|d| d.port == port && Some(d.id.as_str()) != exclude)
    {
        return Err(ApiError::bad(
            "port",
            "Ce port est déjà utilisé par une autre destination.",
        ));
    }
    Ok((alias, path, port))
}

async fn create_destination(
    State(app): State<App>,
    _admin: Admin,
    Json(mut b): Json<DestBody>,
) -> ApiResult<Json<Value>> {
    let (alias, path, port) = validate_dest(&app, &mut b, None)?;
    let d = destinations::create(
        &app.db,
        NewDestination {
            alias,
            path: path.to_string_lossy().to_string(),
            enabled: b.enabled,
            port,
            config: b.config,
        },
    )?;
    app.runtime.sync(&app).await;
    tracing::info!("destination created: {} -> {}", d.alias, d.path);
    Ok(Json(destination_json(&app, &d)))
}

async fn update_destination(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
    Json(mut b): Json<DestBody>,
) -> ApiResult<Json<Value>> {
    let current = destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    let (alias, path, port) = validate_dest(&app, &mut b, Some(&id))?;
    // An empty PIN in the form with has_pin keeps the existing PIN unless cleared explicitly.
    let mut cfg = b.config;
    if cfg.pin == "********" {
        cfg.pin = current.config.pin.clone();
    }
    destinations::update(
        &app.db,
        &id,
        &alias,
        &path.to_string_lossy(),
        b.enabled,
        port,
        &cfg,
    )?;
    app.runtime.sync(&app).await;
    let d = destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    Ok(Json(destination_json(&app, &d)))
}

async fn delete_destination(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    destinations::delete(&app.db, &id)?;
    app.runtime.sync(&app).await;
    Ok(Json(json!({"ok": true, "files_kept": true})))
}

#[derive(Deserialize)]
struct ToggleBody {
    enabled: bool,
}

async fn toggle_destination(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
    Json(b): Json<ToggleBody>,
) -> ApiResult<Json<Value>> {
    destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    destinations::set_enabled(&app.db, &id, b.enabled)?;
    app.runtime.sync(&app).await;
    let d = destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    Ok(Json(destination_json(&app, &d)))
}

async fn duplicate_destination(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let d = destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    let web_port = app.settings.read().web_port;
    let port =
        destinations::next_free_port(&app.db, config::DEFAULT_FIRST_TRANSFER_PORT, &[web_port])?;
    let alias: String = format!("{} (copie)", d.alias).chars().take(64).collect();
    let n = destinations::create(
        &app.db,
        NewDestination {
            alias,
            path: d.path.clone(),
            enabled: false,
            port,
            config: d.config.clone(),
        },
    )?;
    app.runtime.sync(&app).await;
    Ok(Json(destination_json(&app, &n)))
}

async fn regenerate_destination(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    destinations::regenerate_identity(&app.db, &id)?;
    app.runtime.sync(&app).await;
    let d = destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    Ok(Json(destination_json(&app, &d)))
}

async fn test_destination(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let d = destinations::get(&app.db, &id)?.ok_or_else(ApiError::not_found)?;
    let path = PathBuf::from(&d.path);
    let exists = path.is_dir();
    let mut writable = false;
    let mut error = None;
    if exists {
        let probe = path.join(format!(".lsn-probe-{}.part", uuid::Uuid::new_v4()));
        match std::fs::write(&probe, b"probe") {
            Ok(()) => {
                writable = true;
                let _ = std::fs::remove_file(&probe);
            }
            Err(e) => error = Some(ApiError::from(e).message),
        }
    } else {
        error = Some("Dossier introuvable".into());
    }
    let st = app.runtime.statuses().get(&id).cloned().unwrap_or_default();
    Ok(Json(json!({
        "exists": exists, "writable": writable, "error": error,
        "free_space": fs4::available_space(&path).ok(),
        "listening": st.running, "listen_error": st.error, "port": d.port,
        "inside_allowed_roots": crate::fsx::confine(&d.path, &app.allowed_roots()).is_ok(),
    })))
}

// ------------------------------------------------------------------ transfers

#[derive(Deserialize)]
struct TransfersQuery {
    status: Option<String>,
    destination: Option<String>,
    q: Option<String>,
    offset: Option<i64>,
    limit: Option<i64>,
}

async fn list_transfers(
    State(app): State<App>,
    _admin: Admin,
    Query(q): Query<TransfersQuery>,
) -> ApiResult<Json<Value>> {
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let offset = q.offset.unwrap_or(0).max(0);
    let status = q.status.filter(|s| !s.is_empty());
    let dest = q.destination.filter(|s| !s.is_empty());
    let search =
        q.q.filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.replace(['%', '_'], "")));
    let (items, total) = app.db.with(move |c| {
        let where_ = "WHERE (?1 IS NULL OR status=?1 OR (?1='finished' AND status IN ('completed','partial')) OR (?1='problem' AND status IN ('failed','cancelled','rejected')))
                      AND (?2 IS NULL OR destination_id=?2)
                      AND (?3 IS NULL OR sender_alias LIKE ?3 OR id IN (SELECT transfer_id FROM transfer_files WHERE file_name LIKE ?3))";
        let total: i64 = c.query_row(&format!("SELECT COUNT(*) FROM transfers {where_}"), params![status, dest, search], |r| r.get(0))?;
        let mut st = c.prepare(&format!(
            "SELECT id,destination_id,destination_alias,sender_fingerprint,sender_alias,sender_ip,sender_model,status,file_count,total_size,received_bytes,created_at,finished_at,error,
             (SELECT GROUP_CONCAT(file_name, '\u{1}') FROM (SELECT file_name FROM transfer_files WHERE transfer_id=transfers.id LIMIT 5))
             FROM transfers {where_} ORDER BY created_at DESC LIMIT ?4 OFFSET ?5"
        ))?;
        let items = st
            .query_map(params![status, dest, search, limit, offset], |r| {
                let names: Option<String> = r.get(14)?;
                Ok(json!({
                    "id": r.get::<_, String>(0)?, "destination_id": r.get::<_, String>(1)?, "destination_alias": r.get::<_, String>(2)?,
                    "sender_fingerprint": r.get::<_, Option<String>>(3)?, "sender_alias": r.get::<_, String>(4)?, "sender_ip": r.get::<_, String>(5)?,
                    "sender_model": r.get::<_, Option<String>>(6)?, "status": r.get::<_, String>(7)?, "file_count": r.get::<_, i64>(8)?,
                    "total_size": r.get::<_, i64>(9)?, "received_bytes": r.get::<_, i64>(10)?, "created_at": r.get::<_, String>(11)?,
                    "finished_at": r.get::<_, Option<String>>(12)?, "error": r.get::<_, Option<String>>(13)?,
                    "file_names": names.map(|n| n.split('\u{1}').map(str::to_string).collect::<Vec<_>>()).unwrap_or_default(),
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((items, total))
    })?;
    Ok(Json(json!({"items": items, "total": total})))
}

async fn live_transfers(State(app): State<App>, _admin: Admin) -> Json<Value> {
    Json(
        json!({"active": app.transfers.active_snapshots(), "pending": app.transfers.pending_snapshots()}),
    )
}

async fn transfer_detail(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let files = app.db.with(move |c| {
        let mut st = c.prepare("SELECT file_id,file_name,size,mime,status,final_path,error FROM transfer_files WHERE transfer_id=?1 ORDER BY id LIMIT 5000")?;
        let v = st
            .query_map([id], |r| {
                Ok(json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)?, "mime": r.get::<_, Option<String>>(3)?,
                    "status": r.get::<_, String>(4)?, "final_path": r.get::<_, Option<String>>(5)?, "error": r.get::<_, Option<String>>(6)?}))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    })?;
    Ok(Json(json!({"files": files})))
}

#[derive(Deserialize, Default)]
struct AcceptBody {
    files: Option<Vec<String>>,
    duplicates: Option<config::DuplicateStrategy>,
}

async fn accept_transfer(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
    body: Option<Json<AcceptBody>>,
) -> ApiResult<Json<Value>> {
    let b = body.map(|b| b.0).unwrap_or_default();
    if !app.transfers.decide(
        &id,
        Decision::Accept {
            files: b.files,
            duplicates: b.duplicates,
        },
    ) {
        return Err(ApiError::new(
            410,
            "expired",
            "Cette demande n'est plus en attente.",
        ));
    }
    Ok(Json(json!({"ok": true})))
}

async fn reject_transfer(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if !app.transfers.decide(&id, Decision::Reject) {
        return Err(ApiError::new(
            410,
            "expired",
            "Cette demande n'est plus en attente.",
        ));
    }
    Ok(Json(json!({"ok": true})))
}

async fn cancel_transfer(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if crate::transfers::cancel_by_admin(&app, &id) {
        Ok(Json(json!({"ok": true})))
    } else {
        Err(ApiError::not_found())
    }
}

#[derive(Deserialize)]
struct ClearQuery {
    older_than_days: Option<i64>,
}

async fn clear_transfers(
    State(app): State<App>,
    _admin: Admin,
    Query(q): Query<ClearQuery>,
) -> ApiResult<Json<Value>> {
    let days = q.older_than_days.unwrap_or(0).max(0);
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
    let n = app.db.with(move |c| {
        Ok(c.execute(
            "DELETE FROM transfers WHERE created_at < ?1 AND status NOT IN ('receiving','pending')",
            [cutoff],
        )?)
    })?;
    Ok(Json(json!({"deleted": n})))
}

// ------------------------------------------------------------------ devices

async fn list_devices(State(app): State<App>, _admin: Admin) -> ApiResult<Json<Value>> {
    Ok(Json(json!(devices::list(&app.db)?)))
}

async fn nearby_devices(State(app): State<App>, _admin: Admin) -> Json<Value> {
    Json(json!(app.runtime.nearby()))
}

#[derive(Deserialize)]
struct DeviceBody {
    trust: Trust,
    allowed_destinations: Option<Vec<String>>,
    note: Option<String>,
}

async fn update_device(
    State(app): State<App>,
    _admin: Admin,
    Path(fp): Path<String>,
    Json(b): Json<DeviceBody>,
) -> ApiResult<Json<Value>> {
    let note = b.note.map(|n| n.chars().take(200).collect::<String>());
    if !devices::update(&app.db, &fp, b.trust, b.allowed_destinations, note)? {
        return Err(ApiError::not_found());
    }
    Ok(Json(json!(devices::get(&app.db, &fp)?)))
}

async fn delete_device(
    State(app): State<App>,
    _admin: Admin,
    Path(fp): Path<String>,
) -> ApiResult<Json<Value>> {
    devices::delete(&app.db, &fp)?;
    Ok(Json(json!({"ok": true})))
}

// ------------------------------------------------------------------ settings

async fn get_settings(State(app): State<App>, _admin: Admin) -> Json<Value> {
    Json(json!({
        "settings": app.settings.read().public(),
        "detected_volumes": app.system.volumes(),
        "effective_roots": app.allowed_roots(),
        "defaults": {"repo": config::default_repo(), "multicast_group": config::DEFAULT_MULTICAST_GROUP, "discovery_port": config::DEFAULT_DISCOVERY_PORT},
    }))
}

async fn put_settings(
    State(app): State<App>,
    _admin: Admin,
    Json(v): Json<Value>,
) -> ApiResult<Json<Value>> {
    let old = app.settings.read().clone();
    let mut merged = serde_json::to_value(&old).map_err(ApiError::internal)?;
    if let (Some(m), Some(i)) = (merged.as_object_mut(), v.as_object()) {
        for (k, val) in i {
            if k == "setup_complete" || k == "github_token_set" {
                continue;
            }
            if k == "github_token"
                && val.as_str().is_some_and(|s| s.is_empty())
                && !v
                    .get("clear_github_token")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false)
            {
                continue; // keep existing token
            }
            m.insert(k.clone(), val.clone());
        }
    }
    let mut s: Settings =
        serde_json::from_value(merged).map_err(|e| ApiError::bad("settings", e.to_string()))?;
    s.validate()
        .map_err(|e| ApiError::bad("settings", format!("Paramètre invalide : {e}")))?;
    for r in &s.allowed_roots {
        if !std::path::Path::new(r).is_absolute() || crate::fsx::normalize_abs(r).is_err() {
            return Err(ApiError::bad(
                "allowed_roots",
                format!("Dossier invalide : {r}"),
            ));
        }
        let lower = r.to_ascii_lowercase();
        if r == "/"
            || lower.starts_with("/etc")
            || lower.starts_with("/usr")
            || lower.starts_with("/var")
            || lower.starts_with("/proc")
            || lower.starts_with("/sys")
            || lower.starts_with("/root")
            || lower.starts_with("/bin")
        {
            return Err(ApiError::bad(
                "allowed_roots",
                format!("Dossier système interdit : {r}"),
            ));
        }
    }
    let dest_ports: Vec<u16> = destinations::list(&app.db)?
        .iter()
        .map(|d| d.port)
        .collect();
    if dest_ports.contains(&s.web_port) {
        return Err(ApiError::bad(
            "web_port",
            "Ce port est utilisé par une destination.",
        ));
    }
    let restart_web = s.web_port != old.web_port || s.web_https != old.web_https;
    let restart_disc = s.multicast_group != old.multicast_group
        || s.discovery_port != old.discovery_port
        || s.announce_interval_secs != old.announce_interval_secs;
    let resync = s.protocol != old.protocol;
    app.save_settings(s)?;
    if resync {
        app.runtime.sync(&app).await;
    }
    if restart_disc || resync {
        app.runtime.restart_discovery(&app);
    }
    if restart_web {
        app.events.emit("service", json!({"restart_web": true}));
        crate::request_web_restart();
    }
    Ok(Json(
        json!({"ok": true, "settings": app.settings.read().public(), "web_restarting": restart_web}),
    ))
}

#[derive(Deserialize)]
struct ExportQuery {
    identities: Option<bool>,
}

async fn export_settings(
    State(app): State<App>,
    _admin: Admin,
    Query(q): Query<ExportQuery>,
) -> ApiResult<Response> {
    let e = crate::backup::export(&app, q.identities.unwrap_or(false))?;
    let body = serde_json::to_vec_pretty(&e).map_err(ApiError::internal)?;
    let name = format!(
        "localsendnas-config-{}.json",
        chrono::Local::now().format("%Y%m%d")
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        body,
    )
        .into_response())
}

async fn import_settings(
    State(app): State<App>,
    _admin: Admin,
    Json(f): Json<crate::backup::ExportFile>,
) -> ApiResult<Json<Value>> {
    let n = crate::backup::import(&app, f).map_err(|e| ApiError::bad("import", e.to_string()))?;
    app.runtime.sync(&app).await;
    app.runtime.restart_discovery(&app);
    Ok(Json(json!({"ok": true, "destinations": n})))
}

async fn list_backups(State(app): State<App>, _admin: Admin) -> Json<Value> {
    Json(json!(crate::backup::list(&app.paths.backups)))
}

async fn create_backup(State(app): State<App>, _admin: Admin) -> ApiResult<Json<Value>> {
    let p = crate::backup::create(&app, "manuelle")?;
    Ok(Json(
        json!({"ok": true, "name": p.file_name().map(|n| n.to_string_lossy().to_string())}),
    ))
}

async fn clear_thumbs(State(app): State<App>, _admin: Admin) -> ApiResult<Json<Value>> {
    app.thumbs.clear()?;
    Ok(Json(json!({"ok": true})))
}

// ------------------------------------------------------------------ diagnostics

pub fn diagnostics_value(app: &App) -> Value {
    let s = app.settings.read().clone();
    let dests = destinations::list(&app.db).unwrap_or_default();
    let statuses = app.runtime.statuses();
    let perms: Vec<Value> = dests
        .iter()
        .map(|d| {
            let p = std::path::Path::new(&d.path);
            let probe = p.join(format!(".lsn-probe-{}.part", uuid::Uuid::new_v4()));
            let writable = std::fs::write(&probe, b"x").is_ok();
            let _ = std::fs::remove_file(&probe);
            json!({
                "id": d.id, "alias": d.alias, "path": d.path, "enabled": d.enabled, "port": d.port,
                "fingerprint": d.fingerprint, "exists": p.is_dir(), "writable": writable,
                "listening": statuses.get(&d.id).map(|s| s.running).unwrap_or(false),
                "error": statuses.get(&d.id).and_then(|s| s.error.clone()),
                "mode": file_mode(p),
            })
        })
        .collect();
    json!({
        "version": config::VERSION,
        "build_arch": config::build_arch(),
        "system": app.system,
        "ips": crate::net::local_ipv4().iter().map(|i| i.to_string()).collect::<Vec<_>>(),
        "ports": {
            "web": s.web_port, "web_https": s.web_https,
            "discovery_udp": s.discovery_port, "multicast_group": s.multicast_group,
            "destinations": dests.iter().map(|d| d.port).collect::<Vec<_>>(),
        },
        "protocol": s.protocol,
        "multicast": *app.runtime.discovery.lock(),
        "web": *app.runtime.web_status.lock(),
        "destinations": perms,
        "memory": crate::system::memory(),
        "load": crate::system::cpu_load(),
        "volumes": app.system.volumes(),
        "data_dir": app.paths.data.to_string_lossy(),
        "data_free": fs4::available_space(&app.paths.data).ok(),
        "thumb_cache_bytes": app.thumbs.cache_size(),
        "ffmpeg": app.thumbs.ffmpeg().map(|p| p.to_string_lossy().to_string()),
        "db_schema": app.db.schema_version(),
        "uptime_secs": app.started.elapsed().as_secs(),
        "recent_errors": app.events.recent(),
        "nearby": app.runtime.nearby(),
        "update_key_embedded": !config::update_public_key().is_empty(),
        "update_repo": s.update_repo,
    })
}

fn file_mode(p: &std::path::Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let m = std::fs::metadata(p).ok()?;
        Some(format!(
            "{:o} uid={} gid={}",
            m.permissions().mode() & 0o7777,
            m.uid(),
            m.gid()
        ))
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(p).ok().map(|m| {
            if m.permissions().readonly() {
                "ro".into()
            } else {
                "rw".into()
            }
        })
    }
}

async fn diagnostics(State(app): State<App>, _admin: Admin) -> Json<Value> {
    let a = app.clone();
    Json(
        tokio::task::spawn_blocking(move || diagnostics_value(&a))
            .await
            .unwrap_or_default(),
    )
}

#[derive(Deserialize)]
struct LogsQuery {
    lines: Option<usize>,
}

async fn logs_tail(
    State(app): State<App>,
    _admin: Admin,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<Value>> {
    let n = q.lines.unwrap_or(300).clamp(10, 5000);
    let lines = crate::logging::tail(&app.paths.logs, n);
    Ok(Json(json!({"lines": lines})))
}

async fn export_diagnostics(State(app): State<App>, _admin: Admin) -> ApiResult<Response> {
    let a = app.clone();
    let bytes = tokio::task::spawn_blocking(move || crate::diagnostics::zip(&a))
        .await
        .map_err(ApiError::internal)??;
    let name = format!(
        "localsendnas-diagnostic-{}.zip",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}
