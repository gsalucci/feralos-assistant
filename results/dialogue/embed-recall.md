
### embedding ranking, documents: sentence

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 40% / 54% / 77% | 46% / 71% / 73% | 40% / 67% / 81% |
| threshold | plain | 47 | 51% / 77% / 83% | 70% / 94% / 100% | 51% / 89% / 98% |
| threshold | roundabout | 47 | 30% / 45% / 51% | 28% / 47% / 70% | 30% / 57% / 64% |
| threshold | all | 142 | 40% / 58% / 70% | 48% / 70% / 81% | 40% / 71% / 81% |
| heldout | terse | 94 | 31% / 59% / 72% | 54% / 82% / 85% | 31% / 74% / 84% |
| heldout | plain | 95 | 55% / 66% / 76% | 61% / 78% / 88% | 55% / 80% / 87% |
| heldout | roundabout | 95 | 20% / 31% / 39% | 33% / 57% / 69% | 20% / 51% / 62% |
| heldout | all | 284 | 35% / 52% / 62% | 49% / 72% / 81% | 35% / 68% / 78% |

### embedding ranking, documents: sentence and description

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 40% / 54% / 77% | 52% / 73% / 85% | 40% / 73% / 88% |
| threshold | plain | 47 | 51% / 77% / 83% | 72% / 87% / 96% | 51% / 91% / 94% |
| threshold | roundabout | 47 | 30% / 45% / 51% | 36% / 60% / 77% | 30% / 55% / 66% |
| threshold | all | 142 | 40% / 58% / 70% | 54% / 73% / 86% | 40% / 73% / 82% |
| heldout | terse | 94 | 31% / 59% / 72% | 60% / 82% / 88% | 31% / 82% / 86% |
| heldout | plain | 95 | 55% / 66% / 76% | 63% / 80% / 89% | 55% / 80% / 87% |
| heldout | roundabout | 95 | 20% / 31% / 39% | 44% / 63% / 79% | 20% / 58% / 68% |
| heldout | all | 284 | 35% / 52% / 62% | 56% / 75% / 86% | 35% / 73% / 81% |
