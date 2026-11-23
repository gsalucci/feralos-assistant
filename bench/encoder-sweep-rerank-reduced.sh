#!/usr/bin/env bash
# The larger rerankers on a reduced load (see docs/designs/encoder-decisions.md, "What was not
# run in full"): each case is scored against the actions of the router's two best modules only,
# and only every N-th case and the first statements of each value are used, because one pair on
# four threads of a loaded machine costs 1 to 4 seconds for these models.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
run=bench/encoder-run.sh
$run scores gte-reranker-modernbert gte-reranker-modernbert-base-Q4_K_M.gguf rerank --candidates 2 --case-step 3 --statements 3
$run scores ms-marco-minilm ms-marco-MiniLM-L6-v2-Q8_0.gguf rerank --candidates 2 --case-step 3 --statements 3
$run scores bge-reranker-v2-m3 bge-reranker-v2-m3-Q4_K_M.gguf rerank --candidates 2 --case-step 8 --statements 2
$run scores qwen3-reranker qwen3-reranker-0.6b-q8_0.gguf rerank --candidates 2 --case-step 8 --statements 2
