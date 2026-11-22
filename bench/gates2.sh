#!/usr/bin/env bash
# Round-two gate runs: one server (container fa-gate2-<tag>, cpuset 0-3, 4 threads), several runs
# of `evalrun run --strategy two_step_gated` one after the other, run files in <outdir>.
# usage: bench/gates2.sh <tag> <model file> <port> <outdir> <name>:<extra evalrun flags>...
# example: bench/gates2.sh q2b Qwen3.5-2B-Q4_K_M.gguf 48670 results/gates2/q2b base: oracle:"--oracle on"
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tag=$1 file=$2 port=$3 out=$4
shift 4
NAME="fa-gate2-$tag"
cleanup() { docker rm -f "$NAME" >/dev/null 2>&1 || true; }
trap cleanup EXIT
trap 'exit 130' INT TERM
cleanup
docker run -d --name "$NAME" --cpuset-cpus 0-3 -p "127.0.0.1:$port:8080" -v "${MODELS:-$ROOT/models}:/models:ro" \
  feralos-assistant-bench:edge llama-server -m "/models/$file" -t 4 -c 4096 --parallel 1 \
  --load-mode none --cache-type-k f16 --cache-type-v f16 --jinja \
  --chat-template-kwargs '{"enable_thinking":false}' --host 0.0.0.0 --port 8080 >/dev/null
until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
  [ "$(docker inspect -f '{{.State.Running}}' "$NAME")" = true ] || { echo "server died" >&2; exit 1; }
  sleep 0.5 # readiness poll
done
mkdir -p "$out"
for spec in "$@"; do
  name=${spec%%:*} flags=${spec#*:}
  # shellcheck disable=SC2086
  "${EVALRUN:-$ROOT/target/release/evalrun}" run --endpoint "http://127.0.0.1:$port" --model "${file%.gguf}" \
    --cases "$ROOT/data/cases/dev.jsonl" --strategy two_step_gated --constrain on --timeout 900 \
    --out "$out/$name.jsonl" $flags 2> "$out/$name.err"
  echo "$tag $name: $(grep -c . "$out/$name.err") request errors"
done
