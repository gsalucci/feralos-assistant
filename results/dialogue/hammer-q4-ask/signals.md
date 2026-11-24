## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 184 | 78 | 42.4% | 204 | 174 | 85.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 236 | 112 | 47.5% | 152 | 140 | 92.1% | no | no |
| router lead and embedding first | dev | 170 | 65 | 38.2% | 218 | 187 | 85.8% | yes | yes |
| router lead, code reading and embedding first | dev | 128 | 46 | 35.9% | 260 | 206 | 79.2% | yes | yes |
| router lead (condition 1) | dev | 280 | 149 | 53.2% | 108 | 103 | 95.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 253 | 144 | 56.9% | 135 | 108 | 80.0% | no | no |
| both together | dev | 175 | 71 | 40.6% | 213 | 181 | 85.0% | yes | yes |

(dev: 388 requests, 252 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 63 | 5 | 7.9% | 109 | 71 | 65.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 91 | 14 | 15.4% | 81 | 62 | 76.5% | yes | yes |
| router lead and embedding first | unseen | 59 | 4 | 6.8% | 113 | 72 | 63.7% | yes | yes |
| router lead, code reading and embedding first | unseen | 48 | 2 | 4.2% | 124 | 74 | 59.7% | yes | yes |
| router lead (condition 1) | unseen | 130 | 41 | 31.5% | 42 | 35 | 83.3% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 110 | 34 | 30.9% | 62 | 42 | 67.7% | yes | yes |
| both together | unseen | 84 | 14 | 16.7% | 88 | 62 | 70.5% | yes | yes |

(unseen: 172 requests, 76 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 247 | 83 | 33.6% | 313 | 245 | 78.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 327 | 126 | 38.5% | 233 | 202 | 86.7% | yes | yes |
| router lead and embedding first | all | 229 | 69 | 30.1% | 331 | 259 | 78.2% | yes | yes |
| router lead, code reading and embedding first | all | 176 | 48 | 27.3% | 384 | 280 | 72.9% | yes | yes |
| router lead (condition 1) | all | 410 | 190 | 46.3% | 150 | 138 | 92.0% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | all | 363 | 178 | 49.0% | 197 | 150 | 76.1% | no | no |
| both together | all | 259 | 85 | 32.8% | 301 | 243 | 80.7% | yes | yes |

(all: 560 requests, 328 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 109 | 3 | 2.8% | 50 | 20 | 40.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 129 | 5 | 3.9% | 30 | 18 | 60.0% | yes | yes |
| router lead and embedding first | dev, act requests only | 107 | 2 | 1.9% | 52 | 21 | 40.4% | yes | yes |
| router lead, code reading and embedding first | dev, act requests only | 84 | 2 | 2.4% | 75 | 21 | 28.0% | yes | yes |
| router lead (condition 1) | dev, act requests only | 149 | 18 | 12.1% | 10 | 5 | 50.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 118 | 9 | 7.6% | 41 | 14 | 34.1% | yes | yes |
| both together | dev, act requests only | 108 | 4 | 3.7% | 51 | 19 | 37.3% | yes | yes |

(dev, act requests only: 159 requests, 23 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 61 | 3 | 4.9% | 81 | 43 | 53.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 85 | 8 | 9.4% | 57 | 38 | 66.7% | yes | yes |
| router lead and embedding first | unseen, act requests only | 58 | 3 | 5.2% | 84 | 43 | 51.2% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 48 | 2 | 4.2% | 94 | 44 | 46.8% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 120 | 31 | 25.8% | 22 | 15 | 68.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 90 | 14 | 15.6% | 52 | 32 | 61.5% | yes | yes |
| both together | unseen, act requests only | 79 | 9 | 11.4% | 63 | 37 | 58.7% | yes | yes |

(unseen, act requests only: 142 requests, 46 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 170 | 6 | 3.5% | 131 | 63 | 48.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 214 | 13 | 6.1% | 87 | 56 | 64.4% | yes | yes |
| router lead and embedding first | all, act requests only | 165 | 5 | 3.0% | 136 | 64 | 47.1% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 132 | 4 | 3.0% | 169 | 65 | 38.5% | yes | yes |
| router lead (condition 1) | all, act requests only | 269 | 49 | 18.2% | 32 | 20 | 62.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 208 | 23 | 11.1% | 93 | 46 | 49.5% | yes | yes |
| both together | all, act requests only | 187 | 13 | 7.0% | 114 | 56 | 49.1% | yes | yes |

(all, act requests only: 301 requests, 69 wrong answers)

