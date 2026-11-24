## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 116 | 5 | 4.3% | 272 | 239 | 87.9% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 141 | 8 | 5.7% | 247 | 236 | 95.5% | yes | yes |
| router lead and embedding first | dev | 111 | 2 | 1.8% | 277 | 242 | 87.4% | yes | yes |
| router lead, code reading and embedding first | dev | 86 | 2 | 2.3% | 302 | 242 | 80.1% | yes | yes |
| router lead (condition 1) | dev | 279 | 141 | 50.5% | 109 | 103 | 94.5% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 124 | 10 | 8.1% | 264 | 234 | 88.6% | yes | yes |
| both together | dev | 110 | 2 | 1.8% | 278 | 242 | 87.1% | yes | yes |

(dev: 388 requests, 244 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 64 | 4 | 6.2% | 108 | 58 | 53.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 91 | 8 | 8.8% | 81 | 54 | 66.7% | yes | yes |
| router lead and embedding first | unseen | 59 | 3 | 5.1% | 113 | 59 | 52.2% | yes | yes |
| router lead, code reading and embedding first | unseen | 49 | 1 | 2.0% | 123 | 61 | 49.6% | yes | yes |
| router lead (condition 1) | unseen | 131 | 30 | 22.9% | 41 | 32 | 78.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 87 | 5 | 5.7% | 85 | 57 | 67.1% | yes | yes |
| both together | unseen | 81 | 3 | 3.7% | 91 | 59 | 64.8% | yes | yes |

(unseen: 172 requests, 62 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 180 | 9 | 5.0% | 380 | 297 | 78.2% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 232 | 16 | 6.9% | 328 | 290 | 88.4% | yes | yes |
| router lead and embedding first | all | 170 | 5 | 2.9% | 390 | 301 | 77.2% | yes | yes |
| router lead, code reading and embedding first | all | 135 | 3 | 2.2% | 425 | 303 | 71.3% | yes | yes |
| router lead (condition 1) | all | 410 | 171 | 41.7% | 150 | 135 | 90.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 211 | 15 | 7.1% | 349 | 291 | 83.4% | yes | yes |
| both together | all | 191 | 5 | 2.6% | 369 | 301 | 81.6% | yes | yes |

(all: 560 requests, 306 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 111 | 0 | 0.0% | 48 | 15 | 31.2% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 134 | 1 | 0.7% | 25 | 14 | 56.0% | yes | no |
| router lead and embedding first | dev, act requests only | 109 | 0 | 0.0% | 50 | 15 | 30.0% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 84 | 0 | 0.0% | 75 | 15 | 20.0% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 11 | 7.4% | 10 | 4 | 40.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 115 | 1 | 0.9% | 44 | 14 | 31.8% | yes | no |
| both together | dev, act requests only | 108 | 0 | 0.0% | 51 | 15 | 29.4% | yes | no |

(dev, act requests only: 159 requests, 15 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 64 | 4 | 6.2% | 78 | 28 | 35.9% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 91 | 8 | 8.8% | 51 | 24 | 47.1% | yes | yes |
| router lead and embedding first | unseen, act requests only | 59 | 3 | 5.1% | 83 | 29 | 34.9% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 49 | 1 | 2.0% | 93 | 31 | 33.3% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 120 | 19 | 15.8% | 22 | 13 | 59.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 87 | 5 | 5.7% | 55 | 27 | 49.1% | yes | yes |
| both together | unseen, act requests only | 81 | 3 | 3.7% | 61 | 29 | 47.5% | yes | yes |

(unseen, act requests only: 142 requests, 32 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 175 | 4 | 2.3% | 126 | 43 | 34.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 225 | 9 | 4.0% | 76 | 38 | 50.0% | yes | yes |
| router lead and embedding first | all, act requests only | 168 | 3 | 1.8% | 133 | 44 | 33.1% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 133 | 1 | 0.8% | 168 | 46 | 27.4% | yes | yes |
| router lead (condition 1) | all, act requests only | 269 | 30 | 11.2% | 32 | 17 | 53.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 202 | 6 | 3.0% | 99 | 41 | 41.4% | yes | yes |
| both together | all, act requests only | 189 | 3 | 1.6% | 112 | 44 | 39.3% | yes | yes |

(all, act requests only: 301 requests, 47 wrong answers)

