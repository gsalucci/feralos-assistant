#!/usr/bin/env bash
# training/run.sh contacts the network in one step only, the download of the base weights, and
# makes it once: every other container starts with no network and the offline switches set.
# No container, no network and no build here: docker, cargo and evalrun are stand-ins.
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
mkdir -p "$d/repo/training" "$d/repo/target/release" "$d/bin" "$d/work"
cp "$here/run.sh" "$here/train.py" "$d/repo/training/"
printf '#!/bin/sh\necho "0 lines"\n' >"$d/repo/target/release/evalrun"
printf '#!/bin/sh\nexit 0\n' >"$d/bin/cargo"
# the stand-in for docker: the image exists, and every run is written down, one line each
printf '#!/bin/sh\n[ "$1" = run ] && echo "$*" >>"%s/runs"\nexit 0\n' "$d" >"$d/bin/docker"
chmod +x "$d/repo/target/release/evalrun" "$d/bin/cargo" "$d/bin/docker"
fail() { echo "FAIL: $*"; cat "$d/runs" 2>/dev/null; exit 1; }
run() { PATH="$d/bin:$PATH" WORK="$d/work" bash "$d/repo/training/run.sh" dry >/dev/null 2>&1 || fail "run.sh dry ended badly"; }

run
[ "$(wc -l <"$d/runs")" = 2 ] || fail "the first run starts the download and the training, nothing else"
sed -n 1p "$d/runs" | grep -q -- '-e FETCH=1' || fail "the first container is the download"
sed -n 1p "$d/runs" | grep -q -- '--network none' && fail "the download needs the network"
for want in '--network none' '-e HF_HUB_OFFLINE=1' '-e TRANSFORMERS_OFFLINE=1' '-e DRY=1'; do
  sed -n 2p "$d/runs" | grep -q -- "$want" || fail "the training container lacks $want"
done
sed -n 2p "$d/runs" | grep -q 'FETCH' && fail "the training container must not download"

# the weights are on disk now: a second run has no step with a network at all
rm "$d/runs"
run
[ "$(wc -l <"$d/runs")" = 1 ] || fail "the second run downloads nothing"
grep -q -- '--network none' "$d/runs" || fail "the second run has a container with a network"

# the trainer refuses to start outside the offline switches, and downloads only when told to
grep -q 'assert os.environ.get("HF_HUB_OFFLINE") == "1"' "$here/train.py" || fail "train.py does not check the offline switch"
echo ok
