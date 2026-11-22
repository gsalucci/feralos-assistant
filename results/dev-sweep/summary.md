# Development sweep: 200 cases of `data/cases/dev.jsonl`

One run per model, two-step strategy, answer forced to the schema (`on`); the five best also with the answer not forced (`off`).
Server flags as in `bench/lib.sh` (4 threads, context 4096, one slot, `--jinja`, thinking off), run in boxes by `bench/box-sweep.sh`. Report text per run: `results/dev-sweep/<model>-<on|off>.report.txt`. Raw run files stay in the ignored `results/raw/`.
The interval is the Wilson interval of the overall `on` accuracy. Speed lines inside the report texts reflect the load of the build servers and mean nothing.

| model | size MiB | overall (on) | interval | act | none | ambiguous | verdicts | overall (off) | act off | none off | ambiguous off |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Hammer2.1-1.5b.Q4_K_M | 940 | 0.5150 (103/200) | 0.4461-0.5833 | 0.5929 (83/140) | 0.6667 (20/30) | 0.0000 (0/30) | pass: 103, wrong_kind: 47, wrong_module: 15, wrong_action: 11, wrong_arguments: 24 | 0.4050 (81/200) | 0.4714 (66/140) | 0.5000 (15/30) | 0.0000 (0/30) |
| Qwen3.5-2B-Q4_K_M | 1222 | 0.4700 (94/200) | 0.4020-0.5391 | 0.4929 (69/140) | 0.8000 (24/30) | 0.0333 (1/30) | pass: 94, wrong_kind: 59, wrong_module: 8, wrong_action: 13, wrong_arguments: 26 | 0.4000 (80/200) | 0.4000 (56/140) | 0.8000 (24/30) | 0.0000 (0/30) |
| granite-4.0-1b-Q4_K_M | 976 | 0.4550 (91/200) | 0.3875-0.5242 | 0.5429 (76/140) | 0.5000 (15/30) | 0.0000 (0/30) | pass: 91, wrong_kind: 50, wrong_module: 25, wrong_action: 12, wrong_arguments: 22 | 0.3350 (67/200) | 0.3714 (52/140) | 0.5000 (15/30) | 0.0000 (0/30) |
| Qwen3-1.7B-Q4_K_M | 1056 | 0.4500 (90/200) | 0.3826-0.5192 | 0.4929 (69/140) | 0.7000 (21/30) | 0.0000 (0/30) | pass: 90, wrong_kind: 60, wrong_module: 13, wrong_action: 16, wrong_arguments: 21 | 0.3600 (72/200) | 0.3643 (51/140) | 0.7000 (21/30) | 0.0000 (0/30) |
| granite-4.0-h-1b-Q4_K_M | 859 | 0.4450 (89/200) | 0.3778-0.5143 | 0.4357 (61/140) | 0.8333 (25/30) | 0.1000 (3/30) | pass: 89, wrong_kind: 63, wrong_module: 15, wrong_action: 13, wrong_arguments: 20 | 0.3500 (70/200) | 0.3643 (51/140) | 0.6333 (19/30) | 0.0000 (0/30) |
| LFM3-1.7B-Q4_K_M | 1049 | 0.4050 (81/200) | 0.3394-0.4742 | 0.5143 (72/140) | 0.3000 (9/30) | 0.0000 (0/30) | pass: 81, invalid: 1, wrong_kind: 53, wrong_module: 21, wrong_action: 16, wrong_arguments: 28 |  |  |  |  |
| xLAM-2-1B-fc-r-Q4_K_M | 940 | 0.3750 (75/200) | 0.3109-0.4439 | 0.4214 (59/140) | 0.5333 (16/30) | 0.0000 (0/30) | pass: 75, invalid: 2, wrong_kind: 48, wrong_module: 27, wrong_action: 26, wrong_arguments: 22 |  |  |  |  |
| Qwen3.5-2B-UD-IQ3_XXS | 889 | 0.2900 (58/200) | 0.2315-0.3564 | 0.2571 (36/140) | 0.7333 (22/30) | 0.0000 (0/30) | pass: 58, invalid: 1, wrong_kind: 65, wrong_module: 24, wrong_action: 22, wrong_arguments: 30 |  |  |  |  |
| Qwen3.5-0.8B-Q4_K_M | 508 | 0.2850 (57/200) | 0.2269-0.3512 | 0.4071 (57/140) | 0.0000 (0/30) | 0.0000 (0/30) | pass: 57, wrong_kind: 63, wrong_module: 29, wrong_action: 21, wrong_arguments: 30 |  |  |  |  |
| LFM2-1.2B-Tool-Q4_K_M | 697 | 0.2050 (41/200) | 0.1549-0.2663 | 0.2786 (39/140) | 0.0667 (2/30) | 0.0000 (0/30) | pass: 41, invalid: 1, wrong_kind: 58, wrong_module: 44, wrong_action: 26, wrong_arguments: 30 |  |  |  |  |
| LFM2.5-1.2B-Instruct-Q4_K_M | 697 | 0.1950 (39/200) | 0.1461-0.2554 | 0.2500 (35/140) | 0.1333 (4/30) | 0.0000 (0/30) | pass: 39, wrong_kind: 55, wrong_module: 55, wrong_action: 31, wrong_arguments: 20 |  |  |  |  |
| functiongemma-270m-it-Q4_K_M | 241 | 0.0150 (3/200) | 0.0051-0.0432 | 0.0214 (3/140) | 0.0000 (0/30) | 0.0000 (0/30) | pass: 3, invalid: 1, wrong_kind: 104, wrong_module: 66, wrong_action: 16, wrong_arguments: 10 |  |  |  |  |
| Qwen3.5-4B-UD-IQ2_XXS | 1450 | not run (dropped to free the servers) | | | | | | | | | |
| granite-4.2-3b-Q2_K | 1388 | not run (dropped to free the servers) | | | | | | | | | |

Notes
- `functiongemma-270m-it-Q4_K_M` is the Q4_K_M file; the Q8_0 file was not asked for.
- Failed requests: none in the final run files (a request that failed or timed out would show as an empty answer; checked on both steps). Qwen3-1.7B and granite-4.0-h-1b had 1 and 2 failed requests under heavy server load and were rerun with `--timeout 900` (the `on` figures above are the reruns: 90/200 and 89/200).
- Verdict `invalid` counts: LFM3 1, LFM2-1.2B-Tool 1, Qwen3.5-2B-UD-IQ3_XXS 1, functiongemma 1, xLAM 2 in the `on` runs. They are degenerate outputs (for example a 96-token job number), not timeouts. In the `off` runs `invalid` is the main loss (36 to 71 of 200): the models then break the answer format.
- Reference check: Qwen3.5-0.8B-Q4_K_M in a box gave 57 of 200 (0.2850), none 0 of 30, ambiguous 0 of 30, exactly the local figure.
