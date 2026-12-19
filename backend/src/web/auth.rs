//! Administration authentication: 6-digit access code (Argon2id hash), server-side
//! sessions (HttpOnly cookie), CSRF token, login throttling.

use super::ApiError;
use crate::db::now_unix;
use crate::state::App;
use argon2::Argon2;
use argon2::password_hash::{
    PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng,
};
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{Method, header};
use parking_lot::Mutex;
use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

pub const COOKIE: &str = "lsn_session";

#[derive(Default)]
pub struct AuthState {
    failures: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    global: Mutex<(u32, Option<Instant>)>,
    gate: Mutex<()>,
}

/// All addresses together: with 10^6 codes this keeps guessing out of reach
/// even for someone who changes address at each attempt.
const GLOBAL_MAX: u32 = 20;
const GLOBAL_WINDOW: Duration = Duration::from_secs(3600);

impl AuthState {
    /// Returns the remaining lock time if this IP must wait.
    pub fn locked(&self, ip: IpAddr) -> Option<Duration> {
        let mut f = self.failures.lock();
        f.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(3600));
        if let Some((n, t)) = f.get(&ip)
            && *n >= 5
        {
            // 1 min after 5 failures, doubling up to 1 hour
            let lock = Duration::from_secs(60u64 << (n - 5).min(6)).min(Duration::from_secs(3600));
            if t.elapsed() < lock {
                return Some(lock - t.elapsed());
            }
        }
        let g = self.global.lock();
        if g.0 >= GLOBAL_MAX
            && let Some(t) = g.1
            && t.elapsed() < GLOBAL_WINDOW
        {
            return Some(GLOBAL_WINDOW - t.elapsed());
        }
        None
    }

    /// Start an attempt: refused while locked, otherwise counted as a failure
    /// until `success` is called. Counting first prevents a burst of parallel
    /// requests from testing many codes at once.
    pub fn begin(&self, ip: IpAddr) -> Result<(), Duration> {
        let _one = self.gate.lock();
        if let Some(wait) = self.locked(ip) {
            return Err(wait);
        }
        self.failure(ip);
        Ok(())
    }

    fn failure(&self, ip: IpAddr) {
        let mut f = self.failures.lock();
        let e = f.entry(ip).or_insert((0, Instant::now()));
        e.0 += 1;
        e.1 = Instant::now();
        let mut g = self.global.lock();
        if g.1.is_none_or(|t| t.elapsed() > GLOBAL_WINDOW) {
            *g = (0, Some(Instant::now()));
        }
        g.0 += 1;
    }

    pub fn success(&self, ip: IpAddr) {
        self.failures.lock().remove(&ip);
        let mut g = self.global.lock();
        g.0 = g.0.saturating_sub(1);
    }
}

pub fn hash_password(pw: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("{e}"))
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

pub fn validate_code(code: &str) -> Result<(), ApiError> {
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::bad(
            "code_policy",
            "Le code doit contenir exactement 6 chiffres.",
        ));
    }
    Ok(())
}

/// False after an update from a version that used a user name and a password.
pub fn code_is_set(db: &crate::db::Db) -> bool {
    matches!(db.get_setting("admin_code"), Ok(Some(v)) if v == "1")
}

pub fn random_hex(n: usize) -> String {
    use rand::RngCore;
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

fn token_hash(t: &str) -> String {
    hex::encode(Sha256::digest(t.as_bytes()))
}

/// Create a session; returns (token, csrf).
pub fn create_session(
    app: &App,
    user_id: i64,
    ip: &str,
    ua: &str,
) -> anyhow::Result<(String, String)> {
    let token = random_hex(32);
    let csrf = random_hex(24);
    let now = now_unix();
    let exp = now + app.settings.read().session_hours as i64 * 3600;
    let th = token_hash(&token);
    let ua: String = ua.chars().take(200).collect();
    app.db.with(|c| {
        c.execute("DELETE FROM web_sessions WHERE expires_at < ?1", [now])?;
        c.execute(
            "INSERT INTO web_sessions(token_hash,user_id,csrf,created_at,expires_at,last_seen,ip,user_agent) VALUES(?1,?2,?3,?4,?5,?4,?6,?7)",
            params![th, user_id, csrf, now, exp, ip, ua],
        )?;
        Ok(())
    })?;
    Ok((token, csrf))
}

pub fn destroy_session(app: &App, token: &str) {
    let th = token_hash(token);
    let _ = app.db.with(|c| {
        c.execute("DELETE FROM web_sessions WHERE token_hash=?1", [th])?;
        Ok(())
    });
}

pub fn cookie_value(parts: &Parts) -> Option<String> {
    parts
        .headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|kv| {
            let (k, v) = kv.trim().split_once('=')?;
            (k == COOKIE).then(|| v.to_string())
        })
}

pub fn set_cookie(token: &str, secure: bool, max_age: i64) -> String {
    format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{}",
        if secure { "; Secure" } else { "" }
    )
}

/// Authenticated administrator. For state-changing methods the CSRF header
/// must match the session token and the Origin (when sent) must match Host.
#[derive(Clone, Debug)]
pub struct Admin {
    pub user_id: i64,
    pub username: String,
    pub csrf: String,
}

impl FromRequestParts<App> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Self::Rejection> {
        let token = cookie_value(parts).ok_or_else(ApiError::unauthorized)?;
        let th = token_hash(&token);
        let now = now_unix();
        let row: Option<(i64, String, i64, i64, String)> = app
            .db
            .with(|c| {
                Ok(c.query_row(
                    "SELECT s.user_id, s.csrf, s.expires_at, s.last_seen, u.username FROM web_sessions s JOIN users u ON u.id=s.user_id WHERE s.token_hash=?1",
                    [&th],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?)
            })
            .map_err(ApiError::internal)?;
        let Some((user_id, csrf, expires, last_seen, username)) = row else {
            return Err(ApiError::unauthorized());
        };
        if expires < now {
            destroy_session(app, &token);
            return Err(ApiError::unauthorized());
        }
        if !matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS) {
            let sent = parts
                .headers
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if sent.is_empty() || sent != csrf {
                return Err(ApiError::new(
                    403,
                    "csrf",
                    "Jeton CSRF invalide. Rechargez la page.",
                ));
            }
            if let Some(origin) = parts
                .headers
                .get(header::ORIGIN)
                .and_then(|v| v.to_str().ok())
            {
                let host = parts
                    .headers
                    .get(header::HOST)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let ohost = origin.split("://").nth(1).unwrap_or("");
                if ohost != host {
                    return Err(ApiError::new(403, "origin", "Origine refusée."));
                }
            }
        }
        if now - last_seen > 60 {
            // sliding expiration
            let exp = now + app.settings.read().session_hours as i64 * 3600;
            let _ = app.db.with(|c| {
                c.execute(
                    "UPDATE web_sessions SET last_seen=?2, expires_at=?3 WHERE token_hash=?1",
                    params![th, now, exp],
                )?;
                Ok(())
            });
        }
        Ok(Admin {
            user_id,
            username,
            csrf,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hashing() {
        let h = hash_password("correct horse").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("correct horse", &h));
        assert!(!verify_password("wrong", &h));
        assert!(!verify_password("x", "not a hash"));
    }

    #[test]
    fn code_format() {
        assert!(validate_code("012345").is_ok());
        for bad in ["", "12345", "1234567", "12a456", "１２３４５６"] {
            assert!(validate_code(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn attempts_are_limited_across_addresses() {
        let a = AuthState::default();
        let ok = (0..100u8)
            .filter(|i| a.begin(IpAddr::from([10, 0, 0, *i])).is_ok())
            .count();
        assert_eq!(ok as u32, GLOBAL_MAX);
        // successful sign-ins are not counted
        let b = AuthState::default();
        let ip = IpAddr::from([10, 0, 0, 1]);
        for _ in 0..100 {
            b.begin(ip).unwrap();
            b.success(ip);
        }
    }

    #[test]
    fn throttling() {
        let a = AuthState::default();
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        for _ in 0..4 {
            a.failure(ip);
        }
        assert!(a.locked(ip).is_none());
        a.failure(ip);
        assert!(a.locked(ip).is_some());
        a.success(ip);
        assert!(a.locked(ip).is_none());
    }
}
