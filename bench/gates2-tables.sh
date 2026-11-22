#!/usr/bin/env bash
# Round-two tables from run files, no model call: each variant is a step-one run composed with an
# oracle run (step two with the true module), the code gates replayed on top, then paired with the
# baseline on the same cases.
# usage: bench/gates2-tables.sh <rundir> <workdir>    (rundir holds base, oracle, oracle-null, labels, router ...)
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
E=${EVALRUN:-target/release/evalrun}
D=$1 W=$2
CASES=data/cases/dev.jsonl
mkdir -p "$W"
# variant <name> <step one run> <oracle run> <gates>
variant() {
  local name=$1 one=$2 orc=$3 gates=$4
  "$E" gates compose "$one" "$orc" $CASES "$W/$name.c.jsonl" >/dev/null
  "$E" gates replay "$W/$name.c.jsonl" $CASES "$gates" "$W/$name.jsonl" >/dev/null
  "$E" gates pairs "$W/_base.jsonl" "$W/$name.jsonl" |
    awk -F' [|] ' -v name="$name" '
      $1=="act"||$1=="none"||$1=="ambiguous"||$1=="all" { p[$1]=$4; g[$1]=$5; l[$1]=$6 }
      END { printf "%-28s | act %3d (+%d/-%d) | none %3d (+%d/-%d) | ambiguous %3d (+%d/-%d) | all %3d (+%d/-%d)\n", name,
            p["act"],g["act"],l["act"], p["none"],g["none"],l["none"], p["ambiguous"],g["ambiguous"],l["ambiguous"], p["all"],g["all"],l["all"] }'
}
"$E" gates compose "$D/base.jsonl" "$D/oracle.jsonl" $CASES "$W/_base.jsonl" >/dev/null
shift 2
while [ $# -gt 0 ]; do variant "$1" "$2" "$3" "$4"; shift 4; done
