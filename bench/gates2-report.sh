#!/usr/bin/env bash
# All round-two tables of one model from its run files (no model call).
# usage: bench/gates2-report.sh <tag>      (run files in results/gates2/<tag>, router files in results/gates2/router)
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
E=${EVALRUN:-target/release/evalrun}
tag=$1 D=results/gates2/$1 R=results/gates2/router W=${WORK:-target/w}/$1
CASES=data/cases/dev.jsonl
T=bench/gates2-tables.sh
mkdir -p "$W"
have() { [ -s "$1" ]; }
echo "## $tag: step one alone"
runs=("$D/base.jsonl" "$D/reverse.jsonl")
for r in labels labels-rev router router-rev router-full; do have "$D/$r.jsonl" && runs+=("$D/$r.jsonl"); done
"$E" gates stepone "${runs[@]}" "$R/names-0.jsonl" "$R/names-2.5.jsonl" "$R/full-0.jsonl" "$R/full-4.5.jsonl"
echo "## $tag: step-one decisions changed by reversing the module order"
"$E" gates order "$D/base.jsonl" "$D/reverse.jsonl"
for r in labels router; do have "$D/$r-rev.jsonl" && "$E" gates order "$D/$r.jsonl" "$D/$r-rev.jsonl" | sed "s/^/$r: /"; done
echo "## $tag: end to end, paired with the baseline (gained/lost cases)"
O=$D/oracle.jsonl N=$D/oracle-null.jsonl B=$D/base.jsonl
args=(base+none "$B" "$O" "" span "$B" "$O" span optional "$B" "$O" optional "optional+span" "$B" "$O" "optional,span")
have "$N" && args+=(null "$B" "$N" null "null+span" "$B" "$N" "null,span" "null+optional" "$B" "$N" "null,optional" "null+optional+span" "$B" "$N" "null,optional,span")
for r in labels router router-full; do
  have "$D/$r.jsonl" || continue
  args+=("$r" "$D/$r.jsonl" "$O" "" "$r+span" "$D/$r.jsonl" "$O" span "$r+optional+span" "$D/$r.jsonl" "$O" "optional,span")
  have "$N" && args+=("$r+null+optional+span" "$D/$r.jsonl" "$N" "null,optional,span")
done
args+=("router-only-names" "$R/names-2.5.jsonl" "$O" "" "router-only-full" "$R/full-4.5.jsonl" "$O" "" "router-only-full+optional+span" "$R/full-4.5.jsonl" "$O" "optional,span")
have "$N" && args+=("router-only-full+all" "$R/full-4.5.jsonl" "$N" "null,optional,span")
"$T" "$D" "$W" "${args[@]}"
if have "$N"; then
  echo "## $tag: null events of the null gate (replay on the null oracle run), by kind and verdict"
  jq -rs '.[1:][] | select(.gate.events | map(startswith("null:")) | any) | [.kind, .verdict] | @tsv' "$W/null.jsonl" | sort | uniq -c
  echo "-- cases of the baseline that passed and fail under null alone"
  jq -rs '.[1:][] | [.id, .kind, .verdict] | @tsv' "$W/_base.jsonl" > "$W/b.tsv"
  jq -rs '.[1:][] | [.id, .kind, .verdict] | @tsv' "$W/null.jsonl" > "$W/n.tsv"
  join -t $'\t' <(sort "$W/b.tsv") <(sort "$W/n.tsv") | awk -F'\t' '$3=="pass" && $5!="pass" {print $2, $1, $5}' | sort | head -20
fi
echo "## $tag: decline thresholds fitted on the even half, reported on the odd half"
for r in labels router; do
  have "$D/$r.jsonl" || continue
  "$E" gates compose "$D/$r.jsonl" "$O" $CASES "$W/fit-$r.jsonl" >/dev/null
  echo "-- $r"
  "$E" gates fit "$W/fit-$r.jsonl" | grep -E "^fitted"
done
"$E" gates compose "$B" "$O" $CASES "$W/fit-base.jsonl" >/dev/null
echo "-- plain (first word piece only)"
"$E" gates fit "$W/fit-base.jsonl" | grep -E "^fitted"
echo "## $tag: argument error classes (oracle run, true module)"
"$E" gates args "$O" $CASES
