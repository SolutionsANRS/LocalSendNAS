//! LocalSendNAS — permanent LocalSend receiver for Synology NAS.

pub mod backup;
pub mod config;
pub mod db;
pub mod destinations;
pub mod devices;
pub mod diagnostics;
pub mod discovery;
pub mod events;
pub mod fsx;
pub mod heic;
pub mod jobs;
pub mod logging;
pub mod media;
pub mod net;
pub mod protocol;
pub mod runtime;
pub mod state;
pub mod system;
pub mod thumbs;
pub mod tls;
pub mod transfers;
pub mod updates;
pub mod web;

use anyhow::{Context, Result};
use state::{App, AppState};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

static WEB_RESTART: OnceLock<Notify> = OnceLock::new();

/// Ask the web server to rebind (port or HTTPS setting changed).
pub fn request_web_restart() {
    WEB_RESTART.get_or_init(Notify::new).notify_one();
}

pub struct RunOptions {
    pub data_dir: PathBuf,
    pub demo_root: Option<PathBuf>,
    pub verbose: bool,
    pub web_port: Option<u16>,
}

pub fn install_crypto() {
    let _ = {
        #[allow(deprecated)]
        rustls::crypto::ring::default_provider()
    }
    .install_default();
}

pub async fn run(opts: RunOptions) -> Result<()> {
    install_crypto();
    let paths = config::Paths::new(&opts.data_dir);
    paths
        .ensure()
        .with_context(|| format!("dossier de données {}", paths.data.display()))?;
    logging::init(Some(&paths.logs), opts.verbose);
    tracing::info!(
        "LocalSendNAS {} ({}) starting, data in {}",
        config::VERSION,
        config::build_arch(),
        paths.data.display()
    );

    let db = db::Db::open(&paths.db).context("ouverture de la base de données")?;
    let mut settings = state::load_settings(&db);
    if let Some(p) = opts.web_port {
        settings.web_port = p;
    }
    let system = system::SystemInfo::detect(opts.demo_root.clone());
    if system.demo {
        tracing::warn!("DEMONSTRATION MODE: NAS information is simulated");
        if settings.allowed_roots.is_empty() {
            settings.allowed_roots = system.volumes().into_iter().map(|v| v.path).collect();
        }
    }
    let app = AppState::new(paths, db, settings, system, opts.demo_root.is_some());

    // Coming from a version with a password: sessions are closed so that the
    // sign-in page asks to choose the 6-digit code.
    if !web::auth::code_is_set(&app.db) {
        let _ = app
            .db
            .with(|c| Ok(c.execute("DELETE FROM web_sessions", [])?));
    }
    transfers::recover_after_restart(&app);
    app.updates.restore_staged(&app);
    app.runtime.sync(&app).await;
    app.runtime.restart_discovery(&app);

    tokio::spawn(transfers::ticker(app.clone()));
    tokio::spawn(updates::scheduler(app.clone()));
    tokio::spawn(housekeeping(app.clone()));

    let shutdown = CancellationToken::new();
    {
        let s = shutdown.clone();
        tokio::spawn(async move {
            wait_signal().await;
            tracing::info!("stop requested");
            s.cancel();
        });
    }
    let web = tokio::spawn(web_loop(app.clone(), shutdown.clone()));
    shutdown.cancelled().await;

    // Graceful stop: refuse new transfers, let running ones finish briefly.
    app.set_maintenance(true);
    for _ in 0..40 {
        if app.transfers.active_count() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    app.runtime.stop_all();
    let _ = tokio::time::timeout(Duration::from_secs(5), web).await;
    tracing::info!("LocalSendNAS stopped");
    Ok(())
}

async fn wait_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("signal");
        let mut int = signal(SignalKind::interrupt()).expect("signal");
        tokio::select! { _ = term.recv() => {}, _ = int.recv() => {} }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn web_tls(app: &App) -> Result<std::sync::Arc<rustls::ServerConfig>> {
    let cert = app.paths.web_cert.clone();
    let key = app.paths.data.join("web-tls.key");
    if !cert.exists() || !key.exists() {
        let id = tls::generate_identity("LocalSendNAS")?;
        std::fs::write(&cert, &id.cert_pem)?;
        std::fs::write(&key, &id.key_pem)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    tls::web_server_config(
        &std::fs::read_to_string(&cert)?,
        &std::fs::read_to_string(&key)?,
    )
}

async fn web_loop(app: App, shutdown: CancellationToken) {
    let restart = WEB_RESTART.get_or_init(Notify::new);
    loop {
        let (port, https) = {
            let s = app.settings.read();
            (s.web_port, s.web_https)
        };
        let listener = match runtime::bind_tcp(port) {
            Ok(l) => l,
            Err(e) => {
                let msg = format!("Port de l'interface web {port} indisponible : {e}");
                app.events.problem("error", msg.clone());
                *app.runtime.web_status.lock() = runtime::ListenerStatus {
                    running: false,
                    error: Some(msg),
                };
                tokio::select! {
                    _ = shutdown.cancelled() => return,
                    _ = restart.notified() => continue,
                    _ = tokio::time::sleep(Duration::from_secs(15)) => continue,
                }
            }
        };
        let tls = if https {
            match web_tls(&app) {
                Ok(c) => Some(c),
                Err(e) => {
                    app.events
                        .problem("error", format!("HTTPS de l'interface indisponible : {e}"));
                    None
                }
            }
        } else {
            None
        };
        *app.runtime.web_status.lock() = runtime::ListenerStatus {
            running: true,
            error: None,
        };
        tracing::info!(
            "web interface on {}://0.0.0.0:{port}",
            if tls.is_some() { "https" } else { "http" }
        );
        let stop = CancellationToken::new();
        let server = tokio::spawn(net::serve(
            listener,
            tls,
            web::router(app.clone()),
            stop.clone(),
            256,
        ));
        tokio::select! {
            _ = shutdown.cancelled() => { stop.cancel(); let _ = server.await; return; }
            _ = restart.notified() => {
                // let the HTTP response that triggered the change be sent
                tokio::time::sleep(Duration::from_millis(800)).await;
                stop.cancel();
                let _ = server.await;
            }
        }
    }
}

/// Periodic maintenance: thumbnail cache limit, history and log retention,
/// expired web sessions.
async fn housekeeping(app: App) {
    let mut iv = tokio::time::interval(Duration::from_secs(30 * 60));
    loop {
        iv.tick().await;
        let s = app.settings.read().clone();
        let a = app.clone();
        let _ = tokio::task::spawn_blocking(move || {
            a.thumbs.enforce_limit(s.thumb_cache_mb * 1024 * 1024);
            logging::cleanup(&a.paths.logs, s.log_days);
            let cutoff = (chrono::Utc::now() - chrono::Duration::days(s.history_days as i64)).to_rfc3339();
            let _ = a.db.with(|c| {
                c.execute("DELETE FROM transfers WHERE created_at < ?1 AND status NOT IN ('receiving','pending')", [&cutoff])?;
                c.execute("DELETE FROM web_sessions WHERE expires_at < ?1", [db::now_unix()])?;
                Ok(())
            });
        })
        .await;
    }
}
