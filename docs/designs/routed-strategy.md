# Strategy `routed`: a keyword router, one model call, two rules in code

Measured 2026-11-23 on the 340 development cases (`data/cases/dev.jsonl`: 140 `act`, 100 `none`, 100 `ambiguous`). The test file was never read or run. One run per setting.

## What it does

`evalrun run --strategy routed` handles one request like this:

1. **Router, no model call.** `router::rank` scores each module with BM25 against the request, over the module's `full` text (description line, action names, parameter names, first sentence of each action description). A best score under the threshold (default 4.5) means decline: nothing is sent to the server, the record's step one names `none` and has zero tokens.
2. **One model call.** Step two of the module the router picked, answer forced to that module's schema (`--constrain on`). Step one's prompt is never sent. With `--slot-dir` the saved state of that step-two prompt is restored first, so `prepare-slots --strategy routed` saves the 21 step-two prefixes only (step one's state is skipped).
3. **Two rules in code**, in this order: the optional-argument rule (`gated::drop_optional`: an optional argument whose parameter name the request does not mention is dropped) and the span check (`gated::span_gate`: a required free-text argument whose value does not occur in the request becomes `{"ask": "<parameter>"}`). The span check never sends a second request (the `two_step_gated` strategy retries a broken answer once; `routed` keeps one model call per request and grades a broken answer as it is).
4. **Validation** with `ursine_api::Action` as in every strategy (`grade`).

Settings, all with the measured values as defaults, recorded in the run header as `routed[text=full,threshold=4.5,gates=span+optional]`:

| flag | default | meaning |
|---|---|---|
| `--router-text names\|full` | `full` | text the router reads |
| `--router-threshold <n>` | `4.5` | decline under this best score |
| `--gates <list>` | `span,optional` | the two rules (`off` for none) |
| `--step2-prompt <file>` | `data/prompts/step2.txt` | step-two wording; when given, the header carries `step2=<first 12 hex of its hash>` and `prompt_sha256` changes (also on `prompt` and `prepare-slots`) |
| `--order given`, `--slot-dir <dir>` | as before | work unchanged |

Code: `crates/evalrun/src/gated.rs` (`Ctx::routed`, `Options::routed`, reuses `router.rs`, `step_two`, `pre_gates`, `span_gate`), `cli.rs`, `run.rs` (`prepare_slots` skips step one for `routed`). Tests: `crates/evalrun/tests/routed.rs` against the stand-in server (no step-one request is ever sent; a decline sends no request at all; both rules apply; no retry; states restore only for the same prompt text and model; header and flag checks). Scripts: `bench/box-sweep.sh` and `bench/box-accuracy.sh` take `STRATEGY` and `STEP2_PROMPT`; `bench/routed-timing.sh` (speed and memory on this machine); `bench/routed-summary.ts`, `bench/routed-timing-summary.ts`, `bench/routed-table.ts` (tables).

The offline composition predicted the live run closely: Hammer 196 live against 201 offline, granite-4.0-h-1b 198 against 196, Qwen3.5-2B 194 against 192, Qwen3.5-0.8B 173 against 174.

## The table

Accuracy: one run per model on the build servers (`box`, servers `medion` and `xps9700`), server flags as in `bench/lib.sh` (context 4096, no saved states), default step-two prompt, answer forced to the schema, request timeout 900 s. Every run file holds 340 records and no failed request (checked: no empty step-two answer in any of the 17 files). Speed and memory: this machine (Ryzen 9 5900X), container `feralos-assistant-bench:edge` pinned to processors 0-3 with 4 threads, the recommended server line of `server-tuning.md` (states on disk, `--cache-ram 0`, `-c 1024`, `--load-mode none`), 68 development cases (every fifth line, fixed shuffle, `--order given`), three repeats. "Median s per request" is the whole client wait (state restore included) of a request that was sent; a declined request costs no time. Gain is overall passes of `routed` minus the same file's plain `two_step` passes on the 340 cases (`results/dev-quant` reports, and `results/gates2/*/base.jsonl` for Qwen3.5-0.8B); "none kept" means no plain run of that file exists on the 340 cases. Limits: container `--memory`, swap not available.

| model file | MiB | overall | act (140) | none (100) | ambiguous (100) | plain two_step overall | gain | median s per request | peak MiB | state files MiB | 1200m limit | 800m limit |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Qwen3-1.7B-IQ4_XS | 964 | 207/340 (60.9%) | 97 | 65 | 45 | 142 | +65 | 0.81 | 1222 | 563 | survives (1221 MiB, 0.85 s) | stalls |
| xLAM-2-1B-fc-r-Q4_K_M | 940 | 200/340 (58.8%) | 89 | 65 | 46 | none kept | - | 0.89 | 1119 | 144 | survives (1119 MiB, 0.95 s) | not run |
| granite-4.0-h-1b-IQ4_XS | 789 | 198/340 (58.2%) | 95 | 65 | 38 | 137 | +61 | 0.98 | 1100 | 2366 | survives (1099 MiB, 0.97 s) | not run |
| Hammer2.1-1.5b.IQ4_XS | 860 | 196/340 (57.6%) | 95 | 65 | 36 | 151 | +45 | 0.94 | 1039 | 141 | survives (1039 MiB, 0.96 s) | not run |
| Qwen3.5-2B-IQ4_XS | 1119 | 194/340 (57.1%) | 93 | 65 | 36 | 127 | +67 | 1.17 | 1396 | 871 | survives (1221 MiB, 1.90 s) | not run |
| granite-4.0-1b-IQ4_XS | 894 | 193/340 (56.8%) | 96 | 65 | 32 | 130 | +63 | 0.84 | 1083 | 402 | survives (1083 MiB, 0.83 s) | not run |
| Qwen3-0.6B-IQ4_XS | 351 | 178/340 (52.4%) | 77 | 65 | 36 | none kept | - | 0.44 | 570 | 563 | survives (571 MiB, 0.47 s) | survives (571 MiB, 0.43 s) |
| Qwen3.5-0.8B-Q4_K_M | 508 | 173/340 (50.9%) | 78 | 65 | 30 | 69 | +104 | 0.56 | 762 | 871 | survives (762 MiB, 0.56 s) | survives (762 MiB, 0.57 s) |
| LFM3-1.7B-Q4_K_M | 1049 | 170/340 (50.0%) | 92 | 65 | 13 | none kept | - | - | - | - | not run | not run |
| granite-4.0-h-350m-Q4_K_M | 212 | 151/340 (44.4%) | 61 | 65 | 25 | none kept | - | 0.30 | 381 | 926 | survives (381 MiB, 0.30 s) | survives (381 MiB, 0.31 s) |
| LFM2.5-350M-Q4_K_M | 219 | 145/340 (42.6%) | 53 | 65 | 27 | none kept | - | 0.24 | 292 | 72 | survives (292 MiB, 0.25 s) | survives (292 MiB, 0.25 s) |
| granite-4.0-350m-Q4_K_M | 226 | 144/340 (42.4%) | 41 | 65 | 38 | none kept | - | 0.30 | 337 | 141 | survives (337 MiB, 0.28 s) | survives (337 MiB, 0.30 s) |
| functiongemma-270m-it-Q4_K_M | 241 | 130/340 (38.2%) | 42 | 65 | 23 | none kept | - | 0.52 | 406 | 181 | survives (406 MiB, 0.51 s) | survives (406 MiB, 0.50 s) |

### Accuracy detail (intervals and verdict counts)

| model file | MiB | overall (passes; interval) | act | none | ambiguous | verdicts | vs plain two_step (gained / lost) |
|---|---|---|---|---|---|---|---|
| Hammer2.1-1.5b.IQ4_XS | 860 | 196/340 (0.577; 0.5234 to 0.6279) | 95/140 (0.679; 0.5973 to 0.7503) | 65/100 (0.650; 0.5525 to 0.7364) | 36/100 (0.360; 0.2727 to 0.4576) | pass 196, wrong_kind 116, wrong_module 3, wrong_action 10, wrong_arguments 15 | 76 / 17 (plain 137, routed 196; p 0.0000) |
| LFM2.5-350M-Q4_K_M | 219 | 145/340 (0.426; 0.3750 to 0.4796) | 53/140 (0.379; 0.3025 to 0.4611) | 65/100 (0.650; 0.5525 to 0.7364) | 27/100 (0.270; 0.1927 to 0.3643) | pass 145, invalid 1, wrong_kind 116, wrong_module 3, wrong_action 38, wrong_arguments 37 | none kept |
| LFM3-1.7B-Q4_K_M | 1049 | 170/340 (0.500; 0.4471 to 0.5529) | 92/140 (0.657; 0.5753 to 0.7306) | 65/100 (0.650; 0.5525 to 0.7364) | 13/100 (0.130; 0.0776 to 0.2098) | pass 170, wrong_kind 140, wrong_module 2, wrong_action 10, wrong_arguments 18 | none kept |
| Qwen3-0.6B-IQ4_XS | 351 | 178/340 (0.523; 0.4705 to 0.5761) | 77/140 (0.550; 0.4674 to 0.6300) | 65/100 (0.650; 0.5525 to 0.7364) | 36/100 (0.360; 0.2727 to 0.4576) | pass 178, wrong_kind 118, wrong_module 3, wrong_action 17, wrong_arguments 24 | none kept |
| Qwen3-1.7B-IQ4_XS | 964 | 207/340 (0.609; 0.5560 to 0.6592) | 97/140 (0.693; 0.6121 to 0.7633) | 65/100 (0.650; 0.5525 to 0.7364) | 45/100 (0.450; 0.3561 to 0.5476) | pass 207, wrong_kind 109, wrong_module 2, wrong_action 6, wrong_arguments 16 | none kept |
| Qwen3.5-0.8B-Q4_K_M | 508 | 173/340 (0.509; 0.4559 to 0.5616) | 78/140 (0.557; 0.4744 to 0.6368) | 65/100 (0.650; 0.5525 to 0.7364) | 30/100 (0.300; 0.2189 to 0.3959) | pass 173, invalid 1, wrong_kind 129, wrong_module 3, wrong_action 12, wrong_arguments 22 | 112 / 8 (plain 69, routed 173; p 0.0000) |
| Qwen3.5-2B-IQ4_XS | 1119 | 194/340 (0.571; 0.5175 to 0.6221) | 93/140 (0.664; 0.5826 to 0.7372) | 65/100 (0.650; 0.5525 to 0.7364) | 36/100 (0.360; 0.2727 to 0.4576) | pass 194, invalid 1, wrong_kind 115, wrong_module 1, wrong_action 8, wrong_arguments 21 | 83 / 20 (plain 131, routed 194; p 0.0000) |
| functiongemma-270m-it-Q4_K_M | 241 | 130/340 (0.382; 0.3323 to 0.4351) | 42/140 (0.300; 0.2303 to 0.3804) | 65/100 (0.650; 0.5525 to 0.7364) | 23/100 (0.230; 0.1584 to 0.3215) | pass 130, invalid 6, wrong_kind 129, wrong_module 3, wrong_action 42, wrong_arguments 30 | none kept |
| granite-4.0-1b-IQ4_XS | 894 | 193/340 (0.568; 0.5145 to 0.6193) | 96/140 (0.686; 0.6047 to 0.7568) | 65/100 (0.650; 0.5525 to 0.7364) | 32/100 (0.320; 0.2367 to 0.4166) | pass 193, wrong_kind 120, wrong_module 2, wrong_action 4, wrong_arguments 21 | none kept |
| granite-4.0-350m-Q4_K_M | 226 | 144/340 (0.423; 0.3721 to 0.4766) | 41/140 (0.293; 0.2238 to 0.3730) | 65/100 (0.650; 0.5525 to 0.7364) | 38/100 (0.380; 0.2910 to 0.4779) | pass 144, wrong_kind 145, wrong_module 2, wrong_action 12, wrong_arguments 37 | none kept |
| granite-4.0-h-1b-IQ4_XS | 789 | 198/340 (0.582; 0.5293 to 0.6336) | 95/140 (0.679; 0.5973 to 0.7503) | 65/100 (0.650; 0.5525 to 0.7364) | 38/100 (0.380; 0.2910 to 0.4779) | pass 198, wrong_kind 113, wrong_module 3, wrong_action 10, wrong_arguments 16 | 84 / 26 (plain 140, routed 198; p 0.0000) |
| granite-4.0-h-350m-Q4_K_M | 212 | 151/340 (0.444; 0.3922 to 0.4973) | 61/140 (0.436; 0.3564 to 0.5185) | 65/100 (0.650; 0.5525 to 0.7364) | 25/100 (0.250; 0.1755 to 0.3430) | pass 151, wrong_kind 143, wrong_module 2, wrong_action 14, wrong_arguments 30 | none kept |
| xLAM-2-1B-fc-r-Q4_K_M | 940 | 200/340 (0.588; 0.5352 to 0.6393) | 89/140 (0.636; 0.5534 to 0.7108) | 65/100 (0.650; 0.5525 to 0.7364) | 46/100 (0.460; 0.3656 to 0.5574) | pass 200, wrong_kind 104, wrong_module 3, wrong_action 14, wrong_arguments 19 | none kept |

### Speed detail (three repeats on one server start, recommended server line)

| model file | median s per request (3 repeats; spread) | worst s | prompt tok/s | generation tok/s | peak MiB | first request s | load to ready s | prepare-slots s | state MiB | load before / after (one minute) | quiet | 1200m limit | 800m limit |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| granite-4.0-h-350m-Q4_K_M.gguf | 0.30 (0.30 to 0.31) | 0.72 | 201 | 92 | 381 | 0.22 | 1.1 | 33 | 926 | 2.88 to 2.96 / up to 3.93 | quiet | survives, peak 381 MiB, median 0.30 s, worst 0.69 s | survives, peak 381 MiB, median 0.31 s, worst 0.62 s |
| LFM2.5-350M-Q4_K_M.gguf | 0.24 (0.24 to 0.25) | 0.55 | 400 | 118 | 292 | 0.25 | 0.8 | 21 | 72 | 2.87 to 2.98 / up to 3.73 | quiet | survives, peak 292 MiB, median 0.25 s, worst 0.57 s | survives, peak 292 MiB, median 0.25 s, worst 0.49 s |
| granite-4.0-350m-Q4_K_M.gguf | 0.30 (0.30 to 0.31) | 1.75 | 148 | 88 | 337 | 0.30 | 1.0 | 37 | 141 | 2.88 to 2.94 / up to 4.41 | quiet | survives, peak 337 MiB, median 0.28 s, worst 1.36 s | survives, peak 337 MiB, median 0.30 s, worst 1.60 s |
| Qwen3-0.6B-IQ4_XS.gguf | 0.44 (0.44 to 0.44) | 4.59 | 65 | 70 | 570 | 0.46 | 1.2 | 87 | 563 | 2.87 to 2.98 / up to 5.76 | quiet | survives, peak 571 MiB, median 0.47 s, worst 4.68 s | survives, peak 571 MiB, median 0.43 s, worst 4.41 s |
| Qwen3-1.7B-IQ4_XS.gguf | 0.81 (0.80 to 0.82) | 6.62 | 40 | 34 | 1222 | 0.44 | 1.6 | 121 | 563 | 2.90 to 2.95 / up to 6.66 | quiet | survives, peak 1221 MiB, median 0.85 s, worst 6.42 s | alive at the limit but no result after 15 minutes (swapless thrashing); stopped |
| xLAM-2-1B-fc-r-Q4_K_M.gguf | 0.89 (0.86 to 0.91) | 3.00 | 62 | 35 | 1119 | 0.64 | 2.5 | 60 | 144 | 2.92 to 2.99 / up to 5.69 | quiet | survives, peak 1119 MiB, median 0.95 s, worst 3.15 s | not run |
| granite-4.0-h-1b-IQ4_XS.gguf | 0.98 (0.93 to 1.01) | 1.97 | 54 | 35 | 1100 | 0.58 | 1.7 | 156 | 2366 | 2.86 to 2.98 / up to 5.18 | quiet | survives, peak 1099 MiB, median 0.97 s, worst 1.83 s | not run |
| Hammer2.1-1.5b.IQ4_XS.gguf | 0.94 (0.92 to 0.97) | 6.58 | 43 | 36 | 1039 | 0.61 | 1.4 | 125 | 141 | 2.92 to 2.94 / up to 5.90 | quiet | survives, peak 1039 MiB, median 0.96 s, worst 6.49 s | not run |
| granite-4.0-1b-IQ4_XS.gguf | 0.84 (0.83 to 0.85) | 6.59 | 50 | 34 | 1083 | 0.46 | 1.7 | 151 | 402 | 2.90 to 2.95 / up to 7.22 | quiet | survives, peak 1083 MiB, median 0.83 s, worst 6.55 s | not run |
| Qwen3.5-2B-IQ4_XS.gguf | 1.17 (1.14 to 1.18) | 6.60 | 44 | 28 | 1396 | 0.56 | 2.1 | 128 | 871 | 2.87 to 2.97 / up to 5.54 | quiet | survives, peak 1221 MiB, median 1.90 s, worst 7.63 s | not run |
| Qwen3.5-0.8B-Q4_K_M.gguf | 0.56 (0.54 to 0.56) | 3.58 | 90 | 50 | 762 | 0.29 | 1.7 | 71 | 871 | 2.92 to 2.99 / up to 5.73 | quiet | survives, peak 762 MiB, median 0.56 s, worst 3.42 s | survives, peak 762 MiB, median 0.57 s, worst 3.58 s |
| functiongemma-270m-it-Q4_K_M.gguf | 0.52 (0.51 to 0.53) | 2.86 | 83 | 52 | 406 | 0.44 | 1.2 | 45 | 181 | 2.84 to 2.99 / up to 4.45 | quiet | survives, peak 406 MiB, median 0.51 s, worst 3.02 s | survives, peak 406 MiB, median 0.50 s, worst 3.06 s |

The load column is the one-minute load average read before the three runs (lowest to highest) and the highest read after a run. Columns: median of the three medians (their lowest to highest), worst single request of all three runs, prompt and generation tokens per second (restored prompt tokens not counted), `VmHWM` of the server, the first request after a fresh server start with the states on disk, seconds from `docker run` to a healthy server, seconds of `prepare-slots`, size of the 21 state files. The 1200m and 800m cells are one run each.

Every model gets the same 65 of 100 `none` cases: the router's decline decides those, no model is involved. What the model changes is `act` (best possible with this router: 130 of 140 have the right module) and `ambiguous` (asks).

### Paired with plain `two_step`

`evalrun pair` refuses runs of two strategies, so the pairs come from `evalrun gates pairs` (the same 340 cases, verdict by verdict; McNemar exact test). Plain runs kept: Q4_K_M files of four models (`results/gates2/*/base.jsonl`); the routed runs of three of them are IQ4_XS, which the quantization sweep found not distinguishable from 4-bit `Q4_K_M` for these models.

| model | plain passes | routed passes | cases gained | cases lost | p |
|---|---|---|---|---|---|
| Hammer 2.1 1.5B | 137 | 196 | 76 | 17 | < 0.0001 |
| granite-4.0-h-1b | 140 | 198 | 84 | 26 | < 0.0001 |
| Qwen3.5-2B | 131 | 194 | 83 | 20 | < 0.0001 |
| Qwen3.5-0.8B | 69 | 173 | 112 | 8 | < 0.0001 |

Per kind for Hammer (routed against plain): `act` 11 gained, 12 lost; `none` 29 gained, 5 lost; `ambiguous` 36 gained, 0 lost. The gain comes from `none` and `ambiguous`; `act` is flat.

### Candidate step-two wording (`data/prompts/candidates/v3/step2.txt`), five best models

| model | default overall | candidate overall | `act` default / candidate | `ambiguous` default / candidate | cases gained / lost by the candidate |
|---|---|---|---|---|---|
| Qwen3-1.7B IQ4_XS | 207 | 204 | 97 / 98 | 45 / 41 | 4 / 7 |
| xLAM-2-1B Q4_K_M | 200 | 205 | 89 / 94 | 46 / 46 | 12 / 7 |
| granite-4.0-h-1b IQ4_XS | 198 | 194 | 95 / 97 | 38 / 32 | 5 / 9 |
| Hammer 2.1 1.5B IQ4_XS | 196 | 195 | 95 / 98 | 36 / 32 | 7 / 8 |
| Qwen3.5-2B IQ4_XS | 194 | 193 | 93 / 93 | 36 / 35 | 6 / 7 |

The candidate raises correct actions on four of five models (+1 to +5) and lowers asks on four (-1 to -6); overall it moves between -4 and +5, total -4 over the five models. That is no effect. It stays a candidate; the default step-two prompt is unchanged.

## Memory limits

- `--memory 1200m`: every model run survives with no failed request, including Qwen3.5-2B (peak 1221 MiB, but 1.90 s per request against 1.17 s: the model file barely fits, the page cache is under pressure). Models whose unlimited peak is under about 1.1 GiB are unchanged in speed.
- `--memory 800m`: run for the models whose file plus about 260 MiB of server memory (the overhead measured on Qwen3-1.7B) fits: the three 350M models, Qwen3-0.6B, Qwen3.5-0.8B (762 MiB peak) and FunctionGemma survive with the same speed. Qwen3-1.7B (964 MiB file) stayed alive at the limit but had made no result after 15 minutes of swapless thrashing and was stopped; it is recorded as "stalls". The 1B models (790 to 940 MiB files) were not run at 800m: the same arithmetic puts them above the limit.
- Peak memory is `VmHWM` of the server process, which counts file-backed pages; under a limit it can read about equal to the limit.

## Ranking for a 4 GB machine (about 3 GiB free for the server)

1. **Qwen3-1.7B `IQ4_XS`** (964 MiB file). Best accuracy, 207 of 340 (60.9 percent), 65 more passes than its plain `two_step` (142), 0.81 s per request, 1.2 GiB peak (1.2 GiB limit survived at the same speed), 563 MiB of states on disk. Reason: the most correct answers for about 1.2 GiB of memory and a sub-second reply; it also gets the most `act` cases right (97 of 140). It does not fit an 800 MiB limit.
2. **xLAM-2-1B-fc-r `Q4_K_M`** (940 MiB). 200 of 340 (58.8 percent), the best `ambiguous` result (46 of 100), 0.89 s per request, 1.1 GiB peak, and only 144 MiB of states (granite-4.0-h-1b needs 2.4 GiB for the same accuracy). Reason: within the noise of the first, with the lowest disk cost and the best asks; with the candidate step-two wording it reached 205 (+5, one run, inside the noise). No plain `two_step` run of this file exists on the 340 cases, so its gain is not measured.
3. **Qwen3-0.6B `IQ4_XS`** (351 MiB). 178 of 340 (52.4 percent), 0.44 s per request, 570 MiB peak, survives 1200m and 800m with the same speed, 563 MiB of states. Reason: the answer to "is a very small model enough": with the router and the rules in code a 0.6B model reaches 86 percent of the best result at about half the memory and half the time; it gets 77 of 140 `act` cases right against 97, so it fails on the harder action choices, not on declines. The three 350M models (212 to 226 MiB, 0.24 to 0.30 s, 292 to 381 MiB peak) reach 144 to 151: they decline the same 65 and get 41 to 61 `act` cases right, so they are a floor, not a choice, unless memory is under 500 MiB.

Not recommended: Hammer 2.1 1.5B, granite-4.0-h-1b (2.4 GiB of states) and granite-4.0-1b are inside the noise of the top two but gain nothing and cost more disk or time; Qwen3.5-2B is 1.2 to 1.9 s per request with a 1.4 GiB peak for 194 passes; LFM3-1.7B (170) and FunctionGemma 270M (130) are weak on asks and actions.

## What the figures cannot show

- **Fitted on the same file.** The router text, the threshold 4.5 and the two rules were chosen on these 340 development cases, and the router declines exactly the same 65 `none` cases for every model. Nothing here was run on held-out data (the test file stays untouched until the owner decides); expect the gain over plain to shrink on new requests, mostly the 65 declines and the asks, which come from the fitted parts. The offline estimate agreeing with the live run (see above) shows the composition is sound, not that the fit generalises.
- **One run per setting, 95 percent intervals about plus or minus 5 points** (Wilson, 0.52 to 0.66 for the top six). Qwen3-1.7B (207) against granite-4.0-1b (193) is a 14 case gap; the top six are not distinguishable from each other, and the gaps between 207, 200, 198, 196, 194 and 193 should not be read as a ranking by accuracy alone. Differences between default and candidate wording (-4 to +5) are inside the noise.
- **Timings were not taken on a quiet machine.** The desktop and other sessions kept the one-minute load near 2.9 before every run (the script waits for under 3, so every run started at 2.86 to 2.99) and up to 4 to 7 during it, partly from other model servers and desktop programs sharing the cores; the load is recorded beside every figure in `results/routed/timing.tsv` (columns 4 and 5). The medians repeat within 0.01 to 0.09 s across three runs; the worst case (3 to 7 s) is one slow request per run, not a typical one, and the three repeats are on one server start.
- **Accuracy and speed settings differ.** Accuracy ran at context 4096 without saved states; speed at context 1024 with states. On the same 68 cases the verdicts agree on 58 to 68 of 68 for the models in the table (0 to 3 differences, except 9 to 10 for the two granite 350M models, whose speed-setting runs pass 34 and 32 against 30 and 30 in the accuracy runs); the accuracy figures are taken from the accuracy runs.
- **Not measured:** a cold disk (the states were in the page cache after `prepare-slots`; `server-tuning.md` measured the direct read of the largest file at 0.04 to 0.13 s), a slower processor, the 4 GB machine itself, a model whose limit run was skipped by the fit arithmetic above, FunctionGemma and and any quantization other than the one named.
- The first request after a server start costs about what any later one does (0.2 to 0.6 s with a restored state; column in the raw file), and the server is ready 0.8 to 2.5 s after start with `--load-mode none`; `prepare-slots` takes 21 to 156 s once per model, prompt text and server version.

## Reproduce

```
cargo build --release
STRATEGY=routed POD_PREFIX=fa-routed bench/box-sweep.sh on data/cases/dev.jsonl results/raw/routed <model file>...
STRATEGY=routed STEP2_PROMPT=data/prompts/candidates/v3/step2.txt POD_PREFIX=fa-routed bench/box-sweep.sh on data/cases/dev.jsonl results/raw/routed <model file>...
bench/routed-timing.sh <model file> results/raw/timing [--memory 1200m --reps 1]
node bench/routed-table.ts results/raw/routed results/routed/timing.tsv <models dir>...
```
