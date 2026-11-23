## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 207 | 96 | 46.4% | 181 | 148 | 81.8% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 276 | 146 | 52.9% | 112 | 98 | 87.5% | no | no |
| router lead and embedding first | dev | 191 | 81 | 42.4% | 197 | 163 | 82.7% | no | no |
| router lead, code reading and embedding first | dev | 142 | 55 | 38.7% | 246 | 189 | 76.8% | no | no |
| router lead (condition 1) | dev | 277 | 137 | 49.5% | 111 | 107 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 304 | 187 | 61.5% | 84 | 57 | 67.9% | no | no |
| both together | dev | 210 | 97 | 46.2% | 178 | 147 | 82.6% | no | no |

(dev: 388 requests, 244 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 66 | 8 | 12.1% | 106 | 62 | 58.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 94 | 17 | 18.1% | 78 | 53 | 67.9% | yes | yes |
| router lead and embedding first | unseen | 55 | 4 | 7.3% | 117 | 66 | 56.4% | yes | yes |
| router lead, code reading and embedding first | unseen | 43 | 1 | 2.3% | 129 | 69 | 53.5% | yes | yes |
| router lead (condition 1) | unseen | 121 | 32 | 26.4% | 51 | 38 | 74.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 128 | 50 | 39.1% | 44 | 20 | 45.5% | no | no |
| both together | unseen | 84 | 17 | 20.2% | 88 | 53 | 60.2% | yes | yes |

(unseen: 172 requests, 70 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 273 | 104 | 38.1% | 287 | 210 | 73.2% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 370 | 163 | 44.1% | 190 | 151 | 79.5% | no | no |
| router lead and embedding first | all | 246 | 85 | 34.6% | 314 | 229 | 72.9% | yes | yes |
| router lead, code reading and embedding first | all | 185 | 56 | 30.3% | 375 | 258 | 68.8% | yes | yes |
| router lead (condition 1) | all | 398 | 169 | 42.5% | 162 | 145 | 89.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 432 | 237 | 54.9% | 128 | 77 | 60.2% | no | no |
| both together | all | 294 | 114 | 38.8% | 266 | 200 | 75.2% | no | no |

(all: 560 requests, 314 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 2 | 1.8% | 46 | 13 | 28.3% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 5 | 3.7% | 24 | 10 | 41.7% | yes | no |
| router lead and embedding first | dev, act requests only | 111 | 1 | 0.9% | 48 | 14 | 29.2% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 88 | 1 | 1.1% | 71 | 14 | 19.7% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 9 | 6.0% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 10 | 7.9% | 32 | 5 | 15.6% | no | no |
| both together | dev, act requests only | 117 | 4 | 3.4% | 42 | 11 | 26.2% | yes | no |

(dev, act requests only: 159 requests, 15 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 63 | 5 | 7.9% | 79 | 35 | 44.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 86 | 9 | 10.5% | 56 | 31 | 55.4% | yes | yes |
| router lead and embedding first | unseen, act requests only | 53 | 2 | 3.8% | 89 | 38 | 42.7% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 42 | 0 | 0.0% | 100 | 40 | 40.0% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 21 | 19.1% | 32 | 19 | 59.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 101 | 23 | 22.8% | 41 | 17 | 41.5% | no | no |
| both together | unseen, act requests only | 75 | 8 | 10.7% | 67 | 32 | 47.8% | yes | yes |

(unseen, act requests only: 142 requests, 40 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 176 | 7 | 4.0% | 125 | 48 | 38.4% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 221 | 14 | 6.3% | 80 | 41 | 51.2% | yes | yes |
| router lead and embedding first | all, act requests only | 164 | 3 | 1.8% | 137 | 52 | 38.0% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 130 | 1 | 0.8% | 171 | 54 | 31.6% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 30 | 11.6% | 42 | 25 | 59.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 228 | 33 | 14.5% | 73 | 22 | 30.1% | yes | yes |
| both together | all, act requests only | 192 | 12 | 6.2% | 109 | 43 | 39.4% | yes | yes |

(all, act requests only: 301 requests, 55 wrong answers)

