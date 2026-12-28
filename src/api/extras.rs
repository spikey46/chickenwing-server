// What goes with shared hosts: snippets (commands to type, kept in a group) and port forwardings
// (kept with a host). The rights are those of the group or host they belong to.
use super::hosts::{Access, may_add, may_edit, may_edit_host};
use crate::{App, auth::User, db::audit, error::{Result, bad}, validate};
use axum::{Json, extract::{Path, State}};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Snippet {
    pub id: i64,
    pub group_id: i64,
    pub name: String,
    pub text: String,
    /// sent to clients only
    pub can_edit: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Forward {
    pub id: i64,
    pub host_id: i64,
    pub name: String,
    /// "local" (-L) or "dynamic" (-D)
    pub kind: String,
    pub port: u16,
    pub target_host: String,
    pub target_port: u16,
    /// sent to clients only
    pub can_edit: bool,
}

/// The snippets of the groups, and the forwardings of the hosts, that the user may see.
pub(super) fn visible(c: &Connection, a: &Access) -> Result<(Vec<Snippet>, Vec<Forward>)> {
    let mut q = c.prepare("SELECT id,group_id,name,text FROM snippets ORDER BY name COLLATE NOCASE")?;
    let mut snippets: Vec<Snippet> = q.query_map([], |r| Ok(Snippet { id: r.get(0)?, group_id: r.get(1)?, name: r.get(2)?, text: r.get(3)?, can_edit: false }))?
        .collect::<rusqlite::Result<_>>()?;
    snippets.retain_mut(|s| a.group(s.group_id).inspect(|edit| s.can_edit = *edit).is_some());
    let mut q = c.prepare("SELECT f.id,f.host_id,f.name,f.kind,f.port,f.target_host,f.target_port,h.group_id FROM forwards f JOIN hosts h ON h.id=f.host_id ORDER BY f.name COLLATE NOCASE, f.port")?;
    let all: Vec<(Forward, i64)> = q.query_map([], |r| Ok((Forward { id: r.get(0)?, host_id: r.get(1)?, name: r.get(2)?, kind: r.get(3)?, port: r.get(4)?,
            target_host: r.get(5)?, target_port: r.get(6)?, can_edit: false }, r.get(7)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let forwards = all.into_iter().filter_map(|(mut f, group)| { f.can_edit = a.host(f.host_id, group)?; Some(f) }).collect();
    Ok((snippets, forwards))
}

fn check_snippet(s: &mut Snippet) -> Result<()> {
    s.text = s.text.trim().to_string();
    s.name = s.name.trim().to_string();
    if s.name.is_empty() { s.name = s.text.chars().take(60).collect(); }
    validate::name("Name", &s.name)?;
    validate::snippet(&s.text)
}

fn check_forward(f: &mut Forward) -> Result<()> {
    f.name = f.name.trim().to_string();
    f.target_host = f.target_host.trim().to_string();
    if !f.name.is_empty() { validate::name("Name", &f.name)?; }
    if f.port == 0 { return Err(bad("Port must be 1-65535")); }
    match f.kind.as_str() {
        "local" => {
            if f.target_host.is_empty() { f.target_host = "127.0.0.1".into(); }
            if f.target_port == 0 { return Err(bad("Target port must be 1-65535")); }
            validate::address(&f.target_host)
        }
        "dynamic" => { (f.target_host, f.target_port) = (String::new(), 0); Ok(()) }
        // -R would open a way from the server into every member's computer
        _ => Err(bad("Kind: local or dynamic")),
    }
}

pub async fn create_snippet(State(app): State<App>, u: User, Json(mut s): Json<Snippet>) -> Result<Json<Value>> {
    check_snippet(&mut s)?;
    let c = app.db();
    may_add(&c, &u, s.group_id)?;
    c.execute("INSERT INTO snippets(group_id,name,text) VALUES(?1,?2,?3)", (s.group_id, &s.name, &s.text))?;
    let id = c.last_insert_rowid();
    audit(&c, &u.email, "snippet added", &format!("{}: {}", s.name, s.text));
    Ok(Json(json!({ "id": id })))
}

pub async fn update_snippet(State(app): State<App>, u: User, Path(id): Path<i64>, Json(mut s): Json<Snippet>) -> Result<Json<Value>> {
    check_snippet(&mut s)?;
    let c = app.db();
    let old: i64 = c.query_row("SELECT group_id FROM snippets WHERE id=?1", [id], |r| r.get(0))?;
    may_edit(&c, &u, old)?;
    if s.group_id != old { may_add(&c, &u, s.group_id)?; }
    c.execute("UPDATE snippets SET group_id=?1,name=?2,text=?3 WHERE id=?4", (s.group_id, &s.name, &s.text, id))?;
    audit(&c, &u.email, "snippet changed", &format!("{}: {}", s.name, s.text));
    Ok(Json(json!({})))
}

pub async fn delete_snippet(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    let c = app.db();
    let (group, name): (i64, String) = c.query_row("SELECT group_id,name FROM snippets WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    may_edit(&c, &u, group)?;
    c.execute("DELETE FROM snippets WHERE id=?1", [id])?;
    audit(&c, &u.email, "snippet deleted", &name);
    Ok(Json(json!({})))
}

fn describe(f: &Forward) -> String {
    if f.kind == "dynamic" { format!("{} SOCKS {}", f.name, f.port) } else { format!("{} {} -> {}:{}", f.name, f.port, f.target_host, f.target_port) }.trim().to_string()
}

fn may_edit_forwards_of(c: &Connection, u: &User, host: i64) -> Result<()> {
    let group: i64 = c.query_row("SELECT group_id FROM hosts WHERE id=?1", [host], |r| r.get(0))?;
    may_edit_host(c, u, host, group)
}

pub async fn create_forward(State(app): State<App>, u: User, Json(mut f): Json<Forward>) -> Result<Json<Value>> {
    check_forward(&mut f)?;
    let c = app.db();
    may_edit_forwards_of(&c, &u, f.host_id)?;
    c.execute("INSERT INTO forwards(host_id,name,kind,port,target_host,target_port) VALUES(?1,?2,?3,?4,?5,?6)", (f.host_id, &f.name, &f.kind, f.port, &f.target_host, f.target_port))?;
    let id = c.last_insert_rowid();
    audit(&c, &u.email, "forwarding added", &describe(&f));
    Ok(Json(json!({ "id": id })))
}

pub async fn update_forward(State(app): State<App>, u: User, Path(id): Path<i64>, Json(mut f): Json<Forward>) -> Result<Json<Value>> {
    check_forward(&mut f)?;
    let c = app.db();
    let old: i64 = c.query_row("SELECT host_id FROM forwards WHERE id=?1", [id], |r| r.get(0))?;
    may_edit_forwards_of(&c, &u, old)?;
    if f.host_id != old { may_edit_forwards_of(&c, &u, f.host_id)?; }
    c.execute("UPDATE forwards SET host_id=?1,name=?2,kind=?3,port=?4,target_host=?5,target_port=?6 WHERE id=?7", (f.host_id, &f.name, &f.kind, f.port, &f.target_host, f.target_port, id))?;
    audit(&c, &u.email, "forwarding changed", &describe(&f));
    Ok(Json(json!({})))
}

pub async fn delete_forward(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    let c = app.db();
    let (host, name, port): (i64, String, u16) = c.query_row("SELECT host_id,name,port FROM forwards WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    may_edit_forwards_of(&c, &u, host)?;
    c.execute("DELETE FROM forwards WHERE id=?1", [id])?;
    audit(&c, &u.email, "forwarding deleted", format!("{name} {port}").trim());
    Ok(Json(json!({})))
}
