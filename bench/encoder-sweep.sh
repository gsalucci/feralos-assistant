#!/usr/bin/env bash
# Every encoder of docs/designs/encoder-decisions.md against the development cases, one after the
# other (one server answering at a time). Model files are in the shared models folder.
#   bench/encoder-sweep.sh embedding | rerank | choose
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
run=bench/encoder-run.sh
case "${1:-}" in
  embedding)
    $run scores jina-v5-nano v5-nano-retrieval-Q4_K_M.gguf embedding --query-prefix "Query: " --doc-prefix "Document: "
    $run scores jina-v5-small v5-small-retrieval-IQ4_XS.gguf embedding --query-prefix "Query: " --doc-prefix "Document: "
    $run scores jina-v3 jina-embeddings-v3-Q4_K_M.gguf embedding
    $run scores jina-v2-small jina-embeddings-v2-small-en-Q8_0.gguf embedding
    $run scores bge-small bge-small-en-v1.5-q8_0.gguf embedding --query-prefix "Represent this sentence for searching relevant passages: "
    $run scores granite-30m granite-embedding-30m-english-Q8_0.gguf embedding
    $run scores embeddinggemma embeddinggemma-300M-qat-Q4_0.gguf embedding --query-prefix "task: search result | query: " --doc-prefix "title: none | text: "
    $run scores qwen3-embedding Qwen3-Embedding-0.6B-Q8_0.gguf embedding --query-prefix $'Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery: ' ;;
  rerank)
    $run scores jina-reranker-v1-tiny jina-reranker-v1-tiny-en-Q8_0.gguf rerank --candidates 2
    $run scores gte-reranker-modernbert gte-reranker-modernbert-base-Q4_K_M.gguf rerank --candidates 2
    $run scores ms-marco-minilm ms-marco-MiniLM-L6-v2-Q8_0.gguf rerank --candidates 2
    $run scores bge-reranker-v2-m3 bge-reranker-v2-m3-Q4_K_M.gguf rerank --candidates 2
    $run scores qwen3-reranker qwen3-reranker-0.6b-q8_0.gguf rerank --candidates 2 ;;
  choose)
    $run choose qwen3-0.6b Qwen3-0.6B-IQ4_XS.gguf
    $run choose qwen3-1.7b Qwen3-1.7B-IQ4_XS.gguf ;;
  *) echo "usage: bench/encoder-sweep.sh embedding|rerank|choose" >&2; exit 1 ;;
esac
