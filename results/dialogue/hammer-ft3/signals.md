## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 121 | 8 | 6.6% | 267 | 233 | 87.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 147 | 12 | 8.2% | 241 | 229 | 95.0% | yes | yes |
| router lead and embedding first | dev | 114 | 4 | 3.5% | 274 | 237 | 86.5% | yes | yes |
| router lead, code reading and embedding first | dev | 87 | 2 | 2.3% | 301 | 239 | 79.4% | yes | yes |
| router lead (condition 1) | dev | 280 | 140 | 50.0% | 108 | 101 | 93.5% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 129 | 12 | 9.3% | 259 | 229 | 88.4% | yes | yes |
| both together | dev | 112 | 2 | 1.8% | 276 | 239 | 86.6% | yes | yes |

(dev: 388 requests, 241 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 73 | 6 | 8.2% | 99 | 47 | 47.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 95 | 6 | 6.3% | 77 | 47 | 61.0% | yes | yes |
| router lead and embedding first | unseen | 64 | 4 | 6.2% | 108 | 49 | 45.4% | yes | yes |
| router lead, code reading and embedding first | unseen | 52 | 2 | 3.8% | 120 | 51 | 42.5% | yes | yes |
| router lead (condition 1) | unseen | 130 | 23 | 17.7% | 42 | 30 | 71.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 90 | 4 | 4.4% | 82 | 49 | 59.8% | yes | yes |
| both together | unseen | 82 | 2 | 2.4% | 90 | 51 | 56.7% | yes | yes |

(unseen: 172 requests, 53 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 194 | 14 | 7.2% | 366 | 280 | 76.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 242 | 18 | 7.4% | 318 | 276 | 86.8% | yes | yes |
| router lead and embedding first | all | 178 | 8 | 4.5% | 382 | 286 | 74.9% | yes | yes |
| router lead, code reading and embedding first | all | 139 | 4 | 2.9% | 421 | 290 | 68.9% | yes | yes |
| router lead (condition 1) | all | 410 | 163 | 39.8% | 150 | 131 | 87.3% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 219 | 16 | 7.3% | 341 | 278 | 81.5% | yes | yes |
| both together | all | 194 | 4 | 2.1% | 366 | 290 | 79.2% | yes | yes |

(all: 560 requests, 294 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 0 | 0.0% | 46 | 12 | 26.1% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 0 | 0.0% | 24 | 12 | 50.0% | yes | no |
| router lead and embedding first | dev, act requests only | 110 | 0 | 0.0% | 49 | 12 | 24.5% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 85 | 0 | 0.0% | 74 | 12 | 16.2% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 9 | 6.0% | 10 | 3 | 30.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 117 | 0 | 0.0% | 42 | 12 | 28.6% | yes | no |
| both together | dev, act requests only | 110 | 0 | 0.0% | 49 | 12 | 24.5% | yes | no |

(dev, act requests only: 159 requests, 12 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 73 | 6 | 8.2% | 69 | 17 | 24.6% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 95 | 6 | 6.3% | 47 | 17 | 36.2% | yes | yes |
| router lead and embedding first | unseen, act requests only | 64 | 4 | 6.2% | 78 | 19 | 24.4% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 52 | 2 | 3.8% | 90 | 21 | 23.3% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 120 | 13 | 10.8% | 22 | 10 | 45.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 90 | 4 | 4.4% | 52 | 19 | 36.5% | yes | yes |
| both together | unseen, act requests only | 82 | 2 | 2.4% | 60 | 21 | 35.0% | yes | yes |

(unseen, act requests only: 142 requests, 23 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 186 | 6 | 3.2% | 115 | 29 | 25.2% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 230 | 6 | 2.6% | 71 | 29 | 40.8% | yes | yes |
| router lead and embedding first | all, act requests only | 174 | 4 | 2.3% | 127 | 31 | 24.4% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 137 | 2 | 1.5% | 164 | 33 | 20.1% | yes | yes |
| router lead (condition 1) | all, act requests only | 269 | 22 | 8.2% | 32 | 13 | 40.6% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 207 | 4 | 1.9% | 94 | 31 | 33.0% | yes | yes |
| both together | all, act requests only | 192 | 2 | 1.0% | 109 | 33 | 30.3% | yes | yes |

(all, act requests only: 301 requests, 35 wrong answers)

