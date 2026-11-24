//! ursine's daemon on its unix socket (`/run/ursine.sock`): one JSON line per request and per
//! reply, with ursine's own types (`ursine-api`), so a protocol change is a compile error. One
//! connection per request, as ursine's own client does. The person logs in once with their
//! password, asked at the first request that needs the daemon and kept in memory only (never in a
//! file, a log, a command line or a prompt of a model). What the daemon answers is untrusted text:
//! it goes to the person through the output sanitizer of the dialogue and never to a model.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use serde_json::{json, Value};
use ursine_api::{
    Action, ApiError, ErrorCode, Request, RequestBody, Response, ResponseBody, SessionToken,
    PROTOCOL_VERSION,
};

use crate::catalog::{Call, Catalog};
use crate::dialogue::Ursine;
use crate::lists::{ListEntry, SystemLists};

pub const DEFAULT_SOCKET: &str = "/run/ursine.sock";
/// Hard upper bound for one reply line, as in ursine's own client.
const MAX_REPLY_BYTES: u64 = 8 * 1024 * 1024;
/// A stuck daemon must not hold the dialogue for ever.
const TIMEOUT: Duration = Duration::from_secs(900);

/// Asks the person for the password of the named user, without showing it; `None` when there is
/// no answer.
pub type AskPassword = Box<dyn FnMut(&str) -> Option<String>>;

/// The login and what was read in the turn of one message.
pub struct Session {
    path: PathBuf,
    user: String,
    ask_password: AskPassword,
    password: Option<String>,
    token: Option<SessionToken>,
    /// Why the login failed during this message: nothing more is sent until the next one.
    login_error: Option<String>,
    /// Results of the reads made for the lists during this message, by request line.
    reads: BTreeMap<String, Result<Value, String>>,
}

fn say(e: &ApiError) -> String {
    let code = serde_json::to_value(e.code)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    match &e.fix {
        Some(fix) => format!("{} ({code}). {fix}", e.message),
        None => format!("{} ({code})", e.message),
    }
}

impl Session {
    pub fn new(path: &Path, user: &str, ask_password: AskPassword) -> Session {
        Session {
            path: path.to_path_buf(),
            user: user.to_string(),
            ask_password,
            password: None,
            token: None,
            login_error: None,
            reads: BTreeMap::new(),
        }
    }

    /// A new message of the person: the lists are read again, and a failed login may be retried.
    pub fn new_turn(&mut self) {
        self.reads.clear();
        self.login_error = None;
    }

    /// Why the login failed during this message, if it did.
    pub fn login_error(&self) -> Option<&str> {
        self.login_error.as_deref()
    }

    fn roundtrip(
        &self,
        token: Option<SessionToken>,
        body: RequestBody,
    ) -> Result<ResponseBody, String> {
        let request = Request {
            v: PROTOCOL_VERSION,
            id: Some(1),
            token,
            body,
        };
        let line = serde_json::to_string(&request).map_err(|e| e.to_string())?;
        let unreachable =
            |e: std::io::Error| format!("ursine does not answer at {}: {e}", self.path.display());
        let mut stream = UnixStream::connect(&self.path).map_err(unreachable)?;
        stream
            .set_read_timeout(Some(TIMEOUT))
            .map_err(unreachable)?;
        stream
            .set_write_timeout(Some(TIMEOUT))
            .map_err(unreachable)?;
        stream
            .write_all(format!("{line}\n").as_bytes())
            .map_err(unreachable)?;
        let mut reply = String::new();
        BufReader::new(stream.take(MAX_REPLY_BYTES))
            .read_line(&mut reply)
            .map_err(unreachable)?;
        if !reply.ends_with('\n') {
            return Err("ursine closed the connection before the end of its answer".into());
        }
        // the version first: a daemon of another protocol may answer in a shape this build cannot read
        let v: Value = serde_json::from_str(&reply)
            .map_err(|e| format!("ursine sent an unreadable answer: {e}"))?;
        if v["v"] != json!(PROTOCOL_VERSION) {
            return Err(format!(
                "ursine speaks protocol version {}, this assistant speaks version {PROTOCOL_VERSION}",
                v["v"]
            ));
        }
        let response: Response = serde_json::from_value(v)
            .map_err(|e| format!("ursine sent an unreadable answer: {e}"))?;
        Ok(response.body)
    }

    /// Log in when there is no session: the password is asked once and kept while it is accepted.
    fn login(&mut self) -> Result<SessionToken, String> {
        if let Some(t) = &self.token {
            return Ok(t.clone());
        }
        if let Some(e) = &self.login_error {
            return Err(e.clone());
        }
        let result = (|| {
            let password = match self.password.clone() {
                Some(p) => p,
                None => (self.ask_password)(&self.user).ok_or("no password was given")?,
            };
            let body = RequestBody::Auth {
                user: self.user.clone(),
                password: password.clone(),
            };
            match self.roundtrip(None, body)? {
                ResponseBody::AuthOk { token, .. } => {
                    self.password = Some(password);
                    Ok(token)
                }
                ResponseBody::Err { error } if error.code == ErrorCode::Unauthorized => {
                    Err("wrong password".to_string())
                }
                ResponseBody::Err { error } => Err(say(&error)),
                ResponseBody::Ok { .. } => Err("ursine answered the login with a result".into()),
            }
        })();
        match result {
            Ok(token) => {
                self.token = Some(token.clone());
                Ok(token)
            }
            Err(e) => {
                let e = format!("the login as {} failed: {e}", self.user);
                self.password = None;
                self.login_error = Some(e.clone());
                Err(e)
            }
        }
    }

    /// One action as the logged-in person; `Err` is what the person is told.
    pub fn call(&mut self, action: &Action) -> Result<Value, String> {
        // a session that ran out is renewed once with the password in memory
        for renewed in [false, true] {
            let token = self.login()?;
            let body = RequestBody::Call {
                module: action.spec().module,
                action: action.clone(),
                as_user: None,
            };
            match self.roundtrip(Some(token), body)? {
                ResponseBody::Ok { result } => return Ok(result),
                ResponseBody::Err { error }
                    if error.code == ErrorCode::Unauthorized && !renewed =>
                {
                    self.token = None;
                }
                ResponseBody::Err { error } => return Err(say(&error)),
                ResponseBody::AuthOk { .. } => {
                    return Err("ursine answered a call with a session".into())
                }
            }
        }
        unreachable!("the second pass returns")
    }

    /// A read for a list, made once per message.
    fn read(&mut self, action: &str, args: &str) -> Result<Value, String> {
        let key = format!("{action} {args}");
        if let Some(r) = self.reads.get(&key) {
            return r.clone();
        }
        let r = list_action(action, args).and_then(|a| self.call(&a));
        self.reads.insert(key, r.clone());
        r
    }
}

/// ursine at its socket, for the dialogue: the typed action goes out, the answer comes back as
/// text for the sanitizer.
pub struct SocketUrsine<'a> {
    pub cat: &'a Catalog,
    pub session: Rc<RefCell<Session>>,
}

impl Ursine for SocketUrsine<'_> {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        let action = self.cat.to_action(call)?;
        let result = self.session.borrow_mut().call(&action)?;
        Ok(serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string()))
    }
}

// ---------------------------------------------------------------------------------------------
// The system lists, read when they are needed

/// Where each list comes from: the list key, the read action and its arguments (JSON), the path
/// to the entries in the result (fields joined by `.`, arrays walked; empty for the result itself),
/// the field of an entry that is its name (empty: the entry is the name) and the field that is the
/// value sent in an action (empty: the name).
pub const SOURCES: &[(&str, &str, &str, &str, &str, &str)] = &[
    (
        "apparmor_status.profiles",
        "apparmor_status",
        "{}",
        "files",
        "path",
        "",
    ),
    (
        "get_bluetooth.devices",
        "get_bluetooth",
        "{}",
        "devices",
        "address",
        "",
    ),
    (
        "get_firewall.services",
        "get_firewall",
        "{}",
        "zones.services",
        "",
        "",
    ),
    (
        "get_firewall.zones",
        "get_firewall",
        "{}",
        "zones",
        "name",
        "",
    ),
    (
        "get_network.connections",
        "get_network",
        "{}",
        "profiles",
        "name",
        "",
    ),
    (
        "get_network.connections",
        "get_network",
        "{}",
        "devices",
        "connection",
        "",
    ),
    (
        "get_network.devices",
        "get_network",
        "{}",
        "devices",
        "device",
        "",
    ),
    (
        "get_scanner_config.devices",
        "get_scanner_config",
        "{}",
        "devices",
        "name",
        "",
    ),
    (
        "list_apk.packages",
        "list_apk",
        "{}",
        "packages",
        "name",
        "",
    ),
    (
        "list_apk_repositories.urls",
        "list_apk_repositories",
        "{}",
        "repositories",
        "url",
        "",
    ),
    (
        "list_disks.devices",
        "list_disks",
        "{}",
        "disks",
        "path",
        "",
    ),
    (
        "list_flatpak.apps",
        "list_flatpak",
        r#"{"system":false}"#,
        "packages",
        "app_id",
        "",
    ),
    (
        "list_flatpak.apps",
        "list_flatpak",
        r#"{"system":true}"#,
        "packages",
        "app_id",
        "",
    ),
    (
        "list_flatpak_remotes.names",
        "list_flatpak_remotes",
        "{}",
        "remotes",
        "name",
        "",
    ),
    ("list_groups.groups", "list_groups", "{}", "groups", "", ""),
    (
        "list_installed.packages",
        "list_installed",
        "{}",
        "",
        "name",
        "",
    ),
    (
        "list_nix_repositories.names",
        "list_nix_repositories",
        r#"{"system":false}"#,
        "repositories",
        "name",
        "",
    ),
    (
        "list_nix_repositories.names",
        "list_nix_repositories",
        r#"{"system":true}"#,
        "repositories",
        "name",
        "",
    ),
    (
        "list_printers.printers",
        "list_printers",
        "{}",
        "printers",
        "name",
        "",
    ),
    (
        "list_services.services",
        "list_services",
        "{}",
        "services",
        "name",
        "",
    ),
    (
        "list_snapshots.snapshots",
        "list_snapshots",
        "{}",
        "snapshots",
        "snapshot_subvolume",
        "",
    ),
    (
        "list_snapshots.sources",
        "list_snapshots",
        "{}",
        "snapshots",
        "source_subvolume",
        "",
    ),
    (
        "list_users.users",
        "list_users",
        "{}",
        "users",
        "name",
        "uid",
    ),
    ("log_list.files", "log_list", "{}", "", "path", ""),
];

/// The read action of one source as ursine's own type.
pub fn list_action(action: &str, args: &str) -> Result<Action, String> {
    let mut v: Value = serde_json::from_str(args).map_err(|e| e.to_string())?;
    v["action"] = json!(action);
    let a: Action = serde_json::from_value(v).map_err(|e| e.to_string())?;
    // a list is never read with an action that changes the system
    if a.effect() != ursine_api::Effect::ReadOnly {
        return Err(format!("{action} is not a read"));
    }
    Ok(a)
}

fn walk<'v>(v: &'v Value, path: &[&str], out: &mut Vec<&'v Value>) {
    match (v, path.split_first()) {
        (Value::Array(a), _) => a.iter().for_each(|x| walk(x, path, out)),
        (_, None) => out.push(v),
        (_, Some((first, rest))) => walk(&v[*first], rest, out),
    }
}

/// The entries of one source in a result; an entry without a name is left out.
pub fn entries_of(result: &Value, path: &str, name: &str, value: &str) -> Vec<ListEntry> {
    let fields: Vec<&str> = path.split('.').filter(|p| !p.is_empty()).collect();
    let mut found = Vec::new();
    walk(result, &fields, &mut found);
    let field = |e: &'_ Value, f: &str| {
        if f.is_empty() {
            e.clone()
        } else {
            e[f].clone()
        }
    };
    found
        .into_iter()
        .filter_map(|e| {
            let n = field(e, name);
            let value = if value.is_empty() {
                n.clone()
            } else {
                field(e, value)
            };
            Some(ListEntry {
                name: n.as_str()?.to_string(),
                value,
            })
            .filter(|e| !e.value.is_null())
        })
        .collect()
}

/// The lists of the machine, each read from the daemon when the dialogue asks for it and at most
/// once per message. A list that cannot be read is `None`: "a check that cannot be made makes no
/// candidate certain".
pub struct LiveLists(pub Rc<RefCell<Session>>);

impl SystemLists for LiveLists {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        let mut out: Vec<ListEntry> = Vec::new();
        let mut known = false;
        for (_, action, args, path, name, value) in SOURCES.iter().filter(|s| s.0 == key) {
            known = true;
            let result = self.0.borrow_mut().read(action, args).ok()?;
            for e in entries_of(&result, path, name, value) {
                if !out.iter().any(|o| o.name == e.name) {
                    out.push(e);
                }
            }
        }
        known.then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_list_of_the_templates_has_a_source_and_every_source_is_a_read_of_ursine() {
        let cat = Catalog::builtin().unwrap();
        let keys: std::collections::BTreeSet<String> =
            SOURCES.iter().map(|s| s.0.to_string()).collect();
        assert_eq!(keys, cat.list_keys());
        for (key, action, args, ..) in SOURCES {
            list_action(action, args).unwrap_or_else(|e| panic!("{key}: {e}"));
            assert_eq!(key.split('.').next(), Some(*action), "{key}");
        }
        assert!(list_action("delete_user", r#"{"name":"bob"}"#).is_err());
    }

    #[test]
    fn entries_are_read_from_results_shaped_as_ursine_shapes_them() {
        let users = serde_json::to_value(json!({"users": [ursine_api::UserSummary {
            uid: 1001, name: "bob".into(), fullname: String::new(), shell: String::new(),
            home: String::new(), groups: vec![],
        }]}))
        .unwrap();
        assert_eq!(
            entries_of(&users, "users", "name", "uid"),
            vec![ListEntry {
                name: "bob".into(),
                value: json!(1001)
            }]
        );
        let firewall = json!({"zones": [{"name": "public", "services": ["ssh", "dhcp"]}, {"name": "home", "services": []}]});
        let names = |es: Vec<ListEntry>| es.into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(
            names(entries_of(&firewall, "zones.services", "", "")),
            ["ssh", "dhcp"]
        );
        assert_eq!(
            names(entries_of(&firewall, "zones", "name", "")),
            ["public", "home"]
        );
        // a bare array, and a device without a connection
        assert_eq!(
            names(entries_of(&json!([{"path": "syslog"}]), "", "path", "")),
            ["syslog"]
        );
        let network =
            json!({"devices": [{"device": "eth0"}, {"device": "wlan0", "connection": "cafe"}]});
        assert_eq!(
            names(entries_of(&network, "devices", "connection", "")),
            ["cafe"]
        );
    }

    /// "Order of work", step 4: the file systems `format_disk` offers are ursine's own list.
    #[test]
    fn the_file_systems_of_format_disk_are_the_ones_ursine_accepts() {
        let cat = Catalog::builtin().unwrap();
        let arg = cat.action("format_disk").unwrap().arg("fstype").unwrap();
        let crate::catalog::Kind::Choice(choices) = &arg.kind else {
            panic!("fstype is a choice")
        };
        let offered: Vec<&str> = choices.iter().filter_map(|c| c.value.as_str()).collect();
        assert_eq!(offered, ursine_api::DISK_FSTYPES);
    }
}
