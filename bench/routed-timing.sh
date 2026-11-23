#!/usr/bin/env bash
# Speed and memory of strategy `routed` with the recommended server line (prompt states on disk,
# --cache-ram 0, context 1024, --load-mode none), one model, one memory limit, on THIS machine.
#   bench/routed-timing.sh <model file> <out dir> [--memory <limit>] [--reps N] [--port N]
# Container fa-routed-<model>[-<limit>]-<port>, image feralos-assistant-bench:edge, processors 0-3, four
# threads, one server answering at a time. Models are read from the shared models folder, else
# from models/ of this worktree. Before every timing run it waits (at most 20 minutes) for a
# one-minute load under 3; a run that went ahead anyway is marked `busy`. Appends one line per
# timing run to <out dir>/timing.tsv:
#   model limit rep load1_before load1_after sent declined median_s worst_s prompt_tps gen_tps
#   passes failed peak_mib first_s load_s prep_s state_mib survived quiet
# Peak memory is VmHWM of the server process after all runs of that server start.
set -euo pipefail
export LC_ALL=C
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
IMAGE=feralos-assistant-bench:edge
SHARED=$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir)/../models
die() { echo "error: $*" >&2; exit 1; }
[ $# -ge 2 ] || die "usage: bench/routed-timing.sh <model file> <out dir> [--memory <limit>] [--reps N] [--port N]"
model=$1 out=$2
shift 2
limit="" reps=3 port=48680
while [ $# -gt 0 ]; do
  case "$1" in
    --memory) limit=$2; shift 2 ;;
    --reps) reps=$2; shift 2 ;;
    --port) port=$2; shift 2 ;;
    *) die "unknown option $1" ;;
  esac
done
mkdir -p "$out"
out=$(realpath "$out")
if [ -f "$SHARED/$model" ]; then dir=$(realpath "$SHARED"); else dir=$ROOT/models; fi
[ -f "$dir/$model" ] || die "no model $model"
evalrun=$ROOT/target/release/evalrun
[ -x "$evalrun" ] || die "build evalrun first"
tag=$(basename "$model" .gguf | tr -c 'A-Za-z0-9\n' - | tr 'A-Z' 'a-z')${limit:+-$limit}-$port
name="fa-routed-$tag"
slots="$out/slots-$tag"
mkdir -p "$slots"
cases="$out/cases-68.jsonl"
if [ ! -f "$cases" ]; then
  # Every fifth development case, in a fixed shuffle (a daemon gets its requests unsorted).
  awk 'NR % 5 == 1' "$ROOT/data/cases/dev.jsonl" | awk 'BEGIN{srand(7)}{printf "%.9f\t%s\n", rand(), $0}' | sort -n | cut -f2- >"$cases"
fi
grep -m1 '"kind":"act"' "$cases" >"$out/case-first.jsonl"

cleanup() {
  docker rm -f "$name" >/dev/null 2>&1 || true
  # The container wrote the state files as root: remove them through a container.
  docker run --rm -v "$slots:/s" "$IMAGE" sh -c 'rm -rf /s/* /s/.[!.]*' >/dev/null 2>&1 || true
  rmdir "$slots" 2>/dev/null || true
}
# A live container of this name belongs to another run: refuse before the cleanup trap can remove it.
[ -z "$(docker ps -q -f "name=^$name\$")" ] || die "container $name is running (same model, memory limit and port): use another --port"
docker rm -f "$name" >/dev/null 2>&1 || true
trap cleanup EXIT
trap 'exit 130' INT TERM

load1() { cut -d' ' -f1 /proc/loadavg; }
# Wait up to 20 minutes for a quiet machine (one-minute load under 3); print quiet or busy.
wait_quiet() {
  local i
  for i in $(seq 1 240); do
    awk -v l="$(load1)" 'BEGIN { exit !(l < 3) }' && { echo quiet; return; }
    sleep 5 # polling for a quiet machine; the figure being waited on is the load itself
  done
  echo busy
}

flags=(-m "/models/$model" -t 4 -c 1024 --parallel 1 --load-mode none --cache-type-k f16 --cache-type-v f16
  --jinja --chat-template-kwargs '{"enable_thinking":false}' --cache-ram 0 --slot-save-path /slots
  --host 0.0.0.0 --port 8080)
mem=()
[ -n "$limit" ] && mem=(--memory "$limit" --memory-swap "$limit")
up() { # wait for /health; false when the server died first (the limit killed it)
  until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
    [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || return 1
    sleep 0.2 # readiness poll
  done
}
row() { printf '%s\t' "$@" | sed 's/\t$//' >>"$out/timing.tsv"; printf '\n' >>"$out/timing.tsv"; }

t0=$(date +%s.%N)
docker run -d --name "$name" --cpuset-cpus 0-3 -p "127.0.0.1:$port:8080" "${mem[@]}" \
  -v "$dir:/models:ro" -v "$slots:/slots" "$IMAGE" llama-server "${flags[@]}" >/dev/null || die "docker run failed"
if ! up; then
  row "$model" "${limit:-none}" 0 "$(load1)" "$(load1)" - - - - - - - - - - - - - no -
  echo "$model ${limit:-none}: the server died while loading (oom=$(docker inspect -f '{{.State.OOMKilled}}' "$name"))"
  exit 0
fi
load_s=$(echo "$(date +%s.%N) - $t0" | bc)
t1=$(date +%s.%N)
"$evalrun" prepare-slots --endpoint "http://127.0.0.1:$port" --model "$model" --slot-dir "$slots" \
  --strategy routed --data-dir "$ROOT/data" >"$out/prepare-$tag.txt" || die "prepare-slots failed"
prep_s=$(echo "$(date +%s.%N) - $t1" | bc)
state_mib=$(du -sb "$slots" | awk '{ printf "%.0f", $1 / 1048576 }')
# A fresh start with the states on disk, then the first request.
docker restart "$name" >/dev/null
up || { row "$model" "${limit:-none}" 0 "$(load1)" "$(load1)" - - - - - - - - - - "$load_s" "$prep_s" "$state_mib" no -; exit 0; }
pid=$(docker inspect -f '{{.State.Pid}}' "$name")
quiet=$(wait_quiet)
"$evalrun" run --endpoint "http://127.0.0.1:$port" --model "$model" --cases "$out/case-first.jsonl" --strategy routed \
  --constrain on --data-dir "$ROOT/data" --order given --slot-dir "$slots" --timeout 900 --out "$out/first-$tag.jsonl" >/dev/null
first_s=$(jq -rs '.[1] | .step2.wall_seconds' "$out/first-$tag.jsonl")

survived=yes
for rep in $(seq 1 "$reps"); do
  quiet=$(wait_quiet)
  before=$(load1)
  "$evalrun" run --endpoint "http://127.0.0.1:$port" --model "$model" --cases "$cases" --strategy routed \
    --constrain on --data-dir "$ROOT/data" --order given --slot-dir "$slots" --timeout 900 \
    --out "$out/run-$tag-$rep.jsonl" >/dev/null
  after=$(load1)
  [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || survived=no
  peak=$(awk '/^VmHWM:/ { printf "%.0f", $2 / 1024 }' "/proc/$pid/status" 2>/dev/null || true)
  # sent, declined, median, worst (seconds of a request that was sent: restore included), prompt and
  # generation tokens per second (restored tokens not counted), passes, failed requests.
  stats=$(jq -rs '
    def med: sort | if length == 0 then 0 else .[length / 2 | floor] end;
    (.[1:]) as $r
    | [$r[] | select(.step2 != null)] as $s
    | [$s[] | .step2] as $steps
    | [($s | length), ($r | length) - ($s | length),
       ([$steps[] | .wall_seconds] | med * 1000 | round / 1000),
       ([$steps[] | .wall_seconds] | max * 1000 | round / 1000),
       (([$steps[] | .prompt_tokens - .cached_tokens] | add) / ([$steps[] | .prompt_seconds] | add) | round),
       (([$steps[] | .answer_tokens] | add) / ([$steps[] | .generation_seconds] | add) | round),
       ($r | map(select(.verdict == "pass")) | length),
       ($s | map(select(.step2.answer == "")) | length)] | @tsv' "$out/run-$tag-$rep.jsonl")
  # shellcheck disable=SC2086
  row "$model" "${limit:-none}" "$rep" "$before" "$after" $stats "${peak:--}" "$first_s" "$load_s" "$prep_s" "$state_mib" "$survived" "$quiet"
  [ "$survived" = yes ] || break
done
oom=$(docker inspect -f '{{.State.OOMKilled}}' "$name")
echo "$model ${limit:-none}: survived=$survived oom=$oom peak=${peak:--} MiB"
