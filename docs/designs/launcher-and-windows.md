# One command, one service, two windows

Status: plan, with its foundation built (steps 1 to 4 below). Written 2026-11-24.

The owner's request: "plan and build a single command to start and stop the server and immediately be able to interact with the agent. think also about a gui, both a windowed one, both a floating window. the first target os in which this must work is of course feralos." Added the same day: "for the floating window trigger use the feralos logo".

What moves, measurably: today a person types two `llama-server` command lines of about 200 characters each and then `assistant chat` with three flags. After this plan the person types `assistant` (or presses a key, or clicks the logo) and types the first request 2 to 5 seconds later; `assistant stop` gives back 1.2 GiB of memory, and so does ten quiet minutes.

## 1. Facts found

Each fact names where it was read or how it was measured.

### The assistant today

| Fact | Where |
|---|---|
| `assistant chat` needs two model servers started by hand and three flags | `README.md`, section on `assistant chat`; `crates/assistant/src/chat.rs` |
| The dialogue asks for the login password in the middle of a message, through a function it calls and waits on | `crates/assistant/src/socket.rs` (`Session::new`, `AskPassword`), `chat.rs` |
| The dialogue is not movable between threads (it shares state through `Rc`) and its model calls block | `crates/assistant/src/dialogue.rs`, `model.rs` (blocking `ureq`) |
| A reply is one text; text of the daemon stands behind the gutter `\| `, which the assistant's own screens never use | `crates/assistant/src/sanitize.rs` |
| Every source file of the crate `assistant` is part of the program hash that a measured list of actions is tied to; a test fails when a source file is left out | `crates/assistant/src/unconf.rs`, `crates/assistant/tests/review_round1.rs` (`the_program_hash_covers_every_source_file`) |
| The measured server flags lived in `bench/lib.sh` and `bench/dialogue-embed.sh`; other measurement scripts (`bench/routed-timing.sh`, `bench/tune.sh`, the encoder scripts) carry their own lists for their own experiments | those files |
| llama-server's cache of earlier prompts grows without a cap by default (about 60 MiB for each distinct prompt, up to 8192 MiB); the memory runs capped it at 128 MiB | `README.md`, section on `row.sh`; `bench/lib.sh` (`CACHE_RAM_MIB`) |

### The model servers (measured here, 2026-11-24)

Machine: AMD Ryzen 9 5900X (12 physical cores), under other load. Image `feralos-assistant-bench:edge` (Alpine edge, llama.cpp 1.0.0, commit `a6d1a74`), 4 threads on cores 0 to 3, `--device none` (the processor only), no network, the flags of `data/model-servers/`. The first run of each model read its file from disk (no page of it was in memory before, checked with `fincore`); the next two found it in the page cache. Time is from the start of `llama-server` to the first `200` of `GET /health`, read inside the container.

| Server | File | Start, first run | Start, next two runs | Resident memory after start | After the first request |
|---|---|---|---|---|---|
| language model | `Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf` (940 MiB) | 4.40 s | 2.21 s, 4.63 s | 1120 MiB (1,147,016 KiB) | 1126 MiB |
| embedding model | `granite-embedding-30m-english-Q8_0.gguf` (33 MiB) | 1.27 s | 0.69 s, 1.23 s | 76 MiB (77,512 KiB) | 76 MiB |

Both together: about 1.2 GiB, ready in 2 to 5 seconds when started side by side (the spread of the repeated runs is the other load on the machine, not the page cache). The first chat request took 0.46 to 0.57 s, the first embedding request 0.49 to 1.27 s. Not measured here: the first ranking of a conversation, which embeds all action sentences once.

Other facts about llama-server 1.0.0, read from its `--help` in that image and from its log:

- It writes `srv  server_on_li: listening on http://127.0.0.1:8080` once it accepts connections; the line before it is `model loaded`. `GET /health` answers 503 while loading and 200 when ready (server README of llama.cpp).
- `--host` accepts a socket file path ending in `.sock` in place of a network address.
- `--api-key` and `--api-key-file` exist. `--sleep-idle-seconds` exists (the server unloads its model when idle).
- It ends with exit status 0 on the terminate signal.

### llama.cpp as a package

| Fact | Where |
|---|---|
| Alpine edge, repository community, has `llama.cpp` 1.0.0-r0 with 40 subpackages, `llama-server` among them (built 2026-11-14). This is what the tester missed: it is in edge only | `https://pkgs.alpinelinux.org/packages?name=llama*&branch=edge` |
| The stable branches v3.22 and v3.23 have no `llama*` package | the same page with `branch=v3.23`, `branch=v3.22` |
| Installed size: `llama-server` 14 KiB, `llama.cpp-libs` 21 MiB, `libggml` 1.2 MiB (depends on `openblas`); the package description says "with Vulkan GPU acceleration" | `apk info -s`, `apk info -R` in the image |
| FeralOS installs from Alpine `latest-stable` and takes single packages from edge through a tagged repository that is switched off again after the installation | `/home/moze/Sources/feralos/src/variables/variables.yaml:23`, `src/chrootPhase/features/edgerepos.go`, `src/variables/internal_rules.yaml:344` |
| The FeralOS package repository is one flat tree served from GitHub Pages; it has no llama.cpp, no ollama, and no file larger than 205 KB | `feralos-aports/src/`, `src/feralos-keyring/feralos.list` |

So FeralOS is based on Alpine's stable branch, not on edge as the task assumed. The decision on llama.cpp below follows from that.

### The FeralOS desktop

| Fact | Where |
|---|---|
| Default desktop: niri with the Wayle shell (GTK4 with gtk4-layer-shell), the Raffi launcher (iced) and the Veila lock screen | `src/variables/variables.yaml:27`, `feralos-aports/src/wayle/APKBUILD`, `src/raffi/APKBUILD` |
| niri is Alpine's package: 25.11 in v3.23, 26.04 in edge | `pkgs.alpinelinux.org`, `docs/harness/workflow.md:60` |
| The installer writes `~/.config/niri/config.kdl` whole, from text in the installer; the Wayle variant has no `include` line and no folder for additions, and no window rule or layer rule anywhere | `src/chrootPhase/desktops/niri_wayle.go:216-284`, `:651` |
| niri has `include "file"` since 25.11: an included file's `binds` merge with the main file's; a missing file is an error (the `optional=true` form exists only from 26.04); no folder or pattern form | niri wiki, "Configuration: Include" |
| niri supports layer-shell surfaces with keyboard focus `on-demand` and `exclusive`; only the overlay layer shows above a full-screen window | niri wiki, "Configuration: Layer Rules", "Layer-Shell Components" |
| niri window rules can open a window floating at a fixed place (`open-floating true`, `default-floating-position`, `default-column-width { fixed N; }`, `default-window-height`) | niri wiki, "Configuration: Window Rules" |
| Keys already bound with Mod: T, D, W, O, Q, H, J, K, L, U, I, R, F, M, C, V, the arrows, digits, brackets, comma, period, minus, equal, Escape, Home, End, Page keys. `Mod+A` is free. `Mod+D` runs `/usr/bin/raffi-toggle` | `niri_wayle.go:651` and following, `wayle-config`'s `base.kdl:68` |
| The panel is Wayle, at the bottom. Its first module on the left is the logo: `[[modules.custom]] id = "launcher"`, `icon-name = "feralos-logo"`, `left-click = "/usr/bin/raffi-toggle"`. So a click on the logo opens the application launcher today | `niri_wayle.go:368-372`, `:428` |
| A Wayle custom module takes `left-click`, `right-click`, `middle-click`, `scroll-up`, `scroll-down`, each a shell command | `https://github.com/wayle-rs/wayle/blob/master/docs/guide/custom-modules.md` |
| The logo: `branding/feralos-logo.svg` (1.1 KB) in the FeralOS sources, the same bytes in `feralos-aports/src/niri-base-config/`; installed as `/usr/share/icons/hicolor/scalable/apps/feralos-logo.svg`, icon name `feralos-logo`. The file carries no licence text; the repository's licence is ISC | `branding/`, `niri-base-config/APKBUILD:45-46`, `src/chrootPhase/.../branding.go:52`, `LICENSE` |
| Each user has a dinit instance, started by turnstile at login; user services are files in `/etc/dinit.d/user/` | `niri.go:151-160`, `src/wayle-session/wayle.user` |
| ursine's window is libcosmic at one pinned revision, with the default features, which include `wayland` (layer-shell); its application identifier is `org.feralos.Ursine`; ursine itself writes the theme entries libcosmic programs read | `vendor/ursine/src/ursine/Cargo.toml:22`, libcosmic's `Cargo.toml` at that revision, `vendor/ursine/Cargo.toml` (comment on `cosmic-theme`), `src/ursine/src/app.rs:671` |
| The desktop harness of FeralOS boots the whole system in a virtual machine and drives it with `xdotool`; it starts no compositor by itself | `/home/moze/Sources/feralos/tests/vm-desktop/` |

## 2. Decisions

| Question | Choice | The fact that decided it | Rejected |
|---|---|---|---|
| Who owns the conversation and the model servers | One service per desktop user, `assistant serve`, started on demand | Three front ends (terminal, window, floating window) need one conversation and one login; the floating window must be able to close and come back | Each front end starting its own servers (1.2 GiB each time, 2 to 5 s each open) |
| Where the service's code lives | A crate of its own, `crates/assistant-service`; the conversation behind a trait | Every source file of the crate `assistant` is in the program hash of the measured lists: service code there would void a measurement with every change to a socket detail | Modules inside the crate `assistant` (tried first; the hash test failed) |
| How front ends talk to it | Lines of JSON (JavaScript Object Notation) on a socket file in `$XDG_RUNTIME_DIR`, version 1 | The workspace already has `serde_json` and blocking threads; no new runtime | D-Bus (ursine removed all of it on purpose); a network port (other users of the machine could connect) |
| Does the service stop when the last front end leaves | No. It stops after 600 seconds without a message (a setting; 0 is never), and on `assistant stop` | Measured: 1.2 GiB held, 2 to 5 s to come back. Closing and reopening the floating window must be instant; ten quiet minutes give the memory back | Stop with the last front end (every toggle of the floating window would cost seconds); never stop |
| llama.cpp: package, bundle or link | Depend on the package `llama-server`; feralos-aports carries a copy of Alpine's `llama.cpp` aport, pinned at the measured version | It exists in Alpine edge only; FeralOS installs from stable. A pinned copy keeps the product on the exact server the measurements used | Bundling the binary in our package (a second copy of 22 MiB of libraries, our job to rebuild); linking llama.cpp into the process with the `llama-cpp-2` crate (a model crash would take the conversations with it, memory could not be given back by ending a child, the workspace forbids unsafe code, and the product would no longer run what was measured); `ollama` (another server, other flags, nothing measured) |
| Model servers: network port or socket file | Loopback ports the service picks, for now; socket files and a key are step 9 | The model client (`model.rs`) takes network addresses and is being edited by others; llama-server supports socket files | Fixed ports 8080 and 8081 (collide with anything else) |
| Thread count | Physical cores of the machine, at most 4 | 4 is what every measurement used; more is unmeasured | Logical processors (twice the cores hurts llama.cpp) |
| Readiness of a model server | Its own line "listening on", then one request to `/health` | An event, not a clock; the health request guards against a log line that changes meaning | Asking `/health` again and again on a timer |
| Window toolkit | libcosmic at ursine's pinned revision | Same look as ursine, same theme source (ursine writes it), layer-shell is in its default features, it builds for FeralOS already (ursine's package), and it built here in 52 s | Plain iced with a layer-shell crate (a second iced beside ursine's, another look); GTK4 with gtk4-layer-shell (already on the disk through Wayle, but a different look from ursine, and its development files are not on this machine) |
| Floating window: mechanism | A layer-shell surface (overlay layer, anchored top, 720 by 480, 96 from the top, keyboard focus on demand) | It places itself, so the compositor needs no rule; the FeralOS niri configuration has no place for rules shipped by a package | A window rule `open-floating` for our application identifier (needs lines in the user's niri configuration) |
| Key binding | `Mod+A`, in `/usr/share/feralos-assistant/niri.kdl`, taken in by one `include` line | `Mod+A` is free; niri 25.11 has `include`; a package must never edit a user's file | Editing `~/.config/niri/config.kdl` from a package script |
| Opening and closing by key and by logo | `assistant-window --floating --toggle`: it asks the service; an open floating window is told to close | One command for the key and the panel; the service already knows which front ends are connected | A window that stays resident and hides (holds its memory for nothing) |
| Start at login or on demand | On demand, by the command; no dinit user service | The lazy default holds: nobody who never asks pays 1.2 GiB | A dinit user service at login |
| Icon | The icon name `feralos-logo`, already installed by the distribution; no copy of the file in our package | The file has no licence text of its own; naming the installed icon copies nothing | Shipping a copy of the logo |
| Model files in the package | No: fetched and checked against SHA-256 (open question 3) | 975 MB; GitHub Pages, which serves the FeralOS repository, takes at most 100 MB a file | One package of 1 GB |

## 3. The pieces

```
assistant (terminal)  ─┐
assistant-window      ─┼─ lines of JSON ─ $XDG_RUNTIME_DIR/feralos-assistant/service.sock
assistant-window --floating ─┘                      │
                                             assistant serve (one per user)
                                   ┌──────────────┼─────────────────┐
                           conversations     llama-server       llama-server --embedding
                           (trait Engine)    (child, loopback)  (child, loopback)
                                   │
                              /run/ursine.sock
```

- `crates/assistant-proto` (built): the messages, the reading and writing of lines, a client, and `view::Front`, the model of a front end with one entry field. No toolkit, no dependency beyond `serde`.
- `crates/assistant-service` (built): `serve.rs` (the service), `supervise.rs` (the model servers), `launch.rs` (`start`, `stop`, `status`, `serve`).
- `crates/assistant` (one hook in `cli.rs`): hands the commands on and, from step 6, hands its dialogue in as the engine.
- `crates/assistant-window` (built, first form): its own workspace, because the toolkit is heavy.

### The service

One thread owns all state and takes one message at a time from one queue: a connection, a request, the end of a connection, what an engine said, what happened to a model server, the idle time passing. Each connection has a reading thread; each conversation has a thread of its own, because the dialogue blocks on model calls and is not movable between threads. An engine asks the front ends for a hidden value in the middle of a message through `Host::hidden`, which blocks that conversation's thread only.

The trait (`crates/assistant-service/src/serve.rs`):

```rust
pub trait Engine {
    fn opening(&mut self) -> Turn;                       // the first screen
    fn shown(&self, text: &str) -> String;               // a message as shown back (redacted)
    fn message(&mut self, text: &str, now: u64) -> Turn; // now: seconds since the conversation began
    fn cancel(&mut self, now: u64) -> Turn;
    fn set_screen(&mut self, lines: u32, columns: u32) {}
}
pub struct Turn { pub blocks: Vec<Block>, pub input: Input }
```

Today `FakeEngine` stands behind it: fixed answers that show every kind of screen and touch nothing.

The socket: the folder `$XDG_RUNTIME_DIR/feralos-assistant` is made with mode 0700 and the socket set to 0600; a lock file held for the life of the service refuses a second one; a socket file left by a dead service is removed only by the holder of the lock. For every connection the kernel is asked for the user at the other end (`SO_PEERCRED`, through `rustix`); another user is refused before a byte is read.

### The model servers

`supervise.rs` starts each server with: `-m <model> -t <threads>`, then the lines of `data/model-servers/chat.args` or `embedding.args`, then `--device none --host 127.0.0.1 --port <free port>`. Those two files are the one place of the model flags: `bench/lib.sh` and `bench/dialogue-embed.sh` now read them too, and the settings line the measurements record is byte for byte what it was. What remains outside: `bench/routed-timing.sh`, `bench/tune.sh` and the encoder scripts, which vary the flags as their experiment and so keep their own lists.

A server's output is read line by line. Before it is ready its last six lines are kept, escaped, for the report of a failed start; after it is ready its lines are read and dropped, never stored. A server that ends by itself is started again once; a second end is final: the front ends get the error `server_down`, `status` says so, and `assistant stop` then `assistant` starts fresh.

Model files: `chat.gguf` and `embedding.gguf`, looked for in the folder named by `--models` or `FERALOS_ASSISTANT_MODELS`, then `~/.local/share/feralos-assistant/models`, then `/usr/share/feralos-assistant/models`. The fixed names keep the program free of model versions; `packaging/models.toml` says which files they are.

### The single command

| Command | What it does | Built |
|---|---|---|
| `assistant` | Starts the service when none runs, shows one progress line per model server, then opens the conversation in the terminal | step 7 |
| `assistant start` | Starts the service and returns when both servers answered their health check | yes |
| `assistant stop` | Stops the service and the servers; returns when they are gone | yes |
| `assistant status` | What runs, which model files, the memory each server holds, front ends and conversations, the idle setting; exit status 3 when nothing runs | yes |
| `assistant-window` | The ordinary window; starts the service when none runs | yes, first form |
| `assistant-window --floating --toggle` | Opens the floating window, or closes the open one | yes, first form |

`start` runs `assistant serve` in a process group of its own (the terminal's interrupt key does not reach it), with its error stream in `~/.local/state/feralos-assistant/service.log` (rewritten at every start). The service writes one word on a pipe when it takes connections; `start` waits for that word, then follows the protocol's `progress` events. No step waits on a clock.

### The windows

One program, two forms. It only draws; `assistant_proto::view::Front` decides what is shown and what a key or a button sends, and is tested without a screen.

- The conversation scrolls, newest at the bottom. The keyboard focus is always in the entry field, so the window needs no pointer.
- A choice shows one button for each option, numbered; the same digit typed into the empty entry field answers at once.
- A destructive confirmation shows an entry field and no button. The word is typed and entered. `Front` has no call that produces the word.
- A hidden value is typed into a field that shows dots; it is sent once and the field is emptied. A value half typed is thrown away when the question changes.
- Text of the daemon (`untrusted`, `table`) stands in a framed block with the caption "From the system", in a fixed-width font, as plain text. No block holds a control. The window uses only plain text widgets: no markup, no links.
- Escape drops a pending question first; with no question, it closes the floating window. The floating window also closes when it loses the focus. The conversation stays in the service.

Verified here, off the desktop, by `crates/assistant-window/tests/headless-smoke.sh` against a headless sway: the floating form asks for and is granted a layer surface on the overlay layer, anchored top, 720 by 480, keyboard focus on demand; a second `--toggle` closes it and the conversation stays; the ordinary form shows a window with the application identifier `org.feralos.Assistant`.

Not verified yet, because this pass could not use a FeralOS machine: that niri 25.11 gives a newly shown on-demand layer surface the keyboard focus (if it does not, the surface asks for exclusive focus, and then only Escape and the toggle close it); that the window follows the FeralOS theme without further setup; the look itself. These are the first checks of step 10.

Cost of the toolkit, measured here at 8 build jobs: first debug build 52 s (5 min 37 s of processor time), release build 1 min 42 s (12 min), release binary 42 MB, 30 MB stripped. The core workspace does not build it.

## 4. The protocol, version 1

Transport: a stream socket file. One message is one JSON object on one line ended by a line feed, at most 1 MiB. A front end sends requests; the service sends events. The types are `assistant_proto::{Request, Event, Screen, Block, Input}`.

### Requests

| `type` | Fields | Meaning | Answer |
|---|---|---|---|
| `hello` | `protocol` (number), `client`: `terminal`, `window`, `floating_window`, `control` | First message of every connection | `welcome`, or `error` `protocol` and the connection is closed |
| `open` | `conversation` (text; `main` by default) | Attach to a conversation; it is made when new | For an existing one: one `screen` with every block so far, its `seq` and its `input`. For a new one: its first `screen`. While the model servers start: nothing until they are ready |
| `say` | `conversation`, `reply_to` (the `seq` it answers), `text` | A line of the person: a message, a number of a choice, the typed word, a hidden value | `screen` events, or `error` `stale`, `busy`, `not_open` |
| `cancel` | `conversation`, `reply_to` | Give no value at a hidden prompt, or drop the question | `screen`, or the same errors |
| `size` | `conversation`, `lines`, `columns` | Room for one page of a result | none |
| `toggle` | none | Open or close the floating window | `toggled` `closed` (and the open floating window got `close`), or `toggled` `open` (the asker becomes the window) |
| `status` | none | | `status` |
| `stop` | none | Stop the service | `bye` `stopped` to everyone, then the connections close |

### Events

| `type` | Fields | Meaning |
|---|---|---|
| `welcome` | `protocol`, `ready` | `ready`: both model servers answered their health check |
| `progress` | `text`, `ready` | A model server changed state; `ready` true once all are ready |
| `screen` | `conversation`, `seq`, `blocks`, `input` | Blocks to add below what was shown, and what the conversation waits for now. `seq` grows by one with every screen |
| `notice` | `conversation`, `text` or null | The one waiting line ("Thinking…"); null removes it |
| `toggled` | `action`: `open`, `closed` | |
| `close` | none | To a floating window: close |
| `status` | `servers` (each: `name`, `state`, `model`, `pid`, `memory_kib`), `clients`, `conversations`, `idle_stop_seconds` | `state`: `starting`, `ready`, `restarting`, `failed`, `stopped` |
| `error` | `code`, `message`, `reply_to` or null | See below |
| `bye` | `reason`: `stopped`, `idle` | The service ends |

Blocks (`kind`): `person` (`text`: what the person typed as the service shows it, `[hidden]` for a hidden value), `assistant` (`text`: the assistant's own words), `untrusted` (`lines`: text of the daemon, escaped by the service), `table` (`columns`, `rows`: cells of the daemon, escaped).

Input (`kind`): `line`; `hidden`; `choice` (`options`: answered by a number from 1 or by a line); `typed_word` (`word`: a destructive action waits for this word, typed); `busy` (nothing is taken).

### States of a conversation

```
            say / cancel accepted              engine answered
  waiting ───────────────────────► working ──────────────────► waiting
 (line, hidden, choice,            (busy)       │                  ▲
  typed_word)                                   │ engine asks for a hidden value
                                                └──────────────────┘ (hidden)
```

A `say` or `cancel` is accepted only when its `reply_to` equals the conversation's `seq` and the conversation is waiting. So with two front ends on one conversation the first answer to a screen counts and the second gets `stale`; an answer typed for an old question can never land on a new one. After an accepted `say`, the service shows the line back as a `person` block with input `busy`, then the engine's blocks.

### Errors

| `code` | When | The connection |
|---|---|---|
| `protocol` | No `hello` first, or another `protocol` number | closed |
| `unknown_message` | A line that is no message of this version (its content is never repeated in the answer) | stays |
| `stale` | `reply_to` is not the conversation's last screen | stays |
| `busy` | The conversation is working | stays |
| `not_open` | The conversation was not opened on this connection | stays |
| `server_down` | A model server ended a second time | stays |
| `engine` | A conversation could not be started | stays |

### Versioning

`protocol` is one number. A field this version does not know is ignored, so a field may be added without a new number. A new message type, block kind or input kind, or a changed meaning, is a new number; a service answers a `hello` of another number with `error` `protocol`. The service and its front ends ship in one package, so one version is in force at a time.

### The contract test

`crates/assistant-proto/tests/contract.jsonl` is one recorded conversation that uses every request, every block kind and every input kind. Three tests hold both sides to it with the real code:

- `crates/assistant-proto/tests/contract.rs`: every line parses as a message of this version and writes back to the same JSON; the front end's model, fed the service's lines, sends the front end's lines.
- `crates/assistant-service/tests/service_contract.rs`: the real service, sent the front end's lines, answers with exactly the service's lines.

## 5. Security rules

1. A hidden value travels in one place: the `text` of one `say`, from the front end to the service, on a socket only the user can open. The service hands it to the engine and to nothing else. It is in no screen (the service writes `[hidden]`), in no event, in no log.
2. The type `Typed` wraps every typed line in the protocol and in the window's messages; its debug print is `[typed]`. A line that fails to parse is refused by its kind of failure only; its content is not repeated.
3. The service's log holds: start, the socket path, changes of the model servers (with the last lines of a server that failed to start, escaped), the end and its reason. It holds no request text and no reply text. It is one file, rewritten at each start.
4. Text of the daemon reaches a front end only as `untrusted` lines or `table` cells, already escaped by the one sanitizer (`crates/assistant/src/sanitize.rs`). A window shows them as plain text in a framed block of their own. Because the kinds are separate fields, daemon text cannot become an `assistant` block, a choice or a prompt, whatever it contains.
5. A destructive action is confirmed by a typed word. No front end may offer the word as a button, a default, a completion or a shortcut. The model of the window has no such call, and a test walks every digit and every button to show it.
6. The socket folder is 0700, the socket 0600, the peer's user is asked of the kernel. Nothing the peer sends is taken as an identity.
7. The model servers listen on the loopback only. Until step 9 another user of the same machine could send requests to them; what reaches a model is already redacted by the dialogue, and no result of ursine ever goes to a model.
8. Nothing about how ursine checks a password is written or changed here; the service only carries the value to the existing login.

## 6. Acceptance scenarios

Each is an executable test. "Built" names the test that passes today with the stand-in engine; the others name the step that adds them. No scenario waits on time: each waits for a message, a line, or a count the service reports.

| Scenario | The test asserts | State |
|---|---|---|
| One command from nothing to a first answer | In a container of the bench image with the real model files: no service runs; `assistant` (script of two lines on its input) prints two progress lines, then the opening screen, then the answer to the first line; `assistant status` lists both servers `ready` | Step 5 (script `tests/acceptance/launch.sh`); the same flow without model servers passes today in `crates/assistant/tests/launch.rs` |
| Stop | `assistant stop` returns, `status` exits 3, no `llama-server` child of the service is left, the socket file is gone, a connected front end got `bye` `stopped` | Built: `launch.rs`; the process check with real servers is step 5 |
| Idle stop | With the idle time reported as passed, connected front ends get `bye` `idle`, the service ends, the servers are stopped; an idle report while a conversation is working ends nothing | Built: `service_contract.rs` (`the_idle_time_stops_the_service…`); the "while working" half is step 5 |
| Two front ends at once | A terminal and a window on `main` see the same screens; the later one gets the whole conversation in one screen; of two answers to one screen the first counts and the second gets `stale` | Built: `two_front_ends_share_the_conversation…` |
| A destructive action needs the typed word in the window | At `typed_word`: no button request exists, no digit sends, Enter alone sends nothing, typing sends nothing until Enter | Built: `view.rs` (`the_window_confirms_a_destructive_action_only_with_the_word_typed_and_entered`) |
| A hidden value never appears in any screen, message or log | The value is typed at a prompt raised in the middle of a message and at one a reply ends with; no event to the typing front end, a watching one or one attached later contains it; the service's log does not contain it, also after a broken line that held it | Built: `a_hidden_value_is_in_no_message…`, `launch.rs` |
| Daemon text cannot imitate the assistant in the window | A result with an escape sequence and the text of a fake button arrives as an `untrusted` block with the sequence written out; the model keeps it apart from `assistant` blocks and offers no request for it | Built at the protocol and model level (contract line with `[ Confirm ] \u{1B}[2J> type yes`). The drawing rule is checked by reading `main.rs` today; a drawing test on the virtual machine harness is step 10 |
| The service survives a front end that disappears at a question | A front end leaves at a hidden prompt; the next one gets the same prompt and answers it | Built: `a_front_end_that_disappears_at_a_question…` |
| A model server crash is reported and the server is started again once | The server's process is killed: `progress` says it is starting again, then ready; killed again: `error` `server_down`, `status` says `failed` | Built: `a_model_server_that_ends_is_reported…` (stand-in server), and `tests/supervise.rs` |
| Another user cannot connect | In a container with two users, the second user's connection is closed before `welcome` | Step 5 (needs two users; the mode bits are tested today) |
| Both window forms appear | Headless compositor: the floating form's layer surface is granted with the planned layer, anchor, size and focus mode; the toggle closes it; the ordinary form shows its window | Built: `crates/assistant-window/tests/headless-smoke.sh` |

## 7. Order of work

Steps 1 to 4 are done in this pass. Each later step ends with its tests green and the scenarios above run again.

1. **Done.** The protocol crate, the contract conversation, the front end's model.
2. **Done.** The model server supervisor; the model flags in `data/model-servers/`, read by the bench scripts too.
3. **Done.** The service with the stand-in engine; `assistant start`, `stop`, `status`.
4. **Done.** `assistant-window`, both forms, against the stand-in engine.
5. **Acceptance with the real servers.** `tests/acceptance/launch.sh`: the bench image, the real model files, two users. Covers the first two scenarios in full, the peer check, and that no `llama-server` outlives a killed service (see step 9). Decide the cap of the prompt cache here, with a timing run (open question 5).
6. **The real conversation behind the service.** When `chat.rs`, `dialogue.rs` and `socket.rs` have stopped moving: a new file `crates/assistant/src/engine.rs` with `DialogueEngine`, an `impl assistant_service::serve::Engine`, made from the body of `chat::chat` (from the construction of `Session` to the end of the loop). Exactly:
   - `Session::new(…, ask_password)`: the function calls `host.hidden("Password of {user} for ursine:")`.
   - `Session::set_awaiting` and the two `Awaited` wrappers call `host.notice(Some(text))` and `host.notice(None)` in place of the terminal's line.
   - `Reply` to `Turn`: lines behind `sanitize::GUTTER` become one `untrusted` block (gutter removed), the other lines `assistant` blocks; `Reply.typed` gives `typed_word`; `Tag::Choose` gives `choice` with one rendered sentence for each of `Reply.options`; `cli::asks_secret` gives `hidden`; everything else `line`.
   - `Engine::shown` is `Dialogue::shown_request`; `Engine::set_screen` is `Dialogue::set_screen`.
   - Needed in moving files, and nothing more: `chat::login_name` becomes `pub(crate)`.
   - `launch::run_command` takes a function from the two endpoints (the ports the service picked) to the engine factory; the hook in `cli.rs` passes `DialogueEngine::factory` in place of `FakeEngine::factory()`.
   - `unconf.rs` lists `engine.rs` (the hash test asks for it); this is right, since the file shapes what the person sees.
   - Tests: the contract conversation recorded again against the real dialogue with the recorded model answers `assistant ask` already uses; the hidden value scenario against the real login path with a stand-in daemon socket.
   - Later, in `result.rs`: results as `table` blocks in place of text tables behind the gutter.
7. **The bare `assistant`.** A terminal front end in `crates/assistant-service/src/terminal.rs`: `connect_or_start` (built), then `Front` driven by lines of the terminal; the hidden read with echo off moves from `chat.rs` (`read_line(true)`, `quiet_terminal`) into a small shared module. `assistant chat` stays as the direct form the measurements and tests use. Test: the first scenario.
8. **Model files.** `assistant models check` and `assistant models fetch` against `packaging/models.toml` (name, file, size, SHA-256); a file with another hash is refused at start. Test: a wrong hash, a short file, a missing file.
9. **Closing the model servers.** Socket files in the service's folder (`--host <path>.sock`) and a key from `--api-key-file`, which needs a connector for socket files in `model.rs`; a server that outlives a killed service is found and ended at the next start (a record of the children's process numbers in the service's folder, checked against `/proc/<number>/cmdline` before any signal). Test: kill the service with the kill signal, start again, one pair of servers runs.
10. **The window on FeralOS.** On the virtual machine harness: focus of the floating window under niri 25.11, the theme, the look; wake after an idle stop without reopening; progress while the service starts; reading names for a screen reader; pages of long results. One drawing test for the untrusted block.
11. **Packaging.** The `llama.cpp` aport copied into feralos-aports and pinned; `packaging/APKBUILD` finished and built in the aports clone; the proposals of section 8 sent to the FeralOS maintainer.
12. **Settings file.** `~/.config/feralos-assistant/settings.toml` for the idle time, the models folder and the thread count, in place of flags.

## 8. FeralOS integration

Drafts are in `packaging/`: `APKBUILD`, `org.feralos.Assistant.desktop` (validated with `desktop-file-validate`; it names the icon `feralos-logo` and has a second action "Quick window"), `niri-assistant.kdl` (validated with `niri validate`, alone and through an `include` line), `models.toml`.

The package depends on `ursine` and `llama-server`. It ships no dinit service and no model file.

### Proposals for the FeralOS maintainer

FeralOS is not ours to edit. These are the exact changes, for `src/chrootPhase/desktops/niri_wayle.go`, when the package `feralos-assistant` is selected for installation.

1. **The key.** One line at the end of the generated `~/.config/niri/config.kdl`, after the binds block:

   ```kdl
   include "/usr/share/feralos-assistant/niri.kdl"
   ```

   The file must exist when niri reads the line (niri 25.11 treats a missing include as an error), so the line is written only with the package. People who installed before add the line themselves; the package prints it after installation and never edits their file.

2. **The logo.** In the generated `~/.config/wayle/config.toml`, the existing module gets one more line:

   ```toml
   [[modules.custom]]
   id = "launcher"
   icon-name = "feralos-logo"
   label-show = false
   left-click = "/usr/bin/raffi-toggle"
   right-click = "/usr/bin/assistant-window --floating --toggle"
   ```

   Nothing that works today changes: the primary click still opens the launcher. Open question 1 asks whether the owner wants the primary click instead.

3. **llama.cpp.** A copy of Alpine's `community/llama.cpp` aport in `feralos-aports/src/llama.cpp`, built against the stable base, pinned at 1.0.0 (commit `a6d1a74`).

## 9. Open questions for the owner

1. **A click on the FeralOS logo opens the application launcher today. Which click should open the assistant's floating window?** Recommendation: the secondary click on the same logo (one added line, nothing existing changes, and it is the FeralOS maintainer's panel). The alternatives: the primary click opens the assistant and the launcher moves to the secondary click and stays on `Mod+D`; or a second button beside the logo. `Mod+A` opens it in every case.
2. **Should the service keep running after the last window or terminal closes, and stop by itself after ten quiet minutes?** Recommendation: yes, as built. It holds 1.2 GiB while it runs and needs 2 to 5 seconds to come back; ten minutes keeps a working session instant and gives the memory back over lunch.
3. **How should the 940 MB model file reach a FeralOS machine?** The package repository cannot hold it (GitHub Pages: 100 MB a file). Recommendation: a release file of the assistant's own repository, fetched by `assistant models fetch` and checked against the SHA-256 in the package; the FeralOS installer runs the fetch during installation so the first start is offline. Before publishing: confirm on the base model's page that its licence allows redistributing the fine-tuned file (the embedding model is Apache-2.0, `docs/designs/encoder-decisions.md`).
4. **llama.cpp for FeralOS: a pinned copy of Alpine's aport in feralos-aports, or Alpine's own package from the edge repository?** Recommendation: the pinned copy. The edge package moves with Alpine and pulls edge libraries onto a stable system; the copy keeps every machine on the server version the measurements used.
5. **Should the product cap llama-server's cache of earlier prompts, which by default may grow to 8 GiB?** Recommendation: yes, at the 128 MiB of the memory measurements (`--cache-ram 128`, a product-only flag beside `--device none`), after one timing run in step 5 shows what it costs in seconds per request.
