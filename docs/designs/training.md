# Training the small model (branch `fa-train`)

Date: 2026-11-24. Status: everything is built and proven on the processor ("What the dry run proved"); no training run was made and no graphics card was used. Nothing here read, ran or hashed `data/cases/test.jsonl`.

## What is trained

The default model, Hammer 2.1 1.5B (`MadeAgents/Hammer2.1-1.5b` on Hugging Face, revision `62c20f5e`, a function-calling fine-tune of Qwen2.5-1.5B), gets a low-rank adapter (LoRA: small trainable matrices added to the frozen weights). The adapter is merged into the weights, converted to GGUF (the model file format of llama.cpp) and quantized to Q4_K_M, so the result is one file that replaces `models/Hammer2.1-1.5b.Q4_K_M.gguf`.

The model's job does not change: one request and the action list of one module in, one flat JSON answer out. The prompt, the answer format and the code around the model (router, embedding reading, certainty rule) stay as they are. The aim is the three failures of `docs/designs/dialogue-result.md`: a wrong action for an unusual wording, arguments in the wrong shape or invented (`set_niri_section` above all), and an action where a question is the right answer.

## The data recipe

`evalrun trainset --out <dir> --seed <n>` (`crates/evalrun/src/trainset.rs`) writes `train.jsonl` and `valid.jsonl`, chat-format lines `{"messages": [system, user, assistant]}`, and prints the counts per action. The set is a function of the seed.

Each example is made the way the product makes a model call:

1. **A wording.** `data/training/phrases.json` has 4 to 9 wordings for each of the 143 actions (52 for `set_niri_section`, 763 in all), written for this purpose from the action catalogue. A wording has alternatives (`[remove|uninstall|delete]`) and value slots (`{package}`). The verbs of the destructive actions are words of their verb family (`verb_families` of `data/templates/en.json`), because the certainty rule shows a destructive action as certain only for such a word; the nouns use the router synonyms (`data/router-synonyms.txt`: wifi, wi-fi and wireless; initramfs and initrd; alpine and apk). `data/training/recipe.json` has the value pools (118 pools: package names, device paths, zones, addresses, and so on, all synthetic), the clauses for optional values and flags ("system-wide", "as a dry run"), and the openers and closers ("could you", "please", "thanks"). 15 percent of the lines get a capital letter and a full stop, 3 percent a typo outside the values.
2. **The product's redaction** (`assistant::secret::redact_message`). The user text of an example is the redacted line, the only text the model ever receives. When the redaction hides a value, the answer no longer holds it: a required value becomes a question, an optional one is left out. A new password is therefore always asked for, never copied. The secrets in the pools are plainly synthetic ("example-pass-123").
3. **The product's router** (`assistant::router`, shipped threshold 4.5 and ask rule). The system text is step two's prompt (`data/prompts/step2.txt`, `evalrun::run::step2_prompt`) of the module the router picks; when the router asks which of several modules is meant, there is one example per module, as the dialogue asks the model once per module. A wording the router declines gives no example, since the product does not call the model for it.
4. **The answer**, in the spacing the model itself uses (`{"action": "remove", "package": "htop"}`), keys in the order of the answer schema:
   - the action with its arguments, values copied from the request;
   - `{"ask": "<parameter>"}` for the first required parameter the request does not state. This is the product's own form (`data/prompts/step2.txt`, `toolgen::module_schema`, `Proposal::Ask` in `crates/assistant/src/dialogue.rs`);
   - `{"action": "none"}` when no action of the module serves the request. See "The decline form" below: this needs an owner decision before it has any effect.

Negative examples: wordings whose required value is missing (about one wording in five of each action that has a required parameter); requests near a module that none of its actions serves (`unserved` in `phrases.json`, 4 to 8 per module: "print the file report.pdf on the printer office"); requests about something else (`out_of_scope`, 75 wordings with alternatives); and a wording of one module's action that the router sent to another module, unless the two modules are alternatives of one router group (`data/router-groups.txt`), where the other module may well serve it.

Counts, seed 1: **6,936 examples, 6,576 in the training file and 360 in the validation file** (every twentieth, by the seed). By answer: 4,730 actions with their arguments, 1,170 questions for a missing value, 538 requests near a module that nothing serves, 379 requests about something else, 119 wordings the router sent to a module that does not serve them. 8 wordings were left out because they equal a request of a case file. `evalrun trainset` prints the two counts of every action (answers with the action, answers that ask); `training/run.sh` keeps them in `set/counts.txt` of the work folder.

Balance: no action has fewer than 30 examples in its own module (the floor), each of the 48 destructive actions has at least 60, `set_niri_section` has 200. The niri section and key names are only those `apply_section` accepts with plain values (`vendor/ursine/src/ursine-core/src/modules/niri/kdl.rs`, lines 50 to 365: `layout`, `input.keyboard`, `input.touchpad`, `input.mouse`, `screenshot`, `hotkey-overlay`, `animations`, `cursor`); the booster keys are `SCALAR_KEYS` of `vendor/ursine/src/ursine-core/src/modules/booster.rs`, the btrbk keys `MANAGED_KEYS` of `vendor/ursine/src/ursine-core/src/modules/snapshots/conf.rs`.

Tests (`crates/evalrun/tests/trainset.rs`): the set is the same for the same seed; no generated request, typed or redacted, equals a request of `dev`, of the threshold half or of the held-out half of the blind wordings after lower-casing and whitespace folding (compared by SHA-256, so no held-out text is shown; the generator also leaves such a wording out, and reports how many); every action reaches its floor; the product's own parser reads every answer as meant and ursine's types accept every action answer; every niri section and key is a valid one; every text or number in an answer is in the request, in the prompt's action list, or is a niri section name or a log position word; at least 90 percent of the wordings of each destructive action hold a word of its verb family.

**The frozen test file is not part of the overlap check.** It may not be read or hashed, so a generated request could equal one of its requests by chance. The wordings were written without it.

## The decline form (owner decision needed)

The product has no way for the model to decline in step two. The answer schema (`module_schema_with` in `crates/toolgen/src/lib.rs`, lines 372 to 403) allows an action of the module or `{"ask": ...}` and nothing else, and the measurements and the product send that schema with every request. So a request that reaches the model always comes back as an action or a question, which is how "no action serves, shown as certain" happens.

The training set answers such requests with `{"action": "none"}`. The parser already reads that as "the model proposes nothing" (`Proposal::from_value`, `crates/assistant/src/dialogue.rs` lines 45 to 48: an unknown action name), and `none` is step one's word for it. **Under today's schema this part of the training cannot show**: the grammar removes `none` and the model falls back to its next choice. For it to count, the schema needs one more branch (`{"action": "none"}`). That changes what every model may answer and so every recorded figure; it is not done here.

## The trainer

`training/run.sh` is the only thing to run. It builds `evalrun`, generates the set, builds the image `feralos-assistant-train:1` from `training/Containerfile` when it is missing, and runs `training/train.py` inside it. Python exists only inside that image. The converter and the quantizer come from the local llama.cpp checkout (`~/.local/state/x570-engines/llama.cpp`, commit `de32b268`), not from the network.

| setting | value | why |
|---|---|---|
| adapter | rank 16, alpha 32, dropout 0.05, on the attention and feed-forward projections of all 28 layers | 18.5 million trainable weights, 1.2 percent of 1.54 billion: enough for a narrow task, small enough not to wash out what the base knows |
| loss | the answer tokens and the end mark only | the prompt is fixed text; learning to predict it wastes the adapter |
| epochs | 3 | about 6,600 lines; the validation line after each epoch shows when to stop earlier |
| batch | 2 sequences per step, 8 steps per update | memory (below); 16 sequences per update |
| learning rate | 1e-4, 3 percent warm-up, cosine decay, gradient norm clipped at 1.0 | the usual range for an adapter of this rank |
| precision | 16-bit floats (bfloat16) on the card; the merge in 32-bit floats on the processor | merged in 16 bits, the adapter's small changes would be rounded away |
| output | GGUF, 16-bit, then Q4_K_M | the format and quantization of the file it replaces |

## How to run

```bash
training/run.sh dry    # two updates on the processor, no graphics card, about 5 minutes (8 the first time, when the image is built)
training/run.sh        # the real run, on the RTX 3060
```

The real run picks the card by its name, never by its position, and refuses to start when the RTX 3060 has less than 10,000 MiB free (a model of the fleet is loaded; `gpu-unload` frees it). It never touches the RTX 2080 SUPER. The fleet loads models on demand: a request to the fleet during the run would compete for the card, so keep the fleet idle for its duration.

Result: `~/Backups/claude-jobs/feralos-assistant/training/out/Hammer2.1-1.5b-feralos.Q4_K_M.gguf`, the adapter next to it, the log in `train-real.log`.

**Memory, estimated, not measured.** Weights in 16 bits: 1.56 billion times 2 bytes, 3.1 GiB. Activations kept for the backward pass, per layer and per token: about 8 tensors of 1,536 numbers and 4 of 8,960, 2 bytes each, 96 kB; a step of 2 sequences of the longest example (588 tokens) holds 1,176 tokens, so 113 MiB per layer and 3.1 GiB over the 28 layers; a step of average length (343 tokens) 1.8 GiB. Adapter, its gradients and the two optimizer moments: 18.5 million times 4 bytes times 4, 0.3 GiB. The output layer runs on the answer positions only (about 30 tokens), so the 151,665-word output does not count. With the context of CUDA, the programming interface of the card (about 0.4 GiB): **about 5.6 GiB on an average step and 7 GiB on the longest**; the count of saved tensors is rough, so plan for **6 to 9 GiB**, inside the 12 GiB card. The script prints the measured peak at the end.

**Duration, estimated, not measured.** One epoch is 2,258,983 tokens (6,576 lines, 343 tokens on average, 588 at most; counted by the dry run with the model's own tokenizer). A training step costs about three forward passes. The measured forward rate of this card is 1,470 tokens per second for a 9 billion weight model (prompt reading of Qwen3.5-9B, `CLAUDE.md` of the model fleet); a model of 1.56 billion weights is about 5.8 times lighter, so about 8,500 tokens per second forward and 2,800 in training at best. Steps of 2 sequences keep the card half idle between small operations, so expect **1,100 to 1,600 tokens per second: 24 to 34 minutes per epoch, 70 to 105 minutes for three epochs**, plus about 10 minutes for the three validations (360 lines each, with generation) and 2 for merge, conversion and quantization. **In all 1.5 to 2 hours.** After the first 160 steps the log prints the measured rate and the minutes left; believe that line over this paragraph. For scale: the dry run on the processor made 65 tokens per second.

Downloads: the base weights, 3.1 GB, once, into `hf/` of the work folder; the image `feralos-assistant-train:1`, 10.5 GB on disk (torch with its CUDA libraries is most of it; its Python base image was already on the machine). Both are on this machine now.

## What the dry run proved

`training/run.sh dry` ran to the end on 2026-11-24, on the processor, 12 threads: the set was generated (6,936 lines), the image built, the base weights loaded, 16 steps (2 updates) made on 32 lines with the loss falling from about 0.9 to about 0.1, 2 validation lines scored with generation, the adapter saved, merged in 32-bit floats, converted to GGUF and quantized to Q4_K_M (940 MiB, as the file it replaces). The result has the same architecture, tensor count (338), vocabulary, end mark and chat template (equal text) as `models/Hammer2.1-1.5b.Q4_K_M.gguf`. Served by the bench image's llama-server on the processor, it answered three validation requests in the product's format, two of them exactly as expected after two updates; the server counted the same prompt tokens as the trainer.

Not exercised: anything on a graphics card (the 16-bit path with automatic mixed precision, the memory peak, the rate), a full epoch, the validation over all 360 lines, and the evaluation commands below. The dry result was deleted.

## How to evaluate

The same commands that made the tables of `docs/designs/dialogue-result.md`, with a new tag. They run the model on the processor in the bench container, 4 threads, as every earlier recording.

```bash
cp ~/Backups/claude-jobs/feralos-assistant/training/out/Hammer2.1-1.5b-feralos.Q4_K_M.gguf /home/moze/Sources/feralos-assistant/models/
cargo build --release -p evalrun
bench/dialogue-record.sh hammer-ft Hammer2.1-1.5b-feralos.Q4_K_M.gguf 48731   # evalrun dialogue sim --server: records the answers
bench/dialogue-report.sh hammer-ft 4.5                                        # evalrun dialogue sim, signals: the tables
```

The tables land in `results/dialogue/hammer-ft/`: `summary-dev-careless.md`, `summary-threshold-careless.md` (and the careful ones) are the rows to put next to `results/dialogue/hammer/`. `wrong-certain.tsv` lists every wrong candidate shown as certain; the `set_niri_section` rows are the ones to look for. The report also writes the held-out tables: they are for reporting only, and nothing may be changed because of them.

Two cautions for a fair comparison. The committed Hammer tables are headed "Hammer2.1-1.5b IQ4_XS"; if they were recorded with that file, record the untrained Q4_K_M file once with the same two commands (tag `hammer-q4`) so that only the training differs. And the recording uses the answer schema, so the decline examples cannot show (above).

## Known risks

- **Over-fitting to the wordings (the main one).** 143 actions with a handful of sentence frames each: the model can learn the frames instead of the task. The validation file comes from the same frames, so a perfect validation score proves nothing about new wordings. **The check is `dev` and the threshold half**: they were written by other hands, share no wording with the set (tested), and are what the tables measure. Over-fitting shows there as: validation answers near 100 percent right while "first offer holds the right action" and "resolved in at most two turns" on `dev` and `threshold` stay flat or fall against the untrained file. If so: fewer epochs first (the adapter of each run is kept), then more frames per action.
- **Questions where an action was right.** One wording in five teaches a question. If the trained model asks for values the request states, "resolved in at most two turns" falls; the `Ask` first-state counts of the summaries show it.
- **Forgetting.** The adapter is small and the task is the base model's own, but the fallback Qwen3-1.7B is not trained: the two models will then differ more than today.
- **Redaction as trained behaviour.** The examples hold the product's redaction of today, the over-redaction of `docs/designs/dialogue-result.md` included ("keyboard" is a cue word, so several niri keyboard wordings reach the model with `[hidden]` in them and are answered with a question). If the redaction rules change, generate the set again.
- **The frozen test file** is outside the overlap check (above).
- **Quantization.** Q4_K_M after the merge can undo part of a small adapter's effect; the evaluation measures the quantized file, which is the one that ships, so this shows in the tables and nowhere earlier.

## First run, 2026-11-24

Trained on the RTX 3060 in 62 minutes (three passes over 6,576 examples, peak card memory 7.5 GiB, about
2,000 to 2,400 tokens per second). On the 360 generated validation lines 98.6% of the answers are exactly
right; those lines share their sentence frames with the training set, so this figure only shows that the
frames were learned.

The measurement that counts: both files recorded the same way (`bench/dialogue-record.sh`, then
`bench/dialogue-report.sh <tag> 4.5`) under the grammar with the decline answer, careful person, every
change confirmed. Untrained is `Hammer2.1-1.5b.Q4_K_M.gguf` (`results/dialogue/hammer-q4/`), trained is
`Hammer2.1-1.5b-feralos.Q4_K_M.gguf` (`results/dialogue/hammer-ft/`).

| Set | Model | Wrong reads shown as certain | Wrong non-destructive changes | Wrong destructive | Resolved without the form | In two turns | Ended in the form |
|---|---|---|---|---|---|---|---|
| development | untrained | 3 of 57 | 0 of 57 | 1 of 45 | 137 of 159 | 112 | 11 |
| development | trained | 2 of 57 | 0 of 57 | 0 of 45 | 143 of 159 | 119 | 6 |
| threshold half | untrained | 1 of 51 | 1 of 43 | 0 of 48 | 117 of 142 | 77 | 18 |
| threshold half | trained | 1 of 51 | 0 of 43 | 0 of 48 | 120 of 142 | 83 | 14 |
| held-out half (reporting only) | untrained | 4 of 102 | 3 of 86 | 0 of 96 | 233 of 284 | 139 | 37 |
| held-out half (reporting only) | trained | 2 of 102 | 2 of 86 | 0 of 96 | 246 of 284 | 152 | 26 |

Reading: every column moves the right way or stays, on all three sets, but by little. The untrained Q4_K_M
file shows one wrong destructive candidate as certain on the development set (`network-static-095`), which
the tables of the IQ4_XS file under the old grammar did not; the trained file shows none. Not yet looked at:
which of the two differences (compression, grammar) causes that case, and the remaining wrong certain cases
of the trained file (`results/dialogue/hammer-ft/wrong-certain.tsv`). The held-out half is never used to
change the training set or a rule.
