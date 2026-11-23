#!/usr/bin/env bash
# Cost of one decision of one encoder on this machine, in container fa-enc-time-<label>-<pid>
# (image feralos-assistant-bench:edge, processors 8-11, four threads, one server answering at a
# time, port 48710-48719 on the loopback), once with the context of the accuracy runs (-c 4096) and
# once small (-c 512, the recommended line for a small machine). Prints one line per setting:
#   label kind context load1 resident_mib median_ms_request median_ms_module median_ms_flag
# For an embedding model "request" is one request text; for a reranker, "module" is the request
# against the 7 action descriptions of one module and "flag" the request against 6 statements.
#   bench/encoder-timing.sh <label> <model file> embedding|rerank
set -euo pipefail
export LC_ALL=C
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
IMAGE=feralos-assistant-bench:edge
SHARED=$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir)/../models
label=$1 file=$2 kind=$3
if [ -f "$SHARED/$file" ]; then dir=$(realpath "$SHARED"); else dir=$ROOT/models; fi
port=${ENC_PORT:-48712}
name="fa-enc-time-$label-$$"
trap 'docker rm -f "$name" >/dev/null 2>&1 || true' EXIT
flag=--embedding
[ "$kind" = rerank ] && flag=--reranking
request="install the flatpak application org.gimp.GIMP for all users of this machine"
mods=$(jq -c '[.[]|select(.module=="packages_flatpak")|.action+": "+.description][0:7]' "$ROOT/data/tools.json")
stmts='["for all users of the machine","system-wide, for everyone on this computer","in the system installation, shared by every account","only for my own account","just for me, the current user","in my user installation, per user"]'
median() { sort -n | awk '{a[NR]=$1} END {printf "%.1f", a[int((NR+1)/2)]}'; }
for ctx in 4096 512; do
  docker run -d --name "$name" --cpuset-cpus 8-11 -p "127.0.0.1:$port:8080" -v "$dir:/models:ro" "$IMAGE" \
    llama-server -m "/models/$file" -t 4 -c "$ctx" -b "$ctx" -ub "$ctx" --parallel 1 "$flag" \
    --host 0.0.0.0 --port 8080 >/dev/null
  until [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/health")" = 200 ]; do
    [ "$(docker inspect -f '{{.State.Running}}' "$name")" = true ] || { echo "$label: server died" >&2; exit 1; }
    sleep 0.3 # readiness poll
  done
  load=$(cut -d' ' -f1 /proc/loadavg)
  t() { curl -s -o /dev/null -w '%{time_total}\n' "http://127.0.0.1:$port$1" -d "$2" | awk '{print $1*1000}'; }
  t_req=() ; t_mod=(); t_flag=()
  if [ "$kind" = embedding ]; then
    body=$(jq -nc --arg r "$request" '{input:[$r]}')
    for _ in 1 2 3; do t /v1/embeddings "$body" >/dev/null; done # warm up
    r=$(for _ in $(seq 30); do t /v1/embeddings "$body"; done | median); m=- f=-
  else
    mb=$(jq -nc --arg r "$request" --argjson d "$mods" '{query:$r,documents:$d}')
    fb=$(jq -nc --arg r "$request" --argjson d "$stmts" '{query:$r,documents:$d}')
    for _ in 1 2 3; do t /v1/rerank "$mb" >/dev/null; done
    r=-; m=$(for _ in $(seq 15); do t /v1/rerank "$mb"; done | median)
    f=$(for _ in $(seq 15); do t /v1/rerank "$fb"; done | median)
  fi
  hwm=$(docker exec "$name" sh -c 'grep VmHWM /proc/1/status' | awk '{print int($2/1024)}')
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$label" "$kind" "$ctx" "$load" "$hwm" "$r" "$m" "$f" | tee -a "$ROOT/results/encoder/timing.tsv"
  docker rm -f "$name" >/dev/null
done
