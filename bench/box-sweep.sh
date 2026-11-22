#!/usr/bin/env bash
# Run bench/box-accuracy.sh for several models at once, one box each, and pull the results.
#   bench/box-sweep.sh <on|off> <cases file> <out dir under results/raw> <model file name>...
# Model files are read from models/ (git-ignored; copy them there first). A box is named
# fa-sweep-<model>-<setting>. Exit non-zero when any run failed; the failed ones are listed.
set -uo pipefail
[ $# -ge 4 ] || { echo "usage: $0 <on|off> <cases file> <out dir> <model file>..." >&2; exit 2; }
setting=$1 cases=$2 out=$3
shift 3
cd "$(dirname "$0")/.."
mkdir -p "$out"
pods=()
for f in "$@"; do
  [ -f "models/$f" ] || { echo "models/$f is missing" >&2; exit 2; }
  pod="fa-sweep-$(basename "$f" .gguf | tr -c 'A-Za-z0-9\n' - | tr 'A-Z' 'a-z')-$setting"
  pods+=("$pod")
  (
    box --detach --wait --pod "$pod" --image-file bench/Containerfile.box --include "models/$f" --include vendor/ursine -- \
      bench/box-accuracy.sh "models/$f" "$cases" "$setting" "$out" >"$out/launch-$pod.log" 2>&1 ||
      echo "launch failed for $f, see $out.launch-$pod.log" >&2
  ) &
done
wait
rc=0
box runs --follow --tail 5 $(printf -- "--pod %s " "${pods[@]}") || rc=1
for pod in "${pods[@]}"; do
  box pull "$out" --pod "$pod" >/dev/null || echo "pull failed for $pod" >&2
done
for pod in "${pods[@]}"; do box stop --pod "$pod" >/dev/null 2>&1 || true; done
exit $rc
