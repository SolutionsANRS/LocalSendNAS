//! Access to the administration interface with the 6-digit code.

use axum::body::Body;
use axum::http::{Request, header};
use localsendnas::config::{Paths, Settings};
use localsendnas::net::ConnInfo;
use localsendnas::state::{App, AppState};
use localsendnas::web::auth;
use serde_json::{Value, json};
use tower::ServiceExt;

fn app(tmp: &tempfile::TempDir) -> App {
    localsendnas::install_crypto();
    let paths = Paths::new(&tmp.path().join("data"));
    paths.ensure().unwrap();
    let db = localsendnas::db::Db::open(&paths.db).unwrap();
    let system = localsendnas::system::SystemInfo::detect(Some(tmp.path().join("nas")));
    AppState::new(paths, db, Settings::default(), system, true)
}

struct Reply {
    status: u16,
    cookie: String,
    body: Value,
}

async fn call(app: &App, path: &str, body: Option<Value>, cookie: &str, csrf: &str) -> Reply {
    let mut req = Request::builder()
        .method(if body.is_some() { "POST" } else { "GET" })
        .uri(format!("/api{path}"))
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, cookie)
        .header("x-csrf-token", csrf)
        .body(Body::from(body.map(|b| b.to_string()).unwrap_or_default()))
        .unwrap();
    req.extensions_mut().insert(ConnInfo {
        remote: "127.0.0.1:5000".parse().unwrap(),
        tls: false,
        client_fingerprint: None,
    });
    let r = localsendnas::web::router(app.clone())
        .oneshot(req)
        .await
        .unwrap();
    let status = r.status().as_u16();
    let cookie = r
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or("")
        .to_string();
    let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    Reply {
        status,
        cookie,
        body: serde_json::from_slice(&b).unwrap_or(Value::Null),
    }
}

async fn post(app: &App, path: &str, body: Value) -> Reply {
    call(app, path, Some(body), "", "").await
}

#[tokio::test]
async fn setup_sign_in_and_change() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app(&tmp);
    let folder = std::path::Path::new(&app.system.volumes()[0].path).join("LocalSend");
    let setup = |code: &str| json!({"code": code, "device_name": "NAS", "receive_folder": folder, "auto_accept": true});
    assert_eq!(post(&app, "/setup", setup("12345")).await.status, 400);
    assert_eq!(post(&app, "/setup", setup("012345")).await.status, 200);
    assert_eq!(post(&app, "/setup", setup("999999")).await.status, 409);

    assert_eq!(
        post(&app, "/auth/login", json!({"code": "012346"}))
            .await
            .status,
        401
    );
    // the password form of the transition is closed once a code exists
    let r = post(
        &app,
        "/auth/login",
        json!({"password": "012345", "new_code": "222222"}),
    )
    .await;
    assert_eq!(r.status, 400);
    let r = post(&app, "/auth/login", json!({"code": "012345"})).await;
    assert_eq!(r.status, 200);
    let csrf = r.body["csrf"].as_str().unwrap().to_string();

    let change = |cur: &str, new: &str| Some(json!({"current": cur, "new": new}));
    let s = call(
        &app,
        "/auth/code",
        change("000000", "654321"),
        &r.cookie,
        &csrf,
    )
    .await;
    assert_eq!(s.status, 403);
    assert_eq!(
        call(&app, "/auth/code", change("012345", "654321"), "", "")
            .await
            .status,
        401
    );
    let s = call(
        &app,
        "/auth/code",
        change("012345", "654321"),
        &r.cookie,
        &csrf,
    )
    .await;
    assert_eq!(s.status, 200);
    assert_eq!(
        call(&app, "/settings", None, &r.cookie, "").await.status,
        401
    );
    assert_eq!(
        post(&app, "/auth/login", json!({"code": "012345"}))
            .await
            .status,
        401
    );
    assert_eq!(
        post(&app, "/auth/login", json!({"code": "654321"}))
            .await
            .status,
        200
    );

    for _ in 0..5 {
        post(&app, "/auth/login", json!({"code": "000000"})).await;
    }
    // locked, even with the right code
    assert_eq!(
        post(&app, "/auth/login", json!({"code": "654321"}))
            .await
            .status,
        429
    );
}

#[tokio::test]
async fn old_password_is_replaced_by_a_code() {
    let tmp = tempfile::tempdir().unwrap();
    let app = app(&tmp);
    let hash = auth::hash_password("old password").unwrap();
    app.db
        .with(|c| {
            Ok(c.execute(
                "INSERT INTO users(username,password_hash,created_at) VALUES('kim',?1,'2026')",
                [hash],
            )?)
        })
        .unwrap();
    let state = call(&app, "/auth/state", None, "", "").await.body;
    assert_eq!(
        (&state["setup_required"], &state["code_set"]),
        (&json!(false), &json!(false))
    );
    let login = |pw: &str, code: &str| json!({"password": pw, "new_code": code});
    assert_eq!(
        post(&app, "/auth/login", login("wrong", "123456"))
            .await
            .status,
        401
    );
    assert_eq!(
        post(&app, "/auth/login", login("old password", "abc"))
            .await
            .status,
        400
    );
    assert_eq!(
        post(&app, "/auth/login", json!({"code": "123456"}))
            .await
            .status,
        400
    );
    assert_eq!(
        post(&app, "/auth/login", login("old password", "123456"))
            .await
            .status,
        200
    );
    assert_eq!(
        post(&app, "/auth/login", json!({"code": "123456"}))
            .await
            .status,
        200
    );
    assert_eq!(
        post(&app, "/auth/login", login("old password", "111111"))
            .await
            .status,
        400
    );
}
