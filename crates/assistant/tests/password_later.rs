//! The password of ursine is asked later (`docs/designs/dialogue-result.md`, "The password is asked when an action
//! needs ursine"). The redaction used to read the lists of the routed module to keep a word the system lists, and a
//! list is read by logging in to ursine, so a request with one unknown word asked the password before the first
//! screen. Now the request is understood first: while a read would still need a login (`SystemLists::ready` false),
//! no list is read for the redaction, and a word that would have been kept as a listed name is hidden instead (the
//! safe side). Once the lists are readable the redaction keeps them as before.

use std::cell::Cell;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::{ListEntry, StaticLists, SystemLists};
use serde_json::{json, Value};

/// Lists that count their reads, and say whether a read would still ask for the password.
struct Counted {
    lists: StaticLists,
    ready: bool,
    reads: Rc<Cell<usize>>,
}

impl SystemLists for Counted {
    fn entries(&self, key: &str) -> Option<Vec<ListEntry>> {
        self.reads.set(self.reads.get() + 1);
        self.lists.entries(key)
    }

    fn ready(&self) -> bool {
        self.ready
    }
}

struct Says(Value);
impl Proposer for Says {
    fn propose(&mut self, module: &str, _request: &str) -> Proposal {
        Proposal::from_value(&Catalog::builtin().unwrap(), module, &self.0)
    }
}

struct Ranks(Vec<&'static str>);
impl Ranker for Ranks {
    fn rank(&mut self, _request: &str) -> Option<Vec<String>> {
        Some(self.0.iter().map(|s| s.to_string()).collect())
    }
}

struct Daemon;
impl Ursine for Daemon {
    fn execute(&mut self, _call: &Call) -> Result<String, String> {
        Ok("ok".into())
    }
}

fn dialogue(ready: bool, answer: Value, ranking: &[&'static str]) -> (Dialogue<'static>, Rc<Cell<usize>>) {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let reads = Rc::new(Cell::new(0));
    let services = vec![ListEntry { name: "sshd".into(), value: json!("sshd") }];
    let lists = StaticLists([("list_services.services".to_string(), services)].into());
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(answer)),
        Box::new(Daemon),
        Box::new(Counted { lists, ready, reads: reads.clone() }),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Ranks(ranking.to_vec())));
    (d, reads)
}

#[test]
fn a_request_with_an_unknown_word_reads_no_list_before_its_first_screen() {
    let (mut d, reads) = dialogue(false, json!({"action": "search_apk", "query": "tmux"}), &["search_apk", "list_apk"]);
    let reply = d.message("search alpine packages for tmux", 1);
    assert_eq!(reply.tag, Tag::Choose, "{}", reply.text);
    assert_eq!(reads.get(), 0, "a list was read, which logs in to ursine and asks the password");
}

#[test]
fn a_listed_name_is_hidden_while_no_list_can_be_read_and_kept_once_one_can() {
    let (locked, reads) = dialogue(false, json!({"action": "list_services"}), &["list_services"]);
    assert_eq!(locked.shown_request("restart sshd"), "restart [hidden]");
    assert_eq!(reads.get(), 0);
    let (open, reads) = dialogue(true, json!({"action": "list_services"}), &["list_services"]);
    assert_eq!(open.shown_request("restart sshd"), "restart sshd");
    assert!(reads.get() > 0);
}

