# Encoder models for the yes/no decisions of the assistant

Measured 2026-11-23 on the 340 development cases (`data/cases/dev.jsonl`: 140 `act`, 100 `none`, 100 `ambiguous`). The test file was never read or run. One run per setting. Code: `crates/evalrun/src/encoder.rs` (scores, forced answers, the optional gate), `encoderreport.rs` (fits and tables); tests: `crates/evalrun/tests/encoder.rs` against a stand-in server; scripts: `bench/encoder-run.sh`, `bench/encoder-sweep.sh`, `bench/encoder-sweep-rerank-reduced.sh`, `bench/encoder-timing.sh`; data: `data/encoder/params/<parameter>.json` and `data/encoder/gate.json`; raw tables: `results/encoder/report.md`, `memory.tsv`, `timing.tsv`, `live-flips.tsv`.

## The question

Can a small open-weight encoder (an embedding model or a reranker, tens to a few hundred megabytes) decide what the small generative model gets wrong in strategy `routed`, cheaply enough for a machine with 4 GB of memory?

1. **Decline by meaning.** The keyword router lets 31 of 100 `none` requests through; sixteen are near misses ("clear out /var/log/messages", "print a test page on the epson").
2. **Is the flag stated.** With the right action chosen, the generative model sets a required flag or fixed choice wrongly, or invents it when the request does not state it, and never asks. Of the 17 `ambiguous` cases about a flag or fixed choice at most 1 passes today.
3. **Routing ties.** Two modules are both plausible.

## Method

**Halves.** A case is on the fit half or the held-out half by a hash of its `family` text (`encoderreport::is_fit`), so near copies never sit on both sides. Fit half: 62 `act`, 53 `none`, 50 `ambiguous`; held-out half: 78 `act`, 47 `none`, 50 `ambiguous`. Every threshold is fitted on the fit half only (the middle of the run of thresholds that give the best count) and the same threshold is read on the held-out half. Both halves are printed.

**Scores.** `evalrun encoder scores` writes, per model, the score of every case against each of the 142 action descriptions (action name in words, description, parameter names; `--doc-text module` puts the module description line in front) and, per flag decision, the score against every statement of the parameter. An embedding model gives cosine similarity of unit vectors, a reranker its relevance score (`/v1/rerank`). Fits and tables are a pure function of those files (`evalrun encoder report`).

**Flag decisions (use 2).** Built from the cases, not hand-labelled: every `act` argument that is a flag or fixed choice with an exact expected value is a *stated* item (the expected value is the answer); every ask for such a parameter in an `ambiguous` case is a *not stated* item. 23 items on the fit half (15 stated, 8 not stated), 31 on the held-out half (20 stated, 11 not stated). The 21-way `module` choice of `set_module_switch` has no statements file (its value is a span of the request, the existing span check covers it). The statements are in `data/encoder/params/<parameter>.json`, one file per parameter name, written from the descriptions in `data/tools.json` and general knowledge, not from the wording of the cases (the lists use "all users", "only me", "for real", "preview"; no case text was copied). Three decision methods are fitted: *argmax* (never asks: the value with the best score), *margin* (not stated when the best value beats the best not-stated statement by less than a fitted amount) and *floor* (not stated when the best value scores under a fitted threshold).

**Statement lists are small.** 15 + 20 stated and 8 + 11 not-stated items: a difference of one or two items is noise. The tables are evidence for a ranking and for the size of the effect, not a confidence interval.

## Candidates

Hugging Face API, 2026-11-23: file names and sizes from the `siblings` of each model, licence from its model card. "Loads" means the image `feralos-assistant-bench:edge` (llama.cpp 1.0.0, `llama-server`) started the file and answered a request on the endpoint shown; resident peak is `VmHWM` of the server after a full run (`results/encoder/memory.tsv`, `-c 4096`, one slot). Licences marked **NC** are non-commercial (`CC-BY-NC-4.0`): allowed for this product, flagged because they would block a later commercial use.

| model | kind | file measured (MiB) | licence | loads, endpoint | resident peak (MiB) | in the tables |
|---|---|---|---|---|---|---|
| jina-embeddings-v5-text-nano-retrieval, Q4_K_M | embedding (EuroBERT, 239M) | 149.7 | **NC** | yes, `/v1/embeddings` | 291 | yes |
| jina-embeddings-v5-text-small-retrieval, IQ4_XS | embedding (Qwen3 base) | 350.8 | **NC** | yes, `/v1/embeddings` | 887 | yes |
| jina-embeddings-v3, Q4_K_M (second-state conversion; no task adapter loaded) | embedding | 391.4 | **NC** | yes, `/v1/embeddings` | 662 | yes |
| jina-embeddings-v2-small-en, Q8_0 | embedding | 33.5 | Apache-2.0 | yes, `/v1/embeddings` | 78 | yes |
| bge-small-en-v1.5, Q8_0 | embedding | 35.1 | MIT | yes, `/v1/embeddings` | 75 | yes |
| granite-embedding-30m-english, Q8_0 | embedding | 32.9 | Apache-2.0 | yes, `/v1/embeddings` | 79 | yes |
| embeddinggemma-300M, QAT Q4_0 | embedding | 265 | Gemma terms of use | yes, `/v1/embeddings` | 394 | yes |
| Qwen3-Embedding-0.6B, Q8_0 | embedding | 609.5 | Apache-2.0 | yes, `/v1/embeddings` | 1145 | yes |
| jina-reranker-v1-tiny-en, Q8_0 | reranker | 35 | Apache-2.0 | yes, `/v1/rerank` | 86 | yes |
| gte-reranker-modernbert-base, Q4_K_M | reranker | 101.4 | Apache-2.0 | yes, `/v1/rerank` | 198 | yes (reduced load) |
| ms-marco-MiniLM-L6-v2, Q8_0 | reranker (cross-encoder) | 24.1 | Apache-2.0 | yes, `/v1/rerank`; smoke scores not monotone | 64 | yes (reduced load) |
| bge-reranker-v2-m3, Q4_K_M | reranker | 418.1 | Apache-2.0 | yes, `/v1/rerank` | 709 | yes (reduced load) |
| Qwen3-Reranker-0.6B, Q8_0 | reranker | 609.5 | Apache-2.0 | yes, `/v1/rerank` | 1131 | yes (reduced load) |
| jina-reranker-v3.5 and v3, IQ4_XS | listwise reranker (Qwen3 base) | 352.2 | **NC** | loads, but answers nonsense (a relevant pair scores 1e-6): the card says it needs a llama.cpp fork with `--output-token-ids` and a script that builds the list prompt | not run | no |
| NLI cross-encoders (`cross-encoder/nli-*`, deberta) | inference model | - | - | none: the API search for `nli`, `mnli`, `deberta`, `cross-encoder` with the `gguf` filter finds only language-model fine-tunes; converting a model needs `convert_hf_to_gguf.py` (Python, not allowed here) | - | no |
| listed, not downloaded | | | | | | nomic-embed-text-v1.5 (80 MiB Q4_K_M, Apache-2.0), all-MiniLM-L6-v2 (20 MiB, Apache-2.0), multilingual-e5-small (115 MiB, MIT), gte-modernbert-base (97 MiB IQ4_XS, Apache-2.0), granite-embedding-97m-multilingual-r2 (100 MiB, Apache-2.0), bge-m3, snowflake-arctic-embed; same families as the ones measured |

Query and document prefixes follow each model card: Jina v5 `Query: ` and `Document: `; bge-small `Represent this sentence for searching relevant passages: ` on the request; EmbeddingGemma `task: search result | query: ` and `title: none | text: `; Qwen3-Embedding the `Instruct: ... Query:` form; the others none.

Files are in `/home/moze/Sources/feralos-assistant/models` (git-ignored).

## Results

All figures: the fit half sets the threshold, the held-out half is the one to believe. Models that were run in full: every embedding model and `jina-reranker-v1-tiny`. The four larger rerankers ran on a **reduced load** (see "What was not run in full"): `gte-reranker-modernbert` and `ms-marco-minilm` on 114 cases (every third) with 3 statements per value, `bge-reranker-v2-m3` and `Qwen3-Reranker-0.6B` on 43 cases (every eighth) with 2 statements per value; their use 1 and use 3 numbers have denominators of 17 to 47 and carry no weight. The full tables, with both rules and every method, are in `results/encoder/report.md`.

### Use 1a: decline by meaning behind the keyword router

The router passes a request (best score 5.0 or more); the encoder declines it when its best score among the actions *of the router's module* is under a threshold. Rule shown: the highest threshold that loses at most 2% of the `act` and `ambiguous` requests the router passed, on the fit half. Cells read "router alone -> router plus encoder" of the cases of that half. "Net" is requests gained minus requests lost (`none` declined more, minus `act` and `ambiguous` declined more); the router's own declines are the baseline.

| model | threshold | fit: none declined | fit: act declined | fit: ambiguous declined | fit net | held out: none declined | held out: act declined | held out: ambiguous declined | held-out net |
|---|---|---|---|---|---|---|---|---|---|
| granite-embedding-30m | 0.6486 | 36 -> 42 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | +4 | 33 -> 43 of 47 | 9 -> 14 of 78 | 4 -> 5 of 50 | **+4** |
| jina-embeddings-v3 | 0.5637 | 36 -> 41 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | +3 | 33 -> 40 of 47 | 9 -> 12 of 78 | 4 -> 4 of 50 | **+4** |
| bge-small | 0.6071 | 36 -> 41 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | +3 | 33 -> 42 of 47 | 9 -> 14 of 78 | 4 -> 8 of 50 | 0 |
| embeddinggemma-300M | 0.4164 | 36 -> 38 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | 0 | 33 -> 36 of 47 | 9 -> 12 of 78 | 4 -> 4 of 50 | 0 |
| jina-reranker-v1-tiny | 0.0224 | 36 -> 40 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | +2 | 33 -> 40 of 47 | 9 -> 11 of 78 | 4 -> 8 of 50 | +1 |
| jina-embeddings-v2-small | 0.7673 | 36 -> 40 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | +2 | 33 -> 40 of 47 | 9 -> 17 of 78 | 4 -> 5 of 50 | -2 |
| Qwen3-Embedding-0.6B | 0.4376 | 36 -> 40 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | +2 | 33 -> 39 of 47 | 9 -> 14 of 78 | 4 -> 6 of 50 | -1 |
| jina-embeddings-v5-small | 0.4521 | 36 -> 39 of 53 | 3 -> 4 of 62 | 8 -> 9 of 50 | +1 | 33 -> 37 of 47 | 9 -> 13 of 78 | 4 -> 5 of 50 | -1 |
| jina-embeddings-v5-nano | 0.5018 | 36 -> 39 of 53 | 3 -> 5 of 62 | 8 -> 8 of 50 | +1 | 33 -> 39 of 47 | 9 -> 17 of 78 | 4 -> 5 of 50 | -3 |

Reading: the best two (granite-30m, jina-v3) turn the router's 33 of 47 held-out `none` declined into 40 to 43 and lose 2 to 5 of 78 `act`: a net of 4 requests in 175, about two percent. The decision is not clean: the "best accuracy" rule in `results/encoder/report.md` declines more `none` (granite-30m 44 of 47 held out) but also 24 of 78 `act` (15 more than the router alone), so no threshold separates the requests that use a module's words for something no action does from real ones. The reranker rows on 17 to 47 cases are in the report file; none shows a gain that survives its sample size (`bge-reranker-v2-m3`: `none` 2 -> 4 of 5, `act` 2 -> 3 of 13).

### Use 1b: the encoder alone over all 142 action descriptions, replacing the keyword router

Threshold fitted on the fit half to maximise (`act` and `ambiguous` with the right module and not declined) plus (`none` declined). Sums of both halves, 140 `act` and 100 `none` cases. The keyword router: module right 137 of 140 (before its decline threshold), 128 `act` kept with the right module, 69 of 100 `none` declined.

| model | threshold | `act`: module right, before decline | `act` declined | `act`: right and kept | `none` declined |
|---|---|---|---|---|---|
| keyword router (threshold 5.0) | 5.0 | 137 of 140 | 12 | 128 | 69 of 100 |
| granite-embedding-30m | 0.6935 | 127 of 140 | 27 | 112 | 88 of 100 |
| jina-embeddings-v3 | 0.6140 | 127 of 140 | 14 | 120 | 74 of 100 |
| jina-embeddings-v5-small | 0.5644 | 127 of 140 | 24 | 112 | 81 of 100 |
| jina-embeddings-v5-nano | 0.5033 | 126 of 140 | 7 | 122 | 53 of 100 |
| embeddinggemma-300M | 0.4842 | 125 of 140 | 18 | 115 | 78 of 100 |
| bge-small | 0.6607 | 123 of 140 | 26 | 107 | 83 of 100 |
| Qwen3-Embedding-0.6B | 0.4786 | 123 of 140 | 17 | 115 | 70 of 100 |
| jina-embeddings-v2-small | 0.7966 | 122 of 140 | 17 | 116 | 74 of 100 |
| jina-reranker-v1-tiny (only the two best modules of the router scored) | 0.0489 | 132 of 140 | 33 | 103 | 81 of 100 |

No encoder picks the module better than the router (the best is 127 of 140 against 137), and each pays for its extra declines with `act` requests: `act` kept plus `none` declined is 197 for the router and 200 for granite-30m, 194 for jina-v3, 193 for jina-v5-small, 184 for the reranker. **The encoders cannot replace the keyword router.** Behind it (use 1a) they add a small net gain.

### Use 2: is the flag stated

For each flag or fixed choice, score the request against the statements of the parameter and decide: the value that scores best, or "not stated" (the harness asks). Items: 23 on the fit half (15 stated, 8 not stated), 31 on the held-out half (20 stated, 11 not stated). Columns: **value right** among stated; **wrong value**; **false asks** (stated, but the encoder says not stated); **detected** (not stated, and the encoder says so; the harness then asks); **all right** over all items of that half. "argmax" never asks (the value picked when the request states it); "margin" and "floor" are the two ways to say not stated, each with a threshold from the fit half. Forced answer rows are comparison D (the same generative model asked one narrow question with the answer forced to the labels).

Held-out half, then the fit half's "all right" for reference. Floor method unless named; the best row of each model by fit half is shown with its method; every row is in `results/encoder/report.md`.

| model | method | fit: all right | held out: value right | wrong value | false asks | not stated, detected | held out: all right |
|---|---|---|---|---|---|---|---|
| **granite-embedding-30m** | floor 0.5635 | 19/23 | 17/20 | 1 | 2 | 7/11 | **24/31** |
| granite-embedding-30m | argmax, never asks | 14/23 | 17/20 | 3 | 0 | 0/11 | 17/31 |
| granite-embedding-30m | margin | 16/23 | 10/20 | 0 | 10 | 8/11 | 18/31 |
| bge-small | floor 0.5701 | 18/23 | 14/20 | 1 | 5 | 6/11 | 20/31 |
| embeddinggemma-300M | floor 0.3968 | 17/23 | 14/20 | 0 | 6 | 6/11 | 20/31 |
| jina-embeddings-v5-small | floor 0.3622 | 19/23 | 12/20 | 3 | 5 | 6/11 | 18/31 |
| jina-embeddings-v5-nano | floor 0.3969 | 16/23 | 12/20 | 2 | 6 | 6/11 | 18/31 |
| jina-embeddings-v3 | floor 0.5482 | 16/23 | 11/20 | 5 | 4 | 5/11 | 16/31 |
| jina-embeddings-v2-small | floor 0.7520 | 18/23 | 12/20 | 3 | 5 | 6/11 | 18/31 |
| Qwen3-Embedding-0.6B | floor 0.4402 | 18/23 | 10/20 | 2 | 8 | 9/11 | 19/31 |
| jina-reranker-v1-tiny | floor 0.0258 | 15/23 | 11/20 | 3 | 6 | 7/11 | 18/31 |
| gte-reranker-modernbert (3 statements per value) | floor 1.2213 | 18/23 | 14/20 | 0 | 6 | 6/11 | 20/31 |
| gte-reranker-modernbert | argmax, never asks | 15/23 | **19/20** | 1 | 0 | 0/11 | 19/31 |
| bge-reranker-v2-m3 (2 statements per value) | margin 3.3070 | 18/23 | 11/20 | 0 | 9 | **11/11** | 22/31 |
| Qwen3-Reranker-0.6B (2 statements per value) | margin 0.0030 | 21/23 | 12/20 | 2 | 6 | 9/11 | 21/31 |
| ms-marco-MiniLM-L6-v2 | any | 8/23 | 0 to 11/20 | | | 0 to 11/11 | 8 to 11/31 (cannot separate: scores not monotone) |
| **Qwen3-1.7B forced answer (D)** | one question per flag | 15/23 | 16/20 | 0 | 4 | 9/11 | **25/31** |
| Qwen3-0.6B forced answer (D) | one question per flag | 10/23 | 7/20 | 0 | 13 | 11/11 | 18/31 |

Reading:

- **Today** at most 1 of the 17 `ambiguous` flag or fixed-choice cases passes: the generative model almost never asks. Every method above that can say "not stated" detects 5 to 11 of the 11 held-out cases (granite-30m 7 of 11; the fit half 5 of 8).
- **granite-embedding-30m with the floor** is the best small-and-cheap row: 17 of 20 stated values right, 2 false asks, 7 of 11 not-stated detected, 24 of 31 over all, from a 33 MiB file that answers in 4 ms. The next best encoders reach 20 to 22 of 31. The two figures are tied within the noise of 31 items (one item moves the total by 3%), and a gate that ships should be judged on the live run below, not on this ranking.
- **Rerankers pick the value better** (`gte-reranker-modernbert` 19 of 20 and `bge-reranker-v2-m3` 16 of 20 with no asking against 17 of 20 for granite) **but say "not stated" worse**: their relevance score for the not-stated statements is high for every request.
- **Comparison D: the same generative model asked one narrow question** (`Qwen3-1.7B-IQ4_XS`, answer forced to the labels `stated_all_users`, `stated_only_me`, `not_stated`): 25 of 31 held out, 16 of 20 stated values right, 0 wrong values, 4 false asks, 9 of 11 detected. It equals or beats every encoder on use 2, at a price per decision of one model call (median 6.0 s on this loaded machine; Qwen3-0.6B 4.4 s) against 4 ms; and it needs no second model file. `Qwen3-0.6B` asked the same question answers `not_stated` almost every time (13 false asks of 20): too small for it. The earlier finding that a self-check by a 2B model was useless concerned a check of its own answer; a narrow question with a forced answer is not useless at 1.7B.

### Use 3: routing ties

A tie is a request where the router's second module scores at least `closeness` times the first (closeness 0.6 to 0.95, fitted on the fit half to maximise the encoder's gain over the router). In **every** tie of every model the module the router ranks first is already the right one (column "router right" equals "ties" in `results/encoder/report.md`: 13 of 13 on the fit half and 22 of 22 on the held-out half at closeness 0.6, the same for 0.7 to 0.95 with fewer ties). The encoder, asked to choose between the two, picks the router's module in all but 0 to 3 of the ties (granite-30m 20 of 22, the reranker 19 of 22, jina-v3 22 of 22 on the held-out half): it can only lose. With a tie call (abstain when the margin is under the fit half's median margin) it is never wrong but then calls 4 to 17 of 22 ties and gives no answer where the router already had the right one. **There is nothing to gain on these cases**; the routing ties in the generative model's failures are not tied requests in the router's sense.

### Could the encoder replace the model call? (action choice)

The generative call after the router chooses the action inside the module and fills its arguments. An encoder cannot fill arguments. Over all 142 actions the best-scoring action is the expected one for 78 to 102 of 140 `act` cases (jina-v3 78, jina-v2-small 85, qwen3-embedding 88, jina-reranker tiny 89, bge-small 94) (jina-v5-nano 102, granite-30m 101, embeddinggemma 99, jina-v5-small 99); for the 55 `act` cases that expect an action without arguments 34 to 49. The best 3 actions contain the right one in 107 to 122 of 140. That is 56 to 73 percent: a model call that is right more often than that stays. **No.**

### End to end, live

Strategy `routed` (defaults: router text full, threshold 5.0, rules `span,optional`, answer forced to the schema) on all 340 development cases with `Qwen3-1.7B-IQ4_XS` as the generative model, once without and once with `--encoder-gate` (granite-embedding-30m, floor 0.5635). Same model, same seed, temperature 0: where the gate does not act the two runs are the same answer, so the difference is the gate. One run per setting.

| | without the gate | with the gate |
|---|---|---|
| overall | 216 of 340 (63.5%) | **224 of 340 (65.9%)** |
| `act` (140) | 103 | 102 |
| `ambiguous` (100) | 44 | **53** |
| `none` (100) | 69 | 69 |

Ten cases changed (`results/encoder/live-flips.tsv`): nine `ambiguous` cases went from wrong to pass (eight about the flatpak `system` scope, one about `restore_snapshot` `dry_run`), and one `act` case went from pass to wrong (`packages_nix-prune-018`: a false ask for `dry_run`). On the fit half 3 gained and 1 lost; on the held-out half 6 gained and 0 lost. Exact sign test on the ten changes (9 against 1): p = 0.02. No `encoder-error` event occurred in the run. The gate fixes the flatpak scope and `dry_run` cases the design note named; `delete_user` `remove_files`, `create_user` `admin`, `service_action` `op` and the `enabled` cases still fail (the encoder saw the flag as stated, or the model's answer failed for another reason: not examined case by case).

A first smoke run on nine flatpak cases (four `act`, five `ambiguous`) gave the same picture: all four `act` cases still passed, four `ambiguous` cases went from wrong to pass.

### Cost

Machine: Ryzen 9 5900X, container `feralos-assistant-bench:edge`, processors 8-11, four threads, one server answering at a time, one-minute load 5.8 to 9.9 while measuring (the other agents of this machine were running; times are medians of single calls after three warm-up calls, so they hold for a busy machine and a quiet one will be faster). `bench/encoder-timing.sh`; `results/encoder/timing.tsv`, `memory.tsv`. Resident peak is `VmHWM` of the server process. The disk figure is the file measured.

| model | file (MiB) | resident peak (MiB), `-c 4096` / `-c 512` | one request, embedding (ms) | request against one module's 7 action descriptions (ms) | request against 6 flag statements (ms) |
|---|---|---|---|---|---|
| granite-embedding-30m | 32.9 | 76 / 75 | **4.3** | - | - |
| jina-embeddings-v2-small | 33.5 | 69 / 70 | 5.3 | - | - |
| bge-small | 35.1 | 71 / 71 | 7.7 | - | - |
| jina-embeddings-v5-nano | 149.7 | 291 / 290 | 14.1 | - | - |
| embeddinggemma-300M | 265 | 393 / 393 | 14.8 | - | - |
| jina-embeddings-v3 | 391.4 | 647 / 647 | 43.8 | - | - |
| jina-embeddings-v5-small | 350.8 | 868 / 476 | 44.1 | - | - |
| Qwen3-Embedding-0.6B | 609.5 | 1126 / 734 | 73.9 | - | - |
| jina-reranker-v1-tiny | 35 | 85 / 84 | - | 3854 | 22.7 |
| gte-reranker-modernbert | 101.4 | 196 / 194 | - | 9830 | 161 |
| bge-reranker-v2-m3 | 418.1 | 712 / 720 | - | 9203 | 307 |
| Qwen3-Reranker-0.6B | 609.5 | 1147 / 754 | - | 22262 | 18541 |
| Qwen3-1.7B-IQ4_XS, forced answer (D) | 963.6 | 1719 (`-c 4096`) | one call per flag: 5988 (loaded machine) | | |
| Qwen3-0.6B-IQ4_XS, forced answer (D) | 350.8 | 1063 (`-c 4096`) | one call per flag: 4384 (loaded machine) | | |

- **One server per model.** This llama.cpp build has no router mode (`llama-server --help` lists no model directory option) and a server loads one model file, so an encoder is a second `llama-server` process: `llama-server -m <encoder> --embedding -c 512 -t 4 --parallel 1`.
- **What the total becomes.** The generative model needs 0.6 to 1.2 GB. granite-embedding-30m adds 75 MiB of resident memory and 33 MiB of disk: the total grows by 6 to 12 percent, to 0.7 to 1.3 GB. A 4 GB machine is not strained; jina-v3 (647 MiB) and Qwen3-Embedding (734 MiB at `-c 512`) would take a third to a half of what is left, and the rerankers above 400 MiB too.
- **Time.** One embedding of the request adds 4 ms (granite) to 74 ms (Qwen3-Embedding) per request, whatever the number of flags: the statement vectors are computed once at start (`FlagGate::new`; the "startup" column of `results/encoder/report.md` is 6 to 90 s for the 142 action documents and all statements together on this loaded machine, the gate embeds the statements only) and could be cached on disk.
- **Rerankers are the wrong tool here**: the request against 6 flag statements takes 23 ms to 18.5 s, and against 7 action descriptions 3.9 to 22 s. In an isolated probe of the 33 MB reranker, 7 pairs with a few words each took 23 ms and 7 pairs with a 10-word description each took 2.3 s (one pair with a 25-word text 0.58 s): about 100 times more time for 3 to 4 times more words, at some input size on this build and machine that I did not pin down. The statement lists are short on purpose; action descriptions are not, which is why use 1 with a reranker needed the reduced load.
- **Replace a model call?** Not the call that fills the action (previous section). It can replace the *extra* call that comparison D would add: 4 ms and 75 MiB instead of 6 s and a second 1 GB resident model, at the same or slightly lower accuracy.

### What was not run in full

- Use 1 (142 documents per case) and use 3 with the four larger rerankers: one pair of 35 to 60 tokens on four threads of this busy machine costs 0.3 to 3 s, so 340 cases against 142 actions (48,280 pairs) would take 4 to 40 hours per model on top of the other runs. Run instead: only the actions of the router's two best modules per case (`--candidates 2`), only every third or every eighth case (`--case-step`), and 2 or 3 statements per value (`--statements`); the flag items always come from all 340 cases. The reduced runs are labelled in every table; their numbers are small and are not used for the recommendation. `bench/encoder-sweep-rerank-reduced.sh`.
- A natural-language-inference cross-encoder: no GGUF exists (see "Candidates"), and converting one needs the Python conversion script.
- Document text with the module line (`--doc-text module`), instruction prefixes other than the model cards', and combinations (value from a reranker, asking from an embedding model) were not measured; one run per setting.
- The decline threshold and the flag floor are fitted on 115 and 23 items; the held-out figures are on 125 and 31. They indicate size and ranking, not a rate to promise.

## Recommendation

1. **Decline by meaning (use 1): none.** Behind the router a small embedding model gains a net 4 requests in 175 (two percent); alone it cannot replace the router (module right 127 of 140 against 137). Not worth a second model.
2. **Routing ties (use 3): none.** The router is already right in every tie in the development cases.
3. **Is the flag stated (use 2): adopt `granite-embedding-30m-english` (Q8_0, 33 MiB, Apache-2.0, 75 MiB resident, 4 ms) as an optional gate, default off**, wired as `--encoder-gate <address of an embedding server>` of strategy `routed` (`FlagGate`, `data/encoder/gate.json`, `data/encoder/params/*.json`): after the rules in code, an answer whose action has a required flag or fixed choice that the request does not state (the best statement of that parameter scores under 0.5635) becomes an ask for that parameter; a stated value is left as the model wrote it. On the held-out half it detects 7 of 11 absent flags with 2 false asks among 20 stated ones, where today at most 1 of 17 `ambiguous` flag cases passes. Live, with Qwen3-1.7B: 216 -> 224 of 340 overall, `ambiguous` 44 -> 53, `act` 103 -> 102, `none` unchanged (9 gained, 1 lost, p = 0.02). The orchestrator should decide after a second look with a fresh set of flag cases (the test set, once it is allowed), because the threshold rests on 23 items.
4. **The no-second-model alternative is as good on accuracy and a thousand times slower**: forcing `Qwen3-1.7B` to answer one narrow question per flag gives 25 of 31 held out. It costs a model call per flag (6 s on this machine) and 1.7 GB resident for the 1.7B model, but no extra process. If the deployment already runs a 1.7B model and the latency per ask is acceptable, it is the simpler choice; if the generative model is 0.6B, it fails (13 false asks of 20), and the encoder is the only working option. Not wired: the ask would need a second request per flag in `gated.rs`.
5. **Rerankers and the larger embedding models: not recommended** for any of the three decisions. Rerankers separate values well (gte-reranker 19 of 20) and detect absence poorly, and cost seconds per decision on this machine; embedding models above 300 MiB do not beat the 33 MiB one.

## Using the gate

```text
llama-server -m models/granite-embedding-30m-english-Q8_0.gguf --embedding -c 512 -t 4 --parallel 1 --port 48715
evalrun run --strategy routed --encoder-gate http://127.0.0.1:48715 ...
```

The run header says `routed[...,encoder=granite-embedding-30m-english-Q8_0@0.5635]`; each decision is an event `ask-encoder:<parameter>` in the record; an encoder server that fails leaves the model's answer as it is and records `encoder-error:<message>`. Without the flag nothing changes (test `routed_turns_an_unstated_flag_into_an_ask_and_leaves_stated_ones`). Tests: `crates/evalrun/tests/encoder.rs`.

