## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 212 | 99 | 46.7% | 176 | 145 | 82.4% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 280 | 148 | 52.9% | 108 | 96 | 88.9% | no | no |
| router lead and embedding first | dev | 196 | 84 | 42.9% | 192 | 160 | 83.3% | no | no |
| router lead, code reading and embedding first | dev | 147 | 58 | 39.5% | 241 | 186 | 77.2% | no | no |
| router lead (condition 1) | dev | 278 | 138 | 49.6% | 110 | 106 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 305 | 188 | 61.6% | 83 | 56 | 67.5% | no | no |
| both together | dev | 211 | 98 | 46.4% | 177 | 146 | 82.5% | no | no |

(dev: 388 requests, 244 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 69 | 8 | 11.6% | 103 | 62 | 60.2% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 97 | 18 | 18.6% | 75 | 52 | 69.3% | yes | yes |
| router lead and embedding first | unseen | 58 | 4 | 6.9% | 114 | 66 | 57.9% | yes | yes |
| router lead, code reading and embedding first | unseen | 46 | 1 | 2.2% | 126 | 69 | 54.8% | yes | yes |
| router lead (condition 1) | unseen | 121 | 32 | 26.4% | 51 | 38 | 74.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 128 | 50 | 39.1% | 44 | 20 | 45.5% | no | no |
| both together | unseen | 84 | 17 | 20.2% | 88 | 53 | 60.2% | yes | yes |

(unseen: 172 requests, 70 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 281 | 107 | 38.1% | 279 | 207 | 74.2% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 377 | 166 | 44.0% | 183 | 148 | 80.9% | no | no |
| router lead and embedding first | all | 254 | 88 | 34.6% | 306 | 226 | 73.9% | yes | yes |
| router lead, code reading and embedding first | all | 193 | 59 | 30.6% | 367 | 255 | 69.5% | yes | yes |
| router lead (condition 1) | all | 399 | 170 | 42.6% | 161 | 144 | 89.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 433 | 238 | 55.0% | 127 | 76 | 59.8% | no | no |
| both together | all | 295 | 115 | 39.0% | 265 | 199 | 75.1% | no | no |

(all: 560 requests, 314 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 116 | 3 | 2.6% | 43 | 12 | 27.9% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 138 | 6 | 4.3% | 21 | 9 | 42.9% | yes | no |
| router lead and embedding first | dev, act requests only | 114 | 2 | 1.8% | 45 | 13 | 28.9% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 91 | 2 | 2.2% | 68 | 13 | 19.1% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 9 | 6.0% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 10 | 7.9% | 32 | 5 | 15.6% | no | no |
| both together | dev, act requests only | 117 | 4 | 3.4% | 42 | 11 | 26.2% | yes | no |

(dev, act requests only: 159 requests, 15 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 66 | 5 | 7.6% | 76 | 35 | 46.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 88 | 9 | 10.2% | 54 | 31 | 57.4% | yes | yes |
| router lead and embedding first | unseen, act requests only | 56 | 2 | 3.6% | 86 | 38 | 44.2% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 45 | 0 | 0.0% | 97 | 40 | 41.2% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 21 | 19.1% | 32 | 19 | 59.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 101 | 23 | 22.8% | 41 | 17 | 41.5% | no | no |
| both together | unseen, act requests only | 75 | 8 | 10.7% | 67 | 32 | 47.8% | yes | yes |

(unseen, act requests only: 142 requests, 40 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 182 | 8 | 4.4% | 119 | 47 | 39.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 226 | 15 | 6.6% | 75 | 40 | 53.3% | yes | yes |
| router lead and embedding first | all, act requests only | 170 | 4 | 2.4% | 131 | 51 | 38.9% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 136 | 2 | 1.5% | 165 | 53 | 32.1% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 30 | 11.6% | 42 | 25 | 59.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 228 | 33 | 14.5% | 73 | 22 | 30.1% | yes | yes |
| both together | all, act requests only | 192 | 12 | 6.2% | 109 | 43 | 39.4% | yes | yes |

(all, act requests only: 301 requests, 55 wrong answers)

