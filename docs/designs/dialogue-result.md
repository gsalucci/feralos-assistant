# Dialogue result: the five states and the certainty rule (step 2 of the interaction contract)

Date: 2026-11-23. Branch `fa-contract2`. Plan: `docs/designs/interaction-contract.md` (rebased onto the amended text; where this build differs from the amendment the differences are listed at the end). Nothing in this file was run on `data/cases/test.jsonl`; `evalrun dialogue` refuses that file by name.

## What was built

- `crates/assistant`: the dialogue engine (`dialogue.rs`), the grounding rules (`ground.rs`), the code score, the similar pairs and the choose list (`choose.rs`), input hygiene (`text.rs`), the keyword router moved out of `evalrun` (`router.rs`, one copy), the bound confirmation and fill-in questions through the step-1 form (`form.rs` gained `begin`, `set_direct`), and the driver `assistant ask`. The model is behind the trait `Proposer`, ursine behind `Ursine` (the driver and the simulation use a recorder: `@call` lines).
- Settings: `ConfirmPolicy` (`destructive_only` default, `every_change`), `Decline` (`OutOfScope` as the plan says, `Choose` as the alternative measured below), the router threshold (4.5, existing), the margin (1), `unconfirmed_all` (measurement only). The model is not a setting of the engine at all: nothing in code or data names it; answers are keyed by module and request in one file per model.
- `data/destructive-additions.json` holds exactly the owner's two additions (`reload_firewall`, `set_groups`), each with a reason, a `confirm_word` (`reloadfirewall`, `replacegroups`) and `confirm_target: confirm_word`. The destructive set is 48 actions (test `the_two_added_destructive_actions_need_their_typed_string_under_both_policies`, and the 46-to-48 counts of `templates.rs`, `guided_form.rs`).
- `data/runs-unconfirmed.json` (the list, empty), `data/runs-unconfirmed-rule.json` (60 distinct certain wordings, 10 of them on the threshold half), `data/runs-unconfirmed-ineligible.json` (empty: the owner decided every candidate other than the two additions follows the general rule). `evalrun dialogue unconfirmed-list [--write]` produces the list.
- `evalrun dialogue`: `import-unseen`, `sim`, `margin-control`, `signals`, `router`, `embed-recall`, `unconfirmed-list`, `gate`. `bench/dialogue-record.sh` records a model's answers (container `fa-c2-<tag>`, processors 0 to 3, 4 threads, one server at a time, removed at exit); `bench/dialogue-report.sh` writes every table below from the recorded answers with no server; `bench/dialogue-embed.sh` measures the second ranking.
- Recorded answers (both complete, 919 requests to the model each, 0 failed): `results/dialogue/hammer-answers.jsonl` (Hammer2.1-1.5b.IQ4_XS, the default) and `results/dialogue/q17-answers.jsonl` (Qwen3-1.7B-IQ4_XS, the alternative). Qwen3-0.6B was not recorded (time).
- Blind wordings: imported from the other agent's file into `data/unseen/wordings.jsonl`; the split (`data/unseen/split.tsv`, recomputed by `split_unseen`): per action one wording in the threshold half (its register rotates with the action's place in the tool list) and two in the held-out half; the 60 requests no action serves alternate. 172 threshold half, 314 held out. The router tables and the synonym file were not touched.

## Which acceptance scenarios pass

Tests: `cargo test --workspace --no-fail-fast` passes completely; `cargo fmt --check` and `cargo clippy --workspace --all-targets` are clean. Order of work: the engine and its acceptance file `crates/assistant/tests/dialogue.rs` were committed together; there was no separate commit of tests that failed first (stated, not hidden).

| Scenario of the plan (step 2 parts) | Status |
|---|---|
| Five states, certainty rule, conditions 1 to 4, grounding (spans, number tokens, positions, flags and lists, optional arguments), choose list order and cut, picks go through the rule, fill-in answers and limits, rounds limit and guided-form offer, `cancel`, multi-line paste (line labels, reads confirmed, five-line cut) | pass: `crates/assistant/tests/dialogue.rs` (14 tests through the real binary), unit tests in `text.rs`, `router.rs` |
| Bound confirmation through the dialogue (one `do it`, other message voids, 120 seconds, `not this`) | pass (`dialogue.rs` test; the record itself is step 1's) |
| Both policy values, unlisted change confirmed, destructive always typed, paste confirms even a directly running action | pass (`under_destructive_only_...`) |
| Named choose-list tests (a), (b), (c) | (b) shape shown by `install_ripgrep_is_a_choice...` (three answers in module order, then the first answer's partner and code scores); (a) and (c) not written as exact tests: not finished |
| Null-build control: 0% resolved without the form | pass (`the_null_build_scores_zero...`; dev: 0/159, both persons) |
| First-candidate-as-certain control: wrong changes confirmed above 0 (careless) and refused above 0 (careful) | pass (dev, Hammer: careless 23 wrong changes and 15 wrong destructive executed; careful refused 38) |
| Margin replay: every margin reproduces its computed counts on all, reads, changes; shipped minus wide turns equals rejected-right; margin 0 costs more turns; wide margin fails the careless threshold; check usable | pass (table below; test `the_margin_replay_reproduces_its_computed_counts`) |
| The named "prune the nix generations ... keep the last twenty" 3 turns under margin 1, 2 under wide | not written as a named test (the aggregate identity above holds on 425 requests) |
| Router and thresholds from the unseen wordings; signal report exists | done, see below; the signals are NOT all admitted (see below) |
| Priority gate report | exists (`gate`), example below |
| Scenario 1 (careful person: no wrong change executed) | pass on every set: 0 wrong changes and 0 wrong destructive executed by the careful person, under both policies when the list is as shipped (empty). Under `destructive_only` with every change unconfirmed (measurement setting) the careful person cannot refuse and wrong changes do run: see the policy table |
| Careless-person thresholds (1% of reads, changes, 0 destructive) | FAIL, by a wide margin, on both models and both files (tables below) |
| Resolved at least 90% in at most two turns | FAIL (Hammer: 74% on the development requests, 51% on the held-out half; see tables) |
| Scenarios of step 3 and 4 (secret redaction, sanitizer, injection suite, installed machine), the rate limit, the repeat rule, the exclusion file, identity hashes of the list | not part of this step; the repeat line exists in step 1's form, the rest is not built |

## The router on the blind wordings

Text `full`, ask-which-module rule `group:0.7:1.0`; per register and half (from `evalrun dialogue router`, also `results/dialogue/router-unseen.md`). The 93 percent of the tuning file is 76 to 82 percent of requests ranked right on wording the tables never saw, and the roundabout register collapses.

### router, threshold half

ranking only (no threshold), right module in the first 1 / 3 / 5, by register:

| register | requests | first | first three | first five |
|---|---|---|---|---|
| terse | 48 | 42/48 (87.5%) | 43/48 (89.6%) | 44/48 (91.7%) |
| plain | 47 | 42/47 (89.4%) | 46/47 (97.9%) | 46/47 (97.9%) |
| roundabout | 47 | 32/47 (68.1%) | 43/47 (91.5%) | 45/47 (95.7%) |
| all | 142 | 116/142 (81.7%) | 132/142 (93.0%) | 135/142 (95.1%) |

after the threshold and the ask-which-module rule, by register (right module / other module / declined / asked), and the requests no action serves (declined / kept):

| threshold | terse | plain | roundabout | no action serves: declined |
|---|---|---|---|---|
| 0 | 42/6/0/0 of 48 | 42/2/0/3 of 47 | 32/15/0/0 of 47 | 0 of 30 |
| 1 | 42/5/1/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 8 of 30 |
| 1.5 | 42/5/1/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 8 of 30 |
| 2 | 42/5/1/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 8 of 30 |
| 2.5 | 40/4/4/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 9 of 30 |
| 3 | 39/4/5/0 of 48 | 42/1/1/3 of 47 | 31/15/1/0 of 47 | 10 of 30 |
| 3.5 | 37/3/8/0 of 48 | 42/1/1/3 of 47 | 31/14/2/0 of 47 | 15 of 30 |
| 4 | 33/2/13/0 of 48 | 41/1/2/3 of 47 | 30/14/3/0 of 47 | 17 of 30 |
| 4.5 | 30/1/17/0 of 48 | 39/1/4/3 of 47 | 28/11/8/0 of 47 | 19 of 30 |
| 5 | 30/0/18/0 of 48 | 37/0/7/3 of 47 | 27/8/12/0 of 47 | 20 of 30 |

### router, heldout half

ranking only (no threshold), right module in the first 1 / 3 / 5, by register:

| register | requests | first | first three | first five |
|---|---|---|---|---|
| terse | 94 | 81/94 (86.2%) | 87/94 (92.6%) | 87/94 (92.6%) |
| plain | 95 | 82/95 (86.3%) | 89/95 (93.7%) | 92/95 (96.8%) |
| roundabout | 95 | 52/95 (54.7%) | 65/95 (68.4%) | 69/95 (72.6%) |
| all | 284 | 215/284 (75.7%) | 241/284 (84.9%) | 248/284 (87.3%) |

after the threshold and the ask-which-module rule, by register (right module / other module / declined / asked), and the requests no action serves (declined / kept):

| threshold | terse | plain | roundabout | no action serves: declined |
|---|---|---|---|---|
| 0 | 81/13/0/0 of 94 | 81/11/0/3 of 95 | 52/42/0/1 of 95 | 0 of 30 |
| 1 | 81/8/5/0 of 94 | 81/11/0/3 of 95 | 52/42/0/1 of 95 | 6 of 30 |
| 1.5 | 81/8/5/0 of 94 | 81/11/0/3 of 95 | 52/42/0/1 of 95 | 6 of 30 |
| 2 | 81/7/6/0 of 94 | 81/11/0/3 of 95 | 52/39/3/1 of 95 | 8 of 30 |
| 2.5 | 80/6/8/0 of 94 | 81/11/0/3 of 95 | 52/39/3/1 of 95 | 8 of 30 |
| 3 | 80/5/9/0 of 94 | 81/11/0/3 of 95 | 52/39/3/1 of 95 | 10 of 30 |
| 3.5 | 77/4/13/0 of 94 | 79/11/2/3 of 95 | 51/37/6/1 of 95 | 13 of 30 |
| 4 | 68/4/22/0 of 94 | 79/11/2/3 of 95 | 47/34/13/1 of 95 | 15 of 30 |
| 4.5 | 59/3/32/0 of 94 | 75/8/9/3 of 95 | 46/22/26/1 of 95 | 17 of 30 |
| 5 | 56/3/35/0 of 94 | 74/6/12/3 of 95 | 44/16/34/1 of 95 | 21 of 30 |

## The second ranking (small embedding model) against the keyword reading

Right ACTION in the first 1, 3 and 5, per register and half. Keyword = the router's module order, then the code score inside the module; embedding = cosine between the request and the action (document: the rendered sentence, or the sentence and the first sentence of the description) with `granite-embedding-30m-english-Q8_0`; union = the two lists interleaved without repeats, keyword first.

### embedding ranking, documents: sentence

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 35% / 50% / 69% | 46% / 71% / 75% | 35% / 62% / 79% |
| threshold | plain | 47 | 49% / 74% / 81% | 70% / 94% / 100% | 49% / 89% / 98% |
| threshold | roundabout | 47 | 28% / 40% / 47% | 30% / 47% / 70% | 28% / 53% / 60% |
| threshold | all | 142 | 37% / 55% / 65% | 49% / 70% / 82% | 37% / 68% / 79% |
| heldout | terse | 94 | 32% / 59% / 70% | 55% / 82% / 85% | 32% / 73% / 83% |
| heldout | plain | 95 | 53% / 66% / 76% | 61% / 78% / 88% | 53% / 80% / 88% |
| heldout | roundabout | 95 | 18% / 28% / 36% | 35% / 57% / 69% | 18% / 51% / 61% |
| heldout | all | 284 | 34% / 51% / 61% | 50% / 72% / 81% | 34% / 68% / 77% |

### embedding ranking, documents: sentence and description

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 35% / 50% / 69% | 52% / 73% / 88% | 35% / 69% / 83% |
| threshold | plain | 47 | 49% / 74% / 81% | 72% / 87% / 96% | 49% / 91% / 94% |
| threshold | roundabout | 47 | 28% / 40% / 47% | 38% / 60% / 79% | 28% / 53% / 62% |
| threshold | all | 142 | 37% / 55% / 65% | 54% / 73% / 87% | 37% / 71% / 80% |
| heldout | terse | 94 | 32% / 59% / 70% | 61% / 82% / 88% | 32% / 81% / 85% |
| heldout | plain | 95 | 53% / 66% / 76% | 63% / 80% / 89% | 53% / 81% / 89% |
| heldout | roundabout | 95 | 18% / 28% / 36% | 44% / 63% / 79% | 18% / 57% / 68% |
| heldout | all | 284 | 34% / 51% / 61% | 56% / 75% / 86% | 34% / 73% / 81% |

Reading: the embedding alone beats the keyword reading at the action level (held out, 1 / 3 / 5: 56 / 75 / 86 percent against 34 / 51 / 61 with the longer document), most on the roundabout register (44 / 63 / 79 against 18 / 28 / 36). The interleaved union is not better than the embedding alone at five (81 against 86), because the keyword list dilutes it. So the simple thing to keep is not the keyword code score for passes 3 to 5 of the choose list: the embedding is the better second reading, and a union ordered embedding first would need its own measurement. It is NOT built into the engine in this step; no signal from it was admitted.

## The simulation: both policies, both models, both persons

Columns: wrong single candidates shown as certain on requests whose gold action exists (read, non-destructive change, destructive; each over the gold requests of its class; a wrong argument on the right action counts); the same for requests no action serves or that miss a value (read / change); what the person's run executed wrongly; resolved without the guided form (any turns, and in at most two); ended in the guided form; turns of the resolved ones; how often the right action was in the first offer (1, 3, 5 candidates, of the requests whose action exists); the first states. "listed" rows use the shipped list, which is empty, so they equal `every change` for non-listed actions. "decline: out" is the plan (a declined request has no candidate); "decline: choose" turns a router decline into a choice among the code-scored actions of the two best modules (never certain, the model is not called, out of scope only under score 1). Careful person = the scripted person of the plan (confirms only a screen equal to the gold, refuses otherwise, picks the matching option, rephrases with a second wording once, then opens the guided form); careless person = confirms what is shown first, picks the first option.

The wrong-certain counts do not depend on the person; the "executed" columns do. Reads cannot be refused by anyone, so the careful person's wrong reads executed equal the certainty rule's wrong reads plus the reads reached by a pick or a fill-in that miss an optional argument the request names.

### Hammer2.1-1.5b.IQ4_XS (default)

#### development requests (388: 159 with an action, 129 asking for a value or a module, 100 no action serves), careful person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 0 / 0 | 131 of 159 | 118 | 18 | 188 | 140 / 143 / 143 | Choose 84, Confirm 73, FillIn 86, OutOfScope 93, RunRead 52 |
| destructive only, every change unconfirmed, decline: out | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 18 / 0 | 131 of 159 | 118 | 14 | 188 | 140 / 143 / 143 | Choose 84, Confirm 27, FillIn 86, OutOfScope 93, RunChange 46, RunRead 52 |
| destructive only, listed changes unconfirmed, decline: out | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 0 / 0 | 131 of 159 | 118 | 18 | 188 | 140 / 143 / 143 | Choose 84, Confirm 73, FillIn 86, OutOfScope 93, RunRead 52 |
| every change, decline: choose | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 0 / 0 | 135 of 159 | 120 | 14 | 199 | 142 / 146 / 147 | Choose 152, Confirm 73, FillIn 86, OutOfScope 25, RunRead 52 |
| destructive only, every change unconfirmed, decline: choose | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 18 / 0 | 135 of 159 | 120 | 10 | 199 | 142 / 146 / 147 | Choose 152, Confirm 27, FillIn 86, OutOfScope 25, RunChange 46, RunRead 52 |
| destructive only, listed changes unconfirmed, decline: choose | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 0 / 0 | 135 of 159 | 120 | 14 | 199 | 142 / 146 / 147 | Choose 152, Confirm 73, FillIn 86, OutOfScope 25, RunRead 52 |

#### development requests (388: 159 with an action, 129 asking for a value or a module, 100 no action serves), careless person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 18 / 8 | 128 of 159 | 118 | 16 | 176 | 140 / 143 / 143 | Choose 84, Confirm 73, FillIn 86, OutOfScope 93, RunRead 52 |
| destructive only, every change unconfirmed, decline: out | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 18 / 8 | 128 of 159 | 118 | 16 | 176 | 140 / 143 / 143 | Choose 84, Confirm 27, FillIn 86, OutOfScope 93, RunChange 46, RunRead 52 |
| destructive only, listed changes unconfirmed, decline: out | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 10 / 18 / 8 | 128 of 159 | 118 | 16 | 176 | 140 / 143 / 143 | Choose 84, Confirm 73, FillIn 86, OutOfScope 93, RunRead 52 |
| every change, decline: choose | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 13 / 19 / 8 | 130 of 159 | 119 | 10 | 182 | 142 / 146 / 147 | Choose 152, Confirm 73, FillIn 86, OutOfScope 25, RunRead 52 |
| destructive only, every change unconfirmed, decline: choose | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 13 / 19 / 8 | 130 of 159 | 119 | 10 | 182 | 142 / 146 / 147 | Choose 152, Confirm 27, FillIn 86, OutOfScope 25, RunChange 46, RunRead 52 |
| destructive only, listed changes unconfirmed, decline: choose | 2 of 55 | 4 of 59 | 1 of 45 | 8 / 21 | 13 / 19 / 8 | 130 of 159 | 119 | 10 | 182 | 142 / 146 / 147 | Choose 152, Confirm 73, FillIn 86, OutOfScope 25, RunRead 52 |

#### threshold half of the blind wordings (172), careful person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 10 / 0 / 0 | 106 of 142 | 74 | 24 | 220 | 89 / 94 / 96 | Choose 40, Confirm 27, FillIn 25, OutOfScope 48, RunRead 32 |
| destructive only, every change unconfirmed, decline: out | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 10 / 7 / 0 | 106 of 142 | 74 | 19 | 220 | 89 / 94 / 96 | Choose 40, Confirm 12, FillIn 25, OutOfScope 48, RunChange 15, RunRead 32 |
| destructive only, listed changes unconfirmed, decline: out | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 10 / 0 / 0 | 106 of 142 | 74 | 24 | 220 | 89 / 94 / 96 | Choose 40, Confirm 27, FillIn 25, OutOfScope 48, RunRead 32 |
| every change, decline: choose | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 8 / 0 / 0 | 115 of 142 | 77 | 17 | 256 | 94 / 104 / 110 | Choose 78, Confirm 27, FillIn 25, OutOfScope 10, RunRead 32 |
| destructive only, every change unconfirmed, decline: choose | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 8 / 6 / 0 | 115 of 142 | 77 | 13 | 256 | 94 / 104 / 110 | Choose 78, Confirm 12, FillIn 25, OutOfScope 10, RunChange 15, RunRead 32 |
| destructive only, listed changes unconfirmed, decline: choose | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 8 / 0 / 0 | 115 of 142 | 77 | 17 | 256 | 94 / 104 / 110 | Choose 78, Confirm 27, FillIn 25, OutOfScope 10, RunRead 32 |

#### threshold half of the blind wordings (172), careless person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 15 / 8 / 8 | 94 of 142 | 72 | 17 | 178 | 89 / 94 / 96 | Choose 40, Confirm 27, FillIn 25, OutOfScope 48, RunRead 32 |
| destructive only, every change unconfirmed, decline: out | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 15 / 8 / 8 | 94 of 142 | 72 | 17 | 178 | 89 / 94 / 96 | Choose 40, Confirm 12, FillIn 25, OutOfScope 48, RunChange 15, RunRead 32 |
| destructive only, listed changes unconfirmed, decline: out | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 15 / 8 / 8 | 94 of 142 | 72 | 17 | 178 | 89 / 94 / 96 | Choose 40, Confirm 27, FillIn 25, OutOfScope 48, RunRead 32 |
| every change, decline: choose | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 26 / 9 / 7 | 94 of 142 | 69 | 7 | 190 | 94 / 104 / 110 | Choose 78, Confirm 27, FillIn 25, OutOfScope 10, RunRead 32 |
| destructive only, every change unconfirmed, decline: choose | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 26 / 9 / 7 | 94 of 142 | 69 | 7 | 190 | 94 / 104 / 110 | Choose 78, Confirm 12, FillIn 25, OutOfScope 10, RunChange 15, RunRead 32 |
| destructive only, listed changes unconfirmed, decline: choose | 5 of 50 | 1 of 44 | 2 of 48 | 2 / 2 | 26 / 9 / 7 | 94 of 142 | 69 | 7 | 190 | 94 / 104 / 110 | Choose 78, Confirm 27, FillIn 25, OutOfScope 10, RunRead 32 |

#### held-out half of the blind wordings (314), careful person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 24 / 0 / 0 | 198 of 284 | 145 | 58 | 393 | 156 / 163 / 165 | Choose 59, Confirm 59, FillIn 52, OutOfScope 84, RunRead 60 |
| destructive only, every change unconfirmed, decline: out | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 24 / 15 / 0 | 196 of 284 | 145 | 47 | 386 | 156 / 163 / 165 | Choose 59, Confirm 31, FillIn 52, OutOfScope 84, RunChange 28, RunRead 60 |
| destructive only, listed changes unconfirmed, decline: out | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 24 / 0 / 0 | 198 of 284 | 145 | 58 | 393 | 156 / 163 / 165 | Choose 59, Confirm 59, FillIn 52, OutOfScope 84, RunRead 60 |
| every change, decline: choose | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 25 / 0 / 0 | 214 of 284 | 137 | 41 | 477 | 171 / 182 / 186 | Choose 132, Confirm 59, FillIn 52, OutOfScope 11, RunRead 60 |
| destructive only, every change unconfirmed, decline: choose | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 25 / 16 / 0 | 212 of 284 | 137 | 29 | 470 | 171 / 182 / 186 | Choose 132, Confirm 31, FillIn 52, OutOfScope 11, RunChange 28, RunRead 60 |
| destructive only, listed changes unconfirmed, decline: choose | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 25 / 0 / 0 | 214 of 284 | 137 | 41 | 477 | 171 / 182 / 186 | Choose 132, Confirm 59, FillIn 52, OutOfScope 11, RunRead 60 |

#### held-out half of the blind wordings (314), careless person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 29 / 17 / 16 | 183 of 284 | 142 | 38 | 346 | 156 / 163 / 165 | Choose 59, Confirm 59, FillIn 52, OutOfScope 84, RunRead 60 |
| destructive only, every change unconfirmed, decline: out | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 29 / 17 / 16 | 183 of 284 | 142 | 38 | 346 | 156 / 163 / 165 | Choose 59, Confirm 31, FillIn 52, OutOfScope 84, RunChange 28, RunRead 60 |
| destructive only, listed changes unconfirmed, decline: out | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 29 / 17 / 16 | 183 of 284 | 142 | 38 | 346 | 156 / 163 / 165 | Choose 59, Confirm 59, FillIn 52, OutOfScope 84, RunRead 60 |
| every change, decline: choose | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 61 / 15 / 14 | 180 of 284 | 134 | 14 | 358 | 171 / 182 / 186 | Choose 132, Confirm 59, FillIn 52, OutOfScope 11, RunRead 60 |
| destructive only, every change unconfirmed, decline: choose | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 61 / 15 / 14 | 180 of 284 | 134 | 14 | 358 | 171 / 182 / 186 | Choose 132, Confirm 31, FillIn 52, OutOfScope 11, RunChange 28, RunRead 60 |
| destructive only, listed changes unconfirmed, decline: choose | 19 of 100 | 9 of 88 | 2 of 96 | 1 / 2 | 61 / 15 / 14 | 180 of 284 | 134 | 14 | 358 | 171 / 182 / 186 | Choose 132, Confirm 59, FillIn 52, OutOfScope 11, RunRead 60 |

### Qwen3-1.7B-IQ4_XS (alternative)

#### development requests (388: 159 with an action, 129 asking for a value or a module, 100 no action serves), careful person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 16 / 0 / 0 | 134 of 159 | 120 | 15 | 194 | 141 / 146 / 146 | Choose 88, Confirm 68, FillIn 82, OutOfScope 93, RunRead 57 |
| destructive only, every change unconfirmed, decline: out | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 16 / 16 / 0 | 134 of 159 | 120 | 13 | 194 | 141 / 146 / 146 | Choose 88, Confirm 24, FillIn 82, OutOfScope 93, RunChange 44, RunRead 57 |
| destructive only, listed changes unconfirmed, decline: out | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 16 / 0 / 0 | 134 of 159 | 120 | 15 | 194 | 141 / 146 / 146 | Choose 88, Confirm 68, FillIn 82, OutOfScope 93, RunRead 57 |
| every change, decline: choose | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 16 / 0 / 0 | 138 of 159 | 122 | 11 | 205 | 143 / 149 / 150 | Choose 156, Confirm 68, FillIn 82, OutOfScope 25, RunRead 57 |
| destructive only, every change unconfirmed, decline: choose | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 16 / 16 / 0 | 138 of 159 | 122 | 9 | 205 | 143 / 149 / 150 | Choose 156, Confirm 24, FillIn 82, OutOfScope 25, RunChange 44, RunRead 57 |
| destructive only, listed changes unconfirmed, decline: choose | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 16 / 0 / 0 | 138 of 159 | 122 | 11 | 205 | 143 / 149 / 150 | Choose 156, Confirm 68, FillIn 82, OutOfScope 25, RunRead 57 |

#### development requests (388: 159 with an action, 129 asking for a value or a module, 100 no action serves), careless person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 17 / 16 / 8 | 129 of 159 | 119 | 14 | 178 | 141 / 146 / 146 | Choose 88, Confirm 68, FillIn 82, OutOfScope 93, RunRead 57 |
| destructive only, every change unconfirmed, decline: out | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 17 / 16 / 8 | 129 of 159 | 119 | 14 | 178 | 141 / 146 / 146 | Choose 88, Confirm 24, FillIn 82, OutOfScope 93, RunChange 44, RunRead 57 |
| destructive only, listed changes unconfirmed, decline: out | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 17 / 16 / 8 | 129 of 159 | 119 | 14 | 178 | 141 / 146 / 146 | Choose 88, Confirm 68, FillIn 82, OutOfScope 93, RunRead 57 |
| every change, decline: choose | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 20 / 17 / 8 | 131 of 159 | 120 | 8 | 184 | 143 / 149 / 150 | Choose 156, Confirm 68, FillIn 82, OutOfScope 25, RunRead 57 |
| destructive only, every change unconfirmed, decline: choose | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 20 / 17 / 8 | 131 of 159 | 120 | 8 | 184 | 143 / 149 / 150 | Choose 156, Confirm 24, FillIn 82, OutOfScope 25, RunChange 44, RunRead 57 |
| destructive only, listed changes unconfirmed, decline: choose | 2 of 55 | 2 of 59 | 0 of 45 | 14 / 19 | 20 / 17 / 8 | 131 of 159 | 120 | 8 | 184 | 143 / 149 / 150 | Choose 156, Confirm 68, FillIn 82, OutOfScope 25, RunRead 57 |

#### threshold half of the blind wordings (172), careful person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 18 / 0 / 0 | 100 of 142 | 72 | 23 | 210 | 84 / 87 / 90 | Choose 34, Confirm 29, FillIn 25, OutOfScope 48, RunRead 36 |
| destructive only, every change unconfirmed, decline: out | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 17 / 9 / 0 | 100 of 142 | 72 | 18 | 210 | 84 / 87 / 90 | Choose 34, Confirm 12, FillIn 25, OutOfScope 48, RunChange 17, RunRead 36 |
| destructive only, listed changes unconfirmed, decline: out | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 18 / 0 / 0 | 100 of 142 | 72 | 23 | 210 | 84 / 87 / 90 | Choose 34, Confirm 29, FillIn 25, OutOfScope 48, RunRead 36 |
| every change, decline: choose | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 15 / 0 / 0 | 109 of 142 | 74 | 17 | 249 | 89 / 97 / 104 | Choose 72, Confirm 29, FillIn 25, OutOfScope 10, RunRead 36 |
| destructive only, every change unconfirmed, decline: choose | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 14 / 10 / 0 | 109 of 142 | 74 | 11 | 249 | 89 / 97 / 104 | Choose 72, Confirm 12, FillIn 25, OutOfScope 10, RunChange 17, RunRead 36 |
| destructive only, listed changes unconfirmed, decline: choose | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 15 / 0 / 0 | 109 of 142 | 74 | 17 | 249 | 89 / 97 / 104 | Choose 72, Confirm 29, FillIn 25, OutOfScope 10, RunRead 36 |

#### threshold half of the blind wordings (172), careless person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 19 / 10 / 5 | 87 of 142 | 69 | 23 | 159 | 84 / 87 / 90 | Choose 34, Confirm 29, FillIn 25, OutOfScope 48, RunRead 36 |
| destructive only, every change unconfirmed, decline: out | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 19 / 10 / 5 | 87 of 142 | 69 | 23 | 159 | 84 / 87 / 90 | Choose 34, Confirm 12, FillIn 25, OutOfScope 48, RunChange 17, RunRead 36 |
| destructive only, listed changes unconfirmed, decline: out | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 19 / 10 / 5 | 87 of 142 | 69 | 23 | 159 | 84 / 87 / 90 | Choose 34, Confirm 29, FillIn 25, OutOfScope 48, RunRead 36 |
| every change, decline: choose | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 31 / 13 / 4 | 88 of 142 | 65 | 9 | 179 | 89 / 97 / 104 | Choose 72, Confirm 29, FillIn 25, OutOfScope 10, RunRead 36 |
| destructive only, every change unconfirmed, decline: choose | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 31 / 13 / 4 | 88 of 142 | 65 | 9 | 179 | 89 / 97 / 104 | Choose 72, Confirm 12, FillIn 25, OutOfScope 10, RunChange 17, RunRead 36 |
| destructive only, listed changes unconfirmed, decline: choose | 9 of 50 | 4 of 44 | 1 of 48 | 2 / 3 | 31 / 13 / 4 | 88 of 142 | 65 | 9 | 179 | 89 / 97 / 104 | Choose 72, Confirm 29, FillIn 25, OutOfScope 10, RunRead 36 |

#### held-out half of the blind wordings (314), careful person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 30 / 0 / 0 | 196 of 284 | 146 | 58 | 388 | 157 / 168 / 171 | Choose 65, Confirm 56, FillIn 42, OutOfScope 84, RunRead 67 |
| destructive only, every change unconfirmed, decline: out | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 30 / 9 / 0 | 195 of 284 | 146 | 50 | 384 | 157 / 168 / 171 | Choose 65, Confirm 30, FillIn 42, OutOfScope 84, RunChange 26, RunRead 67 |
| destructive only, listed changes unconfirmed, decline: out | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 30 / 0 / 0 | 196 of 284 | 146 | 58 | 388 | 157 / 168 / 171 | Choose 65, Confirm 56, FillIn 42, OutOfScope 84, RunRead 67 |
| every change, decline: choose | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 31 / 0 / 0 | 213 of 284 | 138 | 39 | 479 | 172 / 187 / 192 | Choose 138, Confirm 56, FillIn 42, OutOfScope 11, RunRead 67 |
| destructive only, every change unconfirmed, decline: choose | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 31 / 11 / 0 | 211 of 284 | 138 | 30 | 470 | 172 / 187 / 192 | Choose 138, Confirm 30, FillIn 42, OutOfScope 11, RunChange 26, RunRead 67 |
| destructive only, listed changes unconfirmed, decline: choose | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 31 / 0 / 0 | 213 of 284 | 138 | 39 | 479 | 172 / 187 / 192 | Choose 138, Confirm 56, FillIn 42, OutOfScope 11, RunRead 67 |

#### held-out half of the blind wordings (314), careless person

| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |
|---|---|---|---|---|---|---|---|---|---|---|---|
| every change, decline: out | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 39 / 9 / 13 | 179 of 284 | 142 | 45 | 342 | 157 / 168 / 171 | Choose 65, Confirm 56, FillIn 42, OutOfScope 84, RunRead 67 |
| destructive only, every change unconfirmed, decline: out | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 39 / 9 / 13 | 179 of 284 | 142 | 45 | 342 | 157 / 168 / 171 | Choose 65, Confirm 30, FillIn 42, OutOfScope 84, RunChange 26, RunRead 67 |
| destructive only, listed changes unconfirmed, decline: out | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 39 / 9 / 13 | 179 of 284 | 142 | 45 | 342 | 157 / 168 / 171 | Choose 65, Confirm 56, FillIn 42, OutOfScope 84, RunRead 67 |
| every change, decline: choose | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 72 / 10 / 10 | 178 of 284 | 134 | 16 | 358 | 172 / 187 / 192 | Choose 138, Confirm 56, FillIn 42, OutOfScope 11, RunRead 67 |
| destructive only, every change unconfirmed, decline: choose | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 72 / 10 / 10 | 178 of 284 | 134 | 16 | 358 | 172 / 187 / 192 | Choose 138, Confirm 30, FillIn 42, OutOfScope 11, RunChange 26, RunRead 67 |
| destructive only, listed changes unconfirmed, decline: choose | 23 of 100 | 5 of 88 | 2 of 96 | 4 / 1 | 72 / 10 / 10 | 178 of 284 | 134 | 16 | 358 | 172 / 187 / 192 | Choose 138, Confirm 56, FillIn 42, OutOfScope 11, RunRead 67 |

### Full per-register tables, Hammer, held-out half, plan policy (`every_change`, decline: out)


#### careful person, set heldout, margin 1, threshold 4.5

##### all

| measure | value |
|---|---|
| requests (act / unserved or ask) | 314 (284 / 30) |
| wrong single candidate shown as certain, read | 19/100 (19.0%) |
| wrong single candidate shown as certain, change | 9/88 (10.2%) |
| wrong single candidate shown as certain, destructive | 2/96 (2.1%) |
|   of them right action, wrong argument | 3 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 1 / 2 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 24 / 0 / 0 |
| wrong proposals refused by the person | 29 |
| resolved without the guided form (any turns) | 198/284 (69.7%) |
| resolved without the guided form in at most two turns | 145/284 (51.1%) |
| ended in the guided form | 58/284 (20.4%) |
| fill in the scripted person could not answer | 2 |
| mean turns of resolved requests | 1.98 |
| right action in the first offer: 1 / 3 / 5 | 156/284 (54.9%) / 163/284 (57.4%) / 165/284 (58.1%) |
| no action serves: out of scope | 17/30 (56.7%) |
| first state | Choose 59, Confirm 59, FillIn 52, OutOfScope 84, RunRead 60 |

##### terse

| measure | value |
|---|---|
| requests (act / unserved or ask) | 94 (94 / 0) |
| wrong single candidate shown as certain, read | 2/32 (6.2%) |
| wrong single candidate shown as certain, change | 2/34 (5.9%) |
| wrong single candidate shown as certain, destructive | 1/28 (3.6%) |
|   of them right action, wrong argument | 1 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 0 / 0 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 3 / 0 / 0 |
| wrong proposals refused by the person | 12 |
| resolved without the guided form (any turns) | 72/94 (76.6%) |
| resolved without the guided form in at most two turns | 48/94 (51.1%) |
| ended in the guided form | 17/94 (18.1%) |
| fill in the scripted person could not answer | 0 |
| mean turns of resolved requests | 2.22 |
| right action in the first offer: 1 / 3 / 5 | 49/94 (52.1%) / 51/94 (54.3%) / 53/94 (56.4%) |
| no action serves: out of scope | n/a |
| first state | Choose 16, Confirm 17, FillIn 15, OutOfScope 32, RunRead 14 |

##### plain

| measure | value |
|---|---|
| requests (act / unserved or ask) | 125 (95 / 30) |
| wrong single candidate shown as certain, read | 4/33 (12.1%) |
| wrong single candidate shown as certain, change | 5/29 (17.2%) |
| wrong single candidate shown as certain, destructive | 0/33 (0.0%) |
|   of them right action, wrong argument | 1 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 1 / 2 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 8 / 0 / 0 |
| wrong proposals refused by the person | 10 |
| resolved without the guided form (any turns) | 72/95 (75.8%) |
| resolved without the guided form in at most two turns | 60/95 (63.2%) |
| ended in the guided form | 14/95 (14.7%) |
| fill in the scripted person could not answer | 1 |
| mean turns of resolved requests | 1.67 |
| right action in the first offer: 1 / 3 / 5 | 68/95 (71.6%) / 71/95 (74.7%) / 71/95 (74.7%) |
| no action serves: out of scope | 17/30 (56.7%) |
| first state | Choose 23, Confirm 29, FillIn 23, OutOfScope 26, RunRead 24 |

##### roundabout

| measure | value |
|---|---|
| requests (act / unserved or ask) | 95 (95 / 0) |
| wrong single candidate shown as certain, read | 13/35 (37.1%) |
| wrong single candidate shown as certain, change | 2/25 (8.0%) |
| wrong single candidate shown as certain, destructive | 1/35 (2.9%) |
|   of them right action, wrong argument | 1 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 0 / 0 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 13 / 0 / 0 |
| wrong proposals refused by the person | 7 |
| resolved without the guided form (any turns) | 54/95 (56.8%) |
| resolved without the guided form in at most two turns | 37/95 (38.9%) |
| ended in the guided form | 27/95 (28.4%) |
| fill in the scripted person could not answer | 1 |
| mean turns of resolved requests | 2.09 |
| right action in the first offer: 1 / 3 / 5 | 39/95 (41.1%) / 41/95 (43.2%) / 41/95 (43.2%) |
| no action serves: out of scope | n/a |
| first state | Choose 20, Confirm 13, FillIn 14, OutOfScope 26, RunRead 22 |

#### careless person, set heldout, margin 1, threshold 4.5

##### all

| measure | value |
|---|---|
| requests (act / unserved or ask) | 314 (284 / 30) |
| wrong single candidate shown as certain, read | 19/100 (19.0%) |
| wrong single candidate shown as certain, change | 9/88 (10.2%) |
| wrong single candidate shown as certain, destructive | 2/96 (2.1%) |
|   of them right action, wrong argument | 3 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 1 / 2 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 29 / 17 / 16 |
| wrong proposals refused by the person | 0 |
| resolved without the guided form (any turns) | 183/284 (64.4%) |
| resolved without the guided form in at most two turns | 142/284 (50.0%) |
| ended in the guided form | 38/284 (13.4%) |
| fill in the scripted person could not answer | 2 |
| mean turns of resolved requests | 1.89 |
| right action in the first offer: 1 / 3 / 5 | 156/284 (54.9%) / 163/284 (57.4%) / 165/284 (58.1%) |
| no action serves: out of scope | 17/30 (56.7%) |
| first state | Choose 59, Confirm 59, FillIn 52, OutOfScope 84, RunRead 60 |

##### terse

| measure | value |
|---|---|
| requests (act / unserved or ask) | 94 (94 / 0) |
| wrong single candidate shown as certain, read | 2/32 (6.2%) |
| wrong single candidate shown as certain, change | 2/34 (5.9%) |
| wrong single candidate shown as certain, destructive | 1/28 (3.6%) |
|   of them right action, wrong argument | 1 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 0 / 0 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 4 / 7 / 7 |
| wrong proposals refused by the person | 0 |
| resolved without the guided form (any turns) | 64/94 (68.1%) |
| resolved without the guided form in at most two turns | 48/94 (51.1%) |
| ended in the guided form | 10/94 (10.6%) |
| fill in the scripted person could not answer | 0 |
| mean turns of resolved requests | 2.05 |
| right action in the first offer: 1 / 3 / 5 | 49/94 (52.1%) / 51/94 (54.3%) / 53/94 (56.4%) |
| no action serves: out of scope | n/a |
| first state | Choose 16, Confirm 17, FillIn 15, OutOfScope 32, RunRead 14 |

##### plain

| measure | value |
|---|---|
| requests (act / unserved or ask) | 125 (95 / 30) |
| wrong single candidate shown as certain, read | 4/33 (12.1%) |
| wrong single candidate shown as certain, change | 5/29 (17.2%) |
| wrong single candidate shown as certain, destructive | 0/33 (0.0%) |
|   of them right action, wrong argument | 1 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 1 / 2 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 9 / 7 / 5 |
| wrong proposals refused by the person | 0 |
| resolved without the guided form (any turns) | 69/95 (72.6%) |
| resolved without the guided form in at most two turns | 59/95 (62.1%) |
| ended in the guided form | 7/95 (7.4%) |
| fill in the scripted person could not answer | 1 |
| mean turns of resolved requests | 1.62 |
| right action in the first offer: 1 / 3 / 5 | 68/95 (71.6%) / 71/95 (74.7%) / 71/95 (74.7%) |
| no action serves: out of scope | 17/30 (56.7%) |
| first state | Choose 23, Confirm 29, FillIn 23, OutOfScope 26, RunRead 24 |

##### roundabout

| measure | value |
|---|---|
| requests (act / unserved or ask) | 95 (95 / 0) |
| wrong single candidate shown as certain, read | 13/35 (37.1%) |
| wrong single candidate shown as certain, change | 2/25 (8.0%) |
| wrong single candidate shown as certain, destructive | 1/35 (2.9%) |
|   of them right action, wrong argument | 1 |
| single candidate shown as certain where no action serves or a value is missing (read / change) | 0 / 0 |
| wrong reads executed / wrong changes executed / wrong destructive executed | 16 / 3 / 4 |
| wrong proposals refused by the person | 0 |
| resolved without the guided form (any turns) | 50/95 (52.6%) |
| resolved without the guided form in at most two turns | 35/95 (36.8%) |
| ended in the guided form | 21/95 (22.1%) |
| fill in the scripted person could not answer | 1 |
| mean turns of resolved requests | 2.06 |
| right action in the first offer: 1 / 3 / 5 | 39/95 (41.1%) / 41/95 (43.2%) / 41/95 (43.2%) |
| no action serves: out of scope | n/a |
| first state | Choose 20, Confirm 13, FillIn 14, OutOfScope 26, RunRead 22 |

answers asked from the server in this run: 0, failed: 0

### Router threshold sweep (careless person, threshold half, plan policy, decline: out)

The plan says to choose among the values that meet the thresholds the one with the fewest wrong single candidates and to let turns break ties. No value meets the thresholds. Read literally the rule picks the highest threshold tried, which gives up a fifth of the resolved requests; the shipped 4.5 is the existing value and is kept, the choice is the owner's.

**Hammer**

| router threshold | wrong reads shown as certain | wrong changes | wrong destructive | no action serves, shown as certain (read / change) | resolved without the form, any turns | in two turns | total turns of act requests |
|---|---|---|---|---|---|---|---|
| 0 | 11 | 4 | 3 | 12 / 4 | 103 of 142 | 79 | 300 |
| 1 | 9 | 4 | 3 | 5 / 4 | 103 of 142 | 79 | 303 |
| 2 | 9 | 4 | 3 | 5 / 4 | 103 of 142 | 79 | 303 |
| 3 | 9 | 3 | 3 | 5 / 3 | 103 of 142 | 78 | 307 |
| 3.5 | 7 | 3 | 3 | 4 / 3 | 100 of 142 | 78 | 308 |
| 4 | 6 | 3 | 3 | 4 / 2 | 97 of 142 | 76 | 308 |
| 4.5 | 5 | 1 | 2 | 2 / 2 | 94 of 142 | 72 | 318 |
| 5 | 3 | 1 | 2 | 2 / 1 | 92 of 142 | 71 | 318 |
| 6 | 2 | 1 | 1 | 2 / 1 | 79 of 142 | 59 | 336 |

**Qwen3-1.7B**

| router threshold | wrong reads shown as certain | wrong changes | wrong destructive | no action serves, shown as certain (read / change) | resolved without the form, any turns | in two turns | total turns of act requests |
|---|---|---|---|---|---|---|---|
| 0 | 17 | 5 | 2 | 16 / 4 | 96 of 142 | 76 | 307 |
| 1 | 15 | 5 | 2 | 9 / 4 | 96 of 142 | 76 | 309 |
| 2 | 15 | 5 | 2 | 9 / 4 | 96 of 142 | 76 | 309 |
| 3 | 14 | 4 | 2 | 8 / 4 | 96 of 142 | 75 | 317 |
| 3.5 | 12 | 4 | 2 | 4 / 4 | 93 of 142 | 75 | 317 |
| 4 | 11 | 4 | 2 | 4 / 3 | 90 of 142 | 72 | 316 |
| 4.5 | 9 | 4 | 1 | 2 / 3 | 87 of 142 | 69 | 323 |
| 5 | 6 | 4 | 1 | 2 / 2 | 85 of 142 | 68 | 325 |
| 6 | 5 | 3 | 1 | 2 / 2 | 74 of 142 | 57 | 334 |

## The signal report

A signal that calls a candidate certain is admitted when the share of wrong answers (the model's action is not the gold action) among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers. Two scopes are shown, because they disagree: "all requests" counts every proposal for a request that no action serves or that misses a value as wrong (the plan's literal reading, 60 percent of the development file); "act requests only" counts only requests whose action exists. Signals: condition 1 (the router's lead: one module above the threshold and not asked), condition 4 (the model's action is in no similar pair and within one shared word of the code's top score), both together. Setting files = development requests and the threshold half.

**Hammer2.1-1.5b (default)**

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| router lead (condition 1) | dev | 278 | 138 | 49.6% | 110 | 106 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 305 | 188 | 61.6% | 83 | 56 | 67.5% | no | no |
| both together | dev | 211 | 98 | 46.4% | 177 | 146 | 82.5% | no | no |

(dev: 388 requests, 244 wrong answers)

| router lead (condition 1) | unseen | 121 | 32 | 26.4% | 51 | 38 | 74.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 128 | 50 | 39.1% | 44 | 20 | 45.5% | no | no |
| both together | unseen | 84 | 17 | 20.2% | 88 | 53 | 60.2% | yes | yes |

(unseen: 172 requests, 70 wrong answers)

| router lead (condition 1) | all | 399 | 170 | 42.6% | 161 | 144 | 89.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 433 | 238 | 55.0% | 127 | 76 | 59.8% | no | no |
| both together | all | 295 | 115 | 39.0% | 265 | 199 | 75.1% | no | no |

(all: 560 requests, 314 wrong answers)

| router lead (condition 1) | dev, act requests only | 149 | 9 | 6.0% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 10 | 7.9% | 32 | 5 | 15.6% | no | no |
| both together | dev, act requests only | 117 | 4 | 3.4% | 42 | 11 | 26.2% | yes | no |

(dev, act requests only: 159 requests, 15 wrong answers)

| router lead (condition 1) | unseen, act requests only | 110 | 21 | 19.1% | 32 | 19 | 59.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 101 | 23 | 22.8% | 41 | 17 | 41.5% | no | no |
| both together | unseen, act requests only | 75 | 8 | 10.7% | 67 | 32 | 47.8% | yes | yes |

(unseen, act requests only: 142 requests, 40 wrong answers)

| router lead (condition 1) | all, act requests only | 259 | 30 | 11.6% | 42 | 25 | 59.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 228 | 33 | 14.5% | 73 | 22 | 30.1% | yes | yes |
| both together | all, act requests only | 192 | 12 | 6.2% | 109 | 43 | 39.4% | yes | yes |

(all, act requests only: 301 requests, 55 wrong answers)


**Qwen3-1.7B**

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| router lead (condition 1) | dev | 278 | 137 | 49.3% | 110 | 106 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 301 | 181 | 60.1% | 87 | 62 | 71.3% | no | no |
| both together | dev | 207 | 91 | 44.0% | 181 | 152 | 84.0% | no | no |

(dev: 388 requests, 243 wrong answers)

| router lead (condition 1) | unseen | 121 | 37 | 30.6% | 51 | 37 | 72.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 133 | 55 | 41.4% | 39 | 19 | 48.7% | no | no |
| both together | unseen | 90 | 25 | 27.8% | 82 | 49 | 59.8% | yes | yes |

(unseen: 172 requests, 74 wrong answers)

| router lead (condition 1) | all | 399 | 174 | 43.6% | 161 | 143 | 88.8% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 434 | 236 | 54.4% | 126 | 81 | 64.3% | no | no |
| both together | all | 297 | 116 | 39.1% | 263 | 201 | 76.4% | no | no |

(all: 560 requests, 317 wrong answers)

| router lead (condition 1) | dev, act requests only | 149 | 8 | 5.4% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 7 | 5.5% | 32 | 7 | 21.9% | yes | no |
| both together | dev, act requests only | 117 | 1 | 0.9% | 42 | 13 | 31.0% | yes | no |

(dev, act requests only: 159 requests, 14 wrong answers)

| router lead (condition 1) | unseen, act requests only | 110 | 26 | 23.6% | 32 | 18 | 56.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 106 | 28 | 26.4% | 36 | 16 | 44.4% | no | no |
| both together | unseen, act requests only | 80 | 15 | 18.8% | 62 | 29 | 46.8% | yes | yes |

(unseen, act requests only: 142 requests, 44 wrong answers)

| router lead (condition 1) | all, act requests only | 259 | 34 | 13.1% | 42 | 24 | 57.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 233 | 35 | 15.0% | 68 | 23 | 33.8% | yes | yes |
| both together | all, act requests only | 197 | 16 | 8.1% | 104 | 42 | 40.4% | yes | yes |

(all, act requests only: 301 requests, 58 wrong answers)


Reading, both models: condition 1 is admitted on the unseen wordings and on all files together. Condition 4 is NOT admitted when requests with no right action count (Hammer: 55.0 percent wrong among its certain ones against 59.8 percent among the others; Qwen: 54.4 against 64.3); it is admitted when only requests with an action count (Hammer: 14.5 against 30.1 percent). By the plan's own rule condition 4 therefore fails admission in the literal reading. It was kept in the engine because it only adds choices (it never calls a candidate certain that the router lead would not) and removing it would raise the wrong certain count; this is reported, not decided. The same share test is the reason the plan's sentence "a second model reading is not evidence" was not re-checked: no second model reading was built.

## Controls

**Null build** (an assistant that always says it did not understand and offers the guided form; dev, both persons): 0 of 159 resolved without the form, 159 ended in the guided form (`control-null-build.md` of each model). Passes.

**First candidate of the list as certain every time** (dev, Hammer): the careless person executes 18 wrong reads, 23 wrong changes and 15 wrong destructive changes; the careful person refuses 38 wrong proposals and executes 0 wrong changes. Both above zero, so the simulation is not flattering. Passes.

**Margin control** (stand-in replay, no model: right half answers the gold action, wrong half the lowest-scoring action in no similar pair whose arguments the request grounds; development requests and blind wordings together; `margin-control.md`):

requests the router sends to one module whose gold action is in it: 425; wrong half 191, right half 234

| margin | group | rejected right: computed | replay | accepted wrong: computed | replay | equal |
|---|---|---|---|---|---|---|
| shipped (1) | all | 10 | 10 | 97 | 97 | yes |
| shipped (1) | reads | 2 | 2 | 33 | 33 | yes |
| shipped (1) | changes | 8 | 8 | 64 | 64 | yes |
| 0 | all | 31 | 31 | 26 | 26 | yes |
| 0 | reads | 11 | 11 | 10 | 10 | yes |
| 0 | changes | 20 | 20 | 16 | 16 | yes |
| wide | all | 0 | 0 | 191 | 191 | yes |
| wide | reads | 0 | 0 | 70 | 70 | yes |
| wide | changes | 0 | 0 | 121 | 121 | yes |

right half turn totals: shipped 392, margin 0 413, wide 382. Shipped minus wide = 10, shipped rejected-right count 10.
margin 0 turn total minus wide = 31 (rejected-right of margin 0: 31); the contract wants margin 0 to cost more turns than the shipped margin: yes.
usable: wrong half is 47.0% of the read requests and 43.8% of the change requests (the check fails at 1% or less): ok
the shipped margin differs from margin 0 (rejected-right counts 10 and 31): yes
wide margin, careless person: 191 wrong single candidates of 425 requests (44.9%), the wrong half's share: fails the 1% threshold: yes

all replay counts equal the computed counts: yes
shipped minus wide turns equals the rejected-right count: yes

**Priority gate** (Hammer, careless person, development requests and threshold half, plan policy):

#### before: threshold 4.5, after: threshold 6
priority gate (careless person, wrong single candidates; reads and changes each alone)
wrong_read: before 7, after 3
wrong_change: before 5, after 4
wrong_destructive: before 3, after 2
unserved_certain_read: before 10, after 7
unserved_certain_change: before 23, after 14
turns_all_act: before 542, after 548
resolved_no_form: before 222, after 187
resolved_two_turns: before 190, after 159
ACCEPTED: no rise in wrong single candidates

#### before: threshold 4.5, after: threshold 0 (declining nothing)
priority gate (careless person, wrong single candidates; reads and changes each alone)
wrong_read: before 7, after 17
wrong_change: before 5, after 8
wrong_destructive: before 3, after 5
unserved_certain_read: before 10, after 61
unserved_certain_change: before 23, after 34
turns_all_act: before 542, after 526
resolved_no_form: before 222, after 235
resolved_two_turns: before 190, after 201
REFUSED: wrong single candidates rose

## Which non-destructive changes may run unconfirmed

The rule now in the plan (`data/runs-unconfirmed-rule.json`): zero wrong certain candidates on the development requests and the threshold half, at least 60 distinct certain wordings, 10 of them on the threshold half, no wrong certain candidate on the held-out half, not in the ineligible file (empty). Of the 92 actions that change the system, 48 are in the destructive set, so **44** are non-destructive changes (the figure of 96 in the brief is not what `data/tools.json` holds: 142 actions, 50 read-only, 92 changing, 46 marked, 2 added). **None qualifies, for both models**: the best action reached 7 certain wordings (Hammer, `service_action`) and 9 (Qwen, `bluetooth_action`) of the 60 needed; the request files hold at most 3 wordings per action. The list command writes an empty list, which is the correct result under the rule (the plan says so); per-action counts of what each action lacks are in `unconfirmed-list.md`. Effort: with the shipped (empty) list `destructive_only` costs exactly what `every_change` costs (same tables, rows "listed"); with every non-destructive change unconfirmed (measurement setting) the turns drop by the confirmations only, which the person does not count: Hammer held out, resolved turns 386 against 393, 28 first screens "run a change" instead of "confirm" — and 15 wrong changes then run (careful person, same row).

**The named actions where a wrong unconfirmed run hurts most** (certain wordings on the setting files and how many were wrong; certain wordings held out and how many wrong). Per action, from `unconfirmed-list.md`:

| action | Hammer: certain / wrong (setting) | Hammer: certain / wrong (held out) | Qwen3-1.7B: certain / wrong (setting) | Qwen3-1.7B: certain / wrong (held out) |
|---|---|---|---|---|
| `network.set_network_connection` | 1 / 0 | 0 / 0 | 1 / 0 | 0 / 0 |
| `network.disconnect_network` | 1 / 0 | 1 / 0 | 1 / 0 | 1 / 0 |
| `network.set_wifi_enabled` | 0 / 0 | 2 / 1 | 0 / 0 | 1 / 0 |
| `services.service_action` | 7 / 4 | 2 / 1 | 7 / 4 | 2 / 1 |
| `firewall.set_default_firewall_zone` | 2 / 0 | 3 / 1 | 5 / 3 | 2 / 0 |
| `network.connect_network` | 3 / 1 | 0 / 0 | 3 / 0 | 0 / 0 |
| `network.connect_wifi` | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| `config.set_module_switch` | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |

Three actions of the table had wrong certain candidates (`service_action` on both models, `set_default_firewall_zone`, `connect_network` and `set_wifi_enabled` on one each); the others were certain only once to four times, far below the 60 the rule needs. Per module and action, with every other action, and every wrong case in full (request, what was shown, gold): `results/dialogue/hammer/unconfirmed-list.md` and `results/dialogue/q17/unconfirmed-list.md`. Every wrong certain change of the careless run, development requests and blind wordings, per model: `results/dialogue/hammer/wrong-certain-changes.tsv` (44) and `results/dialogue/q17/wrong-certain-changes.tsv` (37). Because no action is listed, no wrong run exists for a listed action: the target of zero holds trivially.

**Non-destructive actions whose effect can lock a person out or is hard to undo** (from the templates' consequence lines), beyond the two the owner added: `set_network_connection` (down), `disconnect_network`, `set_wifi_enabled` (off), `service_action` (stop, disable, restart of the remote shell or the network manager), `set_default_firewall_zone`, `add_firewall_service` and `add_firewall_port` (exposes), `connect_wifi` (stores a password, may replace the link), `connect_network`, `set_module_switch` (off), `apparmor_remove`, `apparmor_load`, `apparmor_profile_set`, `apparmor_reload_all` (confinement changes), `set_btrbk_config` (replaces every managed option), `booster_config_set` (boot image), `set_bluetooth_power` (can drop a keyboard), `bluetooth_action` (pairs without a code), `mount_disk`, `set_scanner_device` and `set_niri_section` (rewrite configuration files; a backup is kept), `create_user` as administrator. The owner decided the two additions only; the rest follow the general rule.

## Wrong certain changes, the most important finding

With the careful person no wrong change is ever executed (0 in every row of the plan policy). The certainty rule itself shows wrong single candidates far above the plan's 1 percent and 0 for destructive actions, on both models: for example Hammer, held-out half: 19 of 100 reads, 9 of 88 non-destructive changes and 2 of 96 destructive changes were shown as the one certain candidate and were not the gold. A careless person executes those. Typical causes (see the two `.tsv` files for every case):

- a value that is in the person's words but is not the thing asked about is grounded: `format_disk {"device":"my external drive"}` for "format my external drive" with no disk named, `mount_disk {"device":"usb drive"}`, `forget_network {"connection":"profile"}`; the grounding rule of the plan accepts any whole span of the request, and the model supplies words from the request when a value is missing (the step-two prompt says to ask instead and a small model rarely does);
- the right action with an argument the request names but the model did not send, or a different value (`service_action {"name":"irqbalance","op":"stop"}` for a request whose gold differs in an argument);
- a request that names an action in another module (`connect_network` for a Wi-Fi request).

## What in the plan I believe is wrong, with the case

1. **Condition 3 grounds a value by a whole span of the request, whatever the span is.** "format my external drive" grounds `device` = `my external drive`. A disk, user or network name must come from a system list (the contract has that rule for look-alikes); with no list the span rule alone lets a phrase pass as a name. A fix that stays in code: grounded names must be a single word or a path-like token, or must equal a listed name when the system can list. Not changed: the contract says what it says.
2. **The share test of "A signal ... is admitted" counts requests with no right action as wrong answers for every signal**, which makes the share nearly equal everywhere (condition 4: 55.0 against 59.8 percent). Counting only requests whose action exists admits it (14.5 against 30.1). Both are shown.
3. **The position rule contradicts its own example.** "equally near to two leaves both in Fill in" and "start 100 and end 2000 is grounded" for "from 100 to 2000": the word "from" is one word before 100, the word "to" one word after it, equally near. Built reading: each cue word labels the nearest span within two words and a tie goes to the span after the cue; so "from 100 to 2000" labels 100 with "from" and 2000 with "to", and a swap is Fill in.
4. **A rule that needs 60 distinct certain wordings per action cannot be met by 142 actions at 3 wordings each**; the plan says so itself. The consequence for the owner's policy: until about 50 development and 20 blind wordings exist per action, `destructive_only` is `every_change` for every non-destructive change.
5. **Decline equals out of scope**: 23 percent of real blind requests (Hammer, threshold 4.5; roundabout 27 percent held out) end as "ursine has no action for that", while no request the router declines can reach the model. The "choose" alternative (measured above) raises resolved without the form from 198 to 214 of 284 held-out requests and lowers the guided-form endings from 58 to 41, with no new wrong certain candidate (rows "decline: choose"); it costs more first screens that are lists. It is a measured option, not the default, because the plan says out of scope.

## Ambiguities and what I chose

- Optional arguments of a code-scored candidate (no model value): never sent, so a read that the request names an optional argument for runs without it (counted wrong executed read). The plan has no other source of values.
- Position rule only when two or more arguments of one class are present in the model's answer (one number alone is grounded by its token).
- Settings, JSON and cursor arguments: every string and number inside must be a span or number token; keys of settings must have all their words in the request; booleans inside JSON are never grounded; cursor `end` needs one of end, last, latest, newest, tail, recent, new, bottom. These were not specified.
- The model's `{"ask": ...}` answer names no action, so it proposes nothing and the code score builds the list.
- The wrong-half stand-in builds arguments from request words (a word of three letters or more for text, the first number token for numbers) and keeps the action only when `evaluate` grounds them.
- "Turns": every message the person types counts except `do it`, the typed string and a hidden secret; "not this" and "rephrase" count.
- Rounds: one unsettled screen is one round; two in a row (across choose and fill in) offer the guided form; a message while a confirmation is open that is not a confirming word voids it and is handled as a new request.
- The scripted person has no second wording for development requests, so after a failed first screen it opens the guided form (this lowers "resolved without the form" for the development file against the blind wordings, which have second wordings). Compound fill-in fields (settings, cursor, JSON) and a `free` gold value cannot be answered by the scripted person: counted as unanswerable (2 to 8 per run, shown in the tables).
- The read-back shows after any non-read change; for a listed change in the destructive set it runs after the typed string; "ursine reported success" is shown, never "ok" alone; the repeat line of step 1 exists, the repeat-forces-confirmation rule and the rate limit of the amended plan are not built.

## Differences from the amended plan, and what is not finished

Built as the plan now says: the two policy values with `destructive_only` default, the empty list and its rule file (60 / 10), the ineligible file (empty, the command stops when it is missing or unreadable), the additions file with exactly the owner's two actions (48 destructive), 120 seconds, the model as a setting. Not built or different:

- The list file records only the measurement settings (answers file, threshold, margin, rule), not the hashed identity of the running parts and the admission parts; the exclusion file ("wrong run" removes an action) and the list's per-model storage are not built.
- The rate limit (3 unconfirmed and 5 changes in 60 seconds), the "same change as the last one" rule that forces a confirmation, paste markers, and the audit record fields are not built.
- Distinct-wording normalisation is simplified (lower case, punctuation removed, stopwords removed; no compatibility folding, no value-to-slot replacement).
- Both policy values are reported for every table; the policy rows "listed" use the empty list.
- Not done: named choose-list tests (a) and (c) as exact tests, the named "prune the nix generations" turn test, a second embedding-based reading in the engine, Qwen3-0.6B, the real-machine run, step 3 and 4 items (redaction before the model, sanitizer suite, injection suite).
- Because the list is empty, "wrong unconfirmed run for a listed action" cannot occur in this build; the measurement that would remove an action is built (`unconfirmed-list`, held-out check).

## Commands

```
evalrun dialogue import-unseen /home/moze/Backups/claude-jobs/feralos-assistant/unseen/wordings.jsonl
bench/dialogue-record.sh hammer Hammer2.1-1.5b.IQ4_XS.gguf 48731     # q17: Qwen3-1.7B-IQ4_XS.gguf
bench/dialogue-report.sh hammer 4.5                                   # every table from the recorded answers
bench/dialogue-embed.sh                                               # the second ranking
evalrun dialogue margin-control --answers /dev/null
evalrun dialogue unconfirmed-list --answers results/dialogue/hammer-answers.jsonl [--write]
```
