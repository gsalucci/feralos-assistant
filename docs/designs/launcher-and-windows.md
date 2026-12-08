# One command, one service, two windows

Status: plan, with its foundation built (steps 1 to 4, 11 and 12 below, and the owner's decisions of section 9). Written 2026-11-24; updated the same day after the owner's answers, with the licences, the hosting comparison and the two packages built and installed (sections 10 and 11).

The owner's request: "plan and build a single command to start and stop the server and immediately be able to interact with the agent. think also about a gui, both a windowed one, both a floating window. the first target os in which this must work is of course feralos." Added the same day: "for the floating window trigger use the feralos logo".

**Read section 10 first.** The language model the assistant runs today is a fine-tune of `MadeAgents/Hammer2.1-1.5b`, whose licence is Creative Commons Attribution-NonCommercial 4.0: the file may be shared for non-commercial purposes only. FeralOS cannot hand it to everyone without that restriction, and nothing is uploaded until the owner decides.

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
| llama-server's cache of earlier prompts grows without a cap by default (about 60 MiB for each distinct prompt, up to 8192 MiB); the memory runs capped it at 128 MiB. The product now caps it at 256 MiB, measured in section 1, "The prompt cache" | `README.md`, section on `row.sh`; `bench/lib.sh` (`CACHE_RAM_MIB`); `data/model-servers/chat.args` |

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
| The current stable release, 3.24 (3.24.4 on 2026-11-24), has `llama.cpp`, `llama.cpp-libs` and `llama-server` 0.0.9564-r0 (with Vulkan, shared libraries, depending on `openblas` and OpenSSL) and `libggml` 0.23.0: an older llama.cpp than the 1.0.0 every measurement here used | `apk search -v` and `apk info -R` in a fresh `alpine:3.24` container, 2026-11-24 |
| Installed size: `llama-server` 14 KiB, `llama.cpp-libs` 21 MiB, `libggml` 1.2 MiB (depends on `openblas`); the package description says "with Vulkan GPU acceleration" | `apk info -s`, `apk info -R` in the image |
| FeralOS installs from Alpine `latest-stable` and takes single packages from edge through a tagged repository that is switched off again after the installation; its packaging repository builds in `alpine:latest`, the same stable release | `/home/moze/Sources/feralos/src/variables/variables.yaml:23`, `src/chrootPhase/features/edgerepos.go`, `src/variables/internal_rules.yaml:344`; `feralos-aports/.github/workflows/build.yml:17-24` |
| A FeralOS package that shares its name with an Alpine one takes the version `989.<upstream>`, so apk always prefers it | `feralos-aports/docs/PACKAGES.md`, section on the 989 series |
| The FeralOS package repository is one flat tree served from GitHub Pages; it has no llama.cpp, no ollama, and no file larger than 205 KB | `feralos-aports/src/`, `src/feralos-keyring/feralos.list` |

So FeralOS is based on Alpine's stable branch, not on edge as the task assumed. The decision on llama.cpp below follows from that: the package `llama.cpp` 989.1.0.0 of section 11 outranks Alpine's 0.0.9564 and keeps every machine on the measured server.

### The prompt cache (measured 2026-11-24)

The language model's server keeps prompts it has already read, so that a second request with the same beginning reads only what is new. Each of the product's 21 modules has its own long prompt (`cargo run -p assistant --example module_requests` writes the 21 requests). `bench/cache-cap.sh` starts one server per cap and sends three rounds over all 21 modules with three different request texts; round 1 reads every prompt fresh, rounds 2 and 3 are each module's second and third request.

Run of 2026-11-24 with the product's language model file (`Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf`), image `feralos-assistant-bench:edge`, 4 threads on cores 0 to 3; the table is `results/launcher/cache-cap.tsv`. Tokens are summed over the 21 requests of a round.

| Cap (MiB) | Round | Prompt tokens read fresh | Prompt tokens taken from the cache | Peak resident memory (MiB) |
|---|---|---|---|---|
| 64 | 1 | 5237 | 447 | 1306 |
| 64 | 2 | 5194 | 469 | |
| 64 | 3 | 5215 | 469 | |
| 128 | 1 | 5237 | 447 | 1370 |
| 128 | 2 | 5194 | 469 | |
| 128 | 3 | 5215 | 469 | |
| 256 | 1 | 5237 | 447 | 1401 |
| 256 | 2 | **168** | **5495** | |
| 256 | 3 | **189** | **5495** | |

The token counts are the measurement; they do not depend on the machine's load. The seconds of this run do (the machine carried two other sessions' model containers, load average about 14, and the median request took 3 to 16 s with no relation to the cap), so they are left in the results file and not compared here. An earlier run of the same script the same day, on a quieter machine, found the same split: 64 and 128 MiB read every module's prompt again on its second request, 256 MiB holds all 21. Each module's prompt takes about 5.5 to 14 MiB in the cache (the server's log, "removing oldest entry (size = …)"), so 21 of them need more than 128 MiB. The cost: about 95 MiB more peak memory at 256 than at 64.
With a cap that cannot hold all 21 module prompts, the oldest ones are dropped before their module comes round again, so every second request reads its whole prompt anew. At 256 MiB every module's prompt stays, and the second and third requests read only their new words. The product sets 256 MiB: `--cache-ram 256` in `data/model-servers/chat.args`, and `prompt_cache_mib = 256` as the default of the settings (`assistant_proto::settings::PROMPT_CACHE_MIB`); the settings may name another cap, and the service puts it in place of the shared one (`supervise::with_cache_cap`).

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
| Does the service stop when the last front end leaves | No. It stops after 600 seconds without a message (the setting `idle_seconds`; 0 is never), and on `assistant stop` (the owner's decision 2) | Measured: 1.2 GiB held, 2 to 5 s to come back. Closing and reopening the balloon must be instant; ten quiet minutes give the memory back | Stop with the last front end (every toggle of the balloon would cost seconds); never stop |
| llama.cpp: package, bundle or link | Depend on the package `llama-server`; feralos-aports carries a copy of Alpine's `llama.cpp` aport, pinned at the measured version | It exists in Alpine edge only; FeralOS installs from stable. A pinned copy keeps the product on the exact server the measurements used | Bundling the binary in our package (a second copy of 22 MiB of libraries, our job to rebuild); linking llama.cpp into the process with the `llama-cpp-2` crate (a model crash would take the conversations with it, memory could not be given back by ending a child, the workspace forbids unsafe code, and the product would no longer run what was measured); `ollama` (another server, other flags, nothing measured) |
| Model servers: network port or socket file | **Socket files in the service's folder and a key (step 9, done)** | The model client (`model.rs`) takes both kinds of address; llama-server 1.0.0 supports socket files (read in its source, `server-http.cpp`) | Fixed ports 8080 and 8081 (collide with anything else) |
| Thread count | Physical cores of the machine, at most 4 | 4 is what every measurement used; more is unmeasured | Logical processors (twice the cores hurts llama.cpp) |
| Readiness of a model server | Its own line "listening on", then one request to `/health` | An event, not a clock; the health request guards against a log line that changes meaning | Asking `/health` again and again on a timer |
| Window toolkit | libcosmic at ursine's pinned revision | Same look as ursine, same theme source (ursine writes it), layer-shell is in its default features, it builds for FeralOS already (ursine's package), and it built here in 52 s | Plain iced with a layer-shell crate (a second iced beside ursine's, another look); GTK4 with gtk4-layer-shell (already on the disk through Wayle, but a different look from ursine, and its development files are not on this machine) |
| Floating form (the owner's decision 1) | A small round button with the FeralOS logo (56 by 56, 16 from the edges) in a corner of the screen, always present; a click opens the conversation as a comic speech balloon (440 by 560) beside it. Both are layer-shell surfaces on the top layer: the button never takes the keyboard, the balloon takes it on demand. The button never speaks unprompted and has no idle animation; it shows one small mark while the assistant works and one when an answer arrived with the balloon closed | The owner's choice. Layer-shell surfaces place themselves, so the compositor needs no rule, and the FeralOS niri configuration has no place for rules shipped by a package | The first form, a floating window toggled open and closed (replaced by the owner's choice); a window rule `open-floating` (needs lines in the user's niri configuration) |
| Overlay on or off | A setting, `overlay = on` (default) or `off`, and `overlay_corner` (bottom right by default) | The owner's decision 1: the overlay is configurable | |
| Key binding | `Mod+A`, in `/usr/share/feralos-assistant/niri.kdl`, taken in by one `include` line; the same file starts the button with the session (`spawn-at-startup "assistant-window" "--button"`, which ends at once with the overlay off) | `Mod+A` is free; niri 25.11 has `include`; a package must never edit a user's file | Editing `~/.config/niri/config.kdl` from a package script |
| What `Mod+A` does | One binding and one command, `assistant-window --toggle`, which reads the setting: with the overlay on it opens or closes the balloon of the running button; with it off it opens the ordinary window, or closes the one it opened. A press reaches the running program through a toggle socket of its own beside the service's (`overlay.sock` or `window.sock`); the service protocol carries no toggle | The owner's decision 1; the rule is `Settings::toggled_form` and `assistant_proto::toggle`, tested for both values of the setting in `crates/assistant-proto/tests/toggle.rs` | Two bindings; the toggle as a message of the service (the first form; it made the service track windows) |
| The panel's FeralOS logo | Stays the application launcher; nothing of the panel changes | The owner's decision 1 | A second click action on the logo (proposed first) |
| Settings | `feralos-assistant/settings.conf`: the system's under `/etc/xdg` (shipped with every default, commented), the person's under `~/.config`, winning key by key. Keys: `idle_seconds`, `overlay`, `overlay_corner`, `chat_model`, `embedding_model`, `prompt_cache_mib`. A wrong line is refused with its file and line number, and only by a start: a running service can still be asked and stopped | Lines of `key = value` need no parser beyond the standard library; a broken file must never stop `assistant stop` | TOML (a new dependency for six keys) |
| Prompt cache cap | 256 MiB (decision 5) | Measured in section 1: it holds all 21 module prompts, 128 MiB does not | 128 MiB of the memory runs; no cap (up to 8 GiB) |
| Start at login or on demand | On demand, by the command; no dinit user service | The lazy default holds: nobody who never asks pays 1.2 GiB | A dinit user service at login |
| Icon | The icon name `feralos-logo`, already installed by the distribution; no copy of the file in our package | The file has no licence text of its own; naming the installed icon copies nothing | Shipping a copy of the logo |
| Model files in the package | No: `assistant models fetch` downloads them and checks them against the SHA-256 the package ships (`/usr/share/feralos-assistant/models.toml`); the FeralOS installer runs it (decision 3). Where they are hosted: section 10 | 1.14 GB; GitHub Pages, which serves the FeralOS repository, takes at most 1 GB for a whole site and 100 MB a file | One package of 1.14 GB |

## 3. The pieces

```
assistant (terminal)  ─┐
assistant-window      ─┼─ lines of JSON ─ $XDG_RUNTIME_DIR/feralos-assistant/service.sock
assistant-window --button ─┘ (the balloon)          │
   ▲  overlay.sock / window.sock: "toggle"          │
assistant-window --toggle (Mod+A)                   │
                                             assistant serve (one per user)
                                   ┌──────────────┼─────────────────┐
                           conversations     llama-server       llama-server --embedding
                           (trait Engine)    (child, socket file)  (child, socket file)
                                   │
                              /run/ursine.sock
```

- `crates/assistant-proto` (built): the messages, the reading and writing of lines, a client, `view::Front` (the model of a front end with one entry field, and of the button's marks), `settings` (the settings files) and `toggle` (the sockets the key reaches a running window through). No toolkit, no dependency beyond `serde`.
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

`DialogueEngine` (`crates/assistant/src/engine.rs`) stands behind it in the program; `FakeEngine` (fixed answers that show every kind of screen and touch nothing) stays for `--no-model-servers` and the service's own tests.

The socket: the folder `$XDG_RUNTIME_DIR/feralos-assistant` is made with mode 0700 and the socket set to 0600; a lock file held for the life of the service refuses a second one; a socket file left by a dead service is removed only by the holder of the lock. For every connection the kernel is asked for the user at the other end (`SO_PEERCRED`, through `rustix`); another user is refused before a byte is read.

### The model servers

`supervise.rs` starts each server with: `-m <model> -t <threads>`, then the lines of `data/model-servers/chat.args` or `embedding.args`, then `--device none --host <service folder>/<name>.sock --api-key-file <service folder>/model.key`. The service makes the key (32 random bytes in hex, mode 0600, new at each start) after it holds the lock; `/health` needs no key, every other address does. A model server's process number is kept in `<service folder>/<name>.pid` while it runs, and the next service to start ends any server still running with the recorded `--host` (see step 9). Those two files are the one place of the model flags: `bench/lib.sh` and `bench/dialogue-embed.sh` now read them too, and the settings line the measurements record is byte for byte what it was. What remains outside: `bench/routed-timing.sh`, `bench/tune.sh` and the encoder scripts, which vary the flags as their experiment and so keep their own lists.

A server's output is read line by line. Before it is ready its last six lines are kept, escaped, for the report of a failed start; after it is ready its lines are read and dropped, never stored. A server that ends by itself is started again once; a second end is final: the front ends get the error `server_down`, `status` says so, and `assistant stop` then `assistant` starts fresh.

Model files: `chat.gguf` and `embedding.gguf`, looked for in the folder named by `--models` or `FERALOS_ASSISTANT_MODELS`, then `~/.local/share/feralos-assistant/models`, then `/usr/share/feralos-assistant/models`. The fixed names keep the program free of model versions; `packaging/models.toml` says which files they are.

### The single command

| Command | What it does | Built |
|---|---|---|
| `assistant` | Starts the service when none runs, shows one progress line per model server, then opens the conversation in the terminal | yes |
| `assistant start` | Starts the service and returns when both servers answered their health check | yes |
| `assistant stop` | Stops the service and the servers; returns when they are gone | yes |
| `assistant status` | What runs, which model files, the memory each server holds, front ends and conversations, the idle setting; exit status 3 when nothing runs | yes |
| `assistant-window` | The ordinary window; starts the service when none runs | yes |
| `assistant-window --button` | The floating button with the logo; started with the session; ends at once with the overlay off or when a button already runs | yes |
| `assistant-window --toggle` | What `Mod+A` runs: the balloon of the button with the overlay on, the ordinary window with it off; a second press closes it | yes |

`start` runs `assistant serve` in a process group of its own (the terminal's interrupt key does not reach it), with its error stream in `~/.local/state/feralos-assistant/service.log` (appended to, so a start that loses the race does not wipe what the winner wrote; emptied at the next start once it passes 256 KiB). The service writes one word on a pipe when it takes connections; `start` waits for that word, then follows the protocol's `progress` events. No step waits on a clock.

### The windows

One program, two forms. It only draws; `assistant_proto::view::Front` decides what is shown and what a key or a button sends, and is tested without a screen.

- The conversation scrolls, newest at the bottom. The keyboard focus is always in the entry field, so the window needs no pointer.
- A choice shows one button for each option, numbered; the same digit typed into the empty entry field answers at once.
- A destructive confirmation shows an entry field and no button. The word is typed and entered. `Front` has no call that produces the word.
- A hidden value is typed into a field that shows dots; it is sent once and the field is emptied. A value half typed is thrown away when the question changes.
- Text of the daemon (`untrusted`, `table`) stands in a framed block with the caption "From the system", in a fixed-width font, as plain text. No block holds a control. The window uses only plain text widgets: no markup, no links.
- Escape drops a pending question first; with no question, it closes the balloon. A click on the button again, or elsewhere, closes it too. The conversation stays in the service.
- The button: the logo by its icon name `feralos-logo`, in the corner the settings name. Before its first click it connects to nothing and starts nothing: the service starts with the first click or key press, so a person who never asks never pays the memory. After that it shows one of two small marks, working or an answer arrived while the balloon was closed, and nothing else; no animation. The rules are `Front::working` and `Front::unread` in `view.rs`, tested by `the_button_shows_work_and_an_unread_answer_and_nothing_before_it_is_asked`.

`crates/assistant-window/tests/headless-smoke.sh` drives both settings against a headless sway (nothing on the desktop, no graphics card): with the overlay on, `--button` asks for a 56 by 56 layer surface in the bottom right corner that never takes the keyboard and starts no service; `--toggle` opens the balloon (keyboard on demand) and the conversation; `--toggle` again closes the balloon and keeps the button and the conversation; a second `--button` ends at once. With `overlay = off`: `--button` ends at once; `--toggle` opens the ordinary window (application identifier `org.feralos.Assistant`) and closes it again. The result of its last run is in section 11.

Not verified yet, because this pass could not use a FeralOS machine: that niri 25.11 gives a newly shown on-demand layer surface the keyboard focus (if it does not, the balloon asks for exclusive focus, and then only Escape, the button and the key close it); that the window follows the FeralOS theme without further setup; the look itself. These are the first checks of step 10.

Cost of the toolkit, measured here at 8 build jobs: first debug build 52 s (5 min 37 s of processor time), release build 1 min 42 s (12 min), release binary 42 MB, 30 MB stripped. The core workspace does not build it.

## 4. The protocol, version 1

Transport: a stream socket file. One message is one JSON object on one line ended by a line feed, at most 1 MiB. A front end sends requests; the service sends events. The types are `assistant_proto::{Request, Event, Screen, Block, Input}`.

The key is not part of this protocol. A running button or window listens on a toggle socket of its own in the same folder (`overlay.sock`, `window.sock`); `assistant-window --toggle` writes the one line `toggle` there, and becomes that window itself when nobody listens (`assistant_proto::toggle`).

### Requests

| `type` | Fields | Meaning | Answer |
|---|---|---|---|
| `hello` | `protocol` (number), `client`: `terminal`, `window`, `balloon`, `control` | First message of every connection | `welcome`, or `error` `protocol` and the connection is closed |
| `open` | `conversation` (text; `main` by default) | Attach to a conversation; it is made when new | For an existing one: one `screen` with every block so far, its `seq` and its `input`. For a new one: its first `screen`. While the model servers start: nothing until they are ready |
| `say` | `conversation`, `reply_to` (the `seq` it answers), `text` | A line of the person: a message, a number of a choice, the typed word, a hidden value | `screen` events, or `error` `stale`, `busy`, `not_open` |
| `cancel` | `conversation`, `reply_to` | Give no value at a hidden prompt, or drop the question | `screen`, or the same errors |
| `size` | `conversation`, `lines`, `columns` | Room for one page of a result | none |
| `status` | none | | `status` |
| `stop` | none | Stop the service | `bye` `stopped` to everyone, then the connections close |

### Events

| `type` | Fields | Meaning |
|---|---|---|
| `welcome` | `protocol`, `ready` | `ready`: both model servers answered their health check. When it is false, the `progress` line last sent for each server follows at once, and the `error` `server_down` for a server that stays down |
| `progress` | `text`, `ready` | A model server changed state; `ready` true once all are ready |
| `screen` | `conversation`, `seq`, `blocks`, `input` | Blocks to add below what was shown, and what the conversation waits for now. `seq` grows by one with every screen |
| `notice` | `conversation`, `text` or null | The one waiting line ("Thinking…"); null removes it |
| `status` | `servers` (each: `name`, `state`, `model`, `pid`, `memory_kib`), `clients`, `conversations`, `idle_stop_seconds`, `debug` | `state`: `starting`, `ready`, `restarting`, `failed`, `stopped`; `debug`: the file of the debug record, `off`, or `not written (why)` |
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
7. The model servers listen on socket files in the service's folder (mode 0700) and ask for a key (mode 0600 file beside the sockets): no other user of the machine can reach them, and a program of the same user needs the key file. What reaches a model is already redacted by the dialogue, and no result of ursine ever goes to a model.
8. Nothing about how ursine checks a password is written or changed here; the service only carries the value to the existing login.

## 6. Acceptance scenarios

Each is an executable test. "Built" names the test that passes today with the stand-in engine; the others name the step that adds them. No scenario waits on time: each waits for a message, a line, or a count the service reports.

| Scenario | The test asserts | State |
|---|---|---|
| One command from nothing to a first answer | In a container of the bench image with the real model files: no service runs; `assistant` (script of two lines on its input) prints two progress lines, then the opening screen, then the answer to the first line; `assistant status` lists both servers `ready` | Built: `tests/acceptance/launch.sh` (step 5); the same flow without model servers is built: `crates/assistant/tests/launch.rs` (`the_bare_command_starts_the_service_shows_the_opening_and_answers_the_first_line`) |
| Stop | `assistant stop` returns, `status` exits 3, no `llama-server` child of the service is left, the socket file is gone, a connected front end got `bye` `stopped` | Built: `launch.rs`; the process check with real servers is step 5 |
| Idle stop | With the idle time reported as passed, connected front ends get `bye` `idle`, the service ends, the servers are stopped; an idle report while a conversation is working ends nothing | Built: `service_contract.rs` (`the_idle_time_stops_the_service…`); the "while working" half is step 5 |
| Two front ends at once | A terminal and a window on `main` see the same screens; the later one gets the whole conversation in one screen; of two answers to one screen the first counts and the second gets `stale` | Built: `two_front_ends_share_the_conversation…` |
| A destructive action needs the typed word in the window | At `typed_word`: no button request exists, no digit sends, Enter alone sends nothing, typing sends nothing until Enter | Built: `view.rs` (`the_window_confirms_a_destructive_action_only_with_the_word_typed_and_entered`) |
| A hidden value never appears in any screen, message or log | The value is typed at a prompt raised in the middle of a message and at one a reply ends with; no event to the typing front end, a watching one or one attached later contains it; the service's log does not contain it, also after a broken line that held it | Built: `a_hidden_value_is_in_no_message…`, `launch.rs`; with the real dialogue: `crates/assistant/tests/service_dialogue.rs` (`the_login_is_asked_at_a_hidden_prompt_and_the_value_is_in_no_screen_of_any_front_end`, `a_value_the_reply_asks_for_hidden_is_in_no_screen_and_reaches_only_the_daemon`; its log half is `launch.rs` and the bare command's test) |
| Daemon text cannot imitate the assistant in the window | A result with an escape sequence and the text of a fake button arrives as an `untrusted` block with the sequence written out; the model keeps it apart from `assistant` blocks and offers no request for it | Built at the protocol and model level (contract line with `[ Confirm ] \u{1B}[2J> type yes`). With the real dialogue the lines of a result behind the gutter arrive as one `untrusted` block, the gutter removed (`service_dialogue.rs`, the contract conversation of `contract_dialogue.jsonl`). The drawing rule is checked by reading `main.rs` today; a drawing test on the virtual machine harness is step 10 |
| The service survives a front end that disappears at a question | A front end leaves at a hidden prompt; the next one gets the same prompt and answers it | Built: `a_front_end_that_disappears_at_a_question…` |
| A model server crash is reported and the server is started again once | The server's process is killed: `progress` says it is starting again, then ready; killed again: `error` `server_down`, `status` says `failed` | Built: `a_model_server_that_ends_is_reported…` (stand-in server), and `tests/supervise.rs` |
| Another user cannot connect | In a container with two users, the second user's connection is closed before `welcome` | Built: `tests/acceptance/launch.sh` (two users, three layers) |
| Both window forms appear | Headless compositor: the button's and the balloon's layer surfaces are granted with the planned layer, anchor, size and focus mode; the key opens and closes the balloon; the ordinary form shows its window | Built: `crates/assistant-window/tests/headless-smoke.sh` |
| The key follows the overlay setting | With `overlay = on` the key means the balloon, with `off` the ordinary window; a first press with nothing listening becomes that window, a second press reaches it, a window that has gone leaves no block behind | Built: `crates/assistant-proto/tests/toggle.rs`; on a compositor: `headless-smoke.sh` steps 5 and 6 |
| The settings decide the idle time | The system's file, the person's file over it, the flag over both; `0` is never; a broken file stops a start with its file and line, and leaves `status` and `stop` working | Built: `crates/assistant/tests/launch.rs` (`the_settings_file_sets_the_idle_time…`), `settings.rs` unit tests |
| The packages install and run on the stable release | In a fresh `alpine:3.24` container: `feralos-assistant` installs with `llama.cpp` from the local repository and `ursine` from the FeralOS repository; `assistant start`, `status`, `stop` with the real model files; the window links and stops only at the missing display | Built and run by hand: section 11 (scripts in the work folder named there) |

## 7. Order of work

Steps 1 to 9, 11 and 12 are done, and so are the owner's decisions 1, 2 and 5 (section 9). Each later step ends with its tests green and the scenarios above run again. What comes next: 10.

1. **Done.** The protocol crate, the contract conversation, the front end's model.
2. **Done.** The model server supervisor; the model flags in `data/model-servers/`, read by the bench scripts too.
3. **Done.** The service with the stand-in engine; `assistant start`, `stop`, `status`.
4. **Done.** `assistant-window`: the ordinary window, the floating button with its balloon, the key, against the stand-in engine.
5. **Done (2026-11-27, branch `fa-launch-models`).** Acceptance with the real servers. `tests/acceptance/launch.sh`: a container of the stable release with the packages of section 11, the real model files, two users. Covers the first scenario in full once step 7 exists, the peer check, and that no `llama-server` outlives a killed service (see step 9). Section 11 already ran `start`, `status` and `stop` this way by hand; the script makes it a test.

   **Done (2026-11-27, branch `fa-launch-models`).** `tests/acceptance/launch.sh` rebuilds both packages from the committed HEAD in the build image `fa-launch-builder:3.24` (made from the kit's `Dockerfile`, kept, the script reuses it; 6 jobs, the kit's throwaway key), then runs the checks as root in a fresh `alpine:3.24` container `fa-launch-accept` (removed at the end) with the real model files mounted read-only and two users, `ada` and `bob`. `FA_SKIP_BUILD=1` runs the checks on the packages already built. The work folder is `~/Backups/claude-jobs/feralos-assistant/launch-accept/`. This machine's podman has no cgroup delegation (`--cpus` fails), so the work is pinned with `taskset` to the processors in `FA_CPUS` (default 12-17). Output of the run of 2026-11-27 (build 8 min, checks about 2 min; the language model's answer is the real one):

   ```
   PASS the packages install: our llama-server, version 1.0.0
   PASS assistant models check accepts the real files (exit 0: All 2 model files are there and right. )
   PASS nothing runs at first (status exits 3)
   PASS the bare command exits 0
   PASS progress: the embedding model, then the language model, ready
   PASS the opening screen follows the progress lines
   PASS the first line gets the real model's answer: an action found, so ursine's password is asked
   PASS the line with no action gets the answer that says so
   PASS status: both servers ready
   PASS one pair of servers runs
   PASS the folder is 0700, the sockets and the key are the user's alone
   PASS no process listens on a network port
   PASS the chat server refuses a request without the key (got 401), answers with it (got 200), health is public (got 200)
   PASS the chat server refuses a wrong key (got 401)
   PASS the embedding server refuses a request without the key (got 401), answers with it (got 200), health is public (got 200)
   PASS the embedding server refuses a wrong key (got 401)
   PASS bob: status on ada's socket does not reach it (exit 2)
   PASS bob cannot read ada's key
   PASS bob cannot list ada's folder
   PASS bob cannot reach a model socket
   PASS folder opened to bob: he lists it but cannot read the key
   PASS folder opened: the service socket still refuses bob (exit 2)
   PASS folder opened: the model sockets still refuse bob
   PASS even with the socket file open to everyone, the service closes bob's connection (exit 2)
   PASS ada still reaches her service
   PASS found the service process (44) with its servers (50 48)
   PASS after the kill signal the servers are left running (the failure the check guards against)
   PASS start again exits 0 (The assistant is running.)
   PASS one pair runs, not two (2 servers)
   PASS none of the old servers is left
   PASS status: both ready after the restart
   PASS stop exits 0 (The assistant is stopped.)
   PASS status exits 3 after stop
   PASS no llama-server is left
   PASS the service socket file is gone
   PASS the service folder holds only the lock file after stop (service.lock )
   ALL CHECKS PASSED
   ```

   What the run showed:
   - The bare command printed the two progress lines, the opening, then for "how much disk space is free" the question for ursine's password (reachable only when the real language model proposed an action and the real embedding model ranked it; ursine itself is not in the container, so the login then fails, which the output shows), and for "hello" the answer "ursine has no action for that".
   - The peer check holds at three layers: the folder (mode 0700) keeps bob out; with the folder opened to him, the model sockets (mode 0600) and the key still refuse him; with the service socket opened to everyone, the service closes his connection (the check of the connecting user) and `status` does not reach it.
   - Killed with the kill signal, the service leaves its two servers running (checked); the next `assistant start` ends both ("ended server 50 that a service killed earlier left running") and starts one pair.
   - **Found: a stop leaves files behind.** After `assistant stop` the service folder still holds `chat.sock`, `embedding.sock` (llama-server does not remove them), `model.key` and `service.lock`. The scenario "the socket file is gone" is about `service.sock`, which is gone, so the check passes and the script prints the rest as a note. The key is new at each start and the folder is mode 0700, so this leaves no way in, but the key of a stopped service stays on disk until the next start. Left for a later change: remove the two socket files and the key in `Service::end` (`serve.rs`) after the servers are stopped. **Fixed (branch `fa-launch-fixes`, commit `Remove the servers' socket files...`):** the end of the service (`Service::end` in `serve.rs`) removes each server's socket file, its process record and `model.key` after the servers have stopped; test `a_stopped_service_leaves_no_socket_file_key_or_process_record_of_its_servers` in `closed_servers.rs` (before: `chat.sock` and `model.key` stayed). The script's note is now a check. Run again on the fixed HEAD with `FA_CPUS=18-23` (the first try failed in `cargo fetch` with "Terminated" after 39 seconds, cause unknown, and the second try passed): every check passes, including "the service folder holds only the lock file after stop (service.lock )".
   - **Recipe.** `packaging/feralos-assistant/APKBUILD` needs no `build-base`: `cargo` pulls in `gcc` and `musl-dev` (`rust` depends on both), and `ring` 0.17 compiled in a clean `alpine:3.24` container with only `cargo` and `git` installed (12.8 s). The build image has `alpine-sdk`, which would hide a missing compiler, so that clean-container build is the proof. What did change: `_ursine` named the commit of v0.49.0 (`bc7f8ce`), not the submodule's present commit (`f0d02fe`), so the recipe built an older ursine than the code is tested with; it names `f0d02fe` now, and the two checksums are those `abuild checksum` wrote for archives of this build (the main archive's changes with every commit, as its comment says).
6. **Done (2026-11-25, branch `fa-serve-dialogue`).** The real conversation behind the service. When `chat.rs`, `dialogue.rs`, `socket.rs` and `model.rs` have stopped moving (other branches edit them now): a new file `crates/assistant/src/engine.rs` with `DialogueEngine`, an `impl assistant_service::serve::Engine`, made from the body of `chat::chat` after the reading of its options (from `login_name()` to the end of the loop). The engine is made inside the conversation's own thread by the factory (`serve::Factory` is `Send`; the dialogue, with its `Rc`, never leaves that thread). Exactly, against the code of 2026-11-24:
   - The factory: `launch::run_command(args, engine)` takes a function from the two endpoints, `http://127.0.0.1:<port>` of the language model and of the embedding model (the ports `launch.rs` picks with `free_port()` for each `llama_server(...)`), to a `serve::Factory`. The hook in `cli.rs:109` passes `DialogueEngine::factory` in place of `FakeEngine::factory()`. With `--no-model-servers` the stand-in stays.
   - Login: `Session::new(socket, &user, ask_password)` gets a function that calls `host.hidden(&format!("Password of {user} for ursine:"))` in place of `prompt(...)` and `read_line(true)`. `password_from_stdin` has no meaning in the service and goes.
   - Waiting lines: `Notice` (`chat.rs:39`) gets a second output beside the terminal: `during(text, call)` calls `host.notice(Some(text))` when the call is late and `host.notice(None)` after it, in place of writing the text and `ERASE_LINE`. `Session::set_awaiting` and the two `Awaited` wrappers stay as they are and take that `Notice`. `Notice` and `Awaited` move from `chat.rs` to `engine.rs`, or become `pub(crate)`; nothing else in `chat.rs` changes.
   - `Engine::message(text, now)`: `session.borrow_mut().new_turn(now)`, then `d.message(text, now)`, then the `Reply` becomes a `Turn`: the lines of `Reply.text` behind `sanitize::GUTTER` become one `untrusted` block (gutter removed), the other lines `assistant` blocks; a `login_error()` not already in the text becomes one more `untrusted` block (today's `frame` and `contains` test); `Reply.typed` gives input `typed_word`; a reply whose tag is `Tag::Choose` gives `choice` with one rendered sentence for each of `Reply.options`; `cli::asks_secret(cat, &r)` gives `hidden`; everything else `line`.
   - `Engine::cancel(now)` at a hidden prompt is `d.message("", now)`, what an empty line at a hidden prompt is in `chat.rs` today; at any other input it gives the same input back with no block.
   - `Engine::opening` is the first screen `assistant chat` shows today; `Engine::shown` is `Dialogue::shown_request`; `Engine::set_screen` is `Dialogue::set_screen` (the front end's `size` request replaces `terminal_screen()`).
   - `chat::login_name` becomes `pub(crate)`; `MODEL_TIMEOUT_SECS` is shared, not copied.
   - `unconf.rs` lists `engine.rs` (the hash test `the_program_hash_covers_every_source_file` asks for it); this is right, since the file shapes what the person sees.
   - Tests: the contract conversation recorded again against the real dialogue with the recorded model answers `assistant ask` already uses; the hidden value scenario against the real login path with a stand-in daemon socket; `cancel` at a hidden prompt.
   - Later, in `result.rs`: results as `table` blocks in place of text tables behind the gutter.
7. **Done (2026-11-25, branch `fa-serve-dialogue`).** The bare `assistant`. With no command, `assistant` connects to the service, starting it when none runs (`connect_or_start`, built), prints one progress line per model server, then drives `view::Front` with lines of the terminal, in a new `crates/assistant-service/src/terminal.rs`. The hidden read with echo off moves from `chat.rs` (`read_line(true)`, `quiet_terminal`) into a small module both use. The `size` request is sent from the terminal's size before each message. `assistant chat` stays as the direct form the measurements and tests use. Test: the first scenario, without model servers in `crates/assistant/tests/launch.rs` and with them in step 5.
   What differs from the plan of steps 6 and 7, and why:
   - **The factory.** `launch::run_command(args, engines)` takes `&dyn Fn(&str, &str) -> Factory` (`launch::Engines`), not a factory: the ports exist only inside `serve`, after `free_port()`. The choice of the stand-in with `--no-model-servers` is made there too (`FakeEngine::factory()`), so `cli.rs` only passes `DialogueEngine::factory`.
   - **The waiting line.** `Host` is not `Sync` (it holds the receiving end of the conversation), and `Notice::during` calls its output from a second thread. So `Host::notifier()` gives a `Notifier` (the conversation's name and the sending end of the queue), which is `Send` and `Sync`; `Notice` has a closure `show` for its output (the terminal's write and erase, or `Notice::on_host(notifier)`). `Notice`, `Awaited`, `login_name`, `local_zone` and `MODEL_TIMEOUT_SECS` became `pub(crate)` in `chat.rs` and were not moved, as the plan allowed.
   - **The shared hidden read.** It is `crates/assistant-service/src/tty.rs` (`read_line`, `take_line`, the terminal size), which `chat.rs` and `terminal.rs` both use; the crate `assistant-service` now depends on `termios`, and the crate `assistant` no longer does. The two tests of `chat.rs` that covered it moved with the code. `assistant-proto` is a dependency of `assistant` now, not only for its tests.
   - **The opening.** `DialogueEngine::opening` has no text: `assistant chat` shows only its prompt before the first line, and the language file (`data/`, edited by others at the time) has no greeting. A window shows an empty conversation until the first line; a greeting is a language-file key for step 10.
   - **A choice.** The options are the numbered lines of the reply's text, as the person is shown them (they carry "from line N" in a multi-line request); only when those do not match `Reply.options` is each option rendered with `render_shown`. The numbered lines and the rule line are then left out of the text blocks, so the options are not shown twice. The terminal prints the options numbered; a window draws the buttons.
   - **`DialogueEngine::with`.** The parts of an engine (the daemon's socket, the user, a proposer and a ranker, the wrapper of the exchanges) can be given, which is how the tests use a stand-in daemon and recorded model answers; `factory` fixes them to `/run/ursine.sock`, the login of the process and the two model servers. The service therefore has no way yet to name another daemon socket (`--socket` of `assistant chat` has no counterpart).
   - **The tests.** The stand-ins of `tests/chat.rs` (ursine's daemon, the two model servers) moved to `crates/assistant/tests/standin/` so `tests/service_dialogue.rs` uses them. The contract conversation recorded again is `crates/assistant/tests/contract_dialogue.jsonl` (`FA_RECORD=1` records it again); the model's answers are the stand-in's per-module answers, which is what `--proposals` and `--rankings` give `assistant ask`. The hidden value scenario runs in the test process with a stand-in daemon, so the service's log is checked by `launch.rs` (with the stand-in engine) and not for the real engine; the real engine's own scenario is in step 5.
   - **The bare command.** `assistant` with no word, or with only options (`--socket`, `--idle-seconds`, …), is the bare command; any other first word that is no command still prints the usage. `terminal::drive` takes the reading of lines, the size and the output as parts (`Terminal`) so the tests script them. The person's own line is not shown back (the terminal showed it), and the choice's options are printed numbered.
   - **Left from the two steps.** Results as `table` blocks (`result.rs`, "Later" in step 6) stay for after `result.rs` settles. The first scenario with the real model servers, with its progress lines, is step 5. A terminal front end for the waiting line only writes the text and erases it on a real terminal; its look was not checked on a terminal by a person in this pass (the test uses a pipe).
   - **Review fixes (2026-11-25, same branch).** Found by a critic who ran the programs, each with a test that failed before:
     1. *A front end that greets late.* The service keeps the last progress line of each model server. When `ready` is false at `welcome`, it sends those lines right after `welcome`, and for a server that failed for good the `server_down` error itself. So `assistant` (and `assistant start`) started after a failure exits at once with the message, not at the idle stop. No new field: the protocol is unchanged, the events are the same ones a front end connected earlier got.
     2. *The terminal and errors.* An `error` with code `engine` ends the command with that message and exit status 2 (the conversation was dropped; nothing more comes). An `error` without `reply_to` (a model server went down) is shown but is not the answer to the line just sent, so the terminal stays in step with the screens; only an error that carries `reply_to` answers a request.
     3. *Two starts at once.* The log is opened to append, and a start whose own `serve` finds the lock held waits for the winner's socket (asked again every 5 ms while the lock is held, the one polling in the program, marked as a shortcut) and connects to it.
     4. *A panic in an engine.* It is caught on the conversation's thread; the conversation is dropped and its front ends get an `engine` error. The service's panic hook writes the place of the panic, never its text.
     5. *Cancel at a hidden question of a request* gives the dialogue its own cancel word (the template `word_cancel`), so no value is sent and the question is dropped in one step (the Wi-Fi passphrase, `set_password`). Cancel at a choice or a typed word still gives the same question back.
     6. *The opening screen* is the template `opening`: what can be asked, and "Say cancel at any question to drop it".
     7. *Long lines of the daemon.* The terminal cuts a line of text of the daemon to its width (the width it last reported with `size`; none for a pipe, which gets lines whole) and writes the gutter before every piece. `assistant chat` does not share this code: it frames each line once and the terminal wraps it, so its continuation lines have no gutter. Left for the step that moves `chat.rs` onto `terminal.rs`.

8. **Done (2026-11-27, branch `fa-launch-models`).** Model files. `assistant models check` and `assistant models fetch` (`crates/assistant-service/src/models.rs`), against `/usr/share/feralos-assistant/models.toml` (`--manifest FILE` names another; `--models DIR` names the folder). A file with another size or hash is refused at the start of the service, which names the file and says "run `assistant models fetch`"; `assistant start` shows that line, taken from the last line of the service's log. Fetch writes `<name>.part` in the models folder, asks `Range: bytes=<kept>-` to resume (a server that ignores the range gives the whole file again; a refused range starts over), checks size and SHA-256 and only then renames; bytes that do not match are thrown away and never resumed; an interrupted download keeps its bytes and says to run the command again. An address that is not `https://` is refused before any request, and a redirect may not leave https (`https_only` of the web client, which now carries rustls with the bundled root certificates). Tests: `crates/assistant-service/tests/models.rs` (a wrong hash, a short file, a missing file, an interrupted download that resumes, a server that ignores the range, a download with the wrong hash, an address that is not https, no address) with a stand-in web server of the test on the loopback; `crates/assistant/tests/launch.rs` (`models check`, and `start` refusing a wrong file with the fix named). Each failed before: the module did not exist. Review fixes (branch `fa-launch-fixes`): a name in `models.toml` must be one plain file name (`../x`, `/x`, `a/b` are refused when the manifest is read); the download body is read through a limit of one byte more than the size and stops with an error, the part file thrown away, when that byte arrives; the part file is opened with `O_NOFOLLOW` and one that is a link or not a plain file is refused; the body has an idle timeout of 60 seconds (the bytes kept stay for the next fetch); a part file that is already the whole size is checked and renamed, not fetched again; a 206 answer whose `Content-Range` does not start at the byte asked starts the file over; and the start of the service hashes a model file only when its size, modification time or inode differ from the record `<name>.checked` in the service's folder (it prints `checking model files` when it hashes; a 1.1 GB file: 1.95 s to hash at every start before, 1.34 s the first start and 16 microseconds after). Tests added, each failing before: an endless body, names that are paths, a part file that is a link, a download gone quiet, a whole part file, a wrong `Content-Range`, the record of the check; the web client's https-only setting, which the library applies at every redirect, is pinned by a unit test, but no test sends a real redirect from an https address to a plain one (that needs a server with a certificate). Second round of fixes: the web client has a timeout for the answer header, for the name lookup and for each read of the body (so a server that accepts and says nothing, or goes quiet mid-body, is stopped after the idle time; the reader thread is gone); the check records `<name>.checked` live in `$XDG_STATE_HOME/feralos-assistant` (mode 0700, `~/.local/state/feralos-assistant` by default), not in the service's folder, because that folder is under `$XDG_RUNTIME_DIR` and is cleared at logout; and the check runs after the service has made its folder and taken its lock, so a second start learns that a service runs before it hashes anything and the first start writes its record once. A start that fails the check removes the socket file it made. Tests added: a silent server, a refused range (416), a hash that is not 64 hex digits, a part file larger than the file, an answer of 404, 500 or 206 without a range, a part path that is a folder; the test folders now remove themselves when a test fails.
   What differs from the plan, and why:
   - **No address yet** (until 2026-12-08, section 12). `packaging/models.toml` had no `url` field (where the files live was the owner's open decision, section 10). The field is optional in the code (`url = "https://..."` for each file); a file that is missing and has no address gets "models.toml has no address for it, so there is nothing to fetch". Since 2026-12-08 each file has its pinned Hugging Face address.
   - **Where fetch writes.** `--models DIR`, else the system's folder when the process runs as the administrator (the installer, decision 3), else the user's folder. The service looks in the user's folder first, then the system's, as before.
   - **Which files the start checks.** The two default names (`chat.gguf`, `embedding.gguf`), found in the folders, against the manifest. A file that the settings name (`chat_model`, `embedding_model`) is the person's own and is not checked. A machine without `/usr/share/feralos-assistant/models.toml` and without `--manifest` (a build folder, the tests) checks nothing; a named manifest that is missing is an error.
   - **Cost.** The hash of the 1.1 GB file is read at each start: 0.9 s here with the file in the page cache (measured on a zero-filled file of the same size, debug build). Not measured with the real file or a cold cache; if it matters, a record of the size and modification time of a file already checked would remove it.
   - **Why `start` says more.** The reason a service did not start used to be only in its log; `assistant start` now prints the last line of the log after "the service did not start:".
9. **Done (2026-11-27, branch `fa-launch-models`).** Closing the model servers. llama-server 1.0.0 accepts `--host <path>.sock` (`tools/server/server-http.cpp`: a host ending in `.sock` binds an `AF_UNIX` socket and reports `listening on unix://<path>`, so the ready marker is unchanged) and `--api-key-file` (`common/arg.cpp`; `/health` is a public address, every other needs the key), so the socket files are used and loopback ports are gone (`free_port` is deleted). The service's folder (mode 0700) holds `chat.sock`, `embedding.sock` and `model.key` (mode 0600, 32 random bytes in hex, new at each start). The model client reaches a server by an address `unix:///path/chat.sock` (`assistant_service::unix`, a small client of its own: the web client of the program cannot connect to a socket file without an unstable plug-in interface). `model.rs` has `Link`, which sends an `http://` address to the web client and a `unix://` address to the socket client, with the key read from `model.key` beside the socket; so `engine.rs` and the factory did not change. A server that outlives a killed service: each server's process number is written to `<socket>.pid` after it starts and removed after it ends; `serve::run`, once it holds the lock and before it starts any server, calls `supervise::reap_leftovers`, which signals a recorded process only when `/proc/<number>/cmdline` holds `--host <that socket>` (read again after a handle to the process is held, so a reused number cannot be hit) and waits for it to end; any other process is left alone and named in the log. A stale socket file is removed before each start of a server (llama.cpp does not remove it). Tests: `crates/assistant-service/tests/closed_servers.rs` (the flags; the client over a socket file with a right, a wrong and no key, with a chunked answer; a leftover ended, a process with another command line left alone, records of nothing dropped; the service killed with the kill signal and started again: one pair runs and the old pair is gone), `crates/assistant/tests/closed_models.rs` (`HttpRanker` over a socket file and a key), and in `crates/assistant/tests/launch.rs` the flags and the key file's mode through the real program. Each failed before: the code did not exist; and the kill test fails (four servers, not two) when the reaping is switched off. Review fixes (branch `fa-launch-fixes`): `unix::request` takes one deadline at its start (`limit` is the time the whole request may take, as it is for the web client) and cuts a header that passes 64 KiB without its blank line, so a server sending a line at a time cannot hold it; `model.key` and the `.pid` records are made by `unix::write_private`, which removes what was there and creates the file new with `O_NOFOLLOW` and mode 0600, so the mode holds for a file that existed with 0644 and a link is replaced, not followed. Tests in `closed_servers.rs`, each failing before. Second round of fixes: `unix::request` fails on an answer cut before its `Content-Length`, on a chunked answer that does not end properly, and on one that reaches the 64 MiB limit before its end (it no longer returns the cut part as a result); the write of the request is bounded by the same deadline as a whole; `write_private` writes `<path>.new` (new, no link followed, mode 0600) and renames it, so a crash leaves no cut `.pid` or `model.key`; `reap_leftovers` waits at most 30 seconds for a killed leftover and says that the process is still alive. Tests: a cut answer, a too long answer, bad and unfinished chunks, a status of 500 through `post_json`, a slow reader of a large body, the `.new` file.
   What differs from the plan, and why:
   - **Ending a leftover.** The kill signal at once, as `Supervised::stop` does, no polite one first.
   - **A shortcut kept.** The record is written after the server starts, so a service killed in that moment leaves one server nobody knows (marked `shortcut:` in `supervise.rs`).
   - **Not proven here.** A real llama-server on a socket file with the key (none is installed on this machine; the proof is the source of the shipped version, 1.0.0). That is step 5, in the container.
   - **The measured lists.** `model.rs` is one of the files whose text is part of the program hash (`unconf.rs`), so the hash changed with this step, as it does with every edit of the dialogue's files.
   - **Third review of steps 8 and 9 (2026-11-28, same branch).** Each fix has a test that fails without it:
     - A download that sends a byte now and then is never quiet, so the quiet limit never stopped it: `Limits` in `models.rs` adds a minimum pace over a window (16 KiB a second over 60 seconds), and the interrupted download resumes at the next fetch. Test: `a_server_that_sends_a_byte_now_and_then_is_stopped_for_being_too_slow` (`tests/models.rs`).
     - A record of a checked model file that another user could have written proved nothing: it is believed only when it is a plain file of this user that others cannot write, and the state folder is made private (mode 0700, refused when it belongs to another user; without it no record is trusted and the hash is made each time). Tests: `a_check_record_that_others_could_have_written_is_not_believed` (`tests/models.rs`), `a_folder_of_the_state_is_tightened_to_this_user_and_a_folder_of_another_is_refused` (`tests/closed_servers.rs`).
     - A model server whose queue of waiting connections is full made a blocking connect wait for ever: the connect does not block and gives up at the deadline of the request. Test: `a_connect_to_a_listener_whose_queue_is_full_ends_at_the_deadline`.
     - An answer header that could make a cut answer look whole (a repeated, signed or empty length, a length together with chunks, a line that is no name and value, `chunked` only inside another header's value) is refused; `chunked` counts only as the last transfer coding. Test: `a_header_that_could_hide_a_cut_answer_is_refused`.
     - A process number reused between the check of a leftover server's command line and the signal: the command line is read again once a handle to the process is held. Test: `a_process_whose_command_line_changes_after_the_handle_is_held_is_not_signalled` (`reap_with` takes the way the command line is read).
     - A service that could not write the key left its socket file behind. Test: `a_service_that_cannot_write_the_key_does_not_start_and_leaves_no_socket_file` (`crates/assistant/tests/launch.rs`).
     - A second start during the check of the model files must hear that a service runs, and hash nothing. Test: `a_second_start_during_the_check_of_the_model_files_hears_that_a_service_runs_and_hashes_nothing`; and the bare command says at once that a model server stays down even when it failed before it came: `the_bare_command_says_at_once_that_a_model_server_stays_down_even_when_it_failed_before_it_came`.
     - Tests that raced, made to wait on the condition: a stand-in server is used only once its command line names its socket (the kernel shows the test's own until the program starts), and a shell's forked `sleep`, which still shows its parent's command line, is not counted as a second server. Stand-ins end when their parent does, so no test leaves a process behind.

10. **The window on FeralOS.** On the virtual machine harness: keyboard focus of the balloon under niri 25.11, the theme, the look of the button and the balloon in each corner; wake after an idle stop without reopening; progress while the service starts; reading names for a screen reader; pages of long results. One drawing test for the untrusted block.
11. **Done (2026-12-08, section 12).** The recipes `packaging/llama.cpp/APKBUILD` and `packaging/feralos-assistant/APKBUILD`, built and installed on the stable release (section 11), sent to feralos-aports under `src/`. Left: the proposals of section 8 for the FeralOS installer (the niri `include` line and running `assistant models fetch`).
12. **Done.** The settings file (`assistant_proto::settings`; the defaults in `packaging/settings.conf`).

## 8. FeralOS integration

In `packaging/`: the recipes `llama.cpp/APKBUILD` and `feralos-assistant/APKBUILD` (built and installed, section 11), `org.feralos.Assistant.desktop` (validated with `desktop-file-validate`; it names the icon `feralos-logo` and has a second action "Quick window", which runs the key's command), `niri-assistant.kdl` (the key and the start of the button with the session; validated with `niri validate`, alone and through an `include` line), `settings.conf` (every default, commented), `models.toml`.

The package depends on `llama.cpp` and `ursine`. It ships no dinit service and no model file.

### Proposals for the FeralOS maintainer

FeralOS is not ours to edit. These are the exact changes, for `src/chrootPhase/desktops/niri_wayle.go`, when the package `feralos-assistant` is selected for installation.

1. **The key.** One line at the end of the generated `~/.config/niri/config.kdl`, after the binds block:

   ```kdl
   include "/usr/share/feralos-assistant/niri.kdl"
   ```

   The file must exist when niri reads the line (niri 25.11 treats a missing include as an error), so the line is written only with the package. People who installed before add the line themselves; the package's recipe names it and never edits their file. The line brings both the key and the floating button (its `spawn-at-startup`).

2. **The panel stays as it is.** The FeralOS logo in the panel keeps opening the launcher (the owner's decision 1); the assistant's own logo button is the way in by pointer.

3. **The two packages.** `packaging/llama.cpp/APKBUILD` as `feralos-aports/src/llama.cpp/APKBUILD` and `packaging/feralos-assistant/APKBUILD` as `src/feralos-assistant/APKBUILD`, with the extra files of the second recipe taken from the assistant's source archive (they are in it already).

4. **The installer.** When `feralos-assistant` is selected: run `assistant models fetch` once as root after the packages are installed (decision 3), so the first start needs no network.

## 9. The owner's decisions (2026-11-24)

The five open questions of the first version of this plan, as the owner answered them, and where each answer is built.

1. **The floating form.** A small, always present button with the FeralOS logo in a corner of the screen; a click opens the conversation as a comic speech balloon attached to it; `Mod+A` toggles it. It never speaks unprompted and has no idle animation; it shows that it is working, and a small mark when an answer arrived while it was closed. The overlay is a setting: with it off, `Mod+A` opens the ordinary conversation window instead (one binding, one command that reads the setting). The panel's logo stays the launcher. Built: `assistant-window --button` and `--toggle`, `view::Front`, `settings`, `toggle`; tests named in section 6.
2. **The service outlives its front ends** and stops after a configurable idle time, 600 seconds by default, 0 meaning never. Built: `idle_seconds` in the settings, `--idle-seconds` over it; tests in `launch.rs` and `service_contract.rs`.
3. **The model file** is fetched by `assistant models fetch`, checked against a hash shipped in the package, and run by the installer. The owner asked "hosted where?": section 10 answers it. Step 8 builds the command.
4. **llama.cpp** is packaged in the FeralOS packaging repository beside a `feralos-assistant` package. Built: section 11.
5. **The prompt cache cap** is 256 MiB, measured in section 1 ("The prompt cache"). Built: `data/model-servers/chat.args` and the settings default.

## 10. Licences of the model files, and where to host them

Read on 2026-11-24 from Hugging Face (model cards, the repositories' file lists through `https://huggingface.co/api/models/<name>/tree/main`, and the licence tags the Hub reports for each model) and from the licence texts themselves.

### What each licence is

| File in the product | Comes from | Licence | Source |
|---|---|---|---|
| `chat.gguf` = `Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf` (our fine-tune: a low-rank adapter trained here, merged, quantized to `Q4_K_M`) | `MadeAgents/Hammer2.1-1.5b` | **Creative Commons Attribution-NonCommercial 4.0 International** (CC BY-NC 4.0) | The model card's metadata, `license: cc-by-nc-4.0` (`https://huggingface.co/MadeAgents/Hammer2.1-1.5b/raw/main/README.md`, line 2), and the Hub's tag `license:cc-by-nc-4.0`. The repository has no licence file and no copyright notice of its own. The card names no other terms |
| Hammer's own base | `Qwen/Qwen2.5-Coder-1.5B-Instruct` (the Hub's tag `base_model:finetune:`), itself from `Qwen/Qwen2.5-Coder-1.5B`. `docs/designs/training.md` calls Hammer "a fine-tune of Qwen2.5-1.5B"; the Hub says the Coder model | Apache License 2.0 | Card `license: apache-2.0` and the file `LICENSE` in the repository; no `NOTICE` file |
| (for completeness) `Qwen/Qwen2.5-1.5B` and `-Instruct` | | Apache License 2.0 | Their cards and `LICENSE` files |
| Hammer's training data | `Salesforce/xlam-function-calling-60k` (gated: one accepts terms to download), `MadeAgents/xlam-irrelevance-7.5k` | CC BY 4.0, both | The Hub's dataset tags |
| `embedding.gguf` = `granite-embedding-30m-english-Q8_0.gguf` | `ibm-granite/granite-embedding-30m-english` | Apache License 2.0 | Card metadata `license: apache-2.0` and "License: Apache 2.0" in its text (lines 4 and 26); the card says its training data has "permissive, enterprise-friendly" licences and leaves out MS-MARCO for its non-commercial licence (line 248). No licence or `NOTICE` file in the repository |

### What each allows for a fine-tuned file shipped with a Linux distribution

- **Apache 2.0** (Qwen bases, granite embedding): copying, changing and distributing, also commercially, also as part of a sold product. Conditions (section 4 of the licence): give recipients a copy of the licence; say that the files were changed; keep the copyright and attribution notices; carry a `NOTICE` file's text if the work has one (these have none). For the embedding file: ship the Apache 2.0 text and a line naming IBM's `granite-embedding-30m-english` and that we converted it to GGUF `Q8_0`.
- **CC BY-NC 4.0** (Hammer 2.1, and so our fine-tune of it): section 2(a)(1) grants the right to "reproduce and Share the Licensed Material, in whole or in part, for NonCommercial purposes only" and to "produce, reproduce, and Share Adapted Material for NonCommercial purposes only". Section 1 defines NonCommercial as "not primarily intended for or directed towards commercial advantage or monetary compensation". Our fine-tuned file is Adapted Material. Whoever shares it (section 3(a)) must keep the creator's name (MadeAgents), any copyright notice supplied (none is), a notice that refers to the licence and one to its disclaimer of warranties, a link to the original "to the extent reasonably practicable", say that it was modified, and name the licence with its text or link. Our own adapter cannot lift the restriction: the merged file stays non-commercial whatever licence we give our part (section 3(a)(4)). Legal code: `https://creativecommons.org/licenses/by-nc/4.0/legalcode.en`.

### What that means for FeralOS

- FeralOS itself, given away at no charge, could hand the file out under the licence's terms; the restriction travels with every copy. Anyone who sells machines with FeralOS installed, offers paid support or installation, or runs it in a business where the copy serves commercial advantage, may not copy or share that file. Running it in a company is the grey zone the licence leaves to courts; the safe reading is "not allowed".
- A non-commercial licence is not a free or open source licence: the Open Source Definition, clause 6 ("No Discrimination Against Fields of Endeavor ... it may not restrict the program from being used in a business", `https://opensource.org/osd`). A distribution that otherwise ships only free software would carry one model it cannot call free.
- So the current language model cannot be a default part of FeralOS without the owner accepting that, or one of these:
  1. **Ask MadeAgents** for other terms for this use. Their other releases differ: `MadeAgents/Hammer2.0-1.5b`, the same size on the same base (`Qwen2.5-Coder-1.5B-Instruct`), is **CC BY 4.0**, which allows commercial use with attribution; `Hammer2.1-0.5b` and `-7b` are CC BY-NC 4.0, `Hammer2.1-3b` "other" (the Hub's tags, 2026-11-24). Hammer 2.0 was not measured here.
  2. **Train the same adapter on a permissively licensed model** this project already measured, and measure it again. The held-out results of `docs/designs/baseline-result.md` (untrained models, 596 cases, Wilson 95 percent intervals), each with the licence the Hub gives its original repository:

     | Model (file measured) | Passes, held-out | Licence |
     |---|---|---|
     | Hammer2.1-1.5b (`IQ4_XS`, 860 MiB), for reference | 383 (64.3%) | CC BY-NC 4.0 |
     | Qwen3-1.7B (`IQ4_XS`, 964 MiB): statistically tied with Hammer (exact McNemar p 0.14) | 371 (62.2%) | Apache 2.0 |
     | granite-4.0-h-1b (`IQ4_XS`, 789 MiB) | 363 (60.9%) | Apache 2.0 |
     | Qwen3.5-2B (`IQ4_XS`, 1119 MiB) | 363 (60.9%) | Apache 2.0 |
     | xLAM-2-1B-fc-r (`Q4_K_M`, 940 MiB) | 361 (60.6%) | CC BY-NC 4.0: the same problem |
     | granite-4.0-1b (`IQ4_XS`, 894 MiB) | 359 (60.2%) | Apache 2.0 |
     | Qwen3-0.6B (`IQ4_XS`, 351 MiB), the light option | 313 (52.5%) | Apache 2.0 |
     | Qwen3.5-0.8B (`Q4_K_M`, 508 MiB) | 303 | Apache 2.0 |
     | functiongemma-270m (`Q4_K_M`) | not in the held-out table | Gemma terms (Google's own terms with a use policy; not an open source licence) |

     The closest permissive replacement by measurement is **Qwen3-1.7B** (Apache 2.0, tied with Hammer before any training). The cheapest one to try is Hammer 2.0 1.5B, if CC BY 4.0 is acceptable: the training recipe of `training/` would apply as is, since base and size are Hammer 2.1's.
- The embedding model has no such problem.

**Decision, 2026-11-26 (owner): the product ships Qwen3-1.7B.** `chat.gguf` is now `Qwen3-1.7B-feralos-r4.Q4_K_M.gguf` (`packaging/models.toml`, 1,107,408,736 bytes, SHA-256 `520563224526b6149d5a2ff288dd95b69e66abfd9874e2f3f4966625416b1c29`): the round-four adapter of `docs/designs/training.md` trained on `Qwen/Qwen3-1.7B` at revision `70d244cc86ccca08cf5af4e1e306ecf908b1ad5e`, merged and quantized to `Q4_K_M`. That revision's card says `license: apache-2.0` (README line 3) and carries the Apache 2.0 text as `LICENSE`, no `NOTICE` file (read 2026-11-26). So both shipped files are Apache 2.0, and the conditions are those of the Apache bullet above: the licence text, a line that the file was changed (fine-tuned, merged, quantized), and the name of the original. On the same engine and sets it matched the trained Hammer within one or two resolutions with the same safety counts (`docs/designs/training.md`, section "Qwen3-1.7B trained on the round four set"). `data/model-servers/chat.args` already turns Qwen3's thinking off (`--chat-template-kwargs {"enable_thinking":false}`). The Hammer rows above stay as the record of why. Not yet measured on the target machine: its answer speed against Hammer's (the live round on the FeralOS guest).

### Where to host the 1.1 GB file

| | (a) A public Hugging Face model repository of the owner | (b) A release file of a public GitHub repository | (c) What FeralOS uses for its installation |
|---|---|---|---|
| What it is | A model repository, files served by Hugging Face's download network; the address can name a commit, `https://huggingface.co/<owner>/<repo>/resolve/<commit>/<file>`, so it never changes under a released package | A file attached to a release. The assistant's repository `gsalucci/feralos-assistant` is private, so it would be a new public repository of the owner that holds only releases of the model files (for example `gsalucci/feralos-assistant-models`), or a release of FeralOS's own public repositories, which belong to the FeralOS maintainer | FeralOS has no installer image of its own: one boots a Linux Mint live image and runs `setup.sh`, which clones `github.com/skea999/feralos` and builds the installer (`/home/moze/Sources/feralos/README.md`, "Getting Started"). Packages come from Alpine's mirrors and from the FeralOS repository on GitHub Pages, `https://skea999.github.io/feralos-aports` (`src/variables/internal_rules.yaml:322`) |
| Size limits | Files up to 200 GB recommended; public storage free within the account's quota (`https://huggingface.co/docs/hub/storage-limits`) | Each file under 2 GiB, no limit on a release's total size or on bandwidth (`https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases`) | GitHub Pages: a whole published site at most 1 GB, a soft bandwidth limit of 100 GB a month, and the 100 MB file limit of the repository behind it (`https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits`). The 1.1 GB chat file alone is over the site limit (the Hammer file it replaced, 940 MB, nearly filled it), and 100 downloads a month would pass the bandwidth limit |
| Licence and attribution | A model card is the place the licence chain lives: its metadata states the licence and `base_model`, which is how CC BY-NC section 3 and Apache section 4 are met for anyone who finds the file | A release note can carry the same text, but nothing ties it to the file's metadata | The packaging repository is ISC code; a model under another licence does not belong in it |
| Fit with `assistant models fetch` | A plain web download, resumable, checked against the SHA-256 in the package | The same | Not possible (size) |

**Recommendation: (a), a public Hugging Face model repository of the owner**, holding the chat file and the embedding file, with a model card that states each file's origin, licence and changes; `models.toml` gets one address per file, pinned to the repository's commit. It is built for exactly this, has no size or bandwidth problem, and carries the licence notices where people look for them. (b) is the fallback and works equally well technically. (c) cannot hold the file. **Nothing is uploaded**: first the owner decides the licence question above, because publishing the Hammer fine-tune publicly is itself sharing Adapted Material, which the licence allows only for non-commercial purposes.

## 11. The two packages, built and installed (2026-11-24)

Built on this machine in `alpine:3.24` (3.24.4, the stable release FeralOS installs from and its packaging repository builds in), 8 build jobs, signed with a throwaway key made for this test, never the project's. Work folder, outside the repository: `/home/moze/Backups/claude-jobs/feralos-assistant/launcher-pkg/` (`Dockerfile` of the build image, `build.sh`, `proof.sh`, their logs, the local repository in `packages/feralos/x86_64/`).

| Package | Recipe | Build time | Package file | Installed | Contents |
|---|---|---|---|---|---|
| `llama.cpp` 989.1.0.0-r0 | `packaging/llama.cpp/APKBUILD`: Alpine edge's recipe cut to the processor build of `llama-server` alone, upstream tag 1.0.0 (commit `a6d1a74`), ggml bundled and linked in, x86-64 with AVX2, FMA, F16C and BMI2 fixed at build time; provides `llama-server` | 2 min 40 s | 6.5 MiB | 15 MiB | `/usr/bin/llama-server`, the licence |
| `feralos-assistant` 0.1.0-r0 | `packaging/feralos-assistant/APKBUILD`: both cargo workspaces, `--locked` and `--frozen`, from a source archive plus ursine's archive at the submodule's commit; depends on `llama.cpp`, `ursine`, `hicolor-icon-theme` | 7 min 3 s | 8.3 MiB | 19 MiB | `/usr/bin/assistant`, `/usr/bin/assistant-window`, the launcher entry (icon `feralos-logo` by name), `/usr/share/feralos-assistant/niri.kdl`, `models.toml` with the two hashes, the empty models folder, `/etc/xdg/feralos-assistant/settings.conf` |

The source archive is `git archive` of the commit that added the short test folders (the code is the same in the final commit); the recipe's checksum of it is the one `abuild checksum` wrote, and becomes the tag archive's sum once the repository has a public tag.

**Proof in a fresh container** (`proof.sh`, `alpine:3.24`, 4 processors, no graphics card, the real model files mounted read-only as `chat.gguf` and `embedding.gguf`): `feralos-assistant` installed from the local repository with `llama.cpp` beside it and `ursine` 0.49.0-r0 from the public FeralOS repository (`https://skea999.github.io/feralos-aports/feralos-aports`, its key from `feralos-keyring`). No library of the three programs is missing (`ldd`). Both mounted files match the SHA-256 that `models.toml` ships. As a user with a runtime folder of their own:

- `assistant status`: "The assistant is not running.", exit status 3.
- `assistant start`: "The embedding model is ready.", "The language model is ready.", "The assistant is running.", exit 0, in **2.4 s and 1.5 s** (two runs, model files in the page cache). The servers run with exactly the flags of `data/model-servers/` plus `--device none` and a loopback port, and `--cache-ram 256` (the form of 2026-11-24; since step 9 they listen on socket files).
- `assistant status`: language model ready, **1107 MiB** of memory; embedding model ready, **63 MiB**; "it stops by itself after 600 seconds without a message".
- The service folder is mode 0700, its socket 0600.
- `assistant-window` and `assistant-window --toggle` load every library and stop at the missing display, in the toolkit's event loop ("neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set"): as far as a container can go. `assistant-window --button` with `overlay = off` ends at once, exit 0.
- `assistant stop`: "The assistant is stopped."; `status` exits 3; no `llama-server` process is left. The service's log holds the start, the four server changes and "ends (Stopped)", nothing typed.
- Alpine's own `llama-server` beside ours: without a `provides` line, `apk add llama-server` installed Alpine's 0.0.9564 package and silently replaced our `/usr/bin/llama-server` with the old build (both packages come from the origin `llama.cpp`, and apk lets packages of one origin overwrite each other's files). With `provides="llama-server=989.1.0.0-r0"` in our recipe, the same command is satisfied by our package and the program stays the measured 1.0.0 (`apk info -W` names `llama.cpp-989.1.0.0-r0`).

The window on a compositor: `crates/assistant-window/tests/headless-smoke.sh` passed on this machine against a headless sway, both settings ("button alone, balloon by the key and closed again, overlay off: the key opens and closes the ordinary window").

Changed by steps 8 and 9 (2026-11-27), not rebuilt as packages here: the program now links rustls (the web client of `assistant models fetch`, https only), whose `ring` library compiles C code, so `makedepends` of `packaging/feralos-assistant/APKBUILD` may need a C compiler (`build-base`) if `cargo` does not bring one; the release build of that recipe is the check. `Cargo.lock` gained rustls, ring, webpki-roots, toml and their dependencies. No new runtime package: the root certificates are bundled in the program, and the models folder and `models.toml` are unchanged.

Step 5 ran the second user and the real servers on these packages (section 7). Not proven here: the packages built by the FeralOS packaging repository's own workflow (they are not in it yet); the window on a real FeralOS desktop (step 10); a second user refused at the socket in the packaged form (step 5).

## 12. Published (2026-12-08)

- **The model files** are on Hugging Face, public, Apache 2.0: `https://huggingface.co/mozempk/feralos-assistant-models`, commit `e4f34a23bad7261f819bf385da8da39e8116f8b2` (model card with each file's origin, changes and licence, and the Apache 2.0 text as `LICENSE`). `packaging/models.toml` names each file at that commit. Both files downloaded from there without a token match the SHA-256 and size of `models.toml`. The embedding file is byte for byte bartowski's conversion (`bartowski/granite-embedding-30m-english-GGUF`, same SHA-256); the card says so.
- **The source** is public: `gsalucci/feralos-assistant` (history checked before: gitleaks over every commit found only the test passwords of `guided_form.rs`, `secret_path.rs` and `free_text_audit.rs`; no value of the owner's secret store occurs in any file version or commit message). The tag `v0.1.0` is the source archive the recipe downloads.
- **The recipes** are in `skea999/feralos-aports` as `src/llama.cpp` and `src/feralos-assistant`: pull request 6 from the fork `gsalucci/feralos-aports`, merged by the maintainer on 2026-12-08 (merge commit `653a047`); its `main` build, deploy and client test passed (run 48176214762). Checked after: in a fresh `alpine:3.24` with only the public FeralOS repository and its key, `apk add feralos-assistant` installed feralos-assistant 0.1.0-r0, llama.cpp 989.1.0.0-r0 and ursine 0.50.0-r0; `assistant models fetch`, `start`, `status` and `stop` worked (`proof-public.log` in the work folder).
- **Proof before the pull request** (work folder `/home/moze/Backups/claude-jobs/feralos-assistant/publish-0.1.0/`, `build.log`, `proof.log`): both recipes built in `alpine:3.24` (llama.cpp 1 min 31 s, feralos-assistant 7 min 42 s; no `build-base` in `makedepends`, abuild adds it); in a fresh `alpine:3.24` with ursine 0.50.0-r0 from the public FeralOS repository, `assistant models fetch` downloaded both files from Hugging Face, `assistant models check` found them right, `assistant start` was ready in 7.2 s (first start, hashing included), `status`, `stop` and the `llama-server` provides line as in section 11.
- **ursine 0.50.0 against the pinned `f0d02fe`:** the same protocol version (7); 0.50.0 adds actions, rewrites the catalogue row of `list_apk_updates` and adds the error code `read_only`, sent only to a read-only login, which the assistant never asks for. The catalogue stays at `f0d02fe` until the templates cover the new actions.
- **Installing on FeralOS:** `doas apk add feralos-assistant`, then `doas assistant models fetch`, then the `include` line of section 8 in `~/.config/niri/config.kdl`.
