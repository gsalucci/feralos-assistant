
### embedding ranking, documents: sentence

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 35% / 50% / 69% | 46% / 71% / 73% | 35% / 62% / 79% |
| threshold | plain | 47 | 49% / 74% / 81% | 70% / 94% / 100% | 49% / 89% / 98% |
| threshold | roundabout | 47 | 26% / 40% / 47% | 28% / 47% / 70% | 26% / 53% / 60% |
| threshold | all | 142 | 37% / 55% / 65% | 48% / 70% / 81% | 37% / 68% / 79% |
| heldout | terse | 94 | 31% / 59% / 70% | 54% / 82% / 85% | 31% / 73% / 83% |
| heldout | plain | 95 | 53% / 66% / 76% | 61% / 78% / 88% | 53% / 80% / 88% |
| heldout | roundabout | 95 | 18% / 28% / 35% | 33% / 57% / 69% | 18% / 49% / 61% |
| heldout | all | 284 | 34% / 51% / 60% | 49% / 72% / 81% | 34% / 68% / 77% |

### embedding ranking, documents: sentence and description

| half | register | requests | keyword 1 / 3 / 5 | embedding 1 / 3 / 5 | union 1 / 3 / 5 |
|---|---|---|---|---|---|
| threshold | terse | 48 | 35% / 50% / 69% | 52% / 73% / 85% | 35% / 69% / 83% |
| threshold | plain | 47 | 49% / 74% / 81% | 72% / 87% / 96% | 49% / 91% / 94% |
| threshold | roundabout | 47 | 26% / 40% / 47% | 36% / 60% / 77% | 26% / 53% / 62% |
| threshold | all | 142 | 37% / 55% / 65% | 54% / 73% / 86% | 37% / 71% / 80% |
| heldout | terse | 94 | 31% / 59% / 70% | 60% / 82% / 88% | 31% / 81% / 85% |
| heldout | plain | 95 | 53% / 66% / 76% | 63% / 80% / 89% | 53% / 81% / 89% |
| heldout | roundabout | 95 | 18% / 28% / 35% | 44% / 63% / 79% | 18% / 57% / 68% |
| heldout | all | 284 | 34% / 51% / 60% | 56% / 75% / 86% | 34% / 73% / 81% |
