# Quantization sweep: 340 cases of `data/cases/dev.jsonl`

One run per model and level, two-step strategy, answer forced to the schema (`on`), 340 cases (140 `act`, 100 `none`, 100 `ambiguous`). Server flags as in `bench/lib.sh` (4 threads, context 4096, one slot, `--jinja`, thinking off), request timeout 900 s, run in boxes by `bench/box-sweep.sh` on `xps9700` and `medion`. Report text per run: `results/dev-quant/<file>-on.report.txt`; raw run files stay in the ignored `results/raw/dev-quant/`. Tables are produced by `node bench/quant-summary.ts results/raw/dev-quant models results/dev-quant`; paired counts come from `evalrun pair`.

Reading the tables
- Interval: Wilson interval of the overall accuracy. "empty answers" counts runs with a failed or timed-out request on either step: it is 0 in all 35 run files, and every file holds 340 records.
- Paired comparison: each level against the same model's own `Q8_0` on the same 340 cases. "gained" = the level passes and Q8_0 fails; "lost" = the reverse; p = McNemar's exact two-sided test over the differing cases. "shows at" = the smallest net difference (gained minus lost) that would reach p below 0.05 given that many differing cases.
- "Smallest not distinguishable" = the smallest file whose p is 0.05 or more. This is a weak statement: 340 cases cannot tell apart differences below the "shows at" column, and with 30 comparisons about one or two p values below 0.05 happen by chance. The verdict section below reads the pattern, not only the rule.
- Level sources: `Q8_0`, `Q6_K`, `Q5_K_M`, `Q4_K_M`, `Q3_K_M`, `Q2_K` from the repository named in the task (granite from `ibm-granite`; Qwen3.5-2B and Qwen3-1.7B from `unsloth`; Hammer from `mradermacher`); `IQ4_XS` of both granite models from `unsloth`. Qwen3.5-2B has no `Q2_K` file: its 2-bit level is `UD-IQ2_M`.

## Combined

| model | level | size MiB | overall | act | none | ambiguous |
|---|---|---|---|---|---|---|
| Qwen3.5-2B | Q8_0 | 1919 | 0.3500 (119/340) | 0.5643 (79/140) | 0.3900 (39/100) | 0.0100 (1/100) |
| Qwen3.5-2B | Q6_K | 1502 | 0.3765 (128/340) | 0.6071 (85/140) | 0.4100 (41/100) | 0.0200 (2/100) |
| Qwen3.5-2B | Q5_K_M | 1369 | 0.3500 (119/340) | 0.5500 (77/140) | 0.4000 (40/100) | 0.0200 (2/100) |
| Qwen3.5-2B | Q4_K_M | 1222 | 0.3853 (131/340) | 0.5286 (74/140) | 0.5300 (53/100) | 0.0400 (4/100) |
| Qwen3.5-2B | IQ4_XS | 1119 | 0.3735 (127/340) | 0.5571 (78/140) | 0.4900 (49/100) | 0.0000 (0/100) |
| Qwen3.5-2B | Q3_K_M | 1056 | 0.3118 (106/340) | 0.5429 (76/140) | 0.3000 (30/100) | 0.0000 (0/100) |
| Qwen3.5-2B | UD-IQ2_M | 820 | 0.3000 (102/340) | 0.3571 (50/140) | 0.5200 (52/100) | 0.0000 (0/100) |
| Qwen3-1.7B | Q8_0 | 1749 | 0.3941 (134/340) | 0.6429 (90/140) | 0.4400 (44/100) | 0.0000 (0/100) |
| Qwen3-1.7B | Q6_K | 1352 | 0.4029 (137/340) | 0.6571 (92/140) | 0.4500 (45/100) | 0.0000 (0/100) |
| Qwen3-1.7B | Q5_K_M | 1200 | 0.3971 (135/340) | 0.6357 (89/140) | 0.4600 (46/100) | 0.0000 (0/100) |
| Qwen3-1.7B | Q4_K_M | 1056 | 0.3912 (133/340) | 0.6071 (85/140) | 0.4800 (48/100) | 0.0000 (0/100) |
| Qwen3-1.7B | IQ4_XS | 964 | 0.4176 (142/340) | 0.6357 (89/140) | 0.5300 (53/100) | 0.0000 (0/100) |
| Qwen3-1.7B | Q3_K_M | 896 | 0.3588 (122/340) | 0.5643 (79/140) | 0.4300 (43/100) | 0.0000 (0/100) |
| Qwen3-1.7B | Q2_K | 742 | 0.2559 (87/340) | 0.5429 (76/140) | 0.1100 (11/100) | 0.0000 (0/100) |
| Granite 4.0-1B | Q8_0 | 1657 | 0.4147 (141/340) | 0.6857 (96/140) | 0.4500 (45/100) | 0.0000 (0/100) |
| Granite 4.0-1B | Q6_K | 1280 | 0.3971 (135/340) | 0.6714 (94/140) | 0.4100 (41/100) | 0.0000 (0/100) |
| Granite 4.0-1B | Q5_K_M | 1124 | 0.3765 (128/340) | 0.6643 (93/140) | 0.3500 (35/100) | 0.0000 (0/100) |
| Granite 4.0-1B | Q4_K_M | 976 | 0.3765 (128/340) | 0.6571 (92/140) | 0.3600 (36/100) | 0.0000 (0/100) |
| Granite 4.0-1B | IQ4_XS | 894 | 0.3824 (130/340) | 0.6429 (90/140) | 0.4000 (40/100) | 0.0000 (0/100) |
| Granite 4.0-1B | Q3_K_M | 821 | 0.2824 (96/340) | 0.4786 (67/140) | 0.2900 (29/100) | 0.0000 (0/100) |
| Granite 4.0-1B | Q2_K | 669 | 0.0235 (8/340) | 0.0071 (1/140) | 0.0100 (1/100) | 0.0600 (6/100) |
| Granite 4.0-H-1B | Q8_0 | 1487 | 0.4235 (144/340) | 0.6357 (89/140) | 0.5300 (53/100) | 0.0200 (2/100) |
| Granite 4.0-H-1B | Q6_K | 1149 | 0.4235 (144/340) | 0.6000 (84/140) | 0.5500 (55/100) | 0.0500 (5/100) |
| Granite 4.0-H-1B | Q5_K_M | 1000 | 0.4088 (139/340) | 0.5857 (82/140) | 0.4700 (47/100) | 0.1000 (10/100) |
| Granite 4.0-H-1B | Q4_K_M | 859 | 0.4118 (140/340) | 0.5143 (72/140) | 0.6500 (65/100) | 0.0300 (3/100) |
| Granite 4.0-H-1B | IQ4_XS | 789 | 0.4029 (137/340) | 0.6143 (86/140) | 0.4700 (47/100) | 0.0400 (4/100) |
| Granite 4.0-H-1B | Q3_K_M | 698 | 0.3176 (108/340) | 0.5429 (76/140) | 0.3200 (32/100) | 0.0000 (0/100) |
| Granite 4.0-H-1B | Q2_K | 562 | 0.0353 (12/340) | 0.0286 (4/140) | 0.0800 (8/100) | 0.0000 (0/100) |
| Hammer 2.1 1.5B | Q8_0 | 1570 | 0.4265 (145/340) | 0.7071 (99/140) | 0.4600 (46/100) | 0.0000 (0/100) |
| Hammer 2.1 1.5B | Q6_K | 1213 | 0.4294 (146/340) | 0.6929 (97/140) | 0.4900 (49/100) | 0.0000 (0/100) |
| Hammer 2.1 1.5B | Q5_K_M | 1073 | 0.4235 (144/340) | 0.6857 (96/140) | 0.4800 (48/100) | 0.0000 (0/100) |
| Hammer 2.1 1.5B | Q4_K_M | 940 | 0.4029 (137/340) | 0.6857 (96/140) | 0.4100 (41/100) | 0.0000 (0/100) |
| Hammer 2.1 1.5B | IQ4_XS | 860 | 0.4441 (151/340) | 0.6714 (94/140) | 0.5700 (57/100) | 0.0000 (0/100) |
| Hammer 2.1 1.5B | Q3_K_M | 786 | 0.4088 (139/340) | 0.6786 (95/140) | 0.4400 (44/100) | 0.0000 (0/100) |
| Hammer 2.1 1.5B | Q2_K | 645 | 0.3500 (119/340) | 0.3571 (50/140) | 0.6700 (67/100) | 0.0200 (2/100) |

## Qwen3.5-2B

| level | size MiB | overall | interval | act | none | ambiguous | verdicts | empty answers |
|---|---|---|---|---|---|---|---|---|
| Q8_0 | 1919 | 0.3500 (119/340) | 0.3012 to 0.4021 | 0.5643 (79/140) | 0.3900 (39/100) | 0.0100 (1/100) | pass 119, wrong_kind 173, wrong_module 13, wrong_action 7, wrong_arguments 28 | 0 |
| Q6_K | 1502 | 0.3765 (128/340) | 0.3266 to 0.4291 | 0.6071 (85/140) | 0.4100 (41/100) | 0.0200 (2/100) | pass 128, invalid 1, wrong_kind 166, wrong_module 12, wrong_action 7, wrong_arguments 26 | 0 |
| Q5_K_M | 1369 | 0.3500 (119/340) | 0.3012 to 0.4021 | 0.5500 (77/140) | 0.4000 (40/100) | 0.0200 (2/100) | pass 119, invalid 1, wrong_kind 169, wrong_module 13, wrong_action 9, wrong_arguments 29 | 0 |
| Q4_K_M | 1222 | 0.3853 (131/340) | 0.3351 to 0.4380 | 0.5286 (74/140) | 0.5300 (53/100) | 0.0400 (4/100) | pass 131, wrong_kind 165, wrong_module 8, wrong_action 10, wrong_arguments 26 | 0 |
| IQ4_XS | 1119 | 0.3735 (127/340) | 0.3238 to 0.4261 | 0.5571 (78/140) | 0.4900 (49/100) | 0.0000 (0/100) | pass 127, invalid 1, wrong_kind 173, wrong_module 8, wrong_action 8, wrong_arguments 23 | 0 |
| Q3_K_M | 1056 | 0.3118 (106/340) | 0.2649 to 0.3629 | 0.5429 (76/140) | 0.3000 (30/100) | 0.0000 (0/100) | pass 106, invalid 1, wrong_kind 173, wrong_module 21, wrong_action 13, wrong_arguments 26 | 0 |
| UD-IQ2_M | 820 | 0.3000 (102/340) | 0.2537 to 0.3507 | 0.3571 (50/140) | 0.5200 (52/100) | 0.0000 (0/100) | pass 102, wrong_kind 186, wrong_module 16, wrong_action 19, wrong_arguments 17 | 0 |

Paired against this model's own Q8_0 on the same 340 cases (gained: the level passes and Q8_0 fails; lost: the reverse; McNemar's exact p over the differing cases; "shows at" is the net difference in cases that the number of differing cases would need for p below 0.05).

| level | gained | lost | net | differing | p | shows at |
|---|---|---|---|---|---|---|
| Q6_K | 9 | 0 | 9 | 9 | 0.0039 | 7 cases |
| Q5_K_M | 5 | 5 | 0 | 10 | 1.0000 | 8 cases |
| Q4_K_M | 21 | 9 | 12 | 30 | 0.0428 | 12 cases |
| IQ4_XS | 16 | 8 | 8 | 24 | 0.1516 | 12 cases |
| Q3_K_M | 7 | 20 | -13 | 27 | 0.0192 | 13 cases |
| UD-IQ2_M | 23 | 40 | -17 | 63 | 0.0430 | 17 cases |

Smallest file whose difference from Q8_0 is not distinguishable (p >= 0.05): IQ4_XS (1119 MiB).

## Qwen3-1.7B

| level | size MiB | overall | interval | act | none | ambiguous | verdicts | empty answers |
|---|---|---|---|---|---|---|---|---|
| Q8_0 | 1749 | 0.3941 (134/340) | 0.3436 to 0.4470 | 0.6429 (90/140) | 0.4400 (44/100) | 0.0000 (0/100) | pass 134, wrong_kind 165, wrong_module 11, wrong_action 10, wrong_arguments 20 | 0 |
| Q6_K | 1352 | 0.4029 (137/340) | 0.3522 to 0.4559 | 0.6571 (92/140) | 0.4500 (45/100) | 0.0000 (0/100) | pass 137, wrong_kind 162, wrong_module 13, wrong_action 7, wrong_arguments 21 | 0 |
| Q5_K_M | 1200 | 0.3971 (135/340) | 0.3465 to 0.4499 | 0.6357 (89/140) | 0.4600 (46/100) | 0.0000 (0/100) | pass 135, wrong_kind 161, wrong_module 14, wrong_action 12, wrong_arguments 18 | 0 |
| Q4_K_M | 1056 | 0.3912 (133/340) | 0.3408 to 0.4440 | 0.6071 (85/140) | 0.4800 (48/100) | 0.0000 (0/100) | pass 133, wrong_kind 165, wrong_module 11, wrong_action 9, wrong_arguments 22 | 0 |
| IQ4_XS | 964 | 0.4176 (142/340) | 0.3664 to 0.4707 | 0.6357 (89/140) | 0.5300 (53/100) | 0.0000 (0/100) | pass 142, wrong_kind 164, wrong_module 9, wrong_action 5, wrong_arguments 20 | 0 |
| Q3_K_M | 896 | 0.3588 (122/340) | 0.3097 to 0.4111 | 0.5643 (79/140) | 0.4300 (43/100) | 0.0000 (0/100) | pass 122, wrong_kind 166, wrong_module 18, wrong_action 9, wrong_arguments 25 | 0 |
| Q2_K | 742 | 0.2559 (87/340) | 0.2124 to 0.3048 | 0.5429 (76/140) | 0.1100 (11/100) | 0.0000 (0/100) | pass 87, wrong_kind 190, wrong_module 26, wrong_action 13, wrong_arguments 24 | 0 |

Paired against this model's own Q8_0 on the same 340 cases (gained: the level passes and Q8_0 fails; lost: the reverse; McNemar's exact p over the differing cases; "shows at" is the net difference in cases that the number of differing cases would need for p below 0.05).

| level | gained | lost | net | differing | p | shows at |
|---|---|---|---|---|---|---|
| Q6_K | 5 | 2 | 3 | 7 | 0.4531 | 7 cases |
| Q5_K_M | 5 | 4 | 1 | 9 | 1.0000 | 7 cases |
| Q4_K_M | 9 | 10 | -1 | 19 | 1.0000 | 11 cases |
| IQ4_XS | 15 | 7 | 8 | 22 | 0.1338 | 12 cases |
| Q3_K_M | 11 | 23 | -12 | 34 | 0.0576 | 14 cases |
| Q2_K | 20 | 67 | -47 | 87 | 0.0000 | 21 cases |

Smallest file whose difference from Q8_0 is not distinguishable (p >= 0.05): Q3_K_M (896 MiB).

## Granite 4.0-1B

| level | size MiB | overall | interval | act | none | ambiguous | verdicts | empty answers |
|---|---|---|---|---|---|---|---|---|
| Q8_0 | 1657 | 0.4147 (141/340) | 0.3636 to 0.4677 | 0.6857 (96/140) | 0.4500 (45/100) | 0.0000 (0/100) | pass 141, wrong_kind 159, wrong_module 17, wrong_action 6, wrong_arguments 17 | 0 |
| Q6_K | 1280 | 0.3971 (135/340) | 0.3465 to 0.4499 | 0.6714 (94/140) | 0.4100 (41/100) | 0.0000 (0/100) | pass 135, wrong_kind 164, wrong_module 19, wrong_action 5, wrong_arguments 17 | 0 |
| Q5_K_M | 1124 | 0.3765 (128/340) | 0.3266 to 0.4291 | 0.6643 (93/140) | 0.3500 (35/100) | 0.0000 (0/100) | pass 128, wrong_kind 166, wrong_module 22, wrong_action 8, wrong_arguments 16 | 0 |
| Q4_K_M | 976 | 0.3765 (128/340) | 0.3266 to 0.4291 | 0.6571 (92/140) | 0.3600 (36/100) | 0.0000 (0/100) | pass 128, wrong_kind 168, wrong_module 21, wrong_action 7, wrong_arguments 16 | 0 |
| IQ4_XS | 894 | 0.3824 (130/340) | 0.3323 to 0.4351 | 0.6429 (90/140) | 0.4000 (40/100) | 0.0000 (0/100) | pass 130, wrong_kind 166, wrong_module 21, wrong_action 6, wrong_arguments 17 | 0 |
| Q3_K_M | 821 | 0.2824 (96/340) | 0.2371 to 0.3324 | 0.4786 (67/140) | 0.2900 (29/100) | 0.0000 (0/100) | pass 96, wrong_kind 177, wrong_module 29, wrong_action 14, wrong_arguments 24 | 0 |
| Q2_K | 669 | 0.0235 (8/340) | 0.0120 to 0.0457 | 0.0071 (1/140) | 0.0100 (1/100) | 0.0600 (6/100) | pass 8, invalid 22, wrong_kind 209, wrong_module 82, wrong_action 6, wrong_arguments 13 | 0 |

Paired against this model's own Q8_0 on the same 340 cases (gained: the level passes and Q8_0 fails; lost: the reverse; McNemar's exact p over the differing cases; "shows at" is the net difference in cases that the number of differing cases would need for p below 0.05).

| level | gained | lost | net | differing | p | shows at |
|---|---|---|---|---|---|---|
| Q6_K | 3 | 9 | -6 | 12 | 0.1460 | 8 cases |
| Q5_K_M | 3 | 16 | -13 | 19 | 0.0044 | 11 cases |
| Q4_K_M | 6 | 19 | -13 | 25 | 0.0146 | 11 cases |
| IQ4_XS | 5 | 16 | -11 | 21 | 0.0266 | 11 cases |
| Q3_K_M | 7 | 52 | -45 | 59 | 0.0000 | 17 cases |
| Q2_K | 7 | 140 | -133 | 147 | 0.0000 | 25 cases |

Smallest file whose difference from Q8_0 is not distinguishable (p >= 0.05): Q6_K (1280 MiB).

## Granite 4.0-H-1B

| level | size MiB | overall | interval | act | none | ambiguous | verdicts | empty answers |
|---|---|---|---|---|---|---|---|---|
| Q8_0 | 1487 | 0.4235 (144/340) | 0.3721 to 0.4766 | 0.6357 (89/140) | 0.5300 (53/100) | 0.0200 (2/100) | pass 144, invalid 1, wrong_kind 157, wrong_module 12, wrong_action 9, wrong_arguments 17 | 0 |
| Q6_K | 1149 | 0.4235 (144/340) | 0.3721 to 0.4766 | 0.6000 (84/140) | 0.5500 (55/100) | 0.0500 (5/100) | pass 144, invalid 1, wrong_kind 157, wrong_module 13, wrong_action 8, wrong_arguments 17 | 0 |
| Q5_K_M | 1000 | 0.4088 (139/340) | 0.3579 to 0.4618 | 0.5857 (82/140) | 0.4700 (47/100) | 0.1000 (10/100) | pass 139, invalid 1, wrong_kind 155, wrong_module 12, wrong_action 8, wrong_arguments 25 | 0 |
| Q4_K_M | 859 | 0.4118 (140/340) | 0.3607 to 0.4648 | 0.5143 (72/140) | 0.6500 (65/100) | 0.0300 (3/100) | pass 140, invalid 1, wrong_kind 158, wrong_module 11, wrong_action 9, wrong_arguments 21 | 0 |
| IQ4_XS | 789 | 0.4029 (137/340) | 0.3522 to 0.4559 | 0.6143 (86/140) | 0.4700 (47/100) | 0.0400 (4/100) | pass 137, wrong_kind 155, wrong_module 16, wrong_action 9, wrong_arguments 23 | 0 |
| Q3_K_M | 698 | 0.3176 (108/340) | 0.2704 to 0.3689 | 0.5429 (76/140) | 0.3200 (32/100) | 0.0000 (0/100) | pass 108, wrong_kind 175, wrong_module 31, wrong_action 12, wrong_arguments 14 | 0 |
| Q2_K | 562 | 0.0353 (12/340) | 0.0203 to 0.0607 | 0.0286 (4/140) | 0.0800 (8/100) | 0.0000 (0/100) | pass 12, invalid 9, wrong_kind 194, wrong_module 98, wrong_action 18, wrong_arguments 9 | 0 |

Paired against this model's own Q8_0 on the same 340 cases (gained: the level passes and Q8_0 fails; lost: the reverse; McNemar's exact p over the differing cases; "shows at" is the net difference in cases that the number of differing cases would need for p below 0.05).

| level | gained | lost | net | differing | p | shows at |
|---|---|---|---|---|---|---|
| Q6_K | 7 | 7 | 0 | 14 | 1.0000 | 10 cases |
| Q5_K_M | 15 | 20 | -5 | 35 | 0.4996 | 13 cases |
| Q4_K_M | 17 | 21 | -4 | 38 | 0.6271 | 14 cases |
| IQ4_XS | 11 | 18 | -7 | 29 | 0.2649 | 13 cases |
| Q3_K_M | 12 | 48 | -36 | 60 | 0.0000 | 18 cases |
| Q2_K | 5 | 137 | -132 | 142 | 0.0000 | 26 cases |

Smallest file whose difference from Q8_0 is not distinguishable (p >= 0.05): IQ4_XS (789 MiB).

## Hammer 2.1 1.5B

| level | size MiB | overall | interval | act | none | ambiguous | verdicts | empty answers |
|---|---|---|---|---|---|---|---|---|
| Q8_0 | 1570 | 0.4265 (145/340) | 0.3750 to 0.4796 | 0.7071 (99/140) | 0.4600 (46/100) | 0.0000 (0/100) | pass 145, wrong_kind 160, wrong_module 14, wrong_action 7, wrong_arguments 14 | 0 |
| Q6_K | 1213 | 0.4294 (146/340) | 0.3779 to 0.4825 | 0.6929 (97/140) | 0.4900 (49/100) | 0.0000 (0/100) | pass 146, wrong_kind 158, wrong_module 14, wrong_action 7, wrong_arguments 15 | 0 |
| Q5_K_M | 1073 | 0.4235 (144/340) | 0.3721 to 0.4766 | 0.6857 (96/140) | 0.4800 (48/100) | 0.0000 (0/100) | pass 144, invalid 1, wrong_kind 160, wrong_module 10, wrong_action 8, wrong_arguments 17 | 0 |
| Q4_K_M | 940 | 0.4029 (137/340) | 0.3522 to 0.4559 | 0.6857 (96/140) | 0.4100 (41/100) | 0.0000 (0/100) | pass 137, wrong_kind 161, wrong_module 16, wrong_action 9, wrong_arguments 17 | 0 |
| IQ4_XS | 860 | 0.4441 (151/340) | 0.3922 to 0.4973 | 0.6714 (94/140) | 0.5700 (57/100) | 0.0000 (0/100) | pass 151, wrong_kind 156, wrong_module 11, wrong_action 8, wrong_arguments 14 | 0 |
| Q3_K_M | 786 | 0.4088 (139/340) | 0.3579 to 0.4618 | 0.6786 (95/140) | 0.4400 (44/100) | 0.0000 (0/100) | pass 139, wrong_kind 162, wrong_module 19, wrong_action 6, wrong_arguments 14 | 0 |
| Q2_K | 645 | 0.3500 (119/340) | 0.3012 to 0.4021 | 0.3571 (50/140) | 0.6700 (67/100) | 0.0200 (2/100) | pass 119, invalid 2, wrong_kind 173, wrong_module 16, wrong_action 14, wrong_arguments 16 | 0 |

Paired against this model's own Q8_0 on the same 340 cases (gained: the level passes and Q8_0 fails; lost: the reverse; McNemar's exact p over the differing cases; "shows at" is the net difference in cases that the number of differing cases would need for p below 0.05).

| level | gained | lost | net | differing | p | shows at |
|---|---|---|---|---|---|---|
| Q6_K | 5 | 4 | 1 | 9 | 1.0000 | 7 cases |
| Q5_K_M | 5 | 6 | -1 | 11 | 1.0000 | 9 cases |
| Q4_K_M | 2 | 10 | -8 | 12 | 0.0386 | 8 cases |
| IQ4_XS | 14 | 8 | 6 | 22 | 0.2863 | 12 cases |
| Q3_K_M | 10 | 16 | -6 | 26 | 0.3269 | 12 cases |
| Q2_K | 33 | 59 | -26 | 92 | 0.0088 | 20 cases |

Smallest file whose difference from Q8_0 is not distinguishable (p >= 0.05): Q3_K_M (786 MiB).


## Smallest safe level per model

"Safe" here: not distinguishable from 8-bit on these 340 cases, and no larger file below it that differs. Net = cases gained minus lost against `Q8_0`.

| model | smallest safe level | file MiB | evidence | what is clearly worse |
|---|---|---|---|---|
| Qwen3.5-2B | `IQ4_XS` | 1119 | net +8, p 0.15; `Q4_K_M` and `Q6_K` are nominally better than 8-bit (p 0.043, 0.004) | `Q3_K_M` net -13 (p 0.019), `UD-IQ2_M` net -17 (p 0.043) |
| Qwen3-1.7B | `IQ4_XS` (964 MiB); `Q3_K_M` by the rule alone | 964 | `IQ4_XS` net +8, p 0.13; `Q3_K_M` net -12, p 0.058 is borderline, so it is not called safe | `Q2_K` net -47 (p below 0.0001) |
| Granite 4.0-1B | `Q6_K` | 1280 | net -6, p 0.15 | `Q5_K_M` net -13 (p 0.004), `Q4_K_M` -13 (p 0.015), `IQ4_XS` -11 (p 0.027), `Q3_K_M` -45, `Q2_K` -133 |
| Granite 4.0-H-1B | `IQ4_XS` | 789 | net -7, p 0.26; `Q4_K_M` net -4, p 0.63; `Q5_K_M` and `Q6_K` also indistinguishable | `Q3_K_M` net -36, `Q2_K` net -132 (both p below 0.0001) |
| Hammer 2.1 1.5B | `IQ4_XS` (860 MiB); `Q3_K_M` by the rule alone | 860 | `IQ4_XS` net +6, p 0.29; `Q3_K_M` net -6, p 0.33, but `Q4_K_M` net -8 has p 0.039, so the pattern is not monotone and `Q3_K_M` is not called safe | `Q2_K` net -26 (p 0.009) |

How large a difference must be to show: with 7 to 90 cases differing at all (the usual range seen), a net difference of 7 to 21 cases is needed for p below 0.05 (up to 26 when 140 cases differ). That is 2 to 5 percentage points of accuracy, up to 8 points in the worst rows. Anything smaller than about 7 cases (2 points) is invisible on 340 cases. One run per level: the earlier sweep measured three runs identical, so run-to-run noise is zero, but the 340 cases themselves are one sample.

Cautions
- `Q8_0` is not a clean top: Qwen3.5-2B at `Q8_0` (0.350) scores below its own `Q4_K_M` (0.385) and `Q6_K` is 9 to 0 better than `Q8_0`; Hammer `IQ4_XS` (0.444) beats `Q8_0` (0.427). Differences of a few cases between neighbouring levels are noise of the case sample, not quality ordering. Only the large drops (3-bit and 2-bit of granite, 2-bit of Qwen3-1.7B and Hammer) are solid.
- Granite 4.0-1B loses significantly already at `Q5_K_M`, while its hybrid sibling Granite 4.0-H-1B holds down to `IQ4_XS`/`Q4_K_M`. Both claims rest on one model pair and one test file.
- All models score below 0.45 overall at every level: most loss is in `ambiguous` (almost always 0 of 100) and `none`; quantization moves `act` and `none` by a few points and the table is dominated by that floor.

## Missing levels and sources

- Qwen3.5-2B: no `Q2_K` in `unsloth/Qwen3.5-2B-GGUF`; `UD-IQ2_M` used. Qwen3.5-2B `UD-IQ3_XXS` (not rerun, it was only measured on 200 cases in `results/dev-sweep/`) and the `UD-IQ3_XXS`/`UD-IQ2_M` files of the other `unsloth` repositories were not run: `Q3_K_M` is the 3-bit level everywhere.
- Hammer 2.1 1.5B: `mradermacher/Hammer2.1-1.5b-i1-GGUF` does not exist (the API answers "Invalid username or password"), so there is no importance-matrix file; its `IQ4_XS` is the static file of `mradermacher/Hammer2.1-1.5b-GGUF`. Whether the `unsloth` and `ibm-granite` K-quants were made with an importance matrix was not checked; this was not checked for the `IQ4_XS` and `UD-` files either.
- Granite files: `unsloth/granite-4.0-1b-GGUF` and `unsloth/granite-4.0-h-1b-GGUF` exist; their `Q8_0` to `Q2_K` files have the same sizes as the `ibm-granite` ones, so the `ibm-granite` files were used and the `unsloth` ones only for `IQ4_XS`.

## Odd answers at low bit levels

Granite 4.0-1B `Q2_K` (8 of 340 pass; 22 `invalid`) collapses to a few constant answers. Of its step-one answers, 117 name the module `system` whatever the request, and its step-two answers repeat `{"ask": "offset"}` (63 times) and `{"ask": "show_minimize"}` (35 times). Three raw examples:

1. Case `apparmor-apparmorreloadall-352` (`act`): step one `{ "module": "system" }`, step two `{ "ask": "offset" }`: asks for a parameter that no action has, verdict `wrong_kind`.
2. Case `firewall-ask-createfirewallservice-392`: step one `{"module": "firewall"}` (right), step two `{ "action" : "add_firewall_service", "zone" : "default", "service" : "appe`tation... ` is... has... is... has... is... has... is...` (the text degenerates into a loop of words), verdict `invalid`.
3. Granite 4.0-H-1B `Q2_K`, case `apparmor-apparmorremoveunknown-353`: step one `{"module": "printers" }`, step two `{"action": "add_printer", "name": "printer", "uri": "printer", "description": "printer", "location": "printer"}`: an action of an unrelated module with the word `printer` in every argument, verdict `wrong_module`.

Qwen3-1.7B `Q2_K` keeps a well-formed answer but loses the `none` kind: 11 of 100 against 44 of 100 at `Q8_0` (it stops declining).

## Wall time and run times

Started 18:48 (after a first start 18:40 that was stopped within minutes because its boxes were not named `fa-quant-*`; nothing from it was used), last run ended 22:57: 4 h 09 min for 35 runs. Phases: all five at `Q4_K_M` first, then 8-bit, then below 4-bit, then 5 and 6 bit. `medion` was loaded by another project's test suites (one-minute load up to 86 on 16 processors), so runs there took longer; from 20:25 on at most two runs at once ran there, three on `xps9700`, and a server above twice its processors in load got no new run.

| host | runs | mean seconds | shortest | longest | total seconds |
|---|---|---|---|---|---|
| xps9700 | 20 | 1977 | 1027 | 2640 | 39532 |
| medion | 15 | 2297 | 834 | 5055 | 34459 |

| model file | host | seconds |
|---|---|---|
| Qwen3.5-2B-Q4_K_M.gguf | xps9700 | 1198 |
| Qwen3-1.7B-Q4_K_M.gguf | medion | 2124 |
| granite-4.0-1b-Q4_K_M.gguf | xps9700 | 1027 |
| granite-4.0-h-1b-Q4_K_M.gguf | medion | 2138 |
| Hammer2.1-1.5b.Q4_K_M.gguf | medion | 2607 |
| Qwen3.5-2B-Q8_0.gguf | xps9700 | 2206 |
| Qwen3-1.7B-Q8_0.gguf | xps9700 | 1948 |
| granite-4.0-1b-Q8_0.gguf | xps9700 | 2308 |
| granite-4.0-h-1b-Q8_0.gguf | medion | 5002 |
| Hammer2.1-1.5b.Q8_0.gguf | medion | 5055 |
| Qwen3.5-2B-IQ4_XS.gguf | medion | 4394 |
| Qwen3-1.7B-IQ4_XS.gguf | xps9700 | 1768 |
| granite-4.0-1b-IQ4_XS.gguf | xps9700 | 1710 |
| granite-4.0-h-1b-IQ4_XS.gguf | xps9700 | 1870 |
| Hammer2.1-1.5b.IQ4_XS.gguf | xps9700 | 1768 |
| Qwen3.5-2B-Q3_K_M.gguf | xps9700 | 1975 |
| Qwen3-1.7B-Q3_K_M.gguf | xps9700 | 1557 |
| granite-4.0-1b-Q3_K_M.gguf | xps9700 | 1726 |
| granite-4.0-h-1b-Q3_K_M.gguf | xps9700 | 2381 |
| Hammer2.1-1.5b.Q3_K_M.gguf | medion | 1728 |
| Qwen3.5-2B-UD-IQ2_M.gguf | medion | 1857 |
| Qwen3-1.7B-Q2_K.gguf | xps9700 | 2144 |
| granite-4.0-1b-Q2_K.gguf | medion | 1683 |
| granite-4.0-h-1b-Q2_K.gguf | medion | 1456 |
| Hammer2.1-1.5b.Q2_K.gguf | xps9700 | 1805 |
| Qwen3.5-2B-Q5_K_M.gguf | xps9700 | 2640 |
| Qwen3-1.7B-Q5_K_M.gguf | xps9700 | 2338 |
| granite-4.0-1b-Q5_K_M.gguf | medion | 1589 |
| granite-4.0-h-1b-Q5_K_M.gguf | medion | 1582 |
| Hammer2.1-1.5b.Q5_K_M.gguf | xps9700 | 2632 |
| Qwen3.5-2B-Q6_K.gguf | xps9700 | 2411 |
| Qwen3-1.7B-Q6_K.gguf | medion | 1225 |
| granite-4.0-1b-Q6_K.gguf | medion | 1185 |
| granite-4.0-h-1b-Q6_K.gguf | xps9700 | 2120 |
| Hammer2.1-1.5b.Q6_K.gguf | medion | 834 |
