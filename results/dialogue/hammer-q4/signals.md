## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 208 | 97 | 46.6% | 180 | 148 | 82.2% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 275 | 144 | 52.4% | 113 | 101 | 89.4% | no | no |
| router lead and embedding first | dev | 194 | 84 | 43.3% | 194 | 161 | 83.0% | no | no |
| router lead, code reading and embedding first | dev | 144 | 56 | 38.9% | 244 | 189 | 77.5% | no | no |
| router lead (condition 1) | dev | 279 | 141 | 50.5% | 109 | 104 | 95.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 288 | 171 | 59.4% | 100 | 74 | 74.0% | no | no |
| both together | dev | 200 | 88 | 44.0% | 188 | 157 | 83.5% | no | no |

(dev: 388 requests, 245 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 74 | 12 | 16.2% | 98 | 56 | 57.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 105 | 22 | 21.0% | 67 | 46 | 68.7% | yes | yes |
| router lead and embedding first | unseen | 67 | 9 | 13.4% | 105 | 59 | 56.2% | yes | yes |
| router lead, code reading and embedding first | unseen | 52 | 4 | 7.7% | 120 | 64 | 53.3% | yes | yes |
| router lead (condition 1) | unseen | 131 | 35 | 26.7% | 41 | 33 | 80.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 121 | 40 | 33.1% | 51 | 28 | 54.9% | no | no |
| both together | unseen | 91 | 16 | 17.6% | 81 | 52 | 64.2% | yes | yes |

(unseen: 172 requests, 68 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 282 | 109 | 38.7% | 278 | 204 | 73.4% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 380 | 166 | 43.7% | 180 | 147 | 81.7% | no | no |
| router lead and embedding first | all | 261 | 93 | 35.6% | 299 | 220 | 73.6% | yes | yes |
| router lead, code reading and embedding first | all | 196 | 60 | 30.6% | 364 | 253 | 69.5% | yes | yes |
| router lead (condition 1) | all | 410 | 176 | 42.9% | 150 | 137 | 91.3% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 409 | 211 | 51.6% | 151 | 102 | 67.5% | no | no |
| both together | all | 291 | 104 | 35.7% | 269 | 209 | 77.7% | yes | yes |

(all: 560 requests, 313 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 2 | 1.8% | 46 | 14 | 30.4% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 137 | 6 | 4.4% | 22 | 10 | 45.5% | yes | no |
| router lead and embedding first | dev, act requests only | 111 | 1 | 0.9% | 48 | 15 | 31.2% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 89 | 1 | 1.1% | 70 | 15 | 21.4% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 11 | 7.4% | 10 | 5 | 50.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 125 | 8 | 6.4% | 34 | 8 | 23.5% | yes | no |
| both together | dev, act requests only | 115 | 3 | 2.6% | 44 | 13 | 29.5% | yes | no |

(dev, act requests only: 159 requests, 16 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 70 | 8 | 11.4% | 72 | 30 | 41.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 95 | 12 | 12.6% | 47 | 26 | 55.3% | yes | yes |
| router lead and embedding first | unseen, act requests only | 64 | 6 | 9.4% | 78 | 32 | 41.0% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 50 | 2 | 4.0% | 92 | 36 | 39.1% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 120 | 24 | 20.0% | 22 | 14 | 63.6% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 97 | 16 | 16.5% | 45 | 22 | 48.9% | yes | yes |
| both together | unseen, act requests only | 83 | 8 | 9.6% | 59 | 30 | 50.8% | yes | yes |

(unseen, act requests only: 142 requests, 38 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 183 | 10 | 5.5% | 118 | 44 | 37.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 232 | 18 | 7.8% | 69 | 36 | 52.2% | yes | yes |
| router lead and embedding first | all, act requests only | 175 | 7 | 4.0% | 126 | 47 | 37.3% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 139 | 3 | 2.2% | 162 | 51 | 31.5% | yes | yes |
| router lead (condition 1) | all, act requests only | 269 | 35 | 13.0% | 32 | 19 | 59.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 222 | 24 | 10.8% | 79 | 30 | 38.0% | yes | yes |
| both together | all, act requests only | 198 | 11 | 5.6% | 103 | 43 | 41.7% | yes | yes |

(all, act requests only: 301 requests, 54 wrong answers)

