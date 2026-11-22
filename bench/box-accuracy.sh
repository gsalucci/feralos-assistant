#!/usr/bin/env bash
# One accuracy run, inside a box (see bench/box-sweep.sh):
#   bench/box-accuracy.sh <model file> <cases file> <on|off> <out dir>
# Same server flags as bench/lib.sh, no container, no --load-mode none. One run, no memory limit.
# Writes <out dir>/<model>-<setting>.jsonl (run file) and .report.txt. Exit non-zero on any failure.
set -euo pipefail
[ $# -eq 4 ] || [ $# -eq 5 ] || { echo "usage: $0 <model file> <cases file> <on|off> <out dir> [timeout seconds]" >&2; exit 2; }
model_file=$1 cases=$2 constrain=$3 out=$4 timeout=${5:-120}
case "$constrain" in on | off) ;; *) echo "constrain must be on or off" >&2; exit 2 ;; esac
cd "$(dirname "$0")/.."
name=$(basename "$model_file" .gguf)
base="$out/$name-$constrain"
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
  --strategy two_step --constrain "$constrain" --data-dir data --timeout "$timeout" --out "$base.jsonl" >/dev/null
"$evalrun" report "$base.jsonl" >"$base.report.txt"
cat "$base.report.txt"
