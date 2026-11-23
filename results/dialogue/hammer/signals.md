## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 204 | 96 | 47.1% | 184 | 148 | 80.4% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 272 | 145 | 53.3% | 116 | 99 | 85.3% | no | no |
| router lead and embedding first | dev | 189 | 81 | 42.9% | 199 | 163 | 81.9% | no | no |
| router lead, code reading and embedding first | dev | 141 | 55 | 39.0% | 247 | 189 | 76.5% | no | no |
| router lead (condition 1) | dev | 278 | 138 | 49.6% | 110 | 106 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 305 | 188 | 61.6% | 83 | 56 | 67.5% | no | no |
| both together | dev | 211 | 98 | 46.4% | 177 | 146 | 82.5% | no | no |

(dev: 388 requests, 244 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 66 | 8 | 12.1% | 106 | 62 | 58.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 91 | 17 | 18.7% | 81 | 53 | 65.4% | yes | yes |
| router lead and embedding first | unseen | 55 | 4 | 7.3% | 117 | 66 | 56.4% | yes | yes |
| router lead, code reading and embedding first | unseen | 43 | 1 | 2.3% | 129 | 69 | 53.5% | yes | yes |
| router lead (condition 1) | unseen | 121 | 32 | 26.4% | 51 | 38 | 74.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 128 | 50 | 39.1% | 44 | 20 | 45.5% | no | no |
| both together | unseen | 84 | 17 | 20.2% | 88 | 53 | 60.2% | yes | yes |

(unseen: 172 requests, 70 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 270 | 104 | 38.5% | 290 | 210 | 72.4% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 363 | 162 | 44.6% | 197 | 152 | 77.2% | no | no |
| router lead and embedding first | all | 244 | 85 | 34.8% | 316 | 229 | 72.5% | yes | yes |
| router lead, code reading and embedding first | all | 184 | 56 | 30.4% | 376 | 258 | 68.6% | yes | yes |
| router lead (condition 1) | all | 399 | 170 | 42.6% | 161 | 144 | 89.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 433 | 238 | 55.0% | 127 | 76 | 59.8% | no | no |
| both together | all | 295 | 115 | 39.0% | 265 | 199 | 75.1% | no | no |

(all: 560 requests, 314 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 110 | 2 | 1.8% | 49 | 13 | 26.5% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 132 | 5 | 3.8% | 27 | 10 | 37.0% | yes | no |
| router lead and embedding first | dev, act requests only | 109 | 1 | 0.9% | 50 | 14 | 28.0% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 87 | 1 | 1.1% | 72 | 14 | 19.4% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 9 | 6.0% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 10 | 7.9% | 32 | 5 | 15.6% | no | no |
| both together | dev, act requests only | 117 | 4 | 3.4% | 42 | 11 | 26.2% | yes | no |

(dev, act requests only: 159 requests, 15 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 63 | 5 | 7.9% | 79 | 35 | 44.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 83 | 9 | 10.8% | 59 | 31 | 52.5% | yes | yes |
| router lead and embedding first | unseen, act requests only | 53 | 2 | 3.8% | 89 | 38 | 42.7% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 42 | 0 | 0.0% | 100 | 40 | 40.0% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 21 | 19.1% | 32 | 19 | 59.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 101 | 23 | 22.8% | 41 | 17 | 41.5% | no | no |
| both together | unseen, act requests only | 75 | 8 | 10.7% | 67 | 32 | 47.8% | yes | yes |

(unseen, act requests only: 142 requests, 40 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 173 | 7 | 4.0% | 128 | 48 | 37.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 215 | 14 | 6.5% | 86 | 41 | 47.7% | yes | yes |
| router lead and embedding first | all, act requests only | 162 | 3 | 1.9% | 139 | 52 | 37.4% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 129 | 1 | 0.8% | 172 | 54 | 31.4% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 30 | 11.6% | 42 | 25 | 59.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 228 | 33 | 14.5% | 73 | 22 | 30.1% | yes | yes |
| both together | all, act requests only | 192 | 12 | 6.2% | 109 | 43 | 39.4% | yes | yes |

(all, act requests only: 301 requests, 55 wrong answers)

