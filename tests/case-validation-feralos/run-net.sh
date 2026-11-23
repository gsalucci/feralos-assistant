#!/bin/sh
# Inside the guest: re-run chosen probes (plan3.jsonl) per module into records3.jsonl
V=/root/validate; cd $V; : > progress3.log
for m in $(jq -r .module plan3.jsonl | sort -u); do
  evalrun validate run --plan $V/plan3.jsonl --ctl $V/ctl.sh --prepare $V/fixture.sh --device-map $V/device-map.json --only $m --timeout 120 --out $V/records3.jsonl >/dev/null 2>&1
done
sh $V/fixture.sh reset network; sh $V/fixture.sh reset firewall
echo done >> progress3.log
