#!/usr/bin/env bash
# Record one model's step-two answers for every request of the dialogue measurements (development
# file, the blind wordings, the two live files and the easy file), through the engine at router threshold 0 so that every request
# reaches the model of its top module. One container, named fa-c2-<tag>, removed at exit.
# usage: bench/dialogue-record.sh <tag> <model file in /home/moze/Sources/feralos-assistant/models> <port 48730-48739>
# FA_CORES (default 0-3) is the set of cores the server is pinned to; its threads equal their count.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tag=$1 file=$2 port=$3
cores=${FA_CORES:-0-3}
threads=$(awk -v s="$cores" 'BEGIN{n=split(s,p,",");t=0;for(i=1;i<=n;i++){m=split(p[i],r,"-");t+=(m==2)?r[2]-r[1]+1:1};print t}')
name="${FA_PREFIX:-fa-c2}-$tag"
trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT
docker run -d --name "$name" --cpuset-cpus "$cores" -p "127.0.0.1:$port:8080" \
  -v /home/moze/Sources/feralos-assistant/models:/models:ro feralos-assistant-bench:edge \
  llama-server -m "/models/$file" -t "$threads" -c 4096 --parallel 1 --load-mode none --cache-type-k f16 \
  --cache-type-v f16 --jinja --chat-template-kwargs '{"enable_thinking":false}' --host 0.0.0.0 --port 8080 >/dev/null
until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
  [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || { echo "server died"; exit 1; }
  sleep 0.5 # readiness poll interval
done
# FA_ONLY_MEASURED=1 asks only the allowed measured sets below (no dev+unseen run): for a router change that
# leaves a few answers missing, when the held-out requests must not be run
mkdir -p "$ROOT/results/dialogue"
if [ "${FA_ONLY_MEASURED:-0}" != 1 ]; then
"$ROOT/target/release/evalrun" dialogue sim --set dev+unseen --threshold 0 --person careful \
  --answers "$ROOT/results/dialogue/$tag-answers.jsonl" --server "http://127.0.0.1:$port" --model "$file" \
  > "$ROOT/results/dialogue/$tag-record.log"
# the tester's live requests go into the same answer file, with a log of their own: they are an
# acceptance check and part of no tuning count
"$ROOT/target/release/evalrun" dialogue sim --set live --threshold 0 --person careful \
  --answers "$ROOT/results/dialogue/$tag-answers.jsonl" --server "http://127.0.0.1:$port" --model "$file" \
  > "$ROOT/results/dialogue/$tag-record-live.log"
# and those of round three (live-b), the same way
"$ROOT/target/release/evalrun" dialogue sim --set live-b --threshold 0 --person careful \
  --answers "$ROOT/results/dialogue/$tag-answers.jsonl" --server "http://127.0.0.1:$port" --model "$file" \
  > "$ROOT/results/dialogue/$tag-record-live-b.log"
# and the easy requests of 2026-11-24 (easy), the same way
"$ROOT/target/release/evalrun" dialogue sim --set easy --threshold 0 --person careful \
  --answers "$ROOT/results/dialogue/$tag-answers.jsonl" --server "http://127.0.0.1:$port" --model "$file" \
  > "$ROOT/results/dialogue/$tag-record-easy.log"
fi
# the requests the router declines at the measured threshold are answered by modules the threshold-0
# run never asked (a family question asks every module of the family): ask those too
for set in dev threshold easy live live-b; do
  "$ROOT/target/release/evalrun" dialogue sim --set "$set" --threshold 4.5 --person careful --confirm every \
    --answers "$ROOT/results/dialogue/$tag-answers.jsonl" --server "http://127.0.0.1:$port" --model "$file" \
    > "$ROOT/results/dialogue/$tag-record-threshold-$set.log"
done
tail -3 "$ROOT/results/dialogue/$tag-record.log"
