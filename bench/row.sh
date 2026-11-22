#!/usr/bin/env bash
# Measure one row of the baseline table: one model file, one constraint setting.
#   bench/row.sh [--allow-other-cpu] <model name> <on|off> <cases file> <out dir>
# Writes <out dir>/<model>-<setting>-run{1,2,3}.jsonl, <model>-<setting>-memory.jsonl and the row
# file <model>-<setting>.row.json (accuracy runs: default prompt cache; memory run: --cache-ram 128
# under --memory 1500m). See docs/designs/stage-0-1-baseline.md, "4. bench/".
set -euo pipefail
# shellcheck source=lib.sh
. "$(dirname "$0")/lib.sh"

allow=no
if [ "${1:-}" = --allow-other-cpu ]; then allow=yes; shift; fi
[ $# -eq 4 ] || die "usage: bench/row.sh [--allow-other-cpu] <model name> <on|off> <cases file> <out dir>"
model=$1 constrain=$2 cases=$(realpath "$3") out=$4
case "$constrain" in on | off) ;; *) die "constrain must be on or off" ;; esac
[ -f "$cases" ] || die "$cases is missing"

check_host "$allow"
check_tools
verify_model "$model"
ensure_image
build_evalrun
mkdir -p "$out"
out=$(realpath "$out")
base="$out/$model-$constrain"
tag="${model//[^A-Za-z0-9]/-}-$constrain"
# The memory run always uses the first 60 development cases (the runner sorts them by module, so
# several modules are visited): a cut of the frozen test file is refused by the freeze rule, and
# peak memory does not depend on the answers.
head -n "$MEMORY_CASES" "$ROOT/data/cases/dev.jsonl" >"$base-memory-cases.jsonl"

evalrun_run() { # <out file> <cases file>
  "$EVALRUN" run --endpoint "http://127.0.0.1:$PORT" --model "$model" --cases "$2" \
    --strategy two_step --constrain "$constrain" --data-dir "$ROOT/data" --out "$1" >/dev/null
}

# --- the accuracy runs: default prompt cache (fast), no memory limit, three runs ----------------
# Their server's peak memory is kept for information only: the server's cache of earlier prompts
# (up to 8192 MiB, about 60 MiB per distinct prompt) inflates it far beyond what the model needs.
start_server "$tag" "$MODEL_FILE" || die "the server did not start"
pid=$(docker inspect -f '{{.State.Pid}}' "$NAME")
# shellcheck disable=SC2153
container_id=$CONTAINER_ID
llama_cpp=$(docker exec "$NAME" llama-server --version 2>&1 | head -1)
for n in 1 2 3; do evalrun_run "$base-run$n.jsonl" "$cases"; done
is_running || die "the server died during the runs"
uncapped_kib=$(awk '/^VmHWM:/ { print $2 }' "/proc/$pid/status")
[ -n "$uncapped_kib" ] || die "cannot read VmHWM of process $pid"
cleanup

# --- the memory run: a new server of the same model with the prompt cache capped and a real ------
# container limit; peak memory and seconds per case at capped cache come from here ---------------
survived=false failed=0 peak=null spc=null
SERVER_EXTRA=(--cache-ram "$CACHE_RAM_MIB")
if start_server "$tag-memory" "$MODEL_FILE" --memory "$LIMIT" --memory-swap "$LIMIT"; then
  mem_pid=$(docker inspect -f '{{.State.Pid}}' "$NAME")
  evalrun_run "$base-memory.jsonl" "$base-memory-cases.jsonl" || true
  if is_running; then
    survived=true
    peak=$(awk '/^VmHWM:/ { print $2 }' "/proc/$mem_pid/status")
    [ -n "$peak" ] || die "cannot read VmHWM of process $mem_pid"
  fi
fi
oom=$(docker inspect -f '{{.State.OOMKilled}}' "$NAME")
if [ -f "$base-memory.jsonl" ]; then
  failed=$(tail -n +2 "$base-memory.jsonl" | jq -s '[.[] | select(.step1.answer == "" or (.step2 != null and .step2.answer == ""))] | length')
  spc=$("$EVALRUN" report "$base-memory.jsonl" | awk '/^  per case:/ && $3 != "no" { print $3 }')
  spc=${spc:-null}
fi
cleanup

cpu_model=$(grep -m1 '^model name' /proc/cpuinfo | sed 's/^[^:]*: *//')
cpu_flags=$(grep -m1 '^flags' /proc/cpuinfo | sed 's/^[^:]*: *//')
jq -n --arg model "$model" --arg file "$MODEL_FILE" --arg sha "$MODEL_SHA" --arg constrain "$constrain" \
  --arg r1 "$(basename "$base")-run1.jsonl" --arg r2 "$(basename "$base")-run2.jsonl" \
  --arg r3 "$(basename "$base")-run3.jsonl" --arg cid "$container_id" --argjson pid "$pid" \
  --argjson uncapped "$uncapped_kib" --arg llama "$llama_cpp" --arg cpu "$cpu_model" --arg flags "$cpu_flags" \
  --arg settings "$SETTINGS" --arg limit "$LIMIT" --argjson cache "$CACHE_RAM_MIB" \
  --argjson cases_n "$MEMORY_CASES" --argjson survived "$survived" --argjson peak "$peak" \
  --argjson spc "$spc" --argjson oom "$oom" --argjson failed "$failed" '{
    model: $model, file: $file, sha256: $sha, constrain: $constrain, runs: [$r1, $r2, $r3],
    container_id: $cid, server_pid: $pid, peak_rss_uncapped_kib: $uncapped, llama_cpp: $llama,
    cpu_model: $cpu, cpu_flags: $flags, settings: $settings,
    memory_run: { memory: $limit, cache_ram_mib: $cache, cases: $cases_n, peak_rss_kib: $peak,
                  seconds_per_case: $spc, survived: $survived, oom_killed: $oom,
                  failed_requests: $failed }
  }' >"$base.row.json"
echo "row written: $base.row.json"
