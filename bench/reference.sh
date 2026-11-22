#!/usr/bin/env bash
# The fixed reference speed run recorded with every table: one request with a fixed prompt of
# about 1000 tokens and 64 answer tokens against Qwen3.5-0.8B, no prompt cache. The Alpine
# package has no llama-bench, so the server reports the speeds.
#   bench/reference.sh [--allow-other-cpu] <out dir>      writes <out dir>/reference.json
set -euo pipefail
# shellcheck source=lib.sh
. "$(dirname "$0")/lib.sh"

allow=no
if [ "${1:-}" = --allow-other-cpu ]; then allow=yes; shift; fi
[ $# -eq 1 ] || die "usage: bench/reference.sh [--allow-other-cpu] <out dir>"
check_host "$allow"
check_tools
verify_model Qwen3.5-0.8B
ensure_image
mkdir -p "$1"

prompt=$(for _ in $(seq 105); do printf 'the quick brown fox jumps over the lazy dog. '; done)
start_server reference "$MODEL_FILE" || die "the server did not start"
jq -n --arg p "$prompt" '{prompt: $p, n_predict: 64, ignore_eos: true, cache_prompt: false, temperature: 0, seed: 42}' |
  curl -sf "http://127.0.0.1:$PORT/completion" -d @- |
  jq --arg m "$MODEL_FILE" '{model: $m, prompt_tokens: .timings.prompt_n, generated_tokens: .timings.predicted_n,
    prompt_tokens_per_second: .timings.prompt_per_second, generation_tokens_per_second: .timings.predicted_per_second}' \
    >"$1/reference.json"
cleanup
cat "$1/reference.json"
