## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 201 | 97 | 48.3% | 187 | 160 | 85.6% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 271 | 152 | 56.1% | 117 | 105 | 89.7% | no | no |
| router lead and embedding first | dev | 185 | 81 | 43.8% | 203 | 176 | 86.7% | no | no |
| router lead, code reading and embedding first | dev | 142 | 58 | 40.8% | 246 | 199 | 80.9% | no | no |
| router lead (condition 1) | dev | 278 | 150 | 54.0% | 110 | 107 | 97.3% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 304 | 193 | 63.5% | 84 | 64 | 76.2% | no | no |
| both together | dev | 212 | 104 | 49.1% | 176 | 153 | 86.9% | no | no |

(dev: 388 requests, 257 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 62 | 12 | 19.4% | 110 | 74 | 67.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 92 | 28 | 30.4% | 80 | 58 | 72.5% | yes | yes |
| router lead and embedding first | unseen | 48 | 6 | 12.5% | 124 | 80 | 64.5% | yes | yes |
| router lead, code reading and embedding first | unseen | 42 | 3 | 7.1% | 130 | 83 | 63.8% | yes | yes |
| router lead (condition 1) | unseen | 121 | 48 | 39.7% | 51 | 38 | 74.5% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 133 | 63 | 47.4% | 39 | 23 | 59.0% | no | no |
| both together | unseen | 88 | 29 | 33.0% | 84 | 57 | 67.9% | yes | yes |

(unseen: 172 requests, 86 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 263 | 109 | 41.4% | 297 | 234 | 78.8% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 363 | 180 | 49.6% | 197 | 163 | 82.7% | no | no |
| router lead and embedding first | all | 233 | 87 | 37.3% | 327 | 256 | 78.3% | yes | yes |
| router lead, code reading and embedding first | all | 184 | 61 | 33.2% | 376 | 282 | 75.0% | yes | yes |
| router lead (condition 1) | all | 399 | 198 | 49.6% | 161 | 145 | 90.1% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | all | 437 | 256 | 58.6% | 123 | 87 | 70.7% | no | no |
| both together | all | 300 | 133 | 44.3% | 260 | 210 | 80.8% | no | no |

(all: 560 requests, 343 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 107 | 3 | 2.8% | 52 | 25 | 48.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 132 | 13 | 9.8% | 27 | 15 | 55.6% | yes | yes |
| router lead and embedding first | dev, act requests only | 106 | 2 | 1.9% | 53 | 26 | 49.1% | yes | yes |
| router lead, code reading and embedding first | dev, act requests only | 86 | 2 | 2.3% | 73 | 26 | 35.6% | yes | yes |
| router lead (condition 1) | dev, act requests only | 149 | 21 | 14.1% | 10 | 7 | 70.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 128 | 17 | 13.3% | 31 | 11 | 35.5% | yes | yes |
| both together | dev, act requests only | 118 | 10 | 8.5% | 41 | 18 | 43.9% | yes | yes |

(dev, act requests only: 159 requests, 28 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 59 | 9 | 15.3% | 83 | 47 | 56.6% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 84 | 20 | 23.8% | 58 | 36 | 62.1% | yes | yes |
| router lead and embedding first | unseen, act requests only | 46 | 4 | 8.7% | 96 | 52 | 54.2% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 41 | 2 | 4.9% | 101 | 54 | 53.5% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 37 | 33.6% | 32 | 19 | 59.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 105 | 35 | 33.3% | 37 | 21 | 56.8% | no | no |
| both together | unseen, act requests only | 78 | 19 | 24.4% | 64 | 37 | 57.8% | yes | yes |

(unseen, act requests only: 142 requests, 56 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 166 | 12 | 7.2% | 135 | 72 | 53.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 216 | 33 | 15.3% | 85 | 51 | 60.0% | yes | yes |
| router lead and embedding first | all, act requests only | 152 | 6 | 3.9% | 149 | 78 | 52.3% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 127 | 4 | 3.1% | 174 | 80 | 46.0% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 58 | 22.4% | 42 | 26 | 61.9% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 233 | 52 | 22.3% | 68 | 32 | 47.1% | yes | yes |
| both together | all, act requests only | 196 | 29 | 14.8% | 105 | 55 | 52.4% | yes | yes |

(all, act requests only: 301 requests, 84 wrong answers)

