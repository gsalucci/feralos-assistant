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

/// The closed grammar of an address answer: what is accepted, and the forms of a password in an address that are not.
#[test]
fn the_address_grammar_accepts_plain_addresses_only() {
    use assistant::shape::address_ok;
    for ok in [
        "ipp://printer.local:631/ipp/print",
        "ipp://192.168.1.5/ipp",
        "ipp://[fe80::1]:631/ipp",
        "dnssd://HP%20Printer._ipp._tcp.local/?uuid=abc-1",
        "https://mirror.example/alpine/v3.20/main",
        "https://flathub.example/repo/flathub.flatpakrepo",
        "usb://HP/LaserJet%20Pro?serial=X1",
    ] {
        assert!(address_ok(ok), "{ok}");
    }
    for bad in [
        format!("ipp://bob:{S}@printer/ipp"),
        format!("ipp:/bob:{S}@printer/ipp"),
        format!("ipp:\\\\bob:{S}@printer/ipp"),
        format!("ipp%3A%2F%2Fbob:{S}@printer/ipp"),
        format!("ipp://bob:{S}%40printer/ipp"),
        format!("bob:{S}@printer/ipp"),
        format!("ipp:\u{FF0F}\u{FF0F}bob:{S}@x"),
        format!("ipp://bob:{S}\u{FF20}printer/ipp"),
        "ipp://printer/ip p".to_string(),
        "ipp://".to_string(),
        "ipp://host:port/x".to_string(),
        "ipp://pr\u{0430}nter/x".to_string(),
    ] {
        assert!(!address_ok(&bad), "{bad}");
    }
}

/// A reply and a record never hold what the confirmation screen hides: the masked call of an address argument and of a
/// free text.
#[test]
fn the_masked_call_hides_an_address_outside_the_grammar_and_the_user_information_of_free_text() {
    let c = cat();
    let mut call = example_call(c.action("add_printer").unwrap(), true);
    call.args.insert("uri".into(), serde_json::json!(format!("ipp:/bob:{S}@printer/ipp")));
    call.args.insert("description".into(), serde_json::json!(format!("see ipp://bob:{S}@printer/ipp today")));
    let m = c.masked_call(&call);
    assert!(!format!("{:?}", m.args).contains(S), "{:?}", m.args);
    assert!(!c.masked_json(&call).to_string().contains(S));
    assert!(!c.render_shown(&call, &assistant::render::RenderOptions::default()).contains(S));
}

/// Every branch of a login that fails is a fixed sentence of ours: a version value and an unreadable body of the daemon
/// are never quoted.
#[test]
fn login_failure_from_a_wrong_version_shows_no_daemon_value() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    let path = std::env::temp_dir().join(format!("probe14v-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let l = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut line = String::new();
            BufReader::new(&s).read_line(&mut line).unwrap();
            writeln!(s, "{{\"v\":\"{S}\",\"x\":1}}").unwrap();
        }
    });
    let mut session = assistant::socket::Session::new(&path, "bob", Box::new(|_| Some("pw".into())));
    let (_, a, args, ..) = assistant::socket::SOURCES[0];
    let action = assistant::socket::list_action(a, args).unwrap();
    let r = session.call(&action);
    let e = format!("{r:?} {:?}", session.login_error());
    assert!(!e.contains(S), "{e}");
}
