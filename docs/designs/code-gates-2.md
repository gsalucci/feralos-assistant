# Code gates, round two: null as a value, a module choice without list order, argument errors

Question: three follow-ups chosen from the round-one measurements (`docs/designs/code-gates.md`), each switchable on its own in `two_step_gated`, each tested paired against the plain `two_step` result on the same cases. Measured on `data/cases/dev.jsonl` only (340 cases: 140 `act`, 100 `none`, 100 `ambiguous`; one `none` or `ambiguous` case is 1 point of 340, 1 point of 100 in its kind). `data/cases/test.jsonl` was not read or run. Models: Qwen3.5-2B, granite-4.0-h-1b, Hammer2.1-1.5b, Qwen3.5-0.8B (all Q4_K_M), one server at a time, `--cpuset-cpus 0-3`, four threads, answers forced to the schemas.

## What was built

| Change | Switch | What it does |
|---|---|---|
| Null as a value | `--gates null` | Step two's schema lets every required argument also be `null` (`toolgen::module_schema_nullable`, made at run time; `data/schemas/` is unchanged). One sentence is added to the end of step two's prompt: "Write null for a required parameter the request does not state." In code, a `null` in a required argument becomes `{"ask": "<that parameter>"}` (first such parameter in the action's order) before anything validates the action (`gated::null_gate`). |
| Letter labels | `--step-one labels` | Step one lists the modules with the labels `A` to `U` (`Z` for none) and the answer is the letter, a single word piece, so the log-probabilities score every module apart. The record keeps module names (letter mapped back, also in the alternatives), so the decline gates and `evalrun gates fit` read it as before. |
| Keyword router | `evalrun gates router-run`, `--step-one router` | `router.rs`: BM25 (a standard word-overlap ranking formula, k1 1.2, b 0.75) between the request and each module's text. No model, no server. Text `names`: the module's description line from step one's prompt, its action names, its parameter names. Text `full`: those plus the first sentence of each action description from `data/tools.json`. Router alone as step one: best module, or `none` when the best score is under a threshold. Router plus model: the model chooses among the router's three best modules and `none` by letter (`--step-one router`, `--router-text names\|full`); the candidates follow the request in the user message, so the system text is fixed and reusable by the server's prompt cache. |
| Optional arguments | `--gates optional` | An optional argument is dropped when the request does not mention its parameter name (some piece of the name, three letters or more, equal to or the start of a request word, after cutting plural endings): `gated::drop_optional`. An absent optional argument is the documented default, which the grader expects unless the case names the argument. |
| Support | `--only-step-one on` | Stop after step one. |

Reports from run files, no model call: `evalrun gates compose | replay | stepone | router | router-fit | router-run | args | fit | pairs | order | steps`. Scripts: `bench/gates2.sh` (one server, several runs), `bench/gates2-tables.sh` and `bench/gates2-report.sh` (every table below; their output is `results/gates2/tables-<model>.txt`).

How the variants were measured without a rerun of the whole two-step strategy for each: a variant that changes step one only is a step-one-only run (340 requests) composed with the oracle run (step two with the true module, 240 requests). When step one names the case's module, the oracle's answer for that case is the step-two answer, because the prompt, the request and the seed are the same. Any other module cannot pass. The code gates (null, optional, span, decline) are then replayed on the recorded answers. Check of the method: composing the plain step-one run with the oracle run gives the same pass or fail on all 340 cases for all of Qwen3.5-2B, granite and Hammer (0 differences in 3 times 340; the failure names differ only where step two never ran). All run files have 0 failed requests. Thresholds are fitted on the even-numbered cases (ids sorted) and reported on the odd-numbered ones, as in round one.

## Baselines on 340 cases (`two_step_gated`, no gate, live run)

| Model | act (140) | none (100) | ambiguous (100) | Total |
|---|---|---|---|---|
| Qwen3.5-2B | 74 | 53 | 4 | 131 |
| granite-4.0-h-1b | 72 | 65 | 3 | 140 |
| Hammer2.1-1.5b | 96 | 41 | 0 | 137 |
| Qwen3.5-0.8B | 68 | 1 | 0 | 69 |

Per step (`evalrun gates steps`):

| Model | Module right on `act` (step one) | Action right given the true module | Arguments right given the true action | End to end given the true module | Asked, `ambiguous`, given the true module | Right parameter |
|---|---|---|---|---|---|---|
| Qwen3.5-2B | 111 of 140 (79%) | 125 (89%) | 94 of 125 (75%) | 94 (67%) | 7 of 100 | 5 |
| granite-4.0-h-1b | 103 (74%) | 124 (89%) | 96 of 124 (77%) | 96 (69%) | 4 | 3 |
| Hammer2.1-1.5b | 122 (87%) | 131 (94%) | 110 of 131 (84%) | 110 (79%) | 0 | 0 |
| Qwen3.5-0.8B | 116 (83%) | 116 (83%) | 79 of 116 (68%) | 79 (56%) | 3 | 1 |

The ambiguous kind is now 29% of the file and is where almost all of the missing points are: the models act instead of asking (92, 94, 100 and 97 of 100 are `wrong_kind` for the four models).

## The span check from round one, on 340 cases (`--gates span`)

| Model | ambiguous before to after | Gained / lost (all kinds) |
|---|---|---|
| Qwen3.5-2B | 4 to 38 | +34 / 0 |
| granite-4.0-h-1b | 3 to 36 | +33 / 0 |
| Hammer2.1-1.5b | 0 to 41 | +41 / 0 |
| Qwen3.5-0.8B | 0 to 29 | +29 / 0 |

The round-one result holds on three times the `ambiguous` cases: it gains 29 to 41 and loses nothing. What it cannot catch: of the 100 `ambiguous` cases, 17 ask for a yes/no flag (13) or a choice from a fixed list (4); the span check passes none of them on any model.

## Null as a value (`--gates null`)

Paired with the plain result on the same cases; `+g/-l` is cases gained and lost. Step two with the true module (oracle run) and then the code gate, so every figure is the end-to-end result for the plain step one.

| Model | Alone: act | Alone: ambiguous | Alone: all | With span: all (span alone) | Null written | Null on a case the request states |
|---|---|---|---|---|---|---|
| Qwen3.5-2B | 77 (+5/-2) | 5 (+4/-3) | 135 (+9/-5) | 168 (165) | 4 times | 1 (`disks-format-080`) |
| granite-4.0-h-1b | 72 (+3/-3) | 4 (+2/-1) | 141 (+5/-4) | 171 (173) | 2 | 0 |
| Hammer2.1-1.5b | 95 (+0/-1) | 0 (+0/-0) | 136 (+0/-1) | 175 (178) | 0 | 0 |
| Qwen3.5-0.8B | 68 (+1/-1) | 1 (+1/-0) | 70 (+2/-1) | 96 (98) | 3 | 2 |

Reading: the models almost never write `null`: 9 times in 960 step-two answers over four models (240 each), and Hammer never. The effect on the score is the prompt sentence changing other answers, not the gate: the cases it gains and loses are mostly ones where the gate did not fire (3 to 5 cases each way on the 340, the size of a prompt-only change in round one). Of the 17 flag or fixed-list ambiguous cases the span check cannot catch, null with span passes 1 (Qwen3.5-2B), 0 (granite), 0 (Hammer). On top of the span check it is +3 (Qwen3.5-2B), -2, -3 and -2 passes. The cost the task asked to watch (a `null` for a stated argument) is real but small: 1 case on Qwen3.5-2B and 2 on Qwen3.5-0.8B.

## Letter labels (`--step-one labels`)

Step one alone, `act` cases whose module is right, `none` cases declined, `ambiguous` cases that got their module:

| Model | Plain | Plain, list reversed | Letters | Letters, list reversed |
|---|---|---|---|---|
| Qwen3.5-2B | 111 / 53 / 87 | 116 / 36 / 89 | 116 / 32 / 86 | 105 / 31 / 77 |
| granite-4.0-h-1b | 103 / 65 / 80 | 122 / 36 / 85 | 87 / 19 / 72 | 102 / 14 / 75 |
| Hammer2.1-1.5b | 122 / 41 / 92 | 121 / 52 / 90 | 114 / 22 / 85 | 111 / 19 / 82 |
| Qwen3.5-0.8B | 116 / 1 / 82 | 101 / 9 / 79 | 114 / 2 / 74 | 110 / 0 / 82 |

Order sensitivity, step-one decisions that change when the list is reversed (of 340):

| Model | Plain | Letters | Router plus model (three candidates) | Router alone |
|---|---|---|---|---|
| Qwen3.5-2B | 63 | 90 | 73 | 0 |
| granite-4.0-h-1b | 75 | 149 | 114 | 0 |
| Hammer2.1-1.5b | 38 | 115 | 77 | 0 |
| Qwen3.5-0.8B | 116 | 123 | not run | 0 |

Letters make the choice more order dependent on every model (the first letters are favoured), not less. They do make every module scored apart, so the decline threshold can be fitted for all models. Fitted on the even half, reported on the odd half (passes of 170, end to end without other gates; threshold in log units):

| Model | Plain, margin | Plain, none gap | Letters, margin | Letters, none gap |
|---|---|---|---|---|
| Qwen3.5-2B | 1.50: 68 to 74 | 1.50: 68 to 70 | 2.25: 60 to 67 | 2.50: 60 to 70 |
| granite-4.0-h-1b | 2.00: 68 to 72 | 2.00: 68 to 72 | 2.25: 43 to 64 | 4.00: 43 to 48 |
| Hammer2.1-1.5b | 1.25: 63 to 75 | 2.25: 63 to 73 | 1.25: 53 to 67 | 1.75: 53 to 62 |
| Qwen3.5-0.8B | 3.00: 32 to 61 | 3.50: 32 to 40 | 1.00: 31 to 64 | 1.25: 31 to 33 |

With a fitted decline, the letter variant ends below plain on three models (64 against 72, 67 against 75, and 70 against 74) and 3 above on the 0.8B (64 against 61). The decline gap works on letters as well as on first word pieces, and the gain is no better.

## Keyword router (no model)

Module accuracy of the router alone (`evalrun gates router`), first expected module:

| Text | `act` top-1 | top-2 | top-3 | top-5 | `ambiguous` top-1 | top-3 |
|---|---|---|---|---|---|---|
| names (description line, action names, parameter names) | 120 of 140 (86%) | 126 | 129 (92%) | 133 | 89 of 100 | 96 |
| full (plus the first sentence of each action description) | 130 (93%) | 134 | 134 (96%) | 138 | 93 | 98 |

The models alone get 74 to 87% (103 to 122 of 140). The router's top-1 is above every model with `full` (130) and above all but Hammer with `names` (120 against Hammer's 122); its top-3 is far above.

The router also needs a decline for `none` cases: a threshold on its best score, fitted on the even half (`evalrun gates router-fit`): names 2.5, full 4.5. Step-one decisions right on the held-out half (170 cases): full 112 to 135 (`act` 59 of 69, `none` 32 of 50, `ambiguous` 44 of 51), names 105 to 124.

Step one alone, router variants (`act` right / `none` declined / `ambiguous` right):

| Step one | `act` | `none` | `ambiguous` |
|---|---|---|---|
| Router alone, names, threshold 2.5 | 119 | 44 | 89 |
| Router alone, full, threshold 4.5 | 121 | 65 | 87 |
| Router plus Qwen3.5-2B, three candidates, names | 87 | 60 | 75 |
| Router plus Qwen3.5-2B, three candidates, full | 90 | 62 | 77 |
| Router plus Qwen3.5-2B, candidates reversed | 112 | 51 | 89 |
| Router plus granite | 83 | 40 | 62 |
| Router plus granite, candidates reversed | 111 | 47 | 83 |
| Router plus Hammer | 96 | 34 | 80 |
| Router plus Hammer, candidates reversed | 113 | 27 | 85 |
| Router plus Qwen3.5-0.8B | 84 | 3 | 67 |

The combined step one is worse than the router alone on every model. The model moves off the router's right first candidate (on Qwen3.5-2B in 37 of the 120 cases where the router was right; 29 `act` cases went to `none`); the order of the three candidates moves the result by 17 to 28 `act` cases (best candidate last is better than first), which is the order dependence again. Dropped.

## End to end: what the router changes

Passes (act / none / ambiguous / total), step two with the true module, composed with each step one, all gates replayed; paired gains and losses are in `results/gates2/tables-<model>.txt`. Router thresholds fitted on the even half of the cases, so half of every figure below is in sample; the held-out column repeats the best combination on the odd half only.

| Model | Plain (baseline) | Plain + optional + span | Router alone (full) | Router (full) + optional + span | Held-out half: baseline / plain + optional + span / router + optional + span (of 170) |
|---|---|---|---|---|---|
| Qwen3.5-2B | 74 / 53 / 4 = 131 | 80 / 53 / 38 = 171 | 79 / 65 / 5 = 149 | 86 / 65 / 41 = 192 | 68 / 89 / 96 |
| granite-4.0-h-1b | 72 / 65 / 3 = 140 | 79 / 65 / 36 = 180 | 86 / 65 / 1 = 152 | 94 / 65 / 37 = 196 | 68 / 92 / 97 |
| Hammer2.1-1.5b | 96 / 41 / 0 = 137 | 97 / 41 / 41 = 179 | 95 / 65 / 0 = 160 | 96 / 65 / 40 = 201 | 63 / 86 / 95 |
| Qwen3.5-0.8B | 68 / 1 / 0 = 69 | 74 / 1 / 29 = 104 | 71 / 65 / 0 = 136 | 79 / 65 / 30 = 174 | 32 / 52 / 83 |

Router (full) + optional + span against baseline, gains and losses: Qwen3.5-2B +79 / -18, granite +80 / -24, Hammer +79 / -15, Qwen3.5-0.8B +112 / -7. Against plain + optional + span the router adds, on the whole file: +21, +16, +22, +70. On the held-out half: +7, +5, +9, +31. Per kind the router gives up `act` cases on two models (Hammer: +10 / -10, so level; Qwen3.5-2B +22 / -10 against the baseline) and gains in `none` (+20 / +14 / +29 / +65 against the baseline).

## Where the argument errors come from

Every `wrong_arguments` case of the oracle runs (true module given), classified from the data (`evalrun gates args`). Every failing argument of the closest accepted action gets a class; a case can have several. Counts are cases with that class; in brackets, cases with only that class.

| Class | Qwen3.5-2B (33 cases) | granite (29) | Hammer (21) | Qwen3.5-0.8B (39) |
|---|---|---|---|---|
| Extra optional argument, its value is in the request | 9 (7) | 9 (8) | 1 (1) | 9 (8) |
| Extra optional argument, its value is not in the request | 3 (2) | 4 (3) | 2 (2) | 4 (3) |
| Wrong choice from a fixed list or flag | 9 (7) | 4 (3) | 6 (6) | 7 (6) |
| Text almost right (one contains the other) | 3 (1) | 7 (3) | 5 (3) | 5 (2) |
| Text taken from the request, but the wrong piece | 4 (0) | 1 (1) | 1 (0) | 6 (2) |
| List or object value differs | 3 (2) | 2 (1) | 4 (4) | 2 (1) |
| Value placed in the wrong field | 2 (2) | 2 (2) | 0 | 7 (5) |
| Wrong number | 2 (2) | 2 (2) | 3 (3) | 2 (1) |
| Text not in the request (invented) | 3 (1) | 1 (0) | 1 (0) | 3 (1) |
| Asked another parameter than the case accepts | 2 (2) | 1 (1) | 0 | 2 (2) |

Three raw examples per class (`id: request | parameter: got, expected`):

- Extra optional argument, value in the request: `logs-read-from-120: read the syslog file forward from byte 1000 | lines: got 1000, expected the default`; `niri-validateniriconfig-343: check whether my niri config is valid | proposed: got "niri", expected the default`; `packages_flatpak-listflatpakremotes-318: which flatpak remotes do I have | system: got true, expected the default`.
- Extra optional argument, value not in the request: `apparmor-easyprof-140: create a draft profile for /usr/bin/ffmpeg with easyprof | template: got "default"`; the same case, `policy_groups: got "system"`; `packages_nix-diffclosures-312: show the closure difference between the last two nix generations | generation: got 2`.
- Wrong choice from a fixed list or flag: `config-net-off-003: ursine should stop managing the network, disable that module | value: got "auto", expected false`; `config-users-on-005: make sure the users module of ursine is enabled, whatever detection says | value: got "auto", expected true`; `packages_apk-regex-preview-031: dry run: which apk packages matching ^py3- would be upgraded | dry_run: got false, expected true`.
- Text almost right: `niri-mouse-114: make my mouse acceleration flat in niri | section: got "mouse", expected "input.mouse"`; `packages_flatpak-regex-remove-040: ... id matches ^org.mozilla. | pattern: got "^org.mozilla", expected "^org.mozilla."`; `packages_nix-regex-remove-015: ... name starts with node | pattern: got "node.*", expected "^node"`.
- Text from the request, wrong piece: `niri-hotkeys-115: do not show the niri hotkey overlay at startup | section: got "startup", expected "hotkey-overlay"`; `niri-mouse-114 | value: got "acceleration: 0", expected {"accel_profile": "flat"}`; `packages_nix-add-repo-009: create the registry shortcut small for github:NixOS/nixpkgs/nixos-unstable-small | name: got "nixpkgs", expected "small"`.
- List or object value differs: `firewall-create-066: ... covers tcp 25565 | ports: got ["25565"], expected ["25565/tcp"]`; `logs-read-119: give me the most recent 40 lines from dmesg | cursor: got {"mode":"from","offset":0}, expected {"mode":"end"}`; `logs-read-from-120 | cursor: got {"mode":"from","offset":1}, expected {"mode":"from","offset":1000}`.
- Value in the wrong field: `services-restart-072: restart tlp, it got stuck | name: got "restart", expected "tlp"`; `users-create-admin-105: create the administrator ines with the full name Ines Moretti | name: got "Ines Moretti", expected "ines"`.
- Wrong number: `disks-partition-create-081: ... from 2 MiB to 51200 MiB | end_mib: got 5, expected 51200`; `system-job-poll-001: ... since byte 2048? | offset: got 2, expected 2048`.
- Invented text: `logs-search-121: search the syslog for 'link down' | file: got "/var/log", expected "syslog"`; `niri-hotkeys-115 | value: got "false", expected {"skip_at_startup": true}`; `packages_nix-add-repo-009 | url: got "https://github.com/NixOS/nixpkgs", expected "github:NixOS/nixpkgs/nixos-unstable-small"`.
- Asked another parameter: `packages_flatpak-ask-getflatpakinfo-379: what does flatpak know about org.mozilla.firefox, name and sizes | asked "name"`; `printers-ask-pause-printer-150: hold the printer while I change the toner | asked "pause"`.

Reading: on three of four models the largest class is an extra optional argument (both extra-argument classes together: 12 of 33, 13 of 29, 13 of 39 cases; on Qwen3.5-2B it ties with the fixed-list class); on Hammer (3 of 21) it is a wrong choice from a fixed list or flag (6 of 21), which no code in this round touches. Format differences the grader might be too strict about are few: three granite answers give `/var/log/<name>` where the case expects the bare name (`file` of `logs-read-119`, `-120`, `logs-search-121`: the same file, a call for the owner whether the daemon takes both), and one regex `^node.*` for `^node` (same matches). That is at most 4 cases of 140.

The cheapest code-side fix for the largest class: drop an optional argument when the request does not mention its parameter name (`--gates optional`). Three rules were tried on the oracle runs of Qwen3.5-2B and granite before one was kept: drop when the value is not in the request (+2 and +3 cases), drop when the name is not mentioned and the value is not in the request (+4 and +6), drop when the name is not mentioned (+6 and +7, no case lost). The last was kept; the choice among three was made on the same 340 cases, a small selection effect (it won by 2 to 4 cases and loses none).

| Model | `act` before to after | Gained / lost | `wrong_arguments` among `act` cases (plain step one) before to after |
|---|---|---|---|
| Qwen3.5-2B | 74 to 80 | +6 / 0 | 24 to 18 |
| granite-4.0-h-1b | 72 to 79 | +7 / 0 | 20 to 13 |
| Hammer2.1-1.5b | 96 to 97 | +1 / 0 | 17 to 16 |
| Qwen3.5-0.8B | 68 to 74 | +6 / 0 | 29 to 23 |

It never lost a case on the four models, because a case that needs an optional argument has the request speak of it ("40 lines", "dry run", "retention"). With span: 171 / 180 / 179 / 104 against span alone 165 / 173 / 178 / 98.

## Recommendations

| Change | Verdict | Reason |
|---|---|---|
| Span check (round one) | **Keep** | +34 / +33 / +41 / +29 on `ambiguous`, 0 lost, four models, 340 cases. |
| Optional arguments by parameter name | **Keep** | +6 / +7 / +1 / +6, 0 lost, one pass over the answer, no model call. Bigger on models that add optional arguments (Qwen, granite). The rule was picked among three on the development file; rerun when the test set is opened. |
| Keyword router as step one (`full` text, fitted threshold) | **Keep, and make it the step-one default for these models** | Module accuracy above every model alone with no model call, no list order, no prompt cache use; end to end +16 to +70 passes over plain + optional + span (+5 to +31 on the held-out half). Caveats: the router's words and the case words are both written from the same vocabulary, so the development file may flatter it; the `full` text reads the action descriptions of `data/tools.json`; with the `names` text (description line, action names, parameter names) the router alone ties or loses end to end against the plain step one (126 / 128 / 137 / 112 against 131 / 140 / 137 / 69), so the gain comes from the action descriptions; its decline threshold has the usual error of about 100 `none` cases. Confirm once on the test set. |
| Router plus model (three candidates) | **Drop** | Worse than the router alone on every model (87 / 83 / 96 / 84 of 140 against 121); the model overrides the router's right choice and is order dependent. |
| Letter labels | **Drop** | Module accuracy up on one model of four, `none` declines worse on three of four (the 0.8B declines 1 or 2 of 100 either way), order sensitivity worse on all (90 / 149 / 115 / 123 against 63 / 75 / 38 / 116 of 340); with the decline fitted it ends below plain on three of four. |
| Null as a value | **Drop** | The models write `null` 9 times in 960 answers (Hammer never); net effect +4 / +1 / -1 / +1 before the span check and +3 / -2 / -3 / -2 on top of it; 1 of 17 flag or fixed-list ambiguous cases gained. Not worth a prompt sentence that moves other answers. |
| Fixed-list and flag errors | **Open** | The largest class on Hammer (6 of 21) and level with the largest on Qwen3.5-2B (9 of 33); nothing in these rounds fixes it. A candidate for a closer look at the enumerations in step two's prompt, not for another gate. |

## What the numbers can and cannot show

One `none` or `ambiguous` case is 1 point of 100, one `act` case 0.7 of 140. Counts of 1 to 5 cases (null, Hammer's optional gain, the letter variant on Qwen3.5-0.8B) are inside the size of a prompt-only change (3 to 5 cases each way) and are not evidence. The span check, the optional rule on Qwen3.5-2B, granite and Qwen3.5-0.8B (6 to 7 cases, none lost), and the router (16 to 70 passes) are larger than that. One run per setting; the model server is deterministic for the same prompt in most cases but round one saw one case move without a gate event. The router thresholds and the optional rule were chosen on the development file; the held-out half (odd cases) only guards the threshold, not the choice of text (`names` or `full`) or the rule. The test set has not been used.

## How to reproduce

```
cargo build --release
bench/gates2.sh q2b Qwen3.5-2B-Q4_K_M.gguf 48670 results/gates2/q2b \
  base: oracle:"--oracle on" reverse:"--reverse on" \
  labels:"--step-one labels --only-step-one on" labels-rev:"--step-one labels --reverse on" \
  router:"--step-one router --only-step-one on" router-rev:"--step-one router --reverse on" \
  oracle-null:"--oracle on --gates null"
for t in names full; do target/release/evalrun gates router-fit data/cases/dev.jsonl $t; done
evalrun gates router-run data/cases/dev.jsonl full 4.5 results/gates2/router/full-4.5.jsonl
bench/gates2-report.sh q2b
```

The run files (`results/gates2/<model>/*.jsonl`, 5.5 MB of text, plus the router files) and the tables (`results/gates2/tables-<model>.txt`) are committed. `bench/gates2-report.sh` needs the scratch directory `target/w` (it makes it); set `WORK` to move it.
