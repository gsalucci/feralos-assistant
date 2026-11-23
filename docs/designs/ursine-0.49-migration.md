# Move from ursine v0.48.0 to v0.49.0

Branch `fa-ursine049`, based on `baseline-bench`. `vendor/ursine` is now at tag `v0.49.0` (commit `bc7f8ce`). Nothing here read, ran or changed `data/cases/test.jsonl`, its hash file or its run log.

## 1. What the move did

| Item | Before | After |
|---|---|---|
| Actions in `data/tools.json` | 142 | 143 (`list_scanners` added: 0.49.0 serves it) |
| Parameters in the tool list | 181 | 185 (`name` on three user actions, `template_vars` on `apparmor_easyprof`) |
| Actions with the `destructive` mark | 46 | 46 (the same 46) |
| Actions with the `read_only` mark | 50 | 52 (`list_scanners` and `scan_bluetooth` added) |
| Answer schema files changed | | `data/schemas/users.json`, `scanners.json`, `apparmor.json` |

`cargo run -p toolgen -- --ursine vendor/ursine --out data` regenerates all of it, and a test fails when the committed files differ.

### Diff of the tool list, by meaning

- `list_scanners` (module `scanners`): new entry, read only. In 0.48.0 it was declared but no handler served it, so `toolgen` listed it in `EXCLUDED`; that list is now empty.
- `delete_user`, `set_password`, `set_groups`: `uid` is optional, new optional `name`; new field `exactly_one: ["uid","name"]` (see 3). `delete_user.remove_files` is optional (default `false`, was required).
- `apparmor_easyprof`: new optional `template_vars` (list of strings, each `@{NAME}=VALUE`).
- `list_apk_updates`: description now carries upstream's added sentence ("Not read-only: the handler runs `apk update` first..."). This text goes into the prompts, so the model sees a longer description.
- `scan_bluetooth`: `read_only` changed from false to true. See 2.
- No other entry changed: no module, name, type or other flag differs.

## 2. Lists removed in favour of ursine's own

- `toolgen`: the hand-made list `READ_ONLY` (49 names) is deleted, and so is the reader of `ursinectl`'s `is_destructive` (`read::destructive`, which parsed `cli.rs`). `read_only` is now `Effect::ReadOnly` and `destructive` is `Gate != Never` from `ursine_api::catalogue::ACTIONS`. The two marks cannot both be true (checked at generation).
- Kept: `data/destructive-additions.json` (`reload_firewall`, `set_groups`), joined to ursine's 46 in `assistant::catalog` as before, for 48.
- Tests that hold the two sets to ursine (`crates/assistant/tests/ursine_049.rs`): the read-only set equals ursine's for every action; the destructive set equals ursine's plus exactly the file's entries; and an entry that ursine starts to mark itself fails the test (it is then stale and must go). `crates/toolgen/tests/ursine_049.rs` holds the tool list's own marks to the catalogue.

**Decision for the orchestrator: `scan_bluetooth`.** The old hand-made list left it out on purpose ("switches adapter discovery on"). Ursine's catalogue calls it read only ("discovery only: no pairing, trust or config state is written"). The task said the project's set must equal ursine's, so it is now a read: the assistant runs it without a confirmation, and the templates lost its consequence line and its readback (the data rules require that for a read). Reversing it means a project-side exception list, which is the kind of hand-made copy this move removed.

## 3. The three user actions

- The tool list and the answer schemas hold `uid` and `name`, both optional, plus `exactly_one`. ursine's types accept both and neither; its daemon (`resolve_uid`, `users/mod.rs:122`) answers `invalid` to both and to neither. `toolgen` holds that fact in `EXACTLY_ONE` and fails when the doc comment of `uid` stops saying "not both".
- Refused, in the layers the project already has: the grader (`evalrun::grade::understand`, so an answer with both or neither is `invalid`), `Catalog::to_action` (used when the guided form finishes), and grounding (`ground::evaluate`: both said means nothing of the pair is sent and the person is asked once; neither said means one question).
- Grounding no longer turns a name into a number. Before, a user's number was "said" by the user's name through the system list. Now `uid` is grounded only by a number the person wrote, and `name` only by the name the person wrote (shape `username`).
- Sentence: one per way of naming the user, chosen by the argument given (`sentence_by` in the language file): "Delete the user {name} {remove_files}" or "Delete the user with the number {uid} {remove_files}", and the same shape for the other two. Only what was given is shown, never a placeholder for the other. With a number and the system user list available, the login name read from the system is shown beside it, marked as read from the system; what is sent to ursine is exactly what the person gave.
- Guided form: one question, "Which user? Type the login name, or the number of the account." It is not optional. A number goes to `uid` (range from 1000, and it must be listed when the system can list users); any other text goes to `name` (it must be a listed name when the system can list users; two look-alike names are refused as before). The list is not offered as numbered options for this question, because a typed number is an account number here, not a place in the list.
- `remove_files` is optional with default `false`: it has a "Not set" line and a consequence line for "unset".
- Places that planned "look up the user's number first": `docs/designs/interaction-contract.md` line 702 (defence 1 says code fetches a user's number for a name); I added a one-line note there and rewrote nothing else. In code, only the grounding branch described above did it. The injection report (`docs/designs/injection-report.md`) was regenerated: all 70 cases still end as expected; the two user-picking cases in `crates/evalrun/src/injection/cases.rs` were rewritten for the new flow (they would otherwise pass without testing their property, because the list position answers they typed are no longer read).

## 4. Development cases changed (`data/cases/dev.jsonl`)

No development request gives a user by login name: all five act cases for these actions say `uid` followed by a number, and the expected arguments match. Nothing assumed a number where the request gives a name. Two cases ask which user, and that ask now has two right answers:

| Case identifier | Request | Expected before | Expected after |
|---|---|---|---|
| `users-ask-delete-user-164` | remove an account for good, files included | `ask: ["uid"]` | `ask: ["uid"]` or `ask: ["name"]` |
| `users-ask-setgroups-413` | put someone into the groups wheel and lp | `ask: ["uid"]` | `ask: ["uid"]` or `ask: ["name"]` |

Left alone, for the orchestrator: `users-ask-deleteuser-411` ("delete the account with uid 1020", `ask: ["remove_files"]`). Since `remove_files` now has a default, an action with `remove_files: false` is arguably right too; whether to keep the ask is a product decision. `users-ask-set-password-165` (ask for `new_password`) is unaffected.

`data/cases/dev-router-decisions.tsv` was rewritten (`WRITE_GOLDEN=1`): the keyword router's scores moved slightly because tool descriptions changed and one action was added. Of 388 decisions, one changed: `none-list-the-files-187` went from module `apparmor` to `decline`, which is the right answer for that none case. No other route changed.

## 5. Which kinds of held-out cases are affected

Derived from the development file and the action list only; the held-out file was not opened.

1. Act cases for `delete_user`, `set_password`, `set_groups` that give the number: still valid, expected arguments unchanged. Their family labels are unchanged too, because `identifying` stays `uid` for these three (the first required parameter, a group of `exactly_one` counting through its first member).
2. Act cases for those actions that give a login name: not possible in the old file unless the case expected an ask; with 0.49.0 the right answer is an action with `name`. If any such case exists it needs its expected arguments changed to `name` (and its family becomes `users/<action>/-/<request>`, since the identifying value is absent).
3. Ask cases `ask: ["uid"]` (request names no user): a model may now also ask for `name`; the development file got the second accepted ask, the held-out file would need the same.
4. `delete_user` act cases that do not mention `remove_files` in their expected arguments: the grader used to leave a required parameter that a case does not mention unchecked; now the parameter is optional, so the answer must equal the default (`false` or absent). A request that wants the files deleted but whose case omits `remove_files` would fail.
5. Ask cases `ask: ["remove_files"]` (development example 411): with a default, a model that acts with `remove_files: false` is arguably right; the case says ask.
6. None cases whose request is about finding scanners on the network (`list_scanners` now exists): the right answer is no longer a decline. The development file has no such case. The unseen wordings (`data/unseen/wordings.jsonl`) have none for `list_scanners` either, so `dialogue_sim.rs` still counts 142 actions covered of 143.
7. Cases about bluetooth scanning: no change in expected answers; only the confirmation behaviour of the assistant changes (see 2).
8. `apparmor_easyprof` cases: the new optional `template_vars` does not change an expected answer that omits it.

Measurement code that still treats only `required` parameters as ones to ask about (`evalrun::gated`): I made the span check and the "drop optional arguments the request does not mention" step treat the group `uid`/`name` as required, and left the null gate alone (`{"uid": null, "name": "bob"}` would be turned into an ask for `uid`). The gated strategy was not measured again; no model was started.

## 6. The statements of `docs/ursine-issues/upstream-changes.md`, checked in the submodule

Confirmed by reading `vendor/ursine` at `v0.49.0` (tag commit `bc7f8ce`), and by tests that deserialize through `ursine_api::Action`:

- Protocol version 7 unchanged (`envelope.rs:22`); `error.rs` and `envelope.rs` do not differ between the tags.
- No action variant was added, removed or renamed: 143 variants in both tags. The tool list changes by one because 0.49.0 now serves `list_scanners` (the document states that in its table; the headline "no action added" is true of the types, not of the list this project builds).
- `delete_user`, `set_password`, `set_groups`: `uid` optional, new optional `name`, exactly one (`resolve_uid`: both answers `invalid` "pass either uid or name, not both", neither answers `invalid`, an unknown name answers `not_found`, a name that fails `validate_username` answers `invalid`). `new_password` unchanged and required. The system-user check (`reject_system_uid`, uid 1000 to 59999) still runs after the name is resolved, which the document does not say.
- `remove_files` has `#[serde(default)]`; omitted means `false`.
- `apparmor_easyprof.template_vars`: list of strings, default empty, each entry checked by `validate_template_var` (`@{NAME}=VALUE`, name of letters, digits or `_`, no `=` in the value, no quote, no `../`); a bad entry answers `invalid`. The document says "malformed entry answers invalid": confirmed, with those exact rules.
- The catalogue: `ACTIONS` has 143 rows; each row has name, module, effect, gate, parameters with `required`; `Action::is_read_only`, `is_destructive`, `spec` exist in `ursine-api` (`catalogue.rs`); `ursinectl`'s `is_destructive` now calls `action.is_destructive()` (`cli.rs:354`); the subcommand `actions` with a `--json` flag exists (`cli.rs:180`; the flag is read anywhere in the arguments); the schema name is `ursine.actions/1` (`catalogue.rs`).
- The destructive set is the same as in 0.48.0: the tool list's `destructive` mark is identical for all 142 old actions before and after the move (46 each), and `create_snapshot` is `Gate::Never`.
- `list_apk_updates` is `Effect::Mutating` and its doc comment says it runs `apk update`.
- `list_scanners` is handled (`scanners/mod.rs:22`, one added line).

Corrected:

- "tag v0.49.0 plus four commits that only touch continuous integration and the changelog": the four commits after the tag touch the continuous integration file, `AGENTS.md`, `docs/TASKS.md`, `handoff/latest.md`, `nix/binary.nix` (the release pin), `scripts/static-check.sh`, `state/session-state.json` and a memory file. None touches `src`, so nothing in the interface differs between the tag and `origin/main`.
- The document's "read-only" claims cover only `list_apk_updates`. Ursine's catalogue also marks `scan_bluetooth` read only, which the project had kept out of its read-only list on purpose (see 2).
- The "Short answer" implies the set of actions is unchanged. For this project it is not: 142 became 143.

Not verified here (no daemon was run, and I did not read each handler): the niri, flatpak, theme, firewall, service, `prune_generations`, apparmor profile and cleanprof, `restore_snapshot`, btrbk and `format_disk` behaviour rows, and the statement that the old `ursinectl` and the graphical frontend agree on the optional `uid`.

## 7. Daemon failures expected by the held-out list

`data/cases/test-expected-daemon-failures.txt` names 14 case identifiers. By the defect each identifier's comment names, against `docs/ursine-issues/status.tsv` (the cases themselves were not opened):

| Case identifiers | Defect named | Issue | Status in `status.tsv` | Shrinks? |
|---|---|---|---|---|
| `firewall-defaultzone-003`, `-004` | `--permanent` passed with `--set-default-zone` | 14 | fixed (`e4fcb7e`), "not re-run" | likely yes, after a real run |
| `niri-section-011`, `-013` | niri writes: bare words, `xcursor-size`, key dialect | 19 and 20 | fixed (`c017a9f`, `e4fcb7e`); 19 "not re-run" | likely yes, after a real run |
| `theming-apply-601`, `-602`, `-603`, `theming-get-005`, `-006`, `-007`, `-008`, `-011` | no palette on a fresh desktop | 21 | fixed only for the matugen provider (`dc7545e`); other providers still answer `internal` | not certain: with matugen the call now answers typed `unavailable`, which is still not a success; the list needs the provider of the test machine |
| `apparmor-cleanprof-019` | `aa-cleanprof` asked a question | 23 | fixed (`e4fcb7e`), runs `-s --no-reload` | likely yes |
| `apparmor-easyprof-024` | `policy_groups` need a template variable argument | 27 | fixed (`51a470b`), `template_vars` added | only if the case's expected action passes `template_vars`; a case written for 0.48.0 omits it and its groups still need `@{APPNAME}`, so it may still fail |

All 14 identifiers name defects that the status file marks fixed. Five are clear candidates for leaving the list (the two firewall, the two niri and the cleanprof case). Nine depend on facts I cannot read: the eight theming identifiers on the provider of the test machine, and the easyprof identifier on whether the case passes `template_vars`. None of this was re-run against a real daemon: the status file says "not re-run" for most. The orchestrator decides the list after a real run.

## 8. Checks run, and one limit

`cargo build`, `cargo fmt --check`, `cargo clippy --workspace --all-targets` are clean. `cargo test --workspace` was run with these seven tests skipped, because each opens `data/cases/test.jsonl` or its hash file: `real_cases_are_well_formed`, `real_stored_families_equal_the_computed_ones`, `real_files_share_no_family_template_or_request`, `real_files_hold_their_shares`, `the_real_test_set_matches_its_recorded_hash` (all in `acceptance_testset.rs`), `old_case_lines_still_load` (`module_ask.rs`) and `every_case_of_both_files_expands_to_at_least_one_probe_or_is_a_none_case` (`case_validation.rs`). Everything else passes. `crates/evalrun/tests/dev_cases.rs` repeats the first, second and fourth of those over the development file only. The orchestrator must run the seven skipped tests where reading the held-out file is allowed. The one most likely to need attention is the family check: families for held-out cases of the three user actions were kept stable by keeping `identifying` as `uid`, but a held-out case that names a user by login name would now compute a different family.

Not done: no real model, daemon or container was started, the three measurement tables were not re-run, and `data/unseen/wordings.jsonl` was not extended for `list_scanners`.
