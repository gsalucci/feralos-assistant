## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 121 | 8 | 6.6% | 267 | 233 | 87.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 147 | 12 | 8.2% | 241 | 229 | 95.0% | yes | yes |
| router lead and embedding first | dev | 114 | 4 | 3.5% | 274 | 237 | 86.5% | yes | yes |
| router lead, code reading and embedding first | dev | 87 | 2 | 2.3% | 301 | 239 | 79.4% | yes | yes |
| router lead (condition 1) | dev | 279 | 139 | 49.8% | 109 | 102 | 93.6% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 129 | 12 | 9.3% | 259 | 229 | 88.4% | yes | yes |
| both together | dev | 112 | 2 | 1.8% | 276 | 239 | 86.6% | yes | yes |

(dev: 388 requests, 241 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 72 | 6 | 8.3% | 100 | 48 | 48.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 94 | 6 | 6.4% | 78 | 48 | 61.5% | yes | yes |
| router lead and embedding first | unseen | 64 | 4 | 6.2% | 108 | 50 | 46.3% | yes | yes |
| router lead, code reading and embedding first | unseen | 52 | 2 | 3.8% | 120 | 52 | 43.3% | yes | yes |
| router lead (condition 1) | unseen | 131 | 24 | 18.3% | 41 | 30 | 73.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 90 | 4 | 4.4% | 82 | 50 | 61.0% | yes | yes |
| both together | unseen | 82 | 2 | 2.4% | 90 | 52 | 57.8% | yes | yes |

(unseen: 172 requests, 54 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 193 | 14 | 7.3% | 367 | 281 | 76.6% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 241 | 18 | 7.5% | 319 | 277 | 86.8% | yes | yes |
| router lead and embedding first | all | 178 | 8 | 4.5% | 382 | 287 | 75.1% | yes | yes |
| router lead, code reading and embedding first | all | 139 | 4 | 2.9% | 421 | 291 | 69.1% | yes | yes |
| router lead (condition 1) | all | 410 | 163 | 39.8% | 150 | 132 | 88.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 219 | 16 | 7.3% | 341 | 279 | 81.8% | yes | yes |
| both together | all | 194 | 4 | 2.1% | 366 | 291 | 79.5% | yes | yes |

(all: 560 requests, 295 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 0 | 0.0% | 46 | 12 | 26.1% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 0 | 0.0% | 24 | 12 | 50.0% | yes | no |
| router lead and embedding first | dev, act requests only | 110 | 0 | 0.0% | 49 | 12 | 24.5% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 85 | 0 | 0.0% | 74 | 12 | 16.2% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 9 | 6.0% | 10 | 3 | 30.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 117 | 0 | 0.0% | 42 | 12 | 28.6% | yes | no |
| both together | dev, act requests only | 110 | 0 | 0.0% | 49 | 12 | 24.5% | yes | no |

(dev, act requests only: 159 requests, 12 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 72 | 6 | 8.3% | 70 | 18 | 25.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 94 | 6 | 6.4% | 48 | 18 | 37.5% | yes | yes |
| router lead and embedding first | unseen, act requests only | 64 | 4 | 6.2% | 78 | 20 | 25.6% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 52 | 2 | 3.8% | 90 | 22 | 24.4% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 120 | 13 | 10.8% | 22 | 11 | 50.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 90 | 4 | 4.4% | 52 | 20 | 38.5% | yes | yes |
| both together | unseen, act requests only | 82 | 2 | 2.4% | 60 | 22 | 36.7% | yes | yes |

(unseen, act requests only: 142 requests, 24 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 185 | 6 | 3.2% | 116 | 30 | 25.9% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 229 | 6 | 2.6% | 72 | 30 | 41.7% | yes | yes |
| router lead and embedding first | all, act requests only | 174 | 4 | 2.3% | 127 | 32 | 25.2% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 137 | 2 | 1.5% | 164 | 34 | 20.7% | yes | yes |
| router lead (condition 1) | all, act requests only | 269 | 22 | 8.2% | 32 | 14 | 43.8% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 207 | 4 | 1.9% | 94 | 32 | 34.0% | yes | yes |
| both together | all, act requests only | 192 | 2 | 1.0% | 109 | 34 | 31.2% | yes | yes |

(all, act requests only: 301 requests, 36 wrong answers)

