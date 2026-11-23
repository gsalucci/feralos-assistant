## Margin control

requests the router sends to one module whose gold action is in it: 416; wrong half 187, right half 229

| margin | group | rejected right: computed | replay | accepted wrong: computed | replay | equal |
|---|---|---|---|---|---|---|
| shipped (1) | all | 5 | 5 | 105 | 105 | yes |
| shipped (1) | reads | 2 | 2 | 63 | 63 | yes |
| shipped (1) | changes | 3 | 3 | 42 | 42 | yes |
| 0 | all | 33 | 33 | 41 | 41 | yes |
| 0 | reads | 15 | 15 | 26 | 26 | yes |
| 0 | changes | 18 | 18 | 15 | 15 | yes |
| wide | all | 0 | 0 | 187 | 187 | yes |
| wide | reads | 0 | 0 | 109 | 109 | yes |
| wide | changes | 0 | 0 | 78 | 78 | yes |

right half turn totals: shipped 495, margin 0 522, wide 490. Shipped minus wide = 5, shipped rejected-right count 5.
margin 0 turn total minus wide = 32 (rejected-right of margin 0: 33); the contract wants margin 0 to cost more turns than the shipped margin: yes.
usable: wrong half is 71.2% of the read requests and 29.7% of the change requests (the check fails at 1% or less): ok
the shipped margin differs from margin 0 (rejected-right counts 5 and 33): yes
wide margin, careless person: 187 wrong single candidates of 416 requests (45.0%), the wrong half's share: fails the 1% threshold: yes

all replay counts equal the computed counts: yes
shipped minus wide turns equals the rejected-right count: yes
