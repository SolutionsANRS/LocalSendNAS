//! End-to-end tests of the LocalSend protocol: a client behaving like the
//! official apps (HTTPS, optional client certificate) talks to real
//! destination listeners.

use localsendnas::config::{Paths, Settings};
use localsendnas::destinations::{self, AcceptMode, DestinationConfig, NewDestination, SortRule};
use localsendnas::state::{App, AppState};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Env {
    app: App,
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn env() -> Env {
    localsendnas::install_crypto();
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let demo = tmp.path().join("nas");
    let paths = Paths::new(&data);
    paths.ensure().unwrap();
    let db = localsendnas::db::Db::open(&paths.db).unwrap();
    let system = localsendnas::system::SystemInfo::detect(Some(demo.clone()));
    let settings = Settings {
        allowed_roots: system.volumes().into_iter().map(|v| v.path).collect(),
        pending_timeout_secs: 30,
        ..Settings::default()
    };
    let root = demo.join("volume1");
    let app = AppState::new(paths, db, settings, system, true);
    Env {
        app,
        _tmp: tmp,
        root,
    }
}

async fn add_dest(
    e: &Env,
    alias: &str,
    folder: &str,
    cfg: DestinationConfig,
) -> destinations::Destination {
    let path = e.root.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let d = destinations::create(
        &e.app.db,
        NewDestination {
            alias: alias.into(),
            path: path.to_string_lossy().to_string(),
            enabled: true,
            port: free_port(),
            config: cfg,
        },
    )
    .unwrap();
    e.app.runtime.sync(&e.app).await;
    d
}

/// A LocalSend-like client with its own certificate (recent apps use mTLS).
struct Client {
    http: reqwest::Client,
    fingerprint: String,
    with_cert: bool,
}

fn client(with_cert: bool) -> Client {
    let id = localsendnas::tls::generate_identity("LocalSend User").unwrap();
    let builder = reqwest::Client::builder().timeout(Duration::from_secs(20));
    let http = if with_cert {
        let cfg = localsendnas::tls::client_config(&id.cert_pem, &id.key_pem, None).unwrap();
        builder.use_preconfigured_tls(cfg).build().unwrap()
    } else {
        builder
            .use_rustls_tls()
            .danger_accept_invalid_certs(true)
            .build()
            .unwrap()
    };
    Client {
        http,
        fingerprint: id.fingerprint,
        with_cert,
    }
}

impl Client {
    fn info(&self) -> Value {
        json!({"alias": "Test Phone", "version": "2.1", "deviceModel": "Pixel", "deviceType": "mobile",
               "fingerprint": self.fingerprint, "port": 53317, "protocol": "https", "download": false})
    }
    fn url(&self, d: &destinations::Destination, path: &str) -> String {
        format!("https://127.0.0.1:{}/api/localsend/v2/{path}", d.port)
    }
    async fn prepare(
        &self,
        d: &destinations::Destination,
        files: Value,
        pin: Option<&str>,
    ) -> reqwest::Response {
        let mut url = self.url(d, "prepare-upload");
        if let Some(p) = pin {
            url.push_str(&format!("?pin={p}"));
        }
        self.http
            .post(url)
            .json(&json!({"info": self.info(), "files": files}))
            .send()
            .await
            .unwrap()
    }
    async fn upload(
        &self,
        d: &destinations::Destination,
        sid: &str,
        fid: &str,
        token: &str,
        body: Vec<u8>,
    ) -> reqwest::Response {
        let url = format!(
            "{}?sessionId={sid}&fileId={fid}&token={token}",
            self.url(d, "upload")
        );
        self.http.post(url).body(body).send().await.unwrap()
    }
}

fn file_entry(id: &str, name: &str, data: &[u8]) -> Value {
    use sha2::Digest;
    json!({"id": id, "fileName": name, "size": data.len(), "fileType": "application/octet-stream",
           "sha256": hex::encode(sha2::Sha256::digest(data)), "preview": null,
           "metadata": {"modified": "2024-05-06T07:08:09Z"}})
}

async fn send(c: &Client, d: &destinations::Destination, files: &[(&str, &str, Vec<u8>)]) -> Value {
    let map: serde_json::Map<String, Value> = files
        .iter()
        .map(|(id, name, data)| (id.to_string(), file_entry(id, name, data)))
        .collect();
    let r = c.prepare(d, Value::Object(map), None).await;
    assert_eq!(
        r.status(),
        200,
        "prepare: {}",
        r.text().await.unwrap_or_default()
    );
    let v: Value = r.json().await.unwrap();
    let sid = v["sessionId"].as_str().unwrap().to_string();
    for (id, _, data) in files {
        let tok = v["files"][*id].as_str().unwrap();
        let r = c.upload(d, &sid, id, tok, data.clone()).await;
        assert_eq!(r.status(), 200, "upload {id}");
    }
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn register_and_info_identify_each_destination() {
    let e = env().await;
    let a = add_dest(&e, "NAS - Photos", "photo", DestinationConfig::default()).await;
    let b = add_dest(&e, "NAS - Documents", "docs", DestinationConfig::default()).await;
    let c = client(true);
    for d in [&a, &b] {
        let r = c
            .http
            .post(c.url(d, "register"))
            .json(&c.info())
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let v: Value = r.json().await.unwrap();
        assert_eq!(v["alias"], d.alias);
        assert_eq!(v["fingerprint"], d.fingerprint);
        assert_eq!(v["deviceType"], "server");
        assert_eq!(v["download"], false);
        let r = c.http.get(c.url(d, "info")).send().await.unwrap();
        assert_eq!(
            r.json::<Value>().await.unwrap()["fingerprint"],
            d.fingerprint
        );
    }
    assert_ne!(a.fingerprint, b.fingerprint);
    // The served certificate hash equals the announced fingerprint (pinning works).
    for d in [&a, &b] {
        let cfg =
            localsendnas::tls::client_config(&d.cert_pem, &d.key_pem, Some(d.fingerprint.clone()))
                .unwrap();
        let pinned = reqwest::Client::builder()
            .use_preconfigured_tls(cfg)
            .build()
            .unwrap();
        assert_eq!(
            pinned.get(c.url(d, "info")).send().await.unwrap().status(),
            200
        );
    }
    let wrong =
        localsendnas::tls::client_config(&a.cert_pem, &a.key_pem, Some(b.fingerprint.clone()))
            .unwrap();
    let wrong = reqwest::Client::builder()
        .use_preconfigured_tls(wrong)
        .build()
        .unwrap();
    assert!(
        wrong.get(c.url(&a, "info")).send().await.is_err(),
        "pinning must fail on the wrong destination"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn files_go_to_the_right_destination() {
    let e = env().await;
    let a = add_dest(&e, "NAS - Photos", "photo", DestinationConfig::default()).await;
    let b = add_dest(&e, "NAS - Documents", "docs", DestinationConfig::default()).await;
    for with_cert in [true, false] {
        let c = client(with_cert);
        send(&c, &a, &[("1", "IMG_0001.jpg", b"photo".to_vec())]).await;
        send(&c, &b, &[("1", "rapport été #1.pdf", b"doc".to_vec())]).await;
    }
    assert_eq!(
        std::fs::read(e.root.join("photo/IMG_0001.jpg")).unwrap(),
        b"photo"
    );
    assert!(
        e.root.join("photo/IMG_0001 (1).jpg").exists(),
        "second identical name renamed"
    );
    assert!(e.root.join("docs/rapport été #1.pdf").exists());
    assert!(!e.root.join("docs/IMG_0001.jpg").exists());
    // metadata.modified applied
    let m = std::fs::metadata(e.root.join("photo/IMG_0001.jpg"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(
        chrono::DateTime::<chrono::Utc>::from(m).to_rfc3339(),
        "2024-05-06T07:08:09+00:00"
    );
    // no temp files left
    let leftovers: Vec<_> = std::fs::read_dir(e.root.join("photo"))
        .unwrap()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().starts_with(".lsn-"))
        .collect();
    assert!(leftovers.is_empty());
    // history and devices recorded
    let n: i64 = e
        .app
        .db
        .with(|c| Ok(c.query_row("SELECT COUNT(*) FROM received_files", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(n, 4);
    // a generic declared type is replaced by the one of the extension, or the photo
    // would be missing from the gallery
    let photos: i64 = e
        .app
        .db
        .with(|c| {
            Ok(c.query_row(
                "SELECT COUNT(*) FROM received_files WHERE mime='image/jpeg'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(photos, 2);
    assert_eq!(localsendnas::devices::list(&e.app.db).unwrap().len(), 2);
    let verified = localsendnas::devices::list(&e.app.db)
        .unwrap()
        .iter()
        .filter(|d| d.verified)
        .count();
    assert_eq!(
        verified, 1,
        "only the client with a certificate is verified"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn path_traversal_and_nested_folders() {
    let e = env().await;
    let a = add_dest(&e, "NAS", "recv", DestinationConfig::default()).await;
    let c = client(true);
    send(
        &c,
        &a,
        &[
            ("1", "../../outside.txt", b"x".to_vec()),
            ("2", "dossier/sous/f.txt", b"y".to_vec()),
            ("3", "..\\..\\win.txt", b"z".to_vec()),
        ],
    )
    .await;
    assert!(!e.root.join("outside.txt").exists());
    assert!(!e.root.parent().unwrap().join("outside.txt").exists());
    assert!(e.root.join("recv/outside.txt").exists());
    assert!(e.root.join("recv/dossier/sous/f.txt").exists());
    assert!(e.root.join("recv/win.txt").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pin_flow() {
    let e = env().await;
    let a = add_dest(
        &e,
        "NAS",
        "pin",
        DestinationConfig {
            pin: "123456".into(),
            ..Default::default()
        },
    )
    .await;
    let c = client(true);
    let files = json!({"1": file_entry("1", "a.txt", b"a")});
    assert_eq!(c.prepare(&a, files.clone(), None).await.status(), 401);
    assert_eq!(
        c.prepare(&a, files.clone(), Some("000000")).await.status(),
        401
    );
    assert_eq!(
        c.prepare(&a, files.clone(), Some("123456")).await.status(),
        200
    );
    // 3 wrong attempts -> 429, even with the right PIN
    for _ in 0..3 {
        assert_eq!(c.prepare(&a, files.clone(), Some("1")).await.status(), 401);
    }
    assert_eq!(c.prepare(&a, files, Some("123456")).await.status(), 429);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn invalid_tokens_checksum_and_size() {
    let e = env().await;
    let a = add_dest(&e, "NAS", "chk", DestinationConfig::default()).await;
    let c = client(true);
    let r = c.prepare(&a, json!({"1": file_entry("1", "a.bin", b"hello"), "2": file_entry("2", "b.bin", b"world")}), None).await;
    let v: Value = r.json().await.unwrap();
    let sid = v["sessionId"].as_str().unwrap();
    assert_eq!(
        c.upload(&a, sid, "1", "bad", b"hello".to_vec())
            .await
            .status(),
        403
    );
    assert_eq!(
        c.upload(
            &a,
            "nope",
            "1",
            v["files"]["1"].as_str().unwrap(),
            b"hello".to_vec()
        )
        .await
        .status(),
        403
    );
    let r = c
        .http
        .post(format!("{}?sessionId={sid}", c.url(&a, "upload")))
        .body("x")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
    // checksum mismatch -> 422 and file can be retried
    assert_eq!(
        c.upload(
            &a,
            sid,
            "1",
            v["files"]["1"].as_str().unwrap(),
            b"HELLO".to_vec()
        )
        .await
        .status(),
        422
    );
    assert_eq!(
        c.upload(
            &a,
            sid,
            "1",
            v["files"]["1"].as_str().unwrap(),
            b"hello".to_vec()
        )
        .await
        .status(),
        200
    );
    // larger than announced -> error, no file
    assert_ne!(
        c.upload(
            &a,
            sid,
            "2",
            v["files"]["2"].as_str().unwrap(),
            b"world-too-long".to_vec()
        )
        .await
        .status(),
        200
    );
    assert!(!e.root.join("chk/b.bin").exists());
    assert!(e.root.join("chk/a.bin").exists());
    // a token cannot be reused
    assert_eq!(
        c.upload(
            &a,
            sid,
            "1",
            v["files"]["1"].as_str().unwrap(),
            b"hello".to_vec()
        )
        .await
        .status(),
        403
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fingerprint_must_match_client_certificate() {
    let e = env().await;
    let a = add_dest(&e, "NAS", "fp", DestinationConfig::default()).await;
    let c = client(true);
    let mut info = c.info();
    info["fingerprint"] = json!("0000");
    let r = c
        .http
        .post(c.url(&a, "prepare-upload"))
        .json(&json!({"info": info, "files": {"1": file_entry("1", "a", b"a")}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    let r = c
        .http
        .post(c.url(&a, "prepare-upload"))
        .body("{not json")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
    let r = c
        .http
        .post(c.url(&a, "prepare-upload"))
        .json(&json!({"info": c.info(), "files": {}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn manual_acceptance_and_rejection() {
    let e = env().await;
    let a = add_dest(
        &e,
        "NAS",
        "manual",
        DestinationConfig {
            accept_mode: AcceptMode::Manual,
            ..Default::default()
        },
    )
    .await;
    let c = client(true);
    let app = e.app.clone();
    let decider = tokio::spawn(async move {
        for round in 0..2 {
            loop {
                let pending = app.transfers.pending_snapshots();
                if let Some(p) = pending.first() {
                    let id = p["id"].as_str().unwrap().to_string();
                    let d = if round == 0 {
                        localsendnas::transfers::Decision::Accept {
                            files: None,
                            duplicates: None,
                        }
                    } else {
                        localsendnas::transfers::Decision::Reject
                    };
                    assert!(app.transfers.decide(&id, d));
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    });
    let files = json!({"1": file_entry("1", "m.txt", b"m")});
    assert_eq!(c.prepare(&a, files.clone(), None).await.status(), 200);
    assert_eq!(c.prepare(&a, files, None).await.status(), 403);
    decider.await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn blocked_and_trusted_devices() {
    let e = env().await;
    let a = add_dest(
        &e,
        "NAS",
        "trust",
        DestinationConfig {
            accept_mode: AcceptMode::Manual,
            ..Default::default()
        },
    )
    .await;
    let c = client(true);
    // register the device
    localsendnas::devices::upsert_seen(
        &e.app.db,
        &localsendnas::devices::Seen {
            fingerprint: &c.fingerprint,
            alias: "x",
            device_model: None,
            device_type: None,
            version: None,
            ip: "127.0.0.1",
            verified: true,
        },
    )
    .unwrap();
    localsendnas::devices::update(
        &e.app.db,
        &c.fingerprint,
        localsendnas::devices::Trust::Trusted,
        Some(vec![a.id.clone()]),
        None,
    )
    .unwrap();
    // trusted: accepted without manual validation
    let r = tokio::time::timeout(
        Duration::from_secs(5),
        c.prepare(&a, json!({"1": file_entry("1", "t.txt", b"t")}), None),
    )
    .await
    .unwrap();
    assert_eq!(r.status(), 200);
    localsendnas::devices::update(
        &e.app.db,
        &c.fingerprint,
        localsendnas::devices::Trust::Blocked,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        c.prepare(&a, json!({"1": file_entry("1", "t.txt", b"t")}), None)
            .await
            .status(),
        403
    );
    // destination restricted to other devices
    let b = add_dest(
        &e,
        "NAS2",
        "restricted",
        DestinationConfig {
            allowed_devices: vec!["ABCDEF".into()],
            ..Default::default()
        },
    )
    .await;
    let c2 = client(true);
    assert_eq!(
        c2.prepare(&b, json!({"1": file_entry("1", "t.txt", b"t")}), None)
            .await
            .status(),
        403
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn type_and_size_rules_partial_acceptance() {
    let e = env().await;
    let cfg = DestinationConfig {
        allowed_types: vec!["image".into()],
        max_file_size: 10,
        ..Default::default()
    };
    let a = add_dest(&e, "NAS", "rules", cfg).await;
    let c = client(true);
    let r = c
        .prepare(&a, json!({"1": file_entry("1", "ok.jpg", b"img"), "2": file_entry("2", "no.exe", b"exe"), "3": file_entry("3", "big.png", &[0u8; 50])}), None)
        .await;
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    let files = v["files"].as_object().unwrap();
    assert!(files.contains_key("1"));
    assert!(!files.contains_key("2"));
    assert!(!files.contains_key("3"));
    assert_eq!(
        c.prepare(&a, json!({"2": file_entry("2", "no.exe", b"exe")}), None)
            .await
            .status(),
        403
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn skip_identical_and_sorting() {
    let e = env().await;
    let cfg = DestinationConfig {
        duplicate_strategy: Some(localsendnas::config::DuplicateStrategy::SkipIdentical),
        sort_rule: SortRule::FileType,
        ..Default::default()
    };
    let a = add_dest(&e, "NAS", "sorted", cfg).await;
    let c = client(true);
    send(
        &c,
        &a,
        &[
            ("1", "a.mp4", b"video".to_vec()),
            ("2", "b.pdf", b"doc".to_vec()),
        ],
    )
    .await;
    assert!(e.root.join("sorted/Vidéos/a.mp4").exists());
    assert!(e.root.join("sorted/Documents/b.pdf").exists());
    // the same file again: nothing to transfer (204)
    let r = c
        .prepare(&a, json!({"1": file_entry("1", "a.mp4", b"video")}), None)
        .await;
    assert_eq!(r.status(), 204);
    // same name, other content: renamed
    send(&c, &a, &[("1", "a.mp4", b"other".to_vec())]).await;
    assert!(e.root.join("sorted/Vidéos/a (1).mp4").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_and_concurrency_limit() {
    let e = env().await;
    e.app.settings.write().max_concurrent_transfers = 1;
    let a = add_dest(&e, "NAS", "cancel", DestinationConfig::default()).await;
    let b = add_dest(&e, "NAS2", "cancel2", DestinationConfig::default()).await;
    let c = client(true);
    let r = c
        .prepare(
            &a,
            json!({"1": file_entry("1", "x.bin", &[1u8; 100])}),
            None,
        )
        .await;
    let v: Value = r.json().await.unwrap();
    let sid = v["sessionId"].as_str().unwrap().to_string();
    // second session blocked by the limit
    assert_eq!(
        c.prepare(&b, json!({"1": file_entry("1", "y.bin", b"y")}), None)
            .await
            .status(),
        409
    );
    let r = c
        .http
        .post(format!("{}?sessionId={sid}", c.url(&a, "cancel")))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(
        c.upload(
            &a,
            &sid,
            "1",
            v["files"]["1"].as_str().unwrap(),
            vec![1u8; 100]
        )
        .await
        .status(),
        403
    );
    assert_eq!(
        c.prepare(&b, json!({"1": file_entry("1", "y.bin", b"y")}), None)
            .await
            .status(),
        200
    );
    let status: String = e
        .app
        .db
        .with(move |c| {
            Ok(
                c.query_row("SELECT status FROM transfers WHERE id=?1", [sid], |r| {
                    r.get(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(status, "cancelled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn interrupted_upload_leaves_no_partial_file() {
    let e = env().await;
    let a = add_dest(&e, "NAS", "interrupt", DestinationConfig::default()).await;
    let c = client(true);
    let r = c
        .prepare(
            &a,
            json!({"1": file_entry("1", "big.bin", &vec![7u8; 1_000_000])}),
            None,
        )
        .await;
    let v: Value = r.json().await.unwrap();
    let sid = v["sessionId"].as_str().unwrap();
    // send only part of the body
    let r = c
        .upload(
            &a,
            sid,
            "1",
            v["files"]["1"].as_str().unwrap(),
            vec![7u8; 1000],
        )
        .await;
    assert_eq!(r.status(), 500);
    assert!(!e.root.join("interrupt/big.bin").exists());
    let tmp: Vec<_> = std::fs::read_dir(e.root.join("interrupt"))
        .unwrap()
        .flatten()
        .collect();
    assert!(tmp.is_empty(), "temporary file removed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn large_file_streams_and_parallel_sessions() {
    let e = env().await;
    let a = add_dest(&e, "A", "big1", DestinationConfig::default()).await;
    let b = add_dest(&e, "B", "big2", DestinationConfig::default()).await;
    let data: Vec<u8> = (0..32 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
    let (c1, c2) = (client(true), client(true));
    let (d1, d2) = (data.clone(), data.clone());
    let t1 = async { send(&c1, &a, &[("1", "large.bin", d1)]).await };
    let t2 = async { send(&c2, &b, &[("1", "large.bin", d2)]).await };
    tokio::join!(t1, t2);
    for f in ["big1/large.bin", "big2/large.bin"] {
        assert_eq!(
            std::fs::metadata(e.root.join(f)).unwrap().len(),
            data.len() as u64
        );
    }
    assert_eq!(
        localsendnas::transfers::sha256_file(&e.root.join("big1/large.bin")).unwrap(),
        {
            use sha2::Digest;
            hex::encode(sha2::Sha256::digest(&data))
        }
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn disabled_destination_stops_listening() {
    let e = env().await;
    let a = add_dest(&e, "A", "off", DestinationConfig::default()).await;
    let c = client(true);
    assert_eq!(
        c.http.get(c.url(&a, "info")).send().await.unwrap().status(),
        200
    );
    destinations::set_enabled(&e.app.db, &a.id, false).unwrap();
    e.app.runtime.sync(&e.app).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(c.http.get(c.url(&a, "info")).send().await.is_err());
    // the folder and files are untouched
    assert!(Path::new(&a.path).is_dir());
    let _ = c.with_cert;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn legacy_v1_flow() {
    let e = env().await;
    let a = add_dest(&e, "A", "v1", DestinationConfig::default()).await;
    let c = client(false);
    let url = format!("https://127.0.0.1:{}/api/localsend/v1/send-request", a.port);
    let r = c
        .http
        .post(url)
        .json(&json!({"info": c.info(), "files": {"f": file_entry("f", "old.txt", b"v1")}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    let tok = v["f"].as_str().unwrap();
    let r = c
        .http
        .post(format!(
            "https://127.0.0.1:{}/api/localsend/v1/send?fileId=f&token={tok}",
            a.port
        ))
        .body("v1")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert!(e.root.join("v1/old.txt").exists());
}

// ------------------------------------------------------------------ HEIC

const HEIC: &[u8] = include_bytes!("fixtures/sample.heic");

async fn heic_env(keep: bool) -> Env {
    let _ = localsendnas::heic::HELPER.set(env!("CARGO_BIN_EXE_localsendnas").into());
    let e = env().await;
    {
        let mut s = e.app.settings.write();
        s.convert_heic = true;
        s.heic_keep_original = keep;
    }
    e
}

async fn wait_for(p: &Path) {
    for _ in 0..200 {
        if p.is_file() {
            // let the database update that follows the rename finish
            tokio::time::sleep(Duration::from_millis(300)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{} was not created", p.display());
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    v.sort();
    v
}

#[tokio::test]
async fn heic_is_replaced_by_a_jpeg() {
    let e = heic_env(false).await;
    let cfg = DestinationConfig {
        duplicate_strategy: Some(localsendnas::config::DuplicateStrategy::SkipIdentical),
        ..Default::default()
    };
    let d = add_dest(&e, "Photos", "photos", cfg).await;
    let c = client(true);
    send(&c, &d, &[("1", "IMG_1.HEIC", HEIC.to_vec())]).await;
    let dir = e.root.join("photos");
    let jpg = dir.join("IMG_1.jpg");
    wait_for(&jpg).await;
    assert_eq!(names(&dir), ["IMG_1.jpg"]);
    assert_eq!(image::image_dimensions(&jpg).unwrap(), (160, 96));
    // date taken, upright orientation and file date are kept
    let taken = localsendnas::media::taken_date(&jpg).unwrap();
    assert_eq!(taken.to_string(), "2024-05-06 07:08:09");
    assert_eq!(localsendnas::media::orientation(&jpg), 1);
    let m: chrono::DateTime<chrono::Utc> =
        std::fs::metadata(&jpg).unwrap().modified().unwrap().into();
    assert_eq!(m.to_rfc3339(), "2024-05-06T07:08:09+00:00");
    let (path, mime): (String, String) = e
        .app
        .db
        .with(|c| {
            Ok(
                c.query_row("SELECT path, mime FROM received_files", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?,
            )
        })
        .unwrap();
    assert_eq!(
        (Path::new(&path), mime.as_str()),
        (jpg.as_path(), "image/jpeg")
    );

    // The same photo sent again is recognised although the HEIC is gone.
    let mut f = file_entry("2", "IMG_1.HEIC", HEIC);
    f["sha256"] = Value::Null;
    let r = c.prepare(&d, json!({"2": f}), None).await;
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    let (sid, tok) = (
        v["sessionId"].as_str().unwrap(),
        v["files"]["2"].as_str().unwrap(),
    );
    let r = c.upload(&d, sid, "2", tok, HEIC.to_vec()).await;
    assert_eq!(r.status(), 200);
    let r = c
        .prepare(&d, json!({"3": file_entry("3", "IMG_1.HEIC", HEIC)}), None)
        .await;
    assert_eq!(r.status(), 204);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(names(&dir), ["IMG_1.jpg"]);
}

#[tokio::test]
async fn heic_original_is_kept_on_request_or_when_damaged() {
    let e = heic_env(true).await;
    let d = add_dest(&e, "Photos", "photos", DestinationConfig::default()).await;
    let c = client(true);
    let dir = e.root.join("photos");
    let broken = HEIC[..HEIC.len() / 2].to_vec();
    send(
        &c,
        &d,
        &[("0", "broken.heic", broken), ("1", "a.heic", HEIC.to_vec())],
    )
    .await;
    wait_for(&dir.join("a.jpg")).await;
    assert_eq!(std::fs::read(dir.join("a.heic")).unwrap(), HEIC);
    e.app.settings.write().heic_keep_original = false;
    // conversions run one after the other: once b.jpg exists, broken.heic
    // has been tried and must still be there
    send(&c, &d, &[("2", "b.heic", HEIC.to_vec())]).await;
    wait_for(&dir.join("b.jpg")).await;
    assert_eq!(names(&dir), ["a.heic", "a.jpg", "b.jpg", "broken.heic"]);
}

#[tokio::test]
async fn heic_is_untouched_by_default() {
    let e = env().await;
    let d = add_dest(&e, "Photos", "photos", DestinationConfig::default()).await;
    send(&client(true), &d, &[("1", "a.heic", HEIC.to_vec())]).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(names(&e.root.join("photos")), ["a.heic"]);
}
