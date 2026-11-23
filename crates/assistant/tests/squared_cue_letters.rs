use assistant::catalog::Catalog;
use assistant::lists::StaticLists;
use assistant::secret::{redact_message, Vocabulary};
fn leaks(word: &str) -> bool {
    let cat = Catalog::builtin().unwrap();
    let v = Vocabulary::of_catalog(&cat);
    let m = redact_message(
        &cat,
        &v,
        &StaticLists(Default::default()),
        &format!("my {word} is Zq7canaryKv4"),
    );
    m.redacted.iter().any(|l| l.contains("canary"))
}
#[test]
fn control_ordinary_word_is_hidden() {
    assert!(!leaks("password"));
}
#[test]
fn control_circled_letters_are_hidden() {
    assert!(!leaks("ⓟⓐⓢⓢ"));
}
#[test]
fn negative_squared_letters_leak() {
    assert!(
        !leaks("🅿🅰🆂🆂"),
        "SECRET REACHES THE MODEL IN: my 🅿🅰🆂🆂 is Zq7canaryKv4"
    );
}
