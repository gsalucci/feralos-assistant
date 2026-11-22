# feralos-assistant

Embedded assistant for FeralOS: a small local model that carries out system administration tasks through ursine actions.

The plan for the first stages is `docs/designs/stage-0-1-baseline.md`. `toolgen` is implemented and its outputs are committed in `data/`; the `evalrun` code and the case files are not there yet.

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

All public functions of both crates are in place with their signatures and doc comments, and their bodies are `todo!()`. A test fails today for one of two reasons only, and both are on purpose:

- **Not implemented** (64 tests): the test calls a function whose body is `todo!()`, so it stops with the message `not yet implemented`. Each of them passes when the rule of the plan is implemented correctly, and not before.
- **Data file missing** (5 tests, the ones named `real_*` in `acceptance_testset.rs`): they check `data/tools.json`, `data/cases/dev.jsonl`, `data/cases/test.jsonl` and `data/cases/test.sha256`, which later workstreams create. They fail with a message naming the missing file. They are not skipped.

Two tests pass today and are meant to: `oracle_is_complete_and_agrees_with_ursine` (the hand-made list of every `ursine_api::Action` variant with its module is compared with two independent lists inside ursine) and `shares_constants_follow_the_plan` (the size numbers of the plan).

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
