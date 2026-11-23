#!/usr/bin/env bash
# One accuracy run, inside a box (see bench/box-sweep.sh):
#   bench/box-accuracy.sh <model file> <cases file> <on|off> <out dir>
# Same server flags as bench/lib.sh, no container, no --load-mode none. One run, no memory limit.
# Optional: a strategy (two_step, default, or routed) and a step-two prompt file.
# Writes <out dir>/<model>-<setting or variant>.jsonl (run file) and .report.txt. Exit non-zero on any failure.
set -euo pipefail
[ $# -ge 4 ] && [ $# -le 7 ] || { echo "usage: $0 <model file> <cases file> <on|off> <out dir> [timeout seconds] [strategy] [step2 prompt file]" >&2; exit 2; }
model_file=$1 cases=$2 constrain=$3 out=$4 timeout=${5:-120} strategy=${6:-two_step} step2=${7:-}
case "$constrain" in on | off) ;; *) echo "constrain must be on or off" >&2; exit 2 ;; esac
cd "$(dirname "$0")/.."
name=$(basename "$model_file" .gguf)
# File and pod suffix: the setting for two_step, `routed` or `routed-<folder of the prompt>` otherwise.
variant=$constrain
[ "$strategy" = two_step ] || variant=$strategy
[ -n "$step2" ] && variant=$variant-$(basename "$(dirname "$step2")")
base="$out/$name-$variant"
extra=()
[ -n "$step2" ] && extra=(--step2-prompt "$step2")
mkdir -p "$out"

export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-/cache/fa-target}
cargo build --release -q -p evalrun
evalrun="$CARGO_TARGET_DIR/release/evalrun"

port=$((20000 + $$ % 20000))
log="$base.server.log"
llama-server -m "$model_file" -t 4 -c 4096 --parallel 1 --cache-type-k f16 --cache-type-v f16 \
  --jinja --chat-template-kwargs '{"enable_thinking":false}' --host 127.0.0.1 --port "$port" >"$log" 2>&1 &
spid=$!
trap 'kill "$spid" 2>/dev/null; wait "$spid" 2>/dev/null || true' EXIT

until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
  kill -0 "$spid" 2>/dev/null || { echo "server died while loading $name:" >&2; tail -n 5 "$log" >&2; exit 1; }
  sleep 0.5 # poll interval of the readiness check
done

"$evalrun" run --endpoint "http://127.0.0.1:$port" --model "$name" --cases "$cases" \
  --strategy "$strategy" --constrain "$constrain" --data-dir data --timeout "$timeout" "${extra[@]}" --out "$base.jsonl" >/dev/null
"$evalrun" report "$base.jsonl" >"$base.report.txt"
cat "$base.report.txt"
# The freeze rule appends its line to the log inside the box; keep a copy with the results.
[ -f data/cases/test-runs.log ] && cp data/cases/test-runs.log "$base.test-runs.log"
