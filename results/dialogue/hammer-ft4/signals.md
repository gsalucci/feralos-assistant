## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 123 | 12 | 9.8% | 265 | 226 | 85.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 153 | 18 | 11.8% | 235 | 220 | 93.6% | yes | yes |
| router lead and embedding first | dev | 119 | 10 | 8.4% | 269 | 228 | 84.8% | yes | yes |
| router lead, code reading and embedding first | dev | 91 | 4 | 4.4% | 297 | 234 | 78.8% | yes | yes |
| router lead (condition 1) | dev | 283 | 139 | 49.1% | 105 | 99 | 94.3% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 134 | 14 | 10.4% | 254 | 224 | 88.2% | yes | yes |
| both together | dev | 119 | 5 | 4.2% | 269 | 233 | 86.6% | yes | yes |

(dev: 388 requests, 238 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 71 | 4 | 5.6% | 101 | 51 | 50.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 95 | 6 | 6.3% | 77 | 49 | 63.6% | yes | yes |
| router lead and embedding first | unseen | 64 | 4 | 6.2% | 108 | 51 | 47.2% | yes | yes |
| router lead, code reading and embedding first | unseen | 51 | 1 | 2.0% | 121 | 54 | 44.6% | yes | yes |
| router lead (condition 1) | unseen | 134 | 28 | 20.9% | 38 | 27 | 71.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 92 | 4 | 4.3% | 80 | 51 | 63.7% | yes | yes |
| both together | unseen | 85 | 3 | 3.5% | 87 | 52 | 59.8% | yes | yes |

(unseen: 172 requests, 55 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 194 | 16 | 8.2% | 366 | 277 | 75.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 248 | 24 | 9.7% | 312 | 269 | 86.2% | yes | yes |
| router lead and embedding first | all | 183 | 14 | 7.7% | 377 | 279 | 74.0% | yes | yes |
| router lead, code reading and embedding first | all | 142 | 5 | 3.5% | 418 | 288 | 68.9% | yes | yes |
| router lead (condition 1) | all | 417 | 167 | 40.0% | 143 | 126 | 88.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 226 | 18 | 8.0% | 334 | 275 | 82.3% | yes | yes |
| both together | all | 204 | 8 | 3.9% | 356 | 285 | 80.1% | yes | yes |

(all: 560 requests, 293 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 111 | 0 | 0.0% | 48 | 9 | 18.8% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 136 | 1 | 0.7% | 23 | 8 | 34.8% | yes | no |
| router lead and embedding first | dev, act requests only | 109 | 0 | 0.0% | 50 | 9 | 18.0% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 87 | 0 | 0.0% | 72 | 9 | 12.5% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 5 | 3.4% | 10 | 4 | 40.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 121 | 1 | 0.8% | 38 | 8 | 21.1% | yes | no |
| both together | dev, act requests only | 114 | 0 | 0.0% | 45 | 9 | 20.0% | yes | no |

(dev, act requests only: 159 requests, 9 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 71 | 4 | 5.6% | 72 | 22 | 30.6% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 95 | 6 | 6.3% | 48 | 20 | 41.7% | yes | yes |
| router lead and embedding first | unseen, act requests only | 64 | 4 | 6.2% | 79 | 22 | 27.8% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 51 | 1 | 2.0% | 92 | 25 | 27.2% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 123 | 17 | 13.8% | 20 | 9 | 45.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 92 | 4 | 4.3% | 51 | 22 | 43.1% | yes | yes |
| both together | unseen, act requests only | 85 | 3 | 3.5% | 58 | 23 | 39.7% | yes | yes |

(unseen, act requests only: 143 requests, 26 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 182 | 4 | 2.2% | 120 | 31 | 25.8% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 231 | 7 | 3.0% | 71 | 28 | 39.4% | yes | yes |
| router lead and embedding first | all, act requests only | 173 | 4 | 2.3% | 129 | 31 | 24.0% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 138 | 1 | 0.7% | 164 | 34 | 20.7% | yes | yes |
| router lead (condition 1) | all, act requests only | 272 | 22 | 8.1% | 30 | 13 | 43.3% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 213 | 5 | 2.3% | 89 | 30 | 33.7% | yes | yes |
| both together | all, act requests only | 199 | 3 | 1.5% | 103 | 32 | 31.1% | yes | yes |

(all, act requests only: 302 requests, 35 wrong answers)

