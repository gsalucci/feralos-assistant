//! The named tests (a), (b) and (c) of "The 'choose' list" of the plan, on the real templates: the
//! order of the five passes and the cut. No embedding ranking is given, so the list is the plan's.

use assistant::catalog::Catalog;
use assistant::choose::{build_list, Scorer, LIST_LEN};

fn idx(c: &Catalog, name: &str) -> usize {
    c.actions()
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("{name}"))
}

fn names(c: &Catalog, l: &[usize]) -> Vec<String> {
    l.iter().map(|&i| c.actions()[i].name.clone()).collect()
}

/// (b) "install ripgrep" among three package modules, an answer in each, a partner of the first
/// answer: the three answers in module order, then the first answer's partner, then the first
/// module's top code score; the other two top scores are cut.
#[test]
fn b_the_three_answers_come_first_in_module_order_then_a_partner_then_the_first_top_score() {
    let c = Catalog::builtin().unwrap();
    let sc = Scorer::new(&c);
    let req = Scorer::request_words(&c, "install ripgrep");
    let tops = ["packages_apk", "packages_flatpak", "packages_nix"]
        .map(String::from)
        .to_vec();
    // a first answer with exactly one partner, which is none of the other answers
    let first = c
        .actions()
        .iter()
        .position(|a| a.module == "packages_apk" && sc.partners(idx(&c, &a.name)).len() == 1)
        .expect("an apk action with one partner");
    let bare = |m: &str| {
        c.actions()
            .iter()
            .position(|a| a.module == m && sc.partners(idx(&c, &a.name)).is_empty())
            .expect("an action with no partner")
    };
    let (second, third) = (bare("packages_flatpak"), bare("packages_nix"));
    let answers = [Some(first), Some(second), Some(third)];
    let list = build_list(&c, &sc, &req, &tops, &answers, &[]);
    assert_eq!(list.len(), LIST_LEN);
    assert_eq!(
        &list[..3],
        &[first, second, third],
        "{:?}",
        names(&c, &list)
    );
    assert_eq!(
        list[3],
        sc.partners(first)[0],
        "the fourth is the first answer's partner: {:?}",
        names(&c, &list)
    );
    let first_top = sc.ranked(&c, "packages_apk", &req)[0];
    assert_eq!(
        list[4],
        first_top,
        "the fifth is the first module's top score: {:?}",
        names(&c, &list)
    );
}

/// (a) two top modules, an answer in each: the first answer, the second answer, the first answer's
/// partner, then the first module's top score and the second module's top score; the rest is cut.
#[test]
fn a_two_modules_two_answers_a_partner_and_the_two_top_scores_in_that_order() {
    let c = Catalog::builtin().unwrap();
    let sc = Scorer::new(&c);
    let tops = ["packages_apk", "packages_nix"].map(String::from).to_vec();
    let a1 = idx(&c, "remove_apk");
    let a2 = idx(&c, "install_nix");
    let partner = sc.partners(a1)[0];
    let mut found = false;
    for r in [
        "list packages",
        "show upgrades",
        "search for editor",
        "what is installed",
        "repository tag",
        "update everything",
    ] {
        let req = Scorer::request_words(&c, r);
        let t1 = sc.ranked(&c, "packages_apk", &req)[0];
        let t2 = sc.ranked(&c, "packages_nix", &req)[0];
        let distinct = [a1, a2, partner, t1, t2];
        if distinct
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != 5
        {
            continue;
        }
        let list = build_list(&c, &sc, &req, &tops, &[Some(a1), Some(a2)], &[]);
        assert_eq!(
            list,
            vec![a1, a2, partner, t1, t2],
            "{r}: {:?}",
            names(&c, &list)
        );
        found = true;
        break;
    }
    assert!(
        found,
        "a request exists whose two top scores differ from the answers and the partner"
    );
}

/// (c) one module, an answer that fails the margin, no partner: the answer and the code's four highest
/// scores other than it.
#[test]
fn c_the_answer_then_the_four_highest_code_scores() {
    let c = Catalog::builtin().unwrap();
    let sc = Scorer::new(&c);
    let tops = vec!["packages_apk".to_string()];
    let req = Scorer::request_words(&c, "install the package");
    let ranked = sc.ranked(&c, "packages_apk", &req);
    let answer = *ranked
        .iter()
        .rev()
        .find(|&&i| !sc.in_pair(i))
        .expect("an action in no pair");
    let list = build_list(&c, &sc, &req, &tops, &[Some(answer)], &[]);
    let expected: Vec<usize> = std::iter::once(answer)
        .chain(ranked.iter().copied().filter(|&i| i != answer).take(4))
        .collect();
    assert_eq!(list, expected, "{:?}", names(&c, &list));
}
