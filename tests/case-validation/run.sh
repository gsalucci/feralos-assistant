#!/bin/sh
# Inside the machine box: plan and run the probes. Usage: run.sh <records-file> [--only module,...]
set -eu
cd /job/src
out=$1; shift
mkdir -p /job/src/results/case-validation
NEAR=""; [ -f results/case-validation/nearmiss.json ] && NEAR="--near results/case-validation/nearmiss.json"
evalrun validate plan --tools data/tools.json $NEAR --out /job/plan.jsonl data/cases/dev.jsonl data/cases/test.jsonl
evalrun validate run --plan /job/plan.jsonl --ctl /usr/local/bin/ursinectl --prepare tests/case-validation/fixture.sh \
  --device-map tests/case-validation/device-map.json --out "$out" "$@"
