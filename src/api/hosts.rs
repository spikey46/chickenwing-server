// Groups and hosts, and who may see, add to or change them. A grant on a group (to a person or
// a team) covers the whole subtree; a grant on one host covers just that host. Parents above what
// is granted are visible as names (and inherited defaults) only.
use crate::{App, auth::User, db::audit, error::{Result, bad, forbidden, not_found}, validate};
use axum::{Json, extract::{Path, State}};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Group {
    pub id: i64,
    pub parent: Option<i64>,
    pub name: String,
    pub color: String,
    pub user: String,
    pub port: Option<u16>,
    pub jump: String,
    pub can_add: bool,
    pub can_edit: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Host {
    pub id: i64,
    pub group_id: i64,
    pub label: String,
    pub address: String,
    pub user: String,
    pub port: Option<u16>,
    pub jump: String,
    pub tags: Vec<String>,
    pub notes: String,
    /// sent to clients only
    pub can_edit: bool,
}

fn all_groups(c: &Connection) -> Result<Vec<Group>> {
    let mut q = c.prepare("SELECT id,parent,name,color,user,port,jump FROM groups ORDER BY name COLLATE NOCASE")?;
    let v = q.query_map([], |r| Ok(Group { id: r.get(0)?, parent: r.get(1)?, name: r.get(2)?, color: r.get(3)?, user: r.get(4)?, port: r.get(5)?, jump: r.get(6)?, can_add: false, can_edit: false }))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

#[derive(Clone, Copy, Default)]
struct Rights { add: bool, edit: bool }

/// Every group the user may see through a grant on it or above it, with what they may do there.
fn access(c: &Connection, u: &User, groups: &[Group]) -> Result<HashMap<i64, Rights>> {
    if u.is_admin {
        return Ok(groups.iter().map(|g| (g.id, Rights { add: true, edit: true })).collect());
    }
    // shared with a team you are in, or with you directly
    let mut q = c.prepare("SELECT group_id, max(can_add), max(can_edit) FROM (
        SELECT g.group_id, g.can_add, g.can_edit FROM grants g JOIN members m ON m.team_id=g.team_id WHERE m.user_id=?1
        UNION ALL SELECT group_id, can_add, can_edit FROM user_grants WHERE user_id=?1) GROUP BY group_id")?;
    let direct: HashMap<i64, Rights> = q.query_map([u.id], |r| Ok((r.get(0)?, Rights { add: r.get(1)?, edit: r.get(2)? })))?.collect::<rusqlite::Result<_>>()?;
    let parent: HashMap<i64, Option<i64>> = groups.iter().map(|g| (g.id, g.parent)).collect();
    let mut out = HashMap::new();
    for g in groups {
        let (mut cur, mut seen, mut steps) = (Some(g.id), None::<Rights>, 0);
        while let Some(id) = cur.filter(|_| steps < 100) {
            if let Some(r) = direct.get(&id) {
                let so_far = seen.unwrap_or_default();
                seen = Some(Rights { add: so_far.add || r.add, edit: so_far.edit || r.edit });
            }
            cur = parent.get(&id).copied().flatten();
            steps += 1;
        }
        if let Some(r) = seen {
            out.insert(g.id, r);
        }
    }
    Ok(out)
}

/// Single hosts granted to the user: host id -> may change it.
fn host_access(c: &Connection, u: &User) -> Result<HashMap<i64, bool>> {
    let mut q = c.prepare("SELECT host_id, max(can_edit) FROM (
        SELECT h.host_id, h.can_edit FROM team_hosts h JOIN members m ON m.team_id=h.team_id WHERE m.user_id=?1
        UNION ALL SELECT host_id, can_edit FROM user_hosts WHERE user_id=?1) GROUP BY host_id")?;
    Ok(q.query_map([u.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
}

/// What the user may see: Some(may change it), or None when it does not exist for them.
pub(super) struct Access { groups: HashMap<i64, Rights>, hosts: HashMap<i64, bool> }

impl Access {
    pub(super) fn group(&self, id: i64) -> Option<bool> { self.groups.get(&id).map(|r| r.edit) }
    pub(super) fn host(&self, id: i64, group: i64) -> Option<bool> {
        match (self.group(group), self.hosts.get(&id).copied()) {
            (None, None) => None,
            (g, h) => Some(g == Some(true) || h == Some(true)),
        }
    }
}

/// 403 when the user sees the group but may not, 404 when it does not exist for them.
fn may(c: &Connection, u: &User, group: i64, wanted: fn(Rights) -> bool) -> Result<()> {
    match access(c, u, &all_groups(c)?)?.get(&group) {
        Some(r) if wanted(*r) => Ok(()),
        Some(_) => Err(forbidden()),
        None => Err(not_found()),
    }
}
pub(super) fn may_add(c: &Connection, u: &User, group: i64) -> Result<()> { may(c, u, group, |r| r.add) }
pub(super) fn may_edit(c: &Connection, u: &User, group: i64) -> Result<()> { may(c, u, group, |r| r.edit) }

pub(super) fn may_edit_host(c: &Connection, u: &User, host: i64, group: i64) -> Result<()> {
    let in_group = access(c, u, &all_groups(c)?)?.get(&group).copied();
    let own = host_access(c, u)?.get(&host).copied();
    if in_group.is_some_and(|r| r.edit) || own == Some(true) { Ok(()) }
    else if in_group.is_some() || own.is_some() { Err(forbidden()) }
    else { Err(not_found()) }
}

pub async fn sync(State(app): State<App>, u: User) -> Result<Json<Value>> {
    let c = app.db();
    let groups = all_groups(&c)?;
    let acc = access(&c, &u, &groups)?;
    let access = Access { groups: acc, hosts: host_access(&c, &u)? };
    let mut q = c.prepare("SELECT id,group_id,label,address,user,port,jump,tags,notes FROM hosts ORDER BY label COLLATE NOCASE")?;
    let mut hosts: Vec<Host> = q.query_map([], |r| Ok(Host { id: r.get(0)?, group_id: r.get(1)?, label: r.get(2)?, address: r.get(3)?, user: r.get(4)?, port: r.get(5)?, jump: r.get(6)?,
            tags: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(), notes: r.get(8)?, can_edit: false }))?
        .collect::<rusqlite::Result<_>>()?;
    hosts.retain_mut(|h| access.host(h.id, h.group_id).inspect(|edit| h.can_edit = *edit).is_some());
    let (snippets, forwards) = super::extras::visible(&c, &access)?;
    let acc = access.groups;
    // the granted groups, the groups of granted hosts, and the names of everything above them
    let parent: HashMap<i64, Option<i64>> = groups.iter().map(|g| (g.id, g.parent)).collect();
    let mut shown: std::collections::HashSet<i64> = acc.keys().copied().chain(hosts.iter().map(|h| h.group_id)).collect();
    for id in shown.clone() {
        let mut cur = parent.get(&id).copied().flatten();
        while let Some(p) = cur {
            if !shown.insert(p) { break; }
            cur = parent.get(&p).copied().flatten();
        }
    }
    let out: Vec<Group> = groups.into_iter().filter(|g| shown.contains(&g.id)).map(|mut g| {
        let r = acc.get(&g.id).copied().unwrap_or_default();
        (g.can_add, g.can_edit) = (r.add, r.edit);
        g
    }).collect();
    Ok(Json(json!({ "groups": out, "hosts": hosts, "snippets": snippets, "forwards": forwards })))
}

fn check_group(g: &Group) -> Result<()> {
    validate::name("Group name", &g.name)?;
    let color = g.color.is_empty() || (g.color.len() == 7 && g.color.starts_with('#') && g.color[1..].chars().all(|c| c.is_ascii_hexdigit()));
    if !color { return Err(bad("Colour: #rrggbb")); }
    validate::user(&g.user)?;
    validate::port(g.port)?;
    validate::jump(&g.jump)
}

fn check_host(h: &mut Host) -> Result<()> {
    h.address = h.address.trim().to_string();
    h.label = h.label.trim().to_string();
    if h.label.is_empty() { h.label = h.address.clone(); }
    validate::address(&h.address)?;
    validate::name("Name", &h.label)?;
    validate::user(&h.user)?;
    validate::port(h.port)?;
    validate::jump(&h.jump)?;
    h.tags.retain(|t| !t.trim().is_empty());
    if h.tags.len() > 20 || h.tags.iter().any(|t| t.len() > 50) || h.notes.len() > 4000 { return Err(bad("Too many or too long tags or notes")); }
    Ok(())
}

pub async fn create_group(State(app): State<App>, u: User, Json(g): Json<Group>) -> Result<Json<Value>> {
    check_group(&g)?;
    let c = app.db();
    match g.parent {
        Some(p) => may_add(&c, &u, p)?,
        None => u.admin()?,
    }
    c.execute("INSERT INTO groups(parent,name,color,user,port,jump) VALUES(?1,?2,?3,?4,?5,?6)", (g.parent, g.name.trim(), &g.color, &g.user, g.port, &g.jump))?;
    let id = c.last_insert_rowid();
    audit(&c, &u.email, "group added", &g.name);
    Ok(Json(json!({ "id": id })))
}

pub async fn update_group(State(app): State<App>, u: User, Path(id): Path<i64>, Json(g): Json<Group>) -> Result<Json<Value>> {
    check_group(&g)?;
    let c = app.db();
    may_edit(&c, &u, id)?;
    let groups = all_groups(&c)?;
    let old = groups.iter().find(|x| x.id == id).ok_or_else(not_found)?.parent;
    if old != g.parent {
        match g.parent {
            Some(p) => may_add(&c, &u, p)?,
            None => u.admin()?,
        }
        // moving a group under its own subtree would cut it off
        let mut cur = g.parent;
        while let Some(p) = cur {
            if p == id { return Err(bad("A group cannot be moved into itself")); }
            cur = groups.iter().find(|x| x.id == p).and_then(|x| x.parent);
        }
    }
    c.execute("UPDATE groups SET parent=?1,name=?2,color=?3,user=?4,port=?5,jump=?6 WHERE id=?7", (g.parent, g.name.trim(), &g.color, &g.user, g.port, &g.jump, id))?;
    audit(&c, &u.email, "group changed", &g.name);
    Ok(Json(json!({})))
}

/// Deletes the subtree and its hosts.
pub async fn delete_group(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    let c = app.db();
    may_edit(&c, &u, id)?;
    let (name, parent): (String, Option<i64>) = c.query_row("SELECT name,parent FROM groups WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    match parent {
        Some(p) => may_edit(&c, &u, p)?,
        None => u.admin()?,
    }
    c.execute("DELETE FROM groups WHERE id=?1", [id])?;
    audit(&c, &u.email, "group deleted", &name);
    Ok(Json(json!({})))
}

fn tags(h: &Host) -> String {
    serde_json::to_string(&h.tags).unwrap_or_else(|_| "[]".into())
}

fn insert_host(c: &Connection, h: &Host) -> Result<i64> {
    c.execute("INSERT INTO hosts(group_id,label,address,user,port,jump,tags,notes) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        (h.group_id, &h.label, &h.address, &h.user, h.port, &h.jump, tags(h), &h.notes))?;
    Ok(c.last_insert_rowid())
}

pub async fn create_host(State(app): State<App>, u: User, Json(mut h): Json<Host>) -> Result<Json<Value>> {
    check_host(&mut h)?;
    let c = app.db();
    may_add(&c, &u, h.group_id)?;
    let id = insert_host(&c, &h)?;
    audit(&c, &u.email, "host added", &format!("{} ({})", h.label, h.address));
    Ok(Json(json!({ "id": id })))
}

pub async fn update_host(State(app): State<App>, u: User, Path(id): Path<i64>, Json(mut h): Json<Host>) -> Result<Json<Value>> {
    check_host(&mut h)?;
    let c = app.db();
    let old: i64 = c.query_row("SELECT group_id FROM hosts WHERE id=?1", [id], |r| r.get(0))?;
    may_edit_host(&c, &u, id, old)?;
    if h.group_id != old { // moving takes it out of one group and adds it to another
        may_edit(&c, &u, old)?;
        may_add(&c, &u, h.group_id)?;
    }
    c.execute("UPDATE hosts SET group_id=?1,label=?2,address=?3,user=?4,port=?5,jump=?6,tags=?7,notes=?8 WHERE id=?9",
        (h.group_id, &h.label, &h.address, &h.user, h.port, &h.jump, tags(&h), &h.notes, id))?;
    audit(&c, &u.email, "host changed", &format!("{} ({})", h.label, h.address));
    Ok(Json(json!({})))
}

pub async fn delete_host(State(app): State<App>, u: User, Path(id): Path<i64>) -> Result<Json<Value>> {
    let c = app.db();
    let (group, label): (i64, String) = c.query_row("SELECT group_id,label FROM hosts WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    may_edit_host(&c, &u, id, group)?;
    c.execute("DELETE FROM hosts WHERE id=?1", [id])?;
    audit(&c, &u.email, "host deleted", &label);
    Ok(Json(json!({})))
}

/// The app's JSON export. Ids are strings there; extra arguments, key paths and logins stay behind.
#[derive(Deserialize)]
pub struct Backup {
    #[serde(default)]
    groups: Vec<Value>,
    #[serde(default)]
    hosts: Vec<Value>,
}

pub async fn import(State(app): State<App>, u: User, Json(b): Json<Backup>) -> Result<Json<Value>> {
    u.admin()?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let p = |v: &Value| v.get("port").and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0);
    let c = app.db();
    let tx = c.unchecked_transaction()?;
    let mut ids: HashMap<String, i64> = HashMap::new();
    let (mut groups, mut hosts, mut skipped) = (0, 0, Vec::<String>::new());
    // parents before children, however the file orders them; existing names are reused
    let mut pending: Vec<&Value> = b.groups.iter().collect();
    loop {
        let before = pending.len();
        pending.retain(|g| {
            let parent = s(g, "parent");
            if !parent.is_empty() && !ids.contains_key(&parent) { return true; }
            let pid = ids.get(&parent).copied();
            let mut n = Group { name: s(g, "name"), color: s(g, "color"), user: s(g, "user"), port: p(g), jump: s(g, "jump"), parent: pid, ..Default::default() };
            if check_group(&n).is_err() {
                skipped.push(format!("settings of group {}", n.name));
                n = Group { name: n.name, parent: pid, ..Default::default() };
                if check_group(&n).is_err() { return false; }
            }
            let found: Option<i64> = tx.query_row("SELECT id FROM groups WHERE name=?1 AND parent IS ?2", (n.name.trim(), pid), |r| r.get(0)).ok();
            let id = found.or_else(|| {
                tx.execute("INSERT INTO groups(parent,name,color,user,port,jump) VALUES(?1,?2,?3,?4,?5,?6)", (pid, n.name.trim(), &n.color, &n.user, n.port, &n.jump)).ok()?;
                groups += 1;
                Some(tx.last_insert_rowid())
            });
            if let Some(id) = id { ids.insert(s(g, "id"), id); }
            false
        });
        if pending.is_empty() || pending.len() == before { break; }
    }
    let mut loose: Option<i64> = None;
    for v in &b.hosts {
        let group_id = match ids.get(&s(v, "group")) {
            Some(g) => *g,
            None => *loose.get_or_insert_with(|| {
                tx.query_row("SELECT id FROM groups WHERE name='Imported' AND parent IS NULL", [], |r| r.get(0)).unwrap_or_else(|_| {
                    let _ = tx.execute("INSERT INTO groups(name) VALUES('Imported')", []);
                    tx.last_insert_rowid()
                })
            }),
        };
        let tags = v.get("tags").and_then(Value::as_array).map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let mut h = Host { group_id, label: s(v, "label"), address: s(v, "address"), user: s(v, "user"), port: p(v), jump: s(v, "jump"), tags, notes: s(v, "notes"), id: 0, can_edit: false };
        if let Err(e) = check_host(&mut h) {
            skipped.push(format!("{}: {}", if h.label.is_empty() { &h.address } else { &h.label }, e.1));
            continue;
        }
        if v.get("extra_args").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
            skipped.push(format!("{}: extra ssh arguments are not shared", h.label));
        }
        let exists: bool = tx.query_row("SELECT count(*)>0 FROM hosts WHERE address=?1 COLLATE NOCASE AND port IS ?2 AND group_id=?3", (&h.address, h.port, h.group_id), |r| r.get(0))?;
        if !exists { insert_host(&tx, &h)?; hosts += 1; }
    }
    audit(&tx, &u.email, "import", &format!("{hosts} hosts, {groups} groups"));
    tx.commit()?;
    skipped.truncate(200);
    Ok(Json(json!({ "groups": groups, "hosts": hosts, "skipped": skipped })))
}
