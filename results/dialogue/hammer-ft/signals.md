## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 125 | 13 | 10.4% | 263 | 231 | 87.8% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 156 | 24 | 15.4% | 232 | 220 | 94.8% | yes | yes |
| router lead and embedding first | dev | 118 | 8 | 6.8% | 270 | 236 | 87.4% | yes | yes |
| router lead, code reading and embedding first | dev | 93 | 7 | 7.5% | 295 | 237 | 80.3% | yes | yes |
| router lead (condition 1) | dev | 277 | 138 | 49.8% | 111 | 106 | 95.5% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 138 | 23 | 16.7% | 250 | 221 | 88.4% | yes | yes |
| both together | dev | 121 | 11 | 9.1% | 267 | 233 | 87.3% | yes | yes |

(dev: 388 requests, 244 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 65 | 5 | 7.7% | 107 | 60 | 56.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 86 | 6 | 7.0% | 86 | 59 | 68.6% | yes | yes |
| router lead and embedding first | unseen | 53 | 3 | 5.7% | 119 | 62 | 52.1% | yes | yes |
| router lead, code reading and embedding first | unseen | 43 | 1 | 2.3% | 129 | 64 | 49.6% | yes | yes |
| router lead (condition 1) | unseen | 121 | 32 | 26.4% | 51 | 33 | 64.7% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 84 | 3 | 3.6% | 88 | 62 | 70.5% | yes | yes |
| both together | unseen | 69 | 2 | 2.9% | 103 | 63 | 61.2% | yes | yes |

(unseen: 172 requests, 65 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 190 | 18 | 9.5% | 370 | 291 | 78.6% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 242 | 30 | 12.4% | 318 | 279 | 87.7% | yes | yes |
| router lead and embedding first | all | 171 | 11 | 6.4% | 389 | 298 | 76.6% | yes | yes |
| router lead, code reading and embedding first | all | 136 | 8 | 5.9% | 424 | 301 | 71.0% | yes | yes |
| router lead (condition 1) | all | 398 | 170 | 42.7% | 162 | 139 | 85.8% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 222 | 26 | 11.7% | 338 | 283 | 83.7% | yes | yes |
| both together | all | 190 | 13 | 6.8% | 370 | 296 | 80.0% | yes | yes |

(all: 560 requests, 309 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 1 | 0.9% | 46 | 14 | 30.4% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 134 | 2 | 1.5% | 25 | 13 | 52.0% | yes | no |
| router lead and embedding first | dev, act requests only | 111 | 1 | 0.9% | 48 | 14 | 29.2% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 87 | 1 | 1.1% | 72 | 14 | 19.4% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 10 | 6.7% | 10 | 5 | 50.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 117 | 2 | 1.7% | 42 | 13 | 31.0% | yes | no |
| both together | dev, act requests only | 111 | 1 | 0.9% | 48 | 14 | 29.2% | yes | no |

(dev, act requests only: 159 requests, 15 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 65 | 5 | 7.7% | 77 | 30 | 39.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 86 | 6 | 7.0% | 56 | 29 | 51.8% | yes | yes |
| router lead and embedding first | unseen, act requests only | 53 | 3 | 5.7% | 89 | 32 | 36.0% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 43 | 1 | 2.3% | 99 | 34 | 34.3% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 21 | 19.1% | 32 | 14 | 43.8% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 84 | 3 | 3.6% | 58 | 32 | 55.2% | yes | yes |
| both together | unseen, act requests only | 69 | 2 | 2.9% | 73 | 33 | 45.2% | yes | yes |

(unseen, act requests only: 142 requests, 35 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 178 | 6 | 3.4% | 123 | 44 | 35.8% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 220 | 8 | 3.6% | 81 | 42 | 51.9% | yes | yes |
| router lead and embedding first | all, act requests only | 164 | 4 | 2.4% | 137 | 46 | 33.6% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 130 | 2 | 1.5% | 171 | 48 | 28.1% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 31 | 12.0% | 42 | 19 | 45.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 201 | 5 | 2.5% | 100 | 45 | 45.0% | yes | yes |
| both together | all, act requests only | 180 | 3 | 1.7% | 121 | 47 | 38.8% | yes | yes |

(all, act requests only: 301 requests, 50 wrong answers)

