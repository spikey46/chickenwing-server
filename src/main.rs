// ChickenWing Server: shared SSH host lists with users, teams and access rights.
// It stores where to connect, never passwords or keys.
// SPDX-License-Identifier: AGPL-3.0-or-later
mod api;
mod auth;
mod db;
mod error;
mod validate;

use axum::{http::{HeaderName, HeaderValue}, Router};
use std::{collections::HashMap, net::SocketAddr, sync::{Arc, Mutex, MutexGuard}};
use tower_http::{services::{ServeDir, ServeFile}, set_header::SetResponseHeaderLayer};

#[derive(Clone)]
pub struct App {
    db: Arc<Mutex<rusqlite::Connection>>,
    /// Failed sign-ins per "ip e-mail": (count, start of the window).
    pub failures: Arc<Mutex<HashMap<String, (u32, i64)>>>,
    pub secure_cookie: bool,
    pub trust_proxy: bool,
    pub public_url: String,
}

impl App {
    pub fn new(db: rusqlite::Connection) -> Self {
        App { db: Arc::new(Mutex::new(db)), failures: Default::default(), secure_cookie: true, trust_proxy: false, public_url: String::new() }
    }
    pub fn db(&self) -> MutexGuard<'_, rusqlite::Connection> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }
}

pub fn router(app: App, web_dir: &str) -> Router {
    let header = |k: &'static str, v: &'static str| SetResponseHeaderLayer::if_not_present(HeaderName::from_static(k), HeaderValue::from_static(v));
    Router::new()
        .nest("/api", api::router())
        .fallback_service(ServeDir::new(web_dir).fallback(ServeFile::new(format!("{web_dir}/index.html"))))
        .layer(header("content-security-policy", "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'"))
        .layer(header("x-content-type-options", "nosniff"))
        .layer(header("referrer-policy", "no-referrer"))
        .layer(header("cache-control", "no-store"))
        .with_state(app)
}

/// First start: no users yet, so print a one-time link that creates the administrator.
fn bootstrap(app: &App, email: &str) {
    let c = app.db();
    let users: i64 = c.query_row("SELECT count(*) FROM users", [], |r| r.get(0)).unwrap_or(0);
    if users > 0 {
        return;
    }
    let t = auth::token();
    let _ = c.execute("DELETE FROM invites", []);
    if c.execute("INSERT INTO invites(hash,email,is_admin,created,expires) VALUES(?1,?2,1,?3,?4)",
        (auth::digest(&t), email, db::now(), db::now() + 86400)).is_ok() {
        println!("No users yet. Create the administrator (valid 24 h):\n  {}/#/invite/{t}", app.public_url);
    }
}

/// Ctrl+C, or SIGTERM as `docker stop` sends it.
async fn stopped() {
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
    tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = term.recv() => {} }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
    let listen = env("CW_LISTEN", "127.0.0.1:8080");
    let mut app = App::new(db::open(&env("CW_DB", "chickenwing.db"))?);
    app.secure_cookie = env("CW_INSECURE_COOKIE", "0") != "1";
    app.trust_proxy = env("CW_TRUST_PROXY", "0") == "1";
    app.public_url = env("CW_PUBLIC_URL", &format!("http://{listen}")).trim_end_matches('/').to_string();
    bootstrap(&app, &env("CW_ADMIN_EMAIL", "admin@localhost"));
    let service = router(app, &env("CW_WEB", "web/dist")).into_make_service_with_connect_info::<SocketAddr>();
    let listener = tokio::net::TcpListener::bind(&listen).await?;
    println!("ChickenWing Server on http://{listen}");
    axum::serve(listener, service).with_graceful_shutdown(stopped()).await?;
    Ok(())
}
