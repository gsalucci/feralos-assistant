# Move from ursine v0.49.0 to the head of its main branch

Branch `fa-ursine-main`, 2026-11-24. `vendor/ursine` is now at commit `f0d02fe` of `origin/main` (untagged, 21 commits after the tag `v0.49.0`; its `Cargo.toml` still says version 0.49.0). The owner decided that the next training round is made directly on ursine's main branch. Nothing here read, ran, searched, hashed or changed `data/cases/test.jsonl`, its hash file or its run log.

## 1. What the move did

| Item | Before (v0.49.0) | After (`f0d02fe`) |
|---|---|---|
| Actions in `data/tools.json` | 143 | 147 (`reboot`, `poweroff`, `set_hostname`, `set_timezone`, all in the module `system`) |
| Parameters in the tool list | 185 | 188 (`name`, `zone`, and `refresh` of `list_apk_updates`) |
| Actions with the `destructive` mark | 46 | 49 (`reboot`, `poweroff`, `create_snapshot`) |
| Destructive set of the product (with `data/destructive-additions.json`) | 48 | 51 |
| Actions with the `read_only` mark | 52 | 53 (`list_apk_updates`, unless its call refreshes the index) |
| Renamed actions | | the 14 nix actions now end in `_nix`; the older names are aliases |
| Protocol version | 7 | 7 |
| New files written by `toolgen` | | `data/action-aliases.json` |
| New fields of an entry of the tool list | | `aliases`, `writes_when` |

`cargo run -p toolgen -- --ursine vendor/ursine --out data` regenerates all of it, and a test fails when a committed file differs (the alias file included).

### Diff of the tool list, by meaning

- The 14 nix actions: `search_nix`, `install_nix`, `list_installed_nix`, `generations_nix`, `rollback_nix`, `wipe_history_nix`, `diff_closures_nix`, `store_gc_nix`, `upgrade_nix`, `upgrade_regex_nix`, `remove_nix`, `remove_all_nix`, `remove_regex_nix`, `prune_generations_nix`. Each entry holds its older name in `aliases`.
- New: `reboot` and `poweroff` (no argument, always gated by ursine), `set_hostname` (`name`), `set_timezone` (`zone`). Ursine serves them from `modules/power.rs`, which is not named after its module; `toolgen` now knows that one file (`HANDLER_FILES`).
- `list_apk_updates`: new optional `refresh`; read-only, with `writes_when: ["refresh"]` (section 4).
- `create_snapshot`: `destructive` is now true (it also deletes the snapshots the keeping rules of btrbk no longer ask for).
- Optional with a default where they were required: `all` of `upgrade_nix` (default false), and `system` of thirteen Flatpak actions (default false, the person's own installation). `identifying` of `upgrade_nix`, `list_flatpak`, `list_flatpak_updates`, `update_flatpak` and `remove_flatpak_orphans` is therefore absent now.
- `dry_run` is unchanged everywhere: still required for `wipe_history_nix`, `prune_generations_nix` and `restore_snapshot`, and it was already optional for the pattern actions.
- Descriptions: upstream lengthened several doc comments. Where the added sentences speak about the interface, another variant or the catalogue's own names, `toolgen` keeps a short text (`DESCRIPTIONS`: the four new actions, `wipe_history_nix`, `prune_generations_nix`, `list_apk_updates`, the two Flatpak pattern actions, `create_snapshot`, `restore_snapshot`, `validate_niri_config`, `service_action`). The other longer comments are taken as they are (`upgrade_nix`, `upgrade_apk_package`, `create_user`, `set_password`); they go into the prompts. The first sentence of every description, which is the part the router reads, is upstream's own except for the four new actions.

### `data/destructive-additions.json`, reviewed

Both entries still apply: ursine marks neither `reload_firewall` nor `set_groups` (the test that fails on an entry ursine marks itself passes). The two new always-gated actions and `create_snapshot` need no entry: they are destructive by ursine's own marking.

## 2. Names: one alias table

`toolgen` reads the `serde` aliases of each variant of `ursine_api::Action` from the source, checks each by deserializing an example call under the older name into the same action, and writes `data/action-aliases.json` (older name to current name, 14 entries). Nothing is copied by hand. The table is compiled into `toolgen`, which offers two functions: `canonical` (older name to current name) and `legacy_name` (the reverse).

The product uses the current names everywhere: the catalogue, `data/templates/en.json` and `structure.json` (action keys, verb family keys, read-back actions, list keys), `data/templates/similar-pairs.txt`, the list sources of `socket.rs`, `data/fixtures/feralos-lists.json`, the training recipe and frame files under `data/training/`, and the tests.

Every place that still receives an older name maps it through `canonical`:

| Where an older name arrives | Where it is mapped |
|---|---|
| The answer of a model (one trained before the renaming keeps working) | `assistant::model::extract_object` and `Proposal::from_value` |
| The graders of `evalrun` (answers of every strategy) | they read answers through `extract_object`; `grade::understand` maps too |
| The replay of recorded answers (`results/dialogue/*-answers.jsonl`, unchanged) | `Proposal::from_value`, and `AnswerFirstRanker` |
| The recorded embedding rankings (`results/dialogue/embed-ranks.jsonl`, unchanged) | `RecordedRanker::open` |
| The expected actions of the case files (unchanged) | `evalrun::case::parse_case` |
| The blind wordings (`data/unseen/wordings.jsonl`, names unchanged) | `evalrun::dialogue::load_unseen` |

**Families.** The stored family of a case holds the action name and the value of its identifying parameter as they were when the files were frozen. `testset::head` therefore writes the label with `legacy_name` and takes the identifying parameter from a short frozen table (`FAMILY_KEYS`, the five actions whose flag became optional), so the stored families of a frozen file still equal the computed ones. Tests: `crates/evalrun/tests/ursine_main.rs`, and `dev_cases.rs` over the development file.

No case file was edited for the names: `data/cases/dev.jsonl` and `data/unseen/wordings.jsonl` still hold the older names.

## 3. The four new actions

| Action | Sentence | Confirmation | Validity |
|---|---|---|---|
| `reboot` | "Restart this computer now" | destructive: the typed word `rebootnow`; verb family (reboot, restart, cycle, reset and their forms) | no argument |
| `poweroff` | "Switch this computer off now" | destructive: the typed word `poweroffnow`; verb family (shut, power, halt, switch, turn and their forms) | no argument |
| `set_hostname` | "Name this computer {name}" | "do it" | shape `hostname`: 1 to 63 of lowercase letters, digits and inner dashes, as ursine's `validate_hostname` |
| `set_timezone` | "Set the time zone of this computer to {zone}" | "do it" | shape `timezone`: parts of letters, digits, `_`, `+`, `-` joined by `/`, as ursine's `validate_zone_name` |

Each has its consequence line, question, noun for the choice line and read-back decision (`none`: no action reads the host name, the time zone or the power state). **Where a list of valid time zones comes from:** nowhere in ursine. No action lists the zones or reads the current one, so the assistant checks the shape only, and whether the zone exists is ursine's answer (it refuses an unknown zone with `invalid`, which the screen shows). A read action for the zone list and for the current zone and host name would let the assistant offer and check them.

**Router words** (`data/router-synonyms.txt`, `data/prompts/step1.txt`): the system module gained `hostname`, `reboot`, `poweroff`, `shutdown`, `timezone`, `rename`, `restart`, `power`, `shut`, `computer`, `machine`. The words other modules use too count for the system module only next to a companion (lines `system +word:`): `zone` and `time` next to each other, `name` next to computer, machine or host, `restart` and `computer` and `machine` next to a power or naming word; `services -restart:` takes "restart the computer" away from the services. "time zone" keeps its blocking phrase against the firewall word `zone`.

**One change in `router.rs`.** A word that a module holds in another sense than the request uses it in is no longer counted when the router counts in how many modules a word occurs. Without it, `zone` of the time zone made the `zone` of every firewall request a commoner word and lowered the firewall's score, and the same for `restart`. With it, the senses that existed before also stop diluting (`service` of the firewall, `mode` of AppArmor, `keyboard` of Bluetooth, `key` of the boot image).

What the router does with the new wordings (threshold 4.5): "set the hostname to feral-box", "set the time zone to Europe/Rome", "what time zone am I in", "reboot", "reboot the computer", "restart the computer", "restart this machine now", "shut down", "shut down the computer", "turn off the computer", "power off the machine" and "rename this computer to box7" go to the system module. "power off" alone (3.5) and "change the timezone to UTC" (4.3) stay under the threshold and open with the list to choose from. "restart sshd" still goes to the services.

**The development router decisions** (`data/cases/dev-router-decisions.tsv`, rewritten): of 388, six changed. Two requests about a service now reach the services (`services-ask-crond-op-155`, `services-ask-serviceaction-394`, both were declined). Four requests that no action serves moved: `none-list-the-files-187` and `none-near-472` from a decline to a module (AppArmor, services), `none-near-493` from the system module to the firewall, `none-otheros-450` from the Alpine packages to the question which package manager is meant.

## 4. Read-only per call

Ursine decides read-only per call (`Action::is_read_only`). `toolgen` asks it for every yes or no argument of every read: `list_apk_updates` with `refresh` true is a change, and no other read has such an argument (a test fails on any other). The engine follows (`ActionInfo::reads`):

- "which packages can be updated" names no package manager, so the router first asks which one is meant, as before. For the Alpine packages the model then proposes `list_apk_updates` without `refresh`. It runs directly and answers from the package index as it was last refreshed. The sentence says so: "The installed Alpine packages that have a newer version, going by the package list as it was last refreshed". Ursine's answer holds the list of updates only, no date of the index, so the screen cannot say how old the index is.
- With `refresh` true (the request says "refresh" or "fresh") the call is asked first with the plain "do it", and one line says why: "It first refreshes the list of available packages from the repositories, which changes a file on this computer: that is why it is asked." It counts in the rate limit, and the lists are read again after it. Its answer is still shown as the result of a read.
- The identity of the list `runs_unconfirmed` covers `data/tools.json`, which holds `writes_when`, so the identity covers the mark per call.
- Data rule: a read has no consequence line, except a read with `writes_when`, which has one for exactly the value that writes.
- The measurement tables class an executed call by its action, so a refreshing update list counts among the reads there.

`docs/designs/interaction-contract.md` ("Settings") holds this as the rule that replaced the known point.

## 5. Login that may only read

`assistant chat` logs in with `read_only: true` and `client: "feralos-assistant"` for a read. It opens a second, full session only when a change is about to be sent, after its confirmation. The second login costs the person nothing: it uses what was given at the first one, and no question is asked again (tested by counting the questions).

Tests with a stand-in daemon that keeps the scope as ursine does (`socket.rs`, and `tests/chat.rs` with the real program): a read never opens a full session, and a later read still goes out on the reading session; a change opens exactly one full session; a call that the daemon refuses to the reading session (ursine's `forbidden` with the fix that names `read_only`) is sent once more on a full session, after one full login; any other refusal opens no full session.

## 6. Changed answers

- **List sources** (`socket::SOURCES`): the row of the installed nix packages reads `list_installed_nix`. No path changed: `list_flatpak` still answers `packages`, `list_printers` still `printers`, `log_list` still a bare list of files.
- **Restore.** The confirmation of `restore_snapshot` for real now shows what the system's own dry run of the same call says would be deleted ("This also deletes: ..."), or "Nothing else is deleted.", or that it could not be read. The text belongs to what the confirmation is bound to, so a change of it while the confirmation is open voids the confirmation. Data: `"preview": "would_delete"` in `structure.json`. Shortcut, marked in the code: the dry run is asked at every rendering of the confirmation and not kept per message.
- **Flatpak pattern previews** are rows (`app_id`, `name`, `branch`, `kind`) and read as a table; `list_flatpak` has no count of unused runtimes; no printer reads "printers: none"; a theme that is not ready is ursine's `unavailable` with its fix, whose message still holds the words the table of known messages looks for, so it reads "The theme is not ready yet: no wallpaper has been set. ursine cannot set a wallpaper yet; the desktop's own settings can." on both versions (section 12). The result renderer is generic, so no code changed for these; `tests/ursine_main.rs` holds the expectations.
- **Flatpak scope.** `system` is optional now, so a request that does not say the scope is no longer asked "for the whole system or for your user only?": it runs for the person's own installation, as ursine's default says, and the sentence names the scope ("... for your user only"). The cue word `shared` was added to "the whole system".

## 7. Requests whose expected answer changed

- `data/cases/live-2026-11-24-b.jsonl`, `live-b-03` "set the hostname to feral-box": was a request nothing serves, is now the action `set_hostname` with the name `feral-box`.
- `data/cases/live-2026-11-24.jsonl`, `live-09` "what time zone am I in": **unchanged**, still a request nothing serves, because ursine can set the time zone and cannot read it. What the product does changed: the request is no longer out of scope, it opens with a list to choose from that offers setting the time zone.
- `data/unseen/wordings.jsonl`: three wordings written as requests nothing serves are served now and carry their action: `none-20` (`reboot`), `none-22` (`set_hostname`), `none-23` (`set_timezone`). Each kept its identifier and its half of the split. `none-21` ("shut the machine down in ten minutes") stays unserved: `poweroff` has no delay.
- Training wordings that taught a decline for what is served now were moved from the requests nothing serves to the new actions (`data/training/phrases.json`, `round2-negatives.json`): restart, power off, the time zone, the host name. Delayed power off stays a negative.

## 8. The recorded tables, replayed through the alias table

`bench/dialogue-report.sh hammer-ft3 4.5` and `bench/dialogue-report.sh hammer-q4-ask 4.5` were run again; the files under `results/dialogue/hammer-ft3/` and `results/dialogue/hammer-q4-ask/` are the new ones. The answers were recorded on the old catalogue and were not changed. Dated note with the figures: `docs/designs/dialogue-result.md`.

In short, for the trained model (careful person, plan policy), against the base at `fc2c02b`: no wrong candidate shown as certain was added on the development requests (0, 0, 0) or the threshold half (2 reads), and no wrong change or destructive one anywhere. On the held-out half one wrong read was added (1 to 2 reads, 2 changes as before): `get_flatpak_info` with the right action and wrong arguments, where the easy rule of the base and the optional scope of this move meet (section 12). The classes moved by three actions: `list_apk_updates` is a read, `create_snapshot` is destructive. Wrong reads executed rose on the blind wordings (threshold half 3 to 4, held-out half 1 to 5): a Flatpak request that names the shared installation in other words than the cue words now runs for the person's own installation where it was asked before.

**Requests without a recorded answer** (the router now sends them to a module they were not recorded for; an answer that is missing proposes nothing, so the request opens with the list to choose from). Per model, the same for both: development 3 (two requests, one of them asked of two package modules), threshold half 3, held-out half 5, first live file 0, second live file 1. Of these, the ones that now reach the new actions: the time zone and the delayed shutdown on the threshold half, the host name in the second live file, and one system request on the held-out half. They are recorded after the next training round.

## 9. What later steps must do

1. **Round four frame files** (`data/training/round4-*.json`, written on another branch with the older names): run `bench/rename-training-actions.sh data/training/round4-*.json` after they land. It renames the keys of the `actions` object through `data/action-aliases.json`, changes nothing else, can be run twice, and fails loudly on a file it could not rename. Then check three things by hand: no round four wording under the requests nothing serves asks for a restart, a power off without a delay, the host name or the time zone; the new actions have their frames (the base file holds four or five wordings each, enough for the generator's floors, not for training); `list_apk_updates` wordings that ask for a refresh carry `"plus": {"refresh": true}`.
2. **Recordings.** Record the answers again after the training round (`bench/dialogue-record.sh`), and the embedding rankings (`bench/dialogue-embed.sh`), which do not hold the four new actions. Then set the expected counts of unrecorded requests in `crates/evalrun/tests/direct_answers_replay.rs` back to 0.
3. **The seven tests that open the held-out file** were not run here: `real_cases_are_well_formed`, `real_stored_families_equal_the_computed_ones`, `real_files_share_no_family_template_or_request`, `real_files_hold_their_shares`, `the_real_test_set_matches_its_recorded_hash`, `old_case_lines_still_load`, `every_case_of_both_files_expands_to_at_least_one_probe_or_is_a_none_case`. The orchestrator runs them where reading the file is allowed. The family test is the one that proves the alias mapping on the frozen file.
4. **Do not run `evalrun dialogue split` again.** It assigns the halves by the place of an action in the tool list, which moved by four; `data/unseen/split.tsv` is kept as it is.
5. **Kinds of held-out cases the move touches** (derived from the tool list, the file was not opened): act cases of the 14 nix actions (valid through the alias table); cases that expect a question for `system` of a Flatpak action or for `all` of `upgrade_nix` (the engine no longer asks, a model may still); act cases of those actions that leave the flag out (the answer must now equal the default); none cases about a restart, a power off, the host name or the time zone (served now, the expected decline is wrong); cases of `list_apk_updates` (an answer with `refresh` true differs from one without).
6. **Easy acceptance file.** Its rule is every read that takes no required value. Three reads joined that group with this move and have no wordings in `data/cases/easy-2026-11-24.jsonl`: `list_apk_updates`, `list_flatpak`, `list_flatpak_updates`. Write three wordings each when the answers and the embedding rankings are recorded again (a request without a recorded ranking cannot be replayed), and raise the counts of `crates/evalrun/tests/easy_requests_replay.rs`.
7. **Blind wordings** for `poweroff`, and two more registers for `reboot`, `set_hostname` and `set_timezone`, are not written.

## 10. Against a daemon of v0.49.0 (the test machine)

No machine was contacted. From the code of both versions:

- **Works.** The login: the old daemon ignores `read_only` and `client` and gives a full session, which the assistant then uses for reads and changes (one login). Every action both versions have, with one exception below. Flatpak actions and `upgrade_nix` without a stated flag: the assistant sends ursine's typed action, which always carries the flag with its default.
- **The nix actions work after one refusal.** The old daemon does not know a `_nix` name and answers `invalid` "bad request line: unknown variant" without having run anything. The assistant then sends the same call under the older name and uses the older names for the rest of the chat (`Session::legacy_names`, a few lines; tested with a stand-in daemon). The daemon's reported version cannot be used to choose the names: both versions report 0.49.0.
- **Works differently.** `list_apk_updates`: the old daemon always refreshes the index, whatever `refresh` says, so the plain list changes a file there although the screen says it does not. The restore confirmation says that what else is deleted could not be read (the old dry run does not name it). `create_snapshot` asks for its typed word although the old daemon does not gate it.
- **Does not work.** `reboot`, `poweroff`, `set_hostname`, `set_timezone`: the old daemon refuses them as unknown, and the screen shows that refusal.

## 11. Checks run, and their limits

`cargo fmt --check` and `cargo clippy --workspace --all-targets` are clean. `cargo test --workspace` was run without the seven tests of section 9, item 3; everything else passes. No model server, daemon, container or machine was started or contacted. The gated strategy, the routed strategy and the encoder were not measured again; their tests pass, with the flag-gate tests moved to a flag ursine still requires (`enabled` of `set_wifi_enabled`).

## 12. On the base of 2026-11-24 (result pages and easy requests)

The branch was put on `baseline-bench` at `fc2c02b`, which had gained the result pages (`data/templates/results.json`) and the easy requests (`router::easy`, `router::named_read`, `data/cases/easy-2026-11-24.jsonl`). What the two pieces of work needed from each other:

- **The older name of a read still names it.** `named_read` compares a request with the words of an action's name. `generations` was the name of the read `generations`, and is not the name of `generations_nix` (the word `nix` is missing). The function now also takes the older names of the tool list (`aliases`), so `generations` and `nix generations` both name `generations_nix`. The easy file keeps the older names in its expected actions and loads through `evalrun::case::parse_case`; the replay gives the figures it gave on the base (trained model: 131 requests, 113 direct, 105 reads run, no answer missing).
- **Two router tests of the base say what the move changed.** `services` alone reaches the services by the scores (the firewall's sense of `service` no longer dilutes it), so it is no longer an example of a request the easy case rescues. "what time zone am I in" reaches the system module (section 3) and is no longer the example of a request nothing serves.
- **`data/templates/results.json`** names no nix action, so nothing was renamed. The four new actions are changes and the file holds reads only (a test says so). The reads the move touched (`list_apk_updates`, the Flatpak lists) are plain tables that need no hint.
- **Known messages of the daemon.** Both versions read plainly. No printer: v0.49.0 refuses with the `lpstat` message, which the table turns into "No printer is set up."; the main branch answers an empty list, which reads "printers: none". Theme not ready: both versions write "matugen palette not generated yet" (the main branch with the code `unavailable`), and the table turns it into its sentence. Tests: `crates/assistant/tests/round4.rs`, `crates/assistant/tests/ursine_main.rs`.
- **A question the catalogue no longer needs is not a missing value** (`evalrun::dialogue::asks_for_defaults_only`). The base lets the read `get_flatpak_info` be certain although it is in a similar pair (its partners all change something). With `system` optional, the development case `packages_flatpak-ask-getflatpakinfo-379`, frozen with the expectation "ask for `system`", now runs for the person's own installation, which is what section 6 says the product does. The simulator counted that as a certain call where a value is missing. It no longer does when the call is of the expected module, every parameter the case says to ask for is optional in the tool list, and the call leaves each of them out. A call that states such a value is counted as before. The limits of `direct_answers_replay.rs` are unchanged. This rule also applies to the blind wordings and changes no figure there (they hold no question cases).
- **One wrong read shown as certain was added on the held-out half**, for both recorded models: the blind wording `packages_flatpak-get_flatpak_info-terse` (right action, wrong arguments; the wording was not read). The same two things meet as in the development case above, and here the request does state something the answer leaves out, so it is counted. No test holds a limit for the held-out half; the tables under `results/dialogue/` and the note in `docs/designs/dialogue-result.md` show it.
- **The seven tests that open the held-out file** (section 9, item 3) were run with the whole suite on the combined branch, where running them is allowed, and pass: 636 tests pass, 2 are skipped by design (they need a real daemon and a model server). The family test proves the alias mapping on the frozen file. The file itself was not read, searched or shown.
- **Requests without a recorded answer** are what they were before the rebase: development 3, threshold half 3, held-out half 5, first live file 0, second live file 1, easy file 0, the same for both models.
- **The easy file and the new actions.** Its rule for changes is a fixed twenty, so no wording was added for `reboot`, `poweroff`, `set_hostname` or `set_timezone`. Its rule for reads now covers three more reads (section 9, item 6); they were not added, because a new request needs a recorded answer and a recorded embedding ranking.
