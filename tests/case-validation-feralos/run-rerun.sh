#!/bin/sh
# Inside the guest: re-run the probes of /root/validate/plan2.jsonl (records2.jsonl); fixture as in run-all.sh
V=/root/validate; cd $V; : > progress2.log
for m in packages_flatpak packages_nix; do
  evalrun validate run --plan $V/plan2.jsonl --ctl $V/ctl.sh --prepare $V/fixture.sh --only $m --timeout 120 --out $V/records2.jsonl >/dev/null 2>&1
done
echo done >> progress2.log
