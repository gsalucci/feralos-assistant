#!/usr/bin/env bash
# The tables of docs/designs/dialogue-result.md for one recorded model. No server: the model's
# answers are replayed from results/dialogue/<tag>-answers.jsonl.
# usage: bench/dialogue-report.sh <tag> [router threshold]
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
E="$ROOT/target/release/evalrun"
tag=$1 th=${2:-4.5}
A="$ROOT/results/dialogue/$tag-answers.jsonl"
out="$ROOT/results/dialogue/$tag"
mkdir -p "$out"
row() { # label person json
  echo "$3" | jq -r --arg l "$1" --arg p "$2" '.[$p] | "| \($l) | \(.wrong_read) of \(.act_read) | \(.wrong_change) of \(.act_change - .act_destructive) | \(.wrong_destructive) of \(.act_destructive) | \(.unserved_certain_read) / \(.unserved_certain_change) | \(.wrong_executed_reads) / \(.wrong_executed_changes) / \(.wrong_executed_destructive) | \(.resolved_no_form) of \(.act) | \(.resolved_two_turns) | \(.resolved_form) | \(.turns_resolved) | \(.recall[0]) / \(.recall[1]) / \(.recall[2]) | \(.states | to_entries | map("\(.key) \(.value)") | join(", ")) |"'
}
head="| variant | wrong reads shown as certain | wrong non-destructive changes | wrong destructive | no action serves or value missing, shown as certain (read / change) | wrong reads / changes / destructive executed | resolved without the form | in two turns | ended in the form | turns of resolved | first offer holds the right action, 1 / 3 / 5 | first states |"
sep="|---|---|---|---|---|---|---|---|---|---|---|---|"
for set in dev threshold heldout; do
  for person in careful careless; do
    {
      echo "$head"; echo "$sep"
      for decline in choose out; do
        for v in "every_change (the plan as reviewed)|--confirm every" "destructive_only, list as shipped (empty)|--confirm destructive" "destructive_only, every non-destructive action unconfirmed (measurement)|--confirm destructive --unconfirmed all" "destructive_only, reads listed too (empty list: every read confirmed)|--confirm destructive --reads listed"; do
          label=${v%%|*}; flags=${v#*|}
          # shellcheck disable=SC2086
          j=$("$E" dialogue sim --answers "$A" --set "$set" --threshold "$th" --person "$person" --decline "$decline" $flags --json)
          row "$label, decline: $decline" "$person" "$j"
        done
      done
    } > "$out/summary-$set-$person.md"
  done
done
{
  echo "| router threshold | wrong reads shown as certain | wrong changes | wrong destructive | no action serves, shown as certain (read / change) | resolved without the form, any turns | in two turns | total turns of act requests |"
  echo "|---|---|---|---|---|---|---|---|"
  for t in 0 1 2 3 3.5 4 4.5 5 6; do
    j=$("$E" dialogue sim --answers "$A" --set threshold --person careless --threshold "$t" --json --confirm every)
    echo "$j" | jq -r --arg t "$t" '.careless | "| \($t) | \(.wrong_read) | \(.wrong_change) | \(.wrong_destructive) | \(.unserved_certain_read) / \(.unserved_certain_change) | \(.resolved_no_form) of \(.act) | \(.resolved_two_turns) | \(.turns_all_act) |"'
  done
} > "$out/calibration-threshold-half.md"
for set in dev threshold heldout live live-b easy; do
  "$E" dialogue sim --answers "$A" --set "$set" --threshold "$th" --confirm every > "$out/sim-$set-every-change.md"
done
"$E" dialogue signals --answers "$A" --set dev+threshold --threshold "$th" > "$out/signals.md"
"$E" dialogue sim --answers "$A" --set dev --threshold "$th" --person both --mutant first --confirm every > "$out/control-first-is-certain.md"
"$E" dialogue sim --answers "$A" --set dev --threshold "$th" --person both --null --confirm every > "$out/control-null-build.md"
"$E" dialogue unconfirmed-list --answers "$A" --set dev+unseen --threshold "$th" > "$out/unconfirmed-list.md"

# every wrong single candidate shown as certain (reads, changes, destructive), with its request
rm -f "$out/outcomes-careless.jsonl"
"$E" dialogue sim --answers "$A" --set dev+unseen --threshold "$th" --person careless --confirm destructive --unconfirmed all --outcomes "$out/outcomes-careless.jsonl" > /dev/null
jq -r 'select(.wrong_certain != null and (.first == "Confirm" or .first == "RunChange" or .first == "RunRead")) | [.id, .set, .gold, .first, (.shown.action + " " + (.shown.args | tostring)), (.gold_action // "-"), .wrong_certain, .request] | @tsv' "$out/outcomes-careless.jsonl" > "$out/wrong-certain.tsv"
echo "written to $out"
