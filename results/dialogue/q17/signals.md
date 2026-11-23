## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 203 | 93 | 45.8% | 185 | 150 | 81.1% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 269 | 138 | 51.3% | 119 | 105 | 88.2% | no | no |
| router lead and embedding first | dev | 190 | 81 | 42.6% | 198 | 162 | 81.8% | no | no |
| router lead, code reading and embedding first | dev | 143 | 55 | 38.5% | 245 | 188 | 76.7% | no | no |
| router lead (condition 1) | dev | 278 | 137 | 49.3% | 110 | 106 | 96.4% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 301 | 181 | 60.1% | 87 | 62 | 71.3% | no | no |
| both together | dev | 207 | 91 | 44.0% | 181 | 152 | 84.0% | no | no |

(dev: 388 requests, 243 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 70 | 10 | 14.3% | 102 | 64 | 62.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 97 | 20 | 20.6% | 75 | 54 | 72.0% | yes | yes |
| router lead and embedding first | unseen | 57 | 6 | 10.5% | 115 | 68 | 59.1% | yes | yes |
| router lead, code reading and embedding first | unseen | 47 | 4 | 8.5% | 125 | 70 | 56.0% | yes | yes |
| router lead (condition 1) | unseen | 121 | 37 | 30.6% | 51 | 37 | 72.5% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 133 | 55 | 41.4% | 39 | 19 | 48.7% | no | no |
| both together | unseen | 90 | 25 | 27.8% | 82 | 49 | 59.8% | yes | yes |

(unseen: 172 requests, 74 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 273 | 103 | 37.7% | 287 | 214 | 74.6% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 366 | 158 | 43.2% | 194 | 159 | 82.0% | no | no |
| router lead and embedding first | all | 247 | 87 | 35.2% | 313 | 230 | 73.5% | yes | yes |
| router lead, code reading and embedding first | all | 190 | 59 | 31.1% | 370 | 258 | 69.7% | yes | yes |
| router lead (condition 1) | all | 399 | 174 | 43.6% | 161 | 143 | 88.8% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all | 434 | 236 | 54.4% | 126 | 81 | 64.3% | no | no |
| both together | all | 297 | 116 | 39.1% | 263 | 201 | 76.4% | no | no |

(all: 560 requests, 317 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 111 | 1 | 0.9% | 48 | 13 | 27.1% | yes | no |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 135 | 4 | 3.0% | 24 | 10 | 41.7% | yes | no |
| router lead and embedding first | dev, act requests only | 109 | 0 | 0.0% | 50 | 14 | 28.0% | yes | no |
| router lead, code reading and embedding first | dev, act requests only | 88 | 0 | 0.0% | 71 | 14 | 19.7% | yes | no |
| router lead (condition 1) | dev, act requests only | 149 | 8 | 5.4% | 10 | 6 | 60.0% | yes | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 127 | 7 | 5.5% | 32 | 7 | 21.9% | yes | no |
| both together | dev, act requests only | 117 | 1 | 0.9% | 42 | 13 | 31.0% | yes | no |

(dev, act requests only: 159 requests, 14 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 66 | 6 | 9.1% | 76 | 38 | 50.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 87 | 10 | 11.5% | 55 | 34 | 61.8% | yes | yes |
| router lead and embedding first | unseen, act requests only | 54 | 3 | 5.6% | 88 | 41 | 46.6% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 45 | 2 | 4.4% | 97 | 42 | 43.3% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 110 | 26 | 23.6% | 32 | 18 | 56.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 106 | 28 | 26.4% | 36 | 16 | 44.4% | no | no |
| both together | unseen, act requests only | 80 | 15 | 18.8% | 62 | 29 | 46.8% | yes | yes |

(unseen, act requests only: 142 requests, 44 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 177 | 7 | 4.0% | 124 | 51 | 41.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 222 | 14 | 6.3% | 79 | 44 | 55.7% | yes | yes |
| router lead and embedding first | all, act requests only | 163 | 3 | 1.8% | 138 | 55 | 39.9% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 133 | 2 | 1.5% | 168 | 56 | 33.3% | yes | yes |
| router lead (condition 1) | all, act requests only | 259 | 34 | 13.1% | 42 | 24 | 57.1% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 233 | 35 | 15.0% | 68 | 23 | 33.8% | yes | yes |
| both together | all, act requests only | 197 | 16 | 8.1% | 104 | 42 | 40.4% | yes | yes |

(all, act requests only: 301 requests, 58 wrong answers)

