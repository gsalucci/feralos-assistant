#!/bin/sh
# Inside the guest: run-module.sh <label> <module[,module...]> [asuser]   records go to /root/validate/records-<label>.jsonl
# asuser: also pass --as-user skea999 for niri, theming, crontab, packages_nix
set -u
V=/root/validate; label=$1; mods=$2; mode=${3:-root}
cd $V
[ "$mode" = asuser ] && { export CTL_AS_USER=skea999 CTL_AS_USER_MODULES=niri,theming,crontab,packages_nix; }
to=300; case "$mods" in packages_*) to=${PKG_TIMEOUT:-90} ;; esac
evalrun validate run --plan $V/plan.jsonl --ctl $V/ctl.sh --prepare $V/fixture.sh --only "$mods" --timeout $to --hardware bluetooth:*,network:* --out $V/records-$label.jsonl
