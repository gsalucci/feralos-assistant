//! Probes of round 14 (sinks): addresses with a password typed in the request, and forms the `//` rule misses.
use assistant::catalog::Catalog;
use assistant::lists::StaticLists;
use assistant::secret::{redact_message, Vocabulary};
use assistant::shape::url_user_info;

const S: &str = "Vv3sekretXw8";

fn red(request: &str) -> String {
    let cat = Catalog::builtin().unwrap();
    let v = Vocabulary::of_catalog(&cat);
    redact_message(&cat, &v, &StaticLists(Default::default()), request).redacted.join(" / ")
}

#[test]
fn request_text_with_address_password_is_redacted_before_the_model() {
    for r in [
        format!("add a printer at ipp://bob:{S}@printer/ipp"),
        format!("add the repository https://bob:{S}@mirror.example/alpine"),
    ] {
        let got = red(&r);
        assert!(!got.contains(S), "{r:?} came out as {got:?}");
    }
}

#[test]
fn url_rule_misses() {
    for u in [
        format!("ipp:\\\\bob:{S}@printer/ipp"),
        format!("ipp:/\\bob:{S}@printer/ipp"),
        format!("ipp:/bob:{S}@printer/ipp"),
        format!("ipp%3A%2F%2Fbob:{S}@printer/ipp"),
        format!("ipp://bob:{S}%40printer/ipp"),
        format!("bob:{S}@printer/ipp"),
        format!("ipp:///bob:{S}@printer/ipp"),
        format!("ipp://printer\u{FF0F}bob:{S}@x"),
        format!("ipp:/\u{FF0F}bob:{S}@x"),
        format!("ipp://bob:{S}\u{FF20}printer/ipp"),
    ] {
        let r = url_user_info(&u);
        let mut t = u.clone();
        for x in r.into_iter().rev() { t.replace_range(x, "[hidden]"); }
        assert!(!t.contains(S), "{u:?} -> {t:?}");
    }
}

#[test]
fn login_failure_shows_a_daemon_text_when_the_answer_is_unreadable() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    let path = std::env::temp_dir().join(format!("probe14-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let l = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut line = String::new();
            BufReader::new(&s).read_line(&mut line).unwrap();
            writeln!(s, "{{\"v\":\"{S}\"}}").unwrap();
        }
    });
    let mut session = assistant::socket::Session::new(&path, "bob", Box::new(|_| Some("pw".into())));
    let (_, a, args, ..) = assistant::socket::SOURCES[0];
    let action = assistant::socket::list_action(a, args).unwrap();
    let _ = session.call(&action);
    let e = session.login_error().unwrap_or_default().to_string();
    assert!(!e.contains(S), "{e}");
}

mod support;
use support::{cat, example_call, feed, new_form};

/// Which forms of an address with a password get past the question and are shown on the confirmation screen.
#[test]
fn address_forms_the_question_accepts_and_a_screen_shows() {
    let c = cat();
    let mut shown = Vec::new();
    for u in [
        format!("ipp:\\\\bob:{S}@printer/ipp"),
        format!("ipp:/bob:{S}@printer/ipp"),
        format!("ipp%3A%2F%2Fbob:{S}@printer/ipp"),
        format!("ipp://bob:{S}%40printer/ipp"),
        format!("bob:{S}@printer/ipp"),
        format!("IPP://bob:{S}@printer/ipp"),
        format!("ipp:\u{FF0F}\u{FF0F}bob:{S}@printer/ipp"),
    ] {
        let mut form = new_form(&c, assistant::lists::StaticLists(Default::default()));
        let mut call = example_call(c.action("add_printer").unwrap(), true);
        call.args.remove("uri");
        let _ = form.begin(call, vec!["uri".into()], None, false, 1);
        let again = feed(&mut form, &u, 2);
        let refused = again.text.contains("user name or password before the @");
        if !refused {
            let mut c2 = example_call(c.action("add_printer").unwrap(), true);
            c2.args.insert("uri".into(), serde_json::json!(u));
            let s = c.render_shown(&c2, &assistant::render::RenderOptions::default());
            if s.contains(S) { shown.push(u.clone()); }
        }
    }
    assert!(shown.is_empty(), "screen shows the password for: {shown:#?}");
}
