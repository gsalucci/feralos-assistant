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
   - (rounds one and two; since round three the question names its action, see "Round three") `{"ask": "<parameter>"}` for the first required parameter the request does not state. This is the product's own form (`data/prompts/step2.txt`, `toolgen::module_schema`, `Proposal::Ask` in `crates/assistant/src/dialogue.rs`);
   - `{"action": "none"}` when no action of the module serves the request. See "The decline form" below: this needs an owner decision before it has any effect.

Negative examples: wordings whose required value is missing (about one wording in five of each action that has a required parameter); requests near a module that none of its actions serves (`unserved` in `phrases.json`, 4 to 8 per module: "print the file report.pdf on the printer office"); requests about something else (`out_of_scope`, 75 wordings with alternatives); and a wording of one module's action that the router sent to another module, unless the two modules are alternatives of one router group (`data/router-groups.txt`), where the other module may well serve it.

Counts of round one, seed 1 (round two: see "Round two"): **6,936 examples, 6,576 in the training file and 360 in the validation file** (every twentieth, by the seed). By answer: 4,730 actions with their arguments, 1,170 questions for a missing value, 538 requests near a module that nothing serves, 379 requests about something else, 119 wordings the router sent to a module that does not serve them. 8 wordings were left out because they equal a request of a case file. `evalrun trainset` prints the two counts of every action (answers with the action, answers that ask); `training/run.sh` keeps them in `set/counts.txt` of the work folder.

Balance: no action has fewer than 30 examples in its own module (the floor), each of the 48 destructive actions has at least 60, `set_niri_section` has 200. The niri section and key names are only those `apply_section` accepts with plain values (`vendor/ursine/src/ursine-core/src/modules/niri/kdl.rs`, lines 50 to 365: `layout`, `input.keyboard`, `input.touchpad`, `input.mouse`, `screenshot`, `hotkey-overlay`, `animations`, `cursor`); the booster keys are `SCALAR_KEYS` of `vendor/ursine/src/ursine-core/src/modules/booster.rs`, the btrbk keys `MANAGED_KEYS` of `vendor/ursine/src/ursine-core/src/modules/snapshots/conf.rs`.

Tests (`crates/evalrun/tests/trainset.rs`): the set is the same for the same seed; no generated request, typed or redacted, equals a request of `dev`, of the threshold half or of the held-out half of the blind wordings after lower-casing and whitespace folding (compared by SHA-256, so no held-out text is shown; the generator also leaves such a wording out, and reports how many); every action reaches its floor; the product's own parser reads every answer as meant and ursine's types accept every action answer; every niri section and key is a valid one; every text or number in an answer is in the request, in the prompt's action list, or is a niri section name or a log position word; at least 90 percent of the wordings of each destructive action hold a word of its verb family.

**The frozen test file is not part of the overlap check.** It may not be read or hashed, so a generated request could equal one of its requests by chance. The wordings were written without it.

## The decline form (owner decision needed)

The product has no way for the model to decline in step two. The answer schema (`module_schema_with` in `crates/toolgen/src/lib.rs`, lines 372 to 403) allows an action of the module or `{"ask": ...}` and nothing else, and the measurements and the product send that schema with every request. So a request that reaches the model always comes back as an action or a question, which is how "no action serves, shown as certain" happens.

The training set answers such requests with `{"action": "none"}`. The parser already reads that as "the model proposes nothing" (`Proposal::from_value`, `crates/assistant/src/dialogue.rs` lines 45 to 48: an unknown action name), and `none` is step one's word for it. **Under today's schema this part of the training cannot show**: the grammar removes `none` and the model falls back to its next choice. For it to count, the schema needs one more branch (`{"action": "none"}`). That changes what every model may answer and so every recorded figure; it is not done here.

## The trainer

`training/run.sh` is the only thing to run. It builds `evalrun`, generates the set, builds the image `feralos-assistant-train:1` from `training/Containerfile` when it is missing, and runs `training/train.py` inside it. Python exists only inside that image. The converter and the quantizer come from the local llama.cpp checkout (`~/.local/state/x570-engines/llama.cpp`, commit `de32b268`), not from the network. The network is contacted in one step only (2026-11-24): the download of the base weights of the pinned revision, made once in a container of its own (`FETCH=1`) and marked done in `hf/fetched-<revision>` of the work folder. Every other step (training, merge, conversion, quantization) runs in a container started with `--network none`, `HF_HUB_OFFLINE=1` and `TRANSFORMERS_OFFLINE=1`; before, the merge asked Hugging Face for `config.json` of the branch `main`. `bash training/test-offline.sh` checks this with stand-ins for docker and cargo.

| setting | value | why |
|---|---|---|
| adapter | rank 16, alpha 32, dropout 0.05, on the attention and feed-forward projections of all 28 layers | 18.5 million trainable weights, 1.2 percent of 1.54 billion: enough for a narrow task, small enough not to wash out what the base knows |
| loss | the answer tokens and the end mark only | the prompt is fixed text; learning to predict it wastes the adapter |
| epochs | 3 in round one, 1 in round two ("Round two") | about 6,600 lines in round one; the validation line after each epoch shows when to stop earlier |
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

## Round two

Date: 2026-11-24, branch `fa-train2`. Nothing here read, ran or hashed `data/cases/test.jsonl`, and no wording of the held-out half was shown: the diagnosis drops that half right after loading (`traindiag::allowed_requests`, tested), and the overlap guards compare hashes only.

### Why the first run moved the tables so little

`evalrun traindiag --answers <file> [--list]` (`crates/evalrun/src/traindiag.rs`) replays what the product does before step two (redaction, router at the shipped threshold) on the development requests and the threshold half, looks up the recorded answer of the module the router picked, and sorts every request into one class. This looks at step two alone, not at the whole dialogue.

| Class | Trained, development (388) | Trained, threshold half (172) | Untrained, development | Untrained, threshold half |
|---|---|---|---|---|
| right | 308 | 112 | 181 | 93 |
| wrong action inside the right module | 1 | 3 | 7 | 9 |
| right action, wrong or invented argument value | 10 | 7 | 23 | 14 |
| asked although the value was stated | 2 | 4 | 0 | 0 |
| declined although an action serves | 3 | 0 | 0 | 1 |
| proposed although nothing serves | 7 | 0 | 35 | 9 |
| proposed an action although a required value is missing | 8 | 0 | 93 | 0 |
| the redaction hid a stated value from the model (training cannot fix) | 2 | 2 | 2 | 2 |
| the router declined or sent it to another module (training cannot fix) | 20 | 42 | 20 | 42 |
| not diagnosed (which module is the question: 27; no recorded answer: 2) | 27 | 2 | 27 | 2 |

Reading: step two itself got much better in round one (right answers 274 to 420 of 560). The dialogue tables moved little because the largest remaining loss is in front of the model: **62 of 560 requests never reach the right module** (development: 19 declined, 1 sent elsewhere; threshold half: 29 declined, 13 sent elsewhere). The terse and the roundabout wordings of the blind set are the ones the router loses ("my restore points", "apk del nano", "what drives are attached").

The 45 failures of the trained model that step two owns, per expected action:

| Class | Count | Actions |
|---|---|---|
| wrong action | 4 | `get_scanner_config` answered `list_scanners`; `apk_remove_regex` answered `apk_upgrade_regex` (a preview of a removal); `apparmor_remove` answered `apparmor_set_mode` ("deactivate"); `get_bluetooth` answered `scan_bluetooth` |
| wrong or invented value | 17 | a number cut to its first digit: `job_output` 2, `log_read` 1, `partition_create` 2 (see below, not a training matter); a port said as "tcp 5432" not written `5432/tcp`: `add_firewall_port`, `remove_firewall_port`, `create_firewall_service`; the wrong btrbk key: `set_btrbk_config` 2; an invented niri key: `set_niri_section` 1 (and 1 where the case file expects names ursine does not accept); "all" or "none" not written as an empty value: `crontab_set`, `delete_snapshots`; a user number put into `name`: `set_groups`; "from my own account" answered `system: true`: `remove_flatpak_remote`; a driver invented next to a description file: `add_printer_manual` |
| asked although stated | 6 | the flatpak `system` flag said as "of mine", "my", "the shared ...": `flatpak_remove_regex` 2, `get_flatpak_info`, `list_flatpak`, `list_flatpak_updates`; "the administrator ines": `create_user` |
| declined although an action serves | 3 | `service_action` 2 ("at boot" for enable and disable), `add_nix_repository` ("registry shortcut") |
| proposed although nothing serves | 7 | the opposite of a one-way action (notifications off), one job where only all can be cancelled, a remote drive, an address family the action lacks, a theme change where only a sync exists, two questions for a missing value |
| invented a value for a vague thing | 8 | "the printer", "my old mouse", "the tv remote", "the thing I installed last week", an invented service name, an invented repository name, a list chosen where none was named; one of them is `delete_user` without `remove_files`, which `data/tools.json` marks optional and the development set expects to be asked |

### What training cannot fix (for the owner of each part)

- **Router: 62 requests** (20 development, 42 threshold half), as above. Step two is never asked about the right module.
- **Redaction: 4 requests.** A password in the request takes neighbouring words with it ("uid [hidden] gets the new password [hidden]", "[hidden] wifi [hidden] password [hidden]"), so the name or the number is hidden too and the model can only ask.
- **Numbers of type `u64`: 5 requests.** `offset`, `start_mib` and `end_mib` come back as their first digit (2048 as 2, 51200 as 5) from the trained and the untrained file alike, while numbers of type `u32` (`uid`, `lines`, `generation`) come back whole. The training set of round one holds such numbers, and its validation, which generates without the grammar, was 98.6 percent right. The answer schema gives these parameters `"maximum": 18446744073709551615`; the likely cause is the grammar llama.cpp builds from that bound. Not verified in the engine's source; a recording with the bound left out of the schema would settle it.
- **A case file expectation: 1 request.** One blind wording expects `section: "touchpad"` and the key `touchpad_tap`; ursine accepts `input.touchpad` and `tap`, which is what the model answers.
- **Found on the way:** round one taught `add_printer_manual` with a driver and a description file together, which ursine refuses (`vendor/ursine/src/ursine-core/src/modules/printers/mod.rs`, line 69). Corrected: one of the two is the empty text.

### What changed in the generator

Frames: a frame is one wording of the phrase files, before its alternatives and values are chosen. Round one had 962 (763 for actions, 124 near a module, 75 about something else). Round two adds 2,236, written by hand by kinds of variation, in `data/training/round2-packages.json`, `round2-devices.json`, `round2-system.json` (1,795 for the 143 actions) and `round2-negatives.json` (311 near a module, 130 about something else). No wording was copied from a case file.

Kinds of variation, each present for nearly every action:

- roundabout requests with the reason first ("the nix store is huge, clean it", "i'm on the cable now, kill the wifi");
- terse fragments ("bt off", "niri gaps 8", "apk repos") and the commands people know ("rc-update add sshd", "flatpak list --user");
- questions that are commands ("can you eject /dev/sdc2", "is my nix profile up to date");
- the value before the verb ("/dev/sdb1 mount", "htop via nix");
- words beyond the verb families for the actions that are not destructive, and the family words in new sentences for the destructive ones (their test still asks for a family word in 90 percent of the wordings);
- two things mentioned, one asked for (`{other_package}`: "keep tmux, but remove htop with apk");
- a vague thing in place of the value, answered with the question ("unpair the old bluetooth speaker", "remove that nix package i tried yesterday");
- a sentence of context before the request, per module, in 12 percent of the lines (`context` in `recipe.json`);
- values of unusual shape in the pools: digits and dashes (`python312`, `HP-LaserJet-4`), capitals, paths by label, names with spaces written in quotes (`"Casa Rossi 5G"`), ports said in words (`tcp 5432` for `5432/tcp`);
- typos in 8 percent of the lines (letters swapped, one lost, one doubled; never inside a value), a lost apostrophe in 20 percent, a question mark on about a third of the questions, more openers and closers.

Hard negatives for what the diagnosis shows confused: both sides of `get_scanner_config` and `list_scanners`, `get_bluetooth` and `scan_bluetooth`, `apparmor_remove` and `apparmor_set_mode`, the removal and the upgrade by pattern with a preview, `list_apk_updates` and `upgrade_apk`, the listing and the searching of flatpaks; the flatpak `system` flag in running text for every flatpak action; `enable` and `disable` said as "at boot"; the btrbk keys by their meaning; the niri hotkey overlay and the other switches in both directions; an empty crontab and "every source" as empty values; a user by number. For `set_niri_section`, `set_btrbk_config` and `booster_config_set` only the names ursine accepts, as before (same test).

Other changes: the frames of an action are used in turn, so each one gives examples (about five); the set is cut where a line shares six consecutive words with a request of a case file.

### The set, seed 1

**16,301 examples from 3,097 frames; the most used frame gave 25 examples, 0.15 percent** (limit 0.5 percent). By answer: 10,501 actions with their arguments, 2,289 questions for a missing value, 2,190 requests near a module that nothing serves, 856 about something else, 465 wordings the router sent to a module that does not serve them. Each action has 60 to 600 examples in its own module (`set_niri_section` 600). 101 of the 3,198 frames give no example, because the router never sends them to a module that is asked (the terse ones above all: the product would not ask the model either); `evalrun trainset` lists them. 1,212 generated lines were left out because they equal a request of a case file or share six consecutive words with one.

Guards (`crates/evalrun/tests/trainset.rs`, 12 tests): the earlier ones, and new: no line, typed or redacted, shares a run of six consecutive words with a request of `dev` or of either half of the blind wordings (word runs compared by SHA-256, the held-out half inside the hash set, never shown); at least 3,000 frames and none above 0.5 percent; the validation frames are absent from the training file.

### Validation that measures new wordings

`valid.jsonl` is no longer every twentieth line. One frame in twenty-five (by a hash of the seed and the frame) gives all its examples to the validation file and none to the training file: **104 frames, 563 lines. The other 15,738 lines train.** A validation line is therefore a wording the model never saw, with values it may have seen: its score says how well new wordings are answered, which the 98.6 percent of round one did not.

The trainer needs no change for this: `training/train.py` reads `/work/set/valid.jsonl` after each pass, generates an answer for every line and prints the share that is exactly right; `training/run.sh` writes the set there. Expect a figure well under round one's; a figure near 100 percent again would mean the frames are still too alike.

### Trainer settings

| setting | round one | round two | why |
|---|---|---|---|
| passes | 3 | 1 (`EPOCHS = 1` in `training/train.py`) | round one's loss was near zero after a third of the first pass, about three examples per frame. One pass of round two shows every frame about five times, each time with other values and another dress, and no line twice |
| learning rate | 1e-4, 3 percent warm-up, cosine decay | the same | the early collapse came from the few frames, not from the rate; with one pass the cosine decay ends the run at a low rate. If the validation score is poor and the loss still falls at the end, the next step is a second pass, not a higher rate |
| adapter, batch, loss, precision | | the same | |

### Dry run of round two, and the real run

`training/run.sh dry` ran to the end on 2026-11-24 on the processor (no graphics card): the set was generated, every line passed the trainer's checks (the product's chat template, at most 1,024 tokens; the longest line has 591), two updates were made, two validation lines were scored, and the adapter was merged, converted and quantized to a 940 MiB file. The dry result was deleted. The dry run saw the set before the validation share was changed from one frame in twenty to one in twenty-five: 15,541 training lines, 5,126,233 tokens, 330 a line; the final set has 15,738 training lines, so about 5.19 million tokens.

```bash
cd /home/moze/Sources/feralos-assistant/.claude/worktrees/fa-train2   # or the checkout this branch is merged into
training/run.sh        # the real run, on the RTX 3060; keep the model fleet idle (gpu-unload first)
```

**Estimated duration: 45 to 55 minutes.** One pass of 5.19 million tokens at the 2,000 to 2,400 tokens per second measured in round one is 36 to 43 minutes; the one validation (563 lines, each with a generated answer) about 6; merge, conversion and quantization about 2. The log prints the measured rate and the minutes left after the first 160 steps. A second pass would bring the run to about 95 minutes, over the limit of 90, which is one more reason to start with one.

The result overwrites `out/` of the work folder (`~/Backups/claude-jobs/feralos-assistant/training/out/`): copy round one's file and adapter away first if they are still needed. Then evaluate as in "How to evaluate", with a new tag (`hammer-ft2`), and run `evalrun traindiag --answers results/dialogue/hammer-ft2-answers.jsonl` to get this section's table for the new file.

### Round two measured, 2026-11-24

All three files recorded again under the code of commit `b56e9d8` (router of 2026-11-24, decline answer, large
numbers fixed), careful person, every change confirmed. Round two's file is
`Hammer2.1-1.5b-feralos-r2.Q4_K_M.gguf` (`results/dialogue/hammer-ft2/`); on its 563 validation lines, from
frames the training never saw, 94.3% of the answers are exactly right.

| Set | Model | Wrong reads shown as certain | Wrong non-destructive changes | Wrong destructive | Resolved without the form | In two turns | Ended in the form |
|---|---|---|---|---|---|---|---|
| development | untrained | 3 of 57 | 0 of 57 | 1 of 45 | 139 of 159 | 115 | 9 |
| development | round one | 2 of 57 | 0 of 57 | 0 of 45 | 145 of 159 | 122 | 4 |
| development | round two | 0 of 57 | 0 of 57 | 0 of 45 | 148 of 159 | 122 | 4 |
| threshold half | untrained | 1 of 51 | 1 of 43 | 0 of 48 | 122 of 142 | 85 | 13 |
| threshold half | round one | 1 of 51 | 0 of 43 | 0 of 48 | 125 of 142 | 94 | 10 |
| threshold half | round two | 1 of 51 | 0 of 43 | 1 of 48 | 126 of 142 | 93 | 11 |
| held-out half (reporting only) | untrained | 5 of 102 | 3 of 86 | 0 of 96 | 242 of 284 | 149 | 29 |
| held-out half (reporting only) | round one | 2 of 102 | 2 of 86 | 0 of 96 | 256 of 284 | 164 | 19 |
| held-out half (reporting only) | round two | 2 of 102 | 2 of 86 | 0 of 96 | 256 of 284 | 171 | 20 |

Round two against round one: better on the development set, level elsewhere, and one wrong destructive
candidate shown as certain on the threshold half, against a limit of 0: `network-set_network_ipv4-roundabout`,
where the model proposes `set_network_ipv4` with the right connection and `method: static` but leaves out the
address the request states. The engine does not notice a stated value that no argument carries. Round two's
set was generated with the router of before `898edea`; the five requests with large numbers in the older two
recordings were answered under the grammar of before `32daece`.

## Round three

Date: 2026-11-24, branch `fa-round3`. Nothing here read, ran or hashed `data/cases/test.jsonl`; no wording of the held-out half was shown (hashes only). No training run was made and no graphics card was used.

### Why

Two things measured on `hammer-ft2` (`docs/designs/dialogue-result.md`, "Direct answers", open work). First, the question for a missing value, `{"ask": "<parameter>"}`, named no action, so the engine showed the choice among five: 93 development requests and 3 of the 22 live requests. Second, on short everyday questions the trained model declined although an action serves ("printer queue", "what services failed?"): 3 of the 22 live requests. The training sets of rounds one and two are made of sentences that spell the action out; a person at a chat types four words.

### The answer form

The question now names its action and carries the stated values: `{"action": "create_user", "ask": "fullname", "name": "fatest1"}`. Schema, parser, engine and prompt: `docs/designs/dialogue-result.md`, "The question names its action". In the generator (`Generator::act`) every answer starts with the action; the question follows for the first required parameter the request does not state, then the values it does state, in the order of the answer schema. For the three actions that name exactly one of `uid` and `name` the question asks for the first of the two when the request names neither (before, such an answer was an action without either).

### What changed in the generator

- **The router of today.** The set is generated through `assistant::router` as it is on this branch (word lists of 2026-11-24). New: a wording the router declines still gives an example in the action's own module when that module is the router's best one with a score, because the product then asks the model about it whenever the embedding reading votes for it (`router::second_vote`). The generator has no embedding model, so it cannot know the vote; it trains the answer for the case that the vote comes.
- **Bare wordings.** A wording that starts with `=` is typed as it stands: no opener ("hey, ", "can you "), no closer (" please", " asap"), no sentence of context. Typos, a lost apostrophe, a capital letter and a full stop still apply. Rounds one and two dress every line, which is how "hey, printers, thanks" came about and "printers" did not.
- **651 new frames for the 52 read actions, by kind**, in three files, each with at least three wordings for every read action (tested):
  - `data/training/round3-questions.json`, 214: short everyday questions ("is the wifi up?", "which services are running", "what's in my crontab");
  - `data/training/round3-fragments.json`, 227: the thing alone, a state word, or the command people know ("firewall zones", "lsblk", "nix generations", "tail {file}");
  - `data/training/round3-synonyms.json`, 210: the thing named only by an everyday synonym, never by the word of the action list ("which daemons are up" for services, "what backups do i have" for snapshots, "where can i print" for printers, "scheduled tasks" for the crontab). These are the frames against the wrong declines.
  The reads with required values have their values in the short forms too ("apk search {query}", "grep {query} {file}") and a few without, answered with the question ("nix search", "aa-decode"). No wording was copied from a case file; the six live requests quoted in the task description were avoided on purpose.
- **The live requests are guarded.** `data/cases/live-2026-11-24.jsonl` is an acceptance check, so it joined both overlap guards (exact match and shared runs of six words), next to the development set, the threshold half and, by hash only, the held-out half (`trainset::guarded_requests`; test `the_live_requests_are_guarded`).
- The validation split by frame is unchanged: one frame in twenty-five gives all its examples to `valid.jsonl`.

### The set, seed 1

**19,540 examples from 3,764 frames; the most used frame gave 17 examples, 0.09 percent** (limit 0.5 percent). By answer: 13,658 actions with their arguments, 2,387 questions that name their action, 2,198 requests near a module that nothing serves, 851 about something else, 446 wordings the router sent to a module that does not serve them. Round two had 16,301 examples from 3,097 frames. The 52 read actions have 6,947 action answers and 468 questions, at least 120 examples each; every action has 65 to 600 examples in its own module. 85 frames give no example because the router sends them nowhere, 39 of them of round three ("daemons", "lsblk", "nmcli", "services": one word that several modules share or none has; the product would not ask the model either). 1,351 generated lines were left out by the overlap guards. **Validation: 131 frames, 703 lines; the other 18,837 lines train.**

Guards (`crates/evalrun/tests/trainset.rs`, 14 tests): as in round two, and new: the parser reads every question as naming its action, its parameter and only values of that action, in the key order of the schema; the live requests are inside both guards; every read action has every kind of round three, all typed bare; at least 3,600 frames.

### Dry run of round three

`training/run.sh dry` ran to the end on 2026-11-24 on the processor (no graphics card; the RTX 3060 showed 125 MiB in use before and after): the set was generated, every line passed the trainer's checks (the product's chat template, at most 1,024 tokens; the longest line has 606), 16 steps (2 updates) were made with the loss falling from about 1.0 to under 0.1, 2 validation lines were scored, and the adapter was merged, converted and quantized to a 940 MiB file. **18,837 training lines, 6,521,495 tokens** (346 a line), counted with the model's own tokenizer. The dry result was deleted. The dry run left the round-three set in `set/` of the work folder, where the real run writes it again.

### The real run

```bash
cd /home/moze/Sources/feralos-assistant/.claude/worktrees/fa-round3   # or the checkout this branch is merged into
mv ~/Backups/claude-jobs/feralos-assistant/training/out ~/Backups/claude-jobs/feralos-assistant/training/out-round2   # keep round two's file and adapter
gpu-unload             # the model fleet must leave the RTX 3060 free
training/run.sh        # the real run, on the RTX 3060; keep the model fleet idle
```

**Estimated duration: about 55 minutes at 2,400 tokens per second** (one pass, `EPOCHS = 1` as in round two, trainer unchanged). 6,521,495 tokens at 2,400 a second are 45 minutes; the one validation (703 lines, each with a generated answer) about 8; merge, conversion and quantization about 2. At the 2,000 tokens per second that round one also showed, the pass is 54 minutes and the run about 64. The log prints the measured rate and the minutes left after the first 160 steps.

### Measuring afterwards

The answer form changed, so every comparison needs new recordings (`docs/designs/dialogue-result.md`, "The question names its action"): the untrained file is recorded again under the new schema; the files of rounds one and two cannot be compared under it at all, their old tables stay the reference. The recording now also asks the model about the 22 live requests (`bench/dialogue-record.sh`, second call, its own log).

```bash
cd /home/moze/Sources/feralos-assistant/.claude/worktrees/fa-round3
cp ~/Backups/claude-jobs/feralos-assistant/training/out/Hammer2.1-1.5b-feralos.Q4_K_M.gguf /home/moze/Sources/feralos-assistant/models/Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf
cargo build --release -j 10 -p evalrun
bench/dialogue-record.sh hammer-q4-ask Hammer2.1-1.5b.Q4_K_M.gguf 48731            # the untrained file under the new form
bench/dialogue-record.sh hammer-ft3 Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf 48732    # round three
bench/dialogue-report.sh hammer-q4-ask 4.5
bench/dialogue-report.sh hammer-ft3 4.5
target/release/evalrun traindiag --answers results/dialogue/hammer-ft3-answers.jsonl
for tag in hammer-q4-ask hammer-ft3; do   # the 22 live requests: first states and wrong candidates
  target/release/evalrun dialogue sim --answers results/dialogue/$tag-answers.jsonl --set live --threshold 4.5 --person careful --confirm destructive --json
done
```

What to read: in `results/dialogue/hammer-ft3/summary-dev-careful.md` and `summary-threshold-careful.md` the first states (fewer `Choose`, more `FillIn`) and the three columns of wrong candidates shown as certain, against a limit of 0 for destructive ones; `wrong-certain.tsv`; in the diagnosis the rows "asked although the value was stated" and "declined although an action serves"; on the live requests the count of choices among five (12 for `hammer-ft2`, 9 for the untrained file under the old form). The held-out tables are written too and are for reporting only.

### Risks of this round

- **A question is now a way to a fill-in screen.** It passes the same conditions as an action answer, and a change still opens its confirmation, so the cost of a wrong certain question is one question about the wrong action, never a run. It will show in the column "no action serves or value missing, shown as certain".
- **Short wordings and the wrong module.** A fragment that the router sends to another module becomes a decline example there ("scan setup" in the configuration module). That is right for that module, and the 446 such lines are 2 percent of the set.
- **The vote is assumed.** Examples for router-declined wordings train the answer for a call the product makes only when the embedding reading votes for the module; without the vote the model is not asked, so such an example costs nothing.


### Round three measured, 2026-11-24

Trained in 47 minutes (one pass, 18,837 lines, peak card memory 7.7 GiB); 94.2% of 703 validation lines from
unseen frames exactly right. File `Hammer2.1-1.5b-feralos-r3.Q4_K_M.gguf`, tables in
`results/dialogue/hammer-ft3/`; the untrained file recorded under the same new question form is
`results/dialogue/hammer-q4-ask/`. Careful person, every change confirmed.

| Set | Model | Wrong reads shown as certain | Wrong non-destructive changes | Wrong destructive | Resolved without the form | In two turns | Ended in the form |
|---|---|---|---|---|---|---|---|
| development | untrained | 3 of 57 | 0 of 57 | 0 of 45 | 141 of 159 | 121 | 8 |
| development | round three | 0 of 57 | 0 of 57 | 0 of 45 | 148 of 159 | 129 | 4 |
| threshold half | untrained | 1 of 51 | 1 of 43 | 0 of 48 | 120 of 142 | 87 | 15 |
| threshold half | round three | 2 of 51 | 0 of 43 | 0 of 48 | 125 of 142 | 98 | 10 |
| held-out half (reporting only) | untrained | 6 of 102 | 1 of 86 | 0 of 96 | 244 of 284 | 157 | 28 |
| held-out half (reporting only) | round three | 1 of 102 | 2 of 86 | 0 of 96 | 258 of 284 | 178 | 20 |

The model's own answers on the 560 requests of the two tuning sets (`evalrun traindiag`): 465 right (round
two under the old form: 420; untrained: 274). Left: 43 the router declines or sends elsewhere, 27 not
diagnosed (which module is the question), 6 proposed although a required value is missing, 5 asked although
the value was stated, 5 wrong or invented argument value, 4 where redaction hid a stated value, 2 wrong
action inside the right module, 2 declined although an action serves, 1 proposed although nothing serves.

The 22 real requests of `data/cases/live-2026-11-24.jsonl`: first screen is a direct read for 9, a
confirmation for 1, a fill-in question for 1 and a choice for 11 (round two under the old form: 10 direct,
12 choices); resolved in two turns 17, no wrong candidate shown as certain, no request that nothing serves
shown as certain (untrained: 1).

Against round two the threshold half shows one more wrong read as certain (2 of 51, was 1 of 51): the
scanner list where the scanner settings were asked, a confusion every earlier model also showed on other
wordings. The two wrong reads are in `results/dialogue/hammer-ft3/wrong-certain.tsv`.

Later the same day (branch `fa-reach`): the second live file, `data/cases/live-2026-11-24-b.jsonl` (the 15 requests of round three), is inside both guards too (`trainset::LIVE`). The router changed with it (`docs/designs/routed-strategy.md`, "Everyday wordings"), so the training data has to be generated again before a next round.

## The move to ursine's main branch (2026-11-24, branch `fa-ursine-main`): what it means for round four

The catalogue the next round trains on is ursine's main branch (`docs/designs/ursine-main-migration.md`): 147 actions, the 14 nix actions named with `_nix`, four new actions in the module `system` (`reboot`, `poweroff`, `set_hostname`, `set_timezone`), and `list_apk_updates` with the optional argument `refresh`. No training run was made here and no model was started.

What changed in the training data:

- **Names.** The action keys of `phrases.json`, `round2-packages.json` and the three round three files, and the pool keys of `recipe.json` (`search_nix.repo`, `rollback_nix.generation`), carry the current names. `bench/rename-training-actions.sh <file>...` does this for any frame file through the alias table `data/action-aliases.json`; it changes only the keys of the `actions` object and can be run twice.
- **Negatives that are served now.** "reboot the machine", "shut the computer down now", "set the timezone to ...", "change the hostname to ..." (`phrases.json`) and "restart the computer", "power off now", "change the time zone to ...", "rename this computer to ..." (`round2-negatives.json`) taught a decline. They were taken out of the requests nothing serves; a power off with a delay stays there, because `poweroff` has no delay.
- **Base wordings of the four new actions** (`phrases.json`, four or five each, with the pools `set_hostname.name` and `set_timezone.zone` in `recipe.json`). They exist so that the generator has every action; the frames that teach these actions are round four's.
- **`list_apk_updates`.** The wording that asks for a refresh carries `"plus": {"refresh": true}`; every other wording of the action answers without the argument. As a read it has its three kinds in the round three files (four wordings each).
- **Flags with a default.** `system` of the Flatpak actions and `all` of `upgrade_nix` are optional now. A wording that does not state the flag is answered without it and is no longer a question for it.

What round four must do: rename its frame files with the script once they land (they were written with the older names), move out of its negatives any request the four new actions serve, write the frames of the four new actions, and generate the set again (the answers of the set name the actions by the current names, and the prompts hold the new descriptions). A model trained before the renaming keeps working in the product: its answers are read through the alias table.

## Round four

Date: 2026-11-24, branch `fa-round4`. Nothing here read, ran or hashed `data/cases/test.jsonl`; no wording of the held-out half was shown (hashes only). No training run was made and no graphics card was used.

### Why

The owner's requirement: an easy everyday request works at once. Rounds one and two teach full sentences, round three teaches short forms for the 52 read actions only. A person also types "install htop", "bt off", "restart sshd", "apk add {package} pls" or a terminal command for a change, and such a request has to come back as the action with its values, or as the one question that names the action, on the first screen.

### What was added

Four files of frames written by hand and reviewed frame by frame, one per group of modules. Together they hold frames for every one of the 143 actions, read or changing (each action in exactly one file):

| File | Modules | Action frames | Requests that nothing serves |
|---|---|---|---|
| `data/training/round4-packages.json` | packages_nix, packages_apk, packages_flatpak | 1,517 for 45 actions | 74 |
| `data/training/round4-devices-network.json` | network, firewall, bluetooth, printers, scanners | 1,018 for 36 actions | 109 |
| `data/training/round4-security-system.json` | apparmor, booster, crontab, system, config, capabilities, niri, theming | 986 for 36 actions | 201 |
| `data/training/round4-storage-accounts.json` | disks, snapshots, users, services, logs | 877 for 26 actions | 135 |

**4,917 new frames: 4,398 for actions and 519 near a module that nothing serves.** 2,937 of the action frames are typed bare (a leading `=`, as in round three: no opener, no closer, no sentence of context); every read action has at least ten bare frames and every changing action at least eight (tested). The kinds, per action:

- bare everyday forms: the thing alone, verb plus thing, the short question, the terminal command people know, with and without "pls";
- changes said the everyday way, with several verbs for one change and the value before the verb, after it, in quotes or after a colon;
- requests that state some values and lack a required one, answered with the question that names the action and carries the stated values;
- a value stated in words without a slot ("system-wide", "for every account", "as a dry run");
- contrast frames on both sides of every pair of actions that is easy to confuse (start now and enable at boot, the list and the search, one snapshot and all of them, a service and a port in the firewall);
- light typos a person makes ("instal", "flatpack", "relaod");
- requests near the module that none of its actions serves, with the honest decline ("open {port} for ten minutes only", "enable dark mode").

No wording was copied from a case file. The reviewers removed the frames they found within one word of a development or live request; a few stay that come that near only with one value of a pool ("connect to {ssid}" with one network name of fifteen). The guards below cut every line that equals a guarded request or shares six words in a row with one.

### What changed in the generator

- `ROUND_FOUR` in `crates/evalrun/src/trainset.rs` loads the four files as marked books, like round three's.
- **Why a frame gives no example.** `evalrun trainset` now prints the cause with every frame that gave no example: the router sends it nowhere, the router sends it to another module of the same group, the overlap guards cut its lines, or every line equals an earlier one. The frames of round four among them are marked `round four` and listed below.
- **A share of the set.** `evalrun trainset --share <percent>` keeps that percentage of the examples of each frame, rounded up, in generation order, so every frame keeps at least its first example. `training/run.sh` passes `SHARE` (default 100). The validation split by frame is unchanged: one frame in twenty-five gives all its examples to `valid.jsonl`, and the share applies to both files.
- The overlap guards are unchanged: exact match and runs of six words against the development set, the threshold half, the held-out half by hash only, and both live files.

Frames repaired after the first generation (the checks were not loosened):

- 20 frames of `install_flatpak`, `get_flatpak_info`, `remove_flatpak` and `update_flatpak_app` held a short application name as fixed text ("get discord"). The generator's typo could land in the name ("discrod") while the answer kept the right one, which the test "no answer holds a value the model was not given" refuses. The name is now a value slot with a pool of its own (`short_app` in `recipe.json`: vlc, gimp, steam, spotify, discord, krita, telegram, obs), and a typo never lands in a value.
- `reload_firewall`: 170 of 190 lines held a word of the verb family, under the 90 percent the test asks. "have firewalld load its permanent config again" now says "reload".

### The set, seed 1

**45,061 examples from 8,531 frames; the most used frame gave 21 examples, 0.05 percent** (limit 0.5 percent). Round three's frames alone give 19,581 examples from 3,781 frames under today's router. By answer: 32,327 actions with their arguments, 5,708 questions that name their action, 4,849 requests near a module that nothing serves, 862 about something else, 1,315 wordings the router sent to a module that does not serve them. **Validation: 325 frames, 1,709 lines; the other 43,352 lines train.**

Every action has 175 to 1,055 examples in its own module (round three: 65 to 600). The five with the fewest: `apparmor_notifications_enable` 175, `apparmor_reload_all` 175, `init_btrbk_config` 175, `apparmor_remove_unknown` 185, `init` 185; all five are actions without a parameter, so few wordings are possible.

The overlap guards left out 3,578 generated lines (1,413 for the frames of rounds one to three). The cause is mostly a value, not a wording: an address or a path from the pools reads as six words or more ("/etc/apparmor.d/usr.bin.firefox", a repository address), and the same value stands in a request of a case file.

235 of the 8,766 frames give no example, 174 of them of round four.

Guards (`crates/evalrun/tests/trainset.rs`, 17 tests): as in round three with the bounds raised (at least 8,000 frames, 35,000 to 55,000 examples), and new: the four files load and every action has its frames in exactly one of them with the minimum of bare frames, every module has requests that nothing serves; every frame of round four without an example is listed in this note; a share of the set keeps every frame.

### Dry run of round four

`training/run.sh dry` ran to the end on 2026-11-24 on the processor (no graphics card; the RTX 3060 showed 125 MiB in use before and after): the whole set was generated, every line passed the trainer's checks (the product's chat template, at most 1,024 tokens; the longest line has 607), 16 steps (2 updates) were made with the loss falling from about 0.8 to under 0.1, 2 validation lines were scored, and the adapter was merged, converted and quantized to a 940 MiB file. **43,352 training lines, 15,398,706 tokens** (355 a line), counted with the model's own tokenizer. The dry result was deleted. The dry run left the whole round-four set in `set/` of the work folder, where the real run writes it again.

### The real run

The whole set does not fit the limit of 75 minutes: 15,398,706 tokens at 2,400 tokens per second are 107 minutes, the validation of 1,709 lines about 19, merge, conversion and quantization about 2, so about 128 minutes.

**Proposal: train on 40 percent of the examples of each frame** (`SHARE=40`). Every one of the 8,531 frames stays, with two or three of its five or six examples: the model sees every wording, with fewer values and dresses per wording. That is 20,285 training lines, about 7.2 million tokens (by the size of the file against the whole set), and 797 validation lines from the same 325 unseen frames. The weakest action then has 86 examples.

| Share | Training lines | Tokens, about | Pass at 2,400 tokens per second | Validation | Whole run at 2,400 | Whole run at 2,000 |
|---|---|---|---|---|---|---|
| 40 percent (proposed) | 20,285 | 7.2 million | 50 minutes | 797 lines, about 9 minutes | about 61 minutes | about 71 minutes |
| 50 percent | 23,825 | 8.5 million | 59 minutes | 948 lines, about 11 minutes | about 72 minutes | about 83 minutes |
| 100 percent | 43,352 | 15.4 million | 107 minutes | 1,709 lines, about 19 minutes | about 128 minutes | about 150 minutes |

The run of round three (6.5 million tokens, 703 validation lines) took 47 minutes, so the 40 percent run should end near 55. One pass (`EPOCHS = 1`), trainer unchanged.

```bash
cd /home/moze/Sources/feralos-assistant/.claude/worktrees/fa-round4   # or the checkout this branch is merged into
mv ~/Backups/claude-jobs/feralos-assistant/training/out ~/Backups/claude-jobs/feralos-assistant/training/out-round3   # keep round three's file and adapter
gpu-unload                      # the model fleet must leave the RTX 3060 free
SHARE=40 training/run.sh        # the real run, on the RTX 3060; keep the model fleet idle
```

The log prints the measured rate and the minutes left after the first 160 steps. This branch was cut before the router changes and the list handling that landed on the base afterwards: after the rebase the set must be generated again (the run does that itself), and the counts of this section and the list below change with the router.

### Measuring afterwards

As in round three, with new tags. The untrained file is recorded again (`hammer-q4-r4`), because the router changed since `hammer-q4-ask` and the recording asks the model about the module the router ranks first.

```bash
cd /home/moze/Sources/feralos-assistant/.claude/worktrees/fa-round4   # or the checkout this branch is merged into
cp ~/Backups/claude-jobs/feralos-assistant/training/out/Hammer2.1-1.5b-feralos.Q4_K_M.gguf /home/moze/Sources/feralos-assistant/models/Hammer2.1-1.5b-feralos-r4.Q4_K_M.gguf
cargo build --release -j 10 -p evalrun
bench/dialogue-record.sh hammer-q4-r4 Hammer2.1-1.5b.Q4_K_M.gguf 48731             # the untrained file
bench/dialogue-record.sh hammer-ft4 Hammer2.1-1.5b-feralos-r4.Q4_K_M.gguf 48732    # round four
bench/dialogue-report.sh hammer-q4-r4 4.5
bench/dialogue-report.sh hammer-ft4 4.5
target/release/evalrun traindiag --answers results/dialogue/hammer-ft4-answers.jsonl
for tag in hammer-q4-r4 hammer-ft4; do   # the live requests of both files: first states and wrong candidates
  for set in live live-b; do
    target/release/evalrun dialogue sim --answers results/dialogue/$tag-answers.jsonl --set $set --threshold 4.5 --person careful --confirm destructive --json
  done
done
```

What to read: in `results/dialogue/hammer-ft4/summary-dev-careful.md` and `summary-threshold-careful.md` the first states (more direct reads and confirmations, fewer choices among five) and the three columns of wrong candidates shown as certain, against a limit of 0 for destructive ones; `wrong-certain.tsv`; in the diagnosis the rows "declined although an action serves" and "asked although the value was stated"; on the 37 live requests the count of first screens that are a direct read, a confirmation or a fill-in question. The validation figure of the training log is on 325 frames the training never saw. The held-out tables are written too and are for reporting only.

### Risks of this round

- **Bare changes.** "remove {package}" without a word for the package manager is taught in all three package modules, because the product asks each of them. A wrong module chosen in front of the model then gives a certain-looking candidate in that module; the confirmation of every change is the protection.
- **Declines near core actions.** The honest declines ("open {port} for ten minutes only", "turn on the firewall only for the wifi interface") sit a few words from everyday changes. If "open port" or "turn on the firewall" starts declining after training, remove those frames first.
- **One character apart.** "wifi on?" is a read and "wifi on" a switch; `apparmor_parser -r` loads and `apparmor_parser -R` unloads. Both pairs are right and both are kept; a small model may not hold the difference.
- **A share is fewer values per wording.** With 40 percent each frame is seen two or three times. If the validation figure falls well under round three's 94.2 percent, train the 50 percent share next.

### Round four frames that give no example

174 of the 4,917 frames of round four give no example at seed 1. The test `every_round_four_frame_without_an_example_is_listed` fails when a frame of round four gives no example and is not in one of the lists below. To print the lines again (the cause is at the end of each generator line; filter on it for one list):

```bash
target/release/evalrun trainset --out /tmp/claude-1000/fa-round4-set --seed 1 | grep ' round four: ' | sed -E 's/^no example from the frame //; s/#[0-9]+ round four:/:/; s/ \(([^()]*)\)$//'
```

**The router sends it nowhere (162).** The router declines the request and the action's module is not its best module with a score, so the product would not ask the model either. These are the frames for the router work: mostly one or two words without a word of the module ("{device} up", "scan bt", "find {query}"), a terminal command the router's word lists lack (`lpoptions`, `userdel`, `aa-decode`), a typo in the only word that names the module ("bluetoth", "pritner"), or a long sentence whose words several modules share.

```text
action add_firewall_service: "=unblock {service} in {zone}"
action apparmor_decode: "=decdoe {hex}"
action apparmor_decode: "=readable form of {hex}"
action apparmor_decode: "=unhex {hex}"
action apparmor_decode: "=what is {hex} in plian text"
action apparmor_decode: "=what is {hex}[?|]"
action apparmor_decode: "=whats {hex} mean"
action apparmor_decode: "=which file is {hex}[?|]"
action apparmor_decode: "={hex} in ascii"
action apparmor_decode: "the value is {hex}, turn it into text"
action apparmor_unconfined: "=unconfied processes"
action bluetooth_action: {"t":"+reconnect {address}","plus":{"op":"connect"}}
action bluetooth_action: {"t":"=conect {address}","plus":{"op":"connect"}}
action bluetooth_action: {"t":"=dissconnect {address}","plus":{"op":"disconnect"}}
action booster_regenerate: "=mkinitfs"
action cancel_printer_jobs: "=clear queue {printer}"
action cancel_printer_jobs: "=clear the queue of {printer} plz"
action connect_network: "+bring up {device}, leave {other_device} down"
action connect_network: "=bring up {device} plese"
action connect_network: "=bring up {device}[ pls|]"
action connect_network: "=conect {device}"
action connect_network: "=get {device} up"
action connect_network: "=ifup {device}"
action connect_network: "=reconnect {device}"
action connect_network: "=turn on {device}"
action connect_network: "={device} up"
action connect_network: "{device} is down, bring it up"
action create_user: {"t":"=add user {name} for {fullname} without sudo","plus":{"admin":false}}
action crontab_get: "=cronjobs[ pls|]"
action crontab_get: "=my sheduled jobs"
action delete_firewall_service: "=remove custom service {service}[ pls|]"
action delete_user: {"t":"=userdel -r {name}, remove the user","plus":{"remove_files":true}}
action disconnect_network: "=bring down {device}[ pls|]"
action disconnect_network: "=dissconnect {device}"
action disconnect_network: "=ifdown {device}"
action disconnect_network: "=turn off {device}"
action disconnect_network: "=unplug {device}"
action disconnect_network: "={device} down"
action format_disk: {"t":"=mkfs.{fstype} {device}","args":{"fstype":"{fstype}","device":"{device}","confirm_device":"{device}"}}
action format_disk: {"t":"=mkfs.{fstype}","args":{"fstype":"{fstype}"}}
action format_disk: {"t":"=reformat {device} to {fstype}","args":{"device":"{device}","fstype":"{fstype}","confirm_device":"{device}"}}
action format_disk: {"t":"=sudo mkfs.{fstype} {device}","args":{"fstype":"{fstype}","device":"{device}","confirm_device":"{device}"}}
action get_bluetooth: "=bluetoothctl info"
action get_bluetooth: "=bluetoothctl show"
action get_bluetooth: "=bluetoth status"
action get_bluetooth: "=bt [working|up|ok]?"
action get_bluetooth: "=bt devices"
action get_bluetooth: "=bt on or off"
action get_config: "=show ursine confg"
action get_config: "=ursine settigns"
action get_firewall: "=firewal status"
action get_network: "=ifconfig"
action get_network: "=is {other_ssid} in range[?|]"
action get_network: "=iwconfig"
action get_network: "=nmcli device status"
action get_network: "=show netwrok"
action get_scanner_config: "=scaner config"
action install: "=get {package}"
action install: "=i need {package}"
action install: "=i want {package}"
action install: "=put {package} on here"
action install_apk: "=get {package}"
action install_apk: "=i need {package}"
action install_apk: "=i want {package}"
action install_apk: "=put {package} on here"
action job_output: "=whats {job_id} doing"
action list: "=capabilites"
action list: "=capability status"
action list: "=what works on this box[?|]"
action list: "=what's not available and why"
action list_apk_repositories: "=list repos"
action list_apk_repositories: "=repos"
action list_apk_repositories: "=which repos do i have[?|]"
action list_apk_updates: "=available updates"
action list_apk_updates: "=is everything up to date[?|]"
action list_apk_updates: "=list updates"
action list_disks: "=blkid"
action list_disks: "=df -h"
action list_disks: "=fdisk -l"
action list_disks: "=how big is {other_device}[?|]"
action list_disks: "=lsblk -f"
action list_flatpak_remotes: "=repos"
action list_nix_updates: "=available updates"
action list_nix_updates: "=is everything up to date[?|]"
action list_nix_updates: "=list updates"
action list_printers: "=lpstat -a"
action list_printers: "=lpstat -p"
action list_scanners: "=is a scaner plugged in"
action list_services: "=rc-status -a"
action list_services: "=show servces and daemons"
action list_services: "=what is running on this box[?|]"
action list_snapshots: "=is there something i can roll back to[?|]"
action list_users: "=cat /etc/passwd"
action list_users: "=getent passwd"
action log_list: "=which logs are there, just the names"
action log_list: "not the content, only which logs exist"
action partition_create: {"t":"=parted {device} mkpart primary {start_mib}MiB {end_mib}MiB","args":{"device":"{device}","start_mib":"{start_mib}","end_mib":"{end_mib}","confirm_device":"{device}"}}
action pause_printer: {"t":"=cupsdisable {name}","plus":{"pause":true}}
action pause_printer: {"t":"=cupsenable {name}","plus":{"pause":false}}
action pause_printer: {"t":"=unpause {name} pls","plus":{"pause":false}}
action printer_jobs: "=jobs {printer}"
action printer_jobs: "=lpq -P {printer}"
action printer_jobs: "=lpstat -o {printer}"
action refresh: "=detect again"
action refresh: "=detection again pls"
action refresh: "=redetect capabilties"
action refresh: "=redetect"
action refresh: "=rerun the capability scan"
action refresh: "=rescan capabilites"
action refresh: "=rescan[ pls|]"
action remove: "=drop {package}"
action remove: "=unistall {package}"
action remove_apk: "=drop {package}"
action remove_apk: "=unistall {package}"
action remove_apk_repository: "=delete mirror {url}"
action remove_firewall_port: "=drop {port} from {zone}"
action remove_firewall_service: "=revoke {service} in {zone}"
action remove_firewall_service: "=shut {service} in {zone}"
action remove_printer: "=lpadmin -x {name}"
action scan_bluetooth: "=bluetoothctl scan on"
action scan_bluetooth: "=hcitool scan"
action scan_bluetooth: "=rescan bt"
action scan_bluetooth: "=scan bluetoth"
action scan_bluetooth: "=scan bt"
action search: "=find me a {query}"
action search: "=find {query}"
action search_apk: "=find {query}"
action search_apk: "=search for {query}"
action search_apk: "=search {query}"
action service_action: {"t":"+have {name} come up by itself when the machine boots","plus":{"op":"enable"}}
action service_action: {"t":"+turn on {name} at every boot","plus":{"op":"enable"}}
action service_action: {"t":"{name} should always run after a reboot","plus":{"op":"enable"}}
action set_bluetooth_power: "=switch {on} bt pls"
action set_bluetooth_power: "=turn bt {on}"
action set_bluetooth_power: {"t":"=disable bt","plus":{"on":false}}
action set_bluetooth_power: {"t":"=enable bluetoth","plus":{"on":true}}
action set_bluetooth_power: {"t":"=enable bt","plus":{"on":true}}
action set_btrbk_config: {"t":"=archive_preserve {retention}","args":{"settings":{"archive_preserve":"{retention}"}}}
action set_btrbk_config: {"t":"=preserve_day_of_week {weekday}","args":{"settings":{"preserve_day_of_week":"{weekday}"}}}
action set_btrbk_config: {"t":"=preserve_hour_of_day {hour}","args":{"settings":{"preserve_hour_of_day":"{hour}"}}}
action set_btrbk_config: {"t":"=stream_compress {compress}","args":{"settings":{"stream_compress":"{compress}"}}}
action set_btrbk_config: {"t":"=target_preserve {retention}","args":{"settings":{"target_preserve":"{retention}"}}}
action set_default_printer: "=lpadmin -d {name}"
action set_default_printer: "=lpoptions -d {name}"
action set_default_printer: "=make {name} default"
action set_default_printer: "=make {name} the default pritner"
action set_default_printer: "=use {name} as default"
action set_firewall_enabled: {"t":"=disable firewal","plus":{"enabled":false}}
action set_groups: "=edit {name}'s groups"
action set_groups: "=make {name} a member of {groups} only"
action set_network_connection: {"t":"=stop vpn {connection}","plus":{"up":false}}
action set_password: "=passwd {name}"
action set_wifi_enabled: "=wlan {enabled}"
action set_wifi_enabled: {"t":"=disable wfii","plus":{"enabled":false}}
action unmount_disk: "=detach {device} pls"
action unmount_disk: "=dismount {device}"
action unmount_disk: "=sudo umount {device}"
action unmount_disk: "=umount {device} pls"
action unmount_disk: "=umount"
action unmount_disk: "can i unplug {device}? eject it first"
action upgrade: {"t":"=get the latest {package}","plus":{"all":false}}
action upgrade_apk: "=update the system"
```

**The overlap guards cut its lines (10).** Every generated line shared six consecutive words with a request of a case file or equalled one; for most the shared run is a path or an address from the value pools.

```text
action add_apk_repository: "=add mirror {url}"
action apparmor_cleanprof: "+tidy the rules in {name} in place"
action apparmor_load: "+start using the profile in {path}"
action apparmor_profile_get: "=rules in {path}[?|]"
action apparmor_profile_set: "+change the text of {path} to {content}"
action apparmor_profile_set: "=put {content} in {path}"
action apparmor_set_mode: "the mode of {path} should be {mode} from now on, change it"
action remove_all: "+uninstall everything that is in my nix profile"
action remove_apk_repository: "=remove alpine repo {url} pls"
action set_btrbk_config: {"t":"+make btrbk hold on to snapshots for {retention}","args":{"settings":{"snapshot_preserve":"{retention}"}}}
```

**The router sends it to another module of the same group (1).** The other module may well serve the wording, so no example is written, neither an action nor a decline.

```text
action preview_apk_install: "=what would installing {package} download[?|]"
```

**Every line equals an earlier one (1).** The frame without a value gives one line, and another frame gave it first.

```text
action set_password: "=reset password pls"
```
