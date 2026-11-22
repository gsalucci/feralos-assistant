# Server tuning: the fastest administration request in a small memory budget

Measured 2026-11-22 on the Ryzen 9 5900X, containers pinned to logical processors 4 to 7 (4 threads), image `feralos-assistant-bench:edge` (llama.cpp 1.0.0), `data/cases/dev.jsonl` only. All figures: `docs/designs/server-tuning-summary.tsv` (one line per run, column legend at the end of this file). The harness is `bench/tune.sh`; the disk-state method is in `evalrun` (`--slot-dir`, `prepare-slots`, `--order given`).

## How to read the numbers

- **Cases**: 67 development cases (every third line of `dev.jsonl`), the same set for every run. Two orders: sorted by module (what `evalrun` does by default, flattering any cache) and a fixed shuffle (`awk 'BEGIN{srand(7)}{printf "%.9f\t%s\n", rand(), $0}' | sort -n | cut -f2-`; a daemon gets requests unsorted). The tables use the shuffled order unless they say sorted. Each condition ran 2 times back to back on one server (rep 1 of the default cache includes filling the cache).
- **Memory**: `VmHWM` of the server after the runs ("peak"), and `VmRSS` right after loading ("loaded").
- **Seconds per case**: wall clock of the client for step one plus step two (restore included), median over the 67 cases. The mean is dominated by spikes and is in the summary file.
- **Verdict changes**: number of the 67 verdicts that differ from the reference run (default settings, sorted order, first run of that model). Failed or timed-out requests: 0 in every run (checked in the `failed` column).
- **Load**: the machine had a load average of 10 to 28 on 24 logical processors the whole time (nine other model servers). **Every timing here was taken under load.** Medians of the same configuration moved between 1.0 and 1.8 s per case for Qwen3.5-0.8B within a day, so a difference under about 0.3 s (0.8B) or 0.5 s (larger models) is "no difference". Memory and verdict counts do not depend on load. Conclusions that rest only on one back-to-back screening are marked "screen".
- **Verdict noise floor**: changing only the request order (same settings, default cache) already changed 0 (0.8B, hybrid 1B), 2 (2B) and 5 (plain 1B) of 67 verdicts. A change of that size is not an effect of a setting.

Models: `Qwen3.5-0.8B` (q08) and `Qwen3.5-2B` (q2b) are hybrids (linear-attention recurrent layers plus a few attention layers); `granite-4.0-h-1b` (gh) is a hybrid (recurrent layers plus attention); `granite-4.0-1b` (gp), added by me, is a plain attention model.

## 1. Prompt states on disk (the large win)

How it works: `evalrun prepare-slots` sends the chat template's fixed start of each of the 22 prompts to the server as a raw prompt with `n_predict` 0 and saves slot 0 (`POST /slots/0?action=save`) under `<step>-<hash of the prompt text>-<hash of the model identity>.bin`. The identity is what the server reports (`model_path` and `build_info` of `GET /props`, the id and `meta` of `GET /v1/models`; `--model` when it reports nothing), so a directory that holds states of another model file, another quantization or another server build is never restored from: the run reads the prompt itself. Before each step `evalrun run --slot-dir` sends `POST /slots/0?action=restore`; the request then only has to read the request text. It worked on all four models, hybrid ones included, without a server error: 92 to 94 percent of all prompt tokens came from the restored state. Server flags: `--slot-save-path <dir> --cache-ram 0`.

Two things must match between saving and restoring or the restore fails with HTTP 400 (the run then reads the prompt itself and is as slow as no cache; `evalrun` prints the error and goes on): the flash attention setting (saved with auto, restored with `-fa off`: every restore failed, 9.4 s per case) and the key/value cache type. Context size, threads and batch sizes may differ (a state saved at 4096 restored fine into a server with 1024).

| Model | Cache method | Peak memory MiB | Median s/case (rep 1, rep 2) | Verdict changes | Prompt tokens from cache | State file per prefix, 22 files in total | Restore ms |
|---|---|---|---|---|---|---|---|
| 0.8B | default cache (8192), shuffled | 1988 | 1.41, 1.39 (steady) | 0 | 78, then 91 percent | - | - |
| 0.8B | `--cache-ram 128` | 946 | 5.71, 5.65 | 0 | 43 | - | - |
| 0.8B | `--cache-ram 0` | 823 | 9.60 (1 run) | 0 | 0 | - | - |
| 0.8B | disk states, `--cache-ram 0` | 823 | 1.19, 1.26 | 1 | 92 | 43 to 46 MiB, 913 MiB | 24 |
| 2B | default cache, shuffled | 2622 | 3.04, 2.59 | 2 | 78, 92 | - | - |
| 2B | `--cache-ram 128` | 1683 | 9.43, 14.01 | 3, 4 | 30, 9 | - | - |
| 2B | `--cache-ram 0` (20 cases) | 1558 | 13.57 | 1 (of 20) | 10 | - | - |
| 2B | disk states, `--cache-ram 0` | 1578 | 2.25, 2.25 | 2 | 93 | 43 to 46 MiB, 913 MiB | 29 |
| hybrid 1B | default cache, shuffled | 4110 | 2.12, 1.94 | 0 | 79, 93 | - | - |
| hybrid 1B | `--cache-ram 128` | 1203 | 10.30, 10.67 | 0 | 13 | - | - |
| hybrid 1B | `--cache-ram 0` (20 cases) | 1203 | 10.71 | 0 | 10 | - | - |
| hybrid 1B | disk states, `--cache-ram 0` | 1259 | 2.11, 2.04 | 3 | 94 | 113 to 118 MiB, 2479 MiB | 72 |
| plain 1B | default cache, shuffled | 1877 | 1.93, 1.98 | 5 | 81, 94 | - | - |
| plain 1B | `--cache-ram 128` | 1567 | 7.80, 7.62 | 4 | 56 | - | - |
| plain 1B | `--cache-ram 0` (20 cases) | 1439 | 14.33 | 2 (of 20) | 3 | - | - |
| plain 1B | disk states, `--cache-ram 0` | 1437 | 1.66, 1.59 | 4 | 94 | 19 MiB average, 422 MiB | 5 |

Reading: the default cache (8192 MiB limit) holds every prefix and is as fast as disk states, but costs 1.3 to 3.3 times the memory (the hybrid 1B reaches 4110 MiB, over the 3 GiB budget). Disk states keep the speed of the full cache with the memory of no cache. The disk read is the only cost: a direct (uncached) read of the largest file (`O_DIRECT`, `dd`) took 0.05 s (Qwen, 44 MiB), 0.13 s (hybrid 1B, 115 MiB), 0.04 s (plain 1B), at about 900 MB/s on this NVMe drive; a slower drive on the target scales that linearly (the restores above came from the page cache, 5 to 72 ms). The state of a hybrid model is mostly the recurrent state (about 42 MiB for Qwen3.5 whatever the prompt length, plus about 12 KiB per token); a plain model's is only the cache per token.

Order effect: with `--cache-ram 128` and sorted order the 0.8B gave 3.56 s per case (your earlier figure); shuffled it gives 5.7 s, because sorted order lets the last used module's state stay. Disk states do not depend on order (sorted 1.07 s, shuffled 1.04 to 1.11 s).

Steady-state comparison, 0.8B, three runs on each server, alternated twice (`ss1`, `ss2`, load 11 to 14): default cache median 1.71, 1.61, 2.06 and 2.78, 2.49, 1.45 s; disk states (with `--ctx-checkpoints 0`, `-c 1024`, 704 MiB) 1.84, 1.50, 1.45 and 1.21, 1.32, 1.38 s. Spread of one configuration across runs: 0.6 to 1.3 s. Disk states are not slower; the speed difference is inside the spread, the memory difference (1988 against 704 MiB) is not.

## 2. Context size

The prompt side is at most 490 tokens of step-two instructions (`packages_nix`; 507 with the template) plus the longest development request (162 characters, 52 tokens) plus at most 96 answer tokens (`MAX_ANSWER_TOKENS`): 507 + 52 + 96 = 655 tokens. **The smallest context that never truncates is 656; 1024 leaves a margin of 368 tokens, 2048 is not needed.** A request that does not fit is not cut: the server answers HTTP 400 `exceed_context_size_error` (tested with a 4171 token request at `-c 1024`), which `evalrun` records as `invalid`. Requests with more than roughly 1500 characters would hit that at 1024.

| `-c` | Loaded MiB | Peak MiB | Median s/case (rep 1, rep 2) | Verdict changes |
|---|---|---|---|---|
| 4096 | 669 | 823 | 1.19, 1.26 | 1 |
| 2048 | 669 | 774 | 1.21, 1.16 | 1 |
| 1024 | 633 | 762 | 1.00, 1.17 | 1 |

(0.8B, disk states.) 1024 saves 61 MiB over 4096 on the 0.8B; on the 2B 1578 to 1499 MiB (79 MiB), on the hybrid 1B 1259 to 1196 (63), plain 1B 1437 to 1165 (272). No speed difference.

## 3. Other settings (0.8B, disk states, `--cache-ram 0`, shuffled, 2 runs each; screen)

| Setting | Peak MiB | Median s/case (rep 1, rep 2) | Verdict changes | Verdict |
|---|---|---|---|---|
| baseline (`-t 4`, f16, `-ub 512`, flash attention auto) | 823 | 1.19, 1.26 | 1 | |
| `--poll 0` | 798 | 1.01, 1.01 | 1 | at most 0.2 s faster, 25 MiB; inside the spread |
| `--poll 100` | 798 | 1.62, 1.43 | 1 | no better (later, different load) |
| `-t 3 -tb 3` | 797 | 1.02, 1.04 | 1 | 0.8B tie; 2B 2.77, 2.84 against 2.46, 2.31 at 4 threads (worse); hybrid 1B 2.01, 1.94 against 1.96, 2.05; plain 1B 1.93, 1.97 against 2.06, 1.93. No gain, keep 4 |
| `-t 2 -tb 4` | 798 | 2.11, 1.75 | 1 | slower |
| `-t 4 -tb 2` | 796 | 1.44, 1.51 | 1 | no gain |
| `-b 128 -ub 128` / `-b 256 -ub 256` / `-b 512 -ub 512` | 797 / 797 / 798 | 1.26, 1.21 / 1.27, 1.25 / 1.20, 1.09 | 1 | no difference |
| `-ctk q8_0 -ctv q8_0` | 804 | 1.53, 1.74 | 3 | 19 MiB saved, more verdict changes, not slower beyond spread |
| `-ctk q4_0 -ctv q4_0` | 792 | 1.63, 1.62 | 5 | 31 MiB saved, 5 verdict changes: no |
| `-fa off` | 830 | 8.74, 8.84 | 1 | restores fail (HTTP 400): states saved with the default attention setting do not load; also see section 1 |
| `-fa on` | 798 | 1.44, 1.47 | 1 | no gain (screen, later load) |
| `--no-repack` | 798 | 1.63, 1.62 | 3 | slower (screen) |
| `--load-mode mmap` | 959 | 1.19, 1.30 | 1 | 136 MiB more resident (file pages count); not a saving |
| `--load-mode mlock` (with `--ulimit memlock=-1`, `-c 1024`) | 762 | 1.71 (1 run) | 1 | same memory as no locking; no speed effect, needs the lock limit |
| `--cpu-strict 1 --cpu-strict-batch 1` | 798 | 1.87, 1.37 | 1 | no gain |
| `--prio 2 --prio-batch 2` | 798 | 1.64, 1.72 | 1 | no gain (screen, later load) |
| `--no-warmup` | 798 | 1.47, 1.54 | 1 | no difference |
| `--ctx-checkpoints 0` (`-c 4096`) | 740 | 1.22, 1.43 | 0 | **83 MiB saved**; see below |
| `--spec-type ngram-mod` | 815 | 1.18, 1.13 | 1 | no gain (answers are 8 to 50 tokens) |
| `--spec-type ngram-simple` | 1851 | 1.13, 1.09 | 1 | no gain, 1 GiB more memory |
| `--spec-type ngram-map-k` | 799 | 1.60, 1.67 | 1 | no gain |
| `--cache-reuse`, `--slot-prompt-similarity`, `--kv-unified`, `--parallel 2` | not run | | | they act on the in-memory slot or cache, which `--cache-ram 0` plus disk states bypasses; with a restored exact start there is nothing left to reuse (the cached share is already 92 to 94 percent) |

`--ctx-checkpoints 0` with disk states, all four models, `-c 1024`, two runs each: peak 704 (0.8B, was 762), 1440 (2B, was 1499), 1072 (hybrid 1B, was 1196), 1166 (plain 1B, was 1165); verdict changes 0, 5, 6, 4 against 1 to 4 without it (2B: passes 32 against 34; hybrid 1B: 35 against 35). That is inside the order noise floor (0 to 5), but not clearly zero, and the saving is 60 to 125 MiB on the hybrids and none on the plain model. It stays out of the recommended line; add it only when memory is tight and a few verdict changes are acceptable.

Why the processor-side settings do nothing: a case reads 15 to 50 request tokens (restored state already holds the rest) and writes 8 to 50 answer tokens, so the time is generation at about 20 to 45 tokens per second plus request tokens at 25 to 60 per second. Medians moved by load, not by thread, batch or polling settings.

## 4. Cost of the forced schema (0.8B, disk states)

| `response_format` | Median s/case (rep 1, rep 2) | Median ms per answer token | Verdict changes | Peak MiB |
|---|---|---|---|---|
| on | 1.19, 1.26 | 27 | 1 | 823 |
| off | 1.09, 1.10 | 22 | **24** | 765 |

The schema costs 0.1 s per case (about 20 percent per generated token; inside the spread) and 58 MiB; it is what keeps the verdicts: without it 24 of 67 verdicts change (21 passes against 23). The grammar is built again for every request, but the cost is small and shows no first-use penalty: time per request outside prompt reading and generation (wall minus server timings, which contains the schema conversion) was a median of 5 ms (maximum 8 ms) with the schema on and 4 ms (maximum 9) with it off; first use of a schema against later uses (run 1 against run 2, same server) gave the same 5 ms and a maximum of 8 against 10 ms. Nothing to tune.

## 5. One shared opening for both steps

The two prompts start with different sentences today (the templated texts differ at byte 20), so the only shared start is the system header. A shared opening of 28 tokens (the example I tried: three sentences) is about 6 percent of the 490 prompt tokens of one request (241 for step one, 146 to 490 for step two). It would only pay if the server reused a state at that boundary. On the hybrid 0.8B it does not: I sent step one then step two with a common 28 token opening and `--cache-ram 0`: `cache_n` was 0 both times (the server keeps no state at that position, and a recurrent state cannot be cut back). With disk states every prefix is restored whole, so a shared opening gains nothing. **Not worth more than a few percent; not tested further and the prompts are unchanged.**

## 6. Other findings from `--help`

- `--sleep-idle-seconds`: not measured. It would unload the model while idle (memory back to the system) at the cost of a reload on the next request; the daemon decides.
- `--cache-ram` has to be 0 with disk states; any value above 0 brings back the in-memory copies (60 MiB for a Qwen prompt, 115 MiB for the hybrid 1B).
- `--parallel 1` stays; a second slot would keep another full state and the context is shared.
- A state file restore into a server started with other cache settings fails (section 1); keep the preparation and the daemon on one command line, and re-run the preparation when the server version or the prompt text changes (the file name carries a hash of the text, so stale files are never used, only ignored).

## Recommended command line for a 4 GB machine (about 3 GiB free for the server)

```
llama-server -m <model.gguf> -t 4 -c 1024 --parallel 1 --load-mode none \
  --cache-type-k f16 --cache-type-v f16 --jinja \
  --chat-template-kwargs '{"enable_thinking":false}' \
  --cache-ram 0 --slot-save-path <state directory> --host 127.0.0.1 --port <port>
# once per model, prompt text and server version (about 1 to 2 minutes under load):
evalrun prepare-slots --endpoint http://127.0.0.1:<port> --model <name> --slot-dir <state directory>
# every request: restore the state of its prompt, then the chat request (evalrun run --slot-dir does this)
```

| Model | Peak memory, MiB | State files on disk | Seconds per request (two steps), median | Verdict changes | Default cache for comparison |
|---|---|---|---|---|---|
| Qwen3.5-0.8B | 762 (704 with `--ctx-checkpoints 0`) | 913 MiB | 1.0 to 1.5 (range of repeats, load 11 to 27) | 1 | 1988 MiB, 1.4 s |
| Qwen3.5-2B | 1499 | 913 MiB | 2.3 to 2.5 | 2 | 2622 MiB, 2.6 to 3.0 s |
| granite-4.0-h-1b | 1196 | 2479 MiB | 2.0 | 3 | 4110 MiB (over budget), 1.9 to 2.1 s |
| granite-4.0-1b (plain, extra) | 1165 | 422 MiB | 1.9 to 2.1 | 4 | 1877 MiB, 1.9 to 2.0 s |

All four fit the 3 GiB budget with the model loaded; the model's own file is counted (load mode none copies it into memory). Seconds are medians of 67 cases measured under load; on a quiet machine they will be lower. Peak memory is the same on a quiet machine.

## The three biggest wins

1. **Disk states instead of the in-memory cache: same speed, 38 to 71 percent less memory** (0.8B 1988 to 762 MiB, 2B 2622 to 1499, hybrid 1B 4110 to 1196, plain 1B 1877 to 1165), at a cost of 0.4 to 2.5 GiB of disk.
2. **Against a small in-memory cache or none: 4 to 8 times faster** (0.8B 5.7 or 9.6 s, 2B 9.4 to 14 s, hybrid 1B 10.3 to 10.7 s, plain 1B 7.7 or 14.3 s, to 1.0 to 2.3 s), because the request no longer re-reads 500 prompt tokens. The size of this win depends on the memory the cache may use, not on the order of the requests.
3. **Context 1024 instead of 4096: 60 to 270 MiB**, no speed or verdict effect, never truncates (655 tokens needed).

## What did not help

Thread count and split (`-t 2/3`, `-tb`), batch and micro-batch sizes, polling, process priority, strict placement, memory locking, no-warmup, key/value cache type (small saving, more verdict changes), speculative decoding on request text (`ngram-*`), `--no-repack`, `-fa`. A shared opening of the prompts. Turning the schema off.

## What could not be measured, and why

- **Quiet-machine timings.** Load was 10 to 28 throughout; every seconds figure is "taken under load". A repeated comparison of the key choice (default cache against disk states, three alternations) found the disk method equal or faster each time, but absolute seconds are not reliable below 0.3 s. Any single run showed spikes of 10 to 40 s for one case (one thread descheduled), which is why medians are used.
- **Cold disk on the target hardware.** Only this machine's NVMe drive (about 900 MB/s direct read) was available; the target's storage is unknown. The restore cost is file size divided by its read speed.
- **Slower processor and memory of the target machine**, and the 4 GB limit itself: peak memory was measured, not enforced with a container memory limit.
- **`--sleep-idle-seconds`, `--cache-reuse`, `--parallel 2`, `--slot-prompt-similarity`**: not run, for the reasons in sections 3 and 6.
- Screens on other models: knobs were screened on the 0.8B only; `-t 3`, `--ctx-checkpoints 0` and `-c 1024` were repeated on all four; the others were not confirmed on the larger models.

## Column legend of `server-tuning-summary.tsv`

`label, run number, model file, load seconds, memory after load (MiB), peak memory (MiB), cases, mean s/case, median s/case, maximum s/case, prompt tokens per second, generation tokens per second, share of prompt tokens served from cache (percent), mean restore milliseconds per step, passes, failed requests, verdict changes against the reference run, whole run seconds, preparation seconds, state directory MiB, load average (1, 5, 15 minutes; absent in the first runs)`. Labels: `def` default cache sorted order, `-shuf` shuffled order, `-c0`/`-c128` cache of 0 or 128 MiB, `-s-` and `-R` disk states (`R` = `-c 1024`), `Rcp0` also `--ctx-checkpoints 0`, `-Rt3` three threads, `ab`/`ss` repeated alternations. Model prefixes: `q08` 0.8B, `q2b` 2B, `gh` hybrid 1B, `gp` plain 1B. `q08-def` and `q08-def-shuf` have a first run only (a printf locale error in the harness stopped the second run; fixed afterwards; `q08-def-shuf2` and `q08-ss*` repeat them).
