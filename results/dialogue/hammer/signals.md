## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 207 | 96 | 46.4% | 181 | 148 | 81.8% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 275 | 145 | 52.7% | 113 | 99 | 87.6% | no | no |
| router lead and embedding first | dev | 191 | 81 | 42.4% | 197 | 163 | 82.7% | no | no |
| router lead, code reading and embedding first | dev | 142 | 55 | 38.7% | 246 | 189 | 76.8% | no | no |
| router lead (condition 1) | dev | 278 | 138 | 49.6% | 110 | 106 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 305 | 188 | 61.6% | 83 | 56 | 67.5% | no | no |
| both together | dev | 211 | 98 | 46.4% | 177 | 146 | 82.5% | no | no |

(dev: 388 requests, 244 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 67 | 8 | 11.9% | 105 | 62 | 59.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 94 | 17 | 18.1% | 78 | 53 | 67.9% | yes | yes |
| router lead and embedding first | unseen | 56 | 4 | 7.1% | 116 | 66 | 56.9% | yes | yes |
| router lead, code reading and embedding first | unseen | 44 | 1 | 2.3% | 128 | 69 | 53.9% | yes | yes |
| router lead (condition 1) | unseen | 121 | 32 | 26.4% | 51 | 38 | 74.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 128 | 50 | 39.1% | 44 | 20 | 45.5% | no | no |
| both together | unseen | 84 | 17 | 20.2% | 88 | 53 | 60.2% | yes | yes |

(unseen: 172 requests, 70 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 274 | 104 | 38.0% | 286 | 210 | 73.4% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 369 | 162 | 43.9% | 191 | 152 | 79.6% | no | no |
| router lead and embedding first | all | 247 | 85 | 34.4% | 313 | 229 | 73.2% | yes | yes |
| router lead, code reading and embedding first | all | 186 | 56 | 30.1% | 374 | 258 | 69.0% | yes | yes |
| router lead (condition 1) | all | 399 | 170 | 42.6% | 161 | 144 | 89.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 433 | 238 | 55.0% | 127 | 76 | 59.8% | no | no |
| both together | all | 295 | 115 | 39.0% | 265 | 199 | 75.1% | no | no |

(all: 560 requests, 314 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 2 | 1.8% | 46 | 13 | 28.3% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 5 | 3.7% | 24 | 10 | 41.7% | yes | no |
| router lead and embedding first | dev, act requests only | 111 | 1 | 0.9% | 48 | 14 | 29.2% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 88 | 1 | 1.1% | 71 | 14 | 19.7% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 9 | 6.0% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 10 | 7.9% | 32 | 5 | 15.6% | no | no |
| both together | dev, act requests only | 117 | 4 | 3.4% | 42 | 11 | 26.2% | yes | no |

(dev, act requests only: 159 requests, 15 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 64 | 5 | 7.8% | 78 | 35 | 44.9% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 86 | 9 | 10.5% | 56 | 31 | 55.4% | yes | yes |
| router lead and embedding first | unseen, act requests only | 54 | 2 | 3.7% | 88 | 38 | 43.2% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 43 | 0 | 0.0% | 99 | 40 | 40.4% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 21 | 19.1% | 32 | 19 | 59.4% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 101 | 23 | 22.8% | 41 | 17 | 41.5% | no | no |
| both together | unseen, act requests only | 75 | 8 | 10.7% | 67 | 32 | 47.8% | yes | yes |

(unseen, act requests only: 142 requests, 40 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 177 | 7 | 4.0% | 124 | 48 | 38.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 221 | 14 | 6.3% | 80 | 41 | 51.2% | yes | yes |
| router lead and embedding first | all, act requests only | 165 | 3 | 1.8% | 136 | 52 | 38.2% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 131 | 1 | 0.8% | 170 | 54 | 31.8% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 30 | 11.6% | 42 | 25 | 59.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 228 | 33 | 14.5% | 73 | 22 | 30.1% | yes | yes |
| both together | all, act requests only | 192 | 12 | 6.2% | 109 | 43 | 39.4% | yes | yes |

(all, act requests only: 301 requests, 55 wrong answers)

