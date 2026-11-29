//! ursine's daemon on its unix socket (`/run/ursine.sock`): one JSON line per request and per
//! reply, with ursine's own types (`ursine-api`), so a protocol change is a compile error. One
//! connection per request, as ursine's own client does. The person gives their password once,
//! at the first request that needs the daemon; it is kept in memory only (never in a file, a log,
//! a command line or a prompt of a model). A read goes out on a session that may only read
//! (`read_only` of ursine's login); a session that may change the system is opened, with the
//! password in memory, only when a change is about to be sent. What the daemon answers is untrusted text:
//! it goes to the person through the output sanitizer of the dialogue and never to a model.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use assistant_service::debug::Recorder;
use serde_json::{json, Value};
use ursine_api::{
    Action, ApiError, ErrorCode, Request, RequestBody, Response, ResponseBody, SessionToken,
    PROTOCOL_VERSION,
};

use crate::catalog::{Call, Catalog};
use crate::dialogue::Ursine;
use crate::lists::{ListEntry, SystemLists};

pub const DEFAULT_SOCKET: &str = "/run/ursine.sock";
/// The name this program gives the daemon at login, for the daemon's own record of its clients.
pub const CLIENT: &str = "feralos-assistant";
/// How a daemon that does not know an action's name begins its answer (`socket.rs` of ursine:
/// the request line did not decode, so nothing of it was carried out).
const UNKNOWN_ACTION: &str = "bad request line: unknown variant";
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
        Some(a) if a.is_read_only() => PROFILE_SECS,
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
    /// The session that may only read, and the one that may change the system. A daemon older
    /// than the read-only login answers every login with a full session: it is then kept as both.
    read_token: Option<SessionToken>,
    full_token: Option<SessionToken>,
    /// The daemon did not know an action by its current name: it is older than ursine's renaming,
    /// so from then on every action goes out under the name that daemon knows.
    legacy_names: bool,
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
    recorder: Recorder,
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
            read_token: None,
            full_token: None,
            legacy_names: false,
            login_error: None,
            reads: BTreeMap::new(),
            turn: 0,
            now: 0,
            changed: false,
            unknown: false,
            awaiting: None,
            recorder: Recorder::off(),
        }
    }

    /// Every exchange with the daemon from now on runs inside `f` (the password is asked
    /// outside it, before the login is sent).
    pub fn set_awaiting(&mut self, f: Awaiting) {
        self.awaiting = Some(f);
    }

    /// The debug record of this conversation: the login, every call to the daemon with its answer,
    /// and the jobs the answers tell of.
    pub fn set_recorder(&mut self, recorder: Recorder) {
        self.recorder = recorder;
    }

    /// Wait `d` between two reads of a job, under the notice of a long wait when there is one.
    pub fn pause(&self, d: Duration) {
        match &self.awaiting {
            Some(awaiting) => awaiting(&mut || std::thread::sleep(d)),
            None => std::thread::sleep(d),
        }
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

    /// A read of a list asks the person nothing: the password is known, a session is held, or the login already failed
    /// during this message (no password is asked again until the next one).
    pub fn logged_in(&self) -> bool {
        self.password.is_some() || self.read_token.is_some() || self.full_token.is_some() || self.login_error.is_some()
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
        let mut line = serde_json::to_value(&request).map_err(|e| lost(false, e.to_string()))?;
        if self.legacy_names {
            if let Some(name) = line["action"]["action"].as_str() {
                line["action"]["action"] = json!(toolgen::legacy_name(name));
            }
        }
        let line = line.to_string();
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
        // fixed sentences of ours: the daemon's own values (and the parser's text, which quotes them) are never shown
        let unreadable = |_: serde_json::Error| lost(true, "ursine sent an unreadable answer".into());
        // the version first: a daemon of another protocol may answer in a shape this build cannot read
        let v: Value = serde_json::from_slice(reply).map_err(unreadable)?;
        if v["v"] != json!(PROTOCOL_VERSION) {
            return Err(lost(
                true,
                format!("ursine speaks another protocol version than this assistant (version {PROTOCOL_VERSION})"),
            ));
        }
        let response: Response = serde_json::from_value(v).map_err(unreadable)?;
        Ok(response.body)
    }

    /// The session for a read (`full` false) or for a change, logging in when there is none: the
    /// password is asked once and kept while it is accepted, so the second login asks nothing.
    fn login(&mut self, full: bool) -> Result<SessionToken, String> {
        let held = if full {
            &self.full_token
        } else {
            &self.read_token
        };
        if let Some(t) = held {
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
                read_only: !full,
                client: Some(CLIENT.into()),
            };
            match self
                .roundtrip(None, body, time_limit(None))
                .map_err(|l| l.why)?
            {
                ResponseBody::AuthOk { read_only, .. } if full && read_only => {
                    Err("ursine gave a session that may only read".to_string())
                }
                ResponseBody::AuthOk {
                    token, read_only, ..
                } => {
                    self.password = Some(password);
                    Ok((token, read_only))
                }
                // a sentence of our own for each code, never the daemon's text: the request held the password
                // (the thirteenth critic round)
                ResponseBody::Err { error } => Err(match error.code {
                    ErrorCode::Unauthorized => "wrong password".to_string(),
                    ErrorCode::Forbidden => "this user may not use ursine".to_string(),
                    ErrorCode::RateLimited => "too many failed logins; wait, then try again".to_string(),
                    code => format!("ursine refused the login ({})", code.as_str()),
                }),
                ResponseBody::Ok { .. } => Err("ursine answered the login with a result".into()),
            }
        })();
        // the user and the result; never the password, and not the daemon's answer (it holds a token)
        self.recorder.record(
            "ursine_login",
            json!({"user": self.user, "read_only": !full, "ok": result.is_ok(),
                   "error": result.as_ref().err()}),
        );
        match result {
            Ok((token, read_only)) => {
                if !read_only {
                    self.full_token = Some(token.clone());
                }
                if !full {
                    self.read_token = Some(token.clone());
                }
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

    /// One action as the logged-in person; `Err` is what the person is told. For the lists the
    /// dialogue reads (fixed read actions, no secret argument); the dialogue's own calls go
    /// through `call_masked`.
    pub fn call(&mut self, action: &Action) -> Result<Value, String> {
        self.call_masked(action, None)
    }

    /// As `call`. `masked` is the call as `Catalog::masked_json` shows it (the one masking of
    /// secret values): the debug record holds it in place of the arguments.
    pub fn call_masked(
        &mut self,
        action: &Action,
        masked: Option<Value>,
    ) -> Result<Value, String> {
        let call = self.recorder.call();
        let wire = serde_json::to_value(action).unwrap_or_default();
        let name = wire["action"].as_str().unwrap_or_default().to_string();
        let (purpose, mut arguments) = match masked {
            Some(m) => (if action.is_mutating() { "change" } else { "read" }, m),
            // a change that came without its masked form is recorded without its arguments
            None if action.is_mutating() => ("change", json!({})),
            None => ("list", masked_wire(&wire)),
        };
        if let Some(o) = arguments.as_object_mut() {
            o.remove("action");
        }
        self.recorder.record(
            "ursine_call",
            json!({"call": call, "purpose": purpose, "action": name, "arguments": arguments}),
        );
        let result = self.call_now(action);
        match &result {
            Ok(answer) => {
                let fields = json!({"call": call, "ok": true, "answer": answer});
                self.recorder.record("ursine_answer", fields);
                self.record_job(call, purpose, &name, &wire, answer);
            }
            Err(why) => self.recorder.record(
                "ursine_answer",
                json!({"call": call, "ok": false, "error": why, "unknown_outcome": self.unknown}),
            ),
        }
        result
    }

    /// What an answer says of a job: a change accepted as one, a read of one. A job that ursine
    /// accepted can end with an error later, and only the read shows it.
    fn record_job(&self, call: u64, purpose: &str, name: &str, wire: &Value, answer: &Value) {
        if let (true, Some(job)) = (purpose == "change", answer["job_id"].as_str()) {
            let fields = json!({"call": call, "job_id": job, "phase": "started"});
            self.recorder.record("job", fields);
        }
        if name == "job_output" {
            self.recorder.record(
                "job",
                json!({"call": call, "job_id": wire["job_id"], "phase": "read",
                       "status": answer["status"], "exit_code": answer["exit_code"],
                       "offset": answer["offset"], "truncated": answer["truncated"]}),
            );
        }
    }

    fn call_now(&mut self, action: &Action) -> Result<Value, String> {
        self.unknown = false;
        let changes = action.is_mutating();
        // the lists read before a change say nothing about the system after it
        self.changed |= changes;
        // Each of these happens at most once per call: a session that ran out is renewed with
        // the password in memory; a call the daemon refuses to a read-only session is sent again
        // on a full one; an action the daemon does not know by its current name is sent again
        // under its older name (the daemon had decoded nothing, so nothing ran).
        let (mut full, mut renewed) = (changes, false);
        loop {
            let token = self.login(full)?;
            let body = RequestBody::Call {
                module: action.spec().module,
                action: action.clone(),
                as_user: None,
            };
            let answer = self
                .roundtrip(Some(token.clone()), body, time_limit(Some(action)))
                .map_err(|l| {
                    if l.sent && changes {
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
                    renewed = true;
                    for held in [&mut self.read_token, &mut self.full_token] {
                        held.take_if(|t| *t == token);
                    }
                }
                ResponseBody::Err { error }
                    if error.code == ErrorCode::Forbidden
                        && !full
                        && error
                            .fix
                            .as_deref()
                            .is_some_and(|f| f.contains("read_only")) =>
                {
                    full = true;
                }
                ResponseBody::Err { error }
                    if error.code == ErrorCode::Invalid
                        && !self.legacy_names
                        && error.message.starts_with(UNKNOWN_ACTION) =>
                {
                    self.legacy_names = true;
                }
                ResponseBody::Err { error } => return Err(say(&error)),
                ResponseBody::AuthOk { .. } => {
                    return Err("ursine answered a call with a session".into())
                }
            }
        }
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
        let masked = self.cat.masked_json(call);
        let result = self
            .session
            .borrow_mut()
            .call_masked(&action, Some(masked))?;
        Ok(serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string()))
    }

    fn outcome_unknown(&self) -> bool {
        self.session.borrow().outcome_unknown()
    }

    fn login_failed(&self) -> bool {
        self.session.borrow().login_error().is_some()
    }

    fn pause(&mut self, d: Duration) {
        self.session.borrow().pause(d);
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
    // every device by its address, and a paired one also by the name it gives itself (its value the
    // address): a paired device is a trusted name both ways (`Catalog::entry_trusted`)
    (
        "get_bluetooth.devices",
        "get_bluetooth",
        "{}",
        "devices",
        "address|name?paired=true",
        "",
    ),
    // the devices already paired: the entries of the list above that no nearby device names
    (
        "get_bluetooth.paired",
        "get_bluetooth",
        "{}",
        "devices",
        "address?paired=true",
        "",
    ),
    // what tells two devices apart on a choice: the name each one gives itself
    (
        "get_bluetooth.names",
        "get_bluetooth",
        "{}",
        "devices",
        "address",
        "name",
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
        "get_network.wifi",
        "get_network",
        "{}",
        "wifi",
        "ssid",
        "",
    ),
    // what tells two networks apart on a choice: the signal of each
    (
        "get_network.wifi_signal",
        "get_network",
        "{}",
        "wifi",
        "ssid",
        "signal",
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
        "list_installed_nix.packages",
        "list_installed_nix",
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
    if a.is_mutating() {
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
    // `first|second?key=want`: an entry named by the first field for every item, and one named by the
    // second for each item whose field `key` reads `want`, both with the value of `value` (the first field
    // when it is empty)
    if let Some((first, second)) = name.split_once('|') {
        let value = if value.is_empty() { first } else { value };
        let mut out = entries_of(result, path, first, value);
        out.extend(entries_of(result, path, second, value));
        return out;
    }
    if let Some((name, (key, want))) = name
        .split_once('?')
        .and_then(|(n, c)| Some((n, c.split_once('=')?)))
    {
        let kept = found.into_iter().filter(|e| text(&e[key]) == want);
        return kept
            .filter_map(|e| {
                let n = e[name].as_str()?.to_string();
                Some(if value.is_empty() { plain(n) } else { ListEntry { name: n, value: e[value].clone() } })
            })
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

/// The arguments of a read that came without a masked form, masked as `Catalog::masked_json` masks them
/// (a secret, an address answer, user information of an address): the dry-run previews of
/// `SocketUrsine::preview` and any read a later action adds go through here.
fn masked_wire(wire: &Value) -> Value {
    thread_local!(static CAT: Option<Catalog> = Catalog::builtin().ok());
    let mut call = Call::new(wire["action"].as_str().unwrap_or_default());
    for (k, v) in wire.as_object().into_iter().flatten().filter(|(k, _)| *k != "action") {
        call.args.insert(k.clone(), v.clone());
    }
    // a catalogue that cannot be read records no arguments rather than the raw ones
    CAT.with(|c| c.as_ref().map_or(json!({}), |c| c.masked_json(&call)))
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

    fn ready(&self) -> bool {
        self.0.borrow().logged_in()
    }

    fn preview(&self, call: &Call) -> Option<Value> {
        // shortcut: read at every rendering of the confirmation; keep it per message if a dry run gets slow
        let dry = call.to_action().ok().filter(Action::is_read_only)?;
        self.0.borrow_mut().call(&dry).ok()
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
        // besides the lists of the arguments: the trusted list and the detail lists of each broadcast
        // list (`list_sources` of `structure.json`)
        let companions = cat.list_sources.values().flat_map(|s| s.trusted.iter().chain(&s.details).cloned());
        // the lists of the recipe core are read by the recipe lists (`composite::CompositeLists`), not by a row here
        let argument_lists = cat.list_keys().into_iter().filter(|k| !crate::recipe::RECIPE_LISTS.contains(&k.as_str()));
        assert_eq!(keys, argument_lists.chain(companions).collect());
        for (key, action, args, ..) in SOURCES {
            list_action(action, args).unwrap_or_else(|e| panic!("{key}: {e}"));
            assert_eq!(key.split('.').next(), Some(*action), "{key}");
        }
        assert!(list_action("delete_user", r#"{"name":"bob"}"#).is_err());
    }

    /// The nearby Bluetooth devices: all of them (a paired one also by the name it gives itself), the paired
    /// ones (no other device names those), and the name each gives itself; the scanned networks with their signal. From ursine's own types.
    #[test]
    fn the_lists_of_names_other_devices_give_are_read_with_what_tells_them_apart() {
        let device = |address: &str, name: &str, paired: bool| ursine_api::BluetoothDevice {
            address: address.into(), name: name.into(), connected: false, paired, trusted: false, battery: None,
        };
        let view = serde_json::to_value(json!({"devices": [device("AA:00", "JBL Charge", true), device("BB:00", "new", false)]})).unwrap();
        let names = |es: Vec<ListEntry>| es.into_iter().map(|e| (e.name, e.value)).collect::<Vec<_>>();
        let row = |key: &str| SOURCES.iter().find(|s| s.0 == key).copied().unwrap();
        let read = |key: &str, v: &Value| { let (_, _, _, path, name, value) = row(key); names(entries_of(v, path, name, value)) };
        // a paired device is listed by its address and by the name it gives itself, both with its address
        // (rule 5 of the tenth critic round); a device not paired only by its address
        assert_eq!(read("get_bluetooth.devices", &view), [("AA:00".into(), json!("AA:00")), ("BB:00".into(), json!("BB:00")), ("JBL Charge".into(), json!("AA:00"))]);
        assert_eq!(read("get_bluetooth.paired", &view), [("AA:00".into(), json!("AA:00"))]);
        assert_eq!(read("get_bluetooth.names", &view), [("AA:00".into(), json!("JBL Charge")), ("BB:00".into(), json!("new"))]);
        let wifi = serde_json::to_value(json!({"wifi": [ursine_api::WifiNetwork { ssid: "Cafe".into(), signal: 70, security: "wpa2".into(), active: false }]})).unwrap();
        assert_eq!(read("get_network.wifi_signal", &wifi), [("Cafe".into(), json!(70))]);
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
                    RequestBody::Auth { read_only, .. } => {
                        Response::auth_ok(request.id, SessionToken::new("t"), 60, *read_only, None)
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

    /// A read of a list is ready (asks the person nothing) only once a login was made: the redaction reads no list
    /// before that (`secret::redact_message`), so the password is asked when an action needs ursine.
    #[test]
    fn the_lists_are_ready_only_after_a_login() {
        let (path, _) = daemon("ready", |_| Some(json!({"users": []})));
        let asked = Rc::new(std::cell::Cell::new(0));
        let counted = asked.clone();
        let session = Session::new(&path, "ada", Box::new(move |_| { counted.set(counted.get() + 1); Some("password".into()) }));
        let lists = LiveLists(Rc::new(RefCell::new(session)));
        assert!(!lists.ready());
        assert_eq!(asked.get(), 0);
        assert!(lists.entries("list_users.users").is_some());
        assert_eq!(asked.get(), 1);
        assert!(lists.ready());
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

    /// What a stand-in daemon saw: every login (`login read` or `login full`) and every call
    /// (its session and the action name as it was on the wire), in order.
    type Seen = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// A daemon that keeps the scope of a session as ursine does: a session that may only read is
    /// refused every action `writes` names, with ursine's own error. With `old` it is a daemon
    /// from before the renaming and the read-only login: it knows no name of the alias table's
    /// right side and gives a full session whatever is asked.
    fn scoped_daemon(name: &str, writes: fn(&Action) -> bool, old: bool) -> (PathBuf, Seen) {
        use std::io::BufRead;
        let path =
            std::env::temp_dir().join(format!("assistant-{name}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let seen = Seen::default();
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                let raw: Value = serde_json::from_str(&line).unwrap();
                let wire = raw["action"]["action"].as_str().unwrap_or("").to_string();
                let scope = raw["token"].as_str().unwrap_or("none").to_string();
                let request: Request = serde_json::from_value(raw).unwrap();
                let note = |s: String| log.lock().unwrap().push(s);
                let response = match &request.body {
                    RequestBody::Auth {
                        read_only, client, ..
                    } => {
                        assert_eq!(client.as_deref(), Some(CLIENT));
                        let scope = if *read_only && !old { "read" } else { "full" };
                        note(format!("login {scope}"));
                        let read_only = scope == "read";
                        Response::auth_ok(request.id, SessionToken::new(scope), 60, read_only, None)
                    }
                    RequestBody::Call { action, .. } => {
                        note(format!("{scope} {wire}"));
                        if old && (toolgen::legacy_name(&wire) != wire || wire == "reboot") {
                            let why = format!("{UNKNOWN_ACTION} `{wire}`, expected one of");
                            Response::err(None, ApiError::invalid(why))
                        } else if scope == "read" && writes(action) {
                            Response::err(
                                request.id,
                                ApiError::new(ErrorCode::Forbidden, "a read-only credential cannot run a mutating action")
                                    .with_fix("this credential is read-only; authenticate again without read_only"),
                            )
                        } else {
                            Response::ok(request.id, json!({"ran": wire}))
                        }
                    }
                };
                writeln!(stream, "{}", serde_json::to_string(&response).unwrap()).unwrap();
            }
        });
        (path, seen)
    }

    /// The password is asked once: the count of the questions is returned beside the session.
    fn asked_session(path: &Path) -> (Session, Rc<std::cell::Cell<usize>>) {
        let asked = Rc::new(std::cell::Cell::new(0));
        let count = asked.clone();
        let ask = Box::new(move |_: &str| {
            count.set(count.get() + 1);
            Some("password".to_string())
        });
        (Session::new(path, "ada", ask), asked)
    }

    #[test]
    fn a_read_never_opens_a_full_session_and_a_change_opens_one_without_a_second_question() {
        let (path, seen) = scoped_daemon("scope", Action::is_mutating, false);
        let (mut session, asked) = asked_session(&path);
        session.call(&Action::ListUsers).unwrap();
        session
            .call(&Action::ListApkUpdates { refresh: false })
            .unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            ["login read", "read list_users", "read list_apk_updates"]
        );
        // a change, and the read whose call writes: one full login, the password is not asked again
        let change = list_action_any(r#"{"action":"forget_network","connection":"cafe"}"#);
        session.call(&change).unwrap();
        session
            .call(&Action::ListApkUpdates { refresh: true })
            .unwrap();
        // a read after the change is still sent on the session that may only read
        session.call(&Action::ListGroups).unwrap();
        assert_eq!(
            seen.lock().unwrap()[3..],
            [
                "login full",
                "full forget_network",
                "full list_apk_updates",
                "read list_groups"
            ]
        );
        assert_eq!(asked.get(), 1);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_dry_run_preview_leaves_no_secret_shaped_value_in_the_debug_record() {
        let (path, _) = scoped_daemon("preview-mask", Action::is_mutating, false);
        let (mut session, _) = asked_session(&path);
        let dir = std::env::temp_dir().join(format!("assistant-preview-mask-{}", std::process::id()));
        let recorder = Recorder::open(&dir).unwrap();
        let file = recorder.path().unwrap().to_path_buf();
        session.set_recorder(recorder);
        let dry = list_action_any(
            r#"{"action":"restore_snapshot","snapshot":"s1","target":"https://bob:hunter2@host/x","dry_run":true}"#,
        );
        assert!(dry.is_read_only());
        session.call(&dry).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("restore_snapshot"), "{text}");
        assert!(!text.contains("hunter2") && !text.contains("bob:"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_change_refused_to_the_read_only_session_is_sent_once_more_on_a_full_one() {
        // this daemon counts `list_groups` as a change, which this build does not: the refusal
        // of the read-only session is answered by one full login, and the call is sent again
        let (path, seen) = scoped_daemon("raise", |a| matches!(a, Action::ListGroups), false);
        let (mut session, asked) = asked_session(&path);
        assert_eq!(
            session.call(&Action::ListGroups).unwrap(),
            json!({"ran": "list_groups"})
        );
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "login read",
                "read list_groups",
                "login full",
                "full list_groups"
            ]
        );
        assert_eq!(asked.get(), 1);
        // a refusal that is not about the scope is told, and no full session is opened for it
        let (path2, seen2) = scoped_daemon("raise2", |_| false, false);
        let (mut plain, _) = asked_session(&path2);
        plain.call(&Action::ListUsers).unwrap();
        assert_eq!(*seen2.lock().unwrap(), ["login read", "read list_users"]);
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(path2);
    }

    #[test]
    fn a_daemon_from_before_the_renaming_is_spoken_to_with_the_older_names() {
        let (path, seen) = scoped_daemon("old", Action::is_mutating, true);
        let (mut session, asked) = asked_session(&path);
        // its one session serves reads and changes; the first renamed action is sent twice
        session.call(&Action::ListUsers).unwrap();
        assert_eq!(
            session.call(&Action::ListInstalled).unwrap(),
            json!({"ran": "list_installed"})
        );
        let install = list_action_any(r#"{"action":"install_nix","package":"hello"}"#);
        assert_eq!(session.call(&install).unwrap(), json!({"ran": "install"}));
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "login full",
                "full list_users",
                "full list_installed_nix",
                "full list_installed",
                "full install"
            ]
        );
        // ursine's types ignore a field they do not know, so the older daemon reads a call that
        // carries a newer argument (`refresh`) as the call it knows
        let older = r#"{"action":"list_users","refresh":false}"#;
        assert_eq!(list_action_any(older), Action::ListUsers);
        // an action that daemon does not have at all is refused once, with its own words
        let e = session.call(&Action::Reboot).unwrap_err();
        assert!(e.contains("unknown variant"), "{e}");
        assert_eq!(asked.get(), 1);
        let _ = std::fs::remove_file(path);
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
