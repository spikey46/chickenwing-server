// Passwords (argon2id), session tokens (random, only their hash is stored), TOTP with
// recovery codes, and the extractor that turns a cookie or bearer token into a user.
// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{App, db::now, error::{Error, Result, bad, forbidden, unauthorized}};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::{extract::FromRequestParts, http::{header, request::Parts, StatusCode}};
use rand::{Rng, RngCore, rngs::OsRng};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use totp_rs::{Algorithm, Secret, TOTP};

pub const COOKIE: &str = "cw_session";
/// Web sessions end after 12 hours, app tokens after 90 days.
pub const WEB_TTL: i64 = 12 * 3600;
pub const APP_TTL: i64 = 90 * 86400;

pub fn hash_password(p: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(p.as_bytes(), &salt).map(|h| h.to_string()).map_err(|_| bad("Could not hash the password"))
}

pub fn verify_password(p: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| Argon2::default().verify_password(p.as_bytes(), &h).is_ok())
}

pub fn token() -> String {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn digest(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|x| format!("{x:02x}")).collect()
}

pub fn new_session(c: &Connection, user: i64, kind: &str, label: &str) -> Result<String> {
    let t = token();
    let ttl = if kind == "app" { APP_TTL } else { WEB_TTL };
    let label: String = label.chars().filter(|c| !c.is_control()).take(100).collect();
    c.execute("DELETE FROM sessions WHERE expires < ?1", [now()])?;
    c.execute("INSERT INTO sessions(hash,user_id,kind,label,created,last_seen,expires) VALUES(?1,?2,?3,?4,?5,?5,?6)",
        (digest(&t), user, kind, label, now(), now() + ttl))?;
    Ok(t)
}

pub fn totp(secret_b32: &str, account: &str) -> Result<TOTP> {
    let bytes = Secret::Encoded(secret_b32.to_string()).to_bytes().map_err(|_| bad("Bad 2FA secret"))?;
    TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, Some("ChickenWing".into()), account.replace(':', "")).map_err(|_| bad("Bad 2FA secret"))
}

pub fn new_secret() -> String {
    Secret::generate_secret().to_encoded().to_string()
}

/// Accepts the current code (one step of clock drift), each step only once, or a recovery code.
pub fn check_second_factor(c: &Connection, user: i64, code: &str) -> Result<bool> {
    let (secret, email, last): (String, String, i64) =
        c.query_row("SELECT totp_secret, email, totp_last FROM users WHERE id=?1", [user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let code = code.trim().replace(' ', "");
    let t = totp(&secret, &email)?;
    let step = now() / 30;
    for s in [step - 1, step, step + 1] {
        if s > last && t.generate((s * 30) as u64) == code {
            c.execute("UPDATE users SET totp_last=?1 WHERE id=?2", (s, user))?;
            return Ok(true);
        }
    }
    Ok(c.execute("DELETE FROM recovery WHERE user_id=?1 AND hash=?2", (user, digest(&code.to_lowercase())))? > 0)
}

/// Eight single-use codes; only their hashes are kept.
pub fn new_recovery_codes(c: &Connection, user: i64) -> Result<Vec<String>> {
    c.execute("DELETE FROM recovery WHERE user_id=?1", [user])?;
    let alphabet = b"abcdefghjkmnpqrstuvwxyz23456789";
    (0..8).map(|_| {
        let code: String = (0..10).map(|_| alphabet[OsRng.gen_range(0..alphabet.len())] as char).collect();
        c.execute("INSERT INTO recovery(user_id,hash) VALUES(?1,?2)", (user, digest(&code)))?;
        Ok(code)
    }).collect()
}

#[derive(Clone, Debug)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub is_admin: bool,
    pub totp: bool,
    pub session: i64,
}

impl User {
    pub fn admin(&self) -> Result<()> {
        if self.is_admin { Ok(()) } else { Err(forbidden()) }
    }
}

fn presented(parts: &Parts) -> Option<String> {
    if let Some(b) = parts.headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")) {
        return Some(b.to_string());
    }
    parts.headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';'))
        .find_map(|p| p.trim().strip_prefix(COOKIE).and_then(|r| r.strip_prefix('=')).map(str::to_string))
}

impl FromRequestParts<App> for User {
    type Rejection = Error;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let t = presented(parts).ok_or_else(unauthorized)?;
        let c = app.db();
        let u = c.query_row(
            "SELECT u.id,u.email,u.name,u.is_admin,u.totp_enabled,s.id FROM sessions s JOIN users u ON u.id=s.user_id
             WHERE s.hash=?1 AND s.expires>?2 AND u.disabled=0",
            (digest(&t), now()),
            |r| Ok(User { id: r.get(0)?, email: r.get(1)?, name: r.get(2)?, is_admin: r.get(3)?, totp: r.get(4)?, session: r.get(5)? }),
        ).map_err(|_| Error(StatusCode::UNAUTHORIZED, "Your session has ended, sign in again".into()))?;
        c.execute("UPDATE sessions SET last_seen=?1 WHERE id=?2", (now(), u.session))?;
        Ok(u)
    }
}
