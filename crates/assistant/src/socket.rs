//! ursine's daemon on its unix socket (`/run/ursine.sock`): one JSON line per request and per
//! reply, with ursine's own types (`ursine-api`), so a protocol change is a compile error. One
//! connection per request, as ursine's own client does. The person logs in once with their
//! password, asked at the first request that needs the daemon and kept in memory only (never in a
//! file, a log, a command line or a prompt of a model). What the daemon answers is untrusted text:
//! it goes to the person through the output sanitizer of the dialogue and never to a model.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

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
/// What is said when the answer to a change was lost after the request went out.
pub const OUTCOME_UNKNOWN: &str =
    "the request was sent; whether it ran is not known; check before trying again";
/// Entries of one list that are kept; a longer list counts as unreadable (no candidate is certain)
/// instead of being cut, because a cut list would call a real name unknown.
pub const MAX_LIST_ENTRIES: usize = 20_000;

/// The whole time one request may take, from the connection to the last byte of the reply. A stuck
/// daemon must not hold the dialogue for ever, and a read must not hold it as long as a change may:
/// the numbers are ursine's own budgets (`ursine_api::timeouts`) plus its write budget, as its own
/// client derives them. Reads and the login get the profile budget (the slowest list read measured
/// on a real machine took 9 seconds), the two reads ursine itself allows 300 seconds get those,
/// changes get the mutation budget and the store-wide garbage collection its own.
fn time_limit(action: Option<&Action>) -> Duration {
    use ursine_api::timeouts::{
        GC_SECS, MUTATE_SECS, PROFILE_SECS, SEARCH_SECS, UPDATE_CHECK_SECS, WRITE_SECS,
    };
    let work = match action {
        None => PROFILE_SECS,
        Some(Action::Search { .. }) => SEARCH_SECS,
        Some(Action::ListNixUpdates) => UPDATE_CHECK_SECS,
        Some(Action::StoreGc) => GC_SECS,
        Some(a) if a.effect() == ursine_api::Effect::ReadOnly => PROFILE_SECS,
        Some(_) => MUTATE_SECS,
    };
    Duration::from_secs(work + WRITE_SECS)
}

/// Why a request got no usable answer, and whether its line had already gone out.
struct Lost {
    sent: bool,
    why: String,
}

/// Asks the person for the password of the named user, without showing it; `None` when there is
/// no answer.
pub type AskPassword = Box<dyn FnMut(&str) -> Option<String>>;

/// Runs one exchange with the daemon; `assistant chat` puts its notice of a long wait around it.
pub type Awaiting = Box<dyn Fn(&mut dyn FnMut())>;

/// Seconds a list read for one message may serve the screens of later messages.
pub const LIST_REUSE_SECS: u64 = 30;

/// One list as it was read: the message and the second of the read, and the entries (`None`: it
/// could not be read).
struct Kept {
    turn: u64,
    at: u64,
    entries: Option<Vec<ListEntry>>,
}

/// The login and the lists read in this conversation.
pub struct Session {
    path: PathBuf,
    user: String,
    ask_password: AskPassword,
    password: Option<String>,
    token: Option<SessionToken>,
    /// Why the login failed during this message: nothing more is sent until the next one.
    login_error: Option<String>,
    /// The entries of each row of `SOURCES` as last read. A read serves the message it was made
    /// for and, for `LIST_REUSE_SECS`, the screens of the next ones; never after a change ran,
    /// and never where `fresh` was asked for (a destructive confirmation, a confirming event).
    reads: BTreeMap<usize, Kept>,
    /// The number of the message being answered, and its second on the caller's clock.
    turn: u64,
    now: u64,
    /// A change was sent during this message: every list is read again from the next one on.
    changed: bool,
    /// The last call was a change whose answer was lost after the request went out.
    unknown: bool,
    awaiting: Option<Awaiting>,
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
            turn: 0,
            now: 0,
            changed: false,
            unknown: false,
            awaiting: None,
        }
    }

    /// Every exchange with the daemon from now on runs inside `f` (the password is asked
    /// outside it, before the login is sent).
    pub fn set_awaiting(&mut self, f: Awaiting) {
        self.awaiting = Some(f);
    }

    fn roundtrip(
        &self,
        token: Option<SessionToken>,
        body: RequestBody,
        limit: Duration,
    ) -> Result<ResponseBody, Lost> {
        let Some(awaiting) = &self.awaiting else {
            return self.roundtrip_now(token, body, limit);
        };
        let mut request = Some((token, body));
        let mut answer = None;
        awaiting(&mut || {
            if let Some((token, body)) = request.take() {
                answer = Some(self.roundtrip_now(token, body, limit));
            }
        });
        answer.unwrap_or_else(|| {
            Err(Lost {
                sent: false,
                why: "the request to ursine was not made".into(),
            })
        })
    }

    /// A new message of the person, at the second `now` of the caller's clock: a failed login
    /// may be retried, and a list is read again when a change ran since its read, when it could
    /// not be read, or when its read is older than `LIST_REUSE_SECS`.
    pub fn new_turn(&mut self, now: u64) {
        self.turn += 1;
        self.now = now;
        let changed = std::mem::take(&mut self.changed);
        self.reads.retain(|_, k| {
            !changed && k.entries.is_some() && now.saturating_sub(k.at) < LIST_REUSE_SECS
        });
        self.login_error = None;
    }

    /// From here on in this message, only a list read during this message is used: one kept from
    /// an earlier message is read again.
    pub fn fresh(&mut self) {
        let turn = self.turn;
        self.reads.retain(|_, k| k.turn == turn);
    }

    /// Why the login failed during this message, if it did.
    pub fn login_error(&self) -> Option<&str> {
        self.login_error.as_deref()
    }

    /// The last call was a change that may or may not have run: its request went out and no
    /// usable answer came back.
    pub fn outcome_unknown(&self) -> bool {
        self.unknown
    }

    fn roundtrip_now(
        &self,
        token: Option<SessionToken>,
        body: RequestBody,
        limit: Duration,
    ) -> Result<ResponseBody, Lost> {
        let deadline = Instant::now() + limit;
        let lost = |sent: bool, why: String| Lost { sent, why };
        let request = Request {
            v: PROTOCOL_VERSION,
            id: Some(1),
            token,
            body,
        };
        let line = serde_json::to_string(&request).map_err(|e| lost(false, e.to_string()))?;
        let unreachable =
            |e: std::io::Error| format!("ursine does not answer at {}: {e}", self.path.display());
        // the time left before every wait: the limit is for the whole request, not for each read
        let left = || {
            deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or_else(|| format!("ursine did not answer within {} seconds", limit.as_secs()))
        };
        let mut stream =
            UnixStream::connect(&self.path).map_err(|e| lost(false, unreachable(e)))?;
        stream
            .set_write_timeout(Some(left().map_err(|e| lost(false, e))?))
            .map_err(|e| lost(false, unreachable(e)))?;
        // from the first byte written on, the daemon may have the request
        stream
            .write_all(format!("{line}\n").as_bytes())
            .map_err(|e| lost(true, unreachable(e)))?;
        let mut reply = Vec::new();
        let mut buf = [0u8; 65536];
        while !reply.contains(&b'\n') {
            if reply.len() as u64 > MAX_REPLY_BYTES {
                return Err(lost(true, "ursine sent an answer that is too long".into()));
            }
            stream
                .set_read_timeout(Some(left().map_err(|e| lost(true, e))?))
                .map_err(|e| lost(true, unreachable(e)))?;
            match stream.read(&mut buf) {
                Ok(0) => {
                    let why = "ursine closed the connection before the end of its answer";
                    return Err(lost(true, why.into()));
                }
                Ok(n) => reply.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    left().map_err(|e| lost(true, e))?;
                }
                Err(e) => return Err(lost(true, unreachable(e))),
            }
        }
        let reply = reply.split(|b| *b == b'\n').next().unwrap_or_default();
        let unreadable =
            |e: serde_json::Error| lost(true, format!("ursine sent an unreadable answer: {e}"));
        // the version first: a daemon of another protocol may answer in a shape this build cannot read
        let v: Value = serde_json::from_slice(reply).map_err(unreadable)?;
        if v["v"] != json!(PROTOCOL_VERSION) {
            return Err(lost(
                true,
                format!(
                    "ursine speaks protocol version {}, this assistant speaks version {PROTOCOL_VERSION}",
                    v["v"]
                ),
            ));
        }
        let response: Response = serde_json::from_value(v).map_err(unreadable)?;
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
            match self
                .roundtrip(None, body, time_limit(None))
                .map_err(|l| l.why)?
            {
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
        self.unknown = false;
        // the lists read before a change say nothing about the system after it
        self.changed |= action.effect() != ursine_api::Effect::ReadOnly;
        // a session that ran out is renewed once with the password in memory
        for renewed in [false, true] {
            let token = self.login()?;
            let body = RequestBody::Call {
                module: action.spec().module,
                action: action.clone(),
                as_user: None,
            };
            let answer = self
                .roundtrip(Some(token), body, time_limit(Some(action)))
                .map_err(|l| {
                    if l.sent && action.effect() != ursine_api::Effect::ReadOnly {
                        self.unknown = true;
                        format!("{OUTCOME_UNKNOWN} ({})", l.why)
                    } else {
                        l.why
                    }
                })?;
            match answer {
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

    /// The entries of one row of `SOURCES`. Its read is made once per message and serves every
    /// row of the same request; only the entries are kept, never the whole answer.
    fn row(&mut self, row: usize) -> Option<Vec<ListEntry>> {
        if !self.reads.contains_key(&row) {
            let (_, action, args, ..) = SOURCES[row];
            let result = list_action(action, args).and_then(|a| self.call(&a));
            for (i, s) in SOURCES.iter().enumerate() {
                if (s.1, s.2) == (action, args) {
                    let entries = result
                        .as_ref()
                        .ok()
                        .map(|v| entries_of(v, s.3, s.4, s.5))
                        .filter(|es| es.len() <= MAX_LIST_ENTRIES);
                    let (turn, at) = (self.turn, self.now);
                    self.reads.insert(i, Kept { turn, at, entries });
                }
            }
        }
        self.reads[&row].entries.clone()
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

    fn outcome_unknown(&self) -> bool {
        self.session.borrow().outcome_unknown()
    }

    fn login_failed(&self) -> bool {
        self.session.borrow().login_error().is_some()
    }
}

// ---------------------------------------------------------------------------------------------
// The system lists, read when they are needed

/// Where each list comes from: the list key, the read action and its arguments (JSON), the path
/// to the entries in the result (fields joined by `.`, arrays walked; empty for the result itself),
/// the field of an entry that is its name (empty: the entry is the name) and the field that is the
/// value sent in an action (empty: the name). Two forms of the name field serve the lists that
/// show a change would do nothing (`crate::catalog::NO_EFFECT`): `name+ports` gives one entry per
/// item of the list field `ports`, named by the name, a space and the item; `name?state=started`
/// gives only the entries whose field `state` reads `started`.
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
        "get_firewall.default_zone",
        "get_firewall",
        "{}",
        "zones",
        "name?default=true",
        "",
    ),
    (
        "get_firewall.open_ports",
        "get_firewall",
        "{}",
        "zones",
        "name+ports",
        "",
    ),
    (
        "get_firewall.open_services",
        "get_firewall",
        "{}",
        "zones",
        "name+services",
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
        "list_services.enabled",
        "list_services",
        "{}",
        "services",
        "name?enabled=true",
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
        "list_services.started",
        "list_services",
        "{}",
        "services",
        "name?state=started",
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
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    let plain = |name: String| ListEntry {
        value: json!(name),
        name,
    };
    if let Some((name, items)) = name.split_once('+') {
        let pairs = found.into_iter().flat_map(|e| {
            let of = text(&e[name]);
            let items = e[items].as_array().cloned().unwrap_or_default();
            items.into_iter().map(move |i| format!("{of} {}", text(&i)))
        });
        return pairs.map(plain).collect();
    }
    if let Some((name, (key, want))) = name
        .split_once('?')
        .and_then(|(n, c)| Some((n, c.split_once('=')?)))
    {
        let kept = found.into_iter().filter(|e| text(&e[key]) == want);
        return kept
            .filter_map(|e| e[name].as_str().map(String::from))
            .map(plain)
            .collect();
    }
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

/// The lists of the machine, each read from the daemon when the dialogue asks for it, at most
/// once per message, and kept for the next messages as `Session::new_turn` says. A list that cannot be read is `None`: "a check that cannot be made makes no
/// candidate certain".
pub struct LiveLists(pub Rc<RefCell<Session>>);

impl SystemLists for LiveLists {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        let mut out: Vec<ListEntry> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut known = false;
        for (row, source) in SOURCES.iter().enumerate().filter(|(_, s)| s.0 == key) {
            known = true;
            // the scope is the arguments of the read (`{"system":true}`): the same name in two
            // scopes is two entries
            for e in self.0.borrow_mut().row(row)? {
                if seen.insert((e.name.clone(), source.2)) {
                    out.push(e);
                }
            }
        }
        known.then_some(out)
    }

    fn fresh(&self) {
        self.0.borrow_mut().fresh();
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
        // the lists that show a change would do nothing: a zone with each open port, the
        // services of one state
        let zones = json!({"zones": [{"name": "public", "ports": ["22/tcp", "80/tcp"]}, {"name": "home", "ports": []}]});
        assert_eq!(
            names(entries_of(&zones, "zones", "name+ports", "")),
            ["public 22/tcp", "public 80/tcp"]
        );
        let services = json!({"services": [{"name": "sshd", "state": "started", "enabled": true},
            {"name": "cupsd", "state": "stopped", "enabled": true}]});
        assert_eq!(
            names(entries_of(&services, "services", "name?state=started", "")),
            ["sshd"]
        );
        assert_eq!(
            names(entries_of(&services, "services", "name?enabled=true", "")),
            ["sshd", "cupsd"]
        );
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

    /// A daemon for one test: every login is accepted, every call is answered by `answer` (`None`:
    /// half a reply, then the connection stays open until the client leaves). The calls are counted.
    fn daemon(
        name: &str,
        answer: fn(&Action) -> Option<Value>,
    ) -> (PathBuf, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::io::BufRead;
        let path =
            std::env::temp_dir().join(format!("assistant-{name}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = calls.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                let request: Request = serde_json::from_str(&line).unwrap();
                let response = match &request.body {
                    RequestBody::Auth { .. } => {
                        Response::auth_ok(request.id, SessionToken::new("t"), 60)
                    }
                    RequestBody::Call { action, .. } => {
                        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        match answer(action) {
                            Some(v) => Response::ok(request.id, v),
                            None => {
                                stream.write_all(b"{\"v\":").unwrap();
                                // wait for the client to give up: the end of its side of the connection
                                let _ = stream.read(&mut [0u8; 1]);
                                continue;
                            }
                        }
                    }
                };
                writeln!(stream, "{}", serde_json::to_string(&response).unwrap()).unwrap();
            }
        });
        (path, calls)
    }

    fn lists(path: &Path) -> LiveLists {
        let session = Session::new(path, "ada", Box::new(|_| Some("password".into())));
        LiveLists(Rc::new(RefCell::new(session)))
    }

    #[test]
    fn one_read_serves_every_list_of_its_answer_and_two_scopes_keep_their_entries() {
        let (path, calls) = daemon("scopes", |a| {
            Some(match a {
                Action::GetNetwork => json!({"devices": [{"device": "eth0", "connection": "home"}],
                    "profiles": [{"name": "home"}, {"name": "cafe"}]}),
                Action::ListFlatpak { system } => json!({"packages": [
                    {"app_id": "org.both.App"},
                    {"app_id": if *system { "org.system.App" } else { "org.user.App" }}]}),
                _ => json!({}),
            })
        });
        let lists = lists(&path);
        let names = |key: &str| -> Vec<String> {
            let es = lists.entries(key).unwrap();
            es.into_iter().map(|e| e.name).collect()
        };
        // the saved and the active connections are one list without a name twice
        assert_eq!(names("get_network.connections"), ["home", "cafe"]);
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        // an application installed for the person and for the system is there once per scope
        assert_eq!(
            names("list_flatpak.apps"),
            [
                "org.both.App",
                "org.user.App",
                "org.both.App",
                "org.system.App"
            ]
        );
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        let n = || calls.load(std::sync::atomic::Ordering::SeqCst);
        // the next message, a few seconds later: the entries are reused, nothing is read
        lists.0.borrow_mut().new_turn(5);
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(n(), 3);
        // where a fresh read is asked for, a list of an earlier message is read again, once
        lists.fresh();
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(names("get_network.connections"), ["home", "cafe"]);
        lists.fresh();
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(n(), 4);
        // a change ran: from the next message on every list is read again
        lists.0.borrow_mut().new_turn(6);
        let change = list_action_any(r#"{"action":"forget_network","connection":"cafe"}"#);
        lists.0.borrow_mut().call(&change).unwrap();
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(n(), 5);
        lists.0.borrow_mut().new_turn(7);
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(n(), 6);
        // a list older than the limit is read again; the clock is the caller's
        lists.0.borrow_mut().new_turn(7 + LIST_REUSE_SECS - 1);
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(n(), 6);
        lists.0.borrow_mut().new_turn(7 + LIST_REUSE_SECS);
        assert_eq!(names("get_network.devices"), ["eth0"]);
        assert_eq!(n(), 7);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_list_longer_than_the_cap_is_unreadable_not_cut() {
        let (path, _) = daemon("cap", |a| {
            let n = match a {
                Action::ListGroups => MAX_LIST_ENTRIES + 1,
                _ => MAX_LIST_ENTRIES,
            };
            let names: Vec<String> = (0..n).map(|i| format!("g{i}")).collect();
            Some(
                json!({"groups": names, "services": names.iter().map(|n| json!({"name": n})).collect::<Vec<_>>()}),
            )
        });
        let lists = lists(&path);
        assert_eq!(lists.entries("list_groups.groups"), None);
        assert_eq!(
            lists.entries("list_services.services").map(|es| es.len()),
            Some(MAX_LIST_ENTRIES)
        );
        let _ = std::fs::remove_file(path);
    }

    /// The limit is for the whole request: a daemon that starts its answer and never ends it is
    /// left when the limit is over, and the request counts as sent.
    #[test]
    fn a_request_ends_at_its_deadline_also_when_the_answer_has_begun() {
        let (path, _) = daemon("deadline", |_| None);
        let session = Session::new(&path, "ada", Box::new(|_| None));
        let body = RequestBody::Call {
            module: Action::ListGroups.spec().module,
            action: Action::ListGroups,
            as_user: None,
        };
        let lost = session
            .roundtrip(
                Some(SessionToken::new("t")),
                body,
                Duration::from_millis(20),
            )
            .expect_err("no answer");
        assert!(lost.why.contains("did not answer within"), "{}", lost.why);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_read_gets_less_time_than_a_change_and_each_gets_the_budget_of_ursine() {
        use ursine_api::timeouts::*;
        let secs = |a: &Action| time_limit(Some(a)).as_secs();
        assert_eq!(time_limit(None).as_secs(), PROFILE_SECS + WRITE_SECS);
        assert_eq!(secs(&Action::ListUsers), PROFILE_SECS + WRITE_SECS);
        assert_eq!(
            secs(&Action::ListNixUpdates),
            UPDATE_CHECK_SECS + WRITE_SECS
        );
        assert_eq!(secs(&Action::StoreGc), GC_SECS + WRITE_SECS);
        let change = list_action_any(r#"{"action":"forget_network","connection":"x"}"#);
        assert_eq!(secs(&change), MUTATE_SECS + WRITE_SECS);
        assert!(secs(&Action::ListUsers) < secs(&change) / 5);
    }

    fn list_action_any(text: &str) -> Action {
        serde_json::from_str(text).unwrap()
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
