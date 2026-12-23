// Sign in and out, accepting an invitation, and everything about your own account.
use crate::{App, auth::{self, User}, db::{audit, now}, error::{Error, Result, bad, not_found}, validate};
use axum::{Json, extract::{ConnectInfo, Path, State}, http::{HeaderMap, StatusCode, header}, response::{IntoResponse, Response}};
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;

const MAX_FAILURES: u32 = 10;
const WINDOW: i64 = 15 * 60;

#[derive(Deserialize)]
pub struct Login {
    email: String,
    password: String,
    #[serde(default)]
    code: String,
    /// "app" = a long-lived token in the answer instead of a cookie.
    #[serde(default)]
    client: String,
    #[serde(default)]
    device: String,
}

fn cookie(app: &App, value: &str, max_age: i64) -> String {
    format!("{}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{}", auth::COOKIE, if app.secure_cookie { "; Secure" } else { "" })
}

pub async fn login(State(app): State<App>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, Json(l): Json<Login>) -> Result<Response> {
    // behind a reverse proxy the last X-Forwarded-For entry is the one the proxy added
    let ip = app.trust_proxy.then(|| headers.get("x-forwarded-for")?.to_str().ok()?.rsplit(',').next().map(|s| s.trim().to_string())).flatten()
        .unwrap_or_else(|| peer.ip().to_string());
    let email = l.email.trim().to_lowercase();
    let key = format!("{ip} {email}");
    {
        let mut f = app.failures.lock().unwrap_or_else(|p| p.into_inner());
        f.retain(|_, (_, start)| now() - *start < WINDOW);
        if f.get(&key).is_some_and(|(n, _)| *n >= MAX_FAILURES) {
            return Err(Error(StatusCode::TOO_MANY_REQUESTS, "Too many attempts, try again in 15 minutes".into()));
        }
    }
    let fail = || {
        app.failures.lock().unwrap_or_else(|p| p.into_inner()).entry(key.clone()).or_insert((0, now())).0 += 1;
        audit(&app.db(), &email, "login failed", &ip);
    };
    let found: Option<(i64, String, bool)> = app.db()
        .query_row("SELECT id,password,totp_enabled FROM users WHERE email=?1 AND disabled=0", [&email], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .ok();
    let password = l.password.clone();
    // argon2 is slow on purpose: off the async threads; unknown users cost the same time
    let hash = found.as_ref().map(|f| f.1.clone());
    let ok = tokio::task::spawn_blocking(move || match hash {
        Some(h) => auth::verify_password(&password, &h),
        None => { let _ = auth::hash_password(&password); false }
    }).await.unwrap_or(false);
    let Some((id, _, totp)) = found.filter(|_| ok) else {
        fail();
        return Err(Error(StatusCode::UNAUTHORIZED, "Wrong e-mail or password".into()));
    };
    if totp {
        if l.code.trim().is_empty() {
            return Ok((StatusCode::UNAUTHORIZED, Json(json!({ "error": "Enter your 2FA code", "totp_required": true }))).into_response());
        }
        let good = auth::check_second_factor(&app.db(), id, &l.code)?;
        if !good {
            fail();
            return Ok((StatusCode::UNAUTHORIZED, Json(json!({ "error": "Wrong 2FA code", "totp_required": true }))).into_response());
        }
    }
    app.failures.lock().unwrap_or_else(|p| p.into_inner()).remove(&key);
    let c = app.db();
    let kind = if l.client == "app" { "app" } else { "web" };
    let device = if l.device.is_empty() { headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").to_string() } else { l.device };
    let t = auth::new_session(&c, id, kind, &device)?;
    audit(&c, &email, "login", &format!("{kind} from {ip}"));
    Ok(if kind == "app" {
        Json(json!({ "token": t })).into_response()
    } else {
        ([(header::SET_COOKIE, cookie(&app, &t, auth::WEB_TTL))], Json(json!({}))).into_response()
    })
}

pub async fn logout(State(app): State<App>, u: User) -> Result<Response> {
    app.db().execute("DELETE FROM sessions WHERE id=?1", [u.session])?;
    Ok(([(header::SET_COOKIE, cookie(&app, "", 0))], Json(json!({}))).into_response())
}

#[derive(Deserialize)]
pub struct Invite {
    token: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    password: String,
}

fn invite(c: &rusqlite::Connection, token: &str) -> Result<(i64, String, bool)> {
    c.query_row("SELECT id,email,is_admin FROM invites WHERE hash=?1 AND expires>?2", (auth::digest(token), now()), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| bad("This invitation is not valid any more"))
}

pub async fn invite_info(State(app): State<App>, Json(i): Json<Invite>) -> Result<Json<serde_json::Value>> {
    let (_, email, admin) = invite(&app.db(), &i.token)?;
    Ok(Json(json!({ "email": email, "admin": admin })))
}

pub async fn invite_accept(State(app): State<App>, Json(i): Json<Invite>) -> Result<Json<serde_json::Value>> {
    invite(&app.db(), &i.token)?;
    validate::name("Name", &i.name)?;
    validate::password(&i.password)?;
    let hash = auth::hash_password(&i.password)?;
    let c = app.db();
    let (id, email, admin) = invite(&c, &i.token)?; // still unused?
    c.execute("INSERT INTO users(email,name,password,is_admin,created) VALUES(?1,?2,?3,?4,?5)", (&email, i.name.trim(), hash, admin, now()))?;
    c.execute("DELETE FROM invites WHERE id=?1", [id])?;
    audit(&c, &email, "account created", if admin { "administrator" } else { "" });
    Ok(Json(json!({ "email": email })))
}

pub async fn me(u: User) -> Json<serde_json::Value> {
    Json(json!({ "id": u.id, "email": u.email, "name": u.name, "is_admin": u.is_admin, "totp": u.totp }))
}

#[derive(Deserialize)]
pub struct Secret {
    #[serde(default)]
    password: String,
    #[serde(default)]
    new: String,
    #[serde(default)]
    code: String,
}

fn confirm_password(app: &App, user: i64, password: &str) -> Result<()> {
    let hash: String = app.db().query_row("SELECT password FROM users WHERE id=?1", [user], |r| r.get(0))?;
    if auth::verify_password(password, &hash) { Ok(()) } else { Err(bad("Wrong password")) }
}

/// Signs out every other session, app tokens included.
pub async fn change_password(State(app): State<App>, u: User, Json(s): Json<Secret>) -> Result<Json<serde_json::Value>> {
    confirm_password(&app, u.id, &s.password)?;
    validate::password(&s.new)?;
    let hash = auth::hash_password(&s.new)?;
    let c = app.db();
    c.execute("UPDATE users SET password=?1 WHERE id=?2", (hash, u.id))?;
    c.execute("DELETE FROM sessions WHERE user_id=?1 AND id<>?2", (u.id, u.session))?;
    audit(&c, &u.email, "password changed", "");
    Ok(Json(json!({})))
}

pub async fn totp_start(State(app): State<App>, u: User) -> Result<Json<serde_json::Value>> {
    if u.totp {
        return Err(bad("2FA is already on"));
    }
    let secret = auth::new_secret();
    let qr = auth::totp(&secret, &u.email)?.get_qr_base64().map_err(|_| bad("Could not draw the QR code"))?;
    app.db().execute("UPDATE users SET totp_secret=?1 WHERE id=?2", (&secret, u.id))?;
    Ok(Json(json!({ "secret": secret, "qr": qr })))
}

pub async fn totp_enable(State(app): State<App>, u: User, Json(s): Json<Secret>) -> Result<Json<serde_json::Value>> {
    let c = app.db();
    if u.totp || !auth::check_second_factor(&c, u.id, &s.code).map_err(|_| bad("Start 2FA setup first"))? {
        return Err(bad("Wrong code"));
    }
    c.execute("UPDATE users SET totp_enabled=1 WHERE id=?1", [u.id])?;
    let codes = auth::new_recovery_codes(&c, u.id)?;
    audit(&c, &u.email, "2FA on", "");
    Ok(Json(json!({ "recovery": codes })))
}

pub async fn totp_disable(State(app): State<App>, u: User, Json(s): Json<Secret>) -> Result<Json<serde_json::Value>> {
    confirm_password(&app, u.id, &s.password)?;
    let c = app.db();
    c.execute("UPDATE users SET totp_enabled=0, totp_secret=NULL WHERE id=?1", [u.id])?;
    c.execute("DELETE FROM recovery WHERE user_id=?1", [u.id])?;
    audit(&c, &u.email, "2FA off", "");
    Ok(Json(json!({})))
}

pub async fn sessions(State(app): State<App>, u: User) -> Result<Json<serde_json::Value>> {
    let c = app.db();
    let mut q = c.prepare("SELECT id,kind,label,created,last_seen,expires FROM sessions WHERE user_id=?1 AND expires>?2 ORDER BY last_seen DESC")?;
    let list: Vec<_> = q.query_map((u.id, now()), |r| Ok(json!({
        "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "label": r.get::<_, String>(2)?,
        "created": r.get::<_, i64>(3)?, "last_seen": r.get::<_, i64>(4)?, "expires": r.get::<_, i64>(5)?,
        "current": r.get::<_, i64>(0)? == u.session })))?.collect::<rusqlite::Result<_>>()?;
    Ok(Json(json!(list)))
}

pub async fn revoke_session(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<serde_json::Value>> {
    if app.db().execute("DELETE FROM sessions WHERE id=?1 AND user_id=?2", (id, u.id))? == 0 {
        return Err(not_found());
    }
    Ok(Json(json!({})))
}
