# Stage 0 and 1: tool list, test set, runner, untrained baseline

Date: 2026-11-22. Status: plan under review.

## Goal

Pick the base model for the FeralOS assistant with numbers, before any training. The assistant turns one
system administration request into one ursine action (module, action name, arguments). It must run on the
processor of a machine with 4 GB of memory in total, of which FeralOS already uses about 1 GB at rest.

Measurable outcome of this round: one table, one row per candidate model, with accuracy on a held-out set of
requests (with its confidence interval), seconds per request, tokens per second, and peak memory, all measured
on the processor inside an Alpine container with the llama.cpp that Alpine packages. A model whose peak memory
is above 1.5 GB is marked as not fitting.

## Fixed inputs

- ursine at tag `v0.48.0` (FeralOS still packages 0.35.0; the assistant targets the newer contract and reads
  the daemon's version at run time, later).
- Inference: `llama-server` from Alpine edge (`apk add llama.cpp llama-server`, musl), reached only through its
  OpenAI-compatible interface. The runner takes a base address, so any OpenAI-compatible model can be measured.
- Language: Rust, one workspace. No Python.

## Parts and the contracts between them

### 1. `toolgen`: the tool list

Reads the ursine checkout at the pinned tag and writes `data/tools.json`: one entry per action with `module`,
`action`, `description` (the doc comment), `params` (name, type, required, doc), `destructive` (taken from
ursine's own `is_destructive` list in `ursinectl`), and `read_only`.

Contract with ursine: the workspace depends on the `ursine-api` crate at the same tag. An action is valid if
and only if its JSON deserializes into `ursine_api::Action` and belongs to the stated module. `toolgen` never
decides validity by its own parsing; the grader uses the crate.

### 2. The test set

`data/cases/dev.jsonl` (for tuning the prompt and the harness) and `data/cases/test.jsonl` (held out, frozen,
never read while tuning). One line per case:

```json
{"id":"services-restart-001","scenario":"services-restart","request":"restart the ssh server",
 "expect":[{"module":"services","action":{"action":"service_action","name":"sshd","op":"restart"}}],
 "kind":"act"}
```

- `expect` lists every accepted answer; a case passes if the model's answer equals one of them after
  normalizing optional fields that are absent or null.
- `kind` is `act`, `none` (no action fits; the right answer is to decline) or `ambiguous` (the right answer is
  to ask for the missing argument). Declining and asking are graded, not skipped.
- Split by `scenario`, never by line: a scenario appears in one file only.
- Size: 500 cases in `test.jsonl`, 200 in `dev.jsonl`, spread over all modules in proportion to how often an
  administrator uses them, not to the number of actions.
- Cases are written by agents from the tool list and the ursine specifications. The training traces of a later
  stage come from a different source, and are checked against the test set by request hash and by scenario.

### 3. `evalrun`: the runner

`evalrun run --endpoint <address> --model <name> --cases <file> --strategy <name> --out <file>` sends each
case, parses the answer, grades it with the `ursine-api` crate, and writes one record per case: verdict
(`pass`, `wrong_module`, `wrong_action`, `wrong_arguments`, `invalid`, `wrong_kind`), prompt tokens, answer
tokens, seconds to the answer.

`evalrun report <file>` prints accuracy with a Wilson 95% interval per kind and per module.
`evalrun compare <file-a> <file-b>` prints the paired difference with McNemar's exact test.

Sampling is temperature 0 with a fixed seed. Strategy for this round, `two_step`: step one picks the module
from the 21 names plus `none`, step two picks the action and arguments from that module's actions only.
Each step can run with the answer forced to a JSON schema (`--constrain on`) or free (`--constrain off`).
The whole tool list in one prompt is not a strategy here: about 190 actions is too long a prompt for a
processor.

### 4. `bench/`: the measuring environment

A container file based on `alpine:edge` with `llama.cpp` and `llama-server`, and a script that starts the
server for one model file with 4 threads and a memory limit, runs `evalrun`, and records peak memory from the
container's own accounting and the server's reported speeds. Model files live in `models/` (ignored by git).

## Acceptance scenarios (written first, failing now)

1. Tool list: `toolgen` on the pinned tag writes an entry for every variant of `ursine_api::Action`; a test
   builds an example call from each entry and it deserializes into the same variant.
2. Grader: against a stand-in endpoint that replays the expected answers, `evalrun` reports 100%; against one
   that replays wrong, malformed and empty answers, each lands in its named verdict.
3. Test-set integrity: every `expect` deserializes; no scenario and no normalized request appears in both
   files; every module with a non-read-only action has at least one case.
4. Repeatability (real model, not on every commit): two runs of the same model give identical verdicts.
5. Baseline table (real models): the table exists for every shortlisted model, with all four measures.

## Order

1. Acceptance tests 1 to 3, failing. Review.
2. `toolgen`, then the grader core of `evalrun`, then the test set, then `bench/`. One at a time; each ends
   with its acceptance test passing.
3. Baseline runs, table, choice of the models that go on to the next stage.

## Out of scope for this round

Executing actions on a real system, the product daemon, safety gates, training, graphics cards.
