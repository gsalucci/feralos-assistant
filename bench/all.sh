#!/usr/bin/env bash
# The whole table: the reference speed run, then every model of bench/models.toml, `on` then
# `off`, one row at a time, then `evalrun table`.
#   bench/all.sh [--allow-other-cpu] <cases file> <out dir>
# One line per finished row goes to <out dir>/progress.log; follow it with
#   tail -f <out dir>/progress.log
# The table is written to <out dir>/table.md and printed.
set -euo pipefail
# shellcheck source=lib.sh
. "$(dirname "$0")/lib.sh"

flag=()
if [ "${1:-}" = --allow-other-cpu ]; then flag=(--allow-other-cpu); shift; fi
[ $# -eq 2 ] || die "usage: bench/all.sh [--allow-other-cpu] <cases file> <out dir>"
cases=$1 out=$2
mkdir -p "$out"
log="$out/progress.log"
mapfile -t models < <(awk '$1 == "name" { gsub(/^[^"]*"|"[^"]*$/, ""); print }' "$ROOT/bench/models.toml")
total=$((${#models[@]} * 2))
build_evalrun
start=$SECONDS done=0

"$ROOT/bench/reference.sh" "${flag[@]}" "$out" >/dev/null
for model in "${models[@]}"; do
  for constrain in on off; do
    "$ROOT/bench/row.sh" "${flag[@]}" "$model" "$constrain" "$cases" "$out" >/dev/null
    done=$((done + 1))
    elapsed=$((SECONDS - start))
    remaining=$((elapsed * (total - done) / done)) # from the rows done so far
    printf '%s rows %d of %d done (%s %s), elapsed %ds, estimated remaining %ds\n' \
      "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$done" "$total" "$model" "$constrain" "$elapsed" "$remaining" >>"$log"
  done
done
"$EVALRUN" table --reference "$out/reference.json" --data-dir "$ROOT/data" "$out"/*.row.json | tee "$out/table.md"
