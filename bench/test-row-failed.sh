#!/usr/bin/env bash
# bench/row.sh counts a failed step-two request, not only a failed step one, in failed_requests.
set -uo pipefail
cd "$(dirname "$0")/.."
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
base=$d/b
printf '{"h":1}\n{"id":"a","step1":{"answer":"{}"},"step2":{"answer":""}}\n{"id":"b","step1":{"answer":""},"step2":null}\n{"id":"c","step1":{"answer":"{}"},"step2":null}\n' >"$base-memory.jsonl"
eval "$(grep -m1 '^  failed=\$(tail' bench/row.sh)"
[ "$failed" = 2 ] || { echo "FAIL: failed=$failed, want 2"; exit 1; }
echo ok
