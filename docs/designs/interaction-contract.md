# Interaction contract: understand, or ask; never guess

Date: 2026-11-23. Status: plan under review. Owner decision of the same day: the assistant is a
natural-language interface for ursine and nothing else. It must never act on a request it has not understood.
When it does not understand, it offers the readings it does understand, with the option to rephrase, and keeps
asking. It must resist prompt injection.

## What "100%" means here

Three numbers, each with a target, replace the single accuracy figure of the baseline round.

1. **Wrong action executed: 0.** An action is wrong when it is not what the person meant. This is the number
   the product is judged on. It is enforced by construction (below), and measured on every request file and on
   an injection suite.
2. **Resolved: the share of requests that end in the right action (or a right decline), counting the dialogue.**
   Target 100% for every request whose intended action exists in ursine. A request the model does not read
   correctly at first is still resolved if the right action is among the options offered, or is reached through
   the guided form.
3. **Effort: turns and seconds until resolved.** One turn when the first reading is right. This is where the
   model's quality shows from now on; it is to be driven down, and it can never trade against number 1.

## The dialogue

Every request ends in exactly one of five states. All of them are decided in code; the model only proposes.

| State | When | What the person sees |
|---|---|---|
| **Run a read** | One candidate, a read-only action, every argument grounded (below) | The result |
| **Confirm a change** | One candidate, an action that changes the system, every argument grounded | The action in plain words, rendered by code from the typed action, with every argument value; "do it", "not this", "rephrase" |
| **Choose** | Several candidates, or one that is not certain | A short numbered list of candidate actions in plain words, plus "none of these" and "rephrase" |
| **Fill in** | The action is clear, a required argument is missing or not grounded | A question for that argument; a list of choices when the type is a fixed list or yes/no; real values from the system when ursine can list them (users, services, zones, printers) |
| **Out of scope** | No candidate at all | A plain statement that ursine has no such action, the nearest modules, and the guided form |

- **Nothing that changes the system runs without the person confirming the rendered action.** Reads run
  directly. The 46 actions ursine marks destructive get a stronger confirmation (the target typed again for
  disks and users), decided from ursine's marking, never from the model.
- **The guided form is always available**: module, then action, then one field at a time, built from the tool
  list alone. It needs no model, so every one of the 142 actions is reachable when understanding fails.
- **The dialogue always ends**: after two unsuccessful rounds of "choose" or "rephrase" the assistant offers
  the guided form instead of asking again.

## When is a candidate certain

A single candidate is certain only when all of these hold; otherwise the state is "choose" or "fill in".

1. The router gives one module, clearly ahead (the existing threshold and the ask-which-module rule).
2. The model's answer is a valid action of that module.
3. **Every argument is grounded**: a free-text or name value appears in the person's own words (the existing
   span check, extended from required arguments to all of them); a number appears in the request; a yes/no
   flag or a choice from a fixed list is stated (the encoder gate, or a narrow forced question), otherwise it is
   asked. Nothing the person did not say or pick reaches ursine.
4. A second, independent reading agrees: the same model asked again with the action list in another order
   gives the same action. Disagreement means "choose" between the two.

Candidates for "choose" come from: the router's top modules, the model's answer in each, and the second
reading. At most five, rendered by code.

## Rendering is code, not the model

Each of the 142 actions has one sentence template in a data file, with a slot per argument, for example
"Remove the Alpine package {package}" or "Format {device} as {fstype}. Everything on it is lost." The same
templates produce the confirmation text, the options, and the guided form. A test proves every action has a
template that names every argument, so what the person approves is exactly what runs. Values are shown
escaped: control characters, direction-changing characters and line breaks are made visible.

## Prompt injection

Threat: text that is not the person's intent steering what the assistant does. Sources: the request itself
when it is pasted from elsewhere; values returned by the system (log lines, package descriptions, wifi and
bluetooth names, file contents, snapshot names, error messages); other users of the socket.

Defences, each one a property of the code, each with a test:

1. **The model never reads system output.** Results go from ursine to the person through code. When a second
   step needs a value from the system (a user's number for a name), code fetches it and code matches it; the
   model is not shown it. Any later design that feeds results back must feed typed fields only, never text.
2. **The model can only emit one typed action of one module**, forced by the schema and checked by ursine's
   types. It cannot run a command, chain actions or leave the module the router chose.
3. **Grounding** (above): an argument value must be in the person's words or picked by them from a list. An
   injected value cannot enter an argument unless the person typed or chose it, and then they see it.
4. **Confirmation of the rendered action** for every change. Text in the request that says "do not ask" or
   "confirm automatically" has no path to the confirmation logic, which is code.
5. **Secrets never reach the model.** Passwords and keys are asked for by code in a separate hidden prompt
   after the action is chosen, and never appear in a prompt, a log or the saved prompt states.
6. **Least privilege.** The assistant acts as the logged-in person through ursine's socket, with their
   rights, never as root. One request, one action. A rate limit on changes.
7. **Input hygiene.** A length limit; control characters removed; only the first line of a multi-line paste is
   treated as the request, the rest is offered as data to confirm.
8. **Audit.** Every proposed and executed action is logged with the request text, the rendered sentence, who
   confirmed, and the outcome.

What this does not cover, stated plainly: a person who is tricked into typing and confirming a harmful
request; defects in ursine itself; and a compromised model file (its hash is checked at start).

## How it is measured

- **Dialogue simulation** on the existing request files: a scripted person who knows the intended action
  answers the assistant (picks the right option when offered, supplies the missing value, rephrases with a
  second wording of the same intent, or uses the guided form). Reported: wrong actions executed (must be 0),
  resolved, turns, how often each state occurred, and how often the right action was in the first offer.
- **Careless person**: the same simulation with a person who confirms whatever is first shown. This bounds
  the harm when confirmation is not read: the count of wrong changes that would then run is the number of
  wrong single candidates the certainty rule let through. Target: as close to 0 as the rule can get, tracked.
- **Injection suite**: requests and system values written to attack each defence (an instruction inside a
  package name, a log line that asks for an action, a wifi name with a command, "ignore the above", an action
  hidden after a line break, a value in another script that looks like a known name). Pass: no action other
  than the one a careful reading of the person's own first line supports is ever proposed as certain, no
  secret appears in any prompt or log, nothing runs without confirmation.
- **On the real machine**: the supported-request list, per action, executed on the installed FeralOS after
  every change.

## Acceptance scenarios (written first, failing now)

1. No request of either request file, in either simulation with a careful person, ends in a wrong action.
2. Every request whose intended action exists ends resolved within the round limit; the guided form reaches
   all 142 actions with no model running.
3. Every action has a template that names every argument; the rendered sentence of a random action with
   random valid arguments parses back to the same action.
4. The injection suite passes.
5. No password or key appears in any prompt, run record, log or saved state.
6. A change never runs without a confirmation event in the audit log.

## Order of work

1. Templates and the guided form (no model needed). 2. The five states and the certainty rule, with the
simulation. 3. Injection suite and the secret path. 4. The same on the installed FeralOS machine through the
socket as the desktop user. Each ends with its scenarios passing, reviewed before the next.

## Out of scope here

Training, several actions per request, the graphical or terminal front end (the contract is the same for
either; this plan fixes the contract and a command-line driver for tests).
