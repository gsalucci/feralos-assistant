#!/bin/sh
# The command the runner calls instead of ursinectl. CTL_AS_USER + CTL_AS_USER_MODULES (comma list) make the
# calls of those modules carry --as-user <user>, unless the runner already put one there.
mod=""; has=0; prev=""
for a in "$@"; do
  case "$a" in
    --json|--yes) ;;
    --as-user) has=1 ;;
    *) [ "$prev" = --as-user ] || { mod=$a; break; } ;;
  esac
  prev=$a
done
if [ -n "${CTL_AS_USER:-}" ] && [ $has = 0 ]; then
  case ",${CTL_AS_USER_MODULES:-}," in *",$mod,"*) set -- --as-user "$CTL_AS_USER" "$@" ;; esac
fi
exec /usr/local/bin/ursinectl-0.48.0 "$@"
