## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 197 | 91 | 46.2% | 191 | 152 | 79.6% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 262 | 136 | 51.9% | 126 | 107 | 84.9% | no | no |
| router lead and embedding first | dev | 184 | 79 | 42.9% | 204 | 164 | 80.4% | no | no |
| router lead, code reading and embedding first | dev | 138 | 53 | 38.4% | 250 | 190 | 76.0% | no | no |
| router lead (condition 1) | dev | 278 | 137 | 49.3% | 110 | 106 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 301 | 181 | 60.1% | 87 | 62 | 71.3% | no | no |
| both together | dev | 207 | 91 | 44.0% | 181 | 152 | 84.0% | no | no |

(dev: 388 requests, 243 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 67 | 10 | 14.9% | 105 | 64 | 61.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 92 | 18 | 19.6% | 80 | 56 | 70.0% | yes | yes |
| router lead and embedding first | unseen | 54 | 6 | 11.1% | 118 | 68 | 57.6% | yes | yes |
| router lead, code reading and embedding first | unseen | 44 | 4 | 9.1% | 128 | 70 | 54.7% | yes | yes |
| router lead (condition 1) | unseen | 121 | 37 | 30.6% | 51 | 37 | 72.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 133 | 55 | 41.4% | 39 | 19 | 48.7% | no | no |
| both together | unseen | 90 | 25 | 27.8% | 82 | 49 | 59.8% | yes | yes |

(unseen: 172 requests, 74 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 264 | 101 | 38.3% | 296 | 216 | 73.0% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 354 | 154 | 43.5% | 206 | 163 | 79.1% | no | no |
| router lead and embedding first | all | 238 | 85 | 35.7% | 322 | 232 | 72.0% | yes | yes |
| router lead, code reading and embedding first | all | 182 | 57 | 31.3% | 378 | 260 | 68.8% | yes | yes |
| router lead (condition 1) | all | 399 | 174 | 43.6% | 161 | 143 | 88.8% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 434 | 236 | 54.4% | 126 | 81 | 64.3% | no | no |
| both together | all | 297 | 116 | 39.1% | 263 | 201 | 76.4% | no | no |

(all: 560 requests, 317 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 107 | 1 | 0.9% | 52 | 13 | 25.0% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 130 | 4 | 3.1% | 29 | 10 | 34.5% | yes | no |
| router lead and embedding first | dev, act requests only | 105 | 0 | 0.0% | 54 | 14 | 25.9% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 85 | 0 | 0.0% | 74 | 14 | 18.9% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 8 | 5.4% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 7 | 5.5% | 32 | 7 | 21.9% | yes | no |
| both together | dev, act requests only | 117 | 1 | 0.9% | 42 | 13 | 31.0% | yes | no |

(dev, act requests only: 159 requests, 14 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 63 | 6 | 9.5% | 79 | 38 | 48.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 83 | 9 | 10.8% | 59 | 35 | 59.3% | yes | yes |
| router lead and embedding first | unseen, act requests only | 51 | 3 | 5.9% | 91 | 41 | 45.1% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 42 | 2 | 4.8% | 100 | 42 | 42.0% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 26 | 23.6% | 32 | 18 | 56.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 106 | 28 | 26.4% | 36 | 16 | 44.4% | no | no |
| both together | unseen, act requests only | 80 | 15 | 18.8% | 62 | 29 | 46.8% | yes | yes |

(unseen, act requests only: 142 requests, 44 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 170 | 7 | 4.1% | 131 | 51 | 38.9% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 213 | 13 | 6.1% | 88 | 45 | 51.1% | yes | yes |
| router lead and embedding first | all, act requests only | 156 | 3 | 1.9% | 145 | 55 | 37.9% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 127 | 2 | 1.6% | 174 | 56 | 32.2% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 34 | 13.1% | 42 | 24 | 57.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 233 | 35 | 15.0% | 68 | 23 | 33.8% | yes | yes |
| both together | all, act requests only | 197 | 16 | 8.1% | 104 | 42 | 40.4% | yes | yes |

(all, act requests only: 301 requests, 58 wrong answers)

