## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 199 | 91 | 45.7% | 189 | 152 | 80.4% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 265 | 137 | 51.7% | 123 | 106 | 86.2% | no | no |
| router lead and embedding first | dev | 186 | 79 | 42.5% | 202 | 164 | 81.2% | no | no |
| router lead, code reading and embedding first | dev | 139 | 53 | 38.1% | 249 | 190 | 76.3% | yes | yes |
| router lead (condition 1) | dev | 277 | 136 | 49.1% | 111 | 107 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 301 | 181 | 60.1% | 87 | 62 | 71.3% | no | no |
| both together | dev | 206 | 90 | 43.7% | 182 | 153 | 84.1% | no | no |

(dev: 388 requests, 243 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 67 | 10 | 14.9% | 105 | 64 | 61.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 94 | 19 | 20.2% | 78 | 55 | 70.5% | yes | yes |
| router lead and embedding first | unseen | 54 | 6 | 11.1% | 118 | 68 | 57.6% | yes | yes |
| router lead, code reading and embedding first | unseen | 44 | 4 | 9.1% | 128 | 70 | 54.7% | yes | yes |
| router lead (condition 1) | unseen | 121 | 37 | 30.6% | 51 | 37 | 72.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 133 | 55 | 41.4% | 39 | 19 | 48.7% | no | no |
| both together | unseen | 90 | 25 | 27.8% | 82 | 49 | 59.8% | yes | yes |

(unseen: 172 requests, 74 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 266 | 101 | 38.0% | 294 | 216 | 73.5% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 359 | 156 | 43.5% | 201 | 161 | 80.1% | no | no |
| router lead and embedding first | all | 240 | 85 | 35.4% | 320 | 232 | 72.5% | yes | yes |
| router lead, code reading and embedding first | all | 183 | 57 | 31.1% | 377 | 260 | 69.0% | yes | yes |
| router lead (condition 1) | all | 398 | 173 | 43.5% | 162 | 144 | 88.9% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 434 | 236 | 54.4% | 126 | 81 | 64.3% | no | no |
| both together | all | 296 | 115 | 38.9% | 264 | 202 | 76.5% | no | no |

(all: 560 requests, 317 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 109 | 1 | 0.9% | 50 | 13 | 26.0% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 132 | 4 | 3.0% | 27 | 10 | 37.0% | yes | no |
| router lead and embedding first | dev, act requests only | 107 | 0 | 0.0% | 52 | 14 | 26.9% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 86 | 0 | 0.0% | 73 | 14 | 19.2% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 8 | 5.4% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 7 | 5.5% | 32 | 7 | 21.9% | yes | no |
| both together | dev, act requests only | 117 | 1 | 0.9% | 42 | 13 | 31.0% | yes | no |

(dev, act requests only: 159 requests, 14 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 63 | 6 | 9.5% | 79 | 38 | 48.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 85 | 10 | 11.8% | 57 | 34 | 59.6% | yes | yes |
| router lead and embedding first | unseen, act requests only | 51 | 3 | 5.9% | 91 | 41 | 45.1% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 42 | 2 | 4.8% | 100 | 42 | 42.0% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 26 | 23.6% | 32 | 18 | 56.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 106 | 28 | 26.4% | 36 | 16 | 44.4% | no | no |
| both together | unseen, act requests only | 80 | 15 | 18.8% | 62 | 29 | 46.8% | yes | yes |

(unseen, act requests only: 142 requests, 44 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 172 | 7 | 4.1% | 129 | 51 | 39.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 217 | 14 | 6.5% | 84 | 44 | 52.4% | yes | yes |
| router lead and embedding first | all, act requests only | 158 | 3 | 1.9% | 143 | 55 | 38.5% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 128 | 2 | 1.6% | 173 | 56 | 32.4% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 34 | 13.1% | 42 | 24 | 57.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 233 | 35 | 15.0% | 68 | 23 | 33.8% | yes | yes |
| both together | all, act requests only | 197 | 16 | 8.1% | 104 | 42 | 40.4% | yes | yes |

(all, act requests only: 301 requests, 58 wrong answers)

