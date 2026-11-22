#!/usr/bin/env bash
# Test of bench/box-sweep.sh against a stand-in `box`: never more than MAX_PER_HOST runs per
# host, both hosts used, every model started, results pulled and boxes stopped.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp" models/t-*.gguf' EXIT
mkdir -p "$tmp/bin" "$tmp/state/runs" "$tmp/src"
export STATE="$tmp/state"
: >"$STATE/launched"
cat >"$tmp/bin/box" <<'STUB'
#!/usr/bin/env bash
# Stand-in: a run is a file runs/<host>.<id>; it ends when the test removes the file.
host="" pod="" cmd=""
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
  case "${args[i]}" in
    --host) host=${args[i + 1]} ;;
    --pod) pod=${args[i + 1]} ;;
    runs | log | pull | stop) [ -z "$cmd" ] && cmd=${args[i]} ;;
    --detach) [ -z "$cmd" ] && cmd=detach ;;
    --wait) waits=1 ;;
  esac
done
case "$cmd" in
  runs) for r in "$STATE"/runs/*; do [ -e "$r" ] && { b=$(basename "$r"); printf "%s\tbox\t%s\n" "${b%%.*}" "${b#*.}"; }; done; exit 0 ;;
  detach)
    # h1 has memory for two busy boxes only: a start without --wait beyond that is refused.
    [ "$host" = h1 ] && [ -z "${waits:-}" ] && [ "$(ls "$STATE/runs" | grep -c "^h1\.")" -ge 2 ] && exit 75
    id=$RANDOM$RANDOM
    touch "$STATE/runs/$host.$id"
    echo "$host" >>"$STATE/launched"
    echo "run $id"
    n=$(ls "$STATE/runs" | grep -c "^$host\.")
    echo "$n" >>"$STATE/count.$host"
    ;;
  log) id=${args[1]}; until [ ! -e "$STATE/runs/$host.$id" ]; do :; done ;;
  pull) echo "$host" >>"$STATE/pulled" ;;
  stop) echo "$host" >>"$STATE/stopped" ;;
esac
STUB
chmod +x "$tmp/bin/box"
files=()
for i in 1 2 3 4 5 6 7 8 9 10; do : >"$tmp/src/t-$i.gguf"; files+=("t-$i.gguf"); done
# Test controller: ends the oldest run whenever both hosts are full, and all runs once everything started.
(
  while :; do
    live=$(ls "$STATE/runs" 2>/dev/null | wc -l)
    launched=$(wc -l <"$STATE/launched" 2>/dev/null || echo 0)
    if [ "$launched" -ge 10 ] && [ -f "$STATE/launch-done" ]; then rm -f "$STATE"/runs/*; break; fi
    [ "$live" -ge 5 ] && rm -f "$(ls -t "$STATE"/runs/* | tail -n1)"
  done
) &
ctl=$!
PATH="$tmp/bin:$PATH" MODEL_SRC="$tmp/src" MAX_PER_HOST=3 HOSTS="h1 h2" POD_PREFIX=t \
  bash bench/box-sweep.sh on data/cases/dev.jsonl "$tmp/out" "${files[@]}" &
sweep=$!
until ! kill -0 "$sweep" 2>/dev/null; do
  [ "$(wc -l <"$STATE/launched" 2>/dev/null || echo 0)" -ge 10 ] && touch "$STATE/launch-done"
done
wait "$sweep"; rc=$?
wait "$ctl" 2>/dev/null || true
[ "$rc" = 0 ] || { echo "FAIL: sweep exit $rc"; exit 1; }
[ "$(wc -l <"$STATE/launched")" = 10 ] || { echo "FAIL: not all models started"; exit 1; }
for h in h1 h2; do
  max=$(sort -n "$STATE/count.$h" | tail -n1)
  [ "$max" -le "$([ "$h" = h1 ] && echo 2 || echo 3)" ] || { echo "FAIL: $h had $max runs at once"; exit 1; }
  [ -s "$STATE/count.$h" ] || { echo "FAIL: $h never used"; exit 1; }
done
[ "$(wc -l <"$STATE/pulled")" = 10 ] && [ "$(wc -l <"$STATE/stopped")" = 10 ] || { echo "FAIL: pull or stop count"; exit 1; }
# A model file that was already in models/ is not ours to delete when its run ends.
printf precious >models/t-keep.gguf
: >"$tmp/src/t-keep.gguf"
rm -f "$STATE"/runs/*
PATH="$tmp/bin:$PATH" MODEL_SRC="$tmp/src" HOSTS="h2" POD_PREFIX=t bash bench/box-sweep.sh on data/cases/dev.jsonl "$tmp/out2" t-keep.gguf >/dev/null 2>&1 &
keep=$!
until ! kill -0 "$keep" 2>/dev/null; do rm -f "$STATE"/runs/*; done
wait "$keep" || true
[ "$(cat models/t-keep.gguf 2>/dev/null)" = precious ] || { echo "FAIL: the sweep deleted a model file it did not copy"; exit 1; }
echo "ok"
