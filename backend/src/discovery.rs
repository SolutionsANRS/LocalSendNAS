//! Centralised multicast discovery for every destination.
//!
//! A single UDP socket (224.0.0.167:53317 by default) is shared by all
//! destinations. Each enabled destination is announced with its own alias,
//! fingerprint and TCP port; LocalSend clients key nearby devices by
//! fingerprint, so several virtual devices behind the same IP address appear
//! as distinct devices. When a client announces itself, every destination
//! answers with an HTTP `/register` request (presenting its own certificate),
//! falling back to a multicast UDP answer.

use crate::config::PROTOCOL_VERSION;
use crate::protocol::PeerInfo;
use crate::runtime::Announced;
use crate::state::App;
use parking_lot::Mutex;
use serde_json::json;
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio_util::sync::CancellationToken;

pub fn announce_message(a: &Announced, announce: bool) -> serde_json::Value {
    let d = &a.dest;
    json!({
        "alias": d.alias,
        "version": PROTOCOL_VERSION,
        "deviceModel": if d.config.device_model.is_empty() { serde_json::Value::Null } else { json!(d.config.device_model) },
        "deviceType": d.config.device_type,
        "fingerprint": d.fingerprint,
        "port": d.port,
        "protocol": a.protocol,
        "download": false,
        "announce": announce,
        "announcement": announce,
    })
}

fn make_socket(
    group: Ipv4Addr,
    port: u16,
    ifaces: &[Ipv4Addr],
) -> std::io::Result<(UdpSocket, Vec<String>)> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    #[cfg(all(unix, not(target_os = "solaris")))]
    {
        let _ = s.set_reuse_port(true);
    }
    s.set_nonblocking(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).into())?;
    s.set_multicast_loop_v4(true)?;
    s.set_multicast_ttl_v4(1)?; // never leave the local network
    let mut joined = Vec::new();
    for i in ifaces {
        match s.join_multicast_v4(&group, i) {
            Ok(()) => joined.push(i.to_string()),
            Err(e) => tracing::warn!("multicast join on {i} failed: {e}"),
        }
    }
    if joined.is_empty() {
        s.join_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED)?;
        joined.push("0.0.0.0".into());
    }
    Ok((UdpSocket::from_std(s.into())?, joined))
}

async fn send_all(
    sock: &UdpSocket,
    group: Ipv4Addr,
    port: u16,
    ifaces: &[Ipv4Addr],
    payload: &[u8],
) -> usize {
    let target = SocketAddr::V4(SocketAddrV4::new(group, port));
    let mut sent = 0;
    let s2 = socket2::SockRef::from(sock);
    if ifaces.is_empty() {
        if sock.send_to(payload, target).await.is_ok() {
            sent += 1;
        }
        return sent;
    }
    for i in ifaces {
        if s2.set_multicast_if_v4(i).is_ok() && sock.send_to(payload, target).await.is_ok() {
            sent += 1;
        }
    }
    sent
}

pub async fn run(app: App, cancel: CancellationToken) {
    loop {
        if cancel.is_cancelled() {
            break;
        }
        let (group, port, interval) = {
            let s = app.settings.read();
            (
                s.multicast_group
                    .parse::<Ipv4Addr>()
                    .unwrap_or(Ipv4Addr::new(224, 0, 0, 167)),
                s.discovery_port,
                s.announce_interval_secs,
            )
        };
        let ifaces = crate::net::local_ipv4();
        let (sock, joined) = match make_socket(group, port, &ifaces) {
            Ok(v) => v,
            Err(e) => {
                let msg = format!("Découverte multicast indisponible (UDP {port}) : {e}");
                app.events.problem("error", msg.clone());
                *app.runtime.discovery.lock() = crate::runtime::DiscoveryStatus {
                    running: false,
                    error: Some(msg),
                    ..Default::default()
                };
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(30)) => continue,
                }
            }
        };
        {
            let mut st = app.runtime.discovery.lock();
            st.running = true;
            st.error = None;
            st.interfaces = joined;
        }
        tracing::info!("multicast discovery on {group}:{port}");
        let sock = Arc::new(sock);
        let responded: Arc<Mutex<HashMap<(String, String), Instant>>> = Arc::default();
        let mut buf = vec![0u8; 8192];
        let mut periodic = tokio::time::interval(Duration::from_secs(interval.max(30)));
        periodic.tick().await;
        let mut burst: Option<(tokio::time::Instant, u8)> =
            Some((tokio::time::Instant::now() + Duration::from_millis(100), 0));
        let mut iface_check = tokio::time::interval(Duration::from_secs(60));
        iface_check.tick().await;
        let restart = loop {
            tokio::select! {
                _ = cancel.cancelled() => break false,
                _ = app.runtime.announce_now.notified() => { burst = Some((tokio::time::Instant::now() + Duration::from_millis(100), 0)); }
                _ = periodic.tick(), if interval > 0 => { announce(&app, &sock, group, port, &ifaces).await; }
                _ = iface_check.tick() => {
                    // Network change (DHCP, new interface): rebuild the socket.
                    if crate::net::local_ipv4() != ifaces { break true; }
                }
                _ = async { tokio::time::sleep_until(burst.map(|b| b.0).unwrap_or_else(tokio::time::Instant::now)).await }, if burst.is_some() => {
                    // LocalSend style burst: 100 ms, 500 ms, 2 s.
                    announce(&app, &sock, group, port, &ifaces).await;
                    let now = tokio::time::Instant::now();
                    burst = match burst.map(|b| b.1) {
                        Some(0) => Some((now + Duration::from_millis(400), 1)),
                        Some(1) => Some((now + Duration::from_millis(1500), 2)),
                        _ => None,
                    };
                }
                r = sock.recv_from(&mut buf) => {
                    let Ok((n, from)) = r else { continue };
                    let Ok(peer) = serde_json::from_slice::<PeerInfo>(&buf[..n]) else { continue };
                    if peer.fingerprint.is_empty() || app.runtime.is_own_fingerprint(&peer.fingerprint) { continue; }
                    app.runtime.discovery.lock().announcements_received += 1;
                    app.runtime.note_nearby(from.ip(), &peer);
                    let wants_answer = peer.announce.unwrap_or(false) || peer.announcement.unwrap_or(false);
                    if wants_answer {
                        answer(&app, &sock, group, port, &ifaces, from, peer, responded.clone());
                    }
                }
            }
        };
        app.runtime.discovery.lock().running = false;
        if !restart {
            break;
        }
    }
}

async fn announce(app: &App, sock: &UdpSocket, group: Ipv4Addr, port: u16, ifaces: &[Ipv4Addr]) {
    let ids = app.runtime.announced();
    let mut total = 0;
    for a in &ids {
        let msg = announce_message(a, true).to_string();
        total += send_all(sock, group, port, ifaces, msg.as_bytes()).await;
    }
    if !ids.is_empty() {
        let mut st = app.runtime.discovery.lock();
        st.announcements_sent += total as u64;
        st.last_announce = Some(crate::db::now_iso());
    }
}

#[allow(clippy::too_many_arguments)]
fn answer(
    app: &App,
    sock: &Arc<UdpSocket>,
    group: Ipv4Addr,
    port: u16,
    ifaces: &[Ipv4Addr],
    from: SocketAddr,
    peer: PeerInfo,
    responded: Arc<Mutex<HashMap<(String, String), Instant>>>,
) {
    let ids = app.runtime.announced();
    let ifaces = ifaces.to_vec();
    for a in ids {
        let key = (peer.fingerprint.clone(), a.dest.id.clone());
        {
            let mut r = responded.lock();
            r.retain(|_, t| t.elapsed() < Duration::from_secs(30));
            if r.get(&key)
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
            {
                continue;
            }
            r.insert(key, Instant::now());
        }
        let sock = sock.clone();
        let peer = peer.clone();
        let ifaces = ifaces.clone();
        tokio::spawn(async move {
            let legacy = peer.version.as_deref().is_none_or(|v| v.starts_with('1'));
            let mut ok = false;
            if !legacy && let (Some(client), Some(pport)) = (&a.client, peer.port) {
                let scheme = if peer.protocol.as_deref() == Some("http") {
                    "http"
                } else {
                    "https"
                };
                let url = format!("{scheme}://{}:{pport}/api/localsend/v2/register", from.ip());
                let mut body = announce_message(&a, false);
                if let Some(o) = body.as_object_mut() {
                    o.remove("announce");
                    o.remove("announcement");
                }
                match client.post(&url).json(&body).send().await {
                    Ok(r) if r.status().is_success() => ok = true,
                    Ok(r) => tracing::debug!("register to {url}: HTTP {}", r.status()),
                    Err(e) => tracing::debug!("register to {url} failed: {e}"),
                }
            }
            if !ok {
                let msg = announce_message(&a, false).to_string();
                send_all(&sock, group, port, &ifaces, msg.as_bytes()).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::destinations::{Destination, DestinationConfig};

    #[test]
    fn announce_fields() {
        let d = Destination {
            id: "x".into(),
            alias: "NAS - Photos".into(),
            path: "/".into(),
            enabled: true,
            port: 53318,
            fingerprint: "ABC".into(),
            config: DestinationConfig::default(),
            created_at: String::new(),
            updated_at: String::new(),
            cert_pem: String::new(),
            key_pem: String::new(),
        };
        let a = Announced {
            dest: Arc::new(d),
            protocol: "https".into(),
            client: None,
        };
        let m = announce_message(&a, true);
        assert_eq!(m["alias"], "NAS - Photos");
        assert_eq!(m["port"], 53318);
        assert_eq!(m["fingerprint"], "ABC");
        assert_eq!(m["protocol"], "https");
        assert_eq!(m["announce"], true);
        assert_eq!(m["deviceType"], "server");
        assert_eq!(m["download"], false);
        // round-trips into the structure LocalSend clients parse
        let p: PeerInfo = serde_json::from_value(m).unwrap();
        assert_eq!(p.port, Some(53318));
    }
}
