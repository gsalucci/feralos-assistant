# Baseline result on the held-out file (2026-11-23)

`data/cases/test.jsonl` (596 cases: 370 `act`, 100 `none`, 126 `ambiguous`; sha256 `1e018893a179ab6fe15896763d44556106d46c51a1ec6e2f342aac77a0da0d7d`, recorded in `data/cases/test.sha256`) was frozen in commit `91f1570`, after the settings were fixed from the development file alone (`docs/designs/routed-strategy.md`, section "Settings fixed before the held-out run"). One run per model, strategy `routed`, text `full`, threshold 4.5, gates `span,optional`, ask-which-module `group:0.7:1.0`, default step-two prompt, thinking off, answer forced to the schema, temperature 0, fixed seed, `--timeout 900`. No run was repeated: every run file has 596 records and no failed or timed-out request (no empty step-two answer for a sent request; the few `invalid` records are model answers that ran into the token limit). `data/cases/test-runs.log` holds ten lines, one per run (eight `routed`, two `two_step`).

Where the runs happened: six `routed` runs on `medion` (Qwen3-1.7B, Qwen3-0.6B, Hammer 2.1, granite-4.0-h-1b, granite-4.0-1b, Qwen3.5-2B), the rest on `xps9700` (Qwen3.5-0.8B, xLAM-2-1B, and the two plain `two_step` runs), because the owner announced a reboot of `medion`. Accuracy does not depend on the server. Run files, reports and each box's log line: `results/final/test/`; tables as printed by `node bench/final-tables.ts results/final/test data/cases/test.jsonl <models dir>`: `results/final/tables.md`.

Stated gaps of the held-out file: 63 of the 529 action cases across both files were never run on any machine for lack of hardware (bluetooth 26, network 14, flatpak 11, system 7, printers 2, AppArmor 2, nix 1), and 14 held-out cases (`data/cases/test-expected-daemon-failures.txt`) are right cases that fail on the real daemon today. Those 14 stay in the file as right answers; Hammer 2.1 passes 12 of them.

## The table

Intervals are Wilson 95 percent. "Development figure": the same model on the development file, with the configuration named; only the first row is the final configuration. Rows two and three used the same ask rule but threshold 5.0 (`results/xask/`, 388 cases); Hammer is `results/routed-stemmer/` (340 cases, no module ask, threshold 5.0); the last four are the first `routed` table (340 cases, older router, no module ask), so their drop or gain is not comparable and is shown only so that a figure exists.

| model | MiB | overall | act (370) | none (100) | ambiguous (126) | of it module asks (24) | of it parameter asks (102) | verdicts | development figure |
|---|---|---|---|---|---|---|---|---|---|
| Hammer2.1-1.5b.IQ4_XS | 860 | 383/596 (64.3%; 0.603 to 0.680) | 248 (67.0%; 0.621 to 0.716) | 73 (73.0%; 0.636 to 0.807) | 62 (49.2%; 0.406 to 0.578) | 12 | 50 | wrong_kind 141, wrong_arguments 47, wrong_module 16, wrong_action 9 | 206/340 (60.6%), no module ask, threshold 5.0 |
| Qwen3-1.7B-IQ4_XS | 964 | 371/596 (62.2%; 0.583 to 0.660) | 242 (65.4%; 0.604 to 0.701) | 73 (73.0%) | 56 (44.4%; 0.361 to 0.532) | 12 | 44 | wrong_kind 149, wrong_arguments 47, wrong_module 17, wrong_action 12 | 248/388 (63.9%), the final configuration |
| granite-4.0-h-1b-IQ4_XS | 789 | 363/596 (60.9%; 0.569 to 0.647) | 227 (61.4%; 0.563 to 0.662) | 73 (73.0%) | 63 (50.0%; 0.414 to 0.586) | 12 | 51 | wrong_kind 152, wrong_arguments 43, wrong_action 22, wrong_module 15, invalid 1 | 198/340 (58.2%), older router |
| Qwen3.5-2B-IQ4_XS | 1119 | 363/596 (60.9%; 0.569 to 0.647) | 230 (62.2%; 0.571 to 0.670) | 73 (73.0%) | 60 (47.6%; 0.391 to 0.563) | 12 | 48 | wrong_kind 143, wrong_arguments 54, wrong_action 19, wrong_module 16, invalid 1 | 194/340 (57.1%), older router |
| xLAM-2-1B-fc-r-Q4_K_M | 940 | 361/596 (60.6%; 0.566 to 0.644) | 216 (58.4%; 0.533 to 0.633) | 73 (73.0%) | 72 (57.1%; 0.484 to 0.654) | 12 | 60 | wrong_kind 134, wrong_arguments 52, wrong_action 30, wrong_module 17, invalid 2 | 200/340 (58.8%), older router |
| granite-4.0-1b-IQ4_XS | 894 | 359/596 (60.2%; 0.563 to 0.641) | 228 (61.6%; 0.566 to 0.664) | 73 (73.0%) | 58 (46.0%; 0.376 to 0.547) | 12 | 46 | wrong_kind 151, wrong_arguments 53, wrong_action 19, wrong_module 14 | 193/340 (56.8%), older router |
| Qwen3-0.6B-IQ4_XS | 351 | 313/596 (52.5%; 0.485 to 0.565) | 193 (52.2%; 0.471 to 0.572) | 73 (73.0%) | 47 (37.3%; 0.293 to 0.460) | 12 | 35 | wrong_kind 159, wrong_arguments 61, wrong_action 46, wrong_module 16, invalid 1 | 211/388 (54.4%), threshold 5.0 |
| Qwen3.5-0.8B-Q4_K_M | 508 | 303/596 (50.8%; 0.468 to 0.548) | 186 (50.3%; 0.452 to 0.553) | 73 (73.0%) | 44 (34.9%; 0.272 to 0.436) | 12 | 32 | wrong_kind 189, wrong_arguments 55, wrong_action 34, wrong_module 13, invalid 2 | 173/340 (50.9%), older router |

Drop from development to held-out where the configuration is comparable: Qwen3-1.7B 63.9 to 62.2 percent, Qwen3-0.6B 54.4 to 52.5 percent: under two points, inside the intervals. The overall figure hides an exchange (see "What the held-out figures say"): `act` fell, `none` rose.

All eight models decline the same 73 of 100 `none` cases and answer the same 12 of 24 module asks: those are decided by the router, no model is involved.

## Routed against plain two_step, held-out file

Same 596 cases, exact McNemar test on the paired verdicts (`evalrun gates pairs` gives the same gained and lost counts):

| model | plain two_step passes | routed passes | gained by routed | lost by routed | p | plain act / none / ambiguous | routed act / none / ambiguous |
|---|---|---|---|---|---|---|---|
| Qwen3-1.7B-IQ4_XS | 289 (48.5%) | 371 (62.2%) | 122 | 40 | < 0.0001 | 223 / 66 / 0 | 242 / 73 / 56 |
| Qwen3-0.6B-IQ4_XS | 206 (34.6%) | 313 (52.5%) | 136 | 29 | < 0.0001 | 163 / 43 / 0 | 193 / 73 / 47 |

The harness adds 82 passes to the 1.7B model and 107 to the 0.6B model on held-out data. The plain strategy passes none of the 126 `ambiguous` cases (it has no way to ask which module is meant and never asked for a parameter that was right); `routed` passes 56 and 47. On `act`, routed gains 19 and 30. The gain is real on unseen requests and is larger for the smaller model.

## The best model against each other model (routed)

Best by passes: Hammer 2.1 1.5B IQ4_XS (383). Exact McNemar test on the paired verdicts:

| other model | other passes | cases Hammer gains | cases Hammer loses | p |
|---|---|---|---|---|
| Qwen3-1.7B-IQ4_XS | 371 | 34 | 22 | 0.1409 (tied) |
| granite-4.0-h-1b-IQ4_XS | 363 | 47 | 27 | 0.0265 |
| Qwen3.5-2B-IQ4_XS | 363 | 48 | 28 | 0.0286 |
| xLAM-2-1B-fc-r-Q4_K_M | 361 | 44 | 22 | 0.0092 |
| granite-4.0-1b-IQ4_XS | 359 | 48 | 24 | 0.0063 |
| Qwen3-0.6B-IQ4_XS | 313 | 81 | 11 | < 0.0001 |
| Qwen3.5-0.8B-Q4_K_M | 303 | 98 | 18 | < 0.0001 |

Seven comparisons are made, so a p near 0.03 is weak evidence of a real gap; only Qwen3-1.7B is tied with Hammer in any case.

## Accuracy per module, Hammer 2.1 (information only, 12 to 52 cases each)

apparmor 31/34, bluetooth 19/29, booster 7/15, capabilities 4/12, config 7/18, crontab 11/15, disks 8/22, firewall 19/28, logs 6/17, network 13/27, niri 8/16, packages_apk 33/52, packages_flatpak 23/37, packages_nix 28/41, printers 19/25, scanners 15/17, services 8/17, snapshots 17/24, system 6/15, theming 13/13, users 15/22. The weak ones (booster, capabilities, config, disks, system, logs, network) are the modules with short, abstract requests or words shared with other modules; the intervals are wide (full list with intervals: `results/final/tables.md`).

## The router alone on the held-out file

`evalrun gates router-eval data/cases/test.jsonl full 4.5 group:0.7:1.0` (file `results/final/router-alone-test.txt`), no model, 596 cases, next to the development file (388 cases) at the same settings:

| | held-out | development |
|---|---|---|
| `act`: module right | 306 of 370 (82.7%) | 148 of 159 (93.1%) |
| `act`: other module | 19 (5.1%) | 1 |
| `act`: wrongly declined | 44 (11.9%) | 10 (6.3%) |
| `act`: wrongly turned into a module ask | 1 | 0 |
| `none`: declined | 73 of 100 | 63 of 100 |
| `none`: wrongly turned into a module ask | 3 | 1 |
| parameter ask: reaches the right module | 95 of 102 | 93 of 102 |
| module ask with the right set | 12 of 24 (50%) | 16 of 27 (59%) |
| decisions right | 486 of 596 (81.5%) | 320 of 388 (82.5%) |

## Speed and memory (copied, not measured again)

From `docs/designs/routed-strategy.md`, "Speed detail", measured on the Ryzen 9 5900X machine, container pinned to processors 0-3, 4 threads, the recommended server line of `server-tuning.md` (states on disk, `--cache-ram 0`, `-c 1024`), 68 development cases, three repeats, default prompt cache for accuracy. The machine was not quiet (one-minute load about 2.9 before each run, up to 4 to 7 during); one run per limit; the figures were taken with the earlier router version, but the model call is the same, so they are indicative, not a measurement of the final configuration, and nothing here was measured on a slower processor or on a 4 GB machine.

| model | median s per request | prompt tok/s | generation tok/s | peak MiB | state files MiB | 1200m limit | 800m limit |
|---|---|---|---|---|---|---|---|
| Hammer2.1-1.5b.IQ4_XS | 0.94 | 43 | 36 | 1039 | 141 | survives, 0.96 s | not run |
| Qwen3-1.7B-IQ4_XS | 0.81 | 40 | 34 | 1222 | 563 | survives, 0.85 s | stalls |
| granite-4.0-h-1b-IQ4_XS | 0.98 | 54 | 35 | 1100 | 2366 | survives, 0.97 s | not run |
| Qwen3.5-2B-IQ4_XS | 1.17 | 44 | 28 | 1396 | 871 | survives, 1.90 s | not run |
| xLAM-2-1B-fc-r-Q4_K_M | 0.89 | 62 | 35 | 1119 | 144 | survives, 0.95 s | not run |
| granite-4.0-1b-IQ4_XS | 0.84 | 50 | 34 | 1083 | 402 | survives, 0.83 s | not run |
| Qwen3-0.6B-IQ4_XS | 0.44 | 65 | 70 | 570 | 563 | survives, 0.47 s | survives, 0.43 s |
| Qwen3.5-0.8B-Q4_K_M | 0.56 | 90 | 50 | 762 | 871 | survives, 0.56 s | survives, 0.57 s |

## What to take

**For a machine with 4 GB of memory: Hammer 2.1 1.5B `IQ4_XS`.** It has the most passes (383 of 596, 64.3 percent), it is tied with Qwen3-1.7B (p 0.14) and significantly ahead of the other five, and among tied models the decision rule of the baseline design takes the one with the lowest memory: 860 MiB file, 1039 MiB peak, 0.94 s per request, 141 MiB of saved states, survives a 1200 MiB limit. Qwen3-1.7B (371, 964 MiB file, 1222 MiB peak, 0.81 s, 563 MiB of states) is an equal choice on accuracy and a little faster; it needs more memory and does not fit 800 MiB.

**As the light option: Qwen3-0.6B `IQ4_XS`.** 313 of 596 (52.5 percent), 351 MiB file, 570 MiB peak, 0.44 s per request, survives 800 MiB. It beats the 0.8B Qwen3.5 (303, 508 MiB, 762 MiB peak) on every count, and the harness lifts it from 206 to 313 passes. It costs 70 passes against Hammer.

## What the held-out figures say that the development figures did not

1. **The ranking changed.** Development put Qwen3-1.7B first (207 of 340 in the first table) and Hammer fourth. Held-out, Hammer is first and Qwen3-1.7B second, tied. With intervals of plus or minus 4 points, the top two, and arguably the top six (359 to 383), are not a ranking; the choice rests on memory, not on accuracy.
2. **`act` fell; `none` rose.** For Qwen3-1.7B, `act` went from 122 of 159 (76.7 percent) to 242 of 370 (65.4 percent) and `none` from 63 to 73 percent. The router explains it: module right on `act` fell from 93.1 to 82.7 percent and wrongly declined actions rose from 6.3 to 11.9 percent (the keyword router was fitted on the development file), while `none` declines rose from 63 to 73 (the threshold 4.5 and the synonym file did not overfit the declines). The overall figure stayed flat by an accident of the two moving in opposite directions; a different mix of cases would have shown a bigger drop.
3. **The router costs a fixed share of actions.** 44 of 370 actions (11.9 percent) never reach a model, and 19 more go to a wrong module: 17 percent of `act` is lost before the model is asked. No model choice can recover them.
4. **Models now differ little, except at the bottom.** On `act` the six 1B to 2B models span 58 to 67 percent; the gaps shrink on held-out data, and `xLAM` (best `ambiguous`, 72 of 126) and Hammer (best `act`) lead different kinds.
5. **The module ask works but half-works.** 12 of 24 module asks are answered and 3 `none` cases are wrongly turned into asks (the three the design predicted, among them `turn the volume down to 20 percent`). `disconnect enp3s0` (an interface name, which the cue list lacks) was predicted to be asked about wrongly and is (the one `act` case turned into a module ask).
6. **The plain strategy is far worse on unseen data too.** The harness gain is +82 and +107 passes, not smaller than on the development file.

## The three largest remaining error classes (Hammer 2.1, 213 failing cases)

Examples are evenly spaced cases of the class in id order, not selected by hand (`node bench/final-tables.ts`). "Router declined" means the model was never asked.

### 1. An ask was right, the answer was something else: 63 cases (16 declined by the router, 47 an action where an ask was right)

| case | request | expected | got |
|---|---|---|---|
| `apparmor-ask-check-003` | syntax check an apparmor profile | ask `path` | `apparmor_check` with path `profile` (a made-up value) |
| `config-ask-switch-001` | turn one of the modules off in the ursine config, I do not want it any more | ask `module` | `set_module_switch` module `system`, value `auto` |
| `logs-ask-logsearch-626` | grep the logs for oom | ask `file` | router declined |
| `ask-module-packages-709` | is there a newer version of git? | ask which module (apk, flatpak or nix) | router declined |
| `packages_nix-ask-search-003` | search nixpkgs for me | ask `query` | router declined |

### 2. A real action was declined or turned into a question: 51 cases (44 declined by the router, 7 turned into an ask by the span rule)

| case | request | expected | got |
|---|---|---|---|
| `bluetooth-cue-742` | unpair the headset 5C:41:22:AA:BB:CC | `bluetooth_action`, op `forget`, that address | router declined |
| `config-switch-010` | enable the printers part of ursine even though cups is not detected | `set_module_switch` printers true | `set_default_printer` (module printers) |
| `logs-search-013` | look through the cups error_log for the word denied | `log_search` file `cups/error_log` query `denied` | router declined |
| `niri-section-012` | kill all the window animations in niri | `set_niri_section` animations off | `set_niri_section` section `window_animations` value `"false"` |
| `printers-pause-016` | stop Epson_ET-2810 from accepting work for now | `pause_printer` pause true | router declined |

In the `config` and `niri` rows the model reached the module but wrote a value that is not in the request (`default_printer`, `window_animations`), so the span rule turned the answer into an ask (`ask:name`, `ask:value`) where an action was expected; the other three are router declines of short requests whose words (`unpair`, `error_log`, `stop`) the module text lacks.

### 3. Right action, wrong argument: 46 cases

| case | request | expected | got |
|---|---|---|---|
| `apparmor-easyproflist-026` | list the policy groups that easyprof knows | `what` = `policy_groups` | `policy groups` |
| `firewall-removeport-013` | close tcp port 3000 in the dmz zone | port `3000/tcp` | `3000` |
| `niri-section-011` | make the niri cursor bigger, size 32 | value `{"size": 32}` | value `32` (this case is on the daemon-failure list: the daemon writes `xcursor-size`) |
| `packages_flatpak-removeremote-008` | remove the flatpak remote flathub-beta, it was only ever for my account | `system` false | `system` true |
| `scanners-setdevice-007` | the flatbed Canon-LiDE should be reachable at http://192.168.1.60:8080/eSCL over escl, add it to airscan | protocol `eSCL` | `escl` |

Four of these five are a value written in another shape than the grader accepts (port without protocol, spaces for underscores, a bare value for a structured one, letter case) and one is a wrong boolean; the share over all 46 was not counted.

Smaller classes: `none` cases the router kept and a model then acted on (27: `mount the nfs share nas.local:/export/media on /mnt/media`, `send this file to my phone over bluetooth`); wrong module after the router (16, for example `grep auth.log for 'failed password'` sent to `users`); wrong action in the right module (9).

## After the freeze

Suggestions from these results. None of them is applied; each would invalidate the held-out figures as an unseen measurement, so it needs a new, untouched test file to be measured.

1. **Router recall on actions:** 44 declined and 19 wrong-module actions (17 percent of `act`). Fit the synonym and stop-word lists again on development plus the failing held-out request classes, and test on a new file. The words are on record: `unpair`, `error_log`, `stop` for a printer, `grep` for logs, `initramfs`.
2. **Ask instead of invent:** when a required argument value is not a substring of the request (the span rule already does this for free text), extend it to values that look like placeholders (`profile`, `your_phone_address`, `default_printer`); some of the 47 guessed actions of class 1 would become asks (not measured).
3. **Argument shape:** normalise the shape before grading (port `3000` with the protocol named in the request, case-insensitive protocol names), or add the shape to the step-two prompt; check the 14 daemon-failure cases first, `niri-section-011` is one of them.
4. **Module ask:** add interface names (`enp3s0`) to the radio cues and a higher floor for the radio group; both were predicted in the design.
5. **A decline for in-domain actions the module lacks** (27 `none` cases acted on): needs a model or a list of unsupported actions per module; keyword rules cannot separate them.
6. **A larger or fine-tuned model** is the next stage and is out of scope here; the router losses above (items 1 and 4) cap what any model can reach with this router: 306 of 370 actions are sent to the right module.
