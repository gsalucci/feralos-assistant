# The debug record

Branch `fa-debug-record`, 2026-11-28. This note is the contract of the feature and the reference of its acceptance tests (`crates/assistant/tests/debug_switches.rs`, `crates/assistant/tests/debug_record.rs`). It was written before any code.

## 1. The outcome

On 2026-11-28 the owner tested the assistant inside a FeralOS virtual machine and nothing was kept: the service log holds no text on purpose, conversations live only in memory, and the transcript had to be recovered from terminal scrollback and memory images (`/home/moze/Backups/claude-jobs/feralos-assistant/vm-session-2026-11-28/`). The recovery showed two things the record must make visible next time:

1. The terminal did not print the numbered options of most "Which of these do you mean?" questions, although the screen message carried them in `input.options`. The record holds every screen whole, so the options are there whatever a front end prints.
2. ursine accepted install jobs that later failed (`job ... exited 1`, vscode refused as unfree software by Nix), while the assistant told the person "ursine reported success". The record holds every ursine call with its whole answer, and every job answer the assistant reads, with its final status and exit code.

**Success** is this: after one real conversation, the record alone lets a developer rebuild the full exchange, with times: every line the person sent, every screen with its options, every model prompt and answer, every routing decision, every ursine call with its answer and the final outcome of its jobs.

The record is **on by default**. It is a developer's tool and it is private to the user: a folder only the user can enter, files only the user can read, and a secret never reaches it (section 6).

## 2. Where the record is, and its layout

```
$XDG_STATE_HOME/feralos-assistant/debug/            (else ~/.local/state/feralos-assistant/debug/)
    20261128T170901.123Z.jsonl                      one file for each run of the service
    20261128T191544.870Z.jsonl
```

- The folder is the sibling of `service.log` (`launch::log_dir()` plus `debug`). It is made with mode 0700 by `unix::private_folder`, the function that makes the state folder of the model checks private: a folder that was there with another mode is set to 0700, and a folder of another user is refused.
- One file for each run of the service, named by the start time in UTC (coordinated universal time), `YYYYMMDDTHHMMSS.mmmZ.jsonl`, made new (`create_new`, mode 0600, no link followed). A run is one start of `assistant serve`, which is the same as one `assistant start`, or one bare `assistant` that had to start the service.
- Each line is one JavaScript Object Notation (JSON) object, ended by a line feed. Every event is written with one `write` call as soon as it happens: nothing is buffered, so a record read while the service runs, or after it was killed, holds everything up to the last event, and the record is complete when the front ends are told the service ends (`bye`).
- shortcut: no rotation and no size cap; one file per run, and the service stops by itself after 600 seconds idle by default, so files stay small. Add rotation and a total size cap when a run is expected to last days, or when the folder is seen to grow past 100 MiB.
- shortcut: the embedding vectors themselves are not recorded (a request is recorded by its input texts and the ranking that came out of it). Add them if a ranking has to be recomputed from a record.

## 3. The switches

| Where | How | Wins over |
|---|---|---|
| `packaging/settings.conf`, `~/.config/feralos-assistant/settings.conf` | `debug = on` or `debug = off`, default `on`; the commented default `#debug = on` sits beside `idle_seconds` | the default |
| `assistant`, `assistant start`, `assistant serve` | `--debug` or `--no-debug` | the settings |

- The key is `Settings::debug: bool` in `crates/assistant-proto/src/settings.rs`; any other value is refused as the other keys are: `settings.conf, line N: debug is `on` or `off``.
- The flags are read by `launch::options()`, which the three commands, `status`, `stop` and the bare terminal command all share, so they are accepted and listed in `USAGE`. Giving both is refused: `--debug and --no-debug cannot be given together`.
- The bare `assistant` starts the service when none runs (`connect_or_start`) by running `assistant serve` with the same arguments, so the flag reaches the service it starts. A service that already runs keeps the choice it was started with; `assistant status` says which.
- `assistant status` prints one more line, `  debug record: <path of this run's file>`, or `  debug record: off`, or `  debug record: not written (<why>)` when the folder or the file could not be made. The line travels in `Status::debug` (a string, `#[serde(default)]`; the contract lines of the protocol are updated with it).

## 4. The events

Every line has these fields:

| Field | Meaning |
|---|---|
| `time` | UTC with milliseconds, `2026-11-28T17:09:01.123Z`. Taken inside the write lock, so times never go down from one line to the next. |
| `event` | The kind, from the list below. |
| `conversation` | The conversation's name, where the event belongs to one. |
| `seq` | The message sequence, where there is one: for `screen` its own number; for `say`, `cancel` and `refused` the number of the screen they answer (`reply_to`). |

Fields not named here may be added later; a reader ignores them. All names are lower case with underscores.

### The service

| Event | Other fields |
|---|---|
| `service_start` | `socket` (path), `idle_seconds`, `model_servers` (bool), `debug` (`{"on": true, "from": "default" or "settings" or "flag"}`), `settings`: the settings in force (`idle_seconds`, `overlay`, `overlay_corner`, `chat_model`, `embedding_model`, `prompt_cache_mib`, `debug`). Written by `launch::serve` before `run`. |
| `service_end` | `reason`: `stopped` or `idle`. Written by `serve::run` before the `bye` is sent. |
| `server` | `name` (`chat` or `embedding`), `state` (`starting`, `ready`, `restarting`, `failed`, `stopped`), `why` (the reason text of `restarting` and `failed`, the server's own words). Written where the service already logs a change of a model server (`Service::server`). |
| `error` | `where` (`engine_start`, `engine_crashed`, `front_end`), `code` (the protocol's error code where there is one), `message`. Every `Event::Error` the service sends is also recorded, as is a conversation that could not start or crashed. |

### The front ends

| Event | Other fields |
|---|---|
| `front_end_connected` | `client` (the service's number of the connection), `kind` (`terminal`, `window`, `balloon`, `control`), written when its `hello` is accepted. |
| `front_end_left` | `client`, `kind`. Written when a connection ends by itself; the connections the service closes when it ends are not recorded, so `service_end` is the last line of a run. |
| `open` | `client`, `conversation`. |
| `say` | `client`, `kind`, `conversation`, `seq`, `hidden` (bool), `text`. `text` is the line **as the conversation shows it back** (the engine's `shown`, the line of the `person` block), which is what the person typed except where the dialogue's own redaction replaced a secret value. When `hidden` is true there is **no `text` field at all**. |
| `cancel` | `client`, `conversation`, `seq`. |
| `size` | `client`, `conversation`, `lines`, `columns`. |
| `refused` | `client`, `conversation`, `seq`, `code` (`stale`, `busy`, `not_open`), a request the service did not pass on. No text. |

### The screens

| Event | Other fields |
|---|---|
| `screen` | `conversation`, `seq`, `blocks`, `input`: exactly the protocol's `screen` message, whole (the options of a `choice` input are in `input.options`). One for each screen the service makes (`Service::screen`); the replay of the transcript to a front end that attaches later is not a new screen and is not recorded. |
| `notice` | `conversation`, `text` (the waiting line, or null when it is removed). |

### The dialogue's steps

| Event | Other fields |
|---|---|
| `route` | `conversation`, `line` (the redacted line, never the typed one), `ranked` (the router's scores, best first, `[[module, score], ...]`), `route` (`{"kind": "module", "module": ..., "score": ...}`, `{"kind": "decline", "score": ...}` or `{"kind": "ask", "modules": [...]}`), `easy`, `by_name`, `by_list`, `declined_by_router`, `embedding` (the actions of the embedding reading, best first, when it was asked, else null). Written in `Dialogue::analyze` from the `Routing` value that `dialogue::route` returns. |
| `model_request` | `conversation`, `call` (a number, the same in the matching answer), `endpoint` (`chat`), `body`: the whole body posted to `/v1/chat/completions`. |
| `model_answer` | `conversation`, `call`, `ok` (bool), `answer` (the whole reply as received, when `ok`), `error` (the text, when not). |
| `embedding_request` | `conversation`, `call`, `inputs`: the whole list of texts posted to `/v1/embeddings` (the first request of a conversation holds the action documents; it is recorded in full). |
| `embedding_answer` | `conversation`, `call`, `ok`, `rows` (how many vectors came back), `error`. The vectors are left out (shortcut, section 2). |
| `ranking` | `conversation`, `request` (the redacted text ranked), `ranking` (the names of the first ten actions, best first). |
| `ursine_login` | `conversation`, `user`, `read_only` (bool), `ok` (bool), `error`. **Never the password.** |
| `ursine_call` | `conversation`, `call`, `purpose` (`change`, `read` or `list`: a change or a read the dialogue made, or a list read for the names it knows), `action` (the action's wire name, the one ursine's own audit shows, for example `install_nix`, `forget_network`, `get_network`), `arguments` (an object; every secret value is `"[hidden]"`, made by `Catalog::masked_json`, the one masking). |
| `ursine_answer` | `conversation`, `call`, `ok`, `answer` (the daemon's whole answer, the result as ursine sent it), `error` (the text the person is told, when not `ok`). A call whose outcome is unknown (the answer was lost after the request went out) has `ok: false` and `unknown_outcome: true`. |
| `job` | `conversation`, `call`, `job_id`, `phase` (`started` when a change's answer holds a `job_id`; `read` when a `job_output` answer was read), and for `read`: `status` (`running` or `done`), `exit_code` (when done), `offset`, `truncated`. This is the digest that shows a job that was accepted and later failed: `phase: read, status: done, exit_code: 1`. |

`call` numbers count from 1 in the run (one counter for models, embeddings and ursine), so a request with no answer line is a call that never came back.

## 5. How each part is recorded: the seams

One value, the recorder, is handed down. There is no global.

| Part | Where the recorder enters |
|---|---|
| The value | New module `crates/assistant-service/src/debug.rs`: `Recorder` (cloneable, cheap, shares one file behind one lock). `Recorder::off()` does nothing. `Recorder::open(dir: &Path) -> Result<Recorder, String>` makes the folder and the file. `Recorder::for_conversation(&self, name) -> Recorder` adds `conversation` to every event. `Recorder::record(&self, event: &str, fields: serde_json::Value)`. `Recorder::path() -> Option<&Path>`. A write that fails is noted once, as the line `service: debug record: cannot be written: <why>` on the standard error stream, which is `service.log`, and every later event is dropped without a second note. `record` never returns an error and never panics. |
| The switches | `launch::options()` reads `--debug` and `--no-debug`; `launch::serve` decides `on = flag.unwrap_or(settings.debug)`, opens the recorder at `log_dir()/debug`, writes `service_start`, and gives it to `Config::debug`. A recorder that cannot be opened is `Recorder::off()` plus one line in `service.log`; the service starts all the same. |
| The service boundary | `serve::Config` gains `debug: Recorder`. `Service` keeps it. Recorded there, covering every front end: connect and leave (`Service::gone`, `request` for `Hello`), `open`, `say`, `cancel`, `size`, `refused` (`Service::answering`), every `screen` (`Service::screen`), every error sent (`Service::refuse`), the notices (`Service::engine`), model server changes (`Service::server`), `service_end` (`run`). A `say` while the conversation waits for `Input::Hidden` is recorded with `hidden: true` and no text, in the same place where the service already shows `[hidden]` to the front ends. A `say` that is not hidden is recorded by the engine thread at the moment it has its `shown` text and before it sends that text back (`FromEngine::Echo`), so the text in the record is the redacted one and the dialogue's steps for the line follow the line in the file (written by the service thread, the line could have come after them). `service_end` also closes the recorder (`Recorder::close`), so nothing is written after it from any copy. |
| The engine | `serve::Host` gains `recorder()`, already bound to the conversation. `DialogueEngine::with` takes it from the host and gives it on: `Dialogue::set_recorder` (the `route` event), `Session::set_recorder` (the `ursine_login`, `ursine_call`, `ursine_answer` and `job` events), `Proposer::set_recorder` and `Ranker::set_recorder` (default methods that do nothing; `HttpProposer`, `HttpRanker` and the `Awaited` wrappers forward them). The factories of the tests and of the service stay as they are: they hand the host to `DialogueEngine::with`, so they record without change. |
| The models | `model.rs`, `Link::post_json`: the one function every request to either model server goes through. It records the request before it is sent and the answer, or the failure, after. `HttpRanker::rank` records the `ranking`. |
| ursine | `socket.rs`, `Session::call` is the one function every exchange with the daemon goes through (the dialogue's calls through `SocketUrsine::execute`, the list reads through `LiveLists`). The dialogue's calls are recorded with the arguments from `Catalog::masked_json`; the list reads are fixed read-only actions with no secret argument. The login records `ursine_login` and nothing of the `Auth` request. |

## 6. The one limit: a secret never reaches the record

A value typed at a secret question (the ursine password asked through `Host::hidden`; any password or key the dialogue treats as secret, `crates/assistant/src/secret.rs`, which the screens show as `[hidden]`) is in no event of the record: not in the front end's message, not in an ursine call's arguments, not in a model prompt, not in an answer, not in the service log.

There is **no second redaction path**. The record holds only values that the project's own redaction and masking already produced:

- the person's line is the engine's `shown` text (`Dialogue::shown_request`, which is `dialogue::redact`), and a line typed at a hidden prompt has no text field;
- an ursine call's arguments come from `Catalog::masked_json` (`render::mask_arg` for each value);
- a model request is the body of what is sent, which the dialogue redacted before it reached the model client (`model.rs` says so on its first lines), and the router's `line` is the redacted line;
- the login records the user and the result, never the password.

The record code (`debug.rs`) contains no function that finds or hides secrets; if it ever needs one, the redaction is called, not copied. The tests search every byte of every file of the debug folder and of the service log for the distinctive values (acceptance, section 8).

## 7. What a failure does

A record that cannot be written never breaks a conversation: no error reaches a front end, no message is refused, no thread waits. The first failed write (or a folder that cannot be made at the start) is noted once in `service.log` and the service goes on. `assistant status` says `debug record: not written (<why>)` when the start could not make the record.

## 8. Acceptance

Both files are end-to-end: a real service on a real socket, a front end that sends the protocol's lines, then the files read back.

**`crates/assistant/tests/debug_switches.rs`** drives the built `assistant` program (as `tests/launch.rs` does: `start`, `status`, `stop`, the bare command with a person's lines on its standard input), with the service's stand-in conversation (`--no-model-servers`):

| Test | What it states |
|---|---|
| `by_default_the_record_rebuilds_the_conversation_and_has_no_secret` | No switch given: one `.jsonl` file in the debug folder, folder 0700, file 0600, name by start time; `status` names it; `service_start` first with the settings, `front_end_connected`, every `say` of the person in order (the hidden ones with no `text`), every screen the front end received equal to the `screen` events (the options of the choice included), `service_end` last with `stopped`; the typed password is in no byte of the state folder. |
| `no_debug_flag_and_the_setting_off_write_no_record_and_the_flag_wins_over_the_setting` | `--no-debug`: no file; `debug = off` in the user's settings: no file; `--debug` with `debug = off`: a file; `--no-debug` with `debug = on` in the settings: no file; `status` says `debug record: off` or the path each time. |
| `the_bare_command_passes_the_switch_to_the_service_it_starts` | A bare `assistant --debug` with `debug = off` in the settings, nothing running: the service it starts records the person's line. |
| `a_wrong_setting_and_both_flags_are_refused_and_the_usage_lists_the_flags` | `debug = maybe` names its file and line; `--debug --no-debug` is refused; `USAGE` lists both flags; `packaging/settings.conf` has `#debug = on`. |
| `a_record_that_cannot_be_written_leaves_the_conversation_working` | A file stands where the debug folder should be: the service starts, answers, says `debug record: not written` in `status`, and `service.log` holds exactly one line about it. |

**`crates/assistant/tests/debug_record.rs`** runs the real dialogue (the factory of `tests/service_dialogue.rs`), the stand-in daemon of ursine and the stand-in model servers of `tests/standin/mod.rs`, in one process, with `Recorder::open` given to `Config::debug`:

| Test | What it states |
|---|---|
| `one_conversation_can_be_rebuilt_from_the_record_alone` | A conversation with a choice question that has options, a confirmation (typed word), the ursine password at the hidden prompt, an install that ursine accepts (a `job_id`) and a later read of that job that says it ended with exit code 1. The record has: every person line in order; every screen the front end received, equal, with the options; every model request equal to the one the stand-in received, each with its answer; every embedding request; a `route` event for the install line; every ursine call, equal in order and number to the ones the stand-in daemon received, with arguments and answers; the `job` events (`started`, then `read` with `done` and `exit_code` 1); `service_end`; folder 0700, files 0600, times in order. |
| `a_secret_value_is_in_no_byte_of_the_record_whatever_the_event` | The ursine password, and a passphrase typed at a hidden question of a request reach the stand-in daemon (proved) and are in no byte of the debug folder, while the ursine call shows `[hidden]` in the argument. |

### How to read a record

```
jq -c '[.time, .event, .conversation, .seq]' 20261128T170901.123Z.jsonl                 # the shape of a run
jq -r 'select(.event=="say") | "\(.time) \(.hidden) \(.text)"' FILE                     # what the person sent
jq -c 'select(.event=="screen") | .input' FILE                                          # what each screen waited for, options included
jq -c 'select(.event=="job")' FILE                                                      # did the jobs end well
jq -c 'select(.event=="ursine_call" or .event=="ursine_answer")' FILE                   # what ursine was asked and said
```

To follow a call from request to answer, match `call` between `*_request` or `ursine_call` and its answer. A request with no answer is a call that never came back.

## 9. What the build changed against this note

- The helper `is_record_name` of `crates/assistant/tests/debug_support/mod.rs` required a name of 28 characters; the format of section 2 (`20261128T170901.123Z.jsonl`) has 26 (8 date, `T`, 6 time, `.`, 3 milliseconds, `Z`, `.jsonl`). The helper was wrong, not the format: it now requires 26, and still checks every digit, the `T`, the dot, the `Z` and the ending.
- `service_start` says where the switch came from (`debug.from`): `flag`, `settings` (a settings file names the key; `Settings::names`) or `default`. `Settings::debug` alone cannot tell the last two apart.
- The `Status` message gains `debug` (a string, `#[serde(default)]`), and the recorded contract conversation `crates/assistant-proto/tests/contract.jsonl` holds it (`"debug":"off"`, what a service with no record answers).
- `Session::call_masked` is the one place the daemon is called from; `Session::call` (the lists, fixed read actions) goes through it, and a change that comes without its masked form is recorded with no arguments rather than with the real ones.
- The program hash of the measured lists (`unconf.rs`) covers `dialogue.rs`, `engine.rs`, `model.rs`, `socket.rs` and `chat.rs`, which this feature changed: a measured list is tied to the old program and has to be measured again before it is installed.
