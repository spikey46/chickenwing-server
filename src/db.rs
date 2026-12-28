// SQLite schema and the few helpers every handler uses.
// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::Connection;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY, email TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL,
  password TEXT NOT NULL, is_admin INTEGER NOT NULL DEFAULT 0, disabled INTEGER NOT NULL DEFAULT 0,
  totp_secret TEXT, totp_enabled INTEGER NOT NULL DEFAULT 0, totp_last INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS recovery (user_id INTEGER NOT NULL REFERENCES users ON DELETE CASCADE, hash TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sessions (
  id INTEGER PRIMARY KEY, hash TEXT NOT NULL UNIQUE, user_id INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,
  kind TEXT NOT NULL, label TEXT NOT NULL, created INTEGER NOT NULL, last_seen INTEGER NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS invites (
  id INTEGER PRIMARY KEY, hash TEXT NOT NULL UNIQUE, email TEXT NOT NULL COLLATE NOCASE,
  is_admin INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS teams (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS members (
  team_id INTEGER NOT NULL REFERENCES teams ON DELETE CASCADE, user_id INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,
  PRIMARY KEY (team_id, user_id));
CREATE TABLE IF NOT EXISTS groups (
  id INTEGER PRIMARY KEY, parent INTEGER REFERENCES groups ON DELETE CASCADE, name TEXT NOT NULL,
  color TEXT NOT NULL DEFAULT '', user TEXT NOT NULL DEFAULT '', port INTEGER, jump TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS hosts (
  id INTEGER PRIMARY KEY, group_id INTEGER NOT NULL REFERENCES groups ON DELETE CASCADE, label TEXT NOT NULL,
  address TEXT NOT NULL, user TEXT NOT NULL DEFAULT '', port INTEGER, jump TEXT NOT NULL DEFAULT '',
  tags TEXT NOT NULL DEFAULT '[]', notes TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS snippets (
  id INTEGER PRIMARY KEY, group_id INTEGER NOT NULL REFERENCES groups ON DELETE CASCADE, name TEXT NOT NULL, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS forwards (
  id INTEGER PRIMARY KEY, host_id INTEGER NOT NULL REFERENCES hosts ON DELETE CASCADE, name TEXT NOT NULL,
  kind TEXT NOT NULL, port INTEGER NOT NULL, target_host TEXT NOT NULL, target_port INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS grants (
  team_id INTEGER NOT NULL REFERENCES teams ON DELETE CASCADE, group_id INTEGER NOT NULL REFERENCES groups ON DELETE CASCADE,
  can_edit INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (team_id, group_id));
CREATE TABLE IF NOT EXISTS user_grants (
  user_id INTEGER NOT NULL REFERENCES users ON DELETE CASCADE, group_id INTEGER NOT NULL REFERENCES groups ON DELETE CASCADE,
  can_edit INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (user_id, group_id));
CREATE TABLE IF NOT EXISTS user_hosts (
  user_id INTEGER NOT NULL REFERENCES users ON DELETE CASCADE, host_id INTEGER NOT NULL REFERENCES hosts ON DELETE CASCADE,
  can_edit INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (user_id, host_id));
CREATE TABLE IF NOT EXISTS team_hosts (
  team_id INTEGER NOT NULL REFERENCES teams ON DELETE CASCADE, host_id INTEGER NOT NULL REFERENCES hosts ON DELETE CASCADE,
  can_edit INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (team_id, host_id));
CREATE TABLE IF NOT EXISTS audit (id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, who TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL);
";

pub fn open(path: &str) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;")?;
    c.execute_batch(SCHEMA)?;
    // "add" used to be part of "edit": existing grants keep both
    for table in ["grants", "user_grants"] {
        let has: bool = c.query_row(&format!("SELECT count(*)>0 FROM pragma_table_info('{table}') WHERE name='can_add'"), [], |r| r.get(0))?;
        if !has {
            c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN can_add INTEGER NOT NULL DEFAULT 0; UPDATE {table} SET can_add=can_edit;"))?;
        }
    }
    Ok(c)
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn audit(c: &Connection, who: &str, action: &str, detail: &str) {
    let _ = c.execute("INSERT INTO audit(ts,who,action,detail) VALUES(?1,?2,?3,?4)", (now(), who, action, detail));
}
