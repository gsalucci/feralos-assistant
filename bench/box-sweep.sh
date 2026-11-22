#!/usr/bin/env bash
# Run bench/box-accuracy.sh for several models, one box each, on several build servers, and pull the results.
#   bench/box-sweep.sh <on|off> <cases file> <out dir under results/raw> <model file name>...
# Environment STRATEGY (default two_step; routed) and STEP2_PROMPT (a prompt file of the worktree) are
# handed to bench/box-accuracy.sh; the box and the run file then carry the variant instead of on|off.
# Model files are read from models/ (git-ignored); when one is missing there it is copied from
# $MODEL_SRC (default: the shared models folder of the main checkout, next to the worktrees folder).
# A box is named $POD_PREFIX-<model>-<setting> (default prefix fa-sweep).
# Environment: HOSTS (default "xps9700 medion", in order of preference), MAX_PER_HOST (default 3: the
# most runs of this prefix at once on one server), HOST_CAPS ("medion=2 xps9700=3": a cap per host), TIMEOUT (seconds per request, default 900).
# A server whose load1 is above twice its processors gets no new run.
# At the cap the script waits for a run to end (no sleeping), then starts the next. A box is
# stopped and its model copy removed when its run ends. Exit non-zero when any run failed; the
# failed ones are listed on standard error.
set -uo pipefail
[ $# -ge 4 ] || { echo "usage: $0 <on|off> <cases file> <out dir> <model file>..." >&2; exit 2; }
setting=$1 cases=$2 out=$3
shift 3
cd "$(dirname "$0")/.."
hosts=${HOSTS:-xps9700 medion} cap=${MAX_PER_HOST:-3} caps=${HOST_CAPS:-} timeout=${TIMEOUT:-900} prefix=${POD_PREFIX:-fa-sweep} strategy=${STRATEGY:-two_step} step2=${STEP2_PROMPT:-}
variant=$setting
[ "$strategy" = two_step ] || variant=$strategy
[ -n "$step2" ] && variant=$variant-$(basename "$(dirname "$step2")")
src=${MODEL_SRC:-$(git rev-parse --path-format=absolute --git-common-dir)/../models}
mkdir -p "$out" models
failed="$out/.failed.$$"
: >"$failed"

# Runs of this prefix per host, from the servers themselves: "<host> <count>" lines.
live() { box runs --pod "$prefix-*" 2>/dev/null | awk -F'\t' '{ n[$1]++ } END { for (h in n) print h, n[h] }'; }
# A host below the cap that did not refuse this start, the least loaded first (ties: HOSTS order); empty when none.
free_host() { # $skip: hosts that refused this start for room
  local counts best="" h n c load cpus
  counts=$(live)
  for h in $hosts; do
    case " $skip " in *" $h "*) continue ;; esac
    n=$(awk -v h="$h" '$1 == h { print $2 }' <<<"$counts")
    n=${n:-0}
    c=$(tr " " "\n" <<<"$caps" | sed -n "s/^$h=//p"); c=${c:-$cap}
    # A server whose one-minute load is above twice its processors gets no new run.
    read -r load cpus < <(box hosts 2>/dev/null | awk -v h="$h" '$1 == h { for (i = 1; i <= NF; i++) { if ($i ~ /^load1=/) l = substr($i, 7); if ($i ~ /^cpus=/) p = substr($i, 6) } print l, p }')
    [ -n "${load:-}" ] && [ "${load%.*}" -gt $(( 2 * ${cpus:-1} )) ] && [ -z "${force:-}" ] && continue
    [ "$n" -lt "$c" ] && { [ -z "$best" ] || [ "$n" -lt "$bestn" ]; } && best=$h bestn=$n
  done
  echo "$best"
}

# Wait until one run ends; runs of an earlier call get a follower here first.
wait_one() {
  if [ -z "$(jobs -p)" ]; then
    box runs --pod "$prefix-*" 2>/dev/null | while IFS=$'\t' read -r h b id _; do echo "$h $b $id"; done > "$out/.live.$$"
    while read -r h b id; do box log "$id" --follow --host "$h" --pod "$b" >/dev/null 2>&1 & done < "$out/.live.$$"
  fi
  wait -n
}

for f in "$@"; do
  copied=""
  # Only a copy made here is removed when the run ends; a model file the owner put there stays.
  [ -f "models/$f" ] || { cp --reflink=auto "$src/$f" "models/$f" || { echo "cannot get models/$f" >&2; exit 2; }; copied=1; }
  pod="$prefix-$(basename "$f" .gguf | tr -c 'A-Za-z0-9\n' - | tr 'A-Z' 'a-z')-$variant"
  skip=""
  while :; do
    host=$(free_host)
    if [ -z "$host" ]; then skip=""
      # Nothing of ours going and every server too loaded: start on the least loaded one anyway.
      if [ -z "$(jobs -p)" ] && [ -z "$(live)" ]; then force=1; host=$(free_host); force=""; [ -n "$host" ] || { wait_one; continue; }; else wait_one; continue; fi
    fi
    # A refusal for room (exit 75) on a host below the cap means its memory is full: try the next host;
    # when all refused or are full, wait for a run to end. With none of our own runs going, ask with --wait.
    wflag=""
    [ -z "$(jobs -p)" ] && wflag=--wait
    launch=$(box --host "$host" --detach $wflag --pod "$pod" --image-file bench/Containerfile.box --include "models/$f" --include vendor/ursine -- \
    bench/box-accuracy.sh "models/$f" "$cases" "$setting" "$out" "$timeout" "$strategy" "$step2" 2>"$out/launch-$pod.log"); rc=$?
    [ "$rc" = 75 ] && [ -z "$wflag" ] && { skip="$skip $host"; continue; }
    break
  done
  id=$(sed -n 's/^run \(.*\)$/\1/p' <<<"$launch" | head -n1)
  if [ -z "$id" ]; then echo "launch failed for $f on $host, see $out/launch-$pod.log" >&2; echo "$f" >>"$failed"; continue; fi
  echo "$(date +%T) started $f on $host as run $id"
  (
    box log "$id" --follow --host "$host" --pod "$pod" >"$out/$pod.log" 2>&1 || echo "$f exit $?" >>"$failed"
    box pull "$out" --host "$host" --pod "$pod" >/dev/null 2>&1 || { echo "$f pull failed" >>"$failed"; }
    box stop --host "$host" --pod "$pod" >/dev/null 2>&1 || true
    if [ -n "$copied" ]; then rm -f "models/$f"; fi
  ) &
done
wait
rc=0
[ -s "$failed" ] && { echo "failed runs:" >&2; cat "$failed" >&2; rc=1; }
rm -f "$failed" "$out/.live.$$"
exit $rc
