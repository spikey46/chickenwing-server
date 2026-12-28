// Shared hosts end up on every member's `ssh` command line, so their values are restricted:
// nothing that ssh could read as an option or a shell could read as a command (ProxyCommand
// and friends expand %h / %r). There is deliberately no free "extra arguments" field.
use crate::error::{Result, bad};

fn word(s: &str, extra: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.len() <= 255 && s.chars().all(|c| c.is_alphanumeric() || "._-".contains(c) || extra.contains(c))
}

pub fn address(s: &str) -> Result<()> {
    if word(s, ":") { Ok(()) } else { Err(bad("Address: a hostname or IP (letters, digits, . _ - :)")) }
}

pub fn user(s: &str) -> Result<()> {
    if s.is_empty() || word(s, "@\\$") { Ok(()) } else { Err(bad("User: letters, digits, . _ - @ \\ $, not starting with -")) }
}

pub fn port(p: Option<u16>) -> Result<()> {
    if p == Some(0) { Err(bad("Port must be 1-65535")) } else { Ok(()) }
}

/// `[user@]host[:port]`, several separated by commas.
pub fn jump(s: &str) -> Result<()> {
    if s.is_empty() || s.split(',').all(|hop| word(hop, "@:[]") && !hop.contains("@-")) {
        Ok(())
    } else {
        Err(bad("Jump host: [user@]host[:port], comma separated"))
    }
}

pub fn name(what: &str, s: &str) -> Result<()> {
    if s.trim().is_empty() || s.len() > 100 || s.chars().any(char::is_control) {
        Err(bad(format!("{what}: 1-100 characters")))
    } else {
        Ok(())
    }
}

/// One line: a line break, or an escape sequence, would act in a terminal before anyone presses Enter.
pub fn snippet(s: &str) -> Result<()> {
    if s.is_empty() || s.len() > 2000 || s.chars().any(char::is_control) { Err(bad("Command: one line, up to 2000 characters")) } else { Ok(()) }
}

pub fn password(s: &str) -> Result<()> {
    if s.chars().count() < 12 { Err(bad("Password: at least 12 characters")) } else { Ok(()) }
}

pub fn email(s: &str) -> Result<()> {
    let ok = s.len() <= 254 && s.split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()) && !s.chars().any(char::is_whitespace);
    if ok { Ok(()) } else { Err(bad("That is not an e-mail address")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_what_could_run_commands() {
        for a in ["-oProxyCommand=x", "a b", "a;id", "$(id)", "a`id`", "", "a\nb"] {
            assert!(address(a).is_err(), "{a}");
        }
        assert!(address("web-01.lan").is_ok() && address("2001:db8::1").is_ok());
        assert!(user("-l").is_err() && user("a b").is_err() && user("DOM\\bob").is_ok());
        assert!(snippet("journalctl -fu nginx | grep 'x'").is_ok());
        for s in ["", "ls\nid", "ls\rid", "\u{1b}[201~id"] { assert!(snippet(s).is_err(), "{s:?}"); }
        assert!(jump("ops@bastion:2222,gw").is_ok());
        for j in ["-oProxyCommand=x", "a,-b", "u@-oX", "a b", "a;b"] {
            assert!(jump(j).is_err(), "{j}");
        }
    }
}
