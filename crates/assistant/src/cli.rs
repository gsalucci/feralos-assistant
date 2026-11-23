//! The command line driver of the guided form, for tests: answers from standard input or a script.

use crate::catalog::Catalog;
use crate::rules;
use crate::similar;

const USAGE: &str = "usage: assistant form [--lists FILE] [--script FILE]\n       assistant check\n       assistant similar-pairs";

pub fn run(args: Vec<String>) -> i32 {
    let cat = match Catalog::builtin() {
        Ok(c) => c,
        Err(problems) => {
            eprintln!("the templates do not load:\n{}", problems.join("\n"));
            return 1;
        }
    };
    match args.first().map(String::as_str) {
        Some("check") => {
            let found = rules::check_all(&cat);
            for f in &found {
                println!("{f}");
            }
            println!("{} actions, {} problems", cat.actions().len(), found.len());
            i32::from(!found.is_empty())
        }
        Some("similar-pairs") => {
            print!("{}", similar::similar_pairs_file(&cat));
            0
        }
        _ => {
            eprintln!("{USAGE}");
            2
        }
    }
}
