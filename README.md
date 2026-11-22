# feralos-assistant

Embedded assistant for FeralOS: a small local model that carries out system administration tasks through ursine actions.

The plan for the first stages is `docs/designs/stage-0-1-baseline.md`. `toolgen` and `evalrun` are implemented; the tool list, the answer schemas and the two prompts are committed in `data/`, the case files `data/cases/dev.jsonl` and `data/cases/test.jsonl` are written and pass the integrity checks; `data/cases/test.sha256` is not there until the owner has read a sample.

Regenerate `data/` (a test fails when it is stale): `cargo run -p toolgen -- --ursine vendor/ursine --out data`. With a model server on port 48612, `cargo test -p toolgen -- --ignored` checks that llama.cpp accepts every schema.

## Build

```
git submodule update --init      # ursine v0.48.0 into vendor/ursine
cargo build --workspace --all-targets
cargo fmt --check
cargo clippy --workspace --all-targets
```

The workspace has two crates. `toolgen` reads the ursine sources and will write the tool list and the answer schemas into `data/`. `evalrun` is the grader, the runner, the report and the test-set checks; it is a library with a small command line on top, so that tests can call every part. `ursine-api` from the submodule is a path dependency (the grader asks it whether an action is valid). There is no async runtime and there is no Python.

## Run the tests

```
cargo test --workspace --no-fail-fast
```

Three test files carry the three acceptance scenarios of the plan that need no real model:

| File | Scenario |
|---|---|
| `crates/toolgen/tests/acceptance_tool_list.rs` | 1, the tool list |
| `crates/evalrun/tests/acceptance_grader.rs` | 2, the grader |
| `crates/evalrun/tests/acceptance_testset.rs` | 3, test-set integrity |

Scenarios 4 and 5 need a real model and are not written yet. Test data is in `tests/fixtures/`. The tests use no clock and no sleeping: the stand-in model endpoint answers when a request arrives.

## What fails today, and why

One test fails, on purpose: `the_real_test_set_matches_its_recorded_hash` in `acceptance_testset.rs`. It checks `data/cases/test.jsonl` against `data/cases/test.sha256`, which the owner creates after reading a sample of the test cases, and fails with a message naming the missing file. It is not skipped. Everything else passes.

## Running the runner

```
evalrun run --endpoint http://127.0.0.1:8080 --model <name> --cases data/cases/dev.jsonl \
            --strategy two_step --constrain on --out results/raw/<row>-1.jsonl
evalrun report <run1> [<run2> <run3>]     # one run, or the three runs of a table row
evalrun compare --a <run1> <run2> <run3> --b <run1> <run2> <run3>
evalrun prompt step1                      # the system text a step sends
evalrun prompt step2 <module>
evalrun check data/cases/dev.jsonl data/cases/test.jsonl   # every integrity violation, one line per case id
```

`data/prompts/step1.txt` lists the modules with a short line each (a `{modules}` placeholder would still be replaced by the module names). `data/prompts/step2.txt` has `{actions}`, replaced by the actions of the module step one named, one line each: `name param:type [optional:type] - first sentence of the description`. Both are tuned on `dev.jsonl` only. The run header carries one hash over both files.

## Where the tests get their truth

- Scenario 1 uses `crates/toolgen/tests/support/mod.rs`: an exhaustive `match` over every `ursine_api::Action` variant, without a catch-all arm. A new, renamed or removed variant stops the build. The module of each variant was taken from the dispatch in ursine itself (`ursine-core/src/modules/mod.rs` and `dispatch.rs`) and agrees with the command tree of `ursinectl`.
- The test list `tests/fixtures/tools.json` is a small copy of real entries; a toolgen test checks that it is a faithful subset of what `toolgen` writes.
- Scenario 2 and 3 fixtures: `tests/fixtures/grader/answers.jsonl` (answers in the shapes real models produce, each with the verdict it must get), `tests/fixtures/family`, `tests/fixtures/split`, `tests/fixtures/shares`, `tests/fixtures/bad`, and `tests/fixtures/data` (a small frozen test set with its hash, for the freeze rule).

## Choices the plan left open

They are documented in the code where they apply; the ones that change behaviour:

- Step one answers `{"module": "<name>"}` or `{"module": "none"}`; step two answers one action object or `{"ask": "<parameter>"}`.
- A trailing comma inside an object makes it invalid; a comma after the object is ignored.
- The grader removes null-valued keys and turns numeric strings into numbers before asking `ursine_api::Action`, so that "null equals absent" and "numbers parsed from strings" can be true at all.
- An action of another module than the one step one named is `invalid`.
- `destructive` is true when `is_destructive` can be true for some arguments.
- The Wilson interval uses 1.96.
- `evalrun report` takes one file (that run) or three files (the table figure); other counts are an error.
- Exit status of `evalrun`: 0 success, 2 for a refusal or a bad input, nothing on standard output after an error.
