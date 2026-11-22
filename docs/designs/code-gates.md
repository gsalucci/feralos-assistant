# Code gates: three decisions moved out of the prompt

Question: can the decline, the ask and the second guess of the two-step harness be decided by code instead of by a 0.8 to 2 billion parameter model? Strategy `two_step_gated` in `crates/evalrun/src/gated.rs`; `two_step` and its results are untouched. Measured on `data/cases/dev.jsonl` only (200 cases: 140 `act`, 30 `none`, 30 `ambiguous`; one `none` or `ambiguous` case is 3.3 points). `data/cases/test.jsonl` was not read or run.

## What was built

| Gate | Switch | What it does |
|---|---|---|
| A, decline by log-probability | `--gates margin=<n>` or `none=<n>` | Step one asks for `top_logprobs` 30. At the token where the module name starts, the best module start is compared with the runner-up (margin gate: decline when the gap is under n) or with `none` (none-gap gate: decline when `none` is within n of the best). A decline skips step two. |
| B, ask by code | `--gates span` | After step two, a required argument that is free text, a name, a path or a number and that the request does not support becomes `{"ask": "<parameter>"}`. An answer that `ursine_api::Action` refuses becomes an ask when the offending parameter can be named (`missing field`, `unknown variant`), else one retry (seed + 1, temperature 0.3); a second failure stays invalid, never a pass. |
| C, second guess | `--gates fallback` | Step two may answer `{"no_action": true}` (one extra schema branch and one extra prompt line). The harness then repeats step one with the first module removed from the answers and tries that module once. |
| D, per-step numbers | `--oracle on` | Step one is skipped, step two gets the true module; `none` cases are left out. |
| E, order | `--reverse on` | Step one only, module lines in the prompt and the schema list reversed (`none` stays last). |

`evalrun gates fit | pairs | steps | order | replay` print every table below from run files. `replay` recomputes the verdicts of gates A and B from the recorded answers of a gate-free run. That is exact for them (a decline skips step two; the span check reads the recorded step-two answer). Gate C and the retry need live requests and were run live. Check of the replay against live runs on Qwen3.5-0.8B: margin gate 65 passes replayed, 64 live; span gate 63 replayed, 62 live. In both the same one case differs (`packages_nix-regex-upgrade-017`), with no gate event: the server did not answer bit for bit the same on that case. Read every count below with an error of about one case from this.

Span rule (`grounded_text`): a text is supported when it occurs in the request (lowercase, spaces collapsed), or every piece of it relates to a request word (equal or one a prefix of the other, three letters or more; `.service` dropped; common directories free for paths; short pieces and version pieces free). So `sshd` from "ssh server", `/dev/sdb1` from "sdb1" and `nginx-1.24.0-r1` from "nginx 1.24" pass; `your_wifi_ssid` from "connect to the wifi" does not. Numbers are unsupported only when the request has no digit and no number word. Enumerations, booleans, objects and a `confirm_*` text equal to another argument are not checked. Table of cases: `crates/evalrun/tests/gated.rs`. Check against gold: of the answers the 140 `act` cases accept, 139 pass the span check; the one it would ask about is `niri-mouse-114`, `section="input.mouse"` from "mouse" (`input` is not in the request).

## Baselines (`two_step`, constrained, one run, development file)

| Model | Pass | act (140) | none (30) | ambiguous (30) |
|---|---|---|---|---|
| Qwen3.5-0.8B | 57 | 57 | 0 | 0 |
| Qwen3.5-2B | 94 | 69 | 24 | 1 |
| granite-4.0-h-1b | 89 | 61 | 25 | 3 |
| LFM2.5-1.2B-Instruct (side note: only `two_step_gated` without gates was run, which gives the baseline verdicts; dropped by the coordinator) | 39 | 35 | 4 | 0 |

`two_step_gated` without gates reproduces `two_step` case by case on all three models (0 gained, 0 lost).

## Per-step numbers (D)

| Model | Module right on `act` (step one, 140) | Action right given the true module (oracle, 140) | Arguments right given the true action | End to end given the true module | Asked, `ambiguous` given the true module (30) | Right parameter |
|---|---|---|---|---|---|---|
| Qwen3.5-0.8B | 108 (77%) | 110 (79%) | 70 of 110 (64%) | 70 (50%) | 2 | 1 |
| Qwen3.5-2B | 109 (78%) | 122 (87%) | 87 of 122 (71%) | 87 (62%) | 2 | 1 |
| granite-4.0-h-1b | 96 (69%) | 118 (84%) | 87 of 118 (74%) | 87 (62%) | 3 | 3 |

Every step loses: the module is wrong in 22 to 31 percent of `act` cases, the action in another 13 to 21 percent even with the right module, the arguments in 26 to 36 percent even with the right action. Step two with the true module is the larger loss than step one, so removing the compounding (gate C) cannot recover most of the missing points. The models almost never ask when the module is known (1 to 3 of 30).

## Order sensitivity (E)

Step-one decisions that change when the module list is reversed: Qwen3.5-0.8B 70 of 200 (35%), Qwen3.5-2B 37 of 200 (18.5%), granite 41 of 200 (20.5%). The decision depends on position as much as on content, which is also why a prompt-only change moves several cases (see gate C).

## Gate results, per kind (pass count before to after the gate; gained / lost cases, paired on the same 200 cases)

Margin and none-gap thresholds were fitted on the even-numbered cases (ids sorted, 100 cases: 15 `none`, 15 `ambiguous`) as the threshold with the most passes, grid 0 to 6 in steps of 0.25, smallest on a tie, and reported on the odd-numbered ones. The rows below are on all 200 cases (so half is in sample); the held-out figures are in the next table.

**Qwen3.5-0.8B** (baseline 57)

| Gate | act (140) | none (30) | ambiguous (30) | Total | Gained / lost |
|---|---|---|---|---|---|
| margin 1.25 | 57 to 45 | 0 to 20 | 0 | 65 | +20 / -12 |
| none-gap 1.25 | 57 to 56 | 0 to 7 | 0 | 63 | +7 / -1 |
| span | 57 | 0 | 0 to 6 | 63 | +6 / 0 |
| fallback | 57 to 56 | 0 | 0 to 2 | 58 | +3 / -2 |
| all (margin 1.25, span, fallback) | 57 to 45 | 0 to 20 | 0 to 6 | 71 | +27 / -13 |

**Qwen3.5-2B** (baseline 94; the fitted threshold is 0, no decline gate helps)

| Gate | act | none | ambiguous | Total | Gained / lost |
|---|---|---|---|---|---|
| margin, none-gap | 69 | 24 | 1 | 94 | 0 / 0 |
| span | 69 | 24 | 1 to 12 | 105 | +11 / 0 |
| fallback | 69 to 73 | 24 to 27 | 1 to 0 | 100 | +12 / -6 |
| all (span, fallback) | 69 to 73 | 24 to 27 | 1 to 6 | 106 | +18 / -6 |

**granite-4.0-h-1b** (baseline 89; fitted threshold 0)

| Gate | act | none | ambiguous | Total | Gained / lost |
|---|---|---|---|---|---|
| margin, none-gap | 61 | 25 | 3 | 89 | 0 / 0 |
| span | 61 | 25 | 3 to 13 | 99 | +10 / 0 |
| fallback (it never answered `no_action`) | 61 | 25 to 26 | 3 to 2 | 89 | +3 / -3 |
| all (span, fallback) | 61 | 25 to 26 | 3 to 13 | 100 | +13 / -2 |

Gate events: span asked 26 / 15 / 15 times (0.8B / 2B / granite); of these 7 / 11 / 11 were on `ambiguous` cases, 14 / 4 / 3 on `act` cases that were already wrong, 5 / 0 / 1 on `none` cases that had already been declined or were wrong. The span check lost no `act` case that passed. The retry path never fired (no unparseable or refused answer under the schema). The fallback fired 2 / 24 / 0 times; of the 24 on the 2B model, 3 ended as passes (1 of them passed before).

### Thresholds, fitted half against held-out half (passes of 100 cases)

| Model | Gate | Fitted threshold | Fit half before to after | Held-out half before to after | Held-out kinds after (act 70, none 15, ambiguous 15) |
|---|---|---|---|---|---|
| Qwen3.5-0.8B | margin | 1.25 | 30 to 34 | 27 to 31 | 20, 11, 0 |
| Qwen3.5-0.8B | none-gap | 1.25 | 30 to 34 | 27 to 29 | 26, 3, 0 |
| Qwen3.5-2B | margin, none-gap | 0 (off) | 51 to 51 | 43 to 43 | 31, 11, 1 |
| granite-4.0-h-1b | margin, none-gap | 0 (off) | 45 to 45 | 44 to 44 | 29, 13, 2 |

On the 0.8B held-out half, the margin gate gains 11 `none` cases and loses 7 `act` cases for a net of 4: the margin does not separate real actions from non-actions well; it declines whatever is uncertain. For the 2B model and granite every threshold above 0 lost more `act` passes than it gained `none` passes (table of the whole grid: `evalrun gates fit <run>`).

## Recommendations

| Gate | Verdict | Reason |
|---|---|---|
| B, span check (with ask for refused answers) | **Keep** | +6, +11, +10 on `ambiguous` and no `act` case lost on three models; replay and live runs agree to one case; 139 of 140 gold answers survive. The ask is right for the parameter in most cases it fires on `ambiguous` (6 of 8, 12 of 13, 13 of 13 fired). It repairs only part of the ambiguous gap (6 to 13 of 30 passes): the other cases fail because step one picked another module or the model invented nothing the check can see (a value that is in the request). The retry half is untested on a real model, because the schema leaves nothing broken to retry; it costs nothing when it does not fire. Known cost: one derived value (`input.mouse`). Needs more cases: derived values of other families, so the span rule's allowances (prefixes, directories) are only tested on 140 act cases. |
| A, decline by margin or none-gap | **Drop as a general gate; needs more cases for a 0.8B model** | Only helps a model that never declines (0.8B: net +8 in sample, +4 held out, at the price of 12 real actions). On the 1B to 2B models that already decline (24 to 25 of 30), no threshold above 0 gained net passes. With 15 `none` cases per half the fitted 0.8B threshold has a wide error; the margin on the first token also cannot rank modules sharing it (`packages_*`, `n`). If the 0.8B is a target, collect more `none` cases before fixing a threshold. |
| C, fallback to the second module | **Drop** | Rescued 3 of 24 escapes on the 2B model, 2 escapes on the 0.8B, 0 on granite. The prompt line and schema branch change step two for every case: granite never used the escape and still moved 3 cases up and 3 down, and with the span gate on the 2B model it reached 106 where the span gate alone reaches 105. No effect separable from the prompt change was found. |

What these numbers can and cannot show: one case is 0.5 points of 200 and 3.3 points within a kind of 30; the same case moved with no gate event (one run-to-run difference), and a prompt-only change moved up to 3 cases each way. Differences of one to three cases are not evidence. The span result (6 to 11 cases, none lost, three models) and the `none` gain of the margin gate on the 0.8B (20 cases) are larger than that; the held-out margin figure (4 passes) is not. One run per setting; the earlier measurement that three runs gave identical results was not repeated. The thresholds come from 15 `none` cases per half.

## The log-probability interface of this server (llama.cpp 1.0.0, `llama-server`)

- `logprobs: true` with `top_logprobs` up to 30 worked together with a `response_format` grammar. The reply carries one entry per generated token in `choices[0].logprobs.content`, each with `top_logprobs`.
- The alternatives are the model's raw distribution, not the grammar's: tokens the grammar forbids (` ``` `, `weather`) appear, so the code keeps only alternatives that begin a module name.
- Tokens are word pieces, not names. The module is decided over one or several tokens (`services`, `print` for printers, `fire`, `cr`, `snap`; `packages` and `n` are shared by several modules). Only the first token of the name is scored, so the margin between `packages_nix` and `packages_apk` cannot be seen, and `n` stands for `none`, `network` and `niri` together. The position is found by scanning for `"module": "` in the concatenated tokens; a token that merges the quote (` "none`) is stripped.
- Only the logged token and its alternatives are available, not a full-sequence score of each module (that would take one request per module).
- `n_probs` of the native `/completion` endpoint was not tried.
- The response grows by about 30 alternatives per token; every answer token carries them, so the requests were made for step one only.
