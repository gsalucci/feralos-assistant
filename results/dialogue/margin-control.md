## Margin control

requests the router sends to one module whose gold action is in it: 425; wrong half 191, right half 234

| margin | group | rejected right: computed | replay | accepted wrong: computed | replay | equal |
|---|---|---|---|---|---|---|
| shipped (1) | all | 10 | 10 | 97 | 97 | yes |
| shipped (1) | reads | 2 | 2 | 33 | 33 | yes |
| shipped (1) | changes | 8 | 8 | 64 | 64 | yes |
| 0 | all | 31 | 31 | 26 | 26 | yes |
| 0 | reads | 11 | 11 | 10 | 10 | yes |
| 0 | changes | 20 | 20 | 16 | 16 | yes |
| wide | all | 0 | 0 | 191 | 191 | yes |
| wide | reads | 0 | 0 | 70 | 70 | yes |
| wide | changes | 0 | 0 | 121 | 121 | yes |

right half turn totals: shipped 392, margin 0 413, wide 382. Shipped minus wide = 10, shipped rejected-right count 10.
margin 0 turn total minus wide = 31 (rejected-right of margin 0: 31); the contract wants margin 0 to cost more turns than the shipped margin: yes.
usable: wrong half is 47.0% of the read requests and 43.8% of the change requests (the check fails at 1% or less): ok
the shipped margin differs from margin 0 (rejected-right counts 10 and 31): yes
wide margin, careless person: 191 wrong single candidates of 425 requests (44.9%), the wrong half's share: fails the 1% threshold: yes

all replay counts equal the computed counts: yes
shipped minus wide turns equals the rejected-right count: yes
