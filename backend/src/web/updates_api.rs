//! Update endpoints and the DSM Package Center source (`/pkgsrc`).

use super::auth::Admin;
use super::{ApiError, ApiResult};
use crate::config;
use crate::state::App;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/updates", get(status))
        .route("/updates/check", post(check))
        .route("/updates/download", post(download))
        .route("/updates/install", post(install))
        .route("/updates/cancel-maintenance", post(cancel_maintenance))
        .route("/updates/package", get(package))
}

/// Package identifier: must equal `package=` in the SPK's INFO file, otherwise
/// DSM does not see the feed entry as an update of the installed package.
const PACKAGE_ID: &str = "localsendnas";

pub fn pkgsrc_routes() -> Router<App> {
    Router::new()
        .route("/pkgsrc", get(pkgsrc).post(pkgsrc))
        .route("/pkgsrc/", get(pkgsrc).post(pkgsrc))
        .route("/pkgsrc/icon.png", get(icon))
        .route("/pkgsrc/download/{file}", get(pkgsrc_download))
}

async fn status(State(app): State<App>, _a: Admin) -> Json<Value> {
    let s = app.settings.read().clone();
    Json(json!({
        "installed": config::VERSION,
        "arch": config::build_arch(),
        "platform": app.system.platform,
        "dsm_version": app.system.dsm_version,
        "dsm_major": app.system.dsm_major,
        "repo": s.update_repo,
        "channel": s.update_channel,
        "mode": s.update_mode,
        "key_embedded": !config::update_public_key().is_empty(),
        "maintenance": app.in_maintenance(),
        "status": app.updates.snapshot(),
    }))
}

async fn check(State(app): State<App>, _a: Admin) -> ApiResult<Json<Value>> {
    let st = app
        .updates
        .check(&app)
        .await
        .map_err(|e| ApiError::new(502, "update_check", e.to_string()))?;
    Ok(Json(json!(st)))
}

async fn download(State(app): State<App>, _a: Admin) -> ApiResult<Json<Value>> {
    let staged = app
        .updates
        .download(&app)
        .await
        .map_err(|e| ApiError::new(502, "update_download", e.to_string()))?;
    Ok(Json(json!(staged)))
}

async fn install(State(app): State<App>, _a: Admin) -> ApiResult<Json<Value>> {
    let r = app
        .updates
        .prepare_install(&app)
        .await
        .map_err(|e| ApiError::new(409, "update_install", e.to_string()))?;
    Ok(Json(r))
}

async fn cancel_maintenance(State(app): State<App>, _a: Admin) -> Json<Value> {
    app.set_maintenance(false);
    Json(json!({"ok": true}))
}

async fn send_staged(app: &App) -> ApiResult<Response> {
    let staged = app
        .updates
        .snapshot()
        .staged
        .ok_or_else(ApiError::not_found)?;
    let f = tokio::fs::File::open(&staged.path).await?;
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, staged.size)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", staged.file),
        )
        .body(Body::from_stream(tokio_util::io::ReaderStream::new(f)))
        .unwrap())
}

async fn package(State(app): State<App>, _a: Admin) -> ApiResult<Response> {
    send_staged(&app).await
}

/// DSM Package Center source. Package Center cannot authenticate, so this
/// endpoint only exposes the verified package already downloaded (public
/// information, identical to the GitHub release asset).
async fn pkgsrc(State(app): State<App>, headers: HeaderMap) -> Json<Value> {
    let Some(staged) = app.updates.snapshot().staged else {
        return Json(json!({"packages": [], "keyrings": []}));
    };
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("localhost")
        .to_string();
    let host: String = host
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '[' | ']'))
        .collect();
    let scheme = if app.settings.read().web_https {
        "https"
    } else {
        "http"
    };
    let base = format!("{scheme}://{host}/pkgsrc");
    let v = semver::Version::parse(&staged.version).ok();
    let syno_version = v
        .as_ref()
        .map(|v| {
            format!(
                "{}.{}.{}-{}",
                v.major,
                v.minor,
                v.patch,
                crate::updates::build_number(v)
            )
        })
        .unwrap_or_else(|| staged.version.clone());
    let beta = v.as_ref().is_some_and(|v| !v.pre.is_empty());
    let changelog: String = staged.notes.chars().take(4000).collect();
    Json(json!({
        "packages": [{
            "package": PACKAGE_ID,
            "version": syno_version,
            "dname": "LocalSendNAS",
            "desc": "Serveur de réception LocalSend permanent pour votre NAS.",
            "price": 0,
            "download_count": 0,
            "recent_download_count": 0,
            "link": format!("{base}/download/{}", staged.file),
            "size": staged.size,
            "md5": staged.md5,
            "thumbnail": [format!("{base}/icon.png")],
            "snapshot": [],
            "qinst": true,
            "qstart": true,
            "qupgrade": true,
            "depsers": null,
            "deppkgs": null,
            "conflictpkgs": null,
            "start": true,
            "maintainer": "Solutions ANRS",
            "maintainer_url": format!("https://github.com/{}", app.settings.read().update_repo),
            "distributor": "Solutions ANRS",
            "distributor_url": format!("https://github.com/{}", app.settings.read().update_repo),
            "changelog": changelog,
            "beta": beta,
            "thirdparty": true,
            "category": 0,
            "subcategory": 0,
            "type": 0,
            "silent_install": false,
            "silent_uninstall": false,
            "silent_upgrade": true,
            "auto_upgrade_from": null,
        }],
        "keyrings": [],
    }))
}

async fn icon() -> Response {
    match super::asset("logo-256.png") {
        Some(b) => ([(header::CONTENT_TYPE, "image/png")], b).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn pkgsrc_download(State(app): State<App>, Path(file): Path<String>) -> ApiResult<Response> {
    let staged = app
        .updates
        .snapshot()
        .staged
        .ok_or_else(ApiError::not_found)?;
    if staged.file != file {
        return Err(ApiError::not_found());
    }
    send_staged(&app).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn feed_matches_the_spk_info() {
        let script = include_str!("../../../scripts/build-spk.sh");
        assert!(script.contains(&format!(r#"package=\"{}\""#, super::PACKAGE_ID)));
        assert!(script.contains(r#"silent_upgrade=\"yes\""#));
    }
}
