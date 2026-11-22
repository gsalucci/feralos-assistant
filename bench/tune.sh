#!/usr/bin/env bash
# One server-tuning measurement: start a llama-server container with the baseline settings plus
# your changes, run evalrun against it, read the server's peak memory, print one summary line.
#   bench/tune.sh <label> <model file> <cases file> <out dir> [options] [-- <llama-server args>]
# Options: --reps N (runs on the same server, default 1), --order sorted|given (default sorted),
#   --constrain on|off (default on), --slots (prepare the 22 prompt states on disk first and run
#   with --slot-dir), --ref <run file> (count verdict changes against it),
#   --cpus <list> (default 4-7), --port <n> (default 48630).
# Environment: EVALRUN (path of the evalrun binary), TUNE_DOCKER_ARGS (extra docker run flags).
# The llama-server arguments after `--` come last, so they override the baseline (later wins).
# Container name: fa-tune-<label>. Writes <out>/<label>-r<i>.jsonl, <label>.server.log and appends
# a line to <out>/summary.tsv. Only the container it started is ever stopped.
set -euo pipefail
export LC_ALL=C

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
IMAGE=feralos-assistant-bench:edge
die() { echo "error: $*" >&2; exit 1; }
[ $# -ge 4 ] || die "usage: bench/tune.sh <label> <model file> <cases file> <out dir> [options] [-- <llama-server args>]"
label=$1 model_file=$2 cases=$(realpath "$3") out=$4
shift 4
reps=1 order=sorted constrain=on slots=no ref="" cpus=4-7 port=48630 keep_slots=""
while [ $# -gt 0 ]; do
  case "$1" in
    --reps) reps=$2; shift 2 ;;
    --order) order=$2; shift 2 ;;
    --constrain) constrain=$2; shift 2 ;;
    --slots) slots=yes; shift ;;
    --slot-dir) slots=yes; keep_slots=$(realpath -m "$2"); shift 2 ;;
    --ref) ref=$(realpath "$2"); shift 2 ;;
    --cpus) cpus=$2; shift 2 ;;
    --port) port=$2; shift 2 ;;
    --) shift; break ;;
    *) die "unknown option $1" ;;
  esac
done
extra=("$@")
mkdir -p "$out"
out=$(realpath "$out")
name="fa-tune-$label"
[ -f "$ROOT/models/$model_file" ] || [ -f "/home/moze/Sources/feralos-assistant/models/$model_file" ] || die "no model $model_file"
models_dir=/home/moze/Sources/feralos-assistant/models
evalrun="${EVALRUN:-$ROOT/target/release/evalrun}"
[ -x "$evalrun" ] || die "build evalrun first (cargo build --release -p evalrun)"

base=(-t 4 -c 4096 --parallel 1 --load-mode none --cache-type-k f16 --cache-type-v f16
  --jinja --chat-template-kwargs '{"enable_thinking":false}' --host 0.0.0.0 --port 8080)
slot_host=${keep_slots:-$out/slots-$label}
docker_extra=()
if [ "$slots" = yes ]; then
  mkdir -p "$slot_host"
  # A state belongs to one model: the folder records its model (file name and size) and is not reused for another.
  identity="$model_file $(stat -c %s "$models_dir/$model_file")"
  if ls "$slot_host"/*.bin >/dev/null 2>&1 && [ "$(cat "$slot_host/.model" 2>/dev/null)" != "$identity" ]; then
    die "$slot_host holds states of another model (or none is recorded); give an empty --slot-dir"
  fi
  docker_extra=(-v "$slot_host:/slots")
  extra+=(--slot-save-path /slots)
fi

cleanup() {
  docker rm -f "$name" >/dev/null 2>&1 || true
  # The container wrote the state files as root: remove them through a container.
  if [ -z "$keep_slots" ] && [ -d "$slot_host" ]; then
    docker run --rm -v "$slot_host:/s" "$IMAGE" sh -c 'rm -rf /s/* /s/.[!.]*' >/dev/null 2>&1 || true
    rmdir "$slot_host" 2>/dev/null || true
  fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM
docker rm -f "$name" >/dev/null 2>&1 || true

started=$(date +%s.%N)
# shellcheck disable=SC2086
docker run -d --name "$name" --cpuset-cpus "$cpus" -p "127.0.0.1:$port:8080" ${TUNE_DOCKER_ARGS:-} \
  -v "$models_dir:/models:ro" "${docker_extra[@]}" "$IMAGE" \
  llama-server -m "/models/$model_file" "${base[@]}" "${extra[@]}" >/dev/null || die "docker run failed"
until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
  [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || { docker logs "$name" 2>&1 | tail -5; die "server died while loading"; }
  sleep 0.2 # poll interval of the readiness check
done
load_s=$(echo "$(date +%s.%N) - $started" | bc)
pid=$(docker inspect -f '{{.State.Pid}}' "$name")
rss_load=$(awk '/^VmRSS:/ { print int($2/1024) }' "/proc/$pid/status")

prep_s=0 slot_mb=0
slot_arg=()
if [ "$slots" = yes ]; then
  # A directory given with --slot-dir that already holds states is reused as it is (the states do
  # not depend on threads or batch sizes, but do on the model, the cache types and the context).
  if ! ls "$slot_host"/*.bin >/dev/null 2>&1; then
    t0=$(date +%s.%N)
    "$evalrun" prepare-slots --endpoint "http://127.0.0.1:$port" --model "$model_file" --slot-dir "$slot_host" \
      --data-dir "$ROOT/data" >"$out/$label.prepare.txt"
    prep_s=$(echo "$(date +%s.%N) - $t0" | bc)
    echo "$identity" >"$slot_host/.model"
  fi
  slot_mb=$(du -sm "$slot_host" | cut -f1)
  slot_arg=(--slot-dir "$slot_host")
fi

summary() { # <run file> -> tab separated figures
  jq -rs --slurpfile ref "${ref:-/dev/null}" '
    def med: sort | if length == 0 then 0 else (.[length/2|floor]) end;
    (.[1:]) as $r
    | ($r | length) as $n
    | [$r[] | (.step1.wall_seconds + (.step2.wall_seconds // 0))] as $w
    | [$r[] | .step1, (.step2 // empty)] as $steps
    | ([$steps[] | .prompt_tokens - .cached_tokens] | add) as $proc
    | ([$steps[] | .prompt_seconds] | add) as $ps
    | ([$steps[] | .answer_tokens] | add) as $gt
    | ([$steps[] | .generation_seconds] | add) as $gs
    | ([$steps[] | .cached_tokens] | add) as $cached
    | ([$steps[] | .prompt_tokens] | add) as $pt
    | ([$steps[] | .restore_seconds] | add) as $rs
    | ($r | map(select(.verdict == "pass")) | length) as $pass
    | ($r | map(select(.step1.answer == "" or (.step2 != null and .step2.answer == ""))) | length) as $failed
    | (if ($ref | length) > 0 then
        ([$ref[1:][] | {(.id): .verdict}] | add) as $rv
        | [$r[] | select($rv[.id] != .verdict)] | length
      else "-" end) as $flips
    | [$n, ($w | add / length * 100 | round / 100), (($w[5:] // $w) | med * 100 | round / 100), ($w | max * 100 | round / 100),
       ($proc / $ps | round), ($gt / $gs | round), ($cached * 100 / $pt | round),
       (if $rs > 0 then ($rs * 1000 / ($steps | length) | round) else 0 end), $pass, $failed, $flips] | @tsv
  ' "$1"
}

for i in $(seq 1 "$reps"); do
  t0=$(date +%s.%N)
  "$evalrun" run --endpoint "http://127.0.0.1:$port" --model "$model_file" --cases "$cases" \
    --strategy two_step --constrain "$constrain" --data-dir "$ROOT/data" --order "$order" \
    "${slot_arg[@]}" --out "$out/$label-r$i.jsonl" >/dev/null
  total=$(echo "$(date +%s.%N) - $t0" | bc)
  load=$(cut -d" " -f1-3 /proc/loadavg | tr " " "/")
  [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || die "the server died during run $i"
  peak=$(awk '/^VmHWM:/ { print int($2/1024) }' "/proc/$pid/status")
  # label rep model load_s rss_after_load_MiB peak_MiB | n mean median max prompt_tps gen_tps cached% restore_ms pass failed flips | total_s prep_s slot_MiB load1/5/15
  printf '%s\t%s\t%s\t%.1f\t%s\t%s\t%s\t%.1f\t%.1f\t%s\t%s\n' "$label" "$i" "$model_file" "$load_s" "$rss_load" "$peak" \
    "$(summary "$out/$label-r$i.jsonl")" "$total" "$prep_s" "$slot_mb" "$load" | tee -a "$out/summary.tsv"
done
docker logs "$name" >"$out/$label.server.log" 2>&1 || true
