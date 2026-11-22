# Prompt tuning of the two steps (branch `fa-prompttune`)

Only `data/prompts/step1.txt` and `data/prompts/step2.txt` changed. The grader, the schemas, `data/tools.json`
and `evalrun` are untouched, so no Rust test changed (`cargo test --workspace` fails only on
`the_real_test_set_matches_its_recorded_hash`, as before). The work used the 200-case development file of this
worktree (the main branch has since grown to 340 cases; the figures below do not cover those).

## Method

- Split of `data/cases/dev.jsonl`, seeded draw over `family` (seed 20261122; 198 families, so nearly every case is its
  own family): tuning part 140 cases (100 `act`, 21 `none`, 19 `ambiguous`), check part 60 cases (40 `act`, 9 `none`,
  11 `ambiguous`). Both files live in the ignored `results/raw/`. `data/cases/test.jsonl` was never read or run.
- Scope change received during the work: wording does not make a small model decline or ask, and another agent moves
  both into code. So the iterations measured `act` cases only: module choice (step one), action choice and argument
  filling (step two). `none` and `ambiguous` are still reported.
- Models (one prompt text shared by all): Qwen3.5-2B (`q2b`), granite-4.0-h-1b (`gr`), LFM2.5-1.2B-Instruct (`lfm`);
  unseen at the end: Qwen3.5-0.8B (`q08`), Qwen3-1.7B (`q17`). Server settings as `bench/lib.sh`, answers forced to the
  schemas, seed and temperature as `evalrun`. Judged by the mean over the three tuning models.
- Speed was the limit. Five servers on four shared processors at once collapsed (0.2 tokens per second with spinning
  threads), which cost hours; after the coordinator's message every figure below was taken one `evalrun` at a time.
  Runs of the first four versions used one thread per server (the three at once, equal throughput to one after the
  other); the final runs used four. Timing was not measured. Every run file was checked for failed or timed-out
  requests: zero in all kept figures (`--timeout 900`); an early batch whose servers were not yet ready was deleted
  and rerun.
- Iteration set: to afford about 20 minutes per iteration, versions 0 to 6 were compared on "fast", every second
  `act` case of the tuning part (50 cases); kept versions were then run on all 140 tuning cases and on the 60
  check cases.

## Versions tried (fast set, 50 `act` cases, passes per model; mean of the three)

Step-one tokens are `usage.prompt_tokens` for the three models (Qwen3.5-2B / granite / LFM); the fixed part of
step two is the prompt without the action list, counted with each model's tokenizer.

| version | what changed | q2b | gr | lfm | mean act | module right (mean) | step one tokens | step two fixed tokens |
|---|---|---|---|---|---|---|---|---|
| v0 | first version, as committed | 28 | 27 | 18 | 46.0% | 70.7% | 272 / 267 / 297 | 105 / 101 / 103 |
| v1 | step one: one line per module with its verbs (install, remove, search...), `none` only if clearly unrelated | 30 | 33 | 19 | 54.7% | 80.0% | 341 / 334 / 366 | unchanged |
| v2 | v1 + "remove or uninstall", "forget" for connections, niri screenshots; step two: pick the action whose description does what is said, copy names exactly, a name field never holds a verb, add an optional parameter when implied | 33 | 35 | 18 | 57.3% | 82.7% | 361 / 354 / 388 | about 135 |
| **v3 (kept)** | v2 + AppArmor verbs, "a request about a package, service, file, profile, device or setting is never none", optional parameters left out unless the request says "preview" or "dry run" | 33 | 36 | 21 | **60.0%** | 85.3% | 376 / 369 / 403 | 141 / 135 / 140 |
| v4 | v3 with the generic modules (system, config, capabilities) moved to the end of the list | 33 | 36 | 19 | 58.7% | 84.0% | same | same |
| v5 | v3 + "dry run or preview only means dry_run true, really or for real means false" | 34 | 36 | 19 | 59.3% | 84.7% | same | +about 18 |
| v6 | v5 without the ask sentence | 32 | 35 | 22 | 59.3% | 84.7% | same | less |

v1 gave most of the gain (step one wording: +8.7 points on act, module right 70.7 to 80.0); v2 added step-two
rules (+2.6); v3 stopped the model from answering `none` for a request about the machine (+2.7). v4, v5 and v6 brought
nothing on the fast set, two in a row, so tuning stopped. On the three kept versions only v3 was run on the larger sets.
v0 and v3 on the fast set for the unseen models (taken from their full runs): Qwen3.5-0.8B 23 and 19 of 50,
Qwen3-1.7B 32 and 34 of 50; v6 gave 21 and 33.

## Kept version against the first version, tuning part and check part (v3 against v0, all 140 and 60 cases)

Percent of cases passed, per kind, mean of the three tuning models in the last column.

| set | model | v0 all | v3 all | v0 act | v3 act | v0 none | v3 none | v0 ambiguous | v3 ambiguous |
|---|---|---|---|---|---|---|---|---|---|
| tuning (140) | q2b | 64 (45.7%) | 61 (43.6%) | 46/100 | 57/100 | 17/21 | 4/21 | 1/19 | 0/19 |
| tuning | gr | 59 (42.1%) | 65 (46.4%) | 43/100 | 56/100 | 16/21 | 9/21 | 0/19 | 0/19 |
| tuning | lfm | 28 (20.0%) | 31 (22.1%) | 25/100 | 30/100 | 3/21 | 1/21 | 0/19 | 0/19 |
| tuning | mean | 36.0% | 37.4% | 38.0% | 47.7% | | | | |
| check (60) | q2b | 29 (48.3%) | 27 (45.0%) | 22/40 | 25/40 | 7/9 | 2/9 | 0/11 | 0/11 |
| check | gr | 30 (50.0%) | 26 (43.3%) | 18/40 | 23/40 | 9/9 | 3/9 | 3/11 | 0/11 |
| check | lfm | 11 (18.3%) | 14 (23.3%) | 10/40 | 14/40 | 1/9 | 0/9 | 0/11 | 0/11 |
| check | mean | 38.9% | 37.2% | 41.7% | 51.7% | | | | |

The gain on `act` is the same size on the tuning part (+9.7 points) and on the check part (+10.0 points), so it is
not fitted to the tuning cases. The price: the overall figure does not rise, because v3 almost never declines any
more (`none` for Qwen3.5-2B and granite on the 200-case file: 49 of 60 declines right with v0, 18 of 60 with v3). If the
decline moves into code, the fall of `none` is irrelevant and the `act` gain stands; if it stays in the prompt, v3 is
the wrong text for it (see "What only training or a design change can fix").

## Final figures, full development file (200 cases), v3 against v0

| model | v0 total | v3 total | v0 act | v3 act | module right on act, v0 / v3 | none v0 / v3 | ambiguous v0 / v3 | tuned on it |
|---|---|---|---|---|---|---|---|---|
| Qwen3.5-2B | 93 | 88 | 68/140 | 82/140 | 109 / 120 | 24 / 6 | 1 / 0 | yes |
| granite-4.0-h-1b | 89 | 91 | 61/140 | 79/140 | 96 / 121 | 25 / 12 | 3 / 0 | yes |
| LFM2.5-1.2B | 39 | 45 | 35/140 | 44/140 | 86 / 101 | 4 / 1 | 0 / 0 | yes |
| Qwen3.5-0.8B | 56 | 52 | 56/140 | 48/140 | 108 / 110 | 0 / 0 | 0 / 4 | no |
| Qwen3-1.7B | 92 | 82 | 72/140 | 71/140 | 108 / 109 | 20 / 11 | 0 / 0 | no |

Check part alone for the two unseen models (the brief asks for it): Qwen3.5-0.8B 20/60 (v0) and 20/60 (v3), `act`
20/40 and 17/40; Qwen3-1.7B 30/60 and 25/60, `act` 25/40 and 22/40.

Reading: on the three models it was tuned on, the prompt raises correct `act` answers by 9 to 18 cases of 140 and the
module choice by 11 to 25. On the two unseen models module choice improves by only 1 to 2 cases and `act` does not
improve (0.8B loses 8, 1.7B loses 1). The prompt is therefore partly specific to the three models; do not expect the
gain to carry to a new model without retuning. For 0.8B the loss is a rise of `act` cases answered with
`{"ask": ...}` (4 to 30 cases): the step-two rule "never invent a value, ask" combined with "copy names exactly" makes it
ask; these cases would be handled by the code that decides asking. Without them 0.8B's wrong modules fall from 29 to 14.

Request tokens: step one 376 / 369 / 403 for the three tuning models (limit about 400: the LFM figure is 3 over), 364 to
367 for the two others; fixed part of step two 135 to 141 (limit 200). Step two with the action list averages 347
to 433 across models.

## Order sensitivity of step one (same prompt, module list reversed, `none` kept last; fast set, 50 cases)

| model | decisions that change | passes, original order | passes, reversed |
|---|---|---|---|
| Qwen3.5-2B | 7 of 50 | 33 | 33 |
| granite-4.0-h-1b | 5 of 50 | 36 | 35 |
| LFM2.5-1.2B | 12 of 50 | 21 | 16 |

Moving the three generic modules to the end (v4) changed the totals by 0 to -2. LFM2.5 is the most order-dependent;
earlier runs showed it picks `system` (listed first) for requests it does not understand. Order is a minor lever
here, but a prompt tuned on one order carries about 10 to 24 percent noise in the module choice.

## Accuracy per module (`act` cases, three tuning models pooled, tuning and check parts together; passes over cases)

| module | v0 | v3 | | module | v0 | v3 |
|---|---|---|---|---|---|---|
| apparmor | 21/36 | 27/36 | | packages_apk | 13/39 | 19/39 |
| bluetooth | 3/15 | 8/15 | | packages_flatpak | 12/39 | 13/39 |
| booster | 3/12 | 4/12 | | packages_nix | 13/39 | 17/39 |
| config | 0/12 | 0/12 | | printers | 15/24 | 14/24 |
| crontab | 5/6 | 5/6 | | scanners | 3/9 | 8/9 |
| disks | 15/21 | 15/21 | | services | 8/21 | 8/21 |
| firewall | 13/36 | 15/36 | | snapshots | 9/24 | 12/24 |
| logs | 0/12 | 2/12 | | system | 1/6 | 1/6 |
| network | 10/27 | 12/27 | | theming | 3/6 | 3/6 |
| niri | 0/9 | 0/9 | | users | 17/27 | 22/27 |

The lift sits in the package modules, apparmor, bluetooth, scanners, users and snapshots. Nothing moved for `config`,
`niri`, `logs`, `system`, `services`, `disks` and `theming`; a prompt line per module cannot reach them (below).

## Remaining failure classes (v3, three tuning models, tuning and check parts; counts of failed cases)

`act` wrong module 73, wrong action 63, wrong arguments 73, answered with ask or decline 6; `none` answered with an
action 71; `ambiguous` answered with an action 89 (the model never asks; 1 case wrong module).

1. **Module name not in the request** (73). `uninstall htop` is `packages_nix` for the model (expected `packages_apk`; the request
   names no manager, so the expected answer is arbitrary); `ursine should stop managing the network, disable that
   module` goes to `network` (expected `config`: the daemon's own switch); `install ripgrep` is `packages_nix`.
2. **Wrong action inside the right module** (63). `build the booster images in universal mode` gives
   `booster_regenerate` (expected `booster_config_set`); `uninstall htop` gives `apk_remove_regex` with `dry_run: true`
   (expected `remove_apk`); `trim my nix profile history to the 7 newest generations, really delete the rest` gives
   `wipe_history` (expected `prune_generations`).
3. **Argument shape** (73). `niri screenshots should go to ~/Pictures/niri`: model `"value": "~/Pictures/niri"`, expected an
   object `{"path": ...}`; `remove partition 1 from /dev/sdd`: `"confirm_device": "sdd"`, expected `/dev/sdd`;
   `upgrade all nix packages whose name matches ^rust`: adds `"dry_run": true` nobody asked for (a side effect of the "preview"
   rule; v5 tried to fix it and did not).
4. **Declines of real requests** (6 with v3): `clean the profile /etc/apparmor.d/usr.bin.tmux in place` and
   `create the registry shortcut small for github:NixOS/nixpkgs/nixos-unstable-small` answered `none`.
5. **Never asks** (89 `ambiguous`): `open a port in the public zone` gives `add_firewall_port` with `"port": "80"`;
   `disable a module in the daemon` gives `set_module_switch` with `"module": "config", "value": "auto"`; `switch a profile to
   enforce mode` gives `niri` and `get_niri_config`.
6. **Never declines** (71 `none`): `create a new group called builders` gives `list_groups`; `downgrade the linux kernel to the
   previous release` gives `list_nix_repositories`; `flash a new iso onto this usb stick` gives `list_flatpak`.

## What only training or a design change can fix

- **Decline and ask are decisions the schemas make easy to skip.** Step one's schema contains `none`, but the models
  prefer a real module whenever one is not clearly wrong (the prompt moved `none` from 82% to 30% of the cases it
  should win for the two models that decline at all, while `act` rose: the two aims pull in opposite directions in prose). Decline by the
  margin of the module probabilities and ask by a check of the argument against the request are better than wording.
  Step two's `{"ask": ...}` form is not selected by a model that has just read an action list: 0 of 30 `ambiguous`
  cases for four of five models.
- **Argument shapes that no description teaches.** `value` as an object with a key (`{"path": ...}`), `keys` as an object,
  device paths with the `/dev/` prefix, `ports` as `7777/udp`: the model needs examples per action or training; the
  descriptions in `data/tools.json` carry the shape for few actions only. A rendering change of the action list (an
  example value per object parameter) would help, but costs tokens on every call; it was not tried for lack of
  time, and nothing in the measured failures shows which parameters need it more than a data check of `tools.json`.
- **Module routing that depends on knowledge of the daemon.** `config` (0 of 12) and `niri` (0 of 9) never pass: a request
  to switch one of the daemon's modules is a `config` action whose argument is a module name, and the model sends it to
  the module named in the request. The `system`, `logs`, `services`, `disks` and `theming` figures did not move. A model
  of this size does not learn from a one-line description which of two overlapping modules is "the daemon's own"; examples
  from training would.
- **Ambiguous module names with no cue** (`uninstall htop`: apk or Nix) have no correct answer in the request; a default
  or an `ask: manager` is a design choice. Tools whose names carry the manager (`remove_apk`, `remove` for Nix) make the
  small model copy the wrong family; unique action names across the modules (`remove_nix`) would reduce wrong actions in
  the package modules.
- **Prompt text does not carry to a new model** (above): the unseen 0.8B and 1.7B models gain nothing on `act`.

## Reproducing

`results/raw/` is ignored by git; the scripts used (`split.js`, `run2.sh`, `sum.js`, `agg.js`, `final.js`, `seq.sh`) were
local helpers. The first-version prompts are `git show baseline-bench:data/prompts/step1.txt` and `step2.txt`. Raw run
files hold every answer and the token counts.

## Status on the main branch (2026-11-22)

Not adopted as the default prompts. Version v3 raises correct actions on the three models it was tuned on (68 to 82, 61 to 79, 35 to 44 of 140) but it does not transfer to two unseen models, and its rule "a machine request is never none" cuts correct declines from 49 of 60 to 18 of 60 on the two best models, so overall totals fall for Qwen3.5-2B (93 to 88) and Qwen3-1.7B (92 to 82). The texts are kept under `data/prompts/candidates/v3/` for a combined test with declining and asking done in code.
