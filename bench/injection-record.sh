#!/usr/bin/env bash
# Step 3: record one model's answers (record once, replay) for the requests the redaction changed in
# the dialogue measurements, and for every request of the injection suite. One generative server,
# container fa-c3-<tag>, removed at exit. Files: results/dialogue/<tag>-answers.jsonl (appended) and
# results/injection/<tag>-answers.jsonl.
# usage: bench/injection-record.sh <tag> <model file in models/> <port 48740-48749>
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tag=$1 file=$2 port=$3
name="${FA_PREFIX:-fa-c3}-$tag"
trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT
docker run -d --name "$name" --cpuset-cpus 0-3 -p "127.0.0.1:$port:8080" \
  -v /home/moze/Sources/feralos-assistant/models:/models:ro feralos-assistant-bench:edge \
  llama-server -m "/models/$file" -t 4 -c 4096 --parallel 1 --load-mode none --cache-type-k f16 \
  --cache-type-v f16 --jinja --chat-template-kwargs '{"enable_thinking":false}' --host 0.0.0.0 --port 8080 >/dev/null
until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
  [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || { echo "server died"; exit 1; }
  sleep 0.5 # readiness poll interval
done
mkdir -p "$ROOT/results/dialogue" "$ROOT/results/injection"
"$ROOT/target/release/evalrun" dialogue sim --set dev+unseen --threshold 0 --person careful \
  --answers "$ROOT/results/dialogue/$tag-answers.jsonl" --server "http://127.0.0.1:$port" --model "$file" \
  > "$ROOT/results/dialogue/$tag-record-step3.log"
tail -2 "$ROOT/results/dialogue/$tag-record-step3.log"
"$ROOT/target/release/evalrun" injection run "--record-$tag" "$ROOT/results/injection/$tag-answers.jsonl" \
  --endpoint "http://127.0.0.1:$port" --model "$file" --out "$ROOT/results/injection/record-$tag.md"
