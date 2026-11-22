#!/usr/bin/env bash
# Measure one row of the baseline table: one model file, one constraint setting.
#   bench/row.sh [--allow-other-cpu] <model name> <on|off> <cases file> <out dir>
# Writes <out dir>/<model>-<setting>-run{1,2,3}.jsonl, <model>-<setting>-limit.jsonl and the row
# file <model>-<setting>.row.json. See docs/designs/stage-0-1-baseline.md, "4. bench/".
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
# The memory-limit check always uses the first 10 development cases: a cut of the frozen test
# file is refused by the freeze rule, and survival does not depend on the answers.
head -n 10 "$ROOT/data/cases/dev.jsonl" >"$base-limit-cases.jsonl"

evalrun_run() { # <out file> <cases file>
  "$EVALRUN" run --endpoint "http://127.0.0.1:$PORT" --model "$model" --cases "$2" \
    --strategy two_step --constrain "$constrain" --data-dir "$ROOT/data" --out "$1" >/dev/null
}

# --- the measuring run: no memory limit, three runs, VmHWM read once at the end -----------------
start_server "$tag" "$MODEL_FILE" || die "the server did not start"
pid=$(docker inspect -f '{{.State.Pid}}' "$NAME")
# shellcheck disable=SC2153
container_id=$CONTAINER_ID
llama_cpp=$(docker exec "$NAME" llama-server --version 2>&1 | head -1)
for n in 1 2 3; do evalrun_run "$base-run$n.jsonl" "$cases"; done
is_running || die "the server died during the runs"
peak_kib=$(awk '/^VmHWM:/ { print $2 }' "/proc/$pid/status")
[ -n "$peak_kib" ] || die "cannot read VmHWM of process $pid"
cleanup

# --- the same model under a real memory limit: does the server survive 10 cases? ---------------
survived=false failed=0
if start_server "$tag-limit" "$MODEL_FILE" --memory "$LIMIT" --memory-swap "$LIMIT"; then
  evalrun_run "$base-limit.jsonl" "$base-limit-cases.jsonl" || true
  is_running && survived=true
fi
oom=$(docker inspect -f '{{.State.OOMKilled}}' "$NAME")
[ -f "$base-limit.jsonl" ] &&
  failed=$(tail -n +2 "$base-limit.jsonl" | jq -s '[.[] | select(.step1.answer == "")] | length')
cleanup

cpu_model=$(grep -m1 '^model name' /proc/cpuinfo | sed 's/^[^:]*: *//')
cpu_flags=$(grep -m1 '^flags' /proc/cpuinfo | sed 's/^[^:]*: *//')
jq -n --arg model "$model" --arg file "$MODEL_FILE" --arg sha "$MODEL_SHA" --arg constrain "$constrain" \
  --arg r1 "$(basename "$base")-run1.jsonl" --arg r2 "$(basename "$base")-run2.jsonl" \
  --arg r3 "$(basename "$base")-run3.jsonl" --arg cid "$container_id" --argjson pid "$pid" \
  --argjson peak "$peak_kib" --arg llama "$llama_cpp" --arg cpu "$cpu_model" --arg flags "$cpu_flags" \
  --arg settings "$SETTINGS" --arg limit "$LIMIT" --argjson survived "$survived" \
  --argjson oom "$oom" --argjson failed "$failed" '{
    model: $model, file: $file, sha256: $sha, constrain: $constrain, runs: [$r1, $r2, $r3],
    container_id: $cid, server_pid: $pid, peak_rss_kib: $peak, llama_cpp: $llama,
    cpu_model: $cpu, cpu_flags: $flags, settings: $settings,
    limit: { memory: $limit, cases: 10, survived: $survived, oom_killed: $oom, failed_requests: $failed }
  }' >"$base.row.json"
echo "row written: $base.row.json"
