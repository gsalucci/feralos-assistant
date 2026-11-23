
### router, threshold half

ranking only (no threshold), right module in the first 1 / 3 / 5, by register:

| register | requests | first | first three | first five |
|---|---|---|---|---|
| terse | 48 | 42/48 (87.5%) | 43/48 (89.6%) | 44/48 (91.7%) |
| plain | 47 | 42/47 (89.4%) | 46/47 (97.9%) | 46/47 (97.9%) |
| roundabout | 47 | 32/47 (68.1%) | 43/47 (91.5%) | 45/47 (95.7%) |
| all | 142 | 116/142 (81.7%) | 132/142 (93.0%) | 135/142 (95.1%) |

after the threshold and the ask-which-module rule, by register (right module / other module / declined / asked), and the requests no action serves (declined / kept):

| threshold | terse | plain | roundabout | no action serves: declined |
|---|---|---|---|---|
| 0 | 42/6/0/0 of 48 | 42/2/0/3 of 47 | 32/15/0/0 of 47 | 0 of 30 |
| 1 | 42/5/1/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 8 of 30 |
| 1.5 | 42/5/1/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 8 of 30 |
| 2 | 42/5/1/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 8 of 30 |
| 2.5 | 40/4/4/0 of 48 | 42/1/1/3 of 47 | 32/15/0/0 of 47 | 9 of 30 |
| 3 | 39/4/5/0 of 48 | 42/1/1/3 of 47 | 31/15/1/0 of 47 | 10 of 30 |
| 3.5 | 37/3/8/0 of 48 | 42/1/1/3 of 47 | 31/14/2/0 of 47 | 15 of 30 |
| 4 | 33/2/13/0 of 48 | 41/1/2/3 of 47 | 30/14/3/0 of 47 | 17 of 30 |
| 4.5 | 30/1/17/0 of 48 | 39/1/4/3 of 47 | 28/11/8/0 of 47 | 19 of 30 |
| 5 | 30/0/18/0 of 48 | 37/0/7/3 of 47 | 27/8/12/0 of 47 | 20 of 30 |

### router, heldout half

ranking only (no threshold), right module in the first 1 / 3 / 5, by register:

| register | requests | first | first three | first five |
|---|---|---|---|---|
| terse | 94 | 81/94 (86.2%) | 87/94 (92.6%) | 87/94 (92.6%) |
| plain | 95 | 82/95 (86.3%) | 89/95 (93.7%) | 92/95 (96.8%) |
| roundabout | 95 | 52/95 (54.7%) | 65/95 (68.4%) | 69/95 (72.6%) |
| all | 284 | 215/284 (75.7%) | 241/284 (84.9%) | 248/284 (87.3%) |

after the threshold and the ask-which-module rule, by register (right module / other module / declined / asked), and the requests no action serves (declined / kept):

| threshold | terse | plain | roundabout | no action serves: declined |
|---|---|---|---|---|
| 0 | 81/13/0/0 of 94 | 81/11/0/3 of 95 | 52/42/0/1 of 95 | 0 of 30 |
| 1 | 81/8/5/0 of 94 | 81/11/0/3 of 95 | 52/42/0/1 of 95 | 6 of 30 |
| 1.5 | 81/8/5/0 of 94 | 81/11/0/3 of 95 | 52/42/0/1 of 95 | 6 of 30 |
| 2 | 81/7/6/0 of 94 | 81/11/0/3 of 95 | 52/39/3/1 of 95 | 8 of 30 |
| 2.5 | 80/6/8/0 of 94 | 81/11/0/3 of 95 | 52/39/3/1 of 95 | 8 of 30 |
| 3 | 80/5/9/0 of 94 | 81/11/0/3 of 95 | 52/39/3/1 of 95 | 10 of 30 |
| 3.5 | 77/4/13/0 of 94 | 79/11/2/3 of 95 | 51/37/6/1 of 95 | 13 of 30 |
| 4 | 68/4/22/0 of 94 | 79/11/2/3 of 95 | 47/34/13/1 of 95 | 15 of 30 |
| 4.5 | 59/3/32/0 of 94 | 75/8/9/3 of 95 | 46/22/26/1 of 95 | 17 of 30 |
| 5 | 56/3/35/0 of 94 | 74/6/12/3 of 95 | 44/16/34/1 of 95 | 21 of 30 |
