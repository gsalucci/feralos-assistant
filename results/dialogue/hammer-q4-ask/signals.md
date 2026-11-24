## Signal report

A signal is admitted when the share of wrong answers among the requests it calls certain is at most half the share among the others, and the files hold at least 20 wrong answers in all.

| signal | files | certain: n | certain: wrong | share | others: n | others: wrong | share | at most half | admitted |
|---|---|---|---|---|---|---|---|---|---|
| embedding: the model's action is the embedding ranking's first | dev | 184 | 78 | 42.4% | 204 | 174 | 85.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev | 235 | 111 | 47.2% | 153 | 141 | 92.2% | no | no |
| router lead and embedding first | dev | 172 | 67 | 39.0% | 216 | 185 | 85.6% | yes | yes |
| router lead, code reading and embedding first | dev | 130 | 48 | 36.9% | 258 | 204 | 79.1% | yes | yes |
| router lead (condition 1) | dev | 283 | 152 | 53.7% | 105 | 100 | 95.2% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | dev | 252 | 143 | 56.7% | 136 | 109 | 80.1% | no | no |
| both together | dev | 176 | 72 | 40.9% | 212 | 180 | 84.9% | yes | yes |

(dev: 388 requests, 252 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen | 63 | 5 | 7.9% | 109 | 71 | 65.1% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen | 91 | 14 | 15.4% | 81 | 62 | 76.5% | yes | yes |
| router lead and embedding first | unseen | 59 | 4 | 6.8% | 113 | 72 | 63.7% | yes | yes |
| router lead, code reading and embedding first | unseen | 48 | 2 | 4.2% | 124 | 74 | 59.7% | yes | yes |
| router lead (condition 1) | unseen | 134 | 44 | 32.8% | 38 | 32 | 84.2% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen | 109 | 33 | 30.3% | 63 | 43 | 68.3% | yes | yes |
| both together | unseen | 85 | 14 | 16.5% | 87 | 62 | 71.3% | yes | yes |

(unseen: 172 requests, 76 wrong answers)

| embedding: the model's action is the embedding ranking's first | all | 247 | 83 | 33.6% | 313 | 245 | 78.3% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all | 326 | 125 | 38.3% | 234 | 203 | 86.8% | yes | yes |
| router lead and embedding first | all | 231 | 71 | 30.7% | 329 | 257 | 78.1% | yes | yes |
| router lead, code reading and embedding first | all | 178 | 50 | 28.1% | 382 | 278 | 72.8% | yes | yes |
| router lead (condition 1) | all | 417 | 196 | 47.0% | 143 | 132 | 92.3% | no | no |
| code reading: not in a similar pair, within the margin (condition 4) | all | 361 | 176 | 48.8% | 199 | 152 | 76.4% | no | no |
| both together | all | 261 | 86 | 33.0% | 299 | 242 | 80.9% | yes | yes |

(all: 560 requests, 328 wrong answers)

| embedding: the model's action is the embedding ranking's first | dev, act requests only | 109 | 3 | 2.8% | 50 | 20 | 40.0% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | dev, act requests only | 129 | 5 | 3.9% | 30 | 18 | 60.0% | yes | yes |
| router lead and embedding first | dev, act requests only | 107 | 2 | 1.9% | 52 | 21 | 40.4% | yes | yes |
| router lead, code reading and embedding first | dev, act requests only | 84 | 2 | 2.4% | 75 | 21 | 28.0% | yes | yes |
| router lead (condition 1) | dev, act requests only | 149 | 18 | 12.1% | 10 | 5 | 50.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | dev, act requests only | 118 | 9 | 7.6% | 41 | 14 | 34.1% | yes | yes |
| both together | dev, act requests only | 108 | 4 | 3.7% | 51 | 19 | 37.3% | yes | yes |

(dev, act requests only: 159 requests, 23 wrong answers)

| embedding: the model's action is the embedding ranking's first | unseen, act requests only | 61 | 3 | 4.9% | 82 | 44 | 53.7% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | unseen, act requests only | 85 | 8 | 9.4% | 58 | 39 | 67.2% | yes | yes |
| router lead and embedding first | unseen, act requests only | 58 | 3 | 5.2% | 85 | 44 | 51.8% | yes | yes |
| router lead, code reading and embedding first | unseen, act requests only | 48 | 2 | 4.2% | 95 | 45 | 47.4% | yes | yes |
| router lead (condition 1) | unseen, act requests only | 123 | 33 | 26.8% | 20 | 14 | 70.0% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | unseen, act requests only | 90 | 14 | 15.6% | 53 | 33 | 62.3% | yes | yes |
| both together | unseen, act requests only | 80 | 9 | 11.2% | 63 | 38 | 60.3% | yes | yes |

(unseen, act requests only: 143 requests, 47 wrong answers)

| embedding: the model's action is the embedding ranking's first | all, act requests only | 170 | 6 | 3.5% | 132 | 64 | 48.5% | yes | yes |
| embedding: the model's action is in the embedding ranking's first three | all, act requests only | 214 | 13 | 6.1% | 88 | 57 | 64.8% | yes | yes |
| router lead and embedding first | all, act requests only | 165 | 5 | 3.0% | 137 | 65 | 47.4% | yes | yes |
| router lead, code reading and embedding first | all, act requests only | 132 | 4 | 3.0% | 170 | 66 | 38.8% | yes | yes |
| router lead (condition 1) | all, act requests only | 272 | 51 | 18.8% | 30 | 19 | 63.3% | yes | yes |
| code reading: not in a similar pair, within the margin (condition 4) | all, act requests only | 208 | 23 | 11.1% | 94 | 47 | 50.0% | yes | yes |
| both together | all, act requests only | 188 | 13 | 6.9% | 114 | 57 | 50.0% | yes | yes |

(all, act requests only: 302 requests, 70 wrong answers)

