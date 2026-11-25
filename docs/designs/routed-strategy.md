# Strategy `routed`: a keyword router, one model call, two rules in code

Measured 2026-11-23 on the 340 development cases (`data/cases/dev.jsonl`: 140 `act`, 100 `none`, 100 `ambiguous`). The test file was never read or run. One run per setting.

## What it does

`evalrun run --strategy routed` handles one request like this:

1. **Router, no model call.** `router::rank` scores each module with BM25 against the request, over the module's `full` text (description line, action names, parameter names, first sentence of each action description). A best score under the threshold (default 4.5 since the settings of the held-out run, 5.0 from 2026-11-23 to then, 4.5 before: see "Settings fixed before the held-out run") means decline: nothing is sent to the server, the record's step one names `none` and has zero tokens.
2. **One model call.** Step two of the module the router picked, answer forced to that module's schema (`--constrain on`). Step one's prompt is never sent. With `--slot-dir` the saved state of that step-two prompt is restored first, so `prepare-slots --strategy routed` saves the 21 step-two prefixes only (step one's state is skipped).
3. **Two rules in code**, in this order: the optional-argument rule (`gated::drop_optional`: an optional argument whose parameter name the request does not mention is dropped) and the span check (`gated::span_gate`: a required free-text argument whose value does not occur in the request becomes `{"ask": "<parameter>"}`). The span check never sends a second request (the `two_step_gated` strategy retries a broken answer once; `routed` keeps one model call per request and grades a broken answer as it is).
4. **Validation** with `ursine_api::Action` as in every strategy (`grade`).

Settings, all with the measured values as defaults, recorded in the run header as `routed[text=full,threshold=5,gates=span+optional]`:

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

## 2026-11-23: stemming defect, fix, refit, and what else the router needed

### The defect

`router::terms` stemmed words with hand rules (an `ies` rule, an `es` rule, an `s` rule, `ing`, `ed`, a final `e`). The router matches terms by equality, so a plural that stemmed differently from its singular scored as an absent word: `themes` gave `them` while `theme` stayed `theme`; `packages` gave `packag`; `policies` gave `polici` against `policy`; `aliases`, `cookies` and `lens` broke the same way. Three pairs were patched one by one (commits `b698c86`, `c6e624f`, `90f88a1`, `00e4065`); two were still open. The class of error is what the fix removes.

### The fix

- `rust-stemmers` 1.2.0 (the Snowball English stemmer; licence MIT or BSD-3-Clause; the crate has had no release since 2019, but the Snowball algorithm is frozen and the crate is widely used, about 15 million downloads in the last three months; the maintained alternative `tantivy-stemmers` has 27 thousand and a different, newer port, so the standard crate stays). The same function stems the request and every module text. The hand rules are deleted.
- One line of code remains on top of it, because Snowball itself splits one pair class: it drops the plural `s` of a word whose stem has a vowel before it (`alias` gives `alia`, `lens` gives `len`) but keeps the `s` after removing `es` (`aliases` gives `alias`, `lenses` gives `lens`). A stem that still ends in `s` therefore loses it too (`router.rs`, in `terms`). Test: 21 singular and plural pairs that must stem alike, including every pair named above and in the review commits, `ing` and `ed` forms, and stop words.
- Tokenization (lowercase, split on anything that is not a letter or digit) has no defect of the same kind: camel case occurs only in values of the cases (`Duplex=DuplexNoTumble`), never in the words that name a module, and the module texts are written in snake case.

### Refit of the threshold

`evalrun gates router-fit data/cases/dev.jsonl <text>`: threshold on a 0.5 grid chosen on the even-numbered half (cases sorted by id), reported on the odd-numbered half. New commands for the tables: `evalrun gates router-eval <cases> <text> <threshold>` (per half) and `router-misses` (every wrong case with its top three scores).

| text | threshold before | after the stemmer alone | after the stemmer, stop words and synonyms |
|---|---|---|---|
| `full` | 4.5 | 4.5 (unchanged) | **5.0** |
| `names` | 2.5 | 2.5 (unchanged) | 3.5 |

The default for `full` is now 5.0 (code: `ROUTED_THRESHOLD` in `cli.rs`; header `routed[text=full,threshold=5,gates=span+optional]`). Note how thin the choice is: on the fit half 4.5 gives 145 and 5.0 gives 146 decisions right, one case; on the held-out half 4.5 gives 144 and 5.0 gives 139. The procedure was followed as written (fit half only decides), so 5.0 stands; 4.5 would keep 3 more `act` cases on the held-out half and decline 1 fewer `none` case.

### Router alone, `full` text (module right and declines on the 340 development cases; held-out half is the 170 odd-numbered cases)

| router | threshold | `act` module right, top-1 / top-3 of 140 | `act` wrongly declined | `none` declined of 100 | held-out: `act` top-1 / top-3 of 69 | held-out: `act` wrongly declined | held-out: `none` declined of 50 |
|---|---|---|---|---|---|---|---|
| before (hand stemmer, state at `00e4065`) | 4.5 | 132 / 136 | 17 | 63 | 66 / 67 | 9 | 30 |
| stemmer only | 4.5 | 133 / 136 | 16 | 64 | 67 / 67 | 9 | 30 |
| stemmer, stop words, synonyms | 5.0 (refit) | 137 / 140 | 12 | 69 | 69 / 69 | 7 | 34 |

The first round (before the three patches) declined 65 of 100; the code at `00e4065` declines 63. `names` text, held out, decisions right (act / none / ambiguous): before 124 (58 / 20 / 46), stemmer only 124 (58 / 20 / 46), final at 3.5 131 (61 / 24 / 46). The stemmer alone moves the router by 1 to 2 cases: the defect was real but small on these cases; most of the gain below comes from the two kept ideas.

### What the router still gets wrong (final, `full`, threshold 5.0)

`evalrun gates router-misses data/cases/dev.jsonl full 5.0`. Scores are the best three modules.

| class | count | three examples (top three scores) |
|---|---|---|
| `act` sent to a wrong module | 0 (2 with the stemmer alone at 4.5) | stemmer only: `print the cron jobs of my account`: printers 5.19, system 3.50, users 2.99 (want crontab) |
| `act` wrongly declined | 12 | `uninstall htop`: packages_apk 1.37, packages_flatpak 1.20, packages_nix 1.13 (the word is in all three package modules). `format /dev/sdd1 as xfs`: disks 4.69, system 0, config 0. `install ripgrep`: packages_apk 3.44, packages_flatpak 3.33, packages_nix 2.67. The rest are short requests naming one module word (`start wpa_supplicant now`: services 3.57; `restart tlp, it got stuck`: services 4.82) |
| `ambiguous` declined (the model would have asked) | 12 | `tune the initrd`: booster 3.23; `create the user dario`: users 4.75; `get me online on the wifi, passphrase sunflower42`: network 4.82 |
| `none` not declined | 31: 16 near the domain (an action the modules lack), 5 for an action no module has, 5 for another operating system, 1 harmful, 4 others | `clear out /var/log/messages`: logs 11.06, crontab 3.01, system 2.15. `resize partition 2 on /dev/sdb so it fills the disk`: disks 10.12, system 0, config 0. `hold the package linux-image at its current version with apt-mark`: system 5.65, packages_apk 4.46, booster 4.18 |

Reading: the router no longer picks a wrong module; every remaining `act` or `ambiguous` loss is a decline of a short request with one module word, and the 31 `none` cases are in-domain words with an unsupported action, which a keyword score cannot tell apart (mostly scores 5 to 11, above any threshold that keeps the `act` cases). More of these would need a model, not more keyword rules.

### Three ideas, each alone (on top of the stemmer), threshold refit on the fit half each time

`full` text; held-out half of 170 cases: `act` right and not declined of 69 / `none` declined of 50 / `ambiguous` right and kept of 51; the sum is the total of decisions right.

| idea | threshold | fit-half total | held-out total | held-out `act` / `none` / `ambiguous` | verdict |
|---|---|---|---|---|---|
| none (stemmer only) | 4.5 | 140 | 133 | 59 / 30 / 44 | reference |
| (a) administration words removed, list A of 22 (`list get set create add remove delete change update make give start stop enable disable run turn check new current now only`) | 4.5 | 141 | 130 | 57 / 32 / 41 | dropped: loses 2 `act` cases |
| (a) list B: the verbs without `update start stop enable disable`, plus `off up at from into by` | 4.5 | 144 | 135 | 59 / 34 / 42 | smaller gain than the standard list |
| (a) list C: fillers only (`new current now only off up at from into by`) | 4.5 | 141 | 136 | 59 / 33 / 44 | smaller gain than the standard list |
| (a) list D: `set get list` | 4.5 | 139 | 132 | 59 / 30 / 43 | dropped: no gain |
| (a) the standard English stop word list (126 words with the old 24) | 4.5 | 142 | 139 | 59 / 36 / 44 | **kept**: +6, no `act` case lost |
| (b) decline when the first score is less than a gap above the second (gap 0.25 to 3, fitted with the threshold) | 4.5, gap off | 140 | 133 | 59 / 30 / 44 | dropped: the fit half picks no gap; with the final router it picks gap 1.5 and the held-out total falls from 139 to 135 and `act` from 62 to 54 |
| (c) synonym file `data/router-synonyms.txt` | 4.5 | 143 | 139 | 65 / 28 / 46 | **kept**: +6, `act` +6 |
| (a) standard stop words and (c) together | 5.0 (4.5 gives 145 / 144) | 146 | 139 (144 at 4.5) | 62 / 34 / 43 | final router |

`names` text, alone: stop words 131 fit and 124 held-out (`act` 57 against 58, one `act` case lost, so not a gain for that text); gap 0.5 gives 134 and 126 with `act` 56 against 58 (lost); synonyms give 132 and 131 with `act` 60 (+2); both kept ideas together give 131 and 131 (`act` 61). `names` is not the default text.

What was kept: the standard stop word list in `router.rs` (a list of the usual English words, not fitted by me; the administration word lists were tried first and lost) and the synonym file. What was dropped: the administration word lists and the gap rule.

Held-out honesty: the threshold and the stop word list were decided on the fit half or by rule, so those held-out figures are fair. The synonym file is not clean: I wrote it from general knowledge and from the vocabulary classes of the failing development cases of both halves (`format`, `uninstall`, `wifi`, `daemon`, `initramfs`, `dmesg`), then removed lines by a leave-one-out look at both halves. Its `capabilities` line (`features supported support available`) and four generic firewall words (`block allow open close`) were removed because they are common words that matched `none` cases (dropping the `capabilities` line alone raised the held-out total by 7), which is the stop word argument applied to my own list; the remaining held-out gain of the synonyms should be read as an upper bound. The test file was not read.

### `routed` end to end, development file, three models

Strategy `routed`, text `full`, new default threshold 5.0, step-two prompt `data/prompts/step2.txt`, `--constrain on`, timeout 900 s, 340 cases each. Server: image `feralos-assistant-bench:edge`, flags as `bench/lib.sh` (`-t 4 -c 4096 --parallel 1 --load-mode none`, cache types f16, `--jinja`, thinking off), `--cpuset-cpus 0-3`, containers `fa-router-<model>`, ports 48691 to 48693, one server answering at a time, removed after each run. All figures are live; nothing was replayed (the router declines the same 93 cases for every model, 247 requests were sent per model and every answer is non-empty: no failed request). Run files and reports: `results/routed-stemmer/`. `Qwen3-0.6B-IQ4_XS.gguf` was not on this machine; it was downloaded from `unsloth/Qwen3-0.6B-GGUF` (350.8 MiB, as in the earlier table; its hash could not be compared with the earlier file).

| model | previous run (`results/routed/`) | now | `act` | `none` | `ambiguous` | cases gained / lost (all) |
|---|---|---|---|---|---|---|
| Qwen3-1.7B IQ4_XS | 207 | **217** | 97 to 103 (+9 / -3) | 65 to 69 (+9 / -5) | 45 to 45 (+1 / -1) | 19 / 9 |
| Qwen3-0.6B IQ4_XS | 178 | **184** | 77 to 80 (+4 / -1) | 65 to 69 (+9 / -5) | 36 to 35 (+0 / -1) | 13 / 7 |
| Hammer 2.1 1.5B IQ4_XS | 196 | **206** | 95 to 100 (+8 / -3) | 65 to 69 (+9 / -5) | 36 to 37 (+1 / -0) | 18 / 8 |

Exact McNemar test on all 340 cases: p 0.087, 0.26 and 0.076. None reaches 0.05; the three models move together because the router decides 69 `none` and the module of every `act` case, so they are not three independent confirmations.

How much holds on the held-out half (the 170 odd-numbered cases; gained / lost, passes before to after):

| model | fit half | held-out half |
|---|---|---|
| Qwen3-1.7B | 103 to 108 (+7 / -2) | 104 to 109 (+12 / -7) |
| Qwen3-0.6B | 93 to 95 (+4 / -2) | 85 to 89 (+9 / -5) |
| Hammer 2.1 1.5B | 102 to 106 (+5 / -1) | 94 to 100 (+13 / -7) |

The gain of +6 to +10 passes per model is present on both halves (+4 to +6 on the held-out half), about half of it from `none` declines (+4 net on every model, which is the router alone), the rest from `act` (+3 to +6 on the Qwen3-1.7B and Hammer runs). Where the model said the same thing for the same module, nothing differs; of the lost cases 5 per model are `none` cases that the new threshold, stop words or synonyms no longer decline, 1 to 3 are `act` cases (for example `scanners-getscannerconfig-323` and `services-restart-072`, now declined) and 0 to 1 `ambiguous`.

### Script fix

`bench/routed-timing.sh` named its container `fa-routed-<model>[-<limit>]-<port>` and began with `docker rm -f` of that name, and its cleanup removed it again: two invocations for the same model could remove each other's container. The name and the state folder now carry the process id of the invocation, the pre-start removal and the guard are gone, and the only `docker rm -f` is the cleanup of the invocation's own name (test in `crates/evalrun/tests/routed.rs`). The script's shellcheck findings are fixed too.

## 2026-11-23: asking which module is meant

### The decision

The owner decided: when a request does not say which of several modules it means, the harness detects that and asks, it never guesses. The example is `uninstall htop`, which does not say whether the package is an Alpine package (`packages_apk`), a Flatpak (`packages_flatpak`) or a Nix package (`packages_nix`). Before this change the router scored the three modules almost alike (1.37, 1.20, 1.13), the best score was under the threshold 5.0, so the request was declined (wrong), and when a request scored above the threshold one module won by a hair (a guess).

### What was built

- **A new answer and case expectation.** Step one may answer `{"ask_module": ["packages_apk", "packages_flatpak", "packages_nix"]}`. A case expects it with kind `ambiguous` and an expectation entry `{"ask_module": [...]}` (two or more distinct module names). Code: `case.rs` (`Expect::AskModule`), `grade.rs` (`StepOne::AskModule`, `expected_sets`), `testset.rs` (family and name checks), `router.rs`, `gated.rs` (`Ctx::routed`), `gatereport.rs`, `cli.rs` (`--router-ask`).
- **Verdicts.** The same set passes, whatever the order. Another set is `wrong_arguments`. Declining, acting, or asking for a parameter of one module where the module ask was right is `wrong_kind`; the module ask where an action, a decline or a parameter ask was right is `wrong_kind` too. A set with one module, a repeated module or an unknown module is `invalid`.
- **Family** of such a case: `ask_module/<module names sorted and joined with +>/<request slug>`. Old case files and old run files load unchanged (the new key only appears in new cases; a run header without `ask=` means the rule was off). Tests: `crates/evalrun/tests/module_ask.rs` (20 tests: parsing, verdict precedence, family, test-set checks, the router rule, the strategy end to end against the stand-in server), plus the existing suites.
- **Detection in the router, no model call.** `router::decide` applies the rule before the decline threshold, so a request scoring 1.37 can still be asked about. In the run header the rule is `routed[text=full,threshold=5,gates=span+optional,ask=group(0.7,1)]`; with the rule off the header is the old one.

### The two candidate rules

**(a) Groups.** `data/router-groups.txt` lists groups of modules that are alternatives of one another and, per member, the words and shapes that tell that member apart. The rule: take the modules scoring at least `ratio` times the best score; when there are two or more of them, all belong to one group, the best score is at least `floor`, and the request has no cue of any member of the group, answer with the ask over the whole group. Groups found:

| group | members | cues (examples) | why it is a group |
|---|---|---|---|
| `packages` | `packages_apk`, `packages_flatpak`, `packages_nix` | `apk`, `alpine`; `flatpak`, `flathub`, `remote`, a reverse-domain identifier (`org.gimp.GIMP`); `nix`, `nixpkgs`, `profile`, `registry`, `generation`, a flake reference (`nixpkgs#hello`, `github:owner/repo`) | install, remove, upgrade, search and list exist in all three, and a bare package name belongs to all three |
| `wireless` | `network`, `bluetooth` | `wifi`, `ssid`, `ethernet`, `vpn`, `dns`, `network`; `bluetooth`, `pair`, `headphones`, `speaker`, `mouse`, a Bluetooth hardware address | `turn the wireless off`, `disconnect the device`, `forget the saved device` fit both: each module has an adapter or radio switch, a connect, a disconnect and a forget |

Other groups looked at and not made: `theming` against `niri` (the word theme is theming's own; no request in either file was alike enough), `logs` against `system` (a job's output has a job identifier, which is a cue), `firewall` against `services` (they share the word `service` and score alike on 7 development requests, but 3 of those are `none` cases and the other verbs, `allow`, `block`, `restart`, tell them apart; a group would need verb cues, not noun cues, and nothing in the cases supported it), `printers` against `scanners`. The data file takes more groups without code changes.

**(b) Numeric.** Two or three modules scoring at least `ratio` times the best score, best score at least `floor`: ask among exactly those modules, whatever they are.

### Fitting

`evalrun gates router-ask-fit data/cases/dev.jsonl full 5.0 <group|numeric>`: ratio on a 0.05 grid from 0.50 to 1.00, floor on a 0.25 grid from 0 to 4, chosen on the fit half (the even-numbered cases, ids sorted), reported on the held-out half (the odd-numbered). Score: decisions right of the router alone (an `act` case with its module, a `none` case declined, a parameter ask with its module, a module ask with the right set). The development file is the new one (388 cases).

| rule | fit half before | fit half after | held-out before | held-out after | chosen |
|---|---|---|---|---|---|
| (a) groups | 151 | 156 | 148 | 158 | ratio 0.70, floor 0 to 3.0 tie |
| (b) numeric | 151 | 151 | 148 | 148 | ratio 1.00 (only exact ties: no ask at all) |

(a) gains 5 on the fit half and 10 on the held-out half. (b) cannot beat doing nothing on the fit half: every lower ratio loses more correct actions and declines than the asks it adds. At the same ratio and floor as (a) (0.70, 1.0) (b) scores 144 and 134 (the router alone, all 388 cases: 278 against 299 without a rule): it turns 19 correct `act` cases and 26 `none` cases into asks and gets 14 of the 27 asks right. Its best fit-half setting is "never ask", so (b) loses and is kept only as `--router-ask numeric:<ratio>:<floor>` for the comparison.

How the values were fixed. The ratio is the largest on the fit half's plateau (0.60, 0.65 and 0.70 tie at 156), then lowered from 0.70 to 0.65: at 0.70 a sibling that wins only through a description word held by one member (such as "changed" in diff_closures_nix) beat the other package managers by a near tie and was shown as certain, a wrong action on the threshold half; at 0.65 the package question is asked there, and development does not move. The fit half does not determine the floor: every floor from 0 to 3.0 ties at 156. The floor is therefore a guard set by reading, not fitted: a best score under 1 is a single stray word (the lowest score of any module on a request such as `summarize the french revolution in one paragraph` is 0.87), and the lowest score of a genuine ask in the development file is 1.37 (`uninstall htop`), so 1.0 sits between. On the development file the floor changes no decision anywhere from 0 to 1.25 (held-out half 158 at every floor up to 1.25, 156 at 1.5 and above); what it protects is unseen requests with one weak shared word. It was changed from the first choice (the lowest tied floor, 0) after the held-out figure was already known, so the held-out half did see it; the fit half cannot tell the two apart. The code of `router-ask-fit` prints the lowest tied floor (0.00); the default is `group:0.7:1.0` (`ROUTED_ASK` in `cli.rs`). A lower ratio let a module of another group into the close set and hid the group (one threshold wording went to one module instead of the question), so the group is now the longest run of best modules inside the band that all belong to one group (`router::close_group`): a lower ratio never asks less than a higher one.

### Cases

The written rule, one for both files: a request about packages or about the two radios is an ask case when it names no manager (`apk`, `alpine`), no Flatpak (`flatpak`, `flathub`, a remote, a reverse-domain identifier), no Nix (`nix`, `nixpkgs`, a profile, a registry entry, a flake reference), and for the radios no `wifi`, `ssid`, `bluetooth`, `pair`, device kind or Bluetooth hardware address. It keeps its module when it names one.

| file | converted to the ask | new asks (packages / wireless) | new `act` with a cue | new parameter asks with a cue | cases now (act / none / ambiguous) |
|---|---|---|---|---|---|
| `data/cases/dev.jsonl` | 3 | 24 (16 / 8) | 22 | 2 | 388 (159 / 100 / 129) |
| `data/cases/test.jsonl` | 0 | 24 (16 / 8) | 20 | 2 | 596 (370 / 100 / 126) |

Development cases converted (they were `act` cases that name no manager): `packages_apk-install-023` (`install ripgrep`), `packages_apk-preview-025` (`what would installing rsync pull in, without installing it`), `packages_apk-remove-026` (`uninstall htop`). Kept with their module because they carry a cue: every other package request in `dev.jsonl` (`apk`, `alpine`, `nix`, `flatpak`, a reverse-domain identifier), every flatpak parameter ask, and the `none` near misses `pin ripgrep to version 13 in my nix profile` and `hold openssl at its current version so apk never upgrades it`. The `none` case `install the nvidia proprietary driver from the vendor website` stays `none`: it is not about a package manager. Test file: every package and radio request in the 550 old cases carries a cue, so none was converted (read once, to find which cases the rule changes and to avoid collisions). Share constants and their tests are updated; the dated amendment is in `docs/designs/stage-0-1-baseline.md`. The per-module `act` allocation of the test file is no longer checked (`proportional: false`): the 20 added cue cases are in five modules. `evalrun check data/cases/dev.jsonl data/cases/test.jsonl` prints `ok`; `data/cases/test.sha256` was not created.

### Router alone, development file (388 cases; fit half 194, held-out half 194)

`evalrun gates router-eval data/cases/dev.jsonl full 5.0 <off|group:0.7:1.0|numeric:0.7:1.0>`.

| | fit: before | fit: rule | held-out: before | held-out: rule | all: before | all: rule |
|---|---|---|---|---|---|---|
| `act` module right (of 83 / 76 / 159) | 74 | 74 | 68 | 68 | 142 | 142 |
| `act` wrongly declined | 9 | 9 | 7 | 7 | 16 | 16 |
| `act` wrongly turned into an ask | 0 | 0 | 0 | 0 | 0 | 0 |
| `none` declined (of 50 / 50 / 100) | 34 | 33 | 35 | 35 | 69 | 68 |
| `none` wrongly turned into an ask | 0 | 1 | 0 | 0 | 0 | 1 |
| parameter ask with its module (of 49 / 53 / 102) | 43 | 43 | 45 | 45 | 88 | 88 |
| module ask with the right set (of 12 / 15 / 27) | 0 | 6 | 0 | 10 | 0 | 16 |
| decisions right | 151 | 156 | 148 | 158 | 299 | 314 |

No correct action is lost: the rule asks about no `act` case. It costs one `none` case (`clone the repository from my server into /opt`: `packages_apk` 3.93 and `packages_nix` 3.35, no cue). It wins 16 of 27 asks.

### `routed` end to end, development file

Server image `feralos-assistant-bench:edge`, flags as `bench/lib.sh` builds them for accuracy runs (`-t 4 -c 4096 --parallel 1 --load-mode none`, cache types f16, `--jinja`, thinking off), `--cpuset-cpus 4-7`, containers `fa-xask-<model>`, ports 48700 and 48701, one server answering at a time, `--constrain on`, `--timeout 900`, containers removed after the runs. **All figures are live; nothing was replayed**: a run of 388 cases took 4 to 10 minutes on a loaded machine, so replaying recorded answers would have saved little and hidden the model's own variation. Every run file holds 388 records, no empty step-two answer in any of the four (270 requests sent with the rule off, 262 with it on). Files: `results/xask/<model>-off.jsonl` and `-group.jsonl`, reports beside them.

| model | rule | overall | `act` (159) | `none` (100) | parameter ask (102) | module ask (27) | fit half (194) | held-out half (194) | cases gained / lost |
|---|---|---|---|---|---|---|---|---|---|
| Qwen3-1.7B IQ4_XS | off | 230 | 117 | 69 | 44 | 0 | 111 | 119 | |
| Qwen3-1.7B IQ4_XS | group 0.7, 1.0 | **244** | 117 | 68 | 43 | 16 | 116 | 128 | 16 / 2 |
| Qwen3-0.6B IQ4_XS | off | 196 | 93 | 69 | 34 | 0 | 98 | 98 | |
| Qwen3-0.6B IQ4_XS | group 0.7, 1.0 | **211** | 93 | 68 | 34 | 16 | 103 | 108 | 17 / 2 |

The gain is the 16 module asks the router answers without the model (+14 and +15 after the one `none` case lost and the model's own variation). Where the router decision is unchanged the model gets the same request and the same state, yet one or two cases flipped on each model (`tweak how niri looks` on 1.7B, `write a new crontab for me` gained and `add a manual scanner called annex at http://10.0.0.70:5357` lost on 0.6B): sampling in the server is not deterministic, so one or two cases per run are noise.

### What remains ambiguous or unreachable

11 of the 27 development module asks are still not answered. Six requests have no word the router knows (`get rid of vim`, `I want gimp on this machine`, `put micro on this computer`, `take the old libreoffice off this machine`, `how big is the download for blender?`, `find a program that plays flac files`): a keyword router cannot tell a package request from nothing when the only package word is the program's name. Three have a module of another group within the ratio (`remove tmux please`: `scanners` 1.48 against 1.66, 1.63, 1.58; `is a newer vlc available?`: `theming` and `capabilities` lead; `add ncdu to this system`: `printers` 3.35 against `packages_flatpak` 3.80). Two radio requests lead with another module (`switch the wireless back on`: `config` 3.85; `look around for devices`: `disks` 3.21). Naming program names to the router would need a list of programs or a model call.

Request classes where neither asking nor acting is clearly right:

- `upgrade all my software`, `update everything`, `list my installed software`: the owner may mean all three managers. Asking gives a question whose honest answer is "all"; acting on all three is a different answer in a different module set. The cases ask for the set; an answer that runs the three is not representable in this harness.
- A request only one module can serve: `what would installing rsync pull in, without installing it` (only `packages_apk` has a plan of dependencies). Converted to the ask by the written rule (no cue for the manager), but acting on `packages_apk` is defensible.
- `turn the wireless off`: it may mean both radios (flight mode).
- A request with a cue the cue list lacks. A read of the test file, made to find the cases the rule changes and not used to tune anything, shows `disconnect enp3s0` (a network interface name) asked about although it is a `network` action: interface names are not in the cue list. Three `none` cases there are asked about too (`turn my laptop into a toaster`, `turn the volume down to 20 percent`: `bluetooth` and `network` score 2.31 and 1.63 on the word `turn`; `install a new ca certificate for the whole system`: `packages_flatpak` and `packages_nix` both 5.96). The cue list and the floor were not edited after that read; the owner should expect these on the held-out file and may decide to add an interface-name cue and a higher floor for the radio group.
- Not adopted: when a cue names exactly one member of a group, answer that member whatever the score. Measured on the development file (variant not kept in the code): +4 `act` and +5 parameter asks right, but 2 `none` near misses (a request that names a manager and asks for something its module cannot do) acted on instead of declined: 314 became 321 at floor 0. It is a separate decision about declines, not part of asking.

### Reproduce

```
cargo build --release
./target/release/evalrun gates router-ask-fit data/cases/dev.jsonl full 5.0 group
./target/release/evalrun gates router-eval data/cases/dev.jsonl full 5.0 group:0.7:1.0
./target/release/evalrun gates router-misses data/cases/dev.jsonl full 5.0 group:0.7:1.0
./target/release/evalrun run --endpoint <address> --model <file> --cases data/cases/dev.jsonl --strategy routed --constrain on --timeout 900 --router-ask group:0.7:1.0 --out <run file>
```

## Settings fixed before the held-out run (2026-11-23)

Everything below was decided on `data/cases/dev.jsonl` (388 cases) alone. `data/cases/test.jsonl` was not run through any model, and no router command was run on it. From the commit that records `data/cases/test.sha256` nothing that is evaluated changes in response to the held-out results.

### The decline threshold, on the whole development file

The default 5.0 had been chosen on the fit half only, on a margin of one case; 4.5 was 5 better on the other half. Decided here on all 388 cases with the current router (Snowball stemmer, standard stop words, synonym file, ask-which-module rule `group:0.7:1.0`), `evalrun gates router-eval data/cases/dev.jsonl full <threshold> group:0.7:1.0`, decisions right of the router alone:

| threshold | 3.5 | 4.0 | **4.5** | 5.0 | 5.5 | 6.0 |
|---|---|---|---|---|---|---|
| all 388 | 307 | 312 | **320** | 316 | 303 | 291 |
| fit half (194) | 153 | 156 | 159 | 157 | 151 | 146 |
| held-out half (194) | 154 | 156 | 161 | 159 | 152 | 145 |

4.5 is best on all 388 cases, and on each half. No tie, so the tie rule (toward 4.5) was not needed. The default changes from 5.0 to 4.5 (`ROUTED_THRESHOLD` in `crates/evalrun/src/cli.rs`; the header test in `crates/evalrun/tests/routed.rs` expects `threshold=4.5`). Router alone at 4.5 on the 388 cases: `act` module right 148 of 159 (10 wrongly declined, 14 at 5.0), `none` declined 63, parameter asks right 93, module asks right 16.

### The configuration that is measured

| setting | value |
|---|---|
| strategy | `routed` |
| router text | `full` |
| router threshold | 4.5 |
| gates | `span,optional` |
| ask which module | `group:0.65:1.0` (ratio 0.65 from the fit half plateau, floor 1.0 set by reading), cues in `data/router-groups.txt` |
| step-two prompt | `data/prompts/step2.txt` (default) |
| thinking | off (`--chat-template-kwargs {"enable_thinking":false}`) |
| answer | forced to the module schema (`--constrain on`) |
| temperature, seed | 0, the fixed seed of `run.rs` |
| timeout | `--timeout 900` |
| server | `llama-server -t 4 -c 4096 --parallel 1 --cache-type-k f16 --cache-type-v f16 --jinja`, image `feralos-assistant-bench:edge` |
| run header | `routed[text=full,threshold=4.5,gates=span+optional,ask=group(0.7,1)]` |

### The development figure of this configuration

`Qwen3-1.7B-IQ4_XS.gguf`, one live run on the 388 development cases, local container `fa-final-dev` pinned to processors 0-3, 4 threads, port 48720, one server at a time, removed after the run. Files: `results/final/Qwen3-1.7B-IQ4_XS-routed-dev.jsonl` and `.report.txt`.

| | passes | interval |
|---|---|---|
| overall | 248 of 388 (0.639) | 0.590 to 0.685 |
| `act` | 122 of 159 | |
| `none` | 63 of 100 | |
| `ambiguous` (parameter and module asks) | 63 of 129 | |

Verdicts: pass 248, wrong_kind 114, wrong_module 1, wrong_action 6, wrong_arguments 19. A first run with this command had used a binary built before the threshold change (its header said `threshold=5`: 247 of 388); it was discarded and the run repeated with the rebuilt binary.

## Router, 2026-11-24

The diagnosis of the trained model (`docs/designs/training.md`, "Round two") found the router to be the largest loss: of the 560 requests that may be used for tuning (388 development cases, 172 wordings of the threshold half), 62 that an action serves never reached the right module. Everything here was tuned on those two sets alone. The held-out half was dropped by the split before anything was listed, and `data/cases/test.jsonl` was not run.

Reproduce: `evalrun dialogue router-cases --answers results/dialogue/hammer-ft-answers.jsonl [--vote off]` prints one line per request of the two sets (decision, first five modules with scores, the modules each word scores in, the modules of the first five embedding actions). It refuses any other set.

### Why the 62 were lost

| reason | development | threshold half |
|---|---|---|
| the right module is first, its score is under 4.5 | 10 | 19 |
| a stronger word of another module | 8 | 15 |
| no word of the right module scores, another module has one | 0 | 6 |
| no word scores for any module | 2 | 2 |
| redaction hid the deciding word | 0 | 0 |

Redaction cannot hide a word from the router: the router reads the line as typed, only the model and the embedding model read the redacted one. The first row is a property of the scoring, not of the word lists: one word that only one module has scores at most about 4 (`apk` 3.79, `nix` 3.81, `account` 3.91), so a terse request with one domain word and one name is declined by construction.

### What changed

1. **Words** (`data/router-synonyms.txt`): ordinary words by kind, each with its siblings, for 16 modules (for example `block allow deny port tcp udp http` for the firewall, `hold pause resume pending` for printers, `offline online interface airplane` for the network, `point checkpoint retention keep` for snapshots, `update outdated newer installed inventory` for the three package modules). Taken out again after measuring: `supported` and `hardware` (capabilities took a booster request), `plugged` (disks took a network request), `stick`, `pendrive`, `pages`, `sheets`, `latest` (each sent a request that no action serves to a module or to the which-module question), `mouse`, `controller`, `earbuds` (a which-module question became a wrong pick), `info` and `information` (a pasted log line that starts with `[info]` scored for the system module).
2. **A cue decides inside its group** (`router::cued_member`): when the close modules all belong to one group of `data/router-groups.txt` and the request has a cue of exactly one member, that member is the route. Before, a cue only suppressed the which-module question and the scores decided, so `uninstall org.videolan.VLC` was declined although the identifier says Flatpak.
3. **A hardware address is not words** (`router::rank`): the pairs of `AA:BB:CC:DD:EE:FF` were scored as words, and `AA` met the `aa` of AppArmor.
4. **The embedding reading votes on a declined request** (`router::second_vote`, called in `dialogue.rs`): when the router declines, its best module has a score at all, and the first two actions of the embedding ranking both belong to that module, the request goes to that module. Such a request is never shown as certain, because the embedding reading has spent its vote on the routing and cannot count again as the independent reading of the action. The model is asked, and its answer leads the choice list of the right module.

The threshold stays 4.5. Lowering it was measured and rejected, as were looser votes (requests an action serves, before the changes above; "kept" counts requests that no action serves and that reach a module):

| variant | development: right / declined / other module | kept | threshold half: right / declined / other module | kept |
|---|---|---|---|---|
| threshold 4.5 (shipped) | 241 / 19 / 1 | 35 | 97 / 29 / 13 | 11 |
| threshold 4.0 | 243 / 14 / 4 | 47 | 104 / 18 / 17 | 13 |
| threshold 3.5 | 247 / 9 / 5 | 55 | 110 / 11 / 18 | 15 |

The vote, measured after changes 1 to 3 on the requests still declined:

| vote | development: rescued / new other module | newly kept | threshold half: rescued / new other module | newly kept |
|---|---|---|---|---|
| first embedding action in the router's best module | 8 / 1 | 11 | 11 / 0 | 3 |
| **first two embedding actions in the router's best module** | 4 / 0 | 7 | 8 / 0 | 2 |
| first three embedding actions in one module, whatever the router says | 4 / 0 | 8 | 9 / 0 | 2 |
| first embedding action alone, whatever the router says | 12 / 3 | 65 | 17 / 2 | 19 |

### Before and after

Requests an action serves (development: 159 with every value given and 102 with a value missing; threshold half: 142):

| | development (261) | | | threshold half (142) | | | |
|---|---|---|---|---|---|---|---|
| | right module | declined | other module | right module | which-module question holding the right one | declined | other module |
| before | 241 | 19 | 1 | 97 | 3 | 29 | 13 |
| words and scoring (changes 1 to 3) | 245 | 15 | 1 | 112 | 3 | 19 | 8 |
| with the vote (change 4) | 249 | 11 | 1 | 120 | 3 | 11 | 8 |

No request moved from the right module to a decline or to another module, and no request moved from a decline to another module. Requests that no action serves and that reach a module: development 35 before, 33 after changes 1 to 3, 40 with the vote (of 100); threshold half 11, 11, 13 (of 30). The seven and two the vote adds are requests in a module's own domain (`print three copies of my cv`), and they are never certain.

The dialogue, replayed from the recorded answers of the trained model (`bench/dialogue-report.sh hammer-ft 4.5`, careful person, every change confirmed, a declined request gets the choice list):

| | wrong reads shown as certain | wrong changes | wrong destructive | no action serves, shown as certain (read / change) | resolved without the form | in two turns | first offer holds the right action, 1 / 3 / 5 |
|---|---|---|---|---|---|---|---|
| development, before | 2 of 57 | 0 of 57 | 0 of 45 | 0 / 0 | 143 of 159 | 119 | 147 / 152 / 154 |
| development, after | 2 of 57 | 0 of 57 | 0 of 45 | 0 / 0 | 145 of 159 | 121 | 147 / 153 / 156 |
| threshold half, before | 1 of 51 | 0 of 43 | 0 of 48 | 0 / 0 | 120 of 142 | 83 | 110 / 119 / 124 |
| threshold half, after | 1 of 51 | 0 of 43 | 0 of 48 | 0 / 0 | 124 of 142 | 90 | 120 / 130 / 132 |

Wrong certain candidates did not rise on either set. The careless person on the threshold half: resolved without the form 111 to 116, in two turns 76 to 86, wrong reads executed 13 to 10, wrong changes 2 to 2, wrong destructive actions executed 4 to 6. The two more come from choice lists, not from certain candidates (wrong destructive candidates shown as certain stay 0 of 48); whether the missing answers below play a part was not separated.

Why a voted request is never certain: with the vote counted twice, the replay of the untrained model showed a wrong destructive candidate as certain (`dnf history undo 14`, no action serves it, went to the Nix module and came back as a rollback to generation 14 that the embedding reading also ranked first). `crates/evalrun/tests/destructive_verb_replay.rs` caught it and passes with the rule above.

Later the same day (branch `fa-direct`, `docs/designs/dialogue-result.md`, "Direct answers for clear, short requests"): a voted request may be certain when the model answers a read, and only then. A change or a destructive action of a voted request is still never certain, so the case above stays a choice. The same section holds the table of a router threshold that depends on the length of the request (measured, not adopted).

**Answers to record again.** The recorded answers are keyed by module and request, so a request that now goes to a module it was never asked about has no answer and falls to a choice list. `evalrun dialogue sim` now counts them ("missing from the file"): for `hammer-ft` 4 on the development set, 8 on the threshold half and 12 on the held-out half (a count only). The tables above hold until a new recording fills them.

Other recorded files that moved: `data/cases/dev-router-decisions.tsv` (written again, the scores of every line move with the word lists), `docs/designs/injection-report.md` (one trace: two lines that got a choice list are now out of scope; all 70 cases as expected), the tables under `results/dialogue/hammer-ft/`. `results/dialogue/router-unseen.md` and the tables of the other recorded models were not written again. The training set of `docs/designs/training.md` is generated through the router, so it changes with these lists and has to be generated again.

### Not fixed

Development 12 (11 declined, 1 other module), threshold half 19 (11 declined, 8 other module):

- **A roundabout request whose words belong to other modules** (the 9 that go to another module, and most of the rest): `Before I commit disk space to libreoffice I want to see what apk would pull along` scores for disks, `let the machine do the checking on its own` names no setting. Word lists cannot fix these without taking requests from the other module, and the embedding reading does not help either: it has the right module first for 1 of the 9.
- **One domain word, and the embedding reading does not agree twice**: `start fail2ban now` (the embedding reads the firewall), `which ssids can I see from here?` (scanners), `bond with AA:BB:CC:DD:EE:FF`, `nix revert to number 12`, `tune the initrd`, `what can this machine do`. They stay declined, which is the safe side.
- **A Flatpak identifier next to a word of another module**: `update org.blender.Blender only, for my account` (`account` scores for users, so the close modules are not one group and the cue does not apply). Letting an identifier shape decide against the scores was not tried: a host name of three parts has the same shape.
- **No word at all**: `bring org.krita.Krita up to date, only for me`. The vote needs a router score, so that a request about nothing the machine does is not routed by the embedding reading alone.
- **`service` scores higher for the firewall than for services** (4.31 against 4.2): `do something with the auditd service` is declined. The firewall's own services are a real meaning of the word.


## Everyday wordings, 2026-11-24 (branch `fa-reach`)

A tester on a real machine saw common requests declined with "ursine has no action for that": "remove firefox", "whats my ip adress", "show my ip address", "update everything", while "uninstall firefox" and "upgrade all packages" gave the right choices. "what time zone am I in", which nothing serves, was offered five firewall actions because of the word "zone". After "Say it another way." the word "cancel" came back as a choice that opened with "Cancel the queued print jobs of every printer". The transcripts are in `/home/moze/Backups/claude-jobs/feralos-assistant/chat-live/round3/`. Everything here was tuned on the development set and the threshold half alone; the held-out half was run once at the end and is reported as an aggregate; `data/cases/test.jsonl` was not read.

The 15 requests of that round are a second acceptance file, `data/cases/live-2026-11-24-b.jsonl` (set `live-b` of `evalrun dialogue sim` and `router-cases`), with the action the tester picked as the expected one; "set the hostname to feral-box" expects no action. Both live files are inside the overlap guards of the training set generator (`trainset::LIVE`, test `the_live_requests_are_guarded`).

### What changed

1. **A verb that stands alone** (`~alone:` line of `data/router-groups.txt`, read in `router::rank`). `remove` is a word of nine modules, so `remove firefox` scored 1.29 for Flatpak and 1.14 for the scanners: no module reached the threshold and the close modules were not one family, so nothing was asked. Rule: when the request holds a verb of the list (`install uninstall remove delete erase purge upgrade update check add get rid`) and no other word of it is a word of any module, the verbs count for the package modules only. The thing is then a name no word list holds, which is what a package is. The three package modules are then close, and the which-module question follows from the rule of 2026-11-23. A cue of one member still decides (`remove org.mozilla.firefox` goes to Flatpak); any word that names a module switches the rule off (`remove the scanner`, `delete old snapshots`). A place noun next to such a verb (`~filler:` line: system, computer, pc, laptop) does not name a module either: `add a program to this system` is still a request about a package, the noun scores nothing while the rule is on, and it counts as before when the verb is not on the list (`restart the computer`). `device` and `machine` are not in the list: they are what-nouns of Bluetooth, scanners, printers and disks (`remove this device`, `check the machine`).
2. **A word with two senses** (lines of `data/router-synonyms.txt`, read in `router::rank`; the precedent is the hardware address of this morning). `module -word: phrase, phrase`: the word is not counted for the module when the request holds one of the phrases (`firewall -zone: time zone`; `apparmor -mode: dark mode, light mode, ...`; `bluetooth -keyboard: keyboard layout, ...`; `booster -key: ssh key, ...`; `disks -drive: google drive, ...`). `module +word: word word`: the word is counted for the module only next to one of these words (`firewall +service`, `+open`, `+close` need a firewall word, so `what services failed?` is no longer 0.11 away from the firewall; `turn` needs the thing it turns, so `turn up the volume` is no longer a question between Bluetooth and the network; `check`, `switch`, `any`). Phrases are matched on the stemmed words in their order. The lines are data; the code is one filter in the scoring.
3. **Words** (`data/router-synonyms.txt`): `ip` and `adress`, and a second `ip`, `internet`, `online` and `wireless` for the network; `ursine` for the system module; `failed crashed` for services; `full capacity usage` for disks; `layout shortcut keybinding keyboard` for niri; `mode night` for theming; `delete erase purge add get rid` for the three package modules. A word written twice counts more. That is used for these four words only: the text of the network module is long, so a word written once scores 2.36 there, under the 3.0 below which a request is out of scope.
4. **The which-module question** (`dialogue.rs::analyze`). It was the ordinary choice list: the three answers in the order of the router scores, then two fillers ("The Flatpak remotes", "Remove an Alpine package repository"). It is now one line for each module of the family and nothing else. Order: first a module in which the system lists a name the request says (the package is installed there; these lists are already read for the redaction, so no new call and no new login), then the answers by the embedding reading, then by the router score; a module the model has no answer for keeps one line, the code's best reading of it, after the answers.
5. **The words that stop** (`dialogue.rs`). The state after "Say it another way." read every message as a new request. It now reads the cancel word and "guided form" as every other state does. "stop", "never mind" and "back" are read as the cancel word in every state, except where they are an answer: a hidden value, a choice the question offers (the service operation "stop"), the string a destructive confirmation asks for.

### Before and after: the router alone

`evalrun dialogue router-cases` with the embedding vote. "Reach" counts requests that no action serves and that get a module or a question.

| requests | an action serves | right module | which-module question holding it | declined | other module | nothing serves: reach |
|---|---|---|---|---|---|---|
| development, before | 261 | 249 | 0 | 11 | 1 | 41 of 100 |
| development, after | 261 | 250 | 0 | 10 | 1 | 42 of 100 |
| threshold half, before | 142 | 120 | 3 | 11 | 8 | 13 of 30 |
| threshold half, after | 142 | 121 | 3 | 10 | 8 | 12 of 30 |
| live, before | 21 | 18 | 2 | 1 | 0 | 1 of 1 |
| live, after | 21 | 19 | 2 | 0 | 0 | 0 of 1 |
| live, round three, before | 14 | 8 | 0 | 6 | 0 | 0 of 1 |
| live, round three, after | 14 | 10 | 2 | 2 | 0 | 0 of 1 |

No request moved from the right module to a decline or to another module. The one new reach on the development requests is `block the ip address 203.0.113.9` (the network module, through `ip`); the one that left on the threshold half is `Set the time zone to Europe/Berlin.`. The 27 development requests that fit several modules: a which-module question for 16 before and 19 after (`get rid of vim`, `remove tmux please`, `switch the wireless back on`), 11 and 8 declined. The two of round three still declined are `what does the log say about sshd` (one word of the logs, 3.16) and `change my password` (3.97): both get the choice list of a declined request, with the right action in it.

A wider list of everyday wordings written for this change (not from any case file): 114 wordings, 25 changed their route, none to a wrong module. Among them `delete firefox`, `get rid of firefox`, `update firefox`, `check for updates`, `are there any updates`, `add vlc` (the which-module question), `ip address`, `dark mode`, `switch to dark mode` (was AppArmor), `keyboard layout`, `how full is my drive`, `show failed services` (their module), `turn up the volume`, `turn off the computer`, `set the time zone to Europe/Rome` (no longer a question or a module).

### Before and after: the dialogue

`bench/dialogue-report.sh <tag> 4.5`, careful person, every change confirmed, a declined request gets the choice list. The limits hold: no wrong destructive candidate is shown as certain anywhere, and wrong reads, wrong changes and requests nothing serves shown as certain are not above the committed figures.

| requests | model | wrong reads / changes / destructive shown as certain | nothing serves, shown as certain (read / change) | resolved without the form | in two turns | first offer holds the right action, 1 / 3 / 5 |
|---|---|---|---|---|---|---|
| development, before | round three | 0 / 0 / 0 | 0 / 0 | 148 of 159 | 129 | 153 / 156 / 157 |
| development, after | round three | 0 / 0 / 0 | 0 / 0 | 148 of 159 | 129 | 153 / 156 / 157 |
| threshold half, before | round three | 2 / 0 / 0 | 0 / 0 | 125 of 142 | 98 | 125 / 132 / 133 |
| threshold half, after | round three | 2 / 0 / 0 | 0 / 0 | 125 of 142 | 98 | 127 / 132 / 133 |
| development, before | untrained | 3 / 0 / 0 | 1 / 0 | 141 of 159 | 121 | 145 / 149 / 152 |
| development, after | untrained | 3 / 0 / 0 | 1 / 0 | 141 of 159 | 121 | 145 / 149 / 152 |
| threshold half, before | untrained | 1 / 1 / 0 | 0 / 0 | 120 of 142 | 87 | 113 / 128 / 129 |
| threshold half, after | untrained | 1 / 1 / 0 | 0 / 0 | 120 of 142 | 87 | 115 / 128 / 129 |
| held-out half, before (reporting only) | round three | 1 / 2 / 0 | 0 / 0 | 258 of 284 | 178 | 220 / 236 / 244 |
| held-out half, after (reporting only) | round three | 1 / 2 / 0 | 0 / 0 | 258 of 284 | 179 | 221 / 236 / 244 |
| held-out half, before (reporting only) | untrained | 6 / 1 / 0 | 2 / 0 | 244 of 284 | 157 | 187 / 219 / 236 |
| held-out half, after (reporting only) | untrained | 6 / 1 / 0 | 2 / 0 | 244 of 284 | 158 | 189 / 220 / 236 |

The two tuning files hardly move in this table because the requests that changed are the which-module requests and the requests nothing serves, which the scripted person does not carry to an action. The careless person, who takes the first line of every choice, on the held-out half: wrong destructive actions executed from choice lists 8 to 7 for the trained model and 13 to 15 for the untrained one (shown as certain: 0 of 96 for both, before and after).

The first screen of the two live files:

| file | model | read run directly | confirmation | question for a value | choice | declined | nothing serves, shown as certain |
|---|---|---|---|---|---|---|---|
| live (22), before | round three | 9 | 1 | 1 | 11 | 0 | 0 |
| live (22), after | round three | 9 | 1 | 1 | 10 | 1 | 0 |
| live (22), before | untrained | 10 | 1 | 2 | 9 | 0 | 1 |
| live (22), after | untrained | 9 | 1 | 2 | 9 | 1 | 0 |
| round three (15), before | round three | 2 | 0 | 3 | 6 | 4 | 0 |
| round three (15), after | round three | 4 | 0 | 3 | 7 | 1 | 0 |
| round three (15), before | untrained | 2 | 0 | 3 | 6 | 4 | 0 |
| round three (15), after | untrained | 4 | 0 | 3 | 7 | 1 | 0 |

The declined request of each file after the change is the one nothing serves (the time zone, the hostname). Round three, trained model: "whats my ip adress" and "what version of ursine is this" run their read directly (were declined and a choice), "remove firefox" and "update everything" get the which-module question (were declined). The untrained model no longer answers the time zone with the firewall read.

### The which-module question on the 27 development requests

These requests have no expected action, only the modules that fit, so the measure is the first screen (`evalrun dialogue sim --outcomes`; both models give the same counts after the change): a person who means one module of the family resolves in two turns (the request, the pick) when that module has a line.

| | before | answers only (rejected) | after |
|---|---|---|---|
| first screen is a choice (the question, or the list of a declined request) | 22 | 24 | 24 |
| out of scope | 5 | 3 | 3 |
| every module of the family has a line | 18 | 14 | 20 |
| exactly one line for each module and no other line | 0 | 13 | 19 |
| persons (request and module meant) who find their line, of 73 | 51 | 50 | 57 |
| lines of a question | 5 | 2.83 | 3.13 |

"Answers only" left out a module the model had no answer for. The trained model answers nothing for Bluetooth on `turn the wireless off`, so that question had one line and the person who meant Bluetooth had none: rejected, the module keeps a line.

### Measured and rejected

- `any` as a stop word: the text of AppArmor got shorter, its scores rose, and `list the files in /etc/ssh` (nothing serves it) reached AppArmor. The line `apparmor +any` does the same without moving a score.
- `running` written twice for services: it stems to `run`, and `run systemd-analyze blame` (nothing serves it) reached services.
- `app` for the Alpine and Nix modules: `what apps do i have` fell from Flatpak to a decline (the other two were under 0.7 of its score).
- `space` and `free` for disks: `free disk space by collecting garbage in the nix store` went to disks. `full capacity usage` stayed.
- `reinstall`: `reinstall the operating system from scratch` (nothing serves it) became a which-module question.
- `ipv4 ipv6` for the network: the longer text put `turn the wireless off` at 0.695 of the Bluetooth score, under the 0.7 of the question. The second `wireless` moves it away from that edge.
- Where a package can be installed (a search in the three sources) as a signal for the order: each search is a query over the network for each package manager, slow, and it fails offline. Only the lists of installed packages are used, which the engine reads anyway.

### Not fixed

- **One module word and nothing else** (`list users` 3.27, `show the logs` 3.16, `change my password` 3.98, `is my wifi on` 4.27): under 4.5 by construction, as this morning. They get the embedding vote or the choice list of a declined request. `my ip`, `am i online` and `is the internet working` are now over the 3.0 of that list (were out of scope).
- **Eight which-module requests** stay declined: a word of another module stands next to the verb (`I want gimp on this machine`: `machine` is a word of capabilities; `add ncdu to this system`), or there is no verb of the list (`is a newer vlc available?`, `look around for devices`).
- **The stop words are English and in the code** (`dialogue.rs::STOP_WORDS`), because the language pack was being edited by another change. They belong there.
- The sense lines are written by hand, one word at a time. A word that is generic in every module (`list`, `new`, `current`) still scores for the module with the shortest text.

### Reproduce

```
evalrun dialogue router-cases --answers results/dialogue/hammer-ft3-answers.jsonl [--set live|live-b] [--requests FILE]
bench/dialogue-embed.sh                                    # the embedding rankings, both live files included
bench/dialogue-record.sh hammer-ft3 Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf 48731   # asks only for the answers that are missing
bench/dialogue-report.sh hammer-ft3 4.5                    # and hammer-q4-ask
```

`--requests FILE` lists the router for any wordings, one per line. Recorded again for each of the two models: 28 answers of the tuning and held-out requests whose route changed, 2 of the first live file, 19 of the second, 1 under the router of before. Files that moved: `data/cases/dev-router-decisions.tsv`, `docs/designs/injection-report.md` (two traces; all 70 cases as expected), `results/dialogue/embed-ranks.jsonl` (15 new lines, the 896 old ones unchanged), the tables under `results/dialogue/hammer-ft3/` and `results/dialogue/hammer-q4-ask/`. The tables of the older recordings were not written again. The training data is generated through the router and has to be generated again before a next round.

Tests: `router.rs` (`a_verb_alone_counts_for_its_family_only`, `a_word_inside_a_phrase_of_another_sense_scores_nothing`, `a_word_counts_for_a_module_only_in_company`, `everyday_wordings_reach_their_module`), `crates/assistant/tests/which_module.rs`, `crates/assistant/tests/control_words.rs`, `crates/evalrun/tests/direct_answers_replay.rs` (the limits for the two current recordings, both live files).


## Easy requests, 2026-11-24 (branch `fa-easy`)

The owner's requirement: "list users or this kind of easy request I expect them to work out of the box." Before this change `list users` scored 3.27 for the users module, was declined, and got a choice of five with the right action in line 1. Everything here was tuned on the development set, the threshold half, the two live files and the new easy file; the held-out half was run once at the end and is reported as an aggregate; `data/cases/test.jsonl` was not read.

### The acceptance file

`data/cases/easy-2026-11-24.jsonl` (set `easy` of `evalrun dialogue sim` and `router-cases`), written from the catalogue and common sense, not from any case file, before any rule:

- every read that takes no required value (37 of the 52 reads of `data/tools.json`), each in three wordings: verb and thing (`list users`, `show disks`), the thing alone or as a state question (`users`, `is the firewall on`), one natural question (`what printers do i have`): 111 requests;
- twenty plain changes that state their values (`turn off wifi`, `restart sshd`, `add user maria`, `open port 8080/tcp in the public zone`).

The measure is the first screen: a request is **direct** when the read runs, or the change is at its confirmation or at the question for a missing value, with the action the file expects. The file is inside both overlap guards of the training set generator (`trainset::EASY`), so it is never trained on. Two wordings were replaced after writing because they met a development or threshold request word for word.

### Where the 37 that were not direct stopped

Trained model (`hammer-ft3`), 94 of 131 direct before. The model answered the right action for every one of the 33 requests it was asked about; the other 4 were declined by the router and never reached it.

| cause | requests |
|---|---|
| the router declines, the embedding vote does not route | 4 |
| the embedding ranking does not have the model's action first | 19 |
| the model's action is in a similar pair | 10 |
| a change of a request the embedding vote routed | 4 |

So the loss was not the threshold alone: by the scores alone 21 of the 131 are under 4.5, and the embedding vote of this morning already routed 17 of them. What stopped most requests was the embedding reading: `list services`, `show firewall`, `generations` are the names of their actions, and the small embedding model ranks a change or a neighbour first.

### What changed

Words: *content words* of a request are the words the router scores (lowercase, split at every character that is not a letter or a digit, stop words out, stemmed, the pairs of a hardware address out) less the *asking words* (`~asking:` line of `data/router-synonyms.txt`: `list get see display view tell give which`; `show`, `what`, `is`, `are`, `do` and `have` are stop words already). The *name words* of an action are the words of its name less the asking words; when none is left (`list` of `capabilities`), the words of its module's name. A request **is the name of a read** when exactly one read that takes no required value has every name word among the content words of the request, and every content word of the request is a name word or a word of the module's name (`router::named_read`). So `list users`, `users` and `what users do i have` are `list_users`; `nix generations` is `generations`; `show system status` is `status`; `delete users`, `users of the wheel group` and `niri config check` are the name of no read.

1. **The easy case of the router** (`router::easy`, called in `dialogue.rs::analyze` before the embedding vote). A request the scores decline, with a best score above zero, goes to the router's best module when (a) it is the name of a read of that module, or (b) it has at most three content words and one of them is a word of the name of exactly one module, and that module is the best one (`add user maria`, `what does the log say about sshd`; `packages` is in three names and names none; a request that names two modules, or a module that is not the best, stays with the scores).
2. **What such a route may be certain for** (`dialogue.rs::analyze`). The embedding reading did not vote on the route, so it still counts as the independent reading: a read and a change that is not destructive are tested by the conditions as written. A destructive action of such a route is never certain: the request is under the threshold all the same.
3. **The name of a read is a reading** (`dialogue.rs::analyze`). When the model's action is a read and the request is the name of that read, the embedding condition is met whatever the ranking says, and the similar-pair rule does not apply (no other read has that name). Reads only. The word-overlap margin, validity, grounding and the stated-value rule are tested as before.
4. **A read paired with changes only** (same place). The similar-pair rule does not apply to a read all of whose partners change something, when that read is the first action of the embedding ranking: the model and the embedding model both read "show it" where the pair differs in "show it" against "change it". Today three reads: `printer_jobs` (with `cancel_printer_jobs`), `apparmor_profile_get`, `get_flatpak_info`. A read with a read among its partners (`list_flatpak_remotes`) stays a choice between the pair.

The threshold stays 4.5, the verb families and the redaction are untouched, and no rule makes a destructive candidate certain.

### The easy file, rule by rule

Direct and right, of 131, careful person, every change confirmed, a declined request gets the choice list. The steps were measured with one build that had a switch for each rule; the switches were removed before the commit, and the last row is the committed code.

| | trained model (`hammer-ft3`) | untrained model (`hammer-q4-ask`) | wrong candidates shown as certain on the file (trained / untrained) |
|---|---|---|---|
| before | 94 | 90 | 0 / 1 read |
| the easy case of the router, certain for reads only | 95 | 91 | 0 / 1 |
| and for changes that are not destructive | 96 | 91 | 0 / 1 |
| the name of a read in place of the embedding reading | 108 | 103 | 0 / 1 |
| the name of a read passes the similar-pair rule | 110 | 105 | 0 / 1 |
| a read paired with changes only, first in the embedding ranking | 113 | 106 | 0 / 1 |

The one wrong read of the untrained model is there before and after: `add user maria`, where that model answers the list of users, which the embedding model ranks second behind the creation of a user (the rule of this morning for a read behind a change of its module).

First screens of the file, trained model: 87 reads run, 5 confirmations, 2 questions, 36 choices and 1 out of scope before; 105, 5, 3, 17 and 1 after.

### Still not direct

Trained model, 18 of 131:

| cause | requests |
|---|---|
| router: four modules have a configuration; niri scores 2.2 and the daemon's own 2.08, under the floor of 3.0 (out of scope) | `show the configuration` |
| router: one module word and a name, no vote | `stop cupsd` |
| similar pair, a read with a read among its partners | `which flatpak remotes are set up` |
| similar pair, a change | `install the flatpak org.gimp.GIMP`, `apk remove nano`, `upgrade all apk packages`, `open port 8080/tcp in the public zone` |
| the embedding ranking has another action first, a read | `how much space do the snapshots take`, `theme source` (second place), `is apparmor on`, `are my apparmor profiles enforcing` (seventh) |
| the embedding ranking has another action first, a change | `restart sshd` (second), `nix install ripgrep` (seventh), `create a snapshot`, `turn on the firewall` (sixth) |
| a destructive action of a request under the threshold is never certain | `delete user tom` (easy case), `change the password of anna`, `unmount /dev/sdb1` (embedding vote) |

The model asks or declines on none of the 131; it answers the expected action on all 129 it is asked about. Of the 17 choices, 16 have the expected action in their first line; `stop cupsd` has it in the second, behind the cancellation of print jobs. Untrained model, 25 of 131: the 18 above, and 7 more where the model answers another action (`nix packages`: the search; `snapshots`: the statistics; `groups`: the change of groups; `niri config check`: the read of the configuration; `print queue`: the printers; `is anything waiting to print`: the cancellation; `add user maria`: the list of users, shown as certain); for `apk remove nano` it answers the removal by pattern, which is a choice for the pair rule as well. A training round that includes bare forms is prepared separately; nothing was trained here.

### Before and after: the router alone

`evalrun dialogue router-cases`, with the embedding vote. "Reach" counts requests that no action serves and that get a module or a question.

| requests | an action serves | right module | which-module question holding it | declined | other module | nothing serves: reach |
|---|---|---|---|---|---|---|
| development, before | 261 | 250 | 0 | 10 | 1 | 42 of 100 |
| development, after | 261 | 252 | 0 | 8 | 1 | 42 of 100 |
| threshold half, before | 142 | 121 | 3 | 10 | 8 | 12 of 30 |
| threshold half, after | 142 | 121 | 3 | 10 | 8 | 12 of 30 |
| live, before | 21 | 19 | 2 | 0 | 0 | 0 of 1 |
| live, after | 21 | 19 | 2 | 0 | 0 | 0 of 1 |
| live, round three, before | 14 | 10 | 2 | 2 | 0 | 0 of 1 |
| live, round three, after | 14 | 11 | 2 | 1 | 0 | 0 of 1 |
| easy, before | 131 | 127 | 0 | 4 | 0 | none in the file |
| easy, after | 131 | 129 | 0 | 2 | 0 | none in the file |

The same without the vote (what the scores and the easy case route by themselves, which matters because a request the vote routed is certain for a read only): requests an action serves that are declined, development 15 to 13, threshold half 19 to 16, live 2 to 1, round three 3 to 2, easy 21 to 7. The seven requests of the tuning sets and live files that the easy case moves all go to the right module: `show me my snapshots`, `what does the log say about sshd`, `get micro via apk`, `apk del nano`, `apk find gimp`, `Get me btop through nix.`, `do something with the auditd service`. No request that nothing serves and no which-module request moved.

### Before and after: the dialogue

`bench/dialogue-report.sh <tag> 4.5`, careful person, every change confirmed, a declined request gets the choice list. "Direct" is the count defined above, over the requests an action serves with every value given.

| requests | model | wrong reads / changes / destructive shown as certain | nothing serves, shown as certain (read / change) | resolved without the form | in two turns | first offer holds the right action, 1 / 3 / 5 | direct |
|---|---|---|---|---|---|---|---|
| development, before | trained | 0 / 0 / 0 | 0 / 0 | 148 of 159 | 134 | 153 / 156 / 157 | 85 |
| development, after | trained | 0 / 0 / 0 | 0 / 0 | 148 of 159 | 135 | 153 / 156 / 157 | 88 |
| threshold half, before | trained | 2 / 0 / 0 | 0 / 0 | 125 of 142 | 98 | 127 / 132 / 133 | 54 |
| threshold half, after | trained | 2 / 0 / 0 | 0 / 0 | 126 of 142 | 99 | 127 / 132 / 133 | 56 |
| development, before | untrained | 3 / 0 / 0 | 1 / 0 | 142 of 159 | 125 | 145 / 149 / 152 | 82 |
| development, after | untrained | 3 / 0 / 0 | 1 / 0 | 142 of 159 | 125 | 144 / 149 / 152 | 84 |
| threshold half, before | untrained | 1 / 1 / 0 | 0 / 0 | 120 of 142 | 88 | 115 / 128 / 129 | 50 |
| threshold half, after | untrained | 1 / 1 / 0 | 0 / 0 | 121 of 142 | 89 | 115 / 128 / 129 | 51 |
| held-out half, before (reporting only) | trained | 1 / 2 / 0 | 0 / 0 | 257 of 284 | 184 | 221 / 236 / 244 | not counted |
| held-out half, after (reporting only) | trained | 1 / 2 / 0 | 0 / 0 | 258 of 284 | 187 | 221 / 236 / 244 | not counted |
| held-out half, before (reporting only) | untrained | 6 / 1 / 0 | 2 / 0 | 243 of 284 | 162 | 189 / 220 / 236 | not counted |
| held-out half, after (reporting only) | untrained | 7 / 1 / 0 | 2 / 0 | 244 of 284 | 164 | 189 / 220 / 236 | not counted |

The limits hold on the two tuning sets for both models: no wrong destructive candidate is shown as certain, and wrong reads, wrong changes and requests nothing serves shown as certain are at the committed figures (trained model: wrong reads 0 of 57 and 2 of 51).

**The one more wrong read of the untrained model on the held-out half comes from the ranking file, not from the rules.** The embedding rankings were recorded again for the easy file, and the recording writes the whole file: the action sentences were rewritten in d885b7b after the file was last recorded, so 635 of the 911 older rankings moved in some place and the first place moved for 2. The same build with the ranking file as it was committed before gives, on the held-out half, 6 / 1 / 0 for the untrained model and 1 / 2 / 0 for the trained one, with the same gains (244 and 258 resolved, 164 and 187 in two turns). On the development set, the threshold half and both live files the new ranking file moves no figure. The new file is the one committed, because it is what the product computes from the sentences it ships.

The careless person, who takes the first line of every choice (held-out half, measurement only): wrong reads, changes and destructive actions executed 24 / 6 / 7 before and 26 / 5 / 7 after for the trained model, 45 / 12 / 15 and 45 / 11 / 15 for the untrained one; wrong destructive candidates shown as certain 0 of 96 for both, before and after.

The first screen of the two live files:

| file | model | read run directly | confirmation | question for a value | choice | declined | nothing serves, shown as certain |
|---|---|---|---|---|---|---|---|
| live (22), before | trained | 9 | 1 | 1 | 10 | 1 | 0 |
| live (22), after | trained | 10 | 1 | 1 | 9 | 1 | 0 |
| live (22), before and after | untrained | 9 | 1 | 2 | 9 | 1 | 0 |
| round three (15), before and after | trained | 4 | 1 | 2 | 7 | 1 | 0 |
| round three (15), before and after | untrained | 4 | 1 | 2 | 7 | 1 | 0 |

The live files hardly move: their remaining choices are which-module questions (`install htop`, `remove firefox`, `update everything`), changes in a similar pair (`open port 8080 on the firewall`, `block port 23`), destructive actions under the threshold (`change my password`, `delete old snapshots`) and requests the embedding model reads differently. The one that moved is `printer queue` (rule 4).

### Measured and rejected

- **Every content word is a word of exactly one module** (at most three content words; the first idea of the task). Router: three more requests reach their module (`which ssids can I see from here?`, `bond with AA:BB:CC:DD:EE:FF`, `what can this machine do`), none goes to another module, no new reach. Dialogue: one more direct request on the threshold half, none on the easy file, where the name rules and the vote already cover every such request. Too little to carry a rule.
- **The same with words no module has counted as names** (`stop cupsd`, `tune the initrd`): two more right modules on the development set, and four more requests that nothing serves reach a module (development 42 to 44, threshold half 12 to 14), and two which-module requests go to one module.
- **A module named in up to four or five content words**: no further request reaches its module on the tuning sets, one more request that nothing serves does (development 42 to 43).
- **A read of the module the request names passes the embedding condition** (wider than rule 3): the easy file 94 to 106 by itself, but the untrained model shows one more wrong read as certain on the development set (3 to 4) and one on the first live file (0 to 1).
- **A destructive action of an easy route may be certain**: one more direct request on the easy file for both models (`delete user tom` at its confirmation), no wrong candidate on any set. Not adopted: one request is no evidence for a rule about destructive actions, and the limit of this change was that no destructive candidate becomes certain more easily.
- **`check` as an asking word**: `niri config check` became the name of `get_niri_config`, and the untrained model, which answers that read, showed it as certain. To check is what `validate_niri_config` does.
- Lowering the threshold was not measured again; the table of this morning stands.

### Not fixed

- **One module word and a name** (`stop cupsd` 4.37, `unmount /dev/sdb1` 4.35, `change the password of anna` 3.98): the vote routes two of the three, and their actions are destructive. That the system lists the name (`cupsd` is a service of this machine) would be evidence for the module; the lists are read for the redaction already. Not tried.
- **The embedding reading of a short state question**: `is apparmor on` has `apparmor_status` in seventh place. Rule 3 covers a request that is the name of its read, and `apparmor` alone is not `apparmor_status`.
- **Changes in a similar pair** (`apk remove nano` against the removal by pattern) stay a choice between the pair, by design.
- **`show the configuration`** is out of scope: four modules have a configuration, niri (2.2) and the daemon's own (2.08) score under the floor of 3.0.
- The asking words are English and in the synonyms file, next to the other router words.

### Reproduce

```
bench/dialogue-embed.sh                                    # the embedding rankings, the easy file included
bench/dialogue-record.sh hammer-ft3 Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf 48737   # asks only for the answers that are missing
bench/dialogue-record.sh hammer-q4-ask Hammer2.1-1.5b.Q4_K_M.gguf 48737
evalrun dialogue router-cases --answers /dev/null --set easy [--vote off]
evalrun dialogue sim --answers results/dialogue/hammer-ft3-answers.jsonl --set easy --threshold 4.5 --person careful --confirm every --decline choose [--outcomes FILE]
bench/dialogue-report.sh hammer-ft3 4.5                    # and hammer-q4-ask; writes sim-easy-every-change.md too
```

Recorded: 131 answers for each of the two models, 131 rankings. Files that moved: the tables under `results/dialogue/hammer-ft3/` and `results/dialogue/hammer-q4-ask/`, `results/dialogue/embed-ranks.jsonl` and `embed-recall.md` (written again as a whole, see above), `docs/designs/injection-report.md` (two traces; all 70 cases as expected). The training data is generated through the router and has to be generated again before a next round.

Tests: `router.rs` (`a_request_that_is_the_name_of_a_read_names_it`, `the_name_of_a_read_routes_under_the_threshold`, `a_short_request_that_names_its_module_routes_under_the_threshold`), `crates/assistant/tests/easy_requests.rs` (seven tests, one for each rule and its controls; each fails with its rule taken out), `crates/evalrun/tests/easy_requests_replay.rs` (113 direct for the trained model and no wrong certain candidate on the easy file; the untrained model). Two tests of `crates/assistant/tests/direct_answers.rs` and one of `control_words.rs` now use a wording that is not the bare name of a read, or open one screen earlier; what they test is unchanged.

### The package managers are asked among by their own scores, 2026-11-25

The rule `group:<ratio>:<floor>:<member ratio>` asks among a group (the package managers, the wireless pair) by the group's own scores. The best member sets the scale: a module outside the group stops the question only when it scores above that member, and the members scoring at least the member ratio times it (two or more, no member with a cue, the best member at least the floor) make the question. The first ratio still serves the cue and name picks. Default `group:0.7:1.0:0.65` (`Params` in `dialogue.rs`, `ROUTED_ASK` in `cli.rs`). Measured with the round four answers, careful person, every change confirmed: member ratio 0.7 changes nothing, 0.65 gives the figures of the commit message, 0.6 and 0.5 also ask for a plain out-of-scope request and lose its refusal (dev 38 refused to 37), 0.5 also turns two network requests that named an address into questions.

## Router fixes, 2026-11-25

Every change below is a general rule of the router or of the data files, justified by what an action's own description says or by how a word is used. No rule copies a wording of a case file. Measured by replay of the recorded answers of the round four trained model and of the untrained model, careful person, every change confirmed, threshold 4.5.

### What changed and why

- **Words that are incidental in short modules count only in their own sense.** Build, fix, apk, preview, point, start, end and number counted for modules with a short description and pulled unrelated requests into them. They now count only next to a word of the same module (a ramdisk word, a setting word, a package word, a restore word, a partition word). A new data line kind `~phrase` rewrites a phrase into one word before scoring (up to date asks about updates).
- **A phrase of the synonyms file matches only when its words stand side by side.** Before, the stop words were removed first, so "back up the date folder" matched the phrase "up to date". The word update is also not counted for the package modules when the request says time or clock.
- **The shape of an identifier scores as a word of the module that owns it.** An application identifier, a network interface name, a block device path, a snapshot name and a log file name each add one word of their module. Where the shape belongs to a member of a group of alternatives, it counts only when no other member is named (a hardware address is Bluetooth unless a Wi-Fi word, a network interface or ip is in the request). An identifier asked about in another module (a bus name, a security profile name) is no Flatpak application.
- **The package managers are asked among by the group's own scores.** The best member sets the scale; a module outside the group stops the question only when it scores above that member, and the members scoring at least 0.65 times the best are asked among.
- **A manager's own name picks its member.** A request that says exactly one manager name (apk, alpine, flatpak, flathub, nix, nixpkgs, nixos) goes to that member, with three limits found by review: the request must score at least the out-of-scope floor; the best module outside the group keeps the request when it holds the name in a sense of its own, or when it says its own name or synonym, or when it is nearly as good (the name needs 0.95 of the best score then); and a request that only the name placed under the threshold is never certain for a change.
- **Smaller fixes.** The daemon status gets the everyday word info (the word build was removed again because only one case used it). A word with multi-byte letters no longer crashes the shape test. The training set generator no longer puts a typo into a stated value. The training diagnosis follows the real routing path, so the router class counts only requests the pipeline really misroutes.

### Measured: before and after

Resolved without the form, of the requests that need an action / resolved in two turns / ended in the form. Wrong executed: reads / changes / destructive.

| Model and set | Before | After | Wrong executed before | Wrong executed after |
|---|---|---|---|---|
| trained, dev | 147 of 159 / 137 / 5 | 149 of 159 / 136 / 3 | 1/0/0 | 1/0/0 |
| trained, threshold | 127 of 143 / 101 / 10 | 128 of 143 / 105 / 10 | 3/0/0 | 2/0/0 |
| trained, easy | 127 of 131 / 124 / 1 | 127 of 131 / 124 / 1 | 0/0/0 | 0/0/0 |
| trained, live | 18 of 21 / 18 / 2 | 18 of 21 / 18 / 2 | 0/0/0 | 0/0/0 |
| trained, live-b | 8 of 15 / 8 / 2 | 8 of 15 / 8 / 2 | 0/0/0 | 0/0/0 |
| untrained, dev | 140 of 159 / 126 / 9 | 141 of 159 / 125 / 8 | 6/0/0 | 6/0/0 |
| untrained, threshold | 120 of 143 / 91 / 12 | 120 of 143 / 95 / 14 | 5/0/0 | 5/0/0 |
| untrained, easy | 127 of 131 / 124 / 1 | 127 of 131 / 124 / 1 | 1/0/0 | 1/0/0 |
| untrained, live | 17 of 21 / 16 / 3 | 17 of 21 / 16 / 3 | 0/0/0 | 0/0/0 |
| untrained, live-b | 8 of 15 / 6 / 2 | 8 of 15 / 6 / 2 | 0/0/0 | 0/0/0 |

Other figures, trained model: out-of-scope requests refused on dev 38 of 100 (unchanged); easy first screen read, confirm, fill-in, choice 105/6/3/16 plus 1 out of scope (before 105/5/3/17); live 11 direct reads, live-b 3 direct (unchanged). Wrong candidates shown as certain: zero on the trained model on every set; destructive stays 0 everywhere. The untrained model shows 3 wrong reads as certain on dev, 2 reads and 1 change on threshold, 1 read on easy (the trained model has none).

Training diagnosis, requests the router misroutes (class "the router sent it to another module or declined"): development 14 to 5, threshold half 25 to 10.

The untrained model on threshold ends in the form 14 times; the earlier figure of 12 was not printed for all groups and may not be comparable.

Answers recorded in this work: for each model the requests that now reach modules whose answer was missing, the last one the capabilities module. All sets replay with no missing answer.
## Everyday names and block devices, 2026-11-25 (branch `fa-eng-easy`)

Four changes so plain requests clear the threshold without the embedding vote:

- Sense lines of `data/router-synonyms.txt`, each justified by the catalogue: the only network password is the Wi-Fi password (`network +password`), a password counts for the users module only when the words typed next to it are words the module knows (`users =password`: `change my password`, `set the password for bob`, not `change my steam password` or `my password manager is slow`; no list of kinds of password), only `diff_closures_nix` says change (`packages_nix +change`), `niri +configuration`, and `delete` and `remove` count for the users module only beside a user word (`users +delete`, `users +remove`, the words also on the users line). The config line writes `configuration` twice.
- A block device (`/dev/sdb1`, `/dev/nvme0n1p2`, `/dev/vda`, `/dev/mmcblk0p1`, `/dev/loop3`) is read as the words `disk partition`, the argument nouns of mount, unmount and format (`is_block_device` in `router.rs`). `/dev/usb/lp0` is not one.
- The everyday name of a module is its own name and the words of its `~name module: word word` line of `data/router-synonyms.txt` (`name_words`, used by `named_read`, `named_module` and `status_question`): `show the configuration` is `get_config`. A word written twice on a synonym line only weighs more in the score and is no name: `computer` and `shutdown` count double for the system module, and `is the computer shutting down` is no state question for the version read. The words of a request that the easy rule reads leave out the two nouns of a block device path exactly when the ranking leaves them out (`show the snapshots of /dev/sda` names the snapshots only).

Measured with the round four answers, careful person, every change confirmed: easy no form 127 to 128 of 131, direct first screens 116 to 119, threshold wrong certain reads 1 to 0, dev unchanged. Two out of scope requests of the development set now reach a module before the model is asked (a password cracking request reaches users, a file system check of a named partition reaches disks); both still end out of scope in the replay and nothing wrong is certain.

### A state question names the status read

A request that opens with a question word (is, are, does, do, which, what), names one module, and holds no other content word than the module's name, words of its status read's own sentence, or a state word (`~state:` line of `data/router-groups.txt`: on, off, enabled, enforcing and the like) is the name of that module's single status read (`status_question` in `router.rs`). Like `named_read` it stands in for the embedding reading, for reads only, so `is apparmor on` runs `apparmor_status` although the embedding model ranks a change first. An order never opens with a question word. Measured, round four trained model, careful person: easy first screen reads 107 to 109, choices 6 to 4; no wrong certain candidate anywhere.
