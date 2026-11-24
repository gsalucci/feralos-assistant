## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 208 | 97 | 46.6% | 180 | 149 | 82.8% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 274 | 144 | 52.6% | 114 | 102 | 89.5% | no | no |
| router lead and embedding first | dev | 191 | 81 | 42.4% | 197 | 165 | 83.8% | no | no |
| router lead, code reading and embedding first | dev | 142 | 54 | 38.0% | 246 | 192 | 78.0% | yes | yes |
| router lead (condition 1) | dev | 277 | 139 | 50.2% | 111 | 107 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 289 | 173 | 59.9% | 99 | 73 | 73.7% | no | no |
| both together | dev | 200 | 88 | 44.0% | 188 | 158 | 84.0% | no | no |

(dev: 388 requests, 246 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 70 | 12 | 17.1% | 102 | 63 | 61.8% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 98 | 21 | 21.4% | 74 | 54 | 73.0% | yes | yes |
| router lead and embedding first | unseen | 60 | 8 | 13.3% | 112 | 67 | 59.8% | yes | yes |
| router lead, code reading and embedding first | unseen | 45 | 3 | 6.7% | 127 | 72 | 56.7% | yes | yes |
| router lead (condition 1) | unseen | 121 | 36 | 29.8% | 51 | 39 | 76.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 122 | 46 | 37.7% | 50 | 29 | 58.0% | no | no |
| both together | unseen | 80 | 15 | 18.8% | 92 | 60 | 65.2% | yes | yes |

(unseen: 172 requests, 75 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 278 | 109 | 39.2% | 282 | 212 | 75.2% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 372 | 165 | 44.4% | 188 | 156 | 83.0% | no | no |
| router lead and embedding first | all | 251 | 89 | 35.5% | 309 | 232 | 75.1% | yes | yes |
| router lead, code reading and embedding first | all | 187 | 57 | 30.5% | 373 | 264 | 70.8% | yes | yes |
| router lead (condition 1) | all | 398 | 175 | 44.0% | 162 | 146 | 90.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 411 | 219 | 53.3% | 149 | 102 | 68.5% | no | no |
| both together | all | 280 | 103 | 36.8% | 280 | 218 | 77.9% | yes | yes |

(all: 560 requests, 321 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 113 | 2 | 1.8% | 46 | 15 | 32.6% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 136 | 6 | 4.4% | 23 | 11 | 47.8% | yes | no |
| router lead and embedding first | dev, act requests only | 111 | 1 | 0.9% | 48 | 16 | 33.3% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 89 | 1 | 1.1% | 70 | 16 | 22.9% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 11 | 7.4% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 125 | 9 | 7.2% | 34 | 8 | 23.5% | yes | no |
| both together | dev, act requests only | 115 | 3 | 2.6% | 44 | 14 | 31.8% | yes | no |

(dev, act requests only: 159 requests, 17 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 66 | 8 | 12.1% | 76 | 37 | 48.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 88 | 11 | 12.5% | 54 | 34 | 63.0% | yes | yes |
| router lead and embedding first | unseen, act requests only | 57 | 5 | 8.8% | 85 | 40 | 47.1% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 43 | 1 | 2.3% | 99 | 44 | 44.4% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 25 | 22.7% | 32 | 20 | 62.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 98 | 22 | 22.4% | 44 | 23 | 52.3% | yes | yes |
| both together | unseen, act requests only | 72 | 7 | 9.7% | 70 | 38 | 54.3% | yes | yes |

(unseen, act requests only: 142 requests, 45 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 179 | 10 | 5.6% | 122 | 52 | 42.6% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 224 | 17 | 7.6% | 77 | 45 | 58.4% | yes | yes |
| router lead and embedding first | all, act requests only | 168 | 6 | 3.6% | 133 | 56 | 42.1% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 132 | 2 | 1.5% | 169 | 60 | 35.5% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 36 | 13.9% | 42 | 26 | 61.9% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 223 | 31 | 13.9% | 78 | 31 | 39.7% | yes | yes |
| both together | all, act requests only | 187 | 10 | 5.3% | 114 | 52 | 45.6% | yes | yes |

(all, act requests only: 301 requests, 62 wrong answers)

