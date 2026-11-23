## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 206 | 100 | 48.5% | 182 | 157 | 86.3% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 276 | 155 | 56.2% | 112 | 102 | 91.1% | no | no |
| router lead and embedding first | dev | 190 | 84 | 44.2% | 198 | 173 | 87.4% | no | no |
| router lead, code reading and embedding first | dev | 147 | 61 | 41.5% | 241 | 196 | 81.3% | no | no |
| router lead (condition 1) | dev | 278 | 150 | 54.0% | 110 | 107 | 97.3% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 304 | 193 | 63.5% | 84 | 64 | 76.2% | no | no |
| both together | dev | 212 | 104 | 49.1% | 176 | 153 | 86.9% | no | no |

(dev: 388 requests, 257 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 64 | 12 | 18.8% | 108 | 74 | 68.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 95 | 29 | 30.5% | 77 | 57 | 74.0% | yes | yes |
| router lead and embedding first | unseen | 50 | 6 | 12.0% | 122 | 80 | 65.6% | yes | yes |
| router lead, code reading and embedding first | unseen | 44 | 3 | 6.8% | 128 | 83 | 64.8% | yes | yes |
| router lead (condition 1) | unseen | 121 | 48 | 39.7% | 51 | 38 | 74.5% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 133 | 63 | 47.4% | 39 | 23 | 59.0% | no | no |
| both together | unseen | 88 | 29 | 33.0% | 84 | 57 | 67.9% | yes | yes |

(unseen: 172 requests, 86 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 270 | 112 | 41.5% | 290 | 231 | 79.7% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 371 | 184 | 49.6% | 189 | 159 | 84.1% | no | no |
| router lead and embedding first | all | 240 | 90 | 37.5% | 320 | 253 | 79.1% | yes | yes |
| router lead, code reading and embedding first | all | 191 | 64 | 33.5% | 369 | 279 | 75.6% | yes | yes |
| router lead (condition 1) | all | 399 | 198 | 49.6% | 161 | 145 | 90.1% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | all | 437 | 256 | 58.6% | 123 | 87 | 70.7% | no | no |
| both together | all | 300 | 133 | 44.3% | 260 | 210 | 80.8% | no | no |

(all: 560 requests, 343 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 110 | 4 | 3.6% | 49 | 24 | 49.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 14 | 10.4% | 24 | 14 | 58.3% | yes | yes |
| router lead and embedding first | dev, act requests only | 109 | 3 | 2.8% | 50 | 25 | 50.0% | yes | yes |
| router lead, code reading and embedding first | dev, act requests only | 89 | 3 | 3.4% | 70 | 25 | 35.7% | yes | yes |
| router lead (condition 1) | dev, act requests only | 149 | 21 | 14.1% | 10 | 7 | 70.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 128 | 17 | 13.3% | 31 | 11 | 35.5% | yes | yes |
| both together | dev, act requests only | 118 | 10 | 8.5% | 41 | 18 | 43.9% | yes | yes |

(dev, act requests only: 159 requests, 28 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 61 | 9 | 14.8% | 81 | 47 | 58.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 86 | 20 | 23.3% | 56 | 36 | 64.3% | yes | yes |
| router lead and embedding first | unseen, act requests only | 48 | 4 | 8.3% | 94 | 52 | 55.3% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 43 | 2 | 4.7% | 99 | 54 | 54.5% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 37 | 33.6% | 32 | 19 | 59.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 105 | 35 | 33.3% | 37 | 21 | 56.8% | no | no |
| both together | unseen, act requests only | 78 | 19 | 24.4% | 64 | 37 | 57.8% | yes | yes |

(unseen, act requests only: 142 requests, 56 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 171 | 13 | 7.6% | 130 | 71 | 54.6% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 221 | 34 | 15.4% | 80 | 50 | 62.5% | yes | yes |
| router lead and embedding first | all, act requests only | 157 | 7 | 4.5% | 144 | 77 | 53.5% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 132 | 5 | 3.8% | 169 | 79 | 46.7% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 58 | 22.4% | 42 | 26 | 61.9% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 233 | 52 | 22.3% | 68 | 32 | 47.1% | yes | yes |
| both together | all, act requests only | 196 | 29 | 14.8% | 105 | 55 | 52.4% | yes | yes |

(all, act requests only: 301 requests, 84 wrong answers)

