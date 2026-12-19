//! Runtime supervision: one HTTPS listener per enabled destination, the shared
//! multicast discovery service, and the list of nearby LocalSend devices.

use crate::destinations::{self, Destination};
use crate::protocol::PeerInfo;
use crate::state::App;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Default)]
pub struct ListenerStatus {
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DiscoveryStatus {
    pub running: bool,
    pub error: Option<String>,
    pub interfaces: Vec<String>,
    pub announcements_sent: u64,
    pub announcements_received: u64,
    pub last_announce: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NearbyDevice {
    pub fingerprint: String,
    pub alias: String,
    pub ip: String,
    pub port: Option<u16>,
    pub protocol: Option<String>,
    pub version: Option<String>,
    pub device_model: Option<String>,
    pub device_type: Option<String>,
    pub last_seen: String,
    #[serde(skip)]
    pub seen_at: Option<Instant>,
}

struct DestRuntime {
    dest: Arc<Destination>,
    cancel: Option<CancellationToken>,
    status: ListenerStatus,
    protocol: String,
    client: Option<reqwest::Client>,
}

#[derive(Default)]
pub struct Runtime {
    dests: Mutex<HashMap<String, DestRuntime>>,
    discovery_cancel: Mutex<Option<CancellationToken>>,
    pub discovery: Mutex<DiscoveryStatus>,
    nearby: Mutex<HashMap<String, NearbyDevice>>,
    pub announce_now: Notify,
    pub web_status: Mutex<ListenerStatus>,
}

/// Identity of an enabled destination, as announced on the network.
#[derive(Clone)]
pub struct Announced {
    pub dest: Arc<Destination>,
    pub protocol: String,
    pub client: Option<reqwest::Client>,
}

impl Runtime {
    pub fn destination(&self, id: &str) -> Option<Arc<Destination>> {
        self.dests.lock().get(id).map(|d| d.dest.clone())
    }

    pub fn is_own_fingerprint(&self, fp: &str) -> bool {
        self.dests
            .lock()
            .values()
            .any(|d| d.dest.fingerprint.eq_ignore_ascii_case(fp))
    }

    pub fn statuses(&self) -> HashMap<String, ListenerStatus> {
        self.dests
            .lock()
            .iter()
            .map(|(k, v)| (k.clone(), v.status.clone()))
            .collect()
    }

    pub fn announced(&self) -> Vec<Announced> {
        self.dests
            .lock()
            .values()
            .filter(|d| d.dest.enabled && d.status.running)
            .map(|d| Announced {
                dest: d.dest.clone(),
                protocol: d.protocol.clone(),
                client: d.client.clone(),
            })
            .collect()
    }

    pub fn note_nearby(&self, ip: IpAddr, p: &PeerInfo) {
        if p.fingerprint.is_empty() {
            return;
        }
        let mut n = self.nearby.lock();
        n.retain(|_, d| {
            d.seen_at
                .is_some_and(|t| t.elapsed() < Duration::from_secs(3600))
        });
        if n.len() > 500 {
            return;
        }
        n.insert(
            p.fingerprint.clone(),
            NearbyDevice {
                fingerprint: p.fingerprint.clone(),
                alias: p.alias.chars().take(64).collect(),
                ip: ip.to_canonical().to_string(),
                port: p.port,
                protocol: p.protocol.clone(),
                version: p.version.clone(),
                device_model: p.device_model.clone(),
                device_type: p.device_type.clone(),
                last_seen: crate::db::now_iso(),
                seen_at: Some(Instant::now()),
            },
        );
    }

    pub fn nearby(&self) -> Vec<NearbyDevice> {
        let mut v: Vec<_> = self.nearby.lock().values().cloned().collect();
        v.sort_by(|a, b| b.last_seen.cmp(&a.last_seen));
        v
    }

    /// (Re)start listeners so that they match the database. Unchanged
    /// listeners keep running (active transfers are not interrupted).
    pub async fn sync(&self, app: &App) {
        let list = match destinations::list(&app.db) {
            Ok(l) => l,
            Err(e) => {
                app.events.problem(
                    "error",
                    format!("Lecture des destinations impossible : {e}"),
                );
                return;
            }
        };
        let protocol = app.settings.read().protocol.clone();
        let mut to_start = Vec::new();
        {
            let mut map = self.dests.lock();
            let ids: Vec<String> = list.iter().map(|d| d.id.clone()).collect();
            map.retain(|id, rt| {
                let keep = ids.contains(id);
                if !keep && let Some(c) = rt.cancel.take() {
                    c.cancel();
                }
                keep
            });
            for d in list {
                let d = Arc::new(d);
                match map.get_mut(&d.id) {
                    Some(rt) => {
                        let needs_restart = rt.dest.port != d.port
                            || rt.dest.fingerprint != d.fingerprint
                            || rt.dest.enabled != d.enabled
                            || rt.protocol != protocol
                            || (d.enabled && !rt.status.running);
                        if needs_restart {
                            if let Some(c) = rt.cancel.take() {
                                c.cancel();
                            }
                            rt.status = ListenerStatus::default();
                            if d.enabled {
                                to_start.push(d.clone());
                            }
                        }
                        rt.dest = d;
                        rt.protocol = protocol.clone();
                    }
                    None => {
                        if d.enabled {
                            to_start.push(d.clone());
                        }
                        map.insert(
                            d.id.clone(),
                            DestRuntime {
                                dest: d,
                                cancel: None,
                                status: ListenerStatus::default(),
                                protocol: protocol.clone(),
                                client: None,
                            },
                        );
                    }
                }
            }
        }
        if !to_start.is_empty() {
            // Give the OS a moment to release ports of stopped listeners.
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        for d in to_start {
            self.start_listener(app, d, &protocol).await;
        }
        self.announce_now.notify_one();
    }

    async fn start_listener(&self, app: &App, d: Arc<Destination>, protocol: &str) {
        let n = crate::transfers::cleanup_temp_files(std::path::Path::new(&d.path));
        if n > 0 {
            tracing::info!("removed {n} stale temporary file(s) in {}", d.path);
        }
        let tls = if protocol == "https" {
            match crate::tls::server_config(&d.cert_pem, &d.key_pem) {
                Ok(c) => Some(c),
                Err(e) => {
                    self.set_status(&d.id, false, Some(format!("TLS : {e}")));
                    return;
                }
            }
        } else {
            None
        };
        let client = crate::tls::client_config(&d.cert_pem, &d.key_pem, None)
            .ok()
            .and_then(|cfg| {
                reqwest::Client::builder()
                    .use_preconfigured_tls(cfg)
                    .connect_timeout(Duration::from_secs(3))
                    .timeout(Duration::from_secs(6))
                    .redirect(reqwest::redirect::Policy::none())
                    .no_proxy()
                    .build()
                    .ok()
            });
        let listener = match bind_tcp(d.port) {
            Ok(l) => l,
            Err(e) => {
                let msg = format!("Port TCP {} indisponible : {e}", d.port);
                app.events
                    .problem("error", format!("Destination « {} » : {msg}", d.alias));
                self.set_status(&d.id, false, Some(msg));
                return;
            }
        };
        let cancel = CancellationToken::new();
        {
            let mut map = self.dests.lock();
            if let Some(rt) = map.get_mut(&d.id) {
                rt.cancel = Some(cancel.clone());
                rt.status = ListenerStatus {
                    running: true,
                    error: None,
                };
                rt.client = client;
            }
        }
        let router = crate::protocol::router(app.clone(), d.id.clone());
        tracing::info!(
            "destination « {} » listening on port {} ({protocol}), fingerprint {}",
            d.alias,
            d.port,
            d.fingerprint
        );
        tokio::spawn(crate::net::serve(listener, tls, router, cancel, 128));
    }

    fn set_status(&self, id: &str, running: bool, error: Option<String>) {
        if let Some(rt) = self.dests.lock().get_mut(id) {
            rt.status = ListenerStatus { running, error };
        }
    }

    pub fn stop_all(&self) {
        for rt in self.dests.lock().values_mut() {
            if let Some(c) = rt.cancel.take() {
                c.cancel();
            }
            rt.status.running = false;
        }
        if let Some(c) = self.discovery_cancel.lock().take() {
            c.cancel();
        }
    }

    pub fn restart_discovery(&self, app: &App) {
        if let Some(c) = self.discovery_cancel.lock().take() {
            c.cancel();
        }
        let c = CancellationToken::new();
        *self.discovery_cancel.lock() = Some(c.clone());
        tokio::spawn(crate::discovery::run(app.clone(), c));
    }
}

pub fn bind_tcp(port: u16) -> std::io::Result<tokio::net::TcpListener> {
    let addr: std::net::SocketAddr = ([0, 0, 0, 0], port).into();
    let sock = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::STREAM,
        Some(socket2::Protocol::TCP),
    )?;
    #[cfg(unix)]
    sock.set_reuse_address(true)?;
    sock.set_nonblocking(true)?;
    sock.bind(&addr.into())?;
    sock.listen(256)?;
    tokio::net::TcpListener::from_std(sock.into())
}
