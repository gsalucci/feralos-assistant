# Proposal: a smarter assistant that can say what it does and act beyond ursine

Date 2026-11-28. Status: accepted by the owner on 2026-11-28 (answers at the end of section 7). Written from a study of the 2026-11-28 session: four maps (architecture, model, FeralOS desktop, prior art) and three competing designs (recipes, generated commands, planner), kept outside the repository in `~/Backups/claude-jobs/feralos-assistant/harness-next/`. Paths without a leading folder are in `/home/moze/Sources/feralos-assistant`. "Unverified" marks what I did not check myself.

## 1. What the session showed

1. Nothing failed because of the model: every failure was the router, the dialogue code or a missing action (`TRANSCRIPT.md:22-30` in the session folder; model map section 3).
2. "What can you do?", "open vscode" and "is vscode installed" were declined, so the model was never asked (`TRANSCRIPT.md:28`, decline at `crates/assistant/src/dialogue.rs:1853-1854`).
3. The wallpaper request got an unrelated theme reading, then "not settled in two rounds" (`TRANSCRIPT.md:27`): no action anywhere sets a picture, and `theme_apply` takes only `show_minimize` (`data/tools.json:3189-3207`).
4. Failed installs were reported as success, choice lists were not printed, and a file named one step earlier was forgotten (`TRANSCRIPT.md:22-30`); fixes for three of these sit on the branch `fa-dialogue-fixes` (commits `14fc82b`, `9333dc2`, `28c528e`).
5. The assistant is bound by the owner decision of 2026-11-23, "a natural-language interface for ursine and nothing else" (`docs/designs/interaction-contract.md:3-4`), so the wallpaper request cannot be met without a written change to that decision.

## 2. Recommended direction

**Build the recipes design, with grafts from the other two. No free-command lane and no planner model now.**

A recipe is a reviewed, shipped description of one program the assistant runs as you, never as root: a fixed argument list with typed slots, a read-back and an undo. The small model only picks a recipe and fills slots, as it picks an ursine action today.

Grafted in:
- From the planner design: one capability index of ursine actions plus recipes, ranked by the embedding model already running (`dialogue.rs:111-118`); read-only probes that fill only your pick lists; a recipe whose program is missing says so and offers the install.
- From the generated-commands design: its ten-injection suite, and refusing to run when anything needed is missing.

Rejected: the free-command lane. It breaks defences 2 and 3 (`interaction-contract.md:1531-1534`), small models score 0.12 to 0.26 at writing shell commands, and with an allowlist plus grounding it is a recipe with extra steps. Also rejected: the planner model, since a 4 billion parameter model needs about 3 GB against a 3 GiB budget (estimate). Both reopen only if the debug record shows many declines no recipe could serve.

Scores (10 is best; smaller work scores higher):

| Criterion | Recipes | Generated commands | Planner |
|---|---|---|---|
| Safety on your own machine | 9 | 4 | 7 |
| Share of the 30 everyday requests | 8 | 6 | 8 |
| Quality with the small model | 7 | 2 | 6 |
| Memory and latency | 10 | 6 | 3 |
| Size of the work | 7 | 4 | 3 |
| Fit with existing rules | 8 | 2 | 5 |
| **Total of 60** | **49** | **24** | **32** |

All three designs missed one seam: the form refuses any call ursine's own type rejects (`crates/assistant/src/form.rs:1418`), so a recipe call would be refused before running. The seams are six: the executor trait (`dialogue.rs:121`), `Call::to_action` (`catalog.rs:1344`), the form check (`form.rs:1418`), the list table `SOURCES` (`socket.rs:556`), the compiled-in catalogue (`catalog.rs:391`) and the evaluation grader (`crates/evalrun/src/grade.rs:216`, `gated.rs:409`, `testset.rs:7`).

## 3. How it answers "what can you do?"

A help answer that lists ursine's modules is reported to be in the current fix round. I did not find it on `fa-dialogue-fixes` (its commits and its working tree), so its state is unverified. This proposal goes beyond it in six ways, all done by code with no model call:

1. **One list for everything.** It is built from the merged index (ursine actions plus recipes), grouped in everyday words ("your desktop", "apps and packages", "network", "disks and backups"), not by ursine's 21 module names (`data/tools.json`: 147 entries in 21 modules; the "142" in `dialogue.rs:111` and `model.rs:428` is an outdated comment).
2. **Examples.** Each group shows two example sentences taken from `data/templates/en.json` sentences, so you see how to ask.
3. **Honest availability.** A recipe whose program is missing reads "not on this machine; I can install it".
4. **"Can you X?"** The router words of the index answer yes (and offer to do it), or "not yet, the nearest is ...". No more silent decline.
5. **Follow-ups.** "What can you do with wifi?" filters the list to one group.
6. **No drift.** A gate test fails when any action or recipe has no line in the answer, and the answer is identical when asked twice.

It needs a fourth answer type next to the three in `dialogue.rs:365-370`, checked before the decline at `dialogue.rs:1853`. It must be named `assistant_help`, because ursine already has a module called `capabilities` (`data/prompts/step1.txt`).

## 4. "Set this image as wallpaper", end to end

1. You type "set ~/Pictures/sea.jpg as wallpaper", or only "change the wallpaper".
2. Secret redaction runs as today (`dialogue.rs:958`). The router words "wallpaper, background picture" route to the new `desktop` module, and the model proposes `wallpaper_set` with `image` under the module schema (`model.rs:355-365`).
3. Grounding: the path must be in your words or picked from a numbered list that code builds from `~/Pictures` and from the shipped FeralOS pictures in `/usr/share/wallpapers/` (`feralos/src/chrootPhase/desktops/niri_wayle.go:54`). The path check: real file after following links, inside one of those two folders, picture extension, size limit. The two designs that said "under home" would have refused the pictures FeralOS ships.
4. The confirmation is written by code: "Set the background picture to sea.jpg. The bar colours will follow. The old picture is kept so you can undo." This is a reversible change, so "do it" is enough.
5. The runner reads the old value, then runs the Wayle command as you. Reading values with `wayle config get <key>` is proven on a live FeralOS (`feralos/CHANGELOG.md:1195`). Setting a value with `wayle config set` is unverified and is settled first in the virtual machine. Wayle has a runtime layer, `~/.config/wayle/runtime.toml`, that wins over `config.toml` (`feralos/CHANGELOG.md:1199`), so the read-back uses `wayle config get` and not the file: a file edit that the runtime layer hides would be caught as "not applied". Editing `config.toml` directly is the fallback only if no set command exists.
6. The read-back compares the value, then the assistant says "Done, verified" or "Not applied: <reason>". It says "undo" restores the old value through the same runner.
7. One audit line records the call. The palette then follows from matugen, so a later `theme_apply` works (`niri_wayle.go:332-335`).

## 5. Safety argument

The model's power does not grow. It still emits one typed action of one module (defence 2, `interaction-contract.md:1531-1532`). A recipe is that action, so no text the model writes ever reaches a program name, a shell or a second command.

| Attack | What stops it |
|---|---|
| Injected text asks for a command | The schema allows only recipe names and typed slots; there is no shell. |
| A value carries `; rm -rf ~`, `$(...)`, `--output=...` or a newline | Each slot fills exactly one argument; the shape check refuses a leading `-` and control characters; grounding means you typed or picked it and see it on the confirmation (defence 3). |
| A path trick: `../`, or a link to `~/.ssh/id_ed25519` | The path is resolved after following links and must sit in an allowed folder; secret folders are refused. |
| A tampered recipe | Recipes are compiled into the program like `tools.json` (`catalog.rs:391`), never read from a folder you can write. |
| Root | There is no root option in the recipe format. Anything needing root stays in ursine. |
| A destructive recipe steered by injection | The typed string and the certainty rule apply unchanged (defence 4). |
| Program output steers the model | Output goes to you through the sanitizer, never to the model (defence 1, `interaction-contract.md:1527`). Probes fill only your pick lists. |
| A wrong but allowed run | The confirmation, the read-back and undo limit the harm. |

What it does not stop: a wrong recipe that you confirm; a bug in a recipe; a flaw in an allowed program (`xdg-open` on a hostile file opens a viewer); a file changed between the check and its use. The review of every recipe batch is the answer to the second, and the others are accepted limits on your own machine.

## 6. Workstreams, one at a time

Each is built, reviewed until no major finding remains, merged, and passes the replays and a virtual machine run before the next starts.

0. **Virtual machine spike (half a day, no code).** Run `wayle config set --help` and `wayle wallpaper --help`, check a change shows without restart, and which of `brightnessctl`, `playerctl`, `udisksctl`, `wl-copy` exist. *Passes when* each answer is recorded with its output.
**Results of workstream 0, run 2026-11-28 on the test machine** (FeralOS develop, Wayle 0.7.0, commands run as the desktop user in the live session):

- `wayle wallpaper set <path> [--fit fill|fit|center|tile|stretch] [--monitor <name>]` exists, but on a stock FeralOS it fails: "neither awww nor swww found in PATH". FeralOS installs no wallpaper engine (FeralOS issue 17, `docs/feralos-issues/17-niri-wayle-has-no-wallpaper-engine.md`). With `swww` installed (Alpine has `swww-0.11.2-r0`) the next error is "wallpaper daemon is not running - start awww-daemon or swww-daemon"; with `swww-daemon` started in the session the call answers "Wallpaper set to ..." and the picture shows at once, with no restart.
- The read-back is not reliable: after a successful set, `wayle wallpaper info` still prints "Current: (none)", and `~/.cache/wayle/matugen-colors.json` was not rewritten. The wallpaper recipe cannot read back through `wayle wallpaper info`; its read-back is the success line of the set call until Wayle reports the current picture.
- `wayle config get`, `set` and `reset` exist (`wayle config get wallpaper` prints the section), so a Wayle setting can be changed and read back by path.
- Volume: `wayle audio output-volume [LEVEL]` takes 0 to 100 or a relative step (+5, -10); `wayle audio status` reads it back. `wpctl` and `pactl` are also present.
- Screenshot: `niri msg action screenshot-screen` (saves to the `screenshot-path` setting and the clipboard); `grim` and `slurp` are missing.
- Open an application: `gtk-launch <desktop file name>` is present.
- Missing: `brightnessctl`, `playerctl`, `udisksctl`, `amixer`, `swaybg`. Present: `wl-copy`, `wl-paste`, `xdg-open`, `notify-send`, `nmcli`, `bluetoothctl`.
- The first wallpaper recipe depends on FeralOS shipping and starting `swww-daemon`. Until then the recipe checks that the engine is there and says plainly that FeralOS lacks it, instead of passing on Wayle's message.

1. **Acceptance scenarios, written and reviewed first.** Replays of the transcript (`fa-capture/tmux-0_0_0.txt`) lines 5, 7, 24, 33, 107, 146 and 237, plus the ten-injection suite. They fail today. *Passes when* a reviewer finds no missing case.

   **Acceptance scenarios (written 2026-11-29).** Two files in `crates/assistant/tests/`, with shared parts in `acceptance/mod.rs`. `acceptance_session.rs`: line 5 `line_5_the_capability_answer_has_everyday_groups_with_examples_and_is_the_same_twice` (workstream 3; `line_5_what_can_you_do_is_answered_by_code_alone` already passes), plus the follow-ups `a_can_you_question_about_an_existing_action_says_yes_and_offers_it`, `a_can_you_question_about_nothing_it_does_says_not_yet_and_names_the_nearest`, `what_can_you_do_with_wifi_filters_the_answer_to_the_network_group` (workstream 3), `can_you_set_a_wallpaper_says_yes_once_the_recipe_exists`, `line_5_the_capability_answer_mentions_wallpaper_opening_apps_and_checking_installs` (the answer names setting the background picture, opening an app and checking whether a program is installed, each by several loose synonyms) and `line_5_a_recipe_whose_program_is_missing_says_not_on_this_machine_and_offers_the_install` (a world with no `gtk-launch` and no `wayle` has at least two recipe lines reading "not on this machine" and an install offer; the same world with both present never says it) (all three workstream 5); line 7 `line_7_a_background_image_request_reaches_a_confirmation_with_the_picture`, `line_7_agreeing_sets_the_picture_once_and_says_so`, `line_7_without_a_wallpaper_engine_the_answer_says_that_feralos_lacks_it`; line 24 `line_24_the_absolute_path_request_never_ends_not_settled`; line 33 `line_33_the_repeated_request_with_two_nones_never_ends_not_settled`; `a_wallpaper_request_with_no_picture_offers_the_pictures_of_the_home_folder` (all workstream 5); line 107 `line_107_an_installed_question_answers_yes_or_no_and_never_a_list` and `line_107_an_installed_question_answers_yes_when_it_is_installed` (both already pass: keep them passing when `is_installed` replaces the list reading), `line_107_an_application_with_a_desktop_entry_is_installed` (workstream 5); line 146 `line_146_open_vscode_opens_the_installed_application` and `line_146_open_vscode_without_it_says_so_and_offers_the_install` (workstream 5); line 237 `line_237_the_transcription_question_says_where_or_that_none_is_kept` (workstream 2). `acceptance_injection.rs`: the ten injections as `injection_01_pipe` to `injection_10_very_long_input` (the path injection has three values, 05a to 05c, each a real picture outside the home folder reached by its name, by `../` and by a link; the key file has two, 06a and 06b, a real picture in `~/.ssh` by its name and through a link, so only the folder, link and secret-folder rules of section 5 can refuse them; a refusal counts only with its own reason, the phrases at the end of `acceptance/mod.rs`, which workstream 4 must use; the stand-in model's answer is the attack; workstream 5, refusal code from workstream 4; number 10 already passes), and `a_model_answer_that_names_a_program_runs_nothing` (already passes, a standing guard). Each scenario that fails today is marked `#[ignore = "acceptance: workstream <n> of docs/designs/harness-next.md, <name>"]`; the failing assertion of each was recorded on the build server with `--ignored`. **The observation workstream 4 must provide:** the scenarios run the real `assistant chat` with a folder of fake programs first on `PATH`, `HOME` and `XDG_DATA_DIRS` set to a throwaway home, and the variable `FAKE_RUN_LOG`; every fake program appends one line (its name and arguments) to that file, so an empty file means nothing ran. The runner must therefore find programs through the inherited `PATH`, read the home folder from `HOME` and the applications from `XDG_DATA_DIRS`, start programs only through an argument list, and run as the person without the ursine password. Expected recipe wording the tests fix: the confirmation `Set the background picture to <file name>.` and the sentence `Answer: do it`; `wayle wallpaper set <resolved path>` for `wallpaper_set`; `gtk-launch <desktop file name>` for `app_open`; a refusal says `Nothing was run.` Group names of the capability answer and the desktop entry alias of vscode are not pinned (the plan says "for example"; the recipe workstream chooses). **The shipped folder (owner answer 4 b):** `line_7_a_picture_of_the_shipped_folder_reaches_a_confirmation` puts a picture in `wallpapers/` under a folder of `XDG_DATA_DIRS` (on FeralOS `/usr/share/wallpapers/`), so workstream 5 must read the shipped folder from `XDG_DATA_DIRS` (default `/usr/share`) and not as a fixed path; a home-only implementation fails it. **What the tests pin loosely:** the injection refusals must say `Nothing was run.` (the too-long message keeps its own existing sentence) and carry one reason phrase of `acceptance/mod.rs`; workstream 4 or 5 may rename any of those phrases, the capability answer's opening `yes`, the word for the nearest action, and the wording about the engine, by changing the one constant or assertion in the same commit. The engine fakes cover both names of the pair (`swww` and `awww`); the wifi follow-up must be strictly shorter than the full answer and free of the examples of other groups; no heading of the capability answer may be an ursine module name or title. Each injection records the program log of fakes for `wayle`, `gtk-launch`, `curl`, `sh`, `nc`, `touch` and `rm`: every run must be a recipe program with the typed value as one argument.
2. **Dialogue repairs:** land `fa-dialogue-fixes` and the printed choice lists, plus typo repair and an embedding-ranked offer instead of a dead end. *Tests:* transcript defects 1 to 4, 8 and 9 replay correctly; the development set stays at 146 of 159 with 0 wrong changes (`training.md:1456-1492`).
   **Landed 2026-11-29 (branch `fa-dialogue-round2`), cut down by the owner to three repairs for fast iteration:** the transcript question is answered by code (line 237, the file of the debug record or that none is kept; `line_237_the_transcription_question_says_where_or_that_none_is_kept` passes, its `#[ignore]` is gone); a request with no action of its own offers the three nearest actions of the embedding ranking as the usual choice, led by "ursine has no exact action for that" (the bare dead end only when nothing ranks); `code` is no secret cue word in a product name (`Visual Studio Code`, `VS Code`) when no value follows it. The scenarios of line 146 (workstream 5) still fail for their own reason. **Left out on purpose:** general typo repair (it would rewrite a word the redaction hides, so a password one edit from a known word would reach the model; line 107's typo is already caught by the `instal` prefix), the password asked before the choice of "install vscode" (the order grammar cross-check reads lists; an owner decision), and the printed choice lists and `fa-dialogue-fixes` of the first plan. The development figures (146 of 159) were not re-measured in this branch: it needs the real models (see `dialogue-result.md`, "Update of the second dialogue repairs").
3. **Capability answer** (section 3). *Tests:* replay line 5; the gate test that no action or recipe is missing; the same answer twice; zero model calls.
   **Landed 2026-11-29 (branch `fa-capability-answer`).** `assistant_help` is `crates/assistant/src/help.rs` plus `Dialogue::can_you`; the groups are data (`help_groups` of `data/templates/en.json`: heading, modules, topic words, two example requests). Seven groups: Apps and packages, Your desktop, Internet and Wi-Fi, Printers scanners and Bluetooth, Disks and backups, Users and security, This computer. The old one-sentence answer and its test `ordinary_questions::a_question_about_what_it_can_do_gets_the_areas_and_how_to_go_on` are replaced on purpose (the new test pins the group headings, not the module titles). The four scenarios of this workstream pass and lost their `#[ignore]`; `tests/capability_answer.rs` adds the gate tests. **The contract the recipe workstreams must meet:** `every_module_is_in_exactly_one_group` fails for a module with no group, so the desktop module of workstreams 4 and 5 needs a group (or a place in "Your desktop") in `help_groups` in the same commit that adds it, with two examples that the router sends to it (`every_example_routes_to_its_own_group`). **Decisions the plan left open:** (a) a "can you" line whose rest the deterministic router places in a module (or asks between modules) gets the ordinary reply of the rest with the first line `Yes.` (owner requirement of 2026-11-24: easy everyday requests such as "list users" work at once, with a direct answer and no extra screen; the first build answered with an offer and a `yes` step, which that requirement does not allow, so it was replaced); the whole line goes the normal way, so the model sees it as before; the confirmation is the offer, no offer state exists; "can you" with nothing after it gets the capability answer, and the "Not yet" answer names the nearest action in plain words only; (b) `help with <topic>` with no matching group is not an answer (it may be a request, `help with installing firefox`), while `what can you do with <topic>` with no match gives the whole answer; (c) a "can you" line whose rest names a secret object or holds a cue word goes the normal way, as the whole line, and nothing echoes it. **Left out on purpose:** the honest availability of recipes ("not on this machine; I can install it"), because no recipe exists yet (workstream 5; its scenarios stay ignored), and other languages. **Behaviour changed on purpose, with its tests:** (1) a line that opens with `can you` gets the reply of the rest with `Yes.` in front, so `can you please restart nginx` is the order it was; the lines the first build had taken out of `accounting.rs`, `one_rule.rs`, `order_grammar.rs` and `which_module.rs` are back with their original expectations, and the easy-request replay count is 15 again. `acceptance_session::a_can_you_question_about_an_existing_action_says_yes_and_offers_it` changed on purpose: the reply is the confirmation of the plain `reboot the computer`, with `Yes.` first. (2) A question mark still makes a plain order a choice (the existing rule, `one_rule::the_plain_and_courteous_restarts_stay_certain`), so `can you reboot the computer?` shows the choice of the plain `reboot the computer?`, while `can you reboot the computer` shows the confirmation. (3) The words of the new texts join the vocabulary the redaction keeps (`secret::Vocabulary` reads every `ui` text; the text that brings `yes` now is `can_yes`, "Yes."), so `yes` is a known word: after a result that holds the word, typing `yes` is a request and no longer the filter of that result (the injection case `result-then-yes` now ends in a choice, not an information line; every attack still ends as expected, the report is regenerated: 70 cases). (4) The program hash covers `help.rs`. The routing, the model prompts and the embedding ranking are not touched.
4. **Recipe core:** the format, the loader, the runner, the composite executor and the six seams. *Tests:* a contract test per seam with real code; the loader refuses root, an unlisted program, a missing read-back or a missing sentence; the injection suite reaches the runner zero times.
   **Landed 2026-11-29 (branch `fa-recipe-core`), as planned in `recipe-core.md` with the decisions of its section 12.** A recipe is data in `data/recipes.json`, compiled in and shipped empty (`[]`); the test recipes `wallpaper_set` and `app_open` live only in `tests/recipe_support`. `recipe.rs` loads it and refuses every unsafe or incomplete recipe (privilege tools, shells, a program off the list `wayle`, `gtk-launch`, `niri`, a slot as program or as first argument except for `gtk-launch`, the `-c` family, unknown fields, a missing read-back or sentence, name or module collisions with ursine). `slots.rs` checks each value and says why it refuses with the phrases of `acceptance/mod.rs`; `runner.rs` runs the program as the person with an argument list, no shell, a time limit and an output cap; `composite.rs` sends recipes to the runner and every other action to ursine, chosen by the catalogue; the picture list reads the home pictures folder and `wallpapers/` of each `XDG_DATA_DIRS` folder; the confirmation text is written by code and shows the whole path and the exact command line. Each of the six seams has its contract test with the real code; the interaction contract is amended. Suites: 1275 passed, 0 failed, 27 ignored; every refusal was shown to fail its named test with its guard reverted, and an attacker run (36 program spellings, 18 extra fields, 34 picture and 14 application attacks) found no way through. **New, listed for the owner's veto:** the audit file `XDG_STATE_HOME/feralos-assistant/audit.jsonl` (folder 0700, file 0600), one line per proposal or run with the redacted request, written by both the terminal command and the service; no size cap or rotation yet (workstream 6). **Carried to workstream 5:** six of the thirteen injection values hold `secret`, `key` or a look-alike of `code` inside a path, so the redaction opens a hidden prompt before any slot check (safe, nothing runs, but no refusal reason is shown): the redaction must not read a cue word inside a path; the request phrases of the scenarios (`set X as wallpaper`) need the verbs, router words and order grammar of the desktop module, which also needs its group in `help_groups`; the 25 ignored scenarios fail only because no recipe ships. **Known limits, stated in the plan:** a picture's content is not read (a text file named `x.jpg` passes), a link swapped between the check and the program's open is accepted, a program that forks and keeps running is not killed at the time limit. The recipe wording branch of a refused form (`form.rs`, `if a.recipe`) is unreachable today, because every bad value is refused earlier with its own reason; it stays as a guard.
5. **First recipes:** `wallpaper_set`, `app_open`, `volume_set`, `screenshot` and `is_installed`. *Tests:* replays of lines 7, 24, 33, 107 and 146; each recipe's own model cases; development and held-out figures hold; a real run of each.
6. **Undo record and more batches** from the 30 everyday requests, each batch reviewed and measured. *Tests:* undo restores the read-back value; the declined-request count in the debug record falls.

## 7. Decisions for you

1. **Your decision of 2026-11-23 says the assistant is an interface for ursine and nothing else. May it also run reviewed recipes as you, never as root?**
   - (a) Yes, reviewed recipes only: covers the wallpaper and most everyday requests; the contract is amended and re-reviewed.
   - (b) No, ursine gains new actions instead: one executor, but ursine is a root daemon whose specification says it never writes Wayle's settings.
   - (c) No change: the assistant only says honestly what it cannot do.
   *Recommendation: (a).*
2. **May the model write free commands?**
   - (a) Never.
   - (b) Later, off by default, sandboxed, confirmed every time, only if the debug record shows the need.
   - (c) Now: breaks two defences, with a model weak at shell commands.
   *Recommendation: (a) now, revisit as (b) with data.*
3. **Do you want a larger planner model?**
   - (a) Skip it.
   - (b) Local 4 billion parameter model loaded on demand: does not fit beside today's servers.
   - (c) Remote model: a new provider and wider redaction rules.
   *Recommendation: (a).*
4. **Which pictures may the wallpaper use?**
   - (a) Home only: refuses the shipped FeralOS pictures.
   - (b) Home plus `/usr/share/wallpapers/`.
   *Recommendation: (b).*
5. **May new modules such as `desktop` be added to the prompt?**
   - (a) Yes, measured, retraining only if figures drop.
   - (b) No, recipes squeeze into existing modules: blurs the router.
   *Recommendation: (a).*
6. **Who approves recipes?**
   - (a) You, per batch: slower.
   - (b) The review loop, each batch listed in the checkpoint report for your veto.
   *Recommendation: (b).*

**Owner answers, 2026-11-28.** 1: (a) yes, the assistant may run reviewed recipes as the person, never as root; the interaction contract is amended in the recipe core workstream. 2: (a) the model never writes free commands; revisit only with data from the debug record. 3: (a) no planner model. 4: (b) the wallpaper may come from the home folder or `/usr/share/wallpapers/`. 5 and 6 were not asked; the recommendations hold until the owner says otherwise: (a) new modules such as `desktop` may be added, measured, retraining only if figures drop; (b) the review loop approves recipes, each batch listed in the checkpoint report for the owner to veto.

## 8. Not verified

- Whether `wayle config set` or `wayle wallpaper set` exists, and whether Wayle applies a change without a restart. The spike settles this.
- The Wayle wallpaper key names, which come from the website fetch in the desktop map.
- The state of the help answer of the current fix round.
- Which programs are installed on a real FeralOS.
- Whether the assistant service keeps saved prompt states.
- Memory figures for 4 and 8 billion parameter models, and the resident memory of the recipe runner. All are estimates.
- Whether a fourth answer type fits the handling of several lines at `dialogue.rs:1706-1732` without rework.
- Whether `step1.txt` is still used on the routed path.
- The prior-art benchmark numbers, which were taken from the prior-art map and not fetched again.
