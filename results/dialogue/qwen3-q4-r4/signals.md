## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 202 | 97 | 48.0% | 186 | 155 | 83.3% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 262 | 137 | 52.3% | 126 | 115 | 91.3% | no | no |
| router lead and embedding first | dev | 191 | 87 | 45.5% | 197 | 165 | 83.8% | no | no |
| router lead, code reading and embedding first | dev | 145 | 60 | 41.4% | 243 | 192 | 79.0% | no | no |
| router lead (condition 1) | dev | 283 | 152 | 53.7% | 105 | 100 | 95.2% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 289 | 175 | 60.6% | 99 | 77 | 77.8% | no | no |
| both together | dev | 204 | 95 | 46.6% | 184 | 157 | 85.3% | no | no |

(dev: 388 requests, 252 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 75 | 11 | 14.7% | 97 | 59 | 60.8% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 103 | 21 | 20.4% | 69 | 49 | 71.0% | yes | yes |
| router lead and embedding first | unseen | 65 | 8 | 12.3% | 107 | 62 | 57.9% | yes | yes |
| router lead, code reading and embedding first | unseen | 54 | 5 | 9.3% | 118 | 65 | 55.1% | yes | yes |
| router lead (condition 1) | unseen | 134 | 40 | 29.9% | 38 | 30 | 78.9% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 121 | 41 | 33.9% | 51 | 29 | 56.9% | no | no |
| both together | unseen | 94 | 20 | 21.3% | 78 | 50 | 64.1% | yes | yes |

(unseen: 172 requests, 70 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 277 | 108 | 39.0% | 283 | 214 | 75.6% | no | no |
| embedding: the model's action is in the embedding ranking's first three | all | 365 | 158 | 43.3% | 195 | 164 | 84.1% | no | no |
| router lead and embedding first | all | 256 | 95 | 37.1% | 304 | 227 | 74.7% | yes | yes |
| router lead, code reading and embedding first | all | 199 | 65 | 32.7% | 361 | 257 | 71.2% | yes | yes |
| router lead (condition 1) | all | 417 | 192 | 46.0% | 143 | 130 | 90.9% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | all | 410 | 216 | 52.7% | 150 | 106 | 70.7% | no | no |
| both together | all | 298 | 115 | 38.6% | 262 | 207 | 79.0% | yes | yes |

(all: 560 requests, 322 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 109 | 4 | 3.7% | 50 | 19 | 38.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 134 | 9 | 6.7% | 25 | 14 | 56.0% | yes | yes |
| router lead and embedding first | dev, act requests only | 107 | 3 | 2.8% | 52 | 20 | 38.5% | yes | yes |
| router lead, code reading and embedding first | dev, act requests only | 86 | 1 | 1.2% | 73 | 22 | 30.1% | yes | yes |
| router lead (condition 1) | dev, act requests only | 149 | 18 | 12.1% | 10 | 5 | 50.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 125 | 11 | 8.8% | 34 | 12 | 35.3% | yes | yes |
| both together | dev, act requests only | 115 | 6 | 5.2% | 44 | 17 | 38.6% | yes | yes |

(dev, act requests only: 159 requests, 23 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 73 | 9 | 12.3% | 70 | 32 | 45.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 96 | 14 | 14.6% | 47 | 27 | 57.4% | yes | yes |
| router lead and embedding first | unseen, act requests only | 64 | 7 | 10.9% | 79 | 34 | 43.0% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 53 | 4 | 7.5% | 90 | 37 | 41.1% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 123 | 29 | 23.6% | 20 | 12 | 60.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 98 | 18 | 18.4% | 45 | 23 | 51.1% | yes | yes |
| both together | unseen, act requests only | 86 | 12 | 14.0% | 57 | 29 | 50.9% | yes | yes |

(unseen, act requests only: 143 requests, 41 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 182 | 13 | 7.1% | 120 | 51 | 42.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 230 | 23 | 10.0% | 72 | 41 | 56.9% | yes | yes |
| router lead and embedding first | all, act requests only | 171 | 10 | 5.8% | 131 | 54 | 41.2% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 139 | 5 | 3.6% | 163 | 59 | 36.2% | yes | yes |
| router lead (condition 1) | all, act requests only | 272 | 47 | 17.3% | 30 | 17 | 56.7% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 223 | 29 | 13.0% | 79 | 35 | 44.3% | yes | yes |
| both together | all, act requests only | 201 | 18 | 9.0% | 101 | 46 | 45.5% | yes | yes |

(all, act requests only: 302 requests, 64 wrong answers)

