#!/usr/bin/env bash
# The second ranking: the small embedding model against the action sentences. Records the ranking of
# the 142 actions for every request text (`results/dialogue/embed-ranks.jsonl`, replayed by the
# engine's simulation) and the recall of the right action in the first 1, 3 and 5 for the keyword
# reading, the embedding and their union (`results/dialogue/embed-recall.md`). One container fa-c2-emb,
# removed at exit.
# usage: bench/dialogue-embed.sh [port 48730-48739]
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
port=${1:-48732}
name="${FA_PREFIX:-fa-c2}-emb"
trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT
# the model flags, one argument per line: the file the product starts its own embedding server with
mapfile -t embedding_args < "$ROOT/data/model-servers/embedding.args"
docker run -d --name "$name" --cpuset-cpus 0-3 -p "127.0.0.1:$port:8080" \
  -v /home/moze/Sources/feralos-assistant/models:/models:ro feralos-assistant-bench:edge \
  llama-server -m /models/granite-embedding-30m-english-Q8_0.gguf -t 4 "${embedding_args[@]}" \
  --host 0.0.0.0 --port 8080 >/dev/null
until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
  [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || { echo "server died"; exit 1; }
  sleep 0.3 # readiness poll interval
done
none=$(mktemp)
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; rm -f "$none"' EXIT
"$ROOT/target/release/evalrun" dialogue embed-record --set dev+unseen+live+live-b+easy --answers "$none" \
  --endpoint "http://127.0.0.1:$port"
"$ROOT/target/release/evalrun" dialogue embed-recall --set unseen --answers "$none" \
  --endpoint "http://127.0.0.1:$port" > "$ROOT/results/dialogue/embed-recall.md"
