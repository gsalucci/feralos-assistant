#!/usr/bin/env bash
# What llama-server's cache of earlier prompts costs and buys for the product's requests: one
# prompt per module (21 modules, `cargo run -p assistant --example module_requests`). For each
# cap (`--cache-ram`, MiB; 8192 is the server's default, 0 switches the cache off) a new server
# gets three rounds over all modules, each round with another request text: round 1 reads every
# prompt fresh, rounds 2 and 3 are "a second request of a module". Per cap, one line: the median
# seconds of a request and the prompt tokens read fresh in each round, the peak resident memory,
# and what the server's log says about its cache. The flags are data/model-servers/chat.args with
# the cap replaced; processor only, 4 threads on cores 0 to 3; one container fa-launch-cache,
# removed at exit.
# usage: bench/cache-cap.sh <model file in models/> [cap ...]     (default caps: 8192 0 128 256 384)
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
MODELS=${FA_MODELS:-/home/moze/Sources/feralos-assistant/models}
model=${1:?usage: bench/cache-cap.sh <model file> [cap ...]}
shift
caps=("$@")
[ ${#caps[@]} -gt 0 ] || caps=(8192 0 128 256 384)
name=fa-launch-cache
work=$(mktemp -d)
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
# the shared flags without their own cap, which this script varies
mapfile -t shared < <(awk '$0 == "--cache-ram" { skip = 1; next } skip { skip = 0; next } { print }' "$ROOT/data/model-servers/chat.args")
# the three request texts; the module prompts differ, the texts are the same for every module
texts=("show what is there" "list everything now" "what is the state")
for i in 0 1 2; do
  (cd "$ROOT" && cargo run -q -p assistant --example module_requests "${texts[$i]}") >"$work/round$i.jsonl"
done
printf 'cap_mib\tround\tmedian_seconds\tfresh_prompt_tokens\tcached_prompt_tokens\n' >"$work/rounds.tsv"
for cap in "${caps[@]}"; do
  docker rm -f "$name" >/dev/null 2>&1 || true
  docker run -d --name "$name" --cpuset-cpus 0-3 -p 127.0.0.1::8080 -v "$MODELS:/models:ro" \
    feralos-assistant-bench:edge llama-server -m "/models/$model" -t 4 "${shared[@]}" \
    --cache-ram "$cap" --device none --host 0.0.0.0 --port 8080 >/dev/null
  port=$(docker port "$name" 8080/tcp | head -1 | sed 's/.*://')
  until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
    [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || { docker logs "$name" 2>&1 | tail -5; exit 1; }
    sleep 0.2 # poll interval of the readiness check
  done
  for i in 0 1 2; do
    : >"$work/times"
    while IFS= read -r line; do
      jq -c .body <<<"$line" >"$work/body.json"
      curl -s -o "$work/reply.json" -w '%{time_total}\n' -H 'Content-Type: application/json' \
        --data-binary "@$work/body.json" "http://127.0.0.1:$port/v1/chat/completions" >"$work/t"
      jq -r --arg t "$(cat "$work/t")" '[$t, (.timings.prompt_n // 0), (.timings.cache_n // 0)] | @tsv' "$work/reply.json" >>"$work/times"
    done <"$work/round$i.jsonl"
    sort -n "$work/times" | awk -v cap="$cap" -v round=$((i + 1)) -F'\t' '
      { t[NR] = $1; fresh += $2; cached += $3 }
      END { printf "%s\t%d\t%.2f\t%d\t%d\n", cap, round, t[int((NR + 1) / 2)], fresh, cached }' >>"$work/rounds.tsv"
  done
  hwm=$(docker exec "$name" sh -c 'grep VmHWM /proc/1/status' | awk '{ printf "%d", $2 / 1024 }')
  printf 'cap %s MiB: peak resident memory %s MiB; cache lines of the log:\n' "$cap" "$hwm"
  docker logs "$name" >"$work/log" 2>&1 || true
  grep -E "prompt cache|cache state|- prompt 0x" "$work/log" | tail -n 4 | cut -c1-200 | sed 's/^/    /' || true
done
column -t -s $'\t' "$work/rounds.tsv"
