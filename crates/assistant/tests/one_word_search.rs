//! A search text of several words is asked again before any call (`docs/designs/dialogue-result.md`, "ursine searches
//! one word at a time"). ursine refuses a package search whose text holds a space ("invalid apk search query"); the
//! assistant used to send it and say so after the refusal. Now a text of several words, proposed by the model or typed
//! at the question, sends no call: the question says that ursine searches one word at a time, and a one word answer
//! searches. The cases are the lines 150, 175, 182 and 187 of the session of 2026-11-28.

use std::cell::RefCell;
use std::rc::Rc;

use assistant::catalog::{builtin_tools, Call, Catalog};
use assistant::dialogue::*;
use assistant::lists::StaticLists;
use serde_json::{json, Value};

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

struct Daemon(Rc<RefCell<Vec<Call>>>);
impl Ursine for Daemon {
    fn execute(&mut self, call: &Call) -> Result<String, String> {
        self.0.borrow_mut().push(call.clone());
        Ok(r#"{"packages": []}"#.into())
    }
}

fn rig(answer: Value, ranking: &[&'static str]) -> (Dialogue<'static>, Rc<RefCell<Vec<Call>>>) {
    let cat: &'static Catalog = Box::leak(Box::new(Catalog::builtin().unwrap()));
    let sent = Rc::new(RefCell::new(Vec::new()));
    let mut d = Dialogue::new(
        cat,
        builtin_tools(),
        assistant::router::STEP1,
        Box::new(Says(answer)),
        Box::new(Daemon(sent.clone())),
        Box::new(StaticLists::default()),
        Params::default(),
    )
    .unwrap();
    d.set_ranker(Box::new(Ranks(ranking.to_vec())));
    (d, sent)
}

/// The request, and the first option when the screen is a choice (the search is the first one offered).
fn first_screen(d: &mut Dialogue<'static>, request: &str) -> Reply {
    let reply = d.message(request, 1);
    if reply.tag == Tag::Choose {
        return d.message("1", 1);
    }
    reply
}

const ONE_WORD: &str = "ursine searches one word at a time";

#[test]
fn a_search_text_the_model_proposes_with_several_words_asks_for_one_word_and_sends_nothing() {
    for (request, answer, ranking) in [
        (
            "search alpine packages for list disks",
            json!({"action": "search_apk", "query": "list disks"}),
            ["search_apk", "list_apk"],
        ),
        (
            "search the alpine packages for users and groups",
            json!({"action": "search_apk", "query": "users and groups"}),
            ["search_apk", "list_apk"],
        ),
        (
            "search nix for list users",
            json!({"action": "search_nix", "query": "list users"}),
            ["search_nix", "list_installed_nix"],
        ),
    ] {
        let (mut d, sent) = rig(answer, &ranking);
        let reply = first_screen(&mut d, request);
        assert_eq!(reply.tag, Tag::FillIn, "{request}: {}", reply.text);
        assert!(reply.text.contains(ONE_WORD), "{request}: {}", reply.text);
        assert!(sent.borrow().is_empty(), "{request}: a call went out");
        // a one word answer searches
        let reply = d.message("tmux", 2);
        assert_eq!(reply.tag, Tag::RunRead, "{request}: {}", reply.text);
        assert_eq!(sent.borrow().len(), 1, "{request}");
        assert_eq!(sent.borrow()[0].args["query"], json!("tmux"), "{request}");
    }
}

#[test]
fn a_search_text_typed_with_several_words_is_asked_again_and_sends_nothing() {
    let (mut d, sent) = rig(json!({"action": "search_nix", "ask": "query"}), &["search_nix", "list_installed_nix"]);
    let reply = first_screen(&mut d, "search on nix");
    assert_eq!(reply.tag, Tag::FillIn, "{}", reply.text);
    for typed in ["\"list disks\""] {
        let reply = d.message(typed, 2);
        assert!(reply.text.contains(ONE_WORD), "{typed}: {}", reply.text);
        assert!(sent.borrow().is_empty(), "{typed}: a call went out");
    }
    let reply = d.message("tmux", 3);
    assert_eq!(reply.tag, Tag::RunRead, "{}", reply.text);
    assert_eq!(sent.borrow()[0].args["query"], json!("tmux"));
}

#[test]
fn a_one_word_search_text_is_sent_as_it_was() {
    let (mut d, sent) = rig(json!({"action": "search_apk", "query": "users"}), &["search_apk", "list_apk"]);
    let reply = first_screen(&mut d, "search alpine packages for users");
    assert_eq!(reply.tag, Tag::RunRead, "{}", reply.text);
    assert_eq!(sent.borrow()[0].args["query"], json!("users"));
}
