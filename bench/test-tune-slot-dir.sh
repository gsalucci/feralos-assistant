#!/usr/bin/env bash
# bench/tune.sh refuses a --slot-dir whose saved states belong to another model, before any server starts.
set -uo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin" "$tmp/slots"
printf '#!/bin/sh\necho "docker called" >>"%s/docker.log"; exit 1\n' "$tmp" >"$tmp/bin/docker"
chmod +x "$tmp/bin/docker"
touch "$tmp/evalrun"; chmod +x "$tmp/evalrun"
model=$(ls models/*.gguf 2>/dev/null | head -n1)
[ -n "$model" ] || { echo "skip: no model file in models/"; exit 0; }
: >"$tmp/slots/step1-abc.bin"
echo "other-model.gguf 1" >"$tmp/slots/.model"
out=$(PATH="$tmp/bin:$PATH" EVALRUN="$tmp/evalrun" bash bench/tune.sh t "$(basename "$model")" data/cases/dev.jsonl "$tmp/out" --slot-dir "$tmp/slots" 2>&1)
rc=$?
[ "$rc" != 0 ] && grep -q "another model" <<<"$out" || { echo "FAIL: reused states of another model: $out"; exit 1; }
[ ! -e "$tmp/docker.log" ] || { echo "FAIL: a server was started first"; exit 1; }
echo ok
