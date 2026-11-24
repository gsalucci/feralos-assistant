## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 125 | 13 | 10.4% | 263 | 230 | 87.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 157 | 24 | 15.3% | 231 | 219 | 94.8% | yes | yes |
| router lead and embedding first | dev | 120 | 10 | 8.3% | 268 | 233 | 86.9% | yes | yes |
| router lead, code reading and embedding first | dev | 94 | 8 | 8.5% | 294 | 235 | 79.9% | yes | yes |
| router lead (condition 1) | dev | 279 | 140 | 50.2% | 109 | 103 | 94.5% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 139 | 23 | 16.5% | 249 | 220 | 88.4% | yes | yes |
| both together | dev | 122 | 12 | 9.8% | 266 | 231 | 86.8% | yes | yes |

(dev: 388 requests, 243 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 69 | 5 | 7.2% | 103 | 53 | 51.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 91 | 6 | 6.6% | 81 | 52 | 64.2% | yes | yes |
| router lead and embedding first | unseen | 60 | 3 | 5.0% | 112 | 55 | 49.1% | yes | yes |
| router lead, code reading and embedding first | unseen | 50 | 1 | 2.0% | 122 | 57 | 46.7% | yes | yes |
| router lead (condition 1) | unseen | 131 | 29 | 22.1% | 41 | 29 | 70.7% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 89 | 4 | 4.5% | 83 | 54 | 65.1% | yes | yes |
| both together | unseen | 80 | 2 | 2.5% | 92 | 56 | 60.9% | yes | yes |

(unseen: 172 requests, 58 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 194 | 18 | 9.3% | 366 | 283 | 77.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 248 | 30 | 12.1% | 312 | 271 | 86.9% | yes | yes |
| router lead and embedding first | all | 180 | 13 | 7.2% | 380 | 288 | 75.8% | yes | yes |
| router lead, code reading and embedding first | all | 144 | 9 | 6.2% | 416 | 292 | 70.2% | yes | yes |
| router lead (condition 1) | all | 410 | 169 | 41.2% | 150 | 132 | 88.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 228 | 27 | 11.8% | 332 | 274 | 82.5% | yes | yes |
| both together | all | 202 | 14 | 6.9% | 358 | 287 | 80.2% | yes | yes |

(all: 560 requests, 301 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 1 | 0.9% | 46 | 13 | 28.3% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 2 | 1.5% | 24 | 12 | 50.0% | yes | no |
| router lead and embedding first | dev, act requests only | 111 | 1 | 0.9% | 48 | 13 | 27.1% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 87 | 1 | 1.1% | 72 | 13 | 18.1% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 10 | 6.7% | 10 | 4 | 40.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 118 | 2 | 1.7% | 41 | 12 | 29.3% | yes | no |
| both together | dev, act requests only | 111 | 1 | 0.9% | 48 | 13 | 27.1% | yes | no |

(dev, act requests only: 159 requests, 14 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 69 | 5 | 7.2% | 73 | 23 | 31.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 91 | 6 | 6.6% | 51 | 22 | 43.1% | yes | yes |
| router lead and embedding first | unseen, act requests only | 60 | 3 | 5.0% | 82 | 25 | 30.5% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 50 | 1 | 2.0% | 92 | 27 | 29.3% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 120 | 18 | 15.0% | 22 | 10 | 45.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 89 | 4 | 4.5% | 53 | 24 | 45.3% | yes | yes |
| both together | unseen, act requests only | 80 | 2 | 2.5% | 62 | 26 | 41.9% | yes | yes |

(unseen, act requests only: 142 requests, 28 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 182 | 6 | 3.3% | 119 | 36 | 30.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 226 | 8 | 3.5% | 75 | 34 | 45.3% | yes | yes |
| router lead and embedding first | all, act requests only | 171 | 4 | 2.3% | 130 | 38 | 29.2% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 137 | 2 | 1.5% | 164 | 40 | 24.4% | yes | yes |
| router lead (condition 1) | all, act requests only | 269 | 28 | 10.4% | 32 | 14 | 43.8% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 207 | 6 | 2.9% | 94 | 36 | 38.3% | yes | yes |
| both together | all, act requests only | 191 | 3 | 1.6% | 110 | 39 | 35.5% | yes | yes |

(all, act requests only: 301 requests, 42 wrong answers)

