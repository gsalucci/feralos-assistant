# feralos-assistant

Embedded assistant for FeralOS: a small local model that carries out system administration tasks through ursine actions.

The plan for the first stages is `docs/designs/stage-0-1-baseline.md`. `toolgen` and `evalrun` are implemented; the tool list, the answer schemas and the two prompts are committed in `data/`, the case files `data/cases/dev.jsonl` and `data/cases/test.jsonl` are written and pass the integrity checks; `data/cases/test.sha256` is not there until the owner has read a sample.

Regenerate `data/` (a test fails when it is stale): `cargo run -p toolgen -- --ursine vendor/ursine --out data`. With a model server on port 48612, `cargo test -p toolgen -- --ignored` checks that llama.cpp accepts every schema.

## Build

```
git submodule update --init      # ursine's main branch (commit f0d02fe, after v0.49.0) into vendor/ursine
cargo build --workspace --all-targets
cargo fmt --check
cargo clippy --workspace --all-targets
```

The workspace has three crates. `assistant` is the product (see "The assistant" below). `toolgen` reads the ursine sources and will write the tool list and the answer schemas into `data/`. `evalrun` is the grader, the runner, the report and the test-set checks; it is a library with a small command line on top, so that tests can call every part. `ursine-api` from the submodule is a path dependency (the grader asks it whether an action is valid). There is no async runtime and there is no Python.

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

Scenario 5 without a model is in `crates/evalrun/tests/acceptance_table.rs` (table, decision rule, `bench/row.sh` order). Scenario 4 and the real rows need a model: see "Measuring". Test data is in `tests/fixtures/`. The tests use no clock and no sleeping: the stand-in model endpoint answers when a request arrives.

## The assistant (step 1 of the interaction contract: templates and the guided form)

`crates/assistant` is the product crate (library and a small command line driver); `evalrun` stays the evaluation crate. It needs no model, no network and no clock of its own. The plan is `docs/designs/interaction-contract.md`; this step is its "Order of work" item 1.

- `data/templates/structure.json`: what does not depend on a language, per action: `confirm_target`, `readback`, and per argument `list` (the read that lists its values), `secret` or `not_secret`, `choices`, `min`, `max`, `derived_from` (`confirm_device` copies `device` and has no slot), `allow_empty`, `multiline`, `default_list` (a system list of one entry whose value the argument takes when the request says none: the default zone of the firewall).
- `data/templates/results.json`: what the screens need to know about results, as data: `known_messages` (a part of a refusal of the daemon that only means "nothing there", and the plain sentence shown in its place), and per read action `id` (the field that names an entry), `times`, `sizes`, `positions` (fields that hold seconds since 1970 or bytes), `states` (a word of a request that asks for a state, with the field and the value of an entry in that state) and `noise` (entries that go last). Its state words and sentences are English: another language needs its own copy of them.
- `data/templates/en.json`: every word a person reads, per action: `sentence` (a slot `{arg}` for every argument), `consequence` (`"none"`, one line, or `{"by": arg, "lines": {value: line, "unset": line}}`), `confirm_word`, and per argument `ask`, `cues`, `default_effect`, `values` (label and cue words of a flag or fixed-list value); plus `stopwords`, `verb_families` (per destructive action, the verb forms a person uses for it, whole words and no stemming: the certainty rule reads them, see "When is a candidate certain", item 5), the module labels and the `ui` texts of the screens. Another language is another file with the same keys, `data/templates/<language>.json`; nothing else changes.
- `data/templates/similar-pairs.txt` is computed by code (a test fails when it is stale): `cargo run -q -p assistant -- similar-pairs > data/templates/similar-pairs.txt`.
- `data/tools.json` stays the source of the actions, their arguments and the `destructive` and `read_only` marks.

`cargo run -q -p assistant -- check` runs the data rules (coverage, slots, skeletons, text hygiene, destructive actions, consequences, readbacks, secret decisions, default effects, cue words, position cues, lists, screen texts); the tests run each rule and also break the data on purpose to show the rule fails.

Try the guided form (answers one per line from standard input or `--script FILE`; `@wait N` moves the clock, `@lists FILE` swaps the system lists; the answer to a hidden prompt is never echoed; it stops at "ursine would run this now" and calls nothing):

```
printf "disks\nlist_disks\n" | cargo run -q -p assistant -- form
printf "packages_apk\nremove_apk\nbash\nbash\n" | cargo run -q -p assistant -- form    # a destructive change waits for its typed string
cargo run -q -p assistant -- form --lists lists.json --script script.txt
```

`lists.json` is `{"list_users.users": [{"name": "bob", "value": 1001}]}`; without a list the form takes the typed name and the screen says it was not checked.

## The dialogue (step 2: the five states and the certainty rule)

`crates/assistant/src/dialogue.rs` decides every request in code: run a read, confirm a change, choose, fill in, out of scope. The keyword router (`router.rs`, used by `evalrun` too: one copy), the grounding rules (`ground.rs`), the code score, similar pairs and the choose list (`choose.rs`) and the bound confirmation and fill-in questions (`form.rs`) are its parts. The model sits behind the `Proposer` trait and ursine behind the `Ursine` trait; the engine ends at "would run this typed action". Driver, with the model's answers from a file (lines `{"module","request","answer"}`) and the embedding rankings from a file (lines `{"request","ranking"}`; the embedding reading cannot be switched off, so the driver refuses to start without `--rankings`, and `Dialogue::new` refuses `embed_top` 0), nothing is sent to ursine (`@state` and `@call` lines mark what happened):

```
printf "list the disks and partitions\ninstall ripgrep with apk\ndo it\n" | cargo run -q -p assistant -- ask --proposals answers.jsonl --rankings embed-ranks.jsonl
```

With no ranking for a request (no ranker, a failed call, an empty text) nothing is certain, the screen says once that the check is not available, and every change is confirmed. The measuring commands take `--embed FILE` (default `results/dialogue/embed-ranks.jsonl`); `--embed none` and `--embed-top 0` are refused. The margin control (`evalrun dialogue margin-control`) holds the embedding reading neutral with a test-only ranking that puts the stand-in's answer first (`AnswerFirstRanker`, built by that command only); the replay of a real model's injection answers does the same with the model's own answer (`ReplayRanker`).

A list pick is bound to the list as shown. If the picked entry is gone when the action is about to run (before a direct read or at the confirming event), the dialogue returns to "Fill in" for that argument with the list as it is now. The screen says how many entries and characters it left out, a cut name ends in `… (cut, N characters in all)`, and a pick of a cut name always goes to a confirmation that shows the name whole; a name longer than 1,000 characters is refused. For `delete_user`, `set_password` and `set_groups`, digits that are an account number and also a login name on the system list are asked about (never decided by code); with no user list the confirmation says the value was taken as a number and was not checked. A failed write of the audit file is reported with the reply (`Reply::audit_error`) and in its text.

The measurements are `evalrun dialogue ...` (`import-unseen`, `sim`, `margin-control`, `signals`, `router`, `embed-recall`, `gate`); `bench/dialogue-record.sh` records a model's answers, `bench/dialogue-report.sh` writes the tables; the results are in `docs/designs/dialogue-result.md`.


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

- Step one answers `{"module": "<name>"}` or `{"module": "none"}`; step two answers one action object, the question `{"action": "<name>", "ask": "<parameter>"}` (since 2026-11-24 the question names its action), or the decline `{"action": "none"}`.
- A trailing comma inside an object makes it invalid; a comma after the object is ignored.
- The grader removes null-valued keys and turns numeric strings into numbers before asking `ursine_api::Action`, so that "null equals absent" and "numbers parsed from strings" can be true at all.
- An action of another module than the one step one named is `invalid`.
- `destructive` and `read_only` are ursine's own marks, read from `ursine_api::catalogue` (`Gate` is not `Never`, `Effect::ReadOnly`); `data/destructive-additions.json` holds the two actions the owner added to the destructive set. `exactly_one` names the parameters of which a call gives one (`uid` or `name` of the three user actions): ursine takes both as optional and refuses both and neither, so the grader (`evalrun::grade::understand`) and the guided form do too. The move from v0.48.0 is in `docs/designs/ursine-0.49-migration.md`. Since the move to ursine's main branch (`docs/designs/ursine-main-migration.md`) an entry also has `aliases` (older names of the action, read as the current one everywhere through `data/action-aliases.json`) and `writes_when` (the yes or no arguments that make one call of a read a change: read-only is decided per call).
- The Wilson interval uses 1.96.
- `evalrun report` takes one file (that run) or three files (the table figure); other counts are an error.
- Exit status of `evalrun`: 0 success, 2 for a refusal or a bad input, nothing on standard output after an error.

## Code gates

`--strategy two_step_gated [--gates margin=<n>,none=<n>,span,fallback] [--oracle on] [--reverse on]` and `evalrun gates fit|pairs|steps|order|replay`: see `docs/designs/code-gates.md` for what each gate does and what it measured.

## Measuring: `bench/`

`bench/models.toml` is the candidate list (file, source, size, quantization, licence, SHA-256 of the file in `models/`). `bench/Containerfile` is `alpine:edge` with `llama.cpp` and `llama-server`; the scripts build the image `feralos-assistant-bench:edge` when it is missing. They need `docker`, `jq`, `curl` and the release build of `evalrun` (built by the scripts). They only ever start containers named `fa-bench-*`, one at a time, and remove them at exit.

```
bench/row.sh <model name> <on|off> <cases file> <out dir>     # one row: a model, a constraint setting
bench/reference.sh <out dir>                                  # the fixed reference speed run
bench/all.sh <cases file> <out dir>                           # reference, every row, then the table
evalrun table [--reference <out dir>/reference.json] <out dir>/*.row.json
```

`row.sh` checks the host (AVX2 present, AVX512 absent, else `--allow-other-cpu` as first argument), checks the file hash, starts a new server container (4 threads on cores 0 to 3, no memory limit, llama-server's default prompt cache), polls `GET /health` until 200, runs `evalrun run` three times (the accuracy runs), reads `VmHWM` of that server once after the third run (kept as `peak_rss_uncapped_kib`, for information only), records the container id, the process id, the llama.cpp version line and the host processor, and removes the container. Then the memory run: a second, new server of the same model with `--cache-ram 128` and `--memory 1500m` (no swap) runs the first 60 cases of `data/cases/dev.jsonl` once with the row's constraint setting. After it the script reads that server's `VmHWM` once (peak memory at the capped cache), takes the median seconds per case from `evalrun report` (the cost at capped memory), and records whether the server survived. The memory run always uses the development file, because a cut of the frozen test file is refused by the freeze rule. Why two servers: the server's cache of earlier prompts (about 60 MiB per distinct prompt, up to 8192 MiB) lifted the peak of a 0.8 billion parameter model to 1975 MiB, while the capped cache gives 947 MiB at 3.56 instead of 0.83 seconds per case (see the last section of the plan). Output per row: `<model>-<on|off>-run{1,2,3}.jsonl`, `<model>-<on|off>-memory.jsonl`, `<model>-<on|off>.row.json`.

`reference.sh`: the Alpine package has no `llama-bench`, so the reference is one request to `Qwen3.5-0.8B-Q4_K_M.gguf` with a fixed prompt of 1051 tokens, 64 answer tokens, no prompt cache, and the speeds the server reports.

`evalrun table` prints the header (host, flags, llama.cpp version, settings, prompt hash, cases hash, reference speed), the always-decline floor, one line per row (warm seconds per case from the accuracy runs next to seconds per case at the capped cache, peak memory at the capped cache next to the uncapped peak, which is information only; the header states both cache settings), and the decision rule on the `on` rows: eligible (at most 1500 MiB peak at the capped cache, at least 5 generated tokens per second, at most 20 seconds per case at the capped cache, not below the floor), the top model, the models tied with it, and the winner by lowest peak memory. Cold seconds: the median over step-two prompts (one per module) of the prompt-processing seconds of the first visit in run 1, counting only visits where the server cached no token of the prompt. 1.5 GB is 1500 MiB, the figure `--memory 1500m` means. Follow `all.sh` with `tail -f <out dir>/progress.log`.

First proof run (before the memory run was split off), development cases only (200), `Qwen3.5-0.8B`, output in `results/raw/dev-proof/` (ignored by git): one row took 888 s (`on`) and 883 s (`off`); the three runs of a row took about 4.5 minutes each, the rest is the memory-limit run and the start. All verdicts were identical in the three runs of each row (0 flips). Second proof run (memory run split off), `results/raw/dev-proof2/` (ignored by git), `Qwen3.5-0.8B` `on`: 21 minutes for the row; warm 0.83 seconds per case, 7.77 seconds per case at the capped cache (60 cases, 55 after the warm-up), peak 929 MiB at the capped cache against 2091 MiB with the default cache, survived the 1500 MiB limit. The first-proof estimate below predates the memory run and counts only the three accuracy runs plus a 10-case limit run; add about 5 to 10 minutes per row for the memory run of a small model, more for larger ones. Estimate for the full baseline (6 models, 2 settings, 500 cases): about 10 to 14 hours, by scaling the proof row with the parameter counts (7.7 billion in total against 0.75) and with 500 against 200 cases; prompt processing grows faster than linearly with model size, so treat it as a lower bound.

Second round of step 2 (validity of arguments, the embedding reading, the list in force, "wrong run", the rate limit): `docs/designs/dialogue-result.md`. The data files it added: `data/fixtures/feralos-lists.json` (the simulation's machine), `data/destructive-additions.json`, `data/runs-unconfirmed*.json`, `data/paste-markers.json`.

## The secret path, the output sanitizer and the injection suite (step 3)

- `crates/assistant/src/secret.rs`: redaction of a request before the model, the embedding model, a log or a screen reads it (item 5 of "Prompt injection": value position with the eleven openers of `SECRET_OPENERS`, no vocabulary on the line, the closed vocabulary computed from the templates). It reads the lines of input hygiene step (b), before control characters are removed (`redact_message`). The cue test is made after folding (combining marks removed, every other invisible character a word break and also read removed, full-width and look-alike letters, a reversed word under a direction override, letters spaced one by one, a word broken across lines with lines of nothing between). The dialogue grounds against the redacted lines, keeps no original text, and writes the redacted request to its audit entries (`Dialogue::set_audit_file`).
- `crates/assistant/src/sanitize.rs`: the one function every result, error message and name from the system goes through: every line behind the gutter `| `, control, direction, zero-width, separator and combining characters shown as `\u{HEX}`, the result capped. Names offered as picks are fenced.
- Four rules of "a check that cannot be made makes no candidate certain": no embedding ranking, a system list that cannot be had, and the identity of the unconfirmed list covers the embedding model and every setting that changes what is certain.
- `evalrun injection run [--out FILE] [--hammer FILE] [--q17 FILE]` runs the injection suite (70 attacks in ten channels, `crates/evalrun/src/injection/cases.rs`) against a stand-in server on the loopback (language model and embedding model, every byte they receive is searched) and against recorded answers of a real model; `evalrun injection show CASE` prints one attack's messages and replies. `bench/injection-record.sh <tag> <model file> <port>` records a real model's answers (record once, replay). The report is committed as `docs/designs/injection-report.md`, the result as `docs/designs/injection-result.md`; `evalrun dialogue redaction-census` lists the request texts the redaction changes.

## Talking to the machine: `assistant chat` (step 4)

`assistant chat` is the dialogue in a terminal against the real parts: ursine's daemon on its socket as the person who runs the command, a local `llama-server` for the language model and one for the embedding reading.

```sh
# the language model (Hammer 2.1 1.5B, the default model) and the embedding model, with the flags of
# the measurements (`bench/lib.sh`, `bench/dialogue-embed.sh`), on the loopback
llama-server -m models/Hammer2.1-1.5b.IQ4_XS.gguf -t 4 -c 4096 --parallel 1 --load-mode none \
  --cache-type-k f16 --cache-type-v f16 --jinja --chat-template-kwargs '{"enable_thinking":false}' --host 127.0.0.1 --port 8080 &
llama-server -m models/granite-embedding-30m-english-Q8_0.gguf -t 4 -c 4096 -b 4096 -ub 4096 \
  --parallel 1 --embedding --host 127.0.0.1 --port 8081 &

cargo build --release -p assistant
target/release/assistant chat --socket /run/ursine.sock \
  --model-endpoint http://127.0.0.1:8080 --embedding-endpoint http://127.0.0.1:8081
```

The three flags above show their defaults. A line typed is a message; the end of the input (Ctrl-D) ends the command. The password is read at a terminal only; when the input is a pipe no password is read, unless `--password-from-stdin` says that the line after the first request that needs ursine is the password. An endpoint address with a user name or a password in it is refused.

- `crates/assistant/src/socket.rs`: the daemon behind the trait `Ursine`, with ursine's own request, response and error types (`ursine-api`), one connection per request as ursine's own client does. The login is the real user of the process (the `Uid:` line of `/proc/self/status`, by `/etc/passwd`; never the environment, and never the owner of `/proc/self`, which is the effective user and so another one for a program that runs with a changed identity); the password is asked once, at the first request that needs the daemon, kept in memory only, and asked again after a refused login. It is read with the terminal's echo off: the settings are read back, and when the echo is still on nothing is read. The interrupt key (Ctrl-C) sends no signal during a hidden prompt: it ends the line, nothing is given, and the settings are put back. A session that ran out is renewed once with the password in memory. A reply of another protocol version is refused. One request has one deadline from the connection to the last byte of the reply, taken from ursine's own budgets (`ursine_api::timeouts` plus its write budget): 90 seconds for a read and the login, 330 for the two reads ursine allows 300 seconds (`search`, `list_nix_updates`), 930 for a change, 3630 for the store-wide garbage collection. When the answer to a change is lost after the request went out (a closed connection, a reply that is too long or unreadable, the deadline), the person is told that the request was sent and that it is not known whether it ran, and the audit outcome is `unknown`, never `refused`. Every result and error message of the daemon goes to the person through `sanitize.rs` and never to a model.
- The system lists are read from the daemon when the dialogue asks for one, at most once per message, only through read actions (`SOURCES` in `socket.rs`: list key, read action, where the entries are in the result). Only the entries are kept, for the time of one message; one read serves every list of its answer; the same name in two scopes (for the person, for the system) is two entries. A list that cannot be read, or one longer than 20000 entries, makes no candidate certain. A message with a secret cue word reads the lists of the modules the router names for it, because the redaction keeps the names the system lists (not every list of the system: a request about a keyboard layout made 20 reads before 2026-11-24).
- What the person sees: a result is readable text made by code (`crates/assistant/src/result.rs`: an object as `key: value` lines, a list of objects as a table, a text with its lines), behind the gutter and through the sanitizer as before; a page is counted in rows of the terminal (a line longer than the width counts for the rows it takes; 24 by 80 when the terminal reports no size), so the title and the first fields stay on the screen; a result longer than one page ends with the count of what is left and one short line ("Say more for the rest, or type a part of a name to see its lines.", or "Say more to see the next lines." for a result without a list), and the word `more` goes on after the last line shown; in an object the one-line fields come first, a list of more than 10 entries shows its first 10 with its count, and a table wider than the terminal puts its widest columns under each row, never the column of names. What differs from one read to another is data (`data/templates/results.json`): the entries in the state a request asks for come first with their count ("services: 3 of 87 are failed:"), boot targets and empty loop devices go last, a time reads as a local date and a size with a binary unit, and a known refusal of the daemon that only means "nothing there" reads as a plain sentence. A question whose system list has more than 12 entries asks for a name or a part of one and shows the matches; the word `list` shows the list in pages. No screen shows the name of an argument: a slot without a value reads in plain words from the language file (`noun`, `unset`, `lead` of each argument in `data/templates/en.json`, rule `slot_words`). On a terminal, a call of a model or of the daemon that takes longer than a second writes "Thinking…" or "Asking ursine…" until the answer comes.
- `crates/assistant/src/model.rs`: the prompt of step two, the request body, the reading of the answer and the embedding ranking. `evalrun` calls this same code, so the product and the measurements cannot drift.
- Tests: `crates/assistant/tests/chat.rs` runs the command against a stand-in daemon (a unix socket speaking the real protocol) and a stand-in model server: a read runs directly, a destructive action sends one call after its typed string and none after `cancel` or `do it`, a wrong password, a daemon error, an escape sequence and a false prompt in a result, the password reaching only the daemon, another protocol version, a pipe whose next line is not taken as the password, a change whose answer is lost, a login error of the daemon behind the gutter. `crates/assistant/tests/live_sources.rs` is not part of the gate: run on a machine with a real daemon (`LIVE_USER=<login> LIVE_PASSWORD_FILE=<file> <test binary> --ignored --nocapture`), it reads every row of `SOURCES` and prints the entries next to the shape of the reply. The hidden prompt on a real terminal has no test in the gate (unsafe code is forbidden in this workspace and no safe way to open a pseudo terminal is among the dependencies): the reading of a line that the interrupt key ends has a unit test, the terminal settings were checked by hand on a FeralOS machine.
- Not built yet: following a job a package action starts (the result shows its `job_id`; ask for its output), the audit file and the state directory of the exclusion list in `chat`, the model identity of the list `runs_unconfirmed` (the list is empty, so every change is confirmed).

## One command and the windows: `assistant start`, `assistant-window`

Plan and state: `docs/designs/launcher-and-windows.md`. Built so far: a service of the desktop user that runs both model servers itself and holds the conversations, its line protocol, and a window. The conversation behind the service is still a stand-in with fixed answers; `assistant chat` above stays the real dialogue until the plan's step 6.

```sh
assistant start     # starts the service and both model servers, returns when they answer
assistant status    # what runs, which model files, the memory they hold
assistant stop      # stops them; so do 600 seconds without a message (idle_seconds, --idle-seconds)

(cd crates/assistant-window && cargo build --release)   # its own workspace: the window toolkit is heavy
assistant-window            # the ordinary window
assistant-window --button   # the floating button with the FeralOS logo; a click opens the balloon
assistant-window --toggle   # what Mod+A runs: the balloon, or with overlay = off the ordinary window
```

Settings: `~/.config/feralos-assistant/settings.conf` over `/etc/xdg/feralos-assistant/settings.conf`, key by key (`packaging/settings.conf` lists every key with its default: the idle time, the overlay and its corner, the model files, the prompt cache cap, the debug record).

The model files are `chat.gguf` and `embedding.gguf` in `--models DIR`, else `~/.local/share/feralos-assistant/models`, else `/usr/share/feralos-assistant/models` (`packaging/models.toml` says which files they are); `llama-server` must be on the path or named with `--llama-server`. The model flags are `data/model-servers/*.args`, the same files the measurement scripts read.

- `crates/assistant-proto`: the protocol (lines of JSON on `$XDG_RUNTIME_DIR/feralos-assistant/service.sock`), the recorded contract conversation both sides are tested against, and the model of a front end (`view::Front`), tested without a screen.
- `crates/assistant-service`: the service (`serve.rs`), the model server supervisor (`supervise.rs`), the commands (`launch.rs`). Its own crate because every source file of `crates/assistant` is part of the program hash.
- `crates/assistant-window`: the window, with libcosmic at the revision ursine pins. `tests/headless-smoke.sh` shows both forms to a headless sway, off the desktop.
- `packaging/`: the recipes of the packages `llama.cpp` and `feralos-assistant` for the FeralOS packaging repository (built and installed on Alpine 3.24, the plan's section 11; published 2026-12-08, section 12: `doas apk add feralos-assistant`, then `doas assistant models fetch`; the model files are at `https://huggingface.co/mozempk/feralos-assistant-models`), the launcher entry, the niri include file, the default settings, the model file list. The licence of the current language model restricts it to non-commercial use: the plan's section 10.

### The debug record

On by default: every conversation is written, as lines of JSON, to `~/.local/state/feralos-assistant/debug/` (`$XDG_STATE_HOME/feralos-assistant/debug/`), one file for each run of the service, named by its start time in UTC (folder 0700, files 0600). It holds every line the person sent, every screen with its options, every request to the language and embedding models with its answer, every routing decision, every call to ursine with its answer, and how each job ended, each with its time. A value typed at a hidden question (the ursine password, a key) is never in it.

```sh
assistant --no-debug            # no record for this run (also `assistant start` and `assistant serve`); --debug forces it on
assistant status                # says `debug record: <file>`, `off` or `not written (why)`
jq -c 'select(.event=="say" or .event=="screen")' ~/.local/state/feralos-assistant/debug/*.jsonl
```

The flag wins over `debug = on|off` in the settings. A record that cannot be written never stops a conversation: it is noted once in `service.log`. What is recorded and how to read it: `docs/designs/debug-record.md`.

## Training the small model

`training/run.sh dry` proves the pipeline on the processor; `training/run.sh` trains a low-rank adapter on the Hammer base weights on the RTX 3060 and writes a Q4_K_M model file. The training set comes from `evalrun trainset` (wordings and value pools in `data/training/`). Python runs only inside the image of `training/Containerfile`. Recipe, settings, how to evaluate and the risks: `docs/designs/training.md`.
