
### embedding ranking, documents: sentence

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 40% / 54% / 75% | 46% / 69% / 73% | 40% / 67% / 81% |
| threshold | plain | 48 | 52% / 77% / 83% | 71% / 94% / 100% | 52% / 90% / 98% |
| threshold | roundabout | 47 | 30% / 45% / 51% | 28% / 47% / 70% | 30% / 57% / 62% |
| threshold | all | 143 | 41% / 59% / 70% | 48% / 70% / 81% | 41% / 71% / 80% |
| heldout | terse | 94 | 31% / 59% / 72% | 54% / 83% / 86% | 31% / 76% / 84% |
| heldout | plain | 97 | 56% / 67% / 76% | 62% / 77% / 89% | 56% / 80% / 88% |
| heldout | roundabout | 95 | 19% / 29% / 39% | 32% / 56% / 68% | 19% / 48% / 61% |
| heldout | all | 286 | 35% / 52% / 63% | 49% / 72% / 81% | 35% / 68% / 78% |

### embedding ranking, documents: sentence and description

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 40% / 54% / 75% | 52% / 73% / 85% | 40% / 73% / 88% |
| threshold | plain | 48 | 52% / 77% / 83% | 73% / 85% / 96% | 52% / 92% / 94% |
| threshold | roundabout | 47 | 30% / 45% / 51% | 36% / 60% / 74% | 30% / 55% / 66% |
| threshold | all | 143 | 41% / 59% / 70% | 54% / 73% / 85% | 41% / 73% / 83% |
| heldout | terse | 94 | 31% / 59% / 72% | 60% / 83% / 88% | 31% / 82% / 86% |
| heldout | plain | 97 | 56% / 67% / 76% | 64% / 80% / 90% | 56% / 80% / 90% |
| heldout | roundabout | 95 | 19% / 29% / 39% | 43% / 63% / 77% | 19% / 58% / 67% |
| heldout | all | 286 | 35% / 52% / 63% | 56% / 76% / 85% | 35% / 73% / 81% |
