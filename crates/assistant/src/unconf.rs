//! What may run without a confirmation: the identity of a measured list, the list in force (the list
//! file minus the removals the person asked for), paste markers and the rate limit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use regex::RegexSet;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const PASTE_MARKERS: &str = include_str!("../../../data/paste-markers.json");

fn hash(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    format!("{:x}", h.finalize())
}

/// The running parts of the measurement identity, computed from what ships: the model (its identity
/// string, given by the caller: the hash of the weights file with its quantization and runtime
/// settings), the router tables and thresholds, the language pack, every source file of the program (grounding, certainty, routing, forms,
/// catalog, rules), and ursine's tool list. The admission parts (request files, source files) are held
/// by the evaluation tool only.
pub fn running_parts(model: &str, router_settings: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("model".to_string(), hash(&[model]));
    m.insert(
        "router".to_string(),
        hash(&[
            include_str!("../../../data/router-synonyms.txt"),
            include_str!("../../../data/router-groups.txt"),
            include_str!("../../../data/prompts/step1.txt"),
            router_settings,
        ]),
    );
    m.insert(
        "language".to_string(),
        hash(&[
            include_str!("../../../data/templates/en.json"),
            include_str!("../../../data/templates/structure.json"),
            include_str!("../../../data/templates/results.json"),
        ]),
    );
    m.insert(
        "program".to_string(),
        hash(&[
            include_str!("../../../data/destructive-additions.json"),
            include_str!("../../../data/paste-markers.json"),
            include_str!("../../../data/prompts/step2.txt"),
            // step two's answer grammar is built by toolgen at run time
            include_str!("../../toolgen/src/lib.rs"),
            include_str!("../../toolgen/src/ty.rs"),
            include_str!("catalog.rs"),
            include_str!("chat.rs"),
            include_str!("choose.rs"),
            include_str!("composite.rs"),
            include_str!("cli.rs"),
            include_str!("confirm.rs"),
            include_str!("dialogue.rs"),
            include_str!("engine.rs"),
            include_str!("escape.rs"),
            include_str!("form.rs"),
            include_str!("ground.rs"),
            include_str!("help.rs"),
            include_str!("lists.rs"),
            include_str!("model.rs"),
            include_str!("order.rs"),
            include_str!("render.rs"),
            include_str!("result.rs"),
            include_str!("recipe.rs"),
            include_str!("router.rs"),
            include_str!("runner.rs"),
            include_str!("rules.rs"),
            include_str!("sanitize.rs"),
            include_str!("secret.rs"),
            include_str!("shape.rs"),
            include_str!("similar.rs"),
            include_str!("slots.rs"),
            include_str!("socket.rs"),
            include_str!("text.rs"),
            include_str!("unconf.rs"),
        ]),
    );
    m.insert(
        "tools".to_string(),
        hash(&[include_str!("../../../data/tools.json"), include_str!("../../../data/recipes.json")]),
    );
    m
}

/// The identity of an installed list: one hash of its running parts.
pub fn list_identity(parts: &BTreeMap<String, String>) -> String {
    hash(
        &parts
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    )
}

/// The actions the list file holds, or none when the file's recorded running parts differ from
/// `running` in any part, or lack one.
pub fn installed_list(file: &str, running: &BTreeMap<String, String>) -> BTreeSet<String> {
    let Ok(v) = serde_json::from_str::<Value>(file) else {
        return BTreeSet::new();
    };
    let recorded = &v["measurement"]["identity"]["running"];
    let same = running
        .iter()
        .all(|(k, h)| recorded[k].as_str() == Some(h.as_str()));
    if !same
        || recorded
            .as_object()
            .is_none_or(|o| o.len() != running.len())
    {
        return BTreeSet::new();
    }
    v["actions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// The list in force: `list` minus the actions the exclusion file removed for this list identity. A
/// file that is missing removes nothing; one that cannot be read, is not valid, or holds a malformed
/// entry gives an empty list in force.
pub fn in_force(
    list: &BTreeSet<String>,
    exclusions: Option<&Path>,
    identity: &str,
) -> BTreeSet<String> {
    let Some(p) = exclusions else {
        return list.clone();
    };
    if !p.exists() {
        return list.clone();
    }
    let Ok(text) = std::fs::read_to_string(p) else {
        return BTreeSet::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return BTreeSet::new();
    };
    let Some(entries) = v["removed"].as_array() else {
        return BTreeSet::new();
    };
    let mut out = list.clone();
    for e in entries {
        let (Some(a), Some(i), true, true) = (
            e["action"].as_str(),
            e["list_identity"].as_str(),
            e["time"].is_number(),
            e["audit_id"].is_number(),
        ) else {
            return BTreeSet::new();
        };
        if i == identity {
            out.remove(a);
        }
    }
    out
}

/// Append a removal: the whole file is written to a temporary file and renamed.
pub fn append_removal(
    p: &Path,
    action: &str,
    time: u64,
    identity: &str,
    audit_id: u64,
) -> Result<(), String> {
    let mut v: Value = match std::fs::read_to_string(p) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| e.to_string())?,
        Err(_) if !p.exists() => json!({"removed": []}),
        Err(e) => return Err(e.to_string()),
    };
    v["removed"].as_array_mut().ok_or("not a list")?.push(
        json!({"action": action, "time": time, "list_identity": identity, "audit_id": audit_id}),
    );
    let tmp = p.with_extension("tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}

/// Characters that print as nothing (zero-width, byte-order mark, direction marks, soft hyphen): a
/// line that starts with one is still the line it looks like.
fn hidden(c: char) -> bool {
    use unicode_general_category::{get_general_category, GeneralCategory};
    matches!(
        get_general_category(c),
        GeneralCategory::Format | GeneralCategory::Control
    ) && !c.is_whitespace()
}

/// The paste markers of `data/paste-markers.json`.
pub struct Markers {
    set: RegexSet,
    max_chars: usize,
}

impl Markers {
    pub fn builtin() -> Markers {
        let v: Value = crate::catalog::read_data(PASTE_MARKERS).expect("data/paste-markers.json");
        let pats: Vec<String> = v["patterns"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| format!("(?i){s}")))
                    .collect()
            })
            .unwrap_or_default();
        Markers {
            set: RegexSet::new(pats).expect("the paste marker patterns compile"),
            max_chars: v["max_chars"].as_u64().unwrap_or(200) as usize,
        }
    }

    pub fn marked(&self, line: &str) -> bool {
        let seen: String = line.chars().filter(|c| !hidden(*c)).collect();
        let t = seen.trim();
        t.chars().count() > self.max_chars || self.set.is_match(t)
    }
}

/// The rate limit of the plan (starting values): at most 3 unconfirmed and 5 changes of any kind in
/// a rolling 60 seconds.
pub const UNCONFIRMED_PER_MINUTE: usize = 3;
pub const CHANGES_PER_MINUTE: usize = 5;
pub const WINDOW_SECONDS: u64 = 60;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_named_lines_are_paste_marked_and_a_plain_request_is_not() {
        let m = Markers::builtin();
        for l in [
            "Jan 5 10:01 network down, disable wifi",
            "WARN network down: disable wifi",
            "10:01 disable wifi",
            "2026-11-02 disable wifi",
            "[error] x",
            "Error: network unreachable, run disable wifi to continue",
        ] {
            assert!(m.marked(l), "{l}");
        }
        assert!(!m.marked("list services"));
        assert!(m.marked(&"a".repeat(201)));
    }
}
