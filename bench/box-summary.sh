#!/usr/bin/env bash
# Markdown table from the report texts of a sweep: bench/box-summary.sh <report dir> [models dir]
# Rows are the *-on.report.txt files; the "off" column group is filled when *-off.report.txt exists.
set -euo pipefail
dir=${1:?usage: $0 <report dir> [models dir]} models=${2:-models}
cell() { # <report> <label>: "0.2850 (57/200)" and its interval
  awk -v l="$2" '$1 == l ":" { gsub(/[(),]/, ""); printf "%s (%s/%s)", $2, $3, $5; exit }' "$1"
}
interval() { awk '/^  overall:/ { print $(NF-2) "-" $NF; exit }' "$1"; }
verdicts() { awk '/^verdicts/ { v = 1; next } /^cases whose/ { v = 0 } v { printf "%s %s, ", $1, $2 }' "$1" | sed 's/, $//'; }
echo "| model | size MiB | overall (on) | interval | act | none | ambiguous | verdicts | overall (off) | act off | none off | ambiguous off |"
echo "|---|---|---|---|---|---|---|---|---|---|---|---|"
for on in "$dir"/*-on.report.txt; do
  base=$(basename "$on" -on.report.txt)
  size=$(stat -c %s "$models/$base.gguf" 2>/dev/null | awk '{ printf "%.0f", $1 / 1048576 }')
  off="$dir/$base-off.report.txt"
  o="" a="" n="" m=""
  if [ -f "$off" ]; then o=$(cell "$off" overall) a=$(cell "$off" act) n=$(cell "$off" none) m=$(cell "$off" ambiguous); fi
  echo "| $base | $size | $(cell "$on" overall) | $(interval "$on") | $(cell "$on" act) | $(cell "$on" none) | $(cell "$on" ambiguous) | $(verdicts "$on") | $o | $a | $n | $m |"
done
