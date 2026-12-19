//! LocalSend HTTP API (protocol v2, plus the v1 legacy routes) served by each
//! destination on its own port with its own certificate.

use crate::config::PROTOCOL_VERSION;
use crate::destinations::Destination;
use crate::net::ConnInfo;
use crate::state::App;
use crate::transfers::{self, FileRequest, PrepareOutcome, ProtoError, SenderInfo};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerInfo {
    pub alias: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub device_model: Option<String>,
    #[serde(default)]
    pub device_type: Option<String>,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub download: Option<bool>,
    /// v2 discovery flag
    #[serde(default)]
    pub announce: Option<bool>,
    /// v1 discovery flag
    #[serde(default)]
    pub announcement: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileDto {
    id: String,
    file_name: String,
    size: u64,
    #[serde(default)]
    file_type: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    metadata: Option<FileMeta>,
}

#[derive(Debug, Deserialize)]
struct FileMeta {
    #[serde(default)]
    modified: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PrepareBody {
    info: PeerInfo,
    files: HashMap<String, FileDto>,
}

#[derive(Clone)]
pub struct DestCtx {
    pub app: App,
    pub dest_id: String,
}

impl DestCtx {
    fn dest(&self) -> Result<Arc<Destination>, ProtoError> {
        self.app
            .runtime
            .destination(&self.dest_id)
            .ok_or_else(|| ProtoError::new(404, "Not found"))
    }
}

impl IntoResponse for ProtoError {
    fn into_response(self) -> Response {
        let code = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (code, Json(json!({ "message": self.message }))).into_response()
    }
}

/// JSON describing a destination identity (register/info responses).
pub fn self_info(dest: &Destination, protocol: &str) -> serde_json::Value {
    json!({
        "alias": dest.alias,
        "version": PROTOCOL_VERSION,
        "deviceModel": if dest.config.device_model.is_empty() { serde_json::Value::Null } else { json!(dest.config.device_model) },
        "deviceType": dest.config.device_type,
        "fingerprint": dest.fingerprint,
        "port": dest.port,
        "protocol": protocol,
        "download": false,
        "announce": false,
    })
}

pub fn router(app: App, dest_id: String) -> Router {
    let ctx = DestCtx { app, dest_id };
    Router::new()
        .route("/api/localsend/v2/register", post(register))
        .route("/api/localsend/v1/register", post(register))
        .route("/api/localsend/v2/info", get(info))
        .route("/api/localsend/v1/info", get(info))
        .route("/api/localsend/v2/prepare-upload", post(prepare_upload_v2))
        .route("/api/localsend/v1/send-request", post(prepare_upload_v1))
        .route("/api/localsend/v2/upload", post(upload_v2))
        .route("/api/localsend/v1/send", post(upload_v1))
        .route("/api/localsend/v2/cancel", post(cancel))
        .route("/api/localsend/v1/cancel", post(cancel))
        .route("/api/localsend/v2/prepare-download", post(no_download))
        .route("/api/localsend/v2/download", get(no_download))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .with_state(ctx)
}

async fn no_download() -> ProtoError {
    // The download API (reverse transfer) is not offered: `download: false`.
    ProtoError::new(403, "Download API disabled")
}

async fn register(
    State(ctx): State<DestCtx>,
    Extension(conn): Extension<ConnInfo>,
    body: Option<Json<PeerInfo>>,
) -> Result<Json<serde_json::Value>, ProtoError> {
    let dest = ctx.dest()?;
    if let Some(Json(peer)) = body {
        let fp_ok = match &conn.client_fingerprint {
            Some(fp) => fp.eq_ignore_ascii_case(&peer.fingerprint),
            None => true,
        };
        if fp_ok && !ctx.app.runtime.is_own_fingerprint(&peer.fingerprint) {
            ctx.app.runtime.note_nearby(conn.remote.ip(), &peer);
        }
    }
    let protocol = ctx.app.settings.read().protocol.clone();
    Ok(Json(self_info(&dest, &protocol)))
}

async fn info(State(ctx): State<DestCtx>) -> Result<Json<serde_json::Value>, ProtoError> {
    let dest = ctx.dest()?;
    let protocol = ctx.app.settings.read().protocol.clone();
    Ok(Json(self_info(&dest, &protocol)))
}

#[derive(Deserialize)]
struct PinQuery {
    pin: Option<String>,
}

fn sender_from(conn: &ConnInfo, info: &PeerInfo) -> Result<SenderInfo, ProtoError> {
    let (fingerprint, verified) = match &conn.client_fingerprint {
        Some(fp) => {
            if !info.fingerprint.is_empty() && !fp.eq_ignore_ascii_case(&info.fingerprint) {
                return Err(ProtoError::new(
                    403,
                    "Fingerprint does not match the client certificate",
                ));
            }
            (fp.clone(), true)
        }
        None => {
            let f = info.fingerprint.trim();
            if f.is_empty() || f.len() > 256 {
                return Err(ProtoError::new(400, "Invalid body"));
            }
            let f = if f.len() == 64 && f.chars().all(|c| c.is_ascii_hexdigit()) {
                f.to_uppercase()
            } else {
                f.to_string()
            };
            (f, false)
        }
    };
    let alias: String = info
        .alias
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    Ok(SenderInfo {
        fingerprint,
        verified,
        alias: if alias.trim().is_empty() {
            "Appareil inconnu".into()
        } else {
            alias
        },
        device_model: info
            .device_model
            .clone()
            .map(|m| m.chars().take(64).collect()),
        device_type: info
            .device_type
            .clone()
            .map(|m| m.chars().take(16).collect()),
        version: info.version.clone().map(|m| m.chars().take(16).collect()),
        ip: conn.remote.ip().to_canonical(),
    })
}

async fn do_prepare(
    ctx: &DestCtx,
    conn: &ConnInfo,
    pin: Option<String>,
    body: &[u8],
    v1: bool,
) -> Result<PrepareOutcome, ProtoError> {
    let dest = ctx.dest()?;
    let body: PrepareBody =
        serde_json::from_slice(body).map_err(|_| ProtoError::new(400, "Invalid body"))?;
    let sender = sender_from(conn, &body.info)?;
    if ctx.app.runtime.is_own_fingerprint(&sender.fingerprint) {
        return Err(ProtoError::new(403, "Rejected"));
    }
    let files: Vec<FileRequest> = body
        .files
        .into_iter()
        .map(|(key, f)| FileRequest {
            id: if f.id.is_empty() { key } else { f.id },
            file_name: f.file_name,
            size: f.size,
            file_type: f.file_type,
            sha256: f.sha256,
            modified: f.metadata.and_then(|m| m.modified),
        })
        .collect();
    transfers::prepare(&ctx.app, &dest, sender, files, pin, v1).await
}

async fn prepare_upload_v2(
    State(ctx): State<DestCtx>,
    Extension(conn): Extension<ConnInfo>,
    Query(q): Query<PinQuery>,
    body: axum::body::Bytes,
) -> Response {
    match do_prepare(&ctx, &conn, q.pin, &body, false).await {
        Ok(PrepareOutcome::Accepted { session_id, tokens }) => {
            Json(json!({ "sessionId": session_id, "files": tokens })).into_response()
        }
        Ok(PrepareOutcome::NothingToDo) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

async fn prepare_upload_v1(
    State(ctx): State<DestCtx>,
    Extension(conn): Extension<ConnInfo>,
    Query(q): Query<PinQuery>,
    body: axum::body::Bytes,
) -> Response {
    match do_prepare(&ctx, &conn, q.pin, &body, true).await {
        Ok(PrepareOutcome::Accepted { tokens, .. }) => Json(json!(tokens)).into_response(),
        Ok(PrepareOutcome::NothingToDo) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadQuery {
    session_id: Option<String>,
    file_id: Option<String>,
    token: Option<String>,
}

async fn upload_v2(
    State(ctx): State<DestCtx>,
    Extension(conn): Extension<ConnInfo>,
    Query(q): Query<UploadQuery>,
    body: Body,
) -> Response {
    let (Some(sid), Some(fid), Some(tok)) = (q.session_id, q.file_id, q.token) else {
        return ProtoError::new(400, "Missing parameters").into_response();
    };
    do_upload(ctx, conn, sid, fid, tok, body).await
}

async fn upload_v1(
    State(ctx): State<DestCtx>,
    Extension(conn): Extension<ConnInfo>,
    Query(q): Query<UploadQuery>,
    body: Body,
) -> Response {
    let (Some(fid), Some(tok)) = (q.file_id, q.token) else {
        return ProtoError::new(400, "Missing parameters").into_response();
    };
    let Some(sid) = transfers::find_v1_session(&ctx.app, conn.remote.ip().to_canonical(), &fid)
    else {
        return ProtoError::new(403, "Invalid token or IP address").into_response();
    };
    do_upload(ctx, conn, sid, fid, tok, body).await
}

async fn do_upload(
    ctx: DestCtx,
    conn: ConnInfo,
    sid: String,
    fid: String,
    tok: String,
    body: Body,
) -> Response {
    let dest = match ctx.dest() {
        Ok(d) => d,
        Err(e) => return e.into_response(),
    };
    let stream = body.into_data_stream();
    match transfers::receive(
        &ctx.app,
        &dest,
        &sid,
        &fid,
        &tok,
        conn.remote.ip().to_canonical(),
        stream,
    )
    .await
    {
        Ok(()) => StatusCode::OK.into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CancelQuery {
    session_id: Option<String>,
}

async fn cancel(
    State(ctx): State<DestCtx>,
    Extension(conn): Extension<ConnInfo>,
    Query(q): Query<CancelQuery>,
) -> StatusCode {
    transfers::cancel_by_sender(
        &ctx.app,
        &ctx.dest_id,
        q.session_id.as_deref(),
        conn.remote.ip().to_canonical(),
    );
    StatusCode::OK
}
