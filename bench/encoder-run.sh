#!/usr/bin/env bash
# One encoder (or one generative model for the forced-answer comparison) against the development
# cases, in container fa-enc-<label>-<process id>, image feralos-assistant-bench:edge, processors
# 8-11, four threads, one server answering at a time, port 48710-48719 on the loopback.
#   bench/encoder-run.sh scores <label> <model file> embedding|rerank [evalrun scores flags...]
#   bench/encoder-run.sh choose <label> <model file>
# Writes results/raw/encoder/<label>.scores.json (or .choices.json), appends the resident peak
# (VmHWM of the server process) and the file size to results/encoder/memory.tsv. A failed request
# stops evalrun with an error, so a finished file has none. The container is removed at every exit.
set -euo pipefail
export LC_ALL=C
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
IMAGE=feralos-assistant-bench:edge
SHARED=$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir)/../models
die() { echo "error: $*" >&2; exit 1; }
[ $# -ge 3 ] || die "usage: bench/encoder-run.sh scores|choose <label> <model file> [kind] [flags]"
mode=$1 label=$2 file=$3
shift 3
if [ -f "$SHARED/$file" ]; then dir=$(realpath "$SHARED"); else dir=$ROOT/models; fi
[ -f "$dir/$file" ] || die "no model $file"
evalrun=$ROOT/target/release/evalrun
[ -x "$evalrun" ] || die "build evalrun first"
mkdir -p "$ROOT/results/raw/encoder" "$ROOT/results/encoder"
port=${ENC_PORT:-48710}
name="fa-enc-$label-$$"
trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT
trap 'exit 130' INT TERM

case "$mode" in
  scores)
    kind=$1
    shift
    flag=--embedding
    [ "$kind" = rerank ] && flag=--reranking
    extra=("$flag") ;;
  choose)
    extra=(--jinja --chat-template-kwargs '{"enable_thinking":false}') ;;
  *) die "mode is scores or choose" ;;
esac
docker run -d --name "$name" --cpuset-cpus 8-11 -p "127.0.0.1:$port:8080" -v "$dir:/models:ro" "$IMAGE" \
  llama-server -m "/models/$file" -t 4 -c 4096 -b 4096 -ub 4096 --parallel 1 "${extra[@]}" \
  --host 0.0.0.0 --port 8080 >/dev/null || die "docker run failed"
until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
  [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || die "server died while loading"
  sleep 0.3 # readiness poll
done
echo "load1 before: $(cut -d' ' -f1 /proc/loadavg)"
if [ "$mode" = scores ]; then
  out="$ROOT/results/raw/encoder/$label.scores.json"
  "$evalrun" encoder scores --endpoint "http://127.0.0.1:$port" --kind "$kind" --model "$label" \
    --cases "$ROOT/data/cases/dev.jsonl" --data-dir "$ROOT/data" --out "$out" "$@"
else
  out="$ROOT/results/raw/encoder/$label.choices.json"
  "$evalrun" encoder choose --endpoint "http://127.0.0.1:$port" --model "$label" \
    --cases "$ROOT/data/cases/dev.jsonl" --data-dir "$ROOT/data" --out "$out"
fi
echo "load1 after: $(cut -d' ' -f1 /proc/loadavg)"
hwm=$(docker exec "$name" sh -c 'grep VmHWM /proc/1/status' | awk '{print int($2/1024)}')
printf '%s\t%s\t%s\t%s\t%s\n' "$label" "$mode" "$file" "$(stat -c %s "$dir/$file")" "$hwm" >>"$ROOT/results/encoder/memory.tsv"
echo "$label: peak resident $hwm MiB"
