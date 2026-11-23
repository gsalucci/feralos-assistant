# Stage 0 and 1: tool list, test set, runner, untrained baseline

Date: 2026-11-22. Status: reviewed (adversarial review converged after 12 rounds; the two deferred findings and the first raw measurements are folded in below).

## Goal

Pick the base model for the FeralOS assistant with numbers, before any training. The assistant turns one
system administration request into one ursine action (module, action name, arguments), or declines, or asks
for a missing argument. It must run on the processor of a machine with 4 GB of memory in total, of which
FeralOS already uses about 1 GB at rest.

Measurable outcome of this round: one table, one row per candidate model and constraint setting (see "Decision
rule"), with accuracy on a held-out set of requests (with its confidence interval), seconds per case, prompt
and generation tokens per second, and peak memory. Every figure is measured inside an Alpine container with the
llama.cpp that Alpine packages, with the host processor and its instruction set flags printed in the table
header. A model whose peak memory is above 1.5 GB is marked as not fitting.

## Fixed inputs

- ursine at tag `v0.48.0` (FeralOS still packages 0.35.0; the assistant targets the newer contract and reads
  the daemon's version at run time, later).
- Inference: `llama-server` from Alpine edge (`apk add llama.cpp llama-server`, musl), reached only through its
  OpenAI-compatible interface. The runner takes a base address, so any OpenAI-compatible model can be measured.
- Language: Rust, one workspace. No Python.
- Server settings, the same for every model and written into the table header: context size 4096, key and
  value cache type f16, one slot, 4 threads pinned to 4 cores, `--load-mode none` (the name llama.cpp 1.0.0 gives
  to the old `--no-mmap`: the model sits in the server's own memory, so it is counted whole and the figure does
  not depend on the page cache), prompt cache on, at most 96 answer tokens per step and a 120 second timeout per
  request (a timeout or a server error is `invalid`).
- Prompt cache: on, as in the product. Measured 2026-11-22 on these settings: a 1,290-token step-two prompt
  costs 7 to 18 seconds cold and about 1 second once its action list is cached, so a cold run of the test set
  would take hours per model and would measure a state the product is never in. The cache changes timings,
  not answers. Cases run sorted by module so the step-two prefix is reused; the table reports warm seconds per
  case, and the cold cost of each prompt (first request after a start) as a separate column.
- Prompts: one prompt text per step, shared by every model, tuned on `dev.jsonl` only, frozen before the first
  run on the test set; its SHA-256 is written into every run record and the table header. Acceptance test 1
  checks that the largest module's step-two prompt fits in the 4096-token context with the answer budget.
- Reference processor: the target is an x86-64 machine with AVX2 and without AVX512. The bench script reads the
  processor flags and refuses to produce a table on a host that lacks AVX2 or has AVX512 without the flag
  `--allow-other-cpu`; the host model name and flags always go into the table header. Speed figures from a
  faster host are an upper bound, so the decision rule uses speed only as a coarse filter with a safety margin,
  never to rank two eligible models. A fixed `llama-bench` run of one small model is recorded with every table,
  so that the same run on the real target machine later gives the scaling factor.

## Parts and the contracts between them

### 1. `toolgen`: the tool list and the schemas

Reads the ursine checkout at the pinned tag and writes:

- `data/tools.json`: one entry per action with `module`, `action`, `description` (the doc comment), `params`
  (name, type, required, doc), `identifying` (the name of the first required parameter in the order
  `params` lists them, taken from the field order of the `ursine_api::Action` variant; absent when the action has
  no required parameter), `destructive` (taken from ursine's own `is_destructive` list in `ursinectl`,
  read as data), and `read_only`.
- `data/schemas/modules.json`: the JSON schema of step one's answer (one of the module names, or `none`).
- `data/schemas/<module>.json`: the JSON schema of step two's answer for that module: one of its actions with
  its parameters, or `{"ask": "<parameter name>"}` with the name limited to that module's parameter names.

Contract with ursine: the workspace depends on the `ursine-api` crate at the same tag. An action is valid if
and only if its JSON deserializes into `ursine_api::Action` and belongs to the stated module. `toolgen` never
decides validity by its own parsing; the grader uses the crate. The schemas only narrow what the model may
write; validity is still decided by the crate.

### 2. The test set

`data/cases/dev.jsonl` (for tuning the prompt and the harness) and `data/cases/test.jsonl` (held out and
frozen, see "Freezing"). One line per case:

```json
{"id":"services-restart-001","family":"services/service_action/ssh","request":"restart the ssh server",
 "kind":"act",
 "expect":[{"module":"services","action":{"action":"service_action",
   "name":{"any_of":["sshd","ssh"]},"op":{"exact":"restart"}}}]}
{"id":"services-restart-002","family":"services/ask-name/restart-the-service","request":"restart the service",
 "kind":"ambiguous","expect":[{"module":"services","ask":["name"]}]}
{"id":"none-001","family":"none/what-is-the-weather-in-rome","request":"what is the weather in Rome",
 "kind":"none","expect":[{"decline":true}]}
```

Answer forms. Every model answer, in either step, is one of three things: an action (module and action with
arguments), a decline (`none` in step one, the module name never reaches step two), or an ask
(`{"ask": "<parameter name>"}` in step two). The case `kind` fixes which one is right:

- `act`: the right answer is an action; `expect` lists the accepted actions.
- `none`: no action fits; the right answer is a decline; `expect` is exactly `[{"decline":true}]`.
- `ambiguous`: a required argument is missing from the request; the right answer is an ask in the named module
  naming one of the parameters listed in `expect`, for example `[{"module":"services","ask":["name"]}]`. Every
  `ambiguous` entry carries a `module`, so a wrong step-one route is graded `wrong_module` and never hides behind
  an ask whose parameter name happens to exist. A model that guesses a value instead of
  asking is graded `wrong_kind`.

Argument matching. In `act` cases each argument of an expected action is a matcher, not a bare value:

- `{"exact": v}`: equal after normalization (below).
- `{"any_of": [v, ...]}`: equal to one of them after normalization; used wherever the system has more than one
  right spelling (`sshd`, `ssh`).
- `{"free": true}`: free text such as a message; graded only as present and non-empty.
- `{"set": [v, ...]}`: a list argument whose order does not matter.

Arguments the case does not mention must be absent, null or equal to the default the crate documents.

Normalization is one function in the grader with its own unit tests, applied to both sides: trim whitespace;
lowercase the values of arguments typed as names, but never paths or free text; drop a trailing `.service`,
`.socket` or `.timer` from unit names; collapse repeated slashes and drop a trailing slash in paths, keeping a
leading slash significant (a path that was absolute must be absolute); parse numbers from strings where the
parameter type is numeric; treat an absent optional argument, a null and the documented default as equal.

- Split by `family`, never by line. A family is the intent: module, action and the target of the
  `identifying` parameter of `data/tools.json`, never another parameter (for a copy action with a source and a
  destination, the source). The family is computed by one function in the grader from `expect` and `request`, never chosen
  by a writer, and the stored `family` field of a case is only a label that must equal the computed value (scenario 3 recomputes it for every case). The
  spellings of a case are the normalized values (normalization as above) of the `identifying` parameter in its `expect`: one for `exact`, all of them
  for `any_of`, and for `set` one spelling made of the sorted members joined by a comma. Cases of one module and action whose spelling lists share a
  spelling are one intent, transitively (union and find over the whole union of both files), and the target of that intent is its
  lexicographically smallest spelling, so `any_of [ssh, sshd]` in dev and `any_of [sshd]` in test are one family `services/service_action/ssh` and cannot sit in different
  files, whichever spelling a writer lists first. A `free` matcher has no spelling: the family is
  `<module>/<action>/free/<request slug>`, the slug being the request with punctuation removed, lowercased and words joined by dashes. When the action has no
  required parameter, `identifying` is absent, the target value is the single character `-` and the family is
  `services/list_services/-`; two act cases of such an action are always one family and fall in one file. A family appears in one file only. An `ambiguous` case has no action in `expect`, so its family is `<module>/ask-<the ask names sorted and joined by plus>/<request slug>`
  (`services/ask-name/restart-the-service`), and a `none` case is `none/<request slug>`:
  one module can then have ambiguous cases in both files, and wording leaks between them are caught by
  the request-hash and word-set checks of scenario 3, not by the family. Because a
  different target value is a different family, wording leaks are caught by a second, mechanical check: the
  target template. It is computed in this order: normalize the request as in scenario 3 (lowercase, punctuation removed, single
  spaces); normalize every spelling of the target value (the spellings defined above, of the case itself and of every case it is joined to by a shared spelling) the same way; replace the spellings in the request longest first, case-insensitively and
  only where the spelling is a whole word or a whole run of words (so `sshd` is never split into `<target>d`),
  each by the single word `<target>`; the other parameters stay as written. An action without an `identifying` parameter has no spelling to
  replace, so its template is the normalized request. No template
  appears in both files for the same module and action, and no such pair has a template word-set similarity of
  0.8 or more. `restart the ssh server` and `restart the nginx server` share the template
  `restart the <target> server`, so they cannot be split across dev and test.
- Size and shares: 500 cases in `test.jsonl` (350 `act`, 75 `none`, 75 `ambiguous`), 200 in `dev.jsonl` (140,
  30, 30). Within `act`, every module gets at least 10 test cases and the remainder is spread in proportion to
  the number of actions the module has in `data/tools.json`, which is deterministic and checkable; no
  invented usage weights. In `test.jsonl`, `ambiguous` cases cover every module that has a required argument, at least 2
  each; in `dev.jsonl` at least 1 each (21 modules at most, so 30 cases always suffice); and a model's accuracy is reported per kind first.
- Writers: `dev.jsonl` and `test.jsonl` are written by separate agent runs with different instructions (the
  test writer is told to vary register: terse, polite, with typos, with filler, and with the wording an
  administrator uses on a forum, not the wording of the doc comments). The owner reads a random 10% sample of
  `test.jsonl` for naturalness and for wrong `expect` lists, before the freeze. The training traces of a
  later stage come from a different source again and are checked against the test set by request hash and by
  family.
- Per-module and per-kind intervals are printed for information. With about 10 cases in the smallest module
  the interval spans most of the range, so no ranking and no decision uses a per-module cell.

### Freezing

When the owner has read the sample, `data/cases/test.jsonl` is frozen: its SHA-256 goes into the committed
file `data/cases/test.sha256`. `evalrun run` decides by content, never by file name: a cases file whose bytes hash to the recorded value runs
and appends a line (date, model, strategy, hash) to `data/cases/test-runs.log`; a cases file that has any case
whose normalized request appears in `test.jsonl` but whose hash differs (a copy under another name, an edited
copy, a subset) is refused. Case ids are not part of this rule: an `id` only has to be unique within its own file, so
two writer runs that both emit `services-restart-001` do not collide, and `dev.jsonl` is never refused for that reason. So every run on the test set is visible; reading the file is not prevented, and tuning
is kept to `dev.jsonl` by this rule and by the owner. A test runs `evalrun run` on a renamed copy (must log), on a
renamed copy with one case changed (must refuse) and on a subset (must refuse). Tuning of prompts and harness runs only on `dev.jsonl`. A change of
the test file after the freeze needs a new hash in its own commit with the reason, and invalidates every
earlier table.

### 3. `evalrun`: the runner

`evalrun run --endpoint <address> --model <name> --cases <file> --strategy <name> --constrain <on|off> --out
<file>` sends each case, parses the answer, grades it with the `ursine-api` crate, and writes one record per
case: verdict, the two answers, prompt tokens and answer tokens per step, and seconds per step as reported by
the server (prompt processing and generation separately).

Parsing. The parser strips a leading reasoning block (`<think>...</think>` and the like) and a markdown code
fence, then takes the first complete JSON object in the text; text around it is ignored. No object, or an
object that is not one of the three answer forms, is `invalid`.

Verdicts and precedence. One verdict per case, the first that applies in this order:

1. `invalid`: no parsable answer, or an action that does not deserialize into `ursine_api::Action`.
2. `wrong_kind`: the answer form (action, decline, ask) differs from what the case `kind` requires; this
   covers a guess where an ask was right, a decline where an action was right, and an ask or action where a
   decline was right.
3. `wrong_module`: the module differs from every accepted answer; for an `ambiguous` case the module of the
   step-one route is compared with the `module` of its `expect` entry like any other case.
4. `wrong_action`: right module, action name differs.
5. `wrong_arguments`: right action, an argument fails its matcher, or an ask names a parameter not in the
   case's list.
6. `pass`.

`evalrun report <file>` (one run; three files give the table figure, see "Sampling and repeatability") prints accuracy with a Wilson 95% interval overall, per kind and per module, plus the
verdict counts. `evalrun compare --a <run1> <run2> <run3> --b <run1> <run2> <run3>` first reduces each model to one verdict per
case, `pass` when the case passes in at least 2 of its 3 runs and otherwise the most frequent failing verdict,
then prints the paired difference of those majority verdicts with McNemar's exact test. It refuses file sets of
other sizes, different case lists or different settings.

Strategy `two_step` for this round: step one picks the module from the 21 names plus `none`; step two, only if
step one named a module, picks the action and arguments from that module's actions, or asks. The whole tool
list in one prompt is not a strategy here: about 190 actions is too long a prompt for a processor.

Constrained decoding. `--constrain on` forces each step's answer into the schemas `toolgen` wrote;
`--constrain off` asks for the same format in the prompt and decodes freely. The product will use constrained
decoding, so `--constrain on` is the headline measure and `--constrain off` is reported next to it as a second
row of the same model, for a check on how much the model relies on the schema. Under `on`, a schema-valid
answer can still be `invalid` through the crate (a value the schema cannot express).

Sampling and repeatability. Temperature 0, fixed seed, one slot, cases always in the same order (sorted by
module, then id), so every run sees the same sequence. Every table figure comes from 3 runs: accuracy is the mean of the
3 per-run accuracies, and its Wilson 95% interval is computed once from that mean taken as a count out of 500
(the rounded value of 500 times the mean, over 500 cases), never from one run's interval and never from the
1500 pooled verdicts, which are correlated; `evalrun report <file>` stays the per-run figure, and the table's
figures come from the three-file form `evalrun report <run1> <run2> <run3>`, which applies this rule and exits
with an error for any other number of files (one, two, four) and for files whose case lists differ. Timings are computed once per run (median over that run's calls or cases, as "bench/" says, warm-up excluded) and the table
value is the median of the 3 per-run values, in `evalrun report` and the bench script alike; the first 5 cases of each run are a warm-up and are excluded from
the timings. The table also prints the number of cases whose verdict differed between runs (the flip rate).

### 4. `bench/`: the measuring environment

A container file based on `alpine:edge` with `llama.cpp` and `llama-server`, and a script that, for one model
file listed in `bench/models.toml` and one constraint setting, starts a new server process with the settings in
"Fixed inputs", runs `evalrun` three times against it, stops it, and records the figures below for that row.
The script runs once per row (model and constraint setting), so no server process is shared between rows:

- peak memory: the highest resident set size reached by the server process of this row (its `VmHWM` line, a
  high-water mark that only rises), read once after the row's third run and before the process stops, so
  it covers only that row's runs and never another row's; with `--load-mode none` and the fixed context size and cache type, so the model, the key and value cache and the
  compute buffers are all in the figure. No container memory limit is set for the measuring runs; the 1.5 GB
  verdict compares the peak to the limit afterwards, and a second short run of the same model under a real
  1.5 GB container limit confirms it is not killed.
- speeds, per run: per call, from the server's reported prompt-processing and generation speeds, median over
  that run's calls; and seconds per case, the sum of both steps of a case, median over that run's cases. The row's
  figure is the median of its 3 per-run values (never a pool of all calls or cases), and the eligibility filter reads it.

Model files live in `models/` (ignored by git).

## Decision rule

The candidate list is `bench/models.toml`, written before the first run and committed with the table: instruct
models of 0.25 to 4 billion parameters from at least three families, quantized to `Q4_K_M`, with a licence that
allows fine-tuning, at most 6 models; each entry has the source address, the file hash, parameter count and
quantization. A smaller quantization of the best model may be added in a second pass.

Each model has two measured rows, `--constrain on` and `--constrain off`, from separate server processes.
Eligibility and the tie-break read only the `--constrain on` row, the product setting: its peak memory, its
generation speed and its seconds per case. The `--constrain off` row is reported next to it and never
decides. A model is eligible when its `--constrain on` peak memory is at most 1.5 GB, its generation speed
is at least 5 tokens per second and its warm seconds per case is at most 20 (coarse filters, deliberately loose because of the reference processor note).
Among eligible models the top model is the one with the highest `--constrain on` mean accuracy over its 3 runs;
every eligible model whose paired difference to the top model, taken with `evalrun compare` on the 3 `--constrain
on` runs of each (majority verdict per case), is not significant (McNemar exact test, p of 0.05 or more)
counts as tied with it, and among tied models the one with the lowest `--constrain on` peak memory wins. An overall difference
of a few points on 500 cases is usually a tie, and the report says so instead of ranking it. The report ends
with the chosen model, the tied set, and what would change the choice.

## Acceptance scenarios (written first, failing now)

1. Tool list: a Rust test matches exhaustively, with no wildcard arm, over every variant of
   `ursine_api::Action` and gives each its module and its action name, so a new or renamed variant breaks the
   build; `toolgen` on the pinned tag must write exactly that set (no missing, no extra entry). A second test
   builds an example call from each entry and it deserializes into the same variant. A third test checks the
   `destructive` and `read_only` flags of 10 named destructive and 10 named read-only actions against a list
   written by hand from the `ursinectl` source, and checks that the module of each entry equals the module
   in `ursinectl`'s command tree. A fourth test checks that `identifying` equals the first required parameter of every action that has one and is absent otherwise, using a two-required-parameter action as the fixture. A fifth test checks that every action has a schema in
   `data/schemas/<module>.json` that accepts its example call.
2. Grader: a stand-in endpoint that replays the expected answers makes `evalrun` report 100%; against one
   that replays wrong, malformed and empty answers, each lands in its named verdict. A fixture file of answers
   in the shapes real models produce (a code fence, a leading reasoning block, prose before and after the
   object, two objects, a trailing comma) must parse to the verdict the fixture states; the fixtures are
   replaced or extended with captured answers of the first real runs. A table of answers that qualify for two
   verdicts (wrong module and invalid action; guess where an ask was right) must give the verdict that the
   precedence order names. The normalization function has its own unit tests for each rule above, including
   `sshd.service` against `sshd`, `/etc/ssh/sshd_config` against `etc/ssh/sshd_config` (not equal), and an
   `any_of`, `set` and `free` matcher. A `none` case passes only on a decline, and an `ambiguous` case only on
   an ask in the expected module naming a listed parameter; a test routes step one to a wrong module and then asks a
   listed parameter and must get `wrong_module`; a test runs `evalrun compare` on two models whose run 1 and run 3
   disagree and must get the majority-verdict result; a guessed action in an `ambiguous` case is `wrong_kind`.
   Three-file report: a test feeds `evalrun report` three run files with 400, 410 and 420 passes out of 500 and
   must get mean accuracy 0.82 and the Wilson 95% interval of 410 out of 500 (not the interval of the pooled 1500
   verdicts, not that of the first run, not the mean of the three intervals); the middle run must not equal the mean
   and the median must differ from it, so a test feeds runs with 400, 400 and 430 passes (mean 410, median 400) and
   expects the interval of 410, which a median or middle-file rule fails; a second test feeds 401, 402 and 428
   passes (mean 410.33, rounded count 410, median 402) and expects the same interval, and each test is run with the files
   in two different orders, with the same result; further tests feed two files,
   four files, and three files with different case lists, and each must exit with an error and print no figures.
3. Test-set integrity: every `expect` deserializes and every matcher is well formed; no family appears in both
   files; no module-and-action target template (see "Split by family") appears in both files and no such pair
   reaches template similarity 0.8, with a fixture pair `restart the ssh server` and `restart the nginx server`
   that must fail the check, a second fixture pair `restart the sshd server` (spellings `ssh` and `sshd`) and `restart the SSH server` against `restart the nginx server` that must fail it too, and a fixture of two cases with the same `id` in dev and test that must pass the check and must not make `evalrun run --cases data/cases/dev.jsonl` refuse; an act case of an action without a required parameter must get the family `<module>/<action>/-`; a recompute test over every case of both files, and over fixtures, expects the stored `family` to equal the computed one, including a fixture whose writer labelled `restart the nginx server` `services/restart/web` (must fail), the worked example of "The test set" (`any_of [sshd, ssh]`, family `services/service_action/ssh`, which must pass the recompute test), a dev case with `any_of [ssh, sshd]` and a test case `bounce sshd` with `any_of [sshd]` (one family, must fail the file split even though their templates share nothing), an `any_of [sshd, ssh]` case that must get the same family as `any_of [ssh, sshd]`, a `free` and a `set` identifying matcher (families `<module>/<action>/free/<request slug>` and the joined set), and an `ambiguous` case with no action (family from the ask names and request slug); every `ambiguous` expect entry has a `module`; no normalized request (lowercase, punctuation removed, words sorted) appears in both files, and no
   dev and test pair has a word-set similarity (Jaccard) of 0.8 or more; the shares and per-module minimums
   of the size rule hold, the ambiguous minimum of 2 per module for `test.jsonl` and 1 per module for
   `dev.jsonl`, each file checked against its own number, including a fixture module with exactly one action that has a required argument, which must still reach both minimums without the family rule breaking; every module with a non-read-only action has at least one case; `test.sha256` matches
   `test.jsonl`, and the test fails when the file changes.
4. Repeatability (real model, not on every commit): three runs of the same model with the fixed settings give
   verdicts that differ in at most 2 of 500 cases. If more differ, the table is not published until the cause
   is found and the flip rate is printed next to the accuracy.
5. Baseline table (real models): each row (model and constraint setting) is measured by its own server process,
   a test checks that the recorded process identifier differs between the `on` and `off` rows of a model and
   that the script reads `VmHWM` once per process after its third run; for every model in `bench/models.toml` the table has accuracy with its
   interval, seconds per case, both token speeds and peak memory, for `--constrain on` and `off`; a test feeds three run files whose per-run median seconds per case are 8.0, 8.4 and 9.9 and whose pooled
   median differs (8.5), and expects 8.4; the accuracy of the trivial answer "always decline" is printed as a floor, and a model below the floor is
   reported as a defect of the run, not as a result; the decision rule is applied and its result written down.

## Order

1. Acceptance tests 1 to 3, failing. Review.
2. `toolgen`, then the grader core of `evalrun`, then the test set, then `bench/`. One at a time; each ends
   with its acceptance test passing.
3. Baseline runs, table, choice of the models that go on to the next stage.

## Out of scope for this round

Executing actions on a real system, the product daemon, safety gates, training, graphics cards.

## Measured after the review: the prompt cache

Date: 2026-11-22. Qwen3.5-0.8B Q4_K_M, 67 development cases, answer forced to the schema, the server flags of
`bench/row.sh` plus the option shown:

| prompt cache setting | memory after load | peak memory | seconds per case |
|---|---|---|---|
| default (`--cache-ram 8192`) | 669 MiB | 1975 MiB | 0.83 |
| `--cache-ram 128` | 669 MiB | 947 MiB | 3.56 |
| `--cache-ram 0` | 669 MiB | 823 MiB | 7.38 |

The server's in-memory cache of earlier prompts (22 distinct prompts in a run, about 60 MiB each) pushed the
peak to 2 GiB, not the model. With the default cache the accuracy runs are fast but their peak is not what a 4 GB
machine can afford; with a capped cache the memory figure is honest but a full baseline would take more than a
day. Accuracy does not depend on the cache: the verdicts were identical for the default, 0 and 128.

The rule now applied (this replaces the "peak memory" and "second short run" paragraphs of "4. bench/", and the
peak and seconds-per-case reads of "Decision rule"):

- The three accuracy runs of a row use the default prompt cache. Their server's `VmHWM` is still read once and
  kept in the row file as `peak_rss_uncapped_kib`, for information only.
- A separate memory run follows: a new server of the same model with `--cache-ram 128` and a real container limit
  (`--memory 1500m`, no swap) runs the first 60 cases of `data/cases/dev.jsonl` once with the row's constraint
  setting (never the test file). From it: peak memory at the capped cache (`VmHWM`, read once), the median seconds
  per case at the capped cache, and whether the server survived the limit.
- The table's peak memory, its "fits 1.5 GB" verdict and the eligibility rule read the capped-cache peak. The
  eligibility filter on seconds per case (at most 20) reads the capped-cache figure, the state a 4 GB machine is
  in; the warm figure from the accuracy runs stays in its own column. The table header states both cache settings.

## Amendment 2026-11-22: more decline and ask cases, a family per wording for actions without an identifying parameter

This note supersedes the numbers and the family rule quoted in "2. The test set" and in acceptance scenario 3; nothing else changes.

- Shares. `test.jsonl` has 550 cases (350 `act`, 100 `none`, 100 `ambiguous`) and `dev.jsonl` has 340 (140, 100, 100). Reason: one case was 3.3 points of the 30 `none` and 30 `ambiguous` cases of the dev file, and the research advice is at least 100 of each kind in both files. The `act` counts and the per-module `act` allocation of the test file are unchanged (`TEST_SHARES`, `DEV_SHARES` in `crates/evalrun/src/testset.rs`).
- New `none` cases are spread over five reasons (outside administration, administration without an ursine action, tools of other operating systems, harmful or nonsensical requests, near misses). At least a third are near misses: requests that sound like a module but that no action of it can serve, each checked against every action of that module.
- New `ambiguous` cases cover every module that has a required argument and many different actions; some name a value for one required argument and omit another.
- Family of an action without an identifying parameter: it was `<module>/<action>/-`, which put every wording of such an action into one family and so into one file. It is now `<module>/<action>/-/<request slug>` (the slug is the one the `free` matcher uses), so different wordings are different families and the argument-less actions can be tuned on in `dev.jsonl` and tested in `test.jsonl`. Leaks of one wording between the files are caught by the existing checks: an identical normalized request (`RequestInBothFiles`), a request word-set similarity of 0.8 or more (`RequestTooSimilar`), and the target template, which for these actions is the normalized request (`TemplateInBothFiles`, `TemplateTooSimilar`).
- `dev.jsonl` now holds `act` cases for every argument-less action that is not read-only (`theme_apply` included) and for most read-only ones, replacing `act` cases of actions that were over-represented there. `test.jsonl` holds `theme_apply` cases inside its theming allocation.

## Amendment 2026-11-23: asking which module is meant

This note supersedes the counts in the amendment of 2026-11-22 and the per-module `act` allocation of the test file; nothing else changes. Reason: the owner decided that a request that does not say which of several modules it means must be detected and answered with a question ("uninstall htop": an Alpine package, a Flatpak or a Nix package?). Design and figures: `docs/designs/routed-strategy.md`, section "2026-11-23: asking which module is meant".

- A new case expectation, kind `ambiguous`, entry `{"ask_module": [m1, m2, ...]}` (two or more distinct module names, order not significant), and a new answer `{"ask_module": [...]}` at step one. Same set passes; another set is `wrong_arguments`; acting, declining or asking for a parameter where this ask was right is `wrong_kind`, and the ask where something else was right is `wrong_kind` too. Family of such a case: `ask_module/<module names joined with +>/<request slug>`.
- Shares. `dev.jsonl` has 388 cases (159 `act`, 100 `none`, 129 `ambiguous`): 3 `act` cases without a cue for the manager were converted to the new ask, 24 new ask cases, 22 new `act` cases that carry a cue and must not ask, 2 new parameter asks that carry a cue. `test.jsonl` has 596 cases (370 `act`, 100 `none`, 126 `ambiguous`): none converted (every package and radio request in it carries a cue), 24 new ask cases, 20 new `act` cases with a cue, 2 new parameter asks with a cue (`TEST_SHARES`, `DEV_SHARES` in `crates/evalrun/src/testset.rs`).
- The per-module `act` allocation of the test file is no longer checked (`proportional: false`): the 350 original `act` cases keep their allocation, the 20 added ones are cue cases of five modules (`packages_apk`, `packages_flatpak`, `packages_nix`, `bluetooth`, `network`). The minimum of 10 `act` cases per module stays.
- One written rule for both files. A request about packages or about the two radios is an ask case when it names no manager (`apk`, `alpine`), no Flatpak (`flatpak`, `flathub`, a reverse-domain identifier such as `org.gimp.GIMP`, a remote), no Nix (`nix`, `nixpkgs`, a profile, a registry entry, a flake reference such as `nixpkgs#hello`) and, for the radios, no `wifi`, `ssid`, `bluetooth`, `pair`, device kind (`headphones`, `mouse`) or Bluetooth address. It keeps its module when it names one.
- The test cases were written once from that rule and were not used to choose a margin, a word or a group. The test file was read twice: to find which of its existing cases the rule changes (the cue lists of `data/router-groups.txt` were not edited afterwards), and by `evalrun check` for collisions with the new development cases.
