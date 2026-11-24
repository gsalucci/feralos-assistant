#!/usr/bin/env bash
# Rename the action keys of training frame files (data/training/round*.json, phrases.json) from
# older wire names to ursine's current ones (`search` becomes `search_nix`), through the alias
# table toolgen writes from ursine's own aliases (data/action-aliases.json).
#
#   bench/rename-training-actions.sh data/training/round4-*.json
#
# Only the keys of the top-level "actions" object change; wordings, arguments and the layout of the
# file stay byte for byte. Running it twice changes nothing. A file whose keys did not all come out
# as the table says is reported and the script fails.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
aliases="$root/data/action-aliases.json"
[ $# -gt 0 ] || { echo "usage: $0 <training frame file>..." >&2; exit 2; }

# The keys of "actions" are the lines indented like the first line after the one that opens it.
rename='
NR == FNR { new[$1] = $2; next }
!inside && /^ *"actions": \{$/ { inside = 1; first = 1; print; next }
inside && first { match($0, /^ */); indent = RLENGTH; first = 0 }
inside {
  match($0, /^ */)
  if (RLENGTH < indent) inside = 0
  else if (RLENGTH == indent && match($0, /^ *"[a-z_]+": /)) {
    key = $0; sub(/^ *"/, "", key); sub(/": .*/, "", key)
    if (key in new) sub("\"" key "\": ", "\"" new[key] "\": ")
  }
}
{ print }'
status=0
for f in "$@"; do
  want=$(jq -c --slurpfile al "$aliases" '.actions | keys | map($al[0][.] // .) | sort' "$f")
  awk "$rename" <(jq -r 'to_entries[] | "\(.key) \(.value)"' "$aliases") "$f" > "$f.renamed"
  mv "$f.renamed" "$f"
  have=$(jq -c '.actions | keys | sort' "$f")
  if [ "$want" = "$have" ]; then
    echo "ok $f"
  else
    echo "NOT RENAMED $f: its action keys are not one per line under 'actions'; rename them by hand" >&2
    status=1
  fi
done
exit $status
