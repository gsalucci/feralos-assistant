## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 180 | 78 | 43.3% | 208 | 178 | 85.6% | no | no |
| embedding: the model's action is in the embedding ranking's first three | dev | 225 | 106 | 47.1% | 163 | 150 | 92.0% | no | no |
| router lead and embedding first | dev | 170 | 69 | 40.6% | 218 | 187 | 85.8% | yes | yes |
| router lead, code reading and embedding first | dev | 131 | 49 | 37.4% | 257 | 207 | 80.5% | yes | yes |
| router lead (condition 1) | dev | 283 | 156 | 55.1% | 105 | 100 | 95.2% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 243 | 134 | 55.1% | 145 | 122 | 84.1% | no | no |
| both together | dev | 176 | 72 | 40.9% | 212 | 184 | 86.8% | yes | yes |

(dev: 388 requests, 256 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 69 | 8 | 11.6% | 103 | 67 | 65.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 97 | 17 | 17.5% | 75 | 58 | 77.3% | yes | yes |
| router lead and embedding first | unseen | 63 | 6 | 9.5% | 109 | 69 | 63.3% | yes | yes |
| router lead, code reading and embedding first | unseen | 50 | 3 | 6.0% | 122 | 72 | 59.0% | yes | yes |
| router lead (condition 1) | unseen | 134 | 43 | 32.1% | 38 | 32 | 84.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 107 | 30 | 28.0% | 65 | 45 | 69.2% | yes | yes |
| both together | unseen | 86 | 15 | 17.4% | 86 | 60 | 69.8% | yes | yes |

(unseen: 172 requests, 75 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 249 | 86 | 34.5% | 311 | 245 | 78.8% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 322 | 123 | 38.2% | 238 | 208 | 87.4% | yes | yes |
| router lead and embedding first | all | 233 | 75 | 32.2% | 327 | 256 | 78.3% | yes | yes |
| router lead, code reading and embedding first | all | 181 | 52 | 28.7% | 379 | 279 | 73.6% | yes | yes |
| router lead (condition 1) | all | 417 | 199 | 47.7% | 143 | 132 | 92.3% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | all | 350 | 164 | 46.9% | 210 | 167 | 79.5% | no | no |
| both together | all | 262 | 87 | 33.2% | 298 | 244 | 81.9% | yes | yes |

(all: 560 requests, 331 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 106 | 4 | 3.8% | 53 | 23 | 43.4% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 124 | 5 | 4.0% | 35 | 22 | 62.9% | yes | yes |
| router lead and embedding first | dev, act requests only | 104 | 3 | 2.9% | 55 | 24 | 43.6% | yes | yes |
| router lead, code reading and embedding first | dev, act requests only | 84 | 2 | 2.4% | 75 | 25 | 33.3% | yes | yes |
| router lead (condition 1) | dev, act requests only | 149 | 22 | 14.8% | 10 | 5 | 50.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 116 | 7 | 6.0% | 43 | 20 | 46.5% | yes | yes |
| both together | dev, act requests only | 108 | 4 | 3.7% | 51 | 23 | 45.1% | yes | yes |

(dev, act requests only: 159 requests, 27 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 66 | 5 | 7.6% | 77 | 41 | 53.2% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 89 | 9 | 10.1% | 54 | 37 | 68.5% | yes | yes |
| router lead and embedding first | unseen, act requests only | 62 | 5 | 8.1% | 81 | 41 | 50.6% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 49 | 2 | 4.1% | 94 | 44 | 46.8% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 123 | 32 | 26.0% | 20 | 14 | 70.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 90 | 13 | 14.4% | 53 | 33 | 62.3% | yes | yes |
| both together | unseen, act requests only | 80 | 9 | 11.2% | 63 | 37 | 58.7% | yes | yes |

(unseen, act requests only: 143 requests, 46 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 172 | 9 | 5.2% | 130 | 64 | 49.2% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 213 | 14 | 6.6% | 89 | 59 | 66.3% | yes | yes |
| router lead and embedding first | all, act requests only | 166 | 8 | 4.8% | 136 | 65 | 47.8% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 133 | 4 | 3.0% | 169 | 69 | 40.8% | yes | yes |
| router lead (condition 1) | all, act requests only | 272 | 54 | 19.9% | 30 | 19 | 63.3% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 206 | 20 | 9.7% | 96 | 53 | 55.2% | yes | yes |
| both together | all, act requests only | 188 | 13 | 6.9% | 114 | 60 | 52.6% | yes | yes |

(all, act requests only: 302 requests, 73 wrong answers)

