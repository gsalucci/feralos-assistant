## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 129 | 19 | 14.7% | 259 | 222 | 85.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 168 | 35 | 20.8% | 220 | 206 | 93.6% | yes | yes |
| router lead and embedding first | dev | 124 | 16 | 12.9% | 264 | 225 | 85.2% | yes | yes |
| router lead, code reading and embedding first | dev | 96 | 10 | 10.4% | 292 | 231 | 79.1% | yes | yes |
| router lead (condition 1) | dev | 283 | 141 | 49.8% | 105 | 100 | 95.2% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 146 | 29 | 19.9% | 242 | 212 | 87.6% | yes | yes |
| both together | dev | 126 | 14 | 11.1% | 262 | 227 | 86.6% | yes | yes |

(dev: 388 requests, 241 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 72 | 4 | 5.6% | 100 | 47 | 47.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 97 | 7 | 7.2% | 75 | 44 | 58.7% | yes | yes |
| router lead and embedding first | unseen | 64 | 4 | 6.2% | 108 | 47 | 43.5% | yes | yes |
| router lead, code reading and embedding first | unseen | 51 | 1 | 2.0% | 121 | 50 | 41.3% | yes | yes |
| router lead (condition 1) | unseen | 134 | 25 | 18.7% | 38 | 26 | 68.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 93 | 4 | 4.3% | 79 | 47 | 59.5% | yes | yes |
| both together | unseen | 84 | 2 | 2.4% | 88 | 49 | 55.7% | yes | yes |

(unseen: 172 requests, 51 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 201 | 23 | 11.4% | 359 | 269 | 74.9% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 265 | 42 | 15.8% | 295 | 250 | 84.7% | yes | yes |
| router lead and embedding first | all | 188 | 20 | 10.6% | 372 | 272 | 73.1% | yes | yes |
| router lead, code reading and embedding first | all | 147 | 11 | 7.5% | 413 | 281 | 68.0% | yes | yes |
| router lead (condition 1) | all | 417 | 166 | 39.8% | 143 | 126 | 88.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 239 | 33 | 13.8% | 321 | 259 | 80.7% | yes | yes |
| both together | all | 210 | 16 | 7.6% | 350 | 276 | 78.9% | yes | yes |

(all: 560 requests, 292 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 110 | 0 | 0.0% | 49 | 12 | 24.5% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 2 | 1.5% | 24 | 10 | 41.7% | yes | no |
| router lead and embedding first | dev, act requests only | 108 | 0 | 0.0% | 51 | 12 | 23.5% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 86 | 0 | 0.0% | 73 | 12 | 16.4% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 7 | 4.7% | 10 | 5 | 50.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 119 | 2 | 1.7% | 40 | 10 | 25.0% | yes | no |
| both together | dev, act requests only | 112 | 0 | 0.0% | 47 | 12 | 25.5% | yes | no |

(dev, act requests only: 159 requests, 12 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 72 | 4 | 5.6% | 71 | 18 | 25.4% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 97 | 7 | 7.2% | 46 | 15 | 32.6% | yes | yes |
| router lead and embedding first | unseen, act requests only | 64 | 4 | 6.2% | 79 | 18 | 22.8% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 51 | 1 | 2.0% | 92 | 21 | 22.8% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 123 | 14 | 11.4% | 20 | 8 | 40.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 93 | 4 | 4.3% | 50 | 18 | 36.0% | yes | yes |
| both together | unseen, act requests only | 84 | 2 | 2.4% | 59 | 20 | 33.9% | yes | yes |

(unseen, act requests only: 143 requests, 22 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 182 | 4 | 2.2% | 120 | 30 | 25.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 232 | 9 | 3.9% | 70 | 25 | 35.7% | yes | yes |
| router lead and embedding first | all, act requests only | 172 | 4 | 2.3% | 130 | 30 | 23.1% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 137 | 1 | 0.7% | 165 | 33 | 20.0% | yes | yes |
| router lead (condition 1) | all, act requests only | 272 | 21 | 7.7% | 30 | 13 | 43.3% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 212 | 6 | 2.8% | 90 | 28 | 31.1% | yes | yes |
| both together | all, act requests only | 196 | 2 | 1.0% | 106 | 32 | 30.2% | yes | yes |

(all, act requests only: 302 requests, 34 wrong answers)

