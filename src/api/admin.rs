// Administrators: users, invitations, teams with their access, and the audit log.
use crate::{App, auth::{self, User}, db::{audit as log, now}, error::{Result, bad, not_found}, validate};
use axum::{Json, extract::{Path, State}};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};

pub async fn users(State(app): State<App>, u: User) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    let mut q = c.prepare("SELECT id,email,name,is_admin,disabled,totp_enabled,(SELECT max(last_seen) FROM sessions WHERE user_id=users.id) FROM users ORDER BY email")?;
    let list: Vec<Value> = q.query_map([], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "email": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?,
        "is_admin": r.get::<_, bool>(3)?, "disabled": r.get::<_, bool>(4)?, "totp": r.get::<_, bool>(5)?, "last_seen": r.get::<_, Option<i64>>(6)? })))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Json(json!(list)))
}

#[derive(Deserialize)]
pub struct UserChange {
    is_admin: Option<bool>,
    disabled: Option<bool>,
    #[serde(default)]
    reset_2fa: bool,
}

/// There must always be an administrator who can sign in.
fn keeps_an_admin(c: &Connection, losing: i64) -> Result<()> {
    let others: i64 = c.query_row("SELECT count(*) FROM users WHERE is_admin=1 AND disabled=0 AND id<>?1", [losing], |r| r.get(0))?;
    if others == 0 { Err(bad("That is the last administrator")) } else { Ok(()) }
}

pub async fn update_user(State(app): State<App>, u: User, Path(id): Path<i64>, Json(ch): Json<UserChange>) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    let email: String = c.query_row("SELECT email FROM users WHERE id=?1", [id], |r| r.get(0))?;
    if ch.is_admin == Some(false) || ch.disabled == Some(true) { keeps_an_admin(&c, id)?; }
    if let Some(a) = ch.is_admin { c.execute("UPDATE users SET is_admin=?1 WHERE id=?2", (a, id))?; }
    if let Some(d) = ch.disabled {
        c.execute("UPDATE users SET disabled=?1 WHERE id=?2", (d, id))?;
        if d { c.execute("DELETE FROM sessions WHERE user_id=?1", [id])?; }
    }
    if ch.reset_2fa {
        c.execute("UPDATE users SET totp_enabled=0, totp_secret=NULL WHERE id=?1", [id])?;
        c.execute("DELETE FROM recovery WHERE user_id=?1", [id])?;
        c.execute("DELETE FROM sessions WHERE user_id=?1", [id])?;
    }
    log(&c, &u.email, "user changed", &format!("{email}: admin={:?} disabled={:?} reset_2fa={}", ch.is_admin, ch.disabled, ch.reset_2fa));
    Ok(Json(json!({})))
}

pub async fn delete_user(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    keeps_an_admin(&c, id)?;
    let email: String = c.query_row("SELECT email FROM users WHERE id=?1", [id], |r| r.get(0))?;
    c.execute("DELETE FROM users WHERE id=?1", [id])?;
    log(&c, &u.email, "user deleted", &email);
    Ok(Json(json!({})))
}

pub async fn invites(State(app): State<App>, u: User) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    let mut q = c.prepare("SELECT id,email,is_admin,expires FROM invites WHERE expires>?1 ORDER BY email")?;
    let list: Vec<Value> = q.query_map([now()], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "email": r.get::<_, String>(1)?, "is_admin": r.get::<_, bool>(2)?, "expires": r.get::<_, i64>(3)? })))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Json(json!(list)))
}

#[derive(Deserialize)]
pub struct NewInvite {
    email: String,
    #[serde(default)]
    is_admin: bool,
}

/// Returns the link once; the administrator passes it on (no mail server needed).
pub async fn create_invite(State(app): State<App>, u: User, Json(n): Json<NewInvite>) -> Result<Json<Value>> {
    u.admin()?;
    let email = n.email.trim().to_lowercase();
    validate::email(&email)?;
    let c = app.db();
    let taken: bool = c.query_row("SELECT count(*)>0 FROM users WHERE email=?1", [&email], |r| r.get(0))?;
    if taken { return Err(bad("That user already exists")); }
    let t = auth::token();
    c.execute("DELETE FROM invites WHERE email=?1", [&email])?;
    c.execute("INSERT INTO invites(hash,email,is_admin,created,expires) VALUES(?1,?2,?3,?4,?5)", (auth::digest(&t), &email, n.is_admin, now(), now() + 7 * 86400))?;
    log(&c, &u.email, "invited", &email);
    Ok(Json(json!({ "link": format!("{}/#/invite/{t}", app.public_url) })))
}

pub async fn delete_invite(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    u.admin()?;
    app.db().execute("DELETE FROM invites WHERE id=?1", [id])?;
    Ok(Json(json!({})))
}

pub async fn teams(State(app): State<App>, u: User) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    let mut q = c.prepare("SELECT id,name FROM teams ORDER BY name")?;
    let teams: Vec<(i64, String)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut members = c.prepare("SELECT user_id FROM members WHERE team_id=?1")?;
    let mut grants = c.prepare("SELECT group_id,can_edit FROM grants WHERE team_id=?1")?;
    let mut out = Vec::new();
    for (id, name) in teams {
        let m: Vec<i64> = members.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let g: Vec<Value> = grants.query_map([id], |r| Ok(json!({ "group_id": r.get::<_, i64>(0)?, "can_edit": r.get::<_, bool>(1)? })))?.collect::<rusqlite::Result<_>>()?;
        out.push(json!({ "id": id, "name": name, "members": m, "grants": g }));
    }
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
pub struct Grant {
    group_id: i64,
    #[serde(default)]
    can_edit: bool,
}

#[derive(Deserialize)]
pub struct Team {
    name: String,
    #[serde(default)]
    members: Vec<i64>,
    #[serde(default)]
    grants: Vec<Grant>,
}

fn save_team(c: &Connection, id: i64, t: &Team) -> Result<()> {
    c.execute("DELETE FROM members WHERE team_id=?1", [id])?;
    c.execute("DELETE FROM grants WHERE team_id=?1", [id])?;
    for m in &t.members { c.execute("INSERT OR IGNORE INTO members(team_id,user_id) VALUES(?1,?2)", (id, m))?; }
    for g in &t.grants { c.execute("INSERT OR REPLACE INTO grants(team_id,group_id,can_edit) VALUES(?1,?2,?3)", (id, g.group_id, g.can_edit))?; }
    Ok(())
}

pub async fn create_team(State(app): State<App>, u: User, Json(t): Json<Team>) -> Result<Json<Value>> {
    u.admin()?;
    validate::name("Team name", &t.name)?;
    let c = app.db();
    let tx = c.unchecked_transaction()?;
    tx.execute("INSERT INTO teams(name) VALUES(?1)", [t.name.trim()])?;
    let id = tx.last_insert_rowid();
    save_team(&tx, id, &t)?;
    log(&tx, &u.email, "team added", &t.name);
    tx.commit()?;
    Ok(Json(json!({ "id": id })))
}

pub async fn update_team(State(app): State<App>, u: User, Path(id): Path<i64>, Json(t): Json<Team>) -> Result<Json<Value>> {
    u.admin()?;
    validate::name("Team name", &t.name)?;
    let c = app.db();
    let tx = c.unchecked_transaction()?;
    if tx.execute("UPDATE teams SET name=?1 WHERE id=?2", (t.name.trim(), id))? == 0 { return Err(not_found()); }
    save_team(&tx, id, &t)?;
    log(&tx, &u.email, "team changed", &format!("{}: {} members, {} grants", t.name, t.members.len(), t.grants.len()));
    tx.commit()?;
    Ok(Json(json!({})))
}

pub async fn delete_team(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    let name: String = c.query_row("SELECT name FROM teams WHERE id=?1", [id], |r| r.get(0))?;
    c.execute("DELETE FROM teams WHERE id=?1", [id])?;
    log(&c, &u.email, "team deleted", &name);
    Ok(Json(json!({})))
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Level { None, View, Edit }

#[derive(Deserialize)]
pub struct Share {
    id: i64,
    level: Level,
}

/// Who one group is shared with. A side that is left out keeps what it has.
#[derive(Deserialize)]
pub struct Sharing {
    users: Option<Vec<Share>>,
    teams: Option<Vec<Share>>,
}

fn level(can_edit: Option<bool>) -> &'static str {
    match can_edit { Some(true) => "edit", Some(false) => "view", Option::None => "none" }
}

/// For every user and team: what this group gives them directly, and what they already have
/// through a parent group or a team.
pub async fn sharing(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    // this group and its parents, nearest first
    let mut q = c.prepare("WITH RECURSIVE up(id,parent,name,depth) AS (
        SELECT id,parent,name,0 FROM groups WHERE id=?1
        UNION ALL SELECT g.id,g.parent,g.name,up.depth+1 FROM groups g JOIN up ON g.id=up.parent WHERE up.depth<100)
        SELECT id,name FROM up ORDER BY depth")?;
    let chain: Vec<(i64, String)> = q.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    if chain.is_empty() { return Err(not_found()); }

    let pairs = |sql: &str, a: i64| -> Result<Vec<(i64, bool)>> {
        let mut q = c.prepare(sql)?;
        Ok(q.query_map([a], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
    };
    let mut q = c.prepare("SELECT id,name FROM teams ORDER BY name")?;
    let team_names: Vec<(i64, String)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut teams = Vec::new();
    // team id -> best access it has to this group (its own grant or a parent's)
    let mut through = std::collections::HashMap::new();
    for (tid, name) in &team_names {
        let grants = pairs("SELECT group_id,can_edit FROM grants WHERE team_id=?1", *tid)?;
        let direct = grants.iter().find(|g| g.0 == id).map(|g| g.1);
        let above: Vec<(bool, &str)> = chain.iter().skip(1).filter_map(|(gid, n)| grants.iter().find(|g| g.0 == *gid).map(|g| (g.1, n.as_str()))).collect();
        if let Some(best) = direct.into_iter().chain(above.iter().map(|a| a.0)).max() {
            through.insert(*tid, (best, name.clone()));
        }
        let note = above.iter().max_by_key(|a| a.0).map(|a| format!("{} from {}", level(Some(a.0)), a.1));
        teams.push(json!({ "id": tid, "name": name, "level": level(direct), "also": note }));
    }

    let mut q = c.prepare("SELECT id,name,email,is_admin FROM users WHERE disabled=0 ORDER BY name COLLATE NOCASE")?;
    let people: Vec<(i64, String, String, bool)> = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut users = Vec::new();
    for (uid, name, email, admin) in people {
        let grants = pairs("SELECT group_id,can_edit FROM user_grants WHERE user_id=?1", uid)?;
        let direct = grants.iter().find(|g| g.0 == id).map(|g| g.1);
        let mut also: Vec<(bool, String)> = chain.iter().skip(1)
            .filter_map(|(gid, n)| grants.iter().find(|g| g.0 == *gid).map(|g| (g.1, format!("{} from {n}", level(Some(g.1)))))).collect();
        let mut mine = c.prepare("SELECT team_id FROM members WHERE user_id=?1")?;
        for tid in mine.query_map([uid], |r| r.get::<_, i64>(0))? {
            if let Some((e, team)) = through.get(&tid?) {
                also.push((*e, format!("{} via team {team}", level(Some(*e)))));
            }
        }
        let note = also.into_iter().max_by_key(|a| a.0).map(|a| a.1);
        users.push(json!({ "id": uid, "name": name, "email": email, "admin": admin, "level": level(direct), "also": note }));
    }
    Ok(Json(json!({ "users": users, "teams": teams })))
}

pub async fn set_sharing(State(app): State<App>, u: User, Path(id): Path<i64>, Json(s): Json<Sharing>) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    let name: String = c.query_row("SELECT name FROM groups WHERE id=?1", [id], |r| r.get(0))?;
    let tx = c.unchecked_transaction()?;
    for (list, table, column) in [(&s.users, "user_grants", "user_id"), (&s.teams, "grants", "team_id")] {
        let Some(list) = list else { continue };
        tx.execute(&format!("DELETE FROM {table} WHERE group_id=?1"), [id])?;
        for e in list.iter().filter(|e| e.level != Level::None) {
            tx.execute(&format!("INSERT OR REPLACE INTO {table}({column},group_id,can_edit) VALUES(?1,?2,?3)"), (e.id, id, e.level == Level::Edit))?;
        }
    }
    let count = |l: &Option<Vec<Share>>| l.as_ref().map(|l| l.iter().filter(|e| e.level != Level::None).count());
    log(&tx, &u.email, "sharing changed", &format!("{name}: users {:?}, teams {:?}", count(&s.users), count(&s.teams)));
    tx.commit()?;
    Ok(Json(json!({})))
}

pub async fn audit(State(app): State<App>, u: User) -> Result<Json<Value>> {
    u.admin()?;
    let c = app.db();
    let mut q = c.prepare("SELECT ts,who,action,detail FROM audit ORDER BY id DESC LIMIT 500")?;
    let list: Vec<Value> = q.query_map([], |r| Ok(json!({ "ts": r.get::<_, i64>(0)?, "who": r.get::<_, String>(1)?, "action": r.get::<_, String>(2)?, "detail": r.get::<_, String>(3)? })))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Json(json!(list)))
}
