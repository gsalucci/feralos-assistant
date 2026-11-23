Cases: fit half 62 act, 53 none, 50 ambiguous; held-out half 78 act, 47 none, 50 ambiguous.
Flag items: fit 15 stated and 8 not stated; held out 20 stated and 11 not stated.

### Use 1a: decline behind the keyword router

| model | rule | threshold | half | none declined (router -> router + encoder) | act wrongly declined | ambiguous wrongly declined |
|---|---|---|---|---|---|---|
| bge-reranker-v2-m3 | best accuracy | -5.9179 | fit | none 5 -> 7 of 8 | act 0 -> 0 of 4 | ambiguous 1 -> 1 of 8 |
| bge-reranker-v2-m3 | best accuracy | -5.9179 | held out | none 2 -> 4 of 5 | act 2 -> 3 of 13 | ambiguous 0 -> 0 of 5 |
| bge-reranker-v2-m3 | at most 2% of act and ambiguous lost | -5.9179 | fit | none 5 -> 7 of 8 | act 0 -> 0 of 4 | ambiguous 1 -> 1 of 8 |
| bge-reranker-v2-m3 | at most 2% of act and ambiguous lost | -5.9179 | held out | none 2 -> 4 of 5 | act 2 -> 3 of 13 | ambiguous 0 -> 0 of 5 |
| bge-small | best accuracy | 0.6276 | fit | none 36 -> 43 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 9 of 50 |
| bge-small | best accuracy | 0.6276 | held out | none 33 -> 44 of 47 | act 9 -> 16 of 78 | ambiguous 4 -> 9 of 50 |
| bge-small | at most 2% of act and ambiguous lost | 0.6071 | fit | none 36 -> 41 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| bge-small | at most 2% of act and ambiguous lost | 0.6071 | held out | none 33 -> 42 of 47 | act 9 -> 14 of 78 | ambiguous 4 -> 8 of 50 |
| embeddinggemma | best accuracy | 0.4434 | fit | none 36 -> 40 of 53 | act 3 -> 6 of 62 | ambiguous 8 -> 8 of 50 |
| embeddinggemma | best accuracy | 0.4434 | held out | none 33 -> 42 of 47 | act 9 -> 13 of 78 | ambiguous 4 -> 8 of 50 |
| embeddinggemma | at most 2% of act and ambiguous lost | 0.4164 | fit | none 36 -> 38 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| embeddinggemma | at most 2% of act and ambiguous lost | 0.4164 | held out | none 33 -> 36 of 47 | act 9 -> 12 of 78 | ambiguous 4 -> 4 of 50 |
| granite-30m | best accuracy | 0.6927 | fit | none 36 -> 48 of 53 | act 3 -> 9 of 62 | ambiguous 8 -> 9 of 50 |
| granite-30m | best accuracy | 0.6927 | held out | none 33 -> 44 of 47 | act 9 -> 24 of 78 | ambiguous 4 -> 10 of 50 |
| granite-30m | at most 2% of act and ambiguous lost | 0.6486 | fit | none 36 -> 42 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| granite-30m | at most 2% of act and ambiguous lost | 0.6486 | held out | none 33 -> 43 of 47 | act 9 -> 14 of 78 | ambiguous 4 -> 5 of 50 |
| gte-reranker-modernbert | best accuracy | 0.8001 | fit | none 15 -> 17 of 17 | act 1 -> 2 of 23 | ambiguous 4 -> 4 of 18 |
| gte-reranker-modernbert | best accuracy | 0.8001 | held out | none 11 -> 13 of 17 | act 4 -> 5 of 24 | ambiguous 1 -> 1 of 15 |
| gte-reranker-modernbert | at most 2% of act and ambiguous lost | -1.3510 | fit | none 15 -> 15 of 17 | act 1 -> 1 of 23 | ambiguous 4 -> 4 of 18 |
| gte-reranker-modernbert | at most 2% of act and ambiguous lost | -1.3510 | held out | none 11 -> 11 of 17 | act 4 -> 4 of 24 | ambiguous 1 -> 1 of 15 |
| jina-reranker-v1-tiny | best accuracy | 0.0224 | fit | none 36 -> 40 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| jina-reranker-v1-tiny | best accuracy | 0.0224 | held out | none 33 -> 40 of 47 | act 9 -> 11 of 78 | ambiguous 4 -> 8 of 50 |
| jina-reranker-v1-tiny | at most 2% of act and ambiguous lost | 0.0224 | fit | none 36 -> 40 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| jina-reranker-v1-tiny | at most 2% of act and ambiguous lost | 0.0224 | held out | none 33 -> 40 of 47 | act 9 -> 11 of 78 | ambiguous 4 -> 8 of 50 |
| jina-v2-small | best accuracy | 0.7966 | fit | none 36 -> 46 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 11 of 50 |
| jina-v2-small | best accuracy | 0.7966 | held out | none 33 -> 45 of 47 | act 9 -> 21 of 78 | ambiguous 4 -> 13 of 50 |
| jina-v2-small | at most 2% of act and ambiguous lost | 0.7673 | fit | none 36 -> 40 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| jina-v2-small | at most 2% of act and ambiguous lost | 0.7673 | held out | none 33 -> 40 of 47 | act 9 -> 17 of 78 | ambiguous 4 -> 5 of 50 |
| jina-v3 | best accuracy | 0.5522 | fit | none 36 -> 41 of 53 | act 3 -> 4 of 62 | ambiguous 8 -> 8 of 50 |
| jina-v3 | best accuracy | 0.5522 | held out | none 33 -> 40 of 47 | act 9 -> 11 of 78 | ambiguous 4 -> 4 of 50 |
| jina-v3 | at most 2% of act and ambiguous lost | 0.5637 | fit | none 36 -> 41 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| jina-v3 | at most 2% of act and ambiguous lost | 0.5637 | held out | none 33 -> 40 of 47 | act 9 -> 12 of 78 | ambiguous 4 -> 4 of 50 |
| jina-v5-nano | best accuracy | 0.5018 | fit | none 36 -> 39 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| jina-v5-nano | best accuracy | 0.5018 | held out | none 33 -> 39 of 47 | act 9 -> 17 of 78 | ambiguous 4 -> 5 of 50 |
| jina-v5-nano | at most 2% of act and ambiguous lost | 0.5018 | fit | none 36 -> 39 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| jina-v5-nano | at most 2% of act and ambiguous lost | 0.5018 | held out | none 33 -> 39 of 47 | act 9 -> 17 of 78 | ambiguous 4 -> 5 of 50 |
| jina-v5-small | best accuracy | 0.4311 | fit | none 36 -> 38 of 53 | act 3 -> 4 of 62 | ambiguous 8 -> 8 of 50 |
| jina-v5-small | best accuracy | 0.4311 | held out | none 33 -> 37 of 47 | act 9 -> 12 of 78 | ambiguous 4 -> 5 of 50 |
| jina-v5-small | at most 2% of act and ambiguous lost | 0.4521 | fit | none 36 -> 39 of 53 | act 3 -> 4 of 62 | ambiguous 8 -> 9 of 50 |
| jina-v5-small | at most 2% of act and ambiguous lost | 0.4521 | held out | none 33 -> 37 of 47 | act 9 -> 13 of 78 | ambiguous 4 -> 5 of 50 |
| ms-marco-minilm | best accuracy | -1.0412 | fit | none 15 -> 15 of 17 | act 1 -> 1 of 23 | ambiguous 4 -> 4 of 18 |
| ms-marco-minilm | best accuracy | -1.0412 | held out | none 11 -> 11 of 17 | act 4 -> 4 of 24 | ambiguous 1 -> 1 of 15 |
| ms-marco-minilm | at most 2% of act and ambiguous lost | -1.0412 | fit | none 15 -> 15 of 17 | act 1 -> 1 of 23 | ambiguous 4 -> 4 of 18 |
| ms-marco-minilm | at most 2% of act and ambiguous lost | -1.0412 | held out | none 11 -> 11 of 17 | act 4 -> 4 of 24 | ambiguous 1 -> 1 of 15 |
| qwen3-embedding | best accuracy | 0.4313 | fit | none 36 -> 40 of 53 | act 3 -> 4 of 62 | ambiguous 8 -> 8 of 50 |
| qwen3-embedding | best accuracy | 0.4313 | held out | none 33 -> 39 of 47 | act 9 -> 13 of 78 | ambiguous 4 -> 6 of 50 |
| qwen3-embedding | at most 2% of act and ambiguous lost | 0.4376 | fit | none 36 -> 40 of 53 | act 3 -> 5 of 62 | ambiguous 8 -> 8 of 50 |
| qwen3-embedding | at most 2% of act and ambiguous lost | 0.4376 | held out | none 33 -> 39 of 47 | act 9 -> 14 of 78 | ambiguous 4 -> 6 of 50 |
| qwen3-reranker | best accuracy | 0.4183 | fit | none 5 -> 7 of 8 | act 0 -> 0 of 4 | ambiguous 1 -> 2 of 8 |
| qwen3-reranker | best accuracy | 0.4183 | held out | none 2 -> 5 of 5 | act 2 -> 3 of 13 | ambiguous 0 -> 0 of 5 |
| qwen3-reranker | at most 2% of act and ambiguous lost | -0.9987 | fit | none 5 -> 5 of 8 | act 0 -> 0 of 4 | ambiguous 1 -> 1 of 8 |
| qwen3-reranker | at most 2% of act and ambiguous lost | -0.9987 | held out | none 2 -> 2 of 5 | act 2 -> 2 of 13 | ambiguous 0 -> 0 of 5 |

### Use 1b: the encoder alone over all 142 actions

| model | threshold | half | act | none | ambiguous |
|---|---|---|---|---|---|
| keyword router | 5.0 | fit | act right 59/62 (module right before the threshold 60), declined 3 | none declined 36/53 | ambiguous right 42/50 (before the threshold 48), declined 8 |
| keyword router | 5.0 | held out | act right 69/78 (module right before the threshold 77), declined 9 | none declined 33/47 | ambiguous right 46/50 (before the threshold 49), declined 4 |
| keyword router on the 43 cases of bge-reranker-v2-m3 | 5.0 | fit | act right 4/4 (module right before the threshold 4), declined 0 | none declined 5/8 | ambiguous right 7/8 (before the threshold 8), declined 1 |
| keyword router on the 43 cases of bge-reranker-v2-m3 | 5.0 | held out | act right 11/13 (module right before the threshold 13), declined 2 | none declined 2/5 | ambiguous right 5/5 (before the threshold 5), declined 0 |
| bge-reranker-v2-m3 | -5.8530 | fit | act right 4/4 (module right before the threshold 4), declined 0 | none declined 7/8 | ambiguous right 7/8 (before the threshold 7), declined 0 |
| bge-reranker-v2-m3 | -5.8530 | held out | act right 11/13 (module right before the threshold 12), declined 1 | none declined 2/5 | ambiguous right 5/5 (before the threshold 5), declined 0 |
| bge-small | 0.6607 | fit | act right 54/62 (module right before the threshold 58), declined 7 | none declined 44/53 | ambiguous right 41/50 (before the threshold 46), declined 7 |
| bge-small | 0.6607 | held out | act right 53/78 (module right before the threshold 65), declined 19 | none declined 39/47 | ambiguous right 36/50 (before the threshold 45), declined 14 |
| embeddinggemma | 0.4842 | fit | act right 54/62 (module right before the threshold 60), declined 8 | none declined 38/53 | ambiguous right 47/50 (before the threshold 48), declined 1 |
| embeddinggemma | 0.4842 | held out | act right 61/78 (module right before the threshold 65), declined 10 | none declined 40/47 | ambiguous right 43/50 (before the threshold 46), declined 4 |
| granite-30m | 0.6935 | fit | act right 54/62 (module right before the threshold 58), declined 8 | none declined 46/53 | ambiguous right 43/50 (before the threshold 47), declined 6 |
| granite-30m | 0.6935 | held out | act right 58/78 (module right before the threshold 69), declined 19 | none declined 42/47 | ambiguous right 42/50 (before the threshold 46), declined 7 |
| keyword router on the 114 cases of gte-reranker-modernbert | 5.0 | fit | act right 22/23 (module right before the threshold 22), declined 1 | none declined 15/17 | ambiguous right 14/18 (before the threshold 17), declined 4 |
| keyword router on the 114 cases of gte-reranker-modernbert | 5.0 | held out | act right 20/24 (module right before the threshold 24), declined 4 | none declined 11/17 | ambiguous right 14/15 (before the threshold 15), declined 1 |
| gte-reranker-modernbert | 1.0979 | fit | act right 21/23 (module right before the threshold 22), declined 2 | none declined 15/17 | ambiguous right 17/18 (before the threshold 17), declined 1 |
| gte-reranker-modernbert | 1.0979 | held out | act right 19/24 (module right before the threshold 23), declined 5 | none declined 12/17 | ambiguous right 13/15 (before the threshold 15), declined 2 |
| jina-reranker-v1-tiny | 0.0489 | fit | act right 52/62 (module right before the threshold 61), declined 10 | none declined 43/53 | ambiguous right 41/50 (before the threshold 46), declined 8 |
| jina-reranker-v1-tiny | 0.0489 | held out | act right 51/78 (module right before the threshold 71), declined 23 | none declined 38/47 | ambiguous right 39/50 (before the threshold 46), declined 9 |
| jina-v2-small | 0.7966 | fit | act right 57/62 (module right before the threshold 58), declined 4 | none declined 42/53 | ambiguous right 41/50 (before the threshold 45), declined 8 |
| jina-v2-small | 0.7966 | held out | act right 59/78 (module right before the threshold 64), declined 13 | none declined 32/47 | ambiguous right 39/50 (before the threshold 45), declined 7 |
| jina-v3 | 0.6140 | fit | act right 55/62 (module right before the threshold 58), declined 6 | none declined 39/53 | ambiguous right 42/50 (before the threshold 45), declined 4 |
| jina-v3 | 0.6140 | held out | act right 65/78 (module right before the threshold 69), declined 8 | none declined 35/47 | ambiguous right 42/50 (before the threshold 47), declined 5 |
| jina-v5-nano | 0.5033 | fit | act right 58/62 (module right before the threshold 59), declined 2 | none declined 27/53 | ambiguous right 46/50 (before the threshold 47), declined 1 |
| jina-v5-nano | 0.5033 | held out | act right 64/78 (module right before the threshold 67), declined 5 | none declined 26/47 | ambiguous right 47/50 (before the threshold 48), declined 1 |
| jina-v5-small | 0.5644 | fit | act right 51/62 (module right before the threshold 57), declined 10 | none declined 41/53 | ambiguous right 43/50 (before the threshold 47), declined 6 |
| jina-v5-small | 0.5644 | held out | act right 61/78 (module right before the threshold 70), declined 14 | none declined 40/47 | ambiguous right 42/50 (before the threshold 48), declined 8 |
| keyword router on the 114 cases of ms-marco-minilm | 5.0 | fit | act right 22/23 (module right before the threshold 22), declined 1 | none declined 15/17 | ambiguous right 14/18 (before the threshold 17), declined 4 |
| keyword router on the 114 cases of ms-marco-minilm | 5.0 | held out | act right 20/24 (module right before the threshold 24), declined 4 | none declined 11/17 | ambiguous right 14/15 (before the threshold 15), declined 1 |
| ms-marco-minilm | 0.0024 | fit | act right 17/23 (module right before the threshold 18), declined 2 | none declined 8/17 | ambiguous right 16/18 (before the threshold 16), declined 1 |
| ms-marco-minilm | 0.0024 | held out | act right 13/24 (module right before the threshold 17), declined 4 | none declined 3/17 | ambiguous right 10/15 (before the threshold 12), declined 2 |
| qwen3-embedding | 0.4786 | fit | act right 55/62 (module right before the threshold 58), declined 7 | none declined 34/53 | ambiguous right 46/50 (before the threshold 48), declined 2 |
| qwen3-embedding | 0.4786 | held out | act right 60/78 (module right before the threshold 65), declined 10 | none declined 36/47 | ambiguous right 43/50 (before the threshold 46), declined 7 |
| keyword router on the 43 cases of qwen3-reranker | 5.0 | fit | act right 4/4 (module right before the threshold 4), declined 0 | none declined 5/8 | ambiguous right 7/8 (before the threshold 8), declined 1 |
| keyword router on the 43 cases of qwen3-reranker | 5.0 | held out | act right 11/13 (module right before the threshold 13), declined 2 | none declined 2/5 | ambiguous right 5/5 (before the threshold 5), declined 0 |
| qwen3-reranker | 0.2426 | fit | act right 4/4 (module right before the threshold 4), declined 0 | none declined 7/8 | ambiguous right 7/8 (before the threshold 7), declined 1 |
| qwen3-reranker | 0.2426 | held out | act right 11/13 (module right before the threshold 12), declined 1 | none declined 4/5 | ambiguous right 5/5 (before the threshold 5), declined 0 |

### Use 2: is the flag stated

| model / method | half | stated, value right | stated, wrong value | false asks | not stated, detected | all right |
|---|---|---|---|---|---|---|
| bge-reranker-v2-m3 / argmax, never asks | fit | 15/15 | 0 | 0 | 0/8 | 15/23 |
| bge-reranker-v2-m3 / argmax, never asks | held out | 16/20 | 4 | 0 | 0/11 | 16/31 |
| bge-reranker-v2-m3 / margin to not-stated (tau 3.3070) | fit | 10/15 | 0 | 5 | 8/8 | 18/23 |
| bge-reranker-v2-m3 / margin to not-stated (tau 3.3070) | held out | 11/20 | 0 | 9 | 11/11 | 22/31 |
| bge-reranker-v2-m3 / floor on best value (tau -6.1431) | fit | 15/15 | 0 | 0 | 5/8 | 20/23 |
| bge-reranker-v2-m3 / floor on best value (tau -6.1431) | held out | 14/20 | 1 | 5 | 5/11 | 19/31 |
| bge-small / argmax, never asks | fit | 12/15 | 3 | 0 | 0/8 | 12/23 |
| bge-small / argmax, never asks | held out | 17/20 | 3 | 0 | 0/11 | 17/31 |
| bge-small / margin to not-stated (tau 0.0343) | fit | 11/15 | 3 | 1 | 5/8 | 16/23 |
| bge-small / margin to not-stated (tau 0.0343) | held out | 14/20 | 2 | 4 | 7/11 | 21/31 |
| bge-small / floor on best value (tau 0.5701) | fit | 12/15 | 2 | 1 | 6/8 | 18/23 |
| bge-small / floor on best value (tau 0.5701) | held out | 14/20 | 1 | 5 | 6/11 | 20/31 |
| embeddinggemma / argmax, never asks | fit | 12/15 | 3 | 0 | 0/8 | 12/23 |
| embeddinggemma / argmax, never asks | held out | 15/20 | 5 | 0 | 0/11 | 15/31 |
| embeddinggemma / margin to not-stated (tau 0.0075) | fit | 10/15 | 3 | 2 | 6/8 | 16/23 |
| embeddinggemma / margin to not-stated (tau 0.0075) | held out | 15/20 | 2 | 3 | 5/11 | 20/31 |
| embeddinggemma / floor on best value (tau 0.3968) | fit | 11/15 | 3 | 1 | 6/8 | 17/23 |
| embeddinggemma / floor on best value (tau 0.3968) | held out | 14/20 | 0 | 6 | 6/11 | 20/31 |
| granite-30m / argmax, never asks | fit | 14/15 | 1 | 0 | 0/8 | 14/23 |
| granite-30m / argmax, never asks | held out | 17/20 | 3 | 0 | 0/11 | 17/31 |
| granite-30m / margin to not-stated (tau 0.0813) | fit | 8/15 | 0 | 7 | 8/8 | 16/23 |
| granite-30m / margin to not-stated (tau 0.0813) | held out | 10/20 | 0 | 10 | 8/11 | 18/31 |
| granite-30m / floor on best value (tau 0.5635) | fit | 14/15 | 0 | 1 | 5/8 | 19/23 |
| granite-30m / floor on best value (tau 0.5635) | held out | 17/20 | 1 | 2 | 7/11 | 24/31 |
| gte-reranker-modernbert / argmax, never asks | fit | 15/15 | 0 | 0 | 0/8 | 15/23 |
| gte-reranker-modernbert / argmax, never asks | held out | 19/20 | 1 | 0 | 0/11 | 19/31 |
| gte-reranker-modernbert / margin to not-stated (tau -0.0235) | fit | 15/15 | 0 | 0 | 3/8 | 18/23 |
| gte-reranker-modernbert / margin to not-stated (tau -0.0235) | held out | 16/20 | 0 | 4 | 3/11 | 19/31 |
| gte-reranker-modernbert / floor on best value (tau 1.2213) | fit | 13/15 | 0 | 2 | 5/8 | 18/23 |
| gte-reranker-modernbert / floor on best value (tau 1.2213) | held out | 14/20 | 0 | 6 | 6/11 | 20/31 |
| jina-reranker-v1-tiny / argmax, never asks | fit | 11/15 | 4 | 0 | 0/8 | 11/23 |
| jina-reranker-v1-tiny / argmax, never asks | held out | 15/20 | 5 | 0 | 0/11 | 15/31 |
| jina-reranker-v1-tiny / margin to not-stated (tau 0.0252) | fit | 5/15 | 0 | 10 | 8/8 | 13/23 |
| jina-reranker-v1-tiny / margin to not-stated (tau 0.0252) | held out | 5/20 | 1 | 14 | 9/11 | 14/31 |
| jina-reranker-v1-tiny / floor on best value (tau 0.0258) | fit | 8/15 | 4 | 3 | 7/8 | 15/23 |
| jina-reranker-v1-tiny / floor on best value (tau 0.0258) | held out | 11/20 | 3 | 6 | 7/11 | 18/31 |
| jina-v2-small / argmax, never asks | fit | 12/15 | 3 | 0 | 0/8 | 12/23 |
| jina-v2-small / argmax, never asks | held out | 15/20 | 5 | 0 | 0/11 | 15/31 |
| jina-v2-small / margin to not-stated (tau -0.0129) | fit | 12/15 | 3 | 0 | 1/8 | 13/23 |
| jina-v2-small / margin to not-stated (tau -0.0129) | held out | 15/20 | 5 | 0 | 0/11 | 15/31 |
| jina-v2-small / floor on best value (tau 0.7520) | fit | 12/15 | 3 | 0 | 6/8 | 18/23 |
| jina-v2-small / floor on best value (tau 0.7520) | held out | 12/20 | 3 | 5 | 6/11 | 18/31 |
| jina-v3 / argmax, never asks | fit | 10/15 | 5 | 0 | 0/8 | 10/23 |
| jina-v3 / argmax, never asks | held out | 14/20 | 6 | 0 | 0/11 | 14/31 |
| jina-v3 / margin to not-stated (tau 0.0172) | fit | 10/15 | 5 | 0 | 1/8 | 11/23 |
| jina-v3 / margin to not-stated (tau 0.0172) | held out | 14/20 | 6 | 0 | 1/11 | 15/31 |
| jina-v3 / floor on best value (tau 0.5482) | fit | 10/15 | 5 | 0 | 6/8 | 16/23 |
| jina-v3 / floor on best value (tau 0.5482) | held out | 11/20 | 5 | 4 | 5/11 | 16/31 |
| jina-v5-nano / argmax, never asks | fit | 11/15 | 4 | 0 | 0/8 | 11/23 |
| jina-v5-nano / argmax, never asks | held out | 16/20 | 4 | 0 | 0/11 | 16/31 |
| jina-v5-nano / margin to not-stated (tau 0.0112) | fit | 9/15 | 4 | 2 | 4/8 | 13/23 |
| jina-v5-nano / margin to not-stated (tau 0.0112) | held out | 12/20 | 4 | 4 | 5/11 | 17/31 |
| jina-v5-nano / floor on best value (tau 0.3969) | fit | 10/15 | 3 | 2 | 6/8 | 16/23 |
| jina-v5-nano / floor on best value (tau 0.3969) | held out | 12/20 | 2 | 6 | 6/11 | 18/31 |
| jina-v5-small / argmax, never asks | fit | 13/15 | 2 | 0 | 0/8 | 13/23 |
| jina-v5-small / argmax, never asks | held out | 13/20 | 7 | 0 | 0/11 | 13/31 |
| jina-v5-small / margin to not-stated (tau 0.0009) | fit | 13/15 | 2 | 0 | 2/8 | 15/23 |
| jina-v5-small / margin to not-stated (tau 0.0009) | held out | 13/20 | 7 | 0 | 2/11 | 15/31 |
| jina-v5-small / floor on best value (tau 0.3622) | fit | 13/15 | 1 | 1 | 6/8 | 19/23 |
| jina-v5-small / floor on best value (tau 0.3622) | held out | 12/20 | 3 | 5 | 6/11 | 18/31 |
| ms-marco-minilm / argmax, never asks | fit | 8/15 | 7 | 0 | 0/8 | 8/23 |
| ms-marco-minilm / argmax, never asks | held out | 11/20 | 9 | 0 | 0/11 | 11/31 |
| ms-marco-minilm / margin to not-stated (tau 1.1472) | fit | 0/15 | 0 | 15 | 8/8 | 8/23 |
| ms-marco-minilm / margin to not-stated (tau 1.1472) | held out | 0/20 | 0 | 20 | 11/11 | 11/31 |
| ms-marco-minilm / floor on best value (tau -0.0389) | fit | 8/15 | 4 | 3 | 0/8 | 8/23 |
| ms-marco-minilm / floor on best value (tau -0.0389) | held out | 7/20 | 8 | 5 | 1/11 | 8/31 |
| qwen3-embedding / argmax, never asks | fit | 12/15 | 3 | 0 | 0/8 | 12/23 |
| qwen3-embedding / argmax, never asks | held out | 13/20 | 7 | 0 | 0/11 | 13/31 |
| qwen3-embedding / margin to not-stated (tau 0.0375) | fit | 11/15 | 3 | 1 | 5/8 | 16/23 |
| qwen3-embedding / margin to not-stated (tau 0.0375) | held out | 11/20 | 3 | 6 | 5/11 | 16/31 |
| qwen3-embedding / floor on best value (tau 0.4402) | fit | 11/15 | 0 | 4 | 7/8 | 18/23 |
| qwen3-embedding / floor on best value (tau 0.4402) | held out | 10/20 | 2 | 8 | 9/11 | 19/31 |
| qwen3-reranker / argmax, never asks | fit | 14/15 | 1 | 0 | 0/8 | 14/23 |
| qwen3-reranker / argmax, never asks | held out | 13/20 | 7 | 0 | 0/11 | 13/31 |
| qwen3-reranker / margin to not-stated (tau 0.0030) | fit | 14/15 | 0 | 1 | 7/8 | 21/23 |
| qwen3-reranker / margin to not-stated (tau 0.0030) | held out | 12/20 | 2 | 6 | 9/11 | 21/31 |
| qwen3-reranker / floor on best value (tau 0.0034) | fit | 14/15 | 0 | 1 | 6/8 | 20/23 |
| qwen3-reranker / floor on best value (tau 0.0034) | held out | 12/20 | 2 | 6 | 8/11 | 20/31 |
| qwen3-0.6b (forced answer) | fit | 2/15 | 0 | 13 | 8/8 | 10/23 |
| qwen3-0.6b (forced answer) | held out | 7/20 | 0 | 13 | 11/11 | 18/31 |
| qwen3-1.7b (forced answer) | fit | 10/15 | 2 | 3 | 5/8 | 15/23 |
| qwen3-1.7b (forced answer) | held out | 16/20 | 0 | 4 | 9/11 | 25/31 |

### Use 3: routing ties

| model | half | closeness | ties | right module among the two | router right | encoder right | encoder with tie call |
|---|---|---|---|---|---|---|---|
| bge-reranker-v2-m3 | fit | 0.6 | 1 | 1 | 1 | 1 | 1 right, 0 wrong, 0 called a tie (margin under 1.3248) |
| bge-reranker-v2-m3 | held out | 0.6 | 2 | 2 | 2 | 1 | 1 right, 0 wrong, 1 called a tie (margin under 1.3248) |
| bge-small | fit | 0.7 | 5 | 5 | 5 | 5 | 3 right, 0 wrong, 2 called a tie (margin under 0.0795) |
| bge-small | held out | 0.7 | 14 | 14 | 14 | 12 | 9 right, 1 wrong, 4 called a tie (margin under 0.0795) |
| embeddinggemma | fit | 0.7 | 5 | 5 | 5 | 5 | 3 right, 0 wrong, 2 called a tie (margin under 0.0959) |
| embeddinggemma | held out | 0.7 | 14 | 14 | 14 | 13 | 11 right, 0 wrong, 3 called a tie (margin under 0.0959) |
| granite-30m | fit | 0.6 | 13 | 13 | 13 | 13 | 7 right, 0 wrong, 6 called a tie (margin under 0.1460) |
| granite-30m | held out | 0.6 | 22 | 22 | 22 | 20 | 8 right, 0 wrong, 14 called a tie (margin under 0.1460) |
| gte-reranker-modernbert | fit | 0.6 | 4 | 4 | 4 | 4 | 2 right, 0 wrong, 2 called a tie (margin under 1.7525) |
| gte-reranker-modernbert | held out | 0.6 | 8 | 8 | 8 | 8 | 0 right, 0 wrong, 8 called a tie (margin under 1.7525) |
| jina-reranker-v1-tiny | fit | 0.6 | 13 | 13 | 13 | 13 | 7 right, 0 wrong, 6 called a tie (margin under 0.0693) |
| jina-reranker-v1-tiny | held out | 0.6 | 22 | 22 | 22 | 19 | 5 right, 0 wrong, 17 called a tie (margin under 0.0693) |
| jina-v2-small | fit | 0.7 | 5 | 5 | 5 | 5 | 3 right, 0 wrong, 2 called a tie (margin under 0.0528) |
| jina-v2-small | held out | 0.7 | 14 | 14 | 14 | 13 | 5 right, 0 wrong, 9 called a tie (margin under 0.0528) |
| jina-v3 | fit | 0.6 | 13 | 13 | 13 | 13 | 7 right, 0 wrong, 6 called a tie (margin under 0.1735) |
| jina-v3 | held out | 0.6 | 22 | 22 | 22 | 22 | 5 right, 0 wrong, 17 called a tie (margin under 0.1735) |
| jina-v5-nano | fit | 0.7 | 5 | 5 | 5 | 5 | 3 right, 0 wrong, 2 called a tie (margin under 0.1238) |
| jina-v5-nano | held out | 0.7 | 14 | 14 | 14 | 13 | 9 right, 0 wrong, 5 called a tie (margin under 0.1238) |
| jina-v5-small | fit | 0.8 | 2 | 2 | 2 | 2 | 1 right, 0 wrong, 1 called a tie (margin under 0.2879) |
| jina-v5-small | held out | 0.8 | 10 | 10 | 10 | 9 | 4 right, 0 wrong, 6 called a tie (margin under 0.2879) |
| ms-marco-minilm | fit | 0.7 | 1 | 1 | 1 | 1 | 1 right, 0 wrong, 0 called a tie (margin under 0.0365) |
| ms-marco-minilm | held out | 0.7 | 5 | 5 | 5 | 2 | 0 right, 0 wrong, 5 called a tie (margin under 0.0365) |
| qwen3-embedding | fit | 0.7 | 5 | 5 | 5 | 5 | 3 right, 0 wrong, 2 called a tie (margin under 0.1165) |
| qwen3-embedding | held out | 0.7 | 14 | 14 | 14 | 13 | 10 right, 0 wrong, 4 called a tie (margin under 0.1165) |
| qwen3-reranker | fit | 0.6 | 1 | 1 | 1 | 1 | 1 right, 0 wrong, 0 called a tie (margin under 0.0004) |
| qwen3-reranker | held out | 0.6 | 2 | 2 | 2 | 1 | 1 right, 1 wrong, 0 called a tie (margin under 0.0004) |

### Could the encoder replace the model call: top action over all actions

| model | act cases, action right (of the cases scored) | of those, actions without parameters | acceptable: right action in the best 3 |
|---|---|---|---|
| bge-reranker-v2-m3 | 11/17 | 4/6 | 16/17 |
| bge-small | 94/140 | 44/55 | 122/140 |
| embeddinggemma | 99/140 | 49/55 | 120/140 |
| granite-30m | 101/140 | 44/55 | 118/140 |
| gte-reranker-modernbert | 37/47 | 15/18 | 42/47 |
| jina-reranker-v1-tiny | 89/140 | 34/55 | 115/140 |
| jina-v2-small | 85/140 | 42/55 | 119/140 |
| jina-v3 | 78/140 | 42/55 | 107/140 |
| jina-v5-nano | 102/140 | 48/55 | 120/140 |
| jina-v5-small | 99/140 | 47/55 | 122/140 |
| ms-marco-minilm | 10/47 | 2/18 | 18/47 |
| qwen3-embedding | 88/140 | 44/55 | 120/140 |
| qwen3-reranker | 12/17 | 5/6 | 17/17 |

### Time of one decision (milliseconds, median of single calls)

| model | kind | startup | request | request vs one module | request vs one parameter |
|---|---|---|---|---|---|
| bge-reranker-v2-m3 | rerank | 0 | 14686.9 | 5643.3 | 1550.6 |
| bge-small | embedding | 54055 | 10.3 | - | - |
| embeddinggemma | embedding | 5557 | 16.7 | - | - |
| granite-30m | embedding | 22274 | 3.7 | - | - |
| gte-reranker-modernbert | rerank | 0 | 12946.8 | 5118.1 | 1600.3 |
| jina-reranker-v1-tiny | rerank | 0 | 11126.0 | 5432.4 | 516.7 |
| jina-v2-small | embedding | 20980 | 4.3 | - | - |
| jina-v3 | embedding | 85167 | 39.5 | - | - |
| jina-v5-nano | embedding | 17369 | 16.0 | - | - |
| jina-v5-small | embedding | 89961 | 53.7 | - | - |
| ms-marco-minilm | rerank | 0 | 8050.2 | 3881.0 | 795.9 |
| qwen3-embedding | embedding | 84205 | 2981.0 | - | - |
| qwen3-reranker | rerank | 0 | 41410.0 | 24927.9 | 20288.6 |
