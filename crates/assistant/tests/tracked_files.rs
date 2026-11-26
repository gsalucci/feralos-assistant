//! Every file git tracks is free of the markers a merge conflict leaves (`<<<<<<< HEAD`, `>>>>>>>
//! commit`): the dialogue result document carried six of them into a commit once. The held-out
//! test set, its hash and its run log are never opened, nor is anything under `data/unseen/`.

use std::path::Path;
use std::process::Command;

/// The lines of `text` that open or close a conflict: seven `<` or `>` at the start, then a space or
/// the end of the line.
fn conflict_lines(text: &str) -> Vec<usize> {
    let (open, close) = ("<".repeat(7), ">".repeat(7));
    text.lines()
        .enumerate()
        .filter(|(_, l)| {
            [&open, &close].iter().any(|m| l.strip_prefix(m.as_str()).is_some_and(|r| r.is_empty() || r.starts_with(' ')))
        })
        .map(|(i, _)| i + 1)
        .collect()
}

#[test]
fn no_tracked_file_holds_a_conflict_marker() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let out = Command::new("git").arg("-C").arg(root).args(["ls-files", "-z"]).output().expect("git runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let never = |p: &str| {
        p.starts_with("data/unseen/") || ["data/cases/test.jsonl", "data/cases/test.sha256", "data/cases/test-runs.log"].contains(&p)
    };
    let mut found = Vec::new();
    let mut read = 0;
    for p in String::from_utf8(out.stdout).unwrap().split('\0').filter(|p| !p.is_empty() && !never(p)) {
        let path = root.join(p);
        // a submodule is listed as its folder; a file that is not text holds no line
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        read += 1;
        found.extend(conflict_lines(&text).into_iter().map(|n| format!("{p}:{n}")));
    }
    assert!(read > 500, "{read} files read");
    assert!(found.is_empty(), "conflict markers at:\n{}", found.join("\n"));
    // the check itself
    let marked = format!("a\n{} HEAD\nb\n=======\nc\n{} 1234abc (x)\n", "<".repeat(7), ">".repeat(7));
    assert_eq!(conflict_lines(&marked), vec![2, 6]);
    assert!(conflict_lines("<<<<<<<<< not one\n>>> no\n").is_empty());
}
