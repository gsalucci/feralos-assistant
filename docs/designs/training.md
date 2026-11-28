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

`CPUS=10 training/run.sh dry` ran to the end on 2026-11-24 on the processor, after the move (no graphics card; the RTX 3060 showed 125 MiB in use before and after): the whole set was generated, every line passed the trainer's checks (the product's chat template, at most 1,024 tokens; the longest line has 622), 16 steps (2 updates) were made, 2 validation lines were scored, and the adapter was merged, converted and quantized to a 940 MiB file. **44,403 training lines, 16,056,294 tokens** (362 a line), counted with the model's own tokenizer. The dry result was deleted. The dry run left the whole round-four set in `set/` of the work folder, where the real run writes it again. `CPUS` is new in `training/run.sh` (default 12): the build jobs and the cores of the dry run.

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

What to read: in `results/dialogue/hammer-ft3/summary-dev-careful.md` and `summary-threshold-careful.md` the first states (fewer `Choose`, more `FillIn`) and the three columns of wrong candidates shown as certain, against a limit of 0 for destructive ones; `wrong-certain.tsv`; in the diagnosis the rows "asked although the value was stated" and "declined although an action serves"; on the live requests the count of choices among five (12 for `hammer-ft2`, 9 for the untrained file under the old form). The held-out tables are written too and are for reporting only. Afterwards the replay tests move to the new tags and their counts of requests without a recorded answer go back to 0 (`crates/evalrun/tests/direct_answers_replay.rs`), and the three reads the easy file lacks get their wordings (`docs/designs/ursine-main-migration.md`, section 9, item 6).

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

Date: 2026-11-24, branch `fa-round4`. Nothing here read or hashed `data/cases/test.jsonl`; no wording of the held-out half was shown (hashes only). No training run was made and no graphics card was used. The branch was then put on the move to ursine's main branch and on the base of the same day (result pages, easy requests): the figures of this section are the ones after that, and "After the move to ursine's main branch" below says what changed in the frames.

### Why

The owner's requirement: an easy everyday request works at once. Rounds one and two teach full sentences, round three teaches short forms for the 52 read actions only. A person also types "install htop", "bt off", "restart sshd", "apk add {package} pls" or a terminal command for a change, and such a request has to come back as the action with its values, or as the one question that names the action, on the first screen.

### What was added

Four files of frames written by hand and reviewed frame by frame, one per group of modules. Together they hold frames for every one of the 147 actions, read or changing (each action in exactly one file):

| File | Modules | Action frames | Requests that nothing serves |
|---|---|---|---|
| `data/training/round4-packages.json` | packages_nix, packages_apk, packages_flatpak | 1,533 for 45 actions | 74 |
| `data/training/round4-devices-network.json` | network, firewall, bluetooth, printers, scanners | 1,027 for 36 actions | 108 |
| `data/training/round4-security-system.json` | apparmor, booster, crontab, system, config, capabilities, niri, theming | 1,130 for 40 actions | 206 |
| `data/training/round4-storage-accounts.json` | disks, snapshots, users, services, logs | 882 for 26 actions | 131 |

**5,091 new frames: 4,572 for actions and 519 near a module that nothing serves.** 3,042 of the action frames are typed bare (a leading `=`, as in round three: no opener, no closer, no sentence of context); every read action has at least ten bare frames and every changing action at least eight (tested). The kinds, per action:

- bare everyday forms: the thing alone, verb plus thing, the short question, the terminal command people know, with and without "pls";
- changes said the everyday way, with several verbs for one change and the value before the verb, after it, in quotes or after a colon;
- requests that state some values and lack a required one, answered with the question that names the action and carries the stated values;
- a value stated in words without a slot ("system-wide", "for every account", "as a dry run");
- contrast frames on both sides of every pair of actions that is easy to confuse (start now and enable at boot, the list and the search, one snapshot and all of them, a service and a port in the firewall);
- light typos a person makes ("instal", "flatpack", "relaod");
- requests near the module that none of its actions serves, with the honest decline ("open {port} for ten minutes only", "enable dark mode").

No wording was copied from a case file. The reviewers removed the frames they found within one word of a development or live request; a few stay that come that near only with one value of a pool ("connect to {ssid}" with one network name of fifteen). The guards below cut every line that equals a guarded request or shares six words in a row with one.

### After the move to ursine's main branch

The four files were written on the catalogue of ursine v0.49.0. On the new one (`docs/designs/ursine-main-migration.md`):

**Renamed.** `bench/rename-training-actions.sh data/training/round4-*.json` renamed the 14 nix action keys of `round4-packages.json` (`search` to `search_nix` and so on); the other three files hold no nix action.

**Removed from the requests nothing serves, because an action serves them now** (11): "reboot", "reboot the computer", "shut the pc down", "rename this computer to workbox" and "change the system clock to utc" (system); "reboot into the new initramfs" (booster); "reboot the laptop now", "restart the whole machine, not a service", "shut down the pc" and "shutdown now" (services); "rename this computer on the network to ..." (network). Three of them came back as frames of their action. What stays unserved next to the new actions was added to the system module (11): a shutdown or restart with a delay or at a time, cancelling one, sleep, setting the clock itself, listing the time zones, showing the host name, automatic time zone detection.

**Written, the four new actions** (`round4-security-system.json`, 144 frames): `reboot` 33 (19 bare), `poweroff` 33 (21 bare), `set_hostname` 40 (25 bare), `set_timezone` 38 (25 bare). Each has the everyday bare forms and the terminal commands (`sudo reboot`, `shutdown -h now`, `hostnamectl set-hostname`, `timedatectl set-timezone`, `setup-timezone -z`), the same change with several verbs, the value before the verb, after it, in quotes and after a colon, the request without its value (answered with the question for the name or the zone), light typos, and contrast frames: restart against power off against restarting a service, the time zone against the firewall zone, the host name against a user name. The other side of each contrast got frames too: `service_action` (3), `set_default_firewall_zone` (2), `create_user` (2). The pools `set_hostname.name` and `set_timezone.zone` of `recipe.json` grew from 6 to 14 values each. Nine in ten lines of `reboot` and `poweroff` hold a word of the verb family, as the test of destructive actions asks; their typos are therefore in the other words.

**Written, the update list with a refresh** (`list_apk_updates`, 19 frames): 17 that ask to refresh or to check again ("refresh and list apk updates", "check again for apk updates", `apk update && apk list -u`) carry `"plus": {"refresh": true}`, and 2 that say not to refresh carry `false`. The 34 frames that only ask for the updates answer without the argument. In the set: 102 lines with `refresh` true, 13 with false, 290 without.

**The reviewers' open concerns:**

- *The same upgrade wording with two answers.* "nix upgrade", "nix profile upgrade", "upgrade with nix" and "run an upgrade in nix" had no value and were written as the question for `all`, next to "update nix" and "upgrade nix packages" with `all` true. Since `all` is optional the generator answered them with a call that names neither a package nor all, which ursine refuses. The four frames now carry `all` true, and so does "do a nix upgrade" of round two. Deleted: "system update" and "system upgrade" of `upgrade_apk` (one letter from the read "system updates"), and the typo "flatpak udpate" of `update_flatpak` (one letter from the read "flatpak udpates"). Kept on purpose: the real commands `apk upgrade` and `flatpak update` (also with `--user` and `--system`) next to the plurals "apk updates" and "flatpak updates" (also with `--user` and `--system`, round three), which list. The rule is the same in every file: the singular command changes, the plural noun lists, and the generator's typo cannot turn one into the other (it never drops the last letter of a word). A search over all frame files for two wordings of one module within one letter of each other and with different answers finds, besides these pairs and the two of "One character apart" below, only the same rule for snapshots ("snapshots" lists, "snapshot pls" creates) and real commands whose flag or name differs by one letter (`nix-env -q` and `-u`, `apk list -I` and `-u`, `apk add -s` and `-u`, `mount` and `umount`, `lpstat -o` and `-p`, `lpadmin -x` and `-d`, `crontab -l`, `-e` and `-r`, `apparmor_parser -r`, `-R` and `-Q`, `flatpak ls` and `flatpak ps`); each is answered as the command does.
- *A port without its protocol.* No frame had a bare port number, so the model never saw "open port 8080". Seven frames were added to `add_firewall_port` and `remove_firewall_port` with a number and no protocol; the answer is the question for the port with the stated zone ("firewall: open 9090 in work"), or first the question for the zone when none is stated ("open port 25565"), never an invented protocol. The product's question for the port then offers the number with `tcp` and `udp` (`ground::suggestions`), so the person does not type it again.
- *Declines that contradict ursine.* The 519 requests nothing serves were read against the new tool list; the 11 above were the ones an action serves.

One frame of `booster_config_set` held the value "false" as plain text, where the generator's typo can land ("strip fase"); it now reads "strip=false".

### What changed in the generator

- `ROUND_FOUR` in `crates/evalrun/src/trainset.rs` loads the four files as marked books, like round three's.
- **Why a frame gives no example.** `evalrun trainset` now prints the cause with every frame that gave no example: the router sends it nowhere, the router sends it to another module of the same group, the overlap guards cut its lines, or every line equals an earlier one. The frames of round four among them are marked `round four` and listed below.
- **A share of the set.** `evalrun trainset --share <percent>` keeps that percentage of the examples of each frame, rounded up, in generation order, so every frame keeps at least its first example. `training/run.sh` passes `SHARE` (default 100). The validation split by frame is unchanged: one frame in twenty-five gives all its examples to `valid.jsonl`, and the share applies to both files.
- The overlap guards are unchanged: exact match and runs of six words against the development set, the threshold half, the held-out half by hash only, and both live files.

Frames repaired after the first generation (the checks were not loosened):

- 20 frames of `install_flatpak`, `get_flatpak_info`, `remove_flatpak` and `update_flatpak_app` held a short application name as fixed text ("get discord"). The generator's typo could land in the name ("discrod") while the answer kept the right one, which the test "no answer holds a value the model was not given" refuses. The name is now a value slot with a pool of its own (`short_app` in `recipe.json`: vlc, gimp, steam, spotify, discord, krita, telegram, obs), and a typo never lands in a value.
- `reload_firewall`: 170 of 190 lines held a word of the verb family, under the 90 percent the test asks. "have firewalld load its permanent config again" now says "reload".

### The set, seed 1

**46,175 examples from 8,698 frames; the most used frame gave 24 examples, 0.05 percent** (limit 0.5 percent). By answer: 33,691 actions with their arguments, 5,369 questions that name their action, 4,831 requests near a module that nothing serves, 841 about something else, 1,443 wordings the router sent to a module that does not serve them. **Validation: 337 frames, 1,772 lines; the other 44,403 lines train.**

Every action has 175 to 1,055 examples in its own module (round three: 65 to 600). The five with the fewest: `apparmor_notifications_enable` 175, `apparmor_reload_all` 175, `init_btrbk_config` 175, `apparmor_remove_unknown` 185, `init` 185; all five are actions without a parameter, so few wordings are possible. The four new actions: `reboot` 185, `poweroff` 190, `set_hostname` 225 (52 of them the question for the name), `set_timezone` 215 (30 the question for the zone).

The overlap guards left out 4,245 generated lines. The cause is mostly a value, not a wording: an address or a path from the pools reads as six words or more ("/etc/apparmor.d/usr.bin.firefox", a repository address), and the same value stands in a request of a case file. The easy acceptance file of the base is inside both guards too.

267 of the 8,965 frames give no example, 201 of them of round four.

Guards (`crates/evalrun/tests/trainset.rs`, 17 tests): as in round three with the bounds raised (at least 8,000 frames, 35,000 to 55,000 examples), and new: the four files load and every action has its frames in exactly one of them with the minimum of bare frames, every module has requests that nothing serves; every frame of round four without an example is listed in this note; a share of the set keeps every frame.

### Dry run of round four

`SHARE=40 CPUS=10 training/run.sh dry` ran to the end on 2026-11-24, after the move to ursine's main branch and the frames of the four new actions, on the processor (no graphics card; the RTX 3060 showed 125 MiB in use before and after): the set of the proposed share was generated, every line passed the trainer's checks (the product's chat template, at most 1,024 tokens; the longest line has 622), 16 steps (2 updates) were made (the loss of single lines between 0.04 and 1.7, as expected of 16 lines), 2 validation lines were scored (both exactly right), and the adapter was merged, converted and quantized to a 940 MiB file. **20,751 training lines, 7,511,326 tokens** (362 a line), counted with the model's own tokenizer, and 845 validation lines. The dry result was deleted. The dry run left the 40 percent set in `set/` of the work folder, where the real run writes it again.

### The real run

The whole set does not fit a run of about an hour: about 16.1 million tokens (the measured 7,511,326 of the 40 percent set, scaled by the size of the files) at 2,400 tokens per second are 112 minutes, the validation of 1,772 lines about 20, merge, conversion and quantization about 2, so about 133 minutes.

**Proposal: train on 40 percent of the examples of each frame** (`SHARE=40`), for a run of about 64 minutes. Every one of the 8,698 frames stays, with two or three of its five or six examples: the model sees every wording, with fewer values and dresses per wording. That is 20,751 training lines, 7,511,326 tokens (measured by the dry run), and 845 validation lines from the same 337 unseen frames. The weakest action then has 83 examples.

| Share | Training lines | Tokens, about | Pass at 2,400 tokens per second | Validation | Whole run at 2,400 | Whole run at 2,000 |
|---|---|---|---|---|---|---|
| 40 percent (proposed) | 20,751 | 7.5 million (measured) | 52 minutes | 845 lines, about 9 minutes | about 64 minutes | about 74 minutes |
| 50 percent (45 percent gives 24,298 lines: nearly the same) | 24,389 | 8.8 million | 61 minutes | 972 lines, about 11 minutes | about 74 minutes | about 86 minutes |
| 100 percent | 44,403 | 16.1 million | 112 minutes | 1,772 lines, about 20 minutes | about 133 minutes | about 156 minutes |

The share moves in steps, because it is rounded up per frame: between 40 and 45 percent a frame of five examples goes from two to three. The run of round three (6.5 million tokens, 703 validation lines) took 47 minutes where this arithmetic gives 55, so the 40 percent run should end between 55 and 64 minutes. One pass (`EPOCHS = 1`), trainer unchanged.

```bash
cd /home/moze/Sources/feralos-assistant/.claude/worktrees/fa-round4   # or the checkout this branch is merged into
mv ~/Backups/claude-jobs/feralos-assistant/training/out ~/Backups/claude-jobs/feralos-assistant/training/out-round3   # keep round three's file and adapter
cargo build --release -j 10 -p evalrun
gpu-unload                      # the model fleet must leave the RTX 3060 free
SHARE=40 CPUS=10 training/run.sh        # the real run, on the RTX 3060; keep the model fleet idle
```

The log prints the measured rate and the minutes left after the first 160 steps. The run generates the set again by itself; the counts of this section and the list below were made on the base of 2026-11-24 with ursine's main branch and change with the router.

### Measuring afterwards

As in round three, with new tags. The untrained file is recorded again (`hammer-q4-r4`), because the router and the catalogue changed since `hammer-q4-ask` and the recording asks the model about the module the router ranks first. The embedding rankings are recorded again first, because the recorded ones do not hold the four new actions (`docs/designs/ursine-main-migration.md`, section 9). Both recordings need the RTX 3060 free.

```bash
cd /home/moze/Sources/feralos-assistant/.claude/worktrees/fa-round4   # or the checkout this branch is merged into
cp ~/Backups/claude-jobs/feralos-assistant/training/out/Hammer2.1-1.5b-feralos.Q4_K_M.gguf /home/moze/Sources/feralos-assistant/models/Hammer2.1-1.5b-feralos-r4.Q4_K_M.gguf
cargo build --release -j 10 -p evalrun
bench/dialogue-embed.sh 48733                                                       # the embedding rankings, on the new catalogue
bench/dialogue-record.sh hammer-q4-r4 Hammer2.1-1.5b.Q4_K_M.gguf 48731             # the untrained file
bench/dialogue-record.sh hammer-ft4 Hammer2.1-1.5b-feralos-r4.Q4_K_M.gguf 48732    # round four
bench/dialogue-report.sh hammer-q4-r4 4.5
bench/dialogue-report.sh hammer-ft4 4.5
target/release/evalrun traindiag --answers results/dialogue/hammer-ft4-answers.jsonl
for tag in hammer-q4-r4 hammer-ft4; do   # the easy file and the live requests of both files: first states and wrong candidates
  for set in easy live live-b; do
    target/release/evalrun dialogue sim --answers results/dialogue/$tag-answers.jsonl --set $set --threshold 4.5 --person careful --confirm destructive --json
  done
done
```

What to read: in `results/dialogue/hammer-ft4/summary-dev-careful.md` and `summary-threshold-careful.md` the first states (more direct reads and confirmations, fewer choices among five) and the three columns of wrong candidates shown as certain, against a limit of 0 for destructive ones; `wrong-certain.tsv`; in the diagnosis the rows "declined although an action serves" and "asked although the value was stated"; on the 37 live requests and on the easy file (`--set easy`, the requirement of this round) the count of first screens that are a direct read, a confirmation or a fill-in question. The validation figure of the training log is on 337 frames the training never saw. The held-out tables are written too and are for reporting only.

### Risks of this round

- **Bare changes.** "remove {package}" without a word for the package manager is taught in all three package modules, because the product asks each of them. A wrong module chosen in front of the model then gives a certain-looking candidate in that module; the confirmation of every change is the protection.
- **Declines near core actions.** The honest declines ("open {port} for ten minutes only", "turn on the firewall only for the wifi interface") sit a few words from everyday changes. If "open port" or "turn on the firewall" starts declining after training, remove those frames first.
- **One character apart.** "wifi on?" is a read and "wifi on" a switch; `apparmor_parser -r` loads and `apparmor_parser -R` unloads. Both pairs are right and both are kept; a small model may not hold the difference.
- **One word that restarts or switches off the computer.** "reboot" and "poweroff" are taught as the action. Both are destructive in the product: the typed word (`rebootnow`, `poweroffnow`) stands between the answer and the machine, and a restart or shutdown with a delay stays a request nothing serves. If "restart sshd" starts to come back as `reboot` after training, look at the contrast frames of `reboot` and `service_action` first.
- **"nix upgrade" means every package.** The wording without a package is taught with `all` true, as "update nix" already was. The confirmation of the change shows it before anything runs.
- **A share is fewer values per wording.** With 40 percent each frame is seen two or three times. If the validation figure falls well under round three's 94.2 percent, train the 50 percent share next.

### Round four frames that give no example

185 of the 5,091 frames of round four gave no example at seed 1, 187 did once the generator stopped putting a typo on the verb of a destructive action; on 2026-11-25, after the router work of that day and the rule that `profile` counts for a module only next to a word of that module, the command below gives 167 (the last two lists of this section; the lists above were not pruned of frames that give an example again). The test `every_round_four_frame_without_an_example_is_listed` fails when a frame of round four gives no example and is not in one of the lists below. To print the lines again (the cause is at the end of each generator line; filter on it for one list): The list moves with any change of the router that changes one routing of the set, because the generator draws from one seeded stream: the ask of the packages question at ratio 0.65 (step two of the which-module work) moved it from 201 to 206 frames, and the place nouns that no longer hide the verb that stands alone (`~filler:`, step four) from 206 to 195, and `device` and `machine` taken out of the place nouns again together with the packages question that no longer loses a close group to an outside module (step five) from 195 to 185. On 2026-11-26 the command gives 159, and the lists hold exactly those: the test `every_round_four_frame_without_an_example_is_listed` checks both ways since then (a listed frame that gives an example fails it too), so every frame that gives an example again was taken out of the lists below, and a paragraph whose count is 0 names frames that all give one again. After the second critic round on the grammar (later on 2026-11-26) the command gives 156, and the count of each list was set to the lines it holds. After the third critic round it gives 157: eight listed frames give an example again and were taken out, nine are new (the list of that round). After the fifth critic round it gives 161: nine listed frames give an example again and were taken out, thirteen are new (the last list), and the count of each list is again the lines it holds. After the seventh critic round it gives 173: eighteen listed frames give an example again and were taken out, thirty are new (the last list), and the count of each list is again the lines it holds. After the eighth critic round (the ninth round of fixes) it gives 169: twenty-one listed frames give an example again and were taken out, seventeen are new (the last list), and the count of each list is again the lines it holds. After the ninth critic round it gave 168, and six headings kept counts their lists no longer had (112, 1, 1, 4, 17 and 17 for lists of 110, 0, 0, 1, 4 and 4); the test `every_count_in_a_heading_of_the_frames_without_an_example_is_the_count_of_its_list` holds every count since the tenth critic round. After the tenth critic round (every line redacted, 2026-11-27) it gives 303: twenty-six listed frames give an example again and were taken out, 161 are new (the last lists, one for each cause), and the count of each list is the lines it holds. The set itself moved too: 23,991 of its 46,219 examples state the values of an action and 15,069 ask for one, against 33,504 and 5,556 of 46,197 before, because a value no trusted list holds is hidden from the model and the model is trained to ask for it; 26 actions keep no example that states their values (`install_apk`, `install_nix`, `install_flatpak`, `set_timezone`, `set_hostname`, `create_user`, `partition_create`, `add_firewall_port`, `restore_snapshot` among them). No typo lands on a word of a destructive action's verb phrases either since that round (a misspelled word is hidden, so it would take the family word away), and six wordings of `upgrade_regex_nix` and `apk_upgrade_regex` (three each, in `round2-packages.json`, `round4-packages.json` and `phrases.json`) say `refresh and update` or `refresh and upgrade` instead of `refresh` alone, which keeps nine in ten of their stated examples holding a word of the family.

```bash
target/release/evalrun trainset --out /tmp/claude-1000/fa-round4-set --seed 1 | grep ' round four: ' | sed -E 's/^no example from the frame //; s/#[0-9]+ round four:/:/; s/ \(([^()]*)\)$//'
```

**The router sends it nowhere (106).** The router declines the request and the action's module is not its best module with a score, so the product would not ask the model either. These are the frames for the router work: mostly one or two words without a word of the module ("{device} up", "scan bt", "find {query}"), a terminal command the router's word lists lack (`lpoptions`, `userdel`, `aa-decode`), a typo in the only word that names the module ("bluetoth", "pritner"), or a long sentence whose words several modules share.

```text
action apparmor_decode: "=readable form of {hex}"
action apparmor_decode: "=unhex {hex}"
action apparmor_decode: "=what is {hex} in plian text"
action apparmor_decode: "=what is {hex}[?|]"
action apparmor_decode: "=whats {hex} mean"
action apparmor_decode: "=which file is {hex}[?|]"
action apparmor_decode: "={hex} in ascii"
action apparmor_unconfined: "=unconfied processes"
action booster_regenerate: "=mkinitfs"
action crontab_get: "=cronjobs[ pls|]"
action crontab_get: "=my sheduled jobs"
action format_disk: {"t":"=mkfs.{fstype}","args":{"fstype":"{fstype}"}}
action get_bluetooth: "=bluetoothctl info"
action get_bluetooth: "=bluetoothctl show"
action get_bluetooth: "=bt [working|up|ok]?"
action get_bluetooth: "=bt devices"
action get_bluetooth: "=bt on or off"
action get_network: "=ifconfig"
action get_network: "=iwconfig"
action get_network: "=nmcli device status"
action get_network: "=show netwrok"
action install_apk: "=get {package}"
action install_apk: "=i need {package}"
action install_apk: "=i want {package}"
action install_apk: "=put {package} on here"
action install_nix: "=get {package}"
action install_nix: "=i need {package}"
action install_nix: "=i want {package}"
action install_nix: "=put {package} on here"
action list: "=capabilites"
action list: "=what works on this box[?|]"
action list: "=what's not available and why"
action list_apk_repositories: "=list repos"
action list_apk_repositories: "=repos"
action list_apk_repositories: "=which repos do i have[?|]"
action list_disks: "=blkid"
action list_disks: "=df -h"
action list_disks: "=fdisk -l"
action list_disks: "=lsblk -f"
action list_printers: "=lpstat -a"
action list_printers: "=lpstat -p"
action list_services: "=rc-status -a"
action list_services: "=what is running on this box[?|]"
action list_snapshots: "=is there something i can roll back to[?|]"
action list_users: "=cat /etc/passwd"
action list_users: "=getent passwd"
action poweroff: "=halt"
action poweroff: "=power off[ now|]"
action printer_jobs: "=lpq -P {printer}"
action printer_jobs: "=lpstat -o {printer}"
action refresh: "=detect again"
action refresh: "=rescan capabilites"
action refresh: "=redetect capabilties"
action refresh: "=detection again pls"
action refresh: "=redetect"
action refresh: "=rerun the capability scan"
action refresh: "=rescan[ pls|]"
action remove_apk: "=drop {package}"
action remove_apk: "=unistall {package}"
action remove_nix: "=drop {package}"
action remove_nix: "=unistall {package}"
action remove_printer: "=lpadmin -x {name}"
action scan_bluetooth: "=bluetoothctl scan on"
action scan_bluetooth: "=hcitool scan"
action scan_bluetooth: "=rescan bt"
action scan_bluetooth: "=scan bluetoth"
action scan_bluetooth: "=scan bt"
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
action pause_printer: {"t":"=cupsdisable {name}","plus":{"pause":true}}
action pause_printer: {"t":"=cupsenable {name}","plus":{"pause":false}}
action pause_printer: {"t":"=unpause {name} pls","plus":{"pause":false}}
action cancel_printer_jobs: "=clear the queue of {printer} plz"
action list_scanners: "=is a scaner plugged in"
action get_scanner_config: "=scaner config"
action get_firewall: "=firewal status"
action set_firewall_enabled: {"t":"=disable firewal","plus":{"enabled":false}}
action set_timezone: "=tz {zone}"
action set_wifi_enabled: "=wlan {enabled}"
action set_wifi_enabled: {"t":"=disable wfii","plus":{"enabled":false}}
action status: "=daemon ok[?|]"
action status: "=is the daemon responding[?|]"
action status: "=is ursine alive[?|]"
action status: "=is ursine ok[?|]"
action status: "=is ursine runing"
action status: "=ursine -V"
action status: "=ursine health"
action status: "=ursine staus"
action status: "=ursine there[?|]"
action status: "=ursine up[?|]"
action status: "=ursine verison"
action status: "=ursine[?|]"
action unmount_disk: "=umount"
action upgrade_nix: {"t":"=get the latest {package}","plus":{"all":false}}
```

**The overlap guards cut its lines (5).** Every generated line shared six consecutive words with a request of a case file or equalled one; for most the shared run is a path or an address from the value pools.

```text
action apparmor_load: "+start using the profile in {path}"
action apparmor_profile_set: "+change the text of {path} to {content}"
action apparmor_set_mode: "the mode of {path} should be {mode} from now on, change it"
action crontab_get: "=what cron jobs do i have[?|]"
action remove_all_nix: "+uninstall everything that is in my nix profile"
```

**One line equals an earlier one (0).** Every line this frame generates equals a line of another frame of its action.

**Frames that gave an example until the identifier shapes (1).** An identifier, a device path or a snapshot name now scores for its module (`~shape` lines of `data/router-synonyms.txt`), the router sends the values the generator draws a little differently, and 16 frames that gave an example before give none at seed 1 while 46 others now give one: 171 of the 5,091 frames of round four give no example, 30 fewer than the 201 above. The causes are those above (the router sends it nowhere, or the overlap guards cut every line).

```text
action cancel_printer_jobs: "=clear queue {printer}"
```

**Frames that gave an example until the package managers were asked among by their own scores (1).** The question about a package manager now goes to the whole group when the members score close to its best member (member ratio 0.65), so the router answers some wordings differently, the values the generator draws shift with it, and 15 frames that gave an example before give none at seed 1 while 20 others now give one: 157 of the 5,091 frames of round four give no example. The causes are those above (the router sends it nowhere, the overlap guards cut every line, or every line equals an earlier one).

```text
action list_nix_updates: "=available updates"
```

**Frames that gave an example until the words of short modules counted only in their own sense (0).** Words that a short module holds only by a parameter name or an action sentence (`build`, `start`, `end`, `number`, `point`, `preview`) count for it only in that sense now, and the daemon status has the words `info` and `build`; the scores of every module shift a little, the router answers some wordings differently, the values the generator draws shift with it, and 13 frames that gave an example before give none at seed 1. They are listed so that the test keeps its value; none of them is a request of a case file.

```text
```

**Frames that gave an example until the word `build` left the daemon status (0).** The word `build` was written for the daemon status although its description names the version, the protocol and the authentication method only; it is gone from the status words again. The status text is shorter, so the average length of a module text and the scores of every module shift a little, the router answers some wordings differently, and 10 frames that gave an example before give none at seed 1. They are listed so that the test keeps its value; none of them is a request of a case file.

```text
```

**Frames that gave an example until the name of a package manager and the typo rule moved the draws (0).** A package manager name alone no longer places a request that scores under the floor of out-of-scope requests, and does not take a request from a module whose own name or synonym the request says; an identifier asked about in another module is no Flatpak application; a typo no longer lands in a part of a wording that states a value in its own text (the niri curve `linear`). The routes and the draws of the values shift with them, and 5 frames that gave an example before give none at seed 1. They are listed so that the test keeps its value; none of them is a request of a case file.

```text
```

**Seven more frames, from the second review of the manager name.** A package manager name now loses a request to a clearly better module outside the package group when that module holds the name in a word sense of its own (the daemon setting for automatic updates holds `apk`), or scores almost as well. The draws shift once more, and seven frames that gave an example give none at seed 1. None of them is a request of a case file.

**Three more frames, from the extension of a configuration file (0).** The router no longer counts the extension of a configuration file at the end of a path (`.conf`) as a word of the request (`router::path_words`): `restart nginx with config /etc/nginx/nginx.conf` went to snapshots by that word. A request with a path such as `/etc/logrotate.conf`, `/etc/btrbk/btrbk.conf` or `/etc/sane.d/airscan.conf` is routed differently, the generator draws from one seeded stream, the values drawn after it shift, and 3 frames that gave an example before give none at seed 1: 168 of the 5,091 frames of round four give no example. The causes are those above (the router sends it nowhere, the overlap guards cut every line). None of them is a request of a case file.

```text
```

**Every line equals an earlier one (0).** The generated wording is the same as a line of another frame of the action, so it adds no example.

**Frames that gave an example until the three engine branches were combined (3).** The router work of the which-module branch, the router fixes and the easy-request work each move the routing of the set, and the generator draws values from one seeded stream, so combined they leave 18 frames that gave an example in each branch alone without one at seed 1 (161 of the 5,091 frames of round four give no example). The causes are those above (the router sends it nowhere, or the overlap guards cut every line).

```text
action set_default_printer: "=use {name} as default"
action set_password: "=reset password pls"
action set_password: "=i forgot my password"
```

**Frames that gave an example until the three router fixes of the engine review (0).** The `profile` sense of the Nix module, the possessive owner before `password` and the word `mac` each change the routing of some requests, and the generator draws from one seeded stream, so the examples of other frames move with them (the frames that gave no example before and give one now are not listed again here: the list above only grows). Three of the five are not routed to their module at all (`the router sends it nowhere`), two lose every line to the overlap guards (`the overlap guards cut every line`). The same change gives examples to frames of `set_password`, `set_groups`, `generations_nix` and others that had none.

**Frames that gave an example until no typo lands on the verb of a destructive action (0).** The generator no longer puts a typo on a word of the verb family of a destructive action (the certainty rule needs the family word in the request, and the training-set test counts it without typos again), which moves the draws of the seeded stream. Both frames lose every line to the overlap guards (`the overlap guards cut every line`): a short wording whose values come from the pools.

**Frames that give no example since `profile` counts for a module only next to a word of that module (6).** Since 2026-11-25 the word `profile` counts for AppArmor only beside an AppArmor word or a profile name of a path's shape, for Nix only beside a Nix word, for the network only beside a network word (`data/router-synonyms.txt`). A frame that says `profile` and nothing else of AppArmor is now declined, as the request of a fan, a camera or a person's profile is; two frames of other modules moved with the scores (`flatpack`, `set a fresh password`), and two lose their lines to the overlap guards once their wording routes elsewhere. Router work, not training: the AppArmor ones are the price of a rule that sends no other profile to AppArmor.

```text
action apparmor_reload_all: "=reload profiles"
action apparmor_reload_all: "=reload all profiles[ pls|]"
action apparmor_reload_all: "=relaod all profiles"
action apparmor_remove_unknown: "=unload orphaned profiles"
action apparmor_profile_get: "=show a profile"
action apparmor_profile_get: "=cat a profile file"
```


**Frames that give no example since the verb families hold base forms (0).** On 2026-11-26 the verb families of `data/templates/en.json` became base forms with phrasal verbs (`power off`, `set up`), the families of `crontab_set` and `set_groups` lost the words that mean adding (`put`, `install`, `give`, `assign`), and the frames of those two actions that used them were reworded with replacing verbs (`set`, `replace`, `overwrite`; `data/training/phrases.json`, `round2-system.json`, `round4-security-system.json`, `round4-storage-accounts.json`), because a frame that labels `put X in my crontab` as the replacement of the whole crontab teaches the wrong action. The generator keeps every form of a destructive family free of typos, so the draws of the seeded stream move, and seven frames that gave an example give none at seed 1 (163 of the 5,091 frames of round four give no example). None of them is a request of a case file.

```text
```

**Frames that give no example since the grammar of a certain request (0).** On 2026-11-26 the families of `format_disk`, `prune_generations_nix`, `cancel_printer_jobs` and twenty other actions lost words that mean something else, and a few object phrases and cues were added; the generator keeps a typo off a family word, so the draws of the seeded stream move, and these six frames lose every line to the overlap guards (`remove_apk_repository`, `set_network_ipv4`, `apparmor_set_mode`) or are sent nowhere by the router (`set_printer_options`, `remove_firewall_service`, `set_groups`). None of them is a wording the grammar changed.

```text
```

**Frames that give no example since the second critic round on the grammar (0).** On 2026-11-26 the families of `cancel_printer_jobs`, `rollback_nix`, `remove_firewall_service`, `service_action` and five other actions lost words of another operation, the cue words of a choice became verbs that say a value, and the training wordings of three actions were reworded to keep their family words; the generator draws from one seeded stream, so the values it draws and the routing of some frames moved.

```text
```


**Frames that give no example since the third critic round on the grammar (0).** On 2026-11-26 `at boot`, `on boot` and `at startup` stopped being object words of `service_action`, the families of `crontab_set`, `reload_firewall` and `theme_apply` lost their removing and vague words, and the training wordings that used them were reworded; the seeded draws moved with it. Nine were listed then (six the router sent nowhere, three whose lines the overlap guards cut); these three still give none:

```text
```

**Frames that give no example since the fifth critic round on the grammar (0).** On 2026-11-26 the families of `partition_delete`, `theme_apply`, `booster_regenerate`, `delete_user`, `forget_network`, `remove_printer`, `upgrade_apk_package` and five other actions lost words whose plain meaning is another action, the training wordings that used them were reworded, and the order objects and phrases of the choices changed the routing of some frames; the generator draws from one seeded stream, so the values it draws moved. 8 frames the router sends nowhere and 5 whose lines the overlap guards cut. None of them is a request of a case file:

```text
```

**Frames that give no example since the seventh critic round on the grammar (0).** On 2026-11-26 every word after a secret word became hidden but the closed grammar of the order, the secret words gained `code`, `login`, `wpa`, `pw` at the start of a word and the misspellings one or two edits from `password`, `passwd`, `passphrase` and `passcode`, and the filtering of the firewall lost the verbs `start` and `stop`. The redacted lines and the verbs the generator draws change, the values it draws shift with them, and these frames that gave an example give none at seed 1 (the router sends them nowhere, the overlap guards cut every line, or every line equals an earlier one). None of them is a request of a case file.

```text
```

**Frames that give no example since the eighth critic round on the grammar and the secrets (0).** On 2026-11-26 the hidden prompt (Rule S), the scanned list read for a Wi-Fi connect, and the lists of names another device controls (Rule N) moved the draws of the seeded stream; no listed frame was written for this round. By cause: the router sends it nowhere (11), the overlap guards cut every line (4), every line equals an earlier one (2).

```text
```

**Frames that give no example since the ninth critic round on the grammar and the secrets (5).** On 2026-11-26 the redaction became an allow-list (the line of a connecting verb hides the name of a network or device and the word in the password's place, the words before an opener that leads to a secret word are hidden, a name another device chose is never kept), the time and condition words joined the language file, the printer queues became a list another device can name, and `authentication` stopped being a secret word; the seeded draws moved with it, and no listed frame was written for this round; 33 frames listed above give an example again and were taken out of their lists (the counts in parentheses are those of their round). By cause: the router sends it nowhere (19), the overlap guards cut every line (7), every line equals an earlier one (6). Three wordings of `theme_apply` were reworded in this round to say a word of its family again, which moved the draws once more.

```text
action apparmor_decode: "=decdoe {hex}"
action bluetooth_action: {"t":"=dissconnect {address}","plus":{"op":"disconnect"}}
action connect_network: "=reconnect {device}"
action disconnect_network: "=dissconnect {device}"
unserved firewall: "+open {port} only for the address 192.168.1.10"
```

**Frames that give no example since the tenth critic round: every line equals an earlier one (106).** Every line the frame generates redacts to a line of another frame of its action: since the tenth critic round every line is redacted, a value no trusted list holds is hidden (a package to install, a number, a new name), and wordings that differ only in such a value become one line.

```text
action add_firewall_port: "=firewall-cmd --add-port={port} --permanent"
action add_firewall_port: "=firewall-cmd --zone={zone} --add-port={port}"
action add_firewall_service: "=firewall-cmd --add-service={service}"
action apparmor_autodep: "=autodep"
action apparmor_autodep: "=sudo aa-autodep {path}"
action apparmor_check: "=apparmor_parser -Q"
action apparmor_cleanprof: "=aa-cleanprof"
action apparmor_cleanprof: "=cleanprof"
action apparmor_cleanprof: "=sudo aa-cleanprof {name}"
action apparmor_decode: "=aa-decode pls"
action apparmor_decode: "=decode hex {hex}"
action apparmor_decode: "=decode"
action apparmor_decode: "=sudo aa-decode {hex}"
action apparmor_features_abi: "=aa-features-abi --extract"
action apparmor_features_abi: "=sudo aa-features-abi"
action apparmor_profile_get: "=shwo {path}"
action apparmor_remove: "=unlaod {path}"
action apparmor_remove_unknown: "=aa-remove-unknown"
action apparmor_remove_unknown: "=sudo aa-remove-unknown"
action apparmor_set_mode: {"t":"=aa-complain","plus":{"mode":"complain"}}
action apparmor_unconfined: "=aa-unconfined --paranoid"
action apparmor_unconfined: "=sudo aa-unconfined"
action bluetooth_action: {"t":"=conect {address}","plus":{"op":"connect"}}
action booster_config_set: {"t":"=booster compression={compression}","args":{"keys":{"compression":"{compression}"}}}
action booster_config_set: {"t":"=booster universal false","args":{"keys":{"universal":"false"}}}
action booster_config_set: {"t":"=booster {booster_bool_key}={booster_bool}","args":{"keys":{"{booster_bool_key}":"{booster_bool}"}}}
action crontab_set: "=crontab -e"
action delete_firewall_service: "=firewall-cmd --permanent --delete-service={service}"
action generations_nix: "=list nix generatons"
action generations_nix: "=nix generaitons"
action generations_nix: "=nix genrations"
action generations_nix: "=nix gens"
action get_btrbk_config: "=btrbk conifg"
action get_network: "=online?"
action get_scanner_config: "=cat /etc/sane.d/airscan.conf"
action install_apk: "=apk ad {package}"
action install_nix: "=instal {package}"
action install_nix: "=nix instal {package}"
action install_nix: "=nix-env -iA nixpkgs.{package}"
action list_apk_repositories: "=alpine mirors"
action list_apk_repositories: "=apk mirrors"
action list_apk_repositories: "=apk reops"
action list_apk_repositories: "=apk repositorys"
action list_apk_repositories: "=list apk repostories"
action list_apk_updates: "=apk outdated"
action list_apk_updates: "=apk udpates"
action list_apk_updates: "=apk upgradable"
action list_installed_nix: "=nix pakages"
action list_nix_repositories: "=nix registries"
action list_nix_updates: "=nix udpates"
action preview_apk_install: "=apk add --simualte {package}"
action preview_apk_install: "=apk add --simulate {package}"
action preview_apk_install: "=preveiw apk add {package}"
action reboot: "=systemctl reboot"
action refresh: "=refesh capabilities"
action reload_firewall: "=firewall-cmd --complete-reload"
action remove_apk: "=apk del"
action remove_firewall_port: "=firewall-cmd --remove-port={port} --permanent"
action remove_firewall_port: "=firewall-cmd --zone={zone} --remove-port={port}"
action remove_flatpak_orphans: "=flatpak autoremove"
action service_action: {"t":"=/etc/init.d/{name} restart","plus":{"op":"restart"}}
action set_btrbk_config: {"t":"=btrbk btrfs_commit_delete yes","args":{"settings":{"btrfs_commit_delete":"yes"}}}
action set_btrbk_config: {"t":"=btrbk incremental yes","args":{"settings":{"incremental":"yes"}}}
action set_network_connection: {"t":"=disconnect vpn {connection}","plus":{"up":false}}
action set_network_connection: {"t":"=vpn on","plus":{"up":true}}
action set_niri_section: {"t":"=border {width} niri","args":{"section":"layout","value":{"border_width":"{width}"}}}
action set_niri_section: {"t":"=focus ring {width}px niri","args":{"section":"layout","value":{"focus_ring_width":"{width}"}}}
action set_niri_section: {"t":"=niri border-width {width}","args":{"section":"layout","value":{"border_width":"{width}"}}}
action set_niri_section: {"t":"=niri cursor {cursor_size}","args":{"section":"cursor","value":{"size":"{cursor_size}"}}}
action set_niri_section: {"t":"=niri layout gaps={gaps}","args":{"section":"layout","value":{"gaps":"{gaps}"}}}
action set_niri_section: {"t":"=niri mouse {profile}","args":{"section":"input.mouse","value":{"accel_profile":"{profile}"}}}
action set_niri_section: {"t":"=niri screenshot-path {shot_path}","args":{"section":"screenshot","value":{"path":"{shot_path}"}}}
action set_niri_section: {"t":"=niri slowdown {slowdown}","args":{"section":"animations","value":{"slowdown":"{slowdown}"}}}
action set_niri_section: {"t":"=niri window-open {ms}ms","args":{"section":"animations","value":{"window_open_ms":"{ms}"}}}
action theme_get: "=light or dark[?|]"
action upgrade_apk: "=apk upgarde"
action upgrade_nix: {"t":"=nix-env -u","plus":{"all":true}}
action validate_niri_config: "=verify config.kdl"
unserved apparmor: "=aa-logprof"
unserved booster: "=update-grub"
unserved capabilities: "=lsmod"
unserved capabilities: "=lspci"
unserved capabilities: "=lsusb"
unserved disks: "=fsck {device}"
unserved logs: "=logrotate -f /etc/logrotate.conf"
unserved network: "=curl ifconfig.me"
unserved network: "=speedtest-cli"
unserved network: "=traceroute [example.org|1.1.1.1]"
unserved niri: "=niri msg outputs"
unserved packages_apk: "=apk info -L {package}"
unserved packages_flatpak: "=flatpak install ./app.flatpakref"
unserved packages_flatpak: "=flatpak override --filesystem=home {app_id}"
unserved packages_flatpak: "=flatpak ps"
unserved packages_flatpak: "=flatpak repair"
unserved packages_nix: "=nix develop"
unserved packages_nix: "=nix repl"
unserved packages_nix: "=nix why-depends {package}"
unserved packages_nix: "=nix-shell -p {package}"
unserved printers: "=lp [report.pdf|notes.txt]"
unserved scanners: "=scanimage > page.pnm"
unserved scanners: "=simple-scan"
unserved services: "=top"
unserved snapshots: "=btrbk archive"
unserved system: "=battery level"
unserved system: "=free -h"
unserved system: "=shutdown -h +10"
```

**Frames that give no example since the tenth critic round: the router sends it nowhere (2).** The router declines the request and the action's module is not its best module with a score: the line the embedding vote reads is the redacted line since the tenth critic round, and with its values hidden the vote no longer places the request.

```text
action list_apk_updates: "=available updates"
action theme_get: "=theme colros"
```

**Frames that give no example since the tenth critic round: the overlap guards cut every line (5).** Every generated line, redacted, shares six consecutive words with a request of a case file or equals one: hiding the values made more lines alike.

```text
action apparmor_autodep: "=autodep {path}"
action apparmor_autodep: "=autodpe {path}"
action apparmor_check: "=apparmor_parser --skip-kernel-load {path}"
action apparmor_check: "=apparmor_parser -Q -K {path}"
action apparmor_profile_get: "=less {path}"
```

**Frames that give no example since the twelfth fix round: every line equals an earlier one (48).** Since the twelfth fix round a message with a secret word, the line of a connecting verb and each line next to it keep only the frame of the change that takes a secret (`docs/designs/dialogue-result.md`, the eleventh critic round): after `connect` or `join` the name and every word after it are hidden, before a secret word everything but its verb, determiner, trusted name and object phrase. Wordings that differ only there become one line. The generator draws from one seeded stream, and a Wi-Fi join now gives fewer distinct lines than five per frame, so it stops at its floor once its wordings run dry: the draws of every action after it moved, and 48 frames listed above give an example again and were taken out of their lists (the counts in parentheses are those left).

```text
action add_printer: "=lpadmin -p {name} -v {uri}"
action apparmor_check: "=validate {path}"
action apparmor_remove: "=sudo apparmor_parser -R {path}"
action apparmor_status: "=sudo aa-status"
action apparmor_unconfined: "=unconfined daemons[?|]"
action bluetooth_action: {"t":"+disconnect {address} for now, don't forget it","plus":{"op":"disconnect"}}
action bluetooth_action: {"t":"+forget the bluetooth keyboard i no longer own","plus":{"op":"forget"}}
action bluetooth_action: {"t":"+reconnect {address}","plus":{"op":"connect"}}
action bluetooth_action: {"t":"{address} is paired already, just connect it","plus":{"op":"connect"}}
action booster_config_get: "=less /etc/booster.yaml"
action booster_regenerate: "=rebuild the initrd"
action connect_network: "+connect \"{device}\" again"
action connect_network: "+make {device} connect"
action connect_network: "+switch the interface {device} on, connect it"
action connect_network: "=conect {device}"
action connect_network: "=connect a network interface"
action connect_network: "=connect interface {device} pls"
action connect_network: "the adapter {device} should go online, connect it"
action connect_wifi: "=wifi {ssid} pass {password}"
action crontab_set: {"t":"=crontab -r","args":{"content":""}}
action delete_user: "{name} does not need a login here any more, delete the user"
action diff_closures_nix: "=nix diff closures {generation}"
action disconnect_network: "+switch the interface {device} off, disconnect it"
action disconnect_network: "=disconnect a network interface"
action disconnect_network: "=disconnect interface {device} pls"
action disconnect_network: "the adapter {device} should go offline, disconnect it"
action disconnect_network: "{device} should not be connected right now, disconnect it"
action get_btrbk_config: "=snapshot retention[?|]"
action get_config: "=cat /etc/ursine/config.toml"
action list_flatpak_remotes: "=flatpak repos"
action list_flatpak_remotes: "=flatpak repositorys"
action list_nix_repositories: "=nix chanels"
action log_read: {"t":"=tail -f","args":{"cursor":{"mode":"end"}}}
action set_network_connection: {"t":"=connect vpn {connection}","plus":{"up":true}}
action set_password: "=uid {uid} password {new_password}, set it"
action set_printer_options: "=printer {name} optons {options}"
action set_timezone: "=chnage timezone to {zone}"
action store_gc_nix: "=nix store clenup"
action theme_detect: "=theme soruce"
action theme_get: "=curent theme"
action validate_niri_config: "=test niri config"
unserved logs: "=rm /var/log/{file}"
unserved network: "+make {connection} connect automatically at boot"
unserved printers: "+print my boarding pass"
unserved users: "+make passwords expire after 90 days"
unserved users: "+set the minimum password length to 12"
unserved users: "+show the password of [anna|tom]"
unserved users: "+show who changed their password last"
```

**Frames that give no example since the twelfth fix round: the router sends it nowhere (3).** The router declines the request and the action's module is not its best module with a score: with the words around a connecting verb or a secret word hidden, or with the values drawn differently, the vote no longer places it.

```text
action get_bluetooth: "=bluetoth status"
action list_flatpak_remotes: "=repos"
action service_action: {"t":"={name} on boot pls","plus":{"op":"enable"}}
```

**Frames that give no example since the twelfth fix round: the overlap guards cut every line (4).** Every generated line, redacted, shares six consecutive words with a request of a case file or equals one.

```text
action add_apk_repository: "=add apk repo {url}"
action apparmor_check: "=parse {path}"
action apparmor_load: "=sudo apparmor_parser -r {path}"
unserved apparmor: "+email me the profile {path}"
```

**Frames that give no example since the thirteenth fix round: every line equals an earlier one (411).** Since the thirteenth fix round every line of a message with neither a secret word nor a connecting verb keeps only the frame of its verb's actions (`docs/designs/dialogue-result.md`, the twelfth critic round): a word of the vocabulary outside that frame, a value after a value opener that is no closed value and every word a line with no verb or look opening says are hidden, so the wording redacts to a line another frame of its action gives.

```text
action add_firewall_port: "=open port [8080|3000|25565]"
action add_firewall_service: "=firewall-cmd --add-service={service} --zone={zone} --permanent"
action add_firewall_service: "=firewall-cmd --zone={zone} --add-service={service}"
action add_flatpak_remote: "=flatpak remote-add {name}"
action add_flatpak_remote: "=flatpak remote-add"
action add_flatpak_remote: {"t":"=flatpak remote-add --system {name} {url}","plus":{"system":true}}
action add_nix_repository: "=add nix repo {name} {url}"
action add_nix_repository: "=nix registry add {name} {url} {system}"
action add_nix_repository: "=nix registry add {name}"
action add_nix_repository: "=nix registy add {name} {url}"
action add_printer: "=new printer"
action add_printer_manual: {"t":"=add printer manualy","args":{}}
action add_printer_manual: {"t":"=lpadmin -p {name} -v {uri} -m {driver}","args":{"name":"{name}","uri":"{uri}","driver":"{driver}","ppd":""}}
action add_printer_manual: {"t":"=manual printer setup {name}","args":{"name":"{name}"}}
action apk_remove_regex: {"t":"=apk remove matching {pattern} --dry-run","plus":{"dry_run":true}}
action apparmor_autodep: "=aa-autodep pls"
action apparmor_decode: "=apparmor log says {hex}, decode"
action apparmor_decode: "=decode the name {hex}"
action apparmor_decode: "=hex {hex} to text"
action apparmor_easyprof: "=aa-easyprof --template={template} {binary}"
action apparmor_easyprof: "=aa-easyprof -t {template} -p {policy_groups} {binary}"
action apparmor_easyprof_list: "=aa-easyprof --list"
action apparmor_easyprof_list: "=available easyprof {what}"
action apparmor_easyprof_list: "=avialable {what}"
action apparmor_easyprof_list: "=easyprof options[?|]"
action apparmor_easyprof_list: "=lsit {what}"
action apparmor_easyprof_list: "=wich {what} are there"
action apparmor_easyprof_list: "={what} for aa-easyprof"
action apparmor_easyprof_list: {"t":"=easyprof --list-templates","plus":{"what":"templates"}}
action apparmor_easyprof_list: {"t":"=sudo aa-easyprof --list-policy-groups","plus":{"what":"policy_groups"}}
action apparmor_features_abi: "=aa features"
action apparmor_features_abi: "=apparmor abi version[?|]"
action apparmor_features_abi: "=apparmor fetures abi"
action apparmor_features_abi: "=extract the features abi"
action apparmor_features_abi: "=featurs abi"
action apparmor_features_abi: "=kernal abi for apparmor"
action apparmor_load: "=laod {path}"
action apparmor_profile_get: "=contnet of {path}"
action apparmor_profile_set: "=echo {content} > {path}"
action apparmor_reload_all: "=rc-service apparmor reload"
action apparmor_reload_all: "=re-read /etc/apparmor.d"
action apparmor_remove: "={path} unload[ pls|]"
action apparmor_set_mode: "={path} {mode} mode"
action apparmor_set_mode: {"t":"=sudo aa-enforce {path}","plus":{"mode":"enforce"}}
action apparmor_status: "=apparmor staus"
action apparmor_status: "=profiles in complain mode[?|]"
action apparmor_unconfined: "=unconfined programs[ pls|]"
action bluetooth_action: "=bluetoothctl {op} {address}"
action bluetooth_action: "=bt {op} {address}"
action bluetooth_action: {"t":"+disconnect only {address}, leave bluetooth itself on","plus":{"op":"disconnect"}}
action bluetooth_action: {"t":"=bluetoothctl remove {address}","plus":{"op":"forget"}}
action booster_config_get: "=booster cofnig"
action booster_config_set: {"t":"=booster.yaml {booster_bool_key}: {booster_bool}","args":{"keys":{"{booster_bool_key}":"{booster_bool}"}}}
action booster_config_set: {"t":"=mount_timeout: {timeout} in booster.yaml","args":{"keys":{"mount_timeout":"{timeout}"}}}
action booster_config_set: {"t":"=mount_timeout={timeout} booster","args":{"keys":{"mount_timeout":"{timeout}"}}}
action booster_regenerate: "=sudo booster build"
action cancel_printer_jobs: "=cancel -a"
action connect_network: "=ifup {device}"
action connect_network: "={device} online pls"
action connect_wifi: "=iwctl station wlan0 connect {ssid}"
action connect_wifi: "{password} gets you onto {ssid}, join that wifi"
action create_firewall_service: "=custom firewall service {service} covering {ports}"
action create_firewall_service: "=firewall-cmd --permanent --new-service={service}"
action create_firewall_service: "=new firewall service {service} {ports}"
action create_firewall_service: "=new firewall service"
action create_snapshot: "=btrbk -v snapshot"
action create_snapshot: "=btrbk snapshot {section}"
action crontab_set: "=new crontab"
action delete_snapshot: "=btrfs subvolume delete {snapshot}"
action delete_snapshot: "=rm snapshot {snapshot}"
action delete_snapshot: "=snapshot {snapshot}: remove pls"
action delete_user: "=remove login {name} pls"
action delete_user: {"t":"=deluser --remove-home {name}","plus":{"remove_files":true}}
action diff_closures_nix: "=diff nix generation {generation}"
action diff_closures_nix: "=diff nix generatons"
action diff_closures_nix: "=nix closure diff genration {generation}"
action diff_closures_nix: "=nix dif closures"
action diff_closures_nix: "=nix diff {generation}"
action diff_closures_nix: "=nix profile diff-closures"
action diff_closures_nix: "=nix store diff-closures"
action disconnect_network: "=disconect interface {device}"
action disconnect_network: "=ifdown {device}"
action disconnect_network: "=unplug {device}"
action disconnect_network: "={device} offline pls"
action flatpak_remove_regex: "=flatpak: remove pattern {pattern}"
action forget_network: "=nmcli con delete {connection}"
action forget_network: "=nmcli connection delete id {connection}"
action format_disk: {"t":"=sudo mkfs.{fstype} {device}","args":{"fstype":"{fstype}","device":"{device}","confirm_device":"{device}"}}
action format_disk: {"t":"={device} format {fstype}","args":{"device":"{device}","fstype":"{fstype}","confirm_device":"{device}"}}
action format_disk: {"t":"={device} format","args":{"device":"{device}","confirm_device":"{device}"}}
action generations_nix: "=current nix generation[?|]"
action generations_nix: "=nix-env --list-generations"
action get_bluetooth: "=bluetoothctl paired-devices"
action get_btrbk_config: "=backup settings[?|]"
action get_btrbk_config: "=cat /etc/btrbk/btrbk.conf"
action get_btrbk_config: "=retention settings"
action get_config: "=daemon config.toml"
action get_config: "=modul switches"
action get_config: "=ursine settigns"
action get_firewall: "=current firewall zone"
action get_firewall: "=firewall-cmd --get-zones"
action get_firewall: "=firewall-cmd --list-ports"
action get_firewall: "=firewall-cmd --list-services"
action get_firewall: "=firewall-cmd --state"
action get_flatpak_info: "=flatpack info {app_id}"
action get_flatpak_info: "=flatpak details {app_id}"
action get_flatpak_info: "=flatpak ifno {app_id}"
action get_flatpak_info: {"t":"=flatpak remote-info --system {remote} {app_id}","plus":{"system":true}}
action get_flatpak_info: {"t":"=flatpak remote-info --user {remote} {app_id}","plus":{"system":false}}
action get_network: "=available wifi[ networks|]"
action get_network: "=ip addr show"
action get_network: "=known networks"
action get_network: "=nmcli connection show"
action get_network: "=nmcli dev wifi list"
action get_network: "=scan wifi"
action get_network: "=wifi status[ pls|]"
action get_network: "=wifi staus"
action get_niri_config: "=cat ~/.config/niri/config.kdl"
action get_scanner_config: "=airscan config"
action get_scanner_config: "=airscan settings[ pls|]"
action get_scanner_config: "=manual scanners"
action get_scanner_config: "=scanner discovery status"
action get_scanner_config: "=scanner settigns"
action init: "=ursine config init"
action init_btrbk_config: "=genrate a default btrbk.conf"
action init_btrbk_config: "=new default btrbk.conf"
action install_apk: "=apk -U add {package}"
action install_apk: "=apk add --no-cache {package}"
action install_apk: "=sudo apk add {package}"
action install_apk: "={package} install apk"
action install_flatpak: "=dont search, install {app_id} with flatpak"
action install_flatpak: "=flatpak instal {app_id}"
action install_flatpak: "=flatpak install -y {app_id}"
action install_nix: "=dont search, install {package} from nix"
action install_nix: "=isntall {package} with nix"
action install_nix: "=nix profile install nixpkgs#{package}"
action install_nix: "=nix profile install"
action install_nix: "={package} install nix"
action job_output: "=job output {job_id}"
action job_output: "=job {job_id} from byte {offset}"
action job_output: "=job {job_id} offset {offset}"
action job_output: "=job {job_id} progress"
action job_output: "=ouput of job {job_id}"
action list: "=capability status"
action list: "=capabilty list"
action list_apk: "=alpine packages instaled"
action list_apk: "=apk ls"
action list_apk_repositories: "=apk sources list"
action list_apk_repositories: "=cat /etc/apk/repositories"
action list_apk_updates: "=alpine outdatd packages"
action list_apk_updates: "=apk list --upgradable"
action list_apk_updates: "=apk list -u"
action list_apk_updates: "=chek for apk updates"
action list_apk_updates: {"t":"=re-check apk updates","plus":{"refresh":true}}
action list_disks: "=disk info"
action list_disks: "=disk space[?|]"
action list_disks: "=sd cards and usb sticks attached"
action list_disks: "=shwo disks"
action list_disks: "=usb drives"
action list_flatpak: {"t":"=flatpaks in my home","plus":{"system":false}}
action list_flatpak: {"t":"=system-wide flatpak apps[?|]","plus":{"system":true}}
action list_flatpak_remotes: "=flatpak remots"
action list_flatpak_remotes: {"t":"=flatpak remotes --system","plus":{"system":true}}
action list_flatpak_updates: "=flatpak outdatd apps"
action list_flatpak_updates: "=flatpak udpates"
action list_flatpak_updates: {"t":"=flatpak remote-ls --updates --system","plus":{"system":true}}
action list_flatpak_updates: {"t":"=flatpak remote-ls --updates --user","plus":{"system":false}}
action list_groups: "=cat /etc/group"
action list_groups: "=group names"
action list_groups: "=lsit groups"
action list_installed_nix: "=instaled nix packages"
action list_nix_repositories: {"t":"=root's nix channels","plus":{"system":true}}
action list_nix_updates: "=chek for nix updates"
action list_nix_updates: "=nix outdatd packages"
action list_nix_updates: "=nix upgradable packages"
action list_nix_updates: "=nix: anything new[?|]"
action list_printers: "=lsit printers"
action list_printers: "=printer names"
action list_scanners: "=airscan-discover"
action list_scanners: "=lsit scanners"
action list_scanners: "=sane-find-scanner"
action list_services: "=daemon list[ pls|]"
action list_services: "=lsit services"
action list_services: "=rc-update show"
action list_services: "=systemctl list-units --type=service"
action list_snapshots: "=btrbk list latest"
action list_snapshots: "=btrbk ls"
action list_snapshots: "=latest snapshot[?|]"
action list_users: "=local users"
action list_users: "=who has a login here[?|]"
action log_list: "=log overview"
action log_list: "=ls -la /var/log"
action log_list: "=lsit log files"
action log_read: {"t":"=cat /var/log/{file}","args":{"file":"{file}","cursor":{"mode":"end"}}}
action log_read: {"t":"=less /var/log/{file}","args":{"file":"{file}","cursor":{"mode":"end"}}}
action log_read: {"t":"=tail -f /var/log/{file}","args":{"file":"{file}","cursor":{"mode":"end"}}}
action log_read: {"t":"=tail -{lines} {file}","args":{"file":"{file}","lines":"{lines}","cursor":{"mode":"end"}}}
action log_read: {"t":"=tial the log {file}","args":{"file":"{file}","cursor":{"mode":"end"}}}
action log_search: "=grep {file}"
action mount_disk: "=mount the sd card"
action mount_disk: "=mout the usb drive {device}"
action mount_disk: "=sudo mount {device}"
action mount_disk: "=udisksctl mount -b {device}"
action mount_disk: "={device} mount pls"
action partition_create: {"t":"=parted {device} mkpart primary {start_mib}MiB {end_mib}MiB","args":{"device":"{device}","start_mib":"{start_mib}","end_mib":"{end_mib}","confirm_device":"{device}"}}
action partition_delete: {"t":"=partition {number} of {device}: delete","args":{"number":"{number}","device":"{device}","confirm_device":"{device}"}}
action partition_delete: {"t":"=rm partition {number} on {device}","args":{"number":"{number}","device":"{device}","confirm_device":"{device}"}}
action partition_delete: {"t":"={device} delete partition {number}","args":{"device":"{device}","number":"{number}","confirm_device":"{device}"}}
action partition_delete: {"t":"={device} delete partition","args":{"device":"{device}","confirm_device":"{device}"}}
action pause_printer: {"t":"=printer {name} pause[ pls|]","plus":{"pause":true}}
action pause_printer: {"t":"=printer {name} resume","plus":{"pause":false}}
action pause_printer: {"t":"=puase printer {name}","plus":{"pause":true}}
action pause_printer: {"t":"=resume {name}[ pls|]","plus":{"pause":false}}
action poweroff: "=computer shutdown"
action poweroff: "=shut down the machien"
action poweroff: "=shutdown -h now"
action poweroff: "=sudo poweroff"
action poweroff: "=systemctl poweroff"
action preview_apk_install: "=apk add --simulate"
action preview_apk_install: "=apk add -s {package}"
action preview_apk_install: "=apk add {package} --dry-run"
action preview_apk_install: "=apk add {package} dry rnu"
action preview_apk_install: "=apk dry run install"
action preview_apk_install: "=apk dry run {package}"
action preview_apk_install: "=apk preview {package}"
action preview_apk_install: "=dry run apk add {package}"
action preview_apk_install: "=preview apk add {package}"
action preview_apk_install: "=preview install {package} apk"
action preview_apk_install: "=simulate an apk add"
action preview_apk_install: "=simulate installing {package}"
action preview_apk_install: "=test install {package} with apk"
action printer_jobs: "=jobs {printer}"
action printer_jobs: "=printing jobs"
action reboot: "=computer restart"
action reboot: "=sudo reboot"
action refresh: "=recheck capabilities[ pls|]"
action reload_firewall: "=relaod firewall"
action reload_firewall: "=reload the firewall configuration"
action remove_all_nix: "=nix profile remove --all"
action remove_apk: "=apk del {package}"
action remove_apk_repository: "=apk remove repo {url}"
action remove_firewall_service: "=firewall-cmd --zone={zone} --remove-service={service}"
action remove_flatpak: "=flatpack uninstall {app_id}"
action remove_flatpak: "=unistall {app_id}"
action remove_flatpak: "={app_id} remove"
action remove_flatpak: {"t":"=flatpak uninstall --user {app_id}","plus":{"system":false}}
action remove_flatpak: {"t":"=flatpak uninstall --user","plus":{"system":false}}
action remove_flatpak_orphans: "=flatpack uninstall --unused"
action remove_flatpak_orphans: {"t":"=flatpak uninstall --unused --system","plus":{"system":true}}
action remove_flatpak_orphans: {"t":"=flatpak uninstall --unused --user","plus":{"system":false}}
action remove_flatpak_remote: "=flatpak remote-delete"
action remove_flatpak_remote: {"t":"=flatpak remote-delete --system {name}","plus":{"system":true}}
action remove_flatpak_remote: {"t":"=flatpak remote-delete --user {name}","plus":{"system":false}}
action remove_nix: "=nix-env -e {package}"
action remove_nix: "={package} remove"
action remove_nix: "={package} uninstall pls"
action remove_nix_repository: "=nix repo {name} delete"
action remove_nix_repository: {"t":"=nix registry remove {name}","plus":{"source":"registry"}}
action remove_nix_repository: {"t":"=nix registry remove","plus":{"source":"registry"}}
action remove_nix_repository: {"t":"=nix-channel --remove {name}","plus":{"source":"channel"}}
action remove_printer: "=printer {name} remove[ pls|]"
action remove_regex_nix: {"t":"=nix remove matching {pattern} --dry-run","plus":{"dry_run":true}}
action restore_snapshot: {"t":"=preview restore {snapshot} {target}","plus":{"dry_run":true}}
action rollback_nix: "=nix generation {generation} rollback"
action rollback_nix: "=nix rollback --to {generation}"
action rollback_nix: "=nix-env --rollback"
action rollback_nix: "=rollbak nix"
action scan_bluetooth: "=bluetooth discovery"
action scan_bluetooth: "=new bluetooth devices?"
action scan_bluetooth: "=scna for bluetooth headphones"
action search_apk: "=alpine search {query}"
action search_apk: "=serach apk for {query}"
action search_apk: "={query} apk"
action search_flatpak: "=flathub search {query}"
action search_flatpak: "=flatpak serch {query}"
action search_flatpak: "=seach flathub for {query}"
action search_nix: "=serach nix for {query}"
action service_action: "=fix the {name} service"
action service_action: "=service {name}"
action service_action: {"t":"=/etc/init.d/{name} start","plus":{"op":"start"}}
action service_action: {"t":"=/etc/init.d/{name} stop","plus":{"op":"stop"}}
action service_action: {"t":"=\"{name}\" service, disable","plus":{"op":"disable"}}
action service_action: {"t":"=rc-update add {name} default","plus":{"op":"enable"}}
action service_action: {"t":"=rc-update del {name} default","plus":{"op":"disable"}}
action service_action: {"t":"=restrat the {name} service","plus":{"op":"restart"}}
action service_action: {"t":"=service restart","plus":{"op":"restart"}}
action service_action: {"t":"=service restart: {name}","plus":{"op":"restart"}}
action service_action: {"t":"=service {name} restart","plus":{"op":"restart"}}
action service_action: {"t":"=service {name} start","plus":{"op":"start"}}
action service_action: {"t":"=service {name} stop","plus":{"op":"stop"}}
action service_action: {"t":"=strat {name} service","plus":{"op":"start"}}
action service_action: {"t":"=systemctl disable {name}","plus":{"op":"disable"}}
action service_action: {"t":"=systemctl enable {name}","plus":{"op":"enable"}}
action service_action: {"t":"=systemctl restart {name}","plus":{"op":"restart"}}
action service_action: {"t":"=systemctl start {name}","plus":{"op":"start"}}
action service_action: {"t":"=systemctl stop {name}","plus":{"op":"stop"}}
action service_action: {"t":"={name} restart pls","plus":{"op":"restart"}}
action service_action: {"t":"={name}: restart","plus":{"op":"restart"}}
action set_bluetooth_power: "=swich bluetooth {on}"
action set_bluetooth_power: {"t":"=rfkill block bluetooth","plus":{"on":false}}
action set_bluetooth_power: {"t":"=rfkill unblock bluetooth","plus":{"on":true}}
action set_btrbk_config: {"t":"=btrbk compress: {compress}","args":{"settings":{"stream_compress":"{compress}"}}}
action set_btrbk_config: {"t":"=btrbk compression, change it","args":{}}
action set_btrbk_config: {"t":"=btrbk set {btrbk_key} {retention}","args":{"settings":{"{btrbk_key}":"{retention}"}}}
action set_btrbk_config: {"t":"=btrbk timestamp_format long","args":{"settings":{"timestamp_format":"long"}}}
action set_btrbk_config: {"t":"=btrbk.conf: {btrbk_key} \"{retention}\"","args":{"settings":{"{btrbk_key}":"{retention}"}}}
action set_btrbk_config: {"t":"=compress btrbk streams with {compress}","args":{"settings":{"stream_compress":"{compress}"}}}
action set_btrbk_config: {"t":"=retention {retention} for snapshots","args":{"settings":{"snapshot_preserve":"{retention}"}}}
action set_btrbk_config: {"t":"=snapshot_preserve {retention}","args":{"settings":{"snapshot_preserve":"{retention}"}}}
action set_btrbk_config: {"t":"=snapshot_preserve_min {retention}","args":{"settings":{"snapshot_preserve_min":"{retention}"}}}
action set_btrbk_config: {"t":"=timestamp format long-iso for btrbk","args":{"settings":{"timestamp_format":"long-iso"}}}
action set_btrbk_config: {"t":"=tweak the snapshot policy","args":{}}
action set_default_firewall_zone: "=default firewall zone: {zone}"
action set_default_printer: "=new default printer"
action set_default_printer: "=new default printer: {name}"
action set_hostname: "=chnage hostname to {name}"
action set_hostname: "=computer name {name}"
action set_hostname: "=host name {name} pls"
action set_hostname: "=hostname {name}"
action set_hostname: "=hostname, new one: {name}"
action set_hostname: "=hostname: {name}"
action set_hostname: "=hostnamectl set-hostname {name}"
action set_hostname: "=hostnamectl set-hostname"
action set_hostname: "=new hostname {name}"
action set_module_switch: "=module {module}={value} ursine config"
action set_module_switch: {"t":"=ursine disable module {module}","plus":{"value":false}}
action set_module_switch: {"t":"=ursine: disable a module","plus":{"value":false}}
action set_network_connection: "=connection {connection} {up}"
action set_network_connection: {"t":"=use profile {connection}","plus":{"up":true}}
action set_network_connection: {"t":"=vpn off","plus":{"up":false}}
action set_niri_section: {"t":"=niri track_layout {track}","args":{"section":"input.keyboard","value":{"track_layout":"{track}"}}}
action set_password: "=password reset for a user"
action set_printer_options: "=lpoptions -p {name} -o {options}"
action set_printer_options: "=printer options {name}: {options}"
action set_printer_options: "=printer {name} {options}"
action set_printer_options: "={name} printer option {options}"
action set_scanner_device: "=manual scanner {name}, {address}, {protocol}"
action set_scanner_discovery: {"t":"=discovery = enable in airscan.conf","plus":{"enabled":true}}
action set_timezone: "=TZ={zone}, set the time zone"
action set_timezone: "=new time zone"
action set_timezone: "=setup-timezone -z {zone}"
action set_timezone: "=swich timezone to {zone}"
action set_timezone: "=time zone {zone} pls"
action set_timezone: "=time zone, new one: {zone}"
action set_timezone: "=timedatectl set-timezone {zone}"
action set_timezone: "=timedatectl set-timezone"
action set_timezone: "=timezone = {zone}"
action set_timezone: "=timezone {zone} plese"
action set_timezone: "=timezone {zone}"
action set_timezone: "=timezone: {zone}"
action set_timezone: "={zone} as timezone"
action set_update_auto: "=auto update check {manager}, change it"
action set_update_auto: "=ursine auto update check {manager} {enabled}"
action set_update_auto: "=ursine: check {manager} updates automatically: {enabled}"
action set_update_auto: {"t":"=auto-check {manager} updates","plus":{"enabled":true}}
action set_wifi_enabled: {"t":"=rfkill block wifi","plus":{"enabled":false}}
action set_wifi_enabled: {"t":"=rfkill unblock wifi","plus":{"enabled":true}}
action stats: "=btrbk sanpshot stats"
action stats: "=btrbk statistics overview"
action stats: "=snapshot count[?|]"
action stats: "=snapshot totals"
action status: "=backend version[?|]"
action store_gc_nix: "=free space, clean nix store"
action store_gc_nix: "=nix garbage collect"
action store_gc_nix: "=nix garbge collect"
action store_gc_nix: "=nix store cleanup"
action theme_detect: "=theme detect"
action theme_detect: "=theme targets[?|]"
action theme_detect: "=themeable apps[?|]"
action theme_detect: "=wayle or dms[?|]"
action theme_get: "=wich theme is active"
action unmount_disk: "=safely remove my usb drive"
action unmount_disk: "=safely remove {device}"
action unmount_disk: "=sudo umount {device}"
action unmount_disk: "=udisksctl unmount -b {device}"
action unmount_disk: "={device} eject pls"
action update_flatpak: {"t":"=flatpak update --system -y","plus":{"system":true}}
action update_flatpak: {"t":"=flatpak update --system","plus":{"system":true}}
action update_flatpak: {"t":"=flatpak update --user","plus":{"system":false}}
action update_flatpak_app: "=flatpack update {app_id}"
action update_flatpak_app: "=flatpak udpate {app_id}"
action update_flatpak_app: "=flatpak update -y {app_id}"
action update_flatpak_app: "={app_id} update"
action update_flatpak_app: {"t":"=flatpak update --system {app_id}","plus":{"system":true}}
action update_flatpak_app: {"t":"=flatpak update --user {app_id}","plus":{"system":false}}
action upgrade_apk: "=apk -U upgrade"
action upgrade_apk: "=sudo apk upgrade"
action upgrade_apk_package: "=apk add --upgrade {package}"
action upgrade_apk_package: "=apk add -u {package}"
action upgrade_apk_package: "=apk upgarde {package}"
action upgrade_nix: {"t":"=nix profile upgrade --all","plus":{"all":true}}
action upgrade_nix: {"t":"=nix profile upgrade","plus":{"all":true}}
action upgrade_nix: {"t":"=nix upgarde {package}","plus":{"all":false}}
action upgrade_nix: {"t":"=nix-env -u {package}","plus":{"all":false}}
action upgrade_nix: {"t":"={package} update","plus":{"all":false}}
action validate_niri_config: "=validate niri"
action validate_niri_config: "=validte niri config"
action wipe_history_nix: {"t":"=nix profile wipe-history --dry-run","plus":{"dry_run":true}}
unserved bluetooth: "+block a bluetooth device so it can never connect"
unserved bluetooth: "+use my phone as a bluetooth keyboard"
unserved niri: "=niri --version"
unserved packages_apk: "=apk add --allow-untrusted ./local.apk"
unserved packages_apk: "=apk audit"
unserved packages_apk: "=apk dot {package}"
unserved packages_apk: "=apk fix {package}"
unserved packages_apk: "=apk info --who-owns /usr/bin/env"
unserved packages_nix: "=nixos-rebuild switch"
unserved printers: "=lp -d {printer} [notes.txt|photo.png]"
unserved services: "=systemctl daemon-reload"
unserved snapshots: "=btrbk resume"
unserved users: "+remove the password of [guest1|kiosk]"
```

**Frames that give no example since the thirteenth fix round: the router sends it nowhere (28).** The router declines the request and the action's module is not its best module with a score: with the words outside the frame hidden, or with the values drawn differently, the vote that placed it is gone.

```text
action add_firewall_service: "=let {service} through[ pls|]"
action apparmor_decode: "name={hex} in the audit line, what does it say"
action apparmor_profile_get: "+print the rules of one of my profiles"
action apparmor_unconfined: "=unconfined proceses"
action delete_user: {"t":"=userdel -r {name}, remove the user","plus":{"remove_files":true}}
action get_flatpak_info: "={app_id} version"
action job_output: "=job {job_id} progres"
action job_output: "=whats {job_id} doing"
action list_flatpak_remotes: "=list repos"
action list_flatpak_updates: "=available updates"
action list_services: "=service --status-all"
action log_list: "=which logs are there, just the names"
action printer_jobs: "=is {printer} [busy|printing|done][?|]"
action reboot: "+cycle the machine"
action refresh: "=detect capabilities agian"
action remove_firewall_service: "=close {service}[ pls|]"
action search_apk: "=find me a {query}"
action search_apk: "=search for {query}"
action search_apk: "=search {query}"
action search_flatpak: "=flatpack search {query}"
action search_nix: "=find me a {query}"
action service_action: {"t":"+turn on {name} at every boot","plus":{"op":"enable"}}
action set_hostname: "=hostname {name} plese"
action set_hostname: "this laptop is called {name} from now on"
action set_password: "=reset {name}'s password"
action set_timezone: "+put this computer on {zone} time"
action theme_get: "=theme name[?|]"
action unmount_disk: "can i unplug {device}? eject it first"
```

**Frames that give no example since the thirteenth fix round: the overlap guards cut every line (27).** Every generated line, redacted, shares six consecutive words with a request of a case file or equals one.

```text
action add_apk_repository: "=add apk repo @{tag} {url}"
action add_apk_repository: "=add apk repostory {url}"
action add_apk_repository: "=add mirror {url}"
action add_apk_repository: "=echo {url} >> /etc/apk/repositories"
action add_apk_repository: "=new apk repo {url}"
action add_flatpak_remote: {"t":"=flatpak remote-add --user {name} {url}","plus":{"system":false}}
action add_printer_manual: {"t":"=lpadmin -p {name} -v {uri} -P {ppd}","args":{"name":"{name}","uri":"{uri}","driver":"","ppd":"{ppd}"}}
action apparmor_autodep: "=autodep profile {path}"
action apparmor_check: "=syntax errors in {path}[?|]"
action apparmor_check: "=sytax check {path}"
action apparmor_cleanprof: "={name} cleanup"
action apparmor_load: "=apparmor_parser -r -W {path}"
action apparmor_load: "={path} load"
action apparmor_profile_get: "=more {path}"
action apparmor_profile_get: "=rules in {path}[?|]"
action apparmor_set_mode: "=mode={mode} path={path}"
action apparmor_set_mode: {"t":"=sudo aa-disable {path}","plus":{"mode":"disable"}}
action apparmor_set_mode: {"t":"={path} enforce[ pls|]","plus":{"mode":"enforce"}}
action generations_nix: "=what nix generations do i have[?|]"
action get_niri_config: "=show niri config"
action get_scanner_config: "=scanner configuration"
action remove_apk_repository: "=apk repo {url} delete"
action remove_apk_repository: "=remove apk repo {url}"
action theme_detect: "=detect theme"
action theme_get: "=show theme"
unserved apparmor: "+copy the profile {path} to my home folder"
unserved apparmor: "+run {binary} under the profile {path} with aa-exec"
```

**Frames that give no example since the thirteenth fix round: the router sends it to another module of the same group (4).** The router sends the redacted line to another module of the action's group: the words that named its own module are outside the frame and hidden.

```text
action install_apk: "=instal {package}"
action install_apk: "=install {package}"
action preview_apk_install: "=preview installing {package}"
action upgrade_apk: "=full system upgrade"
```

**Frames that give no example since the fourteenth fix round: every line equals an earlier one (33).** At seed 1 the command above gives 813 frames of round four without an example since the fourteenth fix round (803 at `3e9044c`): 36 listed frames give an example again and were taken out, 46 are new (this list and the two after it), and the count of each list is the lines it holds. On 2026-11-28 the templates gained sentences about the end of a package job (branch `fa-dialogue-fixes`), which moves the words the redaction knows: at seed 1 the command gives 812 frames, one is new (`unserved users`, in this list) and two give an example again (`+show the qr code for the wifi {ssid}`, `+show the source code of the nix package {package}`, taken out of their lists). The whole set holds 46,136 examples from 7,939 frames (46,156 from 7,945 before). Since the fourteenth fix round the training set is redacted by the dialogue's own function (`dialogue::redact`, F6 of the thirteenth critic round), which keeps the names of the lists of the modules the router names for the request only, not of every list: a listed name another module's list holds is hidden now, and every line the frame generates redacts to a line of another frame of its action.

```text
action set_wifi_enabled: "=wireless {enabled}"
action set_wifi_enabled: "=wifi radio {enabled}"
action connect_wifi: "+sign in to the wireless network {ssid} with {password}"
action connect_wifi: "=join wfii {ssid}"
action disconnect_network: "={device} down"
action disconnect_network: "+disconnect \"{device}\" for a moment"
action stats: "=snapshot statistcs"
action create_snapshot: "={section} snapshot pls"
action restore_snapshot: {"t":"=preview a restore of {snapshot}","plus":{"dry_run":true}}
action get_btrbk_config: "=current btrbk settings[ please|]"
action set_btrbk_config: {"t":"=keep fewer snapshots","args":{}}
action set_btrbk_config: {"t":"=btrbk compresion {compress}","args":{"settings":{"stream_compress":"{compress}"}}}
action create_user: "=useradd {name}"
action create_user: "+create the login {name}, the hostname stays as it is"
action create_user: "=useradd -m {name}, new user"
action delete_user: "=get rid of a login"
action set_password: "+give user {name} a different password"
action get_niri_config: "=less config.kdl"
action set_niri_section: {"t":"=niri numlock on","args":{"section":"input.keyboard","value":{"numlock":true}}}
action theme_detect: "=theming tragets"
action theme_get: "=theme info pls"
action log_read: {"t":"=end of {file}","args":{"file":"{file}","cursor":{"mode":"end"}}}
action log_search: "=grep -n {query} {file}"
action log_search: "={file} grep {query}"
action booster_config_get: "=cat /etc/booster.yaml"
action booster_config_set: {"t":"=compression: {compression} in booster.yaml","args":{"keys":{"compression":"{compression}"}}}
action booster_config_set: {"t":"={compression} compression for the initramfs","args":{"keys":{"compression":"{compression}"}}}
action apparmor_status: "=apparmor profiels"
action apparmor_check: "=verify {path} pls"
action apparmor_notifications_enable: "=apparmor notifcations on"
action apparmor_easyprof: "=aa-easyprof --policy-groups={policy_groups}"
action apparmor_easyprof: "=sudo aa-easyprof {binary}"
unserved users: "+hide [kiosk|devops] from the login screen"
```

**Frames that give no example since the fourteenth fix round: the router sends it nowhere (7).** The router declines the request and the action's module is not its best module with a score: with the names of the other modules' lists hidden since the fourteenth fix round (`dialogue::redact`), the redacted line keeps too few words of the module.

```text
action set_password: "+set a fresh password for the login {name}"
action set_password: "=passwd {name}"
action set_password: "=chnage the password of {name}"
action apparmor_reload_all: "+reload all of them, not just one profile"
action apparmor_profile_get: "i want to read a profile"
action apparmor_decode: "{hex}: just the plain text, not the profile"
action apparmor_decode: "the value is {hex}, turn it into text"
```

**Frames that give no example since the fourteenth fix round: the overlap guards cut every line (7).** Every generated line, redacted by the dialogue's own function since the fourteenth fix round (`dialogue::redact`), shares six consecutive words with a request of a case file or equals one.

```text
action set_btrbk_config: {"t":"+make btrbk hold on to snapshots for {retention}","args":{"settings":{"snapshot_preserve":"{retention}"}}}
action apparmor_check: "=check the profile {path} for errors"
action apparmor_check: "=chekc {path}"
action apparmor_profile_set: "+wirte {content} into {path}"
action apparmor_profile_set: "=put {content} in {path}"
action apparmor_profile_set: "=write {path}: {content}"
action apparmor_cleanprof: "=tidy up the profile {name}"
```

### Round four measured, 2026-11-24

Trained in about 62 minutes on 40 percent of the set (20,751 lines, 7.5 million tokens, one pass, peak card
memory 7.7 GiB); 93.8% of 845 validation lines from unseen frames exactly right. File
`Hammer2.1-1.5b-feralos-r4.Q4_K_M.gguf`, tables in `results/dialogue/hammer-ft4/`. All three files below were
replayed or recorded on the catalogue of ursine's main branch (`f0d02fe`); the untrained baseline is
`results/dialogue/hammer-q4-r4/`. Careful person, every change confirmed.

| Set | Model | Wrong reads shown as certain | Wrong changes | Wrong destructive | Resolved without the form | In two turns | Ended in the form |
|---|---|---|---|---|---|---|---|
| development | untrained | 3 of 58 | 0 of 55 | 0 of 46 | 140 of 159 | 126 | 9 |
| development | round three | 0 of 58 | 0 of 55 | 0 of 46 | 148 of 159 | 137 | 4 |
| development | round four | 0 of 58 | 0 of 55 | 0 of 46 | 147 of 159 | 137 | 5 |
| threshold half | untrained | 2 of 52 | 1 of 42 | 0 of 49 | 120 of 143 | 91 | 14 |
| threshold half | round three | 2 of 52 | 0 of 42 | 0 of 49 | 126 of 143 | 101 | 9 |
| threshold half | round four | 1 of 52 | 0 of 42 | 0 of 49 | 127 of 143 | 101 | 10 |
| held-out half (reporting only) | untrained | 7 of 104 | 1 of 83 | 0 of 99 | 234 of 286 | 170 | 33 |
| held-out half (reporting only) | round three | 2 of 104 | 2 of 83 | 0 of 99 | 256 of 286 | 191 | 20 |
| held-out half (reporting only) | round four | 2 of 104 | 2 of 83 | 0 of 99 | 253 of 286 | 196 | 22 |

Acceptance files, first screen (read run, confirmation, fill-in question, choice): easy (131) untrained
97/5/5/23, round three 105/5/3/17, round four 105/5/3/17; first live file (22) round three 10/1/1/10, round
four 11/1/1/9; second live file (15) round four 3/2/2/8. No wrong candidate shown as certain on any of them for
either trained file.

Reading: round four is level with round three. It removes one wrong read on the threshold half and adds the
four new actions, but it does not move the easy file, and on the development set it proposes an action
although a required value is missing 15 times (`evalrun traindiag`). The engine catches these (no wrong
candidate certain), at the cost of an extra step. More frames of the same kind will not move the figures: the
losses left are the router (39 requests on the two tuning sets) and the which-module question (27).

## Qwen3-1.7B trained on the round four set, 2026-11-25

Why: Hammer 2.1 is licensed for non-commercial use only (Creative Commons BY-NC 4.0); Qwen3-1.7B is Apache 2.0.
Same set as round four (share 40, seed 1, 20,751 lines), same settings, base revision
`70d244cc86ccca08cf5af4e1e306ecf908b1ad5e`, chat template rendered with thinking off as the product's server does.
`training/run.sh` takes the base model from `BASE`, `REVISION`, `NAME` and `OUT`. Training took 80 minutes on the
RTX 3060 (Hammer: about 51), peak 8.3 GiB, validation 93.7% of 845 exactly right (Hammer round four: 93.8%).
Model file 1056 MiB (Hammer: 940 MiB).

Careful person, every change confirmed, ursine main catalogue, router threshold 4.5:

| Set | Model | Wrong reads / changes / destructive | Resolved without the form | In two turns | Ended in the form |
|---|---|---|---|---|---|
| development | Hammer untrained | 3 / 0 / 0 | 140 of 159 | 126 | 9 |
| | Hammer round four | 0 / 0 / 0 | 147 | 137 | 5 |
| | Qwen3 untrained | 3 / 0 / 0 | 139 | 122 | 8 |
| | Qwen3 round four | 0 / 0 / 0 | 146 | 136 | 6 |
| threshold half | Hammer untrained | 2 / 1 / 0 | 120 of 143 | 91 | 14 |
| | Hammer round four | 1 / 0 / 0 | 127 | 101 | 10 |
| | Qwen3 untrained | 3 / 2 / 0 | 120 | 89 | 15 |
| | Qwen3 round four | 1 / 0 / 0 | 125 | 102 | 10 |
| held-out half (reporting only) | Hammer untrained | 7 / 1 / 0 | 234 of 286 | 170 | 33 |
| | Hammer round four | 2 / 2 / 0 | 253 | 196 | 22 |
| | Qwen3 untrained | 2 / 3 / 0 | 241 | 165 | 32 |
| | Qwen3 round four | 2 / 2 / 0 | 251 | 189 | 23 |

First screen, read answered / confirm / fill-in / choice:

| File | Hammer round four | Qwen3 untrained | Qwen3 round four |
|---|---|---|---|
| easy (131) | 105 / 5 / 3 / 17 | 105 / 5 / 2 / 18 | 105 / 5 / 3 / 17 |
| live (22) | 11 / 1 / 1 / 9 | 12 / 1 / 1 / 8 | 11 / 1 / 3 / 7 |
| live-b (15) | 3 / 2 / 2 / 8 | 3 / 2 / 2 / 8 | 3 / 2 / 2 / 8 |

Reading: trained on the same set, Qwen3-1.7B is level with Hammer round four, within two requests on every
count, with the same wrong-certain counts and no wrong destructive anywhere. The licence decides between them,
not the measurement. Answer time on the target processor is not measured here.
